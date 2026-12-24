//! The one process that changes files: `sable.exe --files-work`.
//!
//! It holds `worker.lock`, repairs what was cut, and then does what windows
//! ask for through the pipe. Each job has a thread of its own, which waits for
//! answers and for its turn. A minute after the last job the process ends.
use crate::{
    engine::Engine, guard::*, job::*, names::*, pipe::*, plan::*, run::*, sys::*, talk::*,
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

// --- who uses what -------------------------------------------------------

/// The paths of a job, for the question whether two of them get in each
/// other's way. By the text only: what this misses, for instance one file by
/// two paths, is found by the stamps and handles of the jobs themselves.
#[derive(Clone, Default)]
struct Claim {
    reads: HashSet<Vec<u16>>,
    changes: HashSet<Vec<u16>>,
}
fn key(path: &Path) -> Vec<u16> {
    let path = verbatim(path).unwrap_or(path.to_owned());
    fold(&wide(path.as_os_str()))
}
/// This path, or a folder it is in, is one of those.
fn within(path: &[u16], all: &HashSet<Vec<u16>>, itself: bool) -> bool {
    let cuts = path
        .iter()
        .enumerate()
        .filter(|(_, u)| **u == u16::from(b'\\'))
        .map(|(n, _)| n);
    (itself && all.contains(path))
        || (!all.is_empty() && cuts.into_iter().any(|n| all.contains(&path[..n])))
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
            Ask::Recycle(what) | Ask::Delete(what) => {
                c.changes = what.iter().map(|p| key(p)).collect()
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
        if matches!(hear, Hear::Progress(_)) && q.len() > 50 {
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
    begun: bool,
    round: u64,
    answers: Option<Vec<(u32, Answer)>>,
    again: bool,
    cancel: Arc<AtomicBool>,
    /// Its questions were answered once for a user who ended it.
    left_out: bool,
    /// The last thing said about it, for one who asks with the same number.
    said: Option<Hear>,
}
impl Entry {
    fn new(window: Option<u64>) -> Self {
        Self {
            window,
            phase: Phase::Queued,
            begun: window.is_none(),
            round: 0,
            answers: None,
            again: false,
            cancel: Arc::default(),
            left_out: false,
            said: None,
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
    /// Jobs of before that were not looked at yet.
    repairs: usize,
    running: usize,
    last: Option<Instant>,
    closing: bool,
}
pub struct Worker {
    engine: Engine,
    /// The program was asked to end.
    leaving: AtomicBool,
    state: Mutex<State>,
    news: Condvar,
    me: Weak<Worker>,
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
    cancel: Arc<AtomicBool>,
    start: Instant,
    told: AtomicU64,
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
            self.worker.say(self.number, Hear::Progress(p))
        }
    }
    fn stop(&self) -> bool {
        self.cancel.load(Relaxed)
    }
    fn leave(&self) -> bool {
        self.worker.leaving.load(Relaxed)
    }
}

impl Worker {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    /// To every window, and kept for those who come later.
    fn say(&self, number: u128, hear: Hear) {
        let mut state = self.state();
        state.windows.values().for_each(|w| w.tell(number, &hear));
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
            if state.closing || (e.cancel.load(Relaxed) && !e.begun) || !self.wanted(&state, number)
            {
                return None;
            }
            let before = state.claims.iter().take_while(|c| c.0 != number);
            let free =
                before.into_iter().all(|c| !c.1.meets(claim)) && (repair || state.repairs == 0);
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
    /// It has begun, or its window is still there.
    fn wanted(&self, state: &State, number: u128) -> bool {
        let e = &state.jobs[&number];
        e.begun || e.window.is_some_and(|w| state.windows.contains_key(&w))
    }
    /// Ask, and block until somebody answers. Nothing when nobody will.
    fn ask(
        &self,
        number: u128,
        questions: Vec<Question>,
        begun: bool,
    ) -> Option<Vec<(u32, Answer)>> {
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
                return Some(give_up);
            }
            if let Some(answers) = e.answers.take() {
                return Some(answers);
            }
            state = self.news.wait(state).unwrap()
        }
    }
    /// One job, from the request to its last word. On a thread of its own.
    fn job(&self, number: u128, what: What, claim: Claim) {
        let mut rest = vec![];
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
                    let Some(answers) = self.ask(number, draft.questions.clone(), false) else {
                        return self.over(number, Hear::Dropped);
                    };
                    turn = match self.turn(number, &claim, false) {
                        Some(turn) => turn,
                        None => return self.over(number, Hear::Dropped),
                    };
                    draft.answer(&*self.engine.sys, &answers);
                }
                let (told, kind) = (draft.told.clone(), draft.plan.kind);
                let (id, not) = match self.engine.begin(draft) {
                    Ok(it) => it,
                    Err(why) => {
                        return self.over(number, Hear::Refused(vec![(PathBuf::new(), why)]))
                    }
                };
                rest = not;
                if let Some(e) = self.state().jobs.get_mut(&number) {
                    e.begun = true
                }
                self.say(number, Hear::Begun(id, kind, told));
                (id, Some(turn), false)
            }
        };
        let kind = self.engine.job(id).map_or(Kind::Copy, |j| j.plan.kind);
        let mut first = resumed;
        while turn.is_some() {
            let cancel = self.state().jobs[&number].cancel.clone();
            let watch = Watcher {
                worker: self,
                number,
                cancel,
                start: Instant::now(),
                told: AtomicU64::new(0),
            };
            let outcome = self.engine.run(id, &watch, resumed);
            drop(turn);
            if std::mem::take(&mut first) {
                self.state().repairs -= 1;
                self.news.notify_all()
            }
            match outcome {
                Outcome::Settled(ends) => {
                    let mut report = self.engine.report(id).unwrap_or(Report {
                        id,
                        kind,
                        done: ends.len() as u32,
                        rest: vec![],
                    });
                    report.rest.append(&mut rest);
                    return self.over(number, Hear::Ended(report));
                }
                Outcome::Waiting(questions) => {
                    let Some(answers) = self.ask(number, questions, true) else {
                        return;
                    };
                    if let Err(why) = self.engine.answer(id, &answers) {
                        self.say(number, Hear::Halted(why))
                    }
                    resumed = false
                }
                Outcome::Halted(why) => {
                    // Its drive may never come back, so nobody waits for this
                    // one. The stamps still say whether a file is the one it
                    // was, when this job goes on.
                    self.let_go(number);
                    self.say(number, Hear::Halted(why));
                    if !self.wait_again(number) {
                        return;
                    }
                    resumed = true
                }
            }
            turn = self.turn(number, &claim, true)
        }
        if first {
            self.state().repairs -= 1;
            self.news.notify_all()
        }
    }
    /// Block until somebody says that it is worth another try.
    fn wait_again(&self, number: u128) -> bool {
        let mut state = self.state();
        let e = state.jobs.get_mut(&number).expect("it is still here");
        (e.phase, e.again) = (Phase::Halted, false);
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

    /// False when this one can only try again with another worker.
    fn hear(&self, window: &Arc<Window>, number: u128, say: Say) -> bool {
        {
            let mut state = self.state();
            if state.closing {
                return false;
            }
            state.last = Some(Instant::now())
        }
        let what = match say {
            Say::Ask(ask) => What::Ask(ask),
            Say::Undo(id) => What::Turn(Kind::Undo, id),
            Say::Redo(id) => What::Turn(Kind::Redo, id),
            other => {
                self.small(window, number, other);
                return true;
            }
        };
        // The same number again is the same job, whoever asks.
        let settled = self
            .engine
            .numbered(number)
            .and_then(|id| self.engine.report(id));
        let mut state = self.state();
        if let Some(e) = state.jobs.get_mut(&number) {
            if let Some(said) = e.said.clone() {
                window.tell(number, &said)
            }
            if !e.begun {
                e.window = Some(window.id)
            }
            return true;
        }
        if let Some(report) = settled {
            window.tell(number, &Hear::Ended(report));
            return true;
        }
        state.jobs.insert(number, Entry::new(Some(window.id)));
        drop(state);
        self.start(number, what);
        true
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
                let mut state = self.state();
                let said = match state.jobs.get_mut(&number) {
                    Some(e) if e.phase != Phase::Over => {
                        e.cancel.store(true, Relaxed);
                        (e.again, e.left_out) = (true, false);
                        None
                    }
                    // It was over before, or no worker has ever begun it.
                    Some(e) => e.said.clone(),
                    None => {
                        let id = self.engine.numbered(number);
                        let report = id.and_then(|id| self.engine.report(id));
                        Some(report.map_or(Hear::Dropped, Hear::Ended))
                    }
                };
                drop(state);
                if let Some(said) = said {
                    window.tell(number, &said)
                }
            }
            Say::Resume => self.state().jobs.values_mut().for_each(|e| e.again = true),
            Say::Past => window.tell(number, &Hear::Past(self.engine.past())),
            Say::SeenLost => {
                let _ = self.engine.seen_lost();
            }
            Say::Never(drives) => {
                let new = drives.is_some();
                let failed = drives.and_then(|d| self.engine.set_never(d).err());
                if new && failed.is_none() {
                    // Jobs may have waited for that.
                    let mut state = self.state();
                    state.jobs.values_mut().for_each(|e| e.again = true)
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
        if self.engine.never().is_none() {
            window.tell(0, &self.never())
        }
        self.state().windows.insert(id, window.clone());
        let writer = window.clone();
        std::thread::spawn(move || writer.write_all());
        let me = self.me.upgrade().expect("somebody is calling");
        std::thread::spawn(move || {
            while let Ok((number, say)) = unframe::<Say>(|into| window.pipe.read(into)) {
                let Some(say) = say else {
                    window.tell(number, &Hear::Unknown);
                    continue;
                };
                if !me.hear(&window, number, say) {
                    break;
                }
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
            return state.running == 0;
        }
        let open = !state.windows.is_empty();
        let busy = |e: &Entry| match e.phase {
            Phase::Working => true,
            // Somebody may still be looking at the question.
            Phase::Queued | Phase::Asking => open,
            Phase::Halted | Phase::Over => false,
        };
        let quiet = state.last.is_none_or(|l| l.elapsed() >= idle);
        if state.running > 0 || state.repairs > 0 || !quiet || state.jobs.values().any(busy) {
            return false;
        }
        self.close(&mut state);
        true
    }
    fn close(&self, state: &mut State) {
        state.closing = true;
        state.windows.values().for_each(|w| w.close());
        self.news.notify_all()
    }
    /// Setup wants to replace the program, or the user signs out. Nothing
    /// begins any more, and what is at work stops at its next safe place: it
    /// stays open, and the next worker goes on with it. True when nothing is
    /// at work and the process is about to end.
    fn leave(&self) -> bool {
        self.leaving.store(true, Relaxed);
        let mut state = self.state();
        self.close(&mut state);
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
    run_with(sys, &home, IDLE, Server::accept, when_asked).map(|_| ())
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
    run_with(sys, home, idle, Server::accept, |_| {})
}
/// With the way in which windows are let in, for a test where that fails, and
/// with a way to hear that the program has to end.
pub(crate) fn run_with(
    sys: Arc<dyn Sys>,
    home: &Path,
    idle: Duration,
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
    let mut server = Server::new(&name)?;
    let worker = Arc::new_cyclic(|me| Worker {
        engine,
        leaving: AtomicBool::new(false),
        state: Mutex::default(),
        news: Condvar::new(),
        me: me.clone(),
    });
    let asked = Arc::downgrade(&worker);
    when_asked(Box::new(move || asked.upgrade().is_none_or(|w| w.leave())));
    let open = worker.engine.open_jobs();
    {
        let mut state = worker.state();
        (state.repairs, state.last) = (open.len(), Some(Instant::now()));
        for id in &open {
            let number = worker.engine.job(*id).map_or(*id, |j| j.plan.number);
            state.jobs.insert(number, Entry::new(None));
        }
    }
    for id in open {
        let number = worker.engine.job(id).map_or(id, |j| j.plan.number);
        worker.start(number, What::Repair(id))
    }
    loop {
        match accept(&mut server, (idle.as_millis() as u32 / 4).clamp(10, 1000)) {
            Ok(Some(pipe)) => worker.welcome(pipe),
            Ok(None) => {}
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
            // Nobody can come just now. That is no reason to leave the jobs,
            // and without any the worker ends soon.
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
        if worker.may_end(idle) {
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
