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
//! comes back is hidden again as it appears. The minute's tick looks once
//! more, for one that came back unseen, without asking Explorer anything.
//!
//! They come back when the setting is turned off, when Sable quits, when it
//! fails and when the user signs out. They stay away where nothing of Sable
//! runs any more: it was ended from Task Manager, or Windows stopped it on
//! the spot, as it does for a damaged stack or heap (`0xc0000409`). The next
//! Sable takes them over, and gives them back when it ends.
use super::*;
use std::sync::atomic::{
    AtomicBool,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
};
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
/// Whether a taskbar that Explorer shows is to be hidden again. Read by
/// the panic hook too, on whichever thread fails.
static HIDING: AtomicBool = AtomicBool::new(false);
/// Whether Sable was what told Windows to slide its taskbar away, so a
/// failing thread can give that back as well.
static SLID: AtomicBool = AtomicBool::new(false);
thread_local! {
    /// Windows is signing the user out. Read and set by the shell's thread.
    static ENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
const BARS: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];

/// The taskbar of the main display, and one for each other display that
/// has its own.
fn bars() -> Vec<HWND> {
    let mut all = vec![];
    // A test never touches the taskbar of the PC it runs on.
    if cfg!(test) {
        return all;
    }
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
    let slice = &name[..len.min(name.len())];
    let eq =
        |s: &[u8]| slice.len() == s.len() && slice.iter().zip(s).all(|(&w, &b)| w == u16::from(b));
    eq(b"Shell_TrayWnd") || eq(b"Shell_SecondaryTrayWnd")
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
    if HIDING.load(Relaxed) && object == OBJID_WINDOW.0 && child == 0 && is_bar(hwnd) {
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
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
    if cfg!(test) {
        return;
    }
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
        HIDING.load(Acquire)
    }
    /// Hide every taskbar and keep them so. True when Windows had to be
    /// told to slide its taskbar away first, which the caller remembers so
    /// it can be given back.
    pub fn hide(&mut self) -> bool {
        if bars().is_empty() {
            // Explorer is not running: there is nothing to hide yet.
            self.watch = None;
            HIDING.store(true, Release);
            return false;
        }
        let changed = !slides_away();
        if changed {
            // Record SLID before HIDING is published so a panic on another
            // thread restores auto-hide alongside the hidden windows.
            SLID.store(true, Release);
            slide_away(true)
        }
        self.keep();
        changed
    }
    /// Hide any taskbar that is showing, and watch the Explorer that owns
    /// them. Asks Explorer nothing and waits for nothing, so it is safe to
    /// repeat while Explorer is busy.
    pub fn keep(&mut self) {
        HIDING.store(true, Release);
        let all = bars();
        let Some(&main) = all.first() else {
            self.watch = None;
            return;
        };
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
        for bar in all {
            unsafe {
                if IsWindowVisible(bar).as_bool() {
                    let _ = ShowWindowAsync(bar, SW_HIDE);
                }
            }
        }
    }
    /// Bring every taskbar back. `stay` also tells Windows to stop sliding
    /// it away, where Sable was what turned that on. True when Sable was
    /// hiding them.
    pub fn show(&mut self, stay: bool) -> bool {
        self.watch = None;
        if !show_all() {
            return false;
        }
        if stay {
            slide_away(false)
        }
        true
    }
}
/// Bring every taskbar back, if Sable is what hid them. True when it was.
/// Safe from any thread: a failing one calls this before it stops.
pub fn show_all() -> bool {
    if !HIDING.swap(false, AcqRel) {
        return false;
    }
    for bar in bars() {
        unsafe {
            let _ = ShowWindowAsync(bar, SW_SHOWNA);
        }
    }
    true
}
/// The same as Sable ends without closing: it failed, or Windows is signing
/// the user out. Where Sable was what told Windows to slide its taskbar
/// away, that is given back too. A folder window on its way to the file
/// manager is shown again as well.
pub fn give_back() {
    folders::let_go_all();
    if show_all() && SLID.load(Acquire) {
        slide_away(false)
    }
}
/// Sable is being removed, and the last one was ended on the spot with the
/// taskbars put away. No later Sable gives them back, so this does. `slid`
/// is what the settings remember: a Sable that quit has cleared it.
pub fn give_back_for(slid: bool) {
    if !slid {
        return;
    }
    for bar in bars() {
        unsafe {
            let _ = ShowWindowAsync(bar, SW_SHOWNA);
        }
    }
    slide_away(false)
}
/// The user is signing out. Nothing hides a taskbar again after this: giving
/// it back can take the loop long enough to look for what it missed.
pub fn session_ends() {
    ENDING.set(true);
    give_back()
}
/// A failure in Sable gives the Windows taskbar back before the usual
/// report. One that Windows ends the process for on the spot does not get
/// here.
pub fn restore_on_panic() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        give_back();
        usual(info)
    }));
    // A fault in a driver or a part of Windows is no panic. Declared here:
    // the binding needs a part of the bindings nothing else uses.
    type Filter = unsafe extern "system" fn(*const std::ffi::c_void) -> i32;
    windows_core::link!("kernel32.dll" "system" fn SetUnhandledExceptionFilter(filter: Option<Filter>) -> Option<Filter>);
    unsafe extern "system" fn failed(_: *const std::ffi::c_void) -> i32 {
        const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
        give_back();
        // Windows writes its report as it would have.
        EXCEPTION_CONTINUE_SEARCH
    }
    unsafe { SetUnhandledExceptionFilter(Some(failed)) };
}

impl App {
    /// Hide the Windows taskbar or bring it back, as Settings asks. Called
    /// at start, when the setting changes and when Explorer says it made
    /// its taskbar anew.
    pub fn sync_windows_taskbar(&mut self) {
        if !self.bar.writable || ENDING.get() {
            return;
        }
        if self.bar.prefs.hide_windows_taskbar {
            if self.bar.prefs.windows_taskbar_slid {
                SLID.store(true, Release);
            }
            if self.windows_taskbar.hide() && !self.bar.prefs.windows_taskbar_slid {
                self.bar.prefs.windows_taskbar_slid = true;
                self.bar.persist()
            }
            SLID.store(self.bar.prefs.windows_taskbar_slid, Release)
        } else {
            // Turned off. Windows stops sliding its taskbar away where it
            // was Sable that asked for that, also when this is a later
            // start and the taskbars are already back.
            let stay = self.bar.prefs.windows_taskbar_slid;
            let told = !bars().is_empty();
            if self.windows_taskbar.active() {
                self.windows_taskbar.show(stay);
            } else if stay && told {
                slide_away(false)
            }
            // The record goes once Windows has been told. With no Explorer
            // to tell, it waits for the one that starts next.
            if stay && told {
                self.bar.prefs.windows_taskbar_slid = false;
                SLID.store(false, Release);
                self.bar.persist()
            }
        }
    }
    /// The minute's check: a taskbar Explorer brought back unseen goes
    /// away again. It changes no Windows setting.
    pub fn keep_windows_taskbar(&mut self) {
        if self.bar.writable && self.bar.prefs.hide_windows_taskbar && !ENDING.get() {
            self.windows_taskbar.keep()
        }
    }
    /// Sable is closing: the Windows taskbar comes back as it was for as
    /// long as Sable is not running, standing still where Sable was what
    /// made it slide away. Where Explorer was told, clear the slid record
    /// so a user who turns Windows auto-hide on while Sable is closed keeps
    /// their choice on the next start.
    pub fn restore_windows_taskbar(&mut self) {
        let stay = self.bar.prefs.windows_taskbar_slid;
        let told = !bars().is_empty();
        if self.windows_taskbar.show(stay) && stay && told && self.bar.writable {
            self.bar.prefs.windows_taskbar_slid = false;
            SLID.store(false, Release);
            self.bar.persist()
        }
    }
}

/// Signing out gives the taskbar back for good. The pass after it finds
/// that it took long, looks at everything again, and leaves the taskbar be.
#[test]
fn nothing_hides_the_taskbar_again_at_sign_out() {
    let _com = events::Apartment::enter();
    let mut app = App::new(false).unwrap();
    app.bar.writable = true;
    app.bar.prefs.hide_windows_taskbar = true;
    app.sync_windows_taskbar();
    assert!(app.windows_taskbar.active());
    unsafe {
        SendMessageW(app.search.hwnd(), WM_ENDSESSION, Some(WPARAM(1)), None);
    }
    assert!(!app.windows_taskbar.active());
    app.sync_windows_taskbar();
    app.keep_windows_taskbar();
    assert!(!app.windows_taskbar.active());
}
