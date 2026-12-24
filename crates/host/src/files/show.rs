//! Where the windows of Files come in.
//!
//! There are none yet. Until there are, everything that is asked for goes on
//! to File Explorer, and a debug build writes down what it was asked, so that
//! the way here can be looked at from outside.
use super::ask::Ask;
use platform_win::folders::{to_explorer, Leaves};
use std::time::Instant;

/// Show it from the running Sable, by then at the latest. The answer is the
/// window that shows it. Nothing means that it is not shown, now or later, and
/// whoever asked lets File Explorer do it.
///
/// This runs on a thread of its own, and several at a time.
pub fn show(ask: &Ask, _by: Instant) -> Option<isize> {
    seen(&format!("show {ask:?}")).then_some(1)
}
/// Show it where no Sable runs: Files alone, without a Dock or a Notch. False
/// when it cannot.
pub fn show_alone(ask: &Ask) -> bool {
    seen(&format!("alone {ask:?}"))
}
/// The last way out.
pub fn leave(leaves: Leaves) -> bool {
    if cfg!(debug_assertions) && std::env::var_os(SEEN).is_some() {
        seen(&format!("explorer {leaves:?}"));
        return true;
    }
    to_explorer(leaves)
}

/// A file that a debug build writes each of these into, in place of opening
/// anything. With `SHOWS` it says that there was a window as well.
const SEEN: &str = "SABLE_FILES_SEEN";
const SHOWS: &str = "SABLE_FILES_SHOWS";
fn seen(line: &str) -> bool {
    use std::io::Write;
    let Some(to) = std::env::var_os(SEEN).filter(|_| cfg!(debug_assertions)) else {
        return false;
    };
    let mut how = std::fs::OpenOptions::new();
    if let Ok(mut file) = how.create(true).append(true).open(to) {
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
    std::env::var_os(SHOWS).is_some()
}
