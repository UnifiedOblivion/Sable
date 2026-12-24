//! The real `sable.exe --files-work`, asked by another program from the same
//! folder: a copy of this test under the name of Sable. Everything happens in
//! one folder below the temporary one, and the worker is told to touch nothing
//! else.
use fileops::{
    client::Client,
    job::{Answer, Clash, Kind},
    plan::Ask,
    talk::{Hear, Report},
    work,
};
use std::{
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        atomic::{AtomicBool, Ordering::*},
        mpsc::*,
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// Set for the copy of this test that plays the window.
const ROOM: &str = "SABLE_FILES_ONLY";
const NO_WINDOW: u32 = 0x0800_0000;

struct Room(PathBuf);
/// In the letters of the disk, which is how the worker answers.
fn temp() -> PathBuf {
    fileops::names::plain(&fs::canonicalize(std::env::temp_dir()).unwrap())
}
impl Drop for Room {
    fn drop(&mut self) {
        let mine = self.0.parent() == Some(&temp())
            && self
                .0
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("sable-files-work-"));
        assert!(mine);
        // A process that has just ended may hold its own file for a moment.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[test]
fn the_worker_of_the_real_program() {
    let room = temp().join(format!("sable-files-work-{}", std::process::id()));
    fs::create_dir(&room).unwrap();
    let room = Room(room);
    let app = room.0.join("app");
    fs::create_dir(&app).unwrap();
    // The worker is one that the updater has just moved aside.
    let worker = app.join("sable.previous-0.0.1-1.exe");
    fs::copy(env!("CARGO_BIN_EXE_sable"), &worker).unwrap();
    let window = app.join("sable.exe");
    fs::copy(std::env::current_exe().unwrap(), &window).unwrap();
    let out = Command::new(&window)
        .args(["--exact", "as_a_window", "--ignored", "--nocapture"])
        .env(ROOM, &room.0)
        .env("LOCALAPPDATA", room.0.join("local"))
        .creation_flags(NO_WINDOW)
        .output()
        .unwrap();
    println!("{}", String::from_utf8_lossy(&out.stdout));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The same program from another folder is not let in.
    let stranger = room.0.join("sable.exe");
    fs::rename(&window, &stranger).unwrap();
    let out = Command::new(&stranger)
        .args(["--exact", "as_a_stranger", "--ignored", "--nocapture"])
        .env(ROOM, &room.0)
        .env("LOCALAPPDATA", room.0.join("local"))
        .creation_flags(NO_WINDOW)
        .output()
        .unwrap();
    println!("{}", String::from_utf8_lossy(&out.stdout));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Workers this process has started, to end them by their handle.
type Workers = Arc<Mutex<Vec<Child>>>;
struct Window {
    client: Client,
    heard: Receiver<(u128, Hear)>,
    workers: Workers,
    /// The program is being replaced, and nobody starts another worker.
    replaced: Arc<AtomicBool>,
}
impl Drop for Window {
    fn drop(&mut self) {
        for w in self.workers.lock().unwrap().iter_mut() {
            let _ = w.kill();
            let _ = w.wait();
        }
    }
}
fn window(room: &Path) -> Window {
    let data = room.join("local").join("Sable");
    let (to, heard) = channel();
    let to = Mutex::new(to);
    let workers = Workers::default();
    let (exe, all) = (
        room.join("app").join("sable.previous-0.0.1-1.exe"),
        workers.clone(),
    );
    let replaced = Arc::new(AtomicBool::new(false));
    let not_now = replaced.clone();
    let start = move || -> io::Result<()> {
        if not_now.load(SeqCst) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut worker = Command::new(&exe);
        worker.arg("--files-work").creation_flags(NO_WINDOW);
        all.lock().unwrap().push(worker.spawn()?);
        Ok(())
    };
    let client = Client::new(&work::home(&data), start, move |n, h| {
        let _ = to.lock().unwrap().send((n, h));
    });
    Window {
        client,
        heard,
        workers,
        replaced,
    }
}
impl Window {
    fn next(&self, number: u128) -> Hear {
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let (n, hear) = self
                .heard
                .recv_timeout(left)
                .expect("an answer from the worker");
            if n == number && !matches!(hear, Hear::Progress(..) | Hear::Queued | Hear::Waits(_)) {
                return hear;
            }
        }
    }
    fn end(&self, number: u128) -> Report {
        loop {
            match self.next(number) {
                Hear::Ended(report) => return report,
                Hear::Begun(..) => {}
                other => panic!("{other:?}"),
            }
        }
    }
}
/// The classes of every window of a process, also of those nobody can see.
fn windows_of(process: u32) -> Vec<String> {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    let mut out = vec![];
    for parent in [None, Some(HWND_MESSAGE)] {
        let mut last: Option<HWND> = None;
        while let Ok(window) = unsafe { FindWindowExW(parent, last, None, None) } {
            let (mut owner, mut class) = (0, [0; 256]);
            let len = unsafe {
                GetWindowThreadProcessId(window, Some(&mut owner));
                GetClassNameW(window, &mut class)
            };
            if owner == process {
                out.push(String::from_utf16_lossy(&class[..len as usize]))
            }
            last = Some(window)
        }
    }
    out
}
/// The files below a folder that are the user's, with what is in them.
fn files(at: &Path) -> Vec<(String, usize)> {
    let mut all: Vec<_> = fs::read_dir(at)
        .unwrap()
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                fs::read(e.path()).unwrap().len(),
            )
        })
        .collect();
    all.sort();
    all
}

/// The program is to be replaced while a job is at work. The worker goes at its
/// next safe place, its process ends, and the next one brings the job to its
/// end.
fn makes_way(window: &Window, room: &Path, first: &[(String, usize)]) {
    let home = work::home(&room.join("local").join("Sable"));
    let to = room.join("c");
    fs::create_dir(&to).unwrap();
    let from = first.iter().map(|f| room.join("a").join(&f.0)).collect();
    let n = window.client.ask(Ask::Copy(from, to.clone(), false));
    assert!(matches!(window.next(n), Hear::Begun(..)));
    window.replaced.store(true, SeqCst);
    let asked = Instant::now();
    assert!(work::make_way(&home, Duration::from_secs(20)));
    let took = asked.elapsed();
    let ended = |w: &mut Child| w.try_wait().unwrap().is_some();
    while !window.workers.lock().unwrap().iter_mut().all(ended) {
        assert!(
            asked.elapsed() < Duration::from_secs(20),
            "it is still here"
        );
        std::thread::sleep(Duration::from_millis(10))
    }
    let open = fileops::journal::has_open_jobs(&home);
    println!("made way in {took:?}, in the middle: {open}");
    window.replaced.store(false, SeqCst);
    window.client.resume();
    let report = loop {
        match window.next(n) {
            Hear::Ended(report) => break report,
            Hear::Begun(..) | Hear::NoWorker(_) => {}
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(report.done, 400, "{:?}", report.rest);
    assert_eq!(files(&to), first);
}

#[test]
#[ignore = "started by the test above, under another name"]
fn as_a_window() {
    let room = PathBuf::from(std::env::var_os(ROOM).expect("a room"));
    let (a, b) = (room.join("a"), room.join("b"));
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    for n in 0..400 {
        fs::write(a.join(format!("{n}.txt")), vec![n as u8; 5000 + n]).unwrap();
    }
    fs::write(b.join("0.txt"), b"old").unwrap();
    let first = files(&a);
    let window = window(&room);
    // Nothing is running yet: the first request starts it.
    let from: Vec<_> = (0..400).map(|n| a.join(format!("{n}.txt"))).collect();
    let n = window.client.ask(Ask::Copy(from, b.clone(), false));
    let Hear::Asked(round, q, false) = window.next(n) else {
        panic!()
    };
    assert!(matches!(q[0].clash, Clash::Taken(3, ..)) && q.len() == 1);
    window
        .client
        .answer(n, round, vec![(q[0].id, Answer::Both)]);
    let Hear::Begun(id, Kind::Copy, _, _) = window.next(n) else {
        panic!()
    };
    // Setup offers to end a Sable that hangs, and knows it by such a window.
    let worker = window.workers.lock().unwrap()[0].id();
    let classes = windows_of(worker);
    assert!(
        !classes.iter().any(|c| c.starts_with("Sable.")),
        "{classes:?}"
    );
    // The worker is killed in the middle, by the handle it was started with.
    window.workers.lock().unwrap()[0].kill().unwrap();
    let report = window.end(n);
    assert_eq!((report.id, report.done), (id, 400), "{:?}", report.rest);
    assert_eq!(window.workers.lock().unwrap().len(), 2, "another one came");
    let mut want = first.clone();
    want.retain(|f| f.0 != "0.txt");
    want.push(("0.txt".into(), 3));
    want.push(("0 (2).txt".into(), 5000));
    want.sort();
    assert_eq!(files(&b), want);
    makes_way(&window, &room, &first);
    // What is outside of the room is refused, whatever is asked.
    let n = window.client.ask(Ask::NewFolder(
        temp(),
        fileops::names::Name::text("not made").unwrap(),
    ));
    assert!(matches!(window.next(n), Hear::Refused(_)));
    assert_eq!(files(&a), first);
    println!("killed once, 400 files whole");
}
#[test]
#[ignore = "started by the test above, under another name"]
fn as_a_stranger() {
    let room = PathBuf::from(std::env::var_os(ROOM).expect("a room"));
    let window = window(&room);
    let n = window.client.ask(Ask::NewFolder(
        room.clone(),
        fileops::names::Name::text("no").unwrap(),
    ));
    let hear = window.next(n);
    assert!(matches!(hear, Hear::NoWorker(_)), "{hear:?}");
    assert!(!room.join("no").exists());
    println!("a stranger is not let in");
}
