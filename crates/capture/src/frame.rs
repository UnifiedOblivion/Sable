//! Screen geometry and CPU pixels: the monitors, the windows a selection can
//! snap to, and the one-BitBlt fallback grab. Everything is in physical
//! pixels of the virtual desktop, so a 150% display is taken at its real
//! resolution and lines up with window rectangles without scaling.

use super::Image;
use std::ffi::c_void;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}
impl Rect {
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let r = Rect {
            l: self.l.max(o.l),
            t: self.t.max(o.t),
            r: self.r.min(o.r),
            b: self.b.min(o.b),
        };
        (r.w() > 0 && r.h() > 0).then_some(r)
    }
    pub fn union(&self, o: &Rect) -> Rect {
        Rect {
            l: self.l.min(o.l),
            t: self.t.min(o.t),
            r: self.r.max(o.r),
            b: self.b.max(o.b),
        }
    }
    pub fn from_points(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
        Rect {
            l: x0.min(x1),
            t: y0.min(y1),
            r: x0.max(x1),
            b: y0.max(y1),
        }
    }
    pub fn center(&self) -> (i32, i32) {
        ((self.l + self.r) / 2, (self.t + self.b) / 2)
    }
    /// The same size a little way off, but never past the edge of `area`.
    pub fn shifted(&self, dx: i32, dy: i32, area: &Rect) -> Rect {
        let dx = dx.min(area.r - self.r).max(area.l - self.l);
        let dy = dy.min(area.b - self.b).max(area.t - self.t);
        Rect {
            l: self.l + dx,
            t: self.t + dy,
            r: self.r + dx,
            b: self.b + dy,
        }
    }
    fn from_win(r: RECT) -> Rect {
        Rect {
            l: r.left,
            t: r.top,
            r: r.right,
            b: r.bottom,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Monitor {
    pub rect: Rect,
    pub work: Rect,
    /// 1.0 at 100% scaling, 1.5 at 150%.
    pub scale: f32,
    /// The HMONITOR as an integer.
    pub hmon: isize,
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let out = &mut *(data.0 as *mut Vec<Monitor>);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(m, &mut mi).as_bool() {
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            out.push(Monitor {
                rect: Rect::from_win(mi.rcMonitor),
                work: Rect::from_win(mi.rcWork),
                scale: dx as f32 / 96.0,
                hmon: m.0 as isize,
            });
        }
        true.into()
    }
    let mut v: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// The rectangle that holds every monitor in the list.
pub fn bounds(mons: &[Monitor]) -> Rect {
    mons.iter()
        .map(|m| m.rect)
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default()
}

pub fn monitor_at(mons: &[Monitor], x: i32, y: i32) -> Option<&Monitor> {
    mons.iter().find(|m| m.rect.contains(x, y)).or_else(|| {
        // Off every monitor (a gap in an L-shaped layout): the nearest one.
        mons.iter().min_by_key(|m| {
            let (cx, cy) = m.rect.center();
            ((cx - x) as i64).pow(2) + ((cy - y) as i64).pow(2)
        })
    })
}

#[derive(Clone, Debug)]
pub struct Win {
    pub rect: Rect,
    pub title: String,
}

/// Visible top-level windows front to back, with their visible bounds (DWM's
/// extended frame bounds, without the unseen resize border). The shell's own
/// surfaces, the desktop and click-through overlays are left out.
pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        let out = &mut *(data.0 as *mut Vec<Win>);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return true.into();
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if ex.contains(WS_EX_TRANSPARENT) && ex.contains(WS_EX_LAYERED) {
            return true.into();
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        let class = &class[..n];
        const PROGMAN: [u16; 7] = [
            b'P' as u16,
            b'r' as u16,
            b'o' as u16,
            b'g' as u16,
            b'm' as u16,
            b'a' as u16,
            b'n' as u16,
        ];
        const WORKERW: [u16; 7] = [
            b'W' as u16,
            b'o' as u16,
            b'r' as u16,
            b'k' as u16,
            b'e' as u16,
            b'r' as u16,
            b'W' as u16,
        ];
        const SABLE: [u16; 6] = [
            b'S' as u16,
            b'a' as u16,
            b'b' as u16,
            b'l' as u16,
            b'e' as u16,
            b'.' as u16,
        ];
        if class == PROGMAN || class == WORKERW || class.starts_with(&SABLE) {
            return true.into();
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
        if cloaked != 0 {
            return true.into();
        }
        let mut r = RECT::default();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut _ as *mut c_void,
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            let _ = GetWindowRect(h, &mut r);
        }
        let rect = Rect::from_win(r);
        if rect.w() < 8 || rect.h() < 8 {
            return true.into();
        }
        let mut t = [0u16; 256];
        let n = GetWindowTextW(h, &mut t);
        out.push(Win {
            rect,
            title: String::from_utf16_lossy(&t[..n.max(0) as usize]),
        });
        true.into()
    }
    let mut out: Vec<Win> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

/// A window title short enough for a badge.
pub fn short_title(t: &str) -> String {
    let t = t.trim();
    if t.is_empty() {
        return "Window".into();
    }
    let mut s: String = t.chars().take(40).collect();
    if t.chars().count() > 40 {
        s.push('…');
    }
    s
}

/// Pixels of a part of the virtual desktop, top-down BGRA, held on the CPU.
pub struct Frame {
    pub rect: Rect,
    pub pixels: Vec<u8>,
}
impl Frame {
    pub fn new(rect: Rect, pixels: Vec<u8>) -> Option<Frame> {
        (rect.w() > 0 && rect.h() > 0 && pixels.len() == rect.w() as usize * rect.h() as usize * 4)
            .then_some(Frame { rect, pixels })
    }
    pub fn pixel(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        if !self.rect.contains(x, y) {
            return None;
        }
        let i =
            ((y - self.rect.t) as usize * self.rect.w() as usize + (x - self.rect.l) as usize) * 4;
        Some([self.pixels[i + 2], self.pixels[i + 1], self.pixels[i]])
    }
    /// Copies a screen-space rectangle out, opaque.
    pub fn crop(&self, r: Rect) -> Option<Image> {
        let r = r.intersect(&self.rect)?;
        let (w, h) = (r.w() as usize, r.h() as usize);
        let stride = self.rect.w() as usize * 4;
        let x0 = (r.l - self.rect.l) as usize * 4;
        let mut pixels = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            let s = ((r.t - self.rect.t) as usize + row) * stride + x0;
            pixels.extend_from_slice(&self.pixels[s..s + w * 4]);
        }
        opaque(&mut pixels);
        Some(Image {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }
}

/// BitBlt and the capture API leave alpha undefined or zero.
pub fn opaque(pixels: &mut [u8]) {
    for p in pixels.as_chunks_mut::<4>().0 {
        p[3] = 255
    }
}

/// Grabs a rectangle of the virtual desktop with one BitBlt from the screen:
/// the fallback when the capture API is not there. The colours are what the
/// display shows, after Night light and colour profiles.
pub fn bitblt(r: Rect) -> Option<Frame> {
    if r.w() <= 0 || r.h() <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: r.w(),
                biHeight: -r.h(),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let mut out = None;
        if let Ok(bmp) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bmp.into());
            if BitBlt(
                dc,
                0,
                0,
                r.w(),
                r.h(),
                Some(screen),
                r.l,
                r.t,
                SRCCOPY | CAPTUREBLT,
            )
            .is_ok()
                && !bits.is_null()
            {
                let n = r.w() as usize * r.h() as usize * 4;
                let mut pixels = std::slice::from_raw_parts(bits as *const u8, n).to_vec();
                opaque(&mut pixels);
                out = Some(Frame { rect: r, pixels });
            }
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        out
    }
}

/// Area-average downscale to fit inside (max_w, max_h); never enlarges.
/// Premultiplied in and out.
pub fn downscale(img: &Image, max_w: u32, max_h: u32) -> Image {
    let (sw, sh) = (img.width.max(1), img.height.max(1));
    let s = (max_w as f64 / sw as f64)
        .min(max_h as f64 / sh as f64)
        .min(1.0);
    let dw = ((sw as f64 * s).round() as u32).max(1);
    let dh = ((sh as f64 * s).round() as u32).max(1);
    if (dw == sw && dh == sh) || img.pixels.len() < sw as usize * sh as usize * 4 {
        return Image {
            width: img.width,
            height: img.height,
            pixels: img.pixels.clone(),
        };
    }
    let (sw_u, sh_u, dw_u, dh_u) = (sw as usize, sh as usize, dw as usize, dh as usize);
    let (fx, fy) = (sw as f64 / dw as f64, sh as f64 / dh as f64);
    // Each output column sums whole source pixels and weights only the
    // fractional first and last.
    struct Span {
        start: usize,
        end: usize,
        first: f32,
        last: f32,
        inv: f32,
    }
    let spans: Vec<Span> = (0..dw_u)
        .map(|dx| {
            let x0 = dx as f64 * fx;
            let x1 = (x0 + fx).min(sw as f64);
            let start = (x0.floor() as usize).min(sw_u - 1);
            let end = (x1.ceil() as usize).clamp(start + 1, sw_u);
            if end == start + 1 {
                return Span {
                    start,
                    end,
                    first: 1.0,
                    last: 0.0,
                    inv: 1.0,
                };
            }
            let first = ((start + 1) as f64 - x0).max(0.0);
            let last = (x1 - (end - 1) as f64).max(0.0);
            let sum = (first + (end - start - 2) as f64 + last).max(1e-9);
            Span {
                start,
                end,
                first: first as f32,
                last: last as f32,
                inv: (1.0 / sum) as f32,
            }
        })
        .collect();
    let stride = sw_u * 4;
    let mut hrow = vec![[0f32; 4]; dw_u];
    let mut vrow = vec![[0f32; 4]; dw_u];
    let mut pixels = vec![0u8; dw_u * dh_u * 4];
    for dy in 0..dh_u {
        let y0 = dy as f64 * fy;
        let y1 = (y0 + fy).min(sh as f64);
        let sy0 = (y0.floor() as usize).min(sh_u - 1);
        let sy1 = (y1.ceil() as usize).clamp(sy0 + 1, sh_u);
        vrow.fill([0.0; 4]);
        let mut wy_sum = 0.0f32;
        for sy in sy0..sy1 {
            let wy = (((sy + 1) as f64).min(y1) - (sy as f64).max(y0)) as f32;
            if wy <= 0.0 {
                continue;
            }
            wy_sum += wy;
            let srow = &img.pixels[sy * stride..(sy + 1) * stride];
            for (dst, sp) in hrow.iter_mut().zip(&spans) {
                let i0 = sp.start * 4;
                if sp.end == sp.start + 1 {
                    for c in 0..4 {
                        dst[c] = srow[i0 + c] as f32
                    }
                    continue;
                }
                let mut mid = [0u32; 4];
                for p in srow[(sp.start + 1) * 4..(sp.end - 1) * 4]
                    .as_chunks::<4>()
                    .0
                {
                    for c in 0..4 {
                        mid[c] += p[c] as u32
                    }
                }
                let i1 = (sp.end - 1) * 4;
                for c in 0..4 {
                    dst[c] = (mid[c] as f32
                        + srow[i0 + c] as f32 * sp.first
                        + srow[i1 + c] as f32 * sp.last)
                        * sp.inv
                }
            }
            for (v, h) in vrow.iter_mut().zip(&hrow) {
                for c in 0..4 {
                    v[c] += h[c] * wy
                }
            }
        }
        let inv = 1.0 / wy_sum.max(1e-9);
        for (dst, v) in pixels[dy * dw_u * 4..(dy + 1) * dw_u * 4]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&vrow)
        {
            for c in 0..4 {
                dst[c] = (v[c] * inv).round().clamp(0.0, 255.0) as u8
            }
        }
    }
    Image {
        width: dw,
        height: dh,
        pixels,
    }
}

/// Doubles an image's size with bilinear filtering: small interface text
/// reads markedly better.
pub fn upscale2(img: &Image) -> Image {
    let (w, h) = (img.width as usize, img.height as usize);
    let (ow, oh) = (w * 2, h * 2);
    if w == 0 || h == 0 || img.pixels.len() < w * h * 4 {
        return Image {
            width: 0,
            height: 0,
            pixels: vec![],
        };
    }
    let src = &img.pixels;
    let mut pixels = vec![0u8; ow * oh * 4];
    let row_bytes = w * 4;
    let out_row_bytes = ow * 4;
    // Exact fixed-point weights for `(o + 0.5) / 2 - 0.5`:
    // edge pixels repeat the border (`w0=4, w1=0`), interior pairs use `(3, 1)` and `(1, 3)`.
    // Because 0.25 and 0.75 are exact in IEEE-754 f32 and `sum <= 255 * 16`, `(sum + 8) >> 4`
    // is bit-for-bit identical to `(top * (1 - fy) + bot * fy).round() as u8`.
    let blend_row = |dst: &mut [u8], r0: &[u8], r1: &[u8], wy0: u32, wy1: u32| {
        // Left border pixel (`ox = 0`): x0 = 0, fx = 0.0 -> wx0 = 4, wx1 = 0.
        for c in 0..4 {
            let sum = (r0[c] as u32 * wy0 + r1[c] as u32 * wy1) * 4;
            dst[c] = ((sum + 8) >> 4) as u8;
        }
        // Interior pixel pairs: `ox = 2*x + 1` (3:1) and `ox = 2*x + 2` (1:3).
        for x in 0..w - 1 {
            let s0 = x * 4;
            let s1 = s0 + 4;
            let d0 = (2 * x + 1) * 4;
            let d1 = d0 + 4;
            for c in 0..4 {
                let a = r0[s0 + c] as u32 * wy0 + r1[s0 + c] as u32 * wy1;
                let b = r0[s1 + c] as u32 * wy0 + r1[s1 + c] as u32 * wy1;
                dst[d0 + c] = ((a * 3 + b + 8) >> 4) as u8;
                dst[d1 + c] = ((a + b * 3 + 8) >> 4) as u8;
            }
        }
        // Right border pixel (`ox = 2*w - 1`): x0 = w - 1, clamped x1 = w - 1 -> wx0 + wx1 = 4.
        let s_last = (w - 1) * 4;
        let d_last = (ow - 1) * 4;
        for c in 0..4 {
            let sum = (r0[s_last + c] as u32 * wy0 + r1[s_last + c] as u32 * wy1) * 4;
            dst[d_last + c] = ((sum + 8) >> 4) as u8;
        }
    };
    let row = |y: usize| &src[y * row_bytes..(y + 1) * row_bytes];
    // Top row (`oy = 0`): y0 = 0, fy = 0.0.
    blend_row(&mut pixels[..out_row_bytes], row(0), row(0), 4, 0);
    // Interior row pairs: `oy = 2*y + 1` (3:1) and `oy = 2*y + 2` (1:3).
    for y in 0..h - 1 {
        let r0 = row(y);
        let r1 = row(y + 1);
        let o0 = (2 * y + 1) * out_row_bytes;
        let o1 = o0 + out_row_bytes;
        blend_row(&mut pixels[o0..o0 + out_row_bytes], r0, r1, 3, 1);
        blend_row(&mut pixels[o1..o1 + out_row_bytes], r0, r1, 1, 3);
    }
    // Bottom row (`oy = 2*h - 1`): y0 = h - 1, clamped y1 = h - 1.
    let last_row = row(h - 1);
    let o_last = (oh - 1) * out_row_bytes;
    blend_row(
        &mut pixels[o_last..o_last + out_row_bytes],
        last_row,
        last_row,
        4,
        0,
    );
    Image {
        width: ow as u32,
        height: oh as u32,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects() {
        let a = Rect::from_points(30, 40, 10, 20);
        assert_eq!(
            a,
            Rect {
                l: 10,
                t: 20,
                r: 30,
                b: 40
            }
        );
        assert_eq!((a.w(), a.h(), a.center()), (20, 20, (20, 30)));
        assert!(a.contains(10, 20) && !a.contains(30, 40));
        let b = Rect {
            l: 25,
            t: 0,
            r: 90,
            b: 30,
        };
        assert_eq!(
            a.intersect(&b),
            Some(Rect {
                l: 25,
                t: 20,
                r: 30,
                b: 30
            })
        );
        assert_eq!(
            a.intersect(&Rect {
                l: 30,
                t: 0,
                r: 40,
                b: 90
            }),
            None
        );
        assert_eq!(
            a.union(&b),
            Rect {
                l: 10,
                t: 0,
                r: 90,
                b: 40
            }
        );
    }

    /// Two displays side by side make one desktop, and a point off both
    /// belongs to the nearer.
    #[test]
    fn desktop_spans_every_display() {
        let m = |l, r| Monitor {
            rect: Rect {
                l,
                t: 0,
                r,
                b: 1440,
            },
            work: Rect {
                l,
                t: 0,
                r,
                b: 1392,
            },
            scale: 1.0,
            hmon: 0,
        };
        let mons = [m(0, 2560), m(2560, 5120)];
        assert_eq!(
            bounds(&mons),
            Rect {
                l: 0,
                t: 0,
                r: 5120,
                b: 1440
            }
        );
        assert_eq!(monitor_at(&mons, 2559, 10).unwrap().rect.l, 0);
        assert_eq!(monitor_at(&mons, 2560, 10).unwrap().rect.l, 2560);
        assert_eq!(monitor_at(&mons, 9000, -50).unwrap().rect.l, 2560);
        assert!(monitor_at(&[], 0, 0).is_none());
        assert_eq!(bounds(&[]), Rect::default());
    }

    #[test]
    fn crops_are_opaque_and_clipped() {
        let rect = Rect {
            l: 10,
            t: 20,
            r: 14,
            b: 23,
        };
        let pixels: Vec<u8> = (0..4 * 3)
            .flat_map(|i| [i as u8, 100 + i as u8, 200, 0])
            .collect();
        let f = Frame::new(rect, pixels).unwrap();
        assert!(Frame::new(rect, vec![0; 5]).is_none());
        let c = f
            .crop(Rect {
                l: 11,
                t: 21,
                r: 99,
                b: 99,
            })
            .unwrap();
        assert_eq!((c.width, c.height), (3, 2));
        assert_eq!(&c.pixels[..4], &[5, 105, 200, 255]);
        assert_eq!(&c.pixels[20..24], &[11, 111, 200, 255]);
        assert_eq!(f.pixel(13, 22), Some([200, 111, 11]));
        assert_eq!(f.pixel(14, 22), None);
        assert!(f
            .crop(Rect {
                l: 0,
                t: 0,
                r: 5,
                b: 5
            })
            .is_none());
    }

    #[test]
    fn scaling() {
        let img = Image {
            width: 4,
            height: 4,
            pixels: (0..64)
                .map(|i| if (i / 4) % 2 == 0 { 0 } else { 255 })
                .collect(),
        };
        let d = downscale(&img, 2, 2);
        assert_eq!((d.width, d.height), (2, 2));
        assert!((d.pixels[0] as i32 - 128).abs() <= 1);
        // Never enlarged, and the aspect is kept.
        let same = downscale(&img, 64, 64);
        assert_eq!((same.width, same.height), (4, 4));
        let wide = Image {
            width: 1920,
            height: 1080,
            pixels: vec![77; 1920 * 1080 * 4],
        };
        let t = downscale(&wide, 384, 240);
        assert_eq!((t.width, t.height), (384, 216));
        assert!(t.pixels.iter().all(|&v| v == 77));
        let u = upscale2(&Image {
            width: 2,
            height: 1,
            pixels: vec![0, 0, 0, 255, 255, 255, 255, 255],
        });
        assert_eq!((u.width, u.height), (4, 2));
        assert!(u.pixels[3] == 255 && u.pixels[4] < u.pixels[8]);
    }

    #[test]
    fn upscale2_matches_float_bilinear_reference_bit_for_bit() {
        let reference = |img: &Image| -> Image {
            let (w, h) = (img.width as usize, img.height as usize);
            let (ow, oh) = (w * 2, h * 2);
            let mut pixels = vec![0u8; ow * oh * 4];
            let at = |x: usize, y: usize, c: usize| {
                img.pixels[(y.min(h - 1) * w + x.min(w - 1)) * 4 + c] as f32
            };
            for oy in 0..oh {
                let sy = ((oy as f32 + 0.5) / 2.0 - 0.5).max(0.0);
                let (y0, fy) = (sy as usize, sy.fract());
                for ox in 0..ow {
                    let sx = ((ox as f32 + 0.5) / 2.0 - 0.5).max(0.0);
                    let (x0, fx) = (sx as usize, sx.fract());
                    for c in 0..4 {
                        let top = at(x0, y0, c) * (1.0 - fx) + at(x0 + 1, y0, c) * fx;
                        let bot = at(x0, y0 + 1, c) * (1.0 - fx) + at(x0 + 1, y0 + 1, c) * fx;
                        pixels[(oy * ow + ox) * 4 + c] =
                            (top * (1.0 - fy) + bot * fy).round() as u8;
                    }
                }
            }
            Image {
                width: ow as u32,
                height: oh as u32,
                pixels,
            }
        };
        for (w, h) in [(1, 1), (1, 5), (5, 1), (2, 2), (7, 9), (33, 29)] {
            let pixels: Vec<u8> = (0..w * h * 4)
                .map(|i| ((i * 73 + (i / 4) * 19 + 11) & 255) as u8)
                .collect();
            let img = Image {
                width: w as u32,
                height: h as u32,
                pixels,
            };
            let fast = upscale2(&img);
            let ref_out = reference(&img);
            assert_eq!((fast.width, fast.height), (ref_out.width, ref_out.height));
            assert_eq!(fast.pixels, ref_out.pixels, "mismatch at {w}x{h}");
        }
        // Exhaustive rounding-boundary check on 2x2 combinations covering 0..=255.
        let mut pixels = Vec::with_capacity(16 * 16 * 4);
        for y in 0..16usize {
            for x in 0..16usize {
                let v = (y * 16 + x) as u8;
                pixels.extend_from_slice(&[v, 255 - v, v.wrapping_mul(3), 255]);
            }
        }
        let img = Image {
            width: 16,
            height: 16,
            pixels,
        };
        assert_eq!(upscale2(&img).pixels, reference(&img).pixels);
    }

    /// The fallback grab answers in the desktop's own coordinates.
    #[test]
    fn bitblt_is_placed_on_the_desktop() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let mons = monitors();
        assert!(!mons.is_empty());
        let m = &mons[0];
        let r = Rect {
            l: m.rect.l + 3,
            t: m.rect.t + 5,
            r: m.rect.l + 35,
            b: m.rect.t + 21,
        };
        let f = bitblt(r).expect("the screen can be read");
        assert_eq!(f.rect, r);
        assert_eq!(f.pixels.len(), 32 * 16 * 4);
        assert!(f.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert!(bitblt(Rect::default()).is_none());
        assert_eq!(short_title("  "), "Window");
        assert_eq!(short_title(&"a".repeat(50)).chars().count(), 41);
    }
}
