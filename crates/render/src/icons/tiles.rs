//! The tile Sable's own tools stand on.
//!
//! One body carries every tool, so the Dock, Search and the Notch show one
//! family. The style decides what it is made of: Sable pours it from dark
//! glass, Dither prints it, and Focus draws a line round it. The glass and
//! the print are lit from below in the tool's own colour, low at rest and
//! rising under the pointer.
use super::*;
use crate::halftone::threshold;

/// How tools are finished: the style they belong to, and the choice of
/// widget icons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ToolFinish {
    world: World,
    icons: FocusIcons,
    contrast: bool,
    accent: u32,
}
impl Default for ToolFinish {
    fn default() -> Self {
        Self::of(&Palette::solid(0, 0))
    }
}
impl ToolFinish {
    fn of(p: &Palette) -> Self {
        Self {
            world: World::of(p),
            icons: p.widget_icons,
            contrast: p.contrast,
            accent: p.widget_accent,
        }
    }
}
impl Renderer {
    /// Finish the tools the way these preferences ask. `suite` is drawn in
    /// places that carry no palette, so the renderer keeps it. Says whether
    /// pictures of the tools made before now are out of date.
    pub fn set_tools(&self, prefs: &Preferences) -> bool {
        let finish = ToolFinish {
            world: if prefs.desktop_focus() {
                World::Line
            } else if prefs.dither() > 0. {
                World::Cells
            } else {
                World::Gel
            },
            icons: prefs.widget_finish(),
            contrast: prefs.increase_contrast,
            accent: prefs.accent.ramp().live,
        };
        self.tools.replace(finish) != finish
    }
}

/// One hue for each kind of thing, the same wherever it is shown: voice is
/// coral, pictures orange, time amber, sound teal, connections and files
/// blue, the screen indigo, the machine steel. The rest are Sable's own and
/// wear the accent.
fn dye(glyph: Glyph, accent: u32) -> u32 {
    use Glyph::*;
    match glyph {
        Wifi | Bluetooth | Network | Ethernet | Airplane | External => 0x3d9bff,
        Search | Folder | FolderOpen | File | Image | Copy | Shelf | Tray | Cloud | Weather => {
            0x4aacff
        }
        Volume | VolumeLow | Mute | Headphones | Agents | TextScan | Shield => 0x2fc9b5,
        Wave | Mic | MicOff | Reply | Calendar => 0xff6b7c,
        Camera | Video | Timer => 0xff9a3d,
        Sun | Night | Clock | Alarm | Memo => 0xffb23e,
        Moon | Display | DisplayOff | BellOff | Window | Keyboard | Sliders => 0x7d86ff,
        Film | Vitals | Battery => 0x62d27c,
        Music => 0xe079f2,
        Record => 0xff4557,
        Gear | Drive | Chip => 0x9fb0d8,
        _ => accent,
    }
}

/// The least pixels a tile is drawn at. A smaller mark needs all of them.
const TILE: f32 = 15.9;
/// Where a tile stands and how it is lit.
struct Tile {
    x: f32,
    y: f32,
    w: f32,
    r: f32,
    hue: u32,
    /// The width of its edge: one pixel, or more on a very large tile.
    line: f32,
    /// How far its light has risen under the pointer.
    lift: f32,
    /// On: the whole tile is the light.
    lit: bool,
}

impl Canvas<'_> {
    /// Sable's small tool icons. App artwork and provider marks retain their
    /// own silhouettes. The symbol stays the same when the finish changes.
    pub fn widget_icon(&self, glyph: Glyph, x: f32, y: f32, size: f32, p: Palette, lit: bool) {
        self.widget_tile(glyph, (x, y, size), p, lit, (0., 0.))
    }
    /// The same tile with its glyph held in a pose: how far out it is, and
    /// the clock it moves on while it is held.
    pub fn widget_pose(
        &self,
        glyph: Glyph,
        x: f32,
        y: f32,
        size: f32,
        p: Palette,
        pose: (f32, f32),
    ) {
        self.widget_tile(glyph, (x, y, size), p, false, pose)
    }
    fn widget_tile(
        &self,
        glyph: Glyph,
        (x, y, size): (f32, f32, f32),
        p: Palette,
        lit: bool,
        pose: (f32, f32),
    ) {
        let r = self.pill(size).min(size * 0.34);
        let finish = ToolFinish::of(&p);
        // Among text an outline stands alone, without a tile.
        if finish.icons == FocusIcons::Outline {
            return self.bare(glyph, (x, y, size, r), finish, lit);
        }
        self.tool(glyph, (x, y, size, r), finish, lit, pose)
    }
    /// A mark with no tile, and a plain plate under it while it is on.
    fn bare(
        &self,
        glyph: Glyph,
        (x, y, w, r): (f32, f32, f32, f32),
        finish: ToolFinish,
        lit: bool,
    ) {
        let ink = if finish.contrast || !lit || self.is_pale() {
            WHITE
        } else {
            finish.accent
        };
        if lit {
            self.fill(x, y, w, w, r, ink, 0.15);
            self.ring(x, y, w, w, r, ink, 0.8, self.px)
        }
        let size = w / self.px;
        let m = if size < TILE {
            0.
        } else {
            (size * 0.095).round() * self.px
        };
        self.glyph(glyph, x + m, y + m, w - 2. * m, ink)
    }
    pub fn suite(&self, i: usize, x: f32, y: f32, w: f32) {
        self.suite_pose(i, x, y, w, 0., 0., 1.)
    }
    /// One of the tools in its fixed place: Dictate, Capture, Search,
    /// Settings, drives, sound, media, clips, Ask, the web, Record and the
    /// Hub. `amp` and `t` hold the pose under the pointer, and `level` is how
    /// loud the sound is.
    pub fn suite_pose(&self, i: usize, x: f32, y: f32, w: f32, amp: f32, t: f32, level: f32) {
        let glyph = match i {
            0 => Glyph::Wave,
            1 => Glyph::Camera,
            2 => Glyph::Search,
            3 => Glyph::Gear,
            4 => Glyph::Drive,
            5 if level <= 0. => Glyph::Mute,
            5 if level < 0.4 => Glyph::VolumeLow,
            5 => Glyph::Volume,
            6 => Glyph::Music,
            7 => Glyph::Film,
            9 => Glyph::Network,
            10 => Glyph::Record,
            11 => Glyph::Hub,
            _ => Glyph::Sparkles,
        };
        let finish = ToolFinish {
            accent: self.r.finish.get()[0],
            ..self.r.tools.get()
        };
        // An opaque tile is a picture and keeps its colours under a contrast
        // theme. One that is only lines takes the ink of the theme.
        let opaque =
            finish.world != World::Line && finish.icons != FocusIcons::Outline && !finish.contrast;
        let _own = (opaque && self.theme().is_some()).then(|| self.own_colours());
        self.tool(glyph, (x, y, w, w * 0.27), finish, false, (amp, t))
    }
    fn tool(
        &self,
        glyph: Glyph,
        (x, y, w, r): (f32, f32, f32, f32),
        finish: ToolFinish,
        lit: bool,
        pose: (f32, f32),
    ) {
        let (size, accent) = (w / self.px, finish.accent);
        if size < TILE {
            return self.bare(glyph, (x, y, w, r), finish, lit);
        }
        // A tile that is growing passes between pixels. One at rest does not.
        let set = self
            .set_down(x, y)
            .filter(|_| (size - size.round()).abs() < 0.02);
        let free = set.is_none();
        let (x, y) = set.unwrap_or((x, y));
        // Small tiles give more of themselves to the mark.
        let m = (size * 0.235 - 1.8).max(1.);
        let m = (if free { m } else { m.round() }) * self.px;
        let cast = |n: u32, drop: f32| {
            let at = (x + m, y + m, w - 2. * m);
            let whole = finish.world == World::Cells;
            self.held(glyph, pose, at, n, (free, whole), drop)
        };
        let mark = |n: u32| cast(n, 0.);
        let tile = Tile {
            x,
            y,
            w,
            r,
            hue: if finish.icons == FocusIcons::Accent || lit {
                accent
            } else {
                mix(dye(glyph, accent), accent, 0.08)
            },
            line: (size / 44.).round().max(1.) * self.px,
            lift: pose.0.clamp(0., 1.),
            lit,
        };
        if finish.contrast {
            if lit {
                self.fill(x, y, w, w, r, WHITE, 1.);
                return mark(INK);
            }
            // A magnified tile stands over the desktop, where a mark with
            // nothing behind it is lost.
            self.fill(x, y, w, w, r, INK, 1.);
            self.edge(&tile, WHITE, 1., tile.line * 1.5);
            return mark(WHITE);
        }
        if finish.icons == FocusIcons::Outline {
            self.edge(&tile, WHITE, 0.24 + 0.2 * tile.lift, tile.line);
            return mark(WHITE);
        }
        if finish.world == World::Line {
            return self.line_tile(&tile, mark);
        }
        // The tile is opaque and owns its light, even on pale glass.
        self.inked(false, || {
            if lit {
                self.lit_tile(&tile, finish.world);
                let bright = luminance(tile.hue) > 0.3;
                return mark(if bright { INK } else { WHITE });
            }
            if finish.world == World::Cells {
                self.cell_tile(&tile);
                return mark(WHITE);
            }
            self.gel_tile(&tile);
            // The mark stands a little off the glass.
            cast(mix(tile.hue, WHITE, 0.9), tile.line)
        })
    }
    /// The tile under a provider's mark: the same body with its lamp off, so
    /// the only colour on it is the provider's. Says where it was set down.
    pub(super) fn brand_tile(&self, x: f32, y: f32, w: f32) -> (f32, f32) {
        let finish = self.r.tools.get();
        let (x, y) = self.set_down(x, y).unwrap_or((x, y));
        let tile = Tile {
            x,
            y,
            w,
            r: w * 0.26,
            hue: 0x8a8a9c,
            line: (w / self.px / 44.).round().max(1.) * self.px,
            lift: 0.,
            lit: false,
        };
        let flat = |n: u32, edge: f32| {
            self.fill(x, y, w, w, tile.r, n, 1.);
            self.edge(&tile, WHITE, edge, tile.line)
        };
        match finish.world {
            _ if finish.contrast => flat(0, 1.),
            World::Cells => flat(0x0b0b0e, 0.19),
            World::Line => flat(0x151519, 0.17),
            World::Gel => {
                self.fill(x, y + tile.line, w, w, tile.r, 0x05060c, 0.42);
                let body = [(0., 0x373741, 1.), (0.5, 0x1d1d24, 1.), (1., 0x15151b, 1.)];
                self.linear(x, y, w, w, tile.r, false, &body);
                let lip = [
                    (0., WHITE, 0.44),
                    (0.22, WHITE, 0.14),
                    (0.8, WHITE, 0.07),
                    (1., WHITE, 0.26),
                ];
                let (half, in_) = (tile.line / 2., w - tile.line);
                self.ring_linear(
                    x + half,
                    y + half,
                    in_,
                    in_,
                    tile.r - half,
                    &lip,
                    1.,
                    tile.line,
                )
            }
        }
        (x, y)
    }
    /// The nearest whole pixel to a place, if the canvas is only moved.
    pub(super) fn set_down(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let mut m = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut m) }
        let moved = m.M11 == 1. && m.M22 == 1. && m.M12 == 0. && m.M21 == 0.;
        moved.then(|| (self.snap(x + m.M31) - m.M31, self.snap(y + m.M32) - m.M32))
    }
    /// A line just inside the side of a tile, on whole pixels.
    fn edge(&self, t: &Tile, n: u32, a: f32, line: f32) {
        let half = line / 2.;
        let (w, r) = (t.w - line, t.r - half);
        self.ring(t.x + half, t.y + half, w, w, r, n, a, line)
    }
    /// Dark glass over a lamp. The light pools at the foot and is gone by
    /// the sides, so the tile is lit without a ring round it.
    fn gel_tile(&self, t: &Tile) {
        let &Tile {
            x,
            y,
            w,
            r,
            hue,
            line,
            lift,
            ..
        } = t;
        self.fill(x, y + line, w, w, r, 0x05060c, 0.42);
        let body = [
            (0., mix(0x363640, hue, 0.1), 1.),
            (0.5, mix(0x1b1b22, hue, 0.05), 1.),
            (1., mix(0x101015, hue, 0.1), 1.),
        ];
        self.linear(x, y, w, w, r, false, &body);
        let pool = [
            (0., mix(hue, WHITE, 0.4), 1.),
            (0.3, hue, 0.92),
            (0.6, hue, 0.4),
            (0.82, hue, 0.1),
            (1., hue, 0.),
        ];
        self.radial(
            x,
            y,
            w,
            w,
            r,
            (x + w * 0.5, y + w * 1.12),
            (w * 0.63, w * (0.73 + 0.16 * lift)),
            &pool,
            0.84 + 0.16 * lift,
        );
        // The thickness of the glass: light held along its upper lip, and
        // the lamp's own colour along the lower one.
        let lip = [
            (0., WHITE, 0.44),
            (0.18, WHITE, 0.13),
            (0.4, WHITE, 0.03),
            (0.76, WHITE, 0.02),
            (0.88, mix(hue, WHITE, 0.4), 0.2),
            (1., mix(hue, WHITE, 0.62), 0.85),
        ];
        let (half, in_) = (line / 2., w - line);
        self.ring_linear(x + half, y + half, in_, in_, r - half, &lip, 1., line)
    }
    /// A near-black tile with a hairline round it. Its light is marks on the
    /// screen's own grid, and more of them arrive as it rises.
    fn cell_tile(&self, t: &Tile) {
        let &Tile { x, y, w, r, .. } = t;
        self.fill(x, y, w, w, r, 0x0b0b0e, 1.);
        let size = w / self.px;
        let pitch = if size < 44. {
            2.
        } else if size < 90. {
            3.
        } else {
            4.
        };
        let count = (size / pitch) as usize;
        let steps = (t.lift * 4.).round();
        let cells = count as f32;
        let corner = r / self.px / pitch;
        self.print_mask(
            self.r.pattern.get().into(),
            (x + w / 2., y + w / 2.),
            (count, count),
            pitch * self.px,
            (t.hue, 1.),
            &[0x71_1e, steps as u32],
            |i, j| {
                let (u, v) = (i as f32 + 0.5, j as f32 + 0.5);
                // A mark that the corner or the hairline would cut is left out.
                let side = |v: f32| (v - cells / 2.).abs() + 0.5 - (cells / 2. - corner);
                let (dx, dy) = (side(u), side(v));
                let room = corner - 1. / pitch;
                if dx.max(dy) > room || dx.max(0.).hypot(dy.max(0.)) > room {
                    return 0.;
                }
                let far =
                    ((u / cells - 0.5) / 0.72).hypot((1.08 - v / cells) / (0.62 + 0.09 * steps));
                let light = (1. - far).max(0.) * 1.5;
                if light < 0.1 || light < threshold(i, j) * 0.92 {
                    0.
                } else {
                    light.min(1.)
                }
            },
        );
        self.edge(t, mix(WHITE, t.hue, 0.3), 0.17 + 0.2 * t.lift, t.line)
    }
    /// One quiet edge, and the mark drawn in its own colour.
    fn line_tile(&self, t: &Tile, mark: impl FnOnce(u32)) {
        let &Tile {
            x, y, w, r, hue, ..
        } = t;
        if t.lit {
            self.fill(x, y, w, w, r, hue, 0.22);
            self.edge(t, hue, 0.95, t.line)
        } else {
            self.fill(x, y, w, w, r, WHITE, 0.045 + 0.035 * t.lift);
            self.edge(t, WHITE, 0.15 + 0.13 * t.lift, t.line)
        }
        let tone = if self.is_pale() {
            mix(hue, INK, 0.5)
        } else {
            mix(hue, WHITE, 0.34)
        };
        self.inked(false, || mark(tone))
    }
    /// On: the whole tile is the light, and the mark is cut in whichever ink
    /// reads against it.
    fn lit_tile(&self, t: &Tile, world: World) {
        let &Tile {
            x, y, w, r, hue, ..
        } = t;
        if world == World::Cells {
            return self.fill(x, y, w, w, r, hue, 1.);
        }
        self.fill(x, y + t.line, w, w, r, 0x05060c, 0.42);
        let body = [(0., mix(hue, WHITE, 0.16), 1.), (1., hue, 1.)];
        self.linear(x, y, w, w, r, false, &body);
        let (half, in_) = (t.line / 2., w - t.line);
        let lip = [(0., WHITE, 0.62), (0.5, WHITE, 0.2), (1., WHITE, 0.34)];
        self.ring_linear(x + half, y + half, in_, in_, r - half, &lip, 1., t.line)
    }
}
