//! Folders that other programs send to File Explorer, handed to the program
//! this PC opens folders with, while the setting is on.
use super::*;
use platform_win::folders::Watch;

/// A folder window that was hidden stays with File Explorer after all, so
/// the Dock has one more window to show.
pub const KEPT: u32 = WM_APP + 71;

/// The watch on File Explorer's windows. With the setting off there is none:
/// no thread, no hook and nothing registered.
pub struct Handover<W = Watch> {
    watch: Option<W>,
    /// Only where folders open in Sable itself.
    here: Option<files::Here>,
}
impl<W> Default for Handover<W> {
    fn default() -> Self {
        Self {
            watch: None,
            here: None,
        }
    }
}
impl<W> Handover<W> {
    /// Start or stop as the setting says. A proof, which is not `live`,
    /// never touches anyone's windows. With no watch yet, a copy of Sable that
    /// was ended may have left a window hidden, whatever the setting is now.
    fn sync(
        &mut self,
        wanted: bool,
        live: bool,
        recover: impl FnOnce(),
        start: impl FnOnce() -> Option<W>,
    ) {
        if live && self.watch.is_none() {
            recover()
        }
        if !live || !wanted {
            self.watch = None
        } else if self.watch.is_none() {
            self.watch = start()
        }
    }
}
impl Handover {
    /// A window of some program has appeared.
    pub fn appeared(&self, window: isize) {
        if let Some(watch) = &self.watch {
            watch.appeared(window)
        }
    }
}
impl App {
    /// At start, when the setting changes, and when folders are taken or
    /// given back.
    pub fn sync_handover(&mut self) {
        let live = self.bar.writable;
        // The watch asks who opens folders, so whoever does is there first.
        let held = live && files::held_here();
        if !held {
            self.handover.here = None
        } else if self.handover.here.is_none() {
            self.handover.here = files::Here::new()
        }
        let shell = unsafe { GetCurrentThreadId() };
        let kept = move || unsafe {
            let _ = PostThreadMessageW(shell, KEPT, WPARAM(0), LPARAM(0));
        };
        let start = || Watch::new(kept);
        let wanted = held || self.bar.prefs.replace_explorer;
        self.handover.sync(wanted, live, folders::recover, start)
    }
}

/// With a watch that only counts, so that no window of this PC is touched.
#[test]
fn nothing_watches_file_explorer_until_it_is_asked_to() {
    use std::cell::Cell;
    struct Counted<'a>(&'a Cell<i32>);
    impl Drop for Counted<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1)
        }
    }
    let (watches, looks) = (Cell::new(0), Cell::new(0));
    let (mut handover, mut prefs) = (Handover::default(), Preferences::default());
    // How many run after it, and how often hidden windows were looked for.
    let mut sync = |prefs: &Preferences, live| {
        let recover = || looks.set(looks.get() + 1);
        handover.sync(prefs.replace_explorer, live, recover, || {
            watches.set(watches.get() + 1);
            Some(Counted(&watches))
        });
        (watches.get(), looks.get())
    };
    prefs.replace_explorer = true;
    assert_eq!(sync(&prefs, false), (0, 0));
    // A window left hidden is found with the setting off too.
    prefs.replace_explorer = false;
    assert_eq!(sync(&prefs, true), (0, 1));
    prefs.replace_explorer = true;
    assert_eq!(sync(&prefs, true), (1, 2));
    assert_eq!(sync(&prefs, true), (1, 2));
    prefs.replace_explorer = false;
    assert_eq!(sync(&prefs, true), (0, 2));
}
