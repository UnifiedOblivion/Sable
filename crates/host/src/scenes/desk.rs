//! The three worlds: what each style is set to in the pictures, and the
//! desktop it stands on. All three desktops are the same lake.
use super::*;
use land::{grain, in_rows, Land, Spot, SUN};
use stage::{Shot, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum World {
    Sable,
    Dither,
    Focus,
}
pub const WORLDS: [World; 3] = [World::Sable, World::Dither, World::Focus];
impl World {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sable => "sable",
            Self::Dither => "dither",
            Self::Focus => "focus",
        }
    }
    fn style(self) -> InterfaceStyle {
        match self {
            Self::Sable => InterfaceStyle::Sable,
            Self::Dither => InterfaceStyle::Dither,
            Self::Focus => InterfaceStyle::Focus,
        }
    }
    fn material(self) -> Material {
        match self {
            Self::Sable => Material::LiquidGlass,
            Self::Dither => Material::PitchObsidian,
            Self::Focus => Material::LightLiquidGlass,
        }
    }
}
/// How a world's surfaces are dressed, as the shell dresses them.
#[derive(Clone)]
pub struct Skin {
    pub world: World,
    pub prefs: Preferences,
    pub palette: Palette,
    pub hue: u32,
    pub back: glass::Backdrop,
}
impl Skin {
    pub fn new(world: World) -> Self {
        Self::of(world, world.material())
    }
    /// A world in another material than its own.
    pub fn of(world: World, material: Material) -> Self {
        let look = Look {
            material,
            ..Default::default()
        };
        let mut looks = Looks::default();
        looks.notch.inherit = true;
        let prefs = Preferences {
            interface_style: world.style(),
            focus_desktop: true,
            material,
            looks,
            dock_suite: DockSuiteIcons::all(true),
            show_clock: true,
            show_weather: true,
            notch_clock: true,
            notch_date: true,
            notch_sky: true,
            notch_temp: true,
            focus_goal_hours: 10,
            agent_approvals: true,
            ..Default::default()
        };
        let live = prefs.accent.ramp().live;
        let palette = Palette::for_preferences(look, true, &prefs, live);
        let hue = if palette.light {
            prefs.accent.on(material.accent_surface()).1
        } else {
            live
        };
        let back = glass::Backdrop {
            saturation: look.saturation(),
            blur: look.extra_blur(),
            dim: palette.dim,
            tone: palette.tone,
            lens: palette.lens(),
        };
        Self {
            world,
            prefs,
            palette,
            hue,
            back,
        }
    }
    /// What the capture tools wear, as `App::capture_dress` has it.
    pub fn capture(&self) -> capture::Dress {
        let live = self.prefs.accent.ramp().live;
        let look = Look {
            material: self.prefs.material,
            ..Default::default()
        };
        let skin = render::reading(Palette::untoned(look, &self.prefs, live).lifted());
        capture::Dress {
            skin,
            how: Manner::new(&skin, &self.prefs, false),
            hue: if self.prefs.desktop_focus() {
                0xffffff
            } else {
                live
            },
        }
    }
    /// What menus, cards, previews and widgets are made of.
    pub fn popup(&self) -> Palette {
        self.palette.lifted()
    }
}

/// How large a point of Dither's desktop is, in units of the desktop.
const PITCH: f32 = 3.6;
/// The desktop of a world, `desk` units large, as `view` shows it.
pub fn paint(
    land: &Land,
    world: World,
    view: View,
    desk: (f32, f32),
    (w, h): (usize, usize),
    r: &Renderer,
) -> Shot {
    let place = |x: usize, y: usize| {
        let at = |v: usize, from: f32, long: f32| (from + (v as f32 + 0.5) / view.k) / long;
        (at(x, view.x, desk.0), at(y, view.y, desk.1))
    };
    let seen = |x: usize, y: usize| {
        let (u, v) = place(x, y);
        land.at(u, v)
    };
    let mut shot = Shot::new(w, h);
    let points = shot.px.as_chunks_mut::<4>().0;
    match world {
        World::Sable => in_rows(points, w, |x, y, point| {
            put(point, seen(x, y).color.map(|v| v * 255.), grain(x, y))
        }),
        World::Dither => return printed(land, view, desk, (w, h), r),
        World::Focus => {
            let px = 1. / (view.k * desk.1);
            in_rows(points, w, |x, y, point| {
                let (u, v) = place(x, y);
                // A line this thin is looked for in four places.
                let ink = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)]
                    .map(|(i, j)| (u + i * px * desk.1 / desk.0, v + j * px))
                    .map(|at| drawn(land, at, desk.0 / desk.1, px));
                put(point, paper(v, ink.iter().sum::<f32>() / 4.), grain(x, y))
            })
        }
    }
    shot
}
fn put(point: &mut [u8; 4], [r, g, b]: [f32; 3], noise: f32) {
    *point = [b, g, r, 255.].map(|v| (v + 0.6 * noise).round().clamp(0., 255.) as u8)
}
/// Dither's: the light of the lake as points on a grid that never moves, set
/// by the shell's own press.
fn printed(
    land: &Land,
    view: View,
    desk: (f32, f32),
    (w, h): (usize, usize),
    r: &Renderer,
) -> Shot {
    let image = r.snapshot(w as f32 / view.k, h as f32 / view.k, view.k, |c| {
        c.fill(0., 0., desk.0, desk.1, 0., 0x08080a, 1.);
        let cell = c.grid(PITCH);
        let (cols, rows) = (
            (w as f32 / view.k / cell).ceil() as usize + 1,
            (h as f32 / view.k / cell).ceil() as usize + 1,
        );
        c.print(0., 0., (cols, rows), PITCH, 1., |i, j| {
            let at = |n: usize, from: f32, long: f32| (from + (n as f32 + 0.5) * cell) / long;
            let s = land.at(at(i, view.x, desk.0), at(j, view.y, desk.1));
            Tone::new(lit(s), ink(s))
        })
    });
    // A picture is rounded up to whole pixels, and may be one wider.
    let image = image.unwrap();
    let rows = image.pixels.chunks(image.width as usize * 4).take(h);
    let px = rows.flat_map(|row| &row[..w * 4]).copied().collect();
    Shot { w, h, px }
}
/// How much of the light a point keeps. What is dark goes out altogether, and
/// the land is held back, so that its ridges stand against the sky.
fn lit(s: Spot) -> f32 {
    let land = 1. - s.kind.min(1.);
    let sun = ((s.light - 0.85) / 0.05).clamp(0., 1.);
    let v = ((s.light * (1. - 0.36 * land) - 0.18) / 0.62).clamp(0., 1.);
    let v = 0.8 * v.powf(1.35);
    v + (1. - v) * sun
}
fn ink(s: Spot) -> u32 {
    let t = ((s.light - 0.25) / 0.5).clamp(0., 1.);
    mix(0x5d5b72, 0xf3f1ff, t)
}
/// Focus's: a pale sheet, a little darker toward its foot, and pencil.
fn paper(v: f32, ink: f32) -> [f32; 3] {
    let sheet = [241., 241., 243.].map(|c| c - 9. * v);
    let lead = [58., 60., 74.];
    [0, 1, 2].map(|k| sheet[k] + (lead[k] - sheet[k]) * ink)
}
/// Which line of the land a point is on, so that whole numbers are lines.
/// Far slopes have them closer together than their distance alone would.
fn line(s: Spot) -> f32 {
    const NEAR: f32 = 10.;
    if s.kind > 0.5 {
        9. * s.depth.max(0.01).ln()
    } else if s.depth < NEAR {
        25. * s.depth.max(0.01).ln()
    } else {
        25. * NEAR.ln() + 2.5 * (s.depth - NEAR)
    }
}
/// How much pencil there is at a place: the lines that run across the land
/// and the water, the ridges against what is behind them, and the sun.
fn drawn(land: &Land, (u, v): (f32, f32), aspect: f32, px: f32) -> f32 {
    let at = |i: f32, j: f32| land.at(u + i * px / aspect, v + j * px);
    let (s, right, below) = (at(0., 0.), at(1., 0.), at(0., 1.));
    // A ridge is where the land breaks off and what is behind it is farther.
    let breaks = |a: Spot, b: Spot| {
        let much = (a.depth.max(0.01) / b.depth.max(0.01)).ln().abs();
        ((much - 0.09) / 0.2).clamp(0., 1.)
    };
    const STEP: f32 = 0.75;
    let ridge = breaks(at(-STEP, 0.), at(STEP, 0.)).max(breaks(at(0., -STEP), at(0., STEP)));
    let ridge = ridge * 0.72;
    if s.kind > 1.5 {
        let (x, y) = ((u - 0.5) * aspect - SUN.0, land::HORIZON - v - SUN.1);
        let ring = (x.hypot(y) - land::DISC).abs() / px;
        return ridge.max((1.3 - ring).clamp(0., 1.) * 0.75);
    }
    let n = line(s);
    let run = (line(right) - n).hypot(line(below) - n).max(1e-4);
    let off = (n - n.round()).abs() / run;
    // Lines too close to tell apart fade into the sheet.
    let crowd = 1. / (1. + (5. * (run - 0.16).max(0.)).powi(2));
    let strength = if s.kind > 0.5 {
        // The light of the sun lies on the water as a gap in its lines.
        0.36 * (1. - ((s.light - 0.42) * 3.).clamp(0., 1.))
    } else {
        0.6
    };
    ridge.max((1.15 - off).clamp(0., 1.) * strength * crowd * (1. - ridge))
}
