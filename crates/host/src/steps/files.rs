//! Jobs that change files, on the Notch: how far they are, what they ask, how
//! they ended, and ten seconds to take that back.
//!
//! At rest all of them are one sign, however many there are. What has to be
//! said or asked takes the line of Ask while Ask has no use for it, and gives
//! it back at once. A question is never answered by the time that passes: it
//! goes behind the sign and waits there.
//!
//! A window of Files in front says all of this itself, so nothing is said
//! here then. For somebody who does not use Files there is nothing at all,
//! and for everybody else no thread before the first job: a worker that has
//! started rings the [`Ear`].
use super::*;
use crate::files::jobs::{
    words, Answer as Reply, Clash, Ear, End as Went, Job, Jobs, Kind, Over, Question, Said,
    State as Stands, Turn,
};
use island::Errand;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
};
mod alive;
mod bin;
pub mod says;

/// Wakes the loop. What a job has said is taken up in the next pass.
pub const CHANGED: u32 = WM_APP + 74;
/// Seconds a job goes on before it has a sign.
const QUIET: f64 = 0.8;
/// Seconds a question stands open before it goes behind the sign, and seconds
/// the line says how far a job is once somebody has asked.
const WAITS: f64 = 20.;
const LOOKS: f64 = 6.;
/// Seconds the engine has to say what can be taken back. Then the end is told
/// without a way back.
const TURNS: f64 = 0.5;
/// Seconds a window of Files has to be in front for what went wrong to be read
/// there. When it goes before that, it is told here.
const READS: f64 = 6.;
/// Seconds what was asked for here and went well is still news. Something else
/// may have to be read before it, and it is said after that.
const STALE: f64 = 60.;

/// Questions that are the same but for the file, and get one answer.
struct Group {
    /// The place of the first of them, and the numbers of all.
    first: usize,
    ids: Vec<u32>,
    /// What can be answered, the harmless first.
    replies: Vec<Reply>,
}
struct Asked {
    number: u128,
    /// As the job has asked them. An answer to anything else is not given.
    all: Vec<Question>,
    groups: Vec<Group>,
    /// The group that is on the line, and the answers to those before it.
    at: usize,
    given: Vec<(u32, Reply)>,
}
/// What the line says of a job.
enum On {
    Asks(Asked),
    /// How far it is, for somebody who has pressed the sign.
    Goes(u128),
    Halted(u128),
    Ended {
        number: u128,
        /// It has to be read, so it comes again where it was cut short.
        failed: bool,
        turn: Option<Turn>,
        /// The file there is something to say about.
        show: Option<PathBuf>,
    },
    Told(Told),
}
/// Something about files that no job says: what it is, and what else there is
/// to it.
pub type Told = (String, String);
#[derive(Default)]
pub struct Work {
    /// Hears of a worker. Its being there says that Files is in use.
    ear: Option<Ear>,
    /// A worker has started, and a job has said something.
    woken: Arc<AtomicBool>,
    rung: Arc<AtomicBool>,
    jobs: Option<Jobs>,
    on: Option<On>,
    /// The display whose sign was pressed.
    place: Option<usize>,
    /// Since when something goes on, and how many jobs of it are over.
    since: Option<f64>,
    over: usize,
    /// Jobs that are over and nobody was told of yet, and since when.
    ends: VecDeque<(u128, f64)>,
    told: VecDeque<Told>,
    /// The page that empties the bin, while it asks, and the jobs of pages
    /// that were closed without a yes.
    bin: Option<bin::Page>,
    quiet: Vec<u128>,
    /// The person has seen that these wait, and comes back to them.
    later: Vec<u128>,
    /// This one was held up, and the person had it tried once more.
    tried: Option<u128>,
    sign: Option<Errand>,
    alive: alive::Alive,
    /// The pointer or the keyboard was on the question a moment ago.
    held: bool,
    /// A window of Files is in front.
    #[cfg(test)]
    pub in_front: bool,
}

fn alike(a: &Question, b: &Question) -> bool {
    let same = match (&a.clash, &b.clash) {
        (Clash::Taken(_, _, a, x), Clash::Taken(_, _, b, y)) => (a, x) == (b, y),
        (Clash::Stuck(a), Clash::Stuck(b)) => a == b,
        (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
    };
    same && a.answers == b.answers
}
/// What cannot be taken back stands last.
fn harm(reply: &Reply) -> u8 {
    match reply {
        Reply::Again => 0,
        Reply::Both => 1,
        Reply::Skip => 2,
        Reply::Replace => 3,
        Reply::Yes => 4,
    }
}
impl Asked {
    fn of(job: &Job) -> Self {
        let all = job.questions().to_vec();
        let mut groups: Vec<Group> = vec![];
        for (i, q) in all.iter().enumerate() {
            match groups.iter_mut().find(|g| alike(&all[g.first], q)) {
                Some(group) => group.ids.push(q.id),
                None => {
                    let mut replies = q.answers.clone();
                    replies.sort_by_key(harm);
                    groups.push(Group {
                        first: i,
                        ids: vec![q.id],
                        replies,
                    })
                }
            }
        }
        Self {
            number: job.number,
            all,
            groups,
            at: 0,
            given: vec![],
        }
    }
}
fn waits(job: &Job) -> bool {
    !job.questions().is_empty() || job.is_halted()
}
/// It is another one's turn. This one goes on by itself after that.
fn stands_behind(job: &Job) -> bool {
    matches!(job.state, Stands::Waits | Stands::WaitsForWindows(_))
}
/// Something is done for it just now.
fn moves(job: &Job) -> bool {
    job.is_at_work() && !stands_behind(job)
}
fn sign_of(job: &Job) -> Glyph {
    match job.kind {
        Some(Kind::Copy) => Glyph::Copy,
        Some(Kind::Rename) => Glyph::Pencil,
        Some(Kind::Recycle | Kind::Delete | Kind::EmptyBin) => Glyph::Trash,
        Some(Kind::Undo | Kind::Redo | Kind::Restore) => Glyph::Restart,
        Some(Kind::Move | Kind::NewFolder) | None => Glyph::Folder,
    }
}
fn sign_for(reply: Reply, clash: &Clash) -> Glyph {
    match reply {
        Reply::Both => Glyph::Copy,
        Reply::Replace => Glyph::Paste,
        Reply::Skip => Glyph::Right,
        Reply::Again => Glyph::Restart,
        Reply::Yes if matches!(clash, Clash::NoBin | Clash::Forever | Clash::EmptyBin(..)) => {
            Glyph::Trash
        }
        Reply::Yes => Glyph::Check,
    }
}
/// How a job came out. What the person left out or ended is no failure.
fn mark_of(job: &Job, over: &Over) -> At {
    match over {
        Over::Done(report) => {
            let any = |is: fn(&Went) -> bool| report.rest.iter().any(|r| is(&r.1.end));
            if job.told().any(|(_, r)| matches!(r.1.end, Went::Failed(_))) {
                At::Failed
            } else if any(|e| *e == Went::Cancelled)
                || report.done == 0 && !any(|e| *e == Went::Done)
            {
                At::Left
            } else {
                At::Seen
            }
        }
        Over::Dropped => At::Left,
        Over::Refused(_) | Over::Nobody(_) => At::Failed,
    }
}
/// The file there is something to say about, and what that is: one that was
/// not done, before one that was done with a word about it.
fn word_of<'a>(job: &'a Job, over: &'a Over) -> Option<(&'a Path, String)> {
    let (path, what) = match over {
        Over::Done(_) => {
            let mut all = job.told().map(|(_, r)| r);
            let failed = all.find(|r| matches!(r.1.end, Went::Failed(_)));
            let (path, ended) = failed.or_else(|| job.told().next().map(|(_, r)| r))?;
            if let Some(half) = says::half(job, path, ended) {
                return Some((path, half));
            }
            (path, words::ended(job, path, ended))
        }
        // Of a job as a whole the engine gives a reason and no file.
        Over::Refused(why) => {
            let mut named = why.iter().filter(|w| !w.0.as_os_str().is_empty());
            named.next().map(|(p, why)| (p, words::trouble(why)))?
        }
        Over::Dropped | Over::Nobody(_) => return None,
    };
    Some((path, says::about(path, &what)))
}

impl Work {
    /// Rings from any thread, and is heard in the next pass of the loop.
    fn ring(&self) -> impl Fn() + Send + Sync + 'static {
        let (rung, shell) = (self.rung.clone(), unsafe { GetCurrentThreadId() });
        move || {
            rung.store(true, SeqCst);
            unsafe {
                let _ = PostThreadMessageW(shell, CHANGED, WPARAM(0), LPARAM(0));
            }
        }
    }
    fn job(&self, number: u128) -> Option<&Job> {
        self.jobs.as_ref()?.board.job(number)
    }
    fn open(&self) -> impl Iterator<Item = &Job> {
        let jobs = self.jobs.iter().flat_map(|j| &j.board.jobs);
        jobs.filter(|j| !j.is_over() && !self.is_quiet(j.number) && !self.is_left(j))
    }
    fn seen(&mut self, number: u128) {
        if let Some(jobs) = &mut self.jobs {
            jobs.seen(number)
        }
    }
    fn heard(&mut self, said: Said, t: f64) {
        match said {
            Said::Job(number) => {
                let Some(job) = self.job(number) else { return };
                let goes = !waits(job);
                let other = match &self.on {
                    Some(On::Asks(asked)) => asked.number == number && asked.all != job.questions(),
                    Some(On::Halted(n)) => *n == number && goes,
                    _ => false,
                };
                if other {
                    // It was answered elsewhere, or asks something else now.
                    self.on = None
                }
                // One that was tried again and does not get further says so.
                if goes || self.tried == Some(number) {
                    self.later.retain(|n| *n != number);
                    self.tried = None
                }
            }
            Said::Over(number) if self.is_quiet(number) && !self.bin_is_over(number) => {
                self.seen(number)
            }
            Said::Over(number) => {
                let here = match &self.on {
                    Some(On::Asks(asked)) => asked.number == number,
                    Some(On::Goes(n) | On::Halted(n)) => *n == number,
                    _ => false,
                };
                if here {
                    self.on = None
                }
                self.over += 1;
                self.later.retain(|n| *n != number);
                let Some(job) = self.job(number) else { return };
                let Stands::Over(over) = &job.state else {
                    return;
                };
                let left = mark_of(job, over) == At::Left && !job.has_trouble();
                // Whoever ended it elsewhere knows that.
                if here || !left {
                    self.ends.push_back((number, t))
                } else {
                    self.seen(number)
                }
            }
            // The windows of Files tell these.
            Said::Turns
            | Said::NoTurn { .. }
            | Said::Holders(..)
            | Said::OnDrive(..)
            | Said::Lost(_)
            | Said::Strange(_)
            | Said::Drives { .. } => {}
            // Each of the jobs says it by itself.
            Said::Leaving => {}
        }
    }
    /// One sign for all jobs together.
    fn errand(&self, t: f64) -> Option<Errand> {
        if self.open().any(waits) {
            return Some(Errand::FilesAsk);
        }
        self.since.filter(|since| t >= since + QUIET)?;
        let (mut all, mut known, mut done) = (self.over, self.over > 0, self.over as f32);
        for share in self.open().map(Job::share) {
            all += 1;
            known |= share.is_some();
            done += share.unwrap_or(0.)
        }
        // A figure that stands still looks stuck. Where all of them wait for
        // somebody else there is none.
        known &= !self.open().all(stands_behind);
        // A hundred is said by its being gone.
        let share = (done / all.max(1) as f32 * 100.).min(99.) as u8;
        Some(Errand::Files(known.then_some(share)))
    }
    /// The step that takes a job back, or that it has none.
    fn way_back(&self, job: &Job) -> Option<Turn> {
        let turned = matches!(job.kind, Some(Kind::Undo | Kind::Redo));
        let board = &self.jobs.as_ref()?.board;
        board.turn_of(job).filter(|_| !turned)
    }
}

impl App {
    /// At start and when folders open in Sable or no longer do. Whoever does
    /// not use Files has nothing of this.
    pub fn sync_files(&mut self) {
        if !self.uses_files() {
            if self.deeds.files.ear.is_some() {
                self.files_give_way();
                self.deeds.files = Work::default();
                self.show_errand()
            }
            return;
        }
        let work = &mut self.deeds.files;
        if work.ear.is_some() {
            return;
        }
        let woken = work.woken.clone();
        work.ear = Ear::new(move || woken.store(true, SeqCst)).ok();
        // A job of before may be under way already, and its worker has rung
        // before there was anybody to hear it. Or one has come to its end and
        // nobody was told.
        let (woken, ring) = (work.woken.clone(), work.ring());
        let look = move || {
            let home = storage::data_dir().map(|d| fileops::work::home(&d));
            if home.is_some_and(|h| fileops::journal::has_news(&h)) {
                woken.store(true, SeqCst);
                ring()
            }
        };
        let _ = std::thread::Builder::new()
            .name("files-jobs".into())
            .spawn(look);
    }
    fn files_jobs(&mut self) -> Option<&mut Jobs> {
        let work = &mut self.deeds.files;
        if work.jobs.is_none() {
            let data = storage::data_dir()?;
            work.jobs = Some(Jobs::of_sable(&data, work.ring()))
        }
        work.jobs.as_mut()
    }
    /// What the resting line has to say of files.
    pub fn files_sign(&self) -> Option<Errand> {
        self.deeds.files.sign
    }
    /// A window of Files has the keyboard. It says all of this itself.
    #[cfg(not(test))]
    fn files_in_front(&self) -> bool {
        let mut class = [0; 32];
        let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut class) };
        let is = unsafe { crate::files_window::CLASS.as_wide() };
        &class[..n.max(0) as usize] == is
    }
    #[cfg(test)]
    fn files_in_front(&self) -> bool {
        self.deeds.files.in_front
    }
    /// Somebody talks to Ask, or reads what it has answered.
    fn files_hear_ask(&self) -> bool {
        self.voice_engine.is_active() || self.listener().is_some() || self.reply_until.is_some()
    }
    /// Nobody else has the line or is about to, and it can be seen. Behind a
    /// full-screen app a file can wait.
    fn files_may_speak(&self) -> bool {
        let steps = self.deed_steps();
        let asks = steps.shows() && !steps.files || self.deeds.told.waits();
        if asks || self.files_hear_ask() || self.bar.shelf.notice_on.is_some() {
            return false;
        }
        match self.deed_place() {
            Some(s) => {
                let rests = matches!(self.screens[s].island().state, State::Rest | State::Steps);
                rests && !self.screens[s].fullscreen
            }
            None => self.bar.prefs.side_notch && !self.side_notch.away,
        }
    }

    // ---- What the time does ----

    /// Take up what the jobs have said, and say what is due.
    pub(super) fn files_tick(&mut self, t: f64) {
        if let (true, Some(jobs)) = (crate::native::drive_came(), &self.deeds.files.jobs) {
            jobs.a_drive_came()
        }
        if self.deeds.files.woken.swap(false, SeqCst) {
            if let Some(jobs) = self.files_jobs() {
                jobs.join()
            }
        }
        let work = &mut self.deeds.files;
        let news = work.rung.swap(false, SeqCst);
        let (mut over, mut emptied) = (false, false);
        match &mut work.jobs {
            Some(jobs) if news => {
                let all = jobs.take_up(t);
                if !all.is_empty() {
                    work.is_alive(t)
                }
                for said in all {
                    if let Said::Over(number) = said {
                        let kind = work.job(number).and_then(|j| j.kind);
                        over = true;
                        emptied |= kind == Some(Kind::EmptyBin)
                    }
                    work.heard(said, t)
                }
            }
            None if work.told.is_empty() && work.on.is_none() => return,
            _ => {}
        }
        work.look_alive(t);
        if over {
            // It may have moved what was dropped from the Shelf.
            self.look_again()
        }
        if emptied && self.bar.writable {
            self.count_bin()
        }
        self.bin_tick();
        let work = &mut self.deeds.files;
        if jobs_are_over(work) {
            (work.since, work.over) = (None, 0)
        } else if work.since.is_none() {
            work.since = Some(t)
        }
        self.files_settle();
        self.files_next(t);
        if let Some(On::Goes(number)) = self.deeds.files.on {
            if news {
                self.files_goes(number, t)
            }
        }
        let sign = self.deeds.files.errand(t);
        if sign != std::mem::replace(&mut self.deeds.files.sign, sign) {
            self.show_errand()
        }
    }
    /// Seconds until one of them has something to say by itself.
    pub(super) fn files_due(&self) -> Option<f64> {
        let work = &self.deeds.files;
        let sign = work.since.map(|since| since + QUIET);
        let end = work.ends.iter().flat_map(|e| [e.1 + TURNS, e.1 + READS]);
        let t = now();
        let look = work.next_look().map(|at| at.max(t + 0.01));
        let coming = sign.into_iter().chain(end).chain(look);
        let coming = coming.filter(|at| *at > t);
        coming.reduce(f64::min).map(|at| at - t + 0.005)
    }
    /// The line and what is thought to be on it come together again: the
    /// words were read, their Notch has gone, or their job has moved on.
    fn files_settle(&mut self) {
        if self.deeds.files.on.is_some() && self.files_hear_ask() {
            self.files_give_way()
        }
        let steps = self.deed_steps();
        match (steps.files && steps.shows(), self.deeds.files.on.is_some()) {
            (false, true) => self.files_let_go(),
            // An end that is about to be told takes its place without a gap.
            (true, false) if self.deeds.files.ends.is_empty() => self.files_clear(),
            _ => {}
        }
    }
    fn files_clear(&mut self) {
        self.deed_steps_mut().clear();
        self.deed_shown()
    }
    /// The line is about something else now. What has to be read and was not
    /// comes again.
    fn files_let_go(&mut self) {
        let unread = self.deeds.words > 0.;
        let work = &mut self.deeds.files;
        match work.on.take() {
            Some(On::Ended { number, failed, .. }) if failed && unread => {
                work.ends.push_front((number, 0.))
            }
            Some(On::Ended { number, .. }) => work.seen(number),
            Some(On::Halted(number)) if !unread => work.later.push(number),
            Some(On::Told(told)) if unread => work.told.push_front(told),
            _ => {}
        }
    }
    /// Ask has something to say, and does not wait.
    pub(super) fn files_give_way(&mut self) {
        if !self.deed_steps().files {
            return;
        }
        let shows = self.deed_steps().shows();
        self.files_let_go();
        self.deed_steps_mut().pass_on(false);
        if shows {
            self.files_clear()
        }
    }
    /// Say what has to be said next: a question before an end, and an end
    /// before a job that is held up.
    fn files_next(&mut self, t: f64) {
        let work = &self.deeds.files;
        let new = |j: &Job| waits(j) && !work.later.contains(&j.number);
        let ready = !work.ends.is_empty() || !work.told.is_empty();
        let has = ready || work.open().any(new);
        let apart = self.deed_place().is_none() && work.on.is_none() && work.since.is_some();
        if !has && !apart {
            return;
        }
        let front = self.files_in_front();
        self.files_pass_over(front, t);
        // What is still to be read stays.
        let steps = self.deed_steps();
        let work = &self.deeds.files;
        let mine = |end: &(u128, f64)| work.job(end.0).is_some_and(|j| j.own);
        let free = match &work.on {
            None | Some(On::Goes(_)) => true,
            Some(On::Ended { failed: false, .. }) => !steps.speaks(),
            // It has time, and comes again after this. Whoever has just asked
            // for something here wants to know what came of that.
            Some(On::Halted(_)) => work.ends.iter().any(mine),
            Some(On::Asks(_) | On::Ended { .. } | On::Told(_)) => false,
        };
        if !free || !self.files_may_speak() {
            return;
        }
        let work = &self.deeds.files;
        let here = |j: &&Job| (j.own || !front) && !work.later.contains(&j.number);
        let asks = |j: &&Job| !j.questions().is_empty();
        let next = |is: &dyn Fn(&&Job) -> bool| {
            let mut open = work.open().filter(here);
            open.find(|j| is(j)).map(|j| j.number)
        };
        if let Some(number) = next(&asks) {
            return self.files_ask(number);
        }
        if let Some((says, next)) = work.told.front().cloned() {
            self.deeds.files.told.pop_front();
            let end = End {
                says: says.clone(),
                next: next.clone(),
                face: Some(Face::Glyph(Glyph::File)),
                mark: At::Failed,
                key: None,
            };
            return self.files_say(end, On::Told((says, next)));
        }
        let ours = |end: &(u128, f64)| !front || work.job(end.0).is_none_or(|j| j.own);
        let mut ends = work.ends.iter();
        let mine = ends.position(|end| work.job(end.0).is_some_and(|j| j.own));
        if let Some(i) = mine.or_else(|| work.ends.iter().position(ours)) {
            let (number, since) = work.ends[i];
            let turned = |j: &Job| matches!(j.kind, Some(Kind::Undo | Kind::Redo));
            let ready = |j: &Job| turned(j) || work.way_back(j).is_some();
            if t >= since + TURNS || work.job(number).is_none_or(ready) {
                self.deeds.files.ends.remove(i);
                self.files_end(number)
            }
            return;
        }
        if let Some(number) = next(&|j| j.is_halted()) {
            return self.files_halted(number);
        }
        // Where there is no Notch there is no sign either, so the line in the
        // Side Notch says how far it is.
        let shown = work.since.is_some_and(|since| t >= since + QUIET);
        let goes = next(&|j| moves(j)).or_else(|| next(&|j| j.is_at_work()));
        if let Some(number) = goes.filter(|_| apart && shown) {
            self.files_goes(number, t)
        }
    }
    /// Leave out the ends that a window tells, and those that went well and
    /// are too old to be news.
    fn files_pass_over(&mut self, front: bool, t: f64) {
        let work = &mut self.deeds.files;
        let ends = std::mem::take(&mut work.ends);
        for (number, since) in ends {
            let Some(job) = work.job(number) else {
                continue;
            };
            let good = !job.has_trouble();
            let shown = front && !job.own && (good || t > since + READS);
            let old = if job.own { STALE } else { BACK as f64 };
            if shown || good && t > since + old {
                work.seen(number)
            } else {
                work.ends.push_back((number, since))
            }
        }
    }

    // ---- What the line says ----

    /// Have something said about files that no job says, once the line is
    /// free. It has to be read.
    pub fn files_tell(&mut self, told: Told) {
        self.deeds.files.told.push_back(told);
        self.deeds.files.ring()()
    }

    /// Have the line for something about files.
    fn files_take(&mut self) {
        self.files_let_go();
        let place = self.deeds.files.place.take();
        let to = place.or_else(|| self.deed_place());
        self.deed_ready_on(to);
        self.deed_steps_mut().pass_on(true)
    }
    fn files_ask(&mut self, number: u128) {
        let Some(asked) = self.deeds.files.job(number).map(Asked::of) else {
            return;
        };
        self.files_take();
        self.deeds.files.on = Some(On::Asks(asked));
        self.files_put()
    }
    /// The next of its questions.
    fn files_put(&mut self) {
        let work = &self.deeds.files;
        let Some(On::Asks(asked)) = &work.on else {
            return;
        };
        let group = &asked.groups[asked.at];
        let (q, many) = (&asked.all[group.first], group.ids.len());
        let answers = group.replies.iter().map(|reply| Answer {
            name: says::answer(q, many, *reply),
            face: Some(Face::Glyph(sign_for(*reply, &q.clash))),
        });
        let (says, answers) = (says::asks(q, many), answers.collect::<Vec<_>>());
        let names: Vec<_> = answers.iter().map(|a| a.name.as_str()).collect();
        let said = format!("{says}. {}. {}", names.join(", "), self.way_in());
        let face = work.job(asked.number).map(|j| Face::Glyph(sign_of(j)));
        self.deeds.words = WAITS;
        let steps = self.deed_steps_mut();
        steps.ask(says, face, Ask::Which(answers), Instant::now(), 0.);
        self.deed_shown();
        self.announce_as(&said, Say::Ask)
    }
    /// How far a job is, with the others beside it.
    fn files_goes(&mut self, number: u128, t: f64) {
        let step = |job: &Job, far| Step {
            says: says::plain(words::doing(job)),
            face: Some(Face::Glyph(sign_of(job))),
            mark: At::Doing,
            far,
        };
        let work = &self.deeds.files;
        let new = !matches!(work.on, Some(On::Goes(n)) if n == number);
        let Some(job) = work.job(number) else {
            return;
        };
        let job = step(job, words::how_far(job, t));
        let beside = work.open().filter(|j| j.number != number);
        let beside = beside.map(|j| step(j, says::beside(j, t)));
        let beside: Vec<_> = beside.collect();
        if new {
            self.files_take();
            self.deeds.files.on = Some(On::Goes(number));
            self.deeds.words = match self.deed_home() {
                Some(_) => LOOKS,
                None => f64::INFINITY,
            }
        }
        let before = self.deed_steps().listed();
        self.deed_steps_mut().job(job, beside);
        let listed = self.deed_steps().listed();
        if new || listed != before {
            self.deed_shown()
        }
        if new && listed > 0 {
            self.deed_state(State::Steps)
        }
        if self.deed_beside().is_some() {
            self.sync_side()
        }
        self.deed_dirty()
    }
    fn files_halted(&mut self, number: u128) {
        let Some(job) = self.deeds.files.job(number) else {
            return;
        };
        let end = End {
            says: says::plain(words::doing(job)),
            next: words::how_far(job, now()),
            face: Some(Face::Glyph(sign_of(job))),
            mark: At::Failed,
            key: Some(Key::Offer(words::AGAIN.into())),
        };
        self.files_say(end, On::Halted(number))
    }
    fn files_end(&mut self, number: u128) {
        let work = &self.deeds.files;
        let Some(job) = work.job(number) else { return };
        let Stands::Over(over) = &job.state else {
            return;
        };
        let (mark, turn) = (mark_of(job, over), work.way_back(job));
        let (show, next) = match word_of(job, over) {
            Some((path, what)) => (Some(path.to_owned()), what),
            None => (None, String::new()),
        };
        let failed = mark == At::Failed;
        // What was in the bin is told by the place it had before that.
        let there = !matches!(job.kind, Some(Kind::EmptyBin | Kind::Restore));
        let key = match (&turn, &show) {
            (Some(_), _) => Some(Key::Undo),
            (None, Some(_)) if failed && there => Some(Key::Offer(words::SEE.into())),
            _ => None,
        };
        let end = End {
            // Why nothing was changed stands beside the file.
            says: match over {
                Over::Refused(_) if !next.is_empty() => words::nothing(job),
                _ => says::plain(words::over(job)),
            },
            next,
            face: Some(Face::Glyph(sign_of(job))),
            mark,
            key,
        };
        let on = On::Ended {
            number,
            failed,
            turn,
            show,
        };
        self.files_say(end, on)
    }
    fn files_say(&mut self, end: End, on: On) {
        self.files_take();
        self.deeds.files.on = Some(on);
        let back = if end.key.is_some() { BACK } else { 0. };
        let good = end.mark == At::Seen;
        self.deeds.words = match &end.key {
            Some(Key::Offer(_)) => BACK as f64,
            _ if good && end.next.is_empty() => TOLD,
            _ => island::notice::seconds(&format!("{} {}", end.says, end.next)) + 1.,
        };
        self.deed_steps_mut().end(end, Instant::now(), back);
        self.deed_shown();
        let said = self.deed_said();
        self.announce_as(&said, Say::End(good))
    }
    /// Seconds go by for a question. True when it has gone behind the sign.
    pub(super) fn files_waited(&mut self, dt: f64, seen: bool, over: bool) -> bool {
        let was = std::mem::replace(&mut self.deeds.files.held, over);
        if over || was {
            self.deeds.words = WAITS
        } else if seen {
            self.deeds.words -= dt
        }
        let gone = self.deeds.words <= 0.;
        if gone {
            self.files_later()
        }
        gone
    }
    /// Nothing but the time takes the question away, and not under the
    /// pointer.
    pub(super) fn files_question_due(&self) -> Option<f64> {
        (!self.deeds.files.held).then_some(self.deeds.words.max(0.) + 0.05)
    }

    // ---- What the person chooses ----

    /// The sign was pressed on the Notch of this display: say what it stands
    /// for, what needs the person first.
    pub(super) fn files_open(&mut self) {
        if !self.files_may_speak() {
            return;
        }
        let (s, t) = (self.notch_at, now());
        let work = &self.deeds.files;
        let first = |is: fn(&Job) -> bool| work.open().find(|j| is(j)).map(|j| j.number);
        let asks = first(|j| !j.questions().is_empty());
        let goes = first(moves).or_else(|| first(Job::is_at_work));
        let halted = first(waits);
        if self.deed_home() != Some(s) && self.deed_steps().shows() {
            self.files_let_go();
            self.files_clear()
        }
        let work = &mut self.deeds.files;
        work.place = Some(s);
        work.later
            .retain(|n| Some(*n) != asks && Some(*n) != halted);
        match (asks, halted, goes) {
            (Some(number), ..) => self.files_ask(number),
            (_, Some(number), _) => self.files_halted(number),
            (.., Some(number)) => self.files_goes(number, t),
            _ => self.deeds.files.place = None,
        }
    }
    pub(super) fn files_press(&mut self, k: Control) {
        match k {
            Control::Answer(i) if self.deed_steps().settled() => self.files_answer(i),
            Control::Dismiss => self.files_later(),
            Control::StopRun => {
                let work = &mut self.deeds.files;
                if let (Some(On::Goes(number)), Some(jobs)) = (&work.on, &mut work.jobs) {
                    let number = *number;
                    jobs.cancel(number);
                    self.files_goes(number, now())
                }
            }
            Control::Undo | Control::Offer => self.files_key(),
            _ => {}
        }
    }
    /// What stands at the end of a line that says how a job came out.
    fn files_key(&mut self) {
        let work = &mut self.deeds.files;
        let show = match (work.on.take(), &mut work.jobs) {
            (
                Some(On::Ended {
                    number, turn, show, ..
                }),
                Some(jobs),
            ) => {
                jobs.seen(number);
                match &turn {
                    Some(turn) => {
                        jobs.turn(turn);
                        None
                    }
                    None => show,
                }
            }
            (Some(On::Halted(number)), Some(jobs)) => {
                jobs.again(number);
                work.later.push(number);
                work.tried = Some(number);
                None
            }
            (on, _) => {
                work.on = on;
                return;
            }
        };
        self.files_clear();
        if let Some(path) = show {
            self.show_in_folder(&path);
        }
    }
    /// One of the answers. They go to the engine together, once the last
    /// question has its own.
    pub(super) fn files_answer(&mut self, i: usize) {
        let work = &mut self.deeds.files;
        let (Some(On::Asks(asked)), Some(jobs)) = (&mut work.on, &mut work.jobs) else {
            return;
        };
        let job = jobs.board.job(asked.number);
        if job.is_none_or(|j| j.questions() != asked.all) {
            // The job was over in the very moment, or asks something else.
            work.on = None;
            return self.files_clear();
        }
        let group = &asked.groups[asked.at];
        let Some(reply) = group.replies.get(i).copied() else {
            return;
        };
        asked.given.extend(group.ids.iter().map(|id| (*id, reply)));
        asked.at += 1;
        if asked.at < asked.groups.len() {
            return self.files_put();
        }
        jobs.answer(asked.number, std::mem::take(&mut asked.given));
        work.on = None;
        self.files_clear()
    }
    /// Not now. The question goes behind the sign, and what was answered
    /// already is not asked again.
    pub(super) fn files_later(&mut self) {
        let work = &mut self.deeds.files;
        match (work.on.take(), &mut work.jobs) {
            (Some(On::Asks(asked)), Some(jobs)) => {
                work.later.push(asked.number);
                if !asked.given.is_empty() {
                    jobs.answer(asked.number, asked.given)
                }
            }
            (Some(On::Goes(_)), _) => {}
            (on, _) => {
                work.on = on;
                return;
            }
        }
        self.files_clear()
    }
}
fn jobs_are_over(work: &Work) -> bool {
    work.open().next().is_none()
}

#[cfg(test)]
mod tests;
