//! A picture on its way to where it is kept. It lifts off the spot it was
//! taken from, shrinks as it goes and is taken in at the other end.
//!
//! It is drawn once. The desktop's compositor carries it the whole way, so
//! nothing here draws a frame or wakes until it has landed. Then the window
//! goes, and the capture's device with it.

use super::frame::{monitor_at, monitors, Rect};
use super::gfx::Gfx;
use super::wgc::Gpu;
use super::Image;
use platform_win::preferences::AnimationSpeed;
use render::{Renderer, World, INK, WHITE};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::{w, Error, Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: windows::core::PCWSTR = w!("Sable.Capture.Flight");
const LENGTH: Duration = Duration::from_millis(440);
/// Straight pieces its way is cut into for the compositor.
const PIECES: usize = 24;
const LANDED: usize = 1;

/// The picture part of the way there: the screen point its left upper corner
/// is on, its size over its own, and how much of it is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub k: f32,
    pub alpha: f32,
}
/// Where a picture taken from `from` is at `t`, nought to one, on its way
/// into `to`. It bends: it sets off along the screen and ends going up into
/// what takes it.
pub fn pose(from: Rect, to: Rect, t: f32) -> Pose {
    let t = t.clamp(0.0, 1.0);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (across, up) = (ease(t.powf(0.85)), ease(t.powf(1.15)));
    let (w, h) = (from.w().max(1) as f32, from.h().max(1) as f32);
    // Small enough to go in, with a little of the taker seen round it.
    let small = (to.h() as f32 * 0.8 / h)
        .min(to.w() as f32 * 0.6 / w)
        .min(1.0);
    let k = 1.0 + (small - 1.0) * ease(t.powf(0.8));
    let middle = |r: &Rect| ((r.l + r.r) as f32 / 2.0, (r.t + r.b) as f32 / 2.0);
    let (a, b) = (middle(&from), middle(&to));
    Pose {
        x: a.0 + (b.0 - a.0) * across - w * k / 2.0,
        y: a.1 + (b.1 - a.1) * up - h * k / 2.0,
        k,
        alpha: ((1.0 - t) / 0.22).min(1.0),
    }
}

/// A picture ready to go: its window is up, over the very spot it is of.
pub struct Flight {
    hwnd: HWND,
    parts: Option<(IDXGISwapChain1, IDCompositionTarget, IDCompositionVisual)>,
    length: Duration,
}
struct Up {
    flight: Flight,
    gpu: Gpu,
}
thread_local! {
    static UP: RefCell<Option<Up>> = const { RefCell::new(None) };
}

impl Flight {
    pub fn new(
        gpu: &Gpu,
        g: &Gfx,
        image: &Image,
        from: Rect,
        to: Rect,
        speed: AnimationSpeed,
    ) -> Result<Flight> {
        Self::made(gpu, g, image, (from, to), speed, true)
    }
    fn made(
        gpu: &Gpu,
        g: &Gfx,
        image: &Image,
        (from, to): (Rect, Rect),
        speed: AnimationSpeed,
        shown: bool,
    ) -> Result<Flight> {
        let (cx, cy) = from.center();
        let s = monitor_at(&monitors(), cx, cy).map_or(1.0, |m| m.scale);
        // Room round the picture for its shadow, and round its whole way.
        let room = (30.0 * s).round() as i32;
        let all = from.union(&to);
        let (left, top) = (all.l - room, all.t - room);
        let (w, h) = (from.w() + 2 * room, from.h() + 2 * room);
        let length = LENGTH.div_f32(speed.factor());
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None)?;
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            // Registering twice fails harmlessly: the class is already there.
            RegisterClassExW(&class);
            // It is only seen: every click goes to what is under it.
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                CLASS,
                w!("Sable picture"),
                WS_POPUP,
                left,
                top,
                all.w() + 2 * room,
                all.h() + 2 * room,
                None,
                None,
                Some(hinst.into()),
                None,
            )?
        };
        platform_win::frameless(hwnd);
        // From here on dropping it takes the window with it.
        let mut flight = Flight {
            hwnd,
            parts: None,
            length,
        };
        let (swap, mover) = gpu.sheet(w as u32, h as u32)?;
        draw(gpu, g, image, room as f32, s)?;
        unsafe {
            swap.Present(0, DXGI_PRESENT(0)).ok()?;
            let target = mover.CreateTargetForHwnd(hwnd, true)?;
            let visual = mover.CreateVisual()?;
            visual.SetContent(&swap)?;
            visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            let run = |of: &dyn Fn(Pose) -> f32| -> Result<IDCompositionAnimation> {
                let line = mover.CreateAnimation()?;
                let whole = length.as_secs_f32();
                let piece = whole / PIECES as f32;
                let at = |i: usize| of(pose(from, to, i as f32 / PIECES as f32));
                for i in 0..PIECES {
                    let (a, b) = (at(i), at(i + 1));
                    line.AddCubic((i as f32 * piece) as f64, a, (b - a) / piece, 0.0, 0.0)?
                }
                line.End(whole as f64, at(PIECES))?;
                Ok(line)
            };
            let size = mover.CreateScaleTransform()?;
            size.SetScaleX(&run(&|p| p.k)?)?;
            size.SetScaleY(&run(&|p| p.k)?)?;
            visual.SetTransform(&size)?;
            // The shadow's room shrinks with the picture it is round.
            let edge = |p: Pose| room as f32 * p.k;
            visual.SetOffsetX(&run(&|p| p.x - edge(p) - left as f32)?)?;
            visual.SetOffsetY(&run(&|p| p.y - edge(p) - top as f32)?)?;
            let seen = mover.CreateEffectGroup()?;
            seen.SetOpacity(&run(&|p| p.alpha)?)?;
            visual.SetEffect(&seen)?;
            target.SetRoot(&visual)?;
            if shown {
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            mover.Commit()?;
            flight.parts = Some((swap, target, visual));
        }
        Ok(flight)
    }
    /// Let it fly. It keeps the capture's device until it has landed.
    pub fn go(self, gpu: Gpu) {
        end();
        // One wait, for the landing. Nothing here moves it.
        let wait = self.length.as_millis() as u32 + 40;
        unsafe {
            SetTimer(Some(self.hwnd), LANDED, wait, None);
        }
        UP.with(|up| *up.borrow_mut() = Some(Up { flight: self, gpu }))
    }
}
impl Drop for Flight {
    fn drop(&mut self) {
        self.parts = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
/// Send a picture that was taken with no overlay up from `from` on screen
/// into `to`. It has a device of its own for as long as it is on its way.
pub fn send(r: &Rc<Renderer>, image: &Image, from: Rect, to: Rect, speed: AnimationSpeed) {
    if super::reduced() {
        return;
    }
    let Ok(g) = Gfx::new(r.clone()) else { return };
    let Ok(gpu) = Gpu::new(Some(&g.d2d)) else {
        return;
    };
    let flight = Flight::new(&gpu, &g, image, from, to, speed);
    drop(g);
    match flight {
        Ok(flight) => flight.go(gpu),
        Err(_) => {
            gpu.release();
        }
    }
}
/// Take a picture that is on its way off the screen, and let the device go.
pub fn end() {
    let up = UP.with(|up| up.try_borrow_mut().ok().and_then(|mut up| up.take()));
    if let Some(Up { flight, gpu }) = up {
        drop(flight);
        gpu.release();
    }
}

/// The picture with an edge and a shadow, on the target the sheet set.
fn draw(gpu: &Gpu, g: &Gfx, image: &Image, room: f32, s: f32) -> Result<()> {
    let dc = gpu.dc().ok_or_else(|| Error::from(E_FAIL))?;
    let rt: ID2D1RenderTarget = dc.cast()?;
    let bitmap = gpu.upload(image.width, image.height, &image.pixels)?;
    let (w, h) = (image.width as f32, image.height as f32);
    let r = match super::gfx::worn().world() {
        World::Cells => 0.0,
        _ => (8.0 * s).min(w.min(h) / 6.0),
    };
    unsafe {
        rt.BeginDraw();
        rt.Clear(None);
        if let Ok(c) = g.r.canvas(&rt, 1.0, &g.res) {
            let _own = c.own_colours();
            c.shadow(room, room, w, h, r, 16.0 * s);
            if let Ok(brush) = rt.CreateBitmapBrush(&bitmap, None, None) {
                let mut place = super::gfx::identity();
                (place.M31, place.M32) = (room, room);
                brush.SetTransform(&place);
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: super::gfx::rectf(room, room, room + w, room + h),
                        radiusX: r,
                        radiusY: r,
                    },
                    &brush,
                )
            }
            // It is seen small, so its edge is drawn broad.
            let line = 3.0 * s;
            c.ring(room, room, w, h, r, INK, 0.3, 2.0 * line);
            c.ring(room, room, w, h, r, WHITE, 0.75, line)
        }
        let drawn = rt.EndDraw(None, None);
        dc.SetTarget(None);
        drawn
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp.0 == LANDED => {
            end();
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FROM: Rect = Rect {
        l: 300,
        t: 400,
        r: 1100,
        b: 900,
    };
    const TO: Rect = Rect {
        l: 1180,
        t: 0,
        r: 1380,
        b: 36,
    };

    /// It starts on the very pixels it was taken from and ends inside what
    /// keeps it, and it only ever gets smaller.
    #[test]
    fn it_lifts_off_its_own_spot_and_lands_in_its_place() {
        let first = pose(FROM, TO, 0.0);
        assert_eq!((first.x, first.y, first.k), (300.0, 400.0, 1.0));
        assert_eq!(first.alpha, 1.0);
        let last = pose(FROM, TO, 1.0);
        let (w, h) = (800.0 * last.k, 500.0 * last.k);
        assert!(last.x >= 1180.0 && last.x + w <= 1380.0, "{last:?}");
        assert!(last.y >= 0.0 && last.y + h <= 36.0, "{last:?}");
        assert_eq!(last.alpha, 0.0);
        for i in 0..60 {
            let at = |i: i32| pose(FROM, TO, i as f32 / 60.0);
            assert!(at(i + 1).k <= at(i).k && at(i + 1).alpha <= at(i).alpha)
        }
        // One smaller than the place it goes to is not blown up.
        let tiny = Rect {
            l: 50,
            t: 50,
            r: 60,
            b: 58,
        };
        assert_eq!(pose(tiny, TO, 1.0).k, 1.0);
    }

    /// Landed or cut short, it leaves no window and no device behind.
    #[test]
    fn a_flight_gives_everything_back() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let g = Gfx::alone().unwrap();
        let picture = Image {
            width: 320,
            height: 200,
            pixels: [40, 120, 200, 255].repeat(320 * 200),
        };
        let from = Rect {
            l: 60,
            t: 300,
            r: 380,
            b: 500,
        };
        let before = platform_win::Stats::read().unwrap().user;
        for _ in 0..2 {
            let gpu = Gpu::new(Some(&g.d2d)).unwrap();
            let ways = (from, TO);
            let speed = AnimationSpeed::default();
            let flight = Flight::made(&gpu, &g, &picture, ways, speed, false).unwrap();
            let hwnd = flight.hwnd;
            g.res.take();
            flight.go(gpu);
            assert!(unsafe { IsWindow(Some(hwnd)).as_bool() });
            end();
            assert!(!unsafe { IsWindow(Some(hwnd)).as_bool() });
            assert_eq!(crate::wgc::last_release(), Some(0))
        }
        assert!(UP.with(|up| up.borrow().is_none()));
        let after = platform_win::Stats::read().unwrap().user;
        assert!(after <= before + 1, "{before} {after}");
    }
}
