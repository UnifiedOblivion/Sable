//! What is in a file, shown in the window: over the list for as long as
//! somebody looks, and in a pane at the right for as long as that is on. Both
//! follow the file that is chosen.
use crate::{
    layout::{Layout, GAP},
    preview::{Clock, Facts, Press, Told, View},
    words, Files, Key, Mods, Part, Rect, Spot, Want,
};
use platform_win::{
    insides,
    listing::{By, AWAY, FOLDER},
};
use std::path::PathBuf;

/// How long the sheet takes to come out of its file, and to go back.
const OPENS: f64 = 0.18;
const CLOSES: f64 = 0.12;
/// From the edges of the list to the sheet over it, and the widest it gets.
const MARGIN: f32 = 8.;
const WIDEST: f32 = 1160.;
/// How wide the pane may be, and what it leaves for the files.
pub const WIDTHS: (f32, f32) = (240., 720.);
const WIDTH: f32 = 340.;
const FILES: f32 = 300.;

/// The sheet over the list.
pub struct Peek {
    pub(crate) view: View,
    /// The tab and the folder it belongs to. It goes with them.
    of: (usize, PathBuf),
    /// The place of the file it came out of.
    from: Rect,
    since: f64,
    /// It is on its way back.
    leaves: Option<f64>,
    at: Rect,
}
/// The pane at the right.
pub struct Beside {
    pub on: bool,
    pub width: f32,
    pub(crate) view: View,
}
impl Default for Beside {
    fn default() -> Self {
        Self {
            on: false,
            width: WIDTH,
            view: View::default(),
        }
    }
}
impl Peek {
    /// Where the sheet is now, how much of it is seen, and how much of what
    /// is on it.
    pub(crate) fn now(&self, now: f64) -> (Rect, f32, f32) {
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
    pub(crate) fn place(&self) -> Rect {
        self.at
    }
    fn moves(&self, now: f64) -> bool {
        match self.leaves {
            Some(since) => now - since < CLOSES,
            None => now - self.since < OPENS,
        }
    }
}
impl Files {
    /// The sheet over the list, unless it is on its way back.
    pub(crate) fn peeks(&self) -> bool {
        self.peek.as_ref().is_some_and(|p| p.leaves.is_none())
    }
    /// A view may have to follow what was just done. It asks for what it shows
    /// when it is laid, and need not wait for the next picture with that.
    pub fn is_looked_into(&self) -> bool {
        self.peek.is_some() || self.beside.on
    }
    /// The views in sight: that over the list, and that in the pane.
    pub fn view(&self, over: bool) -> Option<&View> {
        if over {
            return self.peek.as_ref().map(|p| &p.view);
        }
        self.layout.beside.map(|_| &self.beside.view)
    }
    pub(crate) fn view_mut(&mut self, over: bool) -> Option<&mut View> {
        if over {
            return self.peek.as_mut().map(|p| &mut p.view);
        }
        self.layout.beside.map(|_| &mut self.beside.view)
    }
    /// Show what is in the chosen file over the list, or put it away.
    pub(crate) fn preview(&mut self) {
        if self.peeks() {
            return self.close_peek();
        }
        self.drop_peek();
        let Some(facts) = self.looked_at(false) else {
            return;
        };
        let mut view = View::default();
        view.show(Some(facts), self.now);
        self.peek = Some(Peek {
            view,
            of: (self.tab, self.pane().path.clone()),
            from: self.place_of_choice(),
            since: if self.motion { self.now } else { f64::MIN },
            leaves: None,
            at: Rect::default(),
        })
    }
    /// It goes back to the file that is chosen by now.
    pub(crate) fn close_peek(&mut self) {
        let (now, motion, from) = (self.now, self.motion, self.place_of_choice());
        let Some(peek) = self.peek.as_mut().filter(|p| p.leaves.is_none()) else {
            return;
        };
        if !motion {
            return self.drop_peek();
        }
        peek.leaves = Some(now);
        peek.from = from
    }
    fn drop_peek(&mut self) {
        if let Some(mut peek) = self.peek.take() {
            peek.view.show(None, self.now);
            self.ask_for(peek.view.wants())
        }
    }
    fn ask_for(&mut self, (asks, stops): (Vec<crate::preview::Ask>, Vec<u64>)) {
        self.wants.extend(stops.into_iter().map(Want::Unpeek));
        self.wants.extend(asks.into_iter().map(Want::Peek))
    }
    /// The place of the chosen file in the window, or the middle of the list
    /// where it is out of sight.
    fn place_of_choice(&self) -> Rect {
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
    /// The file to look at. The pane shows one that is `chosen`, and the
    /// sheet also the one the keyboard is on.
    fn looked_at(&self, chosen: bool) -> Option<Facts> {
        let pane = self.pane();
        if pane.page.is_some() {
            let k = self.cell_on(self.at_pane())?;
            let path = self.cell_at(self.at_pane(), k)?.path.clone();
            return Some(Facts {
                name: self.name_of(&path),
                path,
                ..Default::default()
            });
        }
        let f = pane.folder.as_ref()?;
        let there = |i: &u32| f.row_of(*i).is_some();
        let entry = f.cursor.filter(|i| !chosen || f.chosen.has(*i));
        let entry = entry.or_else(|| f.chosen.each().next()).filter(there)?;
        let mut kind = String::new();
        self.cell(f, entry, By::Kind, &mut kind);
        let i = entry as usize;
        Some(Facts {
            path: f.lies_at(entry),
            name: f.list.shown(i).into_owned(),
            kind,
            is: Some(insides::Facts {
                folder: f.list.is(i, FOLDER),
                size: f.list.size(i),
                time: f.list.time(i),
                away: f.list.is(i, AWAY),
            }),
        })
    }
    /// The width the pane has at the right of the files, if it is on and
    /// there is room for it.
    pub(crate) fn width_beside(&self, room: f32) -> Option<f32> {
        let most = room - FILES * self.panes().len() as f32 - GAP;
        let on = self.beside.on && most >= WIDTHS.0;
        on.then(|| {
            self.beside
                .width
                .clamp(WIDTHS.0, WIDTHS.1)
                .min(most)
                .round()
        })
    }
    fn clock(&self) -> Clock {
        let shared = self.shared.borrow();
        Clock {
            today: self.today,
            day_first: shared.day_first,
            whole_day: shared.whole_day,
        }
    }
    /// Both views follow the choice, and take their places.
    pub(crate) fn lay_views(&mut self, l: &mut Layout) {
        let (r, now, clock) = (self.renderer.clone(), self.now, self.clock());
        if let Some(at) = l.beside {
            let facts = self.looked_at(true);
            let view = &mut self.beside.view;
            view.clock = clock;
            view.show(facts, now);
            view.lay(at, self.scale, &r, now);
            add(l, false, &view.presses());
            let wants = view.wants();
            self.ask_for(wants)
        } else if self.beside.view.facts().is_some() {
            self.beside.view.show(None, now);
            let wants = self.beside.view.wants();
            self.ask_for(wants)
        }
        let here = (self.tab, &self.pane().path);
        let gone = self
            .peek
            .as_ref()
            .is_some_and(|p| (p.of.0, &p.of.1) != here || p.leaves.is_some() && !p.moves(now));
        if gone {
            self.drop_peek()
        }
        if !self.peeks() {
            return;
        }
        let Some(facts) = self.looked_at(false) else {
            return self.close_peek();
        };
        // All over the files, so that none of them looks out at its side.
        // Only the ends of the chosen one do.
        let list = l.panes[self.at_pane().min(l.panes.len() - 1)].list;
        let mut at = list.grown(-MARGIN);
        if at.w > WIDEST {
            at.x += ((at.w - WIDEST) / 2.).round();
            at.w = WIDEST
        }
        l.peek = Some(at);
        l.add(Spot::Look(true), at, "");
        let close = Rect::new(at.right() - 38., at.y + 8., 30., 28.);
        let Some(peek) = &mut self.peek else { return };
        peek.at = at;
        let view = &mut peek.view;
        view.clock = clock;
        view.aside = 36.;
        view.show(Some(facts), now);
        view.lay(at, self.scale, &r, now);
        add(l, true, &view.presses());
        l.add(Spot::ClosePeek, close, words::CLOSE_PREVIEW);
        let wants = view.wants();
        self.ask_for(wants)
    }
    /// What somebody has found out for one of the views. False when nobody
    /// waits for it.
    pub fn peeked(&mut self, ticket: u64, told: Told) -> bool {
        let now = self.now;
        let beside = self.beside.view.told(ticket, told.clone(), now);
        let peek = self.peek.as_mut();
        beside | peek.is_some_and(|p| p.view.told(ticket, told, now))
    }
    /// Nobody sees the window: what the views hold is given back, and asked
    /// for again when it is needed.
    pub fn hide_views(&mut self) {
        self.drop_peek();
        self.beside.view.show(None, self.now);
        let wants = self.beside.view.wants();
        self.ask_for(wants)
    }
    /// The keys that are the sheet's while it is open. The others go on
    /// through the list, and it follows.
    pub(crate) fn peek_key(&mut self, key: Key, m: Mods, again: bool) -> bool {
        if !self.peeks() || self.part != Part::List || m.ctrl || m.alt {
            return false;
        }
        let whole = self.motion;
        let Some(view) = self.view_mut(true) else {
            return false;
        };
        let scrolls = view.scrolls() && !m.shift;
        match key {
            Key::Escape => self.close_peek(),
            Key::PageUp | Key::PageDown if scrolls => view.page(key == Key::PageDown, whole),
            Key::Home | Key::End if scrolls => view.end(key == Key::End),
            // It is held, and has done what it does.
            Key::Space if again => {}
            _ => return false,
        }
        true
    }
    /// A turn of the wheel over one of the views. True where that was so.
    pub(crate) fn wheel_view(&mut self, by: f64, whole: bool) -> bool {
        let Some(at) = self.pointer else { return false };
        let over = self.layout.peek.is_some_and(|p| p.has(at));
        let beside = self.layout.beside.is_some_and(|p| p.has(at));
        if !over && !beside {
            return false;
        }
        if let Some(view) = self.view_mut(over) {
            view.turn(by, whole)
        }
        true
    }
    /// The next picture of both. True while there is more to come.
    pub(crate) fn step_views(&mut self, dt: f64) -> bool {
        let now = self.now;
        let beside = self.layout.beside.is_some() && self.beside.view.step(dt, now);
        let peek = self.peek.as_mut();
        beside | peek.is_some_and(|p| p.view.step(dt, now) | p.moves(now) | p.leaves.is_some())
    }
    pub(crate) fn views_wake(&self) -> Option<f64> {
        let views = [self.view(true), self.view(false)];
        let all = views.into_iter().flatten().filter_map(View::wake_at);
        all.min_by(f64::total_cmp)
    }
    /// Pull the line before the pane to here.
    pub(crate) fn pull_beside(&mut self, x: f32) {
        let right = self.size.0 - GAP;
        self.beside.width = (right - x - GAP / 2.).clamp(WIDTHS.0, WIDTHS.1)
    }
    pub(crate) fn beside_as_first(&mut self) {
        self.beside.width = WIDTH;
        self.want(Want::Keep)
    }
}
fn add(l: &mut Layout, over: bool, presses: &[(Press, Rect, &'static str)]) {
    for (press, at, name) in presses {
        if at.h > 0. {
            l.add(Spot::LookAt(over, *press), *at, *name)
        }
    }
}
