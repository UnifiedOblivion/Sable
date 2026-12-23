//! Folders that other programs send to File Explorer, handed to the program
//! this PC opens folders with, while the setting is on.
use super::*;
use platform_win::folders::Watch;

/// A folder window that was hidden stays with File Explorer after all, so
/// the Dock has one more window to show.
pub const KEPT: u32 = WM_APP + 71;

/// The watch on File Explorer's windows. With the setting off there is none:
/// no thread, no hook and nothing registered.
#[derive(Default)]
pub struct Handover(Option<Watch>);
impl Handover {
    /// Start or stop as the setting says. A proof, which is not `live`,
    /// never touches anyone's windows.
    fn sync(&mut self, prefs: &Preferences, live: bool) {
        if !live || !prefs.replace_explorer {
            self.0 = None
        } else if self.0.is_none() {
            let shell = unsafe { GetCurrentThreadId() };
            self.0 = Watch::new(move || unsafe {
                let _ = PostThreadMessageW(shell, KEPT, WPARAM(0), LPARAM(0));
            })
        }
    }
    /// A window of some program has appeared.
    pub fn appeared(&self, window: isize) {
        if let Some(watch) = &self.0 {
            watch.appeared(window)
        }
    }
}
impl App {
    /// At start, and when the setting changes.
    pub fn sync_handover(&mut self) {
        self.handover.sync(&self.bar.prefs, self.bar.writable)
    }
}

#[test]
fn nothing_watches_file_explorer_until_it_is_asked_to() {
    let (mut handover, mut prefs) = (Handover::default(), Preferences::default());
    let mut runs = |prefs: &Preferences, live| {
        handover.sync(prefs, live);
        handover.0.is_some()
    };
    assert!(!runs(&prefs, true));
    prefs.replace_explorer = true;
    assert!(!runs(&prefs, false));
    assert!(runs(&prefs, true));
    prefs.replace_explorer = false;
    assert!(!runs(&prefs, true));
}
