//! Where a surface's targets are, found by asking the surface's own hit test.
//! The bounds a screen reader is given and the place a click lands come from
//! one function, so moving a control moves both.

/// One target: its box in the surface's own units, and a point that lands
/// on it. A target another one is laid over may not answer at its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot<T> {
    pub what: T,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub point: (f32, f32),
}
impl<T> Spot<T> {
    pub fn middle(&self) -> (f32, f32) {
        ((self.left + self.right) / 2., (self.top + self.bottom) / 2.)
    }
    /// Its extent where it is narrowest.
    fn thin(&self) -> f32 {
        (self.right - self.left).min(self.bottom - self.top)
    }
    pub fn rect(&self) -> (f32, f32, f32, f32) {
        (
            self.left,
            self.top,
            self.right - self.left,
            self.bottom - self.top,
        )
    }
}
/// How close to a target's true edge its box ends.
const FINE: f32 = 0.125;

/// A piece of a target this thin is not one to aim at: it is what shows past
/// the end of something that lies over the target.
const SLIVER: f32 = 8.;

/// A connected piece of a target: the first and last samples of each axis,
/// with the place on the other axis they were seen from.
#[derive(Clone, Copy)]
struct Piece<T> {
    what: T,
    left: (f32, f32),
    right: (f32, f32),
    top: (f32, f32),
    bottom: (f32, f32),
    /// The piece this turned out to be a part of.
    part_of: Option<usize>,
}
impl<T: Copy + PartialEq> Piece<T> {
    fn new(what: T, (from, to): (f32, f32), y: f32) -> Self {
        Self {
            what,
            left: (from, y),
            right: (to, y),
            top: (y, from),
            bottom: (y, from),
            part_of: None,
        }
    }
    fn join(&mut self, other: Self) {
        if other.left.0 < self.left.0 {
            self.left = other.left
        }
        if other.right.0 > self.right.0 {
            self.right = other.right
        }
        if other.top.0 < self.top.0 {
            self.top = other.top
        }
        if other.bottom.0 > self.bottom.0 {
            self.bottom = other.bottom
        }
    }
    /// The box of the piece, its edges closed in on.
    fn close(&self, step: (f32, f32), hit: &impl Fn(f32, f32) -> Option<T>) -> Spot<T> {
        let across = |(x, y): (f32, f32), step| close_in(x, step, |x| hit(x, y) == Some(self.what));
        let down = |(y, x): (f32, f32), step| close_in(y, step, |y| hit(x, y) == Some(self.what));
        Spot {
            what: self.what,
            left: across(self.left, -step.0),
            right: across(self.right, step.0),
            top: down(self.top, -step.1),
            bottom: down(self.bottom, step.1),
            point: self.left,
        }
    }
}
/// The pieces `hit` answers with, found row by row: a stretch that touches
/// one of the row above belongs to the same piece.
fn pieces<T: Copy + PartialEq>(
    area: (f32, f32),
    step: (f32, f32),
    hit: &impl Fn(f32, f32) -> Option<T>,
) -> Vec<Piece<T>> {
    let mut found: Vec<Piece<T>> = Vec::new();
    let (columns, rows) = ((area.0 / step.0) as usize, (area.1 / step.1) as usize);
    let at = |i: usize, step: f32| (i as f32 + 0.5) * step;
    let mut above: Vec<(f32, f32, usize)> = Vec::new();
    let mut here = Vec::new();
    for row in 0..=rows {
        let y = at(row, step.1);
        let mut column = 0;
        while column <= columns {
            let from = at(column, step.0);
            column += 1;
            let Some(what) = hit(from, y) else { continue };
            let mut to = from;
            while column <= columns && hit(at(column, step.0), y) == Some(what) {
                to = at(column, step.0);
                column += 1
            }
            let mut mine = None;
            for &(_, _, mut i) in above.iter().filter(|(a, b, _)| *b >= from && *a <= to) {
                while let Some(whole) = found[i].part_of {
                    i = whole
                }
                if found[i].what != what || mine == Some(i) {
                    continue;
                }
                // Two pieces meet below what lay between them.
                if let Some(first) = mine.replace(i) {
                    let (whole, part) = (i.min(first), i.max(first));
                    let other = found[part];
                    found[whole].join(other);
                    found[part].part_of = Some(whole);
                    mine = Some(whole)
                }
            }
            let stretch = Piece::new(what, (from, to), y);
            let i = mine.unwrap_or_else(|| {
                found.push(stretch);
                found.len() - 1
            });
            found[i].join(stretch);
            here.push((from, to, i))
        }
        std::mem::swap(&mut above, &mut here);
        here.clear()
    }
    found.retain(|p| p.part_of.is_none());
    found
}
/// Every target `hit` answers with inside `area` (width, height), in reading
/// order. `step` is the grid it is asked on, and must be finer than the
/// smallest target. Edges are then closed in on, so the grid is not seen.
pub fn spots<T: Copy + PartialEq>(
    area: (f32, f32),
    step: (f32, f32),
    hit: impl Fn(f32, f32) -> Option<T>,
) -> Vec<Spot<T>> {
    let mut found: Vec<Spot<T>> = Vec::new();
    for piece in pieces(area, step, &hit) {
        let piece = piece.close(step, &hit);
        let Some(s) = found.iter_mut().find(|s| s.what == piece.what) else {
            found.push(piece);
            continue;
        };
        if s.thin() < SLIVER && piece.thin() > s.thin() {
            *s = piece
        } else if piece.thin() >= SLIVER {
            // Something lies across the whole of its middle.
            (s.left, s.top) = (s.left.min(piece.left), s.top.min(piece.top));
            (s.right, s.bottom) = (s.right.max(piece.right), s.bottom.max(piece.bottom))
        }
    }
    for s in &mut found {
        s.point = landing(s, step, &hit)
    }
    found
}
/// The last place toward `from + step` that still answers, given that `from`
/// does and that a full step away does not.
fn close_in(from: f32, step: f32, inside: impl Fn(f32) -> bool) -> f32 {
    let (mut good, mut far) = (from, from + step);
    while (far - good).abs() > FINE {
        let middle = (good + far) / 2.;
        if inside(middle) {
            good = middle
        } else {
            far = middle
        }
    }
    // Edges are laid out on whole and half pixels. Take the one it is at.
    let near = (good * 2.).round() / 2.;
    if (near - good).abs() <= FINE {
        near
    } else {
        good
    }
}
/// A place to click: the middle where it answers, else the sample nearest to
/// the middle that does. One at the very edge is the last choice: a click
/// lands on a whole pixel, which may be beside it.
fn landing<T: Copy + PartialEq>(
    spot: &Spot<T>,
    step: (f32, f32),
    hit: &impl Fn(f32, f32) -> Option<T>,
) -> (f32, f32) {
    let (mx, my) = spot.middle();
    if hit(mx, my) == Some(spot.what) {
        return (mx, my);
    }
    let is = |x, y| hit(x, y) == Some(spot.what);
    let firm = |x, y| {
        let round = [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)];
        round.iter().all(|d| is(x + d.0, y + d.1))
    };
    let (mut best, mut near) = (spot.point, (true, f32::MAX));
    let mut y = (spot.top / step.1).floor() * step.1 + step.1 / 2.;
    while y < spot.bottom {
        let mut x = (spot.left / step.0).floor() * step.0 + step.0 / 2.;
        while x < spot.right {
            let far = (x - mx).hypot(y - my);
            let closer = |loose| (loose, far) < near;
            if closer(false) && is(x, y) {
                let loose = !firm(x, y);
                if closer(loose) {
                    (best, near) = ((x, y), (loose, far))
                }
            }
            x += step.0
        }
        y += step.1
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boxes_end_where_the_hit_test_does() {
        let boxes = [
            (0, 10., 12.5, 40., 24.),
            (1, 52., 12.5, 24., 24.),
            (2, 10., 60., 300., 35.),
        ];
        // A slider lies over the middle of the third.
        let hit = |x: f32, y: f32| {
            if (120. ..200.).contains(&x) && (60. ..95.).contains(&y) {
                return Some(3);
            }
            boxes
                .iter()
                .find(|(_, l, t, w, h)| (*l..l + w).contains(&x) && (*t..t + h).contains(&y))
                .map(|b| b.0)
        };
        let found = spots((400., 120.), (6., 6.), hit);
        assert_eq!(
            found.iter().map(|s| s.what).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        for (what, l, t, w, h) in boxes {
            let s = found.iter().find(|s| s.what == what).unwrap();
            for (a, b) in [(s.left, l), (s.top, t), (s.right, l + w), (s.bottom, t + h)] {
                assert!((a - b).abs() <= FINE, "{what}: {a} is not {b}");
            }
            assert_eq!(hit(s.point.0, s.point.1), Some(what));
        }
        // Covered at its middle, the wide one still offers a place to click.
        assert_ne!(found[2].point, found[2].middle());
    }
    /// A slider that covers a pill but for its icon leaves a few pixels of
    /// it at the far end, and a panel shows through under a row of tabs.
    #[test]
    fn a_sliver_does_not_stretch_a_box() {
        for shift in 0..6 {
            let left = 40. + shift as f32;
            let hit = |x: f32, y: f32| {
                let x = x - left;
                (0. ..132.).contains(&x).then_some(())?;
                (20. ..55.).contains(&y).then_some(())?;
                Some((26. ..128.).contains(&x) as u8)
            };
            let found = spots((300., 80.), (6., 6.), hit);
            let pill = found.iter().find(|s| s.what == 0).unwrap();
            assert_eq!((pill.left, pill.right), (left, left + 26.));
            assert_eq!(hit(pill.point.0, pill.point.1), Some(0));
        }
    }
    /// A row wraps round a button at its end and stays one row.
    #[test]
    fn a_target_around_another_keeps_its_whole_box() {
        let hit = |x: f32, y: f32| {
            let inside = (10. ..290.).contains(&x) && (10. ..70.).contains(&y);
            let button = (200. ..260.).contains(&x) && (22. ..58.).contains(&y);
            inside.then_some(button)
        };
        let found = spots((300., 80.), (6., 6.), hit);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].rect(), (10., 10., 280., 60.));
        assert_eq!(found[1].rect(), (200., 22., 60., 36.));
    }
    #[test]
    fn nothing_answers_nothing() {
        assert!(spots((300., 200.), (5., 5.), |_, _| None::<u8>).is_empty());
    }
}
