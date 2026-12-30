//! Pictures of the files in sight. A few threads look into Windows' store and
//! read the common images themselves. What needs somebody else's code goes to
//! a process that has nothing else to do, and is ended when it hangs.
//!
//! What is wanted is said anew with every picture of the window, the nearest
//! first. What nobody wants any more is not begun, or given up on the way.
use super::{
    super::files::guest::{keeper::Start, pictures::Maker as Others},
    News, Post,
};
use files::Iconless;
use platform_win::{listing::Listing, pictures::*, Apartment};
use render::Image;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::*;

/// Images are read by so many threads at once, and never by all there are.
const THREADS: usize = 6;
/// So many processes of others.
const OTHERS: usize = 2;
const IDLE: Duration = Duration::from_secs(4);
/// An image that takes longer has no picture.
const LIMIT: Duration = Duration::from_secs(4);
/// A disk that does not answer keeps its thread. After this long another one
/// takes its place, and that so many times.
const STUCK: Duration = Duration::from_secs(5);
const SPARE: usize = 6;
/// Pictures that are remembered take this much memory at most.
const KEPT: usize = 32 << 20;
/// A type whose makers have ended their process so often is left alone.
const FALLS: usize = 3;
/// A drive that is asked to go is not read for this long.
const LEAVES: Duration = Duration::from_secs(3);

type File = (Arc<Listing>, u32, u32);
/// One that was found: whose, how large, and what. None says there is none.
pub type Found = (File, Option<Arc<Image>>);

struct Job {
    list: Arc<Listing>,
    entry: u32,
    path: PathBuf,
    px: u32,
    since: Instant,
    /// Nobody wants it any more.
    over: AtomicBool,
}
impl Job {
    /// A rename can change the path without changing the entry. Each job
    /// has its own address until it leaves the queue or finishes.
    fn key(self: &Arc<Self>) -> usize {
        Arc::as_ptr(self) as usize
    }
    fn ending(&self) -> &str {
        self.list.extension(self.list.kind(self.entry as usize))
    }
    /// What the file was when it was listed.
    fn stamp(&self) -> (i64, u64) {
        stamp(&self.list, self.entry)
    }
}
fn stamp(list: &Listing, entry: u32) -> (i64, u64) {
    (list.time(entry as usize), list.size(entry as usize))
}

/// Who does the work.
#[derive(Clone, Copy, PartialEq)]
enum Lane {
    Own,
    Others,
}
#[derive(Default)]
struct Work {
    jobs: VecDeque<Arc<Job>>,
    busy: Vec<Arc<Job>>,
    threads: usize,
}
#[derive(Default)]
struct Queue {
    own: Work,
    others: Work,
    /// Entries still waiting for each job. The usual single one fits inline.
    targets: HashMap<usize, (File, Vec<File>)>,
    kept: Kept,
    /// Types nobody makes pictures of, or not without falling.
    falls: HashMap<Box<str>, usize>,
    leaves: Option<(PathBuf, Instant)>,
    /// How the process of others is started. None where there is to be none.
    start: Option<Start>,
}
impl Queue {
    fn work(&mut self, lane: Lane) -> &mut Work {
        match lane {
            Lane::Own => &mut self.own,
            Lane::Others => &mut self.others,
        }
    }
}
/// What was made, the last used the last to go.
#[derive(Default)]
struct Kept {
    all: HashMap<(PathBuf, u32), Remembered>,
    bytes: usize,
    used: u64,
}
struct Remembered {
    of: (i64, u64),
    image: Option<Arc<Image>>,
    used: u64,
}
/// What one takes besides its picture, more or less.
const REST: usize = 300;
impl Kept {
    fn find(&mut self, path: &Path, px: u32, of: (i64, u64)) -> Option<Option<Arc<Image>>> {
        self.used += 1;
        let one = self.all.get_mut(&(path.to_path_buf(), px))?;
        one.used = self.used;
        (one.of == of).then(|| one.image.clone())
    }
    fn size(one: &Remembered) -> usize {
        REST + one.image.as_ref().map_or(0, |i| i.pixels.len())
    }
    fn add(&mut self, key: (PathBuf, u32), of: (i64, u64), image: Option<Arc<Image>>) {
        self.used += 1;
        let used = self.used;
        let one = Remembered { of, image, used };
        self.bytes += Self::size(&one);
        if let Some(old) = self.all.insert(key, one) {
            self.bytes -= Self::size(&old)
        }
        if self.bytes <= KEPT {
            return;
        }
        // A quarter goes at once, so that this is not done for each.
        let mut ages: Vec<(u64, usize)> =
            self.all.values().map(|r| (r.used, Self::size(r))).collect();
        ages.sort_unstable();
        let mut last = 0;
        for (used, size) in ages {
            if self.bytes <= KEPT * 3 / 4 {
                break;
            }
            self.bytes -= size;
            last = used
        }
        self.all.retain(|_, r| r.used > last)
    }
}

pub struct Pictures {
    queue: Mutex<Queue>,
    bells: [Condvar; 2],
    post: Post,
    threads: usize,
}
/// What a thread has to make pictures with.
struct Tools {
    maker: Maker,
    store: Option<Store>,
}
/// What came of a file.
enum Made {
    Image(Option<Image>),
    /// Only others can.
    Hard,
    /// Nobody can, with any file of its type.
    Bare,
    /// It was given up.
    Over,
}
impl Pictures {
    pub fn new(post: Post) -> Arc<Self> {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        Arc::new(Self {
            queue: Default::default(),
            bells: Default::default(),
            post,
            threads: cores.saturating_sub(1).clamp(1, THREADS),
        })
    }
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Others may be asked as well, in processes that are started like this.
    pub fn join(&self, start: Start) {
        self.queue().start = Some(start)
    }
    /// Those of the wanted ones that are remembered.
    pub fn there(&self, wanted: &[Iconless]) -> Vec<Found> {
        let mut q = self.queue();
        let mut found = vec![];
        if q.kept.all.is_empty() {
            return found;
        }
        for one in wanted {
            for (entry, path) in &one.files {
                let of = stamp(&one.list, *entry);
                if let Some(image) = q.kept.find(path, one.px, of) {
                    found.push(((one.list.clone(), *entry, one.px), image))
                }
            }
        }
        found
    }
    /// What is wanted from now on, the nearest first. It takes the place of
    /// what was wanted before.
    pub fn wanted(self: &Arc<Self>, wanted: Vec<Iconless>) {
        let mut q = self.queue();
        let idle = |work: &Work| work.jobs.is_empty() && work.busy.is_empty();
        if wanted.is_empty() && idle(&q.own) && idle(&q.others) {
            return;
        }
        if q.leaves.as_ref().is_some_and(|l| l.1.elapsed() > LEAVES) {
            q.leaves = None
        }
        let Queue {
            own,
            others,
            targets,
            kept,
            leaves,
            ..
        } = &mut *q;
        // Reading the folder again changes the list and may change the entry
        // number. Match the cache by path, pixel size and file stamp.
        let busy = own.busy.iter().chain(&others.busy);
        let mut pending: HashMap<_, _> = busy
            .chain(&others.jobs)
            .map(|j| ((j.path.as_path(), j.px, j.stamp()), j.key()))
            .collect();
        let mut ready = vec![];
        targets.clear();
        own.jobs.clear();
        for one in &wanted {
            for (entry, path) in &one.files {
                if leaves.as_ref().is_some_and(|l| path.starts_with(&l.0)) {
                    continue;
                }
                let of = stamp(&one.list, *entry);
                let request = (path.as_path(), one.px, of);
                let file = || (one.list.clone(), *entry, one.px);
                let key = if let Some(&key) = pending.get(&request) {
                    key
                } else {
                    // A worker may have finished while the window was drawing.
                    if let Some(image) = kept.find(path, one.px, of) {
                        ready.push((file(), image));
                        continue;
                    }
                    let job = Arc::new(Job {
                        list: one.list.clone(),
                        entry: *entry,
                        path: path.clone(),
                        px: one.px,
                        since: Instant::now(),
                        over: AtomicBool::new(false),
                    });
                    let key = job.key();
                    pending.insert(request, key);
                    own.jobs.push_back(job);
                    key
                };
                let ((list, index, _), also) =
                    targets.entry(key).or_insert_with(|| (file(), vec![]));
                if !Arc::ptr_eq(list, &one.list) || *index != *entry {
                    also.push(file())
                }
            }
        }
        drop(pending);
        for job in own.busy.iter().chain(&others.busy) {
            job.over
                .store(!targets.contains_key(&job.key()), Ordering::Relaxed);
        }
        // What waits for others was looked at already.
        others.jobs.retain(|j| targets.contains_key(&j.key()));
        if !own.jobs.is_empty() {
            self.hire(q, Lane::Own)
        } else {
            drop(q)
        }
        for found in ready {
            self.post.send(News::Picture(found))
        }
    }
    /// A drive is to go: nothing on it is read for a while.
    pub fn leave(&self, root: &Path) {
        let mut q = self.queue();
        q.leaves = Some((root.into(), Instant::now()));
        let Queue {
            own,
            others,
            targets,
            ..
        } = &mut *q;
        for work in [own, others] {
            work.jobs.retain(|j| {
                let away = j.path.starts_with(root);
                if away {
                    targets.remove(&j.key());
                }
                !away
            });
            let there = work.busy.iter().filter(|j| j.path.starts_with(root));
            for j in there {
                targets.remove(&j.key());
                j.over.store(true, Ordering::Relaxed)
            }
        }
    }
    /// Nobody sees any of them now, so the memory is given back.
    pub fn forget(&self) {
        self.queue().kept = Default::default()
    }
    /// Somebody may make pictures now of what nobody did.
    pub fn new_types(&self) {
        let mut q = self.queue();
        q.falls.clear();
        q.kept.all.retain(|_, r| r.image.is_some())
    }
    /// How many of others' processes hung or ended over a file.
    #[cfg(test)]
    pub fn fallen(&self) -> usize {
        self.queue().falls.values().sum()
    }
    #[cfg(test)]
    pub fn guests_busy(&self) -> usize {
        self.queue().others.busy.len()
    }

    fn hire(self: &Arc<Self>, mut q: MutexGuard<'_, Queue>, lane: Lane) {
        let most = if lane == Lane::Own {
            self.threads
        } else {
            OTHERS
        };
        let work = q.work(lane);
        let stuck = work.busy.iter().filter(|j| j.since.elapsed() > STUCK);
        let most = most + stuck.count().min(SPARE);
        while work.threads < most && work.threads - work.busy.len() < work.jobs.len() {
            work.threads += 1;
            let pictures = self.clone();
            let made = std::thread::Builder::new()
                .name("sable-files-picture".into())
                .spawn(move || pictures.serve(lane));
            if made.is_err() {
                work.threads -= 1;
                break;
            }
        }
        drop(q);
        self.bells[lane as usize].notify_all()
    }
    /// The next file for a thread. None once there was nothing for a while,
    /// and the thread is counted out.
    fn next(&self, lane: Lane) -> Option<Arc<Job>> {
        let nothing = |q: &mut Queue| q.work(lane).jobs.is_empty();
        let (mut q, _) = self.bells[lane as usize]
            .wait_timeout_while(self.queue(), IDLE, nothing)
            .unwrap_or_else(|e| e.into_inner());
        let work = q.work(lane);
        let Some(job) = work.jobs.pop_front() else {
            work.threads -= 1;
            return None;
        };
        work.busy.push(job.clone());
        Some(job)
    }
    fn serve(self: Arc<Self>, lane: Lane) {
        let _apartment = Apartment::enter();
        unsafe {
            // Whoever looks at the list goes first.
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        let tools = (lane == Lane::Own).then(|| {
            Some(Tools {
                maker: Maker::new().ok()?,
                store: Store::new().ok(),
            })
        });
        let tools = tools.flatten();
        let mut others = None;
        while let Some(job) = self.next(lane) {
            let from = Instant::now();
            let made = match (lane, &tools) {
                (Lane::Own, Some(tools)) => own(tools, &job, from),
                (Lane::Own, None) => Made::Image(None),
                (Lane::Others, _) => self.others(&mut others, &job),
            };
            self.done(lane, job, made)
        }
    }
    /// Have it made by others. Whoever hangs or falls loses this picture, and
    /// the next one is asked of another process.
    fn others(&self, process: &mut Option<Others>, job: &Job) -> Made {
        if job.over.load(Ordering::Relaxed) {
            return Made::Over;
        }
        let start = self.queue().start.clone();
        let Some(start) = start else {
            return Made::Image(None);
        };
        if process.is_none() {
            *process = Others::new(&start)
                .inspect_err(|e| eprintln!("Files: no process for pictures: {e}"))
                .ok()
        }
        let Some(there) = process else {
            return Made::Image(None);
        };
        match there.picture(&job.path, job.px, &|| true) {
            Ok(image) => Made::Image(image),
            Err(e) => {
                eprintln!("Files: a picture of a .{} file: {e}", job.ending());
                *process = None;
                let mut q = self.queue();
                let falls = q.falls.entry(job.ending().into()).or_default();
                *falls += 1;
                Made::Image(None)
            }
        }
    }
    fn done(self: &Arc<Self>, lane: Lane, job: Arc<Job>, made: Made) {
        let mut q = self.queue();
        q.work(lane).busy.retain(|b| !Arc::ptr_eq(b, &job));
        let falls = q.falls.get(job.ending()).is_some_and(|n| *n >= FALLS);
        // The file may have come back into sight after the worker gave up.
        // This same thread takes it again on its next turn.
        if matches!(made, Made::Over) && !job.over.load(Ordering::Relaxed) {
            q.work(lane).jobs.push_front(job);
            return;
        }
        if matches!(made, Made::Hard) && !falls {
            if !job.over.load(Ordering::Relaxed) {
                q.others.jobs.push_back(job);
                self.hire(q, Lane::Others)
            }
            return;
        }
        let targets = q.targets.remove(&job.key());
        let image = match made {
            Made::Hard | Made::Bare => {
                drop(q);
                return self.post.send(News::Bare(job.ending().into()));
            }
            Made::Over => return,
            Made::Image(image) => image.map(Arc::new),
        };
        let key = (job.path.clone(), job.px);
        q.kept.add(key, job.stamp(), image.clone());
        drop(q);
        if let Some((first, also)) = targets {
            for file in also {
                self.post.send(News::Picture((file, image.clone())))
            }
            self.post.send(News::Picture((first, image)))
        }
    }
}
/// What this process can do for a file by itself.
fn own(tools: &Tools, job: &Job, from: Instant) -> Made {
    let over = || job.over.load(Ordering::Relaxed);
    if over() {
        return Made::Over;
    }
    let ending = job.ending();
    let store = || tools.store.as_ref()?.find(&job.path, job.px);
    if !is_ours(ending) {
        if !has_picture(ending) {
            return Made::Bare;
        }
        return store().map_or(Made::Hard, |i| Made::Image(Some(i)));
    }
    let go_on = || !over() && from.elapsed() < LIMIT;
    let room = (job.px, job.px);
    match tools.maker.picture_or(&job.path, room, &go_on, &store) {
        Ok(image) => Made::Image(Some(image)),
        Err(Miss::Large) if has_picture(ending) => Made::Hard,
        Err(Miss::Over) if over() => Made::Over,
        Err(_) => Made::Image(None),
    }
}
