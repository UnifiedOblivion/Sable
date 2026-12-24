//! The line round a window that Sable works in, as pixels: where it runs, how
//! much of it is there, and what it is made of. Nothing in here knows a
//! window or a device, so a test sees exactly what the screen will.
//!
//! It lies on other people's apps, on any colour. So its core always has an
//! edge of ink on both sides, and one of the two stands out from whatever is
//! under it.
use island::grip::{ASKS, LAMP};
use platform_win::accent::{contrast, Ramp};
use render::{mix, World, INK};

/// At 100 %: what is left at each corner of a line that has been let go, how
/// far the short stroke goes to each side, and the bend of a window's corner.
const STAY: f32 = 28.;
const RING_STAY: f32 = 15.;
const STROKE: f32 = 32.;
const BEND: f32 = 8.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}
impl Rect {
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn grown(&self, by: i32) -> Self {
        Self {
            l: self.l - by,
            t: self.t - by,
            r: self.r + by,
            b: self.b + by,
        }
    }
    pub fn within(&self, of: &Self) -> Self {
        Self {
            l: self.l.max(of.l),
            t: self.t.max(of.t),
            r: self.r.min(of.r),
            b: self.b.min(of.b),
        }
    }
}

/// What it is made of, by the style that is worn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub world: World,
    /// A contrast theme: its own two colours, and no shading.
    pub plain: bool,
    pub core: u32,
    pub pale: u32,
    pub edge: u32,
}
impl Look {
    pub fn of(world: World, ramp: Ramp) -> Self {
        // Over a background that suits neither, the better of the two stands
        // out by the root of their own contrast. Three to one takes nine.
        let core = match contrast(ramp.live2, INK) >= 9. {
            true => ramp.live2,
            false => ramp.pale,
        };
        Self {
            world,
            plain: false,
            core,
            pale: ramp.pale,
            edge: INK,
        }
    }
    pub fn plain(highlight: u32, window: u32) -> Self {
        Self {
            world: World::Line,
            plain: true,
            core: highlight,
            pale: highlight,
            edge: window,
        }
    }
    /// For the same line on the rim of the Notch.
    pub fn inks(&self) -> (u32, u32) {
        (self.core, self.pale)
    }
    /// The same for what asks.
    pub fn asking(self) -> Self {
        if self.plain {
            return self;
        }
        Self {
            core: ASKS,
            pale: ASKS,
            ..self
        }
    }
    fn cells(&self) -> bool {
        self.world == World::Cells && !self.plain
    }
    fn lit(&self) -> bool {
        self.world == World::Gel && !self.plain && self.core != ASKS
    }
}

/// How much of the line is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pose {
    /// The short stroke on the upper edge, grown so far: Sable works here
    /// through the app's own controls, and pointer and keys are the person's.
    Stroke(f32),
    /// It has run so far round the window, both ways at once. All the way it
    /// is closed: Sable has the pointer and the keys.
    Run(f32),
    /// It has opened so far. All the way only the corners are left: pointer
    /// and keys are the person's again.
    Open(f32),
}
impl Pose {
    /// One of the forms that stand, and not on the way from one to the next.
    pub fn rests(self) -> bool {
        let (Self::Stroke(k) | Self::Run(k) | Self::Open(k)) = self;
        k <= 0. || k >= 1.
    }
}
pub const CLOSED: Pose = Pose::Run(1.);
pub const OPEN: Pose = Pose::Open(1.);
pub const GONE: Pose = Pose::Run(0.);

/// The eight parts it has: each runs from a corner to where it meets the
/// next, and is measured from its corner.
pub const PARTS: usize = 8;
/// From the upper left corner to the right and down, then from the upper
/// right, the lower left and the lower right one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// It runs across, or else up and down.
    pub across: bool,
    pub right: bool,
    pub low: bool,
}
pub const fn part(i: usize) -> Part {
    Part {
        across: i.is_multiple_of(2),
        right: i / 2 % 2 == 1,
        low: i / 4 == 1,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Span {
    pub body: (f32, f32),
    pub low: Option<f32>,
    pub high: Option<f32>,
}

/// Where everything is, in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// The outer edge of the line.
    pub at: Rect,
    pub core: i32,
    pub edge: i32,
    /// The bend of the outer edge. Nought where the line is square.
    pub bend: f32,
    /// Where it starts and ends, from the left of `at`: the point of the
    /// upper edge nearest to the Notch.
    pub start: i32,
    /// How long the lower part of both sides is.
    pub foot: i32,
    /// What is left at each corner once it is open.
    pub stay: f32,
    pub s: f32,
}

impl Plan {
    /// Round the window whose visible frame is `window`, on this display, with
    /// the Notch at `notch`. It stands outside the window, and inside its edge
    /// where the display ends there. None where there is no room for a line.
    pub fn window(window: Rect, display: Rect, notch: i32, s: f32, look: &Look) -> Option<Self> {
        let core = match (look.plain, look.world) {
            (true, _) => 4. * s,
            (_, World::Line) => 2. * s,
            _ => 3. * s,
        };
        Self::made(window, display, notch, s, core, BEND * s, 0).map(|p| p.beaten(look))
    }
    /// Round a control, a little way off it.
    pub fn control(control: Rect, display: Rect, s: f32, look: &Look) -> Option<Self> {
        let core = if look.plain { 3. * s } else { 2. * s };
        let off = (4. * s).round() as i32 - 1;
        let middle = (control.l + control.r) / 2;
        let ring = Self::made(control, display, middle, s, core, 5. * s, off)?;
        let stay = RING_STAY * s;
        Some(Self { stay, ..ring }.beaten(look))
    }
    /// Move the places where two parts meet onto the beat of the cells, so
    /// that only the first of the two has a last cell longer than the rest.
    fn beaten(mut self, look: &Look) -> Self {
        if look.cells() {
            let (first, pitch) = (self.first(), self.pitch());
            let on = |long: i32| long - (long - first).rem_euclid(pitch);
            self.start = self.at.w() - on(self.at.w() - self.start);
            self.foot = on(self.foot)
        }
        self
    }
    fn made(
        around: Rect,
        display: Rect,
        start: i32,
        s: f32,
        core: f32,
        bend: f32,
        off: i32,
    ) -> Option<Self> {
        // Whole pixels: 3, 4, 5, 5 and 6 from 100 to 200 %.
        let core = core.round().max(1.) as i32;
        let edge = if s >= 2. { 2 } else { 1 };
        let wide = core + 2 * edge;
        let whole = around.grown(off + wide);
        let at = whole.within(&display);
        if at.w() < 6 * wide || at.h() < 6 * wide {
            return None;
        }
        // A window at the edge of its display has square corners.
        let bend = if at == whole {
            bend + (off + wide) as f32
        } else {
            0.
        };
        let room = (STROKE * s) as i32 + bend.ceil() as i32 + wide;
        let start = if at.w() > 2 * room {
            (start - at.l).clamp(room, at.w() - room)
        } else {
            at.w() / 2
        };
        Some(Self {
            at,
            core,
            edge,
            bend,
            start,
            foot: at.h() / 2,
            stay: STAY * s,
            s,
        })
    }
    pub fn wide(&self) -> i32 {
        self.core + 2 * self.edge
    }
    /// How tall the strips along the upper and the lower edge are: they hold
    /// the corners.
    pub fn tall(&self) -> i32 {
        self.wide().max(self.bend.ceil() as i32 + 1)
    }
    /// The four thin places it takes up: above, below, left and right.
    pub fn strips(&self) -> [Rect; 4] {
        let (o, tall, wide) = (self.at, self.tall(), self.wide());
        let (t, b) = (o.t + tall, o.b - tall);
        [
            Rect { b: t, ..o },
            Rect { t: b, ..o },
            Rect {
                t,
                b,
                r: o.l + wide,
                ..o
            },
            Rect {
                t,
                b,
                l: o.r - wide,
                ..o
            },
        ]
    }
    /// Where a plate of this size stands: on the middle of the upper line,
    /// and under it where the display ends there.
    pub fn plate(&self, (w, h): (i32, i32), display: &Rect) -> Rect {
        let middle = (self.at.l + self.at.r - w) / 2;
        let l = middle.min(display.r - w).max(display.l);
        let t = match self.at.t - h {
            above if above >= display.t => above,
            _ => self.at.t + self.wide(),
        };
        Rect {
            l,
            t,
            r: l + w,
            b: t + h,
        }
    }
    /// How long a part is.
    pub fn length(&self, i: usize) -> f32 {
        let p = part(i);
        let (w, h) = (self.at.w(), self.at.h());
        (match (p.across, p.right == p.low) {
            // Below they meet across from where they set off, so that both
            // ways round are the same length.
            (true, true) => self.start,
            (true, false) => w - self.start,
            (false, _) if p.low => self.foot,
            (false, _) => h - self.foot,
        }) as f32
    }
    /// The way from the start to the end, on either side.
    pub fn way(&self) -> f32 {
        (self.at.w() + self.at.h()) as f32
    }
    /// How far it has run where the short stroke becomes the line.
    pub fn stroke(&self) -> f32 {
        STROKE * self.s / self.way()
    }
    /// From where to where each part is seen, measured from its corner.
    pub fn seen(&self, pose: Pose) -> [(f32, f32); PARTS] {
        std::array::from_fn(|i| {
            let (p, long) = (part(i), self.length(i));
            match pose {
                Pose::Open(k) => {
                    let stay = self.stay.min(long);
                    (0., long + (stay - long) * k.clamp(0., 1.))
                }
                Pose::Stroke(k) => {
                    if !p.across || p.low || k <= 0. {
                        return (0., 0.);
                    }
                    ((long - STROKE * self.s * k.min(1.)).max(0.), long)
                }
                Pose::Run(d) => {
                    let ran = d.clamp(0., 1.) * self.way();
                    // What the parts before this one take of the way.
                    let top = self.length(if p.right { 2 } else { 0 });
                    let side = self.length(1);
                    let before = match (p.across, p.low) {
                        (true, false) => 0.,
                        (false, false) => top,
                        (false, true) => top + side,
                        (true, true) => top + self.at.h() as f32,
                    };
                    let here = (ran - before).clamp(0., long);
                    if here <= 0. {
                        return (0., 0.);
                    }
                    // It comes to its corner in the first and the third.
                    if p.across != p.low {
                        (long - here, long)
                    } else {
                        (0., here)
                    }
                }
            }
        })
    }

    /// From one cell to the next, and how wide a cell is.
    pub fn pitch(&self) -> i32 {
        self.core + (2. * self.s).round() as i32
    }
    /// How far a moving end reaches past what is whole behind it. Glass is
    /// round, a print thins out, and a drawn line is cut.
    pub fn end(&self, look: &Look) -> i32 {
        match (look.plain, look.world) {
            (false, World::Gel) => (self.wide() + 1) / 2,
            (false, World::Cells) => 4 * self.pitch(),
            _ => 0,
        }
    }
    /// A part as the compositor puts it together: the whole of its middle,
    /// and where the picture of a loose end begins, on either side.
    pub fn span(&self, i: usize, (lo, hi): (f32, f32), look: &Look, moves: bool) -> Span {
        if hi <= lo {
            return Span::default();
        }
        // A print that rests is whole up to its end.
        let end = match look.cells() && !moves {
            true => 0,
            false => self.end(look),
        } as f32;
        let from = |u: f32| self.stop(u, look);
        let low = (lo > 0.).then(|| from(lo));
        let high = (hi < self.length(i)).then(|| from(hi));
        Span {
            body: (
                low.map_or(lo, |u| u + end),
                high.map_or(hi, |u| u - end)
                    .max(low.map_or(lo, |u| u + end)),
            ),
            low: low.filter(|_| end > 0.),
            high: high.map(|u| u - end).filter(|_| end > 0.),
        }
    }
    /// A stretch of a part on the screen, as wide as the line.
    pub fn place(&self, i: usize, from: i32, to: i32) -> Rect {
        let (p, o, wide) = (part(i), self.at, self.wide());
        let across = |far: bool, l: i32, r: i32| {
            if far {
                (r - to, r - from)
            } else {
                (l + from, l + to)
            }
        };
        let edge = |far: bool, l: i32, r: i32| if far { (r - wide, r) } else { (l, l + wide) };
        let ((l, r), (t, b)) = if p.across {
            (across(p.right, o.l, o.r), edge(p.low, o.t, o.b))
        } else {
            (edge(p.right, o.l, o.r), across(p.low, o.t, o.b))
        };
        Rect { l, t, r, b }
    }
    /// The picture of a loose end of a part, begun at `from`. It is taken
    /// where the end will stand, so that its colour is right there.
    pub fn loose(&self, i: usize, from: f32, high: bool, look: &Look) -> (Rect, Vec<u8>) {
        let end = self.end(look);
        let from = from.round() as i32;
        let at = self.place(i, from, from + end);
        let mut seen = [(0., 0.); PARTS];
        let long = self.length(i);
        seen[i] = match high {
            true => (0., (from + end) as f32),
            false => (from as f32, long),
        };
        (at, self.paint_seen(look, &seen, true, at))
    }
    /// Where an end stands: a print goes from cell to cell.
    pub fn stop(&self, u: f32, look: &Look) -> f32 {
        if !look.cells() {
            return u;
        }
        let (first, pitch) = (self.first() as f32, self.pitch() as f32);
        // Half a gap before the next cell.
        let gap = (self.pitch() - self.core) as f32 / 2.;
        ((u - first) / pitch).round() * pitch + first - gap.floor()
    }
    /// Where the first cell of a part begins that is past the bend.
    fn first(&self) -> i32 {
        match self.bend {
            b if b <= 0. => self.edge,
            b => b.ceil() as i32 + (self.pitch() - self.core) / 2,
        }
    }

    /// The colour of the core at a point of `at`: the lamp is at the upper
    /// left.
    fn tone(&self, look: &Look, x: f32, y: f32) -> u32 {
        if !look.lit() {
            return look.core;
        }
        let (w, h) = (self.at.w() as f32 * 0.55, self.at.h() as f32);
        let t = (x * w + y * h) / (w * w + h * h);
        match t {
            t if t < 0.34 => mix(LAMP, look.pale, t.max(0.) / 0.34),
            t if t < 0.72 => mix(look.pale, look.core, (t - 0.34) / 0.38),
            _ => look.core,
        }
    }
    /// How deep a point is in from the outer edge.
    fn depth(&self, x: f32, y: f32) -> f32 {
        let (w, h) = (self.at.w() as f32, self.at.h() as f32);
        let (dx, dy) = (x.min(w - x), y.min(h - y));
        let r = self.bend;
        if dx < r && dy < r {
            r - (r - dx).hypot(r - dy)
        } else {
            dx.min(dy)
        }
    }
    /// The part a point belongs to and how far along it is. The strips above
    /// and below have the corners.
    fn whose(&self, x: i32, y: i32) -> (usize, f32) {
        let (w, h, tall) = (self.at.w(), self.at.h(), self.tall());
        let low = y >= h - tall;
        if y < tall || low {
            let from = if low { w - self.start } else { self.start };
            let right = x >= from;
            let u = if right { w - 1 - x } else { x };
            (
                usize::from(low) * 4 + usize::from(right) * 2,
                u as f32 + 0.5,
            )
        } else {
            let low = y >= h - self.foot;
            let right = x > w / 2;
            let u = if low { h - 1 - y } else { y };
            (
                usize::from(low) * 4 + usize::from(right) * 2 + 1,
                u as f32 + 0.5,
            )
        }
    }
    /// Whether a pixel of the core is in a cell. Along a side they keep an
    /// even beat from both corners, and the last one before two parts meet is
    /// as long as it has to be.
    fn cell(&self, i: usize, u: f32, x: f32, y: f32) -> bool {
        let first = self.first();
        let pitch = self.pitch();
        let n = u.floor() as i32 - first;
        if n >= 0 {
            // What is left of the part from where this cell begins.
            // Where no whole one fits behind it, it takes that place as well.
            let left = self.length(i) as i32 - first - n / pitch * pitch;
            let gap = pitch - self.core;
            let last = left < self.core || left > pitch && left < pitch + self.core;
            return n % pitch < if last { left - gap } else { self.core };
        }
        if self.bend <= 0. {
            return true;
        }
        // Three in the bend: in its middle and to both sides.
        let (w, h) = (self.at.w() as f32, self.at.h() as f32);
        let (dx, dy) = (x.min(w - x), y.min(h - y));
        let r = self.bend;
        let far = r - self.edge as f32 - self.core as f32 / 2.;
        let beat = pitch as f32 / far;
        [-beat, 0., beat].into_iter().any(|a| {
            let a = std::f32::consts::FRAC_PI_4 + a;
            let half = self.core as f32 / 2.;
            // On whole pixels, as every other cell.
            let set = |v: f32| (v - half).round() + half;
            let (cx, cy) = (set(r - far * a.cos()), set(r - far * a.sin()));
            (dx - cx).abs() < half && (dy - cy).abs() < half
        })
    }

    /// `area` of the line as it stands in this pose, in premultiplied BGRA.
    pub fn paint(&self, look: &Look, pose: Pose, area: Rect) -> Vec<u8> {
        self.paint_seen(look, &self.seen(pose), !pose.rests(), area)
    }
    /// A print that is on its way thins out at its ends.
    pub fn paint_seen(
        &self,
        look: &Look,
        seen: &[(f32, f32); PARTS],
        moves: bool,
        area: Rect,
    ) -> Vec<u8> {
        let mut out = vec![0; (area.w().max(0) * area.h().max(0) * 4) as usize];
        let (edge, wide) = (self.edge as f32, self.wide() as f32);
        let (w, h, tall) = (self.at.w(), self.at.h(), self.tall());
        let end = self.end(look) as f32;
        let ends: [(Option<f32>, Option<f32>); PARTS] = std::array::from_fn(|i| {
            let (lo, hi) = seen[i];
            let free = hi > lo;
            (
                (free && lo > 0.).then(|| self.stop(lo, look)),
                (free && hi < self.length(i)).then(|| self.stop(hi, look)),
            )
        });
        let round = look.world == World::Gel && !look.plain;
        for (n, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = n as i32 % area.w() + area.l - self.at.l;
            let y = n as i32 / area.w() + area.t - self.at.t;
            // Between its strips there is nothing.
            let side = y >= tall && y < h - tall;
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            if side && x >= self.wide() && x < w - self.wide() {
                continue;
            }
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let depth = self.depth(fx, fy);
            if depth > wide + 1. {
                continue;
            }
            let (i, u) = self.whose(x, y);
            if seen[i].1 <= seen[i].0 {
                continue;
            }
            let cover = |d: f32| (d + 0.5).clamp(0., 1.);
            let mut band = cover(depth) * cover(wide - depth);
            let mut core = cover(depth - edge) * cover(wide - edge - depth);
            // How far past a free end this is.
            let mut thin = false;
            for past in [ends[i].0.map(|e| e - u), ends[i].1.map(|e| u - e)]
                .into_iter()
                .flatten()
            {
                if past <= -end || end == 0. && past <= 0. {
                    continue;
                }
                if round {
                    // The last bit of it is a half disc.
                    let past = past + wide / 2.;
                    let off = past.max(0.).hypot(depth - wide / 2.);
                    band = band.min(cover(wide / 2. - off));
                    core = core.min(cover(wide / 2. - edge - off))
                } else if look.cells() && past <= 0. {
                    // The last but one of the cells is not there.
                    let k = ((-past) / self.pitch() as f32) as i32;
                    thin |= moves && k == 1
                } else {
                    (band, core) = (0., 0.)
                }
            }
            if look.cells() && (thin || !self.cell(i, u, fx, fy)) {
                core = 0.
            }
            if band <= 0. {
                continue;
            }
            let ink = mix(look.edge, self.tone(look, fx, fy), core.min(1.));
            let part = |n: u32| (n as f32 * band).round() as u8;
            *px = [
                part(ink & 255),
                part(ink >> 8 & 255),
                part(ink >> 16 & 255),
                (255. * band).round() as u8,
            ]
        }
        out
    }
}

#[cfg(test)]
mod tests;
