//! The whole way of a folder, from the program that Windows starts to the
//! window that shows it: `sable.exe --open`, a Sable that runs, and the one
//! process of the windows. The programs are the real ones, in a folder of the
//! test's own. They end, hang and start at the worst moments, and each folder
//! is open once at the end: in a window, or in File Explorer.
//!
//! Everything happens on a desktop that nobody looks at, and File Explorer is
//! only written down. Any but a debug build would open it, so there these
//! tests are not there.
#![cfg(debug_assertions)]
#[allow(dead_code)]
#[path = "../src/files/ask.rs"]
mod ask;
#[allow(dead_code)]
#[path = "../src/files/ready.rs"]
mod ready;
#[allow(dead_code)]
#[path = "../src/files/serve.rs"]
mod serve;
#[allow(dead_code)]
#[path = "../src/files/show.rs"]
mod show;
use ask::Ask;
use platform_win::{folders::registry::TEST_ROOT, pipe::Pipe};
use serve::{Errand, Serving};
use std::{
    collections::HashMap,
    fs,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::{s, w, BOOL, HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        System::{JobObjects::*, LibraryLoader::*, StationsAndDesktops::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

/// Which part a copy of this program plays, on the other desktop.
const PART: &str = "SABLE_TEST_PART";
const SEEN: &str = "SABLE_FILES_SEEN";
const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A folder with the program, and a copy of this one that plays a part.
struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let id = platform_win::agents::unique().unwrap();
        let dir = std::env::temp_dir().join(format!("sable-show-{id}"));
        fs::create_dir(&dir).unwrap();
        let me = std::env::current_exe().unwrap();
        for (from, to) in [
            (Path::new(env!("CARGO_BIN_EXE_sable")), "sable.exe"),
            (&me, "sable.previous-test.exe"),
        ] {
            let to = dir.join(to);
            if fs::hard_link(from, &to).is_err() {
                fs::copy(from, &to).unwrap();
            }
        }
        // Whoever uses this PC has settings of their own.
        fs::write(dir.join("sable.portable"), "").unwrap();
        Self(dir)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        for _ in 0..50 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(ms(100))
        }
    }
}
struct Owned(HANDLE);
// A handle is the process', and any of its threads may use it.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// Play a part on a desktop of its own, in a job that ends whatever is left.
fn play(part: &str) {
    let folder = Folder::new();
    let said = folder.0.join("said.txt");
    let mut block: Vec<u16> = vec![];
    let id = platform_win::agents::unique().unwrap();
    let own = [
        (PART, part.into()),
        (SEEN, folder.0.join("seen.txt").into_os_string()),
        ("SABLE_FILES_SHOWS", "really".into()),
        (TEST_ROOT, format!("show-{id}").into()),
        ("SABLE_TEST_SAID", said.clone().into_os_string()),
    ];
    let theirs = std::env::vars_os().filter(|v| own.iter().all(|o| v.0 != *o.0));
    let own = own.iter().map(|(k, v)| ((*k).into(), v.clone()));
    for (key, value) in theirs.chain(own) {
        block.extend(key.encode_wide().chain([u16::from(b'=')]));
        block.extend(value.encode_wide().chain([0]))
    }
    block.push(0);
    unsafe {
        let rights = [
            DESKTOP_CREATEWINDOW,
            DESKTOP_CREATEMENU,
            DESKTOP_ENUMERATE,
            DESKTOP_HOOKCONTROL,
            DESKTOP_READOBJECTS,
            DESKTOP_WRITEOBJECTS,
        ];
        // Of its own: Windows refuses one that another test is letting go.
        let name = format!("SableFilesShow-{id}");
        let desk = CreateDesktopW(
            &HSTRING::from(&name),
            None,
            None,
            DESKTOP_CONTROL_FLAGS(0),
            rights.iter().fold(0, |all, r| all | r.0),
            None,
        )
        .unwrap();
        let job = Owned(CreateJobObjectW(None, None).unwrap());
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = size_of_val(&limits) as u32;
        let what = JobObjectExtendedLimitInformation;
        SetInformationJobObject(job.0, what, (&raw const limits).cast(), size).unwrap();
        let exe = folder.0.join("sable.previous-test.exe");
        let line = format!(
            "\"{}\" on_the_other_desktop --exact --ignored --nocapture",
            exe.display()
        );
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let mut name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(name.as_mut_ptr()),
            ..Default::default()
        };
        let mut made = PROCESS_INFORMATION::default();
        CreateProcessW(
            &HSTRING::from(exe.as_path()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
            Some(block.as_ptr().cast()),
            &HSTRING::from(folder.0.as_path()),
            &start,
            &mut made,
        )
        .unwrap();
        let (process, thread) = (Owned(made.hProcess), Owned(made.hThread));
        AssignProcessToJobObject(job.0, process.0).unwrap();
        ResumeThread(thread.0);
        let ended = WaitForSingleObject(process.0, 90_000);
        let mut code = 1;
        let _ = GetExitCodeProcess(process.0, &mut code);
        println!("{}", fs::read_to_string(&said).unwrap_or_default());
        TerminateJobObject(job.0, 1).unwrap();
        CloseDesktop(desk).unwrap();
        assert!(
            ended == WAIT_OBJECT_0 && code == 0,
            "{part} did not go well"
        );
    }
}
#[test]
#[ignore = "Started by the other tests here"]
fn on_the_other_desktop() {
    let Ok(part) = std::env::var(PART) else {
        return;
    };
    // This program has no console here, so its words go into a file.
    std::panic::set_hook(Box::new(|what| say(&format!("{what}"))));
    let desk = Desk::new();
    match part.as_str() {
        "fifty" => fifty(&desk),
        "starts" => starts(&desk),
        "ends" => ends(&desk),
        "hangs" => hangs(&desk),
        "last" => last(&desk),
        "kept" => kept(&desk),
        "apart" => apart(&desk),
        _ => panic!("{part}"),
    }
}
fn say(text: &str) {
    use std::io::Write;
    let to = std::env::var_os("SABLE_TEST_SAID").unwrap();
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(to)
        .unwrap();
    let _ = file.write_all(format!("{text}\n").as_bytes());
}
/// The same numbers in every run, so that one that fails can be run again.
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// What the other desktop looks like from a process that stands there.
struct Desk {
    dir: PathBuf,
}
/// The process of the windows, by a handle, so that no other is ever meant.
struct Files {
    process: Owned,
    id: u32,
}
impl Files {
    fn kill(&self) {
        unsafe {
            let _ = TerminateProcess(self.process.0, 9);
            WaitForSingleObject(self.process.0, 5000);
        }
    }
    fn lives(&self) -> bool {
        unsafe { WaitForSingleObject(self.process.0, 0) == WAIT_TIMEOUT }
    }
    /// It stands still for so long, in whatever it is doing.
    fn hold(&self, time: Duration) {
        type Do = unsafe extern "system" fn(HANDLE) -> i32;
        unsafe {
            let ntdll = GetModuleHandleW(w!("ntdll")).unwrap();
            let find = |name| -> Do { std::mem::transmute(GetProcAddress(ntdll, name).unwrap()) };
            find(s!("NtSuspendProcess"))(self.process.0);
            std::thread::sleep(time);
            find(s!("NtResumeProcess"))(self.process.0);
        }
    }
}
impl Desk {
    fn new() -> Self {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().to_owned();
        fs::create_dir(dir.join("w")).unwrap();
        Self { dir }
    }
    /// The Sable that runs.
    fn sable(&self) -> Serving {
        Serving::first(serve::name().unwrap(), Arc::new(show::show)).unwrap()
    }
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.dir.join("w").join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a file.txt"), "x").unwrap();
        folder
    }
    /// As Windows starts it for a double click.
    fn open(&self, folder: &Path) -> Child {
        Command::new(self.dir.join("sable.exe"))
            .raw_arg(format!("--open \"{}\"", folder.display()))
            .stdin(Stdio::null())
            .spawn()
            .unwrap()
    }
    fn files(&self) -> Option<Files> {
        let by = Instant::now() + ms(300);
        let id = Pipe::connect(&show::name()?, by).ok()?.other;
        let rights = PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_SUSPEND_RESUME;
        let process = unsafe { OpenProcess(rights, false, id) }.ok()?;
        Some(Files {
            process: Owned(process),
            id,
        })
    }
    fn wait_for_files(&self) -> Files {
        let from = Instant::now();
        loop {
            if let Some(files) = self.files() {
                return files;
            }
            assert!(from.elapsed() < ms(20_000), "Files is not there");
            std::thread::sleep(ms(5))
        }
    }
    /// Every window of these programs that can be seen: its name, itself and
    /// its process.
    fn windows(&self) -> Vec<(String, HWND, u32)> {
        unsafe extern "system" fn each(hwnd: HWND, to: LPARAM) -> BOOL {
            let mut class = [0; 64];
            let n = GetClassNameW(hwnd, &mut class) as usize;
            if String::from_utf16_lossy(&class[..n]) == "Sable.Files"
                && IsWindowVisible(hwnd).as_bool()
            {
                (*(to.0 as *mut Vec<HWND>)).push(hwnd)
            }
            true.into()
        }
        let mut all: Vec<HWND> = vec![];
        unsafe {
            let desk = GetThreadDesktop(GetCurrentThreadId()).unwrap();
            let _ = EnumDesktopWindows(Some(desk), Some(each), LPARAM(&raw mut all as isize));
        }
        // Tests of another checkout may stand here too.
        all.into_iter()
            .filter_map(|hwnd| unsafe {
                let mut id = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut id));
                let access = PROCESS_QUERY_LIMITED_INFORMATION;
                let process = Owned(OpenProcess(access, false, id).ok()?);
                let (mut path, mut n) = ([0; 1024], 1024);
                let to = PWSTR(path.as_mut_ptr());
                QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, to, &mut n).ok()?;
                let path = PathBuf::from(String::from_utf16_lossy(&path[..n as usize]));
                (path.parent()? == self.dir).then_some(())?;
                let mut title = [0; 256];
                let n = InternalGetWindowText(hwnd, &mut title) as usize;
                Some((String::from_utf16_lossy(&title[..n]), hwnd, id))
            })
            .collect()
    }
    fn lines(&self) -> Vec<String> {
        let all = fs::read_to_string(self.dir.join("seen.txt")).unwrap_or_default();
        all.lines().map(String::from).collect()
    }
    /// How often each folder is open now, in a window and in File Explorer,
    /// and in how many windows it was ever seen.
    fn count(&self, names: &[String]) -> HashMap<String, (usize, usize, usize)> {
        let (windows, lines) = (self.windows(), self.lines());
        let one = |name: &String| {
            let now = windows.iter().filter(|w| w.0 == *name).count();
            let end = format!("{name}\")");
            let explorer = |l: &&String| l.starts_with("explorer ") && l.ends_with(&end);
            let explorer = lines.iter().filter(explorer).count();
            let ever = format!("window {name}");
            let ever = lines.iter().filter(|l| **l == ever).count();
            (name.clone(), (now, explorer, ever))
        };
        names.iter().map(one).collect()
    }
    /// Each is open once. One whose window was ended with its process had
    /// been shown.
    fn each_is_open_once(&self, names: &[String], ended: bool) -> (usize, usize) {
        // Whatever still comes has come by then.
        std::thread::sleep(ms(400));
        let all = self.count(names);
        for (name, (now, explorer, ever)) in &all {
            let open = now + explorer;
            let gone = ended && open == 0 && *ever > 0;
            assert!(
                open == 1 || gone,
                "{name}: {now} windows, {explorer} in File Explorer, {ever} windows ever\n{:#?}",
                self.lines()
            );
        }
        let sum = |f: fn(&(usize, usize, usize)) -> usize| all.values().map(f).sum();
        (sum(|c| c.0), sum(|c| c.1))
    }
    fn close_all(&self) {
        for (_, hwnd, _) in self.windows() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        let from = Instant::now();
        while !self.windows().is_empty() {
            assert!(from.elapsed() < ms(10_000), "they do not close");
            std::thread::sleep(ms(10))
        }
    }
}
fn names(round: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{round}-{i}")).collect()
}
fn wait(all: Vec<Child>) {
    for mut child in all {
        assert!(child.wait().unwrap().success())
    }
}

/// Explorer opens what is on a drive that Sable leaves alone, from the moment
/// it is put into the list. No drive has the letter that is used here.
fn apart(desk: &Desk) {
    let _sable = desk.sable();
    let used = platform_win::listing::drives();
    let free = |l: &char| used.iter().all(|d| d.letter != *l);
    let letter = ('G'..='Z').rev().find(free).unwrap();
    let list = desk.dir.join("Data").join("left-alone.json");
    let on = format!(r#"{{"drives":[{{"letter":"{letter}"}}]}}"#);
    for (name, text, there) in [
        ("before", None, (1, 0)),
        ("listed", Some(on.as_str()), (0, 1)),
        ("after", Some(r#"{"drives":[]}"#), (1, 0)),
        ("damaged", Some("{"), (1, 0)),
    ] {
        if let Some(text) = text {
            fs::write(&list, text).unwrap()
        }
        let folder = PathBuf::from(format!(r"{letter}:\{name}"));
        wait(vec![desk.open(&folder)]);
        let names = [name.to_string()];
        assert_eq!(desk.each_is_open_once(&names, false), there, "{name}")
    }
    // It was never written by any of them. That is for the shell alone.
    assert_eq!(fs::read_to_string(&list).unwrap(), "{");
    desk.close_all()
}

/// Fifty double clicks at once, with nothing there but the Sable that runs.
fn fifty(desk: &Desk) {
    let _sable = desk.sable();
    for round in ["cold", "warm"] {
        let names = names(round, 50);
        let folders: Vec<_> = names.iter().map(|n| desk.folder(n)).collect();
        let from = Instant::now();
        wait(folders.iter().map(|f| desk.open(f)).collect());
        let took = from.elapsed();
        let (files, explorer) = desk.each_is_open_once(&names, false);
        say(&format!(
            "fifty at once, {round}: {files} in Files, {explorer} in Explorer, {took:.0?}"
        ));
        let mut ids: Vec<u32> = desk.windows().iter().map(|w| w.2).collect();
        ids.dedup();
        // At full load none may come in the time that a click waits.
        if files > 0 {
            assert_eq!(ids, [desk.files().unwrap().id], "all in one process")
        }
        desk.close_all()
    }
}
/// No Sable runs. The first click starts the process, and others come at
/// every moment of that.
fn starts(desk: &Desk) {
    for (round, step) in [0, 4, 15, 40].into_iter().enumerate() {
        let names = names(&format!("starts{round}"), 10);
        let folders: Vec<_> = names.iter().map(|n| desk.folder(n)).collect();
        let mut all = vec![];
        for folder in &folders {
            all.push(desk.open(folder));
            std::thread::sleep(ms(step))
        }
        wait(all);
        let (files, explorer) = desk.each_is_open_once(&names, false);
        say(&format!(
            "one every {step} ms: {files} in Files, {explorer} in Explorer"
        ));
        assert_eq!(explorer, 0, "there was time enough");
        let mut ids: Vec<u32> = desk.windows().iter().map(|w| w.2).collect();
        ids.dedup();
        assert_eq!(ids.len(), files.min(1));
        desk.files().unwrap().kill()
    }
}
/// The process of the windows ends while folders are on their way to it.
fn ends(desk: &Desk) {
    let _sable = desk.sable();
    let (mut dice, mut sum) = (Dice(0x5ab1e), (0, 0));
    for round in 0..14 {
        let names = names(&format!("ends{round}"), 5);
        let folders: Vec<_> = names.iter().map(|n| desk.folder(n)).collect();
        let there = show::WINDOWS.there(Instant::now() + ms(20_000));
        assert!(there.is_some());
        let files = desk.wait_for_files();
        let all: Vec<_> = folders.iter().map(|f| desk.open(f)).collect();
        // They are at their windows after some 40 of these.
        std::thread::sleep(ms(dice.below(90)));
        files.kill();
        wait(all);
        let (files, explorer) = desk.each_is_open_once(&names, true);
        sum = (sum.0 + files, sum.1 + explorer);
        desk.close_all()
    }
    say(&format!(
        "after it had ended: {} in Files, {} in Explorer",
        sum.0, sum.1
    ))
}
/// It hangs in the middle, for a moment or for longer than anybody waits,
/// and goes on.
fn hangs(desk: &Desk) {
    let _sable = desk.sable();
    let (mut dice, mut sum) = (Dice(0xf17e5), (0, 0));
    for round in 0..16 {
        let names = names(&format!("hangs{round}"), 5);
        let folders: Vec<_> = names.iter().map(|n| desk.folder(n)).collect();
        assert!(show::WINDOWS.there(Instant::now() + ms(20_000)).is_some());
        let files = desk.wait_for_files();
        let all: Vec<_> = folders.iter().map(|f| desk.open(f)).collect();
        std::thread::sleep(ms(dice.below(90)));
        files.hold(ms([200, 700, 1000, 1500][round % 4]));
        wait(all);
        let (files, explorer) = desk.each_is_open_once(&names, false);
        sum = (sum.0 + files, sum.1 + explorer);
        desk.close_all()
    }
    say(&format!(
        "while it hung: {} in Files, {} in Explorer",
        sum.0, sum.1
    ))
}
/// Asked with only so much time left, down to nothing, by several at once and
/// with a process that is held up again and again for a moment.
fn last(desk: &Desk) {
    assert!(show::WINDOWS.there(Instant::now() + ms(20_000)).is_some());
    let files = desk.wait_for_files();
    let dice = Mutex::new(Dice(0x1a57));
    let (mut shown, mut refused) = (0, 0);
    for round in 0..24 {
        // On a busy PC few windows come in so short a time, and it takes
        // more rounds until there were enough of both.
        if round >= 8 && shown > 40 {
            break;
        }
        let done = std::sync::atomic::AtomicBool::new(false);
        let told: Vec<(String, u64, bool)> = std::thread::scope(|threads| {
            let held = threads.spawn(|| {
                while round % 2 == 1 && !done.load(std::sync::atomic::Ordering::SeqCst) {
                    let (wait, time) = {
                        let mut dice = dice.lock().unwrap();
                        (dice.below(60), dice.below(180))
                    };
                    std::thread::sleep(ms(wait));
                    files.hold(ms(time))
                }
            });
            let ask = |i: u64| {
                let left = i * 10 + dice.lock().unwrap().below(10);
                let name = format!("last{round}-{i}");
                let folder = desk.folder(&name);
                threads.spawn(move || {
                    std::thread::sleep(ms((30 - i) * 8));
                    let errand = Errand::within(ms(left));
                    let shown = show::show(&Ask::Folder(folder), errand).is_some();
                    (name, left, shown)
                })
            };
            let all: Vec<_> = (0..30).map(ask).collect();
            let told = all.into_iter().map(|t| t.join().unwrap()).collect();
            done.store(true, std::sync::atomic::Ordering::SeqCst);
            held.join().unwrap();
            told
        });
        std::thread::sleep(ms(500));
        let names: Vec<String> = told.iter().map(|t| t.0.clone()).collect();
        let count = desk.count(&names);
        for (name, left, was) in &told {
            let open = count[name].0;
            assert_eq!(
                open,
                usize::from(*was),
                "{name} with {left} ms left: told {was}, and {open} windows"
            );
        }
        let n = told.iter().filter(|t| t.2).count();
        (shown, refused) = (shown + n, refused + told.len() - n);
        desk.close_all()
    }
    say(&format!(
        "in the last 300 ms: {shown} shown, {refused} refused"
    ));
    assert!(shown > 40 && refused > 10, "both have to come up");
    assert!(files.lives())
}
/// Sable keeps the process while folders are its own, and everybody leaves
/// when Setup says so.
fn kept(desk: &Desk) {
    let ready = ready::Ready::new().unwrap();
    let files = desk.wait_for_files();
    assert!(desk.windows().is_empty(), "nothing opens by itself");
    let once = |name: &str| {
        let folder = desk.folder(name);
        let from = Instant::now();
        let shown = show::show(&Ask::Folder(folder), Errand::within(ms(3000)));
        assert!(shown.is_some());
        from.elapsed()
    };
    say(&format!("ready, the first window: {:.1?}", once("first")));
    say(&format!("ready, the second window: {:.1?}", once("second")));
    desk.close_all();
    // It ends for some reason, and there is another.
    files.kill();
    let from = Instant::now();
    let next = loop {
        let next = desk.wait_for_files();
        if next.id != files.id {
            break next;
        }
    };
    say(&format!("back after {:.0?}", from.elapsed()));
    once("third");
    drop(ready);
    // It hears that nobody keeps it, and stays for its window.
    std::thread::sleep(ms(300));
    assert!(next.lives() && desk.windows().len() == 1);
    let root = std::env::var(TEST_ROOT).unwrap();
    let name = format!(r"Local\Software-SableTest-{root}-Sable-is-leaving");
    let leave = Owned(unsafe { CreateEventW(None, true, false, &HSTRING::from(name)) }.unwrap());
    unsafe { SetEvent(leave.0) }.unwrap();
    let from = Instant::now();
    unsafe { WaitForSingleObject(next.process.0, 5000) };
    assert!(!next.lives(), "it did not leave");
    say(&format!("left after {:.0?}", from.elapsed()));
    // While everybody leaves nothing stays, and the folder opens elsewhere.
    for round in 0..4 {
        let names = names(&format!("late{round}"), 3);
        wait(names.iter().map(|n| desk.open(&desk.folder(n))).collect());
        assert_eq!(desk.each_is_open_once(&names, false), (0, 3));
    }
    // It is said while folders are on their way. A window that was there
    // already closes with the others.
    let (mut dice, mut sum) = (Dice(0x1eaf), (0, 0));
    for round in 0..12 {
        unsafe { ResetEvent(leave.0) }.unwrap();
        assert!(show::WINDOWS.there(Instant::now() + ms(20_000)).is_some());
        let files = desk.wait_for_files();
        let names = names(&format!("leaves{round}"), 5);
        let folders: Vec<_> = names.iter().map(|n| desk.folder(n)).collect();
        let all: Vec<_> = folders.iter().map(|f| desk.open(f)).collect();
        std::thread::sleep(ms(dice.below(120)));
        unsafe { SetEvent(leave.0) }.unwrap();
        wait(all);
        unsafe { WaitForSingleObject(files.process.0, 5000) };
        assert!(!files.lives(), "it did not leave");
        let (files, explorer) = desk.each_is_open_once(&names, true);
        assert_eq!(files, 0, "nothing stays");
        sum = (sum.0 + 5 - explorer, sum.1 + explorer)
    }
    say(&format!(
        "while all leave: {} closed again, {} in Explorer",
        sum.0, sum.1
    ))
}

#[test]
fn fifty_folders_at_once_are_each_open_once() {
    play("fifty")
}
#[test]
fn a_folder_comes_while_the_process_is_only_starting() {
    play("starts")
}
#[test]
fn no_folder_is_lost_with_a_process_that_ends() {
    play("ends")
}
#[test]
fn no_folder_opens_twice_beside_a_process_that_hangs() {
    play("hangs")
}
#[test]
fn in_the_last_moments_there_is_one_answer() {
    play("last")
}
#[test]
fn the_process_is_kept_and_leaves_when_it_is_told_to() {
    play("kept")
}
#[test]
fn explorer_opens_what_sable_leaves_alone() {
    play("apart")
}
