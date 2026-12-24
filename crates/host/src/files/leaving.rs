//! How a Sable without a window is asked to end.
//!
//! Sable Setup closes the windows of every Sable, and a process that has none
//! never hears of it. It would keep `sable.exe` open, and Setup could not
//! remove or replace the program. So Setup also sets an event, for as long as
//! it waits. See `scripts/folders.iss`.
use platform_win::{folders::registry::Root, Process};
use std::time::Duration;
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::WAIT_OBJECT_0,
        System::Threading::{CreateEventW, WaitForSingleObject, INFINITE},
    },
};

/// Says that everybody should leave. It stays so until Setup goes on.
pub const EVENT: &str = "Sable-is-leaving";

/// Set while everybody should leave, for a thread that waits for other things
/// as well.
pub fn event() -> Option<Process> {
    let root = Root::of_this_run()?;
    let name = format!(r"Local\{}", root.path(EVENT).replace('\\', "-"));
    let event = unsafe { CreateEventW(None, true, false, &HSTRING::from(name)) };
    event.ok().map(Process)
}
/// Whether everybody should leave by now.
pub fn is_set(event: &Process) -> bool {
    unsafe { WaitForSingleObject(event.0, 0) == WAIT_OBJECT_0 }
}
/// Once somebody asks this process to end, call `leave` until it says that it
/// is on its way. One that is in the middle of something says no, and is
/// asked again.
pub fn when_asked(mut leave: impl FnMut() -> bool + Send + 'static) {
    let Some(event) = event() else {
        return;
    };
    let raw = event.0 .0 as isize;
    // The thread has it from here on.
    std::mem::forget(event);
    let wait = move || {
        let event = Process(windows::Win32::Foundation::HANDLE(raw as _));
        while unsafe { WaitForSingleObject(event.0, INFINITE) } == WAIT_OBJECT_0 {
            if leave() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200))
        }
    };
    // Without the thread it ends as it always has, on its own.
    let _ = std::thread::Builder::new()
        .name("asked to leave".into())
        .spawn(wait);
}
