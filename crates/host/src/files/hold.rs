//! `sable.exe --hold-folders <process>`: beside a Sable that has folders, for
//! as long as it runs.
//!
//! What lies where Sable was can change as soon as it is closed. A portable
//! copy is deleted or carried away, an older version is put over a newer one
//! and does not know `--open`. Then every folder on the PC would ask for a
//! program that is gone. So this waits for that Sable to end, however it
//! ends, and for the end of the session, and gives folders back until it
//! starts again.
use super::{
    held_here, leaving, serve,
    take::{for_now, End},
};
use platform_win::{pipe::Pipe, Process, Window};
use std::{
    os::windows::process::CommandExt,
    process::{Child, Command},
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

/// How long after its end a Sable may start again before folders go back. An
/// update ends one and starts the next.
const PAUSE: Duration = Duration::from_secs(5);

/// Start it beside this process, where this copy has folders or is about to
/// take them. It is there before they are taken: this process may be closed
/// in the middle of that, and the one that takes them goes on. It outlives
/// this one.
pub fn watch_over(soon: bool) {
    if !soon && !held_here() {
        return;
    }
    let start = |flags: PROCESS_CREATION_FLAGS| {
        Command::new(std::env::current_exe()?)
            .args(["--hold-folders", &std::process::id().to_string()])
            .creation_flags(flags.0)
            .spawn()
    };
    // Whoever has started Sable in a job would end this with it. Not every
    // job lets a process leave.
    let start = move || {
        start(CREATE_BREAKAWAY_FROM_JOB)
            .or_else(|_| start(PROCESS_CREATION_FLAGS(0)))
            .ok()
    };
    let Some(first) = start() else { return };
    let _ = std::thread::Builder::new()
        .name("folders held".into())
        .stack_size(64 << 10)
        .spawn(move || keep(first, start, held_here, STEP));
}
/// Before it is looked at again how things stand.
const STEP: Duration = Duration::from_secs(1);
/// Somebody who ends it again and again means it.
const STARTS: usize = 5;
/// Start another one where it was ended by itself, by a cleaner or in Task
/// Manager: without it nobody gives folders back once this process is gone.
/// It ends well where there is one already, and where folders went back.
fn keep(first: Child, start: impl Fn() -> Option<Child>, held: impl Fn() -> bool, step: Duration) {
    let mut one = first;
    for _ in 0..STARTS {
        if one.wait().is_ok_and(|end| end.success()) {
            return;
        }
        std::thread::sleep(step);
        if !held() {
            return;
        }
        let Some(next) = start() else { return };
        one = next
    }
}
pub fn run() -> i32 {
    let id = std::env::args().nth(2).and_then(|id| id.parse().ok());
    // Folders can be turned off and on again as often as somebody likes, and
    // one of these is enough for one Sable.
    let name = HSTRING::from(format!(r"Local\Sable-holds-{}", id.unwrap_or_default()));
    let (_only, there) = unsafe {
        let only = CreateMutexW(None, false, &name).map(Process);
        (only, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    if there {
        return End::Done as i32;
    }
    // Windows asks this one after every other program. While one of those can
    // still stop the shutdown, folders stay where they are.
    let _ = unsafe { SetProcessShutdownParameters(0x1FF, 0) };
    let sable = id.and_then(|id| unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }.ok());
    let window = window();
    if let Some(own) = &window {
        let own = own.0 .0 as isize;
        // A window that was never shown may not be found by whoever closes
        // them all.
        leaving::when_asked(move || unsafe {
            PostMessageW(Some(HWND(own as _)), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
        })
    }
    if let Some(sable) = sable.map(Process) {
        until_gone(&sable);
        if goes_on() {
            // The next Sable has one of these of its own.
            return End::Done as i32;
        }
    }
    drop(window);
    give(answers, Duration::from_secs(2)) as i32
}
/// Give folders back, and try again where Windows refused: a scanner or a
/// cleaner can have the keys for a moment, and nobody comes after this.
fn give(started: impl Fn() -> bool, pause: Duration) -> End {
    let mut tries = 0..4;
    loop {
        let end = for_now(&started);
        if end != End::Failed || tries.next().is_none() {
            return end;
        }
        std::thread::sleep(pause)
    }
}
/// Answer for the window until that process has ended.
fn until_gone(sable: &Process) {
    loop {
        let all = [sable.0];
        let first = unsafe { MsgWaitForMultipleObjects(Some(&all), false, INFINITE, QS_ALLINPUT) };
        if first != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
            return;
        }
        pump()
    }
}
fn pump() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}
/// Whether a Sable of this folder answers. It hears nothing after this, and
/// forgets it.
fn answers() -> bool {
    serve::name().is_some_and(|name| Pipe::connect(&name, Instant::now()).is_ok())
}
/// Whether another one has started before the pause is over.
fn goes_on() -> bool {
    let end = Instant::now() + PAUSE;
    while Instant::now() < end {
        if answers() {
            return true;
        }
        pump();
        std::thread::sleep(Duration::from_millis(250))
    }
    false
}

/// Never shown. Windows tells windows, and nobody else, that the session ends.
fn window() -> Option<Window> {
    const CLASS: PCWSTR = w!("SableHoldsFolders");
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: CLASS,
            hInstance: GetModuleHandleW(None).ok()?.into(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let quiet = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (h, style) = (Some(class.hInstance), WS_POPUP);
        CreateWindowExW(quiet, CLASS, None, style, 0, 0, 0, 0, None, None, h, None)
            .ok()
            .map(Window)
    }
}
unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Windows ends this process once it has answered, and asks for that
        // within five seconds. It takes a tenth of one. No other program can
        // be started any more by now, so it is done right here.
        WM_ENDSESSION if w.0 != 0 => std::process::exit(give(|| false, SHORT) as i32),
        // Somebody closes every Sable, as Sable Setup does.
        WM_CLOSE => std::process::exit(give(|| false, SHORT) as i32),
        _ => DefWindowProcW(h, msg, w, l),
    }
}
/// Whoever asks does not wait for long.
const SHORT: Duration = Duration::from_millis(300);

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn ends(code: i32) -> Child {
        Command::new(r"C:\Windows\System32\cmd.exe")
            .args(["/d", "/c", "exit", &code.to_string()])
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .unwrap()
    }
    /// What each of them ends with, and how many were started after the first.
    fn started(codes: &[i32], held: impl Fn(usize) -> bool) -> usize {
        let count = Cell::new(0);
        let start = || {
            count.set(count.get() + 1);
            Some(ends(codes.get(count.get()).copied().unwrap_or(1)))
        };
        let holds = || held(count.get());
        keep(ends(codes[0]), start, holds, Duration::ZERO);
        count.get()
    }

    #[test]
    fn one_that_was_ended_is_started_again() {
        // Ended twice from outside. The third gives folders back by itself.
        assert_eq!(started(&[1, 1, 0], |_| true), 2);
        // There was one already.
        assert_eq!(started(&[0], |_| true), 0);
        // Folders went back meanwhile, or were never taken.
        assert_eq!(started(&[1], |_| false), 0);
        assert_eq!(started(&[1, 1, 1], |count| count == 0), 1);
        // Somebody does not want it.
        assert_eq!(started(&[1], |_| true), STARTS);
    }
}
