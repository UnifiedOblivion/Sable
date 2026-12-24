//! The line round what is being recorded. It is open until the recorder has
//! its first frame and whole from then on, so it says when what happens on
//! screen begins to count.
//!
//! It stands outside the region, takes no click, and Windows leaves it out
//! of every capture. It is up to four thin windows and not one the size of
//! the region: together they hold a few hundred kilobytes, and nothing
//! draws once they are up.

use super::frame::{monitor_at, monitors, Rect};
use super::gfx::worn;
use super::overlay::CRIMSON;
use super::Image;
use render::{mix, Canvas, Path, Renderer, World, WHITE};
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: windows::core::PCWSTR = w!("Sable.Capture.Rim");
/// How far the marks stand past the region, and how long a corner is, at
/// 100% scaling.
const OUT: f32 = 6.0;
const CORNER: f32 = 20.0;

/// Where everything is, in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    /// All of it.
    whole: Rect,
    /// The outer edge of the line.
    line: Rect,
    /// How wide the line is.
    wide: i32,
    s: f32,
}
impl Plan {
    /// None round a whole display: it has no outside, and a window over all
    /// of it would only get in the way of what is playing there.
    fn of(area: Rect) -> Option<Plan> {
        let all = monitors();
        let (x, y) = area.center();
        let on = monitor_at(&all, x, y)?;
        Self::on(area, on.rect, on.scale, all.iter().any(|m| m.rect == area))
    }
    fn on(area: Rect, display: Rect, s: f32, display_whole: bool) -> Option<Plan> {
        if display_whole || area.w() < 1 || area.h() < 1 {
            return None;
        }
        // A region across displays has an outside on all of them.
        let within = if area.intersect(&display) == Some(area) {
            display
        } else {
            area.union(&display)
        };
        let grown = |by: i32| {
            Rect {
                l: area.l - by,
                t: area.t - by,
                r: area.r + by,
                b: area.b + by,
            }
            .intersect(&within)
        };
        let wide = (s.floor() as i32).max(1);
        Some(Plan {
            whole: grown((OUT * s).ceil() as i32)?,
            line: grown(wide)?,
            wide,
            s,
        })
    }
    /// The windows it takes: one along each side, or one for all of it where
    /// it is small.
    fn strips(&self) -> Vec<Rect> {
        let o = self.whole;
        let tall = ((OUT + CORNER) * self.s).ceil() as i32 + 2;
        if o.h() < 3 * tall || o.w() < 3 * tall {
            return vec![o];
        }
        let thin = (OUT * self.s).ceil() as i32 + self.wide + 1;
        let (t, b) = (o.t + tall, o.b - tall);
        vec![
            Rect { b: t, ..o },
            Rect { t: b, ..o },
            Rect {
                t,
                b,
                r: o.l + thin,
                ..o
            },
            Rect {
                t,
                b,
                l: o.r - thin,
                ..o
            },
        ]
    }
    fn draw(&self, c: &Canvas, live: bool) {
        let look = worn();
        let _own = c.own_colours();
        let n = if look.skin.contrast {
            look.hue
        } else if live {
            CRIMSON
        } else {
            mix(CRIMSON, WHITE, 0.45)
        };
        let world = look.world();
        let px = c.px;
        let at = |r: &Rect| {
            let (x, y) = (r.l - self.whole.l, r.t - self.whole.t);
            (
                x as f32 * px,
                y as f32 * px,
                r.w() as f32 * px,
                r.h() as f32 * px,
            )
        };
        let (x, y, w, h) = at(&self.line);
        let wide = self.wide as f32 * px;
        // The line. Open, it is a run of dashes: something is to come.
        let run = |long: f32, put: &dyn Fn(f32, f32)| {
            if live {
                return put(0.0, long);
            }
            let mut from = 0.0;
            while from < long {
                put(c.snap(from), 4.0_f32.min(long - from));
                from += 8.0
            }
        };
        let a = if live { 1.0 } else { 0.85 };
        for edge in [y, y + h - wide] {
            run(w, &|from, long| {
                c.fill(x + from, edge, long, wide, 0.0, n, a)
            })
        }
        for edge in [x, x + w - wide] {
            run(h, &|from, long| {
                c.fill(edge, y + from, wide, long, 0.0, n, a)
            })
        }
        if world == World::Line && !look.skin.contrast || w.min(h) < 3.0 * CORNER {
            return;
        }
        // Its corners, which stand off the line where there is room to.
        let (_, _, ow, oh) = at(&self.whole);
        let off = 3.0;
        let (l, t) = ((x - off).max(1.5), (y - off).max(1.5));
        let (r, b) = ((x + w + off).min(ow - 1.5), (y + h + off).min(oh - 1.5));
        for (x, y, dx, dy) in [
            (l, t, 1.0, 1.0),
            (r, t, -1.0, 1.0),
            (l, b, 1.0, -1.0),
            (r, b, -1.0, -1.0),
        ] {
            if world == World::Cells {
                for (i, j) in [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.0, 1.0), (0.0, 2.0)] {
                    let (x, y) = (x + dx * i * 5.0, y + dy * j * 5.0);
                    c.fill(c.snap(x - 1.5), c.snap(y - 1.5), 3.0, 3.0, 0.0, n, 1.0)
                }
                continue;
            }
            let bend = 5.0;
            let k = bend * 0.4477;
            let path = [
                Path::Line(x, y + dy * bend),
                Path::Curve(x, y + dy * k, x + dx * k, y, x + dx * bend, y),
                Path::Line(x + dx * CORNER, y),
            ];
            c.stroke(x, y + dy * CORNER, &path, n, 1.0, 2.5)
        }
    }
    /// One strip of it as a picture.
    fn picture(&self, r: &Renderer, strip: &Rect, live: bool) -> Option<Image> {
        let (w, h) = (strip.w() as f32 / self.s, strip.h() as f32 / self.s);
        let (x, y) = (strip.l - self.whole.l, strip.t - self.whole.t);
        let mut image = r
            .snapshot(w, h, self.s, |c| {
                c.local(-x as f32 * c.px, -y as f32 * c.px, 1.0, || {
                    self.draw(c, live)
                })
            })
            .ok()?;
        // A division may have rounded a pixel up.
        if image.width as i32 != strip.w() || image.height as i32 != strip.h() {
            let row = image.width as usize * 4;
            let keep = strip.w() as usize * 4;
            image.pixels = image
                .pixels
                .chunks_exact(row)
                .take(strip.h() as usize)
                .flat_map(|line| line[..keep].iter().copied())
                .collect();
            (image.width, image.height) = (strip.w() as u32, strip.h() as u32);
        }
        Some(image)
    }
}

struct Rim {
    plan: Plan,
    live: bool,
    windows: Vec<(HWND, Rect)>,
}
impl Rim {
    fn paint(&self, r: &Renderer) {
        for (hwnd, strip) in &self.windows {
            if let Some(image) = self.plan.picture(r, strip, self.live) {
                put(*hwnd, strip, &image)
            }
        }
    }
}
impl Drop for Rim {
    fn drop(&mut self) {
        for (hwnd, _) in &self.windows {
            unsafe {
                let _ = DestroyWindow(*hwnd);
            }
        }
    }
}
thread_local! {
    static RIM: RefCell<Option<Rim>> = const { RefCell::new(None) };
}

/// Put the line round a region that is about to be recorded.
pub fn show(r: &Renderer, area: Rect) {
    hide();
    let Some(plan) = Plan::of(area) else { return };
    let mut rim = Rim {
        plan,
        live: false,
        windows: vec![],
    };
    for strip in plan.strips() {
        if let Some(hwnd) = window(&strip) {
            rim.windows.push((hwnd, strip))
        }
    }
    rim.paint(r);
    for (hwnd, _) in &rim.windows {
        unsafe {
            let _ = ShowWindow(*hwnd, SW_SHOWNOACTIVATE);
        }
    }
    RIM.with(|slot| *slot.borrow_mut() = Some(rim))
}
/// The first frame is in: close the line.
pub fn live(r: &Renderer) {
    RIM.with(|slot| {
        if let Some(rim) = slot.borrow_mut().as_mut().filter(|rim| !rim.live) {
            rim.live = true;
            rim.paint(r)
        }
    })
}
pub fn hide() {
    let rim = RIM.with(|slot| slot.borrow_mut().take());
    drop(rim)
}
/// The rim round `area` as a picture, for a display that is `display`.
pub fn still(r: &Renderer, area: Rect, display: Rect, s: f32, live: bool) -> Option<(Rect, Image)> {
    let plan = Plan::on(area, display, s, false)?;
    let image = plan.picture(r, &plan.whole, live)?;
    Some((plan.whole, image))
}

/// One window that is only seen, and only on the screen. Where Windows will
/// not keep it out of a recording there is none.
fn window(strip: &Rect) -> Option<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // Registering twice fails harmlessly: the class is already there.
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS,
            w!("Sable recording frame"),
            WS_POPUP,
            strip.l,
            strip.t,
            strip.w(),
            strip.h(),
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?;
        platform_win::frameless(hwnd);
        if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_err() {
            let _ = DestroyWindow(hwnd);
            return None;
        }
        Some(hwnd)
    }
}
fn put(hwnd: HWND, at: &Rect, image: &Image) {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: at.w(),
                biHeight: -at.h(),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        if let Ok(dib) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let size = (at.w() * at.h() * 4) as usize;
            if !bits.is_null() && image.pixels.len() == size {
                std::ptr::copy_nonoverlapping(image.pixels.as_ptr(), bits.cast(), size);
                let old = SelectObject(dc, dib.into());
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                };
                let _ = UpdateLayeredWindow(
                    hwnd,
                    None,
                    Some(&POINT { x: at.l, y: at.t }),
                    Some(&SIZE {
                        cx: at.w(),
                        cy: at.h(),
                    }),
                    Some(dc),
                    Some(&POINT::default()),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(dc, old);
            }
            let _ = DeleteObject(dib.into());
        }
        let _ = DeleteDC(dc);
    }
}
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DISPLAY: Rect = Rect {
        l: 0,
        t: 0,
        r: 1920,
        b: 1080,
    };

    /// The line is outside the region on every side that has an outside,
    /// its windows cover all of it once, and a whole display has none.
    #[test]
    fn the_line_stands_outside_what_is_recorded() {
        let area = Rect {
            l: 400,
            t: 0,
            r: 1200,
            b: 700,
        };
        for s in [1.0, 1.5, 2.0] {
            let plan = Plan::on(area, DISPLAY, s, false).unwrap();
            let line = plan.line;
            assert_eq!(line.l + plan.wide, area.l);
            assert_eq!((line.r - plan.wide, line.b - plan.wide), (area.r, area.b));
            // Flush with the top of the display it comes in.
            assert_eq!((line.t, plan.whole.t), (0, 0));
            let strips = plan.strips();
            assert_eq!(strips.len(), 4);
            for (i, a) in strips.iter().enumerate() {
                assert_eq!(a.intersect(&plan.whole), Some(*a));
                for b in &strips[i + 1..] {
                    assert_eq!(a.intersect(b), None)
                }
            }
            let held: i32 = strips.iter().map(|r| r.w() * r.h() * 4).sum();
            assert!(held < plan.whole.w() * plan.whole.h() * 4 / 5, "{held}");
        }
        assert_eq!(Plan::on(DISPLAY, DISPLAY, 1.0, true), None);
        let small = Rect {
            l: 40,
            t: 40,
            r: 90,
            b: 80,
        };
        assert_eq!(
            Plan::on(small, DISPLAY, 1.0, false).unwrap().strips().len(),
            1
        );
    }

    /// It never covers a pixel of the region, and it closes when it is live.
    #[test]
    fn the_region_itself_is_clear() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let r = super::super::gfx::Gfx::alone().unwrap().r;
        let area = Rect {
            l: 100,
            t: 100,
            r: 420,
            b: 300,
        };
        let ink = |live: bool| {
            let (at, image) = still(&r, area, DISPLAY, 1.0, live).unwrap();
            let mut on = 0;
            for (i, p) in image.pixels.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (i as i32 % at.w() + at.l, i as i32 / at.w() + at.t);
                if area.contains(x, y) {
                    assert_eq!(p[3], 0, "{x} {y}")
                }
                on += i32::from(p[3] > 200)
            }
            on
        };
        assert!(ink(true) > ink(false));
    }
}
