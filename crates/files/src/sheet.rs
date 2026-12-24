//! A sheet over the list of files. It comes out of the file it is about, and
//! goes back to it.
use crate::{Files, Rect};
use std::path::PathBuf;

/// How long it takes to come, and to go.
const OPENS: f64 = 0.18;
const CLOSES: f64 = 0.12;
/// From the edges of the list to the sheet, and the widest it gets.
const MARGIN: f32 = 8.;
const WIDEST: f32 = 1160.;

pub(crate) struct Sheet {
    /// The tab and the folder it belongs to. It goes with them.
    of: (usize, PathBuf),
    /// The place of the file it came out of.
    from: Rect,
    since: f64,
    /// It is on its way back.
    leaves: Option<f64>,
    at: Rect,
}
impl Sheet {
    /// Where it is now, how much of it is seen, and how much of what is on
    /// it.
    pub fn now(&self, now: f64) -> (Rect, f32, f32) {
        let part = |since: f64, long: f64| ((now - since) / long).clamp(0., 1.) as f32;
        let (far, seen, words) = match self.leaves {
            Some(since) => {
                let t = part(since, CLOSES);
                (1. - t * t, 1. - t, 1.)
            }
            // Almost all of the way is done in the first few pictures, and
            // in the third the words can be read.
            None => {
                let t = part(self.since, OPENS);
                (1. - (1. - t).powi(5), 1., (t * 9.).min(1.))
            }
        };
        let mix = |a: f32, b: f32| a + (b - a) * far;
        let (a, b) = (self.from, self.at);
        let at = Rect::new(mix(a.x, b.x), mix(a.y, b.y), mix(a.w, b.w), mix(a.h, b.h));
        (at, seen, words)
    }
    /// Where it comes to rest.
    pub fn place(&self) -> Rect {
        self.at
    }
    pub fn is_leaving(&self) -> bool {
        self.leaves.is_some()
    }
    /// It is on its way, there or back.
    pub fn moves(&self, now: f64) -> bool {
        match self.leaves {
            Some(since) => now - since < CLOSES,
            None => now - self.since < OPENS,
        }
    }
    /// It takes the place of one that is open, and need not come first.
    pub fn is_there(&mut self) {
        self.since = f64::MIN
    }
    /// All over the files, so that none of them looks out at its side. Only
    /// the ends of the chosen one do.
    pub fn lay(&mut self, list: Rect) -> Rect {
        let mut at = list.grown(-MARGIN);
        if at.w > WIDEST {
            at.x += ((at.w - WIDEST) / 2.).round();
            at.w = WIDEST
        }
        self.at = at;
        at
    }
    /// The same, and no higher than what is on it.
    pub fn no_higher(&mut self, high: f32) -> Rect {
        self.at.h = self.at.h.min(high);
        self.at
    }
    /// Send it back to a place. False where things do not move, and it is
    /// gone at once.
    pub fn leave(&mut self, to: Rect, now: f64, motion: bool) -> bool {
        self.leaves = Some(now);
        self.from = to;
        motion
    }
}
impl Files {
    /// A sheet that comes out of the chosen file.
    pub(crate) fn sheet(&self) -> Sheet {
        Sheet {
            of: (self.tab, self.pane().path.clone()),
            from: self.place_of_choice(),
            since: if self.motion { self.now } else { f64::MIN },
            leaves: None,
            at: Rect::default(),
        }
    }
    /// It is back, or what it lay over is there no more.
    pub(crate) fn is_over(&self, sheet: &Sheet) -> bool {
        let here = (self.tab, &self.pane().path);
        (sheet.of.0, &sheet.of.1) != here || sheet.is_leaving() && !sheet.moves(self.now)
    }
    /// The place of the chosen file in the window, or the middle of the list
    /// where it is out of sight.
    pub(crate) fn place_of_choice(&self) -> Rect {
        let i = self.at_pane();
        let Some(l) = self.layout.panes.get(i) else {
            return Rect::default();
        };
        let row = self.pane().folder.as_ref().and_then(|f| f.cursor_row());
        if let Some(row) = row.filter(|r| l.rows.contains(r)) {
            return match l.tiles.get(row - l.rows.start) {
                Some(tile) => tile.picture,
                None => self.place(i, row),
            };
        }
        if let Some(cell) = self.cell_on(i).and_then(|k| l.cells.get(k)) {
            return cell.at;
        }
        Rect::new(l.list.x + l.list.w / 4., l.list.mid(), l.list.w / 2., 1.)
    }
}
