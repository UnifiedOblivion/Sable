//! Files put together under headings: where each group stands, folding one,
//! and what the keys and the pointer do with a heading.
use crate::{
    grid::Run, words, Choices, Deed, Files, First, Folder, Grid, Key, Layout, Loaded, Mods, Part,
    Rect, Spot,
};
use platform_win::listing::{By, Sort};
use std::sync::Arc;

/// How high a heading is, in rows and among pictures.
pub const HEADING: f32 = 34.;

/// A group with files in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span {
    /// Its number among all the groups there may be.
    pub of: usize,
    /// Its rows. A folded one has none.
    pub from: usize,
    pub to: usize,
    pub count: usize,
}
/// How many lines of files stand above each group in a grid that is so many
/// files wide, and how many there are in all.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lines {
    across: usize,
    above: Vec<usize>,
}
/// A heading in sight.
#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    /// The number of its group.
    pub of: usize,
    pub at: Rect,
    pub name: String,
    pub count: usize,
    pub folded: bool,
}
impl First {
    /// The files that will be seen first of a folder that has been read.
    pub fn files(&self, l: &Loaded, choices: &Choices) -> Vec<u32> {
        let (g, high) = (&self.grid, self.high);
        if l.groups.is_some() {
            let mut f = Folder::new(l.clone(), *choices);
            if !self.folded.is_empty() {
                f.folded = self.folded.clone();
                f.arrange()
            }
            f.top = self.top.min(f.most(g, high));
            return f.rows[f.seen(g, high)].to_vec();
        }
        // Without groups a file's place follows from its number, and nobody
        // has to go through all of them.
        let line = |y: f64| ((y - g.pad as f64) / g.high as f64).max(0.) as usize;
        let from = line(self.top);
        let lines = line(self.top + high as f64) + 1 - from;
        let seen = choices.seen();
        let shown = |i: &u32| seen.takes(&l.list, *i as usize);
        let all = l.order.iter().copied().filter(shown);
        all.skip(from * g.across).take(lines * g.across).collect()
    }
}
impl Folder {
    /// Nothing of it is shown, not even a heading.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.spans.is_empty()
    }
    /// The files that are shown, with those in folded groups.
    pub fn count(&self) -> usize {
        match self.spans[..] {
            [] => self.rows.len(),
            _ => self.spans.iter().map(|s| s.count).sum(),
        }
    }
    /// Find the groups in the rows as they are now, and take out the rows of
    /// those that are folded.
    pub(crate) fn split(&mut self) {
        self.spans.clear();
        self.lines.take();
        let Some(groups) = self.groups.clone() else {
            return;
        };
        let of = |i: &u32| groups.of(&self.list, *i as usize);
        let mut from = 0;
        while from < self.rows.len() {
            let own = of(&self.rows[from]);
            let count = self.rows[from..].partition_point(|i| of(i) <= own);
            self.spans.push(Span {
                of: own,
                from,
                to: from + count,
                count,
            });
            from += count
        }
        let folded = |s: &Span| self.folded.contains(&groups.heads[s.of]);
        if !self.spans.iter().any(folded) {
            return;
        }
        let mut rows = vec![];
        let mut spans = self.spans.clone();
        for s in &mut spans {
            let own = if folded(s) {
                s.from..s.from
            } else {
                s.from..s.to
            };
            s.from = rows.len();
            rows.extend_from_slice(&self.rows[own]);
            s.to = rows.len()
        }
        self.spans = spans;
        self.rows = Arc::new(rows)
    }
    pub fn is_folded(&self, of: usize) -> bool {
        let head = self.groups.as_ref().and_then(|g| g.heads.get(of));
        head.is_some_and(|h| self.folded.contains(h))
    }
    fn place_of(&self, of: usize) -> Option<usize> {
        self.spans.iter().position(|s| s.of == of)
    }
    /// The lines of files above a group.
    fn above(&self, g: &Grid, k: usize) -> usize {
        let mut lines = self.lines.borrow_mut();
        if lines.across != g.across {
            lines.across = g.across;
            lines.above = vec![0];
            let mut all = 0;
            for s in &self.spans {
                all += (s.to - s.from).div_ceil(g.across);
                lines.above.push(all)
            }
        }
        lines.above[k]
    }
    /// Where a group begins with its heading, from the top of the folder.
    fn top_of(&self, g: &Grid, k: usize) -> f64 {
        let lines = self.above(g, k) as f64 * g.high as f64;
        g.pad as f64 + k as f64 * HEADING as f64 + lines
    }
    /// How high all groups are together.
    pub(crate) fn tall_groups(&self, g: &Grid) -> f64 {
        self.top_of(g, self.spans.len()) + g.pad as f64
    }
    pub(crate) fn group_run(&self, g: &Grid, k: usize) -> Run {
        let s = self.spans[k];
        Run {
            from: s.from,
            to: s.to,
            y: self.top_of(g, k) + HEADING as f64,
        }
    }
    /// The group a row is in.
    pub(crate) fn group_of(&self, row: usize) -> usize {
        let last = self.spans.len().saturating_sub(1);
        self.spans.partition_point(|s| s.to <= row).min(last)
    }
    /// The group at a height. What lies above the first one is that one's.
    pub(crate) fn group_at(&self, g: &Grid, y: f64) -> usize {
        let (mut from, mut to) = (0, self.spans.len());
        while to - from > 1 {
            let middle = (from + to) / 2;
            if self.top_of(g, middle) <= y {
                from = middle
            } else {
                to = middle
            }
        }
        from
    }
    /// A heading stands right above this row.
    pub(crate) fn is_first(&self, row: usize) -> bool {
        self.spans
            .get(self.group_of(row))
            .is_some_and(|s| s.from == row)
    }
    /// Fold a group, or open it again. Files nobody sees are not chosen.
    pub(crate) fn fold(&mut self, of: usize, on: bool) {
        let head = self.groups.as_ref().and_then(|g| g.heads.get(of)).cloned();
        let (Some(head), Some(k)) = (head, self.place_of(of)) else {
            return;
        };
        let s = self.spans[k];
        let within = self
            .cursor_row()
            .is_some_and(|r| (s.from..s.to).contains(&r));
        self.folded.retain(|h| *h != head);
        if on {
            self.folded.push(head)
        }
        self.arrange();
        if on && within {
            // The keyboard waits at the heading.
            self.stand(None);
            self.on_head = Some(of)
        }
        self.only_visible()
    }
    /// Open the groups these files are in.
    pub(crate) fn unfold_for(&mut self, files: &[u32]) {
        let Some(groups) = self.groups.clone().filter(|_| !self.folded.is_empty()) else {
            return;
        };
        for i in files {
            let head = &groups.heads[groups.of(&self.list, *i as usize)];
            self.folded.retain(|h| h != head)
        }
        self.arrange()
    }
    /// Choose every file of a group, on top of what is chosen, or no longer.
    fn choose_group(&mut self, of: usize, m: Mods) {
        let Some(s) = self.place_of(of).map(|k| self.spans[k]) else {
            return;
        };
        let on = !(m.ctrl && self.is_whole(of));
        if !m.ctrl && !m.shift {
            self.chosen.clear()
        }
        for i in &self.rows[s.from..s.to] {
            self.chosen.set(&self.list, *i, on)
        }
        let first = self.entry(s.from).filter(|_| s.from < s.to);
        self.stand(first);
        self.on_head = Some(of)
    }
    /// Every file of a group is chosen.
    pub fn is_whole(&self, of: usize) -> bool {
        let Some(s) = self.place_of(of).map(|k| self.spans[k]) else {
            return false;
        };
        let has = |i: &u32| self.chosen.has(*i);
        s.from < s.to && self.chosen.count() >= s.count && self.rows[s.from..s.to].iter().all(has)
    }
    /// Where the rows of each group begin and end, from top to bottom, or
    /// those of all files.
    pub fn runs(&self) -> Vec<(usize, usize)> {
        match self.spans[..] {
            [] => vec![(0, self.rows.len())],
            _ => self.spans.iter().map(|s| (s.from, s.to)).collect(),
        }
    }
    /// Which of the groups with files in them one is, and how many there are.
    pub fn place_among(&self, of: usize) -> Option<(usize, usize)> {
        Some((self.place_of(of)?, self.spans.len()))
    }
    /// What is said of a group: what its files have in common, and how many.
    pub fn said_of(&self, of: usize) -> Option<String> {
        let head = self.groups.as_ref()?.heads.get(of)?;
        let count = self.spans[self.place_of(of)?].count;
        Some(words::group_of(&words::group(head), count))
    }
    /// The keyboard goes to a heading. Nothing is chosen then, or what was
    /// chosen stays so where `keeps` says it.
    fn stand_on(&mut self, k: usize, keeps: bool) {
        let s = self.spans[k];
        if !keeps {
            self.chosen.clear()
        }
        self.stand(None);
        self.on_head = Some(s.of)
    }
    /// The heading a key leads to from the file the keyboard is on.
    fn head_by(&self, key: Key, g: &Grid) -> Option<usize> {
        let row = self.cursor_row().filter(|_| !self.spans.is_empty())?;
        let k = self.group_of(row);
        let s = self.spans[k];
        let line = (row - s.from) / g.across;
        let last = (s.to - s.from).div_ceil(g.across) - 1;
        match key {
            Key::Up if line == 0 => Some(k),
            Key::Left if g.is_list() => Some(k),
            Key::Down if line == last => Some(k + 1).filter(|k| *k < self.spans.len()),
            _ => None,
        }
    }
    /// Scroll as little as brings a heading into sight.
    fn reveal_head(&mut self, k: usize, g: &Grid, view: f32) {
        let y = self.top_of(g, k);
        let low = y + HEADING as f64 - view as f64;
        // Above the first one is the edge of the list.
        let y = if k == 0 { 0. } else { y };
        self.top = self.top.min(y).max(low).clamp(0., self.most(g, view))
    }
}
impl Files {
    /// Put the files of this folder together by something, or no longer.
    pub(crate) fn group(&mut self, by: Option<By>) {
        let room = self.room(self.at_pane());
        let pane = self.pane_mut();
        let sort = pane.sort();
        if pane.page.is_some() || sort.group == by {
            return;
        }
        if let Some(f) = &mut pane.folder {
            f.folded.clear();
            f.on_head = None
        }
        let want = pane.sort_by(Sort { group: by, ..sort }, room);
        self.wants.extend(want);
        self.told = Some(words::deed(Deed::Group(by)).0.into());
        self.keep_view()
    }
    /// Midnight has passed: what was written today was written yesterday now.
    pub(crate) fn next_day(&mut self) {
        let (now, today) = (self.now, self.today);
        let old = self.panes_mut().iter_mut();
        let old = old.filter(|p| p.is_of_yesterday(today));
        let wants: Vec<_> = old.flat_map(|p| p.again(now)).collect();
        self.wants.extend(wants)
    }
    /// A heading was pressed: its files are chosen. One that is folded opens
    /// for that, so that nobody acts on what they do not see.
    pub(crate) fn press_group(&mut self, pane: usize, of: usize, m: Mods) {
        self.fold(pane, of, false);
        let p = &mut self.panes_mut()[pane];
        p.slide = None;
        if let Some(f) = &mut p.folder {
            f.choose_group(of, m)
        }
    }
    pub(crate) fn fold(&mut self, pane: usize, of: usize, on: bool) {
        let room = self.room(pane);
        self.part = Part::List;
        let p = &mut self.panes_mut()[pane];
        let g = p.grid(room);
        let Some(f) = p.folder.as_mut().filter(|f| f.is_folded(of) != on) else {
            return;
        };
        f.fold(of, on);
        // Its heading stays where it was. One above all that is in sight, as
        // a screen reader may fold it, comes to the top.
        let mut top = f.top.min(f.most(&g, room.high));
        if let Some(k) = f.place_of(of).filter(|_| on) {
            top = top.min(f.top_of(&g, k))
        }
        p.slide = None;
        p.scroll_to(top, room)
    }
    /// Fold a group, or open it, as it was not before.
    pub(crate) fn turn_group(&mut self, pane: usize, of: usize) {
        let f = self.panes()[pane].folder.as_ref();
        let folded = f.is_some_and(|f| f.is_folded(of));
        self.fold(pane, of, !folded)
    }
    /// Bring the keyboard to the heading of a group, and choose nothing.
    pub(crate) fn reach_head(&mut self, of: usize) {
        let f = self.pane().folder.as_ref();
        if let Some(k) = f.and_then(|f| f.place_of(of)) {
            self.go_to_head(k, true)
        }
    }
    fn go_to_head(&mut self, k: usize, keeps: bool) {
        let room = self.room(self.at_pane());
        let pane = self.pane_mut();
        let g = pane.grid(room);
        pane.scroll_to(pane.top().unwrap_or(0.), room);
        pane.slide = None;
        if let Some(f) = &mut pane.folder {
            f.stand_on(k, keeps);
            f.reveal_head(k, &g, room.high)
        }
    }
    /// A key in a folder with groups. True where it was about a heading.
    pub(crate) fn group_key(&mut self, key: Key, m: Mods, again: bool) -> bool {
        let (pane, g) = (self.at_pane(), self.grid(self.at_pane()));
        // So does whoever looks into one after the other.
        let looks = self.peeks();
        let Some(f) = self.pane_mut().folder.as_mut() else {
            return false;
        };
        // Whoever reaches from one file to another goes past the headings.
        if m.shift || m.alt || looks {
            return false;
        }
        let Some(of) = f.on_head else {
            // Where all of them are folded there is no file to begin with.
            let bare = f.rows.is_empty() && !f.spans.is_empty();
            let first = bare && matches!(key, Key::Up | Key::Down | Key::Home);
            let to = f.head_by(key, &g).or(first.then_some(0));
            to.inspect(|k| self.go_to_head(*k, m.ctrl));
            return to.is_some();
        };
        let Some(k) = f.place_of(of) else {
            f.on_head = None;
            return false;
        };
        let s = f.spans[k];
        let (open, last) = (s.from < s.to, k + 1 == f.spans.len());
        match key {
            Key::Up if k == 0 => {}
            Key::Up => {
                let before = f.spans[k - 1];
                if before.from == before.to {
                    self.go_to_head(k - 1, m.ctrl)
                } else {
                    let from = (before.to - before.from - 1) / g.across * g.across;
                    self.go_to(before.from + from, m)
                }
            }
            Key::Down if open => self.go_to(s.from, m),
            Key::Right if open => self.go_to(s.from, m),
            Key::Down if last => {}
            Key::Down => self.go_to_head(k + 1, m.ctrl),
            Key::Left if again => {}
            Key::Left => self.fold(pane, of, true),
            Key::Right | Key::Enter if again => {}
            Key::Right => self.fold(pane, of, false),
            Key::Enter => self.turn_group(pane, of),
            Key::Space if again => {}
            Key::Space => {
                self.press_group(pane, of, m);
                self.show_head(k)
            }
            Key::PageUp | Key::PageDown | Key::Home | Key::End => {
                // From here on as from the file below it.
                let near = f.entry(s.from.min(f.rows.len().saturating_sub(1)));
                f.stand(near);
                return false;
            }
            _ => return false,
        }
        true
    }
    /// A group that opened may have pushed the end of the list further down.
    fn show_head(&mut self, k: usize) {
        let room = self.room(self.at_pane());
        let pane = self.pane_mut();
        let g = pane.grid(room);
        if let Some(f) = &mut pane.folder {
            f.reveal_head(k, &g, room.high)
        }
    }
    /// The headings in sight.
    pub(crate) fn lay_groups(&self, l: &mut Layout, i: usize) {
        let pane = &self.panes()[i];
        let list = l.panes[i].list;
        let (Some(f), g) = (&pane.folder, pane.grid(self.room_in(list))) else {
            return;
        };
        let Some(groups) = f.groups.as_ref().filter(|_| !f.spans.is_empty()) else {
            return;
        };
        let foot = f.top + list.h as f64;
        let mut found = vec![];
        for k in f.group_at(&g, f.top)..f.spans.len() {
            let y = f.top_of(&g, k);
            if y >= foot {
                break;
            }
            let y = list.y + (y - f.top) as f32;
            if y + HEADING <= list.y {
                continue;
            }
            let s = f.spans[k];
            found.push(Heading {
                of: s.of,
                at: Rect::new(list.x + 4., y, list.w - 16., HEADING),
                name: words::group(&groups.heads[s.of]).into_owned(),
                count: s.count,
                folded: f.is_folded(s.of),
            })
        }
        for h in &found {
            // Under the header or past the foot nothing is pressed.
            let (y, foot) = (h.at.y.max(list.y), h.at.foot().min(list.foot()));
            let seen = |at: Rect| Rect::new(at.x, y, at.w, foot - y);
            let name = words::group_of(&h.name, h.count);
            l.add(Spot::Group(i, h.of), seen(h.at), name);
            let mark = Rect::new(h.at.x, h.at.y, MARK, HEADING);
            let name = words::fold_group(&h.name, h.folded);
            l.add(Spot::FoldGroup(i, h.of), seen(mark), name)
        }
        l.panes[i].headings = found
    }
}
/// The part of a heading that folds its group.
pub(crate) const MARK: f32 = 30.;
/// The ways to put files together, as they are listed.
pub const GROUPS: [Option<By>; 4] = [None, Some(By::Kind), Some(By::Modified), Some(By::Size)];
