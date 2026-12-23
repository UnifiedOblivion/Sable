//! The capture overlay: the frozen desktop under a veil, a highlight that
//! glides to the window under the pointer, and a precise region drawn by
//! dragging. One topmost window covers every monitor in physical pixels;
//! Direct2D draws it on the GPU and presents on vsync, and nothing redraws
//! unless the pointer moves, the highlight is gliding or the action bar is
//! rising into place. It has no timer.
//!
//! Click a window to take it, or drag to draw a region; edges snap to window
//! and monitor edges (Alt draws freely, Shift makes a square). A selection
//! then offers Copy, Shelf, OCR, Pin and Cancel, by click or by key. Opened
//! for text, a selection is read at once. Esc or a right click cancels.
//!
//! `Scene` is the whole behaviour with no window in it, so it is tested
//! without one and drawn onto a CPU target for a still.

use super::frame::{bounds, monitor_at, short_title, Frame, Monitor, Rect, Win};
use super::gfx::{self, hex, pt, rectf, rrect, Gfx};
use super::wgc::{Gpu, Grab};
use super::{emit, Event, Image, Via};
use platform_win::preferences::{AnimationSpeed, CornerStyle};
use std::cell::RefCell;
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
    /// Button width at 100% scaling: the label, then its key in a cap.
    /// Fixed, so a hit never depends on text measurement.
    fn width(self) -> f32 {
        match self {
            Act::AskImage { .. } => 156.,
            Act::Dictate => 92.,
            Act::Redraw => 94.,
            Act::Copy => 76.0,
            Act::Shelf => 76.0,
            Act::Annotate => 100.0,
            Act::Record => 88.0,
            Act::Ocr => 72.0,
            Act::Pin => 64.0,
            Act::Cancel => 96.0,
        }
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

/// The action bar: where it is and where each button is, in screen pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bar {
    pub rect: Rect,
    pub buttons: [(Act, Rect); 7],
}

pub struct Scene {
    /// The frozen frame's place on the desktop.
    pub area: Rect,
    pub mons: Vec<Monitor>,
    pub wins: Vec<Win>,
    pub intent: Intent,
    /// Reduced motion: the highlight and the bar take their places at once.
    pub reduce: bool,
    pub corners: CornerStyle,
    speed: AnimationSpeed,
    /// The user's accent, or white where the look keeps to neutrals.
    pub highlight: u32,
    contrast: bool,
    pub dither: bool,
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
    armed: Option<Act>,
    dragged: bool,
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
            corners: CornerStyle::Rounded,
            speed: AnimationSpeed::default(),
            highlight: gfx::VIOLET,
            contrast: false,
            dither: false,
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
            armed: None,
            dragged: false,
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
        let t = match (now, self.hl_t0) {
            (Some(now), Some(t0)) => (now.saturating_duration_since(t0).as_secs_f64()
                / GLIDE.div_f32(self.speed.factor()).as_secs_f64())
            .min(1.0),
            _ => 1.0,
        };
        let e = 1.0 - (1.0 - t).powi(3);
        let lerp = |a: i32, b: i32| (a as f64 + (b - a) as f64 * e).round() as i32;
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
        match (now, self.bar_t0, self.mode) {
            (Some(now), Some(t0), Mode::Chosen(_)) => {
                let t = now.saturating_duration_since(t0).as_secs_f32()
                    / RISE.div_f32(self.speed.factor()).as_secs_f32();
                1.0 - (1.0 - t.min(1.0)).powi(3)
            }
            _ => 1.0,
        }
    }
    pub fn rising(&self, now: Instant) -> bool {
        matches!(self.mode, Mode::Chosen(_))
            && self.bar_t0.is_some_and(|t| {
                now.saturating_duration_since(t) < RISE.div_f32(self.speed.factor())
            })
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
                let over = self.act_at(x, y);
                let keyed = self.keyed;
                // A pointer that is off the bar leaves the keyboard's place.
                if over.is_some() || !keyed {
                    (self.hot, self.keyed) = (over, false)
                }
                // Nothing follows the pointer once a region is chosen.
                return if (self.hot, self.keyed) == (before.2, keyed) {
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
        if let Mode::Chosen(_) = self.mode {
            if let Some(a) = self.act_at(x, y) {
                self.armed = Some(a);
                return Step::Redraw;
            }
            // A press off the bar starts over.
            self.hot = None;
            self.retarget(true);
        }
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
                Step::Redraw
            };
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
                Some(r) if r.w() >= 2 && r.h() >= 2 => self.choose(r),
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
        self.dragged = false;
        (self.armed, self.hot) = (None, None);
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
                self.hot = Some(acts[next(at, acts.len())]);
                self.keyed = true;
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
        if let Some(step) = self.walk(VIRTUAL_KEY(vk), mods) {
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
        (self.hot, self.keyed) = (self.act_at(self.cx, self.cy), false);
        Step::Redraw
    }
    fn act(&self, a: Act) -> Step {
        match (a, self.mode) {
            (Act::Cancel, _) => Step::Cancel,
            (a, Mode::Chosen(r)) => Step::Done(r, a),
            _ => Step::Nothing,
        }
    }

    /// Keep the reference actions on one line on narrow, scaled displays.
    fn bar_scale(&self, m: &Monitor) -> f32 {
        if self.circle() {
            m.scale.min(m.rect.w() as f32 / 720.)
        } else {
            m.scale
        }
    }
    /// Place the actions below the selection, above if there is no room,
    /// or inside the selection if it spans most of the display.
    pub fn bar(&self) -> Option<Bar> {
        let Mode::Chosen(sel) = self.mode else {
            return None;
        };
        let mon = self.mon_of(&sel)?;
        let s = self.bar_scale(mon);
        let px = |v: f32| (v * s).round() as i32;
        let (pad, gap, h, edge, off) = (px(5.0), px(2.0), px(40.0), px(8.0), px(10.0));
        let actions = if self.circle() {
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
        };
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
        let from = match self.mode {
            _ if self.circle() => return None,
            Mode::Chosen(_) => return None,
            Mode::Drag { ax, ay } => (ax, ay),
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

// ---------------------------------------------------------------------------
// Drawing

/// Screen pixels across the loupe: odd, so one of them is the pointer's.
const LOUPE: i32 = 17;

struct Painter<'a> {
    corners: CornerStyle,
    /// The user's accent, which marks what is live.
    hue: u32,
    dither: bool,
    g: &'a Gfx,
    rt: &'a ID2D1RenderTarget,
    b: &'a ID2D1SolidColorBrush,
    ox: f32,
    oy: f32,
}
impl Painter<'_> {
    unsafe fn text(&self, t: &str, x: f32, y: f32, size: f32, weight: i32, rgb: u32) {
        if let Some((l, _, _)) = self.g.layout(t, size, weight) {
            self.b.SetColor(&hex(rgb, 1.0));
            self.rt
                .DrawTextLayout(pt(x, y), &l, self.b, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }
    fn measure(&self, t: &str, size: f32, weight: i32) -> (f32, f32) {
        self.g
            .layout(t, size, weight)
            .map_or((0.0, 0.0), |(_, w, h)| (w, h))
    }
    /// Figures: every digit as wide as the next, so a size does not shift
    /// as it is dragged.
    unsafe fn mono(&self, t: &str, x: f32, y: f32, size: f32, weight: i32, rgb: u32) {
        if let Some((l, _, _)) = self.g.layout_mono(t, size, weight) {
            self.b.SetColor(&hex(rgb, 1.0));
            self.rt
                .DrawTextLayout(pt(x, y), &l, self.b, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }
    fn measure_mono(&self, t: &str, size: f32, weight: i32) -> (f32, f32) {
        self.g
            .layout_mono(t, size, weight)
            .map_or((0.0, 0.0), |(_, w, h)| (w, h))
    }
    /// A width by a height in figures with a quiet cross between. Answers
    /// how wide and tall the run is, and draws it when `at` is given.
    unsafe fn dims(&self, w: i32, h: i32, at: Option<(f32, f32)>, size: f32, s: f32) -> (f32, f32) {
        let (ws, hs) = (w.to_string(), h.to_string());
        let (ww, th) = self.measure_mono(&ws, size, 600);
        let (cw, _) = self.measure_mono("×", size, 400);
        let (hw, _) = self.measure_mono(&hs, size, 600);
        let gap = 4.0 * s;
        if let Some((x, y)) = at {
            self.mono(&ws, x, y, size, 600, gfx::TEXT);
            self.mono("×", x + ww + gap, y, size, 400, gfx::DIM);
            self.mono(&hs, x + ww + cw + gap * 2.0, y, size, 600, gfx::TEXT);
        }
        (ww + cw + hw + gap * 2.0, th)
    }
    /// A floating panel: shadow, opaque body and a light rim, so it reads on
    /// dark title bars and white pages alike.
    unsafe fn panel(&self, x: f32, y: f32, w: f32, h: f32, s: f32) {
        self.sheet(x, y, w, h, self.corners.radius(h / s) * s, s)
    }
    /// The panel with corners of its own.
    unsafe fn sheet(&self, x: f32, y: f32, w: f32, h: f32, r: f32, s: f32) {
        gfx::soft_shadow(
            self.rt,
            self.b,
            rectf(x, y, x + w, y + h),
            r,
            10.0 * s,
            4.0 * s,
            0.7,
        );
        // Obsidian, a little lighter where the light falls on it.
        let down =
            |stops: &[(f32, u32, f32)]| gfx::gradient(self.rt, pt(0.0, y), pt(0.0, y + h), stops);
        let body = rrect(x, y, x + w, y + h, r);
        self.b.SetColor(&hex(gfx::MENU, 1.0));
        match down(&[
            (0.0, 0x212127, 1.0),
            (0.55, 0x141417, 1.0),
            (1.0, 0x0f0f11, 1.0),
        ]) {
            Some(shade) => self.rt.FillRoundedRectangle(&body, &shade),
            None => self.rt.FillRoundedRectangle(&body, self.b),
        }
        let edge = rrect(x + 0.5, y + 0.5, x + w - 0.5, y + h - 0.5, r);
        if gfx::theme().is_some() {
            self.b.SetColor(&hex(0xffffff, 1.0));
            return self.rt.DrawRoundedRectangle(&edge, self.b, 1.0, None);
        }
        self.b.SetColor(&hex(0xffffff, 0.16));
        match down(&[
            (0.0, 0xffffff, 0.27),
            (0.5, 0xffffff, 0.12),
            (1.0, 0xffffff, 0.15),
        ]) {
            Some(rim) => self.rt.DrawRoundedRectangle(&edge, &rim, 1.0, None),
            None => self.rt.DrawRoundedRectangle(&edge, self.b, 1.0, None),
        }
        // The lip: light caught along the top edge, brightest in the middle
        // and gone before the corners. In Dither it is a run of points.
        let (from, to) = ((x + r).round(), (x + w - r).round());
        let thick = s.round().max(1.0);
        if let Some(lip) = gfx::gradient(
            self.rt,
            pt(from, 0.0),
            pt(to, 0.0),
            &[
                (0.0, 0xffffff, 0.0),
                (0.5, 0xffffff, 0.5),
                (1.0, 0xffffff, 0.0),
            ],
        ) {
            let mid = y.round() + thick / 2.0;
            let style = self.dither.then_some(&self.g.points);
            self.rt
                .DrawLine(pt(from, mid), pt(to, mid), &lip, thick, style.map(|p| &**p));
        }
    }
    /// A key cap, lit along its foot like the key it stands for.
    unsafe fn cap(&self, r: D2D_RECT_F, round: f32, body: (u32, f32), rim: (u32, f32)) {
        self.b.SetColor(&hex(body.0, body.1));
        self.rt
            .FillRoundedRectangle(&rrect(r.left, r.top, r.right, r.bottom, round), self.b);
        self.b.SetColor(&hex(rim.0, rim.1));
        self.rt.DrawRoundedRectangle(
            &rrect(
                r.left + 0.5,
                r.top + 0.5,
                r.right - 0.5,
                r.bottom - 0.5,
                round,
            ),
            self.b,
            1.0,
            None,
        );
        self.b.SetColor(&hex(rim.0, rim.1 * 0.8));
        self.rt.DrawLine(
            pt(r.left + round, r.bottom - 1.5),
            pt(r.right - round, r.bottom - 1.5),
            self.b,
            1.0,
            None,
        );
    }
    /// Shades all of `all` but `hole`, as four bands with no geometry work.
    unsafe fn veil(&self, all: D2D_RECT_F, hole: D2D_RECT_F, a: f32) {
        self.b.SetColor(&hex(gfx::INK, a));
        let (l, t) = (hole.left.max(all.left), hole.top.max(all.top));
        let (r, b) = (hole.right.min(all.right), hole.bottom.min(all.bottom));
        for band in [
            rectf(all.left, all.top, all.right, t),
            rectf(all.left, b, all.right, all.bottom),
            rectf(all.left, t, l, b),
            rectf(r, t, all.right, b),
        ] {
            if band.right > band.left && band.bottom > band.top {
                self.rt.FillRectangle(&band, self.b)
            }
        }
    }
    /// The crosshair: two hairlines across the pointer's monitor, light over
    /// dark so they read on white pages and black terminals. They are clear
    /// at the pointer, bright beside it and quiet toward the bezel.
    unsafe fn crosshair(&self, scene: &Scene, m: &Monitor, quiet: bool) {
        let (px, py) = (
            scene.cx as f32 - self.ox + 0.5,
            scene.cy as f32 - self.oy + 0.5,
        );
        let (l, t) = (m.rect.l as f32 - self.ox, m.rect.t as f32 - self.oy);
        let (r, b) = (m.rect.r as f32 - self.ox, m.rect.b as f32 - self.oy);
        let (near, far) = if quiet { (0.46, 0.13) } else { (0.62, 0.24) };
        let (gap, reach) = (9.0 * m.scale, 200.0 * m.scale);
        for (rgb, k, off) in [(0x000000, 0.7, 1.0), (0xffffff, 1.0, 0.0)] {
            for (from, to, at) in [
                (pt(l, py + off), pt(r, py + off), (px - l, r - l)),
                (pt(px + off, t), pt(px + off, b), (py - t, b - t)),
            ] {
                let stop = |d: f32, a: f32| (((at.0 + d) / at.1).clamp(0.0, 1.0), rgb, a * k);
                let stops = [
                    stop(-reach, far),
                    stop(-gap, near),
                    stop(-gap, 0.0),
                    stop(gap, 0.0),
                    stop(gap, near),
                    stop(reach, far),
                ];
                if let Some(ink) = gfx::gradient(self.rt, from, to, &stops) {
                    self.rt.DrawLine(from, to, &ink, 1.0, None)
                }
            }
        }
    }
    /// The loupe: the frozen pixels round the pointer, each one a whole
    /// number of screen pixels wide, with the pointer's own in the middle
    /// and its place on the desktop underneath. What a drag leaves out is
    /// veiled here too, so an edge can be set on the exact pixel.
    unsafe fn loupe(&self, scene: &Scene, bmp: &ID2D1Bitmap, pill: Option<Rect>, s: f32) {
        let cell = (7.0 * s).round().max(4.0) as i32;
        let (side, foot) = (LOUPE * cell, (25.0 * s).round() as i32);
        let Some((x, y)) = scene.loupe(side, side + foot, pill) else {
            return;
        };
        let (x, y) = (x as f32 - self.ox, y as f32 - self.oy);
        let (w, h) = (side as f32, (side + foot) as f32);
        let r = self.corners.radius(40.0) * s;
        self.sheet(x, y, w, h, r, s);
        let round = rrect(x, y, x + w, y + h, r);
        let Ok(shape) = self.g.d2d.CreateRoundedRectangleGeometry(&round) else {
            return;
        };
        let mut layer = D2D1_LAYER_PARAMETERS {
            contentBounds: round.rect,
            geometricMask: std::mem::ManuallyDrop::new(shape.cast().ok()),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: gfx::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        self.rt.PushLayer(&layer, None);
        let glass = rectf(x, y, x + w, y + w);
        self.magnified(scene, bmp, glass, cell);
        self.rt.PopLayer();
        std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        // The rim again, over the picture, and the line under it.
        self.b.SetColor(&hex(0xffffff, 0.24));
        self.rt.DrawRoundedRectangle(
            &rrect(x + 0.5, y + 0.5, x + w - 0.5, y + h - 0.5, r),
            self.b,
            1.0,
            None,
        );
        self.b.SetColor(&hex(0xffffff, 0.13));
        self.rt
            .FillRectangle(&rectf(x + 1.0, y + w, x + w - 1.0, y + w + 1.0), self.b);
        let place = format!("{}, {}", scene.cx, scene.cy);
        let size = 11.5 * s;
        let (tw, th) = self.measure_mono(&place, size, 600);
        let ty = y + w + (foot as f32 - th) / 2.0;
        self.mono(&place, x + (w - tw) / 2.0, ty, size, 600, gfx::TEXT);
    }
    /// The loupe's picture in `glass`, `cell` screen pixels to a pixel.
    unsafe fn magnified(&self, scene: &Scene, bmp: &ID2D1Bitmap, glass: D2D_RECT_F, cell: i32) {
        let (from_x, from_y) = (scene.cx - LOUPE / 2, scene.cy - LOUPE / 2);
        let cell = cell as f32;
        // Where the edge of a desktop pixel falls in the loupe.
        let at = |r: &Rect| {
            rectf(
                glass.left + (r.l - from_x) as f32 * cell,
                glass.top + (r.t - from_y) as f32 * cell,
                glass.left + (r.r - from_x) as f32 * cell,
                glass.top + (r.b - from_y) as f32 * cell,
            )
        };
        self.b.SetColor(&hex(gfx::INK, 1.0));
        self.rt.FillRectangle(&glass, self.b);
        let seen = Rect {
            l: from_x,
            t: from_y,
            r: from_x + LOUPE,
            b: from_y + LOUPE,
        };
        // Past the edge of the desktop there is nothing to show.
        if let Some(seen) = seen.intersect(&scene.area) {
            let source = rectf(
                seen.l as f32 - self.ox,
                seen.t as f32 - self.oy,
                seen.r as f32 - self.ox,
                seen.b as f32 - self.oy,
            );
            self.rt.DrawBitmap(
                bmp,
                Some(&at(&seen)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&source),
            );
        }
        self.b.SetColor(&hex(gfx::INK, 0.13));
        for i in 1..LOUPE {
            let d = i as f32 * cell;
            let (x, y) = (glass.left + d, glass.top + d);
            self.rt
                .FillRectangle(&rectf(x, glass.top, x + 1.0, glass.bottom), self.b);
            self.rt
                .FillRectangle(&rectf(glass.left, y, glass.right, y + 1.0), self.b);
        }
        if let Some(sel) = scene.selection() {
            let hole = at(&sel);
            self.veil(glass, hole, 0.5);
            self.b
                .SetColor(&hex(gfx::mix(self.hue, 0xffffff, 0.35), 1.0));
            self.rt.DrawRectangle(
                &rectf(
                    hole.left - 0.5,
                    hole.top - 0.5,
                    hole.right + 0.5,
                    hole.bottom + 0.5,
                ),
                self.b,
                1.0,
                None,
            );
        }
        // The pointer's own pixel, ringed light inside dark.
        let own = at(&Rect {
            l: scene.cx,
            t: scene.cy,
            r: scene.cx + 1,
            b: scene.cy + 1,
        });
        for (grow, rgb, a) in [(1.5, gfx::INK, 0.75), (0.5, 0xffffff, 1.0)] {
            self.b.SetColor(&hex(rgb, a));
            self.rt.DrawRectangle(
                &rectf(
                    own.left - grow,
                    own.top - grow,
                    own.right + 1.0 + grow,
                    own.bottom + 1.0 + grow,
                ),
                self.b,
                1.0,
                None,
            );
        }
    }
    /// A chip of text runs at (x, y), left out when it would not fit in
    /// `fit`. A run marked so is set in figures.
    unsafe fn badge(
        &self,
        runs: &[(&str, u32, i32, bool)],
        x: f32,
        y: f32,
        fit: (f32, f32),
        s: f32,
    ) {
        let (size, pad, gap) = (12.5 * s, 12.0 * s, 8.0 * s);
        // Figures run a touch large for their size beside the text face.
        let of = |mono: bool| if mono { size - 0.5 * s } else { size };
        let sizes: Vec<_> = runs
            .iter()
            .map(|(t, _, wt, mono)| match mono {
                true => self.measure_mono(t, of(true), *wt),
                false => self.measure(t, size, *wt),
            })
            .collect();
        let tw: f32 =
            sizes.iter().map(|m| m.0).sum::<f32>() + gap * (runs.len() as f32 - 1.0).max(0.0);
        let th = sizes.iter().map(|m| m.1).fold(0.0, f32::max);
        let (bw, bh) = (tw + pad * 2.0, th + 9.0 * s);
        if bw > fit.0 || bh > fit.1 {
            return;
        }
        self.panel(x, y, bw, bh, s);
        let mut at = x + pad;
        for ((t, rgb, wt, mono), m) in runs.iter().zip(&sizes) {
            // Each run is centred on the chip, so two faces share a line.
            let ty = y + (bh - m.1) / 2.0;
            match mono {
                true => self.mono(t, at, ty, of(true), *wt, *rgb),
                false => self.text(t, at, ty, size, *wt, *rgb),
            }
            at += m.0 + gap;
        }
    }
    unsafe fn highlight(&self, scene: &Scene, r: Rect, settled: bool, s: f32) {
        if r.w() <= 0 || r.h() <= 0 {
            return;
        }
        let (l, t) = (r.l as f32 - self.ox, r.t as f32 - self.oy);
        let (rr, b) = (r.r as f32 - self.ox, r.b as f32 - self.oy);
        // Targeting is live, so it takes the accent: a faint wash, a rim
        // inside the edge and a ring outside it.
        self.b.SetColor(&hex(self.hue, 0.07));
        self.rt.FillRectangle(&rectf(l, t, rr, b), self.b);
        self.b.SetColor(&hex(self.hue, 0.28));
        self.rt.DrawRectangle(
            &rectf(l - 2.0, t - 2.0, rr + 2.0, b + 2.0),
            self.b,
            2.0,
            None,
        );
        self.b
            .SetColor(&hex(gfx::mix(self.hue, 0xffffff, 0.35), 1.0));
        self.rt.DrawRectangle(
            &rectf(l + 1.0, t + 1.0, rr - 1.0, b - 1.0),
            self.b,
            2.0,
            None,
        );
        if !settled {
            return;
        }
        let name = match scene.target {
            Some(Target::Window(i)) => short_title(&scene.wins[i].title),
            Some(Target::Monitor(i)) => format!("Display {}", i + 1),
            None => return,
        };
        let size = format!("{} × {}", r.w(), r.h());
        self.badge(
            &[(&name, gfx::TEXT, 600, false), (&size, gfx::DIM, 500, true)],
            l + 12.0 * s,
            t + 12.0 * s,
            (rr - l - 24.0 * s, b - t - 24.0 * s),
            s,
        );
    }
    /// The region's frame, corners and size. Answers where the size went.
    unsafe fn selection(&self, scene: &Scene, r: Rect, s: f32) -> Option<Rect> {
        let (l, t) = (r.l as f32 - self.ox, r.t as f32 - self.oy);
        let (rr, b) = (r.r as f32 - self.ox, r.b as f32 - self.oy);
        // The accent falls away from the frame, over the veil only: rings of
        // points in Dither, a bloom elsewhere.
        let side = (2.0 * s).round();
        let (rings, style) = if self.dither {
            let at = |i: f32| (i * side * 2.0 - side, i * side * 2.0);
            let ring = |i: f32, a: f32| (at(i).0, at(i).1, a);
            (
                [ring(1.0, 0.72), ring(2.0, 0.36), ring(3.0, 0.15)],
                Some(&self.g.points),
            )
        } else {
            let ring = |from: f32, to: f32, a: f32| (from * s, to * s, a);
            (
                [
                    ring(1.0, 3.0, 0.24),
                    ring(3.0, 6.0, 0.12),
                    ring(6.0, 10.0, 0.05),
                ],
                None,
            )
        };
        for (from, to, a) in rings {
            let mid = (from + to) / 2.0;
            self.b.SetColor(&hex(self.hue, a));
            self.rt.DrawRectangle(
                &rectf(l - mid, t - mid, rr + mid, b + mid),
                self.b,
                to - from,
                style.map(|p| &**p),
            );
        }
        // The frame sits just outside the region so it never covers a pixel
        // that will be taken.
        self.b
            .SetColor(&hex(gfx::mix(self.hue, 0xffffff, 0.7), 0.9));
        self.rt.DrawRectangle(
            &rectf(l - 0.5, t - 0.5, rr + 0.5, b + 0.5),
            self.b,
            1.0,
            None,
        );
        // Snapped edges light up for as long as they hold.
        if let Mode::Drag { .. } = scene.mode {
            self.b
                .SetColor(&hex(gfx::mix(self.hue, 0xffffff, 0.35), 1.0));
            let (sx, sy) = (scene.cx as f32 - self.ox, scene.cy as f32 - self.oy);
            if scene.snapped.0 {
                self.rt.DrawLine(
                    pt(sx - 0.5, t - 0.5),
                    pt(sx - 0.5, b + 0.5),
                    self.b,
                    2.0,
                    None,
                );
            }
            if scene.snapped.1 {
                self.rt.DrawLine(
                    pt(l - 0.5, sy - 0.5),
                    pt(rr + 0.5, sy - 0.5),
                    self.b,
                    2.0,
                    None,
                );
            }
        }
        // Corner reticles, outside the frame: a white L over a dark one a
        // pixel larger on its outer sides, so each holds on a white page.
        let k = (14.0 * s).min((rr - l) / 2.0).min((b - t) / 2.0).max(3.0);
        let th = (2.0 * s).round().max(2.0);
        for (grow, rgb, a) in [(1.0, gfx::INK, 0.6), (0.0, 0xffffff, 0.97)] {
            self.b.SetColor(&hex(rgb, a));
            for (cx, cy, dx, dy) in [
                (l, t, 1.0, 1.0),
                (rr, t, -1.0, 1.0),
                (l, b, 1.0, -1.0),
                (rr, b, -1.0, -1.0),
            ] {
                let (x0, y0) = (cx - dx * (th + grow), cy - dy * (th + grow));
                self.rt
                    .FillRectangle(&norm(x0, y0, cx + dx * (k + grow), cy), self.b);
                self.rt
                    .FillRectangle(&norm(x0, y0, cx, cy + dy * (k + grow)), self.b);
            }
        }
        // The size, live while it is drawn, in figures that hold still.
        let size = 12.0 * s;
        let (lw, lh) = self.dims(r.w(), r.h(), None, size, s);
        let (bw, bh) = ((lw + 20.0 * s).ceil(), (lh + 9.0 * s).ceil());
        let (px, py) = scene.pill(bw as i32, bh as i32)?;
        let (x, y) = (px as f32 - self.ox, py as f32 - self.oy);
        self.panel(x, y, bw, bh, s);
        self.dims(
            r.w(),
            r.h(),
            Some((x + 10.0 * s, y + (bh - lh) / 2.0)),
            size,
            s,
        );
        Some(Rect {
            l: px,
            t: py,
            r: px + bw as i32,
            b: py + bh as i32,
        })
    }
    unsafe fn bar(&self, scene: &Scene, bar: &Bar, s: f32) {
        let f = |r: &Rect| {
            (
                r.l as f32 - self.ox,
                r.t as f32 - self.oy,
                r.r as f32 - self.ox,
                r.b as f32 - self.oy,
            )
        };
        let (l, t, r, b) = f(&bar.rect);
        self.panel(l, t, r - l, b - t, s);
        // A hairline between one group and the next.
        for pair in bar.buttons.windows(2) {
            if pair[1].0.opens_group() {
                let x = ((pair[0].1.r + pair[1].1.l) as f32 / 2.0 - self.ox).floor() + 0.5;
                self.b.SetColor(&hex(0xffffff, 0.12));
                self.rt
                    .DrawLine(pt(x, t + 11.0 * s), pt(x, b - 11.0 * s), self.b, 1.0, None);
            }
        }
        let (size, small) = (12.5 * s, 10.5 * s);
        for (act, rect) in &bar.buttons {
            let (l, t, r, b) = f(rect);
            let round = self.corners.radius((b - t) / s) * s;
            let (hot, armed) = (scene.hot == Some(*act), scene.armed == Some(*act));
            let primary = if scene.circle() {
                matches!(act, Act::AskImage { .. })
            } else {
                *act == Act::Copy
            };
            // Copy is the pearl primary; the rest are quiet until pointed at.
            let (fill, a) = match (primary, armed, hot) {
                (true, true, _) => (0xd9d9de, 1.0),
                (true, _, true) => (0xffffff, 1.0),
                (true, ..) => (gfx::PEARL, 1.0),
                (false, true, _) => (scene.highlight, 0.21),
                (false, _, true) => (scene.highlight, 0.13),
                (false, ..) => (0xffffff, 0.0),
            };
            if primary && !armed {
                // The pearl key stands a pixel off the bar until it is held.
                self.b.SetColor(&hex(0x000000, 0.5));
                self.rt
                    .FillRoundedRectangle(&rrect(l, t + s, r, b + s, round), self.b);
            }
            if a > 0.0 {
                self.b.SetColor(&hex(fill, a));
                self.rt
                    .FillRoundedRectangle(&rrect(l, t, r, b, round), self.b);
            }
            if !primary && (hot || armed) {
                self.b.SetColor(&hex(
                    scene.highlight,
                    if scene.contrast {
                        0.9
                    } else if armed {
                        0.56
                    } else {
                        0.34
                    },
                ));
                self.rt.DrawRoundedRectangle(
                    &rrect(l + 0.5, t + 0.5, r - 0.5, b - 0.5, round),
                    self.b,
                    1.0,
                    None,
                );
            }
            if hot && scene.keyed {
                // The keyboard's own ring: a light line in a dark one, which
                // reads on the pearl key and on the bar alike.
                let off = 1.5 * s;
                for (ink, width) in [(0x0a0a0d, 5.0 * s), (0xffffff, 2.0 * s)] {
                    self.b.SetColor(&hex(ink, 1.0));
                    self.rt.DrawRoundedRectangle(
                        &rrect(l - off, t - off, r + off, b + off, round + off),
                        self.b,
                        width,
                        None,
                    );
                }
            }
            let lit = hot || armed;
            let (ink, key, cap, rim) = match (primary, *act) {
                (true, _) => (gfx::INK, 0x45454d, (gfx::INK, 0.07), (gfx::INK, 0.17)),
                (_, Act::Cancel) => (
                    if lit { gfx::TEXT } else { gfx::DIM },
                    if lit { 0xc9c9d0 } else { 0x92929b },
                    (0xffffff, 0.05),
                    (0xffffff, 0.12),
                ),
                _ => (
                    gfx::TEXT,
                    if lit { gfx::TEXT } else { 0xb7b7c0 },
                    (0xffffff, if lit { 0.10 } else { 0.07 }),
                    (0xffffff, if lit { 0.22 } else { 0.15 }),
                ),
            };
            let (_, lh) = self.measure(act.label(), size, 600);
            let y = t + (b - t - lh) / 2.0;
            self.text(act.label(), l + 10.0 * s, y, size, 600, ink);
            // Its key, in a cap: the same on every button, so the row of
            // them reads as one line of shortcuts.
            let (kw, kh) = self.measure(act.key(), small, 600);
            let (cw, ch) = ((kw + 9.0 * s).max(18.0 * s).round(), (16.0 * s).round());
            let cx = (r - 7.0 * s - cw).round();
            let cy = (t + (b - t - ch) / 2.0).round();
            self.cap(rectf(cx, cy, cx + cw, cy + ch), 4.5 * s, cap, rim);
            self.text(
                act.key(),
                cx + (cw - kw) / 2.0,
                cy + (ch - kh) / 2.0,
                small,
                600,
                key,
            );
        }
    }
    /// Follow the pointer until a loop closes, then reveal the exact crop.
    unsafe fn reference(&self, scene: &Scene, now: Option<Instant>) {
        let sel = scene.selection();
        let Some(m) = sel
            .as_ref()
            .and_then(|r| scene.mon_of(r))
            .or_else(|| scene.mon())
        else {
            return;
        };
        let s = m.scale.min(m.rect.w() as f32 / 545.);
        let xy = |(x, y): (i32, i32)| pt(x as f32 - self.ox, y as f32 - self.oy);
        let w = scene.area.w() as f32;
        let h = scene.area.h() as f32;
        let chosen = matches!(scene.mode, Mode::Chosen(_));
        let trace = &scene.trace;
        let points = &trace.points;
        let rise = scene.bar_in(now);
        let pulse = if chosen { 1. - rise } else { 0. };
        self.b
            .SetColor(&hex(gfx::INK, if sel.is_some() { 0.60 } else { 0.22 }));
        if let Some(r) = sel {
            if let Ok(path) = self.g.d2d.CreatePathGeometry() {
                if let Ok(sink) = path.Open() {
                    sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
                    sink.BeginFigure(pt(0., 0.), D2D1_FIGURE_BEGIN_FILLED);
                    for a in [pt(w, 0.), pt(w, h), pt(0., h)] {
                        sink.AddLine(a);
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    if trace.closed {
                        sink.BeginFigure(xy(points[0]), D2D1_FIGURE_BEGIN_FILLED);
                        for &q in &points[1..] {
                            sink.AddLine(xy(q));
                        }
                    } else {
                        sink.BeginFigure(xy((r.l, r.t)), D2D1_FIGURE_BEGIN_FILLED);
                        for q in [(r.r, r.t), (r.r, r.b), (r.l, r.b)] {
                            sink.AddLine(xy(q));
                        }
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    if sink.Close().is_ok() {
                        self.rt.FillGeometry(&path, self.b, None);
                    }
                }
            }
            if !trace.closed {
                self.selection(scene, r, s);
            }
        } else {
            self.rt.FillRectangle(&rectf(0., 0., w, h), self.b);
        }
        // The fading tail shows direction. Once closed the entire edge holds
        // at full opacity and briefly glows in sync with the action strip.
        let glow = [
            (12. + 14. * pulse, gfx::VIOLET, 0.14 + 0.18 * pulse),
            (5., 0x7963e9, 0.75),
            (2., 0xf2edff, 1.),
        ];
        if trace.closed {
            // A continuous stroke keeps the outer glow smooth at segment joins.
            if let Ok(path) = self.g.d2d.CreatePathGeometry() {
                if let Ok(sink) = path.Open() {
                    sink.BeginFigure(xy(points[0]), D2D1_FIGURE_BEGIN_HOLLOW);
                    for &q in &points[1..] {
                        sink.AddLine(xy(q));
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    if sink.Close().is_ok() {
                        for (width, color, opacity) in glow {
                            self.b.SetColor(&hex(color, opacity));
                            self.rt.DrawGeometry(&path, self.b, width * s, None);
                        }
                    }
                }
            }
        } else {
            let line = &points[points.len().saturating_sub(120)..];
            for (width, color, opacity) in glow {
                for (i, pair) in line.windows(2).enumerate() {
                    let alpha = ((i + 1) as f32 / line.len() as f32).sqrt();
                    self.b.SetColor(&hex(color, opacity * alpha));
                    self.rt
                        .DrawLine(xy(pair[0]), xy(pair[1]), self.b, width * s, None);
                }
            }
        }
        if !chosen && sel.is_none() {
            for (radius, c, alpha) in [
                (12., gfx::VIOLET, 0.27),
                (6., gfx::VIOLET, 1.),
                (3.5, gfx::PEARL, 1.),
            ] {
                self.b.SetColor(&hex(c, alpha));
                self.rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: xy((scene.cx, scene.cy)),
                        radiusX: s * radius,
                        radiusY: s * radius,
                    },
                    self.b,
                );
            }
        }
        if !chosen {
            return self.circle_hint(scene, m, s);
        }
        let (title, detail) = if matches!(scene.intent, Intent::Circle { cloud: true }) {
            (
                "Only this area",
                "Ask sends this crop on submit via OpenRouter     ·     Dictate reads it locally",
            )
        } else {
            (
                "Only this area",
                "Ask uses your local vision model     ·     Dictate reads it locally",
            )
        };
        let (tw, th) = self.measure(title, 13. * s, 600);
        let (dw, dh) = self.measure(detail, 12. * s, 450);
        let width = tw + dw + 62. * s;
        let height = 40. * s;
        let x = m.rect.center().0 as f32 - self.ox - width / 2.;
        let top = m.rect.t as f32 - self.oy + 24. * s;
        let avoid =
            |r: Rect| r.t as f32 - self.oy < top + height + 6. * s && r.b as f32 - self.oy > top;
        let y = if sel.is_some_and(avoid) || scene.bar().is_some_and(|bar| avoid(bar.rect)) {
            m.rect.b as f32 - self.oy - height - 24. * s
        } else {
            top
        };
        self.panel(x, y, width, height, s);
        self.text(
            title,
            x + 16. * s,
            y + (height - th) / 2.,
            13. * s,
            600,
            gfx::VIOLET_PALE,
        );
        let mid = x + tw + 31. * s;
        self.b.SetColor(&hex(gfx::PEARL, 0.2));
        self.rt
            .DrawLine(pt(mid, y + 13. * s), pt(mid, y + 27. * s), self.b, s, None);
        self.text(
            detail,
            mid + 15. * s,
            y + (height - dh) / 2.,
            12. * s,
            450,
            0xd4d4db,
        );
    }

    /// What to do, said once and out of the way. The hint is one short line
    /// at the foot of the screen, or at the top while the pointer is low. It
    /// clears as the pointer sets off, and is gone before a loop can close,
    /// so it never sits over the thing being circled.
    unsafe fn circle_hint(&self, scene: &Scene, m: &Monitor, s: f32) {
        let alpha = hint_alpha(scene.trace.travel() / s, scene.dragged);
        if alpha <= 0.01 {
            return;
        }
        let (size, pad, kh) = (12.5 * s, 13. * s, 20. * s);
        let words = "Circle it or drag a box";
        let (ww, wh) = self.measure(words, size, 500);
        let (kw, kth) = self.measure("Esc", 11. * s, 600);
        let cap = kw + 12. * s;
        let (width, height) = (pad + ww + 12. * s + cap + 8. * s, 32. * s);
        let x = m.rect.center().0 as f32 - self.ox - width / 2.;
        let low = scene.cy > m.rect.t + m.rect.h() * 2 / 3;
        let y = if low {
            m.rect.t as f32 - self.oy + 24. * s
        } else {
            m.rect.b as f32 - self.oy - 64. * s - height
        };
        let room = 28. * s;
        let layer = D2D1_LAYER_PARAMETERS {
            contentBounds: rectf(x - room, y - room, x + width + room, y + height + room),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: gfx::identity(),
            opacity: alpha,
            ..Default::default()
        };
        self.rt.PushLayer(&layer, None);
        self.panel(x, y, width, height, s);
        self.text(words, x + pad, y + (height - wh) / 2., size, 500, gfx::TEXT);
        let (kx, ky) = (x + pad + ww + 12. * s, y + (height - kh) / 2.);
        self.cap(
            rectf(kx, ky, kx + cap, ky + kh),
            5.5 * s,
            (gfx::RAISED, 1.),
            (0xffffff, 0.13),
        );
        self.text(
            "Esc",
            kx + (cap - kw) / 2.,
            ky + (kh - kth) / 2.,
            11. * s,
            600,
            gfx::DIM,
        );
        self.rt.PopLayer();
    }

    unsafe fn hint(&self, scene: &Scene, m: &Monitor) {
        let s = m.scale;
        let items: &[(&str, &str)] = match scene.intent {
            Intent::Circle { .. } => &[
                ("Circle", "with the pointer"),
                ("Drag", "for a box"),
                ("Esc", "to cancel"),
            ],
            Intent::Capture => &[
                ("Drag", "to select"),
                ("Click", "a window"),
                ("Esc", "to cancel"),
            ],
            Intent::Text => &[
                ("Drag", "over text"),
                ("Click", "a window"),
                ("Esc", "to cancel"),
            ],
            Intent::Record => &[
                ("Drag", "to record"),
                ("Click", "a window"),
                ("Esc", "to cancel"),
            ],
        };
        let (size, pad, gap, keyp, kh) = (12.5 * s, 14.0 * s, 18.0 * s, 7.0 * s, 22.0 * s);
        let parts: Vec<_> = items
            .iter()
            .map(|(k, t)| (self.measure(k, size, 600), self.measure(t, size, 500)))
            .collect();
        let total: f32 = parts
            .iter()
            .map(|(k, t)| k.0 + keyp * 2.0 + 6.0 * s + t.0)
            .sum::<f32>()
            + gap * (parts.len() as f32 - 1.0)
            + pad * 2.0;
        let h = 40.0 * s;
        let x = (m.rect.l + m.rect.r) as f32 / 2.0 - self.ox - total / 2.0;
        let y = m.rect.b as f32 - self.oy - 64.0 * s - h;
        self.panel(x, y, total, h, s);
        let mut at = x + pad;
        let top = y + (h - kh) / 2.0;
        for ((k, t), (km, tm)) in items.iter().zip(&parts) {
            let kw = km.0 + keyp * 2.0;
            self.cap(
                rectf(at.round(), top, (at + kw).round(), top + kh),
                6.0 * s,
                (gfx::RAISED, 1.0),
                (0xffffff, 0.13),
            );
            let ky = top + (kh - km.1) / 2.0;
            self.text(k, at + keyp, ky, size, 600, gfx::TEXT);
            let ty = y + (h - tm.1) / 2.0;
            self.text(t, at + kw + 6.0 * s, ty, size, 500, gfx::DIM);
            at += kw + 6.0 * s + tm.0 + gap;
        }
    }
}

fn norm(x0: f32, y0: f32, x1: f32, y1: f32) -> D2D_RECT_F {
    rectf(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
}

/// How much of the Circle hint shows after the pointer has gone `travel`
/// pixels at 100% scale: all of it at first, none once a stroke is under way.
fn hint_alpha(travel: f32, dragging: bool) -> f32 {
    if dragging {
        return 0.;
    }
    let t = ((travel - 70.) / 150.).clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}

/// Draws the scene over the frozen desktop. The caller begins and ends the
/// draw. `now` of `None` draws everything settled.
unsafe fn paint(
    scene: &Scene,
    g: &Gfx,
    rt: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    bmp: &ID2D1Bitmap,
    now: Option<Instant>,
) {
    let a = scene.area;
    let p = Painter {
        corners: scene.corners,
        hue: scene.highlight,
        dither: scene.dither,
        g,
        rt,
        b,
        ox: a.l as f32,
        oy: a.t as f32,
    };
    let (w, h) = (a.w() as f32, a.h() as f32);
    rt.SetTransform(&gfx::identity());
    rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    rt.DrawBitmap(
        bmp,
        Some(&rectf(0.0, 0.0, w, h)),
        1.0,
        D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        None,
    );
    if scene.circle() {
        p.reference(scene, now);
    } else {
        let sel = scene.selection();
        let dragging = matches!(scene.mode, Mode::Drag { .. });
        let focus = match sel {
            Some(r) => r,
            None if dragging => Rect {
                l: scene.cx,
                t: scene.cy,
                r: scene.cx,
                b: scene.cy,
            },
            None => scene.highlight(now),
        };
        let (fl, ft) = (focus.l as f32 - p.ox, focus.t as f32 - p.oy);
        let (fr, fb) = (focus.r as f32 - p.ox, focus.b as f32 - p.oy);
        p.veil(rectf(0.0, 0.0, w, h), rectf(fl, ft, fr, fb), 0.5);

        let scale = |r: &Rect| scene.mon_of(r).map_or(1.0, |m| m.scale);
        let pill = match sel {
            Some(r) => p.selection(scene, r, scale(&r)),
            None if dragging => None,
            None => {
                let settled = now.is_none_or(|n| !scene.gliding(n));
                p.highlight(scene, focus, settled, scale(&focus));
                None
            }
        };
        let chosen = matches!(scene.mode, Mode::Chosen(_));
        if let (Some(m), false) = (scene.mon(), chosen) {
            let (ml, mt) = (m.rect.l as f32 - p.ox, m.rect.t as f32 - p.oy);
            let (mr, mb) = (m.rect.r as f32 - p.ox, m.rect.b as f32 - p.oy);
            p.crosshair(scene, m, sel.is_some());
            if !scene.dragged && !dragging {
                p.hint(scene, m)
            }
            if scene.intent == Intent::Text {
                let s = m.scale;
                let runs = [
                    ("Capture text", gfx::TEXT, 600, false),
                    ("select the text to copy", gfx::DIM, 500, false),
                ];
                let wide: f32 = runs
                    .iter()
                    .map(|(t, _, wt, _)| p.measure(t, 12.5 * s, *wt).0)
                    .sum::<f32>()
                    + 32.0 * s;
                p.badge(
                    &runs,
                    (ml + mr - wide) / 2.0,
                    mt + 24.0 * s,
                    (mr - ml, mb - mt),
                    s,
                );
            }
            p.loupe(scene, bmp, pill, m.scale)
        }
    }
    if let Some(bar) = scene.bar() {
        let s = scene.mon_of(&bar.rect).map_or(1., |m| scene.bar_scale(m));
        let seated = scene.bar_in(now);
        if seated >= 1.0 {
            return p.bar(scene, &bar, s);
        }
        // Rising into place: the whole bar clears as one sheet, a few
        // pixels under where it comes to rest.
        let room = 32.0 * s;
        let layer = D2D1_LAYER_PARAMETERS {
            contentBounds: rectf(
                bar.rect.l as f32 - p.ox - room,
                bar.rect.t as f32 - p.oy - room,
                bar.rect.r as f32 - p.ox + room,
                bar.rect.b as f32 - p.oy + room,
            ),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: gfx::identity(),
            opacity: seated,
            ..Default::default()
        };
        let mut lifted = gfx::identity();
        lifted.M32 = (1.0 - seated) * 8.0 * s;
        rt.PushLayer(&layer, None);
        rt.SetTransform(&lifted);
        p.bar(scene, &bar, s);
        rt.SetTransform(&gfx::identity());
        rt.PopLayer();
    }
}

/// The scene drawn on the CPU over `frame`, which must be the scene's area:
/// what the overlay shows, as a picture.
pub fn still(scene: &Scene, frame: &Frame) -> Option<Image> {
    still_at(scene, frame, None)
}

/// The same at a moment: `None` is everything settled.
fn still_at(scene: &Scene, frame: &Frame, now: Option<Instant>) -> Option<Image> {
    if frame.rect != scene.area {
        return None;
    }
    let (w, h) = (frame.rect.w(), frame.rect.h());
    let g = Gfx::new().ok()?;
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
                let brush = rt.CreateSolidColorBrush(&hex(0, 1.0), None)?;
                rt.BeginDraw();
                paint(scene, &g, &rt, &brush, &bmp, now);
                rt.EndDraw(None, None)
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
    brush: ID2D1SolidColorBrush,
    source: Source,
    prev_fg: HWND,
    /// It took the keyboard, so losing it ends the capture.
    active: bool,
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
            paint(
                &self.scene,
                &self.gfx,
                &rt,
                &self.brush,
                &self.bmp,
                Some(now),
            );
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
    pub corners: CornerStyle,
    pub speed: AnimationSpeed,
    pub fades: bool,
    pub highlight: u32,
    pub contrast: bool,
    /// Light is set in points, as the rest of the Dither style sets it.
    pub dither: bool,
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
    let t0 = Instant::now();
    let mons = super::frame::monitors();
    if mons.is_empty() {
        return Err("No display to capture.".into());
    }
    let text = |e: windows::core::Error| format!("The capture could not start ({})", e.message());
    let gfx = Gfx::new().map_err(text)?;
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
                brush: parts.brush,
                source: parts.source,
                prev_fg: parts.prev_fg,
                active: false,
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
        ov.paint();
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
    brush: ID2D1SolidColorBrush,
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
        let dc = gpu.dc().ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        let brush = dc.CreateSolidColorBrush(&hex(0, 1.0), None)?;
        Ok((swap, bmp, brush))
    })();
    let (swap, bmp, brush) = match surface {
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
    scene.highlight = o.highlight;
    scene.contrast = o.contrast;
    scene.dither = o.dither;
    scene.corners = o.corners;
    Ok((
        Parts {
            hwnd,
            scene,
            swap,
            bmp,
            brush,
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
        brush,
        source,
        prev_fg,
        active,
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
    drop((brush, bmp, swap, source, scene));
    gpu.release();
    drop(gfx);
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
                if ov.scene.gliding(drawn) || ov.scene.rising(drawn) {
                    ov.invalidate()
                }
                Step::Nothing
            }
            WM_MOUSEMOVE => {
                let (x, y) = point(lp);
                ov.scene.moved(x + ox, y + oy, mods)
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
                let over_bar = ov.scene.hot.is_some();
                SetCursor(LoadCursorW(None, if over_bar { IDC_ARROW } else { IDC_CROSS }).ok());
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
                assert_eq!(bar.rect.h(), (40.0 * scale) as i32);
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

    /// The still shows the veil, the untouched region and the bar.
    #[test]
    fn still_draws_veil_selection_and_bar() {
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
        let img = still(&s, &frame).expect("Direct2D draws on the CPU");
        assert_eq!((img.width, img.height), (640, 400));
        let at = |x: usize, y: usize| img.pixels[(y * 640 + x) * 4];
        // Inside the region the desktop is untouched; outside it is veiled.
        assert_eq!(at(250, 140), 200);
        assert!(at(600, 380) < 120, "{}", at(600, 380));
        // The bar's Copy button is pearl.
        let (x, y) = s.bar().unwrap().buttons[0].1.center();
        assert!(at(x as usize + 20, y as usize + 8) > 225);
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

    /// The bar rises as one clearing sheet: part-way it is see-through,
    /// hits land where it comes to rest from the first frame, the ease ends,
    /// and Reduced motion seats the bar and the highlight at once.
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
        let copy = s.bar().unwrap().buttons[0].1;
        let (x, y) = (copy.l as usize + 4, copy.center().1 as usize);
        assert_eq!(s.act_at(copy.l + 4, copy.center().1), Some(Act::Copy));
        let at = |img: &Image| img.pixels[(y * 640 + x) * 4];
        let rest = still(&s, &frame).unwrap();
        let part = still_at(&s, &frame, Some(t0 + RISE / 4)).expect("a layer draws on the CPU");
        let done = still_at(&s, &frame, Some(t0 + RISE)).unwrap();
        // Pearl at rest; between the veil and pearl on the way.
        assert!(at(&rest) > 225, "{}", at(&rest));
        assert!(at(&part) > 130 && at(&part) < 220, "{}", at(&part));
        assert_eq!(done.pixels, rest.pixels);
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
