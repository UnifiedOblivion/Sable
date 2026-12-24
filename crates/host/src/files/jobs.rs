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
use fileops::{client::Client, engine::Past, names, sys::Holder, talk::*, work};
use std::{
    collections::{HashMap, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

mod ear;
mod pace;
#[cfg(test)]
pub mod room;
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

/// So many jobs that are over and were shown are still known by their number:
/// the worker may tell of one twice.
const KNOWN: usize = 64;

/// What a job was asked for with, as far as it is known here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// The first of the files. Empty while nobody has said it: a job that
    /// another process has asked for tells its files only when it asks or is
    /// over.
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
    names::fold(&names::wide(names::plain(path).as_os_str()))
}
impl About {
    fn of(ask: &Ask) -> Self {
        let some = |all: &[PathBuf], to: Option<&PathBuf>| Self {
            first: all.first().cloned().unwrap_or_default(),
            count: all.len(),
            to: to.cloned(),
            of: None,
        };
        match ask {
            Ask::Copy(from, to, _) | Ask::Move(from, to) => some(from, Some(to)),
            Ask::Rename(pairs) => Self {
                first: pairs.first().map(|p| p.0.clone()).unwrap_or_default(),
                count: pairs.len(),
                ..Default::default()
            },
            Ask::NewFolder(at, name) => Self {
                first: at.join(name.os()),
                count: 1,
                ..Default::default()
            },
            Ask::Recycle(what) | Ask::Delete(what) => some(what, None),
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
    /// Somebody has to decide. While `Job::begun` is false nothing at all was
    /// changed, and otherwise all else is done and only these wait.
    Asks(Vec<Question>),
    Works(Far),
    /// It stays on record and goes on when its drive is back, or when the
    /// journal can be written again. [`Jobs::again`] tries it at once.
    Halted(Trouble),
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
    /// There is nobody who changes files. What had begun is on record, and
    /// whatever had not is forgotten. The number is Windows'.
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
    round: u64,
    pace: Pace,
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
            round: 0,
            pace: Pace::default(),
        }
    }
    pub fn is_over(&self) -> bool {
        matches!(self.state, State::Over(_))
    }
    /// Something goes on just now, or is about to by itself.
    pub fn is_at_work(&self) -> bool {
        matches!(self.state, State::Looks | State::Waits | State::Works(_))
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
            State::Over(Over::Done(report)) => report.rest.iter().any(|r| is_told(&r.1)),
            State::Over(Over::Refused(_) | Over::Nobody(_)) => true,
            State::Halted(_) => true,
            _ => false,
        }
    }
}

/// Something was not done with a file, or was done with a word to be said
/// about it. What the user left out or ended is none of that, nor is a name
/// with a number: the file stands there, and is chosen.
pub fn is_told(e: &Ended) -> bool {
    let word = |n: &Note| !matches!(n, Note::Named(_));
    matches!(e.end, End::Failed(_)) || e.notes.iter().any(word)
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
    /// The list of drives that are never changed cannot be read. Nothing at
    /// all is changed before the user has said it once more.
    DrivesUnknown,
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
}
impl Board {
    pub fn job(&self, number: u128) -> Option<&Job> {
        self.jobs.iter().find(|j| j.number == number)
    }
    fn job_mut(&mut self, number: u128) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.number == number)
    }
    /// Jobs that wait for an answer, the oldest first.
    pub fn asking(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| !j.questions().is_empty())
    }
    fn asked(&mut self, number: u128, kind: Kind, about: About) {
        self.jobs.push(Job {
            own: true,
            kind: Some(kind),
            about,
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
    /// A step back would take back something older than what is being done.
    fn is_busy(&self) -> bool {
        let turns = |j: &Job| matches!(j.kind, Some(Kind::Undo | Kind::Redo));
        self.jobs
            .iter()
            .any(|j| j.own && j.is_at_work() && !turns(j))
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
            Hear::Never(_, false) => return Some(Said::DrivesUnknown),
            Hear::Hello(_)
            | Hear::Never(..)
            | Hear::Past(_)
            | Hear::Holders(_)
            | Hear::OnDrive(_) => return None,
            _ => {}
        }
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
        job.state = match hear {
            Hear::Queued => State::Waits,
            Hear::Asked(round, questions, begun) => {
                if job.about.count == 0 {
                    let first = questions.first().map(|q| q.from.clone());
                    job.about.first = first.unwrap_or_default()
                }
                (job.round, job.begun) = (round, begun);
                State::Asks(questions)
            }
            Hear::Begun(_, kind, told) => {
                (job.begun, job.kind, job.told) = (true, Some(kind), told);
                // One that was begun before may already have said more.
                match &job.state {
                    State::Works(far) => State::Works(*far),
                    _ => State::Works(Far::default()),
                }
            }
            Hear::Progress(p) => {
                let far = Far {
                    items: p.items,
                    all_items: p.all_items,
                    bytes: p.bytes,
                    all_bytes: p.all_bytes,
                    checking: p.checking,
                };
                job.pace.take(&far, now);
                job.begun = true;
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
            Hear::NoWorker(code) => State::Over(Over::Nobody(code)),
            // It is older than this program, and cannot do what was asked.
            Hear::Unknown => State::Over(Over::Nobody(0)),
            Hear::Hello(_)
            | Hear::Lost(_)
            | Hear::Never(..)
            | Hear::Past(_)
            | Hear::Holders(_)
            | Hear::OnDrive(_) => return None,
        };
        if !job.is_over() {
            return Some(Said::Job(number));
        }
        job.stopping = false;
        let turned = matches!(job.kind, Some(Kind::Undo | Kind::Redo));
        if turned && !matches!(job.state, State::Over(Over::Done(_))) {
            // Whoever pressed three times has not seen what became of this
            // one, and the next is about something else.
            self.wishes.clear()
        }
        self.stale = true;
        Some(Said::Over(number))
    }
    fn answered(&mut self, number: u128, small: Small, hear: Hear) -> Option<Said> {
        match (small, hear) {
            (Small::Past, Hear::Past(all)) => {
                self.past = Some(all);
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
    /// Hear of jobs of before, when the first who shows them has just come.
    /// Reads one file, on a thread of its own, and starts a worker only when
    /// something is open.
    pub fn look(&self) {
        let (client, home) = (self.client.clone(), self.home.clone());
        let look = move || {
            if fileops::journal::has_open_jobs(&home) {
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
        };
        let about = About::of(&ask);
        let number = self.client.ask(ask);
        self.board.asked(number, kind, about);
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
    /// Try once more what waits for its drive or for the journal.
    pub fn again(&self) {
        self.client.resume()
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
        self.board.asked(number, kind, about);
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
    /// The user was shown how it ended. It leaves the board.
    pub fn seen(&mut self, number: u128) {
        if self.board.job(number).is_some_and(Job::is_over) {
            self.board.forget(number)
        }
    }
    /// The user has read which files a damaged journal still named.
    #[expect(dead_code, reason = "the window shows them with the engine's repairs")]
    pub fn seen_lost(&self) {
        self.client.seen_lost()
    }
}
