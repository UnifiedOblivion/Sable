//! Drawing under a Windows contrast theme. Every colour passes through the
//! canvas, so this is the one place that turns Sable's into the theme's.
//! Surfaces are drawn as they always are: solid instead of glass, with full
//! lines for faint ones, and without light and shade that carry no meaning.
use super::*;

/// A line fainter than this is still fading in.
const FAINT: f32 = 0.04;
/// A stroke wider than this is a glow around something, not its edge.
const WIDE: f32 = 3.5;

impl Renderer {
    /// Draw in the colours of a contrast theme from here on, or in Sable's
    /// own again.
    pub fn set_theme(&self, theme: Option<ContrastTheme>) {
        self.theme.set(theme)
    }
}
/// Puts the theme and the pale sheet back when a picture ends.
pub struct OwnColours<'a>(&'a Canvas<'a>, Option<ContrastTheme>, bool);
impl Drop for OwnColours<'_> {
    fn drop(&mut self) {
        self.0.theme.set(self.1);
        self.0.pale.set(self.2)
    }
}
impl Canvas<'_> {
    pub fn theme(&self) -> Option<ContrastTheme> {
        self.theme.get()
    }
    /// Draw a picture: an app's mark, a tool's icon, the marten. It keeps
    /// its own colours on every surface and under every theme.
    pub fn own_colours(&self) -> OwnColours<'_> {
        OwnColours(self, self.theme.take(), self.pale.replace(false))
    }
    /// A colour as it is put on the surface.
    pub(crate) fn shown(&self, n: u32, a: f32) -> D2D1_COLOR_F {
        // Shadows are cast in these. A theme has none.
        let shade = a < 1. && matches!(n, 0 | 0x010106 | 0x010107);
        if shade && self.theme.get().is_some() {
            return color(0, 0.);
        }
        color(self.tone(n), a)
    }
    /// The ink of words.
    pub(crate) fn words(&self, n: u32) -> &ID2D1SolidColorBrush {
        let n = match self.theme.get() {
            Some(t) => t.words(self.flipped(n)),
            None => self.flipped(n),
        };
        unsafe { self.brush.SetColor(&color(n, 1.)) };
        &self.brush
    }
    /// The strength of a line. Under a theme an edge is there or it is not.
    pub(crate) fn firm(&self, a: f32, width: f32) -> f32 {
        if self.theme.get().is_none() || width > WIDE {
            return a;
        }
        (a / FAINT).min(1.)
    }
    /// A faint face is what a button or a field stands on. Under a theme it
    /// is told from the sheet by a line around it.
    pub(crate) fn frame_face(&self, x: f32, y: f32, w: f32, h: f32, r: f32, n: u32, a: f32) {
        let Some(theme) = self.theme.get() else {
            return;
        };
        let face = (FAINT * 0.5..0.5).contains(&a) && w >= 18. && h >= 14.;
        if !face || self.shown(n, a).a == 0. {
            return;
        }
        let line = if self.tone(n) == theme.highlight {
            theme.highlight
        } else {
            theme.text
        };
        self.inked(false, || {
            self.ring(x + 0.5, y + 0.5, w - 1., h - 1., r, line, 1., 1.)
        })
    }
    /// Tells one theme's gradients from another's.
    pub(crate) fn theme_key(&self) -> u64 {
        self.theme.get().map_or(0, |t| {
            (t.window as u64) << 40 ^ (t.text as u64) << 20 ^ (t.highlight as u64) << 4 ^ 1
        })
    }
}
impl Palette {
    /// The surface under a contrast theme: one solid colour with a firm edge.
    pub fn themed(self, theme: ContrastTheme) -> Self {
        Self {
            base: theme.window,
            raised: theme.window,
            light: theme.light(),
            widget_accent: theme.highlight,
            widget_icons: self.widget_icons,
            focus: self.focus,
            pattern: self.pattern,
            contrast: true,
            shadow: 0.,
            rim: (0., 0.),
            ..Self::solid(theme.window, theme.window)
        }
    }
}

/// A sheet that lists and menus are read on. A glass is only as thick as the
/// quietest words need over the desktop that is hardest on them, and a dark
/// one goes toward ink for it. The colours behind still come through:
/// thickened in its own grey it was one flat slab.
pub fn reading(mut p: Palette) -> Palette {
    use platform_win::accent::{contrast, over, toned};
    if p.glass && !p.contrast {
        let (worst, quiet) = if p.light {
            (0, flip(p.secondary_ink()))
        } else {
            p.raised = mix(p.raised, INK, 0.5);
            p.base = mix(p.base, INK, 0.7);
            (0xffffff, p.secondary_ink())
        };
        let behind = toned(worst, p.tone);
        // The words are read on a chosen row too, and light lies on that.
        let lit = if p.light { 0. } else { 0.14 };
        let sheet = |alpha: f32| {
            let sheet = over(p.raised, behind, alpha as f64);
            over(0xffffff, sheet, lit)
        };
        while p.alpha < 0.94 && contrast(quiet, sheet(p.alpha)) < 4.6 {
            p.alpha += 0.02
        }
    }
    p
}
#[test]
fn quiet_words_read_on_smoked_glass_over_any_desktop() {
    use platform_win::accent::{contrast, over, toned};
    let prefs = Preferences::default();
    let live = prefs.accent.ramp().live;
    for material in [
        Material::LiquidGlass,
        Material::DarkLiquidGlass,
        Material::LightLiquidGlass,
    ] {
        let look = Look {
            material,
            ..Default::default()
        };
        for p in [
            Palette::for_preferences(look, true, &prefs, live),
            Palette::untoned(look, &prefs, live),
        ] {
            let p = reading(p);
            let behind = toned(if p.light { 0 } else { 0xffffff }, p.tone);
            let sheet = over(p.raised, behind, p.alpha as f64);
            let quiet = if p.light {
                flip(p.secondary_ink())
            } else {
                p.secondary_ink()
            };
            for ink in [p.ink(), quiet] {
                let found = contrast(ink, sheet);
                assert!(found >= 4.5, "{material:?} {ink:06x} {found:.2}")
            }
        }
    }
}

#[test]
fn a_theme_leaves_only_its_own_colours() {
    let themes = [
        ContrastTheme {
            window: 0x000000,
            text: 0xffffff,
            highlight: 0xd6b4fd,
            chosen: 0x2b2b2b,
        },
        ContrastTheme {
            window: 0xfffaef,
            text: 0x3d3d3d,
            highlight: 0x903909,
            chosen: 0xfff5e3,
        },
    ];
    let (r, _) = headless(120, 80).unwrap();
    for t in themes {
        r.set_theme(Some(t));
        let own = [t.window, t.text, t.highlight, t.chosen];
        for material in [Material::PureObsidian, Material::LightLiquidGlass] {
            let look = Look {
                material,
                ..Default::default()
            };
            let p = Palette::for_preferences(look, true, &Preferences::default(), VIOLET);
            let p = p.themed(t);
            assert!(!p.glass && p.alpha == 1. && p.light == t.light());
            let image = r
                .snapshot(120., 80., 1., |c| {
                    c.pale_scope(p.light);
                    c.panel(8., 8., 104., 64., 0., p);
                    let _ink = c.pale_scope(p.light);
                    c.glow(60., 40., 40., 30., VIOLET, 0.8);
                    c.fill(20., 20., 20., 20., 0., VIOLET, 1.);
                    c.fill(44., 20., 20., 20., 0., 0xdcdce4, 1.);
                    c.fill(68., 20., 20., 20., 0., 0x121214, 1.);
                })
                .unwrap();
            // The middle of each part, away from smoothed edges.
            let at = |x: usize, y: usize| {
                let i = (y * image.width as usize + x) * 4;
                let px = &image.pixels[i..i + 4];
                (px[2] as u32) << 16 | (px[1] as u32) << 8 | px[0] as u32
            };
            for (x, y, want) in [
                (14, 14, t.window),
                (30, 30, t.highlight),
                (54, 30, t.text),
                (78, 30, t.window),
                (60, 60, t.window),
            ] {
                assert_eq!(at(x, y), want, "{material:?} at {x}, {y}");
                assert!(own.contains(&at(x, y)))
            }
        }
        r.set_theme(None)
    }
}

/// Gauges, dials and figures of points set their pixels themselves. The
/// theme's colours stand in for theirs all the same.
#[test]
fn what_is_set_by_hand_takes_the_themes_colours() {
    const GREEN: u32 = 0x00ff00;
    let theme = ContrastTheme {
        window: 0x000000,
        text: 0xffffff,
        highlight: 0xd6b4fd,
        chosen: 0x2b2b2b,
    };
    let (r, _) = headless(8, 8).unwrap();
    // How many pixels are plainly green, and how many are drawn at all.
    let count = |style, theme: Option<ContrastTheme>| {
        r.set_theme(theme);
        let p = Palette {
            style,
            dither: f32::from(u8::from(style == InterfaceStyle::Dither)) * 0.6,
            ..Palette::solid(0, 0)
        };
        let p = theme.map_or(p, |t| p.themed(t));
        let ring = RingGauge {
            x: 34.,
            y: 34.,
            r: 24.,
            width: 6.,
            value: 0.7,
            done: 0.,
        };
        let dial = Dial {
            x: 100.,
            y: 34.,
            r: 28.,
            time: 36_000.,
            seconds: true,
        };
        let image = r
            .snapshot(200., 130., 1., |c| {
                c.ring_gauge(ring, None, GREEN, p);
                c.dial(dial, GREEN, p);
                c.sphere((136., 4.), 60., Sphere::default(), None, GREEN, p);
                c.tick_gauge((8., 74., 80., 14.), 0.6, None, GREEN, p);
                c.bar_gauge((104., 74., 80., 40.), &[0.4, 1., 0.7], Some(1), GREEN, p);
                c.print(8., 100., (12, 4), 4., 1., |_, _| Tone::new(1., GREEN))
            })
            .unwrap();
        let pixels = image.pixels.as_chunks::<4>().0;
        let green = |p: &&[u8; 4]| p[1] > p[0].max(p[2]).saturating_add(24);
        (
            pixels.iter().filter(green).count(),
            pixels.iter().filter(|p| p[3] > 0).count(),
        )
    };
    for style in [
        InterfaceStyle::Sable,
        InterfaceStyle::Dither,
        InterfaceStyle::Focus,
    ] {
        assert!(count(style, None).0 > 200, "{style:?} has its own colour");
        let (green, drawn) = count(style, Some(theme));
        assert!(green == 0 && drawn > 600, "{style:?}: {green} of {drawn}");
    }
}
