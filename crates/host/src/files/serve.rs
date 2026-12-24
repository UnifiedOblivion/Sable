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
pub const RETURNS: Duration = Duration::from_millis(200);
/// Nobody waits longer than this, whatever somebody says.
const LONGEST: Duration = Duration::from_secs(30);
/// The name that a program in this folder asks at, and is asked at.
pub fn name() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(platform_win::pipe::name("open", exe.parent()?))
}

/// One thing that somebody wants to see, on its whole way from the program
/// that Windows starts to the window. Any process on that way may end or hang.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Errand {
    /// Whoever hears of it twice shows it once.
    pub number: u128,
    /// Nothing may become visible after this: File Explorer shows it then.
    pub by: Instant,
}
impl Errand {
    /// A new one, that may take so long.
    pub fn within(time: Duration) -> Self {
        // Windows has never refused one. Without it the clock is as good.
        let number = windows::core::GUID::new().map_or_else(
            |_| {
                let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
                since.map_or(0, |t| t.as_nanos()) << 32 | u128::from(std::process::id())
            },
            |id| id.to_u128(),
        );
        Self {
            number,
            by: Instant::now() + time,
        }
    }
}
/// Shows something in time, or says that it does not.
pub type Show = Arc<dyn Fn(&Ask, Errand) -> Option<isize> + Send + Sync>;
/// The questions of the last minutes with their answers. One that comes twice
/// is shown once.
type Known = Mutex<Vec<(u128, Arc<Mutex<Outcome>>)>>;
const REMEMBERED: usize = 256;
#[derive(Default)]
struct Outcome {
    answer: Option<Answer>,
    /// Whoever asked has said that it knows of the window.
    heard: bool,
}
/// Told to a window that was shown for somebody who never heard of it, with
/// the errand's number. The process that asked may have been held up for so
/// long that it has turned to File Explorer. The window goes again, unless
/// it was there before or somebody has used it.
pub fn unheard() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe {
        windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(windows::core::w!(
            "Sable.Files.Unheard"
        ))
    })
}
fn take_back(window: isize, number: u128) {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::PostMessageW,
    };
    let number = WPARAM(number as usize);
    unsafe {
        let _ = PostMessageW(Some(HWND(window as _)), unheard(), number, LPARAM(0));
    }
}

/// The end that is asked, from when it is made until it is dropped. It sleeps
/// until somebody connects.
pub struct Serving {
    end: End,
    worker: Option<JoinHandle<()>>,
    /// Everybody who is being answered holds one of these.
    inside: Arc<()>,
}
impl Serving {
    /// Where another process still has the name, once it lets go of it.
    pub fn start(name: String, show: Show) -> Option<Self> {
        Self::over(name, show, true)
    }
    /// Only where nobody has the name.
    pub fn first(name: String, show: Show) -> Option<Self> {
        Self::over(name, show, false)
    }
    fn over(name: String, show: Show, waits: bool) -> Option<Self> {
        let end = End::new().ok()?;
        let (ended, inside) = (end.clone(), Arc::new(()));
        // It answers from here on, if nobody has the name. Whoever watches
        // over folders for the Sable before this one asks for that.
        let first = Server::new(&name, end.clone()).ok();
        if first.is_none() && !waits {
            return None;
        }
        let one = inside.clone();
        let worker = std::thread::Builder::new()
            .name("folders asked for".into())
            .spawn(move || {
                if let Some(server) = first.or_else(|| taken(&name, &ended)) {
                    serve(server, &show, &one)
                }
            })
            .ok()?;
        Some(Self {
            end,
            worker: Some(worker),
            inside,
        })
    }
    /// Nobody can ask from here on, and the name is free. True while somebody
    /// who came before that still waits for an answer.
    pub fn close(mut self) -> bool {
        self.stop();
        Arc::strong_count(&self.inside) > 1
    }
    fn stop(&mut self) {
        self.end.end();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Drop for Serving {
    fn drop(&mut self) {
        self.stop()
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
fn serve(mut server: Server, show: &Show, inside: &Arc<()>) {
    let known = Arc::new(Known::default());
    // Windows can refuse one connection and take the next. It is not asked
    // for ever: each time costs a moment, and nobody has to wait for it.
    let mut failed = 0;
    while failed < 100 {
        match server.accept() {
            Ok(Some(pipe)) => {
                failed = 0;
                let (known, show, one) = (known.clone(), show.clone(), inside.clone());
                // Twenty folders opened at once are twenty that ask.
                let _ = std::thread::Builder::new()
                    .name("folder asked for".into())
                    .spawn(move || {
                        let _ = answer(&pipe, &known, &show);
                        drop(one)
                    });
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
    // The window may have come at the very last moment. Whoever asked waits a
    // little longer for the word than for the window, and must not find the
    // pipe closed before it has read that word.
    let tell = |last: Answer| {
        let heard = Instant::now() + RETURNS;
        pipe.write(&last.frame(number), heard)?;
        if let Answer::Shown(_) = last {
            next_answer(&mut |to| pipe.read(to, heard))?;
        }
        pipe.finish(heard);
        Ok(())
    };
    let Some(ask) = ask else {
        // A newer Sable asks for something that this one does not know.
        return tell(Answer::No);
    };
    // The time that is left is counted from here. The other says how much it
    // is only after this, so this side is never the later one, however long
    // it is held up before it reads that.
    let from = Instant::now();
    pipe.write(&Answer::Ready.frame(number), by)?;
    let (of, Some(Answer::Go(left))) = next_answer(&mut |to| pipe.read(to, by))? else {
        return Ok(());
    };
    if of != number {
        return Ok(());
    }
    let by = from + Duration::from_millis(left.into()).min(LONGEST);
    // Whoever asks the same once more waits until this one is done.
    let one = once(known, number);
    let mut one = one.lock().unwrap_or_else(|e| e.into_inner());
    let last = *one
        .answer
        .get_or_insert_with(|| show(&ask, Errand { number, by }).map_or(Answer::No, Answer::Shown));
    let told = tell(last);
    if let Answer::Shown(window) = last {
        one.heard |= told.is_ok();
        if !one.heard {
            one.answer = Some(Answer::No);
            take_back(window, number)
        }
    }
    told
}
fn once(known: &Known, number: u128) -> Arc<Mutex<Outcome>> {
    let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, answer)) = known.iter().find(|k| k.0 == number) {
        return answer.clone();
    }
    let answer = Arc::<Mutex<Outcome>>::default();
    known.push((number, answer.clone()));
    let more = known.len().saturating_sub(REMEMBERED);
    known.drain(..more);
    answer
}

/// What became of a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// By this window.
    Shown(isize),
    /// It cannot be shown there, or not in time.
    No,
    /// No Sable of this folder runs.
    Nobody,
}
/// Ask whoever has the name, and wait until `heard` for the last word. That is
/// later than the errand's own time, by what the word needs to come back.
pub fn ask_running(name: &str, ask: &Ask, errand: Errand, heard: Instant) -> Told {
    // One that ends in the middle may have a follower: that is what an update
    // looks like. The number is the same, so nothing opens twice.
    for _ in 0..2 {
        let pipe = match Pipe::connect(name, heard) {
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
        match talk(&pipe, ask, errand, heard) {
            Ok(Some(window)) => return Told::Shown(window),
            Err(e) if Instant::now() < heard && e.kind() != io::ErrorKind::TimedOut => {}
            _ => return Told::No,
        }
    }
    Told::No
}
fn talk(pipe: &Pipe, ask: &Ask, errand: Errand, heard: Instant) -> io::Result<Option<isize>> {
    let number = errand.number;
    // Windows started this process for a click or a key, so it may bring a
    // window forward. Sable, in the background, may only do it with this.
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
        let _ = AllowSetForegroundWindow(pipe.other);
    }
    let hear = || {
        let (of, answer) = next_answer(&mut |to| pipe.read(to, heard))?;
        let answer = answer.filter(|_| of == number);
        answer.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))
    };
    pipe.write(&ask.frame(number), heard)?;
    if hear()? != Answer::Ready {
        return Ok(None);
    }
    // With nothing left it is asked all the same. It shows nothing then, but
    // says so if it has shown this before the connection broke.
    let left = errand.by.saturating_duration_since(Instant::now());
    let go = Answer::Go(left.as_millis() as u32);
    pipe.write(&go.frame(number), heard)?;
    let Answer::Shown(window) = hear()? else {
        return Ok(None);
    };
    // Where this does not arrive, the other takes the window back.
    pipe.write(&Answer::Heard.frame(number), heard)?;
    Ok(Some(window))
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
    /// Ask with so much time left, as `--open` does with a second.
    fn asks_for(name: &str, ask: &Ask, left: Duration) -> Told {
        let errand = Errand::within(left.saturating_sub(RETURNS));
        ask_running(name, ask, errand, Instant::now() + left)
    }
    fn asks(name: &str, ask: &Ask) -> Told {
        asks_for(name, ask, LIMIT)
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
        while asks(&name, &folder(99)) == Told::Nobody {
            std::thread::sleep(Duration::from_millis(1))
        }
        std::thread::scope(|threads| {
            for i in 0..20 {
                let name = &name;
                threads.spawn(move || {
                    let told = asks_for(name, &folder(i), LIMIT * 10);
                    assert_eq!(told, Told::Shown(7))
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
        assert_eq!(asks(&name, &Ask::Home), Told::Nobody);
        // A server that takes the connection and does not say a word.
        let end = End::new().unwrap();
        let mut stuck = Server::new(&name, end).unwrap();
        let from = Instant::now();
        assert_eq!(asks(&name, &Ask::Home), Told::No);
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
            match asks(&name, &Ask::Home) {
                Told::Nobody => std::thread::sleep(Duration::from_millis(1)),
                told => break told,
            }
        };
        assert_eq!(told, Told::No);
        // Nothing is left of it, and it does not take long to end.
        let from = Instant::now();
        drop(serving);
        assert!(from.elapsed() < LIMIT);
        assert_eq!(asks(&name, &Ask::Home), Told::Nobody);
    }
    /// Its window takes half a second. Whoever asks with less than that left
    /// goes to File Explorer, and then nothing comes from here as well.
    #[test]
    fn nothing_is_shown_once_the_other_has_given_up() {
        let (name, shown) = (fresh(), Arc::new(AtomicU32::new(0)));
        let to = shown.clone();
        let slow: Show = Arc::new(move |_, e| {
            let ready = Instant::now() + LIMIT / 2;
            std::thread::sleep(ready.min(e.by).saturating_duration_since(Instant::now()));
            (ready < e.by).then(|| to.fetch_add(1, SeqCst) as isize)
        });
        let _serving = Serving::start(name.clone(), slow).unwrap();
        while asks(&name, &Ask::Home) == Told::Nobody {
            std::thread::sleep(Duration::from_millis(1))
        }
        assert_eq!(shown.swap(0, SeqCst), 1, "it has time enough in a second");
        for left in [20, 150, 300, 450] {
            let left_over = Duration::from_millis(left);
            assert_eq!(asks_for(&name, &folder(1), left_over), Told::No);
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
        let errand = Errand {
            number: 42,
            by: soon(),
        };
        let show: Show = Arc::new(move |_, e| {
            assert!(e.number == 42 && e.by <= errand.by);
            Some(to.fetch_add(1, SeqCst) as isize)
        });
        let known = Known::default();
        for _ in 0..2 {
            std::thread::scope(|threads| {
                let asks = threads.spawn(|| {
                    let pipe = Pipe::connect(&name, soon()).unwrap();
                    talk(&pipe, &Ask::Home, errand, soon()).unwrap()
                });
                let pipe = server.accept().unwrap().unwrap();
                answer(&pipe, &known, &show).unwrap();
                assert_eq!(asks.join().unwrap(), Some(0));
            });
        }
        assert_eq!(count.load(SeqCst), 1);
        // Only so many are remembered.
        (0..1000).for_each(|i| drop(once(&known, i)));
        assert_eq!(known.lock().unwrap().len(), REMEMBERED);
    }
    /// Nobody new comes in, and whoever is there still gets an answer.
    #[test]
    fn the_door_closes_behind_the_last_one() {
        let (name, busy) = (fresh(), Arc::new(OnceLock::new()));
        let is_busy = busy.clone();
        let slow: Show = Arc::new(move |_, _| {
            is_busy.get_or_init(|| ());
            std::thread::sleep(LIMIT / 5);
            Some(7)
        });
        let serving = Serving::first(name.clone(), slow).unwrap();
        assert!(Serving::first(name.clone(), Arc::new(|_, _| None)).is_none());
        std::thread::scope(|threads| {
            let one = threads.spawn(|| asks(&name, &Ask::Home));
            busy.wait();
            assert!(serving.close(), "somebody is inside");
            assert_eq!(asks(&name, &Ask::Home), Told::Nobody);
            assert_eq!(one.join().unwrap(), Told::Shown(7));
        });
        let serving = Serving::first(name, Arc::new(|_, _| None)).unwrap();
        assert!(!serving.close());
    }
    /// Whoever asked is held up as the window comes, and goes on too late. It
    /// has never heard of the window, so nobody is told of it later either.
    #[test]
    fn a_window_that_nobody_heard_of_is_forgotten() {
        let name = fresh();
        let mut server = Server::new(&name, End::new().unwrap()).unwrap();
        let known = Known::default();
        let show: Show = Arc::new(|_, _| Some(0));
        let mut told = |heard: Duration| {
            std::thread::scope(|threads| {
                let asks = threads.spawn(|| {
                    let pipe = Pipe::connect(&name, soon()).unwrap();
                    pipe.write(&Ask::Home.frame(5), soon()).unwrap();
                    let hear = || next_answer(&mut |to| pipe.read(to, soon())).unwrap().1;
                    assert_eq!(hear(), Some(Answer::Ready));
                    pipe.write(&Answer::Go(500).frame(5), soon()).unwrap();
                    let last = hear();
                    std::thread::sleep(heard);
                    (last, pipe.write(&Answer::Heard.frame(5), soon()).is_ok())
                });
                let pipe = server.accept().unwrap().unwrap();
                let told = answer(&pipe, &known, &show).is_ok();
                drop(pipe);
                (asks.join().unwrap(), told)
            })
        };
        let late = told(RETURNS + RETURNS / 2);
        assert_eq!(late, ((Some(Answer::Shown(0)), false), false));
        let (last, _) = told(Duration::ZERO);
        assert_eq!(last.0, Some(Answer::No));
    }
    /// The first copy ends after it has said that it is there. The question
    /// goes to the one that has come after it.
    #[test]
    fn a_question_outlives_the_sable_it_was_put_to() {
        let name = fresh();
        let mut first = Server::new(&name, End::new().unwrap()).unwrap();
        std::thread::scope(|threads| {
            let asks = threads.spawn(|| asks(&name, &Ask::Home));
            let pipe = first.accept().unwrap().unwrap();
            let mut second = first;
            let (number, _) = next_ask(&mut |to| pipe.read(to, soon())).unwrap();
            pipe.write(&Answer::Ready.frame(number), soon()).unwrap();
            drop(pipe);
            let pipe = second.accept().unwrap().unwrap();
            let show: Show = Arc::new(|_, _| Some(1));
            answer(&pipe, &Known::default(), &show).unwrap();
            assert_eq!(asks.join().unwrap(), Told::Shown(1));
        });
    }
}
