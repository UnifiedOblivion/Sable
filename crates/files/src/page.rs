//! A place that is no folder: Home, with the pinned folders, the drives and
//! what was used last, and This PC, with the drives. A page is made of what
//! all windows know already, so it is there at once. What Windows says later
//! comes into its section, and what is chosen stays chosen.
use crate::{
    layout::{thumb, Layout, HEAD, INSET},
    pane::Visit,
    shared::Shared,
    words, Files, Key, Mods, Part, Rect, Spot, Want,
};
use platform_win::listing::{Place, Used};
use render::Renderer;
use std::path::{Path, PathBuf};

/// A part of a page, with a line of its own over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Pinned,
    Drives,
    Used,
}
/// One thing on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub section: Section,
    /// Its number among the pinned folders, the drives or what was used.
    pub of: usize,
    pub path: PathBuf,
    pub name: String,
    /// In the window, also where that is above or below what is in sight.
    pub at: Rect,
}
impl Cell {
    /// What was used last, where it is that.
    pub fn used<'a>(&self, shared: &'a Shared) -> Option<&'a Used> {
        shared
            .used
            .get(self.of)
            .filter(|_| self.section == Section::Used)
    }
    fn is(&self, on: &(Section, PathBuf)) -> bool {
        self.section == on.0 && self.path == on.1
    }
}
/// The page a pane shows. What is on it is in the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub place: Place,
    /// What is chosen. The same folder can be pinned and used.
    pub on: Option<(Section, PathBuf)>,
    /// How far it is scrolled, in units.
    pub top: f64,
    /// How high all of it was when it was last laid out.
    high: f32,
}
impl Page {
    /// The page for a visit, as it was left. None for a folder and the bin.
    pub(crate) fn of(visit: &Visit) -> Option<Self> {
        let place = Place::of(&visit.path).filter(|p| *p != Place::Bin)?;
        Some(visit.page.clone().unwrap_or_else(|| Self {
            place,
            // One comes up from a drive, which is among the others here.
            on: visit.cursor.as_ref().map(|c| (Section::Drives, c.into())),
            top: 0.,
            high: 0.,
        }))
    }
    pub(crate) fn most(&self, view: f32) -> f64 {
        (self.high - view).max(0.) as f64
    }
    fn sections(&self) -> &'static [Section] {
        match self.place {
            Place::Home => &[Section::Pinned, Section::Drives, Section::Used],
            _ => &[Section::Drives],
        }
    }
}
/// The ending of a name, as the types of files are known by.
pub(crate) fn ending(path: &Path) -> String {
    let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    ending.unwrap_or_default()
}
/// Between two tiles, and below a section.
const GAP: f32 = 8.;
const BELOW: f32 = 14.;
/// How wide a tile is at least, and how high.
fn tile(section: Section, row: f32) -> (f32, f32) {
    match section {
        Section::Pinned => (208., 52.),
        Section::Drives => (264., 68.),
        // As a file is in every folder.
        Section::Used => (f32::MAX, row),
    }
}
impl Files {
    /// What belongs on a page, by section, without what the filter hides.
    fn on_page(&self, page: &Page, filter: &str) -> Vec<Cell> {
        let shared = self.shared.borrow();
        let wanted = filter.to_lowercase();
        let mut cells = vec![];
        for section in page.sections().iter().copied() {
            let paths: Vec<&PathBuf> = match section {
                Section::Pinned => shared.pins.iter().map(|p| &p.path).collect(),
                Section::Drives => shared.drives.iter().map(|d| &d.root).collect(),
                Section::Used => shared.used.iter().map(|u| &u.path).collect(),
            };
            for (of, path) in paths.into_iter().enumerate() {
                let name = shared.name_of(path);
                let low = name.to_lowercase();
                if wanted.split_whitespace().all(|w| low.contains(w)) {
                    cells.push(Cell {
                        section,
                        of,
                        path: path.clone(),
                        name,
                        at: Rect::default(),
                    })
                }
            }
        }
        cells
    }
    /// Put a page into the sheet of its pane.
    pub(crate) fn lay_page(&self, l: &mut Layout, i: usize, r: &Renderer) {
        let pane = &self.panes()[i];
        let Some(page) = &pane.page else { return };
        let list = l.panes[i].list;
        let mut cells = self.on_page(page, &pane.filter.text);
        let left = list.x + INSET;
        let room = list.w - INSET - 16.;
        let mut heads = vec![];
        // First from nought, then from where it is scrolled to.
        let mut y = 0.;
        for section in page.sections().iter().copied() {
            let mine = cells.iter_mut().filter(|c| c.section == section);
            let mine: Vec<&mut Cell> = mine.collect();
            if mine.is_empty() {
                continue;
            }
            heads.push((section, Rect::new(left, y, room, HEAD)));
            y += HEAD;
            let (least, h) = tile(section, self.row.height());
            let fit = ((room + GAP) / (least + GAP)) as usize;
            // In a narrow pane two short names stand beside each other still.
            let two = section == Section::Pinned && room >= 296.;
            let across = fit.max(if two { 2 } else { 1 });
            let w = (room - GAP * (across - 1) as f32) / across as f32;
            let rows = section == Section::Used;
            let gap = if rows { 0. } else { GAP };
            let n = mine.len();
            for (k, cell) in mine.into_iter().enumerate() {
                let (row, column) = ((k / across) as f32, (k % across) as f32);
                let y = y + row * (h + gap);
                cell.at = if rows {
                    // They reach as far as they do in a folder.
                    Rect::new(list.x + 4., y, list.w - 16., h)
                } else {
                    Rect::new(left + column * (w + GAP), y, w, h)
                }
            }
            let rows = n.div_ceil(across) as f32;
            y += rows * h + (rows - 1.) * gap + BELOW
        }
        let most = (y - list.h).max(0.) as f64;
        let top = page.top.clamp(0., most);
        let down = list.y - top as f32;
        heads.iter_mut().for_each(|h| h.1.y += down);
        cells.iter_mut().for_each(|c| c.at.y += down);
        let shared = self.shared.borrow();
        for (k, cell) in cells.iter().enumerate() {
            // The pointer meets it only where it is seen.
            let seen = |at: Rect| {
                let (from, to) = (at.y.max(list.y), at.foot().min(list.foot()));
                (to > from).then(|| Rect::new(at.x, from, at.w, to - from))
            };
            let Some(at) = seen(cell.at) else { continue };
            l.add(Spot::Cell(i, k), at, cell.name.clone());
            let drive = shared.drives.get(cell.of);
            let out = drive.is_some_and(|d| d.comes_out) && cell.section == Section::Drives;
            let button = Rect::new(cell.at.right() - 36., cell.at.mid() - 14., 28., 28.);
            if let Some(at) = seen(button).filter(|_| out) {
                l.add(Spot::Out(i, k), at, words::eject(&cell.name))
            }
        }
        let p = &mut l.panes[i];
        p.thumb = thumb(list, top, most);
        (p.cells, p.heads, p.high) = (cells, heads, y);
        if let Some((spot, at, name)) = self.lay_state(i, list, r) {
            l.add(spot, at, name)
        }
    }
    /// Pages know from here on how far they can be scrolled. What was chosen
    /// and is there no more is chosen no longer.
    pub(crate) fn settle_pages(&mut self) {
        let tab = &mut self.tabs[self.tab];
        for (pane, l) in tab.panes.iter_mut().zip(&self.layout.panes) {
            let Some(page) = &mut pane.page else { continue };
            page.high = l.high;
            page.top = page.top.clamp(0., page.most(l.list.h));
            let filtered = !pane.filter.text.is_empty();
            if filtered
                && !l
                    .cells
                    .iter()
                    .any(|c| page.on.as_ref().is_some_and(|on| c.is(on)))
            {
                page.on = None
            }
        }
    }
    /// The number of what is chosen on the page of a pane.
    pub fn cell_on(&self, pane: usize) -> Option<usize> {
        let on = self.panes().get(pane)?.page.as_ref()?.on.as_ref()?;
        let cells = &self.layout.panes.get(pane)?.cells;
        cells.iter().position(|c| c.is(on))
    }
    pub fn cell_at(&self, pane: usize, k: usize) -> Option<&Cell> {
        self.layout.panes.get(pane)?.cells.get(k)
    }
    /// Choose something on a page. Nothing moves under the pointer.
    pub(crate) fn choose_cell(&mut self, pane: usize, k: usize) {
        let on = self.cell_at(pane, k).map(|c| (c.section, c.path.clone()));
        if let (Some(on), Some(page)) = (on, &mut self.panes_mut()[pane].page) {
            page.on = Some(on)
        }
    }
    /// Choose something on a page, and bring it into sight.
    pub(crate) fn go_to_cell(&mut self, pane: usize, k: usize) {
        self.choose_cell(pane, k);
        let Some(cell) = self.cell_at(pane, k) else {
            return;
        };
        let l = &self.layout.panes[pane];
        let (list, first) = (l.list, l.cells.iter().find(|c| c.section == cell.section));
        // With the first of a section the line over it is seen too.
        let above = first.is_some_and(|f| f.at.y == cell.at.y);
        let from = cell.at.y - if above { HEAD } else { 0. };
        let (over, under) = (from - list.y, cell.at.foot() + 4. - list.foot());
        let by = if over < 0. {
            over
        } else {
            under.clamp(0., over)
        };
        let row = self.row.height();
        let p = &mut self.panes_mut()[pane];
        if let Some(top) = p.top().filter(|_| by != 0.) {
            p.scroll_to(top + by as f64, row, list.h)
        }
    }
    /// A key while the keyboard is on a page.
    pub(crate) fn page_key(&mut self, key: Key, m: Mods, again: bool) {
        let pane = self.at_pane();
        let on = self.cell_on(pane);
        let cells = &self.layout.panes[pane].cells;
        let last = cells.len().saturating_sub(1);
        let page = self.layout.panes[pane].list.h;
        // The first key goes to what is first, and only then on from there.
        let from = |then: usize| on.map_or(0, |_| then);
        let k = on.unwrap_or(0);
        let to = match key {
            Key::Left => from(k.saturating_sub(1)),
            Key::Right => from((k + 1).min(last)),
            Key::Down => from(below(cells, k, 0.)),
            Key::Up => from(above(cells, k, 0.)),
            Key::PageDown => from(below(cells, k, page * 0.8)),
            Key::PageUp => from(above(cells, k, page * 0.8)),
            Key::Home => 0,
            Key::End => last,
            Key::Enter if cells.is_empty() && !again => return self.next_step(pane),
            Key::Enter if !again && !m.alt => {
                return if let Some(k) = on {
                    self.open_cell(pane, k, m.ctrl)
                };
            }
            Key::Backspace => return self.turn_back(false),
            Key::Escape if !self.pane().filter.text.is_empty() => return self.clear_filter(),
            Key::Escape => {
                if let Some(page) = &mut self.pane_mut().page {
                    page.on = None
                }
                return;
            }
            Key::Tab if self.panes().len() > 1 => return self.act(crate::Deed::OtherPane),
            Key::Tab => return self.next_part(m.shift),
            _ => return,
        };
        self.go_to_cell(pane, to)
    }
    /// A letter on a page goes to the next thing whose name begins with what
    /// was typed.
    pub(crate) fn find_cell(&mut self, c: char) {
        let (pane, now) = (self.at_pane(), self.now);
        let at = self.cell_on(pane);
        let sought = self.pane_mut().sought(c, now);
        let cells = &self.layout.panes[pane].cells;
        let n = cells.len();
        let found = sought.into_iter().flatten().find_map(|(text, next)| {
            let from = at.map_or(0, |k| k + usize::from(next));
            let text = text.to_lowercase();
            let mut all = (0..n).map(|i| (from + i) % n);
            all.find(|k| cells[*k].name.to_lowercase().starts_with(&text))
        });
        if let Some(k) = found {
            self.go_to_cell(pane, k)
        }
    }
    /// Open something on a page: a folder here or in a tab, a file with its
    /// program.
    pub(crate) fn open_cell(&mut self, pane: usize, k: usize, new_tab: bool) {
        let Some(cell) = self.cell_at(pane, k) else {
            return;
        };
        let path = cell.path.clone();
        let file = cell.used(&self.shared.borrow()).is_some_and(|u| !u.folder);
        self.tabs[self.tab].pane = pane;
        if file {
            self.want(Want::Open(vec![path]))
        } else if new_tab {
            self.open_tab(&path, true)
        } else {
            self.show(&path, vec![])
        }
    }
    /// Take out a drive at the side, or on a page.
    pub(crate) fn eject(&mut self, spot: Spot) {
        let of = match spot {
            Spot::Eject(i) => Some(i),
            Spot::Out(pane, k) => self.cell_at(pane, k).map(|c| c.of),
            _ => None,
        };
        let shared = self.shared.borrow();
        let root = of
            .and_then(|i| shared.drives.get(i))
            .map(|d| d.root.clone());
        // It is asked once, however often somebody presses.
        let root = root.filter(|r| !shared.ejecting.contains(r));
        drop(shared);
        if let Some(root) = root {
            self.shared.borrow_mut().ejecting.push(root.clone());
            self.want(Want::Eject(root))
        }
    }
    /// A page has something to say only where the filter leaves nothing of it.
    pub(crate) fn page_state(&self, page: &Page, filter: &str) -> Option<words::State> {
        let none = !filter.trim().is_empty() && self.on_page(page, filter).is_empty();
        none.then(|| words::no_match(filter))
    }
    /// The keyboard is on a page, and not among the files of a folder.
    pub(crate) fn has_page(&self) -> bool {
        self.pane().page.is_some() && !self.pane().is_slow(self.now)
    }
    /// The line at the foot, for a page: how much room the drive that is
    /// chosen has, or how much there is to see.
    pub(crate) fn page_status(&self) -> String {
        let pane = self.at_pane();
        let shared = self.shared.borrow();
        let on = self.cell_on(pane).and_then(|k| self.cell_at(pane, k));
        let drive = on.filter(|c| c.section == Section::Drives);
        let room = drive.and_then(|c| shared.drives.get(c.of)?.room);
        match (room, self.layout.panes.get(pane)) {
            (Some((free, all)), _) => words::free_of(free, all),
            (_, Some(l)) => words::items(l.cells.len()),
            _ => String::new(),
        }
    }
}
/// What lies in the nearest line at least `far` below, as straight under
/// something as can be. In the last line it stays.
fn below(cells: &[Cell], k: usize, far: f32) -> usize {
    let Some(from) = cells.get(k).map(|c| c.at) else {
        return 0;
    };
    let lower = |c: &&Cell| c.at.y > from.y + 1.;
    let end = cells.last().map_or(0., |c| c.at.y);
    let line = cells.iter().filter(lower).map(|c| c.at.y);
    let line = line.filter(|y| *y >= (from.y + far).min(end));
    nearest(cells, from, line.min_by(f32::total_cmp)).unwrap_or(k)
}
fn above(cells: &[Cell], k: usize, far: f32) -> usize {
    let Some(from) = cells.get(k).map(|c| c.at) else {
        return 0;
    };
    let higher = |c: &&Cell| c.at.y < from.y - 1.;
    let end = cells.first().map_or(0., |c| c.at.y);
    let line = cells.iter().filter(higher).map(|c| c.at.y);
    let line = line.filter(|y| *y <= (from.y - far).max(end));
    nearest(cells, from, line.max_by(f32::total_cmp)).unwrap_or(k)
}
/// The one in a line whose left side is nearest.
fn nearest(cells: &[Cell], from: Rect, line: Option<f32>) -> Option<usize> {
    let line = line?;
    let all = cells.iter().enumerate();
    all.filter(|(_, c)| (c.at.y - line).abs() < 1.)
        .min_by(|(_, a), (_, b)| {
            let off = |c: &Cell| (c.at.x - from.x).abs();
            off(a).total_cmp(&off(b))
        })
        .map(|(k, _)| k)
}
impl Files {
    /// Bring the keyboard to something on a page and choose it.
    pub(crate) fn reach_cell(&mut self, pane: usize, k: usize) {
        self.leave_address();
        let tab = self.tab;
        self.tabs[tab].pane = pane;
        self.part = Part::List;
        self.by_keys = true;
        self.go_to_cell(pane, k)
    }
}
