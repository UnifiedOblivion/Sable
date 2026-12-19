//! The Windows taskbar, put away while Sable's Dock stands in for it.
//!
//! Windows has no setting that removes its taskbar, only one that slides
//! it off the edge until the pointer comes near. Hiding the taskbar's
//! windows removes it on every display. The Start menu, the Win key and
//! the notification area keep working: they do not need those windows to
//! be seen.
//!
//! Explorer shows a taskbar again when it makes one anew (it restarted, a
//! display was added) and sometimes when another of its taskbars changes.
//! Windows reports a window being shown as an event, so a taskbar that
//! comes back is hidden again as it appears. Nothing is asked on a timer.
//!
//! They come back when the setting is turned off and when Sable quits, so
//! a PC is never left without any taskbar.
use super::*;
use std::cell::Cell;
use windows::{
    core::{w, PCWSTR},
    Win32::UI::{Accessibility::*, Shell::*},
};

struct Hook(HWINEVENTHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}
thread_local! {
    /// Whether a taskbar that Explorer shows is to be hidden again.
    static HIDING: Cell<bool> = const { Cell::new(false) };
}
const BARS: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];

/// The taskbar of the main display, and one for each other display that
/// has its own.
fn bars() -> Vec<HWND> {
    let mut all = vec![];
    unsafe {
        for class in BARS {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, class, PCWSTR::null()) {
                all.push(h);
                after = Some(h)
            }
        }
    }
    all
}
fn is_bar(hwnd: HWND) -> bool {
    let mut name = [0u16; 32];
    let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..len.min(name.len())]);
    name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd"
}
unsafe extern "system" fn on_shown(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if HIDING.get() && object == OBJID_WINDOW.0 && child == 0 && is_bar(hwnd) {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}
fn state(message: u32, value: Option<u32>) -> u32 {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: unsafe { FindWindowW(BARS[0], PCWSTR::null()) }.unwrap_or_default(),
        lParam: LPARAM(value.unwrap_or(0) as isize),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut data) as u32 }
}
/// Whether Windows slides its taskbar away. One that stays keeps a strip
/// of every display for itself, hidden or not.
fn slides_away() -> bool {
    state(ABM_GETSTATE, None) & ABS_AUTOHIDE != 0
}
fn slide_away(on: bool) {
    state(
        ABM_SETSTATE,
        Some(if on { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP }),
    );
}

/// The watch on Explorer for a taskbar being shown, while they are hidden.
#[derive(Default)]
pub struct Hidden {
    watch: Option<(u32, Hook)>,
}
impl Hidden {
    pub fn active(&self) -> bool {
        HIDING.get()
    }
    /// Hide every taskbar and keep them so. True when Windows had to be
    /// told to slide its taskbar away first, which the caller remembers so
    /// it can be given back.
    pub fn hide(&mut self) -> bool {
        let Some(&main) = bars().first() else {
            // Explorer is not running: there is nothing to hide yet.
            self.watch = None;
            HIDING.set(true);
            return false;
        };
        let changed = !slides_away();
        if changed {
            slide_away(true)
        }
        HIDING.set(true);
        // Watch the Explorer that owns the taskbar now. A restarted one is
        // another process, and the old watch hears nothing of it.
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(main, Some(&mut process)) };
        if process != 0 && self.watch.as_ref().is_none_or(|w| w.0 != process) {
            let hook = unsafe {
                SetWinEventHook(
                    EVENT_OBJECT_SHOW,
                    EVENT_OBJECT_SHOW,
                    None,
                    Some(on_shown),
                    process,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            self.watch = (!hook.is_invalid()).then_some((process, Hook(hook)));
        }
        for bar in bars() {
            unsafe {
                if IsWindowVisible(bar).as_bool() {
                    let _ = ShowWindow(bar, SW_HIDE);
                }
            }
        }
        changed
    }
    /// Bring every taskbar back. `stay` also tells Windows to stop sliding
    /// it away, where Sable was what turned that on.
    pub fn show(&mut self, stay: bool) {
        if !HIDING.replace(false) {
            return;
        }
        self.watch = None;
        for bar in bars() {
            unsafe {
                let _ = ShowWindow(bar, SW_SHOWNA);
            }
        }
        if stay {
            slide_away(false)
        }
    }
}

impl App {
    /// Hide the Windows taskbar or bring it back, as Settings asks. Called
    /// at start, when the setting changes and when Explorer says it made
    /// its taskbar anew.
    pub fn sync_windows_taskbar(&mut self) {
        if !self.bar.writable {
            return;
        }
        if self.bar.prefs.hide_windows_taskbar {
            if self.windows_taskbar.hide() && !self.bar.prefs.windows_taskbar_slid {
                self.bar.prefs.windows_taskbar_slid = true;
                self.bar.persist()
            }
        } else {
            // Turned off. Windows stops sliding its taskbar away where it
            // was Sable that asked for that, also when this is a later
            // start and the taskbars are already back.
            let stay = std::mem::take(&mut self.bar.prefs.windows_taskbar_slid);
            if self.windows_taskbar.active() {
                self.windows_taskbar.show(stay)
            } else if stay {
                slide_away(false)
            }
            if stay {
                self.bar.persist()
            }
        }
    }
    /// Sable is closing: the Windows taskbar comes back for as long as it
    /// is not running. The setting stays, and hides it again at next start.
    pub fn restore_windows_taskbar(&mut self) {
        self.windows_taskbar.show(false)
    }
}
