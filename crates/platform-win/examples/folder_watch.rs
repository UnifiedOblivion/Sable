//! Runs the folder watch alone, without the shell, its shortcuts or its tray
//! icon, and writes down what could be seen of every Explorer and file
//! manager window meanwhile.
//!
//!     cargo run -p platform-win --example folder_watch -- <seconds> <log> [off]
//!
//! Each line of the log is `unix ms, what, window, ms it could be seen,
//! title`, or how long a window that could not be seen was in front. With `off` nothing is caught, for a reading of what Windows does
//! by itself. While it runs, a folder opened in File Explorer goes to the
//! file manager.
use platform_win::folders::{self, FileManager, Watch};
use std::{
    collections::HashMap,
    fmt::Write as _,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{w, BOOL},
    Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*},
};

static DONE: AtomicBool = AtomicBool::new(false);

fn unix_ms() -> u128 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    since.as_millis()
}
/// Drawn, and not fully transparent.
fn in_sight(h: HWND) -> bool {
    unsafe {
        let (mut cloaked, mut alpha) = (0u32, 255u8);
        let to = (&raw mut cloaked).cast();
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, to, 4);
        let layered = GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize != 0;
        let known = GetLayeredWindowAttributes(h, None, Some(&mut alpha), None).is_ok();
        // A layered window that was given no opacity yet is not drawn.
        IsWindowVisible(h).as_bool() && cloaked == 0 && (!layered || known && alpha > 0)
    }
}
fn text(h: HWND, class: bool) -> String {
    let mut text = [0u16; 256];
    let len = unsafe {
        if class {
            GetClassNameW(h, &mut text)
        } else {
            GetWindowTextW(h, &mut text)
        }
    };
    String::from_utf16_lossy(&text[..len as usize])
}
fn all_windows() -> Vec<isize> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> BOOL {
        unsafe { (*(to.0 as *mut Vec<isize>)).push(h.0 as isize) };
        true.into()
    }
    let mut all = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    all
}
/// Looks every other millisecond at the windows that matter here.
fn observe(manager: Option<FileManager>) -> String {
    struct Seen {
        what: &'static str,
        ms: f64,
        since: Option<Instant>,
        title: String,
    }
    let mut log = String::new();
    let mut windows: HashMap<isize, Option<Seen>> = HashMap::new();
    for h in all_windows() {
        windows.insert(h, None);
    }
    let mut say = |what: &str, h: isize, ms: f64, title: &str| {
        let _ = writeln!(log, "{}\t{what}\t{h:x}\t{ms:.0}\t{title}", unix_ms());
    };
    let mut keys: Option<(isize, Instant)> = None;
    while !DONE.load(Relaxed) {
        // What is typed goes to the window in front. That must not be one
        // that nobody can see.
        let front = unsafe { GetForegroundWindow() };
        let blind = text(front, true) == "CabinetWClass" && !in_sight(front);
        let front = front.0 as isize;
        if let Some((h, since)) = keys.filter(|(h, _)| !blind || *h != front) {
            let ms = since.elapsed().as_secs_f64() * 1000.;
            say("explorer had the keyboard unseen", h, ms, "");
            keys = None
        }
        if blind && keys.is_none() {
            keys = Some((front, Instant::now()))
        }
        let now = all_windows();
        for &h in &now {
            let at = HWND(h as _);
            let entry = windows.entry(h).or_insert_with(|| {
                let explorer = text(at, true) == "CabinetWClass";
                let ours = || manager.as_ref().is_some_and(|m| m.owns_window(h));
                let what = match () {
                    _ if explorer => "explorer",
                    _ if ours() => "manager",
                    _ => return None,
                };
                Some(Seen {
                    what,
                    ms: 0.,
                    since: None,
                    title: String::new(),
                })
            });
            let Some(seen) = entry else { continue };
            match (in_sight(at), seen.since) {
                (true, None) => {
                    seen.since = Some(Instant::now());
                    seen.title = text(at, false);
                    say(&format!("{} in sight", seen.what), h, seen.ms, &seen.title);
                }
                (false, Some(since)) => {
                    seen.ms += since.elapsed().as_secs_f64() * 1000.;
                    seen.since = None;
                    say(&format!("{} out of sight", seen.what), h, seen.ms, "");
                }
                _ => {}
            }
        }
        windows.retain(|h, seen| {
            let here = now.contains(h);
            if let Some(seen) = seen.as_mut().filter(|_| !here) {
                let last = seen.since.map_or(0., |s| s.elapsed().as_secs_f64() * 1000.);
                say(
                    &format!("{} closed", seen.what),
                    *h,
                    seen.ms + last,
                    &seen.title,
                );
            }
            here
        });
        std::thread::sleep(Duration::from_millis(2));
    }
    log
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(seconds), Some(path)) = (args.get(1).and_then(|s| s.parse().ok()), args.get(2))
    else {
        println!("folder_watch <seconds> <log> [off]");
        return;
    };
    let manager = FileManager::current();
    println!(
        "Windows opens folders with {:?}",
        manager.as_ref().map(|m| &m.name)
    );
    let watch = (args.get(3).is_none_or(|a| a != "off")).then(|| Watch::new(|| {}).unwrap());
    let observer = std::thread::spawn(move || observe(manager));
    unsafe {
        // The shell hears of new windows this way too, and passes them on.
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let name = w!("STATIC");
        let ears = CreateWindowExW(
            style, name, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None,
        )
        .unwrap();
        let hook = RegisterWindowMessageW(w!("SHELLHOOK"));
        assert!(RegisterShellHookWindow(ears).as_bool());
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == hook && msg.wParam.0 as u32 & 0x7fff == HSHELL_WINDOWCREATED {
                    if let Some(watch) = &watch {
                        watch.appeared(msg.lParam.0)
                    }
                }
                DispatchMessageW(&msg);
            }
            MsgWaitForMultipleObjects(None, false, 100, QS_ALLINPUT);
        }
        let _ = DestroyWindow(ears);
    }
    drop(watch);
    folders::let_go_all();
    DONE.store(true, Relaxed);
    std::fs::write(path, observer.join().unwrap()).unwrap();
}
