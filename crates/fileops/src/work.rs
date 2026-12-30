//! The one process that changes files: `sable.exe --files-work`.
//!
//! It holds `worker.lock`, repairs what was cut, and then does what windows
//! ask for through the pipe. Each job has a thread of its own, which waits for
//! answers and for its turn. A minute after the last job the process ends.
use crate::{
    engine::{nothing_of, Engine},
    guard::*,
    job::*,
    journal::has_cancels,
    names::*,
    pipe::*,
    plan::*,
    run::*,
    sys::*,
    taken::*,
    talk::*,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    os::windows::{fs::OpenOptionsExt, io::OwnedHandle},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        Arc, Condvar, Mutex, MutexGuard, Weak,
    },
    time::{Duration, Instant},
};

/// Jobs that run beside each other. The others wait for their turn.
const AT_ONCE: usize = 3;
/// How long the worker stays after its last job.
pub const IDLE: Duration = Duration::from_secs(60);

/// The only right to repair and to change. Gone with the process, however it
/// ends.
pub struct Lock(#[allow(dead_code)] OwnedHandle);
/// Whoever gets this is the worker. Nothing while another one is.
pub fn lock(sys: &dyn Sys, home: &Path) -> Option<Lock> {
    // The guard is asked before anything is made in there.
    let home = sys.folder(home, Will::Change).ok()?;
    let mut open = std::fs::OpenOptions::new();
    let file = open
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(home.place.join("worker.lock"));
    file.ok().map(|f| Lock(f.into()))
}
/// Whether there is no worker. Nothing is made for that.
fn is_free(home: &Path) -> bool {
    let mut open = std::fs::OpenOptions::new();
    let lock = open.read(true).share_mode(0).open(home.join("worker.lock"));
    !lock.is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
}
/// Ask the worker to end, because the program is to be replaced or removed, and
/// wait for that. What it is doing stops at the next safe place and stays on
/// record, and the next worker goes on with it. True when there is none any
/// more. False when files are still being changed after this time: then the
/// program has to stay as it is, and the person hears what it waits for.
/// Nobody may start another worker meanwhile.
pub fn make_way(home: &Path, patience: Duration) -> bool {
    let until = Instant::now() + patience;
    let mut asked = None;
    while !is_free(home) {
        if Instant::now() > until {
            return false;
        }
        if asked.is_none() {
            // One that is just coming up has no pipe yet.
            let pipe = Pipe::connect(&name(home)).ok();
            asked = pipe.filter(|p| p.write(&frame(0, &Say::Leave)).is_ok())
        }
        std::thread::sleep(Duration::from_millis(20))
    }
    true
}

// --- who uses what -------------------------------------------------------

/// The paths of a job, for the question whether two of them get in each
/// other's way. By the text only: what this misses, for instance one file by
/// two paths, is found by the stamps and handles of the jobs themselves.
#[derive(Clone, Default)]
struct Claim {
    reads: HashSet<Vec<u16>>,
    changes: HashSet<Vec<u16>>,
}
/// This path, or a folder it is in, is one of those.
fn within(path: &[u16], all: &HashSet<Vec<u16>>, itself: bool) -> bool {
    (itself && all.contains(path))
        || (!all.is_empty() && above(path).any(|folder| all.contains(folder)))
}
impl Claim {
    fn of_ask(ask: &Ask) -> Self {
        let mut c = Self::default();
        let mut bring = |from: &[PathBuf], to: &Path, moving: bool| {
            for f in from {
                (if moving { &mut c.changes } else { &mut c.reads }).insert(key(f));
                c.changes.extend(f.file_name().map(|n| key(&to.join(n))));
            }
        };
        match ask {
            Ask::Copy(from, to, _) => bring(from, to, false),
            Ask::Move(from, to) => bring(from, to, true),
            Ask::Rename(pairs) => {
                c.changes = pairs
                    .iter()
                    .flat_map(|(p, n)| [key(p), key(&p.with_file_name(n.os()))])
                    .collect()
            }
            Ask::NewFolder(at, name) => c.changes = [key(&at.join(name.os()))].into(),
            // Where the plan finds that something in the bin was, is told apart
            // like all that has no name in the request.
            Ask::Recycle(what) | Ask::Delete(what) | Ask::Restore(what) => {
                c.changes = what.iter().map(|p| key(p)).collect()
            }
            Ask::EmptyBin(drive) => {
                let all = || (b'A'..=b'Z').map(|b| format!(r"{}:\", b as char).into());
                let one = drive.iter().filter_map(|p| p.ancestors().last());
                let mut roots: Vec<PathBuf> = one.map(Path::to_owned).collect();
                if roots.is_empty() {
                    roots = all().collect()
                }
                let bin = |root: &PathBuf| key(&root.join("$Recycle.Bin"));
                c.changes = roots.iter().map(bin).collect()
            }
        }
        c.short()
    }
    fn of_plan(plan: &Plan) -> Self {
        let path = |a: &At| key(&plan.folders[a.folder as usize].shown.join(a.name.os()));
        let mut c = Self::default();
        for i in &plan.items {
            let reads = matches!(i.act, Act::Copy | Act::Folder);
            (if reads { &mut c.reads } else { &mut c.changes }).extend(i.from.as_ref().map(path));
            c.changes.extend(i.to.as_ref().map(path));
            c.reads.extend(i.first.as_ref().map(|f| path(&f.0)));
        }
        c.short()
    }
    /// What lies inside of something else that is named says nothing new.
    fn short(mut self) -> Self {
        for all in [&mut self.reads, &mut self.changes] {
            let inside: Vec<_> = all
                .iter()
                .filter(|p| within(p, all, false))
                .cloned()
                .collect();
            inside.iter().for_each(|p| {
                all.remove(p);
            })
        }
        self
    }
    /// One changes what the other one uses.
    fn meets(&self, other: &Self) -> bool {
        let touch = |a: &HashSet<Vec<u16>>, b: &HashSet<Vec<u16>>| {
            a.iter().any(|p| within(p, b, true)) || b.iter().any(|p| within(p, a, true))
        };
        touch(&self.changes, &other.changes)
            || touch(&self.changes, &other.reads)
            || touch(&self.reads, &other.changes)
    }
}

// --- windows -------------------------------------------------------------

/// A window at the other end, and what it still has to be told.
struct Window {
    id: u64,
    pipe: Pipe,
    queue: Mutex<Option<VecDeque<Vec<u8>>>>,
    more: Condvar,
}
impl Window {
    /// Never waits for the window.
    fn tell(&self, number: u128, hear: &Hear) {
        let mut queue = self.queue.lock().unwrap();
        let Some(q) = queue.as_mut() else { return };
        // One that does not read misses a few numbers of the progress, and
        // one that never reads is let go of.
        if matches!(hear, Hear::Progress(..)) && q.len() > 50 {
            return;
        }
        if q.len() > 10_000 {
            *queue = None;
            self.pipe.close()
        } else {
            q.push_back(frame(number, hear))
        }
        self.more.notify_all()
    }
    fn close(&self) {
        *self.queue.lock().unwrap() = None;
        self.pipe.close();
        self.more.notify_all()
    }
    /// The thread that writes to it.
    fn write_all(&self) {
        loop {
            let mut queue = self.queue.lock().unwrap();
            let next = loop {
                match queue.as_mut().map(VecDeque::pop_front) {
                    None => return,
                    Some(Some(next)) => break next,
                    Some(None) => queue = self.more.wait(queue).unwrap(),
                }
            };
            drop(queue);
            if self.pipe.write(&next).is_err() {
                return self.close();
            }
        }
    }
}

// --- jobs ----------------------------------------------------------------

/// Where a job is, for the question whether the worker may end.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Behind another job that uses the same files.
    Queued,
    Working,
    /// For the user.
    Asking,
    /// For its drive, or for the journal.
    Halted,
    Over,
}
struct Entry {
    /// Who asked for it. A job that has not begun goes with its window.
    window: Option<u64>,
    phase: Phase,
    /// What was said when it began: it is on record.
    begun: Option<Hear>,
    /// One of before that nobody has looked at yet. Nothing new begins.
    unlooked: bool,
    /// It is settled, and only something of ours waits to be cleared away on a
    /// drive. That is nothing to tell anybody.
    silent: bool,
    round: u64,
    answers: Option<Vec<(u32, Answer)>>,
    again: bool,
    /// It waits because its drive fails for one file after the other. Then only
    /// the button of this job is a reason to go on.
    fails: bool,
    cancel: Arc<AtomicBool>,
    /// Its questions were answered once for a user who ended it.
    left_out: bool,
    /// The last thing said about it, for windows that come later and for one
    /// who asks with the same number.
    said: Option<Hear>,
}
impl Entry {
    fn new(window: Option<u64>) -> Self {
        Self {
            window,
            phase: Phase::Queued,
            begun: None,
            unlooked: false,
            silent: false,
            round: 0,
            answers: None,
            again: false,
            fails: false,
            cancel: Arc::default(),
            left_out: false,
            said: None,
        }
    }
    /// One that was found in the journal.
    fn of_before(job: &Job) -> Self {
        Self {
            begun: Some(Hear::Begun(
                job.id,
                job.plan.kind,
                job.plan.about.clone(),
                vec![],
            )),
            unlooked: true,
            silent: job.settled.is_some(),
            fails: job.fails && !job.cancelled,
            ..Self::new(None)
        }
    }
    fn about(&self) -> About {
        match &self.begun {
            Some(Hear::Begun(_, _, about, _)) => about.clone(),
            _ => About::default(),
        }
    }
}
enum What {
    Ask(Ask),
    Turn(Kind, JobId),
    /// It was cut, and is looked after before anything new.
    Repair(JobId),
}
#[derive(Default)]
struct State {
    windows: HashMap<u64, Arc<Window>>,
    jobs: HashMap<u128, Entry>,
    /// Who uses which files, in the order they came.
    claims: Vec<(u128, Claim)>,
    running: usize,
    /// The job that Windows' own engine is at work for.
    inside: Option<u128>,
    last: Option<Instant>,
    closing: bool,
}
impl State {
    fn repairs(&self) -> bool {
        self.jobs.values().any(|e| e.unlooked)
    }
}
pub struct Worker {
    engine: Engine,
    /// The program was asked to end.
    leaving: AtomicBool,
    state: Mutex<State>,
    news: Condvar,
    me: Weak<Worker>,
    // A lookup or a halted repair can outlive the listener. Drop the lock
    // after the engine so a successor can always open the journal.
    _lock: Lock,
}
/// A job may work, until this goes.
struct Turn<'a>(&'a Worker);
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.state().running -= 1;
        self.0.news.notify_all()
    }
}
/// Passes the progress on, twenty times a second at most.
struct Watcher<'a> {
    worker: &'a Worker,
    number: u128,
    about: About,
    cancel: Arc<AtomicBool>,
    start: Instant,
    told: AtomicU64,
    /// It has said that it waits, and for which job.
    behind: Mutex<Option<Option<u128>>>,
}
impl Watch for Watcher<'_> {
    fn progress(&self, p: Progress) {
        let now = self.start.elapsed().as_millis() as u64;
        let last = self.told.load(Relaxed);
        if now >= last
            && self
                .told
                .compare_exchange(last, now + 50, Relaxed, Relaxed)
                .is_ok()
        {
            *self.behind.lock().unwrap() = None;
            self.worker
                .say(self.number, Hear::Progress(p, self.about.clone()))
        }
    }
    fn stop(&self) -> bool {
        self.cancel.load(Relaxed)
    }
    fn leave(&self) -> bool {
        self.worker.leaving.load(Relaxed)
    }
    fn waits(&self) {
        let behind = self.worker.state().inside;
        if self.behind.lock().unwrap().replace(behind) == Some(behind) {
            return;
        }
        // The next progress takes it back, however soon it comes.
        self.told.store(0, Relaxed);
        self.worker.say(self.number, Hear::Waits(behind))
    }
    fn inside(&self, is: bool) {
        let inside = &mut self.worker.state().inside;
        if is {
            *inside = Some(self.number)
        } else if *inside == Some(self.number) {
            *inside = None
        }
    }
}

impl Worker {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    /// To every window, and kept for those who come later.
    fn say(&self, number: u128, hear: Hear) {
        let mut state = self.state();
        // One that leaves only says what is certain. All else the next worker
        // says anew, to a window that still waits for it.
        if state.closing && !matches!(hear, Hear::Ended(_) | Hear::Progress(..)) {
            return;
        }
        if state.jobs.get(&number).is_none_or(|e| !e.silent) {
            state.windows.values().for_each(|w| w.tell(number, &hear))
        }
        if let Some(e) = state.jobs.get_mut(&number) {
            e.said = Some(hear)
        }
    }
    fn phase(&self, number: u128, phase: Phase) {
        let mut state = self.state();
        state.last = Some(Instant::now());
        if let Some(e) = state.jobs.get_mut(&number) {
            e.phase = phase
        }
    }
    /// The last word on a job.
    fn over(&self, number: u128, hear: Hear) {
        self.phase(number, Phase::Over);
        self.say(number, hear);
        self.let_go(number)
    }
    fn let_go(&self, number: u128) {
        self.state().claims.retain(|c| c.0 != number);
        self.news.notify_all()
    }
    /// Blocks until no earlier job uses the same files, those of before are
    /// repaired, and there is room. Nothing when the user has ended it.
    fn turn(&self, number: u128, claim: &Claim, repair: bool) -> Option<Turn<'_>> {
        let mut state = self.state();
        if !state.claims.iter().any(|c| c.0 == number) {
            state.claims.push((number, claim.clone()))
        }
        let mut told = false;
        loop {
            let e = &state.jobs[&number];
            let ended = e.cancel.load(Relaxed) && e.begun.is_none();
            if state.closing || ended || !self.wanted(&state, number) {
                return None;
            }
            let before = state.claims.iter().take_while(|c| c.0 != number);
            let ahead: Vec<_> = before
                .filter(|c| c.1.meets(claim))
                .filter_map(|c| state.jobs.get(&c.0))
                .collect();
            // Behind one that was looked at and is still there. That one may
            // wait for the user for ever, and this one with it, but nobody who
            // wants other files.
            let stuck = |e: &&Entry| !e.unlooked && e.phase != Phase::Working;
            if e.unlooked && ahead.iter().any(stuck) {
                self.looked_at(&mut state, number);
                continue;
            }
            let free = ahead.is_empty() && (repair || !state.repairs());
            if free && state.running < AT_ONCE {
                state.running += 1;
                state.jobs.get_mut(&number).expect("it is still here").phase = Phase::Working;
                return Some(Turn(self));
            }
            state.jobs.get_mut(&number).expect("it is still here").phase = Phase::Queued;
            if !free && !told {
                told = true;
                drop(state);
                self.say(number, Hear::Queued);
                state = self.state();
                continue;
            }
            state = self.news.wait(state).unwrap()
        }
    }
    /// New jobs do not have to wait for this one any more.
    fn looked_at(&self, state: &mut State, number: u128) {
        if let Some(e) = state.jobs.get_mut(&number) {
            e.unlooked = false
        }
        self.news.notify_all()
    }
    /// It has begun, or its window is still there.
    fn wanted(&self, state: &State, number: u128) -> bool {
        let e = &state.jobs[&number];
        e.begun.is_some() || e.window.is_some_and(|w| state.windows.contains_key(&w))
    }
    /// Ask, and block until somebody answers. Nothing when nobody will. False
    /// beside the answers when the user has not given them.
    fn ask(
        &self,
        number: u128,
        questions: Vec<Question>,
        begun: bool,
    ) -> Option<(Vec<(u32, Answer)>, bool)> {
        // Another round than any before, also of a worker that is gone.
        let round = self.engine.sys.random() as u64;
        {
            let mut state = self.state();
            let e = state.jobs.get_mut(&number)?;
            (e.round, e.answers, e.phase) = (round, None, Phase::Asking);
        }
        let give_up: Vec<_> = questions
            .iter()
            .map(|q| {
                (
                    q.id,
                    *[Answer::Skip, Answer::Both, Answer::Again]
                        .iter()
                        .find(|a| q.answers.contains(a))
                        .unwrap_or(&Answer::Again),
                )
            })
            .collect();
        self.say(number, Hear::Asked(round, questions, begun));
        let mut state = self.state();
        loop {
            if state.closing || !self.wanted(&state, number) {
                return None;
            }
            let e = state.jobs.get_mut(&number)?;
            if e.cancel.load(Relaxed) && !begun {
                return None;
            }
            // Whoever ends a job that has begun leaves out what waits. What
            // cannot be left out any more is kept beside. When it is asked
            // again after that, only the user can say how to go on.
            if e.cancel.load(Relaxed) && !std::mem::replace(&mut e.left_out, true) {
                return Some((give_up, false));
            }
            if let Some(answers) = e.answers.take() {
                return Some((answers, true));
            }
            state = self.news.wait(state).unwrap()
        }
    }
    /// One job, from the request to its last word. On a thread of its own.
    fn job(&self, number: u128, what: What, claim: Claim) {
        // What there is to say when nothing of it came into the journal.
        let mut empty = None;
        let (id, mut turn, mut resumed) = match what {
            What::Repair(id) => (id, self.turn(number, &claim, true), true),
            what => {
                let Some(mut turn) = self.turn(number, &claim, false) else {
                    return self.over(number, Hear::Dropped);
                };
                let draft = match &what {
                    What::Ask(ask) => Ok(self.engine.plan(number, ask)),
                    What::Turn(Kind::Redo, id) => self.engine.redo(number, *id),
                    What::Turn(_, id) | What::Repair(id) => self.engine.undo(number, *id),
                };
                let mut draft = match draft {
                    Ok(draft) => draft,
                    Err(why) => return self.over(number, Hear::Refused(why)),
                };
                while !draft.questions.is_empty() && draft.refused.is_none() {
                    // Nothing is changed yet, so nobody has to wait for this.
                    drop(turn);
                    self.let_go(number);
                    let asked = self.ask(number, draft.questions.clone(), false);
                    let Some((answers, _)) = asked else {
                        return self.over(number, Hear::Dropped);
                    };
                    turn = match self.turn(number, &claim, false) {
                        Some(turn) => turn,
                        None => return self.over(number, Hear::Dropped),
                    };
                    draft.answer(&*self.engine.sys, &answers);
                }
                let (told, kind) = (draft.told.clone(), draft.plan.kind);
                let about = draft.plan.about.clone();
                let (id, plan) = match self.engine.begin(draft) {
                    Ok(it) => it,
                    Err(why) => {
                        return self.over(number, Hear::Refused(vec![(about.place(), why)]))
                    }
                };
                empty = Some(nothing_of(id, &plan));
                let begun = Hear::Begun(id, kind, about, told);
                if let Some(e) = self.state().jobs.get_mut(&number) {
                    e.begun = Some(begun.clone())
                }
                self.say(number, begun);
                (id, Some(turn), false)
            }
        };
        // One of before that is let alone waits here as well. All it has done
        // is on the disk, so nothing has to be looked after.
        let mut waits = self.state().jobs[&number].fails;
        while turn.is_some() {
            let (cancel, about) = {
                let mut state = self.state();
                let e = state.jobs.get_mut(&number).expect("it is still here");
                // Whoever says so from here on is heard when this try is over,
                // however soon that is.
                if !waits {
                    (e.again, e.fails) = (false, false)
                }
                (e.cancel.clone(), e.about())
            };
            let watch = Watcher {
                worker: self,
                number,
                about,
                cancel,
                start: Instant::now(),
                told: AtomicU64::new(0),
                behind: Mutex::default(),
            };
            let outcome = if std::mem::take(&mut waits) {
                Outcome::Halted(Trouble::Failing)
            } else {
                self.engine.run(id, &watch, resumed)
            };
            drop(turn);
            self.looked_at(&mut self.state(), number);
            match outcome {
                Outcome::Settled(_) => {
                    // One of before may have been settled and seen long ago.
                    let seen = self.engine.was_seen(id);
                    if let Some(e) = self.state().jobs.get_mut(&number) {
                        e.silent = seen
                    }
                    let report = self.engine.report(id).or(empty);
                    let report = report.expect("a job is in the journal, or came to nothing");
                    return self.over(number, Hear::Ended(report));
                }
                Outcome::Waiting(questions) => {
                    let Some((answers, by_user)) = self.ask(number, questions, true) else {
                        return;
                    };
                    let taken = if by_user {
                        self.engine.answer(id, &answers)
                    } else {
                        self.engine.answer_for_them(id, &answers)
                    };
                    if let Err(why) = taken {
                        self.say(number, Hear::Halted(why))
                    }
                    resumed = false
                }
                Outcome::Halted(why) => {
                    // Its drive may never come back, so nobody waits for this
                    // one. The stamps still say whether a file is the one it
                    // was, when this job goes on.
                    self.let_go(number);
                    if why == Trouble::Failing {
                        self.is_let_alone(number)
                    }
                    self.say(number, Hear::Halted(why));
                    if !self.wait_again(number) {
                        return;
                    }
                    resumed = true
                }
            }
            turn = self.turn(number, &claim, true)
        }
    }
    /// From here on only the button goes on with this job. What was said before
    /// anybody could know that its drive fails was said about something else.
    /// That the user has ended the job counts.
    fn is_let_alone(&self, number: u128) {
        if let Some(e) = self.state().jobs.get_mut(&number) {
            if !std::mem::replace(&mut e.fails, true) {
                e.again &= e.cancel.load(Relaxed)
            }
        }
    }
    /// What waits is tried again. A job whose drive fails for one file after
    /// the other only when this was said about that one.
    fn try_again(state: &mut State, button: Option<u128>) {
        for (number, e) in &mut state.jobs {
            e.again |= !e.fails || Some(*number) == button
        }
    }
    /// Block until somebody says that it is worth another try, or has said so
    /// since the last one began.
    fn wait_again(&self, number: u128) -> bool {
        let mut state = self.state();
        let e = state.jobs.get_mut(&number).expect("it is still here");
        e.phase = Phase::Halted;
        loop {
            if state.closing {
                return false;
            }
            if std::mem::take(&mut state.jobs.get_mut(&number).expect("it is still here").again) {
                return true;
            }
            state = self.news.wait(state).unwrap()
        }
    }
    /// It stands in line from here on, in the order in which the requests came
    /// and not in that of the threads.
    fn start(&self, number: u128, what: What) {
        let claim = match &what {
            What::Ask(ask) => Claim::of_ask(ask),
            What::Turn(_, id) | What::Repair(id) => self
                .engine
                .job(*id)
                .map(|j| Claim::of_plan(&j.plan))
                .unwrap_or_default(),
        };
        self.state().claims.push((number, claim.clone()));
        let me = self.me.upgrade().expect("somebody is calling");
        std::thread::spawn(move || me.job(number, what, claim));
    }

    // --- what windows say ------------------------------------------------

    fn hear(&self, window: &Arc<Window>, number: u128, say: Say) {
        let closing = {
            let mut state = self.state();
            state.last = Some(Instant::now());
            state.closing
        };
        // For one that leaves only what can go on record at once. A window has
        // an answer to all else from the next worker, which it asks again.
        if closing && !matches!(say, Say::Cancel | Say::Seen(_) | Say::SeenLost) {
            return;
        }
        let what = match say {
            Say::Ask(ask) => What::Ask(ask),
            Say::Undo(id) => What::Turn(Kind::Undo, id),
            Say::Redo(id) => What::Turn(Kind::Redo, id),
            other => return self.small(window, number, other),
        };
        // The same number again is the same job, whoever asks.
        let settled = self
            .engine
            .numbered(number)
            .and_then(|id| self.engine.report(id));
        let mut state = self.state();
        if let Some(e) = state.jobs.get_mut(&number) {
            // All that was said before the last word, it has heard since it is
            // here.
            if let Some(said) = e.said.as_ref().filter(|_| e.phase == Phase::Over) {
                window.tell(number, said)
            }
            if e.begun.is_none() {
                e.window = Some(window.id)
            }
            return;
        }
        if let Some(report) = settled {
            return window.tell(number, &Hear::Ended(report));
        }
        state.jobs.insert(number, Entry::new(Some(window.id)));
        drop(state);
        self.start(number, what)
    }
    /// Everything that is not a job of its own.
    fn small(&self, window: &Arc<Window>, number: u128, say: Say) {
        match say {
            Say::Answer(round, answers) => {
                if let Some(e) = self
                    .state()
                    .jobs
                    .get_mut(&number)
                    .filter(|e| e.round == round && e.phase == Phase::Asking)
                {
                    e.answers = Some(answers)
                }
            }
            Say::Cancel => {
                // On record first: this worker may be gone before the job has
                // looked. Should that fail, the job still hears of it, and the
                // window says it again to the next worker.
                let id = self.engine.numbered(number);
                if let Some(id) = id {
                    let _ = self.engine.cancel(id);
                }
                if !self.ended(number) {
                    // It was over before, or no worker has ever begun it.
                    let report = id.and_then(|id| self.engine.report(id));
                    let said = self.state().jobs.get(&number).and_then(|e| e.said.clone());
                    let said = report.map(Hear::Ended).or(said);
                    window.tell(number, &said.unwrap_or(Hear::Dropped))
                }
            }
            Say::Resume | Say::Again(_) => {
                let button = match say {
                    Say::Again(job) => Some(job),
                    _ => None,
                };
                let mut state = self.state();
                // Without an answer the window says it to the next worker.
                if !state.closing {
                    Self::try_again(&mut state, button);
                    window.tell(number, &Hear::Hello(VERSION))
                }
            }
            Say::Past => window.tell(number, &Hear::Past(self.engine.past())),
            // Should one of these fail, it is told once more.
            Say::SeenLost => {
                let _ = self.engine.seen_lost();
            }
            Say::Seen(id) => {
                let _ = self.engine.seen(id);
            }
            Say::Leave => {
                self.leave();
            }
            Say::Never(drives) => {
                let new = drives.is_some();
                let failed = drives.and_then(|d| self.engine.set_never(d).err());
                if new && failed.is_none() {
                    // Jobs may have waited for that.
                    Self::try_again(&mut self.state(), None)
                }
                // A last word: the window asks once more if the user wants to.
                window.tell(
                    number,
                    &failed.map_or_else(
                        || self.never(),
                        |f| Hear::Refused(vec![(PathBuf::new(), f.into())]),
                    ),
                )
            }
            // Both ask Windows, which can take a while.
            Say::Holders(path) => {
                self.aside(window, move |w| w.holders(&path).map(Hear::Holders), number)
            }
            Say::OnDrive(path) => self.aside(
                window,
                move |w| w.engine.on_drive(&path).map(Hear::OnDrive),
                number,
            ),
            Say::Ask(_) | Say::Undo(_) | Say::Redo(_) => unreachable!("those are jobs"),
        }
        self.news.notify_all()
    }
    /// The user has ended it. False when it is over, or was never here.
    fn ended(&self, number: u128) -> bool {
        let mut state = self.state();
        let Some(e) = state.jobs.get_mut(&number) else {
            return false;
        };
        if e.phase == Phase::Over {
            return false;
        }
        e.cancel.store(true, Relaxed);
        (e.again, e.left_out) = (true, false);
        self.news.notify_all();
        true
    }
    /// A window could not say it to anybody and has left it on the disk, while
    /// this worker was there after all.
    fn take_cancels(&self) {
        for number in self.engine.take_cancels().unwrap_or_default() {
            self.ended(number);
        }
    }
    fn never(&self) -> Hear {
        let list = self.engine.never();
        let known = list.is_some();
        Hear::Never(list.unwrap_or_default(), known)
    }
    fn aside(
        &self,
        window: &Arc<Window>,
        f: impl FnOnce(&Worker) -> Res<Hear> + Send + 'static,
        number: u128,
    ) {
        let (me, window) = (
            self.me.upgrade().expect("somebody is calling"),
            window.clone(),
        );
        std::thread::spawn(move || {
            let hear = f(&me).unwrap_or_else(|f| Hear::Refused(vec![(PathBuf::new(), f.into())]));
            window.tell(number, &hear)
        });
    }
    fn holders(&self, path: &Path) -> Res<Vec<Holder>> {
        let bad = || Fault::new(Call::Open, 123);
        let path = verbatim(path).ok_or_else(bad)?;
        let (above, name) = (
            path.parent().ok_or_else(bad)?,
            Name::of(&path).ok_or_else(bad)?,
        );
        Ok(self
            .engine
            .sys
            .holders(&self.engine.sys.folder(above, Will::Read)?, &name))
    }
    /// A window has come. One thread reads what it says, one writes to it.
    fn welcome(&self, pipe: Pipe) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Relaxed);
        let window = Arc::new(Window {
            id,
            pipe,
            queue: Mutex::new(Some(VecDeque::new())),
            more: Condvar::new(),
        });
        window.tell(0, &Hear::Hello(VERSION));
        let lost = self.engine.lost();
        if !lost.is_empty() {
            window.tell(0, &Hear::Lost(lost))
        }
        let strange = self.engine.strange();
        if strange > 0 {
            window.tell(0, &Hear::Strange(strange as u32))
        }
        if self.engine.never().is_none() {
            window.tell(0, &self.never())
        }
        {
            // From here on it hears what is said to all.
            let mut state = self.state();
            if state.closing {
                window.tell(0, &Hear::Leaving)
            } else {
                let open = |e: &&Entry| e.phase != Phase::Over && !e.silent;
                for (number, e) in &state.jobs {
                    let all = Some(e).filter(open).into_iter();
                    all.flat_map(|e| e.begun.iter().chain(&e.said))
                        .for_each(|hear| window.tell(*number, hear))
                }
            }
            // Somebody is here again. Else a worker whose time is just over
            // would hang up before the window has heard anything.
            state.last = Some(Instant::now());
            state.windows.insert(id, window.clone());
        }
        // After that, or one that ends just now would be missed. So it may come
        // twice.
        for (number, report) in self.engine.unseen() {
            window.tell(number, &Hear::Ended(report))
        }
        let writer = window.clone();
        std::thread::spawn(move || writer.write_all());
        let me = self.me.upgrade().expect("somebody is calling");
        std::thread::spawn(move || {
            while let Ok((number, say)) = unframe::<Say>(|into| window.pipe.read(into)) {
                let Some(say) = say else {
                    window.tell(number, &Hear::Unknown);
                    continue;
                };
                me.hear(&window, number, say)
            }
            window.close();
            let mut state = me.state();
            state.windows.remove(&id);
            state.last = Some(Instant::now());
            drop(state);
            // Its drafts go with it.
            me.news.notify_all()
        });
    }
    /// Nothing is at work and nobody has been here for so long. From here on
    /// everybody has to start another worker.
    fn may_end(&self, idle: Duration) -> bool {
        let mut state = self.state();
        if state.closing {
            let ends = state.running == 0;
            if ends {
                state.windows.values().for_each(|w| w.close())
            }
            return ends;
        }
        let open = !state.windows.is_empty();
        let busy = |e: &Entry| match e.phase {
            Phase::Working => true,
            // Somebody may still be looking at the question.
            Phase::Queued | Phase::Asking => open,
            Phase::Halted | Phase::Over => false,
        };
        let quiet = state.last.is_none_or(|l| l.elapsed() >= idle);
        if state.running > 0 || state.repairs() || !quiet || state.jobs.values().any(busy) {
            return false;
        }
        state.closing = true;
        state.windows.values().for_each(|w| w.close());
        self.news.notify_all();
        true
    }
    /// Setup wants to replace the program, or the user signs out. Nothing
    /// begins any more, and what is at work stops at its next safe place: it
    /// stays open, and the next worker goes on with it. Windows can still end a
    /// job until then. True when nothing is at work and the process is about to
    /// end.
    fn leave(&self) -> bool {
        self.leaving.store(true, Relaxed);
        let mut state = self.state();
        if !std::mem::replace(&mut state.closing, true) {
            let windows = state.windows.values();
            windows.for_each(|w| w.tell(0, &Hear::Leaving));
            self.news.notify_all()
        }
        state.running == 0
    }
}
/// What is called when the program is asked to end, again and again until it
/// says yes.
pub type Leave = Box<dyn FnMut() -> bool + Send>;

/// Where the journal and the lock are, below Sable's own data.
pub fn home(data: &Path) -> PathBuf {
    data.join("files")
}
/// All of `sable.exe --files-work`. Changes nothing unless the process was
/// armed, which only the program itself does. `when_asked` gets what is to be
/// called when the program has to end.
pub fn main(data: &Path, when_asked: impl FnOnce(Leave)) -> io::Result<()> {
    use windows::Win32::System::Diagnostics::Debug::*;
    // It would write everywhere without asking, and no window could reach it.
    if elevated() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // A stick that is not there is an answer and not a box on the screen.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX) };
    // For tests. This can only take rights away: with it, one folder below the
    // temporary one is all there is.
    let guard = match std::env::var_os("SABLE_FILES_ONLY") {
        Some(room) => Guard::only(Path::new(&room))
            .map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))?,
        None => Guard::owner(vec![]),
    };
    let home = home(data);
    std::fs::create_dir_all(&home)?;
    let sys = Arc::new(crate::Real::new(guard));
    run_with(sys, &home, || IDLE, Server::accept, when_asked).map(|_| ())
}

/// What became of a worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// There is one already.
    Another,
    /// It had nothing more to do.
    Idle,
    /// It was asked to.
    Asked,
}
/// Be the worker, until there has been nothing to do for `idle`. Blocks. The
/// folder `home` has to be there; it holds the lock and the journal.
pub fn run(sys: Arc<dyn Sys>, home: &Path, idle: Duration) -> io::Result<Left> {
    run_with(sys, home, || idle, Server::accept, |_| {})
}
/// With the way in which windows are let in, for a test where that fails, and
/// with a way to hear that the program has to end. `idle` is asked each time:
/// the worker of a test stays for as long as the test needs it.
pub(crate) fn run_with(
    sys: Arc<dyn Sys>,
    home: &Path,
    idle: impl Fn() -> Duration,
    accept: impl Fn(&mut Server, u32) -> io::Result<Option<Pipe>>,
    when_asked: impl FnOnce(Leave),
) -> io::Result<Left> {
    let name = name(home);
    // One that is just ending still holds the lock for a moment.
    let begun = Instant::now();
    let _lock = loop {
        if let Some(lock) = lock(&*sys, home) {
            break lock;
        }
        if Pipe::connect(&name).is_ok() || begun.elapsed() > Duration::from_secs(10) {
            return Ok(Left::Another);
        }
        std::thread::sleep(Duration::from_millis(50))
    };
    let engine =
        Engine::open(sys, home).map_err(|f| io::Error::from_raw_os_error(f.code as i32))?;
    let worker = Arc::new_cyclic(|me| Worker {
        engine,
        leaving: AtomicBool::new(false),
        state: Mutex::default(),
        news: Condvar::new(),
        me: me.clone(),
        _lock,
    });
    let mut server = Server::new(&name)?;
    let asked = Arc::downgrade(&worker);
    when_asked(Box::new(move || asked.upgrade().is_none_or(|w| w.leave())));
    let open: Vec<_> = worker.engine.open_jobs();
    let open: Vec<_> = open
        .iter()
        .filter_map(|id| worker.engine.job(*id))
        .collect();
    {
        let mut state = worker.state();
        state.last = Some(Instant::now());
        let entries = open.iter().map(|j| (j.plan.number, Entry::of_before(j)));
        state.jobs.extend(entries)
    }
    for job in open {
        worker.start(job.plan.number, What::Repair(job.id))
    }
    loop {
        match accept(&mut server, (idle().as_millis() as u32 / 4).clamp(10, 1000)) {
            Ok(Some(pipe)) => worker.welcome(pipe),
            Ok(None) => {}
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
            // Nobody can come just now. That is no reason to leave the jobs,
            // and without any the worker ends soon.
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
        if has_cancels(home) {
            worker.take_cancels()
        }
        if worker.may_end(idle()) {
            let asked = worker.leaving.load(Relaxed);
            return Ok(if asked { Left::Asked } else { Left::Idle });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paths(all: &[&str]) -> Vec<PathBuf> {
        all.iter().map(PathBuf::from).collect()
    }
    #[test]
    fn who_gets_in_whose_way() {
        let copy =
            |from: &[&str], to: &str| Claim::of_ask(&Ask::Copy(paths(from), to.into(), false));
        let bin = |what: &[&str]| Claim::of_ask(&Ask::Recycle(paths(what)));
        let one = copy(&[r"C:\a\x", r"C:\a\d"], r"C:\b");
        assert!(
            !one.meets(&copy(&[r"C:\a\x", r"C:\a\d"], r"C:\c")),
            "both only read"
        );
        assert!(one.meets(&copy(&[r"C:\z\X"], r"C:\B")), "the same new name");
        assert!(
            !one.meets(&copy(&[r"C:\z\y"], r"C:\b")),
            "another name in the same folder"
        );
        for used in [
            r"C:\a\x",
            r"C:\a\d\in\it",
            r"C:\a",
            r"C:\b\d\more",
            r"C:\b",
            r"c:\A\X",
        ] {
            assert!(
                one.meets(&bin(&[used])) && bin(&[used]).meets(&one),
                "{used}"
            );
        }
        assert!(!one.meets(&bin(&[r"C:\a\xy", r"C:\a2", r"C:\b\x2"])));
        assert_eq!(bin(&[r"C:\a", r"C:\a\x", r"C:\a\d\y"]).changes.len(), 1);
    }
}
