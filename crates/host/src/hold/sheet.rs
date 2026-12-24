//! The line on the screen: four thin windows round the one it is about, that
//! are only seen. No click and no key ever comes to them, and nothing of the
//! app is under them.
//!
//! Each picture is made once. Windows' own compositor moves them, so Sable
//! draws no frame while the line runs, and none while it stands.
use super::line::{part, Look, Plan, Pose, Rect, Span, GONE, PARTS};
use render::Image;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("Sable.Hold");
/// Far outside any window: where a loose end is while there is none.
const AWAY: f32 = -8000.;
/// Straight pieces a movement is cut into, for each second.
const PIECES: f32 = 72.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    /// What arrives: quick at first and long in coming to rest.
    Out,
    /// What leaves.
    Soft,
}
impl Curve {
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match self {
            Self::Soft => t * t * (3. - 2. * t),
            Self::Out => {
                // cubic-bezier(.16, 1, .3, 1)
                let of = |a: f32, b: f32, s: f32| {
                    let r = 1. - s;
                    3. * r * r * s * a + 3. * r * s * s * b + s * s * s
                };
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..16 {
                    let s = (lo + hi) / 2.;
                    if of(0.16, 0.3, s) < t {
                        lo = s
                    } else {
                        hi = s
                    }
                }
                of(1., 1., (lo + hi) / 2.)
            }
        }
    }
}

type Seen = [(f32, f32); PARTS];
/// The line on its way from one form to the next.
#[derive(Clone, Copy, Debug)]
struct Going {
    from: Seen,
    to: Pose,
    /// Between two points of its way round it follows that.
    run: Option<(f32, f32)>,
    start: Instant,
    long: Duration,
    curve: Curve,
}
impl Going {
    fn at(&self, plan: &Plan, t: f32) -> Seen {
        let k = self.curve.at(t);
        if k >= 1. {
            return plan.seen(self.to);
        }
        if let Some((a, b)) = self.run {
            return plan.seen(Pose::Run(a + (b - a) * k));
        }
        let to = plan.seen(self.to);
        std::array::from_fn(|i| {
            let ((a, b), (c, d)) = (self.from[i], to[i]);
            (a + (c - a) * k, b + (d - b) * k)
        })
    }
    fn part(&self) -> f32 {
        match self.long.as_secs_f32() {
            long if long > 0. => (self.start.elapsed().as_secs_f32() / long).min(1.),
            _ => 1.,
        }
    }
}

/// A window that is only seen.
struct Pane {
    hwnd: HWND,
    target: IDCompositionTarget,
    root: IDCompositionVisual,
    seen: IDCompositionEffectGroup,
}
impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
            let _ = self.target.SetRoot(None::<&IDCompositionVisual>);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
struct Moving {
    clip: IDCompositionRectangleClip,
    /// Its two loose ends.
    low: Option<IDCompositionVisual>,
    high: Option<IDCompositionVisual>,
}
/// A control that is about to be worked, or that is asked about.
struct Ring {
    _pane: Pane,
    pub hwnd: HWND,
}
/// The words, where no Notch says them.
struct Plate {
    pane: Pane,
    at: Rect,
    image: Arc<Image>,
}

pub struct Sheet {
    parts: Vec<Moving>,
    sides: Vec<Pane>,
    ring: Option<Ring>,
    /// The one before, on its way out, and when it is gone.
    old: Option<(Ring, Instant)>,
    plate: Option<Plate>,
    going: Going,
    pub plan: Plan,
    pub look: Look,
    comp: IDCompositionDevice,
    ctx: ID3D11DeviceContext,
}

impl Sheet {
    /// Ready and not yet seen. For the thread that will read its messages.
    pub fn new(plan: Plan, look: Look) -> Result<Self> {
        unsafe {
            let make = |kind| {
                let (mut device, mut ctx) = (None, None);
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut ctx),
                )
                .map(|_| device.zip(ctx))
            };
            let made = match make(D3D_DRIVER_TYPE_HARDWARE) {
                Ok(made) => made,
                Err(_) => make(D3D_DRIVER_TYPE_WARP)?,
            };
            let (device, ctx) = made.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            let comp: IDCompositionDevice =
                DCompositionCreateDevice(&device.cast::<IDXGIDevice>()?)?;
            let mut sheet = Self {
                parts: vec![],
                sides: vec![],
                ring: None,
                old: None,
                plate: None,
                going: Going {
                    from: plan.seen(GONE),
                    to: GONE,
                    run: None,
                    start: Instant::now(),
                    long: Duration::ZERO,
                    curve: Curve::Soft,
                },
                plan,
                look,
                comp,
                ctx,
            };
            for strip in plan.strips() {
                let pane = sheet.pane(&strip)?;
                sheet.sides.push(pane)
            }
            sheet.fill()?;
            Ok(sheet)
        }
    }
    fn pane(&self, at: &Rect) -> Result<Pane> {
        unsafe {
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
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                CLASS,
                w!("Sable is working here"),
                WS_POPUP,
                at.l,
                at.t,
                at.w(),
                at.h(),
                None,
                None,
                Some(hinst.into()),
                None,
            )?;
            platform_win::frameless(hwnd);
            let made = || -> Result<Pane> {
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
                let target = self.comp.CreateTargetForHwnd(hwnd, true)?;
                let root = self.comp.CreateVisual()?;
                let seen = self.comp.CreateEffectGroup()?;
                seen.SetOpacity2(1.)?;
                root.SetEffect(&seen)?;
                target.SetRoot(&root)?;
                Ok(Pane {
                    hwnd,
                    target,
                    root,
                    seen,
                })
            };
            made().inspect_err(|_| {
                let _ = DestroyWindow(hwnd);
            })
        }
    }
    /// A picture the compositor keeps.
    fn picture(&self, at: &Rect, px: &[u8]) -> Result<IDCompositionSurface> {
        let (w, h) = (at.w() as u32, at.h() as u32);
        if px.len() < (w * h * 4) as usize {
            return Err(E_FAIL.into());
        }
        unsafe {
            let surface = self.comp.CreateSurface(
                w,
                h,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )?;
            let mut from = POINT::default();
            let texture: ID3D11Texture2D = surface.BeginDraw(None, &mut from)?;
            let (l, t) = (from.x as u32, from.y as u32);
            let part = D3D11_BOX {
                left: l,
                top: t,
                front: 0,
                right: l + w,
                bottom: t + h,
                back: 1,
            };
            self.ctx.UpdateSubresource(
                &texture,
                0,
                Some(&raw const part),
                px.as_ptr().cast(),
                w * 4,
                0,
            );
            surface.EndDraw()?;
            Ok(surface)
        }
    }
    /// Make all pictures anew, for another size, scale or look.
    fn fill(&mut self) -> Result<()> {
        let (plan, look) = (self.plan, self.look);
        let strips = plan.strips();
        self.parts.clear();
        unsafe {
            for pane in &self.sides {
                pane.root.RemoveAllVisuals()?
            }
            let whole = strips
                .iter()
                .map(|s| self.picture(s, &plan.paint(&look, super::line::CLOSED, *s)))
                .collect::<Result<Vec<_>>>()?;
            // Where the ends come to rest: what is left of an open line, and
            // the short stroke.
            let (open, stroke) = (plan.seen(super::line::OPEN), plan.seen(Pose::Stroke(1.)));
            let half = half(&plan);
            for i in 0..PARTS {
                let side = side(i);
                let body = self.comp.CreateVisual()?;
                body.SetContent(&whole[side])?;
                let clip = self.comp.CreateRectangleClip()?;
                body.SetClip(&clip)?;
                self.sides[side]
                    .root
                    .AddVisual(&body, true, None::<&IDCompositionVisual>)?;
                let loose = |seen: &Seen, high: bool| -> Result<Option<IDCompositionVisual>> {
                    let span = plan.span(i, seen[i], &look, true);
                    let Some(from) = (if high { span.high } else { span.low }) else {
                        return Ok(None);
                    };
                    let (at, px) = plan.loose(i, from, high, &look);
                    let visual = self.comp.CreateVisual()?;
                    visual.SetContent(&self.picture(&at, &px)?)?;
                    // Across the line it stands where the line does.
                    let (x, y) = (at.l - strips[side].l, at.t - strips[side].t);
                    visual.SetOffsetX2(if part(i).across { AWAY } else { x as f32 })?;
                    visual.SetOffsetY2(if part(i).across { y as f32 } else { AWAY })?;
                    self.sides[side]
                        .root
                        .AddVisual(&visual, true, None::<&IDCompositionVisual>)?;
                    Ok(Some(visual))
                };
                let low = loose(if stroke[i].0 > 0. { &stroke } else { &half }, false)?;
                let high = loose(&open, true)?;
                self.parts.push(Moving { clip, low, high })
            }
        }
        // As it stood.
        self.going.long = Duration::ZERO;
        self.move_on()
    }
    /// Give the compositor the way from here to where the line is going.
    fn move_on(&mut self) -> Result<()> {
        let (plan, look) = (self.plan, self.look);
        let strips = plan.strips();
        let left = 1. - self.going.part();
        let long = self.going.long.as_secs_f32() * left;
        let count = if long > 0. {
            ((long * PIECES) as usize).max(6)
        } else {
            0
        };
        let print = plan.end(&look) > plan.wide();
        // Every step of the way, and the form it comes to rest in.
        let mut ways: Vec<[Span; PARTS]> = (0..count)
            .map(|n| {
                let t = 1. - left + left * n as f32 / count as f32;
                let seen = self.going.at(&plan, t);
                std::array::from_fn(|i| plan.span(i, seen[i], &look, true))
            })
            .collect();
        let rest = plan.seen(self.going.to);
        ways.push(std::array::from_fn(|i| {
            plan.span(i, rest[i], &look, !self.going.to.rests())
        }));
        for (i, moving) in self.parts.iter().enumerate() {
            let p = part(i);
            let (o, s) = (plan.at, strips[side(i)]);
            // A place along the part, in its window.
            let local = |u: f32| match (p.across, p.right, p.low) {
                (true, false, _) => (o.l - s.l) as f32 + u,
                (true, true, _) => (o.r - s.l) as f32 - u,
                (false, _, false) => (o.t - s.t) as f32 + u,
                (false, _, true) => (o.b - s.t) as f32 - u,
            };
            let far = if p.across { p.right } else { p.low };
            let end = plan.end(&look) as f32;
            let body: Vec<(f32, f32)> = ways
                .iter()
                .map(|w| {
                    let (a, b) = (local(w[i].body.0), local(w[i].body.1));
                    (a.min(b), a.max(b))
                })
                .collect();
            let loose = |of: fn(&Span) -> Option<f32>| -> Vec<f32> {
                ways.iter()
                    .map(|w| match of(&w[i]) {
                        Some(u) if far => local(u + end),
                        Some(u) => local(u),
                        None => AWAY,
                    })
                    .collect()
            };
            let run = |of: &[f32]| self.way(of, long, print);
            unsafe {
                let (a, b): (Vec<f32>, Vec<f32>) = body.into_iter().unzip();
                let clip = &moving.clip;
                if p.across {
                    clip.SetTop2(0.)?;
                    clip.SetBottom2(s.h() as f32)?;
                    clip.SetLeft(&run(&a)?)?;
                    clip.SetRight(&run(&b)?)?
                } else {
                    clip.SetLeft2(0.)?;
                    clip.SetRight2(s.w() as f32)?;
                    clip.SetTop(&run(&a)?)?;
                    clip.SetBottom(&run(&b)?)?
                }
                for (visual, of) in [
                    (&moving.low, loose(|s| s.low)),
                    (&moving.high, loose(|s| s.high)),
                ] {
                    let Some(visual) = visual else { continue };
                    if p.across {
                        visual.SetOffsetX(&run(&of)?)?
                    } else {
                        visual.SetOffsetY(&run(&of)?)?
                    }
                }
            }
        }
        unsafe { self.comp.Commit() }
    }
    /// One number on its way, in even pieces. A print goes from cell to cell,
    /// and nothing slides in from where it was away.
    fn way(&self, of: &[f32], long: f32, steps: bool) -> Result<IDCompositionAnimation> {
        unsafe {
            let line = self.comp.CreateAnimation()?;
            let count = of.len() - 1;
            let last = of[count];
            if count == 0 {
                line.AddCubic(0., last, 0., 0., 0.)?;
                line.End(0.001, last)?;
                return Ok(line);
            }
            let piece = long / count as f32;
            for n in 0..count {
                let (a, b) = (of[n], of[n + 1]);
                let jumps = steps || a == AWAY || b == AWAY;
                let slope = if jumps { 0. } else { (b - a) / piece };
                line.AddCubic(f64::from(n as f32 * piece), a, slope, 0., 0.)?
            }
            line.End(f64::from(long), last)?;
            Ok(line)
        }
    }
    /// Take another form, from wherever it is now.
    pub fn go(&mut self, to: Pose, long: Duration, curve: Curve) -> Result<()> {
        let from = self.going.at(&self.plan, self.going.part());
        // Round the window it goes on from where it is on its way.
        // The short stroke is the first bit of that way.
        let along = |pose| match pose {
            Pose::Run(d) => Some(d),
            Pose::Stroke(k) => Some(k * self.plan.stroke()),
            Pose::Open(_) => None,
        };
        let now = match (self.going.run, self.going.part()) {
            (_, t) if t >= 1. => along(self.going.to),
            (Some((a, b)), t) => Some(a + (b - a) * self.going.curve.at(t)),
            _ => None,
        };
        let run = now.zip(along(to));
        self.going = Going {
            from,
            to,
            run,
            start: Instant::now(),
            long,
            curve,
        };
        self.move_on()
    }
    /// Nothing of it is on its way.
    pub fn stands(&self) -> bool {
        self.going.part() >= 1.
    }
    /// How long until that is so.
    pub fn left(&self) -> Duration {
        self.going.long.saturating_sub(self.going.start.elapsed())
    }
    pub fn pose(&self) -> Pose {
        self.going.to
    }
    /// How much of all of it is seen.
    pub fn fade(&mut self, from: f32, to: f32, long: Duration) -> Result<()> {
        let plate = self.plate.iter().map(|p| &p.pane);
        for pane in self.sides.iter().chain(plate) {
            self.fade_pane(pane, (from, to), long)?
        }
        unsafe { self.comp.Commit() }
    }
    fn fade_pane(&self, pane: &Pane, (from, to): (f32, f32), long: Duration) -> Result<()> {
        unsafe {
            if long.is_zero() {
                return pane.seen.SetOpacity2(to);
            }
            let line = self.comp.CreateAnimation()?;
            let long = long.as_secs_f32();
            line.AddCubic(0., from, (to - from) / long, 0., 0.)?;
            line.End(f64::from(long), to)?;
            pane.seen.SetOpacity(&line)
        }
    }

    /// Round this control, or round none. One that asks is open and amber.
    pub fn ring(&mut self, plan: Option<Plan>, asks: bool, long: Duration) -> Result<()> {
        if let Some(ring) = self.ring.take() {
            self.fade_pane(&ring._pane, (1., 0.), long)?;
            self.old = Some((ring, Instant::now() + long + Duration::from_millis(40)))
        }
        if let Some(plan) = plan {
            let (look, pose) = match asks {
                true => (self.look.asking(), super::line::OPEN),
                false => (self.look, super::line::CLOSED),
            };
            let pane = self.pane(&plan.at)?;
            let px = plan.paint(&look, pose, plan.at);
            unsafe {
                pane.root.SetContent(&self.picture(&plan.at, &px)?)?;
            }
            self.fade_pane(&pane, (0., 1.), long)?;
            let hwnd = pane.hwnd;
            self.ring = Some(Ring { _pane: pane, hwnd })
        }
        unsafe { self.comp.Commit() }
    }
    /// How long until the ring that was there is gone from the screen.
    pub fn sweeps(&self) -> Option<Duration> {
        let (_, at) = self.old.as_ref()?;
        Some(at.saturating_duration_since(Instant::now()))
    }
    /// Once it is, its window goes.
    pub fn sweep(&mut self) {
        if self.sweeps().is_some_and(|left| left.is_zero()) {
            self.old = None
        }
    }

    /// Set the plate on the line, or take it off. True where it is new and
    /// has yet to be seated and shown.
    pub fn plate(&mut self, image: Option<&Arc<Image>>, display: &Rect) -> Result<bool> {
        let Some(image) = image else {
            self.plate = None;
            return Ok(false);
        };
        let at = (self.plan).plate((image.width as i32, image.height as i32), display);
        if let Some(plate) = &mut self.plate {
            let same = Arc::ptr_eq(&plate.image, image);
            if same && plate.at == at {
                return Ok(false);
            }
            if same {
                plate.at = at;
                let (hwnd, how) = (plate.pane.hwnd, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE);
                unsafe { SetWindowPos(hwnd, None, at.l, at.t, 0, 0, how | SWP_NOREDRAW)? }
                return Ok(false);
            }
        }
        let pane = self.pane(&at)?;
        unsafe {
            pane.root.SetContent(&self.picture(&at, &image.pixels)?)?;
            self.comp.Commit()?
        }
        self.plate = Some(Plate {
            pane,
            at,
            image: image.clone(),
        });
        Ok(true)
    }

    /// Every window of it, the line's own four first.
    pub fn windows(&self) -> impl Iterator<Item = HWND> + '_ {
        let ring = self.ring.iter().map(|r| r.hwnd);
        let plate = self.plate.iter().map(|p| p.pane.hwnd);
        self.sides.iter().map(|p| p.hwnd).chain(ring).chain(plate)
    }
    /// Put the line where the window is now. Only its place changes where it
    /// is as large as before.
    pub fn place(&mut self, plan: Plan, look: Look) -> Result<()> {
        let was = self.plan;
        let size = |p: Plan| (p.at.w(), p.at.h());
        let moved = Plan { at: plan.at, ..was };
        let same = size(was) == size(plan) && moved == plan && look == self.look;
        (self.plan, self.look) = (plan, look);
        if was.at != plan.at {
            for (pane, at) in self.sides.iter().zip(plan.strips()) {
                unsafe {
                    SetWindowPos(
                        pane.hwnd,
                        None,
                        at.l,
                        at.t,
                        at.w(),
                        at.h(),
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOREDRAW,
                    )?
                }
            }
        }
        if same {
            return Ok(());
        }
        self.fill()
    }
    /// Just above `window`, or above everything until that has come forward.
    pub fn seat(&self, window: HWND, lift: bool) {
        unsafe {
            let mut above = GetWindow(window, GW_HWNDPREV).unwrap_or_default();
            while !above.is_invalid() && self.windows().any(|h| h == above) {
                above = GetWindow(above, GW_HWNDPREV).unwrap_or_default()
            }
            let topmost = |h: HWND| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            let top = lift || topmost(window);
            for hwnd in self.windows() {
                if !top && topmost(hwnd) {
                    let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STILL);
                }
                let after = match () {
                    _ if top => HWND_TOPMOST,
                    // The first of all that are not kept on top.
                    _ if above.is_invalid() || topmost(above) => HWND_TOP,
                    _ => above,
                };
                let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, STILL);
            }
        }
    }
    pub fn show(&self, on: bool) {
        for hwnd in self.windows() {
            unsafe {
                let _ = ShowWindow(hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }
    /// Its four windows are there, each where its part of the line is.
    pub fn seen(&self) -> bool {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        self.sides
            .iter()
            .zip(self.plan.strips())
            .all(|(pane, at)| unsafe {
                let (mut is, mut cloaked) = (RECT::default(), 0u32);
                let _ =
                    DwmGetWindowAttribute(pane.hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
                IsWindowVisible(pane.hwnd).as_bool()
                    && cloaked == 0
                    && GetWindowRect(pane.hwnd, &mut is).is_ok()
                    && (is.left, is.top, is.right, is.bottom) == (at.l, at.t, at.r, at.b)
            })
    }
    /// What was asked of the compositor is on the screen.
    pub fn settled(&self) -> bool {
        unsafe {
            self.comp.CheckDeviceState().is_ok_and(|ok| ok.as_bool())
                && self.comp.WaitForCommitCompletion().is_ok()
        }
    }
}
const STILL: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(
    SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0 | SWP_NOREDRAW.0 | SWP_NOOWNERZORDER.0,
);

/// The strip a part is drawn on.
fn side(i: usize) -> usize {
    let p = part(i);
    match (p.across, p.right, p.low) {
        (true, _, false) => 0,
        (true, _, true) => 1,
        (false, false, _) => 2,
        (false, true, _) => 3,
    }
}
/// A form with the lower end of every part in the middle of it: for the
/// colour of the ends that never come to rest.
fn half(plan: &Plan) -> Seen {
    std::array::from_fn(|i| (plan.length(i) / 2., plan.length(i)))
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
