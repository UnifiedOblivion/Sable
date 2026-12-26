//! What a job that changes files says of itself, for whoever shows it: the
//! windows of Files and the Notch. What it is about, where it stands, how far
//! and how fast it goes, what it asks, how it ended, and what can be taken
//! back. Nothing here draws.
//!
//! Every change to a file is asked for here, and is made by the one worker
//! behind `fileops`. No other file of Sable knows the messages that go to and
//! fro, so what changes in the engine changes here.
//!
//! [`Jobs`] is made on the thread that shows them. What the worker says is
//! kept until that thread calls [`Jobs::take_up`], which it does when it was
//! rung. A process at rest has one thread asleep for this and no worker.
use fileops::{
    client::Client,
    engine::Past,
    guard::{Guard, Will},
    job as talked, names,
    sys::{Holder, Sys, VolumeId},
    talk::*,
    work,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

mod ear;
mod pace;
#[cfg(test)]
pub mod room;
mod sum;
#[cfg(test)]
mod tests;
pub mod words;
pub use ear::{ring, Ear};
pub use fileops::{
    job::{Answer, Clash, End, Ended, JobId, Kind, Note, Trouble},
    names::Name,
    plan::{Ask, Question},
    talk::Report,
};
use pace::Pace;
use sum::Sum;

/// So many jobs that are over and were shown are still known by their number:
/// the worker may tell of one twice.
const KNOWN: usize = 64;

/// What a job was asked for with, as far as it is known here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// The first of the files. Empty while nobody has said it: a job that
    /// another process has asked for tells its files when it asks or begins.
    pub first: PathBuf,
    /// How many were named. What lies in a folder is not counted.
    pub count: usize,
    /// The folder they go to.
    pub to: Option<PathBuf>,
    /// The job that is taken back, or done again.
    pub of: Option<JobId>,
}
/// The same for two paths that lead to one file: the worker answers in the
/// letters of the disk, whichever it was asked with.
pub fn key(path: &Path) -> Vec<u16> {
    // Other programs and people also write a path the other way.
    let mut wide = names::wide(names::plain(path).as_os_str());
    let slashes = wide.iter_mut().filter(|u| **u == u16::from(b'/'));
    slashes.for_each(|u| *u = u16::from(b'\\'));
    names::fold(&wide)
}
impl About {
    /// As the engine says it, and that is the last word: it knows what had
    /// been where the bin has only a number for a name.
    fn know(&mut self, about: talked::About) {
        // Before the plan is made there may be nothing to say.
        if about.count > 0 {
            (self.first, self.count) = (about.first, about.count as usize);
            self.to = about.to
        }
    }
}
impl From<talked::About> for About {
    fn from(about: talked::About) -> Self {
        Self {
            first: about.first,
            count: about.count as usize,
            to: about.to,
            of: None,
        }
    }
}
/// How far it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Far {
    pub items: u32,
    pub all_items: u32,
    pub bytes: u64,
    pub all_bytes: u64,
    /// What was written is read back, before the files it came from go.
    pub checking: bool,
}
/// Where a job stands.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// It was asked for. Its files are looked at, and nothing is changed.
    Looks,
    /// Another job uses the same files. This one comes after it.
    Waits,
    /// Windows does something for the job with this number, and this one comes
    /// after it. Without a number it is some other part of Sable.
    WaitsForWindows(Option<u128>),
    /// Somebody has to decide. While `Job::begun` is false nothing at all was
    /// changed, and otherwise all else is done and only these wait.
    Asks(Vec<Question>),
    Works(Far),
    /// It stays on record and goes on when its drive is back, or when the
    /// journal can be written again. [`Jobs::again`] tries it at once.
    Halted(Trouble),
    /// Sable is being replaced, or the user signs out. It stops at the next
    /// safe place, and the next worker goes on with it.
    Leaves,
    /// It is on record, and there is nobody who could go on with it.
    /// [`Jobs::again`] looks for somebody.
    Alone,
    Over(Over),
}
/// How it came to its end.
#[derive(Clone, Debug, PartialEq)]
pub enum Over {
    /// Settled. What did not simply go well stands in `rest` of the report.
    Done(Report),
    /// Nothing was changed, and why.
    Refused(Vec<(PathBuf, Trouble)>),
    /// Ended by the user before it began. Nothing was changed.
    Dropped,
    /// There is nobody who changes files, and it had not begun, so it is
    /// forgotten. The number is Windows'.
    Nobody(u32),
}
pub struct Job {
    pub number: u128,
    /// It was asked for by this process.
    pub own: bool,
    /// Not known yet of a job of another process.
    pub kind: Option<Kind>,
    pub about: About,
    pub state: State,
    /// It is on record, and comes to its end whatever happens.
    pub begun: bool,
    /// The user has ended it, and it is not over yet.
    pub stopping: bool,
    /// Said about files when it began: a link, a name of the internet.
    pub told: Vec<(PathBuf, Note)>,
    /// Its files are shortcuts that were written just now. To bring them to
    /// their place is a move, but nobody has moved anything.
    pub links: bool,
    round: u64,
    pace: Pace,
    /// Something was done since it began to wait.
    passed: bool,
    /// All that was named lies on one drive, as far as the paths say it.
    together: bool,
    /// It writes files, and does not only give them another name or place.
    writes: bool,
    /// What its report comes to, once it is over.
    sum: Sum,
}
impl Job {
    fn new(number: u128) -> Self {
        Self {
            number,
            own: false,
            kind: None,
            about: About::default(),
            state: State::Looks,
            begun: false,
            stopping: false,
            told: vec![],
            links: false,
            round: 0,
            pace: Pace::default(),
            passed: false,
            together: false,
            writes: false,
            sum: Sum::default(),
        }
    }
    fn add_up(&mut self) {
        if let State::Over(Over::Done(report)) = &self.state {
            self.sum = Sum::of(report)
        }
    }
    pub fn is_over(&self) -> bool {
        matches!(self.state, State::Over(_))
    }
    /// It takes another job back, or does it again.
    pub fn is_turn(&self) -> bool {
        matches!(self.kind, Some(Kind::Undo | Kind::Redo))
    }
    /// Something goes on just now, or is about to by itself.
    pub fn is_at_work(&self) -> bool {
        matches!(
            self.state,
            State::Looks
                | State::Waits
                | State::WaitsForWindows(_)
                | State::Works(_)
                | State::Leaves
        )
    }
    /// One that leaves has said so, and somebody sees to it.
    fn is_others_at_work(&self) -> bool {
        !self.own && self.begun && self.is_at_work() && self.state != State::Leaves
    }
    /// It stays as it is until somebody says that it should go on.
    pub fn is_halted(&self) -> bool {
        matches!(self.state, State::Halted(_) | State::Alone)
    }
    pub fn questions(&self) -> &[Question] {
        match &self.state {
            State::Asks(all) => all,
            _ => &[],
        }
    }
    /// From nought to one, and never less than before. None while nobody
    /// knows how much there is to do.
    pub fn share(&self) -> Option<f32> {
        match self.state {
            State::Works(_) => self.pace.share(),
            _ => None,
        }
    }
    /// Bytes a second. None where nothing is written, or not for long enough
    /// to say.
    pub fn speed(&self, now: f64) -> Option<f64> {
        match self.state {
            State::Works(far) if far.all_bytes > 0 && !far.checking => self.pace.speed(now),
            _ => None,
        }
    }
    /// Seconds that are left, by how fast it was until now.
    pub fn left(&self, now: f64) -> Option<f64> {
        match self.state {
            State::Works(_) => self.pace.left(now),
            _ => None,
        }
    }
    /// The user has to hear how it ended.
    pub fn has_trouble(&self) -> bool {
        match &self.state {
            State::Over(Over::Done(_)) => self.told().next().is_some(),
            State::Over(Over::Refused(_) | Over::Nobody(_)) => true,
            _ => self.is_halted(),
        }
    }
    /// The files of its report that somebody has to hear of, each with its
    /// place there.
    pub fn told(&self) -> impl Iterator<Item = (usize, &(PathBuf, Ended))> {
        let report = match &self.state {
            State::Over(Over::Done(report)) => Some(report),
            _ => None,
        };
        let all = report.into_iter().flat_map(|r| r.rest.iter().enumerate());
        all.filter(|(i, r)| is_told(&r.1) && !self.sum.only_stays(*i))
    }
    /// What somebody else has asked to be moved. It is known only where that is
    /// one file or folder: of more the engine tells the first.
    pub fn moved_one(&self) -> Option<Ask> {
        let is = !self.own && self.kind == Some(Kind::Move) && self.about.count == 1;
        let to = self.about.to.clone().filter(|_| is)?;
        Some(Ask::Move(vec![self.about.first.clone()], to))
    }
    /// The files that were not done, whyever that is.
    pub fn not_done(&self) -> impl Iterator<Item = &Path> {
        let report = match &self.state {
            State::Over(Over::Done(report)) => Some(report),
            _ => None,
        };
        let all = report.into_iter().flat_map(|r| &r.rest);
        all.filter(|r| r.1.end != End::Done).map(|r| &*r.0)
    }
}

/// Something was not done with a file, or was done with a word to be said
/// about it. What the user left out or ended is none of that, nor is a name
/// with a number: the file stands there, and is chosen. One that came out of
/// the bin to another folder has to be found first.
fn is_told(e: &Ended) -> bool {
    let word = |n: &Note| !matches!(n, Note::Named(_));
    matches!(e.end, End::Failed(_)) || e.notes.iter().any(word)
}
/// The worker tells of this one until somebody says that it was seen.
fn is_kept(report: &Report) -> bool {
    !report.rest.iter().all(|r| r.1.well())
}

/// A step back, or forward again.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// Do it again, after it was taken back.
    pub redo: bool,
    pub id: JobId,
    /// What the job did.
    pub kind: Kind,
    pub first: PathBuf,
    pub count: usize,
}
impl Turn {
    fn of(past: &Past) -> Self {
        Self {
            redo: past.undone,
            id: past.id,
            kind: past.kind,
            first: past.what.clone(),
            count: past.count as usize,
        }
    }
}
/// What is new, for whoever shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// This job looks different now, or is a new one.
    Job(u128),
    /// It has had its last word. [`Jobs::seen`] when the user was shown it.
    Over(u128),
    /// What can be taken back is another thing now.
    Turns,
    /// Somebody asked for a step back, or forward, and there is none.
    NoTurn { redo: bool },
    /// The programs that have a file open, by the number of the question.
    /// None when nobody could say.
    Holders(u128, Option<Vec<(u32, String)>>),
    /// The jobs that have to end before a drive can go.
    OnDrive(u128, Vec<u128>),
    /// Files that a damaged journal still named. [`Jobs::seen_lost`].
    Lost(Vec<PathBuf>),
    /// So many jobs were begun by another version of Sable, and only that one
    /// can bring them to their end. [`Jobs::seen_lost`].
    Strange(u32),
    /// Whether the list of drives that are never changed can be read. When
    /// not, nothing at all is changed before the user has said it once more
    /// with [`Jobs::never`].
    Drives { known: bool },
    /// Jobs that had begun go on later: Sable is being replaced, or the user
    /// signs out.
    Leaving,
}
/// A question that is no job.
enum Small {
    Past,
    Holders,
    OnDrive,
}
/// All that is known of the jobs. No thread, no pipe and no clock is in here.
#[derive(Default)]
pub struct Board {
    /// The oldest first.
    pub jobs: Vec<Job>,
    past: Option<Vec<Past>>,
    small: HashMap<u128, Small>,
    /// Steps back and forward that wait for the one before.
    wishes: VecDeque<bool>,
    known: VecDeque<u128>,
    /// What can be taken back has to be asked for once more.
    stale: bool,
    /// Open jobs of other processes, since a worker has let this one in. It
    /// names all that are open and those that nobody was told of. What it does
    /// not name has ended meanwhile.
    unnamed: Vec<u128>,
    /// It has named all of them.
    is_told: bool,
}
impl Board {
    pub fn job(&self, number: u128) -> Option<&Job> {
        self.jobs.iter().find(|j| j.number == number)
    }
    fn job_mut(&mut self, number: u128) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.number == number)
    }
    /// What the first of its files is called, before the worker has said it.
    pub fn is_about(&mut self, number: u128, first: PathBuf) {
        if let Some(job) = self.job_mut(number) {
            job.about.first = first
        }
    }
    /// It brings shortcuts that were written for it.
    pub fn has_links(&mut self, number: u128) {
        if let Some(job) = self.job_mut(number) {
            job.links = true
        }
    }
    /// Jobs that are over, and it is not so any more: what was done has been
    /// taken back since, or done again, here or by another process. None while
    /// the worker is asked what can be taken back, for what is known of that
    /// may be from before the job.
    pub fn turned_since(&self) -> Vec<u128> {
        if !self.is_fresh() {
            return vec![];
        }
        let turned = |j: &&Job| {
            // Which one it is about, and whether it says that this is undone.
            let (id, undone) = match (&j.state, j.about.of) {
                // It was refused, and has worked after all.
                (State::Over(Over::Refused(_)), Some(of)) => (of, j.kind != Some(Kind::Undo)),
                // What went wrong is still to be read.
                _ if j.has_trouble() => return false,
                (State::Over(Over::Done(report)), _) if !j.is_turn() => (report.id, false),
                (State::Over(Over::Done(_)), Some(of)) if j.sum.whole => {
                    (of, j.kind == Some(Kind::Undo))
                }
                _ => return false,
            };
            let mut past = self.past.iter().flatten();
            past.any(|p| p.id == id && p.undone != undone)
        };
        let jobs = self.jobs.iter().filter(turned);
        jobs.map(|j| j.number).collect()
    }
    /// Nobody waits for a newer word on what can be taken back.
    fn is_fresh(&self) -> bool {
        let asked = |s: &Small| matches!(s, Small::Past);
        !self.stale && !self.small.values().any(asked)
    }
    /// Whether a job of before is taken back now. None while that is asked, or
    /// where it is not known any more.
    pub fn stands_undone(&self, id: JobId) -> Option<bool> {
        let mut past = self.past.iter().flatten().filter(|_| self.is_fresh());
        past.find(|p| p.id == id).map(|p| p.undone)
    }
    /// It was taken back, as far as that is known.
    pub fn is_undone(&self, id: JobId) -> bool {
        let mut past = self.past.iter().flatten();
        past.any(|p| p.id == id && p.undone)
    }
    /// Jobs of other processes that a worker is thought to be at. It is on
    /// nobody here to see that they go on, should that worker die.
    pub fn others_at_work(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| j.is_others_at_work())
    }
    /// There is no worker, and nobody starts another one.
    pub fn is_left(&mut self) {
        let jobs = self.jobs.iter_mut().filter(|j| j.is_others_at_work());
        jobs.for_each(|j| j.state = State::Alone)
    }
    /// Jobs that wait for an answer, the oldest first.
    pub fn asking(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| !j.questions().is_empty())
    }
    fn asked(&mut self, number: u128, kind: Kind, about: About, together: bool) {
        self.jobs.push(Job {
            own: true,
            kind: Some(kind),
            about,
            together,
            ..Job::new(number)
        })
    }
    /// The step that Undo takes, or Redo. As far as it is known: another
    /// process may have changed something since.
    pub fn turn(&self, redo: bool) -> Option<Turn> {
        let past = self.past.as_ref()?;
        let next = if redo {
            // The one that was taken back last. Whatever was done since ends
            // the row.
            past.iter().take_while(|p| p.undone).last()
        } else {
            past.iter().find(|p| p.can && !p.undone)
        };
        next.filter(|p| p.can).map(Turn::of)
    }
    /// The step that takes back this very job, once it is over: of one that
    /// was a step back itself the step forward.
    pub fn turn_of(&self, job: &Job) -> Option<Turn> {
        let State::Over(Over::Done(report)) = &job.state else {
            return None;
        };
        let id = match job.kind {
            Some(Kind::Undo | Kind::Redo) => job.about.of?,
            _ => report.id,
        };
        let mut past = self.past.iter().flatten();
        past.find(|p| p.id == id && p.can).map(Turn::of)
    }
    /// What a job of before did, as far as it can still be taken back.
    pub fn did(&self, id: JobId) -> Option<Kind> {
        let mut past = self.past.iter().flatten();
        past.find(|p| p.id == id).map(|p| p.kind)
    }
    /// A step back would take back something older than what is being done, by
    /// this process or another one. A job that began and waits is half done,
    /// and counts until something newer is done.
    fn is_busy(&self) -> bool {
        // Steps of our own wait for each other.
        let turns = |j: &Job| j.own && j.is_turn();
        let waits = |j: &Job| j.begun && !j.is_over() && !j.passed;
        let mut jobs = self.jobs.iter().filter(|j| !turns(j));
        jobs.any(|j| j.is_at_work() || waits(j))
    }
    fn forget(&mut self, number: u128) {
        let there = self.jobs.len();
        self.jobs.retain(|j| j.number != number);
        if self.jobs.len() < there {
            self.known.push_back(number);
            if self.known.len() > KNOWN {
                self.known.pop_front();
            }
        }
    }
    /// Take in one thing the worker has said.
    pub fn hear(&mut self, number: u128, hear: Hear, now: f64) -> Option<Said> {
        if let Some(small) = self.small.remove(&number) {
            return self.answered(number, small, hear);
        }
        // What nobody asked for by a number.
        match hear {
            Hear::Lost(files) => return Some(Said::Lost(files)),
            Hear::Strange(count) => return Some(Said::Strange(count)),
            Hear::Never(_, known) => return Some(Said::Drives { known }),
            Hear::Leaving => {
                let begun = |j: &&mut Job| j.begun && j.is_at_work();
                for job in self.jobs.iter_mut().filter(begun) {
                    job.state = State::Leaves
                }
                // This one names no job any more. The next one does.
                self.unnamed.clear();
                return Some(Said::Leaving);
            }
            Hear::Hello(_) => {
                let open = |j: &&Job| !j.own && j.begun && !j.is_over();
                self.unnamed = self.jobs.iter().filter(open).map(|j| j.number).collect();
                // An answer comes after all of them were named. One that is
                // here already is from the last worker.
                self.is_told = false;
                self.stale |= !self.unnamed.is_empty();
                return None;
            }
            Hear::Past(_) | Hear::Holders(_) | Hear::OnDrive(_) => return None,
            _ => {}
        }
        self.unnamed.retain(|n| *n != number);
        if self.known.contains(&number) {
            return None;
        }
        let there = self.job(number).is_some();
        if !there {
            // A job of somebody else that never began is nobody's business.
            let nothing = matches!(
                hear,
                Hear::Dropped | Hear::Refused(_) | Hear::NoWorker(_) | Hear::Unknown
            );
            if nothing {
                return None;
            }
            self.jobs.push(Job::new(number))
        }
        let job = self.job_mut(number)?;
        if job.is_over() {
            return None;
        }
        if job.begun && hear == Hear::Dropped {
            // It is on record no more. Nobody can say how it ended.
            self.forget(number);
            return Some(Said::Over(number));
        }
        job.state = match hear {
            Hear::Queued => State::Waits,
            Hear::Waits(behind) => State::WaitsForWindows(behind),
            Hear::Asked(round, questions, begun) => {
                if job.about.count == 0 {
                    let first = questions.first().map(|q| q.from.clone());
                    job.about.first = first.unwrap_or_default()
                }
                (job.round, job.begun) = (round, begun);
                State::Asks(questions)
            }
            Hear::Begun(_, kind, about, told) => {
                (job.begun, job.kind, job.told) = (true, Some(kind), told);
                job.about.know(about);
                // One that was begun before may already have said more.
                match &job.state {
                    State::Works(far) => State::Works(*far),
                    _ => State::Works(Far::default()),
                }
            }
            Hear::Progress(p, about) => {
                job.about.know(about);
                let far = Far {
                    items: p.items,
                    all_items: p.all_items,
                    bytes: p.bytes,
                    all_bytes: p.all_bytes,
                    checking: p.checking,
                };
                job.pace.take(&far, now);
                job.begun = true;
                job.writes |= p.all_bytes > 0;
                State::Works(far)
            }
            Hear::Halted(why) => {
                job.begun = true;
                State::Halted(why)
            }
            Hear::Ended(report) => {
                job.kind = job.kind.or(Some(report.kind));
                State::Over(Over::Done(report))
            }
            Hear::Refused(why) => State::Over(Over::Refused(why)),
            Hear::Dropped => State::Over(Over::Dropped),
            Hear::NoWorker(_) if job.begun => State::Alone,
            Hear::NoWorker(code) => State::Over(Over::Nobody(code)),
            // It is older than this program, and cannot do what was asked.
            Hear::Unknown => State::Over(Over::Nobody(0)),
            Hear::Hello(_)
            | Hear::Leaving
            | Hear::Lost(_)
            | Hear::Strange(_)
            | Hear::Never(..)
            | Hear::Past(_)
            | Hear::Holders(_)
            | Hear::OnDrive(_) => return None,
        };
        if !job.is_over() {
            return Some(Said::Job(number));
        }
        job.stopping = false;
        job.add_up();
        let (turned, done) = (
            job.is_turn(),
            matches!(job.state, State::Over(Over::Done(_))),
        );
        if turned && !done {
            // Whoever pressed three times has not seen what became of this
            // one, and the next is about something else.
            self.wishes.clear()
        } else if !turned && done {
            let before = self.jobs.iter_mut().take_while(|j| j.number != number);
            before.for_each(|j| j.passed |= !j.is_at_work())
        }
        self.stale = true;
        Some(Said::Over(number))
    }
    fn answered(&mut self, number: u128, small: Small, hear: Hear) -> Option<Said> {
        match (small, hear) {
            (Small::Past, Hear::Past(all)) => {
                self.past = Some(all);
                self.is_told = true;
                Some(Said::Turns)
            }
            (Small::Past, _) => {
                self.wishes.clear();
                None
            }
            (Small::Holders, Hear::Holders(who)) => {
                let who = who.into_iter().map(|h: Holder| (h.process, h.name));
                Some(Said::Holders(number, Some(who.collect())))
            }
            (Small::Holders, _) => Some(Said::Holders(number, None)),
            (Small::OnDrive, Hear::OnDrive(jobs)) => Some(Said::OnDrive(number, jobs)),
            (Small::OnDrive, _) => Some(Said::OnDrive(number, vec![])),
        }
    }
    /// The next step that somebody wished for, once nothing is under way.
    fn next_wish(&mut self) -> Option<(bool, Option<Turn>)> {
        let turning = |j: &Job| j.own && j.is_at_work();
        if self.jobs.iter().any(turning) {
            return None;
        }
        let redo = self.wishes.pop_front()?;
        Some((redo, self.turn(redo)))
    }
}

type Inbox = Arc<Mutex<VecDeque<(u128, Hear)>>>;
fn all_of(inbox: &Inbox) -> VecDeque<(u128, Hear)> {
    let mut inbox = inbox.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut *inbox)
}
/// The jobs, and the way to the worker. One for each process that asks for
/// changes or shows them.
pub struct Jobs {
    client: Arc<Client>,
    inbox: Inbox,
    home: PathBuf,
    pub board: Board,
}
impl Jobs {
    /// For the program itself. `data` is Sable's own folder.
    pub fn of_sable(data: &Path, ring: impl Fn() + Send + Sync + 'static) -> Self {
        Self::new(&work::home(data), crate::files_work::start, ring)
    }
    /// `home` is the folder with the journal, and `start` starts a worker.
    /// `ring` is called on another thread whenever there is something to take
    /// up. It has to be quick.
    pub fn new(
        home: &Path,
        start: impl Fn() -> io::Result<()> + Send + Sync + 'static,
        ring: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let inbox = Inbox::default();
        let into = inbox.clone();
        let heard = move |number, hear| {
            let mut inbox = into.lock().unwrap_or_else(PoisonError::into_inner);
            inbox.push_back((number, hear));
            // Whoever was rung takes up everything there is by then.
            if inbox.len() == 1 {
                ring()
            }
        };
        Self {
            client: Arc::new(Client::new(home, start, heard)),
            inbox,
            home: home.into(),
            board: Board::default(),
        }
    }
    /// The folder with the journal.
    pub fn home(&self) -> &Path {
        &self.home
    }
    /// A worker has started for somebody, as an [`Ear`] says: hear what it
    /// tells everybody from now on.
    pub fn join(&self) {
        self.client.resume()
    }
    /// Find out whether there is a worker, on a thread of its own. What it had
    /// begun is on record when it dies, and nobody goes on with that before
    /// there is another one.
    pub fn is_worked(&self, said: impl FnOnce(bool) + Send + 'static) {
        let home = self.home.clone();
        let look = move || {
            #[cfg(not(test))]
            let guard = Some(Guard::owner(vec![]));
            #[cfg(test)]
            let guard = Guard::only(home.parent().unwrap()).ok();
            // Whoever has the lock is the worker. One that is just starting
            // comes back for it.
            let lock = guard.and_then(|g| work::lock(&fileops::Real::new(g), &home));
            said(lock.is_none())
        };
        let _ = std::thread::Builder::new()
            .name("files-worker".into())
            .spawn(look);
    }
    /// Hear of what was before, when the first who shows it has just come.
    /// Reads one file, on a thread of its own, and starts a worker only when
    /// something is open or was told to nobody.
    pub fn look(&self) {
        let (client, home) = (self.client.clone(), self.home.clone());
        let look = move || {
            if fileops::journal::has_news(&home) {
                client.resume()
            }
        };
        let _ = std::thread::Builder::new()
            .name("files-jobs".into())
            .spawn(look);
    }
    /// Take up what the worker has said since the last time.
    pub fn take_up(&mut self, now: f64) -> Vec<Said> {
        let mut out = vec![];
        for (number, hear) in all_of(&self.inbox) {
            if let Hear::Ended(report) = &hear {
                // It was shown here, and is told once more.
                if self.board.known.contains(&number) && is_kept(report) {
                    self.client.seen(report.id)
                }
            }
            let said = self.board.hear(number, hear, now);
            // Only the last of many steps of one job is worth a look.
            if said.is_some() && out.last() == said.as_ref() {
                continue;
            }
            if said == Some(Said::Turns) {
                self.go_on(&mut out)
            }
            out.extend(said)
        }
        if std::mem::take(&mut self.board.is_told) {
            // The engine has no question about a job. To end one that is over
            // is answered with how it ended, and changes nothing.
            for number in std::mem::take(&mut self.board.unnamed) {
                self.client.cancel(number)
            }
        }
        if std::mem::take(&mut self.board.stale) {
            self.ask_past()
        }
        out
    }
    fn go_on(&mut self, out: &mut Vec<Said>) {
        match self.board.next_wish() {
            Some((_, Some(turn))) => {
                self.turn(&turn);
            }
            Some((redo, None)) => {
                self.board.wishes.clear();
                out.push(Said::NoTurn { redo })
            }
            None => {}
        }
    }
    fn ask_past(&mut self) {
        let asked = |s: &Small| matches!(s, Small::Past);
        // An answer that is under way may be from before.
        self.board.small.retain(|_, s| !asked(s));
        let number = self.client.past();
        self.board.small.insert(number, Small::Past);
    }

    // --- what can be asked for -------------------------------------------

    /// A change. It is known by the number from here on.
    pub fn ask(&mut self, ask: Ask) -> u128 {
        let kind = match &ask {
            Ask::Copy(..) => Kind::Copy,
            Ask::Move(..) => Kind::Move,
            Ask::Rename(_) => Kind::Rename,
            Ask::NewFolder(..) => Kind::NewFolder,
            Ask::Recycle(_) => Kind::Recycle,
            Ask::Delete(_) => Kind::Delete,
            Ask::Restore(_) => Kind::Restore,
            Ask::EmptyBin(_) => Kind::EmptyBin,
        };
        let together = match &ask {
            Ask::Copy(from, ..) | Ask::Move(from, _) => {
                let drive =
                    |p: &PathBuf| p.components().next().map(|c| key(c.as_os_str().as_ref()));
                from.windows(2).all(|w| drive(&w[0]) == drive(&w[1]))
            }
            _ => false,
        };
        let about = talked::About::of(&ask).into();
        let number = self.client.ask(ask);
        self.board.asked(number, kind, about, together);
        number
    }
    /// Answers to what a job asks, by the number of each question. What is
    /// left out is asked again.
    pub fn answer(&mut self, number: u128, answers: Vec<(u32, Answer)>) {
        let Some(job) = self.board.job_mut(number) else {
            return;
        };
        if matches!(job.state, State::Asks(_)) {
            job.state = State::Looks;
            self.client.answer(number, job.round, answers)
        }
    }
    /// End a job, or take back the wish for it. Files that are done stay done,
    /// and it is over only when it says so.
    pub fn cancel(&mut self, number: u128) {
        if let Some(job) = self.board.job_mut(number).filter(|j| !j.is_over()) {
            job.stopping = true;
            self.client.cancel(number)
        }
    }
    /// Somebody has pressed "Try again" for this job. It goes on whatever it
    /// waits for, also when its drive fails for one file after the other.
    pub fn again(&self, number: u128) {
        self.client.again(number)
    }
    /// Windows has told of a drive. A job that waits for one is tried at once,
    /// without anybody having to say so. Costs nothing where none waits.
    pub fn a_drive_came(&self) {
        let waits = |j: &Job| j.state == State::Halted(Trouble::Gone) && !j.stopping;
        if self.board.jobs.iter().any(waits) {
            self.client.resume()
        }
    }
    /// One step back, or forward again. Always the last thing that was done,
    /// whoever did it, so the worker is asked for that first. False while
    /// something newer is still being done.
    pub fn step(&mut self, redo: bool) -> bool {
        if self.board.is_busy() {
            return false;
        }
        self.board.wishes.push_back(redo);
        self.ask_past();
        true
    }
    /// Take back one certain job, or do it again.
    pub fn turn(&mut self, turn: &Turn) -> u128 {
        let (number, kind) = if turn.redo {
            (self.client.redo(turn.id), Kind::Redo)
        } else {
            (self.client.undo(turn.id), Kind::Undo)
        };
        let about = About {
            first: turn.first.clone(),
            count: turn.count,
            to: None,
            of: Some(turn.id),
        };
        self.board.asked(number, kind, about, false);
        number
    }
    /// Who has this file open. Comes back as [`Said::Holders`].
    pub fn holders(&mut self, path: PathBuf) -> u128 {
        let number = self.client.holders(path);
        self.board.small.insert(number, Small::Holders);
        number
    }
    /// Which jobs use the drive this path is on. Comes back as
    /// [`Said::OnDrive`].
    #[cfg_attr(not(test), expect(dead_code, reason = "for whoever takes a drive out"))]
    pub fn on_drive(&mut self, path: PathBuf) -> u128 {
        let number = self.client.on_drive(path);
        self.board.small.insert(number, Small::OnDrive);
        number
    }
    /// The same job without these files: somebody knows of them already.
    pub fn leave_out(&mut self, number: u128, which: impl Fn(&(PathBuf, Ended)) -> bool) {
        self.correct(number, |report| {
            let folders: HashSet<u32> = report.folders.drain(..).collect();
            let all = std::mem::take(&mut report.rest).into_iter().enumerate();
            for (i, it) in all.filter(|(_, it)| !which(it)) {
                if folders.contains(&(i as u32)) {
                    report.folders.push(report.rest.len() as u32)
                }
                report.rest.push(it)
            }
        })
    }
    /// How a job ended, in the words of whoever asked for it: the engine does
    /// not know why it was given an answer. None of `rest` may go here, for
    /// `folders` counts in it: see [`Jobs::leave_out`].
    pub fn correct(&mut self, number: u128, with: impl FnOnce(&mut Report)) {
        let Some(job) = self.board.job_mut(number) else {
            return;
        };
        if let State::Over(Over::Done(report)) = &mut job.state {
            let was = is_kept(report);
            with(report);
            if was && !is_kept(report) {
                self.client.seen(report.id)
            }
            job.add_up()
        }
    }
    /// The user was shown how it ended. It leaves the board, and no other
    /// window tells of it.
    pub fn seen(&mut self, number: u128) {
        let Some(State::Over(over)) = self.board.job(number).map(|j| &j.state) else {
            return;
        };
        if let Over::Done(report) = over {
            if is_kept(report) {
                self.client.seen(report.id)
            }
        }
        self.board.forget(number)
    }
    /// The user has read which files a damaged journal still named, and that
    /// there are jobs of another version. Neither is told again after this.
    pub fn seen_lost(&self) {
        self.client.seen_lost()
    }
    /// The drives that are never changed from now on, each by its top. It is
    /// all of them or none: with one that cannot be read, nobody would know
    /// that it is left out, so `failed` is called and the last list stays.
    pub fn never(&self, tops: Vec<PathBuf>, failed: impl FnOnce() + Send + 'static) {
        let client = self.client.clone();
        let say = move || {
            // Reads, and could not change anything here.
            let real = fileops::Real::new(Guard::owner(vec![]));
            let id = |top: &PathBuf| Some(real.folder(top, Will::Read).ok()?.volume.id);
            match tops.iter().map(id).collect::<Option<Vec<VolumeId>>>() {
                Some(all) => drop(client.never(Some(all))),
                None => failed(),
            }
        };
        let _ = std::thread::Builder::new()
            .name("files-drives".into())
            .spawn(say);
    }
}
