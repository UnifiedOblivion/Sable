//! Pinned captures: a picture that floats above every window, for reference
//! while you work. Pinned from the overlay it appears exactly where it was
//! taken, so the screen looks frozen in that spot.
//!
//! Drag it anywhere; the wheel resizes it about the pointer and a double
//! click returns it to its own size; Esc closes it and a right click asks
//! the shell for its menu. A pin keeps one thing: its pixels, as a
//! device-independent bitmap in memory (about 8 MiB for 1920 by 1080). It
//! owns no GDI object, and a timer only while it eases: lifting under the
//! pointer or following the wheel, given back the moment it rests. Each
//! redraw builds the frame in a bitmap of its own, hands it to the window
//! and frees it.

use super::frame::{monitor_at, monitors, Rect};
use super::gfx::worn;
use super::{emit, Event, Image};
use render::World;
use std::cell::RefCell;
use std::ffi::c_void;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: windows::core::PCWSTR = w!("Sable.Capture.Pin");
/// Room around the picture for its shadow at 100% scaling, and the limit of
/// the wheel.
const MARGIN: f32 = 18.0;
const MAX_ZOOM: f32 = 4.0;
/// The timer a pin borrows while it eases, and the message that says the
/// pointer has left it.
const EASE: usize = 1;
const POINTER_LEFT: u32 = 0x02A3;

struct Pin {
    hwnd: HWND,
    /// The artifact it shows, when it has one.
    source: Option<u64>,
    img: Image,
    /// Display size over picture size.
    k: f32,
    s: f32,
    /// Where the pointer took hold of it, while it is dragged.
    grip: Option<(i32, i32)>,
    size: (i32, i32),
    /// The pointer is over the picture, and Windows will say when it goes.
    hot: bool,
    watched: bool,
    /// How far it has risen to the pointer: 0 at rest, 1 held up.
    lift: f32,
    /// The size the wheel asked for and the screen point that stays put,
    /// while it is still on the way there.
    goal: Option<(f32, (i32, i32))>,
    /// When it last stepped. Set exactly while its timer runs.
    stepped: Option<Instant>,
}

thread_local! {
    static PINS: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) };
}

fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Pin) -> R) -> Option<R> {
    PINS.with(|p| {
        p.try_borrow_mut()
            .ok()?
            .iter_mut()
            .find(|p| p.hwnd == hwnd)
            .map(f)
    })
}
fn handle(pin: isize) -> HWND {
    HWND(pin as *mut c_void)
}

pub fn count() -> usize {
    PINS.with(|p| p.borrow().len())
}
/// Picture bytes every pin holds between them: all a pin keeps.
pub fn bytes() -> usize {
    PINS.with(|p| p.borrow().iter().map(|p| p.img.pixels.len()).sum())
}
pub fn image(pin: isize) -> Option<Image> {
    with(handle(pin), |p| Image {
        width: p.img.width,
        height: p.img.height,
        pixels: p.img.pixels.clone(),
    })
}
/// The artifact a pin shows, if it came from one or was saved as one.
pub fn source(pin: isize) -> Option<u64> {
    with(handle(pin), |p| p.source).flatten()
}
pub fn set_source(pin: isize, id: u64) {
    with(handle(pin), |p| p.source = Some(id));
}
/// Where a pin's picture is on screen.
pub fn rect(pin: isize) -> Option<Rect> {
    with(handle(pin), |p| {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(p.hwnd, &mut r);
        }
        let m = p.margin();
        Rect {
            l: r.left + m,
            t: r.top + m,
            r: r.right - m,
            b: r.bottom - m,
        }
    })
}

/// Pins `img`. `at` is where it was on screen; without it the pin is centred
/// on the monitor under the pointer and fitted to 60% of it. `visible` off
/// makes the window without showing it.
pub fn open(img: Image, at: Option<Rect>, source: Option<u64>, visible: bool) -> Option<isize> {
    if img.width == 0
        || img.height == 0
        || img.pixels.len() != img.width as usize * img.height as usize * 4
    {
        return None;
    }
    let mons = monitors();
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    let (cx, cy) = at.map(|r| r.center()).unwrap_or((p.x, p.y));
    let mon = monitor_at(&mons, cx, cy)?.clone();
    let s = mon.scale;
    // Captures are in physical pixels, so one to one on their own monitor.
    let k = match at {
        Some(_) => 1.0,
        None => (mon.work.w() as f32 * 0.6 / img.width as f32)
            .min(mon.work.h() as f32 * 0.6 / img.height as f32)
            .min(1.0),
    };
    let m = (MARGIN * s).round() as i32;
    let (w, h) = (img.width as f32 * k, img.height as f32 * k);
    let (x, y) = match at {
        Some(r) => (r.l - m, r.t - m),
        None => (
            mon.work.l + ((mon.work.w() as f32 - w) / 2.0) as i32 - m,
            mon.work.t + ((mon.work.h() as f32 - h) / 2.0) as i32 - m,
        ),
    };
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_SIZEALL).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // Registering twice fails harmlessly: the class is already there.
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Sable pinned capture"),
            WS_POPUP,
            x,
            y,
            1,
            1,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?;
        platform_win::frameless(hwnd);
        let mut pin = Pin {
            hwnd,
            source,
            img,
            k,
            s,
            grip: None,
            size: (0, 0),
            hot: false,
            watched: false,
            lift: 0.0,
            goal: None,
            stepped: None,
        };
        pin.render(None);
        PINS.with(|ps| ps.borrow_mut().push(pin));
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Some(hwnd.0 as isize)
    }
}

/// Draw every pin again, once, for a style that has changed.
pub fn restyle() {
    PINS.with(|p| {
        if let Ok(mut pins) = p.try_borrow_mut() {
            pins.iter_mut().for_each(|p| p.render(None))
        }
    })
}
/// Closes a pin: the window goes and its pixels are freed.
pub fn close(pin: isize) -> bool {
    let hwnd = handle(pin);
    let taken = PINS.with(|p| {
        let mut p = p.borrow_mut();
        let i = p.iter().position(|x| x.hwnd == hwnd)?;
        Some(p.swap_remove(i))
    });
    let closed = taken.is_some();
    // Dropped outside the list's borrow: destroying the window sends
    // messages back in.
    drop(taken);
    PINS.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_empty() {
            p.shrink_to_fit()
        }
    });
    closed
}
pub fn close_all() {
    let all = PINS.with(|p| std::mem::take(&mut *p.borrow_mut()));
    drop(all);
}

impl Drop for Pin {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl Pin {
    fn margin(&self) -> i32 {
        (MARGIN * self.s).round() as i32
    }
    fn shown(&self) -> (i32, i32) {
        (
            ((self.img.width as f32 * self.k).round() as i32).max(16),
            ((self.img.height as f32 * self.k).round() as i32).max(16),
        )
    }
    fn in_image(&self, x: i32, y: i32) -> bool {
        let (m, (w, h)) = (self.margin(), self.shown());
        x >= m && y >= m && x < m + w && y < m + h
    }
    /// Redraws; `anchor` is a screen point that stays where it is when the
    /// size changes.
    fn render(&mut self, anchor: Option<(i32, i32)>) {
        let (w, h) = self.shown();
        let m = self.margin();
        let (dw, dh) = (w + 2 * m, h + 2 * m);
        unsafe {
            let mut wr = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut wr);
            let (mut px, mut py) = (wr.left, wr.top);
            if let (Some((ax, ay)), true) = (anchor, self.size.0 > 0 && self.size != (dw, dh)) {
                let fx = (ax - px) as f32 / self.size.0 as f32;
                let fy = (ay - py) as f32 / self.size.1 as f32;
                px = ax - (fx * dw as f32).round() as i32;
                py = ay - (fy * dh as f32).round() as i32;
            }
            self.size = (dw, dh);
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(dib) = CreateDIBSection(
                Some(dc),
                &header(dw, dh),
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            ) else {
                let _ = DeleteDC(dc);
                return;
            };
            let old = SelectObject(dc, dib.into());
            // The picture goes in straight from memory, scaled by GDI: the
            // quick way while the wheel is still moving it, the fine way
            // once it is where it will stay.
            let exact = (w, h) == (self.img.width as i32, self.img.height as i32);
            let quick = exact || self.goal.is_some();
            SetStretchBltMode(dc, if quick { COLORONCOLOR } else { HALFTONE });
            let _ = SetBrushOrgEx(dc, 0, 0, None);
            StretchDIBits(
                dc,
                m,
                m,
                w,
                h,
                0,
                0,
                self.img.width as i32,
                self.img.height as i32,
                Some(self.img.pixels.as_ptr() as *const c_void),
                &header(self.img.width as i32, self.img.height as i32),
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            let _ = GdiFlush();
            if !bits.is_null() {
                let frame = std::slice::from_raw_parts_mut(bits as *mut u8, (dw * dh * 4) as usize);
                let lift = self.lift * self.lift * (3.0 - 2.0 * self.lift);
                decorate_lifted(frame, dw, dh, m, radius() * self.s, self.s, lift);
            }
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT { x: px, y: py }),
                Some(&SIZE { cx: dw, cy: dh }),
                Some(dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(dc, old);
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(dc);
        }
    }
    /// A size the pin may be: within the wheel's limits, and its own size
    /// when it passes close to it, so the original pixels are easy to get
    /// back to.
    fn bound(&self, k: f32) -> f32 {
        let min = (48.0 / self.img.width.min(self.img.height) as f32).min(1.0);
        let k = k.clamp(min, MAX_ZOOM);
        if (k - 1.0).abs() < 0.04 {
            1.0
        } else {
            k
        }
    }
    /// Resizes at once, dropping any size it was still easing to.
    fn zoom(&mut self, factor: f32, anchor: Option<(i32, i32)>) {
        let eased = self.goal.take().is_some();
        let k = self.bound(self.k * factor);
        if k != self.k || eased {
            self.k = k;
            self.render(anchor)
        }
    }
    /// The wheel: eases to the size asked for, about the pointer. Each
    /// notch moves the size it is heading for, so a spin adds up. With
    /// motion reduced the size changes at once.
    fn aim(&mut self, factor: f32, anchor: (i32, i32)) {
        if crate::reduced() {
            return self.zoom(factor, Some(anchor));
        }
        let to = self.bound(self.goal.map_or(self.k, |g| g.0) * factor);
        if to != self.k || self.goal.is_some() {
            self.goal = Some((to, anchor));
            self.wake()
        }
    }
    /// The pointer came over the picture or left it.
    fn hover(&mut self, over: bool) {
        if self.hot == over {
            return;
        }
        self.hot = over;
        if crate::reduced() {
            self.lift = if over { 1.0 } else { 0.0 };
            self.render(None)
        } else {
            self.wake()
        }
    }
    fn wake(&mut self) {
        if self.stepped.is_none() {
            self.stepped = Some(Instant::now());
            unsafe {
                SetTimer(Some(self.hwnd), EASE, 10, None);
            }
        }
    }
    /// One step of whatever is easing, drawn. False once it is all at rest
    /// and the timer can go.
    fn step(&mut self) -> bool {
        let now = Instant::now();
        let dt = self
            .stepped
            .map_or(0.016, |t| now.saturating_duration_since(t).as_secs_f32())
            .min(0.05);
        self.stepped = Some(now);
        let (mut anchor, mut moving, mut changed) = (None, false, false);
        if let Some((to, at)) = self.goal {
            let k = to + (self.k - to) * (-dt * 19.0).exp();
            // Within half a pixel of where it is going, it is there, and
            // that last frame is drawn the fine way.
            let near = (k - to).abs() * (self.img.width.max(self.img.height) as f32) < 0.5;
            self.k = if near { to } else { k };
            if near {
                self.goal = None
            }
            (anchor, moving, changed) = (Some(at), !near, true);
        }
        let end = if self.hot { 1.0 } else { 0.0 };
        if self.lift != end {
            let step = dt / if self.hot { 0.15 } else { 0.22 };
            self.lift = (self.lift + if self.hot { step } else { -step }).clamp(0.0, 1.0);
            moving |= self.lift != end;
            changed = true;
        }
        if changed {
            self.render(anchor)
        }
        moving
    }
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// The corners of a pin at 100% scaling: the user's own, on glass. A page
/// and a quiet sheet are squarer.
fn radius() -> f32 {
    let own = render::corners().radius(30.0);
    match worn().world() {
        World::Gel => own,
        World::Cells => own.min(3.0),
        World::Line => own.min(6.0),
    }
}
/// The order in which the cells of a printed shade light up.
const ORDER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Turns a frame that holds the picture at (`m`, `m`) into the pin's card:
/// its style's corners, a shade under it, a light hairline inside the edge
/// and a dark keyline outside, so the edge holds over a white page and a
/// black terminal alike. The shade is soft, or in Dither set in cells.
/// Premultiplied BGRA, top-down.
pub fn decorate(frame: &mut [u8], w: i32, h: i32, m: i32, radius: f32, s: f32) {
    decorate_lifted(frame, w, h, m, radius, s, 0.0)
}

/// The same with the pin risen to the pointer by `lift`, 0 to 1: the rim
/// catches more light, the shadow falls a little further, and a short
/// bracket shows inside the bottom-right corner, light over dark so it
/// reads on any picture.
pub fn decorate_lifted(frame: &mut [u8], w: i32, h: i32, m: i32, radius: f32, s: f32, lift: f32) {
    if w <= 2 * m || h <= 2 * m || frame.len() < (w * h * 4) as usize {
        return;
    }
    let lift = lift.clamp(0.0, 1.0);
    let (l, t, r, b) = (m as f32, m as f32, (w - m) as f32, (h - m) as f32);
    let radius = radius.min((r - l) / 2.0).min((b - t) / 2.0);
    // The bracket runs along the edge, this far inside it and this far
    // from the corner. A pin too small to hold it goes without.
    let (inset, reach) = (4.5 * s, 22.0 * s);
    let grip = lift > 0.0 && r - l >= 44.0 * s && b - t >= 44.0 * s;
    let corner = (reach + 2.0 * s).ceil() as i32;
    // Signed distance to the rounded rectangle, negative inside.
    let sd = |x: f32, y: f32, grow: f32, dy: f32| {
        let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0 + dy);
        let rad = radius + grow;
        let qx = (x - cx).abs() - ((r - l) / 2.0 + grow - rad);
        let qy = (y - cy).abs() - ((b - t) / 2.0 + grow - rad);
        qx.max(qy).min(0.0) + (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - rad
    };
    let look = worn();
    let (world, plain) = (look.world(), look.skin.contrast);
    let (spread, drop, band) = (
        m as f32 * if world == World::Line { 0.55 } else { 0.8 },
        (4.0 + 1.5 * lift) * s,
        radius.ceil() as i32 + 2,
    );
    let light = match world {
        _ if plain => 1.0,
        World::Gel => 0.20 + 0.34 * lift,
        World::Cells => 0.26 + 0.40 * lift,
        World::Line => 0.12 + 0.24 * lift,
    };
    let fall = |x: f32, y: f32| {
        let fall = (1.0 - sd(x, y, 0.0, drop).max(0.0) / spread).clamp(0.0, 1.0);
        fall * fall
    };
    let cell = (2.0 * s).round().max(1.0) as i32;
    let shade = |x: i32, y: i32| match world {
        _ if plain => 0.0,
        World::Gel => fall(x as f32 + 0.5, y as f32 + 0.5) * (0.42 + 0.14 * lift),
        World::Line => fall(x as f32 + 0.5, y as f32 + 0.5) * (0.30 + 0.10 * lift),
        World::Cells => {
            // The grid stands still. More of it lights as the pin rises.
            let (i, j) = (x / cell, y / cell);
            let mid = |v: i32| (v as f32 + 0.5) * cell as f32;
            let turn = (ORDER[j as usize % 4][i as usize % 4] as f32 + 0.5) / 16.0;
            if fall(mid(i), mid(j)) * (0.8 + 0.2 * lift) > turn {
                0.4
            } else {
                0.0
            }
        }
    };
    for y in 0..h {
        let row = &mut frame[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
        let deep_y = y >= m + band && y < h - m - band;
        for x in 0..w {
            let p = &mut row[(x * 4) as usize..(x * 4 + 4) as usize];
            // Well inside, the picture is untouched: only its alpha is set.
            let gripped = grip && x >= w - m - corner && y >= h - m - corner;
            if !gripped
                && ((deep_y && x >= m + 2 && x < w - m - 2)
                    || (y >= m + 2 && y < h - m - 2 && x >= m + band && x < w - m - band))
            {
                p[3] = 255;
                continue;
            }
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = sd(fx, fy, 0.0, 0.0);
            let cover = (0.5 - d).clamp(0.0, 1.0);
            // A light rim just inside the edge, over the picture.
            // On glass it comes from above.
            let above = match world {
                World::Gel if !plain => 1.3 - 0.6 * (fy - t) / (b - t),
                _ => 1.0,
            };
            let rim = (1.0 - (d + 1.0).abs()).clamp(0.0, 1.0) * (light * above).min(1.0);
            let mut c = [p[0] as f32, p[1] as f32, p[2] as f32].map(|v| v + (255.0 - v) * rim);
            if gripped && world == World::Cells {
                // Five cells of the grid stand for the bracket.
                let step = |far: f32| (far / (5.0 * s) - 1.0, (far / (5.0 * s)).fract());
                let ((i, u), (j, v)) = (step(r - fx), step(b - fy));
                let (i, j) = (i.floor(), j.floor());
                let own = i >= 0.0 && j >= 0.0 && i.min(j) == 0.0 && i.max(j) < 3.0;
                if own && fx > r - reach && fy > b - reach {
                    let lit = u.max(v) < 0.6;
                    let (to, a) = if lit { (255.0, 0.95) } else { (0.0, 0.45) };
                    c = c.map(|v| v + (to - v) * a * lift)
                }
            } else if gripped {
                // The bracket follows the edge round the corner and fades
                // out along each arm.
                let off = (d + inset).abs();
                let far = (r - fx).max(b - fy);
                let fade = ((reach - far) / (7.0 * s)).clamp(0.0, 1.0) * lift;
                let dark = (1.0 - (off - 0.8 * s).max(0.0) / (1.6 * s)).clamp(0.0, 1.0) * 0.36;
                let line = (0.5 + 0.8 * s - off).clamp(0.0, 1.0) * 0.92;
                c = c.map(|v| v * (1.0 - dark * fade));
                c = c.map(|v| v + (255.0 - v) * line * fade);
            }
            // Outside: a dark keyline hugging the edge, then the shadow.
            let key = (1.0 - (d - 0.5).abs()).clamp(0.0, 1.0) * if plain { 1.0 } else { 0.55 };
            let under = key.max(shade(x, y));
            c = c.map(|v| v * cover);
            let a = cover + under * (1.0 - cover);
            p[0] = c[0].round() as u8;
            p[1] = c[1].round() as u8;
            p[2] = c[2].round() as u8;
            p[3] = (a * 255.0).round() as u8;
        }
    }
}

/// A pin's card as a picture, with no window: what a pinned `img` looks
/// like at its own size on a display scaled by `s`.
pub fn card(img: &Image, s: f32) -> Option<Image> {
    card_lifted(img, s, 0.0)
}

/// The same card risen to the pointer by `lift`, 0 to 1.
pub fn card_lifted(img: &Image, s: f32, lift: f32) -> Option<Image> {
    let (iw, ih) = (img.width as usize, img.height as usize);
    if iw == 0 || ih == 0 || img.pixels.len() != iw * ih * 4 {
        return None;
    }
    let m = (MARGIN * s).round() as usize;
    let (w, h) = (iw + 2 * m, ih + 2 * m);
    let mut pixels = vec![0u8; w * h * 4];
    for y in 0..ih {
        let at = ((y + m) * w + m) * 4;
        pixels[at..at + iw * 4].copy_from_slice(&img.pixels[y * iw * 4..(y + 1) * iw * 4]);
    }
    decorate_lifted(
        &mut pixels,
        w as i32,
        h as i32,
        m as i32,
        radius() * s,
        s,
        lift,
    );
    Some(Image {
        width: w as u32,
        height: h as u32,
        pixels,
    })
}

fn point(lp: LPARAM) -> (i32, i32) {
    (
        (lp.0 & 0xffff) as i16 as i32,
        ((lp.0 >> 16) & 0xffff) as i16 as i32,
    )
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            // The shadow around the card lets clicks through to what is
            // under it.
            let mut p = POINT {
                x: point(lp).0,
                y: point(lp).1,
            };
            let _ = ScreenToClient(hwnd, &mut p);
            let inside = with(hwnd, |k| k.in_image(p.x, p.y)).unwrap_or(false);
            LRESULT(if inside {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            })
        }
        WM_LBUTTONDOWN => {
            // Dragged by hand instead of as a caption: a caption drag is a
            // loop of its own that would hold the shell's until it ended.
            SetCapture(hwnd);
            with(hwnd, |k| k.grip = Some(point(lp)));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            // The first move over the picture lifts it, and asks to be told
            // when the pointer goes.
            let fresh = with(hwnd, |k| {
                k.hover(true);
                !std::mem::replace(&mut k.watched, true)
            });
            if fresh == Some(true) {
                let mut watch = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut watch);
            }
            if let Some(Some((gx, gy))) = with(hwnd, |k| k.grip) {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    p.x - gx,
                    p.y - gy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let held = with(hwnd, |k| k.grip.take()).flatten().is_some();
            if held && msg == WM_LBUTTONUP {
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            with(hwnd, |k| {
                let back = 1.0 / k.k;
                k.zoom(back, None)
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            emit(Event::PinMenu {
                pin: hwnd.0 as isize,
                x: p.x,
                y: p.y,
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let notches = ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0;
            with(hwnd, |k| k.aim(1.1f32.powf(notches), point(lp)));
            LRESULT(0)
        }
        POINTER_LEFT => {
            with(hwnd, |k| {
                k.watched = false;
                k.hover(false)
            });
            LRESULT(0)
        }
        WM_TIMER if wp.0 == EASE => {
            // At rest the timer goes: a still pin asks for nothing.
            let rested = with(hwnd, |k| {
                let moving = k.step();
                if !moving {
                    k.stepped = None
                }
                !moving
            });
            if rested == Some(true) {
                let _ = KillTimer(Some(hwnd), EASE);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => {
            if close(hwnd.0 as isize) {
                emit(Event::PinClosed {
                    pin: hwnd.0 as isize,
                })
            }
            LRESULT(0)
        }
        WM_SYSCOMMAND if (wp.0 & 0xfff0) as u32 == SC_KEYMENU => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> Image {
        Image {
            width: w,
            height: h,
            pixels: (0..w * h).flat_map(|_| [40, 120, 200, 255]).collect(),
        }
    }
    fn objects() -> (u32, u32) {
        let s = platform_win::Stats::read().unwrap();
        (s.gdi, s.user)
    }

    /// The card keeps the picture, cuts the corners, and puts a keyline and
    /// a shadow around it.
    #[test]
    fn card_has_corners_keyline_and_shadow() {
        let c = card(&picture(200, 120), 1.0).unwrap();
        let m = MARGIN as u32;
        assert_eq!((c.width, c.height), (200 + 2 * m, 120 + 2 * m));
        let at = |x: u32, y: u32| {
            let i = ((y * c.width + x) * 4) as usize;
            [
                c.pixels[i],
                c.pixels[i + 1],
                c.pixels[i + 2],
                c.pixels[i + 3],
            ]
        };
        // The middle is the picture, untouched and opaque.
        assert_eq!(at(m + 100, m + 60), [40, 120, 200, 255]);
        // The very corner of the picture is cut away to shadow.
        let corner = at(m, m);
        assert!(corner[3] < 200 && corner[0] < 40, "{corner:?}");
        // Just outside the edge: the dark keyline, black and mostly solid.
        let key = at(m + 100, m - 1);
        assert!(key[3] > 100 && key[..3] == [0, 0, 0], "{key:?}");
        // Under the card the shadow is heavier than above it, and the far
        // corner of the frame is clear.
        let (above, below) = (at(m + 100, m - 8)[3], at(m + 100, m + 120 + 7)[3]);
        assert!(below > above, "{above} {below}");
        assert_eq!(at(0, 0)[3], 0);
        // Every pixel is premultiplied.
        assert!(c
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
        assert!(card(
            &Image {
                width: 2,
                height: 2,
                pixels: vec![0; 3]
            },
            1.0
        )
        .is_none());
    }

    /// Under the pointer the card keeps its picture and its size, catches
    /// more light on the rim, and shows a bracket inside the bottom-right
    /// corner.
    #[test]
    fn a_lifted_card_gains_a_rim_and_a_bracket() {
        let rest = card(&picture(200, 120), 1.0).unwrap();
        let up = card_lifted(&picture(200, 120), 1.0, 1.0).unwrap();
        assert_eq!((up.width, up.height), (rest.width, rest.height));
        let m = MARGIN as u32;
        let at = |c: &Image, x: u32, y: u32| {
            let i = ((y * c.width + x) * 4) as usize;
            [
                c.pixels[i],
                c.pixels[i + 1],
                c.pixels[i + 2],
                c.pixels[i + 3],
            ]
        };
        assert_eq!(at(&up, m + 100, m + 60), [40, 120, 200, 255]);
        // The rim, one pixel inside the top edge.
        assert!(at(&up, m + 100, m + 1)[0] > at(&rest, m + 100, m + 1)[0] + 20);
        // The bracket runs along the bottom edge near the right corner, and
        // is not there at rest or further along.
        let (x, y) = (m + 200 - 10, m + 120 - 5);
        assert_eq!(at(&rest, x, y), [40, 120, 200, 255]);
        assert!(at(&up, x, y)[0] > 180, "{:?}", at(&up, x, y));
        assert_eq!(at(&up, m + 200 - 40, y), [40, 120, 200, 255]);
        assert!(up
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
        // A pin too small to hold a bracket goes without.
        let small = card_lifted(&picture(40, 30), 1.0, 1.0).unwrap();
        assert_eq!(at(&small, m + 40 - 10, m + 30 - 5), [40, 120, 200, 255]);
    }

    /// The wheel eases a pin to the size its notches add up to and the
    /// pointer lifts it; both come to rest, and a resize made at once drops
    /// an ease in flight.
    #[test]
    fn a_pin_eases_then_rests() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let at = Rect {
            l: 40,
            t: 40,
            r: 360,
            b: 240,
        };
        let pin = open(picture(320, 200), Some(at), None, false).unwrap();
        // The timer's part, by hand: step until nothing moves.
        let settle = || {
            (0..600).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(4));
                with(handle(pin), |p| {
                    let rested = !p.step();
                    if rested {
                        p.stepped = None
                    }
                    rested
                }) == Some(true)
            })
        };
        with(handle(pin), |p| {
            p.aim(1.1f32.powi(3), (200, 140));
            p.aim(1.1, (200, 140))
        });
        let goal = with(handle(pin), |p| p.goal.map(|g| g.0))
            .flatten()
            .expect("the wheel sets a size to ease to");
        assert!((goal - 1.1f32.powi(4)).abs() < 1e-4, "{goal}");
        assert_eq!(rect(pin).map(|r| r.w()), Some(320));
        assert!(settle(), "the zoom never came to rest");
        assert_eq!(
            rect(pin).map(|r| r.w()),
            Some((320.0 * goal).round() as i32)
        );
        assert_eq!(
            with(handle(pin), |p| (p.goal.is_none(), p.stepped.is_none())),
            Some((true, true))
        );
        for (over, end) in [(true, 1.0), (false, 0.0)] {
            with(handle(pin), |p| p.hover(over));
            assert!(settle(), "the lift never came to rest");
            assert_eq!(with(handle(pin), |p| p.lift), Some(end));
        }
        with(handle(pin), |p| {
            p.aim(0.5, (200, 140));
            p.zoom(1.0 / p.k, None)
        });
        assert_eq!(with(handle(pin), |p| p.goal.is_none()), Some(true));
        assert_eq!(rect(pin).map(|r| (r.w(), r.h())), Some((320, 200)));
        assert!(close(pin));
    }

    /// A pin holds its pixels and nothing else, and closing it gives back
    /// every GDI and USER object and every byte.
    #[test]
    fn closing_a_pin_frees_everything() {
        let at = Rect {
            l: 40,
            t: 40,
            r: 360,
            b: 240,
        };
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        // One pin stays up throughout, as the shell's own windows do: the
        // class is registered, and the thread keeps the hidden input window
        // Windows gives every thread that has a window.
        let keeper = open(picture(8, 8), Some(at), None, false).unwrap();
        let first = open(picture(320, 200), Some(at), Some(7), false).unwrap();
        assert!(close(first));
        let before = objects();
        let mut pins = vec![];
        for i in 0..4 {
            pins.push(open(picture(320, 200), Some(at), Some(i), false).unwrap());
        }
        assert_eq!(count(), 5);
        assert_eq!(bytes(), 4 * 320 * 200 * 4 + 8 * 8 * 4);
        // A pin costs one window and no GDI object.
        let held = objects();
        assert_eq!(held.0, before.0, "a pin keeps a GDI object");
        assert_eq!(held.1, before.1 + 4);
        let pin = pins[2];
        assert_eq!(source(pin), Some(2));
        set_source(pin, 99);
        assert_eq!(source(pin), Some(99));
        assert_eq!(rect(pin), Some(at));
        let img = image(pin).unwrap();
        assert_eq!(
            (img.width, img.height, img.pixels.len()),
            (320, 200, 256000)
        );
        // The wheel resizes about the pointer, and a double click returns.
        with(handle(pin), |p| p.zoom(2.0, Some((200, 140))));
        let big = rect(pin).unwrap();
        assert_eq!((big.w(), big.h()), (640, 400));
        with(handle(pin), |p| p.zoom(100.0, None));
        assert_eq!(rect(pin).unwrap().w(), 1280);
        with(handle(pin), |p| p.zoom(0.0001, None));
        assert_eq!(rect(pin).unwrap().h(), 48);
        with(handle(pin), |p| p.zoom(1.0 / p.k, None));
        assert_eq!(rect(pin).map(|r| (r.w(), r.h())), Some((320, 200)));
        assert_eq!(objects().0, before.0, "a redraw left a GDI object behind");
        for p in &pins[..2] {
            assert!(close(*p))
        }
        assert!(!close(pins[0]));
        assert_eq!(count(), 3);
        for p in &pins[2..] {
            assert!(close(*p))
        }
        assert_eq!((count(), bytes()), (1, 8 * 8 * 4));
        assert_eq!(objects(), before, "closing a pin left an object behind");
        assert_eq!(source(keeper), None);
        close_all();
        assert_eq!((count(), bytes()), (0, 0));
        assert!(image(pin).is_none() && rect(pin).is_none());
        // A picture whose size and pixels disagree is not pinned.
        let bad = Image {
            width: 4,
            height: 4,
            pixels: vec![0; 8],
        };
        assert!(open(bad, None, None, false).is_none());
    }
}
