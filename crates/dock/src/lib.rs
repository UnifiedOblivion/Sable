use render::*;
use std::{cell::RefCell, f32::consts::PI, sync::Arc};
const MAX_TOOLS: usize = 4;

pub const UTILITY: &str = "dock:utility";
/// Integrated: the weather's share of the row, beside the clock's 88 or 65.
const WEATHER_WIDTH: f32 = 83.;
/// Separate: how far an instrument well sits from the panel's edges and from
/// the icons, and the space between two wells.
const WELL_INSET: f32 = 8.;
const WELL_GAP: f32 = 6.;
/// The plate the pointer lays under an instrument that has no well: how far
/// it sits from the ends of the wing, and the space between two plates.
const PLATE_INSET: f32 = 6.;
const PLATE_GAP: f32 = 4.;
/// Dial: the space on either side of a face and its reading, the space
/// between the two, and the room a reading is given.
const DIAL_PAD: f32 = 11.;
const DIAL_GAP: f32 = 8.;
const DIAL_READING: (f32, f32) = (40., 58.);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Utility {
    Weather,
    Clock,
}
pub const WIDTH: f32 = 1180.;
pub const HEIGHT: f32 = FLOOR + 24.;
pub const NAMES: [&str; 4] = ["Dictate", "Capture", "Search", "Settings"];
/// Room for a 54 px tile at 180% plus lift, launch bounce and its label.
/// FLOOR anchors the window, so the extra space is entirely above the Dock.
const BASE: f32 = 196.;
/// Lower edge of the panel. The window is placed from this line.
pub const FLOOR: f32 = BASE + 20.;
/// Line the running marks sit on. They belong to their icons, so they are
/// close under them, and what is printed on the shelf passes below them.
const MARK: f32 = BASE + 6.;
/// How much of the panel's foot Dither may print on: two rows of dots, with
/// a dot's width of clear panel between them and the marks.
const PRINTED: f32 = 8.;
/// Seconds a launched app may take to show a window before its light gives up.
const PATIENCE: f32 = 8.;
/// The colour of an app that asks for its user, on a dark sheet and a pale one.
const ASKS: (u32, u32) = (0xffbf45, 0xa85f00);

/// How far the label's pointer reaches below its body.
const POINTER: f32 = 5.5;
/// The colour of a destructive target: the Recycle Bin taking a file.
const ROSE: u32 = 0xe87c86;
/// Why a pin is refused when every place is taken.
pub const FULL: &str = "The Dock is full";
/// Why something that is not a file or an app is refused.
pub const FILES_ONLY: &str = "Only files and apps";
/// Why the Recycle Bin refuses what is held over it.
pub const BIN_REFUSES: &str = "Can’t go in the bin";
/// A launch hop is three arcs. Each lasts 56% as long as the one before
/// and reaches 31% of its height, like a ball with some give.
const HOP: (f32, f32, f32) = (0.34, 0.56, 0.31);
fn hop_time(count: u8) -> f32 {
    HOP.0
        * match count {
            1 => 1.,
            2 => 1. + HOP.1,
            _ => 1. + HOP.1 + HOP.1 * HOP.1,
        }
}
/// How hard a hop lands between two times, as a share of the first landing.
/// Nought while it is in the air.
fn landing(from: f32, to: f32) -> f32 {
    (1..=3)
        .rev()
        .find(|n| from < hop_time(*n) && to >= hop_time(*n))
        .map_or(0., |n| HOP.2.powi(n as i32 - 1))
}
/// A light with no edge to it: one in the middle, nought at `reach`.
fn bump(d: f32, reach: f32) -> f32 {
    let t = (d / reach.max(1.)).clamp(-1., 1.);
    (1. - t * t) * (1. - t * t)
}
/// Initial space for every persistent tile. Temporary apps grow the rows
/// only when the window list changes, never inside a frame.
const TILES: usize = MAX_TOOLS + MAX_PINS;

#[derive(Clone)]
pub struct Row<T, const N: usize>(Vec<T>);
impl<T: Default + Copy, const N: usize> Default for Row<T, N> {
    fn default() -> Self {
        Self(vec![T::default(); N])
    }
}
impl<T: Default + Copy, const N: usize> Row<T, N> {
    /// Follow the tiles to their new places. Tile `i` was tile `from[i]`, or
    /// is new. What comes before `base` belongs to the tools and stays.
    fn follow(
        &mut self,
        from: &[Option<usize>],
        base: usize,
        count: usize,
        fresh: impl Fn(usize) -> T,
    ) {
        let old = self.0.clone();
        self.0.resize(count, T::default());
        for (i, from) in from.iter().enumerate() {
            self.0[base + i] = from.map_or_else(|| fresh(i), |j| old[base + j])
        }
    }
}
impl<T, const N: usize> std::ops::Deref for Row<T, N> {
    type Target = [T];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T, const N: usize> std::ops::DerefMut for Row<T, N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
/// Width of a gap spacer and of a divider, in shares of an icon's step.
const GAP_WIDTH: f32 = 0.5;
const DIVIDER_WIDTH: f32 = 0.36;
pub const VOLUME: &str = "widget:volume";
pub const MEDIA: &str = "widget:media";
pub const SYSTEM: &str = "widget:system";
#[derive(Default, Clone)]
pub struct Tile {
    pub open_only: bool,
    pub id: String,
    pub name: String,
    pub icon: Option<Arc<Image>>,
    pub windows: usize,
    /// One of its windows is the one in use.
    pub front: bool,
    /// One of its windows asks for its user, as a flashing taskbar button does.
    pub asks: bool,
    pub kind: ItemKind,
    /// How a spacer is drawn.
    pub style: SpacerStyle,
    /// What a widget shows: the volume from 0 to 1.
    pub level: f32,
    /// What a widget shows: sound on for the volume, playing for the media.
    pub on: bool,
}
impl Tile {
    /// Width in shares of an icon's step. Everything but a spacer is 1.
    pub fn weight(&self) -> f32 {
        match (self.kind, self.style) {
            (ItemKind::Spacer, SpacerStyle::Gap) => GAP_WIDTH,
            (ItemKind::Spacer, SpacerStyle::Divider) => DIVIDER_WIDTH,
            _ => 1.,
        }
    }
    pub fn spacer(&self) -> bool {
        self.kind == ItemKind::Spacer
    }
    pub fn same(&self, other: &Self) -> bool {
        self.open_only == other.open_only
            && self.id == other.id
            && self.name == other.name
            && match (&self.icon, &other.icon) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            && self.windows == other.windows
            && self.front == other.front
            && self.asks == other.asks
            && self.kind == other.kind
            && self.style == other.style
            && self.level.to_bits() == other.level.to_bits()
            && self.on == other.on
    }
    /// A click on this tile starts something that takes a moment to show.
    fn hops(&self) -> bool {
        self.kind.launches() || self.kind == ItemKind::Shortcut
    }
}
#[derive(Default, Clone, Copy)]
pub struct Slot {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}
impl Slot {
    fn left(&self) -> f32 {
        self.x - self.size * 0.5
    }
    fn right(&self) -> f32 {
        self.x + self.size * 0.5
    }
}
pub struct Layout {
    pub slots: Arc<Vec<Slot>>,
    pub left: f32,
    pub divider: f32,
    pub right: f32,
    pub top: f32,
    pub marker: Option<f32>,
}
/// Resting icon edge and the space between icons, after fitting the row
/// to the window.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub icon: f32,
    pub gap: f32,
}
impl Metrics {
    pub fn step(self) -> f32 {
        self.icon + self.gap
    }
    /// Upper edge of the panel.
    pub fn top(self) -> f32 {
        BASE - self.icon - 10.
    }
}
/// What letting go of a dragged tile does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Act {
    /// Put the pin in another place.
    #[default]
    Move,
    /// Keep an app that is only open on the Dock.
    Pin,
    /// Take the pin off: it is held well above the Dock.
    Remove,
    /// Nothing. There is no room for another pin.
    Full,
    /// Nothing. It goes back to where it was.
    Stay,
}
#[derive(Clone, Copy)]
pub struct Drag {
    pub from: usize,
    pub to: usize,
    pub x: f32,
    pub y: f32,
    pub act: Act,
}
/// Quantized 9 × 9 LED intensities for active Dock agent badges (`Working` and
/// `Waiting`). Equal values render pixel-identical output while the Dock is settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadgeLights {
    working: Option<[u8; 81]>,
    waiting: Option<[u8; 81]>,
}
#[derive(Clone, Copy)]
struct SlotContext {
    top: f32,
    h: f32,
    clear: f32,
    shade: f32,
    dither: f32,
    hue: u32,
    tint: f32,
    /// How still the row is, nought to one. See `Dock::seat`.
    still: f32,
}
#[derive(Clone, Copy)]
struct SlotParts {
    body: bool,
    badge: bool,
    indicator: bool,
}
impl SlotParts {
    const ALL: Self = Self {
        body: true,
        badge: true,
        indicator: true,
    };
}
#[derive(Default)]
pub struct Dock {
    pub agents: Arc<[AgentSession]>,
    pub agent_now: u64,
    /// Effective reduced motion from the last update (including Windows Reduced Motion).
    pub reduced: bool,
    /// True after [`Self::update`] when the Dock is otherwise completely settled
    /// and only animated agent badges are driving frame updates.
    pub ambient_badge_only: bool,
    pub prefs: Preferences,
    pub grace: f32,
    pub tooltip: String,
    tip_source: String,
    /// The name the label had before this one, how far this one has taken
    /// its place, and which way the label was going.
    tip_was: String,
    tip_pass: Spring,
    tip_way: f32,
    /// Pixels of the last picture in one unit, for the glass under the label.
    grid: std::cell::Cell<f32>,
    tip_w: Spring,
    tip_fit: RefCell<(String, f32)>,
    pub tip_alpha: Spring,
    pub tip_x: Spring,
    pub tip_y: f32,
    pub dock_hover_alpha: Spring,
    pub highlight: Hover<usize>,
    pub last_hover: Option<f32>,
    pub hover: Option<f32>,
    pub down: Option<(usize, f32, f32)>,
    pub drag: Option<Drag>,
    pub drop_x: Option<f32>,
    /// Where something is held that the Dock will not take, and why not.
    pub refused: Option<(f32, &'static str)>,
    /// How far a tile being taken off has gone to the pointer's own height.
    away: Spring,
    /// The tile that was let go, where, and how far it still is from its place.
    landing: Option<(String, Slot)>,
    settle: Spring,
    /// How far the label has turned to the colour of a removal or a refusal.
    warn: Spring,
    pub apps: Vec<Tile>,
    // Hit tests and paint usually borrow this buffer one after another.
    // A caller holding a snapshot keeps its old coordinates via copy on write.
    slots: RefCell<Arc<Vec<Slot>>>,
    pub amounts: Row<Spring, TILES>,
    optics: Row<Spring, TILES>,
    icon_time: f32,
    /// How far each icon is squashed: one while it is held down, a little
    /// under nought as it springs back. Paint only. Hit tests never see it.
    pub press: Row<Spring, TILES>,
    /// Where the light on a glass rim has gone after the pointer, as a share
    /// of the panel's width. Nought is its resting place, the upper left.
    light: Spring,
    /// Time the light still owes. Balanced motion moves it every other frame.
    light_wait: f32,
    /// How far the wave still has to travel to a pointer that left and came
    /// back somewhere else while the row was up.
    catch: Spring,
    /// The pointer was over the Dock at the last update.
    tracked: bool,
    pub gaps: [Spring; MAX_PINS + 1],
    pub appear: Row<Spring, MAX_PINS>,
    pub span: Spring,
    pub lift: Spring,
    /// Horizontal tracking has its own time constant, independent of entry.
    pub focus: Spring,
    /// Share of the chosen magnification in effect, from 0 to 1.
    pub engage: Spring,
    /// Time into a launch hop and its strength, per tile. Zero is idle.
    hops: Row<(f32, f32), TILES>,
    run: Row<Spring, MAX_PINS>,
    multi: Row<Spring, MAX_PINS>,
    front: Row<Spring, MAX_PINS>,
    asks: Row<Spring, MAX_PINS>,
    /// Seconds since a launch that has shown no window yet. Zero is none.
    wait: Row<f32, MAX_PINS>,
    /// The agent state each badge shows, and how far it has landed.
    badges: Row<(Option<AgentStatus>, Spring), MAX_PINS>,
    /// True after [`Self::update`] when the light of a launch is all that
    /// moves. It steps with the badges' lights.
    pub launch_light_only: bool,
    /// How far a widget's own picture has moved toward what it shows now:
    /// the volume bar's length, the media bars' height.
    shown: Row<Spring, MAX_PINS>,
    /// Distance still to travel after an icon size or spacing change.
    resize: (Spring, Spring),
    wing_delta: Spring,
    sky_motion: Spring,
    pub weather: Option<(WeatherSky, String)>,
    pub short_date: String,
    utility_down: Option<Utility>,
    /// How lit each instrument is under the pointer: the weather, then the
    /// clock. Each fades on its own, so the light passes from one to the
    /// other without either moving.
    utility_hot: [Spring; 2],
    /// Press feedback stays with the instrument that received the press.
    utility_press: [Spring; 2],
    departures: Vec<(Tile, Slot, Spring)>,
    was: DockShape,
    reshape: Spring,
    /// The accent the hover light is cast in. Zero is the suite's violet.
    pub accent: u32,
    /// A window preview is open above the dock, so the name chip stays away.
    pub previewing: bool,
    /// The tile a dragged file would land on, where one takes drops: the
    /// Recycle Bin. It lights up while the file is over it.
    pub drop_on: Option<usize>,
    drop_glow: Spring,
}
thread_local! {
    /// Grey copies of the app icons, made once per picture and shared by
    /// every Dock: each display's Dock shows the same pins.
    static MONO: RefCell<Vec<(usize, Arc<Image>)>> = const { RefCell::new(Vec::new()) };
}
/// How the wave returns: spring stiffness, and the pause before it starts.
/// A critically damped spring covers 90% of its travel at `w * t = 3.89`,
/// and the return clock runs 1.56 times fast, so a target time fixes both.
fn return_curve(ms: f32) -> (f32, f32) {
    let t = ms / 1000.;
    let delay = (t * 0.215).clamp(0.03, 0.16);
    (3.89 / (1.56 * (t - delay)), delay)
}
impl Dock {
    /// Steps the wave spans on each side: one more than the neighbours that
    /// rise, so the last of them still has somewhere to fall to.
    fn span_steps(&self) -> f32 {
        self.prefs.hover_reach.min(4) as f32 + 1.
    }
    /// Deform the resting boundaries of a cell rather than scaling icons
    /// independently. Each pair of neighbours shares one boundary. Its
    /// displacement is zero under the cursor and flat beyond the last
    /// neighbour. Normalise to one icon of growth at the centre and the
    /// same total expansion as the other profiles, even on a dense Dock.
    fn boundary(distance: f32, span: f32, frequency: f32) -> f32 {
        let angle = (distance * frequency).clamp(-PI * 0.5, PI * 0.5);
        0.5 * span * angle.sin()
    }
    fn exit_curve(&self) -> (f32, f32) {
        match self.prefs.exit_smoothness {
            ExitSmoothness::Gentle => (6.2, 0.110),
            ExitSmoothness::Balanced => (10.5, 0.070),
            ExitSmoothness::Crisp => (18., 0.035),
            ExitSmoothness::UltraGentle => return_curve(720.),
            ExitSmoothness::Custom => return_curve(self.prefs.return_ms.clamp(120, 900) as f32),
        }
    }
    /// The panel's outline in the window, for the glass behind it.
    pub fn outline(&self) -> Outline {
        let l = self.layout();
        Self::figure(self.prefs.dock_shape, l.left, l.right, l.top).0
    }
    /// Top centre of a tile, where a window preview hangs from.
    pub fn anchor(&self, index: usize) -> Option<(f32, f32)> {
        self.layout()
            .slots
            .iter()
            .find(|s| s.index == index)
            .map(|s| (s.x, s.y))
    }
    fn figure(shape: DockShape, left: f32, right: f32, top: f32) -> (Outline, f32) {
        let (w, h) = (right - left, FLOOR - top);
        if shape != DockShape::Nook {
            let r = if shape == DockShape::Pill {
                h / 2.
            } else {
                (h * 0.245).clamp(11., 20.)
            };
            return (
                Outline::Round {
                    x: left,
                    y: top,
                    w,
                    h,
                    r,
                },
                r,
            );
        }
        // The Nook grows out of the screen edge. Concave shoulders meet the
        // edge, so it reads as one piece with the bezel below it.
        let (l, r, t, b) = (left, right, top, FLOOR);
        let (start, path) = Self::shoulders(l, r, t);
        (
            Outline::Path {
                x: start,
                y: b,
                path: path.to_vec(),
            },
            18.,
        )
    }
    fn shoulders(l: f32, r: f32, t: f32) -> (f32, [Path; 7]) {
        use Path::*;
        let (k, q, b) = (20., 18., FLOOR);
        (
            l - k,
            [
                Curve(l - k * 0.38, b, l, b - k * 0.38, l, b - k),
                Line(l, t + q),
                Curve(l, t + q * 0.38, l + q * 0.38, t, l + q, t),
                Line(r - q, t),
                Curve(r - q * 0.38, t, r, t + q * 0.38, r, t + q),
                Line(r, b - k),
                Curve(r, b - k * 0.38, r + k * 0.38, b, r + k, b),
            ],
        )
    }
    pub fn suite_count(&self) -> usize {
        self.prefs.dock_suite.count()
    }
    pub fn suite_slot_at(&self, index: usize) -> Option<usize> {
        self.prefs.dock_suite.slots().nth(index)
    }
    pub fn pinned_count(&self) -> usize {
        self.apps.iter().take_while(|a| !a.open_only).count()
    }
    pub fn same_apps(&self, tiles: &[Tile]) -> bool {
        let pins = tiles.iter().take_while(|t| !t.open_only).count();
        let skip = pins.saturating_sub(MAX_PINS);
        if self.apps.len() != tiles.len() - skip {
            return false;
        }
        let kept = tiles[..pins.min(MAX_PINS)].iter().chain(&tiles[pins..]);
        self.apps.iter().zip(kept).all(|(a, b)| a.same(b))
    }
    pub fn set_apps(&mut self, mut apps: Vec<Tile>) {
        let suite = self.suite_count();
        let pins = apps.iter().take_while(|t| !t.open_only).count();
        if pins > MAX_PINS {
            apps.drain(MAX_PINS..pins);
        }
        if !self
            .apps
            .iter()
            .map(|a| &a.id)
            .eq(apps.iter().map(|a| &a.id))
        {
            self.cancel();
            self.departures
                .retain(|(t, _, _)| !apps.iter().any(|a| a.id == t.id));
            let layout = self.layout();
            for (i, t) in self.apps.iter().enumerate() {
                if t.open_only && !t.spacer() && !apps.iter().any(|a| a.id == t.id) {
                    self.departures
                        .push((t.clone(), layout.slots[suite + i], Spring::new(1.)));
                }
            }
            let from: Vec<_> = apps
                .iter()
                .map(|t| self.apps.iter().position(|a| a.id == t.id))
                .collect();
            let count = apps.len().max(MAX_PINS);
            for row in [
                &mut self.appear,
                &mut self.run,
                &mut self.multi,
                &mut self.front,
                &mut self.asks,
            ] {
                row.follow(&from, 0, count, |_| Spring::default())
            }
            self.shown
                .follow(&from, 0, count, |i| Spring::new(Self::showing(&apps[i])));
            self.wait.follow(&from, 0, count, |_| 0.);
            self.badges
                .follow(&from, 0, count, |_| (None, Spring::default()));
            for row in [&mut self.amounts, &mut self.press, &mut self.optics] {
                row.0.resize(count + MAX_TOOLS, Spring::default());
            }
            self.hops
                .follow(&from, suite, count + MAX_TOOLS, |_| (0., 0.));
        }
        self.apps = apps;
    }
    /// What a widget's picture is heading for, from 0 to 1.
    fn showing(t: &Tile) -> f32 {
        match t.id.as_str() {
            VOLUME if t.on => t.level.clamp(0., 1.),
            MEDIA if t.on => 1.,
            _ => 0.,
        }
    }
    /// Width of tile `i` in shares of a step.
    fn weight(&self, i: usize) -> f32 {
        self.apps
            .get(i.wrapping_sub(self.suite_count()))
            .map_or(1., Tile::weight)
    }
    /// The widths of the pins added up. A row of apps weighs its count.
    fn pins_weight(&self) -> f32 {
        self.apps.iter().map(Tile::weight).sum()
    }
    /// The rectangle of a tile in the Dock's own coordinates, for a hit
    /// region or a menu's anchor. A spacer's is as tall as an icon.
    pub fn tile_rect(&self, index: usize) -> Option<(f32, f32, f32, f32)> {
        let m = self.metrics();
        let l = self.layout();
        let s = l.slots.iter().find(|s| s.index == index)?;
        let reach = m.gap * 0.5;
        Some((s.left() - reach, l.top, s.size + 2. * reach, FLOOR - l.top))
    }
    /// Adopt new preferences. Icon size, spacing and shape ease over from
    /// their old values instead of jumping.
    pub fn restyle(&mut self, prefs: &Preferences) {
        let old = &self.prefs;
        self.resize.0.x += old.dock_icon_size.px() - prefs.dock_icon_size.px();
        self.resize.1.x += old.dock_spacing.gap() - prefs.dock_spacing.gap();
        if old.dock_shape != prefs.dock_shape {
            self.was = old.dock_shape;
            self.reshape = Spring::new(1.);
        }
        if old.dock_suite != prefs.dock_suite {
            self.down = None;
            self.drag = None;
            self.hops.fill((0., 0.));
            self.optics.fill(Spring::default());
            self.press.fill(Spring::default());
            self.amounts.fill(Spring::default());
            self.highlight = Hover::default();
        }
        self.wing_delta.x += Self::wing(old) - Self::wing(prefs);
        self.prefs = prefs.clone();
    }
    /// Gap below the panel. The Nook always sits on the screen edge.
    pub fn bottom_offset(&self) -> f32 {
        if self.prefs.dock_shape == DockShape::Nook {
            0.
        } else {
            self.prefs.bottom_offset
        }
    }
    fn margin(&self) -> f32 {
        // The Nook's shoulders flare past its body.
        if self.prefs.dock_shape == DockShape::Nook {
            36.
        } else {
            15.
        }
    }
    /// The share of full size a Compact clock and weather are drawn at. It
    /// follows the icon size, so the one line stays in scale with the row.
    fn compact_scale(p: &Preferences) -> f32 {
        0.5 + 0.5 * p.dock_icon_size.px() / 46.
    }
    /// Widths the weather and the clock take from the row, in the order they
    /// are drawn. Layout, hit tests and paint all read these.
    fn cells(p: &Preferences) -> (f32, f32) {
        let twelve = p.clock_format == ClockFormat::Hour12;
        let (weather, clock) = match p.dock_widget_style {
            DockWidgetStyle::Integrated => (WEATHER_WIDTH, if twelve { 88. } else { 65. }),
            DockWidgetStyle::Separate => {
                // A well, a full inset where it meets the panel's edge or
                // the icons, and half the gap where it meets the other well.
                let margins =
                    |paired: bool| WELL_INSET + if paired { WELL_GAP / 2. } else { WELL_INSET };
                (
                    80. + margins(p.show_clock),
                    if twelve { 76. } else { 64. } + margins(p.show_weather),
                )
            }
            DockWidgetStyle::Compact => {
                let k = Self::compact_scale(p);
                (
                    (62. * k).round(),
                    (if twelve { 68. } else { 52. } * k).round(),
                )
            }
            DockWidgetStyle::Dial => {
                // A face or the sky, then its reading, with the same space
                // on both sides of the pair.
                let own = Self::dial_size(p) + 2. * DIAL_PAD + DIAL_GAP;
                (
                    own + DIAL_READING.0,
                    own + if twelve {
                        DIAL_READING.1
                    } else {
                        DIAL_READING.0
                    },
                )
            }
        };
        (
            if p.show_weather { weather } else { 0. },
            if p.show_clock { clock } else { 0. },
        )
    }
    /// Dial: how wide the clock's face and the sky beside it are drawn. They
    /// follow the icon size, so the two stay in scale with the row.
    fn dial_size(p: &Preferences) -> f32 {
        (p.dock_icon_size.px() * 0.5 + 15.).round()
    }
    /// Two rounded boxes set into the wing, the weather's then the clock's:
    /// left edge and width, measured from the start of the wing. Each stands
    /// `inset` from the wing's ends and `gap` from the other.
    fn insets(p: &Preferences, inset: f32, gap: f32) -> [Option<(f32, f32)>; 2] {
        let (weather, clock) = Self::cells(p);
        let lead = |paired: bool| if paired { gap / 2. } else { inset };
        [
            p.show_weather
                .then(|| (inset, weather - inset - lead(p.show_clock))),
            p.show_clock.then(|| {
                let x = weather + lead(p.show_weather);
                (x, weather + clock - inset - x)
            }),
        ]
    }
    /// The inset wells of the Separate style.
    fn wells(p: &Preferences) -> [Option<(f32, f32)>; 2] {
        if p.dock_widget_style != DockWidgetStyle::Separate {
            return [None; 2];
        }
        Self::insets(p, WELL_INSET, WELL_GAP)
    }
    /// What the pointer lights under each instrument: its well in Separate,
    /// and in the other styles a plate laid inside its cell.
    fn plates(p: &Preferences) -> [Option<(f32, f32)>; 2] {
        if p.dock_widget_style == DockWidgetStyle::Separate {
            Self::wells(p)
        } else {
            Self::insets(p, PLATE_INSET, PLATE_GAP)
        }
    }
    /// The middle of one instrument in the Dock's own coordinates: where a
    /// popover about it hangs. An instrument that is hidden answers with the
    /// middle of the wing.
    pub fn utility_anchor(&self, utility: Utility) -> f32 {
        let plate = Self::plates(&self.prefs)[utility as usize];
        let Some((x, w)) = plate.filter(|_| Self::wing(&self.prefs) > 0.) else {
            return self.utility_center();
        };
        let l = self.layout();
        let start = if self.leading() { l.left } else { l.divider };
        start + x + w * 0.5
    }
    /// The clock shows the day and the weather its conditions on a second
    /// line. Compact is one line whatever the setting says, and a panel too
    /// short for two lines drops the second.
    fn detailed(&self, h: f32) -> bool {
        self.prefs.dock_details
            && self.prefs.dock_widget_style != DockWidgetStyle::Compact
            && h >= 48.
    }
    fn wing(p: &Preferences) -> f32 {
        let (weather, clock) = Self::cells(p);
        weather + clock
    }
    pub fn utility_width(&self) -> f32 {
        (Self::wing(&self.prefs) + self.wing_delta.x).max(0.)
    }
    fn leading(&self) -> bool {
        self.prefs.clock_position == ClockPosition::Left
    }
    pub fn utility_center(&self) -> f32 {
        let l = self.layout();
        let outer = if self.leading() { l.left } else { l.right };
        (outer + l.divider) * 0.5
    }
    pub fn utility_at(&self, x: f32) -> Option<Utility> {
        let width = self.utility_width();
        if width < 1. || Self::wing(&self.prefs) == 0. {
            return None;
        }
        let l = self.layout();
        let start = if self.leading() { l.left } else { l.divider };
        let offset = x - start;
        if !(0. ..=width).contains(&offset) {
            return None;
        }
        let (weather, _) = Self::cells(&self.prefs);
        if self.prefs.show_weather && (offset < weather || !self.prefs.show_clock) {
            Some(Utility::Weather)
        } else {
            Some(Utility::Clock)
        }
    }
    pub fn finish_utility(&mut self, x: f32) -> Option<Utility> {
        let down = self.utility_down.take()?;
        (self.utility_at(x) == Some(down)).then_some(down)
    }
    pub fn metrics(&self) -> Metrics {
        let p = &self.prefs;
        let icon = p.dock_icon_size.px() + self.resize.0.x;
        let gap = p.dock_spacing.gap() + self.resize.1.x;
        // A full row of large icons is wider than the window. Scale the row
        // so it fits with the magnification wave at its widest.
        let count = self.suite_count() as f32 + self.pins_weight().max(self.span.x);
        let need = count * (icon + gap) + self.span_steps() * icon * p.magnification;
        let room = WIDTH - 2. * self.margin() - 21. - self.utility_width();
        let k = (room / need).min(1.);
        Metrics {
            icon: icon * k,
            gap: gap * k,
        }
    }
    pub fn center(&self, i: usize) -> f32 {
        // Widths before this tile, then half its own, measured from the
        // middle of the row. With no spacer every width is one step.
        let before: f32 = (0..i).map(|k| self.weight(k)).sum();
        let total = self.suite_count() as f32 + self.pins_weight();
        (WIDTH
            + if self.leading() {
                self.utility_width()
            } else {
                -self.utility_width()
            })
            / 2.
            + (before + self.weight(i) / 2. - total / 2.) * self.metrics().step()
    }
    pub fn index(&self) -> Option<usize> {
        let x = self.hover?;
        // A button or preview event can arrive between display frames. In
        // direct tracking each boundary moves *away* from the current pointer:
        // its resting side of x already tells us which cell will contain x.
        // Keep using visible geometry during insertions, drags and filtering.
        if self.prefs.hover_curve == HoverCurve::Dock
            && self.prefs.dock_tracking_ms == 0
            && self.focus.x != x
            && self.catch.x == 0.
            && self.drag.is_none()
            && self.drop_x.is_none()
            && self
                .apps
                .iter()
                .enumerate()
                .all(|(i, _)| self.appear[i].x == 1.)
            && (self.span.x - self.pins_weight()).abs() < 0.001
        {
            let step = self.metrics().step();
            let mut edge = self.center(0) - self.weight(0) * step * 0.5;
            if x < edge {
                return None;
            }
            for i in 0..self.suite_count() + self.apps.len() {
                edge += self.weight(i) * step;
                if x <= edge {
                    return self.selectable(i).then_some(i);
                }
            }
            return None;
        }
        // Each icon owns half the gap on either side, so the highlight has
        // no dead strip to flicker over between two icons.
        let reach = self.metrics().gap * 0.5;
        self.layout()
            .slots
            .iter()
            .find(|s| x >= s.left() - reach && x <= s.right() + reach)
            .filter(|s| self.selectable(s.index))
            .map(|s| s.index)
    }
    fn selectable(&self, i: usize) -> bool {
        !self
            .apps
            .get(i.wrapping_sub(self.suite_count()))
            .is_some_and(|a| a.open_only && a.spacer())
    }
    pub fn insertion(&self, x: f32) -> usize {
        // Use the resting centers both before and after the preview gap opens.
        // Measuring against shifted neighbors would flip the slot under the cursor.
        (0..self.pinned_count())
            .take_while(|i| self.center(self.suite_count() + *i) < x)
            .count()
    }
    pub fn start(&mut self, x: f32, y: f32) {
        self.hover = Some(x);
        let index = self.index();
        self.utility_down = if index.is_none() {
            self.utility_at(x)
        } else {
            None
        };
        self.down = index.map(|i| (i, x, y));
    }
    pub fn pointer(&mut self, x: f32, y: f32) {
        self.hover = Some(x);
        let Some((i, sx, sy)) = self.down else { return };
        if i < self.suite_count() || (self.drag.is_none() && (x - sx).hypot(y - sy) <= 6.) {
            return;
        }
        let from = i - self.suite_count();
        let (pins, m) = (self.pinned_count(), self.metrics());
        if self.apps[from].open_only && self.apps[from].spacer() {
            return;
        }
        if self.drag.is_none() {
            self.lift = Spring::default();
            self.away = Spring::default();
            self.gaps = [Spring::default(); MAX_PINS + 1];
            if let Some(gap) = self.gaps.get_mut(from) {
                *gap = Spring::new(1.)
            }
        }
        // Clear of the Dock by more than a slip of the hand. Coming back it
        // has to be nearer, so the edge between the two never flickers.
        let removing = self.drag.is_some_and(|d| d.act == Act::Remove);
        let away = m.top() - y > m.icon * if removing { 0.9 } else { 1.4 };
        // The last pin's far edge: what is only open lies past it.
        let end = self.center(self.suite_count() + pins) - m.step() * 0.5;
        let act = match (from < pins, away) {
            (true, true) => Act::Remove,
            (true, false) => Act::Move,
            (false, false) if x < end && pins >= MAX_PINS => Act::Full,
            (false, false) if x < end => Act::Pin,
            _ => Act::Stay,
        };
        let to = match act {
            // The slot whose resting centre is nearest. Between two, the
            // later.
            Act::Move => (0..pins)
                .rev()
                .min_by(|a, b| {
                    let d = |i: &usize| (self.center(self.suite_count() + *i) - x).abs();
                    d(a).total_cmp(&d(b))
                })
                .unwrap_or(from),
            Act::Pin => self.insertion(x),
            _ => from,
        };
        let x = if act == Act::Move {
            x.clamp(
                self.center(self.suite_count()) - 15.,
                self.center(self.suite_count() + pins - 1) + 6.,
            )
        } else {
            x.clamp(m.icon, WIDTH - m.icon)
        };
        self.drag = Some(Drag {
            from,
            to,
            x,
            y,
            act,
        })
    }
    pub fn cancel(&mut self) {
        self.utility_down = None;
        self.down = None;
        self.drag = None;
        self.drop_x = None;
        self.refused = None;
        self.hover = None;
    }
    pub fn finish(&mut self, x: f32, y: f32) -> Option<usize> {
        let down = self.down.take();
        let held = self.drag.and_then(|d| {
            let slot = *self.layout().slots.last()?;
            Some((self.apps.get(d.from)?.clone(), slot, d.act))
        });
        match held {
            // It goes out where it was let go.
            Some((tile, slot, Act::Remove)) => self.departures.push((tile, slot, Spring::new(1.))),
            // And comes down from there to the place it has.
            Some((tile, slot, _)) => {
                self.landing = Some((tile.id, slot));
                self.settle = Spring::new(1.)
            }
            None => {}
        }
        let dragged = self.drag.take().is_some();
        let (i, sx, sy) = down?;
        if dragged || (x - sx).hypot(y - sy) > 6. {
            return None;
        }
        // A quick click is over before the icon has gone in. It still gives.
        if self.prefs.dock_press {
            self.press[i] = Spring::new(self.press[i].x.max(0.7))
        }
        if let Some(tile) = self.apps.get(i.wrapping_sub(self.suite_count())) {
            let strength = self.hop_style().0;
            if strength > 0. && tile.hops() {
                // A full hop for a launch, a short one to switch to an open app.
                let kind = if tile.windows == 0 { 1. } else { 0.45 };
                self.hops[i] = (f32::MIN_POSITIVE, kind * strength)
            }
            // A hop is over in half a second and an app may take five. Its
            // place under the icon glows until the window is there.
            if tile.kind == ItemKind::App && tile.windows == 0 {
                let j = i - self.suite_count();
                self.wait[j] = f32::MIN_POSITIVE
            }
        }
        Some(i)
    }
    /// A short hop from a tile that is there already, for something dropped
    /// on the Dock a second time.
    pub fn nod(&mut self, id: &str) {
        let strength = self.hop_style().0;
        if let Some(j) = self.apps.iter().position(|a| a.id == id) {
            let i = self.suite_count() + j;
            self.hops[i] = (f32::MIN_POSITIVE, 0.45 * strength)
        }
    }
    /// Symmetric falloff keeps the total growth constant between icons.
    /// Both the tile layout and the compensation at the ends use this curve.
    fn wave(&self, d: f32, step: f32, span: f32) -> f32 {
        let t = (d.abs() / (span * step)).min(1.);
        match self.prefs.hover_curve {
            HoverCurve::Dock => unreachable!("the Dock curve operates on cell boundaries"),
            HoverCurve::Linear => 1. - t,
            HoverCurve::Smooth => 0.5 * (1. + (t * PI).cos()),
            HoverCurve::Steep => {
                let u = 0.5 * (1. + (t * PI).cos());
                u * u * (3. - 2. * u)
            }
        }
    }
    /// How high a launch hops, as a share of the lively hop, and how many
    /// times. Balanced motion keeps one short hop: the launch is still
    /// acknowledged, and nothing bounces after it.
    fn hop_style(&self) -> (f32, u8) {
        let (strength, count) = (self.prefs.launch_bounce.strength(), self.prefs.bounce_count);
        if self.prefs.balanced_motion {
            (strength.min(0.5), 1)
        } else {
            (strength, count)
        }
    }
    fn hop_lift(&self, i: usize, icon: f32) -> f32 {
        let (mut t, strength) = self.hops[i];
        if t <= 0. {
            return 0.;
        }
        let (mut span, mut height) = (HOP.0, icon * 0.36 * strength);
        for _ in 0..self.hop_style().1 {
            if t < span {
                let u = t / span;
                return 4. * u * (1. - u) * height;
            }
            t -= span;
            span *= HOP.1;
            height *= HOP.2
        }
        0.
    }
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        self.reduced = reduce || self.prefs.reduced_motion;
        let mut moving = false;
        let (exit, delay) = self.exit_curve();
        // Resolve this boundary in resting coordinates. Using a moving
        // divider to decide whether to magnify creates a feedback loop.
        let instrument = self.utility_width() > 0.
            && self.hover.is_some_and(|x| {
                let row = (self.suite_count() as f32 + self.pins_weight()) * self.metrics().step();
                let divider = (WIDTH + row + 20. - self.utility_width()) * 0.5;
                if self.leading() {
                    x <= WIDTH - divider
                } else {
                    x >= divider
                }
            });
        let grace = self.grace.min(dt);
        if instrument {
            self.grace = 0.;
            self.last_hover = None;
        } else if self.hover.is_some() {
            self.grace = delay;
            self.last_hover = self.hover
        } else if !reduce && self.grace > dt {
            self.grace -= dt;
            moving = true
        } else {
            self.grace = 0.;
            self.last_hover = None
        }
        let hover = self.hover.or(self.last_hover);
        let instant = reduce || !self.prefs.fades;
        moving |= self
            .dock_hover_alpha
            .fade(self.hover.is_some(), 0.19, 0.38, dt, instant);
        moving |= self.resize.0.step(0., 20., dt, reduce);
        moving |= self.resize.1.step(0., 20., dt, reduce);
        moving |= self.reshape.fade(false, 0.2, 0.24, dt, instant);
        moving |= self.wing_delta.step(0., 22., dt, reduce);
        self.departures.retain_mut(|(_, _, scale)| {
            let active = scale.step(0., 32., dt, reduce);
            moving |= active;
            active
        });
        // Keep the source slot open until the lifted tile clears its neighbors.
        let target = match self.drag {
            Some(d) if self.lift.x < 0.78 && !reduce => Some(d.from),
            // The others close up behind a tile that is leaving.
            Some(d) => (d.act != Act::Remove).then_some(d.to),
            None => self.drop_x.map(|x| self.insertion(x)),
        };
        let away = self.drag.is_some_and(|d| d.act == Act::Remove);
        moving |= self.away.step(if away { 1. } else { 0. }, 34., dt, reduce);
        if self.landing.is_some() {
            let falling = self.settle.step(0., 26., dt, reduce);
            moving |= falling;
            if !falling {
                self.landing = None
            }
        }
        for (i, g) in self.gaps.iter_mut().enumerate() {
            moving |= g.step(if Some(i) == target { 1. } else { 0. }, 45., dt, reduce);
        }
        moving |= self
            .lift
            .step(if self.drag.is_some() { 1. } else { 0. }, 57., dt, reduce);
        moving |= self.span.step(self.pins_weight(), 40., dt, reduce);
        moving |= self
            .drop_glow
            .fade(self.drop_on.is_some(), 0.12, 0.2, dt, instant);
        let mag = self.prefs.magnification;
        let rise = 3890. / self.prefs.hover_ms.max(70) as f32;
        if let Some(x) = hover {
            // The optional filter damps lateral jitter only.
            let follow = self.prefs.dock_tracking_ms;
            let came_from = self.focus.x;
            moving |= self.focus.step(
                x,
                3890. / follow.max(1) as f32,
                dt,
                reduce || follow == 0 || self.engage.x == 0.,
            );
            // Come back while the row is still up and the wave travels to
            // the pointer. It used to vanish and rise again under it.
            if follow == 0 && self.hover.is_some() && !self.tracked && self.engage.x > 0. {
                self.catch = Spring::new(came_from - x)
            }
            moving |= self.catch.step(0., 26., dt, reduce);
            self.focus.x += self.catch.x;
        } else {
            self.catch = Spring::default()
        }
        self.tracked = self.hover.is_some();
        moving |= self.follow_light(dt, reduce);
        if mag == 0. {
            self.engage = Spring::default()
        } else if target.is_some() || self.drag.is_some() || instrument {
            moving |= self
                .engage
                .step(0., if instrument { rise } else { 18. }, dt, reduce)
        } else if self.hover.is_some() {
            moving |= self.engage.step(1., rise, dt, reduce)
        } else {
            // A frame can straddle the end of the grace interval. Integrate
            // both legs even on a quick exit while icons are still growing.
            if grace > 0. && !reduce {
                moving |= self.engage.step(1., rise, grace, false);
            }
            if dt > grace || reduce {
                // Keep velocity in logical units per second on both legs, so
                // a direction change never rescales the current velocity.
                moving |= self.engage.step(0., exit * 1.56, dt - grace, reduce)
            }
        }
        // Stop below a fraction of a pixel instead of resampling a nearly
        // still icon for a long tail. Do not stop a reversal mid-flight.
        let m = self.metrics();
        let span = self.span_steps();
        let held = target.is_some() || self.drag.is_some();
        let end = if !instrument && hover.is_some() && !held && mag > 0. {
            1.
        } else {
            0.
        };
        let travel = m.icon * mag * (span * 0.5).max(1. + self.prefs.hover_lift as f32 / 100.);
        if (self.engage.x - end).abs() * travel < 0.16 && self.engage.v.abs() < 0.35 {
            self.engage = Spring::new(end);
        }
        let step = m.step();
        let frequency = 2. * span.recip().asin();
        let count = self.suite_count() + self.apps.len();
        // Walk the resting row once. Recomputing center() for each tile
        // repeatedly summed the pins on every mouse sample.
        let mut x = if count > 0 {
            self.center(0) - 0.5 * self.weight(0) * step
        } else {
            0.
        };
        let mut edge = Self::boundary((x - self.focus.x) / step, span, frequency);
        let hops = self.hop_style().1;
        let agents = !self.agents.is_empty();
        let mut launching = false;
        for i in 0..count {
            if i >= self.suite_count() {
                let j = i - self.suite_count();
                let windows = self.apps[j].windows;
                moving |= self.appear[j].step(1., 40., dt, reduce);
                moving |= self.run[j].fade(windows > 0, 0.22, 0.3, dt, instant);
                moving |= self.multi[j].step(if windows > 1 { 1. } else { 0. }, 26., dt, reduce);
                let front = self.apps[j].front && windows > 0;
                moving |= self.front[j].step(if front { 1. } else { 0. }, 26., dt, reduce);
                let asks = windows > 0
                    && (self.apps[j].asks
                        || agents && self.tile_badge(&self.apps[j]) == Some(AgentStatus::Waiting));
                if asks && self.asks[j].x == 0. && self.hops[i].0 == 0. {
                    // It asks once, with a short hop, and then waits.
                    let strength = self.hop_style().0;
                    if strength > 0. && !reduce {
                        self.hops[i] = (f32::MIN_POSITIVE, 0.45 * strength)
                    }
                }
                moving |= self.asks[j].fade(asks, 0.22, 0.3, dt, instant);
                let wait = &mut self.wait[j];
                if *wait > 0. {
                    *wait = if windows > 0 || *wait >= PATIENCE {
                        0.
                    } else {
                        *wait + dt
                    };
                    launching = true
                }
                let state = agents.then(|| self.tile_badge(&self.apps[j])).flatten();
                let (shows, landed) = &mut self.badges[j];
                if state.is_some() && *shows != state {
                    // A new state lands on the old one's place.
                    if shows.is_some() && !self.prefs.balanced_motion {
                        landed.v += 9.
                    }
                    *shows = state
                }
                if shows.is_some() {
                    let to = if state.is_some() { 1. } else { 0. };
                    moving |= if state.is_none() || self.prefs.balanced_motion {
                        landed.step(to, 30., dt, reduce)
                    } else {
                        landed.sway(to, 21., 0.52, dt, reduce)
                    };
                    if state.is_none() && landed.x == 0. {
                        *shows = None
                    }
                }
                let showing = Self::showing(&self.apps[j]);
                moving |= self.shown[j].step(showing, 30., dt, reduce);
            }
            let share = self.weight(i);
            let next = x + share * step;
            let amount = if self.prefs.hover_curve == HoverCurve::Dock {
                let end = Self::boundary((next - self.focus.x) / step, span, frequency);
                let zoom = (end - edge) / share;
                edge = end;
                zoom
            } else {
                self.wave((x + next) * 0.5 - self.focus.x, step, span)
            };
            x = next;
            self.amounts[i] = Spring::new(mag * self.engage.x * amount);

            let held =
                self.prefs.dock_press && self.drag.is_none() && self.down.is_some_and(|d| d.0 == i);
            let press = &mut self.press[i];
            moving |= if held {
                press.step(1., 52., dt, reduce)
            } else if self.prefs.balanced_motion {
                press.step(0., 30., dt, reduce)
            } else {
                press.sway(0., 27., 0.45, dt, reduce)
            };
            let hop = &mut self.hops[i];
            if hop.0 > 0. {
                // Each landing goes into the icon the way a press does.
                if self.prefs.dock_press && !self.prefs.balanced_motion && !reduce {
                    press.v += 22. * hop.1 * landing(hop.0, hop.0 + dt)
                }
                hop.0 += dt;
                if reduce || hop.0 >= hop_time(hops) {
                    *hop = (0., 0.)
                } else {
                    moving = true
                }
            }
        }
        let index = self.index();
        // What a held tile passes over is not what it is about.
        self.highlight.target = index.filter(|_| self.drag.is_none() && self.drop_x.is_none());
        let animate = self.prefs.icon_micro_animations && !reduce;
        // The instrument under the pointer answers it, unless the setting
        // says none should or a tile is on its way across the row.
        let feedback = self.prefs.dock_widget_hover != DockWidgetHover::Off;
        let over = self
            .hover
            .filter(|_| feedback && self.drag.is_none() && self.drop_x.is_none())
            .and_then(|x| self.utility_at(x));
        for (light, utility) in self
            .utility_hot
            .iter_mut()
            .zip([Utility::Weather, Utility::Clock])
        {
            moving |= light.fade(over == Some(utility), 0.125, 0.195, dt, instant);
            let pressed = feedback && self.utility_down == Some(utility);
            moving |= self.utility_press[utility as usize].step(
                if pressed { 1. } else { 0. },
                48.,
                dt,
                instant,
            );
        }
        let mut pulse = animate && self.prefs.show_weather && over == Some(Utility::Weather);
        moving |= self
            .sky_motion
            .step(if pulse { 1. } else { 0. }, 19., dt, !animate);
        let speed = self.prefs.animation_speed.factor();
        for i in 0..self.suite_count() + self.apps.len() {
            let tile = self.apps.get(i.wrapping_sub(self.suite_count()));
            let playing = tile.is_some_and(|a| a.id == MEDIA && a.on);
            let active = animate && (index == Some(i) || playing || self.hops[i].0 > 0.);
            moving |= self.optics[i].sway(
                if active { 1. } else { 0. },
                20. * speed,
                0.66,
                dt,
                !animate,
            );
            pulse |= active
                && (self.suite_slot_at(i) == Some(0)
                    || tile.is_some_and(|a| matches!(a.id.as_str(), VOLUME | MEDIA | SYSTEM)));
        }
        let other_pulse = pulse;
        // Use the same winning session as draw_slot. A quiet request for
        // input can cover a working session in the same app.
        let badge_pulse = animate
            && self.prefs.monitor_agents
            && self.prefs.dock_agent_badges
            && !self.agents.is_empty()
            && self.prefs.signal_mode != SignalMode::Still
            && self.signal().is_none_or(|style| style.animated)
            && self.apps.iter().any(|tile| match self.tile_badge(tile) {
                Some(AgentStatus::Working) => true,
                Some(AgentStatus::Waiting) => {
                    self.prefs.agent_attention_style != AgentAttentionStyle::Quiet
                }
                _ => false,
            });
        pulse |= badge_pulse;
        if pulse {
            self.icon_time = (self.icon_time + dt * speed) % 628.3185;
        }
        let mut other_moving = moving;
        other_moving |= self.highlight.update(dt, instant);
        let m = self.metrics();
        let held = match (self.drag, self.refused, self.drop_x) {
            (Some(d), ..) => Some((
                d.x,
                match d.act {
                    Act::Move => "Drop to reorder",
                    Act::Pin => "Drop to pin",
                    Act::Remove => "Let go to remove",
                    Act::Full => FULL,
                    Act::Stay => "",
                },
            )),
            (_, Some(refused), _) => Some(refused),
            (.., Some(x)) => Some((x, "Drop to pin")),
            _ => None,
        };
        let refusing = self.drag.map_or(self.refused.is_some(), |d| {
            matches!(d.act, Act::Remove | Act::Full)
        });
        other_moving |= self.warn.fade(refusing, 0.12, 0.2, dt, instant);
        let tip = if let Some((x, label)) = held {
            // Above the tile, or under it once it is held above the Dock.
            let lifted = (BASE - m.icon * 2.18 - 39.).max(0.);
            let low = BASE - m.icon - 48.;
            Some((x, (lifted + (low - lifted) * self.away.x).floor(), label))
                .filter(|tip| !tip.2.is_empty())
        } else {
            index
                .map(|i| {
                    (
                        self.layout().slots[i].x,
                        // Above the icon at full magnification, so the label
                        // does not bob while the icon rises under it.
                        // On a whole unit, so its edges are sharp at rest.
                        (BASE
                            - m.icon * (1. + mag * (1. + self.prefs.hover_lift as f32 / 100.))
                            - 36.)
                            .floor()
                            - self.hop_lift(i, m.icon),
                        if let Some(tool) = self.suite_slot_at(i) {
                            NAMES[tool]
                        } else {
                            &self.apps[i - self.suite_count()].name
                        },
                    )
                })
                // A spacer has no name to show.
                .filter(|tip| !tip.2.is_empty())
        };
        // A window preview takes the place above the icon, name included.
        let tip = tip.filter(|_| !self.previewing || held.is_some());
        let has_tip = tip.is_some();
        if let Some((x, y, name)) = tip {
            let fresh = instant || self.tip_alpha.x == 0.;
            if self.tip_source != name {
                self.tip_source = name.to_owned();
                // One name leaves as the next arrives, each on its own side
                // of the middle, so the two are never on top of each other.
                self.tip_was = std::mem::replace(&mut self.tooltip, short(&self.tip_source));
                self.tip_pass = Spring::new(if fresh || self.tip_was.is_empty() {
                    1.
                } else {
                    0.
                });
                self.tip_way = (x - self.tip_x.x).signum()
            }
            other_moving |= self.tip_pass.step(1., 24., dt, fresh);
            let width = {
                let fit = self.tip_fit.borrow();
                if fit.0 == self.tooltip {
                    fit.1
                } else {
                    tip_width(&self.tooltip)
                }
            };
            self.tip_y = y;
            let jumped = (x - self.tip_x.x).abs() > m.step() * 1.8;
            other_moving |= self.tip_x.step(x, 78., dt, fresh || jumped);
            other_moving |= self.tip_w.step(width, 46., dt, fresh || jumped);
        }
        other_moving |= self.tip_alpha.fade(has_tip, 0.15, 0.22, dt, instant);
        if self.tip_alpha.x == 0. {
            self.tooltip.clear();
            self.tip_was.clear();
            self.tip_source.clear()
        }
        // Once an ordinary app has finished lifting, its icon, highlight
        // and tooltip hold still. Widgets and suite tools have other clocks.
        let app_hover = (self.tip_alpha.x == 0. || self.tip_fit.borrow().0 == self.tooltip)
            && index
                .and_then(|i| self.apps.get(i.wrapping_sub(self.suite_count())))
                .is_some_and(|tile| tile.kind == ItemKind::App);
        self.launch_light_only = launching && !other_moving && !other_pulse;
        self.ambient_badge_only = badge_pulse
            && !launching
            && !other_moving
            && !other_pulse
            && (app_hover
                || (self.hover.is_none()
                    && self.last_hover.is_none()
                    && self.dock_hover_alpha.x == 0.
                    && self.tip_alpha.x == 0.
                    && self.optics.iter().all(|s| s.x == 0.)))
            && self.down.is_none()
            && self.drag.is_none()
            && self.drop_x.is_none()
            && self.drop_on.is_none()
            && self.reshape.x == 0.
            && self.departures.is_empty()
            && self.sky_motion.x == 0.;
        other_moving || pulse || launching
    }
    /// The highlight on a glass rim leans after the pointer.
    fn follows_light(&self) -> bool {
        self.prefs.glass_follow_light && self.prefs.look(SurfaceId::Dock).material.is_glass()
    }
    /// Move the light one frame. It is decoration in motion, so reduced
    /// motion leaves it where it rests.
    fn follow_light(&mut self, dt: f32, reduce: bool) -> bool {
        let over = self.hover.filter(|_| !reduce && self.follows_light());
        if over.is_none() && self.light.x == 0. && self.light.v == 0. {
            self.light_wait = 0.;
            return false;
        }
        // Measured on the resting panel, so the wave does not move it.
        let row = (self.suite_count() as f32 + self.pins_weight()) * self.metrics().step();
        let width = row + 20. + self.utility_width();
        let target = over.map_or(0., |x| ((x - WIDTH * 0.5) / width + 0.5).clamp(0., 1.));
        if self.light.x == target && self.light.v == 0. {
            return false;
        }
        self.light_wait += dt;
        if self.prefs.balanced_motion && self.light_wait == dt {
            return true;
        }
        let dt = std::mem::take(&mut self.light_wait);
        self.light.step(target, 13., dt, reduce)
    }
    pub fn layout(&self) -> Layout {
        // Accumulate widths, including the animated gap, instead of interpolating
        // absolute centers. Neighbors keep their clearance on direction changes.
        let m = self.metrics();
        let step = m.step();
        let count = self.suite_count() + self.apps.len();
        let dragging = self.drag.is_some();
        let previewing = dragging || self.drop_x.is_some();
        let mut buffer = self.slots.borrow_mut();
        let slots = Arc::make_mut(&mut *buffer);
        slots.clear();
        slots.reserve(count);
        let (mut cursor, mut growth) = (0., 0.);
        let mut marker = None;
        let mut pin = 0;
        // The opening a moved tile leaves and lands in is as wide as it is.
        let opening = step
            * self
                .drag
                .map_or(1., |d| self.weight(d.from + self.suite_count()));
        for i in 0..count {
            if self.drag.is_some_and(|d| d.from + self.suite_count() == i) {
                continue;
            }
            let scale = if i < self.suite_count() {
                1.
            } else {
                if previewing && pin <= MAX_PINS {
                    let gap = opening * self.gaps[pin].x;
                    if gap > opening * 0.5 {
                        marker = Some(cursor + gap / 2.)
                    }
                    cursor += gap;
                }
                pin += 1;
                self.appear[i - self.suite_count()].x
            };
            // A spacer is a narrower step of the same row. It widens under
            // the wave with its neighbours, so the row keeps its rhythm.
            let share = self.weight(i);
            let zoom = if dragging { 0. } else { self.amounts[i].x };
            let size = m.icon * share * (1. + zoom) * scale;
            let advance = size + m.gap * share * scale;
            slots.push(Slot {
                index: i,
                x: cursor + advance / 2.,
                y: BASE
                    - size
                    - zoom * m.icon * self.prefs.hover_lift as f32 / 100.
                    - self.hop_lift(i, m.icon),
                size,
            });
            cursor += advance;
            growth += m.icon * share * zoom * scale
        }
        if previewing && pin <= MAX_PINS {
            let gap = opening * self.gaps[pin].x;
            if gap > opening * 0.5 {
                marker = Some(cursor + gap / 2.)
            }
            cursor += gap;
        }
        let rest = (cursor - growth).max((self.suite_count() as f32 + self.span.x) * step);
        let clock = self.utility_width();
        let lead = if self.leading() { clock } else { 0. };
        let origin = (WIDTH - rest - 20. - clock) / 2. + lead;
        // Treat the row as part of an endless one. The icons that would sit
        // beyond its left end take their share of the wave too, which keeps
        // the point under the pointer still while the wave nears an end.
        let mut shift = 0.;
        if growth > 0. {
            let first = self.center(0);
            let span = self.span_steps();
            let displacement = if self.prefs.hover_curve == HoverCurve::Dock {
                let start = (first - self.focus.x) / step - self.weight(0) * 0.5;
                Self::boundary(start, span, 2. * span.recip().asin())
            } else {
                (1..=span as usize + 2)
                    .map(|k| self.wave(first - k as f32 * step - self.focus.x, step, span))
                    .sum::<f32>()
                    - span * 0.5
            };
            let reach = m.icon * self.prefs.magnification * self.engage.x;
            // Past either end the row holds its resting edge instead of
            // pulling away from the pointer.
            shift = (reach * displacement).min(0.).max(-growth)
        }
        let start = origin + 10. + (rest - (cursor - growth)) / 2. + shift;
        for s in slots.iter_mut() {
            s.x += start
        }
        if let Some(d) = self.drag {
            let size = m.icon
                * self.weight(d.from + self.suite_count()).max(0.5)
                * (1. + 0.18 * self.lift.x);
            slots.push(Slot {
                index: d.from + self.suite_count(),
                x: if self.lift.x < 0.78 {
                    self.center(d.from + self.suite_count())
                } else {
                    d.x
                },
                // Reach full height as the tile is released to travel
                // sideways, and arrive there with no speed left.
                y: {
                    let u = (self.lift.x / 0.78).min(1.);
                    let over = BASE - size - (m.icon + 7.) * u * (2. - u);
                    // Held well above the Dock, it is at the pointer itself.
                    let held = (d.y - size * 0.5).clamp(6., over.max(6.));
                    over + (held - over) * self.away.x
                },
                size,
            });
        } else if let Some((id, from)) = &self.landing {
            let k = self.settle.x;
            let tile = self.apps.iter().position(|a| a.id == *id);
            if let Some(s) = tile.and_then(|j| slots.get_mut(self.suite_count() + j)) {
                s.x += (from.x - s.x) * k;
                s.y += (from.y - s.y) * k;
                s.size += (from.size - s.size) * k
            }
        }
        let left = origin + shift - lead;
        let right = origin + rest + 20. + shift + growth + clock - lead;
        let divider = if self.leading() {
            left + clock
        } else {
            right - clock
        };
        Layout {
            slots: Arc::clone(&buffer),
            left,
            divider,
            right,
            top: m.top(),
            marker: marker.map(|x| start + x),
        }
    }
    fn plate(&self, c: &Canvas, p: Palette, shape: DockShape, left: f32, right: f32, top: f32) {
        let (w, h) = (right - left, FLOOR - top);
        let light = [(0., WHITE, 0.075), (0.6, WHITE, 0.02), (1., WHITE, 0.)];
        let source = ((left + right) / 2., top);
        let spread = (w * 0.55, h * 1.15);
        let nook = shape == DockShape::Nook;
        let corner = match shape {
            DockShape::Nook => 18.,
            DockShape::Pill => h / 2.,
            _ => (h * 0.245).clamp(11., 20.),
        };
        let geometry = |closed| {
            if nook {
                let (x, path) = Self::shoulders(left, right, top);
                c.path_shape(x, FLOOR, &path, closed)
            } else {
                c.shape_of(&Self::figure(shape, left, right, top).0, true)
            }
        };
        let Some(body) = geometry(true) else {
            return;
        };
        let b = (left, top, w, h);
        // The Nook leaves its foot open. A hairline along the screen edge
        // would read as a seam. Rectangular and Pill share `body` as `edge`.
        let nook_edge = if nook { geometry(false) } else { None };
        let edge = if nook {
            nook_edge.as_ref()
        } else {
            Some(&body)
        };
        c.cast_shadow(&body, b, corner, if nook { 12. } else { 18. }, p);
        if let Some(edge) = edge {
            c.keyline(edge, p)
        }
        c.material(&body, b, p);
        // Focus uses just the material's own light and edge, as in Settings.
        if !p.light && !p.focus {
            c.inked(false, || c.lit_radial(&body, source, spread, &light, 1.))
        }
        if let Some(edge) = edge {
            c.material_edge(edge, b, p)
        }
        if !p.glass && !p.focus {
            c.inked(false, || c.rim(left + corner, top, w - 2. * corner))
        }
    }
    pub fn tile_badge(&self, tile: &Tile) -> Option<AgentStatus> {
        if !self.prefs.monitor_agents || !self.prefs.dock_agent_badges || tile.kind != ItemKind::App
        {
            return None;
        }
        self.agents
            .iter()
            .find(|s| s.badge(self.agent_now) && s.matches(&tile.name))
            .map(|s| s.state)
    }
    fn badge_animates(&self, state: AgentStatus) -> bool {
        matches!(state, AgentStatus::Working)
            || (state == AgentStatus::Waiting
                && self.prefs.agent_attention_style != AgentAttentionStyle::Quiet)
            || (state == AgentStatus::Completed && self.signal().is_none())
    }
    /// Quantized LED badge grids when [`Self::ambient_badge_only`] is active in
    /// Matrix mode. Returns `None` in Classic/Quiet mode or while other motion runs.
    pub fn badge_lights(&self) -> Option<BadgeLights> {
        if !self.ambient_badge_only
            || !self.prefs.icon_micro_animations
            || self.reduced
            || self.prefs.reduced_motion
        {
            return None;
        }
        let style = self.signal()?;
        if !style.animated {
            return None;
        }
        let (mut has_working, mut has_waiting) = (false, false);
        for tile in &self.apps {
            match self.tile_badge(tile) {
                Some(AgentStatus::Working) => has_working = true,
                Some(AgentStatus::Waiting) => has_waiting = true,
                _ => {}
            }
        }
        Some(BadgeLights {
            working: has_working.then(|| Signal::Coding.frame_lights(Some(self.icon_time), 0.)),
            waiting: has_waiting.then(|| Signal::Attention.frame_lights(Some(self.icon_time), 0.)),
        })
    }
    fn animated_badge_bounds(&self, slots: &[Slot]) -> Option<(usize, (f32, f32, f32, f32))> {
        let mut first = None;
        let (mut l, mut t, mut r, mut b) = (WIDTH, HEIGHT, 0.0_f32, 0.0_f32);
        for (pos, s) in slots.iter().enumerate() {
            if s.size < 2. || s.index < self.suite_count() {
                continue;
            }
            let tile = &self.apps[s.index - self.suite_count()];
            let Some(state) = self.tile_badge(tile) else {
                continue;
            };
            if !self.badge_animates(state) {
                continue;
            }
            if first.is_none() {
                first = Some(pos);
            }
            // Within a pixel of where the picture has it.
            let (bx, by, badge) = self.badge_seat(0.01, (s.left(), s.y, s.size), 1.);
            // Covers both Signal glow (0.83 * badge) and Classic emblem aura (0.82 * badge) + AA.
            // The picture's own badge is up to half a light's pixel larger.
            let pad = badge * 0.40 + 5.;
            l = l.min((bx - pad).max(0.));
            t = t.min((by - pad).max(0.));
            r = r.max((bx + badge + pad).min(WIDTH));
            b = b.max((by + badge + pad).min(HEIGHT));
        }
        first.filter(|_| r > l && b > t).map(|f| (f, (l, t, r, b)))
    }
    fn slot_overlaps_x(s: &Slot, pl: f32, pr: f32) -> bool {
        let slot_l = (s.x - s.size * 0.7 - 12.).min(s.left() - 4.);
        let slot_r = (s.x + s.size * 0.7 + 12.).max(s.left() + s.size + 16.);
        slot_r >= pl && slot_l <= pr
    }
    /// Logical DIP patch covering all animated agent badges when settled.
    /// Pair with [`Self::draw_badge_base`] and [`Self::draw_badge_overlay`] via
    /// [`Renderer::frame_with_overlay`] / [`Renderer::patch_overlay`].
    pub fn badge_patch(&self) -> Option<(f32, f32, f32, f32)> {
        if !self.ambient_badge_only {
            return None;
        }
        let layout = self.layout();
        let (_, (l, t, r, b)) = self.animated_badge_bounds(&layout.slots)?;
        Some((l, t, r - l, b - t))
    }
    fn draw_chrome(&self, c: &Canvas, mut p: Palette, left: f32, right: f32, top: f32) {
        p.lean = self.light.x;
        // Windows passes fully transparent pixels through a layered window.
        // Carry the hit lane down to the work edge, including the float gap.
        if self.bottom_offset() > 0. {
            c.fill(
                left,
                FLOOR - 1.,
                right - left,
                self.bottom_offset() + 1.,
                0.,
                0,
                1. / 255.,
            );
        }
        let shape = self.prefs.dock_shape;
        self.plate(c, p, shape, left, right, top);
        // A changed shape fades out over the new one. On glass the old
        // sheet would stack its tint on the new one, so glass cuts over.
        if !p.glass {
            c.fade(self.reshape.x, || {
                self.plate(c, p, self.was, left, right, top)
            })
        }
    }
    pub fn draw(&self, c: &Canvas, p: Palette, time: &str) {
        let Layout {
            slots,
            left,
            divider,
            right,
            top,
            marker,
        } = self.layout();
        self.draw_chrome(c, p, left, right, top);
        c.inked(p.light, || {
            self.contents(c, p, time, (&slots, left, divider, right, top, marker))
        })
    }
    /// Base pass for settled ambient badge updates: draws everything that sits
    /// beneath or disjoint from the animated badges, preserving exact draw order.
    pub fn draw_badge_base(&self, c: &Canvas, p: Palette, time: &str) {
        let Layout {
            slots,
            left,
            divider,
            right,
            top,
            marker,
        } = self.layout();
        self.draw_chrome(c, p, left, right, top);
        let Some((first, (pl, _pt, pr, pb))) = self.animated_badge_bounds(&slots) else {
            c.inked(p.light, || {
                self.contents(c, p, time, (&slots, left, divider, right, top, marker))
            });
            return;
        };
        let ind_in_patch = MARK - 6. <= pb;
        c.inked(p.light, || {
            let ctx = self.draw_contents_head(c, p, time, &slots, (left, divider, right, top));
            for (pos, s) in slots.iter().enumerate() {
                if pos < first {
                    self.draw_slot(c, p, s, ctx, SlotParts::ALL);
                } else if pos == first {
                    self.draw_slot(
                        c,
                        p,
                        s,
                        ctx,
                        SlotParts {
                            body: true,
                            badge: false,
                            indicator: !ind_in_patch,
                        },
                    );
                } else if !Self::slot_overlaps_x(s, pl, pr) {
                    self.draw_slot(c, p, s, ctx, SlotParts::ALL);
                }
            }
        });
    }
    /// Overlay pass for settled ambient badge updates: draws animated badges
    /// and any subsequent slots that overlap the badge patch in exact order.
    pub fn draw_badge_overlay(&self, c: &Canvas, p: Palette) {
        let Layout { slots, top, .. } = self.layout();
        let Some((first, (pl, _pt, pr, pb))) = self.animated_badge_bounds(&slots) else {
            return;
        };
        let ind_in_patch = MARK - 6. <= pb;
        c.inked(p.light, || {
            let ctx = self.slot_context(p, top);
            for (pos, s) in slots.iter().enumerate() {
                if pos == first {
                    self.draw_slot(
                        c,
                        p,
                        s,
                        ctx,
                        SlotParts {
                            body: false,
                            badge: true,
                            indicator: ind_in_patch,
                        },
                    );
                } else if pos > first && Self::slot_overlaps_x(s, pl, pr) {
                    self.draw_slot(c, p, s, ctx, SlotParts::ALL);
                }
            }
            // Keep the tooltip above the badge, including where its
            // shadow overlaps the top edge of the patch.
            self.draw_tip(c, p);
        });
    }
    /// The LED tile that stands in for an agent's emblem. Quiet keeps the
    /// plain emblem, and so does a signal style that is switched off.
    fn signal(&self) -> Option<SignalStyle> {
        if self.prefs.agent_attention_style == AgentAttentionStyle::Quiet {
            return None;
        }
        let accent = if self.accent == 0 {
            VIOLET
        } else {
            self.accent
        };
        Some(SignalStyle::from_prefs(&self.prefs, accent)).filter(|style| style.enabled)
    }
    /// How strong the Dither halftone is on this sheet. Zero leaves it out,
    /// as increased contrast always does.
    fn dither(&self, p: Palette) -> f32 {
        if p.contrast {
            0.
        } else {
            self.prefs.dither().clamp(0., 1.)
        }
    }
    /// How rounded the ground under an instrument is: concentric with the
    /// panel's own corners.
    fn ground_corner(&self, inset: f32, w: f32, h: f32) -> f32 {
        match self.prefs.dock_shape {
            DockShape::Pill => h / 2.,
            DockShape::Nook => 18. - inset,
            DockShape::Rectangular => ((h + 2. * inset) * 0.245).clamp(11., 20.) - inset,
        }
        .min(h / 2.)
        .min(w / 2.)
    }
    /// An app's picture in the chosen icon style.
    fn icon(&self, c: &Canvas, icon: &Arc<Image>, x: f32, y: f32, w: f32) {
        match self.prefs.icon_style {
            IconStyle::Native => c.icon_fitted(icon, x, y, w, true),
            IconStyle::Carbon | IconStyle::Porcelain => {
                let pale = self.prefs.icon_style == IconStyle::Porcelain;
                let (a, b) = if pale {
                    (0xffffff, 0xbfc4cd)
                } else {
                    (0x36383c, 0x101013)
                };
                c.linear(x, y, w, w, w * 0.24, false, &[(0., a, 1.), (1., b, 1.)]);
                c.ring(
                    x + 0.5,
                    y + 0.5,
                    w - 1.,
                    w - 1.,
                    w * 0.24,
                    WHITE,
                    if pale { 0.68 } else { 0.19 },
                    1.,
                );
                c.icon_fitted(icon, x + w * 0.125, y + w * 0.125, w * 0.75, false);
            }
            IconStyle::SquircleGlass => {
                // A machined well with the picture set into it.
                let r = w * 0.27;
                c.inked(false, || {
                    c.linear(
                        x,
                        y,
                        w,
                        w,
                        r,
                        false,
                        &[
                            (0., 0xe9e9ee, 1.),
                            (0.3, 0x4b4d57, 1.),
                            (0.7, 0x23232a, 1.),
                            (1., 0x55555e, 1.),
                        ],
                    );
                    let e = (w * 0.028).max(1.);
                    c.linear(
                        x + e,
                        y + e,
                        w - 2. * e,
                        w - 2. * e,
                        r - e,
                        false,
                        &[(0., 0x202026, 1.), (1., 0x0c0c0f, 1.)],
                    );
                    c.linear(
                        x + e,
                        y + e,
                        w - 2. * e,
                        (w - 2. * e) * 0.5,
                        r - e,
                        false,
                        &[(0., 0xffffff, 0.1), (1., 0xffffff, 0.)],
                    )
                });
                let inset = w * 0.17;
                c.icon_fitted(icon, x + inset, y + inset, w - 2. * inset, false)
            }
            IconStyle::Monochrome => {
                let key = Arc::as_ptr(icon) as usize;
                let grey = MONO.with(|mono| {
                    let cached = mono
                        .borrow()
                        .iter()
                        .find(|(k, _)| *k == key)
                        .map(|(_, v)| v.clone());
                    cached.unwrap_or_else(|| {
                        let grey = Arc::new(monochrome(icon));
                        let mut all = mono.borrow_mut();
                        // One per pin is the most a Dock can show, and
                        // every Dock shows the same pins.
                        if all.len() >= self.apps.len().max(MAX_PINS) {
                            all.clear()
                        }
                        all.push((key, grey.clone()));
                        grey
                    })
                });
                c.icon_fitted(&grey, x, y, w, true)
            }
        }
    }
    /// The line between two parts of the row. In glass it is a cut: a shade
    /// and, beside it, the light its far wall catches. Dither rules one
    /// exact hairline. A solid keeps a line that fades out at both ends.
    fn separator(c: &Canvas, p: Palette, x: f32, (y, h): (f32, f32), strength: f32) {
        let x = c.snap(x);
        if p.dither > 0. || p.contrast {
            let alpha = if p.contrast { 0.42 } else { 0.17 };
            let (y, h) = (c.snap(y), c.snap(h));
            return c.fill(x, y, c.px, h, 0., WHITE, (alpha * strength).min(1.));
        }
        if !p.glass || p.focus {
            let stops = [(0., WHITE, 0.), (0.5, WHITE, 0.24), (1., WHITE, 0.)];
            return c.fade(strength / 1.6, || {
                c.linear(
                    x,
                    y,
                    c.px,
                    h,
                    0.,
                    false,
                    &stops.map(|s| (s.0, s.1, s.2 * 1.6)),
                )
            });
        }
        let (shade, lit) = if p.light { (0.2, 0.85) } else { (0.5, 0.26) };
        c.inked(false, || {
            c.fade(strength / 1.6, || {
                for (x, ink, alpha) in [(x, 0, shade), (x + c.px, 0xffffff, lit)] {
                    let stops = [
                        (0., ink, 0.),
                        (0.22, ink, alpha),
                        (0.78, ink, alpha),
                        (1., ink, 0.),
                    ];
                    c.linear(x, y, c.px, h, 0., false, &stops)
                }
            })
        })
    }
    /// A spacer: nothing at rest for a gap, a line for a divider, and
    /// an outline while the pointer is on it or it is being moved.
    fn spacer(
        &self,
        c: &Canvas,
        p: Palette,
        tile: &Tile,
        s: &Slot,
        (top, h): (f32, f32),
        hot: f32,
    ) {
        if tile.style == SpacerStyle::Divider {
            // The same line that sets the clock apart.
            let strength = if tile.open_only { 1.6 } else { 1. };
            Self::separator(c, p, s.x, (top + 17., h - 34.), strength)
        }
        if hot > 0. && !tile.open_only {
            let w = s.size.max(8.);
            c.dashed(
                s.x - w / 2.,
                top + 12.,
                w,
                h - 24.,
                5.,
                WHITE,
                0.3 * hot,
                0.,
            )
        }
    }
    /// A widget: a machined well the size of an icon, with a glyph that
    /// says what it shows now.
    fn widget(
        &self,
        c: &Canvas,
        tile: &Tile,
        j: usize,
        (x, y, w): (f32, f32, f32),
        hot: f32,
        (hue, tint): (u32, f32),
    ) {
        let r = w * 0.27;
        let shown = self.shown[j].x.clamp(0., 1.);
        let icon = match tile.id.as_str() {
            VOLUME => 5,
            MEDIA => 6,
            _ => 4,
        };
        // In quarter steps of its resting size. A shadow for every size the
        // wave passes through would be blurred anew each frame.
        let rest = self.metrics().icon;
        let k = rest * (w / rest.max(1.) * 4.).round() * 0.25;
        c.shadow(x + 1., y + 1., w - 2., w - 2., k * 0.27, k * 0.1);
        c.suite_pose(
            icon,
            x,
            y,
            w,
            self.optics[self.suite_count() + j].x,
            self.icon_time,
            shown,
        );
        if icon == 5 {
            c.inked(false, || {
                let (bx, by, bw, bh) = (x + w * 0.25, y + w * 0.85, w * 0.5, w * 0.046);
                c.fill(bx, by, bw, bh, bh / 2., WHITE, 0.16);
                if shown > 0.01 {
                    c.fill(bx, by, (bw * shown).max(bh), bh, bh / 2., WHITE, 0.88)
                }
            })
        }
        if hot > 0. {
            c.ring(
                x - 0.5,
                y - 0.5,
                w + 1.,
                w + 1.,
                r + 0.5,
                mix(hue, WHITE, 0.45),
                (0.46 * hot * tint).min(0.85),
                1.,
            )
        }
    }
    /// The ground under one instrument. Separate sets each in a well: a
    /// recess in the panel, shaded under its upper lip and lit along the
    /// lower one. The pointer raises a well level with the panel, and lays a
    /// plate under an instrument that has none. Either way the corners run
    /// concentric with the panel's, and nothing changes place or size.
    fn ground(
        &self,
        c: &Canvas,
        p: Palette,
        (x, y, w, h): (f32, f32, f32, f32),
        (inset, well, foot): (f32, bool, bool),
        (hot, press): (f32, f32),
        (hue, tint): (u32, f32),
    ) {
        let r = self.ground_corner(inset, w, h);
        let rest = if well { 0.05 } else { 0. };
        let wash = rest + (if well { 0.05 } else { 0.07 } + 0.035 * press) * hot;
        if wash > 0. {
            c.fill(x, y, w, h, r, WHITE, wash)
        }
        // Focus keeps one quiet edge here, as on its other surfaces.
        if well && !p.focus {
            let shade: &[(f32, u32, f32)] = if p.light {
                &[(0., 0, 0.09), (0.3, 0, 0.), (1., 0, 0.)]
            } else {
                &[(0., 0, 0.5), (0.3, 0, 0.), (1., 0, 0.)]
            };
            // A raised well keeps only a trace of the shade under its lip.
            c.fade(1. - 0.72 * hot, || c.linear(x, y, w, h, r, false, shade))
        }
        if well {
            let edge: &[(f32, u32, f32)] = if p.contrast {
                &[(0., WHITE, 0.3), (1., WHITE, 0.42)]
            } else {
                &[(0., WHITE, 0.035), (1., WHITE, 0.12)]
            };
            c.ring_linear(x, y, w, h, r, edge, 1., c.px)
        }
        // The edge the pointer lights is brightest above, where the panel's
        // own light falls.
        let lit: &[(f32, u32, f32)] = if p.contrast {
            &[(0., WHITE, 0.46), (1., WHITE, 0.3)]
        } else if p.focus {
            &[(0., WHITE, 0.13), (1., WHITE, 0.13)]
        } else {
            &[(0., WHITE, 0.2), (1., WHITE, 0.06)]
        };
        c.ring_linear(x, y, w, h, r, lit, hot, c.px);
        if well && !p.focus && w > 2. * r + 1. {
            // The lower lip is a light, on a pale sheet as on a dark one.
            let lip = if p.light { 0.6 } else { 0.14 };
            let stops = [(0., 0xffffff, 0.), (0.5, 0xffffff, lip), (1., 0xffffff, 0.)];
            c.inked(false, || {
                for strength in [1., 0.6 * hot] {
                    c.fade(strength, || {
                        c.linear(x + r, y + h, w - 2. * r, c.px, 0., true, &stops)
                    })
                }
            })
        }
        // The accent pools at the foot, as it does on the shelf under an
        // icon. Focus keeps its selections neutral.
        if foot && hot > 0. && tint > 0. && !p.focus {
            let half = (w * 0.5 - r * 0.6).clamp(8., w * 0.32);
            let mid = x + w * 0.5;
            c.clip(mid - half, y, 2. * half, h, || {
                c.glow(
                    mid,
                    y + h,
                    half,
                    9.,
                    mix(hue, WHITE, 0.35),
                    (0.3 * hot * tint).min(0.6),
                )
            });
            c.fade((0.55 * hot * tint).min(0.9), || {
                c.linear(
                    mid - half,
                    y + h - 1.5,
                    2. * half,
                    1.5,
                    0.75,
                    true,
                    &[
                        (0., hue, 0.),
                        (0.5, mix(hue, WHITE, 0.56), 1.),
                        (1., hue, 0.),
                    ],
                )
            })
        }
    }
    /// The Dial's clock: an instrument well cut round, a tick at each hour
    /// and two hands set from the time the Dock shows. Under the pointer the
    /// rim lights, and the accent traces the hour so far, round to the
    /// minute hand.
    fn face(
        &self,
        c: &Canvas,
        p: Palette,
        (cx, cy, r): (f32, f32, f32),
        time: &str,
        hot: f32,
        (hue, tint): (u32, f32),
    ) {
        c.disc(cx, cy, r, r, WHITE, 0.07 + 0.035 * hot);
        if !p.focus {
            let shade = if p.light { 0.1 } else { 0.44 };
            c.disc_radial(
                cx,
                cy,
                r,
                r,
                (cx, cy - r * 0.9),
                (r * 1.3, r * 1.3),
                &[(0., 0, 1.), (0.45, 0, 0.35), (0.8, 0, 0.)],
                shade * (1. - 0.5 * hot),
            )
        }
        let rim: &[(f32, u32, f32)] = if p.contrast {
            &[(0., WHITE, 0.4), (1., WHITE, 0.52)]
        } else if p.focus {
            &[(0., WHITE, 0.16), (1., WHITE, 0.16)]
        } else {
            &[(0., WHITE, 0.1), (1., WHITE, 0.26)]
        };
        c.circle_linear(cx, cy, r, r, (cx, cy - r), (cx, cy + r), rim, 1.);
        if hot > 0. {
            c.circle(cx, cy, r, r, WHITE, 0.3 * hot, 1.)
        }
        for hour in 0..12 {
            let (s, k) = (hour as f32 * PI / 6.).sin_cos();
            // Twelve, three, six and nine carry the reading. The rest keep
            // the count.
            let (len, width, alpha) = if hour % 3 == 0 {
                ((r * 0.17).max(2.), 1.25, 0.74)
            } else {
                ((r * 0.09).max(1.25), 1., 0.36 + 0.14 * hot)
            };
            let (a, b) = (r - 2.5, r - 2.5 - len);
            c.line(
                cx + s * a,
                cy - k * a,
                cx + s * b,
                cy - k * b,
                width,
                WHITE,
                alpha,
            )
        }
        let Some((hour, minute)) = hands(time) else {
            // A time it cannot read leaves the face without hands, which is
            // better than a wrong hour.
            return c.dot(cx, cy, 1.6, WHITE, 0.6);
        };
        let turn = minute as f32 * 6.;
        for (degrees, len, width) in [
            ((hour % 12) as f32 * 30. + minute as f32 * 0.5, r * 0.5, 2.),
            (turn, r * 0.76, 1.5),
        ] {
            c.rotated(degrees, cx, cy, || {
                c.fill(
                    cx - width / 2.,
                    cy - len,
                    width,
                    len + r * 0.14,
                    width / 2.,
                    WHITE,
                    1.,
                )
            })
        }
        c.dot(cx, cy, 2.2, WHITE, 1.);
        c.dot(cx, cy, 0.9, INK, 1.);
        // The arc starts at twelve and grows with the light, in quarter
        // turns or less so each is one true curve.
        let sweep = turn * hot;
        if sweep > 0.5 {
            let (ink, alpha) = if p.focus {
                (WHITE, 0.85 * hot)
            } else {
                (mix(hue, WHITE, 0.3), hot * (0.55 + 0.4 * tint).min(1.))
            };
            let count = ((sweep / 90.).ceil() as usize).clamp(1, 4);
            let step = (sweep / count as f32).to_radians();
            let reach = 4. / 3. * (step / 4.).tan() * r;
            // A point on the rim and the way the rim runs there.
            let at = |angle: f32| {
                let (s, k) = angle.sin_cos();
                (cx + r * s, cy - r * k, k, s)
            };
            let mut arc = [Path::Line(cx, cy - r); 4];
            for (i, curve) in arc.iter_mut().take(count).enumerate() {
                let (x0, y0, u0, v0) = at(i as f32 * step);
                let (x1, y1, u1, v1) = at((i + 1) as f32 * step);
                *curve = Path::Curve(
                    x0 + reach * u0,
                    y0 + reach * v0,
                    x1 - reach * u1,
                    y1 - reach * v1,
                    x1,
                    y1,
                )
            }
            c.stroke(cx, cy - r, &arc[..count], ink, alpha, 1.75)
        }
    }
    /// How much of the panel's foot the readings on the wing leave clear.
    fn clear_foot(&self, h: f32) -> f32 {
        let split = self.detailed(h);
        let reach = match self.prefs.dock_widget_style {
            DockWidgetStyle::Dial => {
                let round = Self::dial_size(&self.prefs).min(h - 24.).max(12.);
                (round * 0.5 + 1.5).max(if split { 16. } else { 8. })
            }
            _ if split => 16.,
            DockWidgetStyle::Compact => 9.5 * Self::compact_scale(&self.prefs),
            _ => 13.5,
        };
        h * 0.5 - reach - 1.
    }
    /// Whether the shelf light is printed on this sheet.
    fn prints(&self, p: Palette) -> bool {
        self.dither(p) > 0. && self.prefs.dither_accent != DitherAccent::Off
    }
    /// Dither's light: one halftone along the whole foot of the panel. It is
    /// faint everywhere, stands a little higher under what is running, and
    /// is highest and in the accent under what the pointer is on.
    fn shelf_light(
        &self,
        c: &Canvas,
        p: Palette,
        slots: &[Slot],
        (left, divider, right): (f32, f32, f32),
        ctx: &SlotContext,
    ) {
        let width = self.utility_width();
        let wing = if self.leading() { left } else { divider };
        let foot = self.clear_foot(ctx.h);
        let readings = width > 1. && Self::wing(&self.prefs) > 0.;
        // One height for all of it, or it would step where the wing starts.
        let height = match self.prefs.dither_accent {
            DitherAccent::Dots => 1.,
            _ if readings && foot >= 4. => foot.min(PRINTED),
            _ => PRINTED,
        };
        let plates = Self::plates(&self.prefs);
        let tint = ctx.tint.min(1.);
        let (a, b) = (left + ctx.clear, right - ctx.clear);
        let tone = |x: f32| {
            let (mut dark, mut lit) = (0.84, 0.);
            for s in slots {
                let (d, reach) = (x - s.x, s.size * 0.95);
                let j = s.index.wrapping_sub(self.suite_count());
                if d.abs() >= reach || self.drag.is_some_and(|drag| drag.from == j) {
                    continue;
                }
                if !self.apps.get(j).is_some_and(Tile::spacer) {
                    lit = f32::max(lit, self.highlight.amount(s.index) * bump(d, reach));
                }
                if let Some(run) = self.run.get(j) {
                    // One row at rest. The second is the pointer's.
                    dark *= 1. - 0.15 * run.x * bump(d, s.size * 0.62)
                }
            }
            if readings && (wing..wing + width).contains(&x) {
                if foot < 4. {
                    return Shine::default();
                }
                for (i, plate) in plates.iter().enumerate() {
                    let Some((from, w)) = plate else { continue };
                    let near = bump(x - wing - from - w * 0.5, w * 0.68);
                    lit = f32::max(lit, self.utility_hot[i].x * near)
                }
            }
            // The ends of the panel are round. The light runs out before them.
            let end = ((x - a).min(b - x) / 18.).clamp(0., 1.);
            let level = 1. - dark * (1. - 0.86 * lit);
            Shine {
                level: level * end * (2. - end),
                accent: (lit * 2.2).min(1.) * tint,
            }
        };
        let (ink, accent) = if p.light {
            (p.ink(), ctx.hue)
        } else {
            (WHITE, mix(ctx.hue, WHITE, 0.3))
        };
        let strip = Strip {
            left: a,
            right: b,
            foot: FLOOR - 2.,
            height,
        };
        let strength = (ctx.dither * 1.4).min(1.);
        c.shelf_light(strip, p.pattern, (ink, accent), strength, tone)
    }
    /// The clock and the weather in the chosen style, from the wing's start.
    fn utilities(
        &self,
        c: &Canvas,
        p: Palette,
        time: &str,
        (start, top, h): (f32, f32, f32),
        light: (u32, f32),
    ) {
        let prefs = &self.prefs;
        let style = prefs.dock_widget_style;
        let separate = style == DockWidgetStyle::Separate;
        let dial = style == DockWidgetStyle::Dial;
        // Compact scales with the row. The others are drawn at full size.
        let k = if style == DockWidgetStyle::Compact {
            Self::compact_scale(prefs)
        } else {
            1.
        };
        let (weather_w, clock_w) = Self::cells(prefs);
        let wells = Self::wells(prefs);
        let hot = [self.utility_hot[0].x, self.utility_hot[1].x];
        // A well is always there. A plate is there only under the pointer.
        let inset = if separate { WELL_INSET } else { PLATE_INSET };
        // A face never outgrows a panel that a full row has scaled down.
        let round = Self::dial_size(prefs).min(h - 24.).max(12.);
        let split = self.detailed(h);
        let tall = h - 2. * inset;
        for (i, plate) in Self::plates(prefs).into_iter().enumerate() {
            let Some((x, w)) = plate else { continue };
            if separate || hot[i] > 0. {
                let press = self.utility_press[i].x.clamp(0., 1.);
                // Dial carries the accent on its instruments instead, and
                // Dither in the light printed along the shelf.
                self.ground(
                    c,
                    p,
                    (start + x, top + inset, w, tall),
                    (inset, separate, !dial && !self.prints(p)),
                    (hot[i], press),
                    light,
                )
            }
        }
        // The second line of an instrument comes up to full ink with it.
        let lift = hot.map(|hot| 0.81 + 0.19 * hot);
        let y = top + h * 0.5 - 1.;
        // Ink on smoked glass carries a shade, so it reads over any desktop.
        let shaded = p.glass && !p.light;
        let line = |t: &str,
                    (x, y, w): (f32, f32, f32),
                    (size, weight): (f32, u8),
                    centred: bool,
                    alpha: f32| {
            let draw = |y: f32, n: u32| {
                if centred {
                    c.text_center(t, x, y, w, size, weight, n)
                } else {
                    c.text(t, x, y, w, size, weight, n)
                }
            };
            if shaded {
                c.fade(0.55 * alpha, || draw(y + 1., 0))
            }
            c.fade(alpha, || draw(y, WHITE))
        };
        let face = (13. * k, 1);
        let detail = (10.5, 0);
        if prefs.show_weather {
            let (x, w) = wells[0].unwrap_or((0., weather_w));
            // How large the sky is drawn, and how far its reading stands
            // from it.
            let (sky, gap) = match style {
                DockWidgetStyle::Integrated => (25., 7.),
                DockWidgetStyle::Separate => (23., 6.),
                DockWidgetStyle::Compact => (17. * k, 5. * k),
                DockWidgetStyle::Dial => (round, DIAL_GAP),
            };
            if let Some((kind, temp)) = &self.weather {
                // One line has no room for the unit, and 72° says enough.
                let reading = if style == DockWidgetStyle::Compact {
                    temp.trim_end_matches(|ch: char| ch.is_ascii_alphabetic())
                } else {
                    temp.as_str()
                };
                let words = split.then(|| condition(*kind));
                // The sky and its reading are one block, with both lines on
                // one left edge. Dial starts the block at the cell's edge,
                // in step with the clock. The others centre it.
                let from = if dial {
                    x + DIAL_PAD
                } else {
                    let text = words
                        .map_or(0., |t| c.measure(t, detail.0, detail.1))
                        .max(c.measure(reading, face.0, face.1));
                    c.snap(x + ((w - sky - gap - text) / 2.).max(4.))
                };
                if dial && hot[0] > 0. && !p.focus {
                    // The sky is the Dial's weather instrument. It takes
                    // the accent as the clock's rim does.
                    c.glow(
                        start + from + sky / 2.,
                        y + 0.5,
                        sky * 0.74,
                        sky * 0.74,
                        light.0,
                        (0.34 * hot[0] * light.1).min(0.6),
                    )
                }
                c.weather_mark(
                    *kind,
                    start + from,
                    y + 0.5 - sky / 2.,
                    sky,
                    self.sky_motion.x,
                    self.icon_time,
                    self.dither(p),
                );
                let text = start + from + sky + gap;
                let at = if split { y - 6. } else { y };
                line(reading, (text, at, w), face, false, 1.);
                if let Some(words) = words {
                    line(words, (text, y + 9.5, w), detail, false, lift[0])
                }
            } else {
                line("—°", (start + x, y, w), face, true, 1.)
            }
        }
        if prefs.show_clock {
            let (x, w) = wells[1].unwrap_or((weather_w, clock_w));
            let x = start + x;
            let dated = split && !self.short_date.is_empty();
            let at = if dated { y - 6. } else { y };
            // Dial sets the time beside its face, on one left edge with the
            // day. The other styles centre both in the cell.
            let edge = dial.then(|| {
                self.face(
                    c,
                    p,
                    (x + DIAL_PAD + round / 2., y + 0.5, round / 2.),
                    time,
                    hot[1],
                    light,
                );
                x + DIAL_PAD + round + DIAL_GAP
            });
            let set = |t: &str, at: f32, style: (f32, u8), alpha: f32| match edge {
                Some(from) => line(t, (from, at, w), style, false, alpha),
                None => line(t, (x, at, w), style, true, alpha),
            };
            match meridiem(time) {
                // The digits carry the time. AM or PM is set small beside
                // them, on their baseline.
                Some((digits, half)) => {
                    let small = (9.5 * k, 1);
                    let gap = 3. * k;
                    let a = c.measure(digits, face.0, face.1);
                    let b = c.measure(half, small.0, small.1);
                    let from = edge.unwrap_or_else(|| c.snap(x + (w - a - gap - b) / 2.));
                    line(digits, (from, at, a + 4.), face, false, 1.);
                    line(
                        half,
                        (from + a + gap, at + face.0 * 0.1, b + 4.),
                        small,
                        false,
                        0.78 + 0.22 * hot[1],
                    )
                }
                None => set(time, at, face, 1.),
            }
            if dated {
                set(&self.short_date, y + 9.5, detail, lift[1])
            }
        }
    }
    fn slot_context(&self, p: Palette, top: f32) -> SlotContext {
        let hue = if self.accent == 0 {
            VIOLET
        } else {
            self.accent
        };
        let tint = self.prefs.hover_tint.strength();
        let shape = self.prefs.dock_shape;
        let h = FLOOR - top;
        // A shadow on a pale sheet is a soft grey, not a pool of black.
        let shade = if p.light { 0.42 } else { 1. };
        // How far in from each end the panel's corners reach.
        let inset = match shape {
            DockShape::Pill => h / 2.,
            DockShape::Nook => 18.,
            DockShape::Rectangular => (h * 0.245).clamp(11., 20.),
        };
        let dither = self.dither(p);
        // Where the foot of the panel is clear of its corners, a dot's
        // height above the edge. A Nook's foot flares outward instead.
        let clear = match shape {
            DockShape::Nook => 0.,
            _ => inset - 2. * (inset - 1.).max(0.).sqrt() + 1.,
        };
        SlotContext {
            top,
            h,
            clear,
            shade,
            dither,
            hue,
            tint,
            still: self.stillness(),
        }
    }
    /// How far from any change of size or place the row is: one at rest,
    /// nought as soon as something moves it by more than a little.
    fn stillness(&self) -> f32 {
        if self.drag.is_some() || self.drop_x.is_some() {
            return 0.;
        }
        [
            self.engage.x,
            self.resize.0.x,
            self.resize.1.x,
            self.wing_delta.x * 0.25,
            (self.span.x - self.pins_weight()) * 4.,
        ]
        .iter()
        .fold(1., |still, moved| still * (1. - moved.abs()).max(0.))
    }
    /// Where a tile is painted. At rest its edges fall on whole pixels, so
    /// its picture is sharp. In motion it moves by fractions, and passes from
    /// one to the other without a step.
    fn seat(c: &Canvas, s: &Slot, still: f32) -> (f32, f32, f32) {
        let to = |v: f32| v + (c.snap(v) - v) * still;
        let w = to(s.size);
        let foot = to(BASE) - (BASE - s.y - s.size);
        (to(s.x - w * 0.5), foot - w, w)
    }
    fn draw_contents_head(
        &self,
        c: &Canvas,
        p: Palette,
        time: &str,
        slots: &[Slot],
        (left, divider, right, top): (f32, f32, f32, f32),
    ) -> SlotContext {
        let ctx = self.slot_context(p, top);
        let SlotContext { h, hue, tint, .. } = ctx;
        let shape = self.prefs.dock_shape;
        let hover = self.dock_hover_alpha.x;
        let inset = match shape {
            DockShape::Pill => h / 2.,
            DockShape::Nook => 18.,
            DockShape::Rectangular => (h * 0.245).clamp(11., 20.),
        };
        if hover > 0. {
            let (a, b) = (left + inset, right - inset);
            c.glow(
                (left + right) * 0.5,
                top + 1.,
                (right - left) * 0.49,
                26.,
                hue,
                0.1 * hover * tint,
            );
            // The rim catches a light that follows the pointer.
            let x = self.focus.x.clamp(a.min(b), b.max(a));
            c.clip(a, top - 26., b - a, 52., || {
                // Near an end it draws in, so the clip never cuts it.
                let reach = (x - a).min(b - x).clamp(48., 126.);
                let at = x.clamp((a + reach).min(b - reach), (b - reach).max(a + reach));
                c.glow(
                    at,
                    top + 1.,
                    reach,
                    22.,
                    hue,
                    (0.15 * hover * tint).min(0.6),
                );
                // Where the rim's own highlight comes along, a second one
                // over it would be a second lamp.
                if !(p.glass && self.follows_light()) {
                    c.bars(
                        &[(at - reach, top, 2. * reach, c.px)],
                        0.,
                        (at - reach, top),
                        (at + reach, top),
                        &[(0., WHITE, 0.), (0.5, 0xffffff, 0.62), (1., WHITE, 0.)],
                        hover,
                    )
                }
            })
        }
        if self.prints(p) {
            self.shelf_light(c, p, slots, (left, divider, right), &ctx)
        }
        let width = self.utility_width();
        if width > 1. {
            let start = if self.leading() { left } else { divider };
            // Wells set the instruments apart on their own. The other two
            // styles share the panel with the icons, across a hairline.
            if self.prefs.dock_widget_style != DockWidgetStyle::Separate {
                Self::separator(c, p, divider, (top + 14., h - 28.), 1.25)
            }
            // The clip keeps a wing that is easing shut from spilling over
            // the icons.
            c.clip(start, top, width, h, || {
                self.utilities(c, p, time, (start, top, h), (hue, tint))
            })
        }
        for (tile, slot, scale) in &self.departures {
            if let Some(icon) = &tile.icon {
                let w = slot.size * scale.x;
                // On the shelf it sinks to its foot. In the air it closes on
                // its middle.
                let foot = slot.y + slot.size;
                let share = if foot < BASE - 4. { 0.5 } else { 1. };
                let y = slot.y + (slot.size - w) * share;
                c.fade(scale.x, || self.icon(c, icon, slot.x - w / 2., y, w));
            }
        }
        ctx
    }
    /// Draw a tile as its press leaves it: lower and a little wider about the
    /// point it stands on, so its foot never leaves the shelf.
    fn squashed(&self, c: &Canvas, i: usize, (x, foot): (f32, f32), draw: impl FnOnce()) {
        let press = self.press[i].x.clamp(-0.6, 1.2);
        if press == 0. {
            return draw();
        }
        c.stretch(x, foot, 1. + 0.045 * press, 1. - 0.1 * press, draw)
    }
    fn draw_slot(&self, c: &Canvas, p: Palette, s: &Slot, ctx: SlotContext, parts: SlotParts) {
        let SlotContext {
            top,
            h,
            shade,
            hue,
            tint,
            still,
            ..
        } = ctx;
        if s.size < 2. {
            return;
        }
        let i = s.index;
        let (x, y, w) = Self::seat(c, s, still);
        let hot = self.highlight.amount(i);
        let lifted = self.drag.is_some_and(|d| d.from + self.suite_count() == i);
        if let Some(tile) = self
            .apps
            .get(i.wrapping_sub(self.suite_count()))
            .filter(|t| t.spacer())
        {
            if parts.body {
                self.spacer(
                    c,
                    p,
                    tile,
                    s,
                    (top, h),
                    hot.max(if lifted { 1. } else { 0. }),
                );
            }
            return;
        }
        if parts.body {
            let light = self.prefs.dock_hover_light;
            if hot > 0. && light != DockHoverLight::Off {
                c.glow(
                    s.x,
                    y + w * 0.49,
                    w * 0.72,
                    w * 0.74,
                    hue,
                    (0.34 * hot * tint).min(0.7),
                );
                // The pool tightens against the contact point as the icon lifts.
                let lift = ((BASE - y - w) / w).clamp(0., 1.);
                let radius = w * (0.60 - 0.19 * lift);
                if self.prints(p) {
                    // The printed light on the shelf is the pool.
                } else if light == DockHoverLight::Line {
                    c.linear(
                        s.x - radius,
                        BASE + 1.,
                        2. * radius,
                        2.,
                        1.,
                        true,
                        &[
                            (0., hue, 0.),
                            (0.5, mix(hue, WHITE, 0.56), (0.46 * hot * tint).min(0.8)),
                            (1., hue, 0.),
                        ],
                    );
                    // Light spilled on the shelf under the icon.
                    c.glow(
                        s.x,
                        BASE + 3.,
                        w * 0.6,
                        5.5,
                        mix(hue, WHITE, 0.35),
                        (0.4 * hot * tint).min(0.8),
                    );
                } else {
                    // No edge to it: a wide pool on the shelf with a brighter
                    // heart under the icon, both soft all the way round.
                    c.glow(
                        s.x,
                        BASE + 3.,
                        radius * 1.25,
                        7.,
                        hue,
                        (0.3 * hot * tint).min(0.6),
                    );
                    c.glow(
                        s.x,
                        BASE + 2.5,
                        radius * 0.62,
                        3.6,
                        mix(hue, WHITE, 0.45),
                        (0.42 * hot * tint).min(0.8),
                    );
                }
            }
            if let Some(tool) = self.suite_slot_at(i) {
                self.squashed(c, i, (s.x, y + w), || {
                    c.suite_pose(tool, x, y, w, self.optics[i].x, self.icon_time, 1.);
                    if hot > 0. {
                        c.ring(
                            x - 0.5,
                            y - 0.5,
                            w + 1.,
                            w + 1.,
                            w * 0.27 + 0.5,
                            mix(hue, WHITE, 0.45),
                            (0.46 * hot * tint).min(0.85),
                            1.,
                        )
                    }
                });
                return;
            }
        } else if self.suite_slot_at(i).is_some() {
            return;
        }
        let tile = &self.apps[i - self.suite_count()];
        if parts.body {
            if lifted {
                c.glow(s.x, y + w - 2., w * 0.62, w * 0.19, 0, 0.91 * shade);
                if self.away.x > 0. {
                    let glow = 0.5 * self.away.x;
                    c.glow(s.x, y + w * 0.5, w * 0.9, w * 0.9, ROSE, glow)
                }
            } else {
                // The contact shadow stays on the shelf. As the icon rises it
                // draws in and thins out, and is all but gone at the top of
                // a full hop.
                let rise = (BASE - s.y - s.size).max(0.) / w;
                let near = 1. / (1. + 14. * rise * rise + 1.6 * rise);
                c.glow(
                    s.x,
                    BASE - 2.,
                    w * (0.3 + 0.32 * near),
                    w * 0.19 * (0.45 + 0.55 * near),
                    0,
                    0.91 * near * shade,
                )
            }
            // A file held over a tile that takes drops lights it.
            let taking = self.drop_glow.x * if self.drop_on == Some(i) { 1. } else { 0. };
            if taking > 0. {
                c.glow(s.x, y + w * 0.5, w * 0.95, w * 0.95, ROSE, 0.42 * taking);
                c.ring(
                    x - 3.,
                    y - 3.,
                    w + 6.,
                    w + 6.,
                    w * 0.27 + 3.,
                    ROSE,
                    0.8 * taking,
                    1.5,
                )
            }
            self.squashed(c, i, (s.x, y + w), || {
                if tile.kind == ItemKind::Widget {
                    self.widget(c, tile, i - self.suite_count(), (x, y, w), hot, (hue, tint))
                } else if let Some(icon) = &tile.icon {
                    // A shortcut shows the icon Windows gives it, whatever
                    // style the app icons are drawn in.
                    if tile.kind == ItemKind::Shortcut {
                        c.icon_fitted(icon, x, y, w, true)
                    } else {
                        self.icon(c, icon, x, y, w)
                    }
                } else {
                    let fallback = match tile.kind {
                        ItemKind::Folder => Glyph::Folder,
                        ItemKind::Shortcut => Glyph::External,
                        _ => Glyph::Window,
                    };
                    c.widget_icon(fallback, x, y, w, p, false)
                }
            })
        }
        if parts.badge && !lifted {
            let (state, landed) = self.badges[i - self.suite_count()];
            if let Some(state) = state.filter(|_| landed.x > 0.) {
                let motion = (self.prefs.icon_micro_animations
                    && !self.reduced
                    && !self.prefs.reduced_motion
                    && self.prefs.signal_mode != SignalMode::Still)
                    .then_some(self.icon_time);
                let (bx, by, badge) = self.badge_seat(c.px, (x, y, w), landed.x);
                // The LED tile takes the emblem's place and its clock. The
                // clock runs for an agent at work or waiting, so any
                // other state holds its still glyph.
                match self.signal() {
                    Some(style) => {
                        let live = state == AgentStatus::Working
                            || (state == AgentStatus::Waiting
                                && self.prefs.agent_attention_style != AgentAttentionStyle::Quiet);
                        let time = motion.filter(|_| live && style.animated);
                        c.signal(bx, by, badge, Signal::agent(state), time, 0., style)
                    }
                    None => c.emblem(
                        state,
                        bx,
                        by,
                        badge,
                        motion,
                        self.prefs.agent_attention_style == AgentAttentionStyle::Quiet,
                    ),
                }
            }
        }
        if parts.indicator {
            if !lifted {
                self.mark(c, p, i - self.suite_count(), s.x, (hot, tint, hue))
            }
        }
    }
    /// The mark under an app: a short bar for one that runs, a long bright
    /// one for the one in use, a second piece beside it for more windows. An
    /// app that asks for its user is amber and shaped like an exclamation
    /// mark on its side, so it is told by its form as well.
    fn mark(&self, c: &Canvas, p: Palette, j: usize, x: f32, (hot, tint, hue): (f32, f32, u32)) {
        let intensity = self.prefs.indicator_intensity as f32 / 100.;
        let on = self.run[j].x;
        let wait = self.wait[j];
        if wait > 0. {
            // Breathing in the accent, up from nothing and slower than a
            // pulse. It holds still where motion is reduced.
            let breath = if self.reduced {
                0.6
            } else {
                0.55 - 0.45 * (wait * 1.5 * PI).cos()
            };
            let fade = (wait / 0.2).min(1.) * ((PATIENCE - wait) / 0.5).clamp(0., 1.);
            let ink = if p.light { hue } else { mix(hue, WHITE, 0.42) };
            c.fade(fade * (1. - on) * intensity.min(1.), || {
                if !p.contrast && !p.focus && !self.prints(p) {
                    c.glow(x, MARK, 20., 7., hue, 0.42 * breath * tint.min(1.))
                }
                c.fade(0.3 + 0.7 * breath, || {
                    let ink = (!p.focus).then_some(ink);
                    c.running_in(x, MARK, 6. + 6. * breath, false, 0.5, p, ink)
                })
            })
        }
        if on <= 0. {
            return;
        }
        let twin = self.multi[j].x.clamp(0., 1.);
        let front = self.front[j].x.clamp(0., 1.);
        let asks = self.asks[j].x;
        let between = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let first = between(between(7., 18. - 5. * twin, front), 11., asks) + 2. * hot;
        let second = between(between(7., 5., front) * twin, 3., asks);
        let gap = 3. * twin.max(asks);
        let amber = if p.light { ASKS.1 } else { ASKS.0 };
        let ink = (asks > 0.5).then_some(amber);
        let light = front.max(hot);
        c.fade(on * intensity.min(1.), || {
            if intensity > 1. && !p.contrast && !p.focus {
                c.glow(x, MARK, 11., 3., PEARL, (intensity - 1.) * 0.75);
            }
            if asks > 0. && !p.contrast && !p.focus && !self.prints(p) {
                c.glow(x, MARK, 17., 7., amber, 0.4 * asks)
            }
            let left = x - (first + gap + second) * 0.5;
            let pieces = [
                (left, first * (0.45 + 0.55 * on), light),
                // The windows behind are never brighter than the one in use.
                (left + first + gap, second, hot),
            ];
            match self.prefs.running_indicator {
                RunningIndicator::LuminousBar => {
                    for (x, w, t) in pieces.into_iter().filter(|(_, w, _)| *w > 0.5) {
                        let alpha = 0.72 + 0.28 * t.max(asks);
                        // A mark in Dither is flat ink, dimmed by its colour.
                        c.fade(if p.contrast { 1. } else { alpha }, || {
                            c.running_in(x + w * 0.5, MARK, w - 4. * t, false, t, p, ink)
                        })
                    }
                }
                RunningIndicator::SubtleDot => {
                    // The saved SubtleDot option now draws the window's
                    // outline. A second window slides up behind it.
                    c.window_tabs((x, MARK), (twin, front.max(asks), hot), p, ink);
                }
                RunningIndicator::MinimalLine => {
                    let h = if light.max(asks) > 0.5 { 2. } else { 1. };
                    let y = c.snap(MARK - h * 0.5 + 0.5);
                    for (x, w, t) in pieces {
                        let ink = ink.unwrap_or(PEARL);
                        c.fill(x, y, w, h, 0., ink, 0.6 + 0.4 * t.max(asks))
                    }
                }
            }
        })
    }
    /// Where an agent's badge sits on an icon: over the corner, where there
    /// is the least to cover, and out past it. Its lights are whole pixels,
    /// so its size is a whole number of them, and it keeps that size while
    /// the icon grows under it.
    fn badge_seat(&self, px: f32, (x, y, w): (f32, f32, f32), landed: f32) -> (f32, f32, f32) {
        let m = self.metrics();
        // Eleven parts: nine lights and the frame round them.
        let part = ((m.icon * 0.42).clamp(15., 22.) / (11. * px))
            .round()
            .max(1.);
        let size = part * 11. * px;
        let out = (size * 0.38).min(m.gap * 0.5 + 2.5);
        let near = |v: f32| (v / px).round() * px;
        let (bx, by) = (x + w + near(out) - size, y - near(out * 0.8));
        // It grows out of the corner it sits on.
        let k = landed.max(0.);
        (
            bx + size * 0.4 * (1. - k),
            by + size * 0.6 * (1. - k),
            size * k,
        )
    }
    #[allow(clippy::type_complexity)]
    fn contents(
        &self,
        c: &Canvas,
        p: Palette,
        time: &str,
        (slots, left, divider, right, top, marker): (&[Slot], f32, f32, f32, f32, Option<f32>),
    ) {
        let m = self.metrics();
        let ctx = self.draw_contents_head(c, p, time, slots, (left, divider, right, top));
        for s in slots {
            self.draw_slot(c, p, s, ctx, SlotParts::ALL);
        }
        if let Some(x) = marker.filter(|_| self.drag.is_none() || self.lift.x >= 0.78) {
            let narrow = self
                .drag
                .is_some_and(|d| self.weight(d.from + self.suite_count()) < 1.);
            if narrow {
                // A line is set down on a line.
                let y = (top + BASE) / 2. + 6.;
                c.running(x, y, m.icon - 4., true, 1., p)
            } else {
                // The place itself, as large as what will stand in it.
                let open = self.gaps.iter().fold(0f32, |most, g| most.max(g.x));
                let k = ((open - 0.5) * 2.).clamp(0., 1.);
                let w = m.icon * (0.8 + 0.2 * k);
                let (left, up, r) = (x - w * 0.5, BASE - w, w * 0.25);
                let ink = if p.focus {
                    WHITE
                } else {
                    mix(ctx.hue, WHITE, 0.4)
                };
                c.fade(k, || {
                    c.fill(left, up, w, w, r, ink, 0.12);
                    c.ring(
                        left + 0.75,
                        up + 0.75,
                        w - 1.5,
                        w - 1.5,
                        r - 0.75,
                        ink,
                        0.85,
                        1.5,
                    )
                })
            }
        }
        self.draw_tip(c, p);
    }
    /// The outline of the label: a rounded body with a pointer under it, at
    /// `k` of its size about the pointer's tip.
    fn bubble((x, y, w, h): (f32, f32, f32, f32), at: f32, k: f32) -> (f32, f32, [Path; 11]) {
        use Path::*;
        let foot = y + h + POINTER;
        let (x, y) = (at + (x - at) * k, foot + (y - foot) * k);
        let (w, h, s) = (w * k, h * k, POINTER * k);
        let round = 9. * k;
        let q = round * 0.42;
        let (r, b) = (x + w, y + h);
        (
            x + round,
            y,
            [
                Line(r - round, y),
                Curve(r - q, y, r, y + q, r, y + round),
                Line(r, b - round),
                Curve(r, b - q, r - q, b, r - round, b),
                Line(at + 7.5 * k, b),
                Curve(at + 4. * k, b, at + 2. * k, b + s, at, b + s),
                Curve(at - 2. * k, b + s, at - 4. * k, b, at - 7.5 * k, b),
                Line(x + round, b),
                Curve(x + q, b, x, b - q, x, b - round),
                Line(x, y + round),
                Curve(x, y + q, x + q, y, x + round, y),
            ],
        )
    }
    /// The label's body, the point it stands on and how far it has grown.
    fn tip_frame(&self) -> ((f32, f32, f32, f32), f32, f32) {
        let fit = self.tip_fit.borrow().1;
        // While one name takes another's place the body eases between their
        // widths. Before that a name has its full width at once.
        let w = if self.tip_pass.x < 1. {
            self.tip_w.x
        } else {
            self.tip_w.x.max(fit)
        }
        .max(44.);
        let mut x = self.tip_x.x.clamp(18. + w / 2., WIDTH - 18. - w / 2.) - w / 2.;
        // Sharp once it has stopped. On its way it moves by fractions.
        let grid = self.grid.get();
        if self.tip_x.v == 0. && grid > 0. {
            x = (x * grid).round() / grid
        }
        let at = self.tip_x.x.clamp(x + 17., x + w - 17.);
        ((x, self.tip_y, w, 28.), at, 0.9 + 0.1 * self.tip_alpha.x)
    }
    /// The label's outline and how far it has faded in, for the glass behind
    /// it. None while there is no label.
    pub fn tip_outline(&self) -> Option<(Outline, f32)> {
        if self.tip_alpha.x <= 0. || self.tooltip.is_empty() {
            return None;
        }
        let (body, at, grown) = self.tip_frame();
        let (x, y, path) = Self::bubble(body, at, grown);
        let path = path.to_vec();
        Some((Outline::Path { x, y, path }, self.tip_alpha.x))
    }
    /// The name of the tile under the pointer, in a bubble of the Dock's own
    /// material. Near an end of the window the body stops and the pointer
    /// stays on its icon. A glass one has its own glass behind it.
    fn draw_tip(&self, c: &Canvas, p: Palette) {
        let alpha = self.tip_alpha.x;
        if alpha <= 0. {
            return;
        }
        {
            let mut fit = self.tip_fit.borrow_mut();
            if fit.0 != self.tooltip {
                *fit = (self.tooltip.clone(), c.measure(&self.tooltip, 13., 1) + 26.)
            }
        }
        self.grid.set(1. / c.px);
        let ((x, y, w, h), at, grown) = self.tip_frame();
        let mut p = p.lifted();
        // Its walls would be a pixel deep, for five more shapes a frame. The
        // rim alone says it is glass.
        p.glass_lens = 0.;
        c.fade(alpha, || {
            let (left, top, path) = Self::bubble((x, y, w, h), at, grown);
            let Some(body) = c.path_shape(left, top, &path, true) else {
                return;
            };
            let foot = y + h + POINTER;
            let b = (
                at + (x - at) * grown,
                foot - (h + POINTER) * grown,
                w * grown,
                (h + POINTER) * grown,
            );
            c.inked(false, || {
                c.cast_shadow(&body, b, 9., 9., p);
                c.keyline(&body, p);
                c.material(&body, b, p);
                c.material_edge(&body, b, p)
            });
            // It grows out of the point that touches the icon.
            c.stretch(at, foot, grown, grown, || {
                let mid = x + w / 2.;
                let pass = self.tip_pass.x.clamp(0., 1.);
                let ink = match (self.warn.x > 0.5, p.light) {
                    (false, _) => WHITE,
                    (true, false) => 0xffa3ab,
                    (true, true) => 0xa3283a,
                };
                let name = |label: &str, dx: f32, alpha: f32| {
                    if alpha > 0. {
                        let left = mid - 150. + dx * self.tip_way;
                        c.fade(alpha, || {
                            c.text_center(label, left, y + 13.5, 300., 13., 1, ink)
                        })
                    }
                };
                c.clip(x + 5., y, w - 10., h, || {
                    name(&self.tip_was, -16. * pass, 1. - 2.6 * pass);
                    name(
                        &self.tooltip,
                        16. * (1. - pass),
                        ((pass - 0.38) / 0.62).max(0.),
                    )
                })
            })
        })
    }
}
/// The digits of a time and its AM or PM, when it ends in one.
fn meridiem(time: &str) -> Option<(&str, &str)> {
    let (digits, half) = time.rsplit_once(' ')?;
    (!digits.is_empty()
        && (1..=3).contains(&half.len())
        && half.bytes().all(|b| b.is_ascii_alphabetic()))
    .then_some((digits, half))
}
/// The hour and the minute a time shows, whatever is written around them:
/// the Dial's hands are set from the same words its digits are.
fn hands(time: &str) -> Option<(u32, u32)> {
    let (before, after) = time.split_once(':')?;
    let lead = before.len() - before.bytes().rev().take_while(u8::is_ascii_digit).count();
    let end = after.bytes().take_while(u8::is_ascii_digit).count();
    let (hour, minute) = (before[lead..].parse().ok()?, after[..end].parse().ok()?);
    (hour < 24 && minute < 60).then_some((hour, minute))
}
/// One word for the sky, set under the temperature.
fn condition(sky: WeatherSky) -> &'static str {
    use WeatherSky::*;
    match sky {
        ClearDay | ClearNight => "Clear",
        PartlyCloudy | PartlyCloudyNight => "Mixed",
        Cloudy => "Cloudy",
        Rain => "Rain",
        Storm => "Storm",
        Snow => "Snow",
        Fog => "Fog",
    }
}
fn short(name: &str) -> String {
    let mut label: String = name.chars().take(21).collect();
    if label.len() != name.len() {
        label.push('…')
    }
    label
}
/// Width of a tooltip before its label has been measured on a canvas.
fn tip_width(name: &str) -> f32 {
    let text: f32 = name
        .chars()
        .take(22)
        .map(|ch| match ch {
            'i' | 'l' | 'j' | 't' | 'f' | 'r' | 'I' | '.' | ',' | ' ' | '1' => 4.6,
            'm' | 'w' | 'M' | 'W' => 10.6,
            ch if ch.is_uppercase() => 8.9,
            ch if ch.is_ascii() => 7.2,
            _ => 12.5,
        })
        .sum();
    (text + 26.).clamp(58., 230.)
}
/// Time from pointer exit through grace to 90% of the return travel.
pub fn return_ms(preset: ExitSmoothness) -> u32 {
    let mut dock = Dock::default();
    dock.prefs.exit_smoothness = preset;
    measured_return(dock)
}
fn measured_return(mut dock: Dock) -> u32 {
    dock.set_apps(vec![Tile::default(); 4]);
    dock.hover = Some(dock.center(1));
    dock.update(1., true);
    dock.hover = None;
    (1..=2000)
        .find(|_| {
            dock.update(0.001, false);
            dock.amounts[1].x <= 0.1 * dock.prefs.magnification
        })
        .unwrap_or(2001)
}
#[cfg(test)]
fn full_suite() -> Dock {
    let mut dock = Dock::default();
    dock.prefs.dock_suite = DockSuiteIcons::all(true);
    dock.prefs.show_weather = false;
    dock
}
#[cfg(test)]
const SUITE: usize = MAX_TOOLS;
#[test]
fn exit_and_tooltip() {
    // Gentle, Balanced, Crisp, Ultra gentle, then Custom at its default.
    for (preset, range) in
        ExitSmoothness::ALL
            .iter()
            .zip([450..=600, 250..=350, 140..=210, 680..=760, 270..=330])
    {
        let ms = return_ms(*preset);
        assert!(range.contains(&ms), "{preset:?} {ms}")
    }
    // A custom time is honoured across its whole slider.
    for ms in [120u16, 175, 300, 510, 720, 900] {
        let mut d = full_suite();
        d.prefs.exit_smoothness = ExitSmoothness::Custom;
        d.prefs.return_ms = ms;
        let got = measured_return(d) as f32;
        assert!((got / ms as f32 - 1.).abs() < 0.08, "{ms} {got}")
    }
    // The named presets sit on the same curve as a custom time.
    let ultra = return_ms(ExitSmoothness::UltraGentle);
    assert!(ultra > return_ms(ExitSmoothness::Gentle));
    let mut d = full_suite();
    d.hover = Some(d.center(0));
    d.update(0.16, false);
    d.hover = None;
    d.update(0.11, false);
    assert_eq!(d.tooltip, "Dictate");
    assert!((d.tip_alpha.x - 0.5).abs() < 0.001);
    d.update(0.12, false);
    assert!(d.tooltip.is_empty());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suite_and_utility_share_geometry_with_clicks() {
        for mask in 0..16 {
            let mut d = Dock::default();
            let suite = DockSuiteIcons {
                dictate: mask & 1 != 0,
                capture: mask & 2 != 0,
                search: mask & 4 != 0,
                settings: mask & 8 != 0,
            };
            d.prefs.dock_suite = suite;
            let expected: Vec<usize> = (0..4).filter(|n| mask & (1 << n) != 0).collect();
            assert_eq!(suite.enabled_slots(), expected);
            assert_eq!(suite.all_on(), mask == 15);
            assert_eq!(suite.any_on(), mask != 0);
            assert_eq!(d.suite_count(), expected.len());
            d.set_apps(vec![Tile {
                id: "app".into(),
                name: "First".into(),
                ..Default::default()
            }]);
            for position in ClockPosition::ALL {
                d.prefs.clock_position = *position;
                for shape in DockShape::ALL {
                    d.prefs.dock_shape = *shape;
                    for format in ClockFormat::ALL {
                        d.prefs.clock_format = *format;
                        for flags in 0..4 {
                            d.prefs.show_weather = flags & 1 != 0;
                            d.prefs.show_clock = flags & 2 != 0;
                            d.update(1., true);
                            let l = d.layout();
                            assert_eq!(l.slots.len(), expected.len() + 1);
                            let wing = if d.prefs.show_weather { 83. } else { 0. }
                                + if !d.prefs.show_clock {
                                    0.
                                } else if *format == ClockFormat::Hour12 {
                                    88.
                                } else {
                                    65.
                                };
                            let start = if *position == ClockPosition::Left {
                                l.left
                            } else {
                                l.divider
                            };
                            let edge = if *position == ClockPosition::Left {
                                l.divider
                            } else {
                                l.right
                            };
                            assert!((edge - start - wing).abs() < 0.001);
                            assert_eq!(d.utility_width(), wing);
                            assert!((d.utility_center() - (edge + start) * 0.5).abs() < 0.001);
                            if d.prefs.show_weather {
                                assert_eq!(d.utility_at(start + 30.), Some(Utility::Weather))
                            }
                            if d.prefs.show_clock {
                                assert_eq!(d.utility_at(edge - 12.), Some(Utility::Clock))
                            }
                            if flags == 0 {
                                assert_eq!(d.utility_at(start), None)
                            }
                            for (i, slot) in l.slots.iter().enumerate() {
                                assert_eq!(d.suite_slot_at(i), expected.get(i).copied());
                                assert!((slot.x - d.center(i)).abs() < 0.001);
                                assert!(d.utility_at(slot.x).is_none());
                                d.start(slot.x, 140.);
                                assert_eq!(d.finish(slot.x, 140.), Some(i));
                                d.cancel();
                            }
                        }
                    }
                }
            }
        }
    }

    /// Each widget style has its own widths. The layout, the hit tests and
    /// the wells agree about them on both sides of the Dock, with either or
    /// both instruments shown.
    #[test]
    fn widget_styles_share_geometry_with_clicks() {
        for style in DockWidgetStyle::ALL {
            for size in DockIconSize::ALL {
                for position in ClockPosition::ALL {
                    for shape in DockShape::ALL {
                        for format in ClockFormat::ALL {
                            for flags in 0..8 {
                                let mut d = full_suite();
                                d.prefs.dock_widget_style = *style;
                                d.prefs.dock_icon_size = *size;
                                d.prefs.clock_position = *position;
                                d.prefs.dock_shape = *shape;
                                d.prefs.clock_format = *format;
                                d.prefs.show_weather = flags & 1 != 0;
                                d.prefs.show_clock = flags & 2 != 0;
                                d.prefs.dock_details = flags & 4 != 0;
                                d.set_apps(vec![Tile {
                                    id: "app".into(),
                                    ..Default::default()
                                }]);
                                d.update(1., true);
                                widget_geometry(&mut d)
                            }
                        }
                    }
                }
            }
        }
    }
    fn widget_geometry(d: &mut Dock) {
        let p = d.prefs.clone();
        let tag = format!(
            "{:?} {:?} {:?} {:?} weather {} clock {}",
            p.dock_widget_style,
            p.dock_icon_size,
            p.clock_position,
            p.clock_format,
            p.show_weather,
            p.show_clock
        );
        let l = d.layout();
        let leading = p.clock_position == ClockPosition::Left;
        let (weather, clock) = Dock::cells(&p);
        let wing = weather + clock;
        assert_eq!((weather > 0., clock > 0.), (p.show_weather, p.show_clock));
        assert_eq!(d.utility_width(), wing, "{tag}");
        let (start, edge) = if leading {
            (l.left, l.divider)
        } else {
            (l.divider, l.right)
        };
        assert!((edge - start - wing).abs() < 0.001, "{tag}");
        assert!((d.utility_center() - (edge + start) * 0.5).abs() < 0.001);
        // The panel stays centred and inside its window.
        assert!((l.left + l.right - WIDTH).abs() < 0.01, "{tag}");
        assert!(l.left >= d.margin() && l.right <= WIDTH - d.margin());
        // Each instrument answers across its whole cell, and nothing beyond
        // the wing answers at all.
        if p.show_weather {
            for x in [0.5, weather * 0.5, weather - 0.5] {
                assert_eq!(d.utility_at(start + x), Some(Utility::Weather), "{tag}")
            }
        }
        if p.show_clock {
            for x in [weather + 0.5, weather + clock * 0.5, wing - 0.5] {
                assert_eq!(d.utility_at(start + x), Some(Utility::Clock), "{tag}")
            }
        }
        assert_eq!(d.utility_at(start - 1.), None);
        assert_eq!(d.utility_at(edge + 1.), None);
        if wing == 0. {
            assert_eq!(d.utility_at(start), None)
        }
        // A press and a release on the weather is a click. A release that
        // has slid onto the clock is not.
        if p.show_weather && p.show_clock {
            d.start(start + 1., 140.);
            assert_eq!(d.finish_utility(start + weather + 1.), None);
            d.start(start + 1., 140.);
            assert_eq!(
                d.finish_utility(start + weather - 1.),
                Some(Utility::Weather)
            );
            d.cancel()
        }
        // The icons keep clear of the wing and still take their clicks.
        for (i, slot) in l.slots.iter().enumerate() {
            assert!(d.utility_at(slot.x).is_none(), "{tag}");
            if leading {
                assert!(slot.left() > l.divider + 4., "{tag}")
            } else {
                assert!(slot.right() + 4. < l.divider, "{tag}")
            }
            assert!((slot.x - d.center(i)).abs() < 0.001);
            d.start(slot.x, 140.);
            assert_eq!(d.finish(slot.x, 140.), Some(i));
            d.cancel()
        }
        // Only Separate has wells. They stand one inset in from both ends
        // of the wing, a gap apart, each inside its own instrument's cell.
        let wells: Vec<_> = Dock::wells(&p).into_iter().flatten().collect();
        if p.dock_widget_style == DockWidgetStyle::Separate {
            assert_eq!(wells.len(), p.show_weather as usize + p.show_clock as usize);
            if let (Some(first), Some(last)) = (wells.first(), wells.last()) {
                assert!((first.0 - WELL_INSET).abs() < 0.001, "{tag}");
                assert!(
                    (last.0 + last.1 - (wing - WELL_INSET)).abs() < 0.001,
                    "{tag}"
                );
            }
            if let [a, b] = wells[..] {
                assert!((b.0 - a.0 - a.1 - WELL_GAP).abs() < 0.001, "{tag}");
                assert_eq!(
                    d.utility_at(start + a.0 + a.1 - 0.5),
                    Some(Utility::Weather)
                );
                assert_eq!(d.utility_at(start + b.0 + 0.5), Some(Utility::Clock))
            }
            // Two lines and a well's own margins fit in the shortest panel.
            let h = FLOOR - l.top;
            assert!(wells.iter().all(|w| w.1 >= 64.) && h - 2. * WELL_INSET >= 44.)
        } else {
            assert!(wells.is_empty())
        }
        // What the pointer lights is the well where there is one, and
        // elsewhere a plate inside the instrument's own cell. A popover
        // hangs from its middle.
        let plates = Dock::plates(&p);
        for (plate, (utility, cell)) in plates.into_iter().zip([
            (Utility::Weather, (0., weather)),
            (Utility::Clock, (weather, clock)),
        ]) {
            let Some((x, w)) = plate else {
                assert_eq!(cell.1, 0., "{tag}");
                assert_eq!(d.utility_anchor(utility), d.utility_center(), "{tag}");
                continue;
            };
            assert!(x > cell.0 && x + w < cell.0 + cell.1 && w > 30., "{tag}");
            let anchor = d.utility_anchor(utility);
            assert!((anchor - (start + x + w * 0.5)).abs() < 0.001, "{tag}");
            assert_eq!(d.utility_at(anchor), Some(utility), "{tag}")
        }
        if p.dock_widget_style == DockWidgetStyle::Separate {
            assert_eq!(plates, Dock::wells(&p))
        } else if let [Some(a), Some(b)] = plates {
            assert!((a.0 - PLATE_INSET).abs() < 0.001, "{tag}");
            assert!((b.0 - a.0 - a.1 - PLATE_GAP).abs() < 0.001, "{tag}");
            assert!((b.0 + b.1 - (wing - PLATE_INSET)).abs() < 0.001, "{tag}")
        }
        // Dial has room for a face, the space around it and a reading in
        // each cell, and the face fits the shortest panel.
        if p.dock_widget_style == DockWidgetStyle::Dial {
            let face = Dock::dial_size(&p);
            assert!((34. ..=FLOOR - l.top - 24.).contains(&face), "{tag}");
            for cell in [weather, clock] {
                assert!(cell == 0. || cell >= face + 2. * DIAL_PAD + DIAL_GAP + 40.)
            }
        }
        // Compact is one line whatever the setting says.
        assert_eq!(
            d.detailed(FLOOR - l.top),
            p.dock_details && p.dock_widget_style != DockWidgetStyle::Compact,
            "{tag}"
        );
        assert!(!d.detailed(40.))
    }
    /// Integrated keeps the widths it always had. Separate adds only its
    /// wells' margins. Compact is the narrowest and follows the icon size.
    /// Dial is the widest: each instrument has a face and a reading.
    #[test]
    fn widget_style_widths() {
        use DockWidgetStyle::*;
        let wing = |style, size, format, weather, clock| {
            Dock::wing(&Preferences {
                dock_widget_style: style,
                dock_icon_size: size,
                clock_format: format,
                show_weather: weather,
                show_clock: clock,
                ..Default::default()
            })
        };
        let (std, small, large) = (
            DockIconSize::Standard,
            DockIconSize::Compact,
            DockIconSize::Large,
        );
        for (format, integrated, separate, compact, dial) in [
            (ClockFormat::Hour12, 171., 178., 130., 234.),
            (ClockFormat::Hour24, 148., 166., 114., 216.),
        ] {
            assert_eq!(wing(Integrated, std, format, true, true), integrated);
            assert_eq!(wing(Separate, std, format, true, true), separate);
            assert_eq!(wing(Compact, std, format, true, true), compact);
            assert_eq!(wing(Dial, std, format, true, true), dial);
            // The faces follow the icons, and so does the wing: 35, 38 and
            // 42 across, twice over.
            let faces = [small, std, large].map(|s| wing(Dial, s, format, true, true));
            assert_eq!([faces[0] - dial, faces[2] - dial], [-6., 8.]);
            // Compact saves a seventh of the wing or more, at every icon size.
            let sizes = [small, std, large].map(|s| wing(Compact, s, format, true, true));
            assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2], "{sizes:?}");
            assert!(sizes[2] < integrated * 0.86, "{sizes:?}");
            // The full-size styles do not change with the icons.
            for style in [Integrated, Separate] {
                let at = |s| wing(style, s, format, true, true);
                assert!(at(small) == at(std) && at(std) == at(large))
            }
            // Either instrument alone is narrower than the pair in any style.
            for style in DockWidgetStyle::ALL {
                let both = wing(*style, std, format, true, true);
                let (weather, clock) = (
                    wing(*style, std, format, true, false),
                    wing(*style, std, format, false, true),
                );
                assert!(weather > 40. && clock > 40. && weather < both && clock < both);
                assert_eq!(wing(*style, std, format, false, false), 0.)
            }
        }
    }
    /// A change of widget style eases the wing to its new width and leaves
    /// the panel centred.
    #[test]
    fn widget_style_eases_between_widths() {
        let mut d = styled(
            DockShape::Pill,
            DockIconSize::Standard,
            DockSpacing::Balanced,
            4,
        );
        d.prefs.show_weather = true;
        d.update(1., true);
        assert_eq!(d.utility_width(), 171.);
        for style in [
            DockWidgetStyle::Compact,
            DockWidgetStyle::Dial,
            DockWidgetStyle::Separate,
            DockWidgetStyle::Integrated,
        ] {
            let from = d.utility_width();
            let mut prefs = d.prefs.clone();
            prefs.dock_widget_style = style;
            let to = Dock::wing(&prefs);
            d.restyle(&prefs);
            // Nothing has moved yet.
            assert!((d.utility_width() - from).abs() < 0.001);
            assert!(d.update(0.03, false));
            let part = d.utility_width();
            assert!((part - from) * (part - to) < 0., "{style:?} {part}");
            while d.update(1. / 60., false) {}
            assert_eq!(d.utility_width(), to);
            let l = d.layout();
            assert!((l.left + l.right - WIDTH).abs() < 0.01);
            assert!((l.right - l.divider - to).abs() < 0.001)
        }
    }
    #[test]
    fn meridiem_is_a_trailing_am_or_pm() {
        assert_eq!(meridiem("9:41 AM"), Some(("9:41", "AM")));
        assert_eq!(meridiem("12:05 PM"), Some(("12:05", "PM")));
        for whole in ["21:41", "9:41 ", "", " AM", "오후 9:41", "9:41 A.M."] {
            assert_eq!(meridiem(whole), None, "{whole}")
        }
    }
    /// Every style paints on dark, pale and smoked sheets, in every shape
    /// and on both sides. The choices that should change the picture do,
    /// and the date setting changes nothing in Compact.
    #[test]
    fn widget_styles_paint_apart() {
        let (renderer, _) = headless(WIDTH as i32, HEIGHT as i32).unwrap();
        let mut d = full_suite();
        d.prefs.show_weather = true;
        d.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
        d.short_date = "Thu 17".into();
        d.set_apps(vec![Tile {
            id: "app".into(),
            windows: 2,
            ..Default::default()
        }]);
        let paint = |d: &mut Dock, material, time: &str| {
            d.update(1., true);
            let palette = Palette::of(
                Look {
                    material,
                    ..Default::default()
                },
                false,
            );
            renderer
                .snapshot(WIDTH, HEIGHT, 1., |c| d.draw(c, palette, time))
                .unwrap()
                .pixels
        };
        for (material, shape, position) in [
            (
                Material::PitchObsidian,
                DockShape::Pill,
                ClockPosition::Right,
            ),
            (
                Material::LightLiquidGlass,
                DockShape::Nook,
                ClockPosition::Left,
            ),
            (
                Material::DarkLiquidGlass,
                DockShape::Rectangular,
                ClockPosition::Right,
            ),
        ] {
            d.prefs.dock_shape = shape;
            d.prefs.clock_position = position;
            let mut seen = vec![];
            for style in DockWidgetStyle::ALL {
                d.prefs.dock_widget_style = *style;
                d.prefs.dock_details = true;
                let dated = paint(&mut d, material, "9:41 AM");
                d.prefs.dock_details = false;
                let plain = paint(&mut d, material, "9:41 AM");
                assert_eq!(
                    dated == plain,
                    *style == DockWidgetStyle::Compact,
                    "{style:?}"
                );
                assert!(plain != paint(&mut d, material, "9:42 AM"), "{style:?}");
                assert!(plain != paint(&mut d, material, "21:41"), "{style:?}");
                // With no reading yet, and with either instrument alone.
                let reading = d.weather.take();
                assert!(plain != paint(&mut d, material, "9:41 AM"), "{style:?}");
                d.weather = reading;
                for (weather, clock) in [(true, false), (false, true)] {
                    d.prefs.show_weather = weather;
                    d.prefs.show_clock = clock;
                    assert!(plain != paint(&mut d, material, "9:41 AM"), "{style:?}")
                }
                d.prefs.show_weather = true;
                d.prefs.show_clock = true;
                seen.push(dated)
            }
            for (i, a) in seen.iter().enumerate() {
                assert!(seen[i + 1..].iter().all(|b| a != b), "{i}")
            }
        }
    }
    /// A pin goes to another place or off the Dock, an open app comes onto
    /// it, and a full Dock says so. The others make room for what will land
    /// and for nothing else, and it comes down from where it was let go.
    #[test]
    fn a_drag_says_what_letting_go_will_do() {
        let tile = |id: &str, open_only: bool, spacer: bool| Tile {
            id: id.into(),
            name: id.into(),
            open_only,
            windows: usize::from(open_only),
            kind: if spacer {
                ItemKind::Spacer
            } else {
                ItemKind::App
            },
            style: SpacerStyle::Divider,
            ..Default::default()
        };
        let row = |pins: usize| {
            let mut d = full_suite();
            let mut apps: Vec<_> = (0..pins)
                .map(|i| tile(&format!("pin{i}"), false, false))
                .collect();
            apps.push(tile("line", true, true));
            apps.push(tile("open", true, false));
            d.set_apps(apps);
            d.update(1., true);
            d
        };
        let on = BASE - 20.;
        let hold = |d: &mut Dock, i: usize, to: (f32, f32)| {
            d.start(d.center(SUITE + i), on);
            d.pointer(to.0, to.1);
            for _ in 0..90 {
                d.update(1. / 60., false);
            }
            d.drag.unwrap()
        };
        let mut d = row(4);
        let (first, last) = (d.center(SUITE), d.center(SUITE + 3));
        // Along the row a pin moves. The place it will have is open.
        let h = hold(&mut d, 0, (last, on));
        assert_eq!((h.act, h.to), (Act::Move, 3));
        assert!(d.layout().marker.is_some() && d.warn.x == 0.);
        // Well above it, it is on its way off. The others close up.
        d.pointer(first, 20.);
        for _ in 0..90 {
            d.update(1. / 60., false);
        }
        assert_eq!(d.drag.unwrap().act, Act::Remove);
        assert!(d.layout().marker.is_none() && d.warn.x == 1.);
        assert_eq!(d.tip_source, "Let go to remove");
        let l = d.layout();
        let s = l.slots.last().unwrap();
        assert!(s.y < 40. && s.y >= 6., "{}", s.y);
        assert_eq!(d.finish(first, 20.), None);
        assert_eq!(d.departures.len(), 1);
        // An open app comes in among the pins, and only there.
        let mut d = row(4);
        let second = d.center(SUITE + 1);
        let h = hold(&mut d, 5, (second + 3., on));
        assert_eq!((h.act, h.to), (Act::Pin, 2));
        assert_eq!(d.tip_source, "Drop to pin");
        d.pointer(d.center(SUITE + 5) + 9., on);
        assert_eq!(d.drag.unwrap().act, Act::Stay);
        d.pointer(first, 20.);
        assert_eq!(d.drag.unwrap().act, Act::Stay);
        // It falls back to its place without a jump.
        let from = d.layout().slots.last().unwrap().x;
        d.finish(first, 20.);
        let at = |d: &Dock| d.layout().slots[SUITE + 5].x;
        assert!((at(&d) - from).abs() < 0.01);
        d.hover = None;
        while d.update(1. / 120., false) {}
        assert!((at(&d) - d.center(SUITE + 5)).abs() < 0.01 && d.landing.is_none());
        // A full Dock refuses, and says why.
        let mut d = row(MAX_PINS);
        let to = d.center(SUITE + 2);
        assert_eq!(hold(&mut d, MAX_PINS + 1, (to, on)).act, Act::Full);
        assert!(d.tip_source == FULL && d.warn.x == 1.);
        d.cancel();
        d.refused = Some((to, FILES_ONLY));
        d.update(1., true);
        assert!(d.tip_source == FILES_ONLY && d.warn.x == 1.);
        d.cancel();
        d.update(1., true);
        assert!(d.tip_outline().is_none())
    }
    #[test]
    fn hands_follow_the_written_time() {
        assert_eq!(hands("9:41 AM"), Some((9, 41)));
        assert_eq!(hands("12:05 PM"), Some((12, 5)));
        assert_eq!(hands("21:41"), Some((21, 41)));
        assert_eq!(hands("00:00"), Some((0, 0)));
        assert_eq!(hands("오후 9:41"), Some((9, 41)));
        assert_eq!(hands("9:41:30"), Some((9, 41)));
        for unread in ["", "941", "9:", ":41", "25:00", "9:75", "noon"] {
            assert_eq!(hands(unread), None, "{unread}")
        }
    }
    /// The instrument under the pointer lights by itself and fades when the
    /// pointer leaves it. Nothing in the row moves for it, reduced motion
    /// shows it at once, and Off shows nothing at all.
    #[test]
    fn instruments_answer_the_pointer() {
        let (renderer, _) = headless(WIDTH as i32, HEIGHT as i32).unwrap();
        let palette = Palette::of(Look::default(), false);
        for style in DockWidgetStyle::ALL {
            let mut d = full_suite();
            d.prefs.show_weather = true;
            d.prefs.dock_widget_style = *style;
            // The wave and the moving sky are other tests' business. With
            // both off, whatever changes here is the instruments' own.
            d.prefs.magnification = 0.;
            d.prefs.icon_micro_animations = false;
            d.weather = Some((WeatherSky::Rain, "72°F".into()));
            d.short_date = "Thu 17".into();
            d.set_apps(vec![Tile::default(); 3]);
            d.update(1., true);
            let paint = |d: &Dock| {
                renderer
                    .snapshot(WIDTH, HEIGHT, 1., |c| d.draw(c, palette, "9:41 AM"))
                    .unwrap()
                    .pixels
            };
            let (weather, clock) = (
                d.utility_anchor(Utility::Weather),
                d.utility_anchor(Utility::Clock),
            );
            let rest = (d.layout(), paint(&d));
            let still = |d: &Dock| {
                let l = d.layout();
                assert_eq!(
                    (l.left, l.divider, l.right, l.top),
                    (rest.0.left, rest.0.divider, rest.0.right, rest.0.top),
                    "{style:?}"
                );
                for (a, b) in l.slots.iter().zip(rest.0.slots.iter()) {
                    assert_eq!((a.x, a.y, a.size), (b.x, b.y, b.size), "{style:?}")
                }
                assert_eq!(
                    (weather, clock),
                    (
                        d.utility_anchor(Utility::Weather),
                        d.utility_anchor(Utility::Clock)
                    )
                )
            };
            assert_eq!(DockWidgetHover::default(), DockWidgetHover::Detail);
            for choice in [DockWidgetHover::Highlight, DockWidgetHover::Detail] {
                d.prefs.dock_widget_hover = choice;
                // The light comes up over an eighth of a second.
                d.pointer(weather, FLOOR - 30.);
                assert!(d.update(0.05, false));
                let part = d.utility_hot[0].x;
                assert!(part > 0. && part < 1. && d.utility_hot[1].x == 0.);
                still(&d);
                while d.update(1. / 120., false) {}
                assert_eq!((d.utility_hot[0].x, d.utility_hot[1].x), (1., 0.));
                still(&d);
                let on_weather = paint(&d);
                assert!(on_weather != rest.1, "{style:?} {choice:?}");
                // It passes to the clock without either instrument moving.
                d.pointer(clock, FLOOR - 30.);
                assert!(d.update(0.05, false));
                assert!(d.utility_hot[0].x < 1. && d.utility_hot[1].x > 0.);
                while d.update(1. / 120., false) {}
                assert_eq!((d.utility_hot[0].x, d.utility_hot[1].x), (0., 1.));
                still(&d);
                let on_clock = paint(&d);
                assert!(on_clock != rest.1 && on_clock != on_weather, "{style:?}");
                // A press on the weather goes in and comes back.
                d.start(weather, FLOOR - 30.);
                d.update(1., true);
                assert_eq!((d.utility_press[0].x, d.utility_hot[0].x), (1., 1.));
                assert!(paint(&d) != on_weather, "{style:?}");
                assert_eq!(d.finish_utility(weather), Some(Utility::Weather));
                d.update(1., true);
                assert_eq!(d.utility_press[0].x, 0.);
                assert!(paint(&d) == on_weather, "{style:?}");
                d.start(clock, FLOOR - 30.);
                d.update(1., true);
                assert_eq!(d.utility_press[1].x, 1.);
                assert_ne!(paint(&d), on_clock);
                assert_eq!(d.finish_utility(clock), Some(Utility::Clock));
                // Over an icon, and off the Dock, neither is lit.
                d.pointer(d.center(0), FLOOR - 30.);
                d.update(1., true);
                assert_eq!((d.utility_hot[0].x, d.utility_hot[1].x), (0., 0.));
                d.pointer(clock, FLOOR - 30.);
                d.update(1., true);
                d.hover = None;
                assert!(d.update(0.05, false) && d.utility_hot[1].x < 1.);
                while d.update(1. / 120., false) {}
                assert!(paint(&d) == rest.1, "{style:?} {choice:?}")
            }
            // Reduced motion shows the same light with no fade.
            d.pointer(clock, FLOOR - 30.);
            d.update(1. / 120., true);
            assert_eq!(d.utility_hot[1].x, 1.);
            d.cancel();
            d.update(1. / 120., true);
            assert_eq!(d.utility_hot[1].x, 0.);
            // Off leaves the instruments as they are, sky included.
            d.prefs.icon_micro_animations = true;
            d.prefs.dock_widget_hover = DockWidgetHover::Off;
            for x in [weather, clock] {
                d.start(x, FLOOR - 30.);
                for _ in 0..12 {
                    d.update(1. / 60., false);
                }
                assert_eq!((d.utility_hot[0].x, d.utility_hot[1].x), (0., 0.));
                assert_eq!((d.utility_press[0].x, d.sky_motion.x), (0., 0.));
                still(&d);
                d.cancel()
            }
            while d.update(1. / 120., false) {}
            assert!(paint(&d) == rest.1, "{style:?}");
            // With it on, the sky moves under the pointer and nowhere else.
            d.prefs.dock_widget_hover = DockWidgetHover::Highlight;
            d.pointer(clock, FLOOR - 30.);
            d.update(0.1, false);
            assert_eq!(d.sky_motion.x, 0.);
            d.pointer(weather, FLOOR - 30.);
            d.update(0.1, false);
            assert!(d.sky_motion.x > 0.);
            d.update(1., true);
            assert_eq!(d.sky_motion.x, 0.)
        }
    }
    #[test]
    fn clock_and_weather_do_not_pull_the_adjacent_icon_up() {
        for position in ClockPosition::ALL {
            let mut d = Dock::default();
            d.prefs.show_weather = true;
            d.prefs.show_clock = true;
            d.prefs.clock_position = *position;
            d.prefs.dock_suite = DockSuiteIcons::all(true);
            d.prefs.magnification = 0.65;
            for style in DockWidgetStyle::ALL {
                d.prefs.dock_widget_style = *style;
                d.hover = None;
                d.update(1., true);
                let edge = if d.leading() { 0 } else { 3 };
                let base = d.layout().slots[edge].size;
                for part in [Utility::Clock, Utility::Weather] {
                    d.pointer(d.center(edge), FLOOR - 28.);
                    d.update(1., true);
                    assert!(d.layout().slots[edge].size > base);
                    let x = d.utility_anchor(part);
                    d.pointer(x, FLOOR - 28.);
                    for _ in 0..100 {
                        d.update(1. / 120., false);
                    }
                    assert_eq!(d.layout().slots[edge].size, base);
                    assert_eq!(d.utility_at(x), Some(part));
                    assert_eq!(d.index(), None);
                }
            }
        }
    }
    /// The Dial's hands are set from the time as written, on a twelve-hour
    /// face. The arc is as long as the hour is old and grows with the
    /// light, and a time the face cannot read leaves it without hands.
    #[test]
    fn dial_face_reads_the_time() {
        let (renderer, _) = headless(96, 96).unwrap();
        let d = full_suite();
        for (material, focus) in [
            (Material::PitchObsidian, false),
            (Material::LightLiquidGlass, false),
            (Material::DarkLiquidGlass, true),
        ] {
            let mut palette = Palette::of(
                Look {
                    material,
                    ..Default::default()
                },
                false,
            );
            palette.focus = focus;
            let face = |time: &str, hot: f32| {
                renderer
                    .snapshot(96., 96., 2., |c| {
                        c.inked(palette.light, || {
                            d.face(c, palette, (48., 48., 19.), time, hot, (VIOLET, 1.))
                        })
                    })
                    .unwrap()
                    .pixels
            };
            let rest = face("9:41 AM", 0.);
            assert!(rest == face("21:41", 0.) && rest == face("오후 9:41", 0.));
            assert!(rest != face("9:42 AM", 0.) && rest != face("10:41 AM", 0.));
            let bare = face("noon", 0.);
            assert!(bare != rest && bare == face("", 0.) && bare != face("12:00", 0.));
            // At the top of the hour there is no arc yet: the rim's own
            // light is the whole difference, at any strength.
            let lit = face("9:41 AM", 1.);
            let half = face("9:41 AM", 0.5);
            assert!(lit != rest && half != rest && half != lit);
            assert!(face("9:00", 1.) != face("9:00", 0.));
            assert!(face("9:59", 1.) != face("9:01", 1.))
        }
    }
    #[test]
    fn open_tiles_have_no_persistent_drag_targets_and_exit_at_rest() {
        let mut d = Dock::default();
        assert_eq!(d.suite_count(), 0);
        let mut apps: Vec<_> = (0..MAX_PINS)
            .map(|i| Tile {
                id: i.to_string(),
                ..Default::default()
            })
            .collect();
        apps.push(Tile {
            id: "separator".into(),
            kind: ItemKind::Spacer,
            style: SpacerStyle::Divider,
            open_only: true,
            ..Default::default()
        });
        apps.push(Tile {
            id: "live".into(),
            open_only: true,
            windows: 1,
            ..Default::default()
        });
        d.set_apps(apps.clone());
        d.update(1., true);
        assert_eq!(d.insertion(WIDTH), MAX_PINS);
        assert_eq!(d.layout().slots.len(), MAX_PINS + 2);
        let x = d.center(MAX_PINS + 1);
        d.start(x, 140.);
        assert_eq!(d.index(), Some(MAX_PINS + 1));
        // Every place is taken, so it may be held and not set down.
        d.pointer(d.center(0), 130.);
        assert_eq!(d.drag.unwrap().act, Act::Full);
        assert_eq!(d.finish(d.center(0), 130.), None);
        d.cancel();
        d.start(d.center(0), 140.);
        d.pointer(x, 140.);
        assert_eq!(d.drag.unwrap().to, MAX_PINS - 1);
        d.cancel();
        apps.truncate(MAX_PINS);
        d.set_apps(apps);
        assert!(d.update(0.02, false) && d.departures.len() == 1);
        for _ in 0..180 {
            d.update(1. / 60., false);
        }
        assert!(d.departures.is_empty() && !d.update(0.01, false));
        let mut many = d.apps.clone();
        many.extend((0..60).map(|i| Tile {
            id: format!("open{i}"),
            open_only: true,
            windows: 1,
            ..Default::default()
        }));
        d.set_apps(many);
        d.update(1., true);
        assert_eq!(d.layout().slots.len(), MAX_PINS + 60);
    }
    fn check(d: &Dock) {
        let l = d.layout();
        assert!(l.left >= 15. && l.divider + 88. <= WIDTH - 15.);
        for (i, a) in l.slots.iter().enumerate() {
            assert!(a.right() + 4. < l.divider);
            for b in &l.slots[i + 1..] {
                assert!(
                    a.right() + 4. < b.left()
                        || b.right() + 4. < a.left()
                        || a.y + a.size + 4. < b.y
                        || b.y + b.size + 4. < a.y
                );
            }
        }
    }
    #[test]
    fn separation() {
        for count in 0..=12 {
            let mut d = full_suite();
            d.set_apps(vec![Tile::default(); count]);
            d.update(1., true);
            for x in 0..WIDTH as usize {
                d.hover = Some(x as f32);
                d.update(1., true);
                check(&d)
            }
            if count < 12 {
                d.hover = None;
                for x in 0..WIDTH as usize {
                    d.drop_x = Some(x as f32);
                    d.update(1., true);
                    check(&d);
                    assert!(d.layout().marker.is_some());
                }
                d.cancel();
                d.update(1., true);
            }
            for i in 0..count {
                d.start(d.center(i + SUITE), 140.);
                assert!(d.down.is_some());
                for x in 0..WIDTH as usize {
                    d.pointer(x as f32, 80.);
                    d.update(1. / 165., false);
                    check(&d)
                }
                d.cancel();
                d.update(1., true);
            }
        }
    }
    #[test]
    fn hover_and_threshold() {
        let mut d = full_suite();
        d.set_apps(vec![Tile::default(); 5]);
        d.update(1., true);
        let x = d.center(4);
        d.start(x, 140.);
        d.update(1., true);
        assert!((d.amounts[4].x - d.prefs.magnification).abs() < 1e-5);
        d.pointer(x + 6., 140.);
        assert_eq!(d.finish(x + 6., 140.), Some(4));
        d.start(x, 140.);
        d.pointer(x + 7., 140.);
        assert!(d.drag.is_some());
        assert_eq!(d.finish(x + 7., 140.), None);
        d.cancel();
        // The click launched an app. Its light is all that is left.
        assert!(d.update(1., true) && d.launch_light_only);
        d.apps[4 - SUITE].windows = 1;
        d.update(1., true);
        assert!(!d.update(1., true))
    }
    fn styled(shape: DockShape, size: DockIconSize, spacing: DockSpacing, apps: usize) -> Dock {
        let mut d = full_suite();
        d.prefs.dock_shape = shape;
        d.prefs.dock_icon_size = size;
        d.prefs.dock_spacing = spacing;
        d.prefs.magnification = 0.8;
        d.prefs.hover_lift = 85;
        d.set_apps(
            (0..apps)
                .map(|i| Tile {
                    id: i.to_string(),
                    ..Default::default()
                })
                .collect(),
        );
        d.update(1., true);
        d
    }
    /// Every size, spacing, indicator and shape keeps the icons apart and
    /// the panel inside the window, with or without the clock.
    #[test]
    fn styles_stay_apart() {
        for shape in DockShape::ALL {
            for size in DockIconSize::ALL {
                for spacing in DockSpacing::ALL {
                    for (clock, mark) in [true, false].into_iter().zip(RunningIndicator::ALL) {
                        let mut d = styled(*shape, *size, *spacing, 12);
                        d.prefs.show_clock = clock;
                        d.prefs.running_indicator = *mark;
                        for a in &mut d.apps {
                            a.windows = 2
                        }
                        d.update(1., true);
                        for x in (0..WIDTH as usize).step_by(3) {
                            d.hover = Some(x as f32);
                            d.update(1., true);
                            let l = d.layout();
                            assert!(l.left >= d.margin() && l.right <= WIDTH - d.margin());
                            let zone = if clock { 88. } else { 0. };
                            assert!((l.right - l.divider - zone).abs() < 0.001);
                            for w in l.slots.windows(2) {
                                assert!(w[0].right() + 4. < w[1].left())
                            }
                            let last = l.slots.last().unwrap();
                            assert!(last.right() + 4. < l.divider);
                            // Room above the tallest icon for its tooltip.
                            assert!(l.slots.iter().all(|s| s.y > 36. && s.y + s.size <= BASE));
                            assert!(d.tip_alpha.x == 0. || d.tip_y >= 0.)
                        }
                        // A full hop on the last tile lifts it and nothing else.
                        d.hover = None;
                        d.update(1., true);
                        let rest = d.layout().slots;
                        d.hops[15] = (0.17, 1.);
                        let up = d.layout().slots;
                        assert!(up[15].y < rest[15].y - 10. && up[15].y > 0.);
                        assert!((0..15).all(|i| up[i].y == rest[i].y && up[i].x == rest[i].x))
                    }
                }
            }
        }
    }
    #[test]
    fn largest_hover_keeps_label_and_bounce_in_frame() {
        let mut d = styled(DockShape::Pill, DockIconSize::Large, DockSpacing::Tight, 1);
        d.apps[0].name = "Test app".into();
        d.hover = Some(d.center(SUITE));
        d.update(1., true);
        d.hops[SUITE] = (0.17, 1.);
        d.update(0.001, false);
        let layout = d.layout();
        let slot = &layout.slots[SUITE];
        assert!(slot.size > 95. && slot.y > 36.);
        assert!(d.tip_y >= 0. && d.tip_y + 28. <= slot.y);
    }
    #[test]
    fn size_and_spacing_choices() {
        let mut steps = vec![];
        for (size, px) in DockIconSize::ALL.iter().zip([46., 40., 54.]) {
            for (spacing, gap) in DockSpacing::ALL.iter().zip([12., 8., 17.]) {
                let d = styled(DockShape::Pill, *size, *spacing, 4);
                let (m, l) = (d.metrics(), d.layout());
                assert_eq!((m.icon, m.gap), (px, gap));
                assert_eq!(l.top, BASE - 10. - px);
                assert!(l.slots.iter().all(|s| s.size == px && s.y == BASE - px));
                assert!((l.slots[1].x - l.slots[0].x - px - gap).abs() < 0.001);
                // The panel stays centered on the window.
                assert!((l.left + l.right - WIDTH).abs() < 0.01);
                steps.push(m.step())
            }
        }
        steps.sort_by(f32::total_cmp);
        steps.dedup();
        assert_eq!(steps.len(), 9);
        // A full row of large icons is scaled to fit and keeps its proportions.
        let d = styled(DockShape::Nook, DockIconSize::Large, DockSpacing::Airy, 12);
        let m = d.metrics();
        assert!(m.icon < 54. && m.icon > 40.);
        assert!((m.gap / m.icon - 17. / 54.).abs() < 0.001)
    }
    /// Inside the row the wave moves but the panel does not. Over the clock
    /// the row holds its resting edge.
    #[test]
    fn wave_keeps_the_row_still() {
        for curve in [HoverCurve::Smooth, HoverCurve::Steep, HoverCurve::Linear] {
            for (size, reach) in DockIconSize::ALL.iter().zip([2, 1, 3]) {
                let mut d = styled(DockShape::Rectangular, *size, DockSpacing::Balanced, 8);
                d.prefs.hover_reach = reach;
                d.prefs.hover_curve = curve;
                d.update(1., true);
                let rest = d.layout();
                // Far enough from both ends that the whole wave is on the row.
                let inset = (d.span_steps() as usize - 1).max(2);
                let (from, to) = (d.center(inset), d.center(11 - inset));
                d.hover = Some(from);
                d.update(1., true);
                let held = d.layout();
                // The wave adds one icon's growth per step it spans, half on
                // each side of the row.
                let reach = d.metrics().icon * d.prefs.magnification * d.span_steps() / 2.;
                assert!((rest.left - held.left - reach).abs() < 0.01);
                assert!((held.right - rest.right - reach).abs() < 0.01);
                for i in 0..=400 {
                    let x = from + (to - from) * i as f32 / 400.;
                    d.hover = Some(x);
                    d.update(1., true);
                    let l = d.layout();
                    assert!(
                        (l.left - held.left).abs() < 0.01 && (l.right - held.right).abs() < 0.01
                    );
                    // The icon under the pointer stays under it.
                    let at = d.index().expect("no dead strip between icons");
                    assert!((d.center(at) - x).abs() <= d.metrics().step() * 0.5 + 1.)
                }
                for x in [rest.divider + 30., rest.right - 2.] {
                    d.hover = Some(x);
                    d.update(1., true);
                    let l = d.layout();
                    assert!((l.right - rest.right).abs() < 0.01 && l.left <= rest.left + 0.01)
                }
                d.hover = Some(rest.left + 1.);
                d.update(1., true);
                let l = d.layout();
                assert!(l.left <= rest.left + 0.01 && l.right >= rest.right - 0.01)
            }
        }
    }
    #[test]
    fn running_marks_and_launch_hop() {
        let mut d = styled(
            DockShape::Nook,
            DockIconSize::Standard,
            DockSpacing::Balanced,
            3,
        );
        assert_eq!(d.bottom_offset(), 0.);
        assert!(d.run.iter().all(|r| r.x == 0.));
        d.apps[1].windows = 1;
        assert!(d.update(0.11, false));
        assert!(d.run[1].x > 0.4 && d.run[1].x < 0.6 && d.multi[1].x == 0.);
        d.apps[1].windows = 3;
        d.update(1., false);
        assert_eq!((d.run[1].x, d.multi[1].x), (1., 1.));
        // The mark follows its app when the pins are reordered.
        let mut apps = d.apps.clone();
        apps.swap(0, 1);
        d.set_apps(apps);
        assert_eq!((d.run[0].x, d.run[1].x), (1., 0.));

        let x = d.center(SUITE + 2);
        let rest = d.layout().slots[SUITE + 2].y;
        let mut peaks = vec![];
        for (bounce, reduce, launches) in [
            (LaunchBounce::Lively, false, true),
            (LaunchBounce::Subtle, false, false),
            (LaunchBounce::Off, false, false),
            (LaunchBounce::Lively, true, false),
        ] {
            d.prefs.launch_bounce = bounce;
            d.cancel();
            d.update(1., true);
            d.start(x, 140.);
            assert_eq!(d.finish(x, 140.), Some(SUITE + 2));
            d.hover = None;
            let mut peak = 0f32;
            let mut frames = 0;
            while d.update(1. / 120., reduce) {
                let l = d.layout();
                peak = peak.max(rest - l.slots[SUITE + 2].y);
                for w in l.slots.windows(2) {
                    assert!(w[0].right() + 4. < w[1].left())
                }
                frames += 1;
                // No window comes, so the light under it gives up in time.
                assert!(frames < (PATIENCE as usize + 1) * 120)
            }
            assert!(frames > 7 * 120 && d.wait[2] == 0.);
            assert_eq!(d.layout().slots[SUITE + 2].y, rest);
            assert_eq!(peak > 12., launches, "{bounce:?} {reduce} {peak}");
            peaks.push(peak)
        }
        // Subtle hops half as high as Lively. Off and reduced motion stay put.
        assert!((peaks[1] / peaks[0] - 0.5).abs() < 0.05, "{peaks:?}");
        // The press itself moves the icon a fraction of a pixel.
        assert!(peaks[2] < 0.5 && peaks[3] < 0.5, "{peaks:?}");
        // Suite tiles open panels in place. They do not hop.
        d.prefs.launch_bounce = LaunchBounce::Lively;
        d.start(d.center(2), 140.);
        assert_eq!(d.finish(d.center(2), 140.), Some(2));
        assert_eq!(d.hops[2], (0., 0.));
        assert_eq!(
            styled(DockShape::Pill, DockIconSize::Large, DockSpacing::Tight, 0).bottom_offset(),
            4.
        )
    }
    /// Hover reach is the number of neighbours on each side that rise. The
    /// wave is one step wider than that, its shares add up to its width, and
    /// every reach, return time, icon style and bounce keeps the icons apart.
    #[test]
    fn reach_and_style_combinations() {
        for reach in 0..=4u8 {
            let mut d = styled(
                DockShape::Pill,
                DockIconSize::Standard,
                DockSpacing::Balanced,
                10,
            );
            d.prefs.hover_reach = reach;
            d.update(1., true);
            let at = SUITE + 4;
            d.hover = Some(d.center(at));
            d.update(1., true);
            let share = |i: usize| d.amounts[i].x / d.prefs.magnification;
            assert!((share(at) - 1.).abs() < 1e-4);
            for k in 1..=4 {
                let rises = share(at - k) > 1e-4;
                assert_eq!(rises, k <= reach as usize, "reach {reach} neighbour {k}");
                assert!((share(at - k) - share(at + k)).abs() < 1e-4)
            }
            // Nearer neighbours rise more.
            assert!((1..=reach as usize).all(|k| share(at - k) < share(at - k + 1)));
            let total: f32 = (0..SUITE + 10).map(share).sum();
            assert!(
                (total - (reach as f32 + 1.)).abs() < 1e-3,
                "{reach} {total}"
            );
            // Midway between two icons the shares still add up.
            d.hover = Some(d.center(at) + d.metrics().step() * 0.5);
            d.update(1., true);
            let total: f32 = (0..SUITE + 10)
                .map(|i| d.amounts[i].x / d.prefs.magnification)
                .sum();
            assert!(
                (total - (reach as f32 + 1.)).abs() < 1e-3,
                "{reach} {total}"
            )
        }
        // Out-of-range values in a hand-edited state file are held in range.
        let mut d = full_suite();
        d.prefs.hover_reach = 0;
        assert_eq!(d.span_steps(), 1.);
        d.prefs.hover_reach = 9;
        assert_eq!(d.span_steps(), 5.);
        for reach in 0..=4u8 {
            for smooth in ExitSmoothness::ALL {
                for (style, bounce) in IconStyle::ALL.iter().zip(LaunchBounce::ALL) {
                    for shape in DockShape::ALL {
                        let mut d = styled(*shape, DockIconSize::Large, DockSpacing::Tight, 12);
                        d.prefs.hover_reach = reach;
                        d.prefs.exit_smoothness = *smooth;
                        d.prefs.return_ms = 900;
                        d.prefs.icon_style = *style;
                        d.prefs.launch_bounce = *bounce;
                        d.update(1., true);
                        let rest = d.layout();
                        for x in (0..WIDTH as usize).step_by(7) {
                            d.hover = Some(x as f32);
                            d.update(1., true);
                            let l = d.layout();
                            assert!(l.left >= d.margin() && l.right <= WIDTH - d.margin());
                            for w in l.slots.windows(2) {
                                assert!(w[0].right() + 4. < w[1].left())
                            }
                            assert!(l.slots.iter().all(|s| s.y > 36. && s.y + s.size <= BASE))
                        }
                        // Launch from the last tile, then let the wave return.
                        let x = d.center(15);
                        d.start(x, 140.);
                        assert_eq!(d.finish(x, 140.), Some(15));
                        d.hover = None;
                        let mut frames = 0;
                        while d.update(1. / 120., false) && !d.launch_light_only {
                            let l = d.layout();
                            for w in l.slots.windows(2) {
                                assert!(w[0].right() + 4. < w[1].left())
                            }
                            frames += 1;
                            assert!(frames < 600, "{reach} {smooth:?}")
                        }
                        let settled = d.layout();
                        assert!((settled.left - rest.left).abs() < 0.01);
                        assert!((settled.right - rest.right).abs() < 0.01)
                    }
                }
            }
        }
    }
    #[test]
    fn outline_follows_the_panel() {
        for shape in DockShape::ALL {
            let d = styled(*shape, DockIconSize::Standard, DockSpacing::Balanced, 6);
            let l = d.layout();
            let (x, y, w, h) = d.outline().bounds();
            assert!((y - l.top).abs() < 0.01 && (y + h - FLOOR).abs() < 0.01);
            // The Nook's shoulders flare past the body. The others match it.
            let flare = if *shape == DockShape::Nook { 20. } else { 0. };
            assert!((x - (l.left - flare)).abs() < 0.01);
            assert!((x + w - (l.right + flare)).abs() < 0.01);
            assert!(x >= 0. && x + w <= WIDTH);
            let (ax, ay) = d.anchor(SUITE + 2).unwrap();
            assert!((ax - d.center(SUITE + 2)).abs() < 0.5 && ay > l.top && ay < BASE);
            assert!(d.anchor(99).is_none())
        }
    }
    fn item(id: &str, kind: ItemKind, style: SpacerStyle) -> Tile {
        Tile {
            id: id.into(),
            name: if kind == ItemKind::Spacer {
                String::new()
            } else {
                id.into()
            },
            kind,
            style,
            ..Default::default()
        }
    }
    /// Apps, shortcuts, widgets, gaps and dividers in one row.
    fn mixed(count: usize) -> Vec<Tile> {
        (0..count)
            .map(|i| match i % 6 {
                1 => item(&format!("spacer:{i}"), ItemKind::Spacer, SpacerStyle::Gap),
                3 => item(
                    &format!("spacer:{i}"),
                    ItemKind::Spacer,
                    SpacerStyle::Divider,
                ),
                4 => item(
                    [VOLUME, MEDIA, SYSTEM][i / 6 % 3],
                    ItemKind::Widget,
                    SpacerStyle::Gap,
                ),
                5 => item("shortcut:recycle-bin", ItemKind::Shortcut, SpacerStyle::Gap),
                _ => item(&i.to_string(), ItemKind::App, SpacerStyle::Gap),
            })
            .collect()
    }
    /// The spring arrays hold the most a Dock may pin, from one constant.
    #[test]
    fn arrays_follow_the_pin_limit() {
        let d = full_suite();
        assert_eq!(TILES, SUITE + MAX_PINS);
        assert_eq!(d.amounts.len(), TILES);
        assert_eq!((d.press.len(), d.hops.len()), (TILES, TILES));
        assert_eq!(d.gaps.len(), MAX_PINS + 1);
        assert_eq!((d.appear.len(), d.run.len()), (MAX_PINS, MAX_PINS));
        assert_eq!((d.multi.len(), d.shown.len()), (MAX_PINS, MAX_PINS));
        // More tiles than the limit are cut to it, and nothing indexes past.
        let mut d = full_suite();
        d.set_apps(vec![Tile::default(); MAX_PINS + 9]);
        assert_eq!(d.apps.len(), MAX_PINS);
        d.hover = Some(d.center(SUITE + MAX_PINS - 1));
        d.update(1., true);
        assert_eq!(d.index(), Some(SUITE + MAX_PINS - 1));
        assert_eq!(d.layout().slots.len(), SUITE + MAX_PINS);
    }
    /// A full Dock of every kind of item keeps its tiles apart, stays in
    /// the window, and can be reordered end to end.
    #[test]
    fn mixed_items_stay_apart() {
        for shape in DockShape::ALL {
            for size in DockIconSize::ALL {
                for count in [5, 11, MAX_PINS] {
                    let mut d = full_suite();
                    d.prefs.dock_shape = *shape;
                    d.prefs.dock_icon_size = *size;
                    d.prefs.magnification = 0.65;
                    d.set_apps(mixed(count));
                    d.update(1., true);
                    let rest = d.layout();
                    assert!((rest.left + rest.right - WIDTH).abs() < 0.01);
                    for x in (0..WIDTH as usize).step_by(3) {
                        d.hover = Some(x as f32);
                        d.update(1., true);
                        let l = d.layout();
                        assert!(l.left >= d.margin() && l.right <= WIDTH - d.margin());
                        for w in l.slots.windows(2) {
                            assert!(w[0].right() < w[1].left(), "{count} {x}")
                        }
                        assert!(l.slots.last().unwrap().right() < l.divider);
                        assert!(l.slots.iter().all(|s| s.y > 36. && s.y + s.size <= BASE));
                        // The tile under the pointer is the one its centre names.
                        if let Some(at) = d.index() {
                            let reach = d.metrics().step() * d.weight(at) * 0.5 + 1.;
                            assert!((d.center(at) - x as f32).abs() <= reach * 1.7)
                        }
                    }
                    d.hover = None;
                    d.update(1., true);
                    for from in [0, count / 2, count - 1] {
                        d.start(d.center(from + SUITE), 140.);
                        assert!(d.down.is_some());
                        for x in (0..WIDTH as usize).step_by(5) {
                            d.pointer(x as f32, 80.);
                            d.update(1. / 165., false);
                            let drag = d.drag.expect("a pin of any kind can be moved");
                            assert!(drag.from == from && drag.to < count);
                            let l = d.layout();
                            assert_eq!(l.slots.len(), SUITE + count);
                            assert!(l.left >= d.margin() - 0.01);
                            assert!(l.right <= WIDTH - d.margin() + 0.01)
                        }
                        d.cancel();
                        d.update(1., true);
                    }
                }
            }
        }
    }
    #[test]
    fn spacers_widgets_and_shortcuts() {
        let mut d = full_suite();
        d.set_apps(vec![
            item("a", ItemKind::App, SpacerStyle::Gap),
            item("spacer:1", ItemKind::Spacer, SpacerStyle::Gap),
            item("b", ItemKind::Folder, SpacerStyle::Gap),
            item("spacer:2", ItemKind::Spacer, SpacerStyle::Divider),
            item(VOLUME, ItemKind::Widget, SpacerStyle::Gap),
            item("shortcut:recycle-bin", ItemKind::Shortcut, SpacerStyle::Gap),
        ]);
        d.update(1., true);
        let (m, l) = (d.metrics(), d.layout());
        let step = m.step();
        // A gap is half a step wide and a divider a little over a third.
        let width = |i: usize| l.slots[SUITE + i].size;
        assert!((width(0) - m.icon).abs() < 1e-3);
        assert!((width(1) - m.icon * 0.5).abs() < 1e-3);
        assert!((width(3) - m.icon * 0.36).abs() < 1e-3);
        assert!((width(4) - m.icon).abs() < 1e-3);
        let gap = |a: usize, b: usize| l.slots[SUITE + b].x - l.slots[SUITE + a].x;
        assert!((gap(0, 1) - step * 0.75).abs() < 1e-3);
        assert!((gap(1, 2) - step * 0.75).abs() < 1e-3);
        assert!((gap(2, 3) - step * 0.68).abs() < 1e-3);
        assert!((gap(4, 5) - step).abs() < 1e-3);
        // The row is as wide as its widths added up, and stays centred.
        let pins = 4. + 0.5 + 0.36;
        assert!((d.pins_weight() - pins).abs() < 1e-5);
        assert!((l.divider - l.left - (SUITE as f32 + pins) * step - 20.).abs() < 0.01);
        assert!((l.left + l.right - WIDTH).abs() < 0.01);
        for (i, slot) in l.slots.iter().enumerate().take(SUITE + 6) {
            assert!((d.center(i) - slot.x).abs() < 0.01, "{i}")
        }
        assert!(l.slots.len() >= SUITE + 6);
        // A spacer is found under the pointer, shows no name and never hops.
        d.hover = Some(d.center(SUITE + 1));
        d.update(1., true);
        assert_eq!(d.index(), Some(SUITE + 1));
        assert!(d.tooltip.is_empty() && d.tip_alpha.x == 0.);
        let (x, y, w, h) = d.tile_rect(SUITE + 1).unwrap();
        assert!(x < d.center(SUITE + 1) && x + w > d.center(SUITE + 1));
        assert!((y - d.layout().top).abs() < 1e-3 && (y + h - FLOOR).abs() < 1e-3);
        assert!(d.tile_rect(99).is_none());
        for (i, hops) in [(0, true), (1, false), (2, true), (4, false), (5, true)] {
            d.cancel();
            d.update(1., true);
            let x = d.center(SUITE + i);
            d.start(x, 140.);
            assert_eq!(d.finish(x, 140.), Some(SUITE + i));
            assert_eq!(d.hops[SUITE + i].0 > 0., hops, "{i}");
            d.hops[SUITE + i] = (0., 0.)
        }
        // The widget names itself, and its meter eases to the level.
        d.cancel();
        d.hover = Some(d.center(SUITE + 4));
        d.update(1., true);
        assert_eq!(d.tooltip, VOLUME);
        d.hover = None;
        d.update(1., true);
        assert_eq!(d.shown[4].x, 0.);
        d.apps[4].level = 0.8;
        d.apps[4].on = true;
        assert!(d.update(0.02, false));
        assert!(d.shown[4].x > 0. && d.shown[4].x < 0.8);
        while d.update(1. / 60., false) {}
        assert!((d.shown[4].x - 0.8).abs() < 1e-3);
        d.apps[4].on = false;
        d.update(1., true);
        assert_eq!(d.shown[4].x, 0.);
        // Reordering keeps each tile's own state with it.
        d.apps[4].on = true;
        d.update(1., true);
        let mut apps = d.apps.clone();
        apps.swap(0, 4);
        d.set_apps(apps);
        assert!((d.shown[0].x - 0.8).abs() < 1e-3 && d.shown[4].x == 0.);
        // A widget added already on starts settled.
        let mut d = full_suite();
        let mut media = item(MEDIA, ItemKind::Widget, SpacerStyle::Gap);
        media.on = true;
        d.set_apps(vec![media]);
        assert_eq!(d.shown[0].x, 1.);
        d.update(1., true);
        assert!(d.update(1. / 60., false));
        d.prefs.icon_micro_animations = false;
        assert!(!d.update(1. / 60., false));
        d.prefs.icon_micro_animations = true;
        d.apps[0].on = false;
        d.update(1., true);
        assert!(!d.update(1. / 60., false));
        // A drop target lights and fades.
        d.drop_on = Some(SUITE);
        assert!(d.update(0.05, false));
        assert!(d.drop_glow.x > 0.);
        d.drop_on = None;
        d.update(1., true);
        assert_eq!(d.drop_glow.x, 0.);
    }
    #[test]
    fn restyle_eases_and_clock_hides() {
        let mut d = styled(
            DockShape::Pill,
            DockIconSize::Standard,
            DockSpacing::Balanced,
            4,
        );
        let before = d.layout();
        let mut prefs = d.prefs.clone();
        prefs.dock_icon_size = DockIconSize::Large;
        prefs.dock_spacing = DockSpacing::Tight;
        prefs.dock_shape = DockShape::Rectangular;
        prefs.show_clock = false;
        d.restyle(&prefs);
        // Nothing has moved yet.
        let m = d.metrics();
        assert_eq!((m.icon, m.gap, d.reshape.x), (46., 12., 1.));
        assert!(d.update(0.05, false));
        let m = d.metrics();
        assert!(m.icon > 46. && m.icon < 54. && m.gap < 12. && m.gap > 8.);
        assert!(d.reshape.x < 1. && d.reshape.x > 0.);
        let part = d.layout();
        assert!(part.right - part.divider < 88. && part.right - part.divider > 0.);
        while d.update(1. / 60., false) {}
        let after = d.layout();
        let m = d.metrics();
        assert_eq!((m.icon, m.gap, d.reshape.x), (54., 8., 0.));
        assert_eq!(after.right, after.divider);
        assert!(after.right - after.left < before.right - before.left);
        assert!((after.left + after.right - WIDTH).abs() < 0.01)
    }
}

#[test]
fn dock_tracks_the_pointer_and_keeps_a_fixed_baseline() {
    for hz in [60., 90., 120., 144., 165., 240.] {
        for speed in [500., 1500., 3000.] {
            let mut d = full_suite();
            d.set_apps(vec![Tile::default(); 9]);
            d.update(1., true);
            let step = d.metrics().step();
            let start = d.center(0);
            let mut x = start;
            for direction in [1., -1.] {
                for _ in 0..(12. * step * hz / speed) as usize {
                    x += direction * speed / hz;
                    d.pointer(x, BASE - 10.);
                    let before_paint = d.index().expect("pending mouse report");
                    assert!(
                        (d.center(before_paint) - x).abs() <= step * 0.5 + 0.01,
                        "stale hit before paint at {hz} Hz, speed {speed}"
                    );
                    d.update(1. / hz, false);
                    assert!((d.focus.x - x).abs() < 0.001);
                    let at = d.index().expect("continuous hit area");
                    assert!(
                        (d.center(at) - x).abs() <= step * 0.5 + 0.01,
                        "{hz} Hz at {speed}"
                    );
                    let l = d.layout();
                    assert!(l.slots.iter().all(|s| (s.y + s.size - BASE).abs() < 0.001));
                    assert!(l.slots.windows(2).all(|s| s[0].right() < s[1].left()));
                }
                let stop = d.index();
                for _ in 0..20 {
                    d.update(1. / hz, false);
                    assert_eq!(d.index(), stop)
                }
            }
            d.hover = None;
            let mut prev = d.engage.x;
            for _ in 0..(hz * 0.45) as usize {
                d.update(1. / hz, false);
                assert!(d.engage.x <= prev + 1e-6);
                prev = d.engage.x;
            }
            assert_eq!(d.engage.x, 0.);
        }
    }
}

/// Run a Dock at 120 frames a second until it stops, and say how long it took.
#[cfg(test)]
fn settle(d: &mut Dock) -> usize {
    (0..600)
        .find(|_| !d.update(1. / 120., false))
        .expect("the Dock never stopped")
}
#[test]
fn the_light_on_a_glass_rim_follows_the_pointer_and_rests() {
    for (material, follow, balanced, reduced, moves) in [
        (Material::LiquidGlass, true, false, false, true),
        (Material::LightLiquidGlass, true, true, false, true),
        (Material::LiquidGlass, false, false, false, false),
        (Material::LiquidGlass, true, false, true, false),
        (Material::PureObsidian, true, false, false, false),
    ] {
        let mut d = full_suite();
        d.prefs.material = material;
        d.prefs.glass_follow_light = follow;
        d.prefs.balanced_motion = balanced;
        d.set_apps(vec![Tile::default(); 6]);
        d.update(1., true);
        d.hover = Some(d.center(8));
        for _ in 0..200 {
            d.update(1. / 120., reduced);
        }
        assert_eq!(d.light.x > 0.7, moves, "{material:?} {}", d.light.x);
        assert!(
            !d.update(1. / 120., reduced),
            "a still pointer costs nothing"
        );
        d.hover = None;
        settle(&mut d);
        assert_eq!((d.light.x, d.light.v), (0., 0.));
    }
}
#[test]
fn a_press_gives_and_never_moves_what_it_hits() {
    for (on, balanced) in [(true, false), (true, true), (false, false)] {
        let mut d = full_suite();
        d.prefs.dock_press = on;
        d.prefs.balanced_motion = balanced;
        d.prefs.launch_bounce = LaunchBounce::Off;
        let x = d.center(1);
        d.hover = Some(x);
        d.update(1., true);
        let rest: Vec<_> = d
            .layout()
            .slots
            .iter()
            .map(|s| (s.x, s.y, s.size))
            .collect();
        d.start(x, 150.);
        for _ in 0..30 {
            d.update(1. / 120., false);
        }
        assert_eq!(d.press[1].x > 0.95, on);
        let held: Vec<_> = d
            .layout()
            .slots
            .iter()
            .map(|s| (s.x, s.y, s.size))
            .collect();
        assert_eq!(rest, held);
        assert_eq!(d.finish(x, 150.), Some(1));
        let mut low = 0f32;
        while d.update(1. / 120., false) {
            low = low.min(d.press[1].x)
        }
        // It springs past its size on Full and stops at it on Balanced.
        assert_eq!(low < -0.05, on && !balanced, "{on} {balanced} {low}");
        assert_eq!(d.press[1].x, 0.);
    }
}
#[test]
fn the_wave_travels_to_a_pointer_that_came_back_elsewhere() {
    let mut d = full_suite();
    d.set_apps(vec![Tile::default(); 9]);
    d.update(1., true);
    let (from, to) = (d.center(2), d.center(9));
    d.hover = Some(from);
    settle(&mut d);
    d.hover = None;
    d.update(0.05, false);
    d.hover = Some(to);
    let mut sizes: Vec<_> = d.layout().slots.iter().map(|s| s.size).collect();
    let icon = d.metrics().icon;
    for _ in 0..120 {
        d.update(1. / 120., false);
        for (s, was) in d.layout().slots.iter().zip(&mut sizes) {
            // It used to change by the whole of its growth in one frame.
            let most = icon * d.prefs.magnification * 0.4;
            assert!((s.size - *was).abs() < most, "{} {was}", s.size);
            *was = s.size
        }
    }
    assert_eq!((d.focus.x, d.index()), (to, Some(9)));
}

#[test]
fn motion_is_consistent_at_shared_timestamps() {
    let pose = |ticks: &[f32]| {
        let mut d = full_suite();
        d.update(1., true);
        d.hover = Some(d.center(1));
        for &dt in ticks {
            d.update(dt, false);
        }
        let held = d.layout().slots[1].size;
        d.hover = None;
        for &dt in ticks {
            d.update(dt, false);
        }
        let released = d.layout().slots[1].size;
        d.hover = Some(d.center(3));
        d.update(0.008, false);
        assert_eq!(d.index(), Some(3));
        (held, released)
    };
    let base = pose(&[1. / 60.; 6]);
    for other in [
        pose(&[1. / 120.; 12]),
        pose(&[1. / 240.; 24]),
        pose(&[0.003, 0.007, 0.027, 0.022, 0.031, 0.01]),
    ] {
        assert!((base.0 - other.0).abs() < 0.01 && (base.1 - other.1).abs() < 0.01);
    }
}

#[test]
fn asymmetric_return() {
    for shape in DockShape::ALL {
        let mut d = full_suite();
        d.prefs.dock_shape = *shape;
        d.prefs.exit_smoothness = ExitSmoothness::Gentle;
        d.set_apps(vec![Tile::default(); 12]);
        d.prefs.magnification = 0.65;
        d.hover = Some(d.center(8));
        d.update(1., true);
        check_max(&d);
        d.hover = None;
        d.update(0.07, false);
        assert!((d.amounts[8].x - 0.65).abs() < 1e-5);
        d.update(0.01, false);
        d.update(0.1, false);
        assert!(d.amounts[8].x > 0.38);
        d.prefs.magnification = 0.;
        d.hover = Some(d.center(8));
        d.update(0.01, false);
        assert_eq!(d.amounts[8].x, 0.);
        d.prefs.magnification = 0.65;
        d.update(0.1, false);
        assert!(d.amounts[8].x > 0.33);
        d.update(0.12, false);
        assert!(d.amounts[8].x > 0.58)
    }
    fn check_max(d: &Dock) {
        assert!(d
            .layout()
            .slots
            .windows(2)
            .all(|w| w[0].right() < w[1].left()))
    }
}

#[test]
fn only_visible_agent_badges_keep_the_dock_awake() {
    let mut d = full_suite();
    d.prefs.agent_attention_style = AgentAttentionStyle::Quiet;
    d.set_apps(vec![Tile {
        name: "T3 Code".into(),
        ..Default::default()
    }]);
    let session = |state| AgentSession {
        state,
        host: AgentHost::T3Code,
        ..Default::default()
    };
    d.agents = Arc::from([session(AgentStatus::Waiting), session(AgentStatus::Working)]);
    d.update(1., true);
    assert_eq!(d.tile_badge(&d.apps[0]), Some(AgentStatus::Waiting));
    assert!(!d.update(1. / 144., false), "the working badge is hidden");
    d.agents = Arc::from([session(AgentStatus::Working)]);
    assert!(d.update(1. / 144., false));
    d.apps[0].kind = ItemKind::Shortcut;
    // The badge leaves, and then there is nothing to keep awake for.
    assert!(d.update(1. / 144., false));
    d.update(1., false);
    assert!(
        !d.update(1. / 144., false) && d.badges[0].0.is_none(),
        "shortcuts never show agent badges"
    );
    // SignalMode::Still + Quiet must never animate Working badges, and reduced motion holds all badges still.
    d.apps[0].kind = ItemKind::App;
    d.prefs.signal_mode = SignalMode::Still;
    // It lands past its size and settles on it.
    let mut most = 0f32;
    while d.update(1. / 144., false) {
        most = most.max(d.badges[0].1.x)
    }
    assert!((1.05..1.2).contains(&most), "{most}");
    assert!(
        !d.update(1. / 144., false),
        "Still mode must hold quiet working badge still"
    );
    d.prefs.signal_mode = SignalMode::Matrix;
    d.prefs.agent_attention_style = AgentAttentionStyle::SoftTint;
    assert!(d.update(1. / 144., false));
    assert!(
        !d.update(1. / 144., true),
        "reduced motion must stop badge animation"
    );
    assert!(d.reduced);
}

#[test]
fn settled_app_hover_with_a_badge_keeps_the_tooltip_and_only_updates_the_badge() {
    let (r, bounds) = headless(WIDTH as i32, HEIGHT as i32).unwrap();
    let p = Palette::of(
        Look {
            material: Material::DarkLiquidGlass,
            ..Default::default()
        },
        true,
    );
    let mut d = full_suite();
    d.prefs.signal_mode = SignalMode::Matrix;
    d.set_apps(
        ["T3 Code", "Neighbor"]
            .map(|name| Tile {
                id: name.into(),
                name: name.into(),
                windows: 1,
                ..Default::default()
            })
            .into(),
    );
    d.agents = Arc::from([AgentSession {
        state: AgentStatus::Working,
        host: AgentHost::T3Code,
        ..Default::default()
    }]);
    d.update(1., true);
    let (mut full, mut patched) = (None, None);
    for index in [d.suite_count(), d.suite_count() + 1] {
        d.hover = Some(d.center(index));
        d.update(1. / 144., false);
        assert!(!d.ambient_badge_only, "never reuse a moving wave");
        // As in the live path, measure the new tooltip before it settles.
        r.frame(&mut full, bounds, 1., |c| d.draw(c, p, "12:45 PM"))
            .unwrap();
        for _ in 0..200 {
            d.update(1. / 144., false);
        }
        assert_eq!(d.tip_alpha.x, 1.);
        assert!(
            d.ambient_badge_only,
            "a stationary pointer is not an animation"
        );
        r.frame_with_overlay(
            &mut patched,
            bounds,
            1.,
            d.badge_patch().unwrap(),
            |c| d.draw_badge_base(c, p, "12:45 PM"),
            |c| d.draw_badge_overlay(c, p),
        )
        .unwrap();
        for step in 0..18 {
            d.update(1. / 144., false);
            assert!(d.ambient_badge_only, "still moving at {step}");
            r.frame(&mut full, bounds, 1., |c| d.draw(c, p, "12:45 PM"))
                .unwrap();
            r.patch_cycle(&mut patched, bounds, 1., d.badge_lights(), |c| {
                d.draw_badge_overlay(c, p)
            })
            .unwrap()
            .unwrap();
            let mismatch = full
                .as_ref()
                .unwrap()
                .pixels()
                .iter()
                .zip(patched.as_ref().unwrap().pixels())
                .position(|(a, b)| a != b);
            assert_eq!(mismatch, None, "hover {index}, frame {step}");
        }
    }
}

#[test]
fn ambient_badge_overlay_and_light_skip_are_pixel_identical() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let (r, bounds) = headless(
            (WIDTH * scale).round() as i32,
            (HEIGHT * scale).round() as i32,
        )
        .unwrap();
        let icon = Arc::new(
            r.snapshot(48., 48., scale, |c| c.brand(Brand::T3Code, 0., 0., 48.))
                .unwrap(),
        );
        for (material, mode) in [
            (Material::PitchObsidian, SignalMode::Matrix),
            (Material::DarkLiquidGlass, SignalMode::Matrix),
            (Material::LightLiquidGlass, SignalMode::Matrix),
            (Material::DarkLiquidGlass, SignalMode::Classic),
        ] {
            let p = Palette::of(
                Look {
                    material,
                    ..Default::default()
                },
                true,
            );
            let mut d = full_suite();
            d.prefs.signal_mode = mode;
            d.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
            d.set_apps(vec![
                Tile {
                    id: "t3".into(),
                    name: "T3 Code".into(),
                    icon: Some(icon.clone()),
                    windows: 2,
                    ..Default::default()
                },
                // Neighbor directly to the right of the badged tile: badge glow overlaps its left edge.
                Tile {
                    id: "neighbor".into(),
                    name: "Neighbor App".into(),
                    icon: Some(icon.clone()),
                    windows: 1,
                    ..Default::default()
                },
                Tile {
                    id: "term".into(),
                    name: "Terminal".into(),
                    icon: Some(icon.clone()),
                    windows: 1,
                    ..Default::default()
                },
                Tile {
                    id: "tail".into(),
                    name: "After Wait".into(),
                    icon: Some(icon.clone()),
                    windows: 1,
                    ..Default::default()
                },
            ]);
            d.agents = Arc::from([
                AgentSession {
                    state: AgentStatus::Working,
                    host: AgentHost::T3Code,
                    ..Default::default()
                },
                AgentSession {
                    state: AgentStatus::Waiting,
                    host: AgentHost::WindowsTerminal,
                    ..Default::default()
                },
            ]);
            d.update(1., true);
            assert!(d.update(1. / 144., false));
            assert!(d.ambient_badge_only);
            let patch = d.badge_patch().unwrap();
            let mut full_cache = None;
            let mut patch_cache = None;

            r.frame(&mut full_cache, bounds, scale, |c| d.draw(c, p, "12:45 PM"))
                .unwrap();
            r.frame_with_overlay(
                &mut patch_cache,
                bounds,
                scale,
                patch,
                |c| d.draw_badge_base(c, p, "12:45 PM"),
                |c| d.draw_badge_overlay(c, p),
            )
            .unwrap();
            assert_eq!(
                patch_cache.as_ref().unwrap().pixels(),
                full_cache.as_ref().unwrap().pixels(),
                "initial mismatch scale={scale} material={material:?} mode={mode:?}"
            );

            let mut last_lights = d.badge_lights();
            let mut skipped = 0usize;
            for step in 0..48 {
                assert!(d.update(1. / 144., false));
                assert!(d.ambient_badge_only);
                r.frame(&mut full_cache, bounds, scale, |c| d.draw(c, p, "12:45 PM"))
                    .unwrap();
                let lights = d.badge_lights();
                if lights.is_some() && lights == last_lights {
                    skipped += 1;
                    assert_eq!(
                        patch_cache.as_ref().unwrap().pixels(),
                        full_cache.as_ref().unwrap().pixels(),
                        "skip mismatch step={step} scale={scale} material={material:?}"
                    );
                } else {
                    last_lights = lights;
                    let dirty = r
                        .patch_cycle(&mut patch_cache, bounds, scale, lights, |c| {
                            d.draw_badge_overlay(c, p)
                        })
                        .unwrap();
                    assert!(dirty.is_some());
                    assert_eq!(
                        patch_cache.as_ref().unwrap().pixels(),
                        full_cache.as_ref().unwrap().pixels(),
                        "patch mismatch step={step} scale={scale} material={material:?} mode={mode:?}"
                    );
                }
            }
            if mode == SignalMode::Matrix {
                assert!(skipped > 20, "expected quantized skips, got {skipped}");
            }
        }
    }
}
