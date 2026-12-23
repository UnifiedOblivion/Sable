//! Keeps an Explorer window unseen while it is on its way to the file
//! manager, and makes sure it is seen again if it does not get there.
//!
//! The window is made fully transparent and nothing else: its place, its
//! size and its loading are left as they are. Windows does not allow another
//! program's window to be cloaked. Whatever is held is written down where
//! every thread can reach it, so an exit or a failure gives it back too.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::SeqCst};
use windows::Win32::System::SystemInformation::GetTickCount64;

/// More at once than this are handed over in plain sight.
const ROOM: usize = 8;
/// In place of a window: someone has taken this place and is about to write
/// down since when. The time that is there belongs to the window before.
const TAKEN: isize = -1;
static HELD: [AtomicIsize; ROOM] = [const { AtomicIsize::new(0) }; ROOM];
static SINCE: [AtomicU64; ROOM] = [const { AtomicU64::new(0) }; ROOM];
/// Sable is ending. From here on nothing is hidden any more.
static ENDED: AtomicBool = AtomicBool::new(false);
/// How many windows are being hidden at this moment.
static MAKING: AtomicU32 = AtomicU32::new(0);

pub fn ended() -> bool {
    ENDED.load(SeqCst)
}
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
pub fn lift(raw: isize) {
    for slot in &HELD {
        let _ = slot.compare_exchange(raw, 0, SeqCst, SeqCst);
    }
    show(handle(raw))
}
/// Show every window that is held. Safe from any thread.
pub fn lift_all() {
    for slot in &HELD {
        let raw = slot.load(SeqCst);
        if raw != 0 && raw != TAKEN {
            lift(raw)
        }
    }
}
/// Sable is ending, by itself, by a failure or because the user signs out:
/// show every window that is held, and never hide one again. Safe from any
/// thread, a failing one too.
pub fn let_go_all() {
    ENDED.store(true, SeqCst);
    lift_all();
    // Another thread may be in the middle of hiding one. It sees the end and
    // shows it again, but only if the process is still there. It may wait for
    // Explorer, or be the thread that failed, so it is not waited for long.
    let from = Instant::now();
    while MAKING.load(SeqCst) > 0 && from.elapsed() < Duration::from_millis(200) {
        std::thread::sleep(Duration::from_millis(1))
    }
    lift_all()
}
/// Show what has been held for longer than any step may take. Returns the
/// milliseconds until the next one is due, or nothing when none is held.
pub fn let_go_late() -> Option<u32> {
    let limit = rules::LONGEST.as_millis() as u64;
    let now = unsafe { GetTickCount64() };
    let mut next = None;
    for (slot, since) in HELD.iter().zip(&SINCE) {
        let raw = slot.load(SeqCst);
        if raw == 0 || raw == TAKEN {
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
/// Show a folder window of Explorer's that a copy of Sable hid and never gave
/// back, because it was ended from outside. It may have been ended before it
/// said how opaque the window is. Windows does not draw one like that, and
/// Explorer itself never makes one.
pub fn recover(h: HWND) {
    unsafe {
        let (mut alpha, mut flags) = (255, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        let layered = GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize != 0;
        let told = GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)).is_ok();
        let unseen = !told || flags.0 & LWA_ALPHA.0 != 0 && alpha == 0;
        if layered && unseen && !held(h.0 as isize) {
            show(h)
        }
    }
}

/// Write down that a window is held, where there is a place left. `between`
/// runs where the place is taken and nothing is in it yet, for the tests.
fn take(raw: isize, between: impl FnOnce()) -> bool {
    let now = unsafe { GetTickCount64() };
    let free = |s: &AtomicIsize| s.compare_exchange(0, TAKEN, SeqCst, SeqCst).is_ok();
    let Some(slot) = HELD.iter().position(free) else {
        return false;
    };
    between();
    SINCE[slot].store(now, SeqCst);
    HELD[slot].store(raw, SeqCst);
    true
}
/// One hidden window. It is shown again when this is dropped.
pub struct Veil(isize);
impl Veil {
    /// Nothing when there is no room, when the window is already drawn
    /// through someone else's transparency, or when Sable is ending.
    pub fn new(h: HWND) -> Option<Self> {
        MAKING.fetch_add(1, SeqCst);
        let veil = Self::hide(h, || {});
        MAKING.fetch_sub(1, SeqCst);
        veil
    }
    /// `between` runs where the window is no longer drawn and not yet
    /// transparent, for the tests.
    fn hide(h: HWND, between: impl FnOnce()) -> Option<Self> {
        let raw = h.0 as isize;
        let style = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) };
        if raw == 0 || style & WS_EX_LAYERED.0 as isize != 0 || ended() {
            return None;
        }
        if !take(raw, || {}) {
            return None;
        }
        let veil = Self(raw);
        unsafe {
            SetWindowLongPtrW(h, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
            between();
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        }
        if ended() {
            return None;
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
/// Tests that hold a window or run a watch do so one at a time, each as if
/// Sable had just started.
#[cfg(test)]
pub fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    ENDED.store(false, SeqCst);
    alone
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
        lift_all();
        assert!(!veil.holds());
        assert_eq!(alpha(w.0), Some(255));
        drop(veil);
        assert!(as_before());
        // The same in the middle of being hidden.
        let veil = Veil::hide(w.0, lift_all).unwrap();
        assert!(!veil.holds());
        assert_eq!(alpha(w.0), Some(255));
        drop(veil);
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
    /// Another thread looks for what was held too long while a window is only
    /// just being hidden, in the place of one from long ago.
    #[test]
    fn a_window_is_not_as_old_as_the_one_before_it() {
        let _alone = alone();
        let w = made();
        let raw = w.0 .0 as isize;
        SINCE.iter().for_each(|since| since.store(0, SeqCst));
        assert!(take(raw, || assert_eq!(let_go_late(), None)));
        assert!(held(raw));
        assert!(let_go_late().is_some_and(|ms| ms > 1000));
        lift(raw);
        // Nor does someone who gives everything back free the place.
        assert!(take(raw, lift_all));
        assert!(held(raw));
        lift(raw)
    }
    /// Ended between the two steps of hiding: no longer drawn, and nothing
    /// says how opaque it is.
    #[test]
    fn a_window_that_was_only_half_hidden_is_found_again() {
        let _alone = alone();
        let w = made();
        unsafe { SetWindowLongPtrW(w.0, GWL_EXSTYLE, WS_EX_LAYERED.0 as isize) };
        assert_eq!(alpha(w.0), None);
        recover(w.0);
        assert_eq!(alpha(w.0), Some(255));
        // One that is not layered is left as it is.
        let plain = made();
        let before = unsafe { GetWindowLongPtrW(plain.0, GWL_EXSTYLE) };
        recover(plain.0);
        assert_eq!(alpha(plain.0), None);
        let now = unsafe { GetWindowLongPtrW(plain.0, GWL_EXSTYLE) };
        assert_eq!(now, before);
    }
    /// Sable ends while another thread is hiding a window, or about to.
    #[test]
    fn nothing_is_hidden_once_sable_ends() {
        let _alone = alone();
        let w = made();
        let before = unsafe { GetWindowLongPtrW(w.0, GWL_EXSTYLE) };
        let as_before = || {
            let now = unsafe { GetWindowLongPtrW(w.0, GWL_EXSTYLE) };
            !held(w.0 .0 as isize) && now == before
        };
        assert!(Veil::hide(w.0, let_go_all).is_none());
        assert!(as_before());
        assert!(Veil::new(w.0).is_none());
        assert!(as_before());
        // The end waits for one that is in the middle of it.
        ENDED.store(false, SeqCst);
        MAKING.fetch_add(1, SeqCst);
        let other = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(40));
            MAKING.fetch_sub(1, SeqCst);
        });
        let from = Instant::now();
        let_go_all();
        assert!(from.elapsed() >= Duration::from_millis(35));
        other.join().unwrap();
        // It does not wait for one that never gets there.
        MAKING.fetch_add(1, SeqCst);
        let from = Instant::now();
        let_go_all();
        MAKING.fetch_sub(1, SeqCst);
        assert!(from.elapsed() < Duration::from_millis(400));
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
