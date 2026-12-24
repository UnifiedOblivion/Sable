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
/// The light one of the app's looks lies in, as the picture it is chosen by
/// has it. The lake takes it on, and stays the same lake.
#[derive(Clone, Copy, serde::Deserialize)]
pub struct Light {
    /// The dark, the middle and the brightest of it.
    mood: [u32; 3],
    /// Its second colour. A print on paper has the sun in it.
    hot: u32,
    /// It is a pale sheet that takes ink.
    paper: bool,
}
impl Light {
    /// Where a place is between the dark and the brightest. The sun is well
    /// apart from the light round it, or it would be lost in few colours.
    fn share(s: Spot) -> f32 {
        ((s.light - 0.15) / 0.8).clamp(0., 1.).powf(1.8)
    }
    /// The lake's own light in these colours.
    fn graded(&self, s: Spot) -> [f32; 3] {
        let v = Self::share(s) * 2.;
        let (from, to) = if v < 1. { (0, 1) } else { (1, 2) };
        let [a, b] = [from, to].map(|i| rgb(self.mood[i]));
        [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * (v - from as f32))
    }
    /// What Dither prints at a place, and what it prints on.
    fn printed(&self, s: Spot, hue: u32) -> Tone {
        if !self.paper {
            return Tone::new(lit(s), mix(self.mood[1], self.mood[2], Self::share(s)));
        }
        if sunny(s) > 0.5 {
            return Tone::new(1., self.hot);
        }
        // Ink is where the light is not.
        let dark = 1. - lit(s);
        let land = 1. - s.kind.min(1.);
        Tone::new(
            (0.72 * dark + 0.28 * land).powf(1.3),
            mix(self.mood[1], hue, dark * dark),
        )
    }
    fn sheet(&self) -> u32 {
        if self.paper {
            mix(self.mood[0], self.mood[2], 0.6)
        } else {
            self.mood[0]
        }
    }
    /// Focus's in the dark: a line is as bright as what it runs across, and
    /// the sun is the one thing that is filled.
    fn penned(&self, s: Spot, ink: f32) -> [f32; 3] {
        let (sheet, sun) = (rgb(self.mood[0]), sunny(s));
        let line = rgb(mix(self.mood[1], self.mood[2], shine(s)));
        let ink = (1.3 * ink).min(1.);
        let bright = rgb(self.mood[2]);
        [0, 1, 2].map(|k| {
            let drawn = sheet[k] + (line[k] - sheet[k]) * ink;
            drawn + (bright[k] - drawn) * sun
        })
    }
}
fn rgb(n: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (n >> shift & 255) as f32)
}

/// How a world's surfaces are dressed, as the shell dresses them.
#[derive(Clone)]
pub struct Skin {
    pub world: World,
    light: Option<Light>,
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
        Self::wearing(prefs, world, None)
    }
    /// What a desktop wears once one of the app's looks is chosen: `set` is
    /// what Settings then posts, and the shell takes it as it does there.
    pub fn chosen(set: serde_json::Value, light: Light) -> Self {
        let before = Self::new(World::Sable).prefs;
        let prefs = webview_settings::patched(&before, set).expect("a look the shell takes");
        let world = WORLDS
            .into_iter()
            .find(|w| w.style() == prefs.interface_style);
        Self::wearing(prefs, world.unwrap(), Some(light))
    }
    fn wearing(prefs: Preferences, world: World, light: Option<Light>) -> Self {
        // No surface has a look of its own here, so any of them will do.
        let look = prefs.look(SurfaceId::Dock);
        let live = prefs.accent.ramp().live;
        let palette = Palette::for_preferences(look, true, &prefs, live);
        let hue = if palette.light {
            prefs.accent_on(SurfaceId::Dock)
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
            light,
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

/// How large a point of Dither's desktop is, in units of the desktop. A mark
/// with a shape of its own has to be larger, or the shape is lost.
fn pitch(pattern: DitherPattern) -> f32 {
    match pattern {
        DitherPattern::Cells => 8.,
        DitherPattern::Glyphs => 9.,
        _ => 3.6,
    }
}
/// How large a desktop is, how large the lake is behind it, and which place
/// of the lake is in its left upper corner.
#[derive(Clone, Copy)]
pub struct Room {
    pub size: (f32, f32),
    pub lake: (f32, f32),
    pub from: (f32, f32),
}
/// The desktop of a world as `view` shows it.
pub fn paint(
    land: &Land,
    skin: &Skin,
    view: View,
    room: Room,
    (w, h): (usize, usize),
    r: &Renderer,
) -> Shot {
    let desk = room.lake;
    let view = View {
        x: view.x + room.from.0,
        y: view.y + room.from.1,
        ..view
    };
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
    match skin.world {
        World::Sable => in_rows(points, w, |x, y, point| {
            let s = seen(x, y);
            let own = s.color.map(|v| v * 255.);
            put(point, skin.light.map_or(own, |l| l.graded(s)), grain(x, y))
        }),
        World::Dither => return printed(land, skin, view, desk, (w, h), r),
        World::Focus => {
            let px = 1. / (view.k * desk.1);
            in_rows(points, w, |x, y, point| {
                let (u, v) = place(x, y);
                // A line this thin is looked for in four places.
                let ink = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)]
                    .map(|(i, j)| (u + i * px * desk.1 / desk.0, v + j * px))
                    .map(|at| drawn(land, at, desk.0 / desk.1, px));
                let ink = ink.iter().sum::<f32>() / 4.;
                let drawn = |l: Light| l.penned(land.at(u, v), ink);
                put(
                    point,
                    skin.light.map_or_else(|| paper(v, ink), drawn),
                    grain(x, y),
                )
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
    skin: &Skin,
    view: View,
    desk: (f32, f32),
    (w, h): (usize, usize),
    r: &Renderer,
) -> Shot {
    let sheet = skin.light.map_or(0x08080a, |l| l.sheet());
    let pitch = pitch(skin.prefs.print_pattern);
    let image = r.snapshot(w as f32 / view.k, h as f32 / view.k, view.k, |c| {
        c.fill(0., 0., desk.0, desk.1, 0., sheet, 1.);
        let cell = c.grid(pitch);
        let (cols, rows) = (
            (w as f32 / view.k / cell).ceil() as usize + 1,
            (h as f32 / view.k / cell).ceil() as usize + 1,
        );
        c.print(0., 0., (cols, rows), pitch, 1., |i, j| {
            let at = |n: usize, from: f32, long: f32| (from + (n as f32 + 0.5) * cell) / long;
            let s = land.at(at(i, view.x, desk.0), at(j, view.y, desk.1));
            match skin.light {
                Some(l) => l.printed(s, skin.hue),
                None => Tone::new(lit(s), ink(s)),
            }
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
    let v = ((s.light * (1. - 0.36 * land) - 0.18) / 0.62).clamp(0., 1.);
    let v = 0.8 * v.powf(1.35);
    v + (1. - v) * sunny(s)
}
/// How much of a place is the sun itself.
fn sunny(s: Spot) -> f32 {
    ((s.light - 0.85) / 0.05).clamp(0., 1.)
}
/// Where a place is between the shade and the light round the sun.
fn shine(s: Spot) -> f32 {
    ((s.light - 0.25) / 0.5).clamp(0., 1.)
}
fn ink(s: Spot) -> u32 {
    mix(0x5d5b72, 0xf3f1ff, shine(s))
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
