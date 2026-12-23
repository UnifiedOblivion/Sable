//! Marks in motion.
//!
//! A moving mark takes a phase from nought to one and owns no time: the
//! surface that shows it counts, and stops counting when it is done. At
//! nought and at one it is the still mark, pixel for pixel. In between, its
//! parts are posed as runs of points on the stack, so a frame of motion
//! allocates nothing on the heap.
//!
//! One pose serves three worlds. Sable draws it whole and lets it give and
//! settle like gel. Dither sets it in cells on a grid that never moves, and
//! the cells change over in threshold order. Focus draws a line.
use super::family::{self, Part, Part::*};
use super::fit::Fit;
use super::{fitted, Glyph, TONE};
use crate::halftone::{threshold, Nib};
use crate::*;

mod cells;
mod held;

/// A mark that can move, and what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moving {
    /// Play becomes pause.
    PlayPause,
    /// A plus turns into a cross.
    PlusClose,
    /// The bell rings once.
    Bell,
    /// The wheel turns by one tooth.
    Gear,
    /// The magnifier sweeps round once.
    Search,
    /// The bars speak and settle.
    Wave,
    /// The frame closes on its subject and lets go.
    Camera,
    /// The shackle opens.
    LockUnlock,
    /// The arrow lands, and what it landed on becomes a check.
    DownloadCheck,
    /// A stroke crosses the microphone out.
    MicMute,
    /// The chevron turns from pointing right to pointing down.
    Chevron,
    /// The tack lifts and is pressed home.
    Pin,
    /// The cloud drifts and comes back.
    Cloud,
    /// A page is turned.
    Calendar,
    /// The hand goes round once.
    Timer,
    /// The charge runs up and settles.
    Battery,
    /// The lid lifts and drops.
    Trash,
    /// The front sheet slides over the one behind it, and back.
    Copy,
    /// The cards are lifted and set down on their shelf.
    Shelf,
    /// The pencil writes a short line.
    Pencil,
    /// The button is pressed and its light passes outward.
    Record,
    /// A line reads down over the letter.
    TextScan,
    /// The cross turns by a quarter.
    Close,
}
impl Moving {
    pub const ALL: &'static [Self] = &[
        Self::PlayPause,
        Self::PlusClose,
        Self::Bell,
        Self::Gear,
        Self::Search,
        Self::Wave,
        Self::Camera,
        Self::LockUnlock,
        Self::DownloadCheck,
        Self::MicMute,
        Self::Chevron,
        Self::Pin,
        Self::Cloud,
        Self::Calendar,
        Self::Timer,
        Self::Battery,
        Self::Trash,
        Self::Copy,
        Self::Shelf,
        Self::Pencil,
        Self::Record,
        Self::TextScan,
        Self::Close,
    ];
    /// The still marks it starts and ends as. They differ only for a change
    /// of state. A gesture ends where it began.
    pub fn ends(self) -> (Glyph, Glyph) {
        match self {
            Self::PlayPause => (Glyph::Play, Glyph::Pause),
            Self::PlusClose => (Glyph::Plus, Glyph::Close),
            Self::Bell => (Glyph::Bell, Glyph::Bell),
            Self::Gear => (Glyph::Gear, Glyph::Gear),
            Self::Search => (Glyph::Search, Glyph::Search),
            Self::Wave => (Glyph::Wave, Glyph::Wave),
            Self::Camera => (Glyph::Camera, Glyph::Camera),
            Self::LockUnlock => (Glyph::Lock, Glyph::Unlock),
            Self::DownloadCheck => (Glyph::Download, Glyph::Check),
            Self::MicMute => (Glyph::Mic, Glyph::MicOff),
            Self::Chevron => (Glyph::Right, Glyph::Down),
            Self::Pin => (Glyph::Pin, Glyph::Pin),
            Self::Cloud => (Glyph::Cloud, Glyph::Cloud),
            Self::Calendar => (Glyph::Calendar, Glyph::Calendar),
            Self::Timer => (Glyph::Timer, Glyph::Timer),
            Self::Battery => (Glyph::Battery, Glyph::Battery),
            Self::Trash => (Glyph::Trash, Glyph::Trash),
            Self::Copy => (Glyph::Copy, Glyph::Copy),
            Self::Shelf => (Glyph::Shelf, Glyph::Shelf),
            Self::Pencil => (Glyph::Pencil, Glyph::Pencil),
            Self::Record => (Glyph::Record, Glyph::Record),
            Self::TextScan => (Glyph::TextScan, Glyph::TextScan),
            Self::Close => (Glyph::Close, Glyph::Close),
        }
    }
    /// Whether it ends as another mark.
    pub fn is_change(self) -> bool {
        self.ends().0 != self.ends().1
    }
    /// How a still mark moves under the pointer, for those that do.
    pub fn gesture_of(glyph: Glyph) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|m| !m.is_change() && m.ends().0 == glyph)
    }
    /// Seconds it takes from one end to the other at the normal speed.
    pub fn length(self) -> f32 {
        match self {
            Self::Chevron | Self::PlusClose => 0.24,
            Self::PlayPause | Self::MicMute | Self::LockUnlock | Self::Close => 0.3,
            Self::Camera | Self::Pin | Self::Trash | Self::Copy => 0.44,
            Self::Gear | Self::DownloadCheck | Self::Calendar | Self::Shelf => 0.5,
            Self::Search | Self::Cloud | Self::Timer | Self::Battery => 0.64,
            Self::Pencil | Self::Record | Self::TextScan => 0.64,
            Self::Bell | Self::Wave => 0.8,
        }
    }
}

/// What a change is made of on this surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum World {
    /// Sable: one soft body.
    #[default]
    Gel,
    /// Dither: cells on a fixed grid.
    Cells,
    /// Focus: a line being drawn.
    Line,
}
impl World {
    pub fn of(p: &Palette) -> Self {
        if p.focus {
            Self::Line
        } else if p.dither > 0. {
            Self::Cells
        } else {
            Self::Gel
        }
    }
}
/// How marks move here: the world they are in, and what the owner of the PC
/// asked for in Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Manner {
    pub world: World,
    /// Balanced motion: nothing overshoots, and cells change half as often.
    pub calm: bool,
    /// When marks move at all.
    pub plays: Option<IconMotion>,
}
impl Manner {
    /// `reduce` is the surface's own answer, which counts Windows' setting.
    pub fn new(p: &Palette, prefs: &Preferences, reduce: bool) -> Self {
        Self {
            world: World::of(p),
            calm: prefs.balanced_motion,
            plays: (prefs.icon_micro_animations && !reduce).then_some(prefs.icon_motion),
        }
    }
    /// The phase of a change that began `elapsed` seconds ago. One when it
    /// is over, and at once where marks keep still.
    pub fn change(self, mark: Moving, elapsed: f32) -> f32 {
        if self.plays.is_none() {
            return 1.;
        }
        (elapsed / mark.length()).clamp(0., 1.)
    }
    /// The phase of a gesture under a pointer that arrived `elapsed` seconds
    /// ago. A mark that changes state does not play here, and nothing does
    /// where marks move only as their state changes.
    pub fn hover(self, mark: Moving, elapsed: f32) -> f32 {
        if self.plays != Some(IconMotion::Lively) || mark.is_change() {
            return 0.;
        }
        (elapsed / mark.length()).clamp(0., 1.)
    }
}

type Point = (f32, f32);
/// Maps (x, y) to (a x + c y + e, b x + d y + f).
type Turn = [f32; 6];
const STILL: Turn = [1., 0., 0., 1., 0., 0.];

/// One line or shape of a pose.
#[derive(Clone, Copy, Default)]
struct Figure {
    from: usize,
    to: usize,
    closed: bool,
    /// Strength of what fills it, and of the line round it.
    fill: f32,
    line: f32,
}
const POINTS: usize = 720;
const FIGURES: usize = 32;
/// What a mark that stands off its tile casts on it.
const SHADOW: (u32, f32) = (0x05060c, 0.4);
/// The parts of a mark as they stand at one moment, in pixels from the
/// corner of its box.
struct Pose {
    points: [Point; POINTS],
    used: usize,
    figures: [Figure; FIGURES],
    count: usize,
    fit: Fit,
    turn: Turn,
    alpha: f32,
    /// The stretch of each line that is drawn.
    trim: (f32, f32),
}
impl Pose {
    fn new(fit: Fit) -> Self {
        Self {
            points: [(0., 0.); POINTS],
            used: 0,
            figures: [Figure::default(); FIGURES],
            count: 0,
            fit,
            turn: STILL,
            alpha: 1.,
            trim: (0., 1.),
        }
    }
    /// Where a place on the grid is, before any turn.
    fn at(&self, p: Point) -> Point {
        let (x, y) = self.fit.at(p);
        (x + self.fit.shift.0, y + self.fit.shift.1)
    }
    /// Draw with the parts turned by `degrees`, scaled and moved about a
    /// place on the grid. `by` is in units of the grid too.
    fn about(
        &mut self,
        pivot: Point,
        (degrees, sx, sy): (f32, f32, f32),
        by: Point,
        draw: impl FnOnce(&mut Self),
    ) {
        let ((px, py), k) = (self.at(pivot), self.fit.k);
        let (s, c) = degrees.to_radians().sin_cos();
        let (a, b, c, d) = (c * sx, s * sx, -s * sy, c * sy);
        let (e, f) = (
            px - a * px - c * py + by.0 * k,
            py - b * px - d * py + by.1 * k,
        );
        let o = self.turn;
        let old = std::mem::replace(
            &mut self.turn,
            [
                o[0] * a + o[2] * b,
                o[1] * a + o[3] * b,
                o[0] * c + o[2] * d,
                o[1] * c + o[3] * d,
                o[0] * e + o[2] * f + o[4],
                o[1] * e + o[3] * f + o[5],
            ],
        );
        draw(self);
        self.turn = old
    }
    fn faded(&mut self, alpha: f32, draw: impl FnOnce(&mut Self)) {
        let old = self.alpha;
        self.alpha = old * alpha.clamp(0., 1.);
        draw(self);
        self.alpha = old
    }
    fn trimmed(&mut self, trim: (f32, f32), draw: impl FnOnce(&mut Self)) {
        let old = std::mem::replace(&mut self.trim, trim);
        draw(self);
        self.trim = old
    }
    /// Take a point as it is, in pixels.
    fn put(&mut self, p: Point) {
        if self.used < POINTS {
            let t = self.turn;
            self.points[self.used] = (
                t[0] * p.0 + t[2] * p.1 + t[4],
                t[1] * p.0 + t[3] * p.1 + t[5],
            );
            self.used += 1
        }
    }
    fn curve(&mut self, a: Point, b: Point, c: Point, d: Point, steps: usize) {
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let u = 1. - t;
            let (p, q, r, s) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
            self.put((
                p * a.0 + q * b.0 + r * c.0 + s * d.0,
                p * a.1 + q * b.1 + r * c.1 + s * d.1,
            ))
        }
    }
    /// Close off the points taken since `from` as one figure.
    fn end(&mut self, from: usize, closed: bool, fill: f32, line: f32) {
        let whole = self.trim == (0., 1.);
        if !whole {
            self.used = cut(&mut self.points[from..self.used], closed, self.trim) + from
        }
        if self.count < FIGURES && self.used > from + 1 && self.alpha > 0. {
            // A shape is filled once its line has gone most of the way.
            let shown = ((self.trim.1 - self.trim.0) * 3. - 2.).clamp(0., 1.);
            self.figures[self.count] = Figure {
                from,
                to: self.used,
                closed: closed && whole,
                fill: fill * self.alpha * if whole { 1. } else { shown },
                line: line * self.alpha,
            };
            self.count += 1
        }
    }
    /// A rounded box from its sides in pixels.
    fn boxed(&mut self, (x, y, w, h): (f32, f32, f32, f32), r: f32, fill: f32, line: f32) {
        let r = r.min(w / 2.).min(h / 2.).max(0.);
        let from = self.used;
        let k = r * 0.4477;
        let (right, foot) = (x + w, y + h);
        self.put((x + r, y));
        self.put((right - r, y));
        self.curve(
            (right - r, y),
            (right - k, y),
            (right, y + k),
            (right, y + r),
            5,
        );
        self.put((right, foot - r));
        self.curve(
            (right, foot - r),
            (right, foot - k),
            (right - k, foot),
            (right - r, foot),
            5,
        );
        self.put((x + r, foot));
        self.curve(
            (x + r, foot),
            (x + k, foot),
            (x, foot - k),
            (x, foot - r),
            5,
        );
        self.put((x, y + r));
        self.curve((x, y + r), (x, y + k), (x + k, y), (x + r, y), 5);
        self.end(from, true, fill, line)
    }
    fn round(&mut self, (x, y): Point, (rx, ry): Point, fill: f32, line: f32) {
        let from = self.used;
        let steps = if rx > 3. { 32 } else { 14 };
        for i in 0..steps {
            let (s, c) = (i as f32 / steps as f32 * std::f32::consts::TAU).sin_cos();
            self.put((x + rx * s, y - ry * c))
        }
        self.end(from, true, fill, line)
    }
    /// A figure of straight sides, each corner with a radius of its own.
    fn poly(&mut self, points: &[(f32, f32, f32)], fill: f32) {
        let from = self.used;
        let n = points.len();
        for i in 0..n {
            let (a, p, b) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
            let toward = |q: (f32, f32, f32)| {
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let t = (p.2 / dx.hypot(dy).max(0.01)).min(0.5);
                (p.0 + dx * t, p.1 + dy * t)
            };
            let (start, end) = (toward(a), toward(b));
            self.put(start);
            let pull = |q: Point| (q.0 + (p.0 - q.0) * 0.56, q.1 + (p.1 - q.1) * 0.56);
            self.curve(start, pull(start), pull(end), end, 4)
        }
        self.end(from, true, fill, 0.)
    }
    fn steps(&mut self, start: Point, path: impl FnOnce(&mut dyn FnMut(Path)), fine: usize) {
        let mut last = start;
        self.put(start);
        path(&mut |step| match step {
            Path::Move(x, y) | Path::Line(x, y) => {
                self.put((x, y));
                last = (x, y)
            }
            Path::Curve(a, b, c, d, x, y) => {
                self.curve(last, (a, b), (c, d), (x, y), fine);
                last = (x, y)
            }
        })
    }
    /// The grid's own move from the drawing to the box.
    fn shifted(&self, step: Path) -> Path {
        let (x, y) = self.fit.shift;
        match step {
            Path::Move(a, b) => Path::Move(a + x, b + y),
            Path::Line(a, b) => Path::Line(a + x, b + y),
            Path::Curve(a, b, c, d, e, f) => Path::Curve(a + x, b + y, c + x, d + y, e + x, f + y),
        }
    }
    fn part(&mut self, part: &Part) {
        let (fit, from) = (self.fit, self.used);
        let ((ox, oy), k) = (fit.shift, fit.k);
        let sides = |x: f32, y: f32, w: f32, h: f32| {
            let ((l, t), (r, b)) = (fit.at((x, y)), fit.at((x + w, y + h)));
            (l + ox, t + oy, r - l, b - t)
        };
        match *part {
            Pane(x, y, w, h, r) => self.boxed(sides(x, y, w, h), r * k, TONE, 1.),
            Block(x, y, w, h, r) => self.boxed(sides(x, y, w, h), r * k, 1., 0.),
            Oval(x, y, rx, ry, tone) => {
                let (l, t, w, h) = sides(x - rx, y - ry, 2. * rx, 2. * ry);
                self.round(
                    (l + w / 2., t + h / 2.),
                    (w / 2., h / 2.),
                    if tone { TONE } else { 0. },
                    1.,
                )
            }
            Dot(x, y, r) => {
                let (x, y, r) = fit.dot(x, y, r);
                self.round((x + ox, y + oy), (r, r), 1., 0.)
            }
            Comb(x, y, pitch, wide, tall) => fit.comb((x, y), pitch, wide, tall, |(x, y, w, h)| {
                self.boxed((x + ox, y + oy, w, h), 1.7 * k, 1., 0.)
            }),
            Points(x, y, across, down, r, cols, rows) => {
                fit.points((x, y), (across, down), r, cols, rows, |x, y, d| {
                    self.boxed((x + ox, y + oy, d, d), d / 2., 1., 0.)
                })
            }
            Mesh(x, y, pitch, side, rows) => {
                fit.mesh((x, y), pitch, side, rows, |x, y, d, filled| {
                    let (fill, line) = if filled { (1., 0.) } else { (0., 1.) };
                    self.boxed((x + ox, y + oy, d, d), d * 0.22, fill, line)
                })
            }
            Body(points, r) | Run(points, r) | Solid(points, r) => {
                let closed = !matches!(part, Run(..));
                let mut set = [(0., 0.); 32];
                let n = points.len().min(set.len());
                for (to, p) in set.iter_mut().zip(points) {
                    *to = self.at(*p)
                }
                let mut path = [Path::Line(0., 0.); 72];
                let mut len = 0;
                let start = family::soften(&set[..n], r * k, closed, |step| {
                    path[len] = step;
                    len += 1
                });
                self.steps(start, |to| path[..len].iter().for_each(|s| to(*s)), 5);
                match part {
                    Body(..) => self.end(from, true, TONE, 1.),
                    Run(..) => self.end(from, false, 0., 1.),
                    _ => self.end(from, true, 1., 0.),
                }
            }
            Arc(x, y, r, a, b) => {
                let (x, y, r) = fit.arc((x, y, r), a, b);
                let mut path = [Path::Line(0., 0.); 5];
                let mut len = 0;
                let start = family::arc((x + ox, y + oy, r), a, b, |step| {
                    path[len] = step;
                    len += 1
                });
                self.steps(start, |to| path[..len].iter().for_each(|s| to(*s)), 9);
                self.end(from, false, 0., 1.)
            }
            Drawn(x, y, steps, _) | Full(x, y, steps) => {
                let start = self.at((x, y));
                let mut path = [Path::Line(0., 0.); 16];
                let n = steps.len().min(path.len());
                for (to, step) in path.iter_mut().zip(steps) {
                    *to = self.shifted(fit.path(*step))
                }
                self.steps(start, |to| path[..n].iter().for_each(|s| to(*s)), 9);
                match *part {
                    Full(..) => self.end(from, true, 1., 0.),
                    Drawn(.., true) => self.end(from, true, TONE, 1.),
                    _ => self.end(from, false, 0., 1.),
                }
            }
            Star(x, y, r) => {
                let (x, y, r) = fit.star(x, y, r);
                let (start, path) = family::star(x + ox, y + oy, r);
                self.steps(start, |to| path.iter().for_each(|s| to(*s)), 5);
                self.end(from, true, 1., 0.)
            }
        }
    }
    /// The points of one open part, evenly spaced along it.
    fn even(&mut self, part: &Part) -> [Point; EVEN] {
        let (from, count) = (self.used, self.count);
        self.part(part);
        let even = spaced(&self.points[from..self.used]);
        (self.used, self.count) = (from, count);
        even
    }
    fn all(&mut self, (frame, own): (&[Part], &[Part])) {
        for part in frame.iter().chain(own) {
            self.part(part)
        }
    }
}
/// How many points a line has while it becomes another.
const EVEN: usize = 40;
fn length(points: &[Point]) -> f32 {
    points
        .windows(2)
        .map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1))
        .sum()
}
/// A place `far` along a run of points.
fn along(points: &[Point], mut far: f32) -> Point {
    for p in points.windows(2) {
        let step = (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
        if far <= step {
            let t = far / step.max(0.001);
            return (
                p[0].0 + (p[1].0 - p[0].0) * t,
                p[0].1 + (p[1].1 - p[0].1) * t,
            );
        }
        far -= step
    }
    points.last().copied().unwrap_or_default()
}
fn spaced(points: &[Point]) -> [Point; EVEN] {
    let whole = length(points);
    std::array::from_fn(|i| along(points, whole * i as f32 / (EVEN - 1) as f32))
}
/// Keep the stretch of a run between two shares of its length, in place.
/// Returns how many points are left.
fn cut(points: &mut [Point], closed: bool, (from, to): (f32, f32)) -> usize {
    let mut run = [(0., 0.); 200];
    let mut n = points.len().min(run.len() - 1);
    run[..n].copy_from_slice(&points[..n]);
    if closed && n > 0 {
        run[n] = run[0];
        n += 1
    }
    let whole = length(&run[..n]);
    if to <= from || whole <= 0. {
        return 0;
    }
    let (from, to) = (from.max(0.) * whole, to.min(1.) * whole);
    let mut kept = 0;
    let mut keep = |p: Point| {
        if kept < points.len() {
            points[kept] = p;
            kept += 1
        }
    };
    keep(along(&run[..n], from));
    let mut far = 0.;
    for p in run[..n].windows(2) {
        far += (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
        if far > from && far < to {
            keep(p[1])
        }
    }
    keep(along(&run[..n], to));
    kept
}

fn mix_of(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn between(a: Point, b: Point, t: f32) -> Point {
    (mix_of(a.0, b.0, t), mix_of(a.1, b.1, t))
}
/// The share of a stretch of the phase that has passed.
fn stage(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0., 1.)
}
fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}
fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
/// Arrive at one: a little past it and back, or straight there when calm.
fn settle(t: f32, calm: bool) -> f32 {
    if calm {
        return ease_out(t);
    }
    let u = t - 1.;
    1. + 2.7 * u * u * u + 1.7 * u * u
}
/// There and back, nought at both ends.
fn swell(t: f32) -> f32 {
    (std::f32::consts::PI * t).sin().max(0.)
}

/// Pose `mark` at phase `t`. `size` picks the drawing.
fn pose(mark: Moving, t: f32, size: f32, fits: (Fit, Fit), calm: bool) -> Pose {
    use std::f32::consts::TAU;
    let (rest, after) = mark.ends();
    let parts = |g: Glyph| family::parts(g, size);
    let mut p = Pose::new(fits.0);
    let line = fits.0.stroke;
    match mark {
        Moving::PlayPause => {
            // The triangle comes apart down its middle, and each half
            // squares off into a bar.
            let e = settle(t, calm);
            let play = [
                (6., 3.2),
                (13.3, 7.6),
                (20.6, 12.),
                (13.3, 16.4),
                (6., 20.8),
            ];
            let play = play.map(|q| p.at(q));
            let k = fits.0.k;
            let mut bars = [(0., 0., 0., 0.); 2];
            let mut n = 0;
            if let ([], [Comb(x, y, pitch, wide, tall)]) = family::parts(after, size) {
                fits.1.comb((*x, *y), *pitch, *wide, tall, |bar| {
                    bars[n] = bar;
                    n += 1
                })
            }
            let (ox, oy) = fits.1.shift;
            let corners = bars.map(|(x, y, w, h)| {
                let (l, t) = (x + ox, y + oy);
                [(l, t), (l + w, t), (l + w, t + h), (l, t + h)]
            });
            // The seam overlaps until the halves part.
            let seam = 0.6 * k * (1. - stage(t, 0., 0.15));
            let halves = [
                [
                    (play[0], 2.4),
                    ((play[1].0 + seam, play[1].1), 0.),
                    ((play[3].0 + seam, play[3].1), 0.),
                    (play[4], 2.4),
                ],
                [
                    ((play[1].0 - seam, play[1].1), 0.),
                    (play[2], 1.2),
                    (play[2], 1.2),
                    ((play[3].0 - seam, play[3].1), 0.),
                ],
            ];
            for (half, bar) in halves.into_iter().zip(corners) {
                let mut points = [(0., 0., 0.); 4];
                for (to, ((q, r), b)) in points.iter_mut().zip(half.into_iter().zip(bar)) {
                    let at = between(q, b, e);
                    *to = (at.0, at.1, mix_of(r, 1.7, t) * k)
                }
                p.poly(&points, 1.)
            }
        }
        Moving::PlusClose => {
            let e = settle(t, calm);
            let middle = between(p.at((12., 12.)), Pose::new(fits.1).at((12., 12.)), e);
            let reach = mix_of(7.2, 8.77, ease(t)) * fits.0.k;
            for turn in [45. * e, 45. * e + 90.] {
                let (s, c) = turn.to_radians().sin_cos();
                let from = p.used;
                p.put((middle.0 - c * reach, middle.1 - s * reach));
                p.put((middle.0 + c * reach, middle.1 + s * reach));
                p.end(from, false, 0., 1.)
            }
        }
        Moving::Bell => {
            let swings = if calm { 1.5 } else { 2.5 };
            let fall = (1. - t).powf(1.4);
            let swing = |late: f32| (TAU * swings * (t - late).max(0.)).sin() * fall;
            let (_, own) = parts(rest);
            p.about((12., 3.4), (15. * swing(0.), 1., 1.), (0., 0.), |p| {
                p.part(&own[0]);
                // The clapper hangs behind the bell it strikes.
                p.about((12., 8.), (-13. * swing(0.07), 1., 1.), (0., 0.), |p| {
                    p.part(&own[1])
                })
            })
        }
        Moving::Gear => {
            let e = settle(t, calm);
            p.about((12., 12.), (60. * e, 1., 1.), (0., 0.), |p| {
                p.all(parts(rest))
            })
        }
        Moving::Search => {
            // The lens goes round what it is looking for, and leans into it.
            let e = ease(t);
            let (s, c) = (TAU * e).sin_cos();
            let by = (1.7 * s, 1.7 * (c - 1.) * 0.8);
            p.about((12., 12.), (-9. * swell(t), 1., 1.), by, |p| {
                for part in parts(rest).1 {
                    match part {
                        // The glint stays with the light as the lens turns.
                        Arc(x, y, r, a, b) => {
                            let turn = 26. * swell(t);
                            p.about((*x, *y), (turn, 1., 1.), (0., 0.), |p| {
                                p.part(&Arc(*x, *y, *r, *a, *b))
                            })
                        }
                        _ => p.part(part),
                    }
                }
            })
        }
        Moving::Wave => {
            let fall = swell(t.powf(0.7));
            let beats = if calm { 1. } else { 1.6 };
            let fit = p.fit;
            if let [Comb(x, y, pitch, wide, tall)] = parts(rest).1 {
                let mut i = 0.;
                fit.comb((*x, *y), *pitch, *wide, tall, |(x, y, w, h)| {
                    let beat = (TAU * beats * t - i * 1.25_f32).sin();
                    let grown = (h * (1. + fall * (0.62 * beat - 0.12))).max(w);
                    let top = y + (h - grown) / 2.;
                    p.boxed(
                        (x + fit.shift.0, top + fit.shift.1, w, grown),
                        1.7 * fit.k,
                        1.,
                        0.,
                    );
                    i += 1.
                })
            }
        }
        Moving::Camera => {
            let shut = swell(stage(t, 0., 0.62));
            let let_go = if calm { 0. } else { swell(stage(t, 0.62, 1.)) };
            let near = 2.1 * shut - 0.7 * let_go;
            let (frame, own) = parts(rest);
            for (corner, (x, y)) in frame
                .iter()
                .zip([(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)])
            {
                p.about((12., 12.), (0., 1., 1.), (x * near, y * near), |p| {
                    p.part(corner)
                })
            }
            let press = 1. - 0.34 * shut + 0.12 * let_go;
            p.about((12., 12.), (0., press, press), (0., 0.), |p| {
                p.part(&own[0])
            });
            // The light of the shot, passing outward from the button.
            let flash = stage(t, 0.34, 0.8);
            if flash > 0. && flash < 1. {
                let middle = p.at((12., 12.));
                let r = mix_of(3., 6.4, ease_out(flash)) * p.fit.k;
                p.faded(0.6 * (1. - flash), |p| p.round(middle, (r, r), 0., 1.))
            }
        }
        Moving::LockUnlock => {
            let e = settle(t, calm);
            let (shut, open) = (&parts(rest).1[0], &parts(after).1[0]);
            let (from, to) = (p.even(shut), p.even(open));
            // It is pulled up before it swings free.
            let up = -1.5 * swell(stage(t, 0., 0.8)) * p.fit.k;
            let start = p.used;
            for (i, (a, b)) in from.into_iter().zip(to).enumerate() {
                // The leg stays in the body while the arch rises.
                let rise = if i < 3 { i as f32 / 3. } else { 1. };
                let (x, y) = between(a, b, e);
                p.put((x, y + up * rise))
            }
            p.end(start, false, 0., 1.);
            let give = if calm { 0. } else { 0.5 * swell(t) };
            p.about((12., 21.), (0., 1., 1.), (0., give), |p| {
                for part in &parts(rest).1[1..] {
                    p.part(part)
                }
            })
        }
        Moving::DownloadCheck => {
            let fall = ease(stage(t, 0., 0.42));
            let turn = settle(stage(t, 0.34, 1.), calm);
            let own = parts(rest).1;
            // The arrow drops into the tray and is gone.
            p.faded(1. - stage(t, 0.26, 0.46), |p| {
                p.about(
                    (12., 15.),
                    (0., 1., 1. - 0.5 * fall),
                    (0., 4.6 * fall),
                    |p| {
                        p.part(&own[0]);
                        p.part(&own[1])
                    },
                )
            });
            let tray = p.even(&own[2]);
            p.fit = fits.1;
            let check = p.even(&parts(after).1[0]);
            let give = 0.9 * swell(stage(t, 0.24, 0.5)) * p.fit.k;
            let from = p.used;
            for (a, b) in tray.into_iter().zip(check) {
                let (x, y) = between(a, b, turn);
                p.put((x, y + give))
            }
            p.end(from, false, 0., 1.)
        }
        Moving::MicMute => {
            // What the two share stays. The stroke arrives, and the outline
            // under it gives way.
            let e = ease_out(t);
            p.faded(1. - stage(t, 0.1, 0.6), |p| p.all(parts(rest)));
            for part in parts(after).1 {
                match part {
                    Run([(4., 4.), ..], _) => p.trimmed((0., e), |p| p.part(part)),
                    _ => p.part(part),
                }
            }
        }
        Moving::Chevron => {
            let e = settle(t, calm);
            p.about((12., 12.), (90. * e, 1., 1.), (0., 0.), |p| {
                p.all(parts(rest))
            })
        }
        Moving::Pin => {
            let up = swell(stage(t, 0., 0.5));
            let home = if calm { 0. } else { swell(stage(t, 0.5, 1.)) };
            let own = parts(rest).1;
            let by = (0., -2.4 * up + 0.8 * home);
            p.about(
                (12., 21.2),
                (-7. * up, 1. + 0.06 * home, 1. - 0.07 * home),
                by,
                |p| p.part(&own[0]),
            );
            p.about((12., 21.2), (-7. * up, 1., 1.), (0., -2. * up), |p| {
                p.part(&own[1])
            })
        }
        Moving::Cloud => {
            let far = (TAU * ease(t)).sin();
            let puff = if calm { 0. } else { 0.045 * swell(t) };
            p.about(
                (12., 18.8),
                (0., 1. + puff, 1. - puff),
                (1.5 * far, 0.),
                |p| p.all(parts(rest)),
            )
        }
        Moving::Calendar => {
            // The page is lifted from its foot, and the next one falls.
            let lifting = t < 0.5;
            let open = if lifting {
                1. - ease(stage(t, 0., 0.5))
            } else {
                settle(stage(t, 0.5, 1.), calm)
            };
            for (i, part) in parts(rest).1.iter().enumerate() {
                if i < 3 {
                    p.part(part);
                    continue;
                }
                p.about((12., 9.6), (0., 1., open.max(0.02)), (0., 0.), |p| {
                    p.faded(open, |p| p.part(part))
                })
            }
            // Its edge, seen on the way.
            if open < 0.94 {
                let from = p.used;
                let (l, y) = p.at((5.4, mix_of(9.6, 20.6, open)));
                let (r, _) = p.at((18.6, 12.));
                p.put((l, y));
                p.put((r, y));
                p.faded(0.8, |p| p.end(from, false, 0., 1.))
            }
        }
        Moving::Timer => {
            let e = settle(stage(t, 0.1, 1.), calm);
            let push = swell(stage(t, 0., 0.3));
            let size_down = 0.9 * push;
            for part in parts(rest).1 {
                match part {
                    Run([(9.4, _), ..], _) => {
                        p.about((12., 6.), (0., 1., 1.), (0., size_down), |p| p.part(part))
                    }
                    Run([(12., 13.6), ..], _) => {
                        p.about((12., 13.6), (360. * e, 1., 1.), (0., 0.), |p| p.part(part))
                    }
                    _ => p.part(part),
                }
            }
        }
        Moving::Battery => {
            // It runs down, charges to the brim and comes to rest.
            let own = parts(rest).1;
            for part in own {
                let Block(x, y, w, h, r) = part else {
                    p.part(part);
                    continue;
                };
                let (left, top) = p.at((*x, *y));
                let (right, foot) = p.at((x + w, y + h));
                let brim = p.at((16.7, 0.)).0;
                let level = if t < 0.24 {
                    mix_of(right, left + line, ease(stage(t, 0., 0.24)))
                } else if t < 0.72 {
                    mix_of(left + line, brim, ease_out(stage(t, 0.24, 0.72)))
                } else {
                    mix_of(brim, right, ease(stage(t, 0.72, 1.)))
                };
                p.boxed((left, top, level - left, foot - top), r * p.fit.k, 1., 0.)
            }
        }
        Moving::Trash => {
            let up = if calm {
                swell(t)
            } else {
                // It drops, and rattles once.
                swell(stage(t, 0., 0.7)) + 0.22 * swell(stage(t, 0.7, 1.))
            };
            for (i, part) in parts(rest).1.iter().enumerate() {
                if i < 2 {
                    let tip = (-19. * up, 1., 1.);
                    p.about((4., 6.4), tip, (0., -1.1 * up), |p| p.part(part))
                } else {
                    p.part(part)
                }
            }
        }
        Moving::Copy => {
            // The two draw together and spring apart to where they were.
            let near = swell(stage(t, 0., 0.7)) - if calm { 0. } else { 0.25 } * swell(t.powi(3));
            for (part, way) in parts(rest).1.iter().zip([0.9, -2.3]) {
                let by = way * near;
                p.about((12., 12.), (0., 1., 1.), (by, by), |p| p.part(part))
            }
        }
        Moving::Shelf => {
            // The short card follows the tall one, and the shelf takes them.
            let lift = |from: f32| {
                let t = stage(t, from, from + 0.74);
                swell(t.powf(0.8)) - if calm { 0. } else { 0.14 * swell(t.powi(4)) }
            };
            let (tall, short) = (lift(0.), lift(0.22));
            for (i, part) in parts(rest).1.iter().enumerate() {
                let up = [2. * short, 2.7 * tall, 0., 2.7 * tall][i.min(3)];
                p.about((12., 20.8), (0., 1., 1.), (0., -up), |p| p.part(part))
            }
        }
        Moving::Pencil => {
            // It goes along the line it writes and rocks on its point.
            let rock = (TAU * if calm { 1. } else { 2. } * t).sin() * swell(t);
            let along = 2.2 * swell(t);
            p.about((3.7, 20.3), (5. * rock, 1., 1.), (along, 0.), |p| {
                p.all(parts(rest))
            });
            let from = p.used;
            let (l, y) = p.at((3.4, 21.4));
            let (r, _) = p.at((3.4 + 9. * ease(stage(t, 0.05, 0.6)), 21.4));
            p.put((l, y));
            p.put((r, y));
            p.faded(1. - stage(t, 0.7, 1.), |p| p.end(from, false, 0., 1.))
        }
        Moving::Record => {
            let shut = swell(stage(t, 0., 0.5));
            let press = 1. - 0.3 * shut + if calm { 0. } else { 0.12 } * swell(stage(t, 0.5, 1.));
            let own = parts(rest).1;
            p.part(&own[0]);
            p.about((12., 12.), (0., press, press), (0., 0.), |p| {
                p.part(&own[1])
            });
            let light = stage(t, 0.3, 0.9);
            if light > 0. && light < 1. {
                let middle = p.at((12., 12.));
                let r = mix_of(4.2, 8.4, ease_out(light)) * p.fit.k;
                p.faded(0.7 * (1. - light), |p| p.round(middle, (r, r), 0., 1.))
            }
        }
        Moving::TextScan => {
            let (frame, own) = parts(rest);
            for part in frame {
                p.part(part)
            }
            // The letter is dim until the line has read it.
            let e = ease(t);
            p.faded(1. - 0.45 * swell(t), |p| {
                for part in own {
                    p.part(part)
                }
            });
            let from = p.used;
            let (l, y) = p.at((5.6, mix_of(6.4, 17.6, e)));
            let (r, _) = p.at((18.4, 12.));
            p.put((l, y));
            p.put((r, y));
            p.faded(swell(t).sqrt(), |p| p.end(from, false, 0., 1.))
        }
        Moving::Close => {
            let e = settle(t, calm);
            p.about((12., 12.), (90. * e, 1., 1.), (0., 0.), |p| {
                p.all(parts(rest))
            })
        }
    }
    p
}

impl Canvas<'_> {
    /// Draw a mark part of the way through what it does. See `Moving`. The
    /// phase comes from `Manner`, or from any spring of the surface's own.
    pub fn moving(&self, mark: Moving, t: f32, (x, y): (f32, f32), size: f32, n: u32, how: Manner) {
        let (rest, after) = mark.ends();
        if t.is_nan() || t <= 0. {
            return self.glyph(rest, x, y, size, n);
        }
        if t >= 1. {
            return self.glyph(after, x, y, size, n);
        }
        let seat = self.glyph_seat(rest, x, y, size, false);
        let fits = if seat.fit.is_free() {
            (seat.fit, seat.fit)
        } else {
            (seat.fit, fitted(after, seat.size))
        };
        let shift = seat.fit.shift;
        let at = (
            seat.at.0 - shift.0 * seat.scale,
            seat.at.1 - shift.1 * seat.scale,
        );
        // Only these change by a line. The others move the part that moves.
        let redrawn = matches!(
            mark,
            Moving::PlayPause | Moving::PlusClose | Moving::DownloadCheck
        );
        let calm = how.calm || how.world != World::Gel;
        let set = |mark: Moving, t: f32| pose(mark, t, seat.size, fits, calm);
        match how.world {
            World::Cells if !seat.fit.is_free() => {
                self.in_cells(mark, t, (at, seat.scale, seat.size), n, how.calm, fits)
            }
            World::Line if redrawn => self.local(at.0, at.1, seat.scale, || {
                let (mut old, mut new) = (Pose::new(fits.0), Pose::new(fits.1));
                let (gone, come) = (stage(t, 0., 0.5), ease_out(stage(t, 0.15, 1.)));
                if mark == Moving::PlayPause {
                    // A bar is a broad line, drawn from its top.
                    old.faded(1. - gone, |p| p.all(family::parts(rest, seat.size)));
                    new.about((12., 4.), (0., 1., come), (0., 0.), |p| {
                        p.all(family::parts(after, seat.size))
                    })
                } else {
                    let trim = (ease(gone), 1.);
                    old.trimmed(trim, |p| p.all(family::parts(rest, seat.size)));
                    new.trimmed((0., come), |p| p.all(family::parts(after, seat.size)))
                }
                self.posed(&old, fits.0.stroke, n, 0.);
                self.posed(&new, fits.1.stroke, n, 0.)
            }),
            _ => self.local(at.0, at.1, seat.scale, || {
                self.posed(&set(mark, t), fits.0.stroke, n, 0.)
            }),
        }
    }
    /// Paint a pose, over a shadow of itself `drop` pixels below when that is
    /// not nought. Building the shapes is most of the cost, so both share
    /// them.
    fn posed(&self, p: &Pose, stroke: f32, n: u32, drop: f32) {
        let mut path = [Path::Line(0., 0.); 200];
        let mut shapes = [const { None }; FIGURES];
        let figures = &p.figures[..p.count];
        for (to, figure) in shapes.iter_mut().zip(figures) {
            let points = &p.points[figure.from..figure.to];
            let Some((first, rest)) = points.split_first() else {
                continue;
            };
            let len = rest.len().min(path.len());
            for (to, q) in path.iter_mut().zip(rest) {
                *to = Path::Line(q.0, q.1)
            }
            *to = self.outline(first.0, first.1, &path[..len], figure.closed)
        }
        let paint = |n: u32| {
            for (shape, figure) in shapes.iter().zip(figures) {
                let Some(shape) = shape else { continue };
                if figure.fill > 0. {
                    self.solid(shape, n, figure.fill.min(1.), 0.)
                }
                if figure.line > 0. {
                    self.solid(shape, n, figure.line.min(1.), stroke)
                }
            }
        };
        if drop > 0. {
            self.local(0., drop, 1., || self.fade(SHADOW.1, || paint(SHADOW.0)))
        }
        paint(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORLDS: [World; 3] = [World::Gel, World::Cells, World::Line];
    /// Both ends are the still marks. On the way it is neither, and it never
    /// blinks out.
    #[test]
    fn every_mark_starts_and_ends_still() {
        let (r, _) = headless(1, 1).unwrap();
        let image = |draw: &dyn Fn(&Canvas)| r.snapshot(48., 48., 1., |c| draw(c)).unwrap().pixels;
        for world in WORLDS {
            for calm in [false, true] {
                let how = Manner {
                    world,
                    calm,
                    plays: Some(IconMotion::Lively),
                };
                for &mark in Moving::ALL {
                    for size in [16., 20., 32.] {
                        let at = |t: f32| image(&|c| c.moving(mark, t, (6., 6.), size, WHITE, how));
                        let still = |g: Glyph| image(&|c| c.glyph(g, 6., 6., size, WHITE));
                        let ink = |v: &[u8]| v.iter().map(|b| u32::from(*b)).sum::<u32>();
                        let (rest, after) = mark.ends();
                        assert!(at(0.) == still(rest), "{mark:?} {world:?}");
                        assert!(at(1.) == still(after), "{mark:?} {world:?}");
                        let least = ink(&still(rest)).min(ink(&still(after)));
                        let mut moved = false;
                        for i in 1..12 {
                            let frame = at(i as f32 / 12.);
                            moved |= frame != still(rest) && frame != still(after);
                            assert!(ink(&frame) * 4 > least, "{mark:?} {world:?} {size} {i}")
                        }
                        assert!(moved, "{mark:?} {world:?}")
                    }
                }
            }
        }
    }
    #[test]
    fn settings_say_when_a_mark_moves() {
        let p = Palette::solid(0, 0);
        let mut prefs = Preferences::default();
        let how = |prefs: &Preferences, reduce| Manner::new(&p, prefs, reduce);
        assert_eq!(how(&prefs, false).hover(Moving::Bell, 0.4), 0.5);
        assert_eq!(how(&prefs, false).hover(Moving::PlayPause, 0.1), 0.);
        assert_eq!(how(&prefs, false).change(Moving::PlayPause, 9.), 1.);
        prefs.icon_motion = IconMotion::Subtle;
        assert_eq!(how(&prefs, false).hover(Moving::Bell, 0.4), 0.);
        assert_eq!(how(&prefs, false).change(Moving::Bell, 0.4), 0.5);
        assert_eq!(how(&prefs, true).change(Moving::Bell, 0.), 1.);
        prefs.icon_micro_animations = false;
        assert_eq!(how(&prefs, false).change(Moving::Bell, 0.), 1.);
        assert_eq!(Moving::gesture_of(Glyph::Gear), Some(Moving::Gear));
        assert_eq!(Moving::gesture_of(Glyph::Play), None);
    }
}
