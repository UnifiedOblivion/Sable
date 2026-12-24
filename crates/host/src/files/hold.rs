//! `sable.exe --hold-folders <process>`: beside a portable Sable that has
//! folders, for as long as it runs.
//!
//! A portable copy can be deleted or carried away as soon as it is closed.
//! Then every folder on the PC would ask for a program that is gone. So this
//! waits for that Sable to end, however it ends, and for the end of the
//! session, and gives folders back until it starts again.
use super::{
    held_here, leaving, serve,
    take::{for_now, standing, End},
};
use platform_win::{
    folders::claim::{Standing, Stay},
    pipe::Pipe,
    Process, Window,
};
use std::{
    os::windows::process::CommandExt,
    process::Command,
    time::{Duration, Instant},
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

/// How long after its end a Sable may start again before folders go back. An
/// update ends one and starts the next.
const PAUSE: Duration = Duration::from_secs(5);

/// Start it beside this process, where this copy has folders and may be
/// carried away. It outlives this one, and is not waited for.
pub fn watch_over() {
    let while_running = |standing| {
        let stay = Stay::WhileRunning;
        matches!(standing, Standing::Held { stay: s, .. } if s == stay)
    };
    if !held_here() || !while_running(standing()) {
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
    let _ = start(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| start(PROCESS_CREATION_FLAGS(0)));
}
pub fn run() -> i32 {
    let id = std::env::args().nth(2).and_then(|id| id.parse().ok());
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
    for_now() as i32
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
/// Whether another Sable of this folder answers by now.
fn goes_on() -> bool {
    let Some(name) = serve::name() else {
        return false;
    };
    let end = Instant::now() + PAUSE;
    while Instant::now() < end {
        // It hears nothing after this, and forgets it.
        if Pipe::connect(&name, Instant::now()).is_ok() {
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
        WM_ENDSESSION if w.0 != 0 => std::process::exit(for_now() as i32),
        // Somebody closes every Sable, as Sable Setup does.
        WM_CLOSE => std::process::exit(for_now() as i32),
        _ => DefWindowProcW(h, msg, w, l),
    }
}
