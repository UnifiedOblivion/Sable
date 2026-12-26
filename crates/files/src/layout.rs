//! Where everything is. The pointer, the keyboard, a screen reader and the
//! drawing all go by the same list, so what is seen is what is pressed.
use crate::{path::Crumb, words, Cell, Files, Folder, Heading, Pane, Section, Shape, Tile};
use platform_win::listing::{By, Place};
use render::Renderer;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.foot()
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn foot(&self) -> f32 {
        self.y + self.h
    }
    /// The middle of its height, where a line of text is set.
    pub fn mid(&self) -> f32 {
        self.y + self.h / 2.
    }
    pub fn grown(&self, by: f32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + 2. * by, self.h + 2. * by)
    }
}
/// Something the pointer can be on. A pane is named by its place, left to
/// right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Tab(usize),
    CloseTab(usize),
    NewTab,
    Least,
    Most,
    Close,
    Back,
    Forward,
    Up,
    /// A part of the path, and the list of folders in it.
    Crumb(usize, usize),
    Inside(usize, usize),
    /// The rest of the path box.
    Path(usize),
    Filter(usize),
    ClearFilter(usize),
    /// How far the filter reaches: this folder, or those below it as well.
    Below(usize),
    /// The button with the ways to show a folder.
    View,
    Split,
    Pin(usize),
    /// By its number in [`Place::ALL`].
    Place(usize),
    Drive(usize),
    /// The button that takes this drive out.
    Eject(usize),
    Fold,
    /// One thing on the page of a pane, and the button that takes out the
    /// drive it is.
    Cell(usize, usize),
    Out(usize, usize),
    Column(usize, By),
    /// The line behind a column, to make it wider or narrower.
    Edge(usize, By),
    Row(usize, usize),
    /// The part of a row beside its name, and the space below all rows.
    Beside(usize, usize),
    Blank(usize),
    /// The heading of a group, by the group's number, and the mark on it that
    /// folds the group.
    Group(usize, usize),
    FoldGroup(usize, usize),
    Thumb(usize),
    /// Above or below the thumb.
    Track(usize, bool),
    /// The one next step a state offers.
    Step(usize),
    Choice(usize),
    /// The line between two panes.
    Middle,
    /// The button for the pane that shows what is in a file, and the line
    /// before that pane.
    Preview,
    PreviewEdge,
    /// The sheet over the list, or else that pane, and what can be pressed in
    /// it.
    Look(bool),
    LookAt(bool, crate::preview::Press),
    ClosePeek,
    /// The box a new name is written in.
    Naming,
    /// The sheet for the names of several files.
    Batch(crate::batch::Press),
    /// A button in the line about a job, or in that before it, and the sheet
    /// with what it asks or has to tell.
    Doing(crate::Step),
    Also(crate::Step),
    Ledger(crate::ledger::Press),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub spot: Spot,
    pub at: Rect,
    /// What a screen reader calls it.
    pub name: String,
}
#[derive(Clone, Debug, Default)]
pub struct PaneLayout {
    pub path: Rect,
    pub filter: Rect,
    /// The sheet with the header and the rows on it.
    pub sheet: Rect,
    pub header: Rect,
    pub list: Rect,
    pub columns: Vec<(By, f32, f32)>,
    pub crumbs: Vec<Crumb>,
    /// The first crumbs did not fit.
    pub cut: bool,
    pub thumb: Option<Rect>,
    pub rows: Range<usize>,
    /// Where the name of each row in sight ends.
    pub names: Vec<f32>,
    /// The same files in a grid.
    pub tiles: Vec<Tile>,
    /// The headings of the groups in sight.
    pub headings: Vec<Heading>,
    /// What is on a page, also what is out of sight, with the line over each
    /// section and how high all of it is.
    pub cells: Vec<Cell>,
    pub heads: Vec<(Section, Rect)>,
    pub high: f32,
}
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub side: Rect,
    /// How far down the places at the side begin, and the bar beside them
    /// where not all have room.
    pub side_top: f32,
    pub side_thumb: Option<Rect>,
    pub foot: Rect,
    pub panes: Vec<PaneLayout>,
    pub controls: Vec<Control>,
    /// Suggestions under the path box.
    pub choices: Option<Rect>,
    /// What is in a file: over the list, and in the pane at the right.
    pub peek: Option<Rect>,
    pub beside: Option<Rect>,
    /// The box with a new name, and what is said about that.
    pub naming: Option<Rect>,
    pub note: Option<Rect>,
    pub batch: Option<crate::batch::Places>,
    /// The line about a job, at the foot, and another one before it.
    pub doing: Option<crate::doing::Line>,
    pub also: Option<crate::doing::Line>,
    pub ledger: Option<crate::ledger::Places>,
    /// The first tab that has room.
    pub first_tab: usize,
    /// Where the tabs end, and the window's own buttons begin.
    pub tabs: f32,
    pub captions: f32,
}
pub const TITLE: f32 = 36.;
pub const BAR: f32 = 40.;
pub const HEAD: f32 = 28.;
pub const FOOT: f32 = 24.;
pub const SIDE: f32 = 200.;
pub const FOLDED: f32 = 48.;
/// A window narrower than this shows only the icons at its side.
const NARROW: f32 = 720.;
pub const CAPTION: f32 = 46.;
/// Around the sheets.
pub const GAP: f32 = 8.;
/// From the edge of a sheet to what is on it.
pub const INSET: f32 = 12.;
/// Room for the scroll bar.
pub const BAR_ROOM: f32 = 14.;
pub const PLACE: f32 = 28.;
pub const DRIVE: f32 = 40.;
pub const CHOICE: f32 = 32.;
/// Between two parts of a list, with a line in it.
pub const PART: f32 = 9.;
pub const TEXT: f32 = 13.;
/// What is said beside it.
pub const SMALL: f32 = 11.5;
/// Between a button of the bar and the next.
const TOOL: f32 = 32.;
/// The least a name is shown in before another column gives way to it.
const NAME: f32 = 240.;

impl Files {
    /// The side bar is down to its icons, by choice or for want of room.
    pub fn is_folded(&self) -> bool {
        self.folded || self.size.0 < NARROW
    }
    /// Put everything in its place. Called before each picture, so events
    /// meet what was last seen.
    pub fn lay(&mut self) {
        let r = &*self.renderer.clone();
        let (w, h) = self.size;
        let side = if self.is_folded() { FOLDED } else { SIDE };
        let mut l = Layout {
            side: Rect::new(0., TITLE + BAR, side, h - TITLE - BAR - FOOT),
            foot: Rect::new(0., h - FOOT, w, FOOT),
            ..Default::default()
        };
        self.lay_title(&mut l);
        self.lay_bar(&mut l, r);
        self.next_day();
        let now = self.now;
        for (i, p) in l.panes.iter().enumerate() {
            let room = self.room_in(p.list);
            self.panes_mut()[i].refit(room, now)
        }
        self.lay_side(&mut l);
        self.side_top = l.side_top;
        for i in 0..l.panes.len() {
            self.lay_sheet(&mut l, i, r)
        }
        self.lay_doing(&mut l);
        self.lay_name(&mut l);
        self.lay_views(&mut l);
        self.lay_batch(&mut l);
        self.lay_ledger(&mut l);
        self.lay_choices(&mut l);
        self.layout = l;
        self.tidy_pictures();
        self.settle_pages();
        self.show_carets();
        // What the pointer is over changes when things move under it.
        self.over = self.pointer.and_then(|p| self.spot(p));
        if self.is_dragged_over() {
            self.aim()
        }
    }
    fn lay_title(&self, l: &mut Layout) {
        let w = self.size.0;
        l.captions = w - 3. * CAPTION;
        let n = self.tabs.len() as f32;
        // Some of the title bar is always left to move the window by.
        let room = l.captions - GAP - 32. - 48.;
        let wide = (room / n).clamp(36., 208.);
        let mut x = GAP;
        // Where not even their icons fit, those around the open one stay.
        let fit = ((room / wide) as usize).clamp(1, self.tabs.len());
        l.first_tab = (self.tab + 1).saturating_sub(fit).max(
            self.layout
                .first_tab
                .min(self.tab)
                .min(self.tabs.len() - fit),
        );
        for i in l.first_tab..l.first_tab + fit {
            let at = Rect::new(x, 4., wide - 2., 28.);
            l.add(Spot::Tab(i), at, self.title(i));
            // Too narrow for both, the tab itself matters more.
            if wide > 72. {
                let close = Rect::new(at.right() - 24., 8., 20., 20.);
                l.add(Spot::CloseTab(i), close, words::CLOSE_TAB)
            }
            x += wide
        }
        l.add(Spot::NewTab, Rect::new(x, 4., 28., 28.), words::NEW_TAB);
        l.tabs = x + 28.;
        let most = if self.maximized {
            words::RESTORE
        } else {
            words::MAXIMIZE
        };
        for (i, (spot, name)) in [
            (Spot::Least, words::MINIMIZE),
            (Spot::Most, most),
            (Spot::Close, words::CLOSE),
        ]
        .into_iter()
        .enumerate()
        {
            let x = l.captions + i as f32 * CAPTION;
            l.add(spot, Rect::new(x, 0., CAPTION, TITLE), name)
        }
    }
    fn lay_bar(&self, l: &mut Layout, r: &Renderer) {
        let (w, h) = self.size;
        let y = TITLE + 6.;
        for (i, (spot, name)) in [
            (Spot::Back, words::BACK),
            (Spot::Forward, words::FORWARD),
            (Spot::Up, words::UP),
        ]
        .into_iter()
        .enumerate()
        {
            l.add(spot, Rect::new(GAP + i as f32 * 32., y, 30., 28.), name)
        }
        let (left, right) = (l.side.right(), w - GAP);
        let panes = self.panes();
        let high = (h - TITLE - BAR - FOOT).max(HEAD);
        let beside = self.width_beside(right - left);
        // The files end before the pane that shows what is in one. The bar
        // over them goes on to the end of the window.
        let foot = right - beside.map_or(0., |w| w + GAP);
        if let Some(wide) = beside {
            l.beside = Some(Rect::new(right - wide, TITLE + BAR, wide, high));
            let line = Rect::new(foot, TITLE + BAR, GAP, high);
            l.add(Spot::PreviewEdge, line, "")
        }
        let mut x = left;
        for (i, pane) in panes.iter().enumerate() {
            let last = i + 1 == panes.len();
            let end = if last {
                foot
            } else {
                left + ((foot - left - GAP) * self.tabs[self.tab].share).round()
            };
            let sheet = Rect::new(x, TITLE + BAR, end - x, high);
            let from = x.max(GAP + 3. * 32. + 8.);
            let tools = if last { right - 3. * TOOL } else { end };
            let short = tools - from < 356.;
            let open = !pane.filter.text.is_empty()
                || pane.is_below()
                || i == self.at_pane() && self.part == crate::Part::Filter;
            // How far the filter reaches. Where there is room it is a word.
            let below = self.looks_further(i).filter(|_| open).map(|_| {
                let wide = |word| r.line_width(word, SMALL, 0) + 14.;
                let word = wide(words::THIS_FOLDER).max(wide(words::AND_BELOW));
                if tools - from < 440. {
                    22.
                } else {
                    word
                }
            });
            // At rest it is as wide as its word, and opens to be written in.
            let wide = match (short, open) {
                (true, false) => 30.,
                (true, true) => 132.,
                (_, true) => 180.,
                _ => 28. + r.line_width(words::FILTER, TEXT, 0) + 10.,
            };
            let wide = wide + below.map_or(0., |b| b + 2.);
            let filter = Rect::new(tools - wide - 2., y, wide, 28.);
            let path = Rect::new(from, y, (filter.x - 4. - from).max(0.), 28.);
            // Without columns the files have all of the sheet.
            let rows = pane.page.is_none() && pane.shape == Shape::Details;
            let head = if rows { HEAD } else { 0. };
            let mut p = PaneLayout {
                path,
                filter,
                sheet,
                header: Rect { h: head, ..sheet },
                list: Rect::new(sheet.x, sheet.y + head, sheet.w, high - head),
                ..Default::default()
            };
            self.lay_crumbs(l, &mut p, i, r);
            l.add(Spot::Filter(i), filter, words::FILTER);
            let mut free = filter.right() - 4.;
            if !pane.filter.text.is_empty() {
                free -= 20.;
                let at = Rect::new(free, y + 4., 20., 20.);
                l.add(Spot::ClearFilter(i), at, words::CLEAR_FILTER);
                free -= 2.
            }
            if let Some(wide) = below {
                let at = Rect::new(free - wide, y + 4., wide, 20.);
                l.add(Spot::Below(i), at, words::BELOW)
            }
            l.panes.push(p);
            x = end + GAP
        }
        let split = if panes.len() > 1 {
            l.add(
                Spot::Middle,
                Rect::new(l.panes[0].sheet.right(), TITLE + BAR, GAP, high),
                "",
            );
            words::JOIN
        } else {
            words::SPLIT
        };
        for (i, (spot, name)) in [
            (Spot::Preview, words::PREVIEW),
            (Spot::Split, split),
            (Spot::View, words::VIEW),
        ]
        .into_iter()
        .enumerate()
        {
            let x = right - 30. - i as f32 * TOOL;
            l.add(spot, Rect::new(x, y, 30., 28.), name)
        }
    }
    fn lay_crumbs(&self, l: &mut Layout, p: &mut PaneLayout, i: usize, r: &Renderer) {
        let path = self.panes()[i].shown_path(self.now);
        let written = self
            .address
            .as_ref()
            .is_some_and(|a| a.pane == i && a.under.is_none());
        l.add(Spot::Path(i), p.path, words::PATH);
        if written {
            return;
        }
        let mut crumbs = self.crumbs(path);
        let wide = |c: &Crumb| r.line_width(&c.name, TEXT, 0) + 12.;
        const BETWEEN: f32 = 14.;
        // The last ones are where a person is. The first give way.
        let room = p.path.w - 24.;
        let mut used = 0.;
        let mut from = crumbs.len();
        while from > 0 {
            let next = wide(&crumbs[from - 1]) + BETWEEN;
            if used + next > room && from < crumbs.len() {
                break;
            }
            used += next;
            from -= 1
        }
        p.cut = from > 0;
        crumbs.drain(..from);
        let mut x = p.path.x + INSET - 6. + if p.cut { 16. } else { 0. };
        let end = p.path.right();
        for (k, c) in crumbs.iter_mut().enumerate() {
            c.at = Rect::new(x, p.path.y + 2., wide(c).min(end - x), 24.);
            l.add(Spot::Crumb(i, k), c.at, c.name.clone());
            x = c.at.right();
            // No folder is reached through the bin.
            let ends = Place::of(&c.path) == Some(Place::Bin);
            if x + BETWEEN <= end && !ends {
                let at = Rect::new(x, p.path.y + 2., BETWEEN, 24.);
                l.add(Spot::Inside(i, k), at, words::inside(&c.name));
                x += BETWEEN
            }
        }
        p.crumbs = crumbs
    }
    fn lay_side(&self, l: &mut Layout) {
        let shared = self.shared.borrow();
        // What the keyboard is on is kept in sight.
        let by_keys = self.by_keys && self.part == crate::Part::Side;
        let follow = by_keys.then(|| self.stop_at()).flatten();
        let folded = self.is_folded();
        let (x, w) = (GAP, l.side.w - GAP - 4.);
        // Each with where what belongs to it begins, where it stands itself
        // and how high it is, were there room for all of them.
        let mut all: Vec<(Spot, String, [f32; 3])> = vec![];
        let mut y = 0.;
        let mut group = |high: f32, found: Vec<(Spot, String)>| {
            if found.is_empty() {
                return;
            }
            let mut from = y;
            if y > 0. {
                y += if folded { 8. } else { 4. }
            }
            y += if folded { 0. } else { HEAD };
            for (spot, name) in found {
                all.push((spot, name, [from, y, high]));
                y += high;
                from = y
            }
        };
        let pins = shared.pins.iter().enumerate();
        let pins = pins.map(|(i, p)| (Spot::Pin(i), shared.name_of(&p.path)));
        group(PLACE, pins.collect());
        let places = Place::ALL.into_iter().enumerate();
        let places = places.map(|(i, p)| (Spot::Place(i), shared.place(p).to_owned()));
        group(PLACE, places.collect());
        let drives = shared.drives.iter().enumerate();
        let named = drives.map(|(i, d)| (Spot::Drive(i), words::drive(&d.label, d.letter)));
        group(if folded { PLACE } else { DRIVE }, named.collect());
        let most = (y - l.side.h).max(0.);
        let mut top = self.side_top.min(most);
        let on = all.iter().find(|p| Some(p.0) == follow);
        if let Some((.., [from, at, high])) = on {
            top = top.max(at + high - l.side.h).min(*from)
        }
        top = (top * self.scale).round() / self.scale;
        l.side_top = top;
        l.side_thumb = thumb(l.side, top.into(), most.into());
        for (spot, name, [_, y, high]) in all {
            let at = Rect::new(x, l.side.y + y - top, w, high);
            // One that has no room is still there for the keyboard, which
            // brings it into sight, and for whoever hears the window.
            let seen = at.y >= l.side.y - 0.5 && at.foot() <= l.side.foot() + 0.5;
            let hidden = Rect {
                y: at.y.clamp(l.side.y, l.side.foot()),
                h: 0.,
                ..at
            };
            l.add(spot, if seen { at } else { hidden }, name)
        }
        for (i, d) in shared.drives.iter().enumerate() {
            let line = l.controls.iter().find(|c| c.spot == Spot::Drive(i));
            let line = line.map(|c| c.at).filter(|at| at.h > 0.);
            if let Some(at) = line.filter(|_| d.comes_out && !folded) {
                let at = Rect::new(at.right() - 30., at.mid() - 13., 26., 26.);
                l.add(
                    Spot::Eject(i),
                    at,
                    words::eject(&words::drive(&d.label, d.letter)),
                )
            }
        }
        l.add(
            Spot::Fold,
            Rect::new(GAP + 1., l.foot.y - 2., 30., 22.),
            words::SIDE,
        )
    }
    fn lay_sheet(&self, l: &mut Layout, i: usize, r: &Renderer) {
        let pane = &self.panes()[i];
        if pane.page.is_some() && !pane.is_slow(self.now) {
            return self.lay_page(l, i, r);
        }
        let p = &mut l.panes[i];
        // A folder that takes long is waited for on the page before it.
        if p.header.h > 0. {
            p.columns = columns(pane, p.sheet)
        }
        let bin = Place::of(pane.shown_path(self.now)) == Some(Place::Bin);
        let mut found = vec![];
        for (by, x, w) in &p.columns {
            let at = Rect::new(*x, p.header.y, *w, HEAD);
            let name = words::column(*by, bin).to_owned();
            found.push((Spot::Column(i, *by), at, name))
        }
        for (k, (by, x, w)) in p.columns.iter().enumerate() {
            // The name has what is left. The line before a column moves it.
            let edge = p.columns.get(k + 1).map(|next| {
                let left = p.columns[..=k].iter().any(|c| c.0 == By::Name);
                (if left { next.0 } else { *by }, x + w)
            });
            if let Some((by, x)) = edge {
                let at = Rect::new(x - 4., p.header.y, 8., HEAD);
                found.push((Spot::Edge(i, by), at, String::new()))
            }
        }
        let g = pane.grid(self.room_in(p.list));
        match pane.folder.as_ref().filter(|_| !pane.is_slow(self.now)) {
            Some(f) if !f.is_empty() => {
                p.rows = f.seen(&g, p.list.h);
                let seen = p.rows.clone();
                if let Some((_, x, w)) = p.columns.iter().find(|c| c.0 == By::Name) {
                    let from = x + INSET - 8. + g.size + 8.;
                    let room = x + w - 8. - from;
                    let end = |i: usize| {
                        let name = f.title(f.rows[i]);
                        from + r.line_width(&name, TEXT, 0).min(room)
                    };
                    p.names = seen.map(end).collect()
                } else {
                    let tile = |i| Tile::of(f, i, &g, p.list, r);
                    p.tiles = seen.map(tile).collect()
                }
                p.thumb = thumb(p.list, f.top, f.most(&g, p.list.h))
            }
            _ => found.extend(self.lay_state(i, p.list, r)),
        }
        for (spot, at, name) in found {
            l.add(spot, at, name)
        }
        if self.state(i).is_none() {
            self.lay_groups(l, i)
        }
    }
    /// The next step of a pane that has nothing to show.
    pub(crate) fn lay_state(
        &self,
        i: usize,
        list: Rect,
        r: &Renderer,
    ) -> Option<(Spot, Rect, String)> {
        let state = self.state(i)?;
        let w = r.line_width(state.step, TEXT, 1) + 28.;
        let at = step_of(list, w, !state.more.is_empty());
        Some((Spot::Step(i), at, state.step.to_owned()))
    }
    fn lay_choices(&self, l: &mut Layout) {
        let Some(a) = &self.address else { return };
        let lines = a.choices.len() + usize::from(a.trouble.is_some());
        if lines == 0 {
            return;
        }
        let Some(p) = l.panes.get(a.pane) else { return };
        let at = match a.under {
            Some(under) => self.list_at(under, &a.choices),
            None => {
                let w = p.path.w.clamp(240., 520.).min(self.size.0 - p.path.x - GAP);
                Rect::new(p.path.x, p.path.foot() + 4., w, 0.)
            }
        };
        let parts = (0..a.choices.len()).filter(|i| a.begins_part(*i)).count();
        let more = parts as f32 * PART + 8.;
        let most = self.size.1 - at.y - GAP;
        // A list of what can be done here is there with all its lines, in the
        // lowest window as well.
        let high = match a.under {
            Some(_) => ((most - more) / lines as f32).floor().clamp(20., CHOICE),
            None => CHOICE,
        };
        let at = Rect {
            h: (lines as f32 * high + more).min(most),
            ..at
        };
        l.choices = Some(at);
        let mut y = at.y + 4. + if a.trouble.is_some() { CHOICE } else { 0. };
        for (i, c) in a.choices.iter().enumerate() {
            if a.begins_part(i) {
                y += PART
            }
            let row = Rect::new(at.x + 4., y, at.w - 8., high);
            y += high;
            if row.foot() <= at.foot() {
                l.add(Spot::Choice(i), row, self.choice_name(c))
            }
        }
    }
    /// What is under a point.
    pub fn spot(&self, at: (f32, f32)) -> Option<Spot> {
        let l = &self.layout;
        let controls = || l.controls.iter().rev().filter(|c| c.at.has(at));
        if l.choices.is_some_and(|c| c.has(at)) {
            return controls()
                .map(|c| c.spot)
                .find(|s| matches!(s, Spot::Choice(_)));
        }
        // What lies under the sheet over the list is not to be reached.
        if l.peek.is_some_and(|p| p.has(at)) {
            let own = |s: &Spot| matches!(s, Spot::Look(true) | Spot::LookAt(true, _));
            let mut all = controls().map(|c| c.spot);
            return all.find(|s| own(s) || *s == Spot::ClosePeek);
        }
        if l.batch.as_ref().is_some_and(|b| b.open && b.at.has(at)) {
            let mut all = controls().map(|c| c.spot);
            return all.find(|s| matches!(s, Spot::Batch(_)));
        }
        if l.ledger.as_ref().is_some_and(|b| b.open && b.at.has(at)) {
            let mut all = controls().map(|c| c.spot);
            return all.find(|s| matches!(s, Spot::Ledger(_)));
        }
        if let Some(c) = controls().next() {
            return Some(c.spot);
        }
        if l.beside.is_some_and(|p| p.has(at)) {
            return Some(Spot::Look(false));
        }
        let (i, p) = l.panes.iter().enumerate().find(|(_, p)| p.list.has(at))?;
        if let Some(t) = p.thumb.filter(|t| at.0 >= t.x - 4.) {
            return Some(if at.1 < t.y {
                Spot::Track(i, false)
            } else if at.1 >= t.foot() {
                Spot::Track(i, true)
            } else {
                Spot::Thumb(i)
            });
        }
        let f = self.panes().get(i)?.folder.as_ref();
        let inside = |f: &Folder| (at.0 - p.list.x, (at.1 - p.list.y) as f64 + f.top);
        let row = f.and_then(|f| f.at(&self.grid(i), inside(f)));
        let Some(row) = row.filter(|r| p.rows.contains(r)) else {
            return Some(Spot::Blank(i));
        };
        let k = row - p.rows.start;
        let on = match p.tiles.get(k) {
            Some(t) => t.picture.has(at) || t.words.grown(3.).has(at),
            None => {
                let from = p.columns.iter().find(|c| c.0 == By::Name)?.1;
                at.0 >= from && at.0 < p.names.get(k)? + 6.
            }
        };
        Some(if on {
            Spot::Row(i, row)
        } else {
            Spot::Beside(i, row)
        })
    }
    /// The place a file has in the window, whether it is in sight or not.
    pub fn place(&self, pane: usize, row: usize) -> Rect {
        self.place_in(pane, self.layout.panes[pane].list, row)
    }
    /// The same while the list is only about to have its place.
    pub(crate) fn place_in(&self, pane: usize, list: Rect, row: usize) -> Rect {
        let g = self.panes()[pane].grid(self.room_in(list));
        let Some(f) = &self.panes()[pane].folder else {
            return list;
        };
        let (x, y) = f.place(&g, row);
        let y = list.y + (y - f.top) as f32;
        Rect::new(list.x + x, y, g.wide, g.high)
    }
    /// The rectangle of a control that is in sight.
    pub fn control(&self, spot: Spot) -> Option<&Control> {
        self.layout.controls.iter().find(|c| c.spot == spot)
    }
}
impl Layout {
    pub(crate) fn add(&mut self, spot: Spot, at: Rect, name: impl Into<String>) {
        self.controls.push(Control {
            spot,
            at,
            name: name.into(),
        })
    }
}
/// The columns that have room, from left to right.
fn columns(pane: &Pane, sheet: Rect) -> Vec<(By, f32, f32)> {
    let room = sheet.w - 8. - BAR_ROOM;
    let mut on: Vec<_> = pane.columns.0.iter().filter(|c| c.on).copied().collect();
    let left = |on: &[crate::Column]| room - on.iter().map(|c| c.width).sum::<f32>();
    // Of a file in the bin it matters most where it was.
    let bin = on.iter().any(|c| c.by == By::From);
    let gives_way = if bin {
        [By::Kind, By::Size, By::Modified, By::From]
    } else {
        [By::Kind, By::Modified, By::Size, By::From]
    };
    for by in gives_way {
        if left(&on) < NAME {
            on.retain(|c| c.by != by)
        }
    }
    let name = left(&on).max(60.);
    let mut x = sheet.x + 8.;
    on.iter()
        .map(|c| {
            let w = if c.by == By::Name { name } else { c.width };
            x += w;
            (c.by, x - w, w)
        })
        .collect()
}
pub(crate) fn thumb(list: Rect, top: f64, most: f64) -> Option<Rect> {
    if most <= 0. {
        return None;
    }
    let (from, room) = (list.y + 4., list.h - 8.);
    let part = list.h as f64 / (list.h as f64 + most);
    let h = (room * part as f32).clamp(28., room.max(28.));
    let y = from + (room - h) * (top / most) as f32;
    Some(Rect::new(list.right() - 10., y, 6., h))
}
/// The button under the words of a state.
fn step_of(list: Rect, w: f32, more: bool) -> Rect {
    let y = list.y + state_y(list) + if more { 52. } else { 32. };
    Rect::new(list.x + (list.w - w) / 2., y, w, 30.)
}
/// How far down a list the title of a state is written.
pub fn state_y(list: Rect) -> f32 {
    (list.h * 0.38).max(92.).min((list.h - 90.).max(16.))
}
