//! The capture overlay: the frozen desktop under an even dim, a line that
//! glides to the window under the pointer, and a precise region drawn by
//! dragging. One topmost window covers every monitor in physical pixels;
//! Direct2D draws it on the GPU and presents on vsync, and nothing redraws
//! unless the pointer moves or something is still on its way to its place.
//! It has no timer.
//!
//! Click a window to take it, or drag to draw a region; edges snap to window
//! and monitor edges (Alt draws freely, Shift makes a square). A selection
//! can be taken hold of by its edges and carried by its middle, and offers
//! Copy, Shelf, OCR, Pin and Cancel, by click or by key. Opened for text, a
//! selection is read at once. Esc or a right click cancels.
//!
//! `Scene` is the whole behaviour with no window in it, so it is tested
//! without one and drawn onto a CPU target for a still.

mod paint;

use super::frame::{bounds, monitor_at, short_title, Frame, Monitor, Rect, Win};
use super::gfx::{worn, Dress, Gfx};
use super::wgc::{Gpu, Grab};
use super::{emit, flight, Event, Image, Via};
use paint::paint;
pub(crate) use paint::CRIMSON;
use platform_win::preferences::AnimationSpeed;
use render::{Glyph, Renderer};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGISwapChain1;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: windows::core::PCWSTR = w!("Sable.Capture.Overlay");
const DRAG_PX: i32 = 6;
const GLIDE: Duration = Duration::from_millis(90);
/// How long the action bar takes to rise and clear once a region is chosen.
const RISE: Duration = Duration::from_millis(190);
/// How long the desktop takes to dim as the tools come up over it.
const DIM: Duration = Duration::from_millis(130);
/// How long the plate takes from one tool to the next, and to give way to a
/// press.
const SLIDE: Duration = Duration::from_millis(170);
const PRESS: Duration = Duration::from_millis(60);
/// How far a tool stands inside the bar, at 100% scaling.
const PAD: f32 = 6.0;
/// How far either side of an edge it can be taken hold of, at 100% scaling:
/// a band 24 wide, with the line down its middle.
const HOLD: f32 = 12.0;

/// What a selection is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Intent {
    /// Explicit, one-turn reference. A loop or a box, never a whole window by click.
    Circle { cloud: bool },
    /// The selection offers the action bar.
    Capture,
    /// The text in the selection goes to the clipboard, at once.
    Text,
    /// Selecting a region immediately starts recording it.
    Record,
}

/// What the action bar does with a selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    AskImage { cloud: bool },
    Dictate,
    Redraw,
    Copy,
    Shelf,
    Annotate,
    Record,
    Ocr,
    Pin,
    Cancel,
}
impl Act {
    pub const ALL: [Act; 7] = [
        Act::Copy,
        Act::Shelf,
        Act::Annotate,
        Act::Record,
        Act::Ocr,
        Act::Pin,
        Act::Cancel,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Act::AskImage { .. } => "Ask about image",
            Act::Dictate => "Dictate",
            Act::Redraw => "Redraw",
            Act::Copy => "Copy",
            Act::Shelf => "Shelf",
            Act::Annotate => "Annotate",
            Act::Record => "Record",
            Act::Ocr => "OCR",
            Act::Pin => "Pin",
            Act::Cancel => "Cancel",
        }
    }
    /// The key that does the same.
    pub fn key(self) -> &'static str {
        match self {
            Act::AskImage { .. } => "A",
            Act::Dictate => "D",
            Act::Redraw => "R",
            Act::Copy => "C",
            Act::Shelf => "S",
            Act::Annotate => "A",
            Act::Record => "R",
            Act::Ocr => "T",
            Act::Pin => "P",
            Act::Cancel => "Esc",
        }
    }
    fn glyph(self) -> Glyph {
        match self {
            Act::AskImage { .. } => Glyph::Sparkles,
            Act::Dictate => Glyph::Mic,
            Act::Redraw => Glyph::Lasso,
            Act::Copy => Glyph::Copy,
            Act::Shelf => Glyph::Shelf,
            Act::Annotate => Glyph::Pencil,
            Act::Record => Glyph::Record,
            Act::Ocr => Glyph::TextScan,
            Act::Pin => Glyph::Pin,
            Act::Cancel => Glyph::Close,
        }
    }
    /// The width of its key's cap at 100% scaling.
    fn cap(self) -> f32 {
        if self == Act::Cancel {
            28.0
        } else {
            18.0
        }
    }
    /// Button width at 100% scaling: the mark, the label, then its key in a
    /// cap. Fixed, so a hit never depends on text measurement.
    fn width(self) -> f32 {
        let label = match self {
            Act::AskImage { .. } => 98.0,
            Act::Dictate => 44.0,
            Act::Redraw => 47.0,
            Act::Copy => 31.0,
            Act::Shelf => 31.0,
            Act::Annotate => 54.0,
            Act::Record => 43.0,
            Act::Ocr => 28.0,
            Act::Pin => 21.0,
            Act::Cancel => 42.0,
        };
        46.0 + label + self.cap()
    }
    /// The bar reads as three groups: Copy, what keeps or works on the
    /// capture, and Cancel. These two open a group.
    fn opens_group(self) -> bool {
        matches!(self, Act::Shelf | Act::Cancel)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Hover,
    /// The button is down but has not moved past the drag threshold.
    Pressed {
        x: i32,
        y: i32,
    },
    Drag {
        ax: i32,
        ay: i32,
    },
    /// A selection is made and the action bar is up.
    Chosen(Rect),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Window(usize),
    Monitor(usize),
}

/// What an input asks of the window that holds the scene.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Nothing,
    Redraw,
    Done(Rect, Act),
    Cancel,
}

/// The action bar: where it is, the region it is for and where each button
/// is, in screen pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bar {
    pub rect: Rect,
    pub region: Rect,
    pub buttons: [(Act, Rect); 7],
}

/// What a chosen region is taken hold of by: which side of it across and
/// down, or its middle, which carries the whole of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Grip(i8, i8);
impl Grip {
    const BODY: Grip = Grip(0, 0);
    const EDGES: [Grip; 8] = [
        Grip(-1, -1),
        Grip(0, -1),
        Grip(1, -1),
        Grip(1, 0),
        Grip(1, 1),
        Grip(0, 1),
        Grip(-1, 1),
        Grip(-1, 0),
    ];
}
/// A region in the hand: by what, how it was, and where it was taken.
#[derive(Clone, Copy, Debug)]
struct Hold {
    grip: Grip,
    from: Rect,
    at: (i32, i32),
    moved: bool,
}
/// The plate under the lit tool: its left edge from the bar's and its width,
/// in screen pixels, on the way from one tool to another.
#[derive(Clone, Copy, Debug, Default)]
struct Plate {
    from: (f32, f32),
    to: (f32, f32),
    t0: Option<Instant>,
}
/// How much of `length` has passed since `t0`. All of it when settled.
fn passed(
    now: Option<Instant>,
    t0: Option<Instant>,
    length: Duration,
    speed: AnimationSpeed,
) -> f32 {
    match (now, t0) {
        (Some(now), Some(t0)) => (now.saturating_duration_since(t0).as_secs_f32()
            / length.div_f32(speed.factor()).as_secs_f32())
        .min(1.0),
        _ => 1.0,
    }
}

pub struct Scene {
    /// The frozen frame's place on the desktop.
    pub area: Rect,
    pub mons: Vec<Monitor>,
    pub wins: Vec<Win>,
    pub intent: Intent,
    /// Reduced motion: the highlight and the bar take their places at once.
    pub reduce: bool,
    /// The style it is all drawn in.
    pub look: Dress,
    speed: AnimationSpeed,
    /// When it came up over the desktop.
    born: Option<Instant>,
    /// When the action bar began to rise.
    bar_t0: Option<Instant>,
    mode: Mode,
    cx: i32,
    cy: i32,
    target: Option<Target>,
    hl_from: Rect,
    hl_to: Rect,
    hl_t0: Option<Instant>,
    snapped: (bool, bool),
    hot: Option<Act>,
    /// `hot` was reached with the keyboard, so Enter does that.
    keyed: bool,
    /// When `hot` came to its tool, for the mark that plays there.
    hot_t0: Option<Instant>,
    plate: Plate,
    armed: Option<Act>,
    armed_t0: Option<Instant>,
    /// The part of the region under the pointer, and the one being held.
    over: Option<Grip>,
    hold: Option<Hold>,
    dragged: bool,
    /// The region was drawn, not taken whole from a window. Only a drawn one
    /// is carried: a drag inside a window that was clicked draws anew.
    drawn: bool,
    square: bool,
    trace: super::circle::Trace,
}
impl Scene {
    pub fn new(mons: Vec<Monitor>, wins: Vec<Win>, intent: Intent, x: i32, y: i32) -> Scene {
        let mut s = Scene {
            area: bounds(&mons),
            mons,
            wins,
            intent,
            reduce: false,
            look: worn(),
            speed: AnimationSpeed::default(),
            born: None,
            bar_t0: None,
            mode: Mode::Hover,
            cx: x,
            cy: y,
            target: None,
            hl_from: Rect::default(),
            hl_to: Rect::default(),
            hl_t0: None,
            snapped: (false, false),
            hot: None,
            keyed: false,
            hot_t0: None,
            plate: Plate::default(),
            armed: None,
            armed_t0: None,
            over: None,
            hold: None,
            dragged: false,
            drawn: false,
            square: false,
            trace: Default::default(),
        };
        s.retarget(true);
        s
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn pointer(&self) -> (i32, i32) {
        (self.cx, self.cy)
    }
    pub fn hot(&self) -> Option<Act> {
        self.hot
    }
    fn mon(&self) -> Option<&Monitor> {
        monitor_at(&self.mons, self.cx, self.cy)
    }
    fn mon_of(&self, r: &Rect) -> Option<&Monitor> {
        let (x, y) = r.center();
        monitor_at(&self.mons, x, y)
    }
    fn target_rect(&self, t: Target) -> Rect {
        let r = match t {
            Target::Window(i) => self.wins[i].rect,
            Target::Monitor(i) => self.mons[i].rect,
        };
        r.intersect(&self.area).unwrap_or(r)
    }
    /// Picks the window under the pointer, front-most first, or over the
    /// desktop the monitor.
    fn ask_image(&self) -> Act {
        Act::AskImage {
            cloud: matches!(self.intent, Intent::Circle { cloud: true }),
        }
    }
    fn circle(&self) -> bool {
        matches!(self.intent, Intent::Circle { .. })
    }
    fn retarget(&mut self, instant: bool) {
        if self.circle() {
            return;
        }
        let t = self
            .wins
            .iter()
            .position(|w| w.rect.contains(self.cx, self.cy))
            .map(Target::Window)
            .or_else(|| {
                self.mons
                    .iter()
                    .position(|m| m.rect.contains(self.cx, self.cy))
                    .map(Target::Monitor)
            });
        self.aim(t, instant)
    }
    fn aim(&mut self, t: Option<Target>, instant: bool) {
        if t == self.target {
            return;
        }
        let new = t.map(|t| self.target_rect(t)).unwrap_or_default();
        let cur = self.highlight(Some(Instant::now()));
        // Glide between targets on one monitor; jump across a bezel so the
        // frame never streaks.
        let same = self.mon_of(&cur).map(|m| m.rect) == self.mon_of(&new).map(|m| m.rect);
        let glide = !instant && !self.reduce && self.target.is_some() && same;
        self.hl_from = if glide { cur } else { new };
        self.hl_to = new;
        self.hl_t0 = glide.then(Instant::now);
        self.target = t;
    }
    /// The highlight now. `None` is the settled place.
    pub fn highlight(&self, now: Option<Instant>) -> Rect {
        let t = passed(now, self.hl_t0, GLIDE, self.speed);
        let e = 1.0 - (1.0 - t).powi(3);
        let lerp = |a: i32, b: i32| a + ((b - a) as f32 * e).round() as i32;
        Rect {
            l: lerp(self.hl_from.l, self.hl_to.l),
            t: lerp(self.hl_from.t, self.hl_to.t),
            r: lerp(self.hl_from.r, self.hl_to.r),
            b: lerp(self.hl_from.b, self.hl_to.b),
        }
    }
    pub fn gliding(&self, now: Instant) -> bool {
        matches!(self.mode, Mode::Hover | Mode::Pressed { .. })
            && self.hl_t0.is_some_and(|t| {
                now.saturating_duration_since(t) < GLIDE.div_f32(self.speed.factor())
            })
    }
    /// How far the action bar has come in: 0 as the region is chosen, 1 in
    /// place. `None` is the settled bar. Only its drawing eases; where a
    /// click lands is settled from the first frame.
    pub fn bar_in(&self, now: Option<Instant>) -> f32 {
        match self.mode {
            Mode::Chosen(_) => 1.0 - (1.0 - passed(now, self.bar_t0, RISE, self.speed)).powi(3),
            _ => 1.0,
        }
    }
    pub fn rising(&self, now: Instant) -> bool {
        matches!(self.mode, Mode::Chosen(_))
            && passed(Some(now), self.bar_t0, RISE, self.speed) < 1.0
    }
    /// How far the desktop has dimmed since the tools came up over it. The
    /// first frame is the desktop as it was.
    fn dimmed(&self, now: Option<Instant>) -> f32 {
        let t = passed(now, self.born, DIM, self.speed);
        1.0 - (1.0 - t).powi(2)
    }
    /// The plate's left edge from the bar's and its width, and how fast it is
    /// going, in screen pixels.
    fn plate(&self, now: Option<Instant>) -> ((f32, f32), f32) {
        let Plate { from, to, t0 } = self.plate;
        let u = 1.0 - passed(now, t0, SLIDE, self.speed);
        let at = |a: f32, b: f32| b + (a - b) * u * u * u;
        let whole = SLIDE.div_f32(self.speed.factor()).as_secs_f32();
        let speed = (to.0 - from.0) * 3.0 * u * u / whole;
        ((at(from.0, to.0), at(from.1, to.1)), speed)
    }
    /// How far the plate has given way to a press.
    fn pressed(&self, now: Option<Instant>) -> f32 {
        match self.armed {
            Some(_) => passed(now, self.armed_t0, PRESS, self.speed),
            None => 0.0,
        }
    }
    /// Seconds since the lit tool was lit, at the speed the user chose.
    fn since(&self, now: Option<Instant>) -> f32 {
        match (now, self.hot_t0) {
            (Some(now), Some(t0)) => {
                now.saturating_duration_since(t0).as_secs_f32() * self.speed.factor()
            }
            _ => f32::MAX,
        }
    }
    /// Whether anything is still on its way, so another frame is needed.
    pub fn moving(&self, now: Instant) -> bool {
        let still = |t0, length| passed(Some(now), t0, length, self.speed) >= 1.0;
        let plays = |act: Act| {
            let mark = render::Moving::gesture_of(act.glyph());
            mark.is_some_and(|m| {
                let t = self.look.how.hover(m, self.since(Some(now)));
                t > 0.0 && t < 1.0 || self.hot_t0 == Some(now)
            })
        };
        self.gliding(now)
            || self.rising(now)
            || !still(self.born, DIM)
            || self.bar().is_some()
                && (!still(self.plate.t0, SLIDE)
                    || self.armed.is_some() && !still(self.armed_t0, PRESS)
                    || self.hot.is_some_and(plays))
    }
    /// The tool the plate stands under: the one that is lit, or at rest the
    /// one Enter does.
    fn lit(&self) -> Act {
        self.hot.unwrap_or(if self.circle() {
            self.ask_image()
        } else {
            Act::Copy
        })
    }
    /// Light a tool, or none, for the pointer or for the keyboard.
    fn light(&mut self, act: Option<Act>, keyed: bool) {
        if act != self.hot {
            self.hot_t0 = act.and((!self.reduce).then(Instant::now))
        }
        (self.hot, self.keyed) = (act, keyed);
        self.send_plate(false)
    }
    fn send_plate(&mut self, instant: bool) {
        let Some(bar) = self.bar() else { return };
        let lit = self.lit();
        let Some((_, r)) = bar.buttons.iter().find(|b| b.0 == lit) else {
            return;
        };
        let to = ((r.l - bar.rect.l) as f32, r.w() as f32);
        if instant || self.reduce {
            self.plate = Plate {
                from: to,
                to,
                t0: None,
            }
        } else if to != self.plate.to {
            let now = Instant::now();
            self.plate = Plate {
                from: self.plate(Some(now)).0,
                to,
                t0: Some(now),
            }
        }
    }
    /// What of the region is under a point: a band along every edge, then the
    /// middle of one that was drawn. The drawing marks the same places.
    fn grip_at(&self, x: i32, y: i32) -> Option<Grip> {
        let Mode::Chosen(r) = self.mode else {
            return None;
        };
        if self.circle() {
            return None;
        }
        let scale = self.mon_of(&r).map_or(1.0, |m| m.scale);
        let out = (HOLD * scale).round() as i32;
        // A small region keeps some middle to be carried by.
        let side = |v: i32, from: i32, to: i32| {
            let within = out.min((to - from) / 4);
            if v < from - out || v >= to + out {
                None
            } else if v < from + within {
                Some(-1)
            } else if v >= to - within {
                Some(1)
            } else {
                Some(0)
            }
        };
        let grip = Grip(side(x, r.l, r.r)?, side(y, r.t, r.b)?);
        (grip != Grip::BODY || self.drawn).then_some(grip)
    }
    /// The pointer's shape, which says what a press would take hold of.
    fn cursor(&self) -> windows::core::PCWSTR {
        if self.hot.is_some() && !self.keyed {
            return IDC_ARROW;
        }
        match self.hold.map(|h| h.grip).or(self.over) {
            None => IDC_CROSS,
            Some(Grip::BODY) => IDC_SIZEALL,
            Some(Grip(0, _)) => IDC_SIZENS,
            Some(Grip(_, 0)) => IDC_SIZEWE,
            Some(Grip(x, y)) if x == y => IDC_SIZENWSE,
            Some(_) => IDC_SIZENESW,
        }
    }
    /// The held part follows the pointer. An edge catches on others as it
    /// did while it was drawn, and a carried region stays on the desktop.
    fn carry(&mut self, x: i32, y: i32, mods: Mods) -> Step {
        let Some(mut h) = self.hold else {
            return Step::Nothing;
        };
        let (dx, dy) = (x - h.at.0, y - h.at.1);
        // A click inside is not a move, however unsteady the hand.
        let slack = if h.grip == Grip::BODY { DRAG_PX / 2 } else { 0 };
        if !h.moved && dx.abs() <= slack && dy.abs() <= slack {
            return Step::Nothing;
        }
        h.moved = true;
        self.hold = Some(h);
        self.drawn = true;
        let r = h.from;
        self.mode = Mode::Chosen(if h.grip == Grip::BODY {
            r.shifted(dx, dy, &self.area)
        } else {
            let Grip(gx, gy) = h.grip;
            let edge = |g: i8, lo: i32, hi: i32, d: i32, free: i32| match g {
                -1 => lo + d,
                1 => hi + d,
                _ => free,
            };
            let at = (edge(gx, r.l, r.r, dx, x), edge(gy, r.t, r.b, dy, y));
            let (sx, sy) = self.snap(at.0, at.1, mods.alt);
            let (held_x, held_y) = (gx != 0, gy != 0);
            self.snapped = (self.snapped.0 && held_x, self.snapped.1 && held_y);
            self.cx = if held_x { sx } else { x };
            self.cy = if held_y { sy } else { y };
            // It can be pulled right through to the other side.
            let span = |g: i8, lo: i32, hi: i32, to: i32| match g {
                -1 => (to, hi),
                1 => (lo, to),
                _ => (lo, hi),
            };
            let (x0, x1) = span(gx, r.l, r.r, sx);
            let (y0, y1) = span(gy, r.t, r.b, sy);
            let mut new = Rect::from_points(x0, y0, x1, y1);
            new.r = new.r.max(new.l + 1);
            new.b = new.b.max(new.t + 1);
            new.intersect(&self.area).unwrap_or(r)
        });
        Step::Redraw
    }
    /// The arrows on a chosen region: with Alt they carry it, with Shift
    /// they size it by its lower right corner, a pixel at a time.
    fn nudge(&mut self, key: VIRTUAL_KEY, mods: Mods) -> Option<Step> {
        let Mode::Chosen(r) = self.mode else {
            return None;
        };
        if self.circle() || mods.alt == mods.shift {
            return None;
        }
        let (dx, dy) = match key {
            VK_LEFT => (-1, 0),
            VK_RIGHT => (1, 0),
            VK_UP => (0, -1),
            VK_DOWN => (0, 1),
            _ => return None,
        };
        self.mode = Mode::Chosen(if mods.alt {
            r.shifted(dx, dy, &self.area)
        } else {
            Rect {
                r: (r.r + dx).clamp(r.l + 1, self.area.r),
                b: (r.b + dy).clamp(r.t + 1, self.area.b),
                ..r
            }
        });
        self.drawn = true;
        Some(Step::Redraw)
    }
    /// The region being drawn or already chosen.
    pub fn selection(&self) -> Option<Rect> {
        match self.mode {
            Mode::Drag { ax, ay } => {
                let (mut x, mut y) = (self.cx, self.cy);
                if self.square {
                    let side = (x - ax).abs().max((y - ay).abs());
                    x = ax + side * (x - ax).signum();
                    y = ay + side * (y - ay).signum();
                }
                Rect::from_points(ax, ay, x, y).intersect(&self.area)
            }
            Mode::Chosen(r) => Some(r),
            _ => None,
        }
    }
    /// Edges near the pointer that a dragged corner sticks to: window edges
    /// whose span covers the pointer, and monitor edges.
    fn snap(&mut self, x: i32, y: i32, free: bool) -> (i32, i32) {
        self.snapped = (false, false);
        if free {
            return (x, y);
        }
        let scale = monitor_at(&self.mons, x, y).map_or(1.0, |m| m.scale);
        let reach = (6.0 * scale).round() as i32;
        let (mut bx, mut by) = ((reach + 1, x), (reach + 1, y));
        let mut consider = |r: &Rect| {
            if y >= r.t - reach && y <= r.b + reach {
                for e in [r.l, r.r] {
                    if (e - x).abs() < bx.0 {
                        bx = ((e - x).abs(), e)
                    }
                }
            }
            if x >= r.l - reach && x <= r.r + reach {
                for e in [r.t, r.b] {
                    if (e - y).abs() < by.0 {
                        by = ((e - y).abs(), e)
                    }
                }
            }
        };
        self.wins.iter().for_each(|w| consider(&w.rect));
        self.mons.iter().for_each(|m| consider(&m.rect));
        self.snapped = (bx.0 <= reach, by.0 <= reach);
        (
            if bx.0 <= reach { bx.1 } else { x },
            if by.0 <= reach { by.1 } else { y },
        )
    }

    pub fn moved(&mut self, x: i32, y: i32, mods: Mods) -> Step {
        let before = (self.cx, self.cy, self.hot, self.mode, self.square);
        self.square = mods.shift;
        match self.mode {
            Mode::Hover => {
                (self.cx, self.cy) = (x, y);
                if self.circle() {
                    let scale = self.mon().map_or(1., |m| m.scale);
                    if let Some(rect) = self.trace.push((x, y), scale) {
                        if let Some(valid) = rect.intersect(&self.area) {
                            return self.choose(valid);
                        }
                    }
                }
                self.retarget(false)
            }
            Mode::Pressed { x: px, y: py } => {
                (self.cx, self.cy) = (x, y);
                if (x - px).abs() > DRAG_PX || (y - py).abs() > DRAG_PX {
                    self.mode = Mode::Drag { ax: px, ay: py };
                    self.dragged = true;
                    (self.cx, self.cy) = self.snap(x, y, mods.alt || self.circle());
                }
            }
            Mode::Drag { .. } => (self.cx, self.cy) = self.snap(x, y, mods.alt || self.circle()),
            Mode::Chosen(_) => {
                (self.cx, self.cy) = (x, y);
                if self.hold.is_some() {
                    return self.carry(x, y, mods);
                }
                let was = (self.hot, self.keyed, self.over);
                let act = self.act_at(x, y);
                // A pointer that is off the bar leaves the keyboard's place.
                if act.is_some() || !self.keyed {
                    self.light(act, false)
                }
                self.over = match act {
                    Some(_) => None,
                    None => self.grip_at(x, y),
                };
                // Nothing follows a free pointer once a region is chosen.
                return if was == (self.hot, self.keyed, self.over) {
                    Step::Nothing
                } else {
                    Step::Redraw
                };
            }
        }
        if before == (self.cx, self.cy, self.hot, self.mode, self.square) {
            Step::Nothing
        } else {
            Step::Redraw
        }
    }
    pub fn down(&mut self, x: i32, y: i32) -> Step {
        (self.cx, self.cy) = (x, y);
        if let Mode::Chosen(from) = self.mode {
            if let Some(a) = self.act_at(x, y) {
                self.light(Some(a), false);
                self.armed = Some(a);
                self.armed_t0 = (!self.reduce).then(Instant::now);
                return Step::Redraw;
            }
            self.light(None, false);
            self.over = self.grip_at(x, y);
            if let Some(grip) = self.over {
                self.hold = Some(Hold {
                    grip,
                    from,
                    at: (x, y),
                    moved: false,
                });
                return Step::Redraw;
            }
            // A press anywhere else starts over.
            self.retarget(true);
        }
        self.drawn = false;
        self.trace = Default::default();
        self.mode = Mode::Pressed { x, y };
        Step::Redraw
    }
    pub fn up(&mut self, x: i32, y: i32) -> Step {
        if let Some(a) = self.armed.take() {
            return if self.act_at(x, y) == Some(a) {
                if a == Act::Redraw {
                    return self.right();
                }
                self.act(a)
            } else {
                self.light(self.act_at(x, y), false);
                Step::Redraw
            };
        }
        if let Some(h) = self.hold.take() {
            if h.moved {
                // The tools stood aside, and come back where it is now.
                self.bar_t0 = (!self.reduce).then(Instant::now);
                self.snapped = (false, false);
                self.over = self.grip_at(x, y);
                self.send_plate(true)
            }
            return Step::Redraw;
        }
        match self.mode {
            Mode::Pressed { .. } => match self.target {
                Some(t) => self.choose(self.target_rect(t)),
                None => {
                    self.mode = Mode::Hover;
                    Step::Redraw
                }
            },
            Mode::Drag { .. } => match self.selection() {
                Some(r) if r.w() >= 2 && r.h() >= 2 => {
                    self.drawn = true;
                    self.choose(r)
                }
                _ => {
                    self.mode = Mode::Hover;
                    self.retarget(true);
                    Step::Redraw
                }
            },
            _ => Step::Nothing,
        }
    }
    /// A right click drops a selection, and with none cancels the capture.
    pub fn right(&mut self) -> Step {
        if self.mode == Mode::Hover {
            return Step::Cancel;
        }
        self.mode = Mode::Hover;
        self.trace = Default::default();
        (self.dragged, self.drawn, self.snapped) = (false, false, (false, false));
        (self.armed, self.hold, self.over) = (None, None, None);
        self.light(None, false);
        self.retarget(true);
        Step::Redraw
    }
    /// The keys that go from one thing to the next: Tab through the windows
    /// and displays there are to take, then Tab or the arrows along the bar,
    /// where Enter does what the keyboard is on.
    fn walk(&mut self, key: VIRTUAL_KEY, mods: Mods) -> Option<Step> {
        let back = key == VK_LEFT || (key == VK_TAB && mods.shift);
        let next = |at: Option<usize>, n: usize| match at {
            None if back => n - 1,
            None => 0,
            Some(i) if back => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
        };
        match self.mode {
            Mode::Chosen(_) if matches!(key, VK_TAB | VK_LEFT | VK_RIGHT) => {
                let acts = self.bar()?.buttons.map(|b| b.0);
                let at = acts.iter().position(|a| Some(*a) == self.hot);
                self.light(Some(acts[next(at, acts.len())]), true);
                Some(Step::Redraw)
            }
            Mode::Chosen(_) if self.keyed && matches!(key, VK_RETURN | VK_SPACE) => {
                Some(self.act(self.hot?))
            }
            Mode::Hover if key == VK_TAB && !self.circle() => {
                let windows = self.wins.len();
                let all = windows + self.mons.len();
                if all == 0 {
                    return None;
                }
                let at = self.target.map(|t| match t {
                    Target::Window(i) => i,
                    Target::Monitor(i) => windows + i,
                });
                let i = next(at, all);
                let to = if i < windows {
                    Target::Window(i)
                } else {
                    Target::Monitor(i - windows)
                };
                (self.cx, self.cy) = self.target_rect(to).center();
                self.aim(Some(to), false);
                Some(Step::Redraw)
            }
            _ => None,
        }
    }
    pub fn key(&mut self, vk: u16, mods: Mods) -> Step {
        if vk == VK_ESCAPE.0 {
            return Step::Cancel;
        }
        // What is in the hand is let go of before anything is done with it.
        if self.hold.is_some() {
            return Step::Nothing;
        }
        let key = VIRTUAL_KEY(vk);
        if let Some(step) = self.nudge(key, mods).or_else(|| self.walk(key, mods)) {
            return step;
        }
        let letter = |c: char| vk == c as u16;
        if self.circle() {
            if letter('R') {
                if self.mode == Mode::Hover {
                    self.trace = Default::default();
                    return Step::Redraw;
                }
                return self.right();
            }
            if matches!(self.mode, Mode::Chosen(_)) {
                return match vk as u8 {
                    b'A' => self.act(self.ask_image()),
                    b'D' => self.act(Act::Dictate),
                    b'C' => self.act(Act::Copy),
                    b'T' => self.act(Act::Ocr),
                    b'P' => self.act(Act::Pin),
                    _ => Step::Nothing,
                };
            }
        }
        match self.mode {
            Mode::Chosen(_) if vk == VK_RETURN.0 || letter('C') => self.act(Act::Copy),
            Mode::Chosen(_) if letter('S') => self.act(Act::Shelf),
            Mode::Chosen(_) if letter('A') => self.act(Act::Annotate),
            Mode::Chosen(_) if letter('R') => self.act(Act::Record),
            Mode::Chosen(_) if letter('T') || letter('O') => self.act(Act::Ocr),
            Mode::Chosen(_) if letter('P') => self.act(Act::Pin),
            Mode::Hover if vk == VK_RETURN.0 || vk == VK_SPACE.0 => match self.target {
                Some(t) => self.choose(self.target_rect(t)),
                None => Step::Nothing,
            },
            Mode::Drag { .. } if self.square != mods.shift => {
                self.square = mods.shift;
                Step::Redraw
            }
            _ => Step::Nothing,
        }
    }
    fn choose(&mut self, r: Rect) -> Step {
        if r.w() < 1 || r.h() < 1 {
            self.mode = Mode::Hover;
            return Step::Redraw;
        }
        if self.intent == Intent::Text {
            return Step::Done(r, Act::Ocr);
        }
        if self.intent == Intent::Record {
            return Step::Done(r, Act::Record);
        }
        self.mode = Mode::Chosen(r);
        self.bar_t0 = (!self.reduce).then(Instant::now);
        self.snapped = (false, false);
        self.light(self.act_at(self.cx, self.cy), false);
        self.send_plate(true);
        Step::Redraw
    }
    fn act(&self, a: Act) -> Step {
        match (a, self.mode) {
            (Act::Cancel, _) => Step::Cancel,
            (a, Mode::Chosen(r)) => Step::Done(r, a),
            _ => Step::Nothing,
        }
    }

    fn acts(&self) -> [Act; 7] {
        if self.circle() {
            [
                self.ask_image(),
                Act::Dictate,
                Act::Copy,
                Act::Ocr,
                Act::Pin,
                Act::Redraw,
                Act::Cancel,
            ]
        } else {
            Act::ALL
        }
    }
    /// Keep the tools on one line on narrow, scaled displays.
    fn bar_scale(&self, m: &Monitor) -> f32 {
        let whole: f32 = self.acts().map(|a| a.width() + 10.0).iter().sum();
        m.scale.min(m.rect.w() as f32 / (whole + 24.0))
    }
    /// Place the actions below the selection, above if there is no room,
    /// or inside the selection if it spans most of the display. They stand
    /// aside while the region is in the hand.
    pub fn bar(&self) -> Option<Bar> {
        let Mode::Chosen(sel) = self.mode else {
            return None;
        };
        if self.hold.is_some_and(|h| h.moved) {
            return None;
        }
        let mon = self.mon_of(&sel)?;
        let s = self.bar_scale(mon);
        let px = |v: f32| (v * s).round() as i32;
        let (pad, gap, h, edge, off) = (px(PAD), px(2.0), px(44.0), px(8.0), px(14.0));
        let actions = self.acts();
        let widths = actions.map(|a| px(a.width()));
        // Room for the hairline that parts one group from the next.
        let part = |a: Act| if a.opens_group() { px(8.0) } else { 0 };
        let w = pad * 2
            + widths.iter().sum::<i32>()
            + gap * (Act::ALL.len() as i32 - 1)
            + actions.iter().map(|a| part(*a)).sum::<i32>();
        let m = mon.rect;
        let mut y = sel.b + off;
        if y + h > m.b - edge {
            y = sel.t - off - h;
            if y < m.t + edge {
                y = sel.b - off - h
            }
        }
        let y = y.clamp(m.t + edge, (m.b - edge - h).max(m.t + edge));
        let x = (sel.r - w).clamp(m.l + edge, (m.r - edge - w).max(m.l + edge));
        let mut at = x + pad;
        let buttons = std::array::from_fn(|i| {
            at += part(actions[i]);
            let r = Rect {
                l: at,
                t: y + pad,
                r: at + widths[i],
                b: y + h - pad,
            };
            at += widths[i] + gap;
            (actions[i], r)
        });
        Some(Bar {
            rect: Rect {
                l: x,
                t: y,
                r: x + w,
                b: y + h,
            },
            region: sel,
            buttons,
        })
    }
    pub fn act_at(&self, x: i32, y: i32) -> Option<Act> {
        self.bar()?
            .buttons
            .iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(a, _)| *a)
    }
    /// Where the size pill of `w` by `h` pixels goes: above the region's
    /// top-left corner, else inside it, else clear of the action bar. The
    /// first place that is whole on the monitor and off the bar is taken.
    pub fn pill(&self, w: i32, h: i32) -> Option<(i32, i32)> {
        let sel = self.selection()?;
        let mon = self.mon_of(&sel)?;
        let (s, m) = (mon.scale, mon.rect);
        let off = (8.0 * s).round() as i32;
        let bar = self.bar().map(|b| b.rect);
        let x = |x: i32| x.clamp(m.l + 4, (m.r - 4 - w).max(m.l + 4));
        let inside = (x(sel.l + off), (sel.t + off).min(m.b - 4 - h));
        let mut places = vec![(x(sel.l), sel.t - off - h), inside];
        if let Some(b) = bar {
            places.extend([(x(b.l), b.b + off), (x(b.l), b.t - off - h)])
        }
        let fits = |p: &(i32, i32)| {
            let r = Rect {
                l: p.0,
                t: p.1,
                r: p.0 + w,
                b: p.1 + h,
            };
            p.1 >= m.t + 4 && r.b <= m.b - 4 && bar.is_none_or(|b| r.intersect(&b).is_none())
        };
        Some(places.iter().copied().find(fits).unwrap_or(inside))
    }
    /// Where the loupe of `w` by `h` pixels goes while a corner is being
    /// placed: beside the pointer and outside the region, else on another
    /// side of it, whole on the monitor and off the size pill.
    fn loupe(&self, w: i32, h: i32, pill: Option<Rect>) -> Option<(i32, i32)> {
        let from = match (self.mode, self.hold) {
            _ if self.circle() => return None,
            // An edge in the hand is set as exactly as it was drawn.
            (Mode::Chosen(_), Some(h)) if h.moved && h.grip != Grip::BODY => {
                let far = |g: i8, lo: i32, hi: i32| if g < 0 { hi } else { lo };
                let Grip(gx, gy) = h.grip;
                (far(gx, h.from.l, h.from.r), far(gy, h.from.t, h.from.b))
            }
            (Mode::Chosen(_), _) => return None,
            (Mode::Drag { ax, ay }, _) => (ax, ay),
            _ => (self.cx, self.cy),
        };
        let mon = self.mon()?;
        let (m, off) = (mon.rect, (22.0 * mon.scale).round() as i32);
        let (left, up) = (self.cx < from.0, self.cy < from.1);
        let place = |left: bool, up: bool| {
            (
                if left {
                    self.cx - off - w
                } else {
                    self.cx + off
                },
                if up { self.cy - off - h } else { self.cy + off },
            )
        };
        let places = [
            place(left, up),
            place(!left, up),
            place(left, !up),
            place(!left, !up),
        ];
        // On a short display it slides along the pointer's side instead, and
        // in a corner it makes way for the size.
        let along = |(x, y): (i32, i32)| (x, y.clamp(m.t, (m.b - h).max(m.t)));
        let under = |(x, y): (i32, i32)| (x, pill.map_or(y, |p| p.b + off));
        let over = |(x, y): (i32, i32)| (x, pill.map_or(y, |p| p.t - off - h));
        let places = places
            .into_iter()
            .chain(places.map(along))
            .chain(places.map(under))
            .chain(places.map(over));
        let fits = |p: &(i32, i32)| {
            let r = Rect {
                l: p.0,
                t: p.1,
                r: p.0 + w,
                b: p.1 + h,
            };
            r.intersect(&m) == Some(r) && pill.is_none_or(|b| r.intersect(&b).is_none())
        };
        places.into_iter().find(fits)
    }
}

/// The scene drawn on the CPU over `frame`, which must be the scene's area:
/// what the overlay shows, as a picture.
pub fn still(scene: &Scene, frame: &Frame) -> Option<Image> {
    still_at(scene, frame, None)
}

/// The same at a moment: `None` is everything settled.
pub fn still_at(scene: &Scene, frame: &Frame, now: Option<Instant>) -> Option<Image> {
    if frame.rect != scene.area {
        return None;
    }
    on_cpu(frame, |g, rt, bmp| unsafe {
        rt.BeginDraw();
        paint(scene, g, rt, bmp, now);
        rt.EndDraw(None, None)
    })
}
/// Milliseconds each of `count` frames takes there, one after another. The
/// first makes what the rest keep, as an overlay's first frame does.
#[cfg(test)]
pub(crate) fn timed(scene: &Scene, frame: &Frame, count: usize) -> Vec<f64> {
    let mut all = vec![];
    on_cpu(frame, |g, rt, bmp| unsafe {
        for _ in 0..count {
            let t = Instant::now();
            rt.BeginDraw();
            paint(scene, g, rt, bmp, None);
            rt.EndDraw(None, None)?;
            all.push(t.elapsed().as_secs_f64() * 1000.)
        }
        Ok(())
    });
    all
}
fn on_cpu(
    frame: &Frame,
    draw: impl FnOnce(&Gfx, &ID2D1RenderTarget, &ID2D1Bitmap) -> windows::core::Result<()>,
) -> Option<Image> {
    let (w, h) = (frame.rect.w(), frame.rect.h());
    let g = Gfx::alone().ok()?;
    unsafe {
        let dc = CreateCompatibleDC(None);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let mut out = None;
        if let Ok(dib) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, dib.into());
            let drawn = (|| -> windows::core::Result<()> {
                let target = g.software()?;
                target.BindDC(
                    dc,
                    &RECT {
                        left: 0,
                        top: 0,
                        right: w,
                        bottom: h,
                    },
                )?;
                let rt: ID2D1RenderTarget = target.cast()?;
                let bmp = rt.CreateBitmap(
                    D2D_SIZE_U {
                        width: w as u32,
                        height: h as u32,
                    },
                    Some(frame.pixels.as_ptr() as _),
                    w as u32 * 4,
                    &D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_IGNORE,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                    },
                )?;
                draw(&g, &rt, &bmp)
            })();
            if drawn.is_ok() && !bits.is_null() {
                let mut pixels =
                    std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
                super::frame::opaque(&mut pixels);
                out = Some(Image {
                    width: w as u32,
                    height: h as u32,
                    pixels,
                });
            }
            SelectObject(dc, old);
            let _ = DeleteObject(dib.into());
        }
        let _ = DeleteDC(dc);
        out
    }
}

// ---------------------------------------------------------------------------
// The window

enum Source {
    Gpu(Grab),
    Cpu(Frame),
}

struct Overlay {
    hwnd: HWND,
    scene: Scene,
    gfx: Gfx,
    gpu: Gpu,
    swap: IDXGISwapChain1,
    bmp: ID2D1Bitmap,
    source: Source,
    prev_fg: HWND,
    /// It took the keyboard, so losing it ends the capture.
    active: bool,
    /// Where a picture that is kept goes to.
    keep: Option<Rect>,
}
impl Overlay {
    /// Draws the scene as it is now, and answers the moment it drew: what
    /// is still easing at that moment needs another frame.
    fn paint(&self) -> Instant {
        let now = Instant::now();
        let Some(dc) = self.gpu.dc() else { return now };
        let Ok(rt) = dc.cast::<ID2D1RenderTarget>() else {
            return now;
        };
        unsafe {
            rt.BeginDraw();
            paint(&self.scene, &self.gfx, &rt, &self.bmp, Some(now));
            let _ = rt.EndDraw(None, None);
        }
        self.gpu.present(&self.swap);
        now
    }
    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}

thread_local! {
    static OV: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

pub fn is_open() -> bool {
    OV.with(|o| o.try_borrow().map_or(true, |o| o.is_some()))
}
/// The overlay's window while it is open.
pub fn hwnd() -> Option<HWND> {
    OV.with(|o| o.try_borrow().ok()?.as_ref().map(|o| o.hwnd))
}
/// The scene's mode while the overlay is open.
pub fn mode() -> Option<Mode> {
    OV.with(|o| o.try_borrow().ok()?.as_ref().map(|o| o.scene.mode))
}
/// Where the action bar's buttons are, while a region is chosen.
pub fn bar() -> Option<Bar> {
    OV.with(|o| o.try_borrow().ok()?.as_ref().and_then(|o| o.scene.bar()))
}
/// The button the keyboard is on.
pub fn keyed() -> Option<Act> {
    OV.with(|o| {
        let slot = o.try_borrow().ok()?;
        let scene = &slot.as_ref()?.scene;
        scene.hot.filter(|_| scene.keyed)
    })
}
/// Do what a button does, for a screen reader.
pub fn press(act: Act) {
    let step = OV.with(|o| {
        let slot = o.try_borrow().ok()?;
        Some(slot.as_ref()?.scene.act(act))
    });
    match step {
        Some(Step::Done(r, act)) => finish(Some((r, act))),
        Some(Step::Cancel) => finish(None),
        _ => {}
    }
}
/// What the overlay's window says of itself to a screen reader, and what is
/// told when that window is destroyed.
type Describe = (fn(HWND, WPARAM, LPARAM) -> Option<LRESULT>, fn(HWND));
thread_local! {
    static DESCRIBE: std::cell::Cell<Option<Describe>> = const { std::cell::Cell::new(None) };
}
/// Set by the shell, which knows how to describe every surface of its own.
pub fn describe_with(object: fn(HWND, WPARAM, LPARAM) -> Option<LRESULT>, gone: fn(HWND)) {
    DESCRIBE.set(Some((object, gone)))
}

pub struct Opts {
    pub intent: Intent,
    /// What the shell draws with. The overlay is drawn in what it wears: see
    /// `gfx::wear`.
    pub renderer: Rc<Renderer>,
    pub speed: AnimationSpeed,
    pub fades: bool,
    /// Where a picture that is copied or kept goes to, on screen. Without it
    /// the picture goes nowhere that can be seen.
    pub keep: Option<Rect>,
    /// Take the keyboard. Off, the overlay shows without activating and
    /// answers only what is sent to its window.
    pub activate: bool,
}

/// How an overlay came up: what took the frame, and how long each part was.
#[derive(Clone, Copy, Debug)]
pub struct Opened {
    pub via: Via,
    pub warp: bool,
    pub area: Rect,
    pub device_ms: f64,
    pub grab_ms: f64,
    pub shown_ms: f64,
}

/// Freezes every monitor and opens the overlay over them. How it ends
/// arrives as an `Event`.
pub fn open(o: Opts) -> Result<Opened, String> {
    if is_open() {
        return Err("A capture is already open.".into());
    }
    // A picture still on its way from the last one is not in this one.
    flight::end();
    let t0 = Instant::now();
    let mons = super::frame::monitors();
    if mons.is_empty() {
        return Err("No display to capture.".into());
    }
    let text = |e: windows::core::Error| format!("The capture could not start ({})", e.message());
    let gfx = Gfx::new(o.renderer.clone()).map_err(text)?;
    let gpu = Gpu::new(Some(&gfx.d2d)).map_err(text)?;
    let device_ms = ms(t0);
    let built = unsafe { build(&o, mons, &gpu, t0) };
    let (mut ov, mut opened) = match built {
        Ok((parts, opened)) => (
            Overlay {
                hwnd: parts.hwnd,
                scene: parts.scene,
                gfx,
                gpu,
                swap: parts.swap,
                bmp: parts.bmp,
                source: parts.source,
                prev_fg: parts.prev_fg,
                active: false,
                keep: o.keep,
            },
            opened,
        ),
        Err(e) => {
            gpu.release();
            return Err(e);
        }
    };
    opened.device_ms = device_ms;
    unsafe {
        // Shown while still cloaked, drawn, then uncloaked: the first frame
        // anyone sees is the finished one.
        let hwnd = ov.hwnd;
        let _ = ShowWindow(
            hwnd,
            if o.activate {
                SW_SHOW
            } else {
                SW_SHOWNOACTIVATE
            },
        );
        ov.scene.born = (!ov.scene.reduce).then(Instant::now);
        let drawn = ov.paint();
        if ov.scene.moving(drawn) {
            ov.invalidate()
        }
        let off: BOOL = false.into();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &off as *const _ as _, 4);
        opened.shown_ms = ms(t0);
        ov.active = o.activate;
        OV.with(|slot| *slot.borrow_mut() = Some(ov));
        if o.activate {
            force_foreground(hwnd)
        }
    }
    Ok(opened)
}

fn ms(t0: Instant) -> f64 {
    t0.elapsed().as_secs_f64() * 1000.0
}

struct Parts {
    hwnd: HWND,
    scene: Scene,
    swap: IDXGISwapChain1,
    bmp: ID2D1Bitmap,
    source: Source,
    prev_fg: HWND,
}

unsafe fn build(
    o: &Opts,
    mons: Vec<Monitor>,
    gpu: &Gpu,
    t0: Instant,
) -> Result<(Parts, Opened), String> {
    let area = bounds(&mons);
    let before = Instant::now();
    // The captured texture stays on the GPU and is drawn as it is; only the
    // region that is chosen is ever read back.
    let (source, via) = match gpu.grab(&mons) {
        Ok(g) => (Source::Gpu(g), Via::Capture),
        Err(_) => match super::frame::bitblt(area) {
            Some(f) => (Source::Cpu(f), Via::BitBlt),
            None => return Err("The screen could not be read.".into()),
        },
    };
    let grab_ms = ms(before);
    let wins = super::frame::windows();
    let prev_fg = GetForegroundWindow();
    let hinst = GetModuleHandleW(None).map_err(|e| e.message())?;
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wndproc),
        hInstance: hinst.into(),
        hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
        lpszClassName: CLASS,
        ..Default::default()
    };
    // Registering twice fails harmlessly: the class is already there.
    RegisterClassExW(&wc);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        CLASS,
        w!("Sable capture"),
        WS_POPUP,
        area.l,
        area.t,
        area.w(),
        area.h(),
        None,
        None,
        Some(hinst.into()),
        None,
    )
    .map_err(|e| e.message())?;
    // Cloaked until the first frame is drawn, so it never flashes empty, and
    // no system border/frame or opening animation: the frozen desktop must appear in place.
    platform_win::frameless(hwnd);
    let on: BOOL = true.into();
    let _ = DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &on as *const _ as _, 4);
    let surface = (|| -> windows::core::Result<_> {
        let swap = gpu.surface(hwnd, area.w() as u32, area.h() as u32)?;
        let bmp = match &source {
            Source::Gpu(g) => gpu.bitmap(g)?,
            Source::Cpu(f) => gpu.upload(area.w() as u32, area.h() as u32, &f.pixels)?,
        };
        Ok((swap, bmp))
    })();
    let (swap, bmp) = match surface {
        Ok(v) => v,
        Err(e) => {
            if let Some(dc) = gpu.dc() {
                dc.SetTarget(None)
            }
            let _ = DestroyWindow(hwnd);
            return Err(e.message());
        }
    };
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let warp = gpu.warp;
    let mut scene = Scene::new(mons, wins, o.intent, p.x, p.y);
    scene.reduce = crate::reduced() || !o.fades;
    scene.speed = o.speed;
    Ok((
        Parts {
            hwnd,
            scene,
            swap,
            bmp,
            source,
            prev_fg,
        },
        Opened {
            via,
            warp,
            area,
            device_ms: 0.0,
            grab_ms,
            shown_ms: ms(t0),
        },
    ))
}

/// SetForegroundWindow can be refused when the request does not come
/// straight from input; the shortcut gives this process the right, and a
/// no-op Alt tap covers a click on the Dock.
unsafe fn force_foreground(hwnd: HWND) {
    if !SetForegroundWindow(hwnd).as_bool() {
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_MENU,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        SendInput(
            &[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)],
            size_of::<INPUT>() as i32,
        );
        let _ = SetForegroundWindow(hwnd);
    }
    let _ = SetFocus(Some(hwnd));
}

/// Closes the overlay with nothing taken.
pub fn cancel() {
    finish(None)
}

fn finish(result: Option<(Rect, Act)>) {
    let Some(ov) = OV.with(|o| o.try_borrow_mut().ok().and_then(|mut o| o.take())) else {
        return;
    };
    let Overlay {
        hwnd,
        scene,
        gfx,
        gpu,
        swap,
        bmp,
        source,
        prev_fg,
        active,
        keep,
    } = ov;
    let shot = result.and_then(|(rect, act)| {
        let mut image = match &source {
            Source::Gpu(g) => gpu.read(g, rect).ok(),
            Source::Cpu(f) => f.crop(rect),
        }?;
        if !scene.trace.mask(&mut image, rect) {
            return None;
        }
        Some(Event::Shot { image, rect, act })
    });
    // The picture lifts off the very spot it was taken from, so it is up
    // before the frozen desktop under it goes.
    let kept = matches!(result, Some((_, Act::Copy | Act::Shelf)));
    let flying = match (&shot, keep) {
        (Some(Event::Shot { image, rect, .. }), Some(to)) if kept && !scene.reduce => {
            flight::Flight::new(&gpu, &gfx, image, *rect, to, scene.speed).ok()
        }
        _ => None,
    };
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = DestroyWindow(hwnd);
        // Hand the keyboard back to whatever was being worked in.
        if active && !prev_fg.is_invalid() {
            let _ = SetForegroundWindow(prev_fg);
        }
    }
    // Everything made from the device goes first; then the device itself,
    // now, with nothing keeping it warm.
    drop((bmp, swap, source, scene, gfx));
    match flying {
        // It has the device until it lands.
        Some(flight) => flight.go(gpu),
        None => {
            gpu.release();
        }
    }
    emit(shot.unwrap_or(Event::Cancelled));
}

fn point(l: LPARAM) -> (i32, i32) {
    (
        (l.0 & 0xffff) as i16 as i32,
        ((l.0 >> 16) & 0xffff) as i16 as i32,
    )
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match (msg, DESCRIBE.get()) {
        (WM_GETOBJECT, Some((object, _))) => {
            if let Some(answer) = object(hwnd, wp, lp) {
                return answer;
            }
        }
        (WM_DESTROY, Some((_, gone))) => gone(hwnd),
        _ => {}
    }
    let step = OV.with(|o| {
        // A call made while handling a message (ReleaseCapture, ShowWindow)
        // can send another straight back; that one takes the default.
        let Ok(mut slot) = o.try_borrow_mut() else {
            return None;
        };
        let ov = slot.as_mut().filter(|ov| ov.hwnd == hwnd)?;
        let (ox, oy) = (ov.scene.area.l, ov.scene.area.t);
        let mods = Mods {
            shift: GetKeyState(VK_SHIFT.0 as i32) < 0,
            alt: GetKeyState(VK_MENU.0 as i32) < 0,
        };
        let step = match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                let drawn = ov.paint();
                let _ = EndPaint(hwnd, &ps);
                // Judged at the moment it drew, so the last frame of an
                // ease is always the settled one.
                if ov.scene.moving(drawn) {
                    ov.invalidate()
                }
                Step::Nothing
            }
            WM_MOUSEMOVE => {
                let (x, y) = point(lp);
                let step = ov.scene.moved(x + ox, y + oy, mods);
                // Windows asked for the pointer's shape before it told of the
                // move, so it is set again for where the pointer is now.
                SetCursor(LoadCursorW(None, ov.scene.cursor()).ok());
                step
            }
            WM_LBUTTONDOWN => {
                let (x, y) = point(lp);
                SetCapture(hwnd);
                ov.scene.down(x + ox, y + oy)
            }
            WM_LBUTTONUP => {
                let (x, y) = point(lp);
                let _ = ReleaseCapture();
                ov.scene.up(x + ox, y + oy)
            }
            WM_RBUTTONDOWN => {
                let _ = ReleaseCapture();
                ov.scene.right()
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                let down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
                let vk = wp.0 as u16;
                if ov.scene.circle()
                    && vk != VK_ESCAPE.0
                    && (mods.alt
                        || mods.shift
                        || GetKeyState(VK_CONTROL.0 as i32) < 0
                        || (lp.0 & (1 << 30)) != 0)
                {
                    Step::Nothing
                } else if down || vk == VK_SHIFT.0 {
                    ov.scene.key(vk, mods)
                } else {
                    Step::Nothing
                }
            }
            // Alt+Tab or a click elsewhere ends the capture.
            WM_ACTIVATE if ov.active && (wp.0 & 0xffff) as u32 == WA_INACTIVE => Step::Cancel,
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(None, ov.scene.cursor()).ok());
                return Some((Step::Nothing, 1));
            }
            WM_ERASEBKGND => return Some((Step::Nothing, 1)),
            _ => return None,
        };
        if step == Step::Redraw {
            ov.invalidate()
        }
        Some((step, 0))
    });
    match step {
        Some((Step::Done(r, act), _)) => {
            finish(Some((r, act)));
            LRESULT(0)
        }
        Some((Step::Cancel, _)) => {
            finish(None);
            LRESULT(0)
        }
        Some((_, code)) => LRESULT(code),
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::paint::{hint_alpha, LOUPE};
    use super::*;

    fn mon(l: i32, r: i32, scale: f32) -> Monitor {
        Monitor {
            rect: Rect {
                l,
                t: 0,
                r,
                b: 1440,
            },
            work: Rect {
                l,
                t: 0,
                r,
                b: 1392,
            },
            scale,
            hmon: 0,
        }
    }
    fn win(l: i32, t: i32, r: i32, b: i32, title: &str) -> Win {
        Win {
            rect: Rect { l, t, r, b },
            title: title.into(),
        }
    }
    fn scene(intent: Intent) -> Scene {
        Scene::new(
            vec![mon(0, 2560, 1.0), mon(2560, 5120, 1.0)],
            vec![
                win(300, 200, 1100, 800, "Front"),
                win(200, 100, 1500, 900, "Behind"),
            ],
            intent,
            50,
            50,
        )
    }
    const NONE: Mods = Mods {
        shift: false,
        alt: false,
    };

    /// Without a pointer: Tab picks a window, then a display, Enter takes it,
    /// and Tab or the arrows walk the tools that then stand under it.
    #[test]
    fn a_capture_can_be_made_from_the_keyboard() {
        let mut s = scene(Intent::Capture);
        let press =
            |s: &mut Scene, key: VIRTUAL_KEY, shift| s.key(key.0, Mods { shift, alt: false });
        assert_eq!(s.target, Some(Target::Monitor(0)));
        for want in [
            Target::Monitor(1),
            Target::Window(0),
            Target::Window(1),
            Target::Monitor(0),
        ] {
            assert_eq!(press(&mut s, VK_TAB, false), Step::Redraw);
            assert_eq!(s.target, Some(want));
        }
        press(&mut s, VK_TAB, true);
        press(&mut s, VK_TAB, true);
        assert_eq!(s.target, Some(Target::Window(0)));
        press(&mut s, VK_RETURN, false);
        assert_eq!(s.selection(), Some(s.wins[0].rect));
        // No tool has the keyboard until a key goes to one.
        assert!(!s.keyed);
        press(&mut s, VK_RIGHT, false);
        assert_eq!((s.hot, s.keyed), (Some(Act::ALL[0]), true));
        press(&mut s, VK_LEFT, false);
        assert_eq!(s.hot, Some(Act::Cancel));
        press(&mut s, VK_TAB, false);
        assert_eq!(s.hot, Some(Act::ALL[0]));
        press(&mut s, VK_TAB, false);
        let act = s.hot.unwrap();
        let mut other = scene(Intent::Capture);
        other.mode = s.mode;
        assert_eq!(press(&mut s, VK_SPACE, false), other.act(act));
        // A nudged mouse leaves the keyboard its place. The pointer takes
        // over once it is on a tool, even on the same one.
        assert_eq!(s.moved(10, 10, NONE), Step::Nothing);
        assert_eq!((s.hot, s.keyed), (Some(act), true));
        let bar = s.bar().unwrap();
        let (x, y) = bar.buttons.iter().find(|b| b.0 == act).unwrap().1.center();
        assert_eq!(s.moved(x, y, NONE), Step::Redraw);
        assert_eq!((s.hot, s.keyed), (Some(act), false));
    }

    /// The overlay covers both displays, and what is under the pointer is
    /// what a click takes: the front window, then the one behind, then the
    /// display.
    #[test]
    fn circle_only_submits_an_explicit_action_and_can_redraw() {
        let mut s = scene(Intent::Circle { cloud: true });
        s.down(32, 32);
        assert_eq!(s.up(32, 32), Step::Redraw);
        assert_eq!(s.selection(), None);
        for i in 0..=64 {
            let a = std::f32::consts::TAU * i as f32 / 64.;
            s.moved(
                400 + (150. * a.cos()) as i32,
                450 + (90. * a.sin()) as i32,
                NONE,
            );
        }
        let rect = s.selection().unwrap();
        assert_eq!(s.key(VK_RETURN.0, NONE), Step::Nothing);
        assert_eq!(
            s.key(b'A' as u16, NONE),
            Step::Done(rect, Act::AskImage { cloud: true })
        );
        assert_eq!(s.key(b'D' as u16, NONE), Step::Done(rect, Act::Dictate));
        assert_eq!(s.key(b'R' as u16, NONE), Step::Redraw);
        assert!(s.selection().is_none() && s.trace.points.is_empty());
        s.down(52, 62);
        s.moved(320, 245, NONE);
        s.up(320, 245);
        assert_eq!(
            s.selection(),
            Some(Rect {
                l: 52,
                t: 62,
                r: 320,
                b: 245
            })
        );
        assert!(!s.trace.closed);
        assert_eq!(s.key(VK_ESCAPE.0, NONE), Step::Cancel);
    }
    #[test]
    fn the_circle_hint_leaves_once_the_pointer_sets_off() {
        assert_eq!(hint_alpha(0., false), 1.);
        assert_eq!(hint_alpha(70., false), 1.);
        let mid = hint_alpha(145., false);
        assert!((mid - 0.5).abs() < 0.01, "{mid}");
        assert!(hint_alpha(120., false) > mid && mid > hint_alpha(180., false));
        assert_eq!(hint_alpha(220., false), 0.);
        assert_eq!(hint_alpha(4000., false), 0.);
        // A dragged box is drawn under the hint, so it goes at once.
        assert_eq!(hint_alpha(0., true), 0.);

        let mut trail = crate::circle::Trace::default();
        assert_eq!(trail.travel(), 0.);
        for x in 0..=100 {
            trail.push((x * 2, 40), 1.);
        }
        assert!((trail.travel() - 200.).abs() < 0.5, "{}", trail.travel());
    }
    #[test]
    fn circle_actions_fit_a_narrow_scaled_display() {
        let mut s = Scene::new(
            vec![mon(-960, 0, 2.)],
            vec![],
            Intent::Circle { cloud: false },
            -640,
            240,
        );
        s.down(-800, 40);
        s.moved(-210, 110, NONE);
        s.up(-210, 110);
        let bar = s.bar().unwrap();
        assert!(bar.rect.l >= -960 && bar.rect.r <= 0);
        let (x, y) = bar.buttons[0].1.center();
        s.down(x, y);
        assert!(matches!(
            s.up(x, y),
            Step::Done(_, Act::AskImage { cloud: false })
        ));
    }
    #[test]
    fn targets_follow_the_pointer_across_displays() {
        let mut s = scene(Intent::Capture);
        assert_eq!(
            s.area,
            Rect {
                l: 0,
                t: 0,
                r: 5120,
                b: 1440
            }
        );
        assert_eq!(s.highlight(None), s.mons[0].rect);
        assert_eq!(s.moved(400, 300, NONE), Step::Redraw);
        assert_eq!(s.highlight(None), s.wins[0].rect);
        assert!(s.gliding(Instant::now()));
        s.moved(250, 150, NONE);
        assert_eq!(s.highlight(None), s.wins[1].rect);
        s.moved(4000, 700, NONE);
        assert_eq!(s.highlight(None), s.mons[1].rect);
        // Across the bezel the highlight jumps: nothing streaks.
        assert!(!s.gliding(Instant::now()));
        assert_eq!(s.moved(4000, 700, NONE), Step::Nothing);
        // A click takes the target and offers the bar.
        s.moved(400, 300, NONE);
        s.down(400, 300);
        assert_eq!(s.up(400, 300), Step::Redraw);
        assert_eq!(s.mode(), Mode::Chosen(s.wins[0].rect));
    }

    /// A drag draws a region across the seam between displays, the bar
    /// offers every action, and each is reached by click and by key.
    #[test]
    fn a_region_across_the_seam_offers_the_bar() {
        let mut s = scene(Intent::Capture);
        s.down(2400, 400);
        // Under the threshold nothing is drawn yet.
        assert_eq!(s.moved(2403, 402, NONE), Step::Redraw);
        assert_eq!(s.selection(), None);
        let free = Mods {
            shift: false,
            alt: true,
        };
        s.moved(2700, 620, free);
        let want = Rect {
            l: 2400,
            t: 400,
            r: 2700,
            b: 620,
        };
        assert_eq!(s.selection(), Some(want));
        assert_eq!(s.up(2700, 620), Step::Redraw);
        assert_eq!(s.mode(), Mode::Chosen(want));
        let bar = s.bar().unwrap();
        assert_eq!(bar.buttons.map(|b| b.0), Act::ALL);
        // Whole on one display, below the region, buttons in order and
        // apart from each other.
        let m = s.mon_of(&want).unwrap().rect;
        assert_eq!(bar.rect.intersect(&m), Some(bar.rect));
        assert!(bar.rect.t >= want.b);
        for pair in bar.buttons.windows(2) {
            assert!(pair[0].1.r <= pair[1].1.l)
        }
        for (act, r) in bar.buttons {
            assert_eq!(bar.rect.intersect(&r), Some(r));
            let (x, y) = r.center();
            assert_eq!(s.act_at(x, y), Some(act));
            // Pointing lights the button; pressing and releasing on it acts.
            s.moved(x, y, NONE);
            assert_eq!(s.hot(), Some(act));
            assert_eq!(s.down(x, y), Step::Redraw);
            let step = s.up(x, y);
            match act {
                Act::Cancel => assert_eq!(step, Step::Cancel),
                a => assert_eq!(step, Step::Done(want, a)),
            }
        }
        // Released off the button, nothing happens.
        let (x, y) = bar.buttons[0].1.center();
        s.down(x, y);
        assert_eq!(s.up(x, y - 200), Step::Redraw);
        assert_eq!(s.mode(), Mode::Chosen(want));
        for (vk, act) in [
            ('C', Act::Copy),
            ('S', Act::Shelf),
            ('A', Act::Annotate),
            ('R', Act::Record),
            ('T', Act::Ocr),
            ('O', Act::Ocr),
            ('P', Act::Pin),
        ] {
            assert_eq!(s.key(vk as u16, NONE), Step::Done(want, act))
        }
        assert_eq!(s.key(VK_RETURN.0, NONE), Step::Done(want, Act::Copy));
        assert_eq!(s.key('X' as u16, NONE), Step::Nothing);
        assert_eq!(s.key(VK_ESCAPE.0, NONE), Step::Cancel);
        // A press off the bar starts a new region; a right click drops it.
        s.down(100, 1000);
        assert_eq!(s.mode(), Mode::Pressed { x: 100, y: 1000 });
        assert_eq!(s.right(), Step::Redraw);
        assert_eq!(s.mode(), Mode::Hover);
        assert_eq!(s.right(), Step::Cancel);
    }

    /// The bar and the size pill stay whole on the display wherever the
    /// region is, and never sit on each other.
    #[test]
    fn bar_and_pill_stay_on_the_display() {
        for scale in [1.0, 1.5] {
            for sel in [
                Rect {
                    l: 0,
                    t: 0,
                    r: 5,
                    b: 5,
                },
                Rect {
                    l: 2400,
                    t: 1300,
                    r: 2560,
                    b: 1440,
                },
                Rect {
                    l: 0,
                    t: 0,
                    r: 2560,
                    b: 1440,
                },
                Rect {
                    l: 900,
                    t: 20,
                    r: 1300,
                    b: 1430,
                },
                Rect {
                    l: 2500,
                    t: 600,
                    r: 2560,
                    b: 640,
                },
            ] {
                let mut s = Scene::new(vec![mon(0, 2560, scale)], vec![], Intent::Capture, 10, 10);
                s.mode = Mode::Chosen(sel);
                let m = s.mons[0].rect;
                let bar = s.bar().unwrap();
                assert_eq!(bar.rect.intersect(&m), Some(bar.rect), "{sel:?}");
                assert_eq!(bar.rect.h(), (44.0 * scale) as i32);
                assert_eq!(bar.region, sel);
                let (w, h) = ((90.0 * scale) as i32, (26.0 * scale) as i32);
                let (x, y) = s.pill(w, h).unwrap();
                let pill = Rect {
                    l: x,
                    t: y,
                    r: x + w,
                    b: y + h,
                };
                assert_eq!(pill.intersect(&m), Some(pill), "{sel:?}");
                assert_eq!(pill.intersect(&bar.rect), None, "{sel:?} at {scale}");
            }
        }
        // Nothing chosen, no bar.
        assert!(scene(Intent::Capture).bar().is_none());
    }

    /// Edges stick to windows and displays, Alt lets go, Shift squares.
    #[test]
    fn snapping_and_squares() {
        let mut s = scene(Intent::Capture);
        s.down(600, 400);
        s.moved(1097, 796, NONE);
        assert_eq!(
            s.selection(),
            Some(Rect {
                l: 600,
                t: 400,
                r: 1100,
                b: 800
            })
        );
        assert_eq!(s.snapped, (true, true));
        s.moved(
            1097,
            796,
            Mods {
                shift: false,
                alt: true,
            },
        );
        assert_eq!(
            s.selection(),
            Some(Rect {
                l: 600,
                t: 400,
                r: 1097,
                b: 796
            })
        );
        let shift = Mods {
            shift: true,
            alt: true,
        };
        s.moved(900, 500, shift);
        assert_eq!(
            s.selection(),
            Some(Rect {
                l: 600,
                t: 400,
                r: 900,
                b: 700
            })
        );
        // Letting Shift go while still dragging redraws the free shape.
        assert_eq!(
            s.key(
                VK_SHIFT.0,
                Mods {
                    shift: false,
                    alt: true
                }
            ),
            Step::Redraw
        );
        // A sliver is not a region.
        s.moved(
            601,
            420,
            Mods {
                shift: false,
                alt: true,
            },
        );
        assert_eq!(s.up(601, 420), Step::Redraw);
        assert_eq!(s.mode(), Mode::Hover);
    }

    /// Opened for text, a selection is read at once: no bar, one step.
    #[test]
    fn text_capture_is_instant() {
        let mut s = scene(Intent::Text);
        s.down(2400, 400);
        s.moved(
            2700,
            620,
            Mods {
                shift: false,
                alt: true,
            },
        );
        let want = Rect {
            l: 2400,
            t: 400,
            r: 2700,
            b: 620,
        };
        assert_eq!(s.up(2700, 620), Step::Done(want, Act::Ocr));
        let mut s = scene(Intent::Text);
        s.moved(400, 300, NONE);
        assert_eq!(
            s.key(VK_RETURN.0, NONE),
            Step::Done(s.wins[0].rect, Act::Ocr)
        );
    }

    /// A chosen region is taken hold of by a band along each edge, wide
    /// enough to be easy, and carried by its middle. The tools stand aside
    /// meanwhile and come back where it ends up.
    #[test]
    fn a_region_is_held_by_its_edges_and_carried_by_its_middle() {
        let mut s = scene(Intent::Capture);
        let free = Mods {
            shift: false,
            alt: true,
        };
        s.down(1200, 500);
        s.moved(1600, 800, free);
        s.up(1600, 800);
        let drawn = s.selection().unwrap();
        for (x, y, grip) in [
            (1200, 500, Grip(-1, -1)),
            (1189, 489, Grip(-1, -1)),
            (1610, 490, Grip(1, -1)),
            (1400, 489, Grip(0, -1)),
            (1400, 511, Grip(0, -1)),
            (1611, 650, Grip(1, 0)),
            (1590, 795, Grip(1, 1)),
            (1400, 650, Grip::BODY),
        ] {
            assert_eq!(s.grip_at(x, y), Some(grip), "{x} {y}");
        }
        assert_eq!(s.grip_at(1187, 650), None);
        // Pointing at an edge says so, and changes the pointer's shape.
        assert_eq!(s.moved(1602, 650, free), Step::Redraw);
        assert_eq!(s.cursor(), IDC_SIZEWE);
        assert_eq!(s.moved(1604, 655, free), Step::Nothing);
        // An edge keeps its distance from the pointer and moves alone.
        s.down(1604, 655);
        assert_eq!(s.moved(1650, 700, free), Step::Redraw);
        assert!(s.bar().is_none(), "the tools stand aside");
        assert!(s.loupe(119, 144, None).is_some());
        assert_eq!(s.up(1650, 700), Step::Redraw);
        assert_eq!(s.selection(), Some(Rect { r: 1646, ..drawn }));
        assert!(s.bar().is_some());
        // A corner is pulled right through to the other side.
        s.down(1200, 500);
        s.moved(1700, 900, free);
        s.up(1700, 900);
        let through = Rect {
            l: 1646,
            t: 800,
            r: 1700,
            b: 900,
        };
        assert_eq!(s.selection(), Some(through));
        // Its middle carries it, never off the desktop. A click does nothing.
        s.down(1672, 850);
        s.up(1673, 851);
        assert_eq!(s.selection(), Some(through));
        s.down(1672, 850);
        s.moved(9000, 840, free);
        s.up(9000, 840);
        let r = s.selection().unwrap();
        assert_eq!((r.r, r.t, r.w(), r.h()), (5120, 790, 54, 100));
        // One taken whole from a window is not carried: a drag draws anew.
        s.right();
        s.moved(400, 300, NONE);
        s.down(400, 300);
        s.up(400, 300);
        assert_eq!(s.grip_at(700, 500), None);
        assert_eq!(s.grip_at(1100, 500), Some(Grip(1, 0)));
        s.down(700, 500);
        assert_eq!(s.mode(), Mode::Pressed { x: 700, y: 500 });
    }
    /// The keyboard does what the handles do, a pixel at a time.
    #[test]
    fn arrows_carry_and_size_a_region() {
        let mut s = scene(Intent::Capture);
        s.moved(400, 300, NONE);
        s.key(VK_RETURN.0, NONE);
        let r = s.selection().unwrap();
        let (alt, shift) = (
            Mods {
                alt: true,
                shift: false,
            },
            Mods {
                alt: false,
                shift: true,
            },
        );
        for (key, mods) in [
            (VK_LEFT, alt),
            (VK_UP, alt),
            (VK_UP, alt),
            (VK_RIGHT, shift),
            (VK_UP, shift),
        ] {
            assert_eq!(s.key(key.0, mods), Step::Redraw)
        }
        let want = Rect {
            l: r.l - 1,
            t: r.t - 2,
            r: r.r,
            b: r.b - 3,
        };
        assert_eq!(s.selection(), Some(want));
        // Without them the arrows walk the tools.
        s.key(VK_RIGHT.0, NONE);
        assert_eq!((s.selection(), s.hot), (Some(want), Some(Act::Copy)));
    }
    /// The plate rests on what Enter does, travels to what is pointed at and
    /// is there from the first frame where nothing moves.
    #[test]
    fn the_plate_travels_between_the_tools() {
        let mut s = scene(Intent::Capture);
        s.down(1200, 500);
        s.moved(1600, 800, NONE);
        s.up(1600, 800);
        let bar = s.bar().unwrap();
        let place = |i: usize| {
            let r = bar.buttons[i].1;
            ((r.l - bar.rect.l) as f32, r.w() as f32)
        };
        assert_eq!(s.plate(None).0, place(0));
        let (x, y) = bar.buttons[4].1.center();
        s.moved(x, y, NONE);
        let t0 = s.plate.t0.expect("it sets off");
        assert_eq!(s.plate(Some(t0)).0, place(0));
        let ((mid, _), speed) = s.plate(Some(t0 + SLIDE / 4));
        assert!(mid > place(0).0 && mid < place(4).0 && speed > 0.0);
        assert_eq!(s.plate(Some(t0 + SLIDE)), (place(4), 0.0));
        assert!(s.moving(t0) && !s.moving(t0 + Duration::from_secs(2)));
        // Off the tools it goes home.
        s.moved(x, y + 200, NONE);
        assert_eq!(s.plate(None).0, place(0));
        s.reduce = true;
        s.moved(x, y, NONE);
        assert_eq!(s.plate(Some(Instant::now())).0, place(4));
    }

    /// The still shows the even dim, the untouched region, the one line round
    /// it and the bar.
    #[test]
    fn still_draws_dim_selection_and_bar() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let m = Monitor {
            rect: Rect {
                l: 0,
                t: 0,
                r: 640,
                b: 400,
            },
            work: Rect {
                l: 0,
                t: 0,
                r: 640,
                b: 400,
            },
            scale: 1.0,
            hmon: 0,
        };
        let frame = Frame::new(m.rect, vec![200; 640 * 400 * 4]).unwrap();
        let mut s = Scene::new(vec![m], vec![], Intent::Capture, 10, 10);
        let sel = Rect {
            l: 100,
            t: 60,
            r: 400,
            b: 220,
        };
        s.mode = Mode::Chosen(sel);
        s.send_plate(true);
        let img = still(&s, &frame).expect("Direct2D draws on the CPU");
        assert_eq!((img.width, img.height), (640, 400));
        let at = |x: usize, y: usize| img.pixels[(y * 640 + x) * 4];
        // Inside the region the desktop is untouched, right up to its edge.
        // Outside it is dimmed, the same everywhere, right up to the line.
        for (x, y) in [(250, 140), (100, 100), (399, 100), (330, 60), (180, 219)] {
            assert_eq!(at(x, y), 200, "{x} {y}");
        }
        let dim = at(600, 20);
        assert!(dim < 120, "{dim}");
        for (x, y) in [(20, 380), (600, 380), (98, 100), (401, 100), (330, 58)] {
            assert_eq!(at(x, y), dim, "{x} {y}");
        }
        for (x, y) in [(99, 100), (400, 100), (330, 59), (180, 220)] {
            assert!(at(x, y) > 215, "{x} {y}: {}", at(x, y));
        }
        // The plate stands under Copy, lighter than the bar it is on.
        let bar = s.bar().unwrap();
        let under = |i: usize| {
            let r = bar.buttons[i].1;
            at(r.l as usize + 5, r.center().1 as usize)
        };
        assert!(under(0) > under(1) + 6, "{} {}", under(0), under(1));
        // A frame that is not the scene's area is refused.
        let other = Frame::new(
            Rect {
                l: 0,
                t: 0,
                r: 2,
                b: 2,
            },
            vec![0; 16],
        )
        .unwrap();
        assert!(still(&s, &other).is_none());
    }

    /// A desktop on which every pixel has a shade of its own.
    fn speckled(area: Rect) -> Frame {
        let pixels = (0..area.w() * area.h())
            .flat_map(|i| {
                let (x, y) = (i % area.w(), i / area.w());
                [
                    (x * 7 % 256) as u8,
                    (y * 11 % 256) as u8,
                    ((x + y) * 5 % 256) as u8,
                    255,
                ]
            })
            .collect();
        Frame::new(area, pixels).unwrap()
    }
    /// The loupe holds the pixels round the pointer, each a whole block of
    /// screen pixels in the pixel's exact shade, and is gone with the drag.
    #[test]
    fn the_loupe_is_exact() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = mon(0, 640, 1.0);
        m.rect.b = 400;
        let area = m.rect;
        let frame = speckled(area);
        for scale in [1.0, 1.5] {
            m.scale = scale;
            let cell = (7.0 * scale).round() as i32;
            let (side, foot) = (LOUPE * cell, (25.0 * scale).round() as i32);
            let mut s = Scene::new(vec![m.clone()], vec![], Intent::Capture, 120, 90);
            let (x, y) = s.loupe(side, side + foot, None).unwrap();
            let img = still(&s, &frame).unwrap();
            let shade = |x: i32, y: i32| {
                let i = ((y * 640 + x) * 4) as usize;
                [img.pixels[i + 2], img.pixels[i + 1], img.pixels[i]]
            };
            for (i, j) in [(2, 2), (4, 13), (8, 8), (12, 5), (15, 15)] {
                let want = frame.pixel(120 - LOUPE / 2 + i, 90 - LOUPE / 2 + j);
                for (dx, dy) in [(1, 1), (cell - 1, 1), (1, cell - 1), (cell / 2, cell / 2)] {
                    let at = (x + i * cell + dx, y + j * cell + dy);
                    assert_eq!(Some(shade(at.0, at.1)), want, "{i} {j} at {scale}");
                }
            }
            s.down(100, 60);
            s.moved(
                400,
                220,
                Mods {
                    shift: false,
                    alt: true,
                },
            );
            assert!(s.loupe(side, side + foot, None).is_some());
            s.up(400, 220);
            assert!(s.loupe(side, side + foot, None).is_none());
        }
    }
    /// Wherever the pointer is, the loupe is whole on its display, clear of
    /// the size pill and never under the pointer.
    #[test]
    fn the_loupe_keeps_out_of_the_way() {
        for scale in [1.0, 1.5] {
            let mut s = Scene::new(
                vec![mon(0, 2560, scale)],
                vec![],
                Intent::Capture,
                1200,
                700,
            );
            let m = s.mons[0].rect;
            let (w, h) = ((119.0 * scale) as i32, (144.0 * scale) as i32);
            for from in [(1200, 700), (30, 30), (2530, 1400)] {
                for (x, y) in [
                    (0, 0),
                    (2559, 0),
                    (0, 1439),
                    (2559, 1439),
                    (1230, 720),
                    (1100, 690),
                    (1300, 640),
                ] {
                    s.right();
                    s.down(from.0, from.1);
                    s.moved(
                        x,
                        y,
                        Mods {
                            shift: false,
                            alt: true,
                        },
                    );
                    let pill = s
                        .pill((90.0 * scale) as i32, (26.0 * scale) as i32)
                        .map(|p| Rect {
                            l: p.0,
                            t: p.1,
                            r: p.0 + (90.0 * scale) as i32,
                            b: p.1 + (26.0 * scale) as i32,
                        });
                    let (l, t) = s.loupe(w, h, pill).expect("there is always a side free");
                    let r = Rect {
                        l,
                        t,
                        r: l + w,
                        b: t + h,
                    };
                    assert_eq!(r.intersect(&m), Some(r), "{from:?} to {x} {y}");
                    assert!(!r.contains(x, y));
                    assert!(pill.is_none_or(|p| p.intersect(&r).is_none()));
                }
            }
        }
    }

    /// The bar grows into place as one body: part-way it is see-through and
    /// short of its far end, hits land where it comes to rest from the first
    /// frame, the ease ends, and Reduced motion seats the bar and the
    /// highlight at once.
    #[test]
    fn the_bar_rises_then_rests() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let area = Rect {
            l: 0,
            t: 0,
            r: 640,
            b: 400,
        };
        let m = Monitor {
            rect: area,
            work: area,
            scale: 1.0,
            hmon: 0,
        };
        let free = Mods {
            shift: false,
            alt: true,
        };
        let frame = Frame::new(area, vec![200; 640 * 400 * 4]).unwrap();
        let mut s = Scene::new(vec![m.clone()], vec![], Intent::Capture, 10, 10);
        assert_eq!(s.bar_in(Some(Instant::now())), 1.0);
        s.down(100, 60);
        s.moved(400, 220, free);
        assert_eq!(s.up(400, 220), Step::Redraw);
        let t0 = s.bar_t0.expect("a chosen region starts the bar rising");
        assert!(s.rising(t0) && !s.rising(t0 + RISE));
        assert_eq!(s.bar_in(Some(t0)), 0.0);
        assert_eq!(s.bar_in(Some(t0 + RISE)), 1.0);
        assert_eq!(s.bar_in(None), 1.0);
        s.speed = AnimationSpeed::Swift;
        let early = t0 + RISE * 3 / 4;
        assert!(!s.rising(early));
        assert_eq!(s.bar_in(Some(early)), 1.0);
        s.speed = AnimationSpeed::Relaxed;
        assert!(s.rising(t0 + RISE));
        assert!(s.bar_in(Some(t0 + RISE)) < 1.0);
        s.speed = AnimationSpeed::default();
        // Clicks land on the settled bar while it is still rising.
        let bar = s.bar().unwrap();
        let copy = bar.buttons[0].1;
        assert_eq!(s.act_at(copy.l + 4, copy.center().1), Some(Act::Copy));
        // Two places on the bare bar: at its near end and at its far one.
        let y = bar.rect.b as usize - 3;
        let near = |img: &Image| img.pixels[(y * 640 + bar.rect.r as usize - 20) * 4];
        let far = |img: &Image| img.pixels[(y * 640 + bar.rect.l as usize + 20) * 4];
        let rest = still(&s, &frame).unwrap();
        let part = still_at(&s, &frame, Some(t0 + RISE / 12)).unwrap();
        let done = still_at(&s, &frame, Some(t0 + RISE)).unwrap();
        assert_eq!((near(&done), far(&done)), (near(&rest), far(&rest)));
        // Between the dim and the bar on the way, from its near end on.
        let dim = part.pixels[(20 * 640 + 600) * 4];
        assert!(near(&part) < dim && near(&part) > near(&rest));
        assert!(far(&part) > near(&part), "{} {}", far(&part), near(&part));
        // Past the plate's own way too, it is the settled one.
        let settled = still_at(&s, &frame, Some(t0 + Duration::from_secs(2))).unwrap();
        assert_eq!(settled.pixels, rest.pixels);
        // Leaving the selection drops the ease with it.
        assert_eq!(s.right(), Step::Redraw);
        assert!(!s.rising(t0));

        let mut calm = Scene::new(
            vec![m],
            vec![win(50, 50, 300, 300, "Front")],
            Intent::Capture,
            10,
            10,
        );
        calm.reduce = true;
        calm.moved(100, 100, NONE);
        assert!(!calm.gliding(Instant::now()));
        calm.down(100, 60);
        calm.moved(400, 220, free);
        assert_eq!(calm.up(400, 220), Step::Redraw);
        let now = Instant::now();
        assert!(calm.bar_t0.is_none() && !calm.rising(now));
        assert_eq!(calm.bar_in(Some(now)), 1.0);
    }
}
