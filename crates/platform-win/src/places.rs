//! Where windows stand: moved, halved, sent to the other display and brought
//! forward, each read back, with the old place kept for the way back. And a
//! picture of one window, taken without touching it.
//!
//! Every window here belongs to somebody else. Nothing waits for its thread:
//! what is asked of it is left with it, and then its place is looked at.
use crate::{
    hands::{self, may, App, Terms, Why},
    screens, Bitmap, MemoryDc,
};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::*,
    },
    Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
    UI::WindowsAndMessaging::*,
};

/// The same as in the list of acts, which this crate cannot see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Minimized,
    Maximized,
    Restored,
    Left,
    Right,
    NextScreen,
    OnTop,
    NotOnTop,
}
/// How a window stood, for the way back.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    app: App,
    rect: RECT,
    placement: WINDOWPLACEMENT,
    on_top: bool,
}
#[derive(Clone, Copy, Debug)]
pub enum Placed {
    Done {
        back: Spot,
    },
    Already,
    /// Asked for once, and the window did not follow in time.
    Unseen {
        back: Spot,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forward {
    InFront,
    /// Windows kept it where it is. Its button on the taskbar asks for the
    /// person instead.
    Asking,
}

/// How long a window may take to follow.
const FOLLOWS: Duration = Duration::from_millis(600);
fn until(within: Duration, so: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if so() {
            return true;
        }
        if start.elapsed() >= within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn handle(app: App) -> HWND {
    HWND(app.window as _)
}
/// A window that may be moved. Its words are not read, so a window Sable
/// does not look into can still be put aside.
fn check(app: App) -> Result<HWND, Why> {
    if !may() {
        return Err(Why::Unarmed);
    }
    let h = handle(app);
    let mut pid = 0;
    unsafe {
        if !IsWindow(Some(h)).as_bool()
            || GetAncestor(h, GA_ROOT) != h
            || GetWindowThreadProcessId(h, Some(&mut pid)) == 0
            || pid != app.pid
        {
            return Err(Why::Gone);
        }
    }
    hands::image(pid)?;
    if !hands::answers(h) {
        return Err(Why::Hangs);
    }
    Ok(h)
}
fn style(h: HWND) -> WINDOW_STYLE {
    WINDOW_STYLE(unsafe { GetWindowLongW(h, GWL_STYLE) } as u32)
}
fn on_top(h: HWND) -> bool {
    let style = unsafe { GetWindowLongW(h, GWL_EXSTYLE) };
    style as u32 & WS_EX_TOPMOST.0 != 0
}
fn minimized(h: HWND) -> bool {
    unsafe { IsIconic(h) }.as_bool()
}
fn maximized(h: HWND) -> bool {
    unsafe { IsZoomed(h) }.as_bool()
}
fn outer(h: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h, &mut r) };
    r
}
/// What is seen of a window. Its frame reaches a few pixels further, and two
/// halves set by the frame leave a gap between them.
fn visible(h: HWND) -> RECT {
    let mut r = RECT::default();
    let read = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
    };
    if read.is_err() || r.right <= r.left {
        return outer(h);
    }
    r
}
fn near(a: RECT, b: RECT) -> bool {
    [
        a.left - b.left,
        a.top - b.top,
        a.right - b.right,
        a.bottom - b.bottom,
    ]
    .iter()
    .all(|d| d.abs() <= 1)
}
fn width(r: RECT) -> i32 {
    r.right - r.left
}
fn height(r: RECT) -> i32 {
    r.bottom - r.top
}

impl Spot {
    fn of(app: App, h: HWND) -> Result<Self, Why> {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        unsafe { GetWindowPlacement(h, &mut placement) }.map_err(|_| Why::Gone)?;
        Ok(Self {
            app,
            rect: outer(h),
            placement,
            on_top: on_top(h),
        })
    }
}

/// Puts a window where it is wanted, and looks whether it is there.
pub fn place(app: App, to: To) -> Result<Placed, Why> {
    let h = check(app)?;
    let back = Spot::of(app, h)?;
    let done = match to {
        To::Minimized => {
            if minimized(h) {
                return Ok(Placed::Already);
            }
            // The one in front hands on to the next. Any other goes without
            // a change of the focus.
            let front = unsafe { GetForegroundWindow() } == h;
            show(
                h,
                if front {
                    SW_MINIMIZE
                } else {
                    SW_SHOWMINNOACTIVE
                },
            );
            until(FOLLOWS, || minimized(h))
        }
        To::Maximized => {
            if maximized(h) {
                return Ok(Placed::Already);
            }
            if !style(h).contains(WS_MAXIMIZEBOX) {
                return Err(Why::Fixed);
            }
            show(h, SW_SHOWMAXIMIZED);
            until(FOLLOWS, || maximized(h))
        }
        To::Restored => {
            if minimized(h) {
                show(h, SW_RESTORE);
                until(FOLLOWS, || !minimized(h))
            } else if maximized(h) {
                show(h, SW_RESTORE);
                until(FOLLOWS, || !maximized(h))
            } else {
                return Ok(Placed::Already);
            }
        }
        To::Left | To::Right => {
            if !style(h).contains(WS_THICKFRAME) {
                return Err(Why::Fixed);
            }
            let work = display(h).ok_or(Why::Gone)?.rcWork;
            let want = half(work, to == To::Left);
            if !minimized(h) && !maximized(h) && near(visible(h), want) {
                return Ok(Placed::Already);
            }
            free(h, want) && settle(h, want, to == To::Right)
        }
        To::NextScreen => {
            let from = display(h).ok_or(Why::Gone)?;
            let (screen, next) = next_screen(h).ok_or(Why::OneScreen)?;
            let was_maximized = maximized(h);
            let seen = if minimized(h) || was_maximized {
                normal(&back.placement, &from)
            } else {
                visible(h)
            };
            let want = carried(seen, from.rcWork, next.rcWork);
            let there = || unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) } == screen;
            let moved = free(h, want) && {
                if style(h).contains(WS_THICKFRAME) {
                    settle(h, want, false);
                } else {
                    // It keeps its size.
                    shift(h, want.left - visible(h).left, want.top - visible(h).top);
                }
                until(FOLLOWS, there)
            };
            if moved && was_maximized {
                show(h, SW_SHOWMAXIMIZED);
                until(FOLLOWS, || maximized(h) && there())
            } else {
                moved
            }
        }
        To::OnTop | To::NotOnTop => {
            let on = to == To::OnTop;
            if on_top(h) == on {
                return Ok(Placed::Already);
            }
            float(h, on);
            until(FOLLOWS, || on_top(h) == on)
        }
    };
    Ok(if done {
        Placed::Done { back }
    } else {
        Placed::Unseen { back }
    })
}
/// Puts a window back to where it stood.
pub fn put_back(spot: &Spot) -> Result<Placed, Why> {
    let h = check(spot.app)?;
    let back = Spot::of(spot.app, h)?;
    let was = SHOW_WINDOW_CMD(spot.placement.showCmd as i32);
    // A minimized window has a place far outside, and returns to another.
    let place = match was {
        SW_SHOWMINIMIZED => spot.placement.rcNormalPosition,
        _ => spot.rect,
    };
    if !reachable(place) {
        return Err(Why::NoDisplay);
    }
    if on_top(h) != spot.on_top {
        float(h, spot.on_top);
    }
    let mut placement = spot.placement;
    placement.flags |= WPF_ASYNCWINDOWPLACEMENT;
    placement.showCmd = match was {
        SW_SHOWMINIMIZED => SW_SHOWMINNOACTIVE.0,
        SW_SHOWMAXIMIZED => SW_SHOWMAXIMIZED.0,
        _ => SW_SHOWNOACTIVATE.0,
    } as u32;
    let _ = unsafe { SetWindowPlacement(h, &placement) };
    let done = until(FOLLOWS, || match was {
        SW_SHOWMINIMIZED => minimized(h),
        SW_SHOWMAXIMIZED => maximized(h),
        _ => !minimized(h) && !maximized(h),
    }) && (matches!(was, SW_SHOWMINIMIZED | SW_SHOWMAXIMIZED) || {
        // A window Windows has snapped remembers another place than the one
        // it had.
        set(h, spot.rect);
        until(FOLLOWS, || near(outer(h), spot.rect))
    }) && until(FOLLOWS, || on_top(h) == spot.on_top);
    Ok(if done {
        Placed::Done { back }
    } else {
        Placed::Unseen { back }
    })
}

/// Whether enough of a window there would be on a display for the pointer to
/// take hold of it. The frame of one beside a display reaches a few pixels in.
fn reachable(r: RECT) -> bool {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let there = unsafe { GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONULL), &mut info) };
    let s = info.rcMonitor;
    let across = r.right.min(s.right) - r.left.max(s.left);
    let down = r.bottom.min(s.bottom) - r.top.max(s.top);
    there.as_bool() && across >= 40.min(width(r)) && down >= 24.min(height(r))
}
/// Left with the thread of the window. It does not hold up this one.
fn show(h: HWND, how: SHOW_WINDOW_CMD) {
    let _ = unsafe { ShowWindowAsync(h, how) };
}
fn float(h: HWND, on: bool) {
    let layer = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(h, Some(layer), 0, 0, 0, 0, flags) };
}
fn set(h: HWND, outer: RECT) {
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
    let _ = unsafe {
        SetWindowPos(
            h,
            None,
            outer.left,
            outer.top,
            width(outer),
            height(outer),
            flags,
        )
    };
}
fn shift(h: HWND, x: i32, y: i32) {
    let r = outer(h);
    set(
        h,
        RECT {
            left: r.left + x,
            top: r.top + y,
            right: r.right + x,
            bottom: r.bottom + y,
        },
    );
}
fn display(h: HWND) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) }
        .as_bool()
        .then_some(info)
}
fn half(work: RECT, left: bool) -> RECT {
    let middle = work.left + width(work) / 2;
    if left {
        RECT {
            right: middle,
            ..work
        }
    } else {
        RECT {
            left: middle,
            ..work
        }
    }
}
/// The display after this one, from left to right and round again.
fn next_screen(h: HWND) -> Option<(HMONITOR, MONITORINFO)> {
    let now = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
    let mut all: Vec<_> = screens::handles()
        .into_iter()
        .map(|(screen, info)| (screen, info.monitorInfo))
        .collect();
    all.sort_by_key(|(_, i)| (i.rcMonitor.left, i.rcMonitor.top));
    if all.len() < 2 {
        return None;
    }
    let at = all.iter().position(|(screen, _)| *screen == now)?;
    Some(all[(at + 1) % all.len()])
}
/// The same place in another work area, and never larger than it.
fn carried(r: RECT, from: RECT, to: RECT) -> RECT {
    let part = |v: i32, start: i32, size: i32, other: i32, others: i32| {
        other + ((v - start) as f64 / size.max(1) as f64 * others as f64).round() as i32
    };
    let (w, h) = (width(r).min(width(to)), height(r).min(height(to)));
    let left = part(r.left, from.left, width(from), to.left, width(to));
    let top = part(r.top, from.top, height(from), to.top, height(to));
    let left = left.min(to.right - w).max(to.left);
    let top = top.min(to.bottom - h).max(to.top);
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}
/// Windows counts the place a window returns to from the corner of the work
/// area, not of the display.
fn normal(placement: &WINDOWPLACEMENT, on: &MONITORINFO) -> RECT {
    let (x, y) = (
        on.rcWork.left - on.rcMonitor.left,
        on.rcWork.top - on.rcMonitor.top,
    );
    let r = placement.rcNormalPosition;
    RECT {
        left: r.left + x,
        top: r.top + y,
        right: r.right + x,
        bottom: r.bottom + y,
    }
}
/// Neither minimized nor maximized any more, and straight at the place it is
/// to have, without a stop at its old one.
fn free(h: HWND, want: RECT) -> bool {
    if !minimized(h) && !maximized(h) {
        return true;
    }
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetWindowPlacement(h, &mut placement).is_err() {
            return false;
        }
        placement.flags = WPF_ASYNCWINDOWPLACEMENT;
        placement.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        placement.rcNormalPosition = want;
        let _ = SetWindowPlacement(h, &placement);
    }
    until(FOLLOWS, || !minimized(h) && !maximized(h))
}
/// Gives a window this visible place. A display of another scale changes the
/// frame as the window arrives, so it is measured and set once more.
fn settle(h: HWND, want: RECT, right: bool) -> bool {
    for _ in 0..2 {
        let (o, v) = (outer(h), visible(h));
        set(
            h,
            RECT {
                left: want.left + o.left - v.left,
                top: want.top + o.top - v.top,
                right: want.right + o.right - v.right,
                bottom: want.bottom + o.bottom - v.bottom,
            },
        );
        if until(FOLLOWS / 2, || near(visible(h), want)) {
            return true;
        }
    }
    // An app that will not be so narrow keeps to its side of the screen.
    let v = visible(h);
    if right && v.right != want.right {
        shift(h, want.right - v.right, 0);
        return until(FOLLOWS / 2, || (visible(h).right - want.right).abs() <= 1);
    }
    (v.left - want.left).abs() <= 1 && (v.top - want.top).abs() <= 1
}

/// Whether this window has the keyboard now, after it was asked to. Windows
/// decides, and it is asked once.
pub(crate) fn front(window: isize) -> bool {
    if !may() {
        return false;
    }
    let h = HWND(window as _);
    let there = || unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) == h };
    if there() && !minimized(h) {
        return true;
    }
    if minimized(h) {
        show(h, SW_RESTORE);
        until(FOLLOWS, || !minimized(h));
    }
    unsafe {
        // Behind a question of its own the window itself takes no keys.
        let to = if windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h).as_bool() {
            h
        } else {
            GetLastActivePopup(h)
        };
        let _ = SetForegroundWindow(to);
    }
    until(FOLLOWS, there)
}
/// Brings a window forward, or lets its button ask.
pub fn forward(app: App) -> Result<Forward, Why> {
    let h = check(app)?;
    if front(app.window) {
        return Ok(Forward::InFront);
    }
    ask_for_the_person(h);
    Ok(Forward::Asking)
}
/// Opens a minimized window where it was, without giving it the keyboard.
/// One in the tray is opened by its app alone.
pub(crate) fn unfold(window: isize) -> Result<(), Why> {
    if !may() {
        return Err(Why::Unarmed);
    }
    let h = HWND(window as _);
    if minimized(h) {
        show(h, SW_SHOWNOACTIVATE);
        until(FOLLOWS, || !minimized(h));
    }
    if minimized(h) || !unsafe { IsWindowVisible(h) }.as_bool() {
        return Err(Why::Behind);
    }
    Ok(())
}
pub(crate) fn ask_for_the_person(h: HWND) {
    if may() {
        let flash = FLASHWINFO {
            cbSize: size_of::<FLASHWINFO>() as u32,
            hwnd: h,
            // Until it comes to the front.
            dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
            uCount: 3,
            dwTimeout: 0,
        };
        let _ = unsafe { FlashWindowEx(&flash) };
    }
}

/// What a window looks like now.
#[derive(Clone)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    /// Blue, green, red and a fourth byte that says nothing, line by line
    /// from the top.
    pub bgra: Vec<u8>,
    /// Pixels of the screen in one of the picture.
    pub scale: f32,
    /// Where its corner is on the screen.
    pub left: i32,
    pub top: i32,
}
impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture {}x{}", self.width, self.height)
    }
}
/// How long a window may take to draw itself.
const DRAWS: Duration = Duration::from_millis(1500);
/// A picture of one window as it is, behind others too. No window Sable does
/// not read, none that is minimized, and none that came out in one colour.
/// `edge` is the longest side the picture may have.
pub fn picture(app: App, edge: i32, terms: &Terms) -> Result<Picture, Why> {
    hands::may_see(app, terms)?;
    let h = handle(app);
    if minimized(h) || !unsafe { IsWindowVisible(h) }.as_bool() {
        return Err(Why::NoPicture);
    }
    // The window draws on its own thread, and this one would wait for it
    // without an end.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("sable-picture".into())
        .spawn(move || {
            let _ = tx.send(drawn(handle(app), edge));
        })
        .map_err(|_| Why::NoPicture)?;
    match rx.recv_timeout(DRAWS) {
        Ok(picture) => picture.ok_or(Why::NoPicture),
        Err(_) => Err(Why::Hangs),
    }
}
/// A bitmap whose pixels can be read, and the device it is chosen into.
struct Sheet {
    dc: MemoryDc,
    _bitmap: Bitmap,
    old: HGDIOBJ,
    bits: *const u8,
    width: i32,
    height: i32,
}
impl Sheet {
    fn new(width: i32, height: i32) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let dc = MemoryDc(CreateCompatibleDC(None));
            let bitmap =
                Bitmap(CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?);
            let old = SelectObject(dc.0, bitmap.0.into());
            (!old.is_invalid() && !bits.is_null()).then_some(Self {
                dc,
                _bitmap: bitmap,
                old,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }
    fn pixels(&self) -> &[u8] {
        // Four bytes a pixel, as the sheet was asked for, and alive as long
        // as the bitmap.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize)
        }
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe { SelectObject(self.dc.0, self.old) };
    }
}
fn drawn(h: HWND, edge: i32) -> Option<Picture> {
    /// Asks the compositor, which has what a GPU has drawn as well.
    const FULL: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
    const LARGEST: i32 = 16384;
    let (o, v) = (outer(h), visible(h));
    let (w, t) = (width(v), height(v));
    let whole = (width(o), height(o));
    if w < 16 || t < 16 || whole.0 > LARGEST || whole.1 > LARGEST {
        return None;
    }
    let scale = (w.max(t) as f32 / edge.max(64) as f32).max(1.);
    let small = (
        ((w as f32 / scale).round() as i32).max(1),
        ((t as f32 / scale).round() as i32).max(1),
    );
    let sheet = Sheet::new(whole.0, whole.1)?;
    let out = Sheet::new(small.0, small.1)?;
    unsafe {
        if !PrintWindow(h, sheet.dc.0, FULL).as_bool() {
            return None;
        }
        SetStretchBltMode(out.dc.0, HALFTONE);
        StretchBlt(
            out.dc.0,
            0,
            0,
            small.0,
            small.1,
            Some(sheet.dc.0),
            v.left - o.left,
            v.top - o.top,
            w,
            t,
            SRCCOPY,
        )
        .ok()
        .ok()?;
    }
    if plain(out.pixels(), small.0 as usize) {
        return None;
    }
    Some(Picture {
        width: small.0,
        height: small.1,
        bgra: out.pixels().to_vec(),
        scale,
        left: v.left,
        top: v.top,
    })
}
/// One colour below the title bar and inside the edges: the window did not
/// draw, or nothing is in it.
fn plain(bgra: &[u8], width: usize) -> bool {
    let lines: Vec<&[u8]> = bgra.chunks_exact(width * 4).collect();
    let top = lines.len() / 6;
    let bottom = lines.len().saturating_sub(4);
    let mut first = None;
    lines
        .get(top..bottom)
        .unwrap_or_default()
        .iter()
        .flat_map(|line| {
            let points = line.as_chunks::<4>().0.iter();
            points.skip(4).take(width.saturating_sub(8))
        })
        .all(|[b, g, r, _]| *first.get_or_insert([b, g, r]) == [b, g, r])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    fn app(kind: &str) -> (stage::App, App) {
        let a = stage::App::own(kind);
        let app = App {
            window: a.window,
            pid: a.pid,
        };
        (a, app)
    }
    fn free_terms() -> Terms {
        Terms::free()
    }

    #[test]
    fn halves_meet_and_fill_the_work_area() {
        for work in [rect(0, 0, 2560, 1392), rect(-1921, 40, 0, 1080)] {
            let (l, r) = (half(work, true), half(work, false));
            assert_eq!((l.left, r.right, l.right), (work.left, work.right, r.left));
            assert_eq!((l.top, l.bottom), (work.top, work.bottom));
        }
    }
    #[test]
    fn another_display_holds_the_whole_window() {
        let (from, to) = (rect(0, 0, 2560, 1400), rect(2560, 0, 3840, 700));
        for r in [
            rect(0, 0, 2560, 1400),
            rect(2000, 1200, 2700, 1600),
            rect(-300, -20, 400, 500),
            rect(100, 100, 700, 500),
        ] {
            let c = carried(r, from, to);
            assert!(c.left >= to.left && c.right <= to.right, "{c:?}");
            assert!(c.top >= to.top && c.bottom <= to.bottom, "{c:?}");
        }
    }
    #[test]
    fn a_picture_of_one_colour_is_none() {
        let mut flat = vec![7u8; 64 * 48 * 4];
        assert!(plain(&flat, 64));
        // A title bar alone is no picture either.
        flat[..64 * 4].fill(200);
        assert!(plain(&flat, 64));
        let middle = (24 * 64 + 32) * 4;
        flat[middle] = 9;
        assert!(!plain(&flat, 64));
        assert!(plain(&[], 1));
    }
    #[test]
    fn an_unarmed_program_moves_nothing() {
        let app = App { window: 1, pid: 1 };
        assert_eq!(place(app, To::Left).unwrap_err(), Why::Unarmed);
        assert_eq!(forward(app).unwrap_err(), Why::Unarmed);
        assert_eq!(picture(app, 800, &free_terms()).unwrap_err(), Why::Unarmed);
        assert!(!front(1));
    }
    #[test]
    fn a_window_goes_where_it_is_told_and_back() {
        stage::run(
            "places::tests::a_window_goes_where_it_is_told_and_back",
            || {
                let (_a, app) = app("plain");
                let h = handle(app);
                let work = display(h).unwrap().rcWork;
                let first = outer(h);
                for (to, want) in [(To::Left, half(work, true)), (To::Right, half(work, false))] {
                    let start = Instant::now();
                    let placed = place(app, to).unwrap();
                    println!("{to:?} {} ms", start.elapsed().as_millis());
                    let Placed::Done { back } = placed else {
                        panic!("{placed:?}")
                    };
                    // To the pixel, by what is seen.
                    assert!(near(visible(h), want), "{:?} {want:?}", visible(h));
                    assert!(matches!(place(app, to).unwrap(), Placed::Already));
                    assert!(matches!(put_back(&back).unwrap(), Placed::Done { .. }));
                    assert_eq!(outer(h), first);
                }
                for (to, is) in [
                    (To::Maximized, maximized as fn(HWND) -> bool),
                    (To::Minimized, minimized),
                    (To::OnTop, on_top),
                ] {
                    let start = Instant::now();
                    let Placed::Done { back } = place(app, to).unwrap() else {
                        panic!("{to:?}")
                    };
                    println!("{to:?} {} ms", start.elapsed().as_millis());
                    assert!(is(h));
                    assert!(matches!(place(app, to).unwrap(), Placed::Already));
                    // Straight from there into a half, without a gap.
                    if to != To::OnTop {
                        assert!(matches!(place(app, To::Left).unwrap(), Placed::Done { .. }));
                        assert!(near(visible(h), half(work, true)), "after {to:?}");
                    }
                    assert!(matches!(put_back(&back).unwrap(), Placed::Done { .. }));
                    assert!(!is(h));
                    assert_eq!(outer(h), first, "after {to:?}");
                }
                assert!(matches!(place(app, To::Restored).unwrap(), Placed::Already));
                assert!(matches!(place(app, To::NotOnTop).unwrap(), Placed::Already));
            },
        );
    }
    #[test]
    fn a_window_crosses_to_the_next_display() {
        stage::run(
            "places::tests::a_window_crosses_to_the_next_display",
            || {
                let (_a, app) = app("plain");
                let h = handle(app);
                if screens::handles().len() < 2 {
                    assert_eq!(place(app, To::NextScreen).unwrap_err(), Why::OneScreen);
                    return;
                }
                let on = || unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
                let (first, rect) = (on(), outer(h));
                let Placed::Done { back } = place(app, To::NextScreen).unwrap() else {
                    panic!()
                };
                assert_ne!(on(), first);
                assert!(matches!(put_back(&back).unwrap(), Placed::Done { .. }));
                assert_eq!((on(), outer(h)), (first, rect));
                // A maximized one is maximized over there as well.
                place(app, To::Maximized).unwrap();
                assert!(matches!(
                    place(app, To::NextScreen).unwrap(),
                    Placed::Done { .. }
                ));
                assert!(maximized(h) && on() != first);
            },
        );
    }
    /// Its display was unplugged, and Windows has brought it to another one.
    #[test]
    fn a_window_is_not_sent_back_to_where_nobody_can_see_it() {
        stage::run(
            "places::tests::a_window_is_not_sent_back_to_where_nobody_can_see_it",
            || {
                let (_a, app) = app("plain");
                let h = handle(app);
                let screen = display(h).unwrap().rcMonitor;
                let gone = Spot {
                    // The frame of a window at its left edge reaches a few
                    // pixels into this one.
                    rect: rect(screen.right - 7, 300, screen.right + 800, 900),
                    ..Spot::of(app, h).unwrap()
                };
                if screens::handles().len() == 1 {
                    let first = outer(h);
                    assert_eq!(put_back(&gone).unwrap_err(), Why::NoDisplay);
                    assert_eq!(outer(h), first, "it was moved all the same");
                }
                assert!(!reachable(rect(90_000, 0, 90_800, 600)));
                assert!(reachable(rect(
                    screen.left - 200,
                    screen.top,
                    screen.left + 400,
                    screen.top + 300
                )));
            },
        );
    }
    #[test]
    fn a_window_that_cannot_is_told_so() {
        stage::run("places::tests::a_window_that_cannot_is_told_so", || {
            let (_a, fixed) = app("fixed");
            assert_eq!(place(fixed, To::Left).unwrap_err(), Why::Fixed);
            assert_eq!(place(fixed, To::Maximized).unwrap_err(), Why::Fixed);
            let other = App {
                pid: fixed.pid + 4,
                ..fixed
            };
            assert_eq!(place(other, To::Minimized).unwrap_err(), Why::Gone);
            // Nobody gets the front on this desktop, and it is said.
            assert_eq!(forward(fixed).unwrap(), Forward::Asking);
        });
    }
    #[test]
    fn a_picture_is_taken_without_touching_the_window() {
        stage::run(
            "places::tests::a_picture_is_taken_without_touching_the_window",
            || {
                let (_a, app) = app("plain");
                // It is there before it has drawn itself, and is one colour
                // until then.
                let drawn = || picture(app, 300, &free_terms()).is_ok();
                assert!(until(Duration::from_secs(2), drawn));
                let start = Instant::now();
                let p = picture(app, 300, &free_terms()).unwrap();
                println!("{p:?} {} ms", start.elapsed().as_millis());
                assert_eq!(p.width.max(p.height), 300);
                assert_eq!(p.bgra.len(), (p.width * p.height * 4) as usize);
                assert!(p.scale > 1.);
                assert_eq!(p.left, visible(handle(app)).left);
                place(app, To::Minimized).unwrap();
                assert_eq!(
                    picture(app, 300, &free_terms()).unwrap_err(),
                    Why::NoPicture
                );
                let (_b, private) = self::app("private");
                assert_eq!(
                    picture(private, 300, &free_terms()).unwrap_err(),
                    Why::Sealed
                );
            },
        );
    }
}
