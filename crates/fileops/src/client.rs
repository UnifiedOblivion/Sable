//! A window's end of the pipe.
//!
//! No call here waits for a disk, for the pipe or for the worker: each puts
//! something into a queue and returns. What the worker says comes to one
//! function, on a thread of this client.
use crate::{job::*, journal::leave_cancel, pipe::*, plan::*, sys::VolumeId, talk::*};
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

/// How long a worker may take to come up.
const COMES_UP: Duration = Duration::from_secs(10);
/// A worker that goes away this often in a row is not asked again.
const BREAKS: u32 = 3;
/// How long nobody is started after a worker that was asked to leave. Whoever
/// asked it wants the lock, looks for it many times a second, and another
/// worker would often have it first. It is far more than an update needs, also
/// on a busy PC. When none comes, or one gives up, the job goes on after that.
const MAKES_WAY: Duration = Duration::from_secs(5);

type Heard = Box<dyn Fn(u128, Hear) + Send + Sync>;
type Start = Box<dyn Fn() -> io::Result<()> + Send + Sync>;

/// Something that was sent and has no last word yet.
struct Sent {
    number: u128,
    say: Say,
    /// The user has ended it since. No worker may begin with it after that,
    /// and each one hears of it until one has had the last word.
    cancelled: bool,
    /// It is on record and waits for its drive, for the journal, or for a
    /// worker that could not be had. Nobody has to be asked for it before the
    /// user says so.
    waits: bool,
}
#[derive(Default)]
struct State {
    queue: VecDeque<(u128, Say)>,
    /// In the order they were asked. When a worker goes away, the next one is
    /// asked again, in the same order and with the same numbers.
    open: Vec<Sent>,
    /// What was said to a worker that may not have heard it. One that is just
    /// going lets a window in and never listens. Then the next one hears this.
    /// "Try again" is in here until it is answered, and all else that is not in
    /// `open` until this worker has said a word.
    unheard: Vec<(u128, Say)>,
    /// This worker has said something.
    greeted: bool,
    /// When the last worker went, if it went because it was asked to.
    left: Option<Instant>,
    pipe: Option<Arc<Pipe>>,
    closed: bool,
    /// The thread that talks has ended.
    ended: bool,
}
impl State {
    /// Whether a worker is needed at all.
    fn nothing_to_say(&self) -> bool {
        self.queue.is_empty() && self.open.iter().all(|s| s.waits)
    }
    /// Take out the lists of drives that a newer one has replaced. The last
    /// one the user has made is the one that holds.
    fn replaced(&mut self) -> Vec<u128> {
        let lists = self.open.iter();
        let mut old: Vec<u128> = lists
            .filter(|s| matches!(s.say, Say::Never(Some(_))))
            .map(|s| s.number)
            .collect();
        old.pop();
        self.open.retain(|s| !old.contains(&s.number));
        old
    }
    /// What the next worker is asked first. An answer was meant for the one
    /// who asked, and that one is gone.
    fn again(&mut self) {
        let mut queue = std::mem::take(&mut self.queue);
        queue.retain(|(n, say)| match say {
            Say::Answer(..) => false,
            // It says so itself, or it was to be asked by the last one.
            say => {
                let mut sent = self.open.iter().filter(|s| s.number == *n);
                !sent.any(|s| s.cancelled || has_an_answer(say))
            }
        });
        let first = self.open.iter().map(|s| {
            let say = if s.cancelled { &Say::Cancel } else { &s.say };
            (s.number, say.clone())
        });
        self.queue = first.chain(queue).collect()
    }
}
struct Inner {
    home: PathBuf,
    name: String,
    state: Mutex<State>,
    news: Condvar,
    heard: Heard,
    start: Start,
}
/// One for each window, or one for all of a process. Goes with it: jobs that
/// have begun go on, and those that have not are forgotten.
pub struct Client(Arc<Inner>);
impl Client {
    /// `home` is the folder with the journal. `heard` is called for all that
    /// the worker says, also about jobs of other windows, one after the other.
    /// It must not take long: post a message and return. `start` starts a
    /// worker, and is called when there is none and something is asked. While
    /// Sable itself is being closed it has to say no.
    pub fn new(
        home: &Path,
        start: impl Fn() -> io::Result<()> + Send + Sync + 'static,
        heard: impl Fn(u128, Hear) + Send + Sync + 'static,
    ) -> Self {
        let inner = Arc::new(Inner {
            home: home.to_owned(),
            name: name(home),
            state: Mutex::default(),
            news: Condvar::new(),
            heard: Box::new(heard),
            start: Box::new(start),
        });
        let me = inner.clone();
        std::thread::spawn(move || {
            me.clone().talk();
            // Whoever closes the window may wait for this.
            me.leave_word();
            me.state.lock().unwrap().ended = true;
            me.news.notify_all()
        });
        Self(inner)
    }
    fn put(&self, number: u128, say: Say) {
        self.0.state.lock().unwrap().queue.push_back((number, say));
        self.0.news.notify_all()
    }
    /// With a number of its own, by which everything about it is known.
    fn send(&self, say: Say) -> u128 {
        let number = windows::core::GUID::new()
            .map(|g| g.to_u128())
            .unwrap_or_else(|_| unique());
        self.put(number, say);
        number
    }
    /// Copy, move, rename, delete, or make a folder. First comes `Asked` when
    /// there is something to decide, then `Begun`, `Progress` and `Ended`.
    pub fn ask(&self, ask: Ask) -> u128 {
        self.send(Say::Ask(ask))
    }
    /// Take a job back. The number is a new one: this is a job like any other.
    pub fn undo(&self, id: JobId) -> u128 {
        self.send(Say::Undo(id))
    }
    pub fn redo(&self, id: JobId) -> u128 {
        self.send(Say::Redo(id))
    }
    /// To `Asked`, with the round that came with it. What is left open is
    /// asked again.
    pub fn answer(&self, number: u128, round: u64, answers: Vec<(u32, Answer)>) {
        self.put(number, Say::Answer(round, answers))
    }
    /// End a job, or close its question. Files that are done stay done. Also
    /// for a job that another window has asked for. It is never lost: when no
    /// worker hears it, it goes on record before anything is said.
    pub fn cancel(&self, number: u128) {
        let mut state = self.0.state.lock().unwrap();
        let sent = state.open.iter_mut().find(|s| s.number == number);
        if let Some(sent) = sent {
            (sent.cancelled, sent.waits) = (true, false)
        } else {
            state.open.push(Sent {
                number,
                say: Say::Cancel,
                cancelled: true,
                waits: false,
            })
        }
        state.queue.push_back((number, Say::Cancel));
        self.0.news.notify_all()
    }
    /// The report of this job was shown to the user. No window hears of it
    /// again.
    pub fn seen(&self, id: JobId) {
        self.send(Say::Seen(id));
    }
    /// Comes back as `Past`: what can be taken back, the newest first.
    pub fn past(&self) -> u128 {
        self.send(Say::Past)
    }
    /// Comes back as `Holders`.
    pub fn holders(&self, path: PathBuf) -> u128 {
        self.send(Say::Holders(path))
    }
    /// Comes back as `OnDrive`, with the numbers of the jobs that have to end
    /// before this drive can go. Without a job, the worker holds nothing.
    pub fn on_drive(&self, path: PathBuf) -> u128 {
        self.send(Say::OnDrive(path))
    }
    /// A drive has come back: try again what waits for it. Also starts a
    /// worker and hears all there is to hear, for a window that has just come
    /// and for which `journal::has_news`. A job whose drive fails for file
    /// after file is let alone.
    pub fn resume(&self) {
        self.send(Say::Resume);
    }
    /// The user has pressed "Try again" for this job. It goes on whatever it
    /// waits for, and what else waits for a drive is tried as well.
    pub fn again(&self, number: u128) {
        self.send(Say::Again(number));
    }
    pub fn seen_lost(&self) {
        self.send(Say::SeenLost);
    }
    /// Comes back as `Never`. With a list, that is the new one.
    pub fn never(&self, drives: Option<Vec<VolumeId>>) -> u128 {
        self.send(Say::Never(drives))
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.closed = true;
        self.0.news.notify_all();
        // The program may end right after this, and what the user has ended is
        // not on record yet. That takes a moment, and never longer.
        if state.open.iter().any(|s| s.cancelled) {
            let moment = Duration::from_secs(1);
            let talks = |s: &mut State| !s.ended;
            let waited = self.0.news.wait_timeout_while(state, moment, talks);
            state = waited.unwrap().0
        }
        if let Some(pipe) = &state.pipe {
            pipe.close()
        }
    }
}
/// Only for a Windows that cannot make a random number.
fn unique() -> u128 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    now.as_nanos() << 32 | u128::from(std::process::id())
}
/// The worker answers this one, so it is asked again when the worker goes.
fn has_an_answer(say: &Say) -> bool {
    let has_none = matches!(
        say,
        Say::Answer(..) | Say::Cancel | Say::SeenLost | Say::Seen(_) | Say::Leave
    );
    !has_none && !is_try_again(say)
}
/// It is said until a worker has heard it, and no window waits for that.
fn is_try_again(say: &Say) -> bool {
    matches!(say, Say::Resume | Say::Again(_))
}
fn is_the_last_word(hear: &Hear) -> bool {
    !matches!(
        hear,
        Hear::Hello(_)
            | Hear::Lost(_)
            | Hear::Strange(_)
            | Hear::Queued
            | Hear::Waits(_)
            | Hear::Asked(..)
            | Hear::Begun(..)
            | Hear::Progress(..)
            | Hear::Halted(_)
            | Hear::Leaving
    )
}
impl Inner {
    /// The thread that connects and writes.
    fn talk(self: Arc<Self>) {
        let mut breaks = 0;
        loop {
            // Nothing to say: no worker is needed.
            let mut state = self.state.lock().unwrap();
            while state.nothing_to_say() && !state.closed {
                state = self.news.wait(state).unwrap()
            }
            if state.closed {
                return;
            }
            // One that has gone away at once may do so again. A moment later
            // there may be another one.
            if breaks > 0 {
                let moment = Duration::from_millis(100) * breaks;
                let closed = |s: &mut State| !s.closed;
                drop(self.news.wait_timeout_while(state, moment, closed).unwrap())
            } else {
                drop(state)
            }
            let pipe = match if breaks < BREAKS {
                self.connect()
            } else {
                Err(io::ErrorKind::BrokenPipe.into())
            } {
                Ok(pipe) => Arc::new(pipe),
                Err(e) => {
                    breaks = 0;
                    self.nobody(&e);
                    continue;
                }
            };
            let replaced = {
                let mut state = self.state.lock().unwrap();
                state.pipe = Some(pipe.clone());
                let replaced = state.replaced();
                state.again();
                if state.closed {
                    pipe.close()
                }
                replaced
            };
            for n in replaced {
                (self.heard)(n, Hear::Dropped)
            }
            let reader = {
                let (me, pipe) = (self.clone(), pipe.clone());
                std::thread::spawn(move || me.listen(&pipe))
            };
            self.write_to(&pipe);
            pipe.close();
            // It says whether anything came to an end meanwhile.
            breaks = if reader.join().unwrap_or(false) {
                0
            } else {
                breaks + 1
            };
            let mut state = self.state.lock().unwrap();
            state.pipe = None;
            state.greeted = false;
            let first = std::mem::take(&mut state.unheard).into_iter();
            let then = std::mem::take(&mut state.queue).into_iter();
            let then = then.filter(|(_, s)| !matches!(s, Say::Answer(..)));
            state.queue = first.chain(then).collect();
            drop(state);
            self.leave_word()
        }
    }
    /// Nobody is there who could hear that the user has ended something, or
    /// nobody has said yet that it is over. The next worker finds it on the
    /// disk, whoever starts that one and whenever.
    fn leave_word(&self) {
        let state = self.state.lock().unwrap();
        let ended: Vec<u128> = state
            .open
            .iter()
            .filter(|s| s.cancelled)
            .map(|s| s.number)
            .collect();
        drop(state);
        for n in ended {
            // Then only this window knows it, and says it again.
            let _ = leave_cancel(&self.home, n);
        }
    }
    fn write_to(&self, pipe: &Pipe) {
        loop {
            let mut state = self.state.lock().unwrap();
            let (number, say) = loop {
                if state.pipe.is_none() {
                    return;
                }
                if state.closed {
                    // The window goes. Only what it has ended is still said.
                    state.queue.retain(|(_, say)| *say == Say::Cancel)
                }
                match state.queue.pop_front() {
                    Some(it) => break it,
                    None if state.closed => return,
                    None => state = self.news.wait(state).unwrap(),
                }
            };
            if has_an_answer(&say) && !state.open.iter().any(|s| s.number == number) {
                let say = say.clone();
                state.open.push(Sent {
                    number,
                    say,
                    cancelled: false,
                    waits: false,
                })
            }
            // What has an answer is in `open`, and so is what was ended. What has
            // none was only of use to that worker, but for these.
            let again = is_try_again(&say);
            let keep = again || matches!(say, Say::SeenLost | Say::Seen(_));
            if keep && (!state.greeted || again) {
                state.unheard.push((number, say.clone()))
            }
            drop(state);
            if pipe.write(&frame(number, &say)).is_err() {
                // Whatever that worker has said, it did not hear this.
                if keep {
                    let mut state = self.state.lock().unwrap();
                    state.unheard.retain(|u| u.0 != number);
                    state.queue.push_front((number, say))
                }
                return;
            }
        }
    }
    /// The thread that reads. True when something came to its end, or as far as
    /// it can come now.
    fn listen(&self, pipe: &Pipe) -> bool {
        let (mut good, mut leaves) = (false, false);
        while let Ok((number, hear)) = unframe::<Hear>(|into| pipe.read(into)) {
            // Something of a newer worker that this window cannot know.
            let Some(hear) = hear else { continue };
            // It has heard "try again", and that is all this says.
            let answers = number != 0 && matches!(hear, Hear::Hello(_));
            {
                let mut state = self.state.lock().unwrap();
                // It stays for a while, and listens. But its time may end
                // before it has come to what is said later.
                state.greeted = true;
                let open = |(n, say): &(u128, Say)| is_try_again(say) && *n != number;
                state.unheard.retain(open);
                good |= answers;
                let waits = matches!(hear, Hear::Halted(_));
                leaves |= hear == Hear::Leaving;
                good |= waits || leaves;
                if is_the_last_word(&hear) {
                    good = true;
                    state.open.retain(|s| s.number != number)
                } else if let Some(s) = state.open.iter_mut().find(|s| s.number == number) {
                    s.waits = waits
                }
            }
            if !answers {
                (self.heard)(number, hear)
            }
        }
        let mut state = self.state.lock().unwrap();
        state.pipe = None;
        state.left = leaves.then(Instant::now);
        drop(state);
        self.news.notify_all();
        good
    }
    fn connect(&self) -> io::Result<Pipe> {
        let left = self.state.lock().unwrap().left;
        let mut begun = Instant::now();
        let mut started = None;
        loop {
            match Pipe::connect(&self.name) {
                Ok(pipe) => return Ok(pipe),
                // Taken by somebody who is not Sable.
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(e),
                Err(e) if begun.elapsed() > COMES_UP => return Err(e),
                Err(_) => {}
            }
            if self.state.lock().unwrap().closed {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if left.is_some_and(|l| l.elapsed() < MAKES_WAY) {
                // Whoever comes up meanwhile is asked, and has its whole time.
                begun = Instant::now()
            // One that was ending may have been in the way of the first.
            } else if started.is_none_or(|s: Instant| s.elapsed() > Duration::from_secs(4)) {
                (self.start)()?;
                started = Some(Instant::now())
            }
            std::thread::sleep(Duration::from_millis(20))
        }
    }
    /// There is no worker. Whoever asked is told, and can ask again. A job that
    /// only waits is on record, and nobody has asked for it just now. That one
    /// was ended is on record as well before anything is said, and stays here
    /// for the next worker.
    fn nobody(&self, e: &io::Error) {
        self.leave_word();
        let mut state = self.state.lock().unwrap();
        let (mut waits, open): (Vec<_>, Vec<_>) = std::mem::take(&mut state.open)
            .into_iter()
            .partition(|s| s.waits);
        let mut all: Vec<u128> = open.iter().map(|s| s.number).collect();
        let ended = open.into_iter().filter(|s| s.cancelled);
        waits.extend(ended.map(|s| Sent { waits: true, ..s }));
        for (n, say) in state.queue.drain(..) {
            // Retry has its own acknowledgement number. Report a failed
            // start to the job the person retried, even if it was waiting.
            if let Say::Again(job) = say {
                if !all.contains(&job) {
                    all.push(job);
                }
                continue;
            }
            let known = all.contains(&n) || waits.iter().any(|s| s.number == n);
            if has_an_answer(&say) && !known {
                all.push(n)
            }
        }
        state.open = waits;
        drop(state);
        let code = e.raw_os_error().unwrap_or(0) as u32;
        all.into_iter()
            .for_each(|n| (self.heard)(n, Hear::NoWorker(code)))
    }
}
