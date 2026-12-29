//! What the pointer does. A press is taken by what lies under it and stays
//! with that until the button is let go.
use crate::{
    batch,
    folder::Band,
    layout::{INSET, TITLE},
    ledger,
    menu::On,
    preview::Press,
    under::{LONG, WIDTHS},
    well::Well,
    Choice, Chosen, Deed, Files, Mods, Part, Rect, Shape, Spot, Want, Whole,
};
use platform_win::listing::{By, Place, FOLDER};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}
/// The pointer may shake this far, in units, and it is still a click.
const SHAKE: f32 = 4.;
/// A tab pulled this far from the title bar comes out of the window.
const OUT: f32 = 28.;
/// The press that brings a window to the front is not one for a new name.
const SETTLED: f64 = 0.3;

#[derive(Default)]
enum Hold {
    #[default]
    Nothing,
    /// A button. It acts when it is let go where it was pressed.
    Spot(Spot),
    /// A file that is chosen. All that are go along when the pointer moves.
    /// With true it was one of several, and it alone is chosen on release.
    File(usize, bool),
    /// The same with the right button, which asks for the menu on release.
    Right,
    /// The name of the one file that was chosen already.
    Name,
    Band {
        pane: usize,
        before: Chosen,
        how: Band,
        /// Where in the folder it began.
        from: (f32, f64),
    },
    Thumb {
        pane: usize,
        grip: f32,
    },
    Edge {
        pane: usize,
        by: By,
        width: f32,
        /// The column is to the right of the line, and grows to the left.
        after: bool,
    },
    Column(usize, By),
    Tab(usize),
    /// Marking text.
    Text(Well),
    /// The thumb beside the new names of several files.
    Names(f32),
    /// That beside what a job asks.
    Asked(f32),
    Middle,
    /// The line before the pane that shows what is in a file.
    Beside,
    /// The thumb of what is shown of one, over the list or in that pane.
    Look(bool, f32),
    /// A list came up under an arrow that was held down. The line on which
    /// the button is let go is the one that is taken.
    List,
}
#[derive(Default)]
pub(crate) struct Held {
    what: Hold,
    from: (f32, f32),
    moved: bool,
    since: f64,
    /// The file it is on. Others may stand in its row when it is let go.
    file: Option<PathBuf>,
}
impl Held {
    pub fn is_busy(&self) -> bool {
        self.moved && !matches!(self.what, Hold::Nothing | Hold::Spot(_) | Hold::List)
    }
}
impl Files {
    /// A button is down and something hangs on it.
    pub fn is_held(&self) -> bool {
        !matches!(self.held.what, Hold::Nothing)
    }
    /// The spot a button is held down on.
    pub fn pressed(&self) -> Option<Spot> {
        match self.held.what {
            Hold::Spot(s) if self.over == Some(s) => Some(s),
            _ => None,
        }
    }
    /// The rectangle that is being drawn over the rows of a pane.
    pub fn band(&self) -> Option<(usize, Rect)> {
        let (Hold::Band { pane, from, .. }, true, Some(at)) =
            (&self.held.what, self.held.moved, self.pointer)
        else {
            return None;
        };
        let list = self.layout.panes.get(*pane)?.list;
        let top = self.panes()[*pane].folder.as_ref()?.top;
        let (x, y) = (list.x + from.0, list.y + (from.1 - top) as f32);
        let (x0, x1) = (x.min(at.0), x.max(at.0));
        let (y0, y1) = (y.min(at.1), y.max(at.1));
        let (x0, x1) = (x0.max(list.x), x1.min(list.right()));
        let (y0, y1) = (y0.max(list.y), y1.min(list.foot()));
        Some((
            *pane,
            Rect::new(x0, y0, (x1 - x0).max(1.), (y1 - y0).max(1.)),
        ))
    }
    /// The column that is being moved, and the one whose place it would take.
    pub fn moving_column(&self) -> Option<(usize, By, By)> {
        let (Hold::Column(pane, by), true, Some((x, _))) =
            (&self.held.what, self.held.moved, self.pointer)
        else {
            return None;
        };
        let columns = &self.layout.panes.get(*pane)?.columns;
        let to = columns
            .iter()
            .find(|(_, left, w)| x < left + w)
            .or(columns.last())?;
        Some((*pane, *by, to.0))
    }
    /// The line behind a column that is pulled, or could be.
    pub fn edge(&self) -> Option<(usize, By)> {
        match (&self.held.what, self.over) {
            (Hold::Edge { pane, by, .. }, _) => Some((*pane, *by)),
            (Hold::Nothing, Some(Spot::Edge(pane, by))) => Some((pane, by)),
            _ => None,
        }
    }
    /// When the arrow that is held down will list where it leads.
    fn lists_at(&self) -> Option<f64> {
        let arrow = |s: &Spot| match s {
            Spot::Back => self.can(Deed::Back),
            Spot::Forward => self.can(Deed::Forward),
            _ => false,
        };
        self.pressed().filter(arrow).map(|_| self.held.since + LONG)
    }
    /// The pointer would size something across.
    pub fn sizes(&self) -> bool {
        match self.held.what {
            Hold::Edge { .. } | Hold::Middle | Hold::Beside => true,
            Hold::Nothing => matches!(
                self.over,
                Some(Spot::Edge(..) | Spot::Middle | Spot::PreviewEdge)
            ),
            _ => false,
        }
    }
    /// The pointer would write.
    pub fn writes(&self) -> bool {
        match (&self.held.what, self.over) {
            (Hold::Text(_), _) => true,
            (Hold::Nothing, Some(Spot::Path(i))) => self
                .address
                .as_ref()
                .is_some_and(|a| a.pane == i && a.under.is_none()),
            (Hold::Nothing, Some(Spot::Filter(_) | Spot::Naming)) => true,
            (Hold::Nothing, Some(Spot::Batch(batch::Press::Field(_)))) => true,
            _ => false,
        }
    }
    /// The one file that is chosen was pressed once more, on its name. That
    /// asks for a new one, unless it is the first half of a double click.
    fn is_asked_again(&self, row: usize, at: (f32, f32)) -> bool {
        let (i, pane) = (self.at_pane(), self.pane());
        let (Some(l), Some(f)) = (self.layout.panes.get(i), &pane.folder) else {
            return false;
        };
        let alone = f.chosen.count() == 1 && f.entry(row).is_some_and(|e| f.chosen.has(e));
        let settled = self.active && self.now - self.active_since > SETTLED;
        let on_name = match l.tiles.get(row.wrapping_sub(l.rows.start)) {
            Some(t) => t.words.grown(3.).has(at),
            None => {
                let name = l.columns.iter().find(|c| c.0 == By::Name);
                name.is_some_and(|c| at.0 >= c.1 + INSET - 4. + self.row.icon())
            }
        };
        self.can.rename && alone && settled && on_name && !f.is_bin()
    }

    pub fn down(&mut self, b: Button, at: (f32, f32), clicks: u8, m: Mods) {
        self.by_keys = false;
        self.note = None;
        self.asking = None;
        self.acted();
        self.pointer = Some(at);
        self.over = self.spot(at);
        let over = self.over;
        let file = match over {
            Some(Spot::Row(i, row) | Spot::Beside(i, row)) => {
                let f = self.panes().get(i).and_then(|p| p.folder.as_ref());
                f.and_then(|f| Some(f.path_of(f.entry(row)?)))
            }
            _ => None,
        };
        self.held = Held {
            from: at,
            since: self.now,
            file,
            ..Default::default()
        };
        if let Some(a) = &self.address {
            let own = match over {
                Some(Spot::Choice(_)) => true,
                Some(Spot::Path(i)) => i == a.pane && a.under.is_none(),
                // A second press on a control closes the list it opened.
                Some(s) if a.under.is_some_and(|u| u.by == s) => {
                    self.address = None;
                    return;
                }
                _ => false,
            };
            if !own {
                self.leave_address()
            }
        }
        // Whether the list had the keyboard before this press.
        let listed = self.part == Part::List && !self.gives_names();
        self.slow = None;
        if over != Some(Spot::Naming) {
            self.leave_name()
        }
        if !matches!(over, Some(Spot::Batch(_))) {
            self.close_batch()
        }
        // Whoever goes on elsewhere is done with the sheet over the list.
        let on_sheet = matches!(
            over,
            Some(Spot::Look(true) | Spot::LookAt(true, _) | Spot::ClosePeek)
        );
        if !on_sheet {
            self.close_peek()
        }
        if let Some(i) = over.and_then(pane_of) {
            let listed = listed && i == self.at_pane();
            if let (Some(Spot::Row(_, row)), true) = (over, listed && clicks == 1) {
                if b == Button::Left && m == Mods::default() && self.is_asked_again(row, at) {
                    self.held.what = Hold::Name;
                    return;
                }
            }
            self.tabs[self.tab].pane = i;
            if self.part != Part::Filter || !matches!(over, Some(Spot::Filter(_))) {
                self.part = Part::List
            }
        }
        match b {
            Button::Left => self.left(over, at, clicks, m),
            Button::Right => {
                if let Some(Spot::Row(_, row) | Spot::Beside(_, row)) = over {
                    let chosen = |f: &crate::Folder| f.entry(row).is_some_and(|e| f.chosen.has(e));
                    if !self.pane().folder.as_ref().is_some_and(chosen) {
                        self.press_row(row, Mods::default())
                    }
                    self.held.what = Hold::Right
                } else if let Some(Spot::Group(i, of) | Spot::FoldGroup(i, of)) = over {
                    // The menu is for the files of the group, and for others
                    // that are chosen with them.
                    if !self.pane().folder.as_ref().is_some_and(|f| f.is_whole(of)) {
                        self.press_group(i, of, Mods::default())
                    }
                } else if let Some(Spot::Cell(i, k)) = over {
                    self.choose_cell(i, k)
                } else if let Some(Spot::Blank(_)) = over {
                    self.clear_choice()
                } else if let Some(s @ (Spot::Back | Spot::Forward | Spot::Column(..))) = over {
                    self.held.what = Hold::Spot(s)
                }
            }
            Button::Middle => {
                if let Some(s) = over {
                    self.held.what = Hold::Spot(s)
                }
            }
            Button::Back => self.turn_back(false),
            Button::Forward => self.turn_back(true),
        }
    }
    fn clear_choice(&mut self) {
        let pane = self.pane_mut();
        pane.slide = None;
        if let Some(f) = &mut pane.folder {
            f.chosen.clear()
        }
        if let Some(page) = &mut pane.page {
            page.on = None
        }
    }
    fn left(&mut self, over: Option<Spot>, at: (f32, f32), clicks: u8, m: Mods) {
        let Some(spot) = over else { return };
        self.held.what = match spot {
            Spot::Row(..) | Spot::Beside(..) if clicks > 1 && !m.ctrl && !m.shift => {
                return self.open_chosen(false)
            }
            Spot::Row(_, row) => {
                let f = self.pane().folder.as_ref();
                let many = f.is_some_and(|f| {
                    f.chosen.count() > 1 && f.entry(row).is_some_and(|e| f.chosen.has(e))
                });
                if many && !m.ctrl && !m.shift {
                    Hold::File(row, true)
                } else {
                    self.press_row(row, m);
                    let f = self.pane().folder.as_ref();
                    let on = f.is_some_and(|f| f.entry(row).is_some_and(|e| f.chosen.has(e)));
                    // Ctrl takes one out again, and nothing hangs on that.
                    if on {
                        Hold::File(row, false)
                    } else {
                        Hold::Nothing
                    }
                }
            }
            // Ctrl opens it in a tab, as it does at the side.
            Spot::Cell(i, k) if clicks > 1 || m.ctrl => return self.open_cell(i, k, m.ctrl),
            Spot::Cell(i, k) => return self.choose_cell(i, k),
            Spot::Beside(i, _) | Spot::Blank(i) => {
                let Some(f) = &self.pane().folder else {
                    return self.clear_choice();
                };
                let list = self.layout.panes[i].list;
                let hold = Hold::Band {
                    pane: i,
                    before: f.chosen.clone(),
                    how: match (m.ctrl, m.shift) {
                        (true, _) => Band::Toggle,
                        (_, true) => Band::Add,
                        _ => Band::Alone,
                    },
                    from: (at.0 - list.x, (at.1 - list.y) as f64 + f.top),
                };
                match spot {
                    Spot::Beside(_, row) => self.press_row(row, m),
                    _ if !m.ctrl && !m.shift => self.clear_choice(),
                    _ => {}
                }
                hold
            }
            Spot::Group(i, of) if clicks > 1 => return self.turn_group(i, of),
            Spot::Group(i, of) => return self.press_group(i, of, m),
            Spot::Thumb(i) => Hold::Thumb {
                pane: i,
                grip: at.1 - self.layout.panes[i].thumb.map_or(0., |t| t.y),
            },
            Spot::Track(i, down) => {
                // A page, less one line to hold on to.
                let room = self.room(i);
                let line = self.grid(i).high.min(room.high / 2.);
                let page = (room.high - line) as f64 * if down { 1. } else { -1. };
                let whole = self.motion;
                self.panes_mut()[i].wheel(page, whole, room);
                Hold::Nothing
            }
            Spot::Edge(i, by) if clicks > 1 => return self.fit(i, by),
            Spot::Edge(i, by) => {
                let columns = &self.layout.panes[i].columns;
                let place = |by| columns.iter().position(|c| c.0 == by);
                Hold::Edge {
                    pane: i,
                    by,
                    width: columns.iter().find(|c| c.0 == by).map_or(0., |c| c.2),
                    after: place(by) > place(By::Name),
                }
            }
            Spot::Column(i, by) => Hold::Column(i, by),
            Spot::Tab(i) => {
                self.choose_tab(i);
                Hold::Tab(i)
            }
            Spot::Path(i) => match &mut self.address {
                Some(a) if a.pane == i => {
                    self.mark_text(Well::Path, at.0, m.shift, clicks);
                    Hold::Text(Well::Path)
                }
                _ => Hold::Spot(spot),
            },
            Spot::Filter(_) => {
                self.part = Part::Filter;
                self.mark_text(Well::Filter, at.0, m.shift, clicks);
                Hold::Text(Well::Filter)
            }
            Spot::Naming => {
                self.mark_text(Well::Name, at.0, m.shift, clicks);
                Hold::Text(Well::Name)
            }
            Spot::Batch(what @ batch::Press::Field(i)) => {
                self.press_batch(what);
                self.mark_text(Well::Batch(i), at.0, m.shift, clicks);
                Hold::Text(Well::Batch(i))
            }
            Spot::Batch(batch::Press::Thumb) => {
                let thumb = self.layout.batch.as_ref().and_then(|l| l.thumb);
                Hold::Names(at.1 - thumb.map_or(0., |t| t.y))
            }
            Spot::Batch(what @ batch::Press::Track(_)) => return self.press_batch(what),
            Spot::Batch(batch::Press::Sheet) => return,
            Spot::Ledger(ledger::Press::Thumb) => {
                let thumb = self.layout.ledger.as_ref().and_then(|l| l.thumb);
                Hold::Asked(at.1 - thumb.map_or(0., |t| t.y))
            }
            Spot::Ledger(what @ (ledger::Press::Track(_) | ledger::Press::Row(_))) => {
                return self.press_ledger(what)
            }
            Spot::Ledger(ledger::Press::Sheet) => return,
            Spot::Middle if clicks > 1 => {
                self.tabs[self.tab].share = 0.5;
                return;
            }
            Spot::Middle => Hold::Middle,
            Spot::PreviewEdge if clicks > 1 => return self.beside_as_first(),
            Spot::PreviewEdge => Hold::Beside,
            Spot::Look(_) => return,
            Spot::LookAt(_, Press::Member(_) | Press::Out) if clicks > 1 => return,
            Spot::LookAt(over, Press::Thumb) => {
                let thumb = self.view(over).and_then(|v| v.thumb());
                Hold::Look(over, at.1 - thumb.map_or(0., |t| t.y))
            }
            Spot::LookAt(over, what @ Press::Track(_)) => {
                if let Some(view) = self.view_mut(over) {
                    view.press(what)
                }
                return;
            }
            spot => Hold::Spot(spot),
        }
    }
    pub fn moved(&mut self, at: (f32, f32), m: Mods) {
        self.points |= self.pointer != Some(at);
        self.pointer = Some(at);
        self.over = self.spot(at);
        let from = self.held.from;
        if (at.0 - from.0).abs().max((at.1 - from.1).abs()) > SHAKE {
            self.held.moved = true
        }
        if !self.held.moved {
            return;
        }
        match self.held.what {
            Hold::File(..) | Hold::Name => self.drag_out(false),
            Hold::Right => self.drag_out(true),
            Hold::Band { .. } => self.draw_band(),
            Hold::Thumb { pane, grip } => {
                let room = self.room(pane);
                let l = &self.layout.panes[pane];
                let way = l.list.h - 8. - l.thumb.map_or(0., |t| t.h);
                let part = ((at.1 - grip - l.list.y - 4.) / way.max(1.)).clamp(0., 1.);
                let p = &mut self.panes_mut()[pane];
                let most = p.most(room);
                p.scroll_to((part as f64 * most).round(), room)
            }
            Hold::Edge {
                pane,
                by,
                width,
                after,
            } => {
                let by_much = (at.0 - from.0) * if after { -1. } else { 1. };
                if let Some(c) = self.panes_mut()[pane].columns.get_mut(by) {
                    c.width = (width + by_much).clamp(WIDTHS.0, WIDTHS.1)
                }
            }
            Hold::Tab(i) => self.drag_tab(i, at),
            Hold::Text(well) => self.mark_text(well, at.0, true, 1),
            Hold::Names(grip) => self.batch_thumb_to(at.1 - grip),
            Hold::Asked(grip) => self.ledger_thumb_to(at.1 - grip),
            Hold::Middle => {
                let (left, right) = (self.layout.side.right(), self.size.0);
                let share = (at.0 - left) / (right - left).max(1.);
                self.tabs[self.tab].share = share.clamp(0.25, 0.75)
            }
            Hold::Beside => self.pull_beside(at.0),
            Hold::Look(over, grip) => {
                if let Some(view) = self.view_mut(over) {
                    view.thumb_to(at.1 - grip)
                }
            }
            _ => {}
        }
        let _ = m;
    }
    /// The chosen files leave with the pointer. From here on Windows has it,
    /// until they are let go.
    fn drag_out(&mut self, right: bool) {
        self.held = Held::default();
        // What lies in the bin comes out of it by its menu alone.
        if let Some(On::Files(picked)) = self.picked() {
            self.want(Want::Drag(picked, right))
        }
    }
    /// Choose what the rectangle touches, again and again while it changes.
    fn draw_band(&mut self) {
        let Some(at) = self.pointer else { return };
        let held = std::mem::take(&mut self.held);
        if let Hold::Band {
            pane,
            before,
            how,
            from,
        } = &held.what
        {
            let (list, g) = (self.layout.panes[*pane].list, self.grid(*pane));
            let p = &mut self.panes_mut()[*pane];
            p.slide = None;
            if let Some(f) = &mut p.folder {
                let x = at.0 - list.x;
                let y = (at.1.clamp(list.y, list.foot()) - list.y) as f64 + f.top;
                let across = (from.0.min(x), from.0.max(x));
                let down = (from.1.min(y).max(0.), from.1.max(y).max(0.));
                let rows = f.touched(&g, across, down);
                f.band(before, rows.into_iter().flatten(), *how);
                f.band_from(f.near(&g, *from))
            }
        }
        self.held = held
    }
    fn drag_tab(&mut self, tab: usize, (x, y): (f32, f32)) {
        if y > TITLE + OUT || y < -OUT {
            return;
        }
        let first = self.layout.first_tab;
        let wide = self
            .control(Spot::Tab(first))
            .map_or(1., |c| c.at.w + 2.)
            .max(1.);
        let to = first + ((x - 8.) / wide).max(0.) as usize;
        let to = to.min(self.tabs.len() - 1);
        if to != tab {
            let moved = self.tabs.remove(tab);
            self.tabs.insert(to, moved);
            self.tab = to;
            self.held.what = Hold::Tab(to)
        }
    }
    pub fn up(&mut self, b: Button, at: (f32, f32), m: Mods) {
        self.pointer = Some(at);
        self.over = self.spot(at);
        let held = std::mem::take(&mut self.held);
        let same = |s: Spot| self.over == Some(s);
        match (b, held.what) {
            (Button::Left, Hold::Spot(s)) if same(s) => self.press(s, m),
            (Button::Middle, Hold::Spot(s)) if same(s) => self.open_behind(s),
            (Button::Right, Hold::Spot(s)) if same(s) => self.list_of(s, at.0),
            (_, Hold::List) => {
                if let Some(Spot::Choice(i)) = self.over {
                    self.take_choice(i)
                }
            }
            (Button::Left, Hold::File(row, true)) if !held.moved => {
                let f = self.pane().folder.as_ref();
                let row = f.and_then(|f| f.row_with(held.file.as_deref()?, row));
                if let Some(row) = row {
                    self.press_row(row, Mods::default())
                }
            }
            (Button::Left, Hold::Name) if !held.moved => {
                // From the press on, as Windows measures a double click.
                self.slow = held.file.map(|f| (f, held.since + self.double))
            }
            (Button::Left, Hold::Column(i, by)) if !held.moved => self.sort(i, by),
            (Button::Left, Hold::Column(i, by)) => {
                self.held = Held {
                    what: Hold::Column(i, by),
                    from: held.from,
                    moved: true,
                    since: held.since,
                    file: None,
                };
                let to = self.moving_column();
                self.held = Held::default();
                if let Some((_, by, to)) = to.filter(|(_, by, to)| by != to) {
                    self.move_column(i, by, to)
                }
            }
            (Button::Left, Hold::Edge { .. }) if held.moved => self.keep_view(),
            (Button::Left, Hold::Beside) if held.moved => self.want(Want::Keep),
            (Button::Left, Hold::Tab(i)) if held.moved && (at.1 > TITLE + OUT || at.1 < -OUT) => {
                if let Some(tab) = self.take_tab(i) {
                    self.want(Want::Window(Whole::Out(Box::new(tab), at.0, at.1)))
                }
            }
            (Button::Right, _) => self.ask_menu(self.over, at, m),
            _ => {}
        }
    }
    /// Something was pressed, by the pointer or by the keyboard.
    pub(crate) fn press(&mut self, spot: Spot, m: Mods) {
        if let Spot::Batch(what) = spot {
            return self.press_batch(what);
        }
        if let Spot::Ledger(what) = spot {
            return self.press_ledger(what);
        }
        self.leave_name();
        self.close_batch();
        match spot {
            Spot::Tab(i) => self.choose_tab(i),
            Spot::CloseTab(i) => self.close_tab(i),
            Spot::NewTab => self.act(Deed::NewTab),
            Spot::Least => self.want(Want::Window(Whole::Least)),
            Spot::Most => self.want(Want::Window(Whole::Most)),
            Spot::Close => self.want(Want::Window(Whole::Close)),
            Spot::Back => self.act(Deed::Back),
            Spot::Forward => self.act(Deed::Forward),
            Spot::Up => self.act(Deed::Up),
            Spot::Path(_) => self.act(Deed::EditPath),
            Spot::Inside(i, k) => self.list_inside(i, k),
            Spot::ClearFilter(_) => self.clear_filter(),
            Spot::Filter(_) => self.begin_filter(),
            Spot::Below(i) => {
                self.tabs[self.tab].pane = i;
                self.act(Deed::Below)
            }
            Spot::Split => self.act(Deed::Split),
            Spot::Preview => self.act(Deed::Beside),
            Spot::ClosePeek => self.close_peek(),
            Spot::LookAt(over, what) => {
                if let Some(view) = self.view_mut(over) {
                    view.press(what);
                    if matches!(what, Press::Member(_) | Press::Out) {
                        self.part = Part::Look;
                    }
                }
            }
            Spot::View if self.by_keys => self.list_by_key(spot),
            Spot::View => self.list_of(spot, 0.),
            Spot::Fold => self.act(Deed::Side),
            Spot::Column(i, by) => self.sort(i, by),
            Spot::Step(i) => self.next_step(i),
            Spot::Group(i, of) => self.press_group(i, of, m),
            Spot::FoldGroup(i, of) => self.turn_group(i, of),
            Spot::Choice(i) => self.take_choice(i),
            Spot::Cell(i, k) => self.open_cell(i, k, m.ctrl),
            Spot::Eject(_) | Spot::Out(..) => self.eject(spot),
            Spot::Doing(step) => self.step_of(step, false),
            Spot::Also(step) => self.step_of(step, true),
            Spot::Crumb(..) | Spot::Pin(_) | Spot::Place(_) | Spot::Drive(_) => {
                if let Some(path) = self.leads_to(spot) {
                    if m.ctrl {
                        self.open_tab(&path, true)
                    } else {
                        self.show(&path, vec![])
                    }
                }
            }
            _ => {}
        }
    }
    /// The folder a spot leads to.
    pub fn leads_to(&self, spot: Spot) -> Option<std::path::PathBuf> {
        match spot {
            Spot::Crumb(i, k) => Some(self.layout.panes.get(i)?.crumbs.get(k)?.path.clone()),
            Spot::Pin(i) => Some(self.shared.borrow().pins.get(i)?.path.clone()),
            Spot::Place(i) => Some(Place::ALL.get(i)?.path()),
            Spot::Drive(i) => Some(self.shared.borrow().drives.get(i)?.root.clone()),
            Spot::Cell(i, k) => {
                let cell = self.cell_at(i, k)?;
                let shared = self.shared.borrow();
                let folder = cell.used(&shared).is_none_or(|u| u.folder);
                folder.then(|| cell.path.clone())
            }
            Spot::Row(i, row) | Spot::Beside(i, row) => {
                let f = self.panes().get(i)?.folder.as_ref()?;
                if f.is_bin() {
                    return None;
                }
                let entry = f.entry(row)?;
                f.list.is(entry as usize, FOLDER).then(|| f.path_of(entry))
            }
            Spot::Choice(i) => match self.address.as_ref()?.choices.get(i)? {
                Choice::Visit { path, .. } => Some(path.clone()),
                _ => None,
            },
            _ => None,
        }
    }
    fn open_behind(&mut self, spot: Spot) {
        if let Spot::Tab(i) | Spot::CloseTab(i) = spot {
            return self.close_tab(i);
        }
        if let Some(path) = self.leads_to(spot) {
            self.leave_list();
            self.open_tab(&path, true)
        }
    }
    pub fn leave(&mut self) {
        self.pointer = None;
        self.over = None
    }
    /// The button was taken from it: another window came up, or Escape.
    pub fn let_loose(&mut self) {
        let held = std::mem::take(&mut self.held);
        if let (Hold::Band { pane, before, .. }, true) = (held.what, held.moved) {
            if let Some(f) = &mut self.panes_mut()[pane].folder {
                f.chosen = before
            }
        }
    }
    /// A turn of the wheel in notches, `lines` rows each.
    pub fn wheel(&mut self, turn: f32, lines: f32, m: Mods) {
        self.slow = None;
        self.acted();
        let far = f64::from((turn * lines * 24. * self.scale).round() / self.scale);
        let whole = self.motion && turn.abs() >= 0.99;
        if self.wheel_view(far, whole)
            || self.wheel_batch(far, whole)
            || self.wheel_ledger(far, whole)
        {
            return;
        }
        // Over the places at the side it is theirs, where they need it.
        let side = self.pointer.is_some_and(|at| self.layout.side.has(at));
        if side && self.layout.side_thumb.is_some() && !m.ctrl {
            self.by_keys = false;
            self.side_top = (self.side_top + far as f32).max(0.);
            return;
        }
        let over = self.pointer.and_then(|at| {
            let mut panes = self.layout.panes.iter();
            panes.position(|p| p.sheet.has(at))
        });
        let i = over.unwrap_or(self.at_pane());
        if i >= self.panes().len() {
            return;
        }
        // The path box shows what is under it, so its list goes.
        self.leave_address();
        if m.ctrl {
            // Two fingers on a touchpad turn it by parts of a notch.
            self.zoom = if self.zoom * turn < 0. { 0. } else { self.zoom } + turn;
            if self.zoom.abs() < 0.99 {
                return;
            }
            self.zoom = 0.;
            return self.act(if turn < 0. {
                Deed::Looser
            } else {
                Deed::Denser
            });
        }
        let room = self.room(i);
        let by = turn * lines * self.line(i);
        // Following a pixel at a time keeps letters sharp.
        let by = if whole {
            by
        } else {
            (by * self.scale).round() / self.scale
        };
        self.panes_mut()[i].wheel(by as f64, whole, room);
        if matches!(self.held.what, Hold::Band { .. }) && self.held.moved {
            self.draw_band()
        }
    }
    /// How far a line of the wheel goes: a row, or a third of a picture with
    /// its name, so that a notch goes on by one of them.
    fn line(&self, pane: usize) -> f32 {
        let pictures = self.panes()[pane].shape != Shape::Details;
        self.grid(pane).high / if pictures { 3. } else { 1. }
    }
    /// How many of those are in sight.
    pub fn lines_in_sight(&self) -> f32 {
        let i = self.at_pane();
        self.room(i).high / self.line(i)
    }
    /// Move what is on its way for the next picture. True while there is
    /// more to come.
    pub fn step(&mut self, dt: f64) -> bool {
        let (now, px) = (self.now, 1. / self.scale as f64);
        let (mut more, mut wants) = (false, vec![]);
        for pane in self.panes_mut() {
            wants.extend(pane.step_below(now));
            more |= pane.step(now, dt, px)
        }
        self.wants.extend(wants);
        self.take_all_waiting();
        more |= self.step_views(dt) | self.step_batch(dt) | self.step_ledger(dt);
        more |= self.step_drag(dt);
        if let Some((file, _)) = self.slow.take_if(|s| s.1 - now < 1e-3) {
            // The folder may have been read again since. It was the one file
            // that was chosen, and is so still, or it is let be.
            let f = self.pane().folder.as_ref();
            let on = f.and_then(|f| match f.picked()[..] {
                [one] if f.path_of(one) == file => Some((one, f.rows.clone())),
                _ => None,
            });
            if let Some((entry, order)) = on {
                self.name(entry, order)
            }
        }
        // A wait may end a hair before its time.
        if self.lists_at().is_some_and(|t| t - now < 1e-3) {
            if let Some(arrow) = self.pressed() {
                self.held.what = Hold::List;
                self.list_of(arrow, 0.)
            }
        }
        more | self.pull(dt)
    }
    /// A rectangle held past an edge draws the rows along.
    fn pull(&mut self, dt: f64) -> bool {
        let (Hold::Band { pane, .. }, true, Some(at)) =
            (&self.held.what, self.held.moved, self.pointer)
        else {
            return false;
        };
        let pane = *pane;
        let list = self.layout.panes[pane].list;
        let past = (at.1 - list.foot()).max(0.) + (at.1 - list.y).min(0.);
        if past == 0. {
            return false;
        }
        let room = self.room(pane);
        let p = &mut self.panes_mut()[pane];
        let Some(top) = p.folder.as_ref().map(|f| f.top) else {
            return false;
        };
        p.scroll_to(top + past as f64 * 14. * dt, room);
        let moved = p.folder.as_ref().map(|f| f.top) != Some(top);
        self.draw_band();
        moved
    }
    /// When it has to be drawn again although nothing happens.
    pub fn wake_at(&self) -> Option<f64> {
        let at = self.panes().iter().filter_map(|p| p.wake_at(self.now));
        // Once it stands still, what passed by is asked for its picture.
        let pictures = self.panes().iter();
        let pictures = pictures.filter(|p| p.shape.picture(self.scale).is_some());
        let still = pictures.filter_map(|p| p.drift.wakes(self.now));
        let all = at.chain(still).chain(self.lists_at());
        let all = all
            .chain(self.slow.as_ref().map(|s| s.1))
            .chain(self.drag_wakes());
        all.chain(self.views_wake()).min_by(f64::total_cmp)
    }
}
pub(crate) fn pane_of(spot: Spot) -> Option<usize> {
    match spot {
        Spot::Path(i)
        | Spot::Filter(i)
        | Spot::ClearFilter(i)
        | Spot::Below(i)
        | Spot::Blank(i)
        | Spot::Group(i, _)
        | Spot::FoldGroup(i, _)
        | Spot::Thumb(i)
        | Spot::Track(i, _)
        | Spot::Step(i)
        | Spot::Crumb(i, _)
        | Spot::Inside(i, _)
        | Spot::Column(i, _)
        | Spot::Edge(i, _)
        | Spot::Cell(i, _)
        | Spot::Out(i, _)
        | Spot::Row(i, _)
        | Spot::Beside(i, _) => Some(i),
        _ => None,
    }
}
