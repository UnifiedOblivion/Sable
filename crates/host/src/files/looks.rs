//! Looks into files for whoever shows a preview. It is asked by ticket and
//! says what it finds to whom it was given at the start, so any part of Sable
//! can have one.
//!
//! What is read here is read by Windows and by ourselves: images, text,
//! folders. Documents, films and what only others know go to a process of
//! their own, the same that makes pictures of files. One that hangs or falls
//! there costs its own preview. A file that is only online is not touched
//! before somebody asks for it, and then it is that process that fetches it.
use super::super::files::guest::{keeper::Start, pictures::Maker as Others};
use files::preview::{Ask, Body, Facts, Script, Told, What};
use platform_win::{
    insides::{self, is_film, Summary},
    listing::{has_own_icon, kind, own_icon, ANY_FOLDER},
    pictures::{has_picture, is_ours, size, Maker, Miss},
    Apartment,
};
use render::Image;
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

const THREADS: usize = 3;
const IDLE: Duration = Duration::from_secs(4);
/// A disk that does not answer keeps its thread, and another one takes its
/// place, so many times.
const STUCK: Duration = Duration::from_secs(3);
const SPARE: usize = 5;
/// An image that takes longer is not shown.
const LIMIT: Duration = Duration::from_secs(8);
/// The process of others stays for the next page for so long, and no more
/// than two of them.
const RESTS: Duration = Duration::from_secs(20);
const RESTING: usize = 2;
/// A drive that is asked to go is not held by one of them for this long.
const LEAVES: Duration = Duration::from_secs(3);

type Tell = Box<dyn Fn(u64, Told) + Send + Sync>;
pub struct Looks {
    queue: Mutex<Queue>,
    bell: Condvar,
    tell: Tell,
}
#[derive(Default)]
struct Queue {
    jobs: VecDeque<Arc<Job>>,
    busy: Vec<Arc<Job>>,
    threads: usize,
    resting: Vec<Resting>,
    leaves: Option<(PathBuf, Instant)>,
    /// How the process of others is started. None where there is to be none.
    start: Option<Start>,
}
struct Job {
    ask: Ask,
    since: Instant,
    /// Nobody waits for it any more.
    over: AtomicBool,
}
/// A process that has nothing to do, and the file it was asked about last.
struct Resting {
    process: Others,
    of: PathBuf,
    since: Instant,
}
impl Job {
    fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }
}
impl Queue {
    /// The first whose view does not wait for something else already: the
    /// pages of a document are turned one after another.
    fn next(&self) -> Option<usize> {
        let is_busy = |j: &Arc<Job>| self.busy.iter().any(|b| b.ask.ticket == j.ask.ticket);
        self.jobs.iter().position(|j| !is_busy(j))
    }
}
impl Looks {
    /// `tell` hears what was found, by the ticket it was asked with. It is
    /// called from the threads here.
    pub fn new(tell: impl Fn(u64, Told) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            queue: Default::default(),
            bell: Condvar::new(),
            tell: Box::new(tell),
        })
    }
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Others may be asked as well, in a process that is started like this.
    pub fn join(&self, start: Start) {
        self.queue().start = Some(start)
    }
    pub fn ask(self: &Arc<Self>, ask: Ask) {
        let mut q = self.queue();
        q.jobs.push_back(Arc::new(Job {
            ask,
            since: Instant::now(),
            over: AtomicBool::new(false),
        }));
        let stuck = q.busy.iter().filter(|j| j.since.elapsed() > STUCK);
        let most = THREADS + stuck.count().min(SPARE);
        if q.threads < most && q.threads - q.busy.len() < q.jobs.len() {
            let looks = self.clone();
            let made = std::thread::Builder::new()
                .name("sable-files-preview".into())
                .spawn(move || looks.serve());
            q.threads += usize::from(made.is_ok())
        }
        drop(q);
        self.bell.notify_one()
    }
    /// Nobody waits for this any more.
    pub fn stop(&self, ticket: u64) {
        self.give_up(|ask| ask.ticket == ticket)
    }
    fn give_up(&self, which: impl Fn(&Ask) -> bool) {
        let mut q = self.queue();
        q.jobs.retain(|j| !which(&j.ask));
        let busy = q.busy.iter().filter(|j| which(&j.ask));
        busy.for_each(|j| j.over.store(true, Ordering::Relaxed))
    }
    /// A drive is to go: nothing on it is read any more, or held open.
    pub fn leave(&self, root: &Path) {
        self.give_up(|ask| ask.path.starts_with(root));
        let mut q = self.queue();
        q.leaves = Some((root.into(), Instant::now()));
        q.resting.retain(|r| !r.of.starts_with(root))
    }
    /// How many processes of others wait for the next question.
    #[cfg(test)]
    pub fn resting(&self) -> usize {
        self.queue().resting.len()
    }

    /// The next question for a thread. None once there was nothing for a
    /// while, and the thread is counted out. The last one sees to it that the
    /// process of others goes as well.
    fn next(&self) -> Option<Arc<Job>> {
        let mut q = self.queue();
        loop {
            if let Some(job) = q.next().and_then(|i| q.jobs.remove(i)) {
                q.busy.push(job.clone());
                return Some(job);
            }
            let (back, waited) = self
                .bell
                .wait_timeout_while(q, IDLE, |q| q.next().is_none())
                .unwrap_or_else(|e| e.into_inner());
            q = back;
            if waited.timed_out() {
                q.resting.retain(|r| r.since.elapsed() < RESTS);
                if q.resting.is_empty() || q.threads > 1 {
                    q.threads -= 1;
                    return None;
                }
            }
        }
    }
    fn serve(&self) {
        let _apartment = Apartment::enter();
        let maker = Maker::new().ok();
        while let Some(job) = self.next() {
            self.look(maker.as_ref(), &job);
            self.queue().busy.retain(|b| !Arc::ptr_eq(b, &job))
        }
    }
    fn tell(&self, job: &Job, told: Told) {
        if !job.is_over() {
            (self.tell)(job.ask.ticket, told)
        }
    }
    fn look(&self, maker: Option<&Maker>, job: &Job) {
        let ask = &job.ask;
        let fetch = ask.what == What::Fetch;
        if let What::Page(n) = ask.what {
            let page = self.others(job, |o, go_on| o.page(&ask.path, n, ask.room.0, go_on));
            return self.tell(job, Told::Page(n, page.flatten().map(Arc::new)));
        }
        if fetch && self.others(job, |o, go_on| o.fetch(&ask.path, go_on)) != Some(true) {
            return self.tell(job, Told::NotFetched);
        }
        let Some(is) = insides::facts(&ask.path) else {
            return self.tell(job, Told::Body(Body::Icon(None, None)));
        };
        let is_away = is.away && !is.folder;
        if fetch && is_away {
            return self.tell(job, Told::NotFetched);
        }
        let ending = ending(&ask.path, is.folder);
        let kind = match (ask.words, is.folder) {
            (false, _) => String::new(),
            (_, true) => kind(ANY_FOLDER, ask.icon).words.to_string(),
            _ => kind(&ending, ask.icon).words.to_string(),
        };
        let name = ask.path.file_name().unwrap_or(ask.path.as_os_str());
        self.tell(
            job,
            Told::Facts(Facts {
                path: ask.path.clone(),
                name: name.to_string_lossy().into(),
                kind,
                is: Some(is),
                closed: false,
            }),
        );
        if is_away {
            return;
        }
        let body = if is.folder {
            self.folder(job)
        } else {
            self.file(maker, job, &ending)
        };
        if let Some(body) = body {
            self.tell(job, Told::Body(body))
        }
    }
    fn folder(&self, job: &Job) -> Option<Body> {
        let mut tell = |so_far: &Summary| self.tell(job, Told::Body(Body::Folder(so_far.clone())));
        let all = insides::summary(&job.ask.path, &|| !job.is_over(), &mut tell);
        // One that may not be read shows its icon.
        let icon = || Body::Icon(own_icon(&job.ask.path, job.ask.icon).map(Arc::new), None);
        Some(all.map_or_else(|_| icon(), Body::Folder))
    }
    /// What is in a file. None once nobody wants to know.
    fn file(&self, maker: Option<&Maker>, job: &Job, ending: &str) -> Option<Body> {
        let ask = &job.ask;
        let from = Instant::now();
        let go_on = || !job.is_over() && from.elapsed() < LIMIT;
        let picture = |image: Image, of, long| Body::Picture {
            image: Arc::new(image),
            of,
            long,
        };
        let others = || self.picture(job);
        let (mut found, mut long) = (None, None);
        if is_ours(ending) {
            match maker?.picture(&ask.path, ask.room, &go_on) {
                Ok(image) => found = Some(picture(image, size(&ask.path), None)),
                Err(Miss::Large) => {
                    found = others().map(|image| picture(image, size(&ask.path), None))
                }
                Err(_) => {}
            }
        } else if ending == "zip" {
            found = insides::archive(&ask.path, &go_on).map(Body::Archive);
        } else if ending == "pdf" {
            let pages = self.others(job, |o, go_on| o.pages(&ask.path, go_on));
            found = pages.filter(|p| !p.is_empty()).map(Body::Pages)
        } else if is_film(ending) {
            let film = self.others(job, |o, go_on| o.film(&ask.path, go_on));
            let film = film.unwrap_or_default();
            long = film.long;
            found = others().map(|image| picture(image, film.size, long))
        } else {
            // Some draw what these say, and it is the drawing one looks for.
            let drawn = matches!(ending, "svg" | "svgz") && has_picture(ending);
            // Its words are between marks nobody wants to read.
            let read = !drawn && ending != "rtf";
            if let Some(text) = read
                .then(|| insides::text(&ask.path, &go_on).ok())
                .flatten()
                .filter(|t| !t.text.is_empty())
            {
                found = Some(Body::Text(Arc::new(Script::new(text, ending))))
            } else if has_picture(ending) {
                found = others().map(|image| picture(image, None, None))
            }
        }
        if job.is_over() {
            return None;
        }
        Some(found.unwrap_or_else(|| {
            let icon = if has_own_icon(ending) {
                own_icon(&ask.path, ask.icon).map(Arc::new)
            } else {
                kind(ending, ask.icon).icon
            };
            Body::Icon(icon, long)
        }))
    }
    /// The picture others make of a file.
    fn picture(&self, job: &Job) -> Option<Image> {
        let ask = &job.ask;
        let px = ask.room.0.max(ask.room.1);
        let made = self.others(job, |o, go_on| o.picture(&ask.path, px, go_on))?;
        // It fits a square, and the room is none.
        made.map(|image| {
            let (w, h) = platform_win::pictures::fit((image.width, image.height), ask.room);
            if (w, h) == (image.width, image.height) {
                return image;
            }
            platform_win::icons::resized(image, w, h)
        })
    }
    /// Ask others. None when there are none, or when they hang or fall.
    fn others<T>(
        &self,
        job: &Job,
        ask: impl Fn(&Others, &dyn Fn() -> bool) -> io::Result<T>,
    ) -> Option<T> {
        if job.is_over() {
            return None;
        }
        let mut q = self.queue();
        let start = q.start.clone()?;
        let same = q.resting.iter().position(|r| r.of == job.ask.path);
        let there = same.or(q.resting.len().checked_sub(1));
        let there = there.map(|i| q.resting.remove(i).process);
        drop(q);
        let process = match there {
            Some(process) => process,
            None => Others::new(&start)
                .inspect_err(|e| eprintln!("Files: no process for a preview: {e}"))
                .ok()?,
        };
        let found = ask(&process, &|| !job.is_over());
        if let Err(e) = &found {
            if !job.is_over() {
                eprintln!("Files: a preview: {e}")
            }
            // It ends here.
            return None;
        }
        let mut q = self.queue();
        if q.resting.len() >= RESTING {
            q.resting.remove(0);
        }
        // Nothing may hold a file on a drive that was asked to go meanwhile.
        let goes = q.leaves.as_ref().is_some_and(|(root, since)| {
            job.ask.path.starts_with(root) && since.elapsed() < LEAVES
        });
        if !goes {
            q.resting.push(Resting {
                process,
                of: job.ask.path.clone(),
                since: Instant::now(),
            })
        }
        found.ok()
    }
}
/// In lower case and without the dot. A folder has none.
fn ending(path: &Path, folder: bool) -> String {
    let ending = path.extension().filter(|_| !folder);
    ending.map_or(String::new(), |e| e.to_string_lossy().to_lowercase())
}

#[cfg(test)]
mod tests;
