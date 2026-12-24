//! Where the windows of Files come in.
//!
//! All of them live in one process, `sable.exe --files`. The Sable that runs
//! asks it over a pipe of its own, as `--open` does where no Sable runs, and
//! both start it where it is not there. It says which window shows what was
//! asked for, or that none does, now or later. What it does not show, whoever
//! asked opens elsewhere, so there is one answer and it is kept to.
use super::{
    ask::Ask,
    serve::{ask_running, Errand, Told, RETURNS},
};
use platform_win::folders::{to_explorer, Leaves};
use std::{
    io,
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{LazyLock, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, PROCESS_CREATION_FLAGS};

/// The role of the windows, and what follows it where they are asked for over
/// the pipe: then nothing opens by itself.
pub const ROLE: &str = "--files";
pub const READY: &str = "--ready";
/// Of the time a word needs from the window back to whoever asked, this much
/// is for the first of its two steps.
const FIRST_STEP: Duration = Duration::from_millis(125);
/// How long a person waits for Files where no Sable runs. Its process is
/// started for it, which takes most of a second when nothing of it is in
/// memory, and more on a PC that has just been turned on.
const ALONE: Duration = Duration::from_secs(5);

/// The name that the process of the windows is asked at.
pub fn name() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(platform_win::pipe::name("files", exe.parent()?))
}
/// The process of the windows, for those who ask it.
pub struct Windows {
    name: Option<String>,
    start: Box<dyn Fn() -> io::Result<Child> + Send + Sync>,
    /// The last one that was started from here.
    started: Mutex<Option<Child>>,
}
pub static WINDOWS: LazyLock<Windows> = LazyLock::new(|| Windows::new(name(), start));

/// Whoever has started Sable in a job would end the windows with it. Not
/// every job lets a process leave.
fn start() -> io::Result<Child> {
    let mut exe = std::env::current_exe()?;
    if is_watched() {
        // Whoever asks may be the test itself.
        exe.set_file_name("sable.exe")
    }
    let start = |flags: PROCESS_CREATION_FLAGS| {
        let mut files = Command::new(&exe);
        files.args([ROLE, READY]).creation_flags(flags.0);
        files.stdin(Stdio::null()).stdout(Stdio::null());
        // A process keeps the folder it is in from being moved or removed,
        // and this one outlives whoever starts it.
        if let Some(own) = exe.parent() {
            files.current_dir(own);
        }
        files.spawn()
    };
    start(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| start(PROCESS_CREATION_FLAGS(0)))
}
fn lives(child: &mut Option<Child>) -> bool {
    let running = |child: &mut Child| matches!(child.try_wait(), Ok(None));
    child.as_mut().is_some_and(running)
}
impl Windows {
    fn new(
        name: Option<String>,
        start: impl Fn() -> io::Result<Child> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            start: Box::new(start),
            started: Mutex::new(None),
        }
    }
    fn started(&self) -> MutexGuard<'_, Option<Child>> {
        self.started.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// One that was started from here is there, and will answer in a moment
    /// if it does not yet.
    fn is_coming(&self) -> bool {
        lives(&mut self.started())
    }
    /// Start it, unless somebody else has done that meanwhile. False when it
    /// cannot be started.
    fn start(&self) -> bool {
        let mut started = self.started();
        if !lives(&mut started) {
            *started = (self.start)()
                .inspect_err(|e| eprintln!("Files did not start: {e}"))
                .ok()
        }
        started.is_some()
    }
    /// The number of the process, once it answers. It is started where there
    /// is none, and waited for until then.
    pub fn there(&self, by: Instant) -> Option<u32> {
        let name = self.name.as_deref()?;
        let mut tried = false;
        loop {
            // It hears nothing after this, and forgets it.
            if let Ok(pipe) = platform_win::pipe::Pipe::connect(name, by) {
                return Some(pipe.other);
            }
            if !self.go_on(&mut tried, by) {
                return None;
            }
        }
    }
    /// Nobody answers yet. Whether it is worth asking again, after a moment.
    /// For one question it is started once: one that ends right away would
    /// end again.
    fn go_on(&self, tried: &mut bool, by: Instant) -> bool {
        if Instant::now() >= by {
            return false;
        }
        if !self.is_coming() && (std::mem::replace(tried, true) || !self.start()) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(4));
        true
    }
    /// Show something in time, or not at all. `heard` is when the word about
    /// it must be back here.
    fn show(&self, ask: &Ask, errand: Errand, heard: Instant) -> Option<isize> {
        let name = self.name.as_deref()?;
        let mut tried = false;
        loop {
            match ask_running(name, ask, errand, heard) {
                Told::Shown(window) => return Some(window),
                Told::No => return None,
                Told::Nobody => {}
            }
            if !self.go_on(&mut tried, errand.by) {
                // The one that ended may have left the name to another.
                return match ask_running(name, ask, errand, heard) {
                    Told::Shown(window) => Some(window),
                    _ => None,
                };
            }
        }
    }
}

/// Show it from the running Sable, in time. The answer is the window that
/// shows it. Nothing means that it is not shown, now or later, and whoever
/// asked lets File Explorer do it.
///
/// This runs on a thread of its own, and several at a time.
pub fn show(ask: &Ask, errand: Errand) -> Option<isize> {
    if let Some(shown) = pretended(&format!("show {ask:?}")) {
        return shown.then_some(1);
    }
    WINDOWS.show(ask, errand, errand.by + FIRST_STEP)
}
/// Show it where no Sable runs: Files alone, without a Dock or a Notch. False
/// when it cannot.
pub fn show_alone(ask: &Ask, number: u128) -> bool {
    if let Some(shown) = pretended(&format!("alone {ask:?}")) {
        return shown;
    }
    let by = Instant::now() + ALONE;
    WINDOWS
        .show(ask, Errand { number, by }, by + RETURNS)
        .is_some()
}
/// The last way out.
pub fn leave(leaves: Leaves) -> bool {
    if is_watched() {
        note(&format!("explorer {leaves:?}"));
        return true;
    }
    to_explorer(leaves)
}

/// A file that a debug build writes each of these into, in place of opening
/// anything. `SHOWS` says how it went: `1` that there was a window as well,
/// `really` that Files is asked for one. File Explorer never is.
const SEEN: &str = "SABLE_FILES_SEEN";
const SHOWS: &str = "SABLE_FILES_SHOWS";
/// This run is a test's. Its windows never take the keyboard.
pub fn is_watched() -> bool {
    cfg!(debug_assertions) && std::env::var_os(SEEN).is_some()
}
/// A window has just become visible.
pub fn came(title: &str) {
    if is_watched() {
        note(&format!("window {title}"))
    }
}
/// What to answer in the place of the windows, in a run that is only watched.
fn pretended(line: &str) -> Option<bool> {
    if !is_watched() {
        return None;
    }
    note(line);
    let shows = std::env::var_os(SHOWS);
    (shows.as_deref() != Some("really".as_ref())).then_some(shows.is_some())
}
fn note(line: &str) {
    use std::io::Write;
    let Some(to) = std::env::var_os(SEEN) else {
        return;
    };
    let mut how = std::fs::OpenOptions::new();
    if let Ok(mut file) = how.create(true).append(true).open(to) {
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::super::serve::{Serving, Show, LIMIT};
    use super::*;
    use std::sync::{
        atomic::{AtomicU32, Ordering::SeqCst},
        Arc,
    };

    fn fresh() -> String {
        let id = platform_win::agents::unique().unwrap();
        platform_win::pipe::name("test", &std::env::temp_dir().join(id))
    }
    /// A process that is there, does nothing and ends with its input.
    fn sleeps() -> io::Result<Child> {
        Command::new("cmd")
            .args(["/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
    }
    fn ends() -> io::Result<Child> {
        Command::new("cmd").args(["/c", "exit"]).spawn()
    }
    fn asks(windows: &Windows, i: u32, left: Duration) -> Option<isize> {
        let errand = Errand::within(left);
        let ask = Ask::Folder(format!(r"C:\{i}").into());
        windows.show(&ask, errand, errand.by + FIRST_STEP)
    }
    fn counts(shown: &Arc<AtomicU32>) -> Show {
        let to = shown.clone();
        Arc::new(move |_, _| Some(to.fetch_add(1, SeqCst) as isize + 1))
    }
    /// Fifty ask while nothing is there. One process is started for all, and
    /// each of them gets its window once the process answers.
    #[test]
    fn fifty_that_ask_at_once_start_one_process() {
        let (name, starts) = (fresh(), Arc::new(AtomicU32::new(0)));
        let shown = Arc::new(AtomicU32::new(0));
        let serving = Arc::new(Mutex::new(None));
        let (at, count, show, to) = (
            name.clone(),
            starts.clone(),
            counts(&shown),
            serving.clone(),
        );
        let windows = Windows::new(Some(name), move || {
            count.fetch_add(1, SeqCst);
            let (at, show, to) = (at.clone(), show.clone(), to.clone());
            // It takes its time before it answers.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                *to.lock().unwrap() = Serving::first(at, show)
            });
            sleeps()
        });
        std::thread::scope(|threads| {
            for i in 0..50 {
                let windows = &windows;
                threads.spawn(move || assert!(asks(windows, i, LIMIT * 5).is_some()));
            }
        });
        assert_eq!((starts.load(SeqCst), shown.load(SeqCst)), (1, 50));
        drop(serving.lock().unwrap().take());
        // The process is still there and answers nobody any more. It is not
        // started a second time beside itself.
        let from = Instant::now();
        assert_eq!(asks(&windows, 99, Duration::from_millis(150)), None);
        assert!(from.elapsed() < LIMIT);
        assert_eq!(starts.load(SeqCst), 1);
        let mut child = windows.started().take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }
    /// One that ends as soon as it is started is started once for a question,
    /// and whoever asks hears of it long before the time is over.
    #[test]
    fn a_process_that_cannot_stay_is_not_started_again_and_again() {
        let starts = Arc::new(AtomicU32::new(0));
        let count = starts.clone();
        let windows = Windows::new(Some(fresh()), move || {
            count.fetch_add(1, SeqCst);
            ends()
        });
        let from = Instant::now();
        assert_eq!(asks(&windows, 1, LIMIT * 10), None);
        assert!(from.elapsed() < LIMIT * 5);
        assert_eq!(starts.load(SeqCst), 1);
        assert_eq!(windows.there(Instant::now() + LIMIT * 10), None);
        assert_eq!(starts.load(SeqCst), 2);
        let none = Windows::new(Some(fresh()), || Err(io::ErrorKind::NotFound.into()));
        assert_eq!(asks(&none, 1, LIMIT), None);
    }
    /// The process ends in the middle of the answer. The one that comes after
    /// it is asked the same, under the same number.
    #[test]
    fn a_process_that_ends_is_followed_by_the_next() {
        let (name, shown) = (fresh(), Arc::new(AtomicU32::new(0)));
        let end = platform_win::pipe::End::new().unwrap();
        let mut first = platform_win::pipe::Server::new(&name, end).unwrap();
        let (at, show) = (name.clone(), counts(&shown));
        let kept = Arc::new(Mutex::new(None));
        let to = kept.clone();
        let windows = Windows::new(Some(name), move || {
            *to.lock().unwrap() = Serving::first(at.clone(), show.clone());
            sleeps()
        });
        std::thread::scope(|threads| {
            let asked = threads.spawn(|| asks(&windows, 1, LIMIT * 5));
            // It takes the question and is gone. Its name is free before the
            // one that asks can notice, as for every process that ended by
            // the time that the next one has come up.
            let question = first.accept().unwrap().unwrap();
            drop(first);
            drop(question);
            assert_eq!(asked.join().unwrap(), Some(1));
        });
        assert_eq!(shown.load(SeqCst), 1);
        let mut child = windows.started().take().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
