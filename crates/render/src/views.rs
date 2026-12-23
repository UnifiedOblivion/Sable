//! How one view gives way to the next, and words that light in passing.
//!
//! A view is drawn by a closure and never kept, so a change costs the two
//! drawings and nothing between changes. At no moment are both of them there
//! to be read.
use super::board::{soft, unit, Inks};
use super::halftone::threshold;
use super::*;
use std::mem::ManuallyDrop;

/// A cell of the grid that views leave and arrive on, in the canvas's units,
/// and how many of a veil's texels it is wide.
const CELL: f32 = 4.;
const PARTS: usize = 2;

/// How much of a view shows, a texel at a time, with its size in texels.
type Veil = ((usize, usize), ID2D1Bitmap, ID2D1BitmapBrush);

/// The veils of one target. The first is for the view that leaves.
#[derive(Default)]
pub(crate) struct Veils {
    brushes: [Option<Veil>; 2],
    /// Where a view is drawn small, to be seen out of focus.
    dim: Option<((u32, u32), ID2D1BitmapRenderTarget)>,
}

impl Palette {
    /// The change a surface makes, from what the preferences ask for: the
    /// theme's own where they leave it to the theme, and a plain fade in
    /// increased contrast.
    pub fn view_change(&self, asked: ViewChange) -> ViewChange {
        match (asked, self.style) {
            _ if self.contrast => ViewChange::Fade,
            (ViewChange::Theme, InterfaceStyle::Sable) => ViewChange::Morph,
            (ViewChange::Theme, InterfaceStyle::Dither) => ViewChange::Points,
            (ViewChange::Theme, InterfaceStyle::Focus) => ViewChange::Fade,
            (known, _) => known,
        }
    }
}
/// How long a change takes, in seconds. Run `t` evenly over it: the easing is
/// in the drawing.
pub fn view_change_seconds(kind: ViewChange) -> f32 {
    match kind {
        ViewChange::Fade => 0.2,
        ViewChange::Points => 0.42,
        ViewChange::Theme | ViewChange::Morph => 0.36,
    }
}
/// How far a cell has come, from nought where the old view is whole to two
/// where the new one is. At one it is empty.
fn turn(t: f32, across: f32, i: usize, j: usize) -> f32 {
    let late = 0.4 * across + 0.6 * threshold(i, j);
    ((t * 1.7 - late * 0.7) * 2.).clamp(0., 2.)
}

impl Canvas<'_> {
    /// Change from one view to another in the box `area`. `t` runs from
    /// nought to one over `view_change_seconds`. Draw the body of the surface
    /// first, at the shape it has now, and only the content here. Each
    /// closure is given the canvas to draw on and must use that one.
    /// Where motion is reduced, pass one from the start.
    pub fn view_change(
        &self,
        kind: ViewChange,
        area: (f32, f32, f32, f32),
        t: f32,
        old: impl Fn(&Canvas),
        new: impl Fn(&Canvas),
        hue: u32,
        p: Palette,
    ) {
        let t = unit(t);
        if t <= 0. {
            return old(self);
        }
        if t >= 1. || area.2 <= 0. || area.3 <= 0. {
            return new(self);
        }
        match p.view_change(kind) {
            ViewChange::Points => self.scatter(area, t, &old, &new, hue, p),
            ViewChange::Morph | ViewChange::Theme => self.focus(area, t, &old, &new),
            ViewChange::Fade => {
                self.fade(1. - soft(t * 2.), || old(self));
                self.fade(soft(t * 2. - 1.), || new(self))
            }
        }
    }

    /// The old view leaves a mark at a time in the order of the tile, and
    /// the new one arrives the same way behind it.
    fn scatter(
        &self,
        area: (f32, f32, f32, f32),
        t: f32,
        old: &dyn Fn(&Canvas),
        new: &dyn Fn(&Canvas),
        hue: u32,
        p: Palette,
    ) {
        let cell = self.grid(CELL);
        let size = (
            (area.2 / cell).ceil() as usize,
            (area.3 / cell).ceil() as usize,
        );
        let across = |i: usize| i as f32 / size.0.max(2) as f32;
        for (at, view) in [old, new].into_iter().enumerate() {
            let shown = |i: usize, j: usize| {
                let turn = turn(t, across(i), i, j);
                if at == 0 {
                    1. - turn
                } else {
                    turn - 1.
                }
            };
            self.veiled(at, area, size, cell, shown, || view(self))
        }
        // A cell between the two holds a mark of light, one in every four.
        let ink = Inks::of(p, hue);
        if p.style == InterfaceStyle::Dither {
            self.print(area.0, area.1, size, CELL, p.dither.min(1.), |i, j| {
                let from = (turn(t, across(i), i, j) - 1.).abs();
                let light = (1. - from * 1.6).max(0.);
                if light <= 0. || threshold(i, j) > 0.26 {
                    return Tone::NONE;
                }
                Tone::new(light * 0.5, mix(hue, ink.hot, light * 0.5))
            })
        }
    }
    /// Draw through a veil of cells: whole, a single point, or nothing.
    fn veiled(
        &self,
        at: usize,
        (x, y, w, h): (f32, f32, f32, f32),
        (cols, rows): (usize, usize),
        cell: f32,
        shown: impl Fn(usize, usize) -> f32,
        draw: impl FnOnce(),
    ) {
        let (wide, tall) = (cols * PARTS, rows * PARTS);
        let any = {
            let mut press = self.r.press.borrow_mut();
            let mask = &mut press.board;
            mask.clear();
            mask.resize(wide * tall, 0);
            let mut any = false;
            for j in 0..rows {
                for i in 0..cols {
                    let v = shown(i, j);
                    // Less than half of it left is one point of the cell.
                    let parts = match v {
                        _ if v > 0.5 => PARTS,
                        _ if v > 0.02 => 1,
                        _ => continue,
                    };
                    any = true;
                    for n in 0..parts * parts {
                        let (u, v) = (i * PARTS + n % parts, j * PARTS + n / parts);
                        mask[v * wide + u] = u32::MAX
                    }
                }
            }
            any && self.veil(at, (wide, tall), mask).is_some()
        };
        let brush = {
            let res = self.res.borrow();
            let veil = &res.veils.brushes[at];
            veil.as_ref().map(|v| v.2.clone())
        };
        let Some(brush) = brush.filter(|_| any) else {
            return;
        };
        // The grid lies on whole pixels wherever the view has been moved to.
        let m = self.matrix();
        let whole = |v: f32, k: f32, d: f32| ((v * k + d) / self.px).round() * self.px;
        let (kx, ky) = (m.M11.abs().max(1e-3), m.M22.abs().max(1e-3));
        let (left, top) = (
            (whole(x, m.M11, m.M31) - m.M31) / m.M11.max(1e-3),
            (whole(y, m.M22, m.M32) - m.M32) / m.M22.max(1e-3),
        );
        unsafe {
            brush.SetTransform(&Matrix3x2 {
                M11: cell / PARTS as f32 / kx,
                M22: cell / PARTS as f32 / ky,
                M31: left,
                M32: top,
                ..Default::default()
            });
            let ink: ID2D1Brush = brush.into();
            let mut layer = D2D1_LAYER_PARAMETERS {
                contentBounds: rect(x, y, w, h),
                geometricMask: ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.,
                opacityBrush: ManuallyDrop::new(Some(ink)),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.rt.PushLayer(&layer, None);
            draw();
            self.rt.PopLayer();
            ManuallyDrop::drop(&mut layer.opacityBrush)
        }
    }
    /// Put a mask in a kept brush.
    fn veil(&self, at: usize, size: (usize, usize), mask: &[u32]) -> Option<()> {
        let mut res = self.res.borrow_mut();
        let slot = &mut res.veils.brushes[at];
        if slot.as_ref().is_none_or(|v| v.0 != size) {
            let bitmap = self.plate_of(size.0, size.1, DXGI_FORMAT_B8G8R8A8_UNORM, 96.)?;
            let look = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            };
            let brush = unsafe { self.rt.CreateBitmapBrush(&bitmap, Some(&look), None) }.ok()?;
            *slot = Some((size, bitmap, brush))
        }
        let (_, bitmap, _) = slot.as_ref()?;
        unsafe { bitmap.CopyFromMemory(None, mask.as_ptr().cast(), size.0 as u32 * 4) }.ok()
    }

    /// The old view falls out of focus as it goes and the new one comes into
    /// focus as it settles. Where they meet both are too soft to read.
    fn focus(
        &self,
        area: (f32, f32, f32, f32),
        t: f32,
        old: &dyn Fn(&Canvas),
        new: &dyn Fn(&Canvas),
    ) {
        let (x, y, w, h) = area;
        let about = |s: f32, draw: &dyn Fn()| self.stretch(x + w / 2., y + h / 2., s, s, draw);
        let away = Focus::leaving(t);
        about(1. + 0.025 * soft(t * 2.), &|| {
            self.fade(away.sharp, || old(self));
            self.defocused(area, away.blurred, old)
        });
        let here = Focus::arriving(t);
        about(0.965 + 0.035 * soft(t * 1.1), &|| {
            self.defocused(area, here.blurred, new);
            self.fade(here.sharp, || new(self))
        })
    }
    /// Draw a view a third of its size and stretch it back, which is a blur
    /// for a ninth of the cost of drawing it again.
    fn defocused(&self, (x, y, w, h): (f32, f32, f32, f32), alpha: f32, draw: &dyn Fn(&Canvas)) {
        const SMALL: f32 = 3.;
        if alpha <= 0.004 {
            return;
        }
        let size = (
            ((w / self.px / SMALL).ceil() as u32).max(1),
            ((h / self.px / SMALL).ceil() as u32).max(1),
        );
        let px = self.px * SMALL;
        let kept = {
            let res = self.res.borrow();
            let kept = res.veils.dim.as_ref().filter(|d| d.0 == size);
            kept.map(|d| d.1.clone())
        };
        let Some(target) = kept.or_else(|| {
            let made = unsafe {
                self.rt.CreateCompatibleRenderTarget(
                    Some(&D2D_SIZE_F {
                        width: size.0 as f32 * px,
                        height: size.1 as f32 * px,
                    }),
                    Some(&D2D_SIZE_U {
                        width: size.0,
                        height: size.1,
                    }),
                    Some(&props(1.).pixelFormat),
                    D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
                )
            }
            .ok()?;
            self.res.borrow_mut().veils.dim = Some((size, made.clone()));
            Some(made)
        }) else {
            return;
        };
        let Ok(rt) = target.cast::<ID2D1RenderTarget>() else {
            return;
        };
        let small = Canvas {
            r: self.r,
            rt: &rt,
            context: None,
            brush: self.brush.clone(),
            px,
            res: self.res,
            pale: std::cell::Cell::new(self.pale.get()),
            theme: self.theme.clone(),
            bare: Default::default(),
            broken: Default::default(),
        };
        unsafe {
            let opacity = self.brush.GetOpacity();
            self.brush.SetOpacity(1.);
            rt.BeginDraw();
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.Clear(Some(&color(0, 0.)));
            small.transform(-x, -y, 1.);
            draw(&small);
            let drawn = rt.EndDraw(None, None).is_ok();
            self.brush.SetOpacity(opacity);
            let Some(bitmap) = target.GetBitmap().ok().filter(|_| drawn) else {
                return;
            };
            self.rt.DrawBitmap(
                &bitmap,
                Some(&rect(x, y, size.0 as f32 * px, size.1 as f32 * px)),
                alpha * opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        }
    }

    /// A word for work in progress whose letters light in passing, from (x,
    /// y) like `text`. Pass seconds of the caller's own time, or none for a
    /// word at rest. The word is readable at every moment: only its light
    /// changes. In Dither whole letters light, elsewhere a soft band passes.
    pub fn passing_text(
        &self,
        t: &str,
        (x, y): (f32, f32),
        w: f32,
        (size, weight): (f32, u8),
        phase: Option<f32>,
        hue: u32,
        p: Palette,
    ) {
        let _own = self.pale_scope(false);
        let (ink, rest) = (p.ink(), quiet(p));
        let Some(layout) = self.r.layout(t, w, size, weight, 0, 1) else {
            return;
        };
        let draw = |brush: &ID2D1Brush| unsafe {
            let at = pt(x, y - size * 0.9);
            let clip = D2D1_DRAW_TEXT_OPTIONS_CLIP;
            self.rt.DrawTextLayout(at, &layout, brush, clip)
        };
        let Some(phase) = phase.filter(|_| !p.contrast) else {
            return draw(self.ink(mix(rest, ink, 0.7), 1.));
        };
        let long = self.measure(t, size, weight).min(w);
        let band = size * 3.2;
        // The light is past the end for a while before it comes again.
        let run = (phase * 0.62).fract() * (long + band * 3.4) - band * 1.2;
        let Inks { hot, .. } = Inks::of(p, hue);
        let lit = match p.style {
            InterfaceStyle::Focus => ink,
            _ => mix(ink, hot, 0.5),
        };
        if p.style != InterfaceStyle::Dither {
            let edge = if p.focus { rest } else { mix(rest, hue, 0.5) };
            let stops = [
                (0., rest, 1.),
                (0.3, edge, 1.),
                (0.56, lit, 1.),
                (0.7, lit, 1.),
                (1., rest, 1.),
            ];
            let from = x + run - band;
            if let Some(brush) = self.linear_brush((from, y), (from + band * 1.7, y), &stops, 1.) {
                draw(&brush)
            }
            return;
        }
        // Letters of one light are drawn together.
        let level = |at: f32| {
            let behind = (run - at) / band;
            let near = if behind < 0. {
                1. + behind * 4.
            } else {
                1. - behind
            };
            (near.clamp(0., 1.) * 4.).round() / 4.
        };
        let (mut from, mut light, mut at) = (0., -1., 0u32);
        let flush = |from: f32, to: f32, light: f32| {
            if light >= 0. && to > from {
                let color = mix(mix(rest, hue, (light * 2.).min(1.) * 0.4), lit, light);
                self.clip(x + from, y - size, to - from, size * 2., || {
                    draw(self.ink(color, 1.))
                })
            }
        };
        for sign in t.chars() {
            let left = self.letter_edge(&layout, at);
            let own = level(left);
            if own != light {
                flush(from, left, light);
                (from, light) = (left, own)
            }
            at += sign.len_utf16() as u32
        }
        flush(from, w, light)
    }
    /// Where the letter at `at` begins, on a whole pixel.
    fn letter_edge(&self, layout: &IDWriteTextLayout, at: u32) -> f32 {
        let mut x = 0.;
        unsafe {
            let hit = &mut Default::default();
            let _ = layout.HitTestTextPosition(at, false, &mut x, &mut 0., hit);
        }
        self.snap(x)
    }
}
/// Ink for words that stand back, at 4.5:1 on every sheet.
fn quiet(p: Palette) -> u32 {
    if p.light {
        flip(p.secondary_ink())
    } else {
        p.secondary_ink()
    }
}
/// How strong the sharp and the blurred drawing of a view are.
struct Focus {
    sharp: f32,
    blurred: f32,
}
impl Focus {
    fn leaving(t: f32) -> Self {
        Self {
            sharp: 1. - soft(t / 0.24),
            blurred: soft(t / 0.16) * (1. - soft((t - 0.12) / 0.34)),
        }
    }
    fn arriving(t: f32) -> Self {
        let sharp = soft((t - 0.5) / 0.42);
        Self {
            sharp,
            blurred: soft((t - 0.32) / 0.3) * (1. - sharp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AREA: (f32, f32, f32, f32) = (4., 4., 152., 40.);
    fn skin(style: InterfaceStyle) -> Palette {
        Palette {
            style,
            dither: f32::from(u8::from(style == InterfaceStyle::Dither)) * 0.6,
            focus: style == InterfaceStyle::Focus,
            ..Palette::solid(0, 0)
        }
    }
    fn frame(r: &Renderer, kind: ViewChange, t: f32) -> Image {
        let word = |c: &Canvas, t: &str| c.text(t, 8., 24., 150., 18., 1, WHITE);
        r.snapshot(160., 48., 1., |c| {
            c.view_change(
                kind,
                AREA,
                t,
                |c| word(c, "Old view"),
                |c| word(c, "New one"),
                VIOLET,
                skin(InterfaceStyle::Dither),
            )
        })
        .unwrap()
    }
    #[test]
    fn a_change_ends_as_the_views_themselves() {
        let (r, _) = headless(8, 8).unwrap();
        for kind in [ViewChange::Morph, ViewChange::Points, ViewChange::Fade] {
            let (old, new) = (frame(&r, kind, 0.), frame(&r, kind, 1.));
            assert_ne!(old.pixels, new.pixels);
            let half = frame(&r, kind, 0.5);
            assert!(half.pixels != old.pixels && half.pixels != new.pixels);
            // Close to an end it is all but that view.
            let far = |a: &Image, b: &Image| {
                let pairs = a.pixels.iter().zip(&b.pixels);
                pairs.map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>()
            };
            let near = frame(&r, kind, 0.995);
            assert!(far(&near, &new) * 12 < far(&old, &new), "{kind:?}")
        }
    }
    /// No moment shows two views to read: in focus one is gone before the
    /// other is sharp, and in points no cell holds both.
    #[test]
    fn two_views_are_never_read_at_once() {
        for n in 0..=100 {
            let t = n as f32 / 100.;
            let (old, new) = (Focus::leaving(t), Focus::arriving(t));
            assert!(old.sharp.min(new.sharp) <= 0., "{t}");
            assert!(old.blurred.min(new.blurred) < 0.3, "{t}");
            for i in 0..8 {
                for j in 0..8 {
                    let turn = turn(t, i as f32 / 8., i, j);
                    assert!((1. - turn).max(0.).min((turn - 1.).max(0.)) <= 0.)
                }
            }
        }
        // Every cell starts whole in the old view and ends whole in the new.
        for i in 0..8 {
            for j in 0..8 {
                assert_eq!(turn(0., i as f32 / 8., i, j), 0.);
                assert_eq!(turn(1., i as f32 / 8., i, j), 2.)
            }
        }
    }
    #[test]
    fn the_theme_picks_its_own_change() {
        let own = |style| skin(style).view_change(ViewChange::Theme);
        assert_eq!(own(InterfaceStyle::Sable), ViewChange::Morph);
        assert_eq!(own(InterfaceStyle::Dither), ViewChange::Points);
        assert_eq!(own(InterfaceStyle::Focus), ViewChange::Fade);
        let p = skin(InterfaceStyle::Sable);
        assert_eq!(p.view_change(ViewChange::Points), ViewChange::Points);
        let firm = p.contrasted(true);
        assert_eq!(firm.view_change(ViewChange::Points), ViewChange::Fade);
    }
    /// The word keeps its shape while the light passes: every frame has its
    /// ink in the same places, to a share of a pixel of smoothing, and none
    /// of it falls below reading.
    #[test]
    fn a_passing_light_leaves_the_word_whole() {
        let (r, _) = headless(8, 8).unwrap();
        for style in [
            InterfaceStyle::Sable,
            InterfaceStyle::Dither,
            InterfaceStyle::Focus,
        ] {
            let draw = |phase| {
                r.snapshot(100., 30., 1., |c| {
                    let look = (16., 1);
                    c.passing_text("Thinking", (4., 15.), 90., look, phase, VIOLET, skin(style))
                })
                .unwrap()
            };
            let still = draw(None);
            let mut seen = 0;
            for n in 0..12 {
                let frame = draw(Some(n as f32 * 0.13));
                let ink = frame.pixels.iter().zip(&still.pixels).skip(3).step_by(4);
                assert!(
                    ink.clone().all(|(a, b)| a.abs_diff(*b) < 60),
                    "{style:?} {n}"
                );
                seen += usize::from(frame.pixels != still.pixels);
                for p in frame
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] > 250)
                {
                    assert!(p[0].max(p[1]).max(p[2]) > 140, "{style:?} {p:?}")
                }
            }
            assert!(seen > 6, "{style:?}")
        }
    }
}
