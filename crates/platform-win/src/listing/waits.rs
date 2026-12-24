//! A thread that owns a window may not wait for a disk, a network or the
//! shell. A folder on a dead server would hold the whole window for half a
//! minute. Everything in [`super`] that may wait asks here first, and a debug
//! build stops where the rule is broken.
use std::cell::Cell;

thread_local!(static WINDOWS: Cell<bool> = const { Cell::new(false) });

/// This thread owns windows from here on.
pub fn never_here() {
    WINDOWS.set(true)
}
/// The caller is about to ask the file system or the shell for something.
#[track_caller]
pub fn may() {
    debug_assert!(
        !WINDOWS.get(),
        "the thread of a window asked the file system or the shell"
    )
}

#[test]
fn only_a_windows_thread_is_stopped() {
    may();
    let caught = std::thread::spawn(|| {
        never_here();
        may()
    });
    assert_eq!(caught.join().is_err(), cfg!(debug_assertions));
    may()
}
