//! Keeps an Explorer window unseen while it is on its way to the file
//! manager, and makes sure it is seen again if it does not get there.
//!
//! The window is made fully transparent and nothing else: its place, its
//! size and its loading are left as they are. Windows does not allow another
//! program's window to be cloaked. Whatever is held is written down where
//! every thread can reach it, so an exit or a failure gives it back too.
use super::*;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering::SeqCst};
use windows::Win32::System::SystemInformation::GetTickCount64;

/// More at once than this are handed over in plain sight.
const ROOM: usize = 8;
static HELD: [AtomicIsize; ROOM] = [const { AtomicIsize::new(0) }; ROOM];
static SINCE: [AtomicU64; ROOM] = [const { AtomicU64::new(0) }; ROOM];

/// Whether a window is hidden here, on its way to the file manager.
pub fn held(window: isize) -> bool {
    window != 0 && HELD.iter().any(|h| h.load(SeqCst) == window)
}
/// Make a window opaque. This asks Explorer nothing, so it works at once,
/// also while Explorer is busy or hangs.
fn show(h: HWND) {
    unsafe {
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
    }
}
/// Take the style off as well, so nothing of this is left on the window.
/// That waits for the window to answer, so only its own thread here does it.
fn tidy(h: HWND) {
    unsafe {
        if !IsHungAppWindow(h).as_bool() {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
            let all = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN;
            let _ = RedrawWindow(Some(h), None, None, all);
        }
    }
}
/// Let go of one and show it. It is no longer held from here on, so nothing
/// closes it any more.
fn lift(raw: isize) {
    for slot in &HELD {
        let _ = slot.compare_exchange(raw, 0, SeqCst, SeqCst);
    }
    show(handle(raw))
}
/// Show every window that is held. Safe from any thread, a failing one too.
pub fn let_go_all() {
    for slot in &HELD {
        let raw = slot.load(SeqCst);
        if raw != 0 {
            lift(raw)
        }
    }
}
/// Show what has been held for longer than any step may take. Returns the
/// milliseconds until the next one is due, or nothing when none is held.
pub fn let_go_late() -> Option<u32> {
    let limit = rules::LONGEST.as_millis() as u64;
    let now = unsafe { GetTickCount64() };
    let mut next = None;
    for (slot, since) in HELD.iter().zip(&SINCE) {
        let raw = slot.load(SeqCst);
        if raw == 0 {
            continue;
        }
        let age = now.saturating_sub(since.load(SeqCst));
        if age >= limit {
            lift(raw)
        } else {
            let left = (limit - age) as u32;
            next = Some(next.map_or(left, |n: u32| n.min(left)))
        }
    }
    next
}
/// Show a folder window that a copy of Sable hid and never gave back,
/// because it was ended from outside.
pub fn recover(h: HWND) {
    unsafe {
        let (mut alpha, mut flags) = (255, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        let layered = GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize != 0;
        if layered
            && !held(h.0 as isize)
            && GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)).is_ok()
            && flags.0 & LWA_ALPHA.0 != 0
            && alpha == 0
        {
            show(h)
        }
    }
}

/// One hidden window. It is shown again when this is dropped.
pub struct Veil(isize);
impl Veil {
    /// Nothing when there is no room, or when the window is already drawn
    /// through someone else's transparency.
    pub fn new(h: HWND) -> Option<Self> {
        let raw = h.0 as isize;
        let style = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) };
        if raw == 0 || style & WS_EX_LAYERED.0 as isize != 0 {
            return None;
        }
        let now = unsafe { GetTickCount64() };
        let slot = HELD
            .iter()
            .position(|s| s.compare_exchange(0, raw, SeqCst, SeqCst).is_ok())?;
        SINCE[slot].store(now, SeqCst);
        let veil = Self(raw);
        unsafe {
            // Between the two the window is not drawn at all.
            SetWindowLongPtrW(h, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        }
        if !veil.holds() {
            // Given back while it was being hidden.
            show(h)
        }
        Some(veil)
    }
    pub fn holds(&self) -> bool {
        held(self.0)
    }
}
impl Drop for Veil {
    fn drop(&mut self) {
        lift(self.0);
        tidy(handle(self.0))
    }
}

/// There is one list of what is held, and the end of any watch empties it.
/// Tests that hold a window or run a watch do so one at a time.
#[cfg(test)]
pub fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ALONE.lock().unwrap_or_else(|e| e.into_inner())
}
#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    /// An empty window of this test's own, never shown.
    fn made() -> Window {
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        Window(unsafe {
            CreateWindowExW(
                style,
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        })
    }
    fn alpha(h: HWND) -> Option<u8> {
        let mut alpha = 0;
        unsafe { GetLayeredWindowAttributes(h, None, Some(&mut alpha), None) }
            .ok()
            .map(|_| alpha)
    }
    #[test]
    fn a_window_is_shown_again_however_it_ends() {
        let _alone = alone();
        let w = made();
        let raw = w.0 .0 as isize;
        let before = unsafe { GetWindowLongPtrW(w.0, GWL_EXSTYLE) };
        let as_before = || unsafe { GetWindowLongPtrW(w.0, GWL_EXSTYLE) } == before;
        let veil = Veil::new(w.0).unwrap();
        assert!(held(raw) && veil.holds());
        assert_eq!(alpha(w.0), Some(0));
        assert!(let_go_late().is_some_and(|ms| ms > 1000));
        drop(veil);
        assert!(!held(raw) && as_before());
        assert_eq!(let_go_late(), None);
        // Given back from outside: the one that held it learns of it.
        let veil = Veil::new(w.0).unwrap();
        let_go_all();
        assert!(!veil.holds());
        assert_eq!(alpha(w.0), Some(255));
        drop(veil);
        assert!(as_before());
        // Held for too long.
        let veil = Veil::new(w.0).unwrap();
        let slot = HELD.iter().position(|h| h.load(SeqCst) == raw).unwrap();
        SINCE[slot].store(0, SeqCst);
        assert_eq!(let_go_late(), None);
        assert!(!veil.holds());
        assert_eq!(alpha(w.0), Some(255));
        drop(veil);
        // Hidden by a copy that was ended before it could give it back.
        std::mem::forget(Veil::new(w.0).unwrap());
        HELD[slot].store(0, SeqCst);
        assert_eq!(alpha(w.0), Some(0));
        recover(w.0);
        assert_eq!(alpha(w.0), Some(255));
    }
    #[test]
    fn a_window_that_is_already_see_through_is_left_alone() {
        let _alone = alone();
        let w = made();
        unsafe {
            SetWindowLongPtrW(w.0, GWL_EXSTYLE, WS_EX_LAYERED.0 as isize);
            SetLayeredWindowAttributes(w.0, COLORREF(0), 90, LWA_ALPHA).unwrap();
        }
        assert!(Veil::new(w.0).is_none());
        recover(w.0);
        assert_eq!(alpha(w.0), Some(90));
    }
}
