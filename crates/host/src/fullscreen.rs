//! Tells the loop when a full-screen app may have arrived or gone, without
//! ever asking on a timer. Two things can change what covers a display:
//! another window comes to the front, or the window in front changes its
//! size in place, as a browser does on F11. Windows reports both as
//! events. The first is watched for every app, the second only for the
//! one window in front, and only a change in whether that window fills
//! its display is passed on.
use super::*;
use std::cell::Cell;
use windows::Win32::UI::Accessibility::*;

struct Hook(HWINEVENTHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}
thread_local! {
    /// The window in front, and whether it filled its display when last
    /// looked at.
    static WATCHED: Cell<(isize, bool)> = const { Cell::new((0, false)) };
    /// Events that reached the callback, for the proofs and the tests.
    pub static EVENTS: Cell<u32> = const { Cell::new(0) };
}
/// `wparam` of `COVER_CHANGED` when another window came to the front, so
/// the watch has to move to it.
pub const FRONT: usize = 1;
fn tell(front: bool) {
    unsafe {
        let _ = PostThreadMessageW(
            GetCurrentThreadId(),
            native::COVER_CHANGED,
            WPARAM(if front { FRONT } else { 0 }),
            LPARAM(0),
        );
    }
}
unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    EVENTS.set(EVENTS.get().wrapping_add(1));
    if event == EVENT_SYSTEM_FOREGROUND {
        return tell(true);
    }
    // A pointer or a caret moving is reported here too. Only the window
    // itself changing its place can change what covers the display.
    if event != EVENT_OBJECT_LOCATIONCHANGE || object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let (watched, covered) = WATCHED.get();
    if watched == 0 || hwnd.0 as isize != watched {
        return;
    }
    let now = screens::fills_its_display(hwnd);
    if now != covered {
        WATCHED.set((watched, now));
        tell(false)
    }
}
fn hook(event: u32, process: u32, thread: u32, skip_own: bool) -> Option<Hook> {
    let flags = WINEVENT_OUTOFCONTEXT | if skip_own { WINEVENT_SKIPOWNPROCESS } else { 0 };
    let h = unsafe { SetWinEventHook(event, event, None, Some(on_event), process, thread, flags) };
    (!h.is_invalid()).then_some(Hook(h))
}
/// The two watches. Made by the interactive shell on its main thread, and
/// dropped with it. Events are delivered on that thread as it reads its
/// messages.
pub struct Watch {
    _front: Hook,
    place: Option<Hook>,
}
impl Watch {
    pub fn new() -> Option<Self> {
        let mut watch = Self {
            _front: hook(EVENT_SYSTEM_FOREGROUND, 0, 0, true)?,
            place: None,
        };
        watch.follow(unsafe { GetForegroundWindow() });
        Some(watch)
    }
    /// Watch this window for a change of place: the one in front now.
    /// The shell's own windows and no window at all are not watched.
    pub fn follow(&mut self, front: HWND) {
        self.place = None;
        WATCHED.set((0, false));
        unsafe {
            let root = GetAncestor(front, GA_ROOT);
            if root.is_invalid() {
                return;
            }
            let mut process = 0;
            let thread = GetWindowThreadProcessId(root, Some(&mut process));
            if thread == 0 || process == GetCurrentProcessId() {
                return;
            }
            WATCHED.set((root.0 as isize, screens::fills_its_display(root)));
            self.place = hook(EVENT_OBJECT_LOCATIONCHANGE, process, thread, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A window that grows to fill its display in place, with no change of
    /// focus, is reported once, and the report wakes a waiting loop. Then
    /// it shrinks back and is reported again. Moving it without changing
    /// whether it fills the display reports nothing.
    #[test]
    fn in_place_fullscreen_wakes_the_loop() {
        unsafe {
            // A window on another thread stands in for another app: the
            // hook is told which thread to listen to, as it is for the
            // window in front.
            let (tx, rx) = std::sync::mpsc::channel();
            let (go, steps) = std::sync::mpsc::channel::<Option<RECT>>();
            let other = std::thread::spawn(move || {
                let win = CreateWindowExW(
                    // Click-through and never focused: the pointer and the
                    // keyboard stay with whatever the user is doing.
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                    windows::core::w!("STATIC"),
                    windows::core::w!("Sable cover test"),
                    WS_POPUP,
                    40,
                    40,
                    200,
                    120,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap();
                // Fully transparent: the test puts nothing on the screen.
                let _ = SetLayeredWindowAttributes(win, COLORREF(0), 0, LWA_ALPHA);
                let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
                tx.send((win.0 as isize, GetCurrentThreadId())).unwrap();
                while let Ok(Some(r)) = steps.recv() {
                    let _ = SetWindowPos(
                        win,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                }
                let _ = DestroyWindow(win);
            });
            let (raw, thread) = rx.recv().unwrap();
            let win = HWND(raw as _);
            use windows::Win32::Graphics::Gdi::*;
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            assert!(
                GetMonitorInfoW(MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST), &mut info)
                    .as_bool()
            );
            assert!(!screens::fills_its_display(win));
            WATCHED.set((raw, false));
            let _place = hook(
                EVENT_OBJECT_LOCATIONCHANGE,
                GetCurrentProcessId(),
                thread,
                false,
            )
            .expect("a location hook");
            // Wait as the shell's loop waits, and count what it is told.
            let told = |step: RECT| -> (u32, bool) {
                go.send(Some(step)).unwrap();
                let (mut count, mut woke) = (0, false);
                let end = now() + 1.5;
                while now() < end {
                    let r = MsgWaitForMultipleObjectsEx(
                        None,
                        ((end - now()) * 1000.) as u32,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    woke |= r != WAIT_TIMEOUT;
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        if m.message == native::COVER_CHANGED {
                            count += 1
                        }
                    }
                    if count > 0 {
                        break;
                    }
                }
                (count, woke)
            };
            let small = RECT {
                left: 60,
                top: 60,
                right: 300,
                bottom: 200,
            };
            // Moved, still small: nothing to report.
            assert_eq!(told(small).0, 0);
            // Filling the display, in place.
            let (count, woke) = told(info.rcMonitor);
            assert_eq!(count, 1, "the change was not reported");
            assert!(woke, "the event did not wake the waiting loop");
            assert!(WATCHED.get().1 && screens::fills_its_display(win));
            // Back to a window.
            assert_eq!(told(small).0, 1);
            assert!(!WATCHED.get().1);
            assert!(EVENTS.get() >= 3);
            go.send(None).unwrap();
            other.join().unwrap();
        }
    }
}
