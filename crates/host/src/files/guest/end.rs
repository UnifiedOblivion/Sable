//! How a process with other makers' code in it ends. Nobody in there is asked
//! to put itself away, for that is where it would hang.
//!
//! It is never ended in its first second. Windows still sets itself up in it
//! then, and may have a lock that every program on this PC shares. One that is
//! ended with a place in the lock of Quick access has every rename wait half a
//! minute, in all of them. The guest itself does not read that list
//! (`tests/places.rs`), and nobody knows of those who are loaded into it.
use std::{
    os::windows::io::{AsRawHandle, OwnedHandle},
    sync::LazyLock,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::HANDLE, System::Threading::*};

const YOUNG: Duration = Duration::from_secs(1);
/// One that hears that it is not needed any more goes by itself in this time,
/// or it hangs.
const GOES: Duration = Duration::from_millis(500);

static BORN: LazyLock<Instant> = LazyLock::new(Instant::now);
/// The first thing such a process does.
pub fn begins() {
    LazyLock::force(&BORN);
}
/// End this process.
pub fn end() -> ! {
    std::thread::sleep(YOUNG.saturating_sub(BORN.elapsed()));
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::abort()
}
/// See that one ends that was started at `born` and has just been told to go.
/// Nobody waits for that.
pub fn see_to(process: &OwnedHandle, born: Instant) {
    let Ok(process) = process.try_clone() else {
        return;
    };
    let wait = GOES.max(YOUNG.saturating_sub(born.elapsed()) + GOES);
    std::thread::spawn(move || unsafe {
        let process = HANDLE(process.as_raw_handle());
        WaitForSingleObject(process, wait.as_millis() as u32);
        // Nothing happens to one that has gone.
        let _ = TerminateProcess(process, 1);
    });
}
