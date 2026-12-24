//! How a folder gets from the program Windows starts to the Sable that runs.
//!
//! The one that asks waits a second at the most and then turns to File
//! Explorer. So the one that is asked says first that it is there, and does
//! nothing until it hears that the other still waits: a Sable that was stuck
//! never opens a folder late, beside the window that Explorer has opened.
use super::ask::{next_answer, next_ask, Answer, Ask};
use platform_win::pipe::{End, Pipe, Server};
use std::{
    io,
    sync::{Arc, Mutex, OnceLock},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// From the question to the last word.
pub const LIMIT: Duration = Duration::from_secs(1);
/// What is kept of that for the last word itself. A window that comes at the
/// last moment must not be taken for none because the PC is busy: whoever
/// asked would open the folder once more.
const RETURNS: Duration = Duration::from_millis(200);
/// The name that a program in this folder asks at, and is asked at.
pub fn name() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(platform_win::pipe::name("open", exe.parent()?))
}

/// Shows something by then, or says that it does not. After that time it must
/// show nothing: File Explorer does by then.
pub type Show = Arc<dyn Fn(&Ask, Instant) -> Option<isize> + Send + Sync>;
/// The questions of the last minutes with their answers. One that comes twice
/// is shown once.
type Known = Mutex<Vec<(u128, Arc<OnceLock<Answer>>)>>;
const REMEMBERED: usize = 32;

/// The end that is asked, from when it is made until it is dropped. It sleeps
/// until somebody connects.
pub struct Serving {
    end: End,
    worker: Option<JoinHandle<()>>,
}
impl Serving {
    pub fn start(name: String, show: Show) -> Option<Self> {
        let end = End::new().ok()?;
        let ended = end.clone();
        // It answers from here on, if nobody has the name. Whoever watches
        // over folders for the Sable before this one asks for that.
        let first = Server::new(&name, end.clone()).ok();
        let worker = std::thread::Builder::new()
            .name("folders asked for".into())
            .spawn(move || {
                if let Some(server) = first.or_else(|| taken(&name, &ended)) {
                    serve(server, &show)
                }
            })
            .ok()?;
        Some(Self {
            end,
            worker: Some(worker),
        })
    }
}
impl Drop for Serving {
    fn drop(&mut self) {
        self.end.end();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
/// The name, once a Sable that is just closing has let go of it. Somebody
/// else may have it for good: without it, whoever asks finds nobody here and
/// opens the folder without this Sable.
fn taken(name: &str, end: &End) -> Option<Server> {
    const TRIES: u32 = 30;
    for _ in 0..TRIES {
        if let Ok(server) = Server::new(name, end.clone()) {
            return Some(server);
        }
        if end.comes_within(1000) {
            return None;
        }
    }
    None
}
fn serve(mut server: Server, show: &Show) {
    let known = Arc::new(Known::default());
    // Windows can refuse one connection and take the next. It is not asked
    // for ever: each time costs a moment, and nobody has to wait for it.
    let mut failed = 0;
    while failed < 100 {
        match server.accept() {
            Ok(Some(pipe)) => {
                failed = 0;
                let (known, show) = (known.clone(), show.clone());
                // Twenty folders opened at once are twenty that ask.
                let _ = std::thread::Builder::new()
                    .name("folder asked for".into())
                    .spawn(move || answer(&pipe, &known, &show));
            }
            Ok(None) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return,
            Err(_) => failed += 1,
        }
    }
}
fn answer(pipe: &Pipe, known: &Known, show: &Show) -> io::Result<()> {
    let by = Instant::now() + LIMIT;
    let (number, ask) = next_ask(&mut |to| pipe.read(to, by))?;
    let say = |answer: Answer| pipe.write(&answer.frame(number), by);
    if let Some(ask) = ask {
        say(Answer::Ready)?;
        let (of, Some(Answer::Go(left))) = next_answer(&mut |to| pipe.read(to, by))? else {
            return Ok(());
        };
        if of != number {
            return Ok(());
        }
        // The other's second began before this one's.
        let by = by.min(Instant::now() + Duration::from_millis(left.into()));
        let last = once(known, number);
        let last = last.get_or_init(|| show(&ask, by).map_or(Answer::No, Answer::Shown));
        say(*last)?
    } else {
        // A newer Sable asks for something that this one does not know.
        say(Answer::No)?
    }
    pipe.finish(by);
    Ok(())
}
fn once(known: &Known, number: u128) -> Arc<OnceLock<Answer>> {
    let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, answer)) = known.iter().find(|k| k.0 == number) {
        return answer.clone();
    }
    let answer = Arc::default();
    known.push((number, Arc::clone(&answer)));
    let more = known.len().saturating_sub(REMEMBERED);
    known.drain(..more);
    answer
}

/// What became of a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Shown,
    /// It cannot be shown there, or not in time.
    No,
    /// No Sable of this folder runs.
    Nobody,
}
/// Ask the Sable that runs, and wait for its last word until then.
pub fn ask_running(name: &str, ask: &Ask, by: Instant) -> Told {
    let Ok(number) = windows::core::GUID::new().map(|id| id.to_u128()) else {
        return Told::No;
    };
    // One that ends in the middle may have a follower: that is what an update
    // looks like. The number is the same, so nothing opens twice.
    for _ in 0..2 {
        let pipe = match Pipe::connect(name, by) {
            Ok(pipe) => pipe,
            Err(e) => {
                let none = [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied];
                return if none.contains(&e.kind()) {
                    Told::Nobody
                } else {
                    Told::No
                };
            }
        };
        match talk(&pipe, ask, number, by) {
            Ok(true) => return Told::Shown,
            Err(e) if Instant::now() < by && e.kind() != io::ErrorKind::TimedOut => {}
            _ => return Told::No,
        }
    }
    Told::No
}
fn talk(pipe: &Pipe, ask: &Ask, number: u128, by: Instant) -> io::Result<bool> {
    // Windows started this process for a click or a key, so it may bring a
    // window forward. Sable, in the background, may only do it with this.
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
        let _ = AllowSetForegroundWindow(pipe.other);
    }
    let hear = || {
        let (of, answer) = next_answer(&mut |to| pipe.read(to, by))?;
        let answer = answer.filter(|_| of == number);
        answer.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
    };
    pipe.write(&ask.frame(number), by)?;
    if hear()? != Answer::Ready {
        return Ok(false);
    }
    // Too little to show anything in: File Explorer is asked right away.
    let left = by.saturating_duration_since(Instant::now());
    let Some(left) = left.checked_sub(RETURNS).filter(|left| !left.is_zero()) else {
        return Ok(false);
    };
    pipe.write(&Answer::Go(left.as_millis() as u32).frame(number), by)?;
    Ok(matches!(hear()?, Answer::Shown(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    fn fresh() -> String {
        let id = platform_win::agents::unique().unwrap();
        platform_win::pipe::name("test", &std::env::temp_dir().join(id))
    }
    fn soon() -> Instant {
        Instant::now() + LIMIT
    }
    fn folder(i: u32) -> Ask {
        Ask::Folder(format!(r"C:\{i}").into())
    }
    #[test]
    fn twenty_folders_at_once_are_each_shown_once() {
        let (name, seen) = (fresh(), Arc::new(Mutex::new(vec![])));
        let to = seen.clone();
        let show: Show = Arc::new(move |ask, _| {
            to.lock().unwrap().push(ask.clone());
            Some(7)
        });
        let _serving = Serving::start(name.clone(), show).unwrap();
        // It has its name a moment after it was started.
        while ask_running(&name, &folder(99), soon()) == Told::Nobody {
            std::thread::sleep(Duration::from_millis(1))
        }
        std::thread::scope(|threads| {
            for i in 0..20 {
                let name = &name;
                threads.spawn(move || {
                    let by = Instant::now() + LIMIT * 10;
                    assert_eq!(ask_running(name, &folder(i), by), Told::Shown)
                });
            }
        });
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 21);
        (0..20).for_each(|i| assert!(seen.contains(&folder(i))));
    }
    /// Nobody there, one that cannot, one that is stuck: each is told within
    /// the second, and the stuck one opens nothing once it goes on.
    #[test]
    fn whoever_asks_hears_within_a_second() {
        let name = fresh();
        assert_eq!(ask_running(&name, &Ask::Home, soon()), Told::Nobody);
        // A server that takes the connection and does not say a word.
        let end = End::new().unwrap();
        let mut stuck = Server::new(&name, end).unwrap();
        let from = Instant::now();
        assert_eq!(ask_running(&name, &Ask::Home, soon()), Told::No);
        assert!(from.elapsed() < LIMIT + Duration::from_millis(500));
        // It wakes up now. The question is in its pipe, and nobody is behind.
        let pipe = stuck.accept().unwrap();
        let shown = Arc::new(AtomicU32::new(0));
        let to = shown.clone();
        let show: Show = Arc::new(move |_, _| {
            to.fetch_add(1, SeqCst);
            Some(7)
        });
        if let Some(pipe) = pipe {
            let _ = answer(&pipe, &Known::default(), &show);
        }
        assert_eq!(shown.load(SeqCst), 0);
        drop(stuck);
        let no: Show = Arc::new(|_, _| None);
        let serving = Serving::start(name.clone(), no).unwrap();
        let told = loop {
            match ask_running(&name, &Ask::Home, soon()) {
                Told::Nobody => std::thread::sleep(Duration::from_millis(1)),
                told => break told,
            }
        };
        assert_eq!(told, Told::No);
        // Nothing is left of it, and it does not take long to end.
        let from = Instant::now();
        drop(serving);
        assert!(from.elapsed() < LIMIT);
        assert_eq!(ask_running(&name, &Ask::Home, soon()), Told::Nobody);
    }
    /// Its window takes half a second. Whoever asks with less than that left
    /// goes to File Explorer, and then nothing comes from here as well.
    #[test]
    fn nothing_is_shown_once_the_other_has_given_up() {
        let (name, shown) = (fresh(), Arc::new(AtomicU32::new(0)));
        let to = shown.clone();
        let slow: Show = Arc::new(move |_, by| {
            let ready = Instant::now() + LIMIT / 2;
            std::thread::sleep(ready.min(by).saturating_duration_since(Instant::now()));
            (ready < by).then(|| to.fetch_add(1, SeqCst) as isize)
        });
        let _serving = Serving::start(name.clone(), slow).unwrap();
        while ask_running(&name, &Ask::Home, soon()) == Told::Nobody {
            std::thread::sleep(Duration::from_millis(1))
        }
        assert_eq!(shown.swap(0, SeqCst), 1, "it has time enough in a second");
        for left in [20, 150, 300, 450] {
            let by = Instant::now() + Duration::from_millis(left);
            assert_eq!(ask_running(&name, &folder(1), by), Told::No);
            std::thread::sleep(LIMIT * 3 / 4);
            assert_eq!(shown.load(SeqCst), 0, "with {left} ms left");
        }
    }
    /// A Sable that shows a folder only after the other has given up is told
    /// how long it has, and that is within the second.
    #[test]
    fn the_same_number_is_shown_once_and_told_twice() {
        let name = fresh();
        let mut server = Server::new(&name, End::new().unwrap()).unwrap();
        let count = Arc::new(AtomicU32::new(0));
        let to = count.clone();
        let show: Show = Arc::new(move |_, by| {
            assert!(by <= Instant::now() + LIMIT);
            Some(to.fetch_add(1, SeqCst) as isize)
        });
        let known = Known::default();
        for _ in 0..2 {
            std::thread::scope(|threads| {
                let asks = threads.spawn(|| {
                    let pipe = Pipe::connect(&name, soon()).unwrap();
                    talk(&pipe, &Ask::Home, 42, soon()).unwrap()
                });
                let pipe = server.accept().unwrap().unwrap();
                answer(&pipe, &known, &show).unwrap();
                assert!(asks.join().unwrap());
            });
        }
        assert_eq!(count.load(SeqCst), 1);
        // Only so many are remembered.
        (0..100).for_each(|i| drop(once(&known, i)));
        assert_eq!(known.lock().unwrap().len(), REMEMBERED);
    }
    /// The first copy ends after it has said that it is there. The question
    /// goes to the one that has come after it.
    #[test]
    fn a_question_outlives_the_sable_it_was_put_to() {
        let name = fresh();
        let mut first = Server::new(&name, End::new().unwrap()).unwrap();
        std::thread::scope(|threads| {
            let asks = threads.spawn(|| ask_running(&name, &Ask::Home, soon()));
            let pipe = first.accept().unwrap().unwrap();
            let mut second = first;
            let (number, _) = next_ask(&mut |to| pipe.read(to, soon())).unwrap();
            pipe.write(&Answer::Ready.frame(number), soon()).unwrap();
            drop(pipe);
            let pipe = second.accept().unwrap().unwrap();
            let show: Show = Arc::new(|_, _| Some(1));
            answer(&pipe, &Known::default(), &show).unwrap();
            assert_eq!(asks.join().unwrap(), Told::Shown);
        });
    }
}
