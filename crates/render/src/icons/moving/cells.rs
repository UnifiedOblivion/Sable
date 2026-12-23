//! A pose set in cells, for Dither.
//!
//! The cells are whole pixels and never move. A small mark is set a pixel to
//! a cell, where a coarser grid would lose what it is. A larger one shows
//! its marks: two pixels and up, with a gap once there is room for one.
use super::*;

/// The most cells along a side.
const SIDE: usize = 42;
type Cells = [[f32; SIDE]; SIDE];
/// Strengths a cell can have. Few enough that neighbours join into runs.
const STEPS: f32 = 4.;
/// The share of the phase the mark takes to break up, and to form again.
const TURN: f32 = 0.16;

/// How wide a cell of a mark `size` pixels wide is.
fn cell_of(size: f32) -> f32 {
    (size / 20.).floor().clamp(1., 4.)
}
/// How lit each cell is by a pose. The first cell stands one outside the
/// box, for parts that lean out of it.
fn cells(p: &Pose, cell: f32, stroke: f32) -> Cells {
    let mut grid = [[0f32; SIDE]; SIDE];
    let middle = |i: usize| (i as f32 - 0.5) * cell;
    let index = |v: f32| ((v / cell + 1.).floor().max(0.) as usize).min(SIDE - 1);
    for figure in &p.figures[..p.count] {
        let points = &p.points[figure.from..figure.to];
        if figure.fill > 0. {
            fill(&mut grid, points, figure.fill, middle)
        }
        if figure.line <= 0. {
            continue;
        }
        let last = points.len() - usize::from(!figure.closed);
        let reach = (stroke + cell) / 2.;
        for i in 0..last {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let long = (dx * dx + dy * dy).max(1e-4);
            // Only the cells the line can reach.
            let span = |a: f32, b: f32| index(a.min(b) - reach)..=index(a.max(b) + reach);
            let (down, across) = (span(a.1, b.1), span(a.0, b.0));
            for (row, j) in grid[down.clone()].iter_mut().zip(down) {
                for (lit, i) in row[across.clone()].iter_mut().zip(across.clone()) {
                    let (x, y) = (middle(i), middle(j));
                    let t = (((x - a.0) * dx + (y - a.1) * dy) / long).clamp(0., 1.);
                    let far = (x - a.0 - dx * t).hypot(y - a.1 - dy * t);
                    *lit = lit.max(((reach - far) / cell).clamp(0., 1.) * figure.line)
                }
            }
        }
    }
    grid
}
/// Light the cells whose middle is inside a closed run of points, a row at a
/// time from where the row crosses its sides.
fn fill(grid: &mut Cells, points: &[Point], light: f32, middle: impl Fn(usize) -> f32) {
    for (j, row) in grid.iter_mut().enumerate() {
        let y = middle(j);
        let mut crossings = [0f32; 16];
        let mut count = 0;
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            if (a.1 > y) != (b.1 > y) && count < crossings.len() {
                crossings[count] = (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0;
                count += 1
            }
        }
        crossings[..count].sort_unstable_by(f32::total_cmp);
        for (i, lit) in row.iter_mut().enumerate() {
            let left = crossings[..count].iter().filter(|x| **x < middle(i));
            if left.count() % 2 == 1 {
                *lit = lit.max(light)
            }
        }
    }
}

impl Canvas<'_> {
    /// The cells step through what the mark does, and change over in
    /// threshold order. A change of state goes straight from one drawing to
    /// the other.
    pub(super) fn in_cells(
        &self,
        mark: Moving,
        t: f32,
        ((x, y), px, size): ((f32, f32), f32, f32),
        n: u32,
        calm: bool,
        fits: (Fit, Fit),
    ) {
        let (rest, after) = mark.ends();
        let cell = cell_of(size);
        let stroke = fits.0.stroke;
        let whole = |g: Glyph, fit: Fit| {
            let mut p = Pose::new(fit);
            p.all(family::parts(g, size));
            cells(&p, cell, stroke)
        };
        // How far each cell has gone from the first drawing to the second.
        let (from, to, share) = if mark.is_change() && mark != Moving::Chevron {
            (whole(rest, fits.0), whole(after, fits.1), ease(t))
        } else {
            let steps = if calm { 7. } else { 14. };
            let at = t * steps;
            let set = |step: f32| {
                let p = pose(mark, (step / steps).clamp(0., 1.), size, fits, true);
                cells(&p, cell, stroke)
            };
            (set(at.floor()), set(at.floor() + 1.), at.fract())
        };
        // Single pixels already look like the mark. Coarser cells take over
        // from it and give way to it.
        let formed = if cell > 1. {
            (1. - t / TURN).max((t - 1. + TURN) / TURN).clamp(0., 1.)
        } else {
            0.
        };
        if formed > 0. {
            let g = if t < 0.5 { rest } else { after };
            self.fade(ease(formed), || self.glyph(g, x, y, size * px, n))
        }
        let gap = if cell > 2. { 1. } else { 0. };
        let round = cell > 3. && Nib::figure(self.r.pattern()) == Nib::Dots;
        let radius = if round { (cell - gap) / 2. * px } else { 0. };
        let level = |i: usize, j: usize| {
            let turn = threshold(i, j);
            if formed > turn {
                return 0.;
            }
            let lit = if share > turn { &to } else { &from }[j][i];
            if lit <= TONE {
                // The breath of tone inside a body, or nothing.
                lit
            } else if cell > 1. {
                f32::from(u8::from(lit > 0.45))
            } else {
                (lit * STEPS).round() / STEPS
            }
        };
        let count = ((size / cell).ceil() as usize + 2).min(SIDE);
        for j in 0..count {
            let top = y + (j as f32 - 1.) * cell * px;
            let mut i = 0;
            while i < count {
                let lit = level(i, j);
                let start = i;
                i += 1;
                while gap == 0. && i < count && level(i, j) == lit {
                    i += 1
                }
                if lit > 0. {
                    let left = x + (start as f32 - 1.) * cell * px;
                    let wide = ((i - start) as f32 * cell - gap) * px;
                    self.fill(left, top, wide, (cell - gap) * px, radius, n, lit)
                }
            }
        }
    }
}
