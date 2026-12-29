//! The window itself. It is an ordinary resizable window of Windows', so
//! snapping, the shadow, its layouts and the borders to size it by are
//! Windows' own. Only its title bar is ours: the tabs stand in it.
//!
//! Windows calls in here at any time, also in the middle of a call of ours.
//! So a message is written down and taken up when nothing else is going on,
//! and what Windows wants to know at once is answered from a few numbers that
//! are kept for it.
use super::ime::{self, Made};
use crate::{access, files::serve::unheard};
use std::{cell::RefCell, collections::VecDeque};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub const CLASS: PCWSTR = w!("Sable.Files");
/// Something a worker found lies in the inbox.
pub const NEWS: u32 = WM_APP + 1;
/// A type of file was given to another program.
pub const TYPES: u32 = WM_APP + 2;
/// A Shell change in the Recycle Bin, even on a drive without a bin yet.
pub const BIN: u32 = WM_APP + 3;
/// The least a window can be, in units.
const LEAST: (f32, f32) = (480., 320.);

/// A button Windows gives every window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caption {
    Least,
    Most,
    Close,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}
/// What Windows said, in pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Size,
    Paint,
    Scale(RECT),
    Active(bool),
    Move(i32, i32),
    Leave,
    Down(Button, i32, i32, u8),
    Up(Button, i32, i32),
    /// Across and down, in notches of a wheel. A touchpad sends parts of one.
    Wheel(f32, f32),
    Key(VIRTUAL_KEY, bool),
    Char(char),
    /// An input method has other letters that are not written yet. [`made`]
    /// has them.
    Made,
    /// The pointer is over one of the window's own buttons, or no longer.
    Over(Option<Caption>),
    Pressed(Caption),
    Released(Option<Caption>),
    /// The capture went to another window.
    Lost,
    /// Colours, contrast or motion changed in Windows.
    Look,
    /// A drive came or went.
    Drives,
    Types,
    Bin,
    /// Something was copied, in whatever program.
    Copied,
    /// Windows moves or sizes the window in a loop of its own, or no longer.
    Loop(bool),
    /// Windows has the thread for a drag, and this comes again and again.
    Tick,
    /// A screen reader asks what is in the window, or for something in it.
    Asked,
    News,
    /// Whoever it was opened for has never heard of it. With the end of the
    /// errand's number.
    Unheard(usize),
    Close,
}
/// The parts of the title bar, in pixels from the left of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zones {
    pub height: i32,
    /// Up to here the title bar is ours. The rest moves the window.
    pub tabs: i32,
    /// Where the window's own buttons begin, and how wide each is.
    pub buttons: i32,
    pub button: i32,
}
struct Frame {
    hwnd: isize,
    scale: f32,
    zones: Zones,
    tracked: bool,
    /// A button is down, and the pointer is ours until it is let go.
    held: bool,
    over: Option<Caption>,
    pressed: Option<Caption>,
    /// The first half of a letter Windows sends in two.
    half: Option<u16>,
    pointer: Pointer,
    /// Where text is written in one of our fields, for an input method, and
    /// what that is putting together there.
    caret: Option<(i32, i32)>,
    made: (String, usize),
    /// Where the window stood before it filled the display.
    before: Option<WINDOWPLACEMENT>,
}
/// What the pointer looks like over what we draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    #[default]
    Arrow,
    Text,
    Across,
}
thread_local! {
    static FRAMES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
    static TOLD: RefCell<VecDeque<(isize, Event)>> = const { RefCell::new(VecDeque::new()) };
    static KEPT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static TEXT: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) };
}
fn frame<T>(hwnd: HWND, f: impl FnOnce(&mut Frame) -> T) -> Option<T> {
    FRAMES.with_borrow_mut(|all| all.iter_mut().find(|w| w.hwnd == hwnd.0 as isize).map(f))
}
/// The oldest thing said that nobody has taken up.
pub fn next() -> Option<(HWND, Event)> {
    TOLD.with_borrow_mut(|t| t.pop_front())
        .map(|(h, e)| (HWND(h as _), e))
}
/// Have a window look active while its own menu has the keyboard.
pub fn keep_active(hwnd: Option<HWND>) {
    KEPT.set(hwnd.map_or(0, |h| h.0 as isize))
}
/// It is kept no longer, and another window is active: let it look so.
pub fn is_left(hwnd: HWND) {
    for msg in [WM_NCACTIVATE, WM_ACTIVATE] {
        unsafe {
            let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
        }
    }
}
fn is_kept(hwnd: HWND) -> bool {
    KEPT.get() == hwnd.0 as isize
}
pub fn tell(hwnd: HWND, event: Event) -> LRESULT {
    TOLD.with_borrow_mut(|t| t.push_back((hwnd.0 as isize, event)));
    super::events::take_up();
    LRESULT(0)
}
pub fn set_zones(hwnd: HWND, scale: f32, zones: Zones) {
    frame(hwnd, |f| {
        f.zones = zones;
        f.scale = scale
    });
}
/// How many pixels a unit has: by the display, and by how large somebody has
/// Windows make its text. Everything grows with that, so that the rows, the
/// buttons and what is written on them go on to fit together.
pub fn scale(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd) as f32 / 96. * TEXT.get() }
}
/// The size of text, as Windows has it: from 1 to 2.25.
pub fn set_text_size(k: f32) {
    TEXT.set(k)
}
pub fn maximized(hwnd: HWND) -> bool {
    unsafe { IsZoomed(hwnd).as_bool() }
}
pub fn minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}
/// How long the display a window is on shows one picture, in seconds.
pub fn period(hwnd: HWND) -> f64 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info.monitorInfo);
        let name = PCWSTR(info.szDevice.as_ptr());
        let _ = EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut mode);
    }
    // One or nought stands for whatever the display does by itself.
    match mode.dmDisplayFrequency {
        hz @ 2.. => 1. / hz as f64,
        _ => 1. / 60.,
    }
}
pub fn is_full(hwnd: HWND) -> bool {
    frame(hwnd, |f| f.before.is_some()) == Some(true)
}
fn show_pointer(p: Pointer) {
    let name = match p {
        Pointer::Arrow => IDC_ARROW,
        Pointer::Text => IDC_IBEAM,
        Pointer::Across => IDC_SIZEWE,
    };
    unsafe {
        if let Ok(c) = LoadCursorW(None, name) {
            SetCursor(Some(c));
        }
    }
}
pub fn set_pointer(hwnd: HWND, p: Pointer) {
    if frame(hwnd, |f| std::mem::replace(&mut f.pointer, p) != p) == Some(true) {
        show_pointer(p)
    }
}
/// The top of the caret in the field that is written in. None without one:
/// then an input method shows its letters by itself.
pub fn set_caret(hwnd: HWND, at: Option<(i32, i32)>) {
    frame(hwnd, |f| f.caret = at);
}
/// What an input method is putting together, and where in it it writes.
pub fn made(hwnd: HWND) -> (String, usize) {
    frame(hwnd, |f| f.made.clone()).unwrap_or_default()
}
/// Take up what an input method made. What it is done with comes as letters,
/// as if they had been typed.
pub fn put_together(hwnd: HWND, made: Made) {
    for c in made.done {
        tell(hwnd, Event::Char(c));
    }
    frame(hwnd, |f| f.made = (made.text, made.caret));
    tell(hwnd, Event::Made);
}
/// Have the list of an input method stand beside the caret. False where no
/// field of ours is written in.
fn place_method(hwnd: HWND) -> bool {
    let Some(at) = frame(hwnd, |f| f.caret).flatten() else {
        return false;
    };
    ime::place(hwnd, at, (16. * scale(hwnd)).round() as i32);
    true
}
/// Fill the display, over the taskbar too, or go back to where it was.
pub fn fill_display(hwnd: HWND) -> Result<()> {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let frame_bits = WS_OVERLAPPEDWINDOW.0 as isize;
        if let Some(before) = frame(hwnd, |f| f.before.take()).flatten() {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style | frame_bits);
            SetWindowPlacement(hwnd, &before)?;
            return SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        let mut before = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(hwnd, &mut before)?;
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
        frame(hwnd, |f| f.before = Some(before));
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !frame_bits);
        let r = info.rcMonitor;
        SetWindowPos(
            hwnd,
            None,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    }
}
/// The width of the border Windows sizes a window by.
fn border(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}
/// The size of what we draw, in pixels.
pub fn size(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    (r.right.max(1) as u32, r.bottom.max(1) as u32)
}
fn at(l: LPARAM) -> (i32, i32) {
    ((l.0 as i16) as i32, ((l.0 >> 16) as i16) as i32)
}
fn inside(hwnd: HWND, l: LPARAM) -> (i32, i32) {
    let (x, y) = at(l);
    let mut p = POINT { x, y };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    (p.x, p.y)
}
fn captions(code: usize) -> Option<Caption> {
    match code as u32 {
        HTMINBUTTON => Some(Caption::Least),
        HTMAXBUTTON => Some(Caption::Most),
        HTCLOSE => Some(Caption::Close),
        _ => None,
    }
}
/// Where a point is, as Windows names it. Its own answer goes first: it knows
/// the borders beside and below.
fn hit(hwnd: HWND, l: LPARAM) -> u32 {
    let own = unsafe { DefWindowProcW(hwnd, WM_NCHITTEST, WPARAM(0), l) }.0 as u32;
    if own != HTCLIENT {
        return own;
    }
    let (x, y) = inside(hwnd, l);
    let Some(z) = frame(hwnd, |f| f.zones) else {
        return own;
    };
    if y >= z.height {
        return HTCLIENT;
    }
    let button = (x >= z.buttons && z.button > 0).then(|| (x - z.buttons) / z.button);
    // The very corner closes a maximized window, and nothing sizes it.
    let sizes = !maximized(hwnd) && !is_full(hwnd);
    if y < border(hwnd) / 2 && sizes && button.is_none_or(|b| b < 2) {
        return HTTOP;
    }
    match button {
        Some(0) => HTMINBUTTON,
        Some(1) => HTMAXBUTTON,
        Some(_) => HTCLOSE,
        None if x < z.tabs => HTCLIENT,
        None => HTCAPTION,
    }
}
fn track(hwnd: HWND, flags: TRACKMOUSEEVENT_FLAGS) {
    let mut t = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: flags,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut t);
    }
}
fn over(hwnd: HWND, now: Option<Caption>) {
    if frame(hwnd, |f| std::mem::replace(&mut f.over, now) != now) == Some(true) {
        tell(hwnd, Event::Over(now));
    }
}
fn button(w: WPARAM, msg: u32) -> Button {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => Button::Left,
        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK => Button::Right,
        WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MBUTTONDBLCLK => Button::Middle,
        _ if (w.0 >> 16) as u16 == XBUTTON1 => Button::Back,
        _ => Button::Forward,
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // The window keeps Windows' borders beside and below, which cannot be
        // seen, and gives its title bar to us.
        WM_NCCALCSIZE if w.0 != 0 => {
            let rect = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
            let top = rect.top;
            let answer = DefWindowProcW(hwnd, msg, w, l);
            if answer.0 != 0 {
                return answer;
            }
            rect.top = top;
            if maximized(hwnd) {
                // A maximized window reaches past the display by its border.
                rect.top += border(hwnd);
                // A bar that hides at the foot comes back only over an edge
                // that no window covers.
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if GetMonitorInfoW(monitor, &mut info).as_bool()
                    && rect.bottom >= info.rcMonitor.bottom
                {
                    rect.bottom = info.rcMonitor.bottom - 1
                }
            }
            return LRESULT(0);
        }
        WM_NCHITTEST => return LRESULT(hit(hwnd, l) as isize),
        // Nothing of an old title bar is painted over ours.
        WM_NCACTIVATE => {
            let on = if is_kept(hwnd) { WPARAM(1) } else { w };
            return DefWindowProcW(hwnd, msg, on, LPARAM(-1));
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(l.0 as *mut MINMAXINFO);
            let k = scale(hwnd);
            // With the largest text on a small display it still has to fit.
            let work = work(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
            info.ptMinTrackSize = POINT {
                x: ((LEAST.0 * k) as i32).min(work.right - work.left),
                y: ((LEAST.1 * k) as i32).min(work.bottom - work.top),
            };
            return LRESULT(0);
        }
        WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => {
            if let Some(p) = frame(hwnd, |f| f.pointer) {
                show_pointer(p);
                return LRESULT(1);
            }
        }
        WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => return tell(hwnd, Event::Loop(true)),
        WM_EXITSIZEMOVE | WM_EXITMENULOOP => return tell(hwnd, Event::Loop(false)),
        WM_DEVICECHANGE
            if [DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE].contains(&(w.0 as u32)) =>
        {
            tell(hwnd, Event::Drives);
        }
        // In a field an input method writes at the caret. Were this handed on,
        // Windows would open a window of its own for it.
        WM_IME_STARTCOMPOSITION if place_method(hwnd) => return LRESULT(0),
        WM_IME_COMPOSITION if place_method(hwnd) => {
            put_together(hwnd, ime::made(hwnd, l.0 as u32));
            return LRESULT(0);
        }
        WM_IME_ENDCOMPOSITION => {
            if !made(hwnd).0.is_empty() {
                put_together(hwnd, Made::default())
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let _ = ValidateRect(Some(hwnd), None);
            return tell(hwnd, Event::Paint);
        }
        WM_SIZE => return tell(hwnd, Event::Size),
        WM_DPICHANGED => return tell(hwnd, Event::Scale(*(l.0 as *const RECT))),
        WM_ACTIVATE => {
            let on = w.0 & 0xffff != 0;
            if on || !is_kept(hwnd) {
                tell(hwnd, Event::Active(on));
            }
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            tell(hwnd, Event::Look);
        }
        WM_NCMOUSEMOVE => {
            if frame(hwnd, |f| std::mem::replace(&mut f.tracked, true)) == Some(false) {
                track(hwnd, TME_LEAVE | TME_NONCLIENT)
            }
            over(hwnd, captions(w.0));
        }
        WM_NCMOUSELEAVE => {
            frame(hwnd, |f| f.tracked = false);
            over(hwnd, None);
            return tell(hwnd, Event::Leave);
        }
        // The buttons are ours to draw and to press. Left to Windows they
        // would hold the loop, and draw those of an older Windows.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if captions(w.0).is_some() => {
            let what = captions(w.0);
            frame(hwnd, |f| f.pressed = what);
            if let Some(what) = what {
                tell(hwnd, Event::Pressed(what));
            }
            return LRESULT(0);
        }
        WM_NCLBUTTONUP => {
            let pressed = frame(hwnd, |f| f.pressed.take()).flatten();
            if pressed.is_some() {
                let done = pressed.filter(|p| captions(w.0) == Some(*p));
                return tell(hwnd, Event::Released(done));
            }
        }
        WM_MOUSEMOVE => {
            over(hwnd, None);
            if frame(hwnd, |f| std::mem::replace(&mut f.tracked, true)) == Some(false) {
                track(hwnd, TME_LEAVE)
            }
            let (x, y) = at(l);
            return tell(hwnd, Event::Move(x, y));
        }
        WM_MOUSELEAVE => {
            frame(hwnd, |f| f.tracked = false);
            return tell(hwnd, Event::Leave);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_LBUTTONDBLCLK
        | WM_RBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_XBUTTONDBLCLK => {
            let twice = matches!(
                msg,
                WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK | WM_MBUTTONDBLCLK | WM_XBUTTONDBLCLK
            );
            if !made(hwnd).0.is_empty() {
                // It belongs where the caret is now, not where it will be.
                ime::finish(hwnd)
            }
            SetCapture(hwnd);
            frame(hwnd, |f| f.held = true);
            let (x, y) = at(l);
            tell(hwnd, Event::Down(button(w, msg), x, y, 1 + u8::from(twice)));
            return LRESULT(isize::from(matches!(
                msg,
                WM_XBUTTONDOWN | WM_XBUTTONDBLCLK
            )));
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {
            if frame(hwnd, |f| f.pressed.take()).flatten().is_some() {
                // One of the window's own buttons was pressed, and left.
                return tell(hwnd, Event::Released(None));
            }
            // The first button let go ends it, so nothing stays held. Windows
            // says at once that the pointer is another's now, and that is not
            // the news it is when somebody takes it.
            frame(hwnd, |f| f.held = false);
            let _ = ReleaseCapture();
            let (x, y) = at(l);
            tell(hwnd, Event::Up(button(w, msg), x, y));
            return LRESULT(isize::from(msg == WM_XBUTTONUP));
        }
        WM_CAPTURECHANGED if l.0 != hwnd.0 as isize => {
            if frame(hwnd, |f| std::mem::take(&mut f.held)) == Some(true) {
                return tell(hwnd, Event::Lost);
            }
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let turn = (w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32;
            let event = if msg == WM_MOUSEWHEEL {
                Event::Wheel(0., -turn)
            } else {
                Event::Wheel(turn, 0.)
            };
            tell(hwnd, event);
            return LRESULT(isize::from(msg == WM_MOUSEHWHEEL));
        }
        WM_KEYDOWN => {
            return tell(
                hwnd,
                Event::Key(VIRTUAL_KEY(w.0 as u16), l.0 & 1 << 30 != 0),
            )
        }
        WM_SYSKEYDOWN => {
            let key = VIRTUAL_KEY(w.0 as u16);
            // Alt+F4, Alt+Space and the rest of the keyboard are Windows'.
            if ![VK_F4, VK_SPACE, VK_MENU].contains(&key) {
                return tell(hwnd, Event::Key(key, l.0 & 1 << 30 != 0));
            }
        }
        // Alt alone would wait for a menu that is not there.
        WM_SYSCOMMAND if w.0 & 0xfff0 == SC_KEYMENU as usize && l.0 == 0 => return LRESULT(0),
        WM_SYSCHAR if w.0 != 32 => return LRESULT(0),
        WM_CHAR => {
            let unit = w.0 as u16;
            let half = frame(hwnd, |f| f.half.take()).flatten();
            if (0xd800..0xdc00).contains(&unit) {
                frame(hwnd, |f| f.half = Some(unit));
                return LRESULT(0);
            }
            for c in char::decode_utf16(half.into_iter().chain([unit])).flatten() {
                tell(hwnd, Event::Char(c));
            }
            return LRESULT(0);
        }
        WM_CLOSE => return tell(hwnd, Event::Close),
        WM_ENDSESSION if w.0 != 0 => {
            super::manager(|m| m.end_session(hwnd));
            return LRESULT(0);
        }
        NEWS => return tell(hwnd, Event::News),
        TYPES => return tell(hwnd, Event::Types),
        BIN => {
            platform_win::recycle::Watch::take(w, l);
            return tell(hwnd, Event::Bin);
        }
        WM_CLIPBOARDUPDATE => return tell(hwnd, Event::Copied),
        WM_TIMER => return tell(hwnd, Event::Tick),
        access::ASK => return tell(hwnd, Event::Asked),
        WM_GETOBJECT => {
            if let Some(answer) = access::object(hwnd, w, l) {
                return answer;
            }
        }
        WM_DESTROY => {
            access::gone(hwnd);
            FRAMES.with_borrow_mut(|all| all.retain(|f| f.hwnd != hwnd.0 as isize))
        }
        _ if msg == unheard() => return tell(hwnd, Event::Unheard(w.0)),
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}
fn class() -> Result<HINSTANCE> {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    unsafe {
        let h = HINSTANCE(GetModuleHandleW(None)?.0);
        if !DONE.replace(true) {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(proc),
                hInstance: h,
                hIcon: LoadIconW(Some(h), PCWSTR(1 as _)).unwrap_or_default(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            });
        }
        Ok(h)
    }
}
/// A window that nobody sees, for what is said to the process.
pub fn hub() -> Result<HWND> {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Sable Files"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(class()?),
            None,
        )
    }
}
/// A point of the window on the displays.
pub fn on_screen(hwnd: HWND, (x, y): (i32, i32)) -> (i32, i32) {
    let mut p = POINT { x, y };
    unsafe {
        let _ = ClientToScreen(hwnd, &mut p);
    }
    (p.x, p.y)
}
/// The other way round.
pub fn in_window(hwnd: HWND, (x, y): (i32, i32)) -> (i32, i32) {
    let mut p = POINT { x, y };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    (p.x, p.y)
}
/// The button that is held in a window goes on elsewhere, and is let go there.
pub fn let_go(hwnd: HWND) {
    frame(hwnd, |f| f.held = false);
    unsafe {
        let _ = ReleaseCapture();
    }
}
/// The part of a display that windows may have.
fn work(monitor: HMONITOR) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    info.rcWork
}
/// A window for folders, not yet shown. `size` is in units. `beside` is the
/// window it was opened from: the new one stands a step down and to the
/// right, or at the place a tab was let go.
pub fn window(size: (f32, f32), beside: Option<HWND>, place: Option<(i32, i32)>) -> Result<HWND> {
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            w!("Files"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(class()?),
            None,
        )?;
        FRAMES.with_borrow_mut(|all| {
            all.push(Frame {
                hwnd: hwnd.0 as isize,
                scale: scale(hwnd),
                zones: Zones::default(),
                tracked: false,
                held: false,
                over: None,
                pressed: None,
                half: None,
                pointer: Pointer::Arrow,
                caret: None,
                made: Default::default(),
                before: None,
            })
        });
        let near = beside.unwrap_or(hwnd);
        let monitor = match place {
            Some((x, y)) => MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(near, MONITOR_DEFAULTTONEAREST),
        };
        let (work, k) = (work(monitor), scale(near));
        let (wide, high) = (work.right - work.left, work.bottom - work.top);
        let w = ((size.0 * k) as i32).min(wide * 9 / 10);
        let h = ((size.1 * k) as i32).min(high * 9 / 10);
        let (mut x, mut y) = (work.left + (wide - w) / 2, work.top + (high - h) / 2);
        if let Some(place) = place {
            // Its title bar stays in reach.
            x = place.0.clamp(work.left, (work.right - w).max(work.left));
            y = place.1.clamp(work.top, (work.bottom - h).max(work.top))
        } else if beside.is_some_and(|b| !maximized(b)) {
            let mut r = RECT::default();
            let _ = GetWindowRect(near, &mut r);
            let step = (32. * k) as i32;
            (x, y) = (r.left + step, r.top + step);
            if x + w > work.right || y + h > work.bottom {
                (x, y) = (work.left + step, work.top + step)
            }
        }
        // The size is that of what is seen. Windows' borders lie outside it.
        let edge = border(hwnd);
        SetWindowPos(
            hwnd,
            None,
            x - edge,
            y,
            w + 2 * edge,
            h + edge,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
        // One line of Windows' frame at the top keeps its shadow and border.
        let margins = MARGINS {
            cyTopHeight: 1,
            ..Default::default()
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        Ok(hwnd)
    }
}
/// Tell Windows whether the frame it draws is of a dark window.
pub fn dark(hwnd: HWND, on: bool) {
    let on = i32::from(on);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const on).cast(),
            4,
        );
    }
}
/// What the taskbar and the list of windows call it.
pub fn set_title(hwnd: HWND, title: &str) {
    unsafe {
        let _ = SetWindowTextW(hwnd, &HSTRING::from(title));
    }
}
/// Bring a window before all others, as whoever opens something expects it.
/// Windows allows that to a process whose asker was in front. To any other it
/// says no, and lets the button in the taskbar flash.
pub fn to_front(hwnd: HWND) {
    unsafe {
        if minimized(hwnd) {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}
/// It is on another of the desktops of Windows, so nobody sees it here.
pub fn is_elsewhere(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let read = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4) };
    read.is_ok() && cloaked != 0
}
/// The menu Windows gives every window, where its title bar was right-clicked.
pub fn command(hwnd: HWND, what: Caption) {
    let code = match what {
        Caption::Least => SC_MINIMIZE,
        Caption::Most if maximized(hwnd) => SC_RESTORE,
        Caption::Most => SC_MAXIMIZE,
        Caption::Close => SC_CLOSE,
    };
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(code as usize), LPARAM(0));
    }
}
