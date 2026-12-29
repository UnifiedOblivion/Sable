#![allow(clippy::too_many_arguments)]
mod bitmap;
mod board;
pub mod chain;
mod clocks;
mod effects;
mod field;
mod fit;
mod framed;
mod gauges;
mod grains;
mod ground;
mod halftone;
mod lines;
mod lozenge;
mod matrix;
mod menus;
mod page;
mod print;
mod reach;
mod shadow;
mod signals;
mod skies;
mod sphere;
mod stamps;
mod theme;
mod views;
pub use clocks::Dial;
pub use field::{LightField, RIPPLE};
pub use gauges::RingGauge;
pub use grains::{GrainRing, SLICES};
pub use halftone::{PatternScope, Tone};
pub use lines::{Cut, Line};
pub use lozenge::Lozenge;
pub use matrix::Scatter;
pub use menus::{rose, MenuInk, MENU_CARD, MENU_INSET, MENU_MARK};
pub use signals::{Signal, SignalStyle};
pub use skies::STILL;
pub use sphere::{Sphere, SphereState};
pub use theme::reading;
pub use views::view_change_seconds;
pub mod icons;
pub use icons::{clip_width, Brand, Glyph, Manner, Mark, Moving, World, REST_BANDS};
pub use platform_win::accent;
pub use platform_win::agents::{
    Child as AgentChild, Session as AgentSession, Status as AgentStatus,
};
pub use platform_win::contrast::ContrastTheme;
pub use platform_win::icons::Image;
pub use platform_win::storage::{ItemKind, SpacerStyle, MAX_PINS};
mod gpu;
pub use bitmap::*;
pub use effects::{concentric, mix, wall_depth, ClipScope};
pub use gpu::*;
pub use print::{Shine, Strip};
use std::{cell::RefCell, collections::HashMap, time::Duration};
use windows::{
    core::{w, Interface, Result, BOOL, HSTRING, PCWSTR},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::*,
        Imaging::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

pub mod avatar;
pub use platform_win::preferences::*;
pub use platform_win::widgets::WidgetKind;
/// Short, tabular minutes and seconds without allocating a String while drawing.
pub struct Timecode([u8; 12], usize);
impl Timecode {
    pub fn new(seconds: u32) -> Self {
        let mut buf = *b"000000000:00";
        buf[11] += (seconds % 10) as u8;
        buf[10] += (seconds % 60 / 10) as u8;
        let mut m = seconds / 60;
        let mut start = 9;
        loop {
            start -= 1;
            buf[start] += (m % 10) as u8;
            m /= 10;
            if m == 0 {
                break;
            }
        }
        Self(buf, start)
    }
}
impl std::ops::Deref for Timecode {
    type Target = str;
    fn deref(&self) -> &str {
        std::str::from_utf8(&self.0[self.1..]).unwrap()
    }
}
static CORNERS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Choose how round controls are drawn from here on, on every surface.
pub fn set_corners(style: CornerStyle) {
    CORNERS.store(style as u8, std::sync::atomic::Ordering::Relaxed)
}
/// The corner style controls are drawn in.
pub fn corners() -> CornerStyle {
    CornerStyle::ALL[CORNERS.load(std::sync::atomic::Ordering::Relaxed) as usize % 3]
}
pub const PEARL: u32 = 0xf0f0f3;
pub const INK: u32 = 0x09090b;
pub const POPUP: Palette = Palette::solid(0x151515, 0x090909);
/// What one surface is drawn with: its fill, and how its edge is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Lower fill of a solid. A glass repeats its tint here.
    pub base: u32,
    /// Upper fill.
    pub raised: u32,
    /// Opacity of the fill. Under one only on glass.
    pub alpha: f32,
    pub glass: bool,
    /// A pale sheet. Content on it is drawn in dark ink.
    pub light: bool,
    /// Rim light at the top and foot of the outline, sheen included.
    pub rim: (f32, f32),
    pub specular: f32,
    pub frost: f32,
    pub glass_lens: f32,
    /// How far the rim of a glass splits its light into colour. Nought on a
    /// solid and in increased contrast.
    pub dispersion: f32,
    /// Where the light on a glass leans, -1 at the left to 1 at the right.
    /// Nought is the light at rest, upper left. A surface moves it with a
    /// spring while the pointer is over it.
    pub lean: f32,
    /// The mark a dithered light is printed with.
    pub pattern: DitherPattern,
    /// How much of the accent the sheet takes once `accented` is called.
    pub tint: f32,
    /// Strength of the cast shadow. One is the shadow as designed.
    pub shadow: f32,
    /// Increased contrast: a firm keyline around the sheet.
    pub contrast: bool,
    /// Focus uses quieter controls and the material's own edge on solids.
    pub focus: bool,
    /// The world this surface is drawn in. Every primitive with a drawing
    /// for each style asks here. Focus kept off the desktop reads as Sable.
    pub style: InterfaceStyle,
    /// How to draw Sable tools when no application or provider artwork is used.
    pub widget_icons: FocusIcons,
    pub widget_accent: u32,
    /// Dot intensity after interface style and contrast have been applied.
    pub dither: f32,
    /// How the compositor dims the desktop under a dark glass where it is
    /// bright: cap and fall. See `Material::dim`. Left alone on any other.
    pub dim: [f32; 2],
    /// What the compositor does to the brightness of the desktop under a
    /// pale glass before the tint: amplitude, exponent, offset. See
    /// `Material::tone`. Left alone on any other.
    pub tone: [f32; 3],
    /// How far the body of a glass deepens below its upper edge: fully on
    /// Dark Liquid Glass, by a breath on Liquid Glass, whose middle stays
    /// clear, and nought on any other sheet. It only darkens, so ink gains
    /// by it.
    pub smoke: f32,
}
/// What a glass has behind it.
#[derive(Clone, Copy, PartialEq)]
enum Behind {
    /// The desktop, blurred and toned by the compositor.
    Toned,
    /// The desktop, blurred only. The tint carries the ink alone.
    Plain,
    /// No compositor at all.
    Nothing,
}
impl Behind {
    fn of(backed: bool) -> Self {
        if backed {
            Self::Toned
        } else {
            Self::Nothing
        }
    }
}
const UNTONED: [f32; 3] = [1., 1., 0.];
const UNDIMMED: [f32; 2] = [1., 0.];
impl Palette {
    pub const fn solid(raised: u32, base: u32) -> Self {
        Self {
            base,
            raised,
            alpha: 1.,
            glass: false,
            light: false,
            rim: (0.3, 0.1),
            specular: 0.,
            frost: 0.,
            glass_lens: 0.,
            dispersion: 0.,
            lean: 0.,
            pattern: DitherPattern::Dots,
            tint: 0.,
            shadow: 1.,
            contrast: false,
            focus: false,
            style: InterfaceStyle::Sable,
            widget_icons: FocusIcons::Color,
            widget_accent: VIOLET,
            dither: 0.,
            dim: UNDIMMED,
            tone: UNTONED,
            smoke: 0.,
        }
    }
    /// A colour of the desktop as the compositor leaves it under this sheet,
    /// before the tint goes over it.
    pub fn seen(&self, desktop: u32) -> u32 {
        accent::toned(accent::dimmed(desktop, self.dim), self.tone)
    }
    /// The palette of a surface's look. `backed` says the compositor is
    /// blurring the desktop behind the window. Without it a glass thickens,
    /// so its ink still reads over whatever shows through.
    pub fn of(look: Look, backed: bool) -> Self {
        Self::from_spec(look, Behind::of(backed), look.material.spec())
    }
    pub fn for_preferences(look: Look, backed: bool, prefs: &Preferences, live: u32) -> Self {
        Self::behind(look, Behind::of(backed), prefs, live)
    }
    /// The palette where the compositor shows the desktop but will not tone
    /// it: a glass keeps the tint that carries its ink alone.
    pub fn untoned(look: Look, prefs: &Preferences, live: u32) -> Self {
        Self::behind(look, Behind::Plain, prefs, live)
    }
    fn behind(look: Look, behind: Behind, prefs: &Preferences, live: u32) -> Self {
        let mut palette = Self::from_spec(look, behind, prefs.material_spec(look.material));
        palette.focus = prefs.desktop_focus();
        palette.style = match prefs.interface_style {
            InterfaceStyle::Focus if !palette.focus => InterfaceStyle::Sable,
            style => style,
        };
        palette.widget_icons = prefs.widget_finish();
        palette.widget_accent = live;
        palette.dither = prefs.dither();
        palette.glass_lens = if prefs.increase_contrast || !palette.glass {
            0.
        } else {
            prefs.glass_lens
        };
        palette.dispersion = if prefs.increase_contrast || !palette.glass {
            0.
        } else {
            prefs.glass_dispersion
        };
        palette.pattern = prefs.print_pattern;
        palette
            .accented(live, behind)
            .contrasted(prefs.increase_contrast)
    }
    fn from_spec(look: Look, behind: Behind, spec: MaterialSpec) -> Self {
        let sheen = look.sheen();
        let alpha = look.tint_alpha();
        let mut palette = Self {
            base: spec.bottom,
            raised: spec.top,
            alpha: match behind {
                _ if !spec.glass => alpha,
                Behind::Toned => alpha,
                Behind::Plain => look.plain_alpha(),
                Behind::Nothing => alpha.max(0.9),
            },
            dim: if spec.glass && behind == Behind::Toned {
                look.dim()
            } else {
                UNDIMMED
            },
            tone: if spec.glass && behind == Behind::Toned {
                look.tone()
            } else {
                UNTONED
            },
            glass: spec.glass,
            light: spec.light,
            rim: ((spec.rim.0 * sheen).min(1.), (spec.rim.1 * sheen).min(1.)),
            specular: spec.specular * sheen.min(1.5),
            frost: look.frost,
            glass_lens: if spec.glass { DEFAULT_GLASS_LENS } else { 0. },
            dispersion: 0.,
            lean: 0.,
            pattern: DitherPattern::Dots,
            tint: look.accent_tint,
            shadow: look.shadow(),
            contrast: false,
            focus: false,
            style: InterfaceStyle::Sable,
            widget_icons: FocusIcons::Color,
            widget_accent: VIOLET,
            dither: 0.,
            // The clearest setting keeps half of it.
            smoke: match look.material {
                Material::DarkLiquidGlass => (alpha / 0.3).clamp(0.5, 1.),
                Material::LiquidGlass => 0.1,
                _ => 0.,
            },
        };
        // A Focus tone recolours the tint. The glass still keeps the
        // promise its material makes in its own colour. Every glass makes
        // it where the compositor has its say.
        if spec.glass && palette.reads(look.material.spec().top) {
            palette.carry(spec.top, behind)
        }
        palette
    }
    /// The ink clears 4.5:1 where a tint of `colour` covers the desktop
    /// that is hardest on it, as the compositor leaves that desktop.
    fn reads(&self, colour: u32) -> bool {
        use platform_win::accent::{contrast, over};
        let worst = self.seen(if self.light { 0x000000 } else { 0xffffff });
        contrast(self.ink(), over(colour, worst, self.alpha as f64)) >= 4.5
    }
    /// Make a tint of `colour` readable. Where the compositor tones the
    /// desktop it narrows that further and the tint stays as thin as it
    /// was. Elsewhere the tint thickens.
    fn carry(&mut self, colour: u32, behind: Behind) {
        while !self.reads(colour) {
            let [amplitude, _, offset] = &mut self.tone;
            let [cap, _] = &mut self.dim;
            if behind == Behind::Toned && self.light && *offset < 1. {
                *offset = (*offset + 0.01).min(1.);
                *amplitude = amplitude.min(1. - *offset)
            } else if behind == Behind::Toned && !self.light && *cap > 0. {
                *cap = (*cap - 0.01).max(0.)
            } else if self.alpha < 0.94 {
                self.alpha += 0.01
            } else {
                break;
            }
        }
    }
    /// Carry the accent in the sheet, by the look's accent tint. A solid
    /// takes a little in its fill. A glass takes more, and its ink still
    /// clears 4.5:1 over any desktop.
    fn accented(mut self, accent: u32, behind: Behind) -> Self {
        let t = self.tint.clamp(0., 1.);
        // Give subtle tints more travel without limiting the strongest tint.
        let t = if self.light { t } else { t * t };
        if t <= 0. {
            return self;
        }
        if !self.glass {
            self.raised = mix(self.raised, accent, t * 0.16);
            self.base = mix(self.base, accent, t * 0.1);
            return self;
        }
        let colour = mix(self.raised, accent, t * if self.light { 0.2 } else { 0.34 });
        // The promise is kept by the glasses that make it: those whose own
        // tint already carries their ink over the worst backdrop.
        if self.reads(self.raised) {
            self.carry(colour, behind)
        }
        self.raised = colour;
        self.base = colour;
        self
    }
    /// Increased contrast: a glass shows less of the desktop and every
    /// sheet gains a keyline.
    pub fn contrasted(mut self, on: bool) -> Self {
        if on {
            self.contrast = true;
            if self.glass {
                self.alpha = self.alpha.max(0.84)
            }
        }
        self
    }
    /// Small secondary labels sit over the selection in Search and menus.
    /// Add a local reading tint to smoked glass without dimming the Dock.
    pub fn reading_surface(mut self) -> Self {
        if self.glass && !self.light {
            self.alpha += (1. - self.alpha) * 0.54;
        }
        self
    }
    /// Neutral reference ink. The canvas flips it on light sheets.
    pub fn secondary_ink(self) -> u32 {
        if self.glass || self.contrast {
            0xdcdce4
        } else {
            DIM
        }
    }
    /// A menu or card floats above the surface it came from. A solid one is
    /// a shade lighter, so it reads as nearer. Glass is already distinct.
    pub fn lifted(mut self) -> Self {
        if !self.glass {
            self.base = mix(self.base, WHITE, 0.045);
            self.raised = mix(self.raised, WHITE, 0.03)
        }
        self
    }
    /// Text colour on this surface.
    pub fn ink(self) -> u32 {
        if self.light {
            0x0a0a0d
        } else {
            WHITE
        }
    }
}
/// The outline of a surface in its window, for the glass behind it.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    Round {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    },
    Path {
        x: f32,
        y: f32,
        path: Vec<Path>,
    },
}
impl Outline {
    /// Left, top, width and height of the box the outline fills.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        match self {
            Self::Round { x, y, w, h, .. } => (*x, *y, *w, *h),
            Self::Path { x, y, path } => {
                let (mut l, mut t, mut r, mut b) = (*x, *y, *x, *y);
                let mut add = |x: f32, y: f32| {
                    l = l.min(x);
                    r = r.max(x);
                    t = t.min(y);
                    b = b.max(y)
                };
                for p in path {
                    match *p {
                        Path::Move(x, y) | Path::Line(x, y) => add(x, y),
                        // The end point. A control point may lie outside.
                        Path::Curve(_, _, _, _, x, y) => add(x, y),
                    }
                }
                (l, t, r - l, b - t)
            }
        }
    }
}
/// Add to a text weight for figures of one width: a clock, a count or a
/// percentage then holds still while it changes. `1 | TABULAR`.
pub const TABULAR: u8 = 4;
pub const VIOLET: u32 = 0x8b7af0;
pub const LIGHT: u32 = 0xd5d5dc;
pub const WHITE: u32 = 0xf4f4f6;
pub const DIM: u32 = 0xa6a6ae;
/// Keep the field on one line even for a long pasted path.
pub const INPUT_WIDTH: f32 = 4_194_304.;

/// A measured, unabridged paragraph. Paging and painting use the same
/// DirectWrite layout, including fallback fonts and long unbroken words.
pub struct Paragraph {
    layout: IDWriteTextLayout,
    pub lines: usize,
}
impl Paragraph {
    pub const STEP: f32 = 18.;
    pub fn new(r: &Renderer, text: &str, width: f32) -> Option<Self> {
        let format = r.format(13., 0).ok()?;
        let height = (text.encode_utf16().count() + 1) as f32 * Self::STEP;
        with_utf16(text, |wide| unsafe {
            let layout = r
                .write
                .CreateTextLayout(wide, &format, width, height)
                .ok()?;
            layout.SetTrimming(&DWRITE_TRIMMING::default(), None).ok()?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
            layout
                .SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)
                .ok()?;
            layout
                .SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, Self::STEP, 14.)
                .ok()?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            (metrics.width <= width + 0.5 && metrics.height <= height && metrics.lineCount > 0)
                .then_some(Self {
                    layout,
                    lines: metrics.lineCount as usize,
                })
        })
    }
    pub fn draw(&self, c: &Canvas, x: f32, y: f32, first: usize) {
        unsafe {
            c.rt.DrawTextLayout(
                pt(x, y - first as f32 * Self::STEP),
                &self.layout,
                c.words(WHITE),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            )
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum GpuPolicy {
    ImmediateRelease,
    Keepalive(Duration),
}
/// How much a surface may move. Make it once from the preferences and hand it
/// to whatever steps itself, so no caller has to know what each level means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Full,
    /// No bounce, and lights step thirty times a second.
    Balanced,
    /// Everything is seated at once and nothing runs.
    Reduced,
}
impl Motion {
    /// `reduce` is `Preferences::effective_motion_reduction`, which knows
    /// what Windows asks for.
    pub fn of(prefs: &Preferences, reduce: bool) -> Self {
        match (reduce, prefs.balanced_motion) {
            (true, _) => Self::Reduced,
            (_, true) => Self::Balanced,
            _ => Self::Full,
        }
    }
    /// The phase to hand a primitive after `seconds` of its own time: none
    /// when nothing may move. Equal phases draw equal pictures, so a caller
    /// can skip a frame whose phase has not changed.
    pub fn phase(self, seconds: f32) -> Option<f32> {
        match self {
            Self::Full => Some(seconds),
            Self::Balanced => Some((seconds * 30.).floor() / 30.),
            Self::Reduced => None,
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}
impl Spring {
    pub fn new(x: f32) -> Self {
        Self { x, v: 0. }
    }
    // Store normalized time in v so reversing a fade preserves its exact position.
    pub fn fade(&mut self, on: bool, enter: f32, exit: f32, dt: f32, reduce: bool) -> bool {
        let end = if on { 1. } else { 0. };
        if self.x == 1. {
            self.v = 1.;
        }
        self.v = if reduce {
            end
        } else {
            (self.v + if on { dt / enter } else { -dt / exit }).clamp(0., 1.)
        };
        self.x = self.v * self.v * (3. - 2. * self.v);
        self.v != end
    }
    /// Underdamped follow with the exact solution, stable at any `dt`.
    /// `zeta` below one gives a small liquid overshoot before settling.
    pub fn sway(&mut self, target: f32, w: f32, zeta: f32, dt: f32, reduced: bool) -> bool {
        let zeta = zeta.clamp(0.05, 0.999);
        let d = self.x - target;
        let wd = w * (1. - zeta * zeta).sqrt();
        let b = (self.v + zeta * w * d) / wd;
        let e = (-zeta * w * dt).exp();
        let (s, c) = (wd * dt).sin_cos();
        self.x = target + e * (d * c + b * s);
        self.v = e * ((b * wd - zeta * w * d) * c - (d * wd + zeta * w * b) * s);
        if reduced || ((self.x - target).abs() < 0.002 && self.v.abs() < 0.1) {
            *self = Self::new(target);
            false
        } else {
            true
        }
    }
    pub fn step(&mut self, target: f32, w: f32, dt: f32, reduced: bool) -> bool {
        let d = self.x - target;
        let b = self.v + w * d;
        let e = (-w * dt).exp();
        self.x = target + (d + b * dt) * e;
        self.v = (self.v - w * b * dt) * e;
        if reduced || ((self.x - target).abs() < 0.002 && self.v.abs() < 0.1) {
            *self = Self::new(target);
            false
        } else {
            true
        }
    }
}
pub struct Spring2D(pub Spring, pub Spring);
#[test]
fn settle() {
    for hz in [120, 240] {
        let mut s = Spring::default();
        let mut n = 0;
        while s.step(1., 65., 1. / hz as f32, false) {
            assert!(s.x <= 1.);
            n += 1;
            assert!(n < 100)
        }
        assert!((0.12..=0.15).contains(&(n as f32 / hz as f32)));
        assert!(!s.step(0., 10., 0., true));
        assert_eq!(s.x, 0.);
    }
}

#[test]
fn matched_text_stays_legible_on_light_and_dark_sheets() {
    let (renderer, _) = headless(240, 72).unwrap();
    for light in [true, false] {
        let image = renderer
            .snapshot(120., 36., 2., |c| {
                c.fill(
                    0.,
                    0.,
                    120.,
                    36.,
                    0.,
                    if light { 0xf5f5fc } else { 0x111118 },
                    1.,
                );
                // The matched letters are seen in the colour they are given,
                // so on a pale sheet that is one with ink in it.
                let mark = mix(if light { INK } else { WHITE }, VIOLET, 0.39);
                c.inked(light, || {
                    c.label("Display", 8., 18., 102., 17., 1, WHITE, "display", mark)
                });
            })
            .unwrap();
        let count = image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| {
                let luma =
                    (u32::from(pixel[2]) * 21 + u32::from(pixel[1]) * 72 + u32::from(pixel[0]) * 7)
                        / 100;
                if light {
                    luma < 99
                } else {
                    luma > 166
                }
            })
            .count();
        assert!(
            count > 130,
            "only {count} contrasting match pixels on light={light}"
        );
    }
}

/// Cost of each drawing primitive on the CPU surface. Run with
/// `cargo test -p render --release -- --ignored --nocapture primitives`.
#[test]
#[ignore]
fn primitives() {
    let (r, bounds) = headless(500, 266).unwrap();
    let mut cache = None;
    let p = Palette::solid(0x17171b, 0x0f0f12);
    let curve: Vec<Path> = (0..28)
        .map(|i| {
            let x = i as f32 * 7.;
            Path::Curve(x + 2., 10., x + 5., -10., x + 7., 0.)
        })
        .collect();
    type Case<'a> = (&'a str, &'a dyn Fn(&Canvas));
    let cases: [Case; 12] = [
        ("empty", &|_| {}),
        ("fill", &|c| c.fill(40., 40., 120., 30., 8., WHITE, 0.5)),
        ("ring", &|c| c.ring(40., 40., 120., 30., 8., WHITE, 0.5, 1.)),
        ("glow small", &|c| c.glow(100., 100., 16., 16., VIOLET, 0.5)),
        ("glow large", &|c| {
            c.glow(250., 100., 120., 100., VIOLET, 0.5)
        }),
        ("linear", &|c| {
            c.linear(
                40.,
                40.,
                120.,
                30.,
                8.,
                false,
                &[(0., WHITE, 0.5), (1., WHITE, 0.)],
            )
        }),
        ("shadow", &|c| c.shadow(40., 40., 120., 60., 8., 12.)),
        ("surface", &|c| c.surface(40., 40., 400., 200., 12., p)),
        ("text", &|c| {
            c.text("Listening", 40., 40., 137., 13., 1, WHITE)
        }),
        ("stroke path", &|c| {
            c.stroke(0., 60., &curve, WHITE, 1., 1.2)
        }),
        ("fill path", &|c| c.shape(0., 60., &curve, WHITE, 0.5, 0.)),
        ("glyph", &|c| c.glyph(Glyph::Gear, 40., 40., 18., WHITE)),
    ];
    for (name, draw) in cases {
        let mut best = f64::MAX;
        for _ in 0..40 {
            let t = std::time::Instant::now();
            r.frame(&mut cache, bounds, 1., |c| {
                for _ in 0..50 {
                    draw(c)
                }
            })
            .unwrap();
            best = best.min(t.elapsed().as_secs_f64() * 1e6);
        }
        println!("{name}: {:.1} us per 50", best);
    }
}

/// Swap the ends of a near-grey colour: pale ink becomes dark ink and a dark
/// well becomes a pale one, each keeping its slight tint. Colours with a hue
/// and the inks shadows are cast in pass through.
pub fn flip(n: u32) -> u32 {
    let ch = [n >> 16 & 255, n >> 8 & 255, n & 255];
    let (hi, lo) = (ch[0].max(ch[1]).max(ch[2]), ch[0].min(ch[1]).min(ch[2]));
    if hi - lo > 26 || matches!(n, 0 | 0x010106 | 0x010107) {
        return n;
    }
    let shift = 255 - (hi + lo) as i32;
    let v = |c: u32| (c as i32 + shift).clamp(0, 255) as u32;
    v(ch[0]) << 16 | v(ch[1]) << 8 | v(ch[2])
}
#[test]
fn menu_texture_follows_style_and_contrast() {
    let mut prefs = Preferences {
        interface_style: InterfaceStyle::Dither,
        dither_strength: 0.65,
        ..Default::default()
    };
    let dots = |p: &Preferences| {
        Palette::for_preferences(p.look(SurfaceId::Popups), true, p, VIOLET)
            .lifted()
            .reading_surface()
            .dither
    };
    assert_eq!(dots(&prefs), 0.65);
    prefs.increase_contrast = true;
    assert_eq!(dots(&prefs), 0.);
    prefs.increase_contrast = false;
    prefs.interface_style = InterfaceStyle::Focus;
    assert_eq!(dots(&prefs), 0.);
}
#[test]
fn lens_depth_is_limited_to_glass_without_increased_contrast() {
    let mut prefs = Preferences {
        glass_lens: 0.91,
        ..Default::default()
    };
    for &material in Material::ALL {
        let look = Look {
            material,
            ..Default::default()
        };
        for contrast in [false, true] {
            prefs.increase_contrast = contrast;
            let palette = Palette::for_preferences(look, true, &prefs, VIOLET);
            assert_eq!(
                palette.glass_lens,
                if palette.glass && !contrast { 0.91 } else { 0. }
            );
        }
    }
}
#[test]
fn focus_preserves_original_finishes_and_glass_legibility() {
    use platform_win::accent::{contrast, over};
    for &material in Material::ALL {
        let look = Look {
            material,
            glass_intensity: 1.,
            frost: 0.,
            ..Default::default()
        };
        // Where nothing tones the desktop a glass carries no tone, and one
        // that promises to read keeps a tint thick enough to do it alone.
        let plain = Palette::untoned(look, &Preferences::default(), VIOLET);
        assert_eq!(plain.tone, UNTONED);
        assert_eq!(plain.alpha, look.plain_alpha());
        assert_eq!(Palette::of(look, false).tone, UNTONED);
        for &focus_tone in FocusTone::ALL {
            for &focus_edges in FocusEdges::ALL {
                let mut prefs = Preferences {
                    focus_tone,
                    focus_edges,
                    ..Default::default()
                };
                let palette =
                    |prefs: &Preferences| Palette::for_preferences(look, true, prefs, VIOLET);
                // Dither adds texture without changing the underlying finish.
                let mut expected = Palette::of(look, true);
                expected.dither = prefs.dither();
                expected.style = prefs.interface_style;
                // The colour in a glass rim is a preference of its own.
                if expected.glass {
                    expected.dispersion = prefs.glass_dispersion
                }
                assert_eq!(palette(&prefs), expected);
                prefs.interface_style = InterfaceStyle::Focus;
                let p = palette(&prefs);
                if material.is_glass() {
                    let backdrop = if p.light { 0 } else { 0xffffff };
                    for tint in [0, VIOLET, 0xffffff] {
                        let accented = Look {
                            accent_tint: 1.,
                            ..look
                        };
                        let tinted = Palette::for_preferences(accented, true, &prefs, tint);
                        // The accent narrows what shows through and leaves
                        // the tint as thin as the sliders set it.
                        assert_eq!(tinted.alpha, look.tint_alpha());
                        // The clear glass makes its promise where the
                        // compositor dims the desktop for it.
                        let alone = (material != Material::LiquidGlass)
                            .then(|| Palette::untoned(accented, &prefs, tint));
                        for tinted in std::iter::once(tinted).chain(alone) {
                            let seen = tinted.seen(backdrop);
                            let paint = over(tinted.raised, seen, tinted.alpha as f64);
                            assert!(
                                contrast(tinted.ink(), paint) >= 4.5,
                                "{focus_tone:?} {material:?} {tint:x}"
                            );
                        }
                    }
                }
                prefs.focus_desktop = false;
                expected.dither = 0.;
                expected.style = InterfaceStyle::Sable;
                assert_eq!(palette(&prefs), expected);
            }
        }
    }
}
#[test]
fn pale_sheets_swap_ink() {
    assert_eq!(flip(WHITE), 0x090909 + 0x02);
    assert_eq!(flip(0x09090b), WHITE);
    assert_eq!(flip(flip(DIM)), DIM);
    assert_eq!(flip(0x19191d), 0xe2e2e6);
    // A hue, and the inks shadows are cast in, stay put.
    for keep in [VIOLET, 0xa8b2ff, 0x34c759, 0, 0x010107, 0x010106] {
        assert_eq!(flip(keep), keep)
    }
    let p = Palette::of(
        Look {
            material: Material::LightLiquidGlass,
            ..Default::default()
        },
        true,
    );
    assert!(p.glass && p.light && (p.alpha - 0.333).abs() < 0.01);
    assert_eq!(p.ink(), 0x0a0a0d);
    let pitch = Palette::of(
        Look {
            material: Material::PitchObsidian,
            border_sheen: 1.,
            ..Default::default()
        },
        false,
    );
    assert_eq!(
        (pitch.raised, pitch.base, pitch.alpha),
        (0x030303, 0x000000, 1.)
    );
    assert!(pitch.rim.0 > 0.16 && !pitch.glass && pitch.ink() == WHITE);
    // Glass with no compositor behind it thickens instead of going clear.
    let bare = Palette::of(
        Look {
            material: Material::LiquidGlass,
            ..Default::default()
        },
        false,
    );
    assert!(bare.alpha >= 0.9);
    let o = Outline::Path {
        x: 10.,
        y: 40.,
        path: vec![
            Path::Line(10., 4.),
            Path::Curve(0., 0., 90., 0., 80., 4.),
            Path::Line(80., 40.),
        ],
    };
    assert_eq!(o.bounds(), (10., 4., 70., 36.));
}
fn color(n: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (n >> 16 & 255) as f32 / 255.,
        g: (n >> 8 & 255) as f32 / 255.,
        b: (n & 255) as f32 / 255.,
        a,
    }
}
fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn props(scale: f32) -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96. * scale,
        dpiY: 96. * scale,
        ..Default::default()
    }
}
/// The language this person has Windows in, as `ja-JP`.
fn own_language() -> HSTRING {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut name = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut name) } as usize;
    match len {
        0 | 1 => "en-us".into(),
        len => HSTRING::from_wide(&name[..len - 1]),
    }
}
#[test]
fn han_signs_have_the_form_of_the_readers_language() {
    let (mut r, _) = headless(8, 8).unwrap();
    let mut drawn = |language: &str| {
        r.language = language.into();
        r.formats.borrow_mut().clear();
        let word = |c: &Canvas| {
            c.line_of(Line {
                text: "直",
                x: 4.,
                y: 24.,
                w: 60.,
                size: 40.,
                weight: 0,
                ink: WHITE,
                cut: Cut::End,
                right: false,
            });
        };
        // Those of long lists are kept by their text.
        r.lines.replace(Default::default());
        r.layouts.borrow_mut().clear();
        r.snapshot(64., 48., 1., word).unwrap().pixels
    };
    let japan = drawn("ja-JP");
    assert!(japan.iter().any(|p| *p > 200));
    assert_eq!(japan, drawn("ja-JP"));
    assert_ne!(japan, drawn("zh-CN"));
    assert!(!own_language().is_empty())
}
pub struct Renderer {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    wic: IWICImagingFactory,
    geist: bool,
    /// The language of whoever reads. Han signs have another form in Japan
    /// than in China, and with it another font.
    language: HSTRING,
    pen: ID2D1StrokeStyle,
    optics: Vec<icons::Cut>,
    finish: std::cell::Cell<[u32; 5]>,
    /// How Sable's own tools are finished. See `set_tools`.
    tools: std::cell::Cell<icons::ToolFinish>,
    formats: RefCell<HashMap<(u32, u8), IDWriteTextFormat>>,
    layouts: RefCell<HashMap<u64, IDWriteTextLayout>>,
    layouts_epoch: std::cell::Cell<u32>,
    clock_warmed: std::cell::Cell<u32>,
    input_layout: RefCell<Option<(String, IDWriteTextLayout)>>,
    shapes: RefCell<HashMap<u32, ID2D1Geometry>>,
    dashed: RefCell<Option<(u32, ID2D1StrokeStyle)>>,
    accents: RefCell<HashMap<usize, (std::sync::Weak<Image>, u32)>>,
    /// The mark dithered light is printed with, on every surface. Set from
    /// the preferences, so no drawing call has to carry it.
    pattern: std::cell::Cell<DitherPattern>,
    /// The Windows contrast theme everything is drawn in, if one is on.
    theme: std::cell::Cell<Option<ContrastTheme>>,
    press: RefCell<halftone::Press>,
    /// The letters of long lists. Empty until one is drawn.
    lines: RefCell<lines::Lines>,
    stamps: RefCell<stamps::Stamps>,
}
impl Renderer {
    pub fn new() -> Result<Self> {
        unsafe {
            use windows::Win32::System::Com::*;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            write.GetSystemFontCollection(&mut fonts, false)?;
            let mut found = BOOL(0);
            fonts
                .unwrap()
                .FindFamilyName(w!("Geist"), &mut 0, &mut found)?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let factory: ID2D1Factory = factory.into();
            let pen = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.,
                    ..Default::default()
                },
                None,
            )?;
            let mut renderer = Self {
                factory,
                pen,
                write,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                geist: found.as_bool(),
                language: own_language(),
                optics: Vec::new(),
                finish: std::cell::Cell::new(icons::VIOLET_FINISH),
                tools: Default::default(),
                formats: Default::default(),
                layouts: Default::default(),
                layouts_epoch: std::cell::Cell::new(1),
                clock_warmed: std::cell::Cell::new(0),
                input_layout: Default::default(),
                // Room for a desktop's worth, so a new one takes no memory.
                shapes: RefCell::new(HashMap::with_capacity(800)),
                dashed: Default::default(),
                accents: Default::default(),
                pattern: Default::default(),
                theme: Default::default(),
                press: Default::default(),
                lines: Default::default(),
                stamps: Default::default(),
            };
            renderer.optics = icons::prewarm(&renderer)?;
            Ok(renderer)
        }
    }
    fn figure(&self, x: f32, y: f32, path: &[Path], closed: bool) -> Option<ID2D1Geometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            s.BeginFigure(pt(x, y), D2D1_FIGURE_BEGIN_FILLED);
            for p in path {
                match *p {
                    Path::Move(x, y) => {
                        s.EndFigure(D2D1_FIGURE_END_CLOSED);
                        s.BeginFigure(pt(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    }
                    Path::Line(x, y) => s.AddLine(pt(x, y)),
                    Path::Curve(x, y, u, v, m, k) => s.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: pt(x, y),
                        point2: pt(u, v),
                        point3: pt(m, k),
                    }),
                }
            }
            s.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            s.Close().ok()?;
            g.cast().ok()
        }
    }
    /// Direct2D geometry of an outline, in the outline's own units.
    pub fn geometry(&self, o: &Outline, closed: bool) -> Option<ID2D1Geometry> {
        match o {
            Outline::Round { x, y, w, h, r } => unsafe {
                self.factory
                    .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                        rect: rect(*x, *y, *w, *h),
                        radiusX: *r,
                        radiusY: *r,
                    })
                    .ok()?
                    .cast()
                    .ok()
            },
            Outline::Path { x, y, path } => self.figure(*x, *y, path, closed),
        }
    }
    pub fn image_accent(&self, img: &std::sync::Arc<Image>) -> u32 {
        let key = std::sync::Arc::as_ptr(img) as usize;
        if let Some((weak, colour)) = self.accents.borrow().get(&key) {
            if weak.strong_count() > 0 {
                return *colour;
            }
        }
        let colour = img.accent();
        let mut cache = self.accents.borrow_mut();
        if cache.len() >= 256 {
            cache.retain(|_, (weak, _)| weak.strong_count() > 0);
            if cache.len() >= 256 {
                cache.clear();
            }
        }
        cache.insert(key, (std::sync::Arc::downgrade(img), colour));
        colour
    }
    fn input_layout(&self, text: &str) -> Result<IDWriteTextLayout> {
        if let Some((cached, layout)) = self.input_layout.borrow().as_ref() {
            if cached == text {
                return Ok(layout.clone());
            }
        }
        let format = self.format(21., 0)?;
        let layout = with_utf16(text, |wide| unsafe {
            self.write.CreateTextLayout(wide, &format, INPUT_WIDTH, 40.)
        })?;
        *self.input_layout.borrow_mut() = Some((text.to_owned(), layout.clone()));
        Ok(layout)
    }
    /// Measure before laying out a panel, with the same font used on its canvas.
    pub fn measure(&self, t: &str, size: f32, weight: u8) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Some(layout) = self.layout(t, 4096., size, weight, 0, 1) {
            unsafe {
                let _ = layout.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
    }
    pub fn caret_x(&self, text: &str, index: usize) -> f32 {
        let Ok(layout) = self.input_layout(text) else {
            return 0.;
        };
        let mut x = 0.;
        let pos = text.chars().take(index).map(char::len_utf16).sum::<usize>();
        unsafe {
            let _ = layout.HitTestTextPosition(
                pos as u32,
                false,
                &mut x,
                &mut 0.,
                &mut Default::default(),
            );
        }
        x
    }
    pub fn caret_hit(&self, text: &str, x: f32) -> usize {
        let Ok(layout) = self.input_layout(text) else {
            return 0;
        };
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        let mut trailing = BOOL(0);
        unsafe {
            let _ = layout.HitTestPoint(x, 20., &mut trailing, &mut BOOL(0), &mut hit);
        }
        let pos = hit.textPosition + if trailing.as_bool() { hit.length } else { 0 };
        char::decode_utf16(text.encode_utf16().take(pos as usize)).count()
    }
    /// Shaped lines are reused across frames. A label that changes every
    /// second adds one entry each time, so the table restarts at a fixed size.
    fn layout(
        &self,
        t: &str,
        w: f32,
        size: f32,
        weight: u8,
        align: u8,
        lines: u8,
    ) -> Option<IDWriteTextLayout> {
        let key = t.bytes().fold(
            [
                w.to_bits(),
                size.to_bits(),
                weight as u32,
                align as u32 | (lines as u32) << 8,
            ]
            .into_iter()
            .fold(0xcbf29ce484222325u64, |h, v| {
                (h ^ v as u64).wrapping_mul(0x100000001b3)
            }),
            |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3),
        );
        if let Some(l) = self.layouts.borrow().get(&key) {
            return Some(l.clone());
        }
        let f = self.format(size, weight).ok()?;
        let layout = with_utf16(t, |wide| unsafe {
            let height = if lines > 1 {
                size * 1.4 * lines as f32
            } else {
                size * 1.8
            };
            let l = self.write.CreateTextLayout(wide, &f, w, height).ok()?;
            if lines > 1 {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
                l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)
                    .ok()?;
                l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.4, size * 1.08)
                    .ok()?;
            }
            if weight & TABULAR != 0 {
                let even = self.write.CreateTypography().ok()?;
                even.AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                })
                .ok()?;
                let all = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                };
                l.SetTypography(&even, all).ok()?
            }
            let _ = l.SetTextAlignment(match align {
                1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            });
            Some(l)
        })?;
        let mut cache = self.layouts.borrow_mut();
        if cache.len() >= 384 {
            cache.clear();
            self.layouts_epoch
                .set(self.layouts_epoch.get().wrapping_add(1).max(1));
        }
        cache.insert(key, layout.clone());
        Some(layout)
    }
    /// Prewarm the 13 fixed-pitch clock glyph layouts once per layout-cache epoch.
    pub fn warm_clock_digits(&self) {
        let epoch = self.layouts_epoch.get();
        if self.clock_warmed.get() == epoch {
            return;
        }
        let glyphs = "0123456789hms";
        for i in 0..glyphs.len() {
            let _ = self.layout(&glyphs[i..i + 1], 4096., 11., 2, 0, 1);
        }
        self.clock_warmed.set(self.layouts_epoch.get());
    }
    fn format(&self, size: f32, weight: u8) -> Result<IDWriteTextFormat> {
        unsafe {
            let weight = weight & !TABULAR;
            let key = (size.to_bits(), weight);
            if let Some(f) = self.formats.borrow().get(&key) {
                return Ok(f.clone());
            }
            let family: PCWSTR = if weight == 2 {
                w!("Cascadia Mono")
            } else if self.geist {
                w!("Geist")
            } else if size >= 18. {
                w!("Segoe UI Variable Display")
            } else {
                w!("Segoe UI Variable Text")
            };
            let f = self.write.CreateTextFormat(
                family,
                None,
                if weight == 1 {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &self.language,
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let ellipsis = self.write.CreateEllipsisTrimmingSign(&f)?;
            f.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &ellipsis,
            )?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            self.formats.borrow_mut().insert(key, f.clone());
            Ok(f)
        }
    }
    pub(crate) fn prepare_canvas<'a>(
        &'a self,
        rt: &'a ID2D1RenderTarget,
        scale: f32,
        res: &'a RefCell<Resources>,
        cubic: bool,
    ) -> Result<Canvas<'a>> {
        unsafe {
            let brush = {
                let mut r = res.borrow_mut();
                match &r.solid {
                    Some(b) => b.clone(),
                    None => {
                        let b = rt.CreateSolidColorBrush(&color(0, 1.), None)?;
                        r.solid = Some(b.clone());
                        b
                    }
                }
            };
            brush.SetColor(&color(0, 1.));
            brush.SetOpacity(1.);
            Ok(Canvas {
                rt,
                context: if cubic { rt.cast().ok() } else { None },
                r: self,
                brush,
                px: 1. / scale,
                res,
                pale: Default::default(),
                theme: self.theme.clone(),
                bare: Default::default(),
                broken: Default::default(),
            })
        }
    }
    /// What every shape is made with, for a device of the caller's own.
    pub fn factory(&self) -> Result<ID2D1Factory1> {
        self.factory.cast()
    }
    /// Draw on a target of the caller's own, over what is on it already. The
    /// target comes from `factory`, and its DPI must be the one `scale`
    /// stands for. The caller begins the frame and ends it.
    pub fn canvas<'a>(
        &'a self,
        rt: &'a ID2D1RenderTarget,
        scale: f32,
        res: &'a RefCell<Resources>,
    ) -> Result<Canvas<'a>> {
        self.prepare_canvas(rt, scale, res, true)
    }
    fn paint(
        &self,
        rt: &ID2D1RenderTarget,
        scale: f32,
        res: &RefCell<Resources>,
        cubic: bool,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let c = self.prepare_canvas(rt, scale, res, cubic)?;
        unsafe {
            rt.BeginDraw();
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            // A whole page that is put back needs no empty one under it.
            if !res.borrow().ground.covers() {
                rt.Clear(Some(&color(0, 0.)))
            }
            c.transform(0., 0., 1.);
            c.begin();
            draw(&c);
            rt.EndDraw(None, None)?
        }
        c.outcome()
    }
}
pub struct Canvas<'a> {
    r: &'a Renderer,
    rt: &'a ID2D1RenderTarget,
    context: Option<ID2D1DeviceContext>,
    brush: ID2D1SolidColorBrush,
    pub px: f32,
    res: &'a RefCell<Resources>,
    /// Set while drawing content on a pale sheet. See `tone`.
    pale: std::cell::Cell<bool>,
    /// The contrast theme it is drawn in. None while drawing a picture.
    theme: std::cell::Cell<Option<ContrastTheme>>,
    /// Nothing is drawn yet on a surface that can keep its sheet, and what
    /// went wrong in the middle of the frame. See `ground`.
    bare: std::cell::Cell<bool>,
    broken: std::cell::Cell<windows::core::HRESULT>,
}
/// Device resources that outlive one frame on a render target. Creating a
/// gradient costs about fifteen solid fills on the CPU surface, so each
/// distinct stop list is built once and its brush is repositioned per draw.
#[derive(Default)]
pub struct Resources {
    solid: Option<ID2D1SolidColorBrush>,
    gradients: HashMap<u64, Gradient>,
    /// By the place of the picture in memory and what was made of it.
    bitmaps: HashMap<(usize, framed::Frame), CachedBitmap>,
    /// What the pictures behind them take.
    bitmap_bytes: usize,
    /// Pictures kept past the 64 every surface has. A list of programs shows
    /// more than that at once.
    pub(crate) more_bitmaps: usize,
    labels: HashMap<u64, CachedLabel>,
    optics_ready: Option<[u32; 5]>,
    grain: Option<ID2D1BitmapBrush>,
    /// Blurred shadows, oldest first. See `shadow`.
    shadows: Vec<shadow::Tile>,
    /// The halftone light last printed on this surface. See `print`.
    print: print::Print,
    /// The marks and masks of printed fields. See `halftone`.
    prints: halftone::Prints,
    /// What a change between two views is drawn through. See `views`.
    veils: views::Veils,
    /// The sheet the rest stands on, while it stays the same. See `ground`.
    ground: ground::Ground,
}
impl Resources {
    /// Let go of the bitmaps whose pictures are gone.
    pub(crate) fn drop_dead(&mut self) {
        let mut bytes = 0;
        self.bitmaps.retain(|_, b| {
            let image = b.weak.upgrade();
            bytes += image.as_ref().map_or(0, |i| i.pixels.len());
            image.is_some()
        });
        self.bitmap_bytes = bytes
    }
    pub(crate) fn trim(&mut self) {
        self.drop_dead();
        self.labels.clear();
        self.prints.clear();
        self.veils = Default::default();
        self.ground.drop_picture()
    }
}
pub(crate) struct CachedBitmap {
    pub(crate) weak: std::sync::Weak<Image>,
    pub(crate) bitmap: ID2D1Bitmap,
    /// The same picture at half its size, once it has been drawn that small.
    pub(crate) half: Option<ID2D1Bitmap>,
    pub(crate) brush: Option<ID2D1BitmapBrush>,
}
struct CachedLabel {
    text: String,
    query: String,
    w: u32,
    size: u32,
    weight: u8,
    colour: u32,
    opacity: u32,
    layout: IDWriteTextLayout,
}
struct Gradient {
    stops: ID2D1GradientStopCollection,
    linear: Option<ID2D1LinearGradientBrush>,
    radial: Option<ID2D1RadialGradientBrush>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Path {
    Move(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
}
pub struct Shape(ID2D1Geometry);
pub struct PaleScope<'a>(&'a std::cell::Cell<bool>, bool);
impl Drop for PaleScope<'_> {
    fn drop(&mut self) {
        self.0.set(self.1)
    }
}
impl Canvas<'_> {
    pub fn renderer(&self) -> &Renderer {
        self.r
    }
    pub fn switch(&self, x: f32, y: f32, t: f32, hot: bool, pressed: bool, hue: u32) {
        let t = t.clamp(0., 1.);
        // The track and its thumb share one corner style, the thumb's
        // radius inset by the 2 px between them so the two stay concentric.
        let r = self.pill(19.);
        let knob = (r - 2.).max(1.5);
        if let Some(theme) = self.theme() {
            // On is a filled track. The thumb is on the other side as well.
            let (track, ink) = if t > 0.5 {
                (theme.highlight, theme.chosen)
            } else {
                (theme.window, theme.text)
            };
            return self.inked(false, || {
                self.fill(x, y, 34., 19., r, track, 1.);
                self.ring(x + 0.5, y + 0.5, 33., 18., r, theme.text, 1., 1.);
                self.fill(x + 3. + 13. * t, y + 3., 15., 13., knob, ink, 1.)
            });
        }
        self.fill(x, y, 34., 19., r, WHITE, if hot { 0.32 } else { 0.21 });
        self.ring(x, y, 34., 19., r, WHITE, 0.11, self.px);
        self.inked(false, || {
            self.fill(
                x,
                y,
                34.,
                19.,
                r,
                mix(hue, if hot { WHITE } else { INK }, 0.14),
                t,
            );
            let extra = if pressed { 3. } else { 0. };
            let start = x + 2. + (15. - extra) * t;
            self.fill(start, y + 3., 15. + extra, 15., knob, 0, 0.21);
            self.fill(start, y + 2., 15. + extra, 15., knob, WHITE, 1.);
        });
    }
    pub fn transform(&self, x: f32, y: f32, s: f32) {
        unsafe {
            self.rt.SetTransform(&Matrix3x2 {
                M11: s,
                M22: s,
                M31: x,
                M32: y,
                ..Default::default()
            })
        }
    }
    pub fn opacity(&self, alpha: f32) {
        unsafe { self.brush.SetOpacity(alpha) }
    }
    fn ink(&self, n: u32, a: f32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&self.shown(n, a)) };
        &self.brush
    }
    /// Draw content for a pale sheet. The surfaces are written for obsidian:
    /// pale ink, dark wells. On Light Liquid Glass every near-grey colour
    /// swaps ends, so ink turns dark and wells turn pale. Colours with a hue
    /// of their own, pictures and shadows are left as they are.
    pub fn inked(&self, pale: bool, draw: impl FnOnce()) {
        let old = self.pale.replace(pale);
        draw();
        self.pale.set(old)
    }
    pub fn is_pale(&self) -> bool {
        self.pale.get()
    }
    /// The same as `inked`, for a long body: holds until the guard drops.
    pub fn pale_scope(&self, pale: bool) -> PaleScope<'_> {
        PaleScope(&self.pale, self.pale.replace(pale))
    }
    pub(crate) fn tone(&self, n: u32) -> u32 {
        let n = self.flipped(n);
        self.theme.get().map_or(n, |t| t.stand_in(n))
    }
    fn flipped(&self, n: u32) -> u32 {
        if self.pale.get() {
            flip(n)
        } else {
            n
        }
    }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, n: u32, a: f32) {
        unsafe {
            if r <= 0. {
                self.rt.FillRectangle(&rect(x, y, w, h), self.ink(n, a))
            } else {
                self.rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: r,
                        radiusY: r,
                    },
                    self.ink(n, a),
                );
                self.frame_face(x, y, w, h, r, n, a)
            }
        }
    }
    pub fn ring(&self, x: f32, y: f32, w: f32, h: f32, r: f32, n: u32, a: f32, width: f32) {
        unsafe {
            self.rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(x, y, w, h),
                    radiusX: r,
                    radiusY: r,
                },
                self.ink(n, self.firm(a, width)),
                width,
                None,
            )
        }
    }
    pub fn line(&self, x: f32, y: f32, u: f32, v: f32, width: f32, n: u32, a: f32) {
        let ink = self.ink(n, self.firm(a, width));
        unsafe { self.rt.DrawLine(pt(x, y), pt(u, v), ink, width, None) }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, n: u32, a: f32) {
        self.fill(x - r, y - r, r * 2., r * 2., r, n, a)
    }
    pub fn shape(&self, x: f32, y: f32, path: &[Path], n: u32, a: f32, stroke: f32) {
        self.paint_path(x, y, path, n, a, stroke, true, None)
    }
    pub fn path_gradient(
        &self,
        x: f32,
        y: f32,
        path: &[Path],
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, u32, f32)],
        stroke: f32,
    ) {
        if let Some(brush) = self.linear_brush(from, to, stops, 1.) {
            self.paint_path(x, y, path, 0, 1., stroke, stroke == 0., Some(&brush))
        }
    }
    /// Fill a closed path with a radial gradient centered on `center`.
    pub fn path_radial(
        &self,
        x: f32,
        y: f32,
        path: &[Path],
        center: (f32, f32),
        radius: (f32, f32),
        stops: &[(f32, u32, f32)],
        alpha: f32,
    ) {
        if let Some(brush) = self.radial_brush(center, radius, stops, alpha) {
            self.paint_path(x, y, path, 0, 1., 0., true, Some(&brush))
        }
    }
    pub fn stroke(&self, x: f32, y: f32, path: &[Path], n: u32, a: f32, width: f32) {
        self.paint_path(x, y, path, n, a, width, false, None)
    }
    /// Build a figure once. Geometry belongs to the factory, so a fixed
    /// outline can be kept with `cached` and painted in several passes.
    pub fn outline(&self, x: f32, y: f32, path: &[Path], closed: bool) -> Option<Shape> {
        self.r.figure(x, y, path, closed).map(Shape)
    }
    /// A rounded rectangle as a shape, so one painter serves both.
    pub fn round(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Shape> {
        self.r
            .geometry(&Outline::Round { x, y, w, h, r }, true)
            .map(Shape)
    }
    pub fn path_shape(&self, x: f32, y: f32, path: &[Path], closed: bool) -> Option<Shape> {
        self.r.figure(x, y, path, closed).map(Shape)
    }
    pub fn shape_of(&self, o: &Outline, closed: bool) -> Option<Shape> {
        self.r.geometry(o, closed).map(Shape)
    }
    /// One ring of a glass sheet's wall as a shape. See `Renderer::wall`.
    pub fn wall_of(&self, o: &Outline, lens: f32, reach: f32) -> Option<Shape> {
        self.r.wall(o, lens, reach).map(Shape)
    }
    pub fn cached(&self, id: u32, build: impl FnOnce() -> Option<Shape>) -> Option<Shape> {
        if let Some(g) = self.r.shapes.borrow().get(&id) {
            return Some(Shape(g.clone()));
        }
        let shape = build()?;
        self.r.shapes.borrow_mut().insert(id, shape.0.clone());
        Some(shape)
    }
    fn paint_shape(&self, s: &Shape, ink: &ID2D1Brush, stroke: f32) {
        unsafe {
            if stroke == 0. {
                self.rt.FillGeometry(&s.0, ink, None)
            } else {
                self.rt.DrawGeometry(&s.0, ink, stroke, &self.r.pen)
            }
        }
    }
    pub fn solid(&self, s: &Shape, n: u32, a: f32, stroke: f32) {
        let a = if stroke == 0. {
            a
        } else {
            self.firm(a, stroke)
        };
        self.paint_shape(s, self.ink(n, a), stroke)
    }
    pub fn lit(
        &self,
        s: &Shape,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, u32, f32)],
        alpha: f32,
        stroke: f32,
    ) {
        if let Some(b) = self.linear_brush(from, to, stops, alpha) {
            self.within_shape(reach::fall(from, to, stops), s, || {
                self.paint_shape(s, &b, stroke)
            })
        }
    }
    pub fn lit_radial(
        &self,
        s: &Shape,
        center: (f32, f32),
        radius: (f32, f32),
        stops: &[(f32, u32, f32)],
        alpha: f32,
    ) {
        self.lit_radial_edge(s, center, radius, stops, alpha, 0.)
    }
    /// The same light along an outline: a glint that stays at one corner.
    pub fn lit_radial_edge(
        &self,
        s: &Shape,
        center: (f32, f32),
        radius: (f32, f32),
        stops: &[(f32, u32, f32)],
        alpha: f32,
        stroke: f32,
    ) {
        if let Some(b) = self.radial_brush(center, radius, stops, alpha) {
            self.within_shape(reach::pool(center, radius, stops), s, || {
                self.paint_shape(s, &b, stroke)
            })
        }
    }
    /// Many round dots in one fill, for the halftone grid.
    pub fn dots(&self, points: &[(f32, f32)], r: f32, n: u32, a: f32) {
        if points.is_empty() || a <= 0. {
            return;
        }
        unsafe {
            let Ok(g) = self.r.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(s) = g.Open() else { return };
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            for &(x, y) in points {
                s.BeginFigure(pt(x - r, y), D2D1_FIGURE_BEGIN_FILLED);
                for end in [x + r, x - r] {
                    s.AddArc(&D2D1_ARC_SEGMENT {
                        point: pt(end, y),
                        size: D2D_SIZE_F {
                            width: r,
                            height: r,
                        },
                        rotationAngle: 0.,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    })
                }
                s.EndFigure(D2D1_FIGURE_END_CLOSED)
            }
            if s.Close().is_ok() {
                self.rt.FillGeometry(&g, self.ink(n, a), None)
            }
        }
    }
    fn paint_path(
        &self,
        x: f32,
        y: f32,
        path: &[Path],
        n: u32,
        a: f32,
        stroke: f32,
        closed: bool,
        gradient: Option<&ID2D1Brush>,
    ) {
        if let Some(s) = self.outline(x, y, path, closed) {
            match gradient {
                Some(b) => self.paint_shape(&s, b, stroke),
                None => self.solid(&s, n, a, stroke),
            }
        }
    }
    pub fn text(&self, t: &str, x: f32, y: f32, w: f32, size: f32, weight: u8, n: u32) {
        self.aligned(t, x, y, w, size, weight, n, 0)
    }
    pub fn text_center(&self, t: &str, x: f32, y: f32, w: f32, size: f32, weight: u8, n: u32) {
        self.aligned(t, x, y, w, size, weight, n, 1)
    }
    pub fn text_right(&self, t: &str, x: f32, y: f32, w: f32, size: f32, weight: u8, n: u32) {
        self.aligned(t, x, y, w, size, weight, n, 2)
    }
    /// Rendered width of a single line, for chips and tooltips sized to their label.
    pub fn measure(&self, t: &str, size: f32, weight: u8) -> f32 {
        self.r.measure(t, size, weight)
    }
    fn aligned(&self, t: &str, x: f32, y: f32, w: f32, size: f32, weight: u8, n: u32, align: u8) {
        if let Some(layout) = self.r.layout(t, w, size, weight, align, 1) {
            unsafe {
                self.rt.DrawTextLayout(
                    pt(x, y - size * 0.9),
                    &layout,
                    self.words(n),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                )
            }
        }
    }
    /// A bounded paragraph. DirectWrite wraps at word boundaries and trims
    /// the last line with the same ellipsis as a single line of text.
    pub fn excerpt(&self, t: &str, x: f32, y: f32, w: f32, size: f32, lines: u8, n: u32) {
        if lines <= 1 {
            return self.text(t, x, y, w, size, 0, n);
        }
        if let Some(layout) = self.r.layout(t, w, size, 0, 0, lines) {
            unsafe {
                self.rt.DrawTextLayout(
                    pt(x, y - size * 0.75),
                    &layout,
                    self.words(n),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                )
            }
        }
    }
    pub fn image_accent(&self, img: &std::sync::Arc<Image>) -> u32 {
        self.r.image_accent(img)
    }
    pub fn label(
        &self,
        t: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        weight: u8,
        n: u32,
        query: &str,
        mark: u32,
    ) {
        if query.is_empty() {
            return self.aligned(t, x, y, w, size, weight, n, 0);
        }
        unsafe {
            let h = size * 1.8;
            // Drawing effects bypass the normal ink brush, so the matched
            // letters are given in the colour they are to be seen in.
            let colour = self.theme.get().map_or(mark, |t| t.highlight);
            let opacity = self.brush.GetOpacity();
            let (w_bits, size_bits, opacity_bits) =
                (w.to_bits(), size.to_bits(), opacity.to_bits());
            let mut key = [w_bits, size_bits, weight as u32, colour, opacity_bits]
                .into_iter()
                .fold(0xcbf29ce484222325u64, |acc, v| {
                    (acc ^ v as u64).wrapping_mul(0x100000001b3)
                });
            for b in t.bytes().chain([0xff]).chain(query.bytes()) {
                key = (key ^ b as u64).wrapping_mul(0x100000001b3);
            }
            let cached = self.res.borrow().labels.get(&key).and_then(|c| {
                (c.w == w_bits
                    && c.size == size_bits
                    && c.weight == weight
                    && c.colour == colour
                    && c.opacity == opacity_bits
                    && c.text == t
                    && c.query == query)
                    .then(|| c.layout.clone())
            });
            let layout = match cached {
                Some(layout) => layout,
                None => {
                    let Ok(f) = self.r.format(size, weight) else {
                        return;
                    };
                    let Some(layout) =
                        with_utf16(t, |wide| self.r.write.CreateTextLayout(wide, &f, w, h).ok())
                    else {
                        return;
                    };
                    if let Ok(highlight) =
                        self.rt.CreateSolidColorBrush(&color(colour, opacity), None)
                    {
                        let mut q = query
                            .chars()
                            .filter(|c| c.is_alphanumeric())
                            .flat_map(char::to_lowercase)
                            .peekable();
                        // Prefer an actual substring over an earlier scattered subsequence.
                        let exact = if t.is_ascii() && query.is_ascii() {
                            t.as_bytes()
                                .windows(query.len())
                                .position(|win| win.eq_ignore_ascii_case(query.as_bytes()))
                        } else {
                            None
                        };
                        let mut pos = 0;
                        for ch in t.chars() {
                            let len = ch.len_utf16() as u32;
                            if exact.is_none_or(|i| pos as usize >= i)
                                && q.peek().copied() == ch.to_lowercase().next()
                            {
                                let _ = layout.SetDrawingEffect(
                                    &highlight,
                                    DWRITE_TEXT_RANGE {
                                        startPosition: pos,
                                        length: len,
                                    },
                                );
                                q.next();
                            }
                            pos += len;
                        }
                    }
                    let mut res = self.res.borrow_mut();
                    if res.labels.len() >= 128 {
                        res.labels.clear();
                    }
                    res.labels.insert(
                        key,
                        CachedLabel {
                            text: t.to_owned(),
                            query: query.to_owned(),
                            w: w_bits,
                            size: size_bits,
                            weight,
                            colour,
                            opacity: opacity_bits,
                            layout: layout.clone(),
                        },
                    );
                    layout
                }
            };
            self.rt.DrawTextLayout(
                pt(x, y - h / 2.),
                &layout,
                self.words(n),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            )
        }
    }
    pub fn panel(&self, x: f32, y: f32, w: f32, h: f32, r: f32, p: Palette) {
        if p.glass || p.focus || self.theme().is_some() {
            return self.sheet(x, y, w, h, r, p, 18.);
        }
        // The panel is its own surface, whatever it is drawn on top of.
        self.inked(false, || {
            self.shade((x, y, w, h), r, 18., p);
            self.surface(x, y, w, h, r, p);
            self.lip(x, y, w, h, r);
            if p.contrast {
                self.ring(x, y, w, h, r, 0xffffff, 0.4, 1.)
            }
        })
    }
    /// Corner radius of a control `h` tall, in the corner style the user
    /// chose. Tabs, buttons, chips, key hints and switches all ask here, so
    /// one choice rounds every surface the same way.
    pub fn pill(&self, h: f32) -> f32 {
        corners().radius(h)
    }
}
fn with_utf16<T>(text: &str, f: impl FnOnce(&[u16]) -> T) -> T {
    let mut stack = [0u16; 128];
    let mut len = 0;
    for unit in text.encode_utf16() {
        if len == stack.len() {
            let mut heap = Vec::with_capacity(text.len());
            heap.extend_from_slice(&stack);
            heap.extend(text.encode_utf16().skip(len));
            return f(&heap);
        }
        stack[len] = unit;
        len += 1;
    }
    f(&stack[..len])
}

#[test]
fn zero_radius_fill_matches_rounded_rect_pixels() {
    let (r, _) = headless(160, 48).unwrap();
    let fast_fill = r
        .snapshot(160., 48., 1.5, |c| {
            c.fill(10., 8., 44., 19., 0., VIOLET, 0.72)
        })
        .unwrap();
    let ref_fill = r
        .snapshot(160., 48., 1.5, |c| unsafe {
            c.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(10., 8., 44., 19.),
                    radiusX: 0.,
                    radiusY: 0.,
                },
                c.ink(VIOLET, 0.72),
            )
        })
        .unwrap();
    assert_eq!(fast_fill.pixels, ref_fill.pixels);
}

pub struct Hover<T> {
    pub target: Option<T>,
    levels: Vec<(T, Spring)>,
}
impl<T> Default for Hover<T> {
    fn default() -> Self {
        Self {
            target: None,
            levels: vec![],
        }
    }
}
impl<T: Copy + Eq> Hover<T> {
    pub fn amount(&self, k: T) -> f32 {
        self.levels
            .iter()
            .find(|(v, _)| *v == k)
            .map_or(0., |(_, s)| s.x)
    }
    pub fn update(&mut self, dt: f32, reduced: bool) -> bool {
        if let Some(k) = self.target {
            if !self.levels.iter().any(|(v, _)| *v == k) {
                self.levels.push((k, Spring::default()))
            }
        }
        let mut moving = false;
        self.levels.retain_mut(|(k, s)| {
            let on = Some(*k) == self.target;
            let active = s.fade(on, 0.125, 0.195, dt, reduced);
            moving |= active;
            on || active
        });
        moving
    }
}
