//! The ladder against programs of its own. Each stand-in is this very test
//! program started again, with a window far off the screen that is never
//! activated. Nothing but these is asked, closed or ended here.
use super::*;
use std::{
    process::{Child, Command, Stdio},
    sync::atomic::AtomicU8,
};
use windows::Win32::System::{
    LibraryLoader::GetModuleHandleW, Shutdown::ShutdownBlockReasonCreate,
};

const KIND: &str = "SABLE_STAND_IN";
const CLASS: PCWSTR = w!("SableQuitStandIn");
/// What a stand-in that ends by itself leaves behind. One that was ended
/// from outside leaves 0.
const BY_ITSELF: i32 = 7;
const SHUTDOWN: u32 = WM_APP + 1;
/// The title of one that was told that it ends, and stays.
const HEARD: PCWSTR = w!("heard");
/// What one still works after its window is gone.
const SAVES: Duration = Duration::from_millis(3500);
/// The same where it takes longer than anybody waits.
const SAVES_LONG: Duration = Duration::from_secs(9);
const KINDS: [&str; 27] = [
    "one saves, one hides",
    "tray, leaves late",
    "tray at work",
    "saving",
    "saving behind",
    "saving long",
    "hides, then saves",
    "hides, then closes",
    "hides for good",
    "tray, then saves",
    "tauri",
    "lingers",
    "two windows",
    "plain",
    "slow",
    "tray",
    "deaf tray",
    "asks",
    "asking",
    "asks inside",
    "says no",
    "reason",
    "marked",
    "hung",
    "hung tray",
    "asks late",
    "own command",
];
/// These have an icon in the tray, as Electron makes one.
const WITH_ICON: [&str; 11] = [
    "one saves, one hides",
    "tray, leaves late",
    "tray at work",
    "saving long",
    "hides, then closes",
    "tray, then saves",
    "tray",
    "deaf tray",
    "says no",
    "hung tray",
    "asks late",
];
static MODE: AtomicU8 = AtomicU8::new(0);
static TOOK_DOWN: AtomicBool = AtomicBool::new(false);

unsafe fn show(owner: Option<HWND>) -> HWND {
    let title = match KINDS[MODE.load(Ordering::Relaxed) as usize] {
        "marked" => w!("*letter"),
        _ => w!("stand-in"),
    };
    let window = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        CLASS,
        title,
        WS_POPUP,
        -31000,
        -31000,
        40,
        20,
        owner,
        None,
        GetModuleHandleW(None).ok().map(Into::into),
        None,
    )
    .unwrap();
    let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
    window
}
unsafe fn ask(window: HWND) {
    show(Some(window));
    let _ = EnableWindow(window, false);
}
unsafe extern "system" fn stand(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let kind = KINDS[MODE.load(Ordering::Relaxed) as usize];
    match (m, kind) {
        (WM_CLOSE, "plain" | "slow" | "two windows" | "saving" | "lingers") => {
            let _ = DestroyWindow(h);
        }
        // Its other window is never seen, and says yes to everything.
        (WM_CLOSE, "saving behind" | "saving long") => {
            let _ = DestroyWindow(h);
            save(kind)
        }
        // The first that is told goes, and any other one only hides.
        (WM_CLOSE, "one saves, one hides") if !TOOK_DOWN.swap(true, Ordering::Relaxed) => {
            let _ = DestroyWindow(h);
            save(kind)
        }
        // It says yes to everything meanwhile, and does not listen.
        (WM_CLOSE, "hides, then saves" | "tray, then saves" | "hides, then closes") => {
            let _ = ShowWindow(h, SW_HIDE);
            SetTimer(Some(h), 1, 150, None);
            save(kind)
        }
        (WM_TIMER, "hides, then closes") => {
            let _ = DestroyWindow(h);
        }
        (WM_CLOSE, "asks" | "asking") => ask(h),
        (WM_CLOSE, "asks inside" | "tauri") => {}
        (WM_CLOSE, _) => {
            let _ = ShowWindow(h, SW_HIDE);
            if kind == "hung tray" {
                std::thread::sleep(Duration::from_secs(20))
            }
        }
        (WM_QUERYENDSESSION, "says no" | "asks") => return LRESULT(0),
        (WM_QUERYENDSESSION, "asks late") => {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            ask(h);
            return LRESULT(0);
        }
        (WM_QUERYENDSESSION, _) => return LRESULT(1),
        (WM_ENDSESSION, "deaf tray") if w.0 != 0 => {
            let _ = SetWindowTextW(h, HEARD);
        }
        (WM_ENDSESSION, "deaf tray" | "hides for good" | "tray at work") => {}
        (WM_ENDSESSION, _) if kind.contains("sav") || kind == "hides, then closes" => {}
        (WM_ENDSESSION, _) if w.0 != 0 => {
            let _ = DestroyWindow(h);
        }
        (SHUTDOWN, _) => {
            let _ = DestroyWindow(h);
        }
        (WM_DESTROY, "two windows" | "saving behind" | "saving long" | "hides, then closes") => {}
        (WM_DESTROY, "one saves, one hides") => {}
        (WM_DESTROY, _) => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
fn save(kind: &str) {
    let time = match kind {
        "saving long" | "hides, then closes" | "one saves, one hides" => SAVES_LONG,
        _ => SAVES,
    };
    std::thread::spawn(move || {
        std::thread::sleep(time);
        std::process::exit(BY_ITSELF)
    });
}
/// Writes 200 KB a second, as a recorder of sound does, until it is ended.
/// Windows removes the file with it.
fn record() {
    use std::{io::Write, os::windows::fs::OpenOptionsExt};
    let place = std::env::temp_dir().join(format!("sable-quit-{}.tmp", std::process::id()));
    let mut file = std::fs::File::options()
        .create(true)
        .write(true)
        .truncate(true)
        .custom_flags(0x0400_0000)
        .open(place)
        .unwrap();
    std::thread::spawn(move || loop {
        file.write_all(&[7; 8192]).unwrap();
        std::thread::sleep(Duration::from_millis(40));
    });
}
/// Out of sight as well, and with nothing to say of its own.
unsafe fn silent(class: PCWSTR, style: WINDOW_EX_STYLE, size: i32) -> HWND {
    unsafe extern "system" fn quiet(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, w, l)
    }
    let of = GetModuleHandleW(None).unwrap().into();
    let made = WNDCLASSW {
        lpfnWndProc: Some(quiet),
        lpszClassName: class,
        hInstance: of,
        ..Default::default()
    };
    RegisterClassW(&made);
    CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | style,
        class,
        None,
        WS_POPUP,
        -31000,
        -31000,
        size,
        size,
        None,
        None,
        Some(of),
        None,
    )
    .unwrap()
}
/// Not a test: what a stand-in runs. Without its kind it does nothing.
#[test]
#[ignore = "The program the other tests start"]
fn stand_in() {
    let Ok(kind) = std::env::var(KIND) else {
        return;
    };
    // None outlives its test for long, whatever happens to that.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(25));
        std::process::exit(1)
    });
    if kind == "no window" {
        std::thread::sleep(Duration::from_secs(25))
    }
    // One that another belongs to, as every Electron app has helpers.
    let kind = match kind.split_once(" with ") {
        Some((kind, other)) => {
            let me = std::env::current_exe().unwrap();
            let mut helper = Command::new(me);
            helper.args(std::env::args().skip(1)).env(KIND, other);
            helper.stdout(Stdio::null()).stderr(Stdio::null());
            // It outlives this process unless somebody ends it.
            std::mem::forget(helper.spawn().unwrap());
            std::thread::sleep(Duration::from_millis(500));
            kind.to_owned()
        }
        None => kind,
    };
    let at = KINDS.iter().position(|k| *k == kind).unwrap();
    MODE.store(at as u8, Ordering::Relaxed);
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(stand),
            lpszClassName: CLASS,
            hInstance: GetModuleHandleW(None).unwrap().into(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = show(None);
        match kind.as_str() {
            "asking" => ask(window),
            "two windows" | "one saves, one hides" => {
                show(None);
            }
            "tray at work" => record(),
            "saving behind" | "saving long" | "hides, then closes" => {
                let _ = ShowWindow(show(None), SW_HIDE);
            }
            // Every Tauri app has this one. It carries its events.
            "tauri" => {
                let style = WS_EX_TRANSPARENT | WS_EX_LAYERED;
                let events = silent(w!("Tao Thread Event Target"), style, 16);
                let _ = ShowWindow(events, SW_SHOWNOACTIVATE);
            }
            "reason" => ShutdownBlockReasonCreate(window, w!("Saving")).unwrap(),
            "hung" => std::thread::sleep(Duration::from_secs(25)),
            _ => {}
        }
        if WITH_ICON.contains(&kind.as_str()) {
            let class = w!("SableStandIn_NotifyIconHostWindow");
            silent(class, WINDOW_EX_STYLE(0), 0);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
    std::thread::sleep(match kind.as_str() {
        "slow" => Duration::from_millis(700),
        "tray, leaves late" => Duration::from_secs(1),
        "saving" => SAVES,
        "lingers" => Duration::from_secs(25),
        _ => Duration::ZERO,
    });
    std::process::exit(BY_ITSELF)
}
/// Not a test: the command by which the last stand-in ends itself.
#[test]
#[ignore = "The command one stand-in has of its own"]
fn stand_in_ends_the_other() {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> BOOL {
        let mut class = [0u16; 32];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if class[..n] == *CLASS.as_wide() && own_kind(pid) {
            let _ = PostMessageW(Some(h), SHUTDOWN, WPARAM(0), LPARAM(0));
        }
        BOOL(1)
    }
    // Other stand-ins run beside it. This one alone keeps this reason.
    fn own_kind(pid: u32) -> bool {
        std::fs::read_to_string(mark()).is_ok_and(|text| text == pid.to_string())
    }
    let _ = unsafe { EnumWindows(Some(each), LPARAM(0)) };
}
fn mark() -> std::path::PathBuf {
    std::env::temp_dir().join("sable-quit-own-command.txt")
}

/// A stand-in that runs, and is ended with the test that started it.
struct StandIn(Child);
impl Drop for StandIn {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl StandIn {
    fn start(kind: &str) -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "discovery::quit::tests::stand_in", "--ignored"])
            .env(KIND, kind)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut me = Self(child);
        let began = Instant::now();
        let kind = kind.split(" with ").next().unwrap();
        let icon = WITH_ICON.contains(&kind);
        let ready = |all: Vec<Top>| match kind {
            _ if icon && !all.iter().any(|t| t.icon) => false,
            "no window" => true,
            "asking" => all.iter().any(|t| t.shown && !t.enabled),
            "reason" => all.iter().any(unsaved),
            "two windows" | "one saves, one hides" => all.iter().filter(|t| t.shown).count() == 2,
            "saving behind" | "saving long" | "hides, then closes" => {
                all.iter().filter(|t| !t.icon).count() == 2
                    && all.iter().filter(|t| t.shown).count() == 1
            }
            "tauri" => all.len() == 2,
            _ => all.iter().any(|t| t.shown),
        };
        while !ready(tops(&HashSet::from([me.0.id()]), &[])) {
            assert!(began.elapsed() < Duration::from_secs(20), "{kind}");
            assert!(me.0.try_wait().unwrap().is_none(), "{kind} ended");
            std::thread::sleep(Duration::from_millis(10));
        }
        me
    }
    fn key(&self) -> ProcessKey {
        let p = user_processes()
            .into_iter()
            .find(|p| p.pid == self.0.id())
            .unwrap();
        (p.pid, p.birth, p.executable)
    }
    fn window(&self) -> (usize, u32) {
        tops(&HashSet::from([self.0.id()]), &[])
            .iter()
            .find(|t| t.shown && !t.owned)
            .unwrap()
            .id()
    }
    /// How it ended, if it has.
    fn ended(&mut self) -> Option<i32> {
        self.0.try_wait().unwrap().and_then(|s| s.code())
    }
    fn quit(&mut self) -> (Ending, u128) {
        let began = Instant::now();
        let stop = AtomicBool::new(false);
        let ending = ask_to_end(&[self.key()], &[], None, None, &stop);
        (ending, began.elapsed().as_millis())
    }
    /// How it ended in the end.
    fn last(&mut self) -> Option<i32> {
        self.0.wait().unwrap().code()
    }
}

#[test]
fn an_app_that_ends_when_asked_is_never_ended_from_outside() {
    // The slow one takes its window down and then still works for a while.
    for kind in ["plain", "slow", "tray"] {
        let mut app = StandIn::start(kind);
        let (ending, ms) = app.quit();
        assert_eq!(ending, Ending::Gone, "{kind}");
        assert_eq!(app.ended(), Some(BY_ITSELF), "{kind}");
        println!("{kind}: {ms} ms");
        assert!(ms < 9000, "{kind} {ms}");
    }
}
/// A window that is gone does not say that the work is done. Whoever saves
/// behind it is never ended from outside, however long that takes.
#[test]
fn an_app_that_saves_after_its_window_is_gone_gets_the_time() {
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        for kind in [
            "saving",
            "saving behind",
            "hides, then saves",
            "tray, then saves",
        ] {
            s.spawn(move || {
                let mut app = StandIn::start(kind);
                let (ending, ms) = app.quit();
                println!("{kind}: {ms} ms {ending:?}");
                assert!(matches!(ending, Ending::Gone | Ending::Behind), "{kind}");
                assert_eq!(app.last(), Some(BY_ITSELF), "{kind}");
            });
            let stop = &stop;
            s.spawn(move || {
                let mut app = StandIn::start(kind);
                let key = app.key();
                let closing = close_with_app(app.window(), || vec![key], stop);
                let left = closing == Closing::Left(Ending::Behind);
                assert!(left || closing == Closing::App, "close {kind} {closing:?}");
                assert_eq!(app.last(), Some(BY_ITSELF), "close {kind}");
            });
        }
        s.spawn(|| {
            let mut app = StandIn::start("lingers");
            let (ending, ms) = app.quit();
            println!("lingers: {ms} ms");
            assert_eq!((ending, app.ended()), (Ending::Behind, None));
        });
        s.spawn(|| {
            let mut app = StandIn::start("lingers");
            let ending = ask_to_end(&[app.key()], &[app.window()], None, None, &stop);
            assert_eq!((ending, app.ended()), (Ending::Behind, None));
        });
    });
}
/// Asked again, or first closed and then asked to quit, it is still at work.
/// An icon in the tray does not change that.
#[test]
fn a_second_quit_does_not_end_what_the_first_left_at_work() {
    let stop = &AtomicBool::new(false);
    std::thread::scope(|s| {
        for (kind, close) in [
            ("saving long", false),
            ("saving long", true),
            ("hides, then closes", false),
            ("one saves, one hides", false),
        ] {
            s.spawn(move || {
                let mut app = StandIn::start(kind);
                if close {
                    let key = app.key();
                    let closing = close_with_app(app.window(), || vec![key], stop);
                    assert_eq!(closing, Closing::App, "{kind}");
                } else {
                    assert_eq!(app.quit().0, Ending::Behind, "{kind}");
                }
                let again = app.quit().0;
                assert!(matches!(again, Ending::Behind | Ending::Gone), "{again:?}");
                assert_eq!(app.last(), Some(BY_ITSELF), "{kind} {close}");
            });
        }
    });
}
/// It said yes to Windows, as any program does that never thought of it.
#[test]
fn a_tray_app_that_records_or_is_on_its_way_out_is_left() {
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut app = StandIn::start("tray at work");
            for _ in 0..2 {
                assert_eq!((app.quit().0, app.ended()), (Ending::Behind, None));
            }
        });
        s.spawn(|| {
            let mut app = StandIn::start("tray, leaves late");
            assert_eq!((app.quit().0, app.last()), (Ending::Gone, Some(BY_ITSELF)));
        });
    });
}
/// Only an icon in the tray tells that an app means to stay out of sight. One
/// without might be saving, and is left.
#[test]
fn a_tray_app_that_does_not_go_is_ended() {
    std::thread::scope(|s| {
        for (kind, want, code) in [
            ("deaf tray", Ending::Gone, Some(0)),
            ("hides for good", Ending::Behind, None),
        ] {
            s.spawn(move || {
                let mut app = StandIn::start(kind);
                let (ending, ms) = app.quit();
                println!("{kind}: {ms} ms");
                assert_eq!((ending, app.ended()), (want, code), "{kind}");
                assert!(code.is_none() || ms >= SAVING.as_millis(), "{kind} {ms}");
            });
        }
    });
    let discord = r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe";
    assert_eq!(patience(discord), CHATTING);
    assert_eq!(patience(r"C:\Apps\Backup.exe"), SAVING);
}
/// The window that carries the events of a Tauri app can be seen, as Windows
/// counts it, and nobody can click it. Closed, the app is lost.
#[test]
fn a_window_that_nobody_can_click_is_never_closed() {
    let mut app = StandIn::start("tauri");
    let all = || tops(&HashSet::from([app.0.id()]), &[]).len();
    assert_eq!(all(), 2);
    let stop = AtomicBool::new(false);
    let ending = ask_to_end(&[app.key()], &[], None, None, &stop);
    assert_eq!((ending, all()), (Ending::Stays(app.window()), 2));
    assert_eq!(app.ended(), None);
}
/// Another process of the same program was never asked: `blender -b` that
/// renders while the window of Blender is closed. What the app itself started
/// goes with it.
#[test]
fn only_what_said_yes_is_ended_and_what_it_started() {
    let stop = AtomicBool::new(false);
    std::thread::scope(|s| {
        for (kind, code) in [("plain", BY_ITSELF), ("deaf tray", 0)] {
            let stop = &stop;
            s.spawn(move || {
                let (mut app, mut job) = (StandIn::start(kind), StandIn::start("no window"));
                let keys = [app.key(), job.key()];
                let ending = ask_to_end(&keys, &[], None, None, stop);
                assert_eq!(ending, Ending::Behind, "{kind}");
                assert_eq!((app.ended(), job.ended()), (Some(code), None), "{kind}");
                // Once more: only the job is left, and it cannot be asked.
                let ending = ask_to_end(&keys, &[], None, None, stop);
                assert_eq!((ending, job.ended()), (Ending::Unasked, None), "{kind}");
            });
            s.spawn(move || {
                let (mut app, mut job) = (StandIn::start(kind), StandIn::start("no window"));
                let keys = vec![app.key(), job.key()];
                let closing = close_with_app(app.window(), || keys, stop);
                let want = match kind {
                    "plain" => Closing::App,
                    _ => Closing::Left(Ending::Behind),
                };
                assert_eq!(closing, want, "close {kind}");
                assert_eq!((app.last(), job.ended()), (Some(code), None), "{kind}");
            });
        }
        // Nor is another one told that it ends, if it only sits in the tray.
        s.spawn(|| {
            let (mut app, mut other) = (StandIn::start("deaf tray"), StandIn::start("tray"));
            assert_eq!(close_one(other.window(), &stop), Ending::Hid);
            let ending = ask_to_end(&[app.key(), other.key()], &[], None, None, &stop);
            assert_eq!((ending, app.ended()), (Ending::Behind, Some(0)));
            assert_eq!(other.ended(), None);
        });
        // A helper goes with the app. One that had a window is at work.
        for (kind, helps) in [
            ("deaf tray with no window", true),
            ("deaf tray with saving long", false),
        ] {
            let stop = &stop;
            s.spawn(move || {
                let mut app = StandIn::start(kind);
                let mut keys = vec![app.key()];
                let (me, exe) = (app.0.id(), keys[0].2.clone());
                let same: Vec<_> = user_processes()
                    .into_iter()
                    .filter(|p| p.pid != me && p.executable == exe)
                    .collect();
                let pids: Vec<u32> = same.iter().map(|p| p.pid).collect();
                let chains = started_by(&pids);
                let (other, _) = same
                    .iter()
                    .zip(&chains)
                    .find(|(_, chain)| chain.iter().any(|(pid, _)| *pid == me))
                    .expect("what it started");
                keys.push((other.pid, other.birth, exe));
                let began = Instant::now();
                while !helps && !has_window(&keys[1..]) {
                    assert!(began.elapsed() < Duration::from_secs(10));
                    std::thread::sleep(Duration::from_millis(10));
                }
                let ending = ask_to_end(&keys, &[], None, None, stop);
                let want = if helps { Ending::Gone } else { Ending::Behind };
                assert_eq!((ending, app.ended()), (want, Some(0)), "{kind}");
                let left = user_processes();
                let still = |p: &RunningProcess| (p.pid, p.birth) == (other.pid, other.birth);
                assert_eq!(left.iter().any(still), !helps, "{kind}");
            });
        }
    });
}
/// A shell in the panel of an editor or in a terminal has a window that
/// Windows made. It answers yes, whatever the shell is doing.
#[test]
fn a_shell_with_a_job_in_a_terminal_is_left_alone() {
    use windows::Win32::System::{Console::*, Pipes::CreatePipe};
    unsafe {
        let [mut read, mut keys, mut screen, mut write] = [HANDLE::default(); 4];
        CreatePipe(&mut read, &mut keys, None, 0).unwrap();
        CreatePipe(&mut screen, &mut write, None, 0).unwrap();
        let console = CreatePseudoConsole(COORD { X: 80, Y: 25 }, read, write, 0).unwrap();
        // Nobody else reads what it draws, and it would wait for that.
        let raw = screen.0 as usize;
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            let from = HANDLE(raw as _);
            while windows::Win32::Storage::FileSystem::ReadFile(from, Some(&mut b), None, None)
                .is_ok()
            {}
        });
        let mut size = 0;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
        let mut room = vec![0u64; size / 8 + 1];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut size).unwrap();
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            Some(console.0 as *const _),
            size_of::<HPCON>(),
            None,
            None,
        )
        .unwrap();
        let mut start = STARTUPINFOEXW::default();
        start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        start.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        start.lpAttributeList = list;
        let mut made = PROCESS_INFORMATION::default();
        let mut line: Vec<u16> = "cmd.exe /c ping -n 20 127.0.0.1\0".encode_utf16().collect();
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            EXTENDED_STARTUPINFO_PRESENT,
            None,
            None,
            (&raw const start).cast(),
            &mut made,
        )
        .unwrap();
        let shell = Process(made.hProcess);
        let _thread = Process(made.hThread);
        std::thread::sleep(Duration::from_millis(1500));
        let p = user_processes()
            .into_iter()
            .find(|p| p.pid == made.dwProcessId)
            .expect("the shell runs");
        let stop = AtomicBool::new(false);
        let ending = ask_to_end(&[(p.pid, p.birth, p.executable)], &[], None, None, &stop);
        let alive = !exited(&shell);
        let _ = TerminateProcess(shell.0, 1);
        ClosePseudoConsole(console);
        for h in [read, keys, write] {
            let _ = CloseHandle(h);
        }
        assert_eq!((ending, alive), (Ending::Unasked, true));
    }
}
/// A script that something runs out of sight has a real window, hidden.
#[test]
fn a_hidden_console_with_a_job_is_left_alone() {
    unsafe {
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESHOWWINDOW,
            wShowWindow: SW_HIDE.0 as u16,
            ..Default::default()
        };
        let mut made = PROCESS_INFORMATION::default();
        let mut line: Vec<u16> = "cmd.exe /c ping -n 20 127.0.0.1\0".encode_utf16().collect();
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NEW_CONSOLE,
            None,
            None,
            &start,
            &mut made,
        )
        .unwrap();
        let shell = Process(made.hProcess);
        let _thread = Process(made.hThread);
        std::thread::sleep(Duration::from_millis(1500));
        let p = user_processes()
            .into_iter()
            .find(|p| p.pid == made.dwProcessId)
            .expect("the shell runs");
        let windows = tops(&HashSet::from([p.pid]), &[]);
        let stop = AtomicBool::new(false);
        let ending = ask_to_end(&[(p.pid, p.birth, p.executable)], &[], None, None, &stop);
        let alive = !exited(&shell);
        let _ = TerminateProcess(shell.0, 1);
        assert!(windows.iter().all(|t| !t.shown), "{windows:?}");
        assert_eq!((ending, alive), (Ending::Unasked, true));
    }
}
/// Told that it ends, an app may be half shut down. Then a stop comes late.
#[test]
fn a_stop_after_the_app_was_told_leaves_nothing_half_done() {
    let mut app = StandIn::start("deaf tray");
    let keys = [app.key()];
    let window = app.window();
    let stop = AtomicBool::new(false);
    assert_eq!(close_one(window, &stop), Ending::Hid);
    let quit_and_stop = |now: &dyn Fn() -> bool| {
        stop.store(false, Ordering::Release);
        std::thread::scope(|s| {
            let quit = s.spawn(|| ask_to_end(&keys, &[], None, None, &stop));
            while !now() && !quit.is_finished() {
                std::thread::sleep(Duration::from_millis(5));
            }
            stop.store(true, Ordering::Release);
            quit.join().unwrap()
        })
    };
    let heard = || {
        let mut text = [0u16; 16];
        let n = unsafe { GetWindowTextW(HWND(window.0 as _), &mut text) }.max(0) as usize;
        text[..n] == *unsafe { HEARD.as_wide() }
    };
    // While it still gets its time, nothing has been said.
    let began = Instant::now();
    let early = quit_and_stop(&|| began.elapsed() > CHATTING);
    assert_eq!((early, app.ended()), (Ending::Stopped, None));
    assert!(!heard());
    let late = quit_and_stop(&heard);
    assert_eq!((late, app.ended()), (Ending::Gone, Some(0)));
}
/// The law: nothing with a question open, or with a sign of unsaved work, is
/// ended by any way that did not say "force".
#[test]
fn an_app_with_something_to_lose_is_alive_after_every_path() {
    for (kind, shown) in [
        // It asks once it is told to close.
        ("asks", true),
        // It asked already before.
        ("asking", true),
        // It asks once Windows wants to end it.
        ("asks late", true),
        // It has no window left and answers no.
        ("says no", false),
        ("reason", false),
        ("marked", false),
    ] {
        let mut app = StandIn::start(kind);
        let (ending, ms) = app.quit();
        println!("{kind}: {ms} ms");
        let Ending::Asks(front) = ending else {
            panic!("{kind}: {ending:?}")
        };
        assert_eq!(front.is_some(), shown, "{kind}");
        // Asked a second and a third time, it is still left alone.
        assert!(matches!(app.quit().0, Ending::Asks(_)), "{kind} again");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(app.ended(), None, "{kind} was ended");
    }
}
#[test]
fn a_question_on_a_window_is_left_alone_when_that_window_is_closed() {
    for kind in ["asks", "asking"] {
        let mut app = StandIn::start(kind);
        let window = app.window();
        let stop = AtomicBool::new(false);
        let Ending::Asks(Some(front)) = close_one(window, &stop) else {
            panic!("{kind}")
        };
        // The question itself is what comes forward, not the window under it.
        assert_ne!(front, window, "{kind}");
        assert_eq!(app.ended(), None, "{kind}");
    }
    let mut tray = StandIn::start("tray");
    let stop = AtomicBool::new(false);
    assert_eq!(close_one(tray.window(), &stop), Ending::Hid);
    assert!(tray.ended().is_none() && !has_window(&[tray.key()]));
    let mut plain = StandIn::start("plain");
    assert_eq!(close_one(plain.window(), &stop), Ending::Gone);
    assert_eq!(plain.last(), Some(BY_ITSELF));
}
/// "Close X" does what is meant: an app that only hides goes as well. One
/// with another window stays, and so does one that has something to lose.
#[test]
fn closing_an_app_ends_one_that_only_hides() {
    let stop = AtomicBool::new(false);
    for (kind, want, code) in [
        ("plain", Some(Closing::App), Some(BY_ITSELF)),
        ("slow", Some(Closing::App), Some(BY_ITSELF)),
        ("tray", Some(Closing::App), Some(BY_ITSELF)),
        ("deaf tray", Some(Closing::App), Some(0)),
        ("two windows", Some(Closing::Window), None),
        ("says no", Some(Closing::Left(Ending::Asks(None))), None),
        ("asks", None, None),
    ] {
        let mut app = StandIn::start(kind);
        let key = app.key();
        let began = Instant::now();
        let closing = close_with_app(app.window(), || vec![key], &stop);
        println!("close {kind}: {} ms", began.elapsed().as_millis());
        match want {
            Some(want) => assert_eq!(closing, want, "{kind}"),
            None => assert!(matches!(closing, Closing::Left(Ending::Asks(Some(_))))),
        }
        // One whose window is gone may take a moment for the rest.
        let ended = if code.is_some() {
            app.last()
        } else {
            app.ended()
        };
        assert_eq!(ended, code, "{kind}");
    }
}
#[test]
fn what_gives_no_answer_is_not_ended() {
    for (kind, want) in [
        ("asks inside", None),
        ("hung", Some(Ending::Silent)),
        ("hung tray", Some(Ending::Silent)),
        ("no window", Some(Ending::Unasked)),
    ] {
        let mut app = StandIn::start(kind);
        let (ending, ms) = app.quit();
        println!("{kind}: {ms} ms {ending:?}");
        match want {
            Some(want) => assert_eq!(ending, want, "{kind}"),
            None => assert_eq!(ending, Ending::Stays(app.window()), "{kind}"),
        }
        assert_eq!(app.ended(), None, "{kind} was ended");
    }
}
#[test]
fn stop_ends_the_ladder_and_not_the_app() {
    let mut app = StandIn::start("asks inside");
    let stop = AtomicBool::new(false);
    let key = app.key();
    let ending = std::thread::scope(|s| {
        let quit = s.spawn(|| ask_to_end(&[key], &[], None, None, &stop));
        std::thread::sleep(Duration::from_millis(200));
        stop.store(true, Ordering::Release);
        quit.join().unwrap()
    });
    assert_eq!((ending, app.ended()), (Ending::Stopped, None));
    // Stopped before it began, even a tray app is left to run.
    let mut tray = StandIn::start("deaf tray");
    let ending = ask_to_end(&[tray.key()], &[], None, None, &stop);
    assert_eq!((ending, tray.ended()), (Ending::Stopped, None));
}
#[test]
fn an_app_with_a_command_of_its_own_ends_by_it() {
    let mut app = StandIn::start("own command");
    std::fs::write(mark(), app.0.id().to_string()).unwrap();
    let key = app.key();
    let exe = key.2.clone();
    let args = vec![
        "--exact",
        "discovery::quit::tests::stand_in_ends_the_other",
        "--ignored",
    ];
    let stop = AtomicBool::new(false);
    let ending = ask_to_end(&[key], &[], Some((&exe, args)), None, &stop);
    let _ = std::fs::remove_file(mark());
    assert_eq!((ending, app.ended()), (Ending::Gone, Some(BY_ITSELF)));

    let steam = Some("c:/program files (x86)/steam");
    let of = |exe: &str| own_command(exe, steam);
    assert_eq!(
        of(r"C:\Program Files (x86)\Steam\steam.exe"),
        Some("-shutdown")
    );
    assert_eq!(
        of(r"C:\Program Files\Microsoft OneDrive\OneDrive.exe"),
        Some("/shutdown")
    );
    // Another program of that name would be started once more instead.
    assert_eq!(of(r"C:\Tools\steam.exe"), None);
    assert_eq!(of(r"C:\Tools\OneDrive.exe"), None);
    assert_eq!(own_command(r"C:\Steam\steam.exe", None), None);
}
/// Force is the one way that may cost work. It is asked for by name, and the
/// person says yes before it.
#[test]
fn force_ends_an_app_that_asks() {
    for kind in ["asks", "hung"] {
        let mut app = StandIn::start(kind);
        let report = force(&[app.key()]);
        assert_eq!((report.matched, report.exited), (1, 1), "{kind}");
        assert_eq!(app.ended(), Some(0), "{kind}");
    }
}
/// This process is never armed, so none of the doors does anything.
#[test]
fn unarmed_nothing_is_asked_closed_or_ended() {
    assert!(!hardware::armed());
    let mut app = StandIn::start("plain");
    let (key, window) = (app.key(), app.window());
    let stop = AtomicBool::new(false);
    let keys = [key];
    assert_eq!(quit_app(&keys, &[window], &stop), Ending::Unarmed);
    assert_eq!(close_and_look(window, &stop), Ending::Unarmed);
    assert_eq!(
        close_app(window, || keys.to_vec(), &stop),
        Closing::Left(Ending::Unarmed)
    );
    assert_eq!(terminate_verified_processes(&keys), QuitReport::default());
    std::thread::sleep(Duration::from_millis(200));
    assert!(app.ended().is_none() && has_window(&keys));
}
/// A process id is used again. Only the process that was named is touched.
#[test]
fn another_process_of_the_same_id_is_not_ended() {
    let mut app = StandIn::start("deaf tray");
    let (pid, birth, exe) = app.key();
    let stop = AtomicBool::new(false);
    for wrong in [
        (pid, birth + 1, exe.clone()),
        (pid, birth, r"C:\Apps\other.exe".to_owned()),
    ] {
        assert_eq!(
            ask_to_end(std::slice::from_ref(&wrong), &[], None, None, &stop),
            Ending::Gone
        );
        force(&[wrong]);
        assert_eq!(app.ended(), None);
    }
    // Nor is what Windows needs, whatever it is called by.
    let shell = (pid, birth, r"C:\Windows\explorer.exe".to_owned());
    assert_eq!(ask_to_end(&[shell], &[], None, None, &stop), Ending::Denied);
    assert_eq!(app.ended(), None);
}
#[test]
fn a_program_knows_what_started_it() {
    let app = StandIn::start("plain");
    let all = lineage(&[app.0.id(), 0]);
    let me = std::env::current_exe().unwrap();
    let me = norm(&me.to_string_lossy());
    assert_eq!(norm(&all[0][0].path), me);
    assert_eq!(norm(&all[0][1].path), me);
    assert!(all[0][0].family.is_empty() && all[1].is_empty());
}
