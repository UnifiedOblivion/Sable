//! A window's end of the pipe.
//!
//! No call here waits for a disk, for the pipe or for the worker: each puts
//! something into a queue and returns. What the worker says comes to one
//! function, on a thread of this client.
use crate::{job::*, pipe::*, plan::*, sys::VolumeId, talk::*};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

/// How long a worker may take to come up.
const COMES_UP: Duration = Duration::from_secs(10);
/// A worker that goes away this often in a row is not asked again.
const BREAKS: u32 = 3;

type Heard = Box<dyn Fn(u128, Hear) + Send + Sync>;
type Start = Box<dyn Fn() -> io::Result<()> + Send + Sync>;

#[derive(Default)]
struct State {
    queue: VecDeque<(u128, Say)>,
    /// What was asked and has no last word yet. When a worker goes away, the
    /// next one is asked again, with the same numbers.
    open: BTreeMap<u128, Say>,
    pipe: Option<Arc<Pipe>>,
    closed: bool,
}
struct Inner {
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
    /// worker, and is called when there is none and something is asked.
    pub fn new(
        home: &Path,
        start: impl Fn() -> io::Result<()> + Send + Sync + 'static,
        heard: impl Fn(u128, Hear) + Send + Sync + 'static,
    ) -> Self {
        let inner = Arc::new(Inner {
            name: name(home),
            state: Mutex::default(),
            news: Condvar::new(),
            heard: Box::new(heard),
            start: Box::new(start),
        });
        let me = inner.clone();
        std::thread::spawn(move || me.talk());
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
    /// End a job, or close its question. Files that are done stay done.
    pub fn cancel(&self, number: u128) {
        self.put(number, Say::Cancel)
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
    /// worker, for the open jobs that `journal::has_open_jobs` finds.
    pub fn resume(&self) {
        self.send(Say::Resume);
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
        if let Some(pipe) = &state.pipe {
            pipe.close()
        }
        self.0.news.notify_all()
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
    !matches!(
        say,
        Say::Answer(..) | Say::Cancel | Say::Resume | Say::SeenLost
    )
}
fn is_the_last_word(hear: &Hear) -> bool {
    !matches!(
        hear,
        Hear::Hello(_)
            | Hear::Lost(_)
            | Hear::Queued
            | Hear::Asked(..)
            | Hear::Begun(..)
            | Hear::Progress(_)
            | Hear::Halted(_)
    )
}
impl Inner {
    /// The thread that connects and writes.
    fn talk(self: Arc<Self>) {
        let mut breaks = 0;
        loop {
            // Nothing to say: no worker is needed.
            let mut state = self.state.lock().unwrap();
            while state.queue.is_empty() && state.open.is_empty() && !state.closed {
                state = self.news.wait(state).unwrap()
            }
            if state.closed {
                return;
            }
            drop(state);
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
            {
                let mut state = self.state.lock().unwrap();
                state.pipe = Some(pipe.clone());
                // Again, in the order they were asked. An answer was meant for
                // the one who asked, and that one is gone.
                let again: Vec<_> = state.open.iter().map(|(n, s)| (*n, s.clone())).collect();
                again
                    .into_iter()
                    .rev()
                    .for_each(|it| state.queue.push_front(it));
                if state.closed {
                    pipe.close()
                }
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
            state.queue.retain(|(_, s)| !matches!(s, Say::Answer(..)));
        }
    }
    fn write_to(&self, pipe: &Pipe) {
        loop {
            let mut state = self.state.lock().unwrap();
            let (number, say) = loop {
                if state.closed || state.pipe.is_none() {
                    return;
                }
                match state.queue.pop_front() {
                    Some(it) => break it,
                    None => state = self.news.wait(state).unwrap(),
                }
            };
            if has_an_answer(&say) {
                state.open.insert(number, say.clone());
            }
            drop(state);
            if pipe.write(&frame(number, &say)).is_err() {
                // What has an answer is in `open`, and what has none was only
                // of use to that worker, but for these two.
                if matches!(say, Say::Resume | Say::SeenLost | Say::Cancel) {
                    self.state.lock().unwrap().queue.push_front((number, say))
                }
                return;
            }
        }
    }
    /// The thread that reads. True when something came to its end.
    fn listen(&self, pipe: &Pipe) -> bool {
        let mut good = false;
        while let Ok((number, hear)) = unframe::<Hear>(|into| pipe.read(into)) {
            // Something of a newer worker that this window cannot know.
            let Some(hear) = hear else { continue };
            if is_the_last_word(&hear) {
                good = true;
                self.state.lock().unwrap().open.remove(&number);
            }
            (self.heard)(number, hear)
        }
        self.state.lock().unwrap().pipe = None;
        self.news.notify_all();
        good
    }
    fn connect(&self) -> io::Result<Pipe> {
        let begun = Instant::now();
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
            // One that was ending may have been in the way of the first.
            if started.is_none_or(|s: Instant| s.elapsed() > Duration::from_secs(4)) {
                (self.start)()?;
                started = Some(Instant::now())
            }
            std::thread::sleep(Duration::from_millis(20))
        }
    }
    /// There is no worker. Whoever asked is told, and can ask again.
    fn nobody(&self, e: &io::Error) {
        let mut state = self.state.lock().unwrap();
        let mut all: Vec<u128> = std::mem::take(&mut state.open).into_keys().collect();
        all.extend(
            state
                .queue
                .drain(..)
                .filter(|(_, s)| has_an_answer(s))
                .map(|q| q.0),
        );
        drop(state);
        all.sort();
        all.dedup();
        let code = e.raw_os_error().unwrap_or(0) as u32;
        all.into_iter()
            .for_each(|n| (self.heard)(n, Hear::NoWorker(code)))
    }
}
