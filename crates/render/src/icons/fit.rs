//! Sets a mark on whole pixels.
//!
//! A mark is drawn on a 24-unit grid and shown at 14 or 20 pixels, so most
//! of its lines would fall between two of them and come out grey. Each size
//! is fitted once: the straight lines and the extremes of the round shapes
//! move to the nearest whole pixel, and everything between them is carried
//! along. Two lines that are apart on the grid stay apart.
use super::family::Part::{self, *};
use crate::Path;

/// The unit grid every mark is drawn on.
pub(super) const GRID: f32 = 24.;
const KEYS: usize = 24;
/// Lines nearer than this on the grid are the same line.
const SAME: f32 = 0.35;

/// Where the lines of one axis went, in pixels.
#[derive(Clone, Copy)]
pub(super) struct Axis {
    /// A place on the grid, where it went, and half the line that is there.
    keys: [(f32, f32, f32); KEYS],
    len: usize,
    /// Pixels to a unit where nothing was moved.
    k: f32,
    span: f32,
}
/// What has to land on whole pixels along one axis.
#[derive(Clone, Copy, PartialEq)]
enum Key {
    /// The middle of a stroke.
    Line(f32),
    /// The side of a solid.
    Edge(f32),
    /// A round or solid shape: its middle, half its width, and whether a
    /// stroke runs round it.
    Span(f32, f32, bool),
}
impl Key {
    fn middle(self) -> f32 {
        match self {
            Self::Line(v) | Self::Edge(v) | Self::Span(v, ..) => v,
        }
    }
    /// How near the rim of the grid it reaches. The outermost is set first.
    fn reach(self) -> f32 {
        let half = if let Self::Span(_, half, _) = self {
            half
        } else {
            0.
        };
        (self.middle() - GRID / 2.).abs() + half
    }
}
fn centred(v: f32) -> bool {
    (v - GRID / 2.).abs() < 0.06
}
/// The whole number nearest to `v` that is even or odd as asked.
fn parity(v: f32, odd: bool) -> f32 {
    let odd = f32::from(u8::from(odd));
    ((v - odd) / 2.).round() * 2. + odd
}
impl Axis {
    fn new(keys: &[Key], span: f32, stroke: f32) -> Self {
        let mut axis = Self {
            keys: [(0., 0., 0.); KEYS],
            len: 0,
            k: span / GRID,
            span,
        };
        for &key in keys {
            axis.place(key, stroke, keys)
        }
        axis
    }
    fn place(&mut self, key: Key, stroke: f32, threaded: &[Key]) {
        let (k, span) = (self.k, self.span);
        // The outer side of a line is the sharp one, on either half alike.
        let outer = |v: f32, half: f32| {
            if centred(v) {
                span / 2.
            } else if v < GRID / 2. {
                (v * k - half).round() + half
            } else {
                span - ((GRID - v) * k - half).round() - half
            }
        };
        match key {
            Key::Line(v) => {
                let mut at = outer(v, stroke / 2.);
                // Keep most of a clear pixel to what stands outside it. A
                // whole step leaves the line as sharp as it was.
                let toward = if v < GRID / 2. { 1. } else { -1. };
                for &(u, there, half) in &self.keys[..self.len] {
                    let (apart, both) = ((v - u) * toward, half + stroke / 2.);
                    let clear = |at: f32| (at - there) * toward - both > 0.7;
                    if apart > 0. && apart * k - both > 0.45 && !clear(at) {
                        at += toward;
                        if !clear(at) {
                            at += toward
                        }
                    }
                }
                self.insert(v, at, stroke / 2.)
            }
            Key::Edge(v) => self.insert(v, outer(v, 0.), 0.),
            Key::Span(v, half, stroked) => {
                let rim = if stroked { stroke } else { 0. };
                let wide = 2. * half * k + rim;
                let crossed = threaded.contains(&Key::Line(v)) && !centred(v);
                let (wide, middle) = if centred(v) {
                    (parity(wide, span as i32 & 1 == 1).max(1.), span / 2.)
                } else if crossed {
                    // A bead on a line sits where the line is sharp.
                    (wide.round().max(1.), outer(v, stroke / 2.))
                } else {
                    let wide = wide.round().max(1.);
                    let odd = wide as i32 & 1 == 1;
                    (wide, parity(self.at(v) * 2., odd) / 2.)
                };
                let half_px = (wide - rim) / 2.;
                self.insert(v - half, middle - half_px, rim / 2.);
                self.insert(v, middle, 0.);
                self.insert(v + half, middle + half_px, rim / 2.)
            }
        }
    }
    fn insert(&mut self, v: f32, at: f32, half: f32) {
        let keys = &self.keys[..self.len];
        if self.len == KEYS || keys.iter().any(|k| (k.0 - v).abs() < SAME) {
            return;
        }
        let place = keys.iter().position(|k| k.0 > v).unwrap_or(self.len);
        // Nothing passes what was set before it.
        let least = if place > 0 { keys[place - 1].1 } else { at };
        let most = keys.get(place).map_or(at, |k| k.1);
        let at = at.max(least).min(most.max(least));
        self.keys.copy_within(place..self.len, place + 1);
        self.keys[place] = (v, at, half);
        self.len += 1
    }
    /// Where a place on the grid went.
    pub(super) fn at(&self, v: f32) -> f32 {
        let keys = &self.keys[..self.len];
        let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
            return v * self.k;
        };
        if v <= first.0 {
            return first.1 + (v - first.0) * self.k;
        }
        if v >= last.0 {
            return last.1 + (v - last.0) * self.k;
        }
        let i = keys.iter().position(|k| k.0 >= v).unwrap_or(1).max(1);
        let (a, b) = (keys[i - 1], keys[i]);
        a.1 + (b.1 - a.1) * (v - a.0) / (b.0 - a.0)
    }
}

/// One mark at one size.
#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub(super) x: Axis,
    pub(super) y: Axis,
    pub(super) stroke: f32,
    /// Pixels to a unit, for corners and other lengths.
    pub(super) k: f32,
    /// From the corner of the box asked for to the corner of the grid.
    pub(super) shift: (f32, f32),
    free: bool,
}
/// The weight of a line in units. 1.5 px at 20 px. Small marks gain a little
/// weight and large ones lose a little, so the set keeps one colour.
pub(super) fn weight(size: f32) -> f32 {
    (1.8 * (size.max(1.) / 20.).powf(-0.15)).clamp(1.4, 2.1)
}
/// The same weight in steps a pixel grid can show.
fn pen(size: f32) -> f32 {
    let wide = weight(size) * size / GRID;
    if wide < 1.6 {
        ((wide * 4.).round() / 4.).max(1.)
    } else {
        (wide * 2.).round() / 2.
    }
}
impl Fit {
    /// Fit a mark to `size` pixels.
    pub(super) fn new<'a>(parts: impl Iterator<Item = &'a Part> + Clone, size: f32) -> Self {
        let stroke = pen(size);
        let mut lists = [([Key::Edge(0.); 64], 0); 2];
        for (axis, (list, len)) in lists.iter_mut().enumerate() {
            for part in parts.clone() {
                part.keys(axis, &mut |key| {
                    if *len < list.len() && !list[..*len].contains(&key) {
                        list[*len] = key;
                        *len += 1
                    }
                })
            }
            list[..*len].sort_unstable_by(|a, b| b.reach().total_cmp(&a.reach()))
        }
        // A line down the middle needs a middle pixel, or a middle pair. The
        // grid gives up or gains one pixel to have it.
        let split = |axis: usize| {
            let (list, len) = &lists[axis];
            list[..*len]
                .iter()
                .any(|k| matches!(k, Key::Line(v) if centred(*v)))
        };
        let round = parts
            .clone()
            .any(|p| matches!(p, Oval(x, y, rx, ry, _) if rx == ry && centred(*x) && centred(*y)));
        let odd = (stroke - 0.05).round() as i32 & 1 == 1;
        let span = |axis: usize| {
            let wanted = split(axis) || round && split(1 - axis);
            if !wanted || (size as i32 & 1 == 1) == odd {
                return size;
            }
            // Of the two sizes that have one, the one nearest the drawing.
            let (list, len) = &lists[axis];
            let reach = list[..*len].first().map_or(9., |k| k.reach());
            let whole = |n: f32| {
                let wide = 2. * reach * n / GRID + stroke;
                (parity(wide, n as i32 & 1 == 1) - (2. * reach * size / GRID + stroke)).abs()
            };
            if whole(size + 1.) < whole(size - 1.) {
                size + 1.
            } else {
                size - 1.
            }
        };
        let (w, h) = (span(0), span(1));
        let axis = |i: usize, span: f32| Axis::new(&lists[i].0[..lists[i].1], span, stroke);
        Self {
            x: axis(0, w),
            y: axis(1, h),
            stroke,
            k: size / GRID,
            shift: (((size - w) / 2.).floor(), ((size - h) / 2.).floor()),
            free: false,
        }
    }
    /// The drawing as it is, for a mark that is turning or growing.
    pub(super) fn free(size: f32) -> Self {
        let axis = Axis {
            keys: [(0., 0., 0.); KEYS],
            len: 0,
            k: size / GRID,
            span: size,
        };
        Self {
            x: axis,
            y: axis,
            stroke: weight(size) * size / GRID,
            k: size / GRID,
            shift: (0., 0.),
            free: true,
        }
    }
    pub(super) fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (self.x.at(x), self.y.at(y))
    }
    /// Whether it is drawn as it stands, between pixels where that falls.
    pub(super) fn is_free(&self) -> bool {
        self.free
    }
    pub(super) fn path(&self, step: Path) -> Path {
        match step {
            Path::Move(x, y) => Path::Move(self.x.at(x), self.y.at(y)),
            Path::Line(x, y) => Path::Line(self.x.at(x), self.y.at(y)),
            Path::Curve(a, b, c, d, e, f) => Path::Curve(
                self.x.at(a),
                self.y.at(b),
                self.x.at(c),
                self.y.at(d),
                self.x.at(e),
                self.y.at(f),
            ),
        }
    }
    /// A solid dot: its middle and radius, with its sides on whole pixels.
    pub(super) fn dot(&self, x: f32, y: f32, r: f32) -> (f32, f32, f32) {
        let ((x, y), wide) = (self.at((x, y)), 2. * r * self.k);
        if self.free {
            return (x, y, wide / 2.);
        }
        let near = (x * 2.).round();
        let on_half = near as i32 & 1 == 1;
        let least = if on_half { 1. } else { 2. };
        let wide = parity(wide, on_half).max(least);
        // A dot of one pixel is lost. Three stand for it.
        let wide = if wide < 2. { 3. } else { wide };
        (
            near / 2.,
            parity(y * 2., wide as i32 & 1 == 1) / 2.,
            wide / 2.,
        )
    }
    /// An arc: its middle and radius, with the side it faces on a pixel.
    pub(super) fn arc(&self, (x, y, r): (f32, f32, f32), from: f32, to: f32) -> (f32, f32, f32) {
        let ((x, y), r) = (self.at((x, y)), r * self.k);
        let half = self.stroke / 2.;
        let within = |a: f32| (from..=to).contains(&a);
        let r = if self.free {
            r
        } else if within(0.) || within(360.) {
            y - (y - r - half).round() - half
        } else if within(90.) {
            (x + r + half).round() - half - x
        } else if within(180.) {
            (y + r + half).round() - half - y
        } else {
            r
        };
        (x, y, r)
    }
    /// A star, its points one pixel wide where they are thinnest.
    pub(super) fn star(&self, x: f32, y: f32, r: f32) -> (f32, f32, f32) {
        let ((x, y), r) = (self.at((x, y)), r * self.k);
        if self.free {
            return (x, y, r);
        }
        (x.floor() + 0.5, y.floor() + 0.5, (r - 0.5).round() + 0.5)
    }
    /// Bars in a row, each as (left, top, width, height).
    pub(super) fn comb(
        &self,
        (x, y): (f32, f32),
        pitch: f32,
        wide: f32,
        tall: &[f32],
        mut bar: impl FnMut((f32, f32, f32, f32)),
    ) {
        let (left, pitch, wide) = self.row(x, 0, (tall.len(), pitch, wide));
        let middle = self.y.at(y);
        for (i, h) in tall.iter().enumerate() {
            let left = left + i as f32 * pitch;
            let h = h * self.k;
            if self.free {
                bar((left, middle - h / 2., wide, h));
                continue;
            }
            // Every bar stands about the same line, whole or half.
            let near = (middle * 2.).round();
            let h = parity(h, near as i32 & 1 == 1).max(wide);
            bar((left, (near - h) / 2., wide, h))
        }
    }
    /// Dots on a grid, each as its left, its top and its width.
    pub(super) fn points(
        &self,
        (x, y): (f32, f32),
        (across, down): (f32, f32),
        r: f32,
        cols: usize,
        rows: &[u8],
        mut dot: impl FnMut(f32, f32, f32),
    ) {
        let (left, across, wide) = self.row(x, 0, (cols, across, 2. * r));
        let (top, down, _) = self.row(y, 1, (rows.len(), down, 2. * r));
        for (j, row) in rows.iter().enumerate() {
            for i in (0..cols).filter(|i| row >> (cols - 1 - i) & 1 == 1) {
                dot(left + i as f32 * across, top + j as f32 * down, wide)
            }
        }
    }
    /// Cells three to a row, each with whether it is filled.
    pub(super) fn mesh(
        &self,
        (x, y): (f32, f32),
        pitch: f32,
        side: f32,
        rows: &[u8; 3],
        mut cell: impl FnMut(f32, f32, f32, bool),
    ) {
        let (left, across, wide) = self.row(x, 0, (3, pitch, side));
        let (top, down, _) = self.row(y, 1, (3, pitch, side));
        for (j, row) in rows.iter().enumerate() {
            for i in 0..3 {
                let at = (left + i as f32 * across, top + j as f32 * down);
                cell(at.0, at.1, wide, row >> (2 - i) & 1 == 1)
            }
        }
    }
    /// `count` equal things in a row about `middle`: where the first one
    /// starts, the step from one to the next, and how wide each is.
    fn row(
        &self,
        middle: f32,
        axis: usize,
        (count, pitch, wide): (usize, f32, f32),
    ) -> (f32, f32, f32) {
        let middle = if axis == 0 { &self.x } else { &self.y }.at(middle);
        let (pitch, wide, gaps) = (pitch * self.k, wide * self.k, count as f32 - 1.);
        if self.free {
            return (middle - (gaps * pitch + wide) / 2., pitch, wide);
        }
        let wide = wide.round().max(1.);
        let pitch = pitch.round().max(wide + 1.);
        ((middle - (gaps * pitch + wide) / 2.).round(), pitch, wide)
    }
}

/// Call `line` with every straight run along an axis, and every place where
/// a curve turns back on itself.
fn turns(x: f32, y: f32, path: &[Path], axis: usize, line: &mut dyn FnMut(f32)) {
    let mut last = (x, y);
    let pick = |p: (f32, f32)| if axis == 0 { p } else { (p.1, p.0) };
    // Along the axis nothing changes, and across it something does.
    let flat = |a: (f32, f32), b: (f32, f32)| {
        let (a, b) = (pick(a), pick(b));
        (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() > 0.3
    };
    for step in path {
        match *step {
            Path::Move(x, y) => last = (x, y),
            Path::Line(x, y) => {
                if flat(last, (x, y)) {
                    line(pick(last).0)
                }
                last = (x, y)
            }
            Path::Curve(a, b, c, d, x, y) => {
                if flat(last, (a, b)) {
                    line(pick(last).0)
                }
                if flat((c, d), (x, y)) {
                    line(pick((x, y)).0)
                }
                last = (x, y)
            }
        }
    }
}
impl Part {
    fn keys(&self, axis: usize, push: &mut dyn FnMut(Key)) {
        let pick = |x: f32, y: f32| if axis == 0 { x } else { y };
        let sides = |points: &[(f32, f32)], closed: bool, key: &mut dyn FnMut(f32)| {
            let last = if closed {
                points.len()
            } else {
                points.len() - 1
            };
            for i in 0..last {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                let (u, v) = (pick(a.0, a.1), pick(b.0, b.1));
                let along = pick(a.1, a.0) - pick(b.1, b.0);
                if (u - v).abs() < 0.02 && along.abs() > 0.3 {
                    key(u)
                }
            }
        };
        match *self {
            Pane(x, y, w, h, _) => {
                let (from, long) = (pick(x, y), pick(w, h));
                push(Key::Line(from));
                push(Key::Line(from + long))
            }
            Oval(x, y, rx, ry, _) => push(Key::Span(pick(x, y), pick(rx, ry), true)),
            Block(x, y, w, h, _) => {
                let half = pick(w, h) / 2.;
                push(Key::Span(pick(x, y) + half, half, false))
            }
            Body(points, _) => sides(points, true, &mut |v| push(Key::Line(v))),
            Run(points, _) => sides(points, false, &mut |v| push(Key::Line(v))),
            Solid(points, _) => sides(points, true, &mut |v| push(Key::Edge(v))),
            Drawn(x, y, path, _) => turns(x, y, path, axis, &mut |v| push(Key::Line(v))),
            Full(x, y, path) => turns(x, y, path, axis, &mut |v| push(Key::Edge(v))),
            // These stand where the lines around them leave them.
            Arc(..) | Dot(..) | Star(..) | Comb(..) | Points(..) | Mesh(..) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{family, Glyph};
    use super::*;
    /// Lines stand on whole pixels, in the order they were drawn in, and a
    /// mark never grows out of its box.
    #[test]
    fn every_mark_fits_every_size() {
        for &g in Glyph::ALL {
            for size in 10..=48 {
                let size = size as f32;
                let parts = family::parts(g, size);
                let fit = Fit::new(parts.0.iter().chain(parts.1), size);
                for (axis, shift) in [(fit.x, fit.shift.0), (fit.y, fit.shift.1)] {
                    let keys = &axis.keys[..axis.len];
                    for pair in keys.windows(2) {
                        assert!(pair[0].0 < pair[1].0, "{g:?} {size}");
                        assert!(pair[1].1 >= pair[0].1 - 0.01, "{g:?} {size} {pair:?}");
                    }
                    for (v, at, _) in keys {
                        let from = at + shift - fit.stroke / 2.;
                        assert!(
                            from >= -1.01 && from + fit.stroke <= size + 1.01,
                            "{g:?} {size}"
                        );
                        assert!((at - v * axis.k).abs() < 1.6, "{g:?} {size} {v} {at}")
                    }
                }
            }
        }
    }
    #[test]
    fn a_plus_has_one_sharp_middle_line() {
        let parts = family::parts(Glyph::Plus, 16.);
        let fit = Fit::new(parts.0.iter().chain(parts.1), 16.);
        let middle = fit.x.at(12.);
        assert_eq!(fit.stroke, 1.25);
        assert_eq!(middle.fract(), 0.5);
        assert_eq!(middle, fit.y.at(12.))
    }
}
