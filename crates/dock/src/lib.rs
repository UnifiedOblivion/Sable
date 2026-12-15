use render::*;
use std::{cell::RefCell, f32::consts::PI, sync::Arc};
const MAX_TOOLS: usize = 4;

pub const UTILITY: &str = "dock:utility";
const WEATHER_WIDTH: f32 = 83.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Utility {
    Weather,
    Clock,
}
pub const WIDTH: f32 = 1180.;
pub const HEIGHT: f32 = 202.;
pub const NAMES: [&str; 4] = ["Dictate", "Capture", "Search", "Settings"];
/// Line the icons stand on.
const BASE: f32 = 160.;
/// Lower edge of the panel. The window is placed from this line.
pub const FLOOR: f32 = 180.;
/// Line the running marks sit on, between the icons and the panel edge.
const MARK: f32 = 170.;

/// The colour of a destructive target: the Recycle Bin taking a file.
const ROSE: u32 = 0xe87c86;
/// A launch hop is three arcs. Each lasts 56% as long as the one before
/// and reaches 31% of its height, like a ball with some give.
const HOP: (f32, f32, f32) = (0.34, 0.56, 0.31);
const HOP_TIME: f32 = HOP.0 * (1. + HOP.1 + HOP.1 * HOP.1);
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
#[derive(Clone, Copy)]
pub struct Drag {
    pub from: usize,
    pub to: usize,
    pub x: f32,
}
#[derive(Default)]
pub struct Dock {
    pub agents: Arc<[AgentSession]>,
    pub agent_now: u64,
    pub prefs: Preferences,
    pub grace: f32,
    pub tooltip: String,
    tip_source: String,
    tip_old: String,
    tip_swap: Spring,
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
    pub apps: Vec<Tile>,
    // Hit tests and paint usually borrow this buffer one after another.
    // A caller holding a snapshot keeps its old coordinates via copy on write.
    slots: RefCell<Arc<Vec<Slot>>>,
    pub amounts: Row<Spring, TILES>,
    optics: Row<Spring, TILES>,
    icon_time: f32,
    pub press: Row<Spring, TILES>,
    pub gaps: [Spring; MAX_PINS + 1],
    pub appear: Row<Spring, MAX_PINS>,
    pub span: Spring,
    pub lift: Spring,
    /// Where the magnification wave sits. It glides after the pointer.
    pub focus: Spring,
    /// Share of the chosen magnification in effect, from 0 to 1.
    pub engage: Spring,
    /// Time into a launch hop and its strength, per tile. Zero is idle.
    hops: Row<(f32, f32), TILES>,
    run: Row<Spring, MAX_PINS>,
    multi: Row<Spring, MAX_PINS>,
    /// How far a widget's own picture has moved toward what it shows now:
    /// the volume bar's length, the media bars' height.
    shown: Row<Spring, MAX_PINS>,
    /// Distance still to travel after an icon size or spacing change.
    resize: (Spring, Spring),
    wing_delta: Spring,
    sky_motion: Spring,
    pub weather: Option<(WeatherSky, String)>,
    utility_down: Option<Utility>,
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
        self.prefs.hover_reach.clamp(1, 3) as f32 + 1.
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
                10.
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
            let prev: Vec<_> = (0..self.apps.len())
                .map(|j| {
                    (
                        self.appear[j],
                        self.run[j],
                        self.multi[j],
                        self.shown[j],
                        self.hops[suite + j],
                    )
                })
                .collect();
            let count = apps.len().max(MAX_PINS);
            for row in [
                &mut self.appear,
                &mut self.run,
                &mut self.multi,
                &mut self.shown,
            ] {
                row.0.resize(count, Spring::default());
            }
            for row in [&mut self.amounts, &mut self.press, &mut self.optics] {
                row.0.resize(count + MAX_TOOLS, Spring::default());
            }
            self.hops.0.resize(count + MAX_TOOLS, (0., 0.));
            for (i, t) in apps.iter().enumerate() {
                let old = self
                    .apps
                    .iter()
                    .position(|a| a.id == t.id)
                    .map(|j| prev[j])
                    .unwrap_or_else(|| {
                        (
                            Spring::default(),
                            Spring::default(),
                            Spring::default(),
                            Spring::new(Self::showing(t)),
                            (0., 0.),
                        )
                    });
                (
                    self.appear[i],
                    self.run[i],
                    self.multi[i],
                    self.shown[i],
                    self.hops[suite + i],
                ) = old;
            }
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
    fn wing(p: &Preferences) -> f32 {
        let clock = match (p.show_clock, p.clock_format) {
            (false, _) => 0.,
            (true, ClockFormat::Hour12) => 88.,
            (true, ClockFormat::Hour24) => 65.,
        };
        clock + if p.show_weather { WEATHER_WIDTH } else { 0. }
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
        if self.prefs.show_weather && (offset < WEATHER_WIDTH || !self.prefs.show_clock) {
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
        // Each icon owns half the gap on either side, so the highlight has
        // no dead strip to flicker over between two icons.
        let reach = self.metrics().gap * 0.5;
        self.layout()
            .slots
            .iter()
            .find(|s| x >= s.left() - reach && x <= s.right() + reach)
            .filter(|s| {
                !self
                    .apps
                    .get(s.index.wrapping_sub(self.suite_count()))
                    .is_some_and(|a| a.open_only && a.spacer())
            })
            .map(|s| s.index)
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
        self.utility_down = self.utility_at(x);
        self.down = self.index().map(|i| {
            self.press[i].v = 6.;
            (i, x, y)
        });
    }
    pub fn pointer(&mut self, x: f32, y: f32) {
        self.hover = Some(x);
        let Some((i, sx, sy)) = self.down else { return };
        if i < self.suite_count() || (self.drag.is_none() && (x - sx).hypot(y - sy) <= 6.) {
            return;
        }
        let from = i - self.suite_count();
        if from >= self.pinned_count() {
            return;
        }
        if self.drag.is_none() {
            self.lift = Spring::default();
            self.gaps = [Spring::default(); MAX_PINS + 1];
            self.gaps[from] = Spring::new(1.)
        }
        // The slot whose resting centre is nearest. Between two, the later.
        let to = (0..self.pinned_count())
            .rev()
            .min_by(|a, b| {
                let d = |i: &usize| (self.center(self.suite_count() + *i) - x).abs();
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(from);
        self.drag = Some(Drag {
            from,
            to,
            x: x.clamp(
                self.center(self.suite_count()) - 15.,
                self.center(self.suite_count() + self.pinned_count() - 1) + 6.,
            ),
        })
    }
    pub fn cancel(&mut self) {
        self.utility_down = None;
        self.down = None;
        self.drag = None;
        self.drop_x = None;
        self.hover = None;
    }
    pub fn finish(&mut self, x: f32, y: f32) -> Option<usize> {
        let down = self.down.take();
        let dragged = self.drag.take().is_some();
        let (i, sx, sy) = down?;
        if dragged || (x - sx).hypot(y - sy) > 6. {
            return None;
        }
        self.press[i].x = 0.115;
        self.press[i].v = -8.;
        if let Some(tile) = self.apps.get(i.wrapping_sub(self.suite_count())) {
            let strength = self.prefs.launch_bounce.strength();
            if strength > 0. && tile.hops() {
                // A full hop for a launch, a short one to switch to an open app.
                let kind = if tile.windows == 0 { 1. } else { 0.45 };
                self.hops[i] = (f32::MIN_POSITIVE, kind * strength)
            }
        }
        Some(i)
    }
    /// The magnification wave. A raised cosine `span` steps wide on each
    /// side, so the shares of evenly spaced icons always add up to `span`
    /// and the row keeps one width while the pointer travels along it.
    fn wave(d: f32, step: f32, span: f32) -> f32 {
        0.5 * (1. + ((d.abs() / (span * step)).min(1.) * PI).cos())
    }
    fn hop_lift(&self, i: usize, icon: f32) -> f32 {
        let (mut t, strength) = self.hops[i];
        if t <= 0. {
            return 0.;
        }
        let (mut span, mut height) = (HOP.0, icon * 0.36 * strength);
        for _ in 0..3 {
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
        let mut moving = false;
        let (exit, delay) = self.exit_curve();
        let grace = self.grace.min(dt);
        if self.hover.is_some() {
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
        let target = self
            .drag
            .map(|d| {
                if self.lift.x < 0.78 && !reduce {
                    d.from
                } else {
                    d.to
                }
            })
            .or_else(|| self.drop_x.map(|x| self.insertion(x)));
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
        if let Some(x) = hover {
            // First contact puts the wave under the pointer. After that it
            // glides, so every icon moves as part of one shape.
            moving |= self.focus.step(x, 38., dt, reduce || self.engage.x == 0.);
        }
        if mag == 0. {
            self.engage = Spring::default()
        } else if target.is_some() {
            moving |= self.engage.step(0., 18., dt, reduce)
        } else if hover.is_some() {
            moving |= self.engage.step(1., 18., dt, reduce)
        } else {
            // A critically damped spring reaches 90% at w*t = 3.89. Run the
            // return clock faster to allow for the stationary grace interval.
            moving |= self.engage.step(0., exit, (dt - grace) * 1.56, reduce)
        }
        let step = self.metrics().step();
        let span = self.span_steps();
        for i in 0..self.suite_count() + self.apps.len() {
            if i >= self.suite_count() {
                let j = i - self.suite_count();
                let windows = self.apps[j].windows;
                moving |= self.appear[j].step(1., 40., dt, reduce);
                moving |= self.run[j].fade(windows > 0, 0.22, 0.3, dt, instant);
                moving |= self.multi[j].step(if windows > 1 { 1. } else { 0. }, 26., dt, reduce);
                let showing = Self::showing(&self.apps[j]);
                moving |= self.shown[j].step(showing, 30., dt, reduce);
            }
            self.amounts[i] = Spring::new(
                mag * self.engage.x * Self::wave(self.center(i) - self.focus.x, step, span),
            );
            moving |= self.press[i].step(
                if self.down.is_some_and(|d| d.0 == i) {
                    0.09
                } else {
                    0.
                },
                48.,
                dt,
                reduce,
            );
            let hop = &mut self.hops[i];
            if hop.0 > 0. {
                hop.0 += dt;
                if reduce || hop.0 >= HOP_TIME {
                    *hop = (0., 0.)
                } else {
                    moving = true
                }
            }
        }
        let index = self.index();
        self.highlight.target = index;
        let animate = self.prefs.icon_micro_animations && !reduce;
        let mut pulse = animate
            && self.prefs.show_weather
            && self
                .hover
                .is_some_and(|x| self.utility_at(x) == Some(Utility::Weather));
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
        pulse |= animate
            && self.prefs.monitor_agents
            && self.prefs.dock_agent_badges
            && self.agents.iter().any(|s| {
                (s.state == AgentStatus::Working
                    || (s.state == AgentStatus::Waiting
                        && self.prefs.agent_attention_style != AgentAttentionStyle::Quiet))
                    && self.apps.iter().any(|tile| s.matches(&tile.name))
            });
        if pulse {
            self.icon_time = (self.icon_time + dt * speed) % 628.3185;
            moving = true
        }
        moving |= self.highlight.update(dt, instant);
        let m = self.metrics();
        let tip = if let Some(x) = self.drag.map(|d| d.x).or(self.drop_x) {
            let label = if self.drag.is_some() {
                "Drop to reorder"
            } else {
                "Drop to pin"
            };
            Some((x, (BASE - m.icon * 2.18 - 39.).max(0.), label))
        } else {
            index
                .map(|i| {
                    (
                        self.layout().slots[i].x,
                        // Above the icon at full magnification, so the label
                        // does not bob while the icon rises under it.
                        BASE - m.icon * (1. + mag * 1.26) - 36. - self.hop_lift(i, m.icon),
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
        let tip = tip.filter(|_| !self.previewing || self.drag.is_some() || self.drop_x.is_some());
        let has_tip = tip.is_some();
        if let Some((x, y, name)) = tip {
            let fresh = instant || self.tip_alpha.x == 0.;
            if self.tip_source != name {
                self.tip_source = name.to_owned();
                let label = short(&self.tip_source);
                let old = std::mem::replace(&mut self.tooltip, label);
                // Gliding to another icon swaps the label with a short cross-fade.
                if fresh {
                    self.tip_swap = Spring::new(1.)
                } else {
                    self.tip_old = old;
                    self.tip_swap = Spring::default()
                }
            }
            let width = {
                let fit = self.tip_fit.borrow();
                if fit.0 == self.tooltip {
                    fit.1
                } else {
                    tip_width(&self.tooltip)
                }
            };
            self.tip_y = y;
            moving |= self.tip_x.step(x, 30., dt, fresh);
            moving |= self.tip_w.step(width, 34., dt, fresh);
        }
        moving |= self.tip_swap.fade(true, 0.13, 0.13, dt, instant);
        moving |= self.tip_alpha.fade(has_tip, 0.15, 0.22, dt, instant);
        if self.tip_alpha.x == 0. {
            self.tooltip.clear();
            self.tip_source.clear();
            self.tip_old.clear()
        }
        moving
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
            let w = m.icon * share * (1. + zoom) * scale;
            let size = w * (1. - self.press[i].x.clamp(-0.07, 0.14));
            let advance = w + m.gap * share * scale;
            slots.push(Slot {
                index: i,
                x: cursor + advance / 2.,
                y: BASE - size - zoom * m.icon * 0.26 - self.hop_lift(i, m.icon),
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
            let before: f32 = (1..=span as usize + 2)
                .map(|k| Self::wave(first - k as f32 * step - self.focus.x, step, span))
                .sum();
            let reach = m.icon * self.prefs.magnification * self.engage.x;
            // Past either end the row holds its resting edge instead of
            // pulling away from the pointer.
            shift = (reach * (before - span / 2.)).min(0.).max(-growth)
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
                    BASE - size - (m.icon + 7.) * u * (2. - u)
                },
                size,
            });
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
            _ => 10.,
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
        c.cast_shadow(&body, b, corner, if nook { 12. } else { 18. }, p);
        c.material(&body, b, p);
        if !p.light {
            c.inked(false, || c.lit_radial(&body, source, spread, &light, 1.))
        }
        // The Nook leaves its foot open. A hairline along the screen edge
        // would read as a seam.
        if let Some(edge) = geometry(!nook) {
            c.material_edge(&edge, b, p)
        }
        if !p.glass {
            c.inked(false, || c.rim(left + corner, top, w - 2. * corner))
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
        let shape = self.prefs.dock_shape;
        self.plate(c, p, shape, left, right, top);
        // A changed shape fades out over the new one. On glass the old
        // sheet would stack its tint on the new one, so glass cuts over.
        if !p.glass {
            c.fade(self.reshape.x, || {
                self.plate(c, p, self.was, left, right, top)
            })
        }
        c.inked(p.light, || {
            self.contents(c, p, time, (&slots, left, divider, right, top, marker))
        })
    }
    /// An app's picture in the chosen icon style.
    fn icon(&self, c: &Canvas, icon: &Arc<Image>, x: f32, y: f32, w: f32) {
        match self.prefs.icon_style {
            IconStyle::Native => c.image(icon, x, y, w, w),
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
                let inset = w * 0.15;
                c.image(icon, x + inset, y + inset, w - 2. * inset, w - 2. * inset)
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
                c.image(&grey, x, y, w, w)
            }
        }
    }
    /// A spacer: nothing at rest for a gap, a hairline for a divider, and
    /// an outline while the pointer is on it or it is being moved.
    fn spacer(&self, c: &Canvas, tile: &Tile, s: &Slot, (top, h): (f32, f32), hot: f32) {
        if tile.style == SpacerStyle::Divider {
            // The same hairline that sets the clock apart.
            c.linear(
                c.snap(s.x),
                top + 17.,
                c.px,
                h - 34.,
                0.,
                false,
                &[
                    (0., WHITE, 0.),
                    (0.5, WHITE, if tile.open_only { 0.38 } else { 0.22 }),
                    (1., WHITE, 0.),
                ],
            )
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
        c.shadow(x + 1., y + 1., w - 2., w - 2., r, w * 0.1);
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
    #[allow(clippy::type_complexity)]
    fn contents(
        &self,
        c: &Canvas,
        p: Palette,
        time: &str,
        (slots, left, divider, right, top, marker): (&[Slot], f32, f32, f32, f32, Option<f32>),
    ) {
        let m = self.metrics();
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
        let hover = self.dock_hover_alpha.x;
        if hover > 0. {
            let inset = match shape {
                DockShape::Pill => h / 2.,
                DockShape::Nook => 18.,
                DockShape::Rectangular => 10.,
            };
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
                c.glow(x, top + 1., 126., 22., hue, (0.15 * hover * tint).min(0.6));
                c.bars(
                    &[(x - 116., top, 232., c.px)],
                    0.,
                    (x - 116., top),
                    (x + 116., top),
                    &[(0., WHITE, 0.), (0.5, 0xffffff, 0.62), (1., WHITE, 0.)],
                    hover,
                )
            })
        }
        let width = self.utility_width();
        if width > 1. {
            let start = if self.leading() { left } else { divider };
            c.linear(
                c.snap(divider),
                top + 14.,
                c.px,
                h - 28.,
                0.,
                false,
                &[(0., WHITE, 0.), (0.5, WHITE, 0.3), (1., WHITE, 0.)],
            );
            c.clip(start, top, width, h, || {
                let y = top + h * 0.5 - 1.;
                let label = |t: &str, x: f32, w: f32| {
                    if p.glass && !p.light {
                        c.fade(0.55, || c.text_center(t, x, y + 1., w, 13., 2, 0))
                    }
                    c.text_center(t, x, y, w, 13., 2, WHITE)
                };
                let mut x = start;
                if self.prefs.show_weather {
                    if let Some((sky, temp)) = &self.weather {
                        c.weather(
                            *sky,
                            x + 11.,
                            y - 12.,
                            25.,
                            self.sky_motion.x,
                            self.icon_time,
                        );
                        label(temp, x + 35., 48.);
                    } else {
                        label("—°", x, WEATHER_WIDTH);
                    }
                    x += WEATHER_WIDTH;
                }
                if self.prefs.show_clock {
                    label(time, x, Self::wing(&self.prefs) - (x - start))
                }
            })
        }
        for (tile, slot, scale) in &self.departures {
            if let Some(icon) = &tile.icon {
                let w = slot.size * scale.x;
                c.fade(scale.x, || self.icon(c, icon, slot.x - w / 2., BASE - w, w));
            }
        }
        for s in slots {
            if s.size < 2. {
                continue;
            }
            let i = s.index;
            let x = s.left();
            let y = s.y;
            let w = s.size;
            let hot = self.highlight.amount(i);
            let lifted = self.drag.is_some_and(|d| d.from + self.suite_count() == i);
            if let Some(tile) = self
                .apps
                .get(i.wrapping_sub(self.suite_count()))
                .filter(|t| t.spacer())
            {
                self.spacer(c, tile, s, (top, h), hot.max(if lifted { 1. } else { 0. }));
                continue;
            }
            if hot > 0. {
                c.glow(
                    s.x,
                    y + w * 0.49,
                    w * 0.9,
                    w * 0.89,
                    hue,
                    (0.34 * hot * tint).min(0.7),
                );
                // Light spilled on the shelf under the icon.
                c.glow(
                    s.x,
                    BASE + 3.,
                    w * 0.6,
                    5.5,
                    mix(hue, WHITE, 0.35),
                    (0.4 * hot * tint).min(0.8),
                )
            }
            if let Some(tool) = self.suite_slot_at(i) {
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
                continue;
            }
            let tile = &self.apps[i - self.suite_count()];
            if lifted {
                c.glow(s.x, y + w - 2., w * 0.62, w * 0.19, 0, 0.91 * shade)
            } else {
                // The contact shadow stays on the shelf and thins out as
                // the icon rises above it.
                let near = 1. / (1. + (BASE - y - w).max(0.) * 0.05);
                c.glow(
                    s.x,
                    BASE - 2.,
                    w * (0.44 + 0.18 * near),
                    w * 0.19 * (0.6 + 0.4 * near),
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
            if tile.kind == ItemKind::Widget {
                self.widget(c, tile, i - self.suite_count(), (x, y, w), hot, (hue, tint))
            } else if let Some(icon) = &tile.icon {
                // A shortcut shows the icon Windows gives it, whatever style
                // the app icons are drawn in.
                if tile.kind == ItemKind::Shortcut {
                    c.image(icon, x, y, w, w)
                } else {
                    self.icon(c, icon, x, y, w)
                }
            } else {
                c.fill(x, y, w, w, w * 0.25, WHITE, 0.08);
                c.glyph(Glyph::Grid, x + w * 0.18, y + w * 0.18, w * 0.64, LIGHT)
            }
            if self.prefs.monitor_agents
                && self.prefs.dock_agent_badges
                && tile.kind == ItemKind::App
            {
                if let Some(s) = self
                    .agents
                    .iter()
                    .find(|s| s.badge(self.agent_now) && s.matches(&tile.name))
                {
                    let badge = (w * 0.42).clamp(14., 22.);
                    let motion = (self.prefs.icon_micro_animations && !self.prefs.reduced_motion)
                        .then_some(self.icon_time);
                    c.emblem(
                        s.state,
                        x + w - badge * 0.76,
                        y - badge * 0.2,
                        badge,
                        motion,
                        self.prefs.agent_attention_style == AgentAttentionStyle::Quiet,
                    );
                }
            }
            let on = self.run[i - self.suite_count()].x;
            if on > 0. && !lifted {
                // A second window widens the bar or splits the mark in two.
                let twin = self.multi[i - self.suite_count()].x.clamp(0., 1.);
                c.fade(on, || match self.prefs.running_indicator {
                    RunningIndicator::LuminousBar => c.running(
                        s.x,
                        MARK,
                        (14. + 4. * twin) * (0.45 + 0.55 * on),
                        false,
                        hot,
                    ),
                    RunningIndicator::SubtleDot => {
                        for side in [-1., 1.] {
                            c.dot(s.x + side * 3.6 * twin, MARK, 1.7, PEARL, 0.72 + 0.28 * hot)
                        }
                    }
                    RunningIndicator::MinimalLine => {
                        let (half, gap) = (6. + 2. * twin, 1.6 * twin);
                        let y = c.snap(MARK + 0.5);
                        for x in [s.x - half, s.x + gap] {
                            c.fill(x, y, half - gap, 1., 0., PEARL, 0.6 + 0.4 * hot)
                        }
                    }
                })
            }
        }
        if let Some(x) = marker.filter(|_| self.drag.is_none() || self.lift.x >= 0.78) {
            let y = (top + BASE) / 2. + 6.;
            c.glow(x, y, 12., 31., 0xa8b2ff, 0.32);
            c.running(x, y, m.icon - 4., true, 1.);
        }
        let alpha = self.tip_alpha.x;
        if alpha > 0. {
            let label = &self.tooltip;
            {
                let mut fit = self.tip_fit.borrow_mut();
                if fit.0 != self.tooltip {
                    *fit = (self.tooltip.clone(), c.measure(label, 13., 1) + 26.)
                }
            }
            let w = self.tip_w.x.max(44.);
            let x = self.tip_x.x.clamp(18. + w / 2., WIDTH - 18. - w / 2.) - w / 2.;
            let y = self.tip_y + 7. * (1. - alpha);
            c.fade(alpha, || {
                c.shadow(x, y, w, 28., 8., 8.);
                c.linear(
                    x,
                    y,
                    w,
                    28.,
                    8.,
                    false,
                    &[(0., 0x25252b, 1.), (1., 0x17171b, 1.)],
                );
                c.lip(x, y, w, 28., 8.);
                let swap = self.tip_swap.x;
                // A fixed text box, so a resizing chip does not reshape the line.
                let mid = x + w / 2.;
                c.clip(x + 5., y, w - 10., 28., || {
                    if swap < 1. {
                        c.fade(1. - swap, || {
                            c.text_center(&self.tip_old, mid - 150., y + 13.5, 300., 13., 1, WHITE)
                        })
                    }
                    c.fade(swap, || {
                        c.text_center(label, mid - 150., y + 13.5, 300., 13., 1, WHITE)
                    })
                })
            })
        }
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
        d.pointer(d.center(0), 130.);
        assert!(d.drag.is_none());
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
        assert_eq!(d.amounts[4].x, 0.55);
        d.pointer(x + 6., 140.);
        assert_eq!(d.finish(x + 6., 140.), Some(4));
        d.start(x, 140.);
        d.pointer(x + 7., 140.);
        assert!(d.drag.is_some());
        assert_eq!(d.finish(x + 7., 140.), None);
        d.cancel();
        assert!(!d.update(1., true))
    }
    fn styled(shape: DockShape, size: DockIconSize, spacing: DockSpacing, apps: usize) -> Dock {
        let mut d = full_suite();
        d.prefs.dock_shape = shape;
        d.prefs.dock_icon_size = size;
        d.prefs.dock_spacing = spacing;
        d.prefs.magnification = 0.65;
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
    fn size_and_spacing_choices() {
        let mut steps = vec![];
        for (size, px) in DockIconSize::ALL.iter().zip([46., 40., 54.]) {
            for (spacing, gap) in DockSpacing::ALL.iter().zip([12., 8., 17.]) {
                let d = styled(DockShape::Pill, *size, *spacing, 4);
                let (m, l) = (d.metrics(), d.layout());
                assert_eq!((m.icon, m.gap), (px, gap));
                assert_eq!(l.top, 150. - px);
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
        for (size, reach) in DockIconSize::ALL.iter().zip([2, 1, 3]) {
            let mut d = styled(DockShape::Rectangular, *size, DockSpacing::Balanced, 8);
            d.prefs.hover_reach = reach;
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
            let reach = d.metrics().icon * 0.65 * d.span_steps() / 2.;
            assert!((rest.left - held.left - reach).abs() < 0.01);
            assert!((held.right - rest.right - reach).abs() < 0.01);
            for i in 0..=400 {
                let x = from + (to - from) * i as f32 / 400.;
                d.hover = Some(x);
                d.update(1., true);
                let l = d.layout();
                assert!((l.left - held.left).abs() < 0.01 && (l.right - held.right).abs() < 0.01);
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
                assert!(frames < 400)
            }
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
        for reach in 1..=3u8 {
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
            let share = |i: usize| d.amounts[i].x / 0.65;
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
            let total: f32 = (0..SUITE + 10).map(|i| d.amounts[i].x / 0.65).sum();
            assert!(
                (total - (reach as f32 + 1.)).abs() < 1e-3,
                "{reach} {total}"
            )
        }
        // Out-of-range values in a hand-edited state file are held in range.
        let mut d = full_suite();
        d.prefs.hover_reach = 0;
        assert_eq!(d.span_steps(), 2.);
        d.prefs.hover_reach = 9;
        assert_eq!(d.span_steps(), 4.);
        for reach in 1..=3u8 {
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
                        while d.update(1. / 120., false) {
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
fn asymmetric_return() {
    for shape in DockShape::ALL {
        let mut d = full_suite();
        d.prefs.dock_shape = *shape;
        d.set_apps(vec![Tile::default(); 12]);
        d.prefs.magnification = 0.65;
        d.hover = Some(d.center(8));
        d.update(1., true);
        check_max(&d);
        d.hover = None;
        d.update(0.07, false);
        assert_eq!(d.amounts[8].x, 0.65);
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
