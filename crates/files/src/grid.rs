//! Where each file of a folder stands: in a row of its own, or beside others
//! in a grid. All of it is reckoned from a file's place in the order, so a
//! million files take no longer than ten.
use crate::{groups::HEADING, Folder, Key, Row};
use std::ops::Range;

/// How the files of a folder are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Details,
    /// A grid of pictures of this size, in units.
    Icons(u16),
}
/// What a pane has for its files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub row: Row,
    pub wide: f32,
    pub high: f32,
    /// A pixel, in units.
    pub px: f32,
}
/// The measures of a view in one pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Files beside one another.
    pub across: usize,
    /// Of the place one file has.
    pub wide: f32,
    pub high: f32,
    /// From the edge of the list to the first file, across and down.
    pub left: f32,
    pub pad: f32,
    /// Between two files. Rows have nothing between them.
    pub gap: f32,
    /// Of the icon or the picture.
    pub size: f32,
}
/// From the edge of the list to the first column of a grid.
const LEFT: f32 = 8.;
const PAD: f32 = 8.;
const GAP: f32 = 4.;
/// Above a picture, between it and its name, and below the name.
pub const ABOVE: f32 = 8.;
pub const BETWEEN: f32 = 6.;
const BELOW: f32 = 6.;
/// A name has two lines under its picture, of this height each.
pub const LINE: f32 = 16.;

impl Shape {
    /// The sizes of pictures there are, and the least room one of each needs
    /// for its name.
    const SIZES: [(u16, f32); 7] = [
        (32, 88.),
        (48, 96.),
        (64, 104.),
        (96, 124.),
        (128, 156.),
        (192, 220.),
        (256, 284.),
    ];
    /// The size that is nearest to one that was written down. Nought is
    /// Details.
    pub fn read(size: u16) -> Self {
        if size == 0 {
            return Self::Details;
        }
        let sizes = Self::SIZES.iter().map(|s| s.0);
        let near = sizes.min_by_key(|s| s.abs_diff(size));
        Self::Icons(near.unwrap_or(size))
    }
    pub fn written(self) -> u16 {
        match self {
            Self::Details => 0,
            Self::Icons(size) => size,
        }
    }
    /// The next size of a grid, or the same where there is none.
    pub fn next(self, larger: bool) -> Self {
        let Self::Icons(size) = self else {
            return self;
        };
        let mut sizes = Self::SIZES.iter().map(|s| s.0);
        let next = match larger {
            true => sizes.find(|s| *s > size),
            false => sizes.rfind(|s| *s < size),
        };
        Self::Icons(next.unwrap_or(size))
    }
    /// The size of the icon of a type, in units. Among pictures it is smaller
    /// than they are, as a thing of its own and not as a picture of it.
    pub fn icon(self, row: Row) -> f32 {
        match self {
            Self::Details => row.icon(),
            Self::Icons(size @ 0..=48) => size as f32,
            Self::Icons(64) => 48.,
            Self::Icons(size @ 65..=128) => (size as f32 * 0.75).round(),
            Self::Icons(_) => 128.,
        }
    }
    /// The same in pixels.
    pub fn px(self, row: Row, scale: f32) -> u32 {
        (self.icon(row) * scale).round() as u32
    }
    pub fn grid(self, room: Room) -> Grid {
        let Self::Icons(size) = self else {
            return Grid {
                across: 1,
                wide: room.wide,
                high: room.row.height(),
                left: 0.,
                pad: 0.,
                gap: 0.,
                size: room.row.icon(),
            };
        };
        let least = Self::SIZES.iter().find(|s| s.0 == size);
        let least = least.map_or(size as f32 + 28., |s| s.1);
        // The scroll bar has its room also where there is none, so nothing
        // moves when it comes.
        let wide = (room.wide - LEFT - crate::layout::BAR_ROOM).max(least);
        let across = (wide / least) as usize;
        // On whole pixels, so that every picture is as sharp as the first.
        let wide = (wide / across as f32 / room.px + 0.01).floor() * room.px;
        Grid {
            across,
            wide,
            high: size as f32 + ABOVE + BETWEEN + 2. * LINE + BELOW + GAP,
            left: LEFT,
            pad: PAD,
            gap: GAP,
            size: size as f32,
        }
    }
}
impl Grid {
    /// Rows, with columns beside the name.
    pub fn is_list(&self) -> bool {
        self.gap == 0.
    }
    /// The same files stand in the same lines of it.
    fn is_as(&self, other: &Self) -> bool {
        (self.across, self.high, self.pad) == (other.across, other.high, other.pad)
    }
}
/// Files that follow one another in lines, and where the first line is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub from: usize,
    pub to: usize,
    pub y: f64,
}
impl Run {
    fn y_of(&self, g: &Grid, row: usize) -> f64 {
        self.y + ((row - self.from) / g.across) as f64 * g.high as f64
    }
    /// The files in so many lines from the first one on.
    fn after(&self, g: &Grid, lines: f64) -> usize {
        let files = lines.max(0.) as usize * g.across;
        (self.from + files).min(self.to)
    }
}
impl Folder {
    fn whole(&self, g: &Grid) -> Run {
        Run {
            from: 0,
            to: self.rows.len(),
            y: g.pad as f64,
        }
    }
    /// The files a row stands among: those of its group, or all.
    fn run_of(&self, g: &Grid, row: usize) -> Run {
        match self.spans[..] {
            [] => self.whole(g),
            _ => self.group_run(g, self.group_of(row)),
        }
    }
    fn run_at(&self, g: &Grid, y: f64) -> Run {
        match self.spans[..] {
            [] => self.whole(g),
            _ => self.group_run(g, self.group_at(g, y)),
        }
    }
    /// How many files are in lines that begin above a height.
    fn begun(&self, g: &Grid, y: f64) -> usize {
        let run = self.run_at(g, y);
        run.after(g, ((y - run.y) / g.high as f64).ceil())
    }
    /// How many are in lines that have ended there.
    fn ended(&self, g: &Grid, y: f64) -> usize {
        let run = self.run_at(g, y);
        run.after(g, ((y - run.y) / g.high as f64).floor())
    }
    /// The first file of the line one stands in, and how far along it is.
    fn line(&self, g: &Grid, row: usize) -> (usize, usize) {
        let along = (row - self.run_of(g, row).from) % g.across;
        (row - along, along)
    }
    /// The file so far along the line of another one, or the last in it.
    fn along(&self, g: &Grid, row: usize, along: usize) -> usize {
        let last = self.run_of(g, row).to.saturating_sub(1);
        (self.line(g, row).0 + along).min(last)
    }

    /// The corner of the place a file has, from that of the list as it lies
    /// before it is scrolled.
    pub fn place(&self, g: &Grid, row: usize) -> (f32, f64) {
        let along = self.line(g, row).1;
        let y = self.run_of(g, row).y_of(g, row);
        (g.left + along as f32 * g.wide, y)
    }
    /// The file at a point.
    pub fn at(&self, g: &Grid, (x, y): (f32, f64)) -> Option<usize> {
        let run = self.run_at(g, y);
        let line = (y - run.y) / g.high as f64;
        let along = match g.is_list() {
            true => 0.,
            false => (x - g.left) / g.wide,
        };
        if line < 0. || along < 0. || along >= g.across as f32 {
            return None;
        }
        // In the space between two is none.
        let half = g.gap / 2.;
        let past = |part: f32, all: f32| part * all < half || part * all >= all - half;
        if past(line.fract() as f32, g.high) || !g.is_list() && past(along.fract(), g.wide) {
            return None;
        }
        let row = run.from + line as usize * g.across + along as usize;
        (row < run.to).then_some(row)
    }
    /// The file whose place is nearest to a point.
    pub fn near(&self, g: &Grid, (x, y): (f32, f64)) -> usize {
        let line = self.ended(g, y).min(self.rows.len().saturating_sub(1));
        let along = ((x - g.left) / g.wide).max(0.) as usize;
        self.along(g, line, along.min(g.across - 1))
    }
    /// The files a rectangle touches, line by line.
    pub fn touched(
        &self,
        g: &Grid,
        (x0, x1): (f32, f32),
        (y0, y1): (f64, f64),
    ) -> Vec<Range<usize>> {
        let half = g.gap / 2.;
        let from = self.ended(g, y0 + half as f64);
        let to = self.begun(g, y1 - half as f64);
        let mut found = vec![];
        if from >= to {
            return found;
        }
        if g.is_list() {
            found.push(from..to);
            return found;
        }
        let (a, b) = ((x0 - g.left + half) / g.wide, (x1 - g.left - half) / g.wide);
        let (a, b) = (a.max(0.) as usize, b.ceil().max(0.) as usize);
        let b = b.min(g.across);
        let mut line = from;
        while line < to && a < b {
            let end = (line + g.across).min(self.run_of(g, line).to);
            let files = line + a..(line + b).min(end);
            if !files.is_empty() {
                found.push(files)
            }
            line = end
        }
        found
    }
    /// The files in sight where `view` units are.
    pub fn seen(&self, g: &Grid, view: f32) -> Range<usize> {
        self.ended(g, self.top)..self.begun(g, self.top + view as f64)
    }
    /// How high all of it is.
    fn tall(&self, g: &Grid) -> f64 {
        match self.rows.len() {
            _ if !self.spans.is_empty() => self.tall_groups(g),
            0 => 0.,
            n => self.place(g, n - 1).1 + (g.high + g.pad) as f64,
        }
    }
    /// How far it can be scrolled where `view` units are in sight.
    pub fn most(&self, g: &Grid, view: f32) -> f64 {
        (self.tall(g) - view as f64).max(0.)
    }
    /// The lines of a file that is to be seen: with the edge of the list,
    /// where it is the first or the last one, and with the heading over it.
    fn around(&self, g: &Grid, row: usize) -> (f64, f64) {
        let y = self.place(g, row).1;
        let above = match self.is_first(self.line(g, row).0) {
            true => HEADING,
            false => 0.,
        };
        (y - (g.pad + above) as f64, y + (g.high + g.pad) as f64)
    }
    /// Scroll as little as brings a file into sight.
    pub fn reveal(&mut self, row: usize, g: &Grid, view: f32) {
        let (y, foot) = self.around(g, row);
        let low = foot - view as f64;
        self.top = self.top.min(y).max(low).clamp(0., self.most(g, view))
    }
    /// Bring a file to the middle, unless it is in sight already.
    pub fn centre(&mut self, row: usize, g: &Grid, view: f32) {
        let y = self.place(g, row).1;
        if y < self.top || y + g.high as f64 > self.top + view as f64 {
            let to = y - (view - g.high) as f64 / 2.;
            self.top = to.clamp(0., self.most(g, view))
        }
    }
    /// The file a key leads to from the one the keyboard is on. None for a
    /// key that leads to none.
    pub fn next(&self, key: Key, g: &Grid, view: f32) -> Option<usize> {
        let last = self.rows.len().saturating_sub(1);
        // The first and the last file that are whole in sight.
        let top = self.begun(g, self.top).min(last);
        let foot = self.ended(g, self.top + view as f64);
        let foot = foot.saturating_sub(1).clamp(top, last);
        // A page is what fits, less one line to hold on to.
        let page = ((view / g.high) as usize).max(2) - 1;
        let page = page as f64 * g.high as f64;
        // Nothing lies beside a row.
        if g.is_list() && matches!(key, Key::Left | Key::Right) {
            return None;
        }
        let Some(at) = self.cursor_row() else {
            // Nothing is chosen yet: the first key goes to one in sight.
            return match key {
                Key::Down | Key::Right | Key::PageUp => Some(top),
                Key::Up | Key::Left | Key::PageDown => Some(foot),
                Key::Home => Some(0),
                Key::End => Some(last),
                _ => None,
            };
        };
        let (line, along) = self.line(g, at);
        let run = self.run_of(g, at);
        let y = run.y_of(g, at);
        let from = |row: usize| self.along(g, row, along);
        // The line that lies nearest to a height.
        let by = |y: f64| self.begun(g, y + g.high as f64 / 2.).clamp(1, last + 1) - 1;
        Some(match key {
            Key::Home => 0,
            Key::End => last,
            Key::Left => at.saturating_sub(1),
            Key::Right => (at + 1).min(last),
            Key::Up => line.checked_sub(1).map_or(at, from),
            Key::Down => {
                let next = line + g.across;
                if next < run.to {
                    from(next)
                } else if run.to <= last {
                    from(run.to)
                } else {
                    at
                }
            }
            Key::PageDown if at >= top && line < self.line(g, foot).0 => from(foot),
            Key::PageDown => from(by(y + page)),
            Key::PageUp if line > top && at <= foot => from(top),
            Key::PageUp => from(by((y - page).max(0.))),
            _ => return None,
        })
    }
    /// The lines hold more files than before, or fewer, or are of another
    /// height. What a person was looking at stays where it is: the file the
    /// keyboard is on, if it is in sight, or else the first one.
    pub fn refit(&mut self, old: &Grid, new: &Grid, view: f32) {
        if self.rows.is_empty() || old.is_as(new) {
            return;
        }
        let top = self.top;
        let kept = self.held.filter(|h| h.1 == top).map(|h| h.0);
        let seen = self.seen(old, view);
        let kept = kept.and_then(|e| self.row_of(e));
        let cursor = self.cursor_row().filter(|r| seen.contains(r));
        let row = kept
            .or(cursor)
            .unwrap_or(seen.start.min(self.rows.len() - 1));
        let away = self.place(old, row).1 - top;
        // One that is cut by the edge is cut as much of it.
        let away = if away < 0. {
            away / old.high as f64 * new.high as f64
        } else {
            away
        };
        let to = self.place(new, row).1 - away;
        self.top = to.clamp(0., self.most(new, view));
        if cursor.is_some() && away + new.high as f64 > view as f64 {
            self.reveal(row, new, view)
        } else if top == 0. && cursor.is_none() {
            self.top = 0.
        }
        self.held = self.entry(row).map(|e| (e, self.top))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::folder::tests::folder;

    /// Rows of 28 units, ten of them in sight.
    pub const ROWS: Room = Room {
        row: Row::Middle,
        wide: 800.,
        high: 280.,
        px: 1.,
    };
    fn icons(size: u16, wide: f32) -> Grid {
        Shape::Icons(size).grid(Room { wide, ..ROWS })
    }
    fn many(n: usize) -> Folder {
        let names: Vec<String> = (0..n).map(|i| format!("{i:04}")).collect();
        folder(&names.iter().map(String::as_str).collect::<Vec<_>>())
    }
    #[test]
    fn a_grid_fills_its_pane_on_whole_pixels() {
        for scale in [1., 1.25, 1.5, 2.] {
            for wide in 200..1400 {
                for (size, least) in Shape::SIZES {
                    let room = Room {
                        wide: wide as f32,
                        px: 1. / scale,
                        ..ROWS
                    };
                    let g = Shape::Icons(size).grid(room);
                    let px = g.wide * scale;
                    assert!((px - px.round()).abs() < 1e-2, "{px} at {scale}");
                    assert!(g.wide > least - 1. && g.high * scale % 1. == 0.);
                    // Nothing is left over at the right.
                    let free = room.wide - LEFT - 14. - g.across as f32 * g.wide;
                    assert!(free < g.across as f32 + 1., "{free}")
                }
            }
        }
    }
    #[test]
    fn a_size_is_read_as_the_nearest_there_is() {
        assert_eq!(Shape::read(0), Shape::Details);
        assert_eq!(Shape::read(100), Shape::Icons(96));
        assert_eq!(Shape::read(9999), Shape::Icons(256));
        let mut shape = Shape::Icons(32);
        for (size, _) in Shape::SIZES {
            assert_eq!(shape.written(), size);
            assert_eq!(Shape::read(size), shape);
            shape = shape.next(true)
        }
        assert_eq!(shape, Shape::Icons(256));
        assert_eq!(Shape::Icons(32).next(false), Shape::Icons(32));
        assert_eq!(Shape::Details.next(true), Shape::Details)
    }
    #[test]
    fn a_file_is_brought_into_sight_by_the_shortest_way() {
        let g = Shape::Details.grid(ROWS);
        let mut f = many(100);
        f.reveal(50, &g, 280.);
        assert_eq!(f.top, 51. * 28. - 280.);
        f.reveal(45, &g, 280.);
        assert_eq!(f.top, 51. * 28. - 280.);
        f.reveal(0, &g, 280.);
        assert_eq!(f.top, 0.);
        f.centre(50, &g, 280.);
        assert_eq!(f.top, 50. * 28. - 126.);
        f.top = f.most(&g, 280.);
        assert_eq!(f.top, 100. * 28. - 280.);
        // In a grid the first line and the last show the edge beyond them.
        let g = icons(96, 800.);
        assert_eq!((g.across, g.high), (6, 152.));
        f.reveal(99, &g, 280.);
        assert_eq!(f.top, f.most(&g, 280.));
        f.reveal(3, &g, 280.);
        assert_eq!(f.top, 0.)
    }
    #[test]
    fn every_point_is_that_of_the_file_that_is_drawn_there() {
        let f = many(50);
        let g = icons(64, 700.);
        for row in 0..50 {
            let (x, y) = f.place(&g, row);
            let half = g.gap / 2.;
            let (right, foot) = (x + g.wide, y + g.high as f64);
            let (in_x, in_y) = (half + 0.1, half as f64 + 0.1);
            assert_eq!(f.at(&g, (x + in_x, y + in_y)), Some(row));
            assert_eq!(f.at(&g, (right - in_x, foot - in_y)), Some(row));
            // Between two is none.
            assert_eq!(f.at(&g, (x + 0.5, y + 9.)), None);
            assert_eq!(f.at(&g, (x + 9., y + 0.5)), None);
            assert_eq!(f.near(&g, (x + 0.5, y + 0.5)), row)
        }
        // Behind the last one, and below it.
        let (x, y) = f.place(&g, 49);
        assert_eq!(f.at(&g, (x + g.wide + 9., y + 9.)), None);
        assert_eq!(f.at(&g, (x + 9., y + g.high as f64 + 9.)), None);
        assert_eq!(f.at(&g, (x, -20.)), None);
        assert_eq!(f.near(&g, (x, 1e9)), 49);
        assert_eq!(f.near(&g, (-5., -5.)), 0);
        let rows = Shape::Details.grid(ROWS);
        assert_eq!(f.at(&rows, (700., 28. * 7.)), Some(7));
        assert_eq!(f.at(&rows, (700., 28. * 50.)), None);
        assert_eq!(many(0).at(&g, (9., 9.)), None)
    }
    #[test]
    fn a_rectangle_takes_what_it_touches() {
        let f = many(20);
        let g = icons(96, 800.);
        assert_eq!(g.across, 6);
        let (x, y) = f.place(&g, 7);
        let (right, foot) = (x + g.wide * 2., y + g.high as f64 * 1.5);
        let from = |x: f32, y: f64| f.touched(&g, (x + 9., right - 9.), (y + 9., foot));
        assert_eq!(from(x, y), [7..9, 13..15]);
        // The last line is not whole.
        let last = f.place(&g, 18).1;
        let all = f.touched(&g, (0., 5000.), (last + 9., 5000.));
        let only = |found: Vec<Range<usize>>, files: Range<usize>| {
            assert_eq!(found.len(), 1);
            assert_eq!(found[0], files)
        };
        only(all, 18..20);
        // Between the files it touches none.
        assert!(f.touched(&g, (x - 1., x + 1.), (0., 5000.)).is_empty());
        let rows = Shape::Details.grid(ROWS);
        only(f.touched(&rows, (3., 4.), (28., 57.)), 1..3);
        only(f.touched(&rows, (3., 4.), (30., 30.)), 1..2)
    }
    #[test]
    fn keys_go_all_four_ways() {
        let mut f = many(20);
        let g = icons(96, 800.);
        let view = 2. * g.high + 20.;
        let mut go = |from: u32, key: Key| {
            f.only(from);
            f.next(key, &g, view)
        };
        assert_eq!(go(5, Key::Right), Some(6));
        assert_eq!(go(6, Key::Left), Some(5));
        assert_eq!(go(0, Key::Left), Some(0));
        assert_eq!(go(19, Key::Right), Some(19));
        assert_eq!(go(8, Key::Down), Some(14));
        assert_eq!(go(8, Key::Up), Some(2));
        assert_eq!(go(2, Key::Up), Some(2));
        // The last line is short: from above it is still reached.
        assert_eq!(go(16, Key::Down), Some(19));
        assert_eq!(go(19, Key::Down), Some(19));
        assert_eq!(go(3, Key::End), Some(19));
        assert_eq!(go(3, Key::Home), Some(0));
        // Two lines are in sight. First to the last of them, then a page on.
        assert_eq!(go(3, Key::PageDown), Some(9));
        assert_eq!(go(9, Key::PageDown), Some(15));
        assert_eq!(go(15, Key::PageUp), Some(9));
        assert_eq!(go(2, Key::Tab), None);
        let mut none = many(0);
        assert_eq!(none.next(Key::Down, &g, view), Some(0));
        none.cursor = None;
        // Rows have nothing beside them.
        let rows = Shape::Details.grid(ROWS);
        f.only(4);
        assert_eq!(f.next(Key::Right, &rows, 280.), None);
        assert_eq!(f.next(Key::PageDown, &rows, 280.), Some(9));
        f.only(9);
        assert_eq!(f.next(Key::PageDown, &rows, 280.), Some(18));
        f.top = 140.;
        assert_eq!(f.next(Key::PageUp, &rows, 280.), Some(5))
    }
    #[test]
    fn what_was_looked_at_stays_when_the_grid_changes() {
        let mut f = many(1000);
        let (small, large) = (icons(48, 800.), icons(128, 800.));
        f.top = f.place(&small, 400).1;
        let first = f.seen(&small, 600.).start;
        f.refit(&small, &large, 600.);
        assert!(f.seen(&large, 600.).contains(&first));
        // The keyboard's file stays as far from the edge as it was.
        f.only(first as u32 + 3);
        let away = |f: &Folder, g: &Grid| f.place(g, first + 3).1 - f.top;
        let was = away(&f, &large);
        f.refit(&large, &small, 600.);
        assert_eq!(away(&f, &small), was);
        // To and fro by the edge of the window, and nothing has crept away.
        f.chosen.clear();
        f.cursor = None;
        f.top = f.place(&small, 403).1;
        let (from, mut old) = (f.top, small);
        for wide in (300..800).rev().chain(300..=800) {
            let now = icons(48, wide as f32);
            f.refit(&old, &now, 600.);
            assert!(f.seen(&now, 600.).contains(&400), "{wide}");
            old = now
        }
        assert_eq!(f.top, from);
        // At the beginning it stays at the beginning.
        f.top = 0.;
        f.refit(&small, &large, 600.);
        assert_eq!(f.top, 0.)
    }
}
