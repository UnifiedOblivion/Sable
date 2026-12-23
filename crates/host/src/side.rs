//! The Side Notch keeps live marks on the edge. Its panel can switch
//! between active work, saved answers, notes and shortcuts.
//!
//! An agent's mark is the one it has in the Notch and on the Dock: the tile
//! of lights for its state, or the drawn emblem when lights are off. A
//! timer's mark is the ring the resting Notch counts down with.
use super::*;
use platform_win::agents::Status;
mod figure;
mod views;
pub(crate) use views::VIEWS;
use views::{Destination, Link};

/// The box the Side Notch is drawn in, hard against its screen edge.
pub const W: f32 = 268.;
pub const H: f32 = 440.;
const PANEL: f32 = 236.;
/// Every view stands on one grid: the margin of its text and rules, the
/// middle of a row's icon and the line its words start on.
const INSET: f32 = 16.;
const ICON: f32 = 28.;
const TEXT: f32 = 52.;
/// The closed tab with nothing at work, and with marks in it.
const TAB: f32 = 14.;
const RAIL: f32 = 26.;
/// A mark in the tab, and how far one stands below the last.
const MARK: f32 = 16.;
const PITCH: f32 = 21.;
const HEAD: f32 = 74.;
const ROW: f32 = 48.;
const FOOT: f32 = 42.;
/// What a view without rows takes: its mark, two lines and an action.
const EMPTY: f32 = 146.;
/// The action's left inset is worked out from its width.
const ACT: (f32, f32, f32) = (106., 132., 28.);
/// The most rows the panel lists, and the most marks the tab stacks.
const ROWS: usize = 6;
const LIGHTS: usize = 5;
/// The steps a countdown's ring is drawn in.
const ARC: f32 = 72.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Working,
    Waiting,
    Failed,
    Done,
    Timer,
}
impl Tone {
    fn status(self) -> Option<Status> {
        Some(match self {
            Self::Working => Status::Working,
            Self::Waiting => Status::Waiting,
            Self::Failed => Status::Error,
            Self::Done => Status::Completed,
            Self::Timer => return None,
        })
    }
    fn word(self) -> &'static str {
        match self {
            Self::Working => "Working",
            Self::Waiting => "Needs you",
            Self::Failed => "Failed",
            Self::Done => "Done",
            Self::Timer => "",
        }
    }
    /// The ink a state is named in, as the Notch's Agents tab names it.
    fn ink(self, pale: bool, dim: u32) -> u32 {
        let (dark, light) = match self {
            Self::Working => return dim,
            Self::Waiting => (0xffc56b, 0x7a460a),
            Self::Failed => (0xff839b, 0x9c1b3a),
            Self::Done => (0x64e2bb, 0x065a42),
            Self::Timer => (0xffb448, 0x8a3c06),
        };
        if pale {
            light
        } else {
            dark
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A session, by its place among the monitor's rows.
    Agent(usize),
    /// A countdown: its id, when it ends and how long it runs, in
    /// milliseconds.
    Timer(u64, u64, u64),
    /// The web research running in the background.
    Research,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub tone: Tone,
    pub title: String,
    pub detail: String,
    /// The app an agent runs in, for its logo.
    pub brand: Option<Brand>,
    pub target: Target,
}
/// What one mark in the closed tab looks like now. Two marks with the same
/// key draw the same pixels.
#[derive(Clone, Copy, PartialEq)]
enum MarkKey {
    /// A tile of lights, by the lights themselves.
    Lights(Tone, [u8; 81]),
    /// A drawn emblem, by its clock.
    Drawn(Tone, Option<u32>),
    /// A countdown's ring, by the steps left on it.
    Ring(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab,
    View(SideView),
    Previous,
    Next,
    Row(usize),
    /// Keep the panel open after the pointer leaves.
    Pin,
    /// The one action a view offers while it has nothing to list.
    Act,
    /// The Agents page of Settings.
    Foot,
    Panel,
}
/// State that determines the collapsed Side Notch's stationary base plate.
#[derive(Clone, Copy, PartialEq)]
struct BaseKey {
    bounds: RECT,
    scale: u32,
    skin: Palette,
    backdrop: glass::Backdrop,
    glass: bool,
    right: bool,
    count: usize,
    /// The plate itself, as `shape` gives it.
    plate: [u32; 5],
    corners: CornerStyle,
}
/// Full visual signature of a settled, collapsed Side Notch tab whose marks
/// move.
#[derive(Clone, Copy, PartialEq)]
pub struct OverlayKey {
    base: BaseKey,
    style: SignalStyle,
    quiet: bool,
    dither: u32,
    tint: u32,
    marks: [Option<MarkKey>; LIGHTS],
    more: usize,
}
pub struct Side {
    pub items: Vec<Item>,
    pub view: SideView,
    home: SideView,
    links: Vec<Link>,
    panel: f32,
    limit: usize,
    offset: usize,
    notes_revision: u64,
    page_in: Spring,
    // Hold the header in place when switching to a shorter list.
    top: Option<f32>,
    pub right: bool,
    /// Show the tab with nothing at work, too.
    pub always: bool,
    /// Balanced motion: a mark moves on fifteen times a second.
    pub calm: bool,
    /// How the status lights are set, as the Notch has them.
    pub signal: SignalStyle,
    /// Icon animations are on.
    pub micro: bool,
    /// The quiet attention style: a mark that waits holds still.
    pub quiet: bool,
    /// How strong the Dither style's halftone is here. Zero in any other
    /// interface style.
    pub dither: f32,
    /// The accent, for what the Dither style lights.
    pub tint: u32,
    /// A full-screen app covers the display, or the setting is off.
    pub away: bool,
    pub open: bool,
    pub pinned: bool,
    pub over: Option<Hit>,
    pub pressed: Option<Hit>,
    /// The pointer's screen row when the tab was pressed, the place then,
    /// and whether it has since been dragged.
    pub drag: Option<(i32, f32, bool)>,
    /// Where along the edge the tab sits, 0 to 1.
    pub place: f32,
    /// The time rows count their timers down to, in milliseconds.
    pub now_ms: u64,
    pub reveal: Spring,
    /// How far the research in the background has come, once it says.
    pub step: Option<voice::research::Step>,
    /// The width leads and the height follows, so the panel is pulled out
    /// of its tab. `lead` is the seconds since it was opened or closed.
    grow: Spring,
    rise: Spring,
    lead: f32,
    was_open: bool,
    /// The plate behind the chosen view, by its place among the four.
    seat: Spring,
    /// The tab is in hand and being moved.
    grab: Spring,
    lift: Spring,
    glow: Spring,
    /// The top of the highlighted row, gliding from one to the next.
    lit: Spring,
    /// The tab widens from a grip to a rail when it has marks to hold, and
    /// grows as tall as they stack.
    wide: Spring,
    tall: Spring,
    /// The clock the marks move on, and whether motion is reduced.
    time: f32,
    still: bool,
}
impl Default for Side {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            view: SideView::Live,
            home: SideView::Live,
            links: Vec::new(),
            panel: PANEL,
            limit: ROWS,
            offset: 0,
            notes_revision: 0,
            page_in: Spring::new(1.),
            top: None,
            right: false,
            always: true,
            calm: false,
            signal: SignalStyle::default(),
            micro: true,
            quiet: false,
            dither: 0.,
            tint: VIOLET,
            away: true,
            open: false,
            pinned: false,
            over: None,
            pressed: None,
            drag: None,
            place: 0.5,
            now_ms: 0,
            reveal: Spring::new(0.),
            step: None,
            grow: Spring::new(0.),
            rise: Spring::new(0.),
            lead: 1.,
            was_open: false,
            seat: Spring::new(0.),
            grab: Spring::new(0.),
            lift: Spring::new(0.),
            glow: Spring::new(0.),
            lit: Spring::new(0.),
            wide: Spring::new(0.),
            tall: Spring::new(48.),
            time: 0.,
            still: false,
        }
    }
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// What is left of a countdown, formatted into a stack buffer.
fn remaining_str(ms: u64, buf: &mut [u8; 16]) -> &str {
    use std::io::Write;
    let s = ms.div_ceil(1000);
    let mut out = &mut buf[..];
    if s >= 3600 {
        let _ = write!(out, "{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    } else {
        let _ = write!(out, "{}:{:02}", s / 60, s % 60);
    }
    let n = 16 - out.len();
    std::str::from_utf8(&buf[..n]).unwrap_or("")
}
/// What is left of a countdown, as a clock reads it.
pub fn remaining(ms: u64) -> String {
    let mut buf = [0u8; 16];
    remaining_str(ms, &mut buf).to_owned()
}
impl Side {
    /// Whether the Side Notch belongs on screen now.
    pub fn wanted(&self) -> bool {
        !self.away && (self.always || !self.items.is_empty() || self.pinned)
    }
    /// Nothing of it is left to draw.
    pub fn gone(&self) -> bool {
        !self.wanted() && self.reveal.x <= 0.
    }
    /// Whether a mark of this kind moves: an agent at work always, one
    /// that waits unless the quiet style holds it, and nothing with icon
    /// animations off, motion reduced or still lights.
    fn moves(&self, tone: Tone) -> bool {
        self.micro
            && !self.still
            && (!self.signal.enabled || self.signal.animated)
            && match tone {
                Tone::Working => true,
                Tone::Waiting => !self.quiet,
                _ => false,
            }
    }
    /// A mark moves for as long as a visible item in the rail or panel moves.
    pub fn pulsing(&self) -> bool {
        self.reveal.x > 0. && self.visible_work().iter().any(|i| self.moves(i.tone))
    }
    /// A visible timer counts down: on its ring in the tab, and by the second
    /// in the open panel.
    pub fn counting(&self) -> bool {
        self.reveal.x > 0. && self.visible_work().iter().any(|i| i.tone == Tone::Timer)
    }
    fn visible_work(&self) -> &[Item] {
        if !self.open {
            return &self.items[..self.items.len().min(LIGHTS)];
        }
        if self.view != SideView::Live {
            return &[];
        }
        &self.items
            [self.offset.min(self.items.len())..(self.offset + self.limit).min(self.items.len())]
    }
    fn count(&self) -> usize {
        if self.view == SideView::Live {
            self.items.len()
        } else {
            self.links.len()
        }
    }
    fn width(&self) -> f32 {
        W + (self.panel - PANEL)
    }
    fn rows(&self) -> usize {
        self.count().saturating_sub(self.offset).min(self.limit)
    }
    /// How many more are at work than the tab has marks for.
    fn more(&self) -> usize {
        self.items.len().saturating_sub(LIGHTS)
    }
    fn tab_height(&self) -> f32 {
        let marks = self.items.len().clamp(1, LIGHTS) as f32;
        let count = if self.more() > 0 { 13. } else { 0. };
        // In hand it makes room for a caret at either end.
        (MARK + PITCH * (marks - 1.) + 18. + count).max(48.) + 18. * self.grab.x
    }
    /// How wide the tab stands out from its edge.
    fn tab_width(&self) -> f32 {
        mix(TAB, RAIL, self.wide.x) + 4. * self.lift.x
    }
    fn panel_height(&self) -> f32 {
        let rows = match self.count() {
            0 => EMPTY,
            n => self.row_offset(n.min(self.limit)),
        };
        HEAD + rows + FOOT
    }
    fn panel_top(&self) -> f32 {
        let room = H - self.panel_height();
        self.top.unwrap_or(room / 2.).min(room - 15.).max(15.)
    }
    /// The body as it stands now, measured from the docking edge: how far
    /// it has slid past that edge, its top, width, height and corner.
    fn plate(&self) -> (f32, f32, f32, f32, f32) {
        let g = self.grow.x.clamp(0., 1.1);
        let up = self.rise.x.clamp(0., 1.06);
        let away = (1. - self.reveal.x) * (RAIL + 10.);
        (
            -away,
            mix((H - self.tall.x) / 2., self.panel_top(), up),
            mix(self.tab_width(), self.panel, g),
            mix(self.tall.x, self.panel_height(), up),
            mix(mix(8., 11., self.wide.x), 20., g.min(1.)),
        )
    }
    /// The action of an empty view, in the open panel: left, top, width and
    /// height from the panel's own corner.
    fn act_bounds(&self) -> (f32, f32, f32, f32) {
        let (top, w, h) = ACT;
        ((self.panel - w) / 2., HEAD + top, w, h)
    }
    /// The panel is open and still, or near enough to take a click.
    fn settled(&self) -> bool {
        self.grow.x >= 0.98 && self.rise.x >= 0.98
    }
    /// The same plate in the window: on the right edge it is mirrored.
    pub fn shape(&self) -> (f32, f32, f32, f32, f32) {
        let (x, y, w, h, r) = self.plate();
        (
            if self.right { self.width() - x - w } else { x },
            y,
            w,
            h,
            r,
        )
    }
    fn row_top(&self, i: usize) -> f32 {
        self.panel_top() + HEAD + self.row_offset(i)
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (sx, sy, w, h, _) = self.shape();
        if !(sx..sx + w).contains(&x) || !(sy..sy + h).contains(&y) {
            return None;
        }
        if self.grow.x < 0.5 {
            return Some(Hit::Tab);
        }
        if !self.settled() {
            return Some(Hit::Panel);
        }
        let y = y - sy;
        let local = x - sx;
        if (38. ..HEAD - 4.).contains(&y) && (8. ..w - 8.).contains(&local) {
            let i = ((local - 8.) / ((w - 16.) / 4.)) as usize;
            return SideView::ALL.get(i).copied().map(Hit::View);
        }
        if self.count() == 0 {
            let (l, t, aw, ah) = self.act_bounds();
            if (l..l + aw).contains(&local) && (t..t + ah).contains(&y) {
                return Some(Hit::Act);
            }
        }
        if y < HEAD {
            let pin = if self.right { sx + 10. } else { sx + w - 36. };
            return Some(if (pin..pin + 26.).contains(&x) {
                Hit::Pin
            } else {
                Hit::Panel
            });
        }
        if y >= h - FOOT {
            if self.count() > self.limit && local >= w - 68. {
                return Some(if local < w - 38. {
                    Hit::Previous
                } else {
                    Hit::Next
                });
            }
            return Some(Hit::Foot);
        }
        let mut bottom = HEAD;
        for i in 0..self.rows() {
            bottom += self.row_height(i);
            if y < bottom {
                return Some(Hit::Row(self.offset + i));
            }
        }
        Some(Hit::Panel)
    }
    /// Move everything one step on. True while any of it is still moving.
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        let wanted = self.wanted();
        if !wanted {
            self.open = false
        }
        let over = self.over.is_some() || self.drag.is_some();
        let row = match self.over {
            Some(Hit::Row(i)) => Some(self.row_top(i.saturating_sub(self.offset))),
            Some(Hit::Foot) => Some(self.panel_top() + self.panel_height() - FOOT),
            _ => None,
        };
        if let Some(top) = row {
            // The highlight glides between rows and starts on the first.
            if self.glow.x <= 0. {
                self.lit = Spring::new(top)
            }
        }
        // The tab takes its size at once while it is out of sight, and
        // glides to a new one while it shows.
        let unseen = reduce || self.reveal.x <= 0.;
        let marks = if self.items.is_empty() { 0. } else { 1. };
        let mut moving = self.wide.step(marks, 22., dt, unseen);
        moving |= self.page_in.fade(true, 0.16, 0.12, dt, reduce);
        moving |= self.tall.step(self.tab_height(), 22., dt, unseen);
        moving |= self.reveal.fade(wanted, 0.2, 0.16, dt, reduce);
        // Pulled out sideways first and let down after, and gathered up
        // before it goes back in.
        if self.was_open != self.open {
            self.was_open = self.open;
            self.lead = 0.
        }
        self.lead = (self.lead + dt).min(1.);
        let q = (self.lead / 0.14).min(1.);
        let hold = 0.5 + 0.5 * q * q * (3. - 2. * q);
        let target = if self.open { 1. } else { 0. };
        let (across, down) = if self.open {
            (23., 20. * hold)
        } else {
            (20. * hold, 24.)
        };
        let zeta = if self.calm { 1. } else { 0.84 };
        moving |= self.grow.sway(target, across, zeta, dt, reduce)
            | self.rise.sway(target, down, zeta, dt, reduce);
        let seat = self.view as usize as f32;
        moving |= self
            .seat
            .sway(seat, 25., if self.calm { 1. } else { 0.82 }, dt, unseen);
        let dragged = self.drag.is_some_and(|d| d.2);
        moving |= self.grab.fade(dragged, 0.14, 0.18, dt, reduce);
        // The tab comes out to meet the pointer and gives a little under it.
        let held = self.pressed == Some(Hit::Tab) && !dragged;
        let out = match (over && !self.open, held) {
            (true, false) => 1.,
            (true, true) => 0.3,
            _ => 0.,
        };
        moving |= self.lift.step(out, 26., dt, reduce);
        moving |= self.glow.fade(row.is_some(), 0.1, 0.16, dt, reduce);
        if let Some(top) = row {
            moving |= self.lit.step(top, 30., dt, reduce)
        }
        moving
    }
    /// The marks move by the clock: a long wait between paints is that
    /// much of their turn, and no step of a spring.
    pub fn breathe(&mut self, seconds: f32, reduce: bool) {
        self.still = reduce;
        if self.pulsing() {
            // The same wrap as the Notch's agent clock: whole turns of
            // every mark.
            self.time = (self.time + seconds) % 1044.
        }
    }
    /// The clock a mark of this kind moves on, or none while it holds
    /// still. Balanced motion steps it fifteen times a second.
    fn mark_time(&self, tone: Tone) -> Option<f32> {
        self.moves(tone).then(|| {
            if self.calm {
                (self.time * 15.).floor() / 15.
            } else {
                self.time
            }
        })
    }
    /// How much of a countdown is left, in steps of its ring.
    fn arc(&self, due: u64, total: u64) -> u32 {
        let share = due.saturating_sub(self.now_ms) as f32 / total.max(1) as f32;
        (share.clamp(0., 1.) * ARC).ceil() as u32
    }
    /// One mark, `size` across with its top left at (x, y): the tile of
    /// lights or the drawn emblem an agent has everywhere else, or a
    /// countdown's ring. `stop` puts the stop square in the ring.
    fn mark(&self, c: &Canvas, item: &Item, x: f32, y: f32, size: f32, stop: bool) {
        match (item.tone.status(), &item.target) {
            (Some(status), _) => {
                let time = self.mark_time(item.tone);
                if self.signal.enabled {
                    c.signal(x, y, size, Signal::agent(status), time, 0., self.signal)
                } else {
                    c.emblem(status, x, y, size, time, self.quiet)
                }
            }
            (None, &Target::Timer(_, due, total)) if self.signal.enabled => c.countdown_tile(
                x,
                y,
                size,
                self.arc(due, total) as f32 / ARC,
                stop,
                self.signal,
            ),
            (None, &Target::Timer(_, due, total)) => {
                let amber = Tone::Timer.ink(c.is_pale(), 0);
                let (cx, cy) = (x + size / 2., y + size / 2.);
                let width = (size * 0.1).max(1.5);
                let r = size / 2. - width / 2. - 0.5;
                c.disc(cx, cy, r, r, amber, 0.08);
                c.circle(cx, cy, r, r, amber, 0.23, width);
                let steps = self.arc(due, total).max(1) as usize;
                let mut arc = [render::Path::Line(0., 0.); ARC as usize];
                for (i, part) in arc[..steps].iter_mut().enumerate() {
                    let a = std::f32::consts::TAU * (i + 1) as f32 / ARC;
                    *part = render::Path::Line(cx + r * a.sin(), cy - r * a.cos())
                }
                c.stroke(cx, cy - r, &arc[..steps], amber, 1., width);
                if stop {
                    let side = size * 0.3;
                    c.fill(cx - side / 2., cy - side / 2., side, side, 1.5, amber, 1.)
                } else {
                    c.line(cx, cy, cx, cy - r * 0.5, width * 0.78, amber, 1.);
                    c.line(cx, cy, cx + r * 0.4, cy + r * 0.23, width * 0.78, amber, 1.);
                }
            }
            _ => {}
        }
    }
    fn mark_key(&self, item: &Item) -> MarkKey {
        match (item.tone.status(), &item.target) {
            (Some(status), _) if self.signal.enabled => MarkKey::Lights(
                item.tone,
                Signal::agent(status).frame_lights(self.mark_time(item.tone), 0.),
            ),
            (Some(_), _) => MarkKey::Drawn(item.tone, self.mark_time(item.tone).map(f32::to_bits)),
            (None, &Target::Timer(_, due, total)) => MarkKey::Ring(self.arc(due, total)),
            _ => MarkKey::Ring(0),
        }
    }
    /// Whether the Side Notch is completely settled as its closed tab with
    /// something in it that changes, so only the marks need drawing again.
    pub fn tab_overlay_ready(&self) -> bool {
        self.reveal.x == 1.
            && self.grow.x == 0.
            && self.rise.x == 0.
            && self.grab.x == 0.
            && self.lift.x == 0.
            && (self.pulsing() || self.counting())
    }
    /// Logical DIP patch covering the visible collapsed tab lights.
    pub fn tab_patch(&self) -> (f32, f32, f32, f32) {
        let (x, y, w, h, _) = self.shape();
        let l = x.max(0.);
        let t = (y - 1.).max(0.);
        let r = (x + w).min(self.width());
        let b = (y + h + 1.).min(H);
        (l, t, (r - l).max(0.), (b - t).max(0.))
    }
    /// Base pass for the settled collapsed tab: the panel plate only.
    pub fn draw_tab_base(&self, c: &Canvas, skin: Palette) {
        if self.reveal.x <= 0. {
            return;
        }
        self.draw_body(c, skin)
    }
    /// Overlay pass for the settled collapsed tab: the clipped marks only.
    pub fn draw_tab_overlay(&self, c: &Canvas, skin: Palette) {
        if self.reveal.x <= 0. {
            return;
        }
        let (x, y, w, h, _) = self.shape();
        let _ink = c.pale_scope(skin.light);
        let _edge = c.clip_scope(x, y, w, h);
        self.lights(c);
    }
    fn tab_marks(&self) -> [Option<MarkKey>; LIGHTS] {
        let mut marks = [None; LIGHTS];
        for (dst, item) in marks.iter_mut().zip(&self.items) {
            *dst = Some(self.mark_key(item));
        }
        marks
    }
    pub fn draw(&self, c: &Canvas, skin: Palette, hue: u32) {
        if self.reveal.x <= 0. {
            return;
        }
        let (x, y, w, h, _) = self.shape();
        let g = self.grow.x.clamp(0., 1.);
        // The tab hands over to the panel, and one of the two is always in
        // view.
        let ease = |q: f32| {
            let q = q.clamp(0., 1.);
            q * q * (3. - 2. * q)
        };
        let (marks, list) = (ease(1. - g / 0.45), ease(g / 0.6));
        c.fade(self.reveal.x, || {
            self.draw_body(c, skin);
            let _ink = c.pale_scope(skin.light);
            self.draw_grab(c);
            let _edge = c.clip_scope(x, y, w, h);
            c.fade(marks, || self.lights(c));
            c.fade(list, || self.list(c, skin, hue));
            self.carry(c)
        })
    }
    /// How many marks travel between the tab and their own rows, while the
    /// panel is on its way. The rest fade with what they stand in.
    fn carried(&self) -> usize {
        let on_the_way = self.grow.x > 0. && self.grow.x < 1.;
        if !on_the_way || self.view != SideView::Live || self.offset > 0 {
            return 0;
        }
        self.items.len().min(LIGHTS).min(self.limit)
    }
    /// The travelling marks: each leaves its place in the tab for its row,
    /// and grows to the size it has there.
    fn carry(&self, c: &Canvas) {
        let count = self.carried();
        if count == 0 {
            return;
        }
        let g = self.grow.x.clamp(0., 1.);
        let t = g * g * (3. - 2. * g);
        let (from, top) = self.stack();
        let row = if self.right {
            self.width() - self.panel + ICON
        } else {
            ICON
        };
        let size = mix(MARK, 24., t);
        for (i, item) in self.items.iter().take(count).enumerate() {
            let x = mix(from, row, t) - size / 2.;
            let start = top + PITCH * i as f32 + MARK / 2.;
            let y = mix(start, self.row_top(i) + 24., t) - size / 2.;
            self.mark(c, item, x, y, size, false)
        }
    }
    /// Where the marks stand in the closed tab: the middle of their column,
    /// and the top of the first.
    fn stack(&self) -> (f32, f32) {
        let half = self.tab_width() / 2. - (1. - self.reveal.x) * (RAIL + 10.);
        let x = if self.right {
            self.width() - half
        } else {
            half
        };
        (x, (H - self.stack_height()) / 2.)
    }
    fn stack_height(&self) -> f32 {
        let count = self.items.len().clamp(1, LIGHTS) as f32;
        let more = if self.more() > 0 { 13. } else { 0. };
        MARK + PITCH * (count - 1.) + more
    }
    /// The closed tab: one mark a thing at work, or a quiet grip.
    fn lights(&self, c: &Canvas) {
        let (x, top) = self.stack();
        let count = self.items.len().min(LIGHTS);
        if count == 0 {
            return c.fill(x - 1.5, H / 2. - 9., 3., 18., 1.5, WHITE, 0.3);
        }
        let (more, stack) = (self.more(), self.stack_height());
        if self.dither > 0. {
            // Dither style: light dissolves up from the foot of the rail, in
            // the ink of whatever leads the list. What waits comes first.
            let lead = self.items[0].tone;
            let ink = lead.ink(c.is_pale(), self.tint);
            let (_, sy, _, sh, _) = self.shape();
            let w = self.tab_width();
            c.dither_fade(
                x - w / 2. + 2.,
                sy + sh - 13.,
                w - 4.,
                11.,
                ink,
                self.dither.min(1.) * 0.8,
            )
        }
        let rows = self.items.iter().take(count).enumerate();
        for (i, item) in rows.skip(self.carried()) {
            self.mark(c, item, x - MARK / 2., top + PITCH * i as f32, MARK, false)
        }
        if more > 0 {
            let n = more.min(99);
            let mut buf = *b"+00";
            let text = if n >= 10 {
                buf[1] = b'0' + (n / 10) as u8;
                buf[2] = b'0' + (n % 10) as u8;
                std::str::from_utf8(&buf).unwrap()
            } else {
                buf[1] = b'0' + n as u8;
                std::str::from_utf8(&buf[..2]).unwrap()
            };
            c.text_center(text, x - 13., top + stack - 4.5, 26., 9.5, 1, LIGHT)
        }
    }
    /// Expanded panel with its view selector, current page and footer.
    fn list(&self, c: &Canvas, skin: Palette, hue: u32) {
        // Rows keep their size while the body opens over them, and come the
        // last few points out of the edge with it.
        let short = 14. * (1. - self.grow.x.clamp(0., 1.));
        let x = if self.right {
            self.width() - self.panel + short
        } else {
            -short
        };
        let top = self.panel_top();
        let dim = skin.secondary_ink();
        let pale = c.is_pale();
        // What needs the owner leads the heading, in the ink it has in its
        // row. Only active work and timers count as "at work"; completed or
        // failed sessions report their actual state.
        let waiting = self
            .items
            .iter()
            .filter(|i| i.tone == Tone::Waiting)
            .count();
        let working = self
            .items
            .iter()
            .filter(|i| matches!(i.tone, Tone::Working | Tone::Timer))
            .count();
        let failed = self.items.iter().filter(|i| i.tone == Tone::Failed).count();
        let done = self.items.iter().filter(|i| i.tone == Tone::Done).count();
        let mut head_buf = [0u8; 32];
        fn format_head<'a>(count: usize, suffix: &str, buf: &'a mut [u8; 32]) -> &'a str {
            use std::io::Write;
            let mut out = &mut buf[..];
            let _ = write!(out, "{count} {suffix}");
            let len = 32 - out.len();
            std::str::from_utf8(&buf[..len]).unwrap_or("")
        }
        let (heading, ink) = if self.view != SideView::Live {
            (self.page_heading(), WHITE)
        } else if waiting == 1 {
            ("1 needs you", Tone::Waiting.ink(pale, dim))
        } else if waiting > 1 {
            (
                format_head(waiting, "need you", &mut head_buf),
                Tone::Waiting.ink(pale, dim),
            )
        } else if working > 0 {
            (format_head(working, "at work", &mut head_buf), dim)
        } else if failed > 0 {
            (
                format_head(failed, "failed", &mut head_buf),
                Tone::Failed.ink(pale, dim),
            )
        } else if done > 0 {
            (
                format_head(done, "finished", &mut head_buf),
                Tone::Done.ink(pale, dim),
            )
        } else {
            (self.page_heading(), WHITE)
        };
        let (label, pin) = if self.right {
            (42., 10.)
        } else {
            (INSET, self.panel - 36.)
        };
        let room = self.panel - 42. - INSET;
        c.text(heading, x + label, top + 20.5, room, 13., 1, ink);
        // Pinned, the pin stands lit in the accent. It dips as it is pressed.
        let over = self.over == Some(Hit::Pin);
        let s = self.give(Hit::Pin);
        c.stretch(x + pin + 13., top + 20., s, s, || {
            let (l, t, r) = (x + pin, top + 7., c.pill(26.));
            if self.pinned {
                c.fill(l, t, 26., 26., r, hue, if over { 0.34 } else { 0.24 });
                c.ring(l, t, 26., 26., r, hue, 0.45, c.px)
            } else if over {
                c.fill(l, t, 26., 26., r, WHITE, 0.09)
            }
            let ink = if self.pinned || over { WHITE } else { dim };
            c.glyph(Glyph::Pin, l + 6., t + 6., 14., ink)
        });
        self.draw_tabs(c, skin, hue, x, top);
        c.fade(self.glow.x, || {
            let h = match self.over {
                Some(Hit::Foot) => FOOT - 5.,
                Some(Hit::Row(i)) => self.row_height(i.saturating_sub(self.offset)) - 2.,
                _ => ROW - 2.,
            };
            let (w, y) = (self.panel - 12., self.lit.x + 1.);
            let r = c.pill(ROW - 2.).min(12.);
            let s = self.over.map_or(1., |k| self.give(k));
            c.stretch(x + 6. + w / 2., y + h / 2., s, s, || {
                c.selection(x + 6., y, w, h, r, hue, skin);
                if s < 1. && !pale {
                    c.fill(x + 6., y, w, h, r, WHITE, 0.05)
                }
            })
        });
        c.fade(self.page_in.x, || {
            if self.count() == 0 {
                return self.draw_empty(c, skin, hue, x, top);
            }
            if self.view != SideView::Live {
                return self.draw_links(c, skin, x, top);
            }
            for (i, item) in self
                .items
                .iter()
                .skip(self.offset)
                .take(self.limit)
                .enumerate()
            {
                let y = top + HEAD + ROW * i as f32;
                let over = self.over == Some(Hit::Row(i + self.offset));
                let timer = item.tone == Tone::Timer;
                let ink = item.tone.ink(pale, dim);
                // A row that waits or has failed carries a little of its heat,
                // as it does in the Notch. The quiet style leaves it out.
                if matches!(item.tone, Tone::Waiting | Tone::Failed) && !self.quiet {
                    c.clip(x, y, 70., ROW, || {
                        c.glow(x + 26., y + 24., 36., 26., ink, 0.05);
                    });
                    if self.dither > 0. && item.tone == Tone::Waiting {
                        // Dither style: a still ridge along the base of the row.
                        c.halftone(
                            x + TEXT,
                            y + ROW - 6.,
                            self.panel - TEXT - INSET,
                            5.,
                            ink,
                            self.dither.min(1.) * 0.55,
                        )
                    }
                }
                // The state leads the row, as large as it stands in the Notch,
                // and comes forward a little under the pointer.
                let lift = if over { self.glow.x } else { 0. };
                let size = 24. + 2. * lift;
                let (l, t) = (x + ICON - size / 2., y + 24. - size / 2.);
                if i >= self.carried() {
                    self.mark(c, item, l, t, size, timer && over)
                }
                // On the light sheet a lit row is too deep for a coloured
                // word. Its mark still carries the colour.
                let ink = if over && pale { WHITE } else { ink };
                let mut rem_buf = [0u8; 16];
                let (word, colour) = match item.target {
                    Target::Timer(..) if over => ("Stop", ink),
                    Target::Timer(_, due, _) => (
                        remaining_str(due.saturating_sub(self.now_ms), &mut rem_buf),
                        WHITE,
                    ),
                    Target::Agent(_) => (item.tone.word(), ink),
                    Target::Research => ("", ink),
                };
                // A countdown reads beside its name. An agent's state is named
                // under its title, which keeps the whole line.
                let room = c.measure(word, 11.5, 1) + 10.;
                let (beside, under) = if timer { (room, 0.) } else { (0., room) };
                let line = if timer { y + 16. } else { y + 32.5 };
                let (left, wide) = (x + TEXT, self.panel - TEXT - INSET);
                c.text(&item.title, left, y + 16., wide - beside, 13., 1, WHITE);
                c.text_right(word, left, line, wide, 11.5, 1, colour);
                // Under the title, the app the agent runs in and where it works.
                let detail = match item.brand {
                    Some(brand) => {
                        c.brand(brand, left, y + 26., 13.);
                        left + 18.
                    }
                    None => left,
                };
                if item.target == Target::Research {
                    self.draw_progress(c, left, y + 41.5, wide, hue)
                }
                c.text(
                    &item.detail,
                    detail,
                    y + 32.5,
                    left + wide - detail - under,
                    11.5,
                    0,
                    dim,
                )
            }
        });
        let foot = top + self.panel_height() - FOOT;
        if self.dither > 0. {
            // Dither style: a low ridge rests on the foot's rule, and takes
            // the accent while the pointer is on the way to Agents.
            let on = if self.over == Some(Hit::Foot) {
                self.glow.x
            } else {
                0.
            };
            let strength = self.dither.min(1.);
            c.halftone(
                x + INSET,
                foot - 6.,
                self.panel - 2. * INSET,
                6.,
                WHITE,
                strength * 0.3 * (1. - on),
            );
            c.halftone(
                x + 16.,
                foot - 6.,
                self.panel - 32.,
                6.,
                hue,
                strength * 0.7 * on,
            )
        }
        c.linear(
            x + 16.,
            c.snap(foot),
            self.panel - 32.,
            c.px,
            0.,
            true,
            &[(0., WHITE, 0.03), (0.5, WHITE, 0.16), (1., WHITE, 0.03)],
        );
        self.draw_footer(c, skin, hue, x, foot);
    }
    /// How much of its size a control keeps while it is pressed.
    fn give(&self, k: Hit) -> f32 {
        if self.pressed == Some(k) && self.over == Some(k) && !self.still {
            0.965
        } else {
            1.
        }
    }
    /// The research's own steps: the pages it has found, then the report. A
    /// part is lit once it is real, and the one in hand is half lit.
    fn draw_progress(&self, c: &Canvas, x: f32, y: f32, w: f32, hue: u32) {
        use voice::research::Step;
        let parts = match self.step {
            None => [0.35, 0., 0.],
            Some(Step::Found(_)) => [1., 0.35, 0.],
            Some(Step::Writing) => [1., 1., 0.35],
        };
        let part = (w - 8.) / 3.;
        for (i, lit) in parts.into_iter().enumerate() {
            let left = x + (part + 4.) * i as f32;
            c.fill(left, y, part, 2., 1., WHITE, 0.14);
            c.fill(left, y, part, 2., 1., hue, lit)
        }
    }
}
/// The Notch's material, thick enough for the small words here over any
/// desktop.
fn reading(notch: Palette) -> Palette {
    island::paper::reading(notch.reading_surface(), DIM)
}
/// The row of a research running in the background: its question, and what
/// it is doing now.
fn research_item(question: &str, step: Option<voice::research::Step>) -> Item {
    use voice::research::Step;
    Item {
        tone: Tone::Working,
        title: question.split_whitespace().collect::<Vec<_>>().join(" "),
        detail: match step {
            None => "Research · Searching".into(),
            Some(Step::Found(1)) => "Research · 1 page found".into(),
            Some(Step::Found(n)) => format!("Research · {n} pages found"),
            Some(Step::Writing) => "Research · Writing the report".into(),
        },
        brand: None,
        target: Target::Research,
    }
}
/// The rows for the sessions and timers at work: what needs the owner
/// first, then failures, work in hand, and what has finished.
pub fn items(sessions: &[AgentSession], timers: &[notebook::Entry], now_ms: u64) -> Vec<Item> {
    let rank = |s: Status| match s {
        Status::Waiting => 0,
        Status::Error => 1,
        Status::Working => 2,
        Status::Completed => 3,
    };
    let mut rows: Vec<_> = sessions.iter().enumerate().collect();
    rows.sort_by_key(|(_, s)| rank(s.state));
    let mut items: Vec<Item> = rows
        .into_iter()
        .map(|(i, s)| {
            let subagent_only = matches!(s.main_state, Some(Status::Completed | Status::Error))
                && s.active_children() > 0;
            let source = if subagent_only {
                let n = s.active_children();
                if n == 1 {
                    "Sub-agent".to_owned()
                } else {
                    format!("{n} sub-agents")
                }
            } else {
                s.provider_label().to_owned()
            };
            Item {
                tone: match s.state {
                    Status::Waiting => Tone::Waiting,
                    Status::Error => Tone::Failed,
                    Status::Working => Tone::Working,
                    Status::Completed => Tone::Done,
                },
                title: if s.title.is_empty() {
                    s.project_name().to_owned()
                } else {
                    s.title.clone()
                },
                detail: if s.title.is_empty() {
                    source
                } else {
                    format!("{source} · {}", s.project_name())
                },
                brand: Some(if s.host == AgentHost::T3Code {
                    Brand::T3Code
                } else {
                    s.harness.into()
                }),
                target: Target::Agent(i),
            }
        })
        .collect();
    items.extend(
        timers
            .iter()
            .filter(|n| !n.done && n.timer_ms > 0 && n.due > now_ms)
            .map(|n| Item {
                tone: Tone::Timer,
                title: if n.body.trim().is_empty() {
                    "Timer".to_owned()
                } else {
                    n.body.clone()
                },
                detail: format!("{} countdown", remaining(n.timer_ms)),
                brand: None,
                target: Target::Timer(n.id, n.due, n.timer_ms),
            }),
    );
    items
}
/// Keep a single logical layout for the plate, marks, glass and hit regions.
/// Apply the requested size before fitting the expanded window to the display.
fn placement(mut m: Monitor, size: NotchScale, right: bool, place: f32, width: f32) -> (RECT, f32) {
    m.scale *= size.factor();
    let m = App::fitted(m, width, H);
    let w = (width * m.scale).round() as i32;
    let h = (H * m.scale).round() as i32;
    let left = if right {
        m.screen.right - w
    } else {
        m.screen.left
    };
    let span = (m.work.bottom - m.work.top - h).max(0) as f32;
    let top = m.work.top + (span * place).round() as i32;
    (
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        },
        m.scale,
    )
}
impl App {
    /// The display the Side Notch hangs on: the main one.
    fn side_screen(&self) -> Option<usize> {
        self.screens.iter().position(|s| s.connected && s.primary)
    }
    pub fn place_side(&mut self) {
        let Some(s) = self.side_screen() else {
            return;
        };
        (self.side.bounds, self.side.scale) = placement(
            self.screens[s].monitor(),
            self.bar.prefs.side_notch_scale,
            self.side_notch.right,
            self.side_notch.place,
            self.side_notch.width(),
        );
    }
    /// Take the Side Notch's settings, and its place unless it is in hand.
    pub fn style_side(&mut self) {
        let p = &self.bar.prefs;
        let n = &mut self.side_notch;
        n.panel = p.side_notch_width as f32;
        n.limit = p.side_notch_rows as usize;
        if n.home != p.side_notch_view || !n.open {
            n.home = p.side_notch_view;
            n.view = n.home;
            n.offset = 0;
        }
        if !p.side_notch_hover {
            self.side_open_at = None;
        }
        if !p.side_notch {
            n.pinned = false;
            n.open = false;
        }
        let hue = if let Some(theme) = self.theme {
            theme.highlight
        } else if self.palettes[NOTCH].light {
            p.accent_on(SurfaceId::Notch)
        } else {
            p.accent.ramp().live
        };
        n.right = p.side_notch_edge == SideEdge::Right;
        // Leave a grip for saved items when both live sources are off.
        n.always = p.side_notch_show == SideShow::Always
            || !(p.monitor_agents && p.side_notch_agents || p.side_notch_timers);
        n.calm = p.balanced_motion;
        n.signal = SignalStyle::from_prefs(p, hue);
        n.micro = p.icon_micro_animations && p.fades;
        n.quiet = p.agent_attention_style == AgentAttentionStyle::Quiet;
        n.dither = p.dither();
        n.tint = hue;
        if n.drag.is_none() {
            n.place = p.side_notch_place
        }
        self.place_side();
        self.sync_side();
        self.refresh_side_page();
    }
    /// List what is at work now, and whether the Side Notch may show.
    pub fn sync_side(&mut self) {
        let p = &self.bar.prefs;
        let on = self.bar.writable && p.side_notch;
        let away = !on
            || self
                .side_screen()
                .is_none_or(|s| self.screens[s].fullscreen);
        let now_ms = artifacts::now_ms();
        let research = self.research.running().map(|(question, _)| question);
        if research.is_none() {
            self.side_notch.step = None
        }
        let research = research.map(|q| research_item(q, self.side_notch.step));
        let mut items = if on {
            items(
                if p.monitor_agents && p.side_notch_agents {
                    &self.agents.rows
                } else {
                    &[]
                },
                if p.side_notch_timers {
                    &self.notebook.entries
                } else {
                    &[]
                },
                now_ms,
            )
        } else {
            Vec::new()
        };
        if let Some(row) = research.filter(|_| on) {
            // Among the work in hand, after what needs the owner.
            let urgent = |i: &Item| matches!(i.tone, Tone::Waiting | Tone::Failed);
            let at = items.iter().take_while(|i| urgent(i)).count();
            items.insert(at, row)
        }
        let n = &mut self.side_notch;
        if n.away != away || n.items != items {
            n.away = away;
            n.items = items;
            n.clamp_page();
            if matches!(n.over, Some(Hit::Row(_))) {
                n.over = None
            }
            n.pressed = None;
            self.side.dirty = true
        }
        self.side_timers = self.timer_mark()
    }
    /// A number that changes when a countdown starts, ends or is put away.
    fn timer_mark(&self) -> u64 {
        self.notebook.timer_mark()
    }
    /// What the Side Notch owes this pass of the loop: its list, the hover
    /// that opens it, the wait that closes it, and its slow lights.
    pub fn side_tick(&mut self, t: f64) {
        if !self.bar.writable || (!self.bar.prefs.side_notch && self.side_notch.gone()) {
            return;
        }
        let away = !self.bar.prefs.side_notch
            || self
                .side_screen()
                .is_none_or(|s| self.screens[s].fullscreen);
        if self.side_timers != self.timer_mark() || away != self.side_notch.away {
            self.sync_side()
        }
        if self.side_notch.open
            && self.side_notch.view == SideView::Notes
            && self.side_notch.notes_revision != self.notebook.revision
        {
            self.refresh_side_page();
        }
        if self.side_open_at.is_some_and(|at| at <= t) {
            self.side_open_at = None;
            if self.side_notch.wanted() {
                self.open_side_page(self.side_notch.home);
            }
        }
        if self.side_close_at.is_some_and(|at| at <= t) {
            self.side_close_at = None;
            if !self.side_notch.pinned && !self.keyed(access::Place::Side) {
                self.side_notch.open = false;
                self.side.dirty = true
            }
        }
        if self.side.shown {
            let due = self.side_step();
            if due.is_some_and(|step| t - self.side_painted >= step) {
                self.side.dirty = true
            }
        }
    }
    /// Seconds between paints while nothing but a light or a countdown
    /// changes: the light steps, and a countdown turns once a second.
    fn side_step(&self) -> Option<f64> {
        if self.side_notch.pulsing() && !self.reduce {
            Some(1. / self.bar.prefs.light_steps())
        } else if self.side_notch.counting() {
            Some(1.)
        } else {
            None
        }
    }
    /// The loop may sleep no longer than the Side Notch's next step.
    pub fn side_timeout(&self, timeout: f64, now: f64) -> f64 {
        match self.side_step().filter(|_| self.side.shown) {
            Some(step) => timeout.min((self.side_painted + step - now).max(0.)),
            None => timeout,
        }
    }
    pub fn paint_side(&mut self, t: f64) -> Result<()> {
        self.side.dirty = false;
        let dt = ((t - self.side_painted) as f32).clamp(0., 0.25);
        self.side_painted = t;
        // The light breathes by the clock. A spring never plays the idle
        // wait before its first frame: that frame is one frame long.
        let still = self.reduce || !self.bar.prefs.fades;
        self.side_notch.breathe(dt, still);
        let step = if self.side.motion { 0.05 } else { 1. / 60. };
        let moving = self.side_notch.update(
            dt.min(step) * self.bar.prefs.animation_speed.factor(),
            still,
        );
        let shut = self.side_notch.grow.x == 0. && self.side_notch.rise.x == 0.;
        if !self.side_notch.open && shut {
            self.side_notch.links.clear();
            self.side_notch.top = None;
        }
        self.side.motion = moving;
        let chrome = (self.side.hwnd(), self.side.bounds, self.side.scale);
        if self.side_notch.gone() {
            self.side_overlay = None;
            if self.side.shown {
                self.side.hide();
                self.set_glass(NOTCH, chrome, None, 0.)
            }
            return Ok(());
        }
        if !self.side.shown {
            self.place_side()
        }
        let (hwnd, b, scale) = (self.side.hwnd(), self.side.bounds, self.side.scale);
        let skin = reading(self.palettes[NOTCH]);
        let hue = self.side_notch.tint;
        self.side_notch.now_ms = artifacts::now_ms();
        let side = &self.side_notch;
        let keys = self.access.keys.as_ref();
        let ring = keys.and_then(|k| k.ring(access::Place::Side, (b, scale), None));
        if !moving && ring.is_none() && side.tab_overlay_ready() {
            let key = OverlayKey {
                base: BaseKey {
                    bounds: b,
                    scale: scale.to_bits(),
                    skin,
                    backdrop: self.backdrops[NOTCH],
                    glass: self.palettes[NOTCH].glass && !self.glass_failed,
                    right: side.right,
                    count: side.items.len().min(LIGHTS),
                    plate: {
                        let (x, y, w, h, r) = side.shape();
                        [x, y, w, h, r].map(f32::to_bits)
                    },
                    corners: render::corners(),
                },
                style: side.signal,
                quiet: side.quiet,
                dither: side.dither.to_bits(),
                tint: side.tint,
                marks: side.tab_marks(),
                more: side.more(),
            };
            if self.side.shown
                && self.side_overlay == Some(key)
                && self.side.cache.as_ref().is_some_and(Cache::has_overlay)
            {
                return Ok(());
            }
            if self.side.shown && self.side_overlay.is_some_and(|prev| prev.base == key.base) {
                if let Some(dirty) = self.renderer.patch_cycle(
                    &mut self.side.cache,
                    b,
                    scale,
                    side.signal.animated.then_some(key),
                    |c| side.draw_tab_overlay(c, skin),
                )? {
                    self.side
                        .cache
                        .as_ref()
                        .unwrap()
                        .submit_dirty(hwnd, b, 255, Some(dirty))?;
                    self.side_overlay = Some(key);
                    return Ok(());
                }
            }
            self.renderer.frame_with_overlay(
                &mut self.side.cache,
                b,
                scale,
                side.tab_patch(),
                |c| side.draw_tab_base(c, skin),
                |c| side.draw_tab_overlay(c, skin),
            )?;
            self.side_overlay = Some(key);
        } else {
            self.side_overlay = None;
            self.renderer.frame(&mut self.side.cache, b, scale, |c| {
                side.draw(c, skin, hue);
                if let Some(ring) = ring {
                    let (x, y, w, h, _) = side.shape();
                    let within = access::Ring { x, y, w, h };
                    access::draw_ring(c, skin, hue, ring, Some(within))
                }
            })?;
        }
        let (x, y, w, h, _) = side.shape();
        native::update_hit(hwnd, b, scale, native::Region::Side { x, y, w, h });
        self.side.cache.as_ref().unwrap().submit(hwnd, b, 255)?;
        if !self.side.shown {
            backdrop(hwnd, false, false);
            self.side.show_quiet()
        }
        let (outline, opacity) = (side.outline(), side.reveal.x);
        self.set_glass(NOTCH, (hwnd, b, scale), Some(outline), opacity);
        Ok(())
    }
    /// The pointer on the Side Notch: `x` and `y` in its own units.
    pub fn side_mouse(&mut self, id: u32, x: f32, y: f32) -> Result<bool> {
        let leave = id == native::LEAVE;
        let mut point = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut point);
        }
        let hit = if leave {
            None
        } else {
            self.side_notch.hit(x, y)
        };
        let n = &mut self.side_notch;
        let mut dirty = n.over != hit || id != WM_MOUSEMOVE;
        n.over = hit;
        if let Some((from, place, dragged)) = &mut n.drag {
            // Past a few pixels the tab is being moved along its edge.
            if id == WM_MOUSEMOVE && (*dragged || (point.y - *from).abs() > 5) {
                *dragged = true;
                let span = self
                    .screens
                    .iter()
                    .find(|s| s.connected && s.primary)
                    .map_or(1, |s| s.work.bottom - s.work.top)
                    - (self.side.bounds.bottom - self.side.bounds.top);
                n.place = (*place + (point.y - *from) as f32 / span.max(1) as f32).clamp(0., 1.);
                self.side_open_at = None;
                self.place_side();
                self.side.dirty = true;
                return Ok(true);
            }
        }
        let n = &mut self.side_notch;
        if hit.is_some() {
            self.side_close_at = None;
            if self.bar.prefs.side_notch_hover
                && !n.open
                && n.drag.is_none()
                && self.side_open_at.is_none()
            {
                self.side_open_at = Some(now() + 0.24)
            }
        } else if n.drag.is_none() {
            self.side_open_at = None;
            if n.open && !n.pinned && self.side_close_at.is_none() {
                self.side_close_at = Some(now() + 0.45)
            }
        }
        if id == WM_LBUTTONDOWN {
            n.pressed = hit;
            if hit == Some(Hit::Tab) {
                n.drag = Some((point.y, n.place, false))
            }
        }
        if id == WM_LBUTTONUP {
            let pressed = n.pressed.take();
            if let Some((_, _, true)) = n.drag.take() {
                let place = n.place;
                self.side.dirty = true;
                self.patch_settings(serde_json::json!({ "side_notch_place": place }))?;
                return Ok(false);
            }
            if let Some(hit) = pressed.filter(|_| pressed == hit) {
                dirty = true;
                self.side_open_at = None;
                self.side_press(hit)?
            }
        }
        self.side.dirty |= dirty;
        Ok(hit.is_some() && hit != Some(Hit::Panel))
    }
    /// Do what a target of the Side Notch does, from the pointer, the keys
    /// or a screen reader.
    pub fn side_press(&mut self, hit: Hit) -> Result<()> {
        let n = &mut self.side_notch;
        self.side.dirty = true;
        match hit {
            Hit::Tab => {
                if n.open {
                    n.open = false;
                    n.pinned = false
                } else {
                    let home = n.home;
                    self.open_side_page(home)
                }
            }
            Hit::View(view) => self.open_side_page(view),
            Hit::Previous | Hit::Next => n.page_by(hit == Hit::Next),
            Hit::Pin => n.pinned = !n.pinned,
            Hit::Act => {
                let view = n.view;
                n.open = n.pinned;
                self.side_action(view)?
            }
            Hit::Row(i) if n.view == SideView::Live => self.side_row(i),
            Hit::Row(i) => {
                if let Some(link) = n.links.get(i) {
                    let target = link.destination;
                    self.follow_side_link(target)?
                }
            }
            Hit::Foot => {
                let (_, tab) = n.footer();
                self.follow_side_link(Destination::Page(tab, None))?
            }
            Hit::Panel => {}
        }
        Ok(())
    }
    /// Open the Side Notch on its first view, for the keyboard.
    pub fn open_side(&mut self) {
        self.open_side_page(self.side_notch.home)
    }
    fn side_row(&mut self, i: usize) {
        match self.side_notch.items.get(i).map(|item| item.target.clone()) {
            Some(Target::Agent(k)) => {
                self.side_notch.open = self.side_notch.pinned;
                self.agent_action(k, None)
            }
            Some(Target::Timer(id, ..)) => {
                if self.notebook.stop_timer(id) {
                    self.ui.dirty = true;
                    self.mark_notches()
                }
                self.sync_side()
            }
            // The report lands in Ask history, beside the ones before it.
            Some(Target::Research) => {
                let _ = self.follow_side_link(Destination::Page(answers::PAGE, None));
            }
            None => {}
        }
    }
    /// The one thing an empty view offers to do.
    fn side_action(&mut self, view: SideView) -> Result<()> {
        match view {
            SideView::Live => self.open_dispatch(self.bar.prefs.default_agent_harness),
            SideView::Ask => {
                self.toggle_voice_click(voice::pipeline::Mode::Ask { web_search: false });
                Ok(())
            }
            SideView::Notes => self.follow_side_link(Destination::Page(10, None)),
            SideView::Tools => self.open(false),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A tab that has been showing this many agents at work for a while.
    fn working(count: usize) -> Side {
        let mut side = Side {
            items: (0..count)
                .map(|i| Item {
                    tone: Tone::Working,
                    title: format!("Session {i}"),
                    detail: String::new(),
                    brand: Some(Brand::Claude),
                    target: Target::Agent(i),
                })
                .collect(),
            away: false,
            reveal: Spring::new(1.),
            signal: SignalStyle::from_prefs(&Preferences::default(), VIOLET),
            ..Default::default()
        };
        side.wide = Spring::new(if count > 0 { 1. } else { 0. });
        side.tall = Spring::new(side.tab_height());
        side
    }
    #[test]
    fn side_sizes_fit_both_edges_at_display_dpi() {
        use NotchScale::*;
        let screen = RECT {
            left: -1440,
            top: -50,
            right: 0,
            bottom: 1150,
        };
        let mut m = Monitor {
            screen,
            work: RECT { top: -10, ..screen },
            scale: 1.5,
        };
        for size in [Small, Compact, Balanced, Expansive, Large, Wide] {
            for right in [false, true] {
                for place in [0., 0.5, 1.] {
                    let (r, k) = placement(m, size, right, place, W);
                    assert_eq!(k, m.scale * size.factor());
                    assert_eq!(r.right - r.left, (W * k).round() as i32);
                    assert_eq!(r.bottom - r.top, (H * k).round() as i32);
                    assert!(if right {
                        r.right == screen.right
                    } else {
                        r.left == screen.left
                    });
                    let travel = m.work.bottom - m.work.top - (r.bottom - r.top);
                    assert_eq!(r.top - m.work.top, (travel as f32 * place).round() as i32);
                }
            }
        }
        m.work.bottom = m.work.top + 420;
        let (r, k) = placement(m, Wide, true, 1., W);
        assert_eq!((r.top, r.bottom), (m.work.top, m.work.bottom));
        assert_eq!(k, 420. / H);
        for right in [true, false] {
            for size in [ExtraLarge, Max] {
                let width = W + 396. - PANEL;
                let (r, k) = placement(m, size, right, 0., width);
                assert_eq!((r.top, r.bottom), (m.work.top, m.work.bottom));
                assert_eq!(r.right - r.left, (width * k).round() as i32);
                assert!(r.left >= screen.left && r.right <= screen.right);
            }
        }
    }
    #[test]
    fn all_views_and_pages_are_reachable_on_both_edges() {
        for right in [true, false] {
            let mut n = working(7);
            n.right = right;
            n.open = true;
            n.panel = 396.;
            n.limit = 2;
            n.view = SideView::Tools;
            n.links = views::preview(n.view);
            n.update(0.1, true);
            assert!(!n.pulsing());
            let (x, y, w, h, _) = n.shape();
            for (i, view) in SideView::ALL.iter().enumerate() {
                assert_eq!(
                    n.hit(x + 8. + (i as f32 + 0.5) * (w - 16.) / 4., y + 53.),
                    Some(Hit::View(*view))
                );
            }
            assert_eq!(n.hit(x + w - 20., y + h - 20.), Some(Hit::Next));
            assert_eq!(n.hit(x + w - 50., y + h - 20.), Some(Hit::Previous));
            for _ in 0..4 {
                n.page_by(true);
            }
            assert_eq!(n.hit(x + 55., y + HEAD + 20.), Some(Hit::Row(4)));
            n.page_by(false);
            assert_eq!(
                n.links[n.offset].destination,
                Destination::Page(10, Some(0))
            );
            n.links.clear();
            n.clamp_page();
            assert_eq!(n.offset, 0);
            // An empty view offers its one action, where it is drawn.
            assert_eq!(n.hit(x + 55., n.row_top(0) + 20.), Some(Hit::Panel));
            n.top = None;
            let (_, y, _, _, _) = n.shape();
            let (l, t, w, h) = n.act_bounds();
            for (dx, dy) in [(1., 1.), (w - 1., h - 1.)] {
                assert_eq!(n.hit(x + l + dx, y + t + dy), Some(Hit::Act))
            }
            assert_eq!(n.hit(x + l - 2., y + t + 2.), Some(Hit::Panel));
        }
    }
    #[test]
    fn reply_previews_fit_the_panel_and_match_pointer_targets() {
        for limit in 2..=ROWS {
            let mut n = working(0);
            n.open = true;
            n.limit = limit;
            n.view = SideView::Ask;
            n.links = views::preview(n.view);
            n.update(0.1, true);
            assert!(n.panel_height() <= H - 30.);
            assert!(n.row_height(0) > ROW);
            for i in 0..n.rows() {
                let y = n.row_top(i) + n.row_height(i) - 1.;
                assert_eq!(n.hit(70., y), Some(Hit::Row(i)));
            }
        }
    }
    #[test]
    fn the_tab_and_the_panel_both_grow_out_of_the_edge() {
        let mut n = working(2);
        let (x, y, w, h, _) = n.shape();
        let tall = MARK + PITCH + 18.;
        assert!(x == 0. && w == RAIL && h == tall && y == (H - tall) / 2.);
        assert_eq!(n.hit(6., H / 2.), Some(Hit::Tab));
        assert_eq!(n.hit(RAIL + 2., H / 2.), None);
        // With nothing at work it is a slim grip.
        let idle = working(0);
        let (x, _, w, h, _) = idle.shape();
        assert!(x + w == TAB && h == 48.);
        n.right = true;
        let (x, _, w, _, _) = n.shape();
        assert!(x == W - RAIL && x + w == W);
        assert_eq!(n.hit(W - 6., H / 2.), Some(Hit::Tab));
        n.open = true;
        while n.update(1. / 120., false) {}
        let (x, y, w, h, _) = n.shape();
        assert_eq!((x, w, h), (W - PANEL, PANEL, HEAD + 2. * ROW + FOOT));
        assert_eq!(n.hit(x + 60., y + HEAD + 10.), Some(Hit::Row(0)));
        assert_eq!(n.hit(x + 60., y + HEAD + ROW + 10.), Some(Hit::Row(1)));
        assert_eq!(n.hit(x + 20., y + 20.), Some(Hit::Pin));
        assert_eq!(n.hit(x + 60., y + h - 10.), Some(Hit::Foot));
        n.right = false;
        let (x, y, _, _, _) = n.shape();
        assert_eq!(x, 0.);
        assert_eq!(n.hit(x + PANEL - 20., y + 20.), Some(Hit::Pin));
        assert_eq!(n.hit(x + 60., y + 20.), Some(Hit::Panel));
    }
    #[test]
    fn it_is_pulled_out_of_its_tab_with_something_always_in_it() {
        let (r, _) = headless(16, 16).unwrap();
        let skin = Palette::of(Look::default(), true).reading_surface();
        for right in [false, true] {
            let mut n = working(3);
            n.right = right;
            for open in [true, false] {
                n.open = open;
                let mut led = false;
                loop {
                    let on = n.update(1. / 60., false);
                    // The width leads out, and the height leads back in.
                    led |= if open {
                        n.grow.x > n.rise.x + 0.05
                    } else {
                        n.rise.x < n.grow.x - 0.05
                    };
                    let image = r.snapshot(W, H, 1., |c| n.draw(c, skin, VIOLET)).unwrap();
                    let lit = image.pixels.as_chunks::<4>().0;
                    // Marks or words are far brighter than the body.
                    assert!(
                        lit.iter().any(|p| p[..3].iter().any(|&v| v > 120)),
                        "blank at {} right={right} open={open}",
                        n.grow.x
                    );
                    if !on {
                        break;
                    }
                }
                assert!(led, "right={right} open={open}");
            }
            // Reduced motion seats it at once.
            n.open = true;
            n.update(1. / 60., true);
            assert!(n.settled() && n.grow.x == 1. && n.rise.x == 1.);
        }
    }
    #[test]
    fn every_state_reads_on_every_material() {
        use render::accent::contrast;
        for &material in Material::ALL {
            let look = Look {
                material,
                ..Default::default()
            };
            for behind in [true, false] {
                let skin = reading(Palette::of(look, behind));
                let under = island::paper::ground(skin);
                for tone in [
                    Tone::Working,
                    Tone::Waiting,
                    Tone::Failed,
                    Tone::Done,
                    Tone::Timer,
                ] {
                    let ink = tone.ink(skin.light, skin.secondary_ink());
                    let ink = if skin.light { render::flip(ink) } else { ink };
                    let ratio = contrast(ink, under);
                    assert!(ratio >= 4.5, "{material:?} {tone:?} {ratio:.2}");
                }
            }
        }
    }
    #[test]
    fn a_research_has_a_row_with_its_own_steps() {
        use voice::research::Step;
        let row = |step| research_item("  Which paper\nfolds best? ", step);
        assert_eq!(row(None).title, "Which paper folds best?");
        assert_eq!(row(None).detail, "Research · Searching");
        assert_eq!(row(Some(Step::Found(1))).detail, "Research · 1 page found");
        assert_eq!(row(Some(Step::Found(6))).detail, "Research · 6 pages found");
        assert_eq!(
            row(Some(Step::Writing)).detail,
            "Research · Writing the report"
        );
    }
    #[test]
    fn it_shows_while_something_runs_and_lists_what_needs_the_owner_first() {
        let mut n = Side {
            always: false,
            away: false,
            ..Default::default()
        };
        assert!(!n.wanted() && n.gone());
        n.pinned = true;
        assert!(n.wanted());
        n.pinned = false;
        n.away = true;
        n.items = working(1).items;
        assert!(!n.wanted());
        n.away = false;
        assert!(n.wanted() && !n.pulsing());
        while n.update(1. / 120., false) {}
        assert!(n.pulsing() && !n.gone());
        // More than the panel lists: the rest are counted, not drawn.
        let many = working(9);
        assert_eq!(many.rows(), ROWS);
        assert!(many.panel_height() <= H - 30.);
        let session = |state, title: &str| AgentSession {
            state,
            title: title.into(),
            ..Default::default()
        };
        let timer = notebook::Entry {
            id: 7,
            due: 90_000,
            timer_ms: 60_000,
            ..Default::default()
        };
        let rows = items(
            &[
                session(Status::Working, "Build"),
                session(Status::Completed, "Docs"),
                session(Status::Waiting, "Review"),
                session(Status::Error, "Deploy"),
            ],
            std::slice::from_ref(&timer),
            30_000,
        );
        let order: Vec<_> = rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(order, ["Review", "Deploy", "Build", "Docs", "Timer"]);
        assert_eq!(rows[0].target, Target::Agent(2));
        assert_eq!(rows[4].target, Target::Timer(7, 90_000, 60_000));
        assert!(rows[0].brand.is_some() && rows[4].brand.is_none());
        // A countdown that has run out has no row.
        assert_eq!(items(&[], &[timer], 90_000).len(), 0);
        assert_eq!(
            (remaining(59_001), remaining(3_600_000)),
            ("1:00".into(), "1:00:00".into())
        );
    }

    #[test]
    fn side_notch_customizations_subagents_and_overflow() {
        // Subagent-only T3 session (main Completed, active child) shows provider label and subagent detail.
        let sub_only = AgentSession {
            title: "Review Sable".into(),
            host: AgentHost::T3Code,
            provider: "antigravity_3".into(),
            project: r"C:\Work\obsidian-shell".into(),
            state: Status::Working,
            main_state: Some(Status::Completed),
            children: vec![
                AgentChild {
                    state: Status::Working,
                    ..Default::default()
                },
                AgentChild {
                    state: Status::Working,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let main_ag = AgentSession {
            title: "Main session".into(),
            host: AgentHost::T3Code,
            provider: "antigravity_3".into(),
            project: r"C:\Work\obsidian-shell".into(),
            state: Status::Working,
            main_state: Some(Status::Working),
            ..Default::default()
        };
        let list = items(&[sub_only, main_ag], &[], 1_000);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].tone, Tone::Working);
        assert_eq!(list[0].detail, "2 sub-agents · obsidian-shell");
        assert_eq!(list[1].tone, Tone::Working);
        assert_eq!(list[1].detail, "Antigravity · obsidian-shell");

        // Overflow items beyond LIGHTS (closed) or ROWS (open) must not drive pulsing or counting.
        let mut side = Side {
            always: true,
            away: false,
            reveal: Spring::new(1.),
            signal: SignalStyle::from_prefs(&Preferences::default(), VIOLET),
            ..Default::default()
        };
        side.items = (0..LIGHTS)
            .map(|i| Item {
                tone: Tone::Done,
                title: format!("Finished {i}"),
                detail: String::new(),
                brand: Some(Brand::T3Code),
                target: Target::Agent(i),
            })
            .collect();
        side.items.push(Item {
            tone: Tone::Working,
            title: "Hidden working".into(),
            detail: String::new(),
            brand: Some(Brand::T3Code),
            target: Target::Agent(LIGHTS),
        });
        side.items.push(Item {
            tone: Tone::Timer,
            title: "Hidden timer".into(),
            detail: String::new(),
            brand: None,
            target: Target::Timer(1, 90_000, 60_000),
        });
        assert!(
            !side.pulsing(),
            "hidden working item past LIGHTS must not pulse"
        );
        assert!(!side.counting(), "closed tab never counts timers");
        side.open = true;
        while side.update(1. / 120., false) {}
        assert!(side.pulsing(), "visible 6th row is working in open panel");
        assert!(
            !side.counting(),
            "overflow timer past ROWS must not wake the countdown clock"
        );
        side.items.remove(0);
        assert!(
            side.counting(),
            "visible timer inside ROWS drives countdown"
        );

        // SignalMode::Still, Quiet+Waiting, and micro=false hold the side notch still.
        for (mode, quiet, micro, tone, expect_pulse) in [
            (SignalMode::Matrix, false, true, Tone::Working, true),
            (SignalMode::Matrix, false, true, Tone::Waiting, true),
            (SignalMode::Matrix, true, true, Tone::Waiting, false),
            (SignalMode::Matrix, true, true, Tone::Working, true),
            (SignalMode::Still, false, true, Tone::Working, false),
            (SignalMode::Still, false, true, Tone::Waiting, false),
            (SignalMode::Classic, false, true, Tone::Working, true),
            (SignalMode::Matrix, false, false, Tone::Working, false),
            (SignalMode::Matrix, false, true, Tone::Done, false),
            (SignalMode::Matrix, false, true, Tone::Failed, false),
        ] {
            let prefs = Preferences {
                signal_mode: mode,
                ..Default::default()
            };
            let s = Side {
                always: true,
                away: false,
                reveal: Spring::new(1.),
                signal: SignalStyle::from_prefs(&prefs, VIOLET),
                quiet,
                micro,
                items: vec![Item {
                    tone,
                    title: "Task".into(),
                    detail: String::new(),
                    brand: Some(Brand::T3Code),
                    target: Target::Agent(0),
                }],
                ..Default::default()
            };
            assert_eq!(
                s.pulsing(),
                expect_pulse,
                "{mode:?} quiet={quiet} micro={micro} tone={tone:?}"
            );
        }

        // Open panel draws cleanly for finished-only, failed-only, and timers-only states.
        let (r, bounds) = headless(W as i32, H as i32).unwrap();
        let skin = Palette::of(Look::default(), true).reading_surface();
        for tone in [Tone::Done, Tone::Failed, Tone::Timer] {
            let mut s = Side {
                always: true,
                away: false,
                open: true,
                reveal: Spring::new(1.),
                signal: SignalStyle::from_prefs(&Preferences::default(), VIOLET),
                items: vec![Item {
                    tone,
                    title: "Item".into(),
                    detail: "Detail".into(),
                    brand: (tone != Tone::Timer).then_some(Brand::T3Code),
                    target: if tone == Tone::Timer {
                        Target::Timer(9, 120_000, 60_000)
                    } else {
                        Target::Agent(0)
                    },
                }],
                ..Default::default()
            };
            while s.update(1. / 120., false) {}
            let mut cache = None;
            r.frame(&mut cache, bounds, 1., |c| s.draw(c, skin, VIOLET))
                .unwrap();
        }
    }

    #[test]
    fn widget_artwork_is_visible_across_materials_and_styles() {
        use platform_win::preferences::{InterfaceStyle, WidgetIcons};
        let (r, _) = headless(16, 16).unwrap();
        for &material in Material::ALL {
            for &interface_style in InterfaceStyle::ALL {
                for &widget_icons in WidgetIcons::ALL {
                    for increase_contrast in [false, true] {
                        let prefs = Preferences {
                            interface_style,
                            widget_icons,
                            increase_contrast,
                            ..Default::default()
                        };
                        let skin = Palette::for_preferences(
                            Look {
                                material,
                                ..Default::default()
                            },
                            true,
                            &prefs,
                            0x19b692,
                        )
                        .reading_surface();
                        assert_eq!(skin.widget_icons, prefs.widget_finish());
                        assert_eq!(skin.widget_accent, 0x19b692);
                        let icons = [
                            Glyph::Reply,
                            Glyph::Agents,
                            Glyph::TextScan,
                            Glyph::Alarm,
                            Glyph::Shelf,
                            Glyph::Memory,
                        ];
                        let image = r
                            .snapshot(240., 40., 1., |c| {
                                c.inked(skin.light, || {
                                    for (i, icon) in icons.iter().enumerate() {
                                        c.widget_icon(
                                            *icon,
                                            6. + i as f32 * 40.,
                                            6.,
                                            28.,
                                            skin,
                                            false,
                                        );
                                    }
                                })
                            })
                            .unwrap();
                        // Check the symbol area, excluding the shared rim. A missing
                        // path can leave a perfectly shaped, empty tile.
                        let mut previous = Vec::new();
                        for (i, icon) in icons.iter().enumerate() {
                            let centre: Vec<_> = (11..29)
                                .flat_map(|y| {
                                    let start = 4 * (240 * y + i * 40 + 11);
                                    image.pixels[start..start + 18 * 4].iter().copied()
                                })
                                .collect();
                            assert!(
                                centre.as_chunks::<4>().0.iter().any(|p| p[3] > 200),
                                "{material:?} {interface_style:?} {widget_icons:?} {icon:?}"
                            );
                            assert!(!previous.contains(&centre), "repeated glyph {icon:?}");
                            previous.push(centre);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn tab_overlay_patch_is_pixel_identical() {
        for scale in [0.82_f32, 1.0, 1.25, 1.36, 1.5, 2.0] {
            let (r, bounds) =
                headless((W * scale).round() as i32, (H * scale).round() as i32).unwrap();
            for material in [
                Material::PitchObsidian,
                Material::DarkLiquidGlass,
                Material::LightLiquidGlass,
            ] {
                let skin = Palette::of(
                    Look {
                        material,
                        ..Default::default()
                    },
                    true,
                )
                .reading_surface();
                for right in [false, true] {
                    for count in [1usize, 3, 6] {
                        let mut side = working(count);
                        side.right = right;
                        if count >= 3 {
                            side.items[1].tone = Tone::Waiting;
                            side.items[2].tone = Tone::Done;
                        }
                        assert!(side.tab_overlay_ready());
                        let mut full_cache = None;
                        let mut patch_cache = None;
                        r.frame(&mut full_cache, bounds, scale, |c| {
                            side.draw(c, skin, VIOLET)
                        })
                        .unwrap();
                        r.frame_with_overlay(
                            &mut patch_cache,
                            bounds,
                            scale,
                            side.tab_patch(),
                            |c| side.draw_tab_base(c, skin),
                            |c| side.draw_tab_overlay(c, skin),
                        )
                        .unwrap();
                        assert_eq!(
                            patch_cache.as_ref().unwrap().pixels(),
                            full_cache.as_ref().unwrap().pixels(),
                            "initial mismatch scale={scale} material={material:?} right={right} count={count}"
                        );

                        for _ in 0..10 {
                            side.breathe(1. / 30., false);
                            r.frame(&mut full_cache, bounds, scale, |c| {
                                side.draw(c, skin, VIOLET)
                            })
                            .unwrap();
                            let dirty = r
                                .patch_cycle(
                                    &mut patch_cache,
                                    bounds,
                                    scale,
                                    Some(side.tab_marks()),
                                    |c| side.draw_tab_overlay(c, skin),
                                )
                                .unwrap();
                            assert!(dirty.is_some());
                            assert_eq!(
                                patch_cache.as_ref().unwrap().pixels(),
                                full_cache.as_ref().unwrap().pixels(),
                                "patch mismatch scale={scale} material={material:?} right={right} count={count}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// A sheet of the Side Notch drawn offscreen, for looking at: the tab
    /// and the open panel on a dark and a light sheet. Give the PNG's path
    /// in `SABLE_SIDE_SHEET`:
    /// `cargo test --locked -p sable --bin sable -- --ignored side_notch_sheet`
    #[test]
    #[ignore]
    fn side_notch_sheet() {
        let Some(path) = std::env::var_os("SABLE_SIDE_SHEET") else {
            return;
        };
        let (r, _) = headless(16, 16).unwrap();
        let sample = || {
            let mut n = working(4);
            n.items[0].tone = Tone::Waiting;
            n.items[0].title = "Review the migration".into();
            n.items[0].detail = "Claude · sable".into();
            n.items[1].tone = Tone::Failed;
            n.items[1].title = "Deploy preview".into();
            n.items[1].detail = "Codex · storefront".into();
            n.items[2].title = "Refactor the renderer".into();
            n.items[2].detail = "Claude · sable".into();
            n.items[3].tone = Tone::Done;
            n.items[3].title = "Write release notes".into();
            n.items[3].detail = "Cursor · docs".into();
            n.items.push(Item {
                tone: Tone::Timer,
                title: "Tea".into(),
                detail: "5:00 countdown".into(),
                brand: None,
                target: Target::Timer(1, 200_000, 300_000),
            });
            n.items[1].brand = Some(Brand::Codex);
            n.items[3].brand = Some(Brand::Cursor);
            n.now_ms = 20_000;
            n.time = 0.42;
            n.tall = Spring::new(n.tab_height());
            n
        };
        let scale = 2.;
        let sheet = r
            .snapshot(3. * W, 2. * H, scale, |c| {
                for (k, (material, drawn, dither)) in [
                    (Material::DarkLiquidGlass, false, 0.),
                    (Material::LightLiquidGlass, false, 0.),
                    (Material::DarkLiquidGlass, true, 0.),
                    (Material::DarkLiquidGlass, false, 0.65),
                ]
                .into_iter()
                .enumerate()
                {
                    let prefs = Preferences {
                        interface_style: if dither > 0. {
                            platform_win::preferences::InterfaceStyle::Dither
                        } else if drawn {
                            platform_win::preferences::InterfaceStyle::Focus
                        } else {
                            platform_win::preferences::InterfaceStyle::Sable
                        },
                        signal_mode: if drawn {
                            SignalMode::Classic
                        } else {
                            SignalMode::Matrix
                        },
                        dither_strength: dither,
                        ..Default::default()
                    };
                    let sample = || {
                        let mut n = sample();
                        n.signal = SignalStyle::from_prefs(&prefs, VIOLET);
                        n.dither = prefs.dither();
                        n
                    };
                    let skin = Palette::for_preferences(
                        Look {
                            material,
                            ..Default::default()
                        },
                        true,
                        &prefs,
                        VIOLET,
                    )
                    .reading_surface();
                    let (left, top) = (1.5 * W * (k % 2) as f32, H * (k / 2) as f32);
                    let back = if k == 1 { 0xcfd6e0 } else { 0x20242c };
                    c.fill(left, top, 1.5 * W, H, 0., back, 1.);
                    let tab = sample();
                    c.local(left + 16., top, 1., || {
                        c.clip(0., 0., 60., H, || tab.draw(c, skin, VIOLET))
                    });
                    let mut open = sample();
                    open.open = true;
                    open.panel = 280.;
                    open.view = SideView::ALL[k];
                    open.links = views::preview(open.view);
                    if k == 3 {
                        open.limit = 4;
                    }
                    open.over = Some(Hit::Row(2));
                    while open.update(1. / 120., false) {}
                    c.local(left + W * 0.31, top, 1., || {
                        c.clip(0., 0., 1.19 * W, H, || open.draw(c, skin, VIOLET))
                    });
                }
            })
            .unwrap();
        std::fs::write(&path, encode_png(&sheet).unwrap()).unwrap();
        // A second sheet: every state on both edges, and the way open.
        let states = r
            .snapshot(6. * W, 3. * H, 1.5, |c| {
                for (row, material) in [
                    Material::PitchObsidian,
                    Material::DarkLiquidGlass,
                    Material::LightLiquidGlass,
                ]
                .into_iter()
                .enumerate()
                {
                    let look = Look {
                        material,
                        ..Default::default()
                    };
                    let skin = reading(Palette::of(look, true));
                    let hue = if skin.light { 0x5b3fc4 } else { VIOLET };
                    // The light sheet stands over a dark desktop.
                    let back = [0x30343c, 0x4a5a70, 0x20242c][row];
                    c.fill(0., H * row as f32, 6. * W, H, 0., back, 1.);
                    for col in 0..6 {
                        let mut n = sample();
                        n.right = col % 2 == 1;
                        n.open = true;
                        match col {
                            0..=2 => {
                                n.view = [SideView::Live, SideView::Ask, SideView::Notes][col];
                                n.items.clear();
                                n.over = [Some(Hit::Act), None, Some(Hit::Pin)][col];
                                n.pinned = col == 1;
                            }
                            3 => {
                                n.step = Some(voice::research::Step::Found(6));
                                n.items.truncate(2);
                                n.items
                                    .push(research_item("Which paper folds best?", n.step));
                                n.over = Some(Hit::Row(1));
                                n.pressed = n.over;
                            }
                            _ => n.open = false,
                        }
                        if col == 5 {
                            n.over = Some(Hit::Tab);
                            n.drag = Some((0, 0.5, true));
                        }
                        n.tint = hue;
                        while n.update(1. / 120., false) {}
                        if col == 4 {
                            // Two frames on the way open, over the settled tab.
                            n.open = true;
                            for _ in 0..7 {
                                n.update(1. / 60., false);
                            }
                        }
                        c.local(W * col as f32, H * row as f32, 1., || {
                            c.clip(0., 0., W, H, || n.draw(c, skin, hue))
                        });
                    }
                }
            })
            .unwrap();
        let mut name = std::path::PathBuf::from(&path);
        name.set_extension("states.png");
        std::fs::write(name, encode_png(&states).unwrap()).unwrap();
        // The way open and shut, a frame at sixty hertz each.
        let film = r
            .snapshot(8. * W, 3. * H, 1., |c| {
                c.fill(0., 0., 8. * W, 3. * H, 0., 0x3a4048, 1.);
                let skin = Palette::of(Look::default(), true).reading_surface();
                let mut n = sample();
                n.update(0.1, true);
                for i in 0..24 {
                    n.open = i < 14;
                    let at = (W * (i % 8) as f32, H * (i / 8) as f32);
                    c.local(at.0, at.1, 1., || {
                        c.clip(0., 0., W, H, || n.draw(c, skin, VIOLET))
                    });
                    n.update(1. / 60., false);
                    if i == 13 {
                        while n.update(1. / 60., false) {}
                    }
                }
            })
            .unwrap();
        let mut name = std::path::PathBuf::from(&path);
        name.set_extension("film.png");
        std::fs::write(name, encode_png(&film).unwrap()).unwrap();
    }

    /// Dual-display 144 Hz ambient-agent CPU benchmark: compares full-surface
    /// software WIC repaints (v0.4.2 and 3bbc8ae) against quantized LED skip +
    /// dirty-rect overlay patching on the real Dock, Notch, and Side Notch.
    /// Run with:
    /// `cargo test --release --locked -p sable --bin sable -- --ignored --nocapture bench_ambient_cpu`
    #[test]
    #[ignore]
    fn bench_ambient_cpu() {
        use std::sync::Arc;

        fn thread_cpu_100ns() -> u64 {
            let (mut c, mut e, mut k, mut u) = Default::default();
            unsafe {
                let _ = GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u);
            }
            let f = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            f(k) + f(u)
        }
        fn sleep_until(timer: HANDLE, seconds: f64) {
            if seconds <= 0. {
                return;
            }
            let due = -((seconds * 1e7) as i64).max(1);
            unsafe {
                let _ = SetWaitableTimer(timer, &due, 0, None, None, false);
                let _ = WaitForSingleObject(timer, INFINITE);
            }
        }

        let (r, dock_b) = headless(dock::WIDTH as i32, dock::HEIGHT as i32).unwrap();
        let notch_b = RECT {
            left: 0,
            top: 0,
            right: 500,
            bottom: 266,
        };
        let side_b = RECT {
            left: 0,
            top: 0,
            right: W as i32,
            bottom: H as i32,
        };
        let icon = Arc::new(
            r.snapshot(48., 48., 1., |c| c.brand(Brand::T3Code, 0., 0., 48.))
                .unwrap(),
        );
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .unwrap()
        };
        let make_dock = |mode: SignalMode| {
            let mut d = Dock::default();
            d.prefs.signal_mode = mode;
            d.prefs.dock_suite = DockSuiteIcons::all(true);
            d.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
            let mut apps: Vec<dock::Tile> = (0..11)
                .map(|i| dock::Tile {
                    id: format!("app-{i}"),
                    name: format!("Application {i}"),
                    icon: Some(icon.clone()),
                    windows: usize::from(i % 2 == 0),
                    ..Default::default()
                })
                .collect();
            apps.insert(
                3,
                dock::Tile {
                    id: "t3".into(),
                    name: "T3 Code".into(),
                    icon: Some(icon.clone()),
                    windows: 1,
                    ..Default::default()
                },
            );
            d.set_apps(apps);
            d.agents = Arc::from([AgentSession {
                state: AgentStatus::Working,
                host: AgentHost::T3Code,
                ..Default::default()
            }]);
            d.update(1., true);
            d
        };
        let make_notch = |mode: SignalMode| {
            let prefs = Preferences {
                signal_mode: mode,
                ..Default::default()
            };
            let mut n = Island {
                state: State::Rest,
                signal: SignalStyle::from_prefs(&prefs, VIOLET),
                ..Default::default()
            };
            n.agents.rows = Arc::from([AgentSession {
                state: AgentStatus::Working,
                host: AgentHost::T3Code,
                ..Default::default()
            }]);
            n.update(1., true);
            n
        };

        let cases = [
            (
                "v042_solid_full",
                Material::PitchObsidian,
                SignalMode::Matrix,
                false,
                false,
            ),
            (
                "v042_glass_full",
                Material::DarkLiquidGlass,
                SignalMode::Matrix,
                false,
                false,
            ),
            (
                "3bbc8ae_solid_full",
                Material::PitchObsidian,
                SignalMode::Matrix,
                true,
                false,
            ),
            (
                "3bbc8ae_glass_full",
                Material::DarkLiquidGlass,
                SignalMode::Matrix,
                true,
                false,
            ),
            (
                "fixed_solid_matrix",
                Material::PitchObsidian,
                SignalMode::Matrix,
                true,
                true,
            ),
            (
                "fixed_glass_matrix",
                Material::DarkLiquidGlass,
                SignalMode::Matrix,
                true,
                true,
            ),
            (
                "cycle_glass_matrix",
                Material::DarkLiquidGlass,
                SignalMode::Matrix,
                true,
                true,
            ),
            (
                "fixed_glass_classic",
                Material::DarkLiquidGlass,
                SignalMode::Classic,
                true,
                true,
            ),
        ];

        for (label, material, mode, with_side, optimized) in cases {
            let reuse = label == "cycle_glass_matrix";
            let p = Palette::of(
                Look {
                    material,
                    ..Default::default()
                },
                true,
            );
            let side_skin = p.reading_surface();
            let mut docks = [make_dock(mode), make_dock(mode)];
            let mut notches = [make_notch(mode), make_notch(mode)];
            let mut side = working(2);
            let mut dock_c = [None, None];
            let mut notch_c = [None, None];
            let mut side_c = None;
            let mut dock_lights = [None, None];
            let mut notch_lights = [None, None];
            let mut side_breath = None;

            // Warm up all surfaces once before timing.
            for k in 0..2 {
                docks[k].update(1. / 144., false);
                notches[k].update(1. / 28.8, false);
                if optimized {
                    let dp = docks[k].badge_patch(1.).unwrap();
                    r.frame_with_overlay(
                        &mut dock_c[k],
                        dock_b,
                        1.,
                        dp,
                        |c| docks[k].draw_badge_base(c, p, "12:45 PM"),
                        |c| docks[k].draw_badge_overlay(c, p),
                    )
                    .unwrap();
                    dock_lights[k] = docks[k].badge_lights();
                    let np = notches[k].ear_patch().unwrap();
                    r.frame_with_overlay(
                        &mut notch_c[k],
                        notch_b,
                        1.,
                        np,
                        |c| notches[k].draw_ear_base(c, p),
                        |c| notches[k].draw_ear_overlay(c, p),
                    )
                    .unwrap();
                    notch_lights[k] = notches[k].ambient_lights();
                } else {
                    r.frame(&mut dock_c[k], dock_b, 1., |c| {
                        docks[k].draw(c, p, "12:45 PM")
                    })
                    .unwrap();
                    r.frame(&mut notch_c[k], notch_b, 1., |c| notches[k].draw(c, p))
                        .unwrap();
                }
            }
            if with_side {
                if optimized {
                    r.frame_with_overlay(
                        &mut side_c,
                        side_b,
                        1.,
                        side.tab_patch(),
                        |c| side.draw_tab_base(c, side_skin),
                        |c| side.draw_tab_overlay(c, side_skin),
                    )
                    .unwrap();
                    side_breath = Some(side.tab_marks());
                } else {
                    r.frame(&mut side_c, side_b, 1., |c| side.draw(c, side_skin, VIOLET))
                        .unwrap();
                }
            }

            // Let WARP worker threads settle briefly before sampling.
            std::thread::sleep(Duration::from_millis(250));
            let proc0 = cpu_time().unwrap();
            let main0 = thread_cpu_100ns();
            let t0 = now();
            let mut next_tick = t0;
            let mut side_acc = 0.0_f64;
            let notch_every = if mode == SignalMode::Matrix {
                5usize
            } else {
                1
            };
            let (mut full_draws, mut patch_draws, mut skips) = (0usize, 0usize, 0usize);

            let ticks = 144 * 5; // 5.0 seconds at 144 Hz
            for step in 0..ticks {
                next_tick += 1. / 144.;
                sleep_until(timer, next_tick - now());
                for k in 0..2 {
                    docks[k].update(1. / 144., false);
                    if optimized {
                        let lights = docks[k].badge_lights();
                        if lights.is_some() && dock_lights[k] == lights {
                            skips += 1;
                        } else {
                            let _ = r
                                .patch_cycle(
                                    &mut dock_c[k],
                                    dock_b,
                                    1.,
                                    lights.filter(|_| reuse),
                                    |c| docks[k].draw_badge_overlay(c, p),
                                )
                                .unwrap();
                            dock_lights[k] = lights;
                            patch_draws += 1;
                        }
                    } else {
                        r.frame(&mut dock_c[k], dock_b, 1., |c| {
                            docks[k].draw(c, p, "12:45 PM")
                        })
                        .unwrap();
                        full_draws += 1;
                    }
                    if step % notch_every == 0 {
                        notches[k].update(notch_every as f32 / 144., false);
                        if optimized {
                            let lights = notches[k].ambient_lights();
                            if lights.is_some() && notch_lights[k] == lights {
                                skips += 1;
                            } else {
                                let _ = r
                                    .patch_cycle(
                                        &mut notch_c[k],
                                        notch_b,
                                        1.,
                                        lights.filter(|_| reuse),
                                        |c| notches[k].draw_ear_overlay(c, p),
                                    )
                                    .unwrap();
                                notch_lights[k] = lights;
                                patch_draws += 1;
                            }
                        } else {
                            r.frame(&mut notch_c[k], notch_b, 1., |c| notches[k].draw(c, p))
                                .unwrap();
                            full_draws += 1;
                        }
                    }
                }
                if with_side {
                    side_acc += 1. / 144.;
                    if side_acc >= 1. / 30. {
                        let dt = side_acc as f32;
                        side_acc = 0.;
                        side.breathe(dt, false);
                        if optimized {
                            let b = Some(side.tab_marks());
                            if side_breath == b {
                                skips += 1;
                            } else {
                                let _ = r
                                    .patch_cycle(
                                        &mut side_c,
                                        side_b,
                                        1.,
                                        b.filter(|_| reuse),
                                        |c| side.draw_tab_overlay(c, side_skin),
                                    )
                                    .unwrap();
                                side_breath = b;
                                patch_draws += 1;
                            }
                        } else {
                            r.frame(&mut side_c, side_b, 1., |c| side.draw(c, side_skin, VIOLET))
                                .unwrap();
                            full_draws += 1;
                        }
                    }
                }
            }
            let wall = now() - t0;
            let proc_s = (cpu_time().unwrap() - proc0) as f64 / 1e7;
            let main_s = (thread_cpu_100ns() - main0) as f64 / 1e7;
            let pool_s = (proc_s - main_s).max(0.);
            let stats = Stats::read().unwrap();
            println!(
                "{label:20} wall={wall:.2}s total={:.3}c (main={:.3}c pool={:.3}c) full={full_draws:4} patch={patch_draws:4} skip={skips:4} ws={:.1}MiB",
                proc_s / wall,
                main_s / wall,
                pool_s / wall,
                stats.ws_mib
            );
        }
        unsafe {
            let _ = CloseHandle(timer);
        }
    }
}
