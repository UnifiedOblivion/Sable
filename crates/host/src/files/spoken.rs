//! The window as a screen reader has it. What is in sight is a list of
//! elements, built from the same places the pointer goes by. A folder of a
//! hundred thousand is handed over as it is, and its rows out of sight are
//! found and read one at a time on the reader's own thread.
use super::*;
use crate::access::{self, Element, Long, Say, Sought, Tree, Verb, What};
use ::files::{
    batch::Press as Naming,
    ledger,
    preview::{Body, Press},
    Choice, Choices, Chosen, Deed, Folder, Reach, Section, Step,
};
use access::Part;
use platform_win::listing::{By, Listing, Sort, FOLDER, HIDDEN, LINK};
use std::{
    borrow::Cow,
    collections::HashMap,
    ops::Range,
    sync::{Arc, OnceLock},
};

/// Clients hear of what changed no more often than this.
const TELL: f64 = 0.1;

/// Numbers from here on are rows. The next bit is the pane.
const ROW: i32 = 1 << 30;
const PANE: i32 = 1 << 29;
const TABS: i32 = 1;
const BAR: i32 = 2;
const PLACES: i32 = 3;
const CHOICES: i32 = 4;
const STATUS: i32 = 5;
const HEADER: i32 = 6;
const LIST: i32 = 8;
const STATE: i32 = 10;
/// The preview beside the files and that over them, and the words of a text
/// in each.
const LOOK: i32 = 13;
const WORDS: i32 = 15;
/// The sheet for the names of several files, and the names on it.
const SHEET: i32 = 17;
pub(super) const NAMES: i32 = 18;
/// The line about a job and the one before it, the sheet with what it asks or
/// tells, and the files on that.
const JOB: i32 = 19;
const ALSO: i32 = 22;
const ASKS: i32 = 20;
const ASKED: i32 = 21;

/// The number of a control, for as long as the window lives.
fn number(spot: Spot) -> Option<i32> {
    let (kind, pane, i) = match spot {
        Spot::Tab(i) => (1, 0, i),
        Spot::CloseTab(i) => (2, 0, i),
        Spot::NewTab => (3, 0, 0),
        Spot::Least => (4, 0, 0),
        Spot::Most => (5, 0, 0),
        Spot::Close => (6, 0, 0),
        Spot::Back => (7, 0, 0),
        Spot::Forward => (8, 0, 0),
        Spot::Up => (9, 0, 0),
        Spot::Crumb(p, i) => (10, p, i),
        Spot::Inside(p, i) => (11, p, i),
        Spot::Path(p) => (12, p, 0),
        Spot::Filter(p) => (13, p, 0),
        Spot::ClearFilter(p) => (14, p, 0),
        Spot::Split => (15, 0, 0),
        Spot::Pin(i) => (16, 0, i),
        Spot::Drive(i) => (17, 0, i),
        Spot::Fold => (18, 0, 0),
        Spot::Column(p, by) => (19, p, by as usize),
        Spot::Step(p) => (20, p, 0),
        Spot::Choice(i) => (21, 0, i),
        Spot::Place(i) => (22, 0, i),
        Spot::Eject(i) => (23, 0, i),
        Spot::Cell(p, i) => (24, p, i),
        Spot::Out(p, i) => (25, p, i),
        Spot::View => (26, 0, 0),
        Spot::Preview => (27, 0, 0),
        Spot::ClosePeek => (28, 0, 0),
        Spot::LookAt(over, Press::Fetch) => (29, usize::from(over), 0),
        Spot::LookAt(over, Press::Out) => (50, usize::from(over), 0),
        Spot::LookAt(over, Press::Member(n)) => (51, usize::from(over), n as usize),
        Spot::Naming => (30, 0, 0),
        Spot::Batch(Naming::Field(i)) => (31, 0, i),
        Spot::Batch(Naming::Old) => (32, 0, 0),
        Spot::Batch(Naming::Number) => (33, 0, 0),
        Spot::Batch(Naming::Cancel) => (34, 0, 0),
        Spot::Batch(Naming::Rename) => (35, 0, 0),
        Spot::Group(p, of) => (GROUP, p, of),
        Spot::Doing(step) => (38, 0, step_number(step)),
        Spot::Also(step) => (38, 1, step_number(step)),
        Spot::Ledger(ledger::Press::Foot(i)) => (39, 0, i),
        Spot::Ledger(ledger::Press::Row(i)) => (40, 0, i),
        // As many kinds as a row has buttons.
        Spot::Ledger(ledger::Press::Act(row, k)) => (41 + k.min(7) as i32, 0, row),
        Spot::Below(p) => (49, p, 0),
        _ => return None,
    };
    Some(numbered(kind, pane, i))
}
fn step_number(step: Step) -> usize {
    match step {
        Step::Cancel => 0,
        Step::Turn => 1,
        Step::Decide => 2,
        Step::See => 3,
        Step::Again => 4,
        Step::Close => 5,
        Step::Other => 6,
        Step::More => 7,
        Step::Way => 8,
        Step::Holder(i) => 9 + i,
    }
}
fn numbered(kind: i32, pane: usize, i: usize) -> i32 {
    kind << 20 | (pane as i32 & 1) << 19 | (i as i32 & 0x7ffff)
}
/// One of the names on the sheet for many of them.
const NAME_LINE: i32 = 36;
/// The heading of a group.
const GROUP: i32 = 37;
/// The number of a file. The one its drive knows it by stays when others
/// come and go beside it. What a search has found goes by its place in that
/// search, for one file may lie in two folders. In the next search it has
/// another number, so whoever still has the old one means nothing, and never
/// another file.
fn row_number(list: &Listing, search: u64, entry: u32, pane: usize) -> i32 {
    let own = match list.id(entry as usize) {
        _ if list.is_search() => (search & 0xfff) << 17 | entry as u64,
        0 => entry as u64,
        id => id,
    };
    ROW | if pane > 0 { PANE } else { 0 } | (own & 0x1fff_ffff) as i32
}

/// One pane's files as they stood.
struct Rows {
    pane: usize,
    list: Arc<Listing>,
    /// Which search has found them.
    search: u64,
    /// The few that are called otherwise by now.
    given: HashMap<u32, String>,
    choices: Choices,
    rows: Arc<Vec<u32>>,
    chosen: Chosen,
    cut: Chosen,
    columns: Vec<By>,
    today: Moment,
    day_first: bool,
    whole_day: bool,
    /// What Windows calls the type of a folder.
    folder: String,
    px: u32,
    /// How many stand beside each other, for a grid.
    across: Option<usize>,
    /// The rows of each group, or all, and how many lines a grid has above
    /// them.
    runs: Vec<(Range<usize>, usize)>,
    /// The row of each number, made when one out of sight is asked for.
    places: OnceLock<HashMap<i32, u32>>,
}
impl Rows {
    fn of(files: &Files, pane: usize, f: &Folder) -> Self {
        let shared = files.shared.borrow();
        let (p, g) = (&files.panes()[pane], files.grid(pane));
        // What stands beside the names. A grid has no room for it, and
        // whoever hears it wants to know it all the same.
        let there = |by: By| match files.layout.panes.get(pane) {
            Some(l) if g.is_list() => l.columns.iter().any(|c| c.0 == by),
            _ => true,
        };
        let on = p.columns.0.iter().filter(|c| c.on && c.by != By::Name);
        let columns = on.map(|c| c.by).filter(|by| there(*by)).collect();
        let mut above = 0;
        let runs = f.runs().into_iter().map(|(from, to)| {
            let lines = (to - from).div_ceil(g.across);
            above += lines;
            (from..to, above - lines)
        });
        Self {
            pane,
            list: f.list.clone(),
            search: f.search,
            given: f.given(),
            choices: f.choices,
            rows: f.rows.clone(),
            chosen: f.chosen.clone(),
            cut: f.cut.clone(),
            columns,
            today: files.today,
            day_first: shared.day_first,
            whole_day: shared.whole_day,
            folder: shared.folder().into(),
            px: files.px_of(p.shape),
            across: (!g.is_list()).then_some(g.across),
            runs: runs.collect(),
            places: OnceLock::new(),
        }
    }
    fn name(&self, entry: u32) -> Cow<'_, str> {
        let given = self.given.get(&entry).map(|n| &**n);
        self.choices.title(&self.list, entry, given)
    }
    fn number(&self, entry: u32) -> i32 {
        row_number(&self.list, self.search, entry, self.pane)
    }
    fn row_of(&self, id: i32) -> Option<u32> {
        let all = self.places.get_or_init(|| {
            let mut all = HashMap::with_capacity(self.rows.len());
            for (row, i) in self.rows.iter().enumerate() {
                // Of two with one number the first counts, as everywhere.
                all.entry(self.number(*i)).or_insert(row as u32);
            }
            all
        });
        all.get(&id).copied()
    }
    /// What stands beside the name, and what only shows as a mark.
    fn more(&self, entry: u32) -> String {
        let i = entry as usize;
        let is = |what| self.list.is(i, what);
        let mut said: Vec<String> = vec![];
        // Before anything else: what is heard may not be what is there.
        if ::files::has_hidden_signs(&self.name(entry)) {
            let ending = self.list.extension(self.list.kind(i));
            let ending = if is(FOLDER) { "" } else { ending };
            said.push(words::hides_signs(ending))
        }
        // Several may have one name. The folder tells them apart.
        let way = self.list.way(i);
        if !way.is_empty() {
            said.push(words::found_in(&String::from_utf8_lossy(way)))
        }
        for by in &self.columns {
            let mut text = String::new();
            match by {
                By::Modified if self.list.time(i) > 0 => {
                    let m = Moment::of(self.list.time(i));
                    words::moment(m, self.today, self.day_first, self.whole_day, &mut text)
                }
                By::Size if !is(FOLDER) => words::size(self.list.size(i), &mut text),
                By::Kind if !is(FOLDER) => {
                    let ending = self.list.extension(self.list.kind(i));
                    if let Some(kind) = listing::known_kind(ending, self.px) {
                        text.push_str(&kind.words)
                    }
                }
                By::From => {
                    if let Some(folder) = self.list.was_in(i) {
                        text = folder.to_string_lossy().into_owned()
                    }
                }
                _ => {}
            }
            if !text.is_empty() {
                said.push(text)
            }
        }
        let marks = [
            is(FOLDER).then_some(&*self.folder),
            is(LINK).then_some(words::LINK),
            words::cloud(&self.list, i),
            is(HIDDEN).then_some(words::HIDDEN),
            self.cut.has(entry).then_some(words::CUT),
        ];
        said.extend(marks.into_iter().flatten().map(String::from));
        said.join(", ")
    }
    fn element(&self, row: usize) -> Option<Element> {
        let entry = *self.rows.get(row)?;
        Some(Element {
            what: Some(What::Files),
            help: self.more(entry),
            chosen: Some(self.chosen.has(entry)),
            place: Some((row as i32 + 1, self.rows.len() as i32)),
            ..blank(self.number(entry), Part::ListItem, self.name(entry))
        })
    }
}
impl Long for Rows {
    fn list(&self) -> i32 {
        LIST + self.pane as i32
    }
    fn row(&self, id: i32) -> Option<Element> {
        self.element(self.row_of(id)? as usize)
    }
    fn after(&self, id: Option<i32>, sought: &Sought) -> Option<i32> {
        let from = match id {
            Some(id) => self.row_of(id)? as usize + 1,
            None => 0,
        };
        let is = |entry: &&u32| match sought {
            Sought::Any => true,
            Sought::Name(name) => self.name(**entry) == *name,
            Sought::Chosen(on) => self.chosen.has(**entry) == *on,
        };
        let entry = self.rows.get(from..)?.iter().find(is)?;
        Some(self.number(*entry))
    }
    fn chosen(&self, most: usize) -> Vec<i32> {
        if self.chosen.count() == 0 {
            return vec![];
        }
        let chosen = self.rows.iter().filter(|i| self.chosen.has(**i));
        chosen.take(most).map(|i| self.number(*i)).collect()
    }
    fn grid(&self) -> Option<(i32, i32)> {
        let across = self.across?;
        let (last, above) = self.runs.last()?;
        let lines = above + last.len().div_ceil(across);
        Some((lines as i32, across as i32))
    }
    fn at(&self, line: i32, column: i32) -> Option<i32> {
        let (line, column) = (usize::try_from(line).ok()?, usize::try_from(column).ok()?);
        let across = self.across.filter(|n| column < *n)?;
        // Of several that begin with one line, only the last has files.
        let run = self.runs.partition_point(|r| r.1 <= line);
        let (run, above) = self.runs.get(run.checked_sub(1)?)?;
        let row = run.start + (line - above) * across + column;
        let entry = self.rows.get(row).filter(|_| row < run.end)?;
        Some(self.number(*entry))
    }
    fn place(&self, id: i32) -> Option<(i32, i32)> {
        let (row, across) = (self.row_of(id)? as usize, self.across?);
        let run = self.runs.partition_point(|r| r.0.end <= row);
        let (run, above) = self.runs.get(run)?;
        let row = row - run.start;
        Some(((above + row / across) as i32, (row % across) as i32))
    }
}
fn blank(id: i32, part: Part, name: impl Into<String>) -> Element {
    Element {
        id,
        enabled: true,
        parent: 0,
        part,
        name: name.into(),
        help: String::new(),
        keys: String::new(),
        value: None,
        bounds: RECT::default(),
        point: POINT::default(),
        what: None,
        on: None,
        chosen: None,
        open: None,
        level: None,
        place: None,
    }
}

/// Puts a window's elements together.
struct Maker<'a> {
    files: &'a Files,
    /// The window's corner on the screen.
    from: (i32, i32),
    items: Vec<Element>,
}
impl Maker<'_> {
    fn bounds(&self, r: ::files::Rect) -> RECT {
        let k = self.files.scale;
        RECT {
            left: self.from.0 + (r.x * k) as i32,
            top: self.from.1 + (r.y * k) as i32,
            right: self.from.0 + (r.right() * k) as i32,
            bottom: self.from.1 + (r.foot() * k) as i32,
        }
    }
    fn put(&mut self, parent: usize, mut e: Element, at: ::files::Rect) -> usize {
        e.parent = parent;
        e.bounds = self.bounds(at);
        e.point = POINT {
            x: (e.bounds.left + e.bounds.right) / 2,
            y: (e.bounds.top + e.bounds.bottom) / 2,
        };
        self.items.push(e);
        self.items.len() - 1
    }
    /// Every control that a rule takes, as it is laid out.
    fn controls(&mut self, parent: usize, part: Part, is: impl Fn(Spot) -> bool) {
        let files = self.files;
        for c in files.layout.controls.iter().filter(|c| is(c.spot)) {
            let Some(id) = number(c.spot) else { continue };
            let mut e = blank(id, part, c.name.clone());
            e.what = Some(What::Files);
            self.dress(&mut e, c.spot);
            self.put(parent, e, c.at);
        }
    }
    /// What a control says beside its name.
    fn dress(&self, e: &mut Element, spot: Spot) {
        let f = self.files;
        // Which of how many it is, in the group it stands in.
        let of = |i: usize, all: usize| Some((i as i32 + 1, all as i32));
        e.place = match spot {
            Spot::Tab(i) => of(i, f.tabs.len()),
            Spot::Choice(i) => of(i, f.address.as_ref().map_or(0, |a| a.choices.len())),
            Spot::Pin(i) => of(i, f.shared.borrow().pins.len()),
            Spot::Place(i) => of(i, Place::ALL.len()),
            Spot::Drive(i) => of(i, f.shared.borrow().drives.len()),
            _ => None,
        };
        match spot {
            Spot::Tab(i) => e.chosen = Some(i == f.tab),
            Spot::LookAt(over, press @ (Press::Out | Press::Member(_))) => {
                if let Some(view) = f.view(over) {
                    e.name = view.name_of(press);
                }
            }
            Spot::Path(p) => {
                let open = f.address.as_ref().filter(|a| a.pane == p);
                e.value = Some(match open.filter(|a| a.under.is_none()) {
                    Some(a) => a.field.text.clone(),
                    None => f.path_text(f.panes()[p].shown_path(f.now)),
                });
                e.help = words::PATH_HINT.into()
            }
            Spot::Filter(p) => e.value = Some(f.panes()[p].filter.text.clone()),
            Spot::Naming => {
                let Some(n) = f.naming() else { return };
                e.value = Some(n.field.text.clone());
                e.help = n.note.clone().unwrap_or_default()
            }
            Spot::Batch(Naming::Field(i)) => e.value = f.batch().map(|b| b.fields[i].text.clone()),
            Spot::Ledger(ledger::Press::Act(row, k)) => {
                let Some(b) = f.ledger() else { return };
                if let Some((ledger::Act::Pick(pick), _)) = b.say.rows[row].acts.get(k) {
                    e.on = Some(b.picked(row) == Some(*pick))
                }
            }
            Spot::Column(p, by) => {
                let sort: Sort = f.panes()[p].sort();
                if sort.by == by {
                    e.help = words::sorted(by, sort.down).into()
                }
                e.open = Some(f.listed() == Some(spot))
            }
            Spot::Back if f.can(Deed::Back) => e.open = Some(f.listed() == Some(spot)),
            Spot::Forward if f.can(Deed::Forward) => e.open = Some(f.listed() == Some(spot)),
            Spot::Inside(..) => e.open = Some(f.listed() == Some(spot)),
            Spot::View if f.pane().page.is_none() => {
                e.open = Some(f.listed() == Some(spot));
                e.help = words::deed(Deed::Look(f.pane().shape)).0.into()
            }
            Spot::Choice(i) => {
                let Some(a) = &f.address else { return };
                e.chosen = Some(a.at == Some(i));
                match a.choices.get(i) {
                    Some(Choice::Visit { path, .. }) => e.help = f.path_text(path),
                    Some(Choice::Column(by)) => {
                        let (on, fits) = f.column_state(*by);
                        e.on = Some(on);
                        if on && !fits {
                            e.help = words::NO_ROOM.into()
                        }
                    }
                    Some(c @ Choice::Deed(Deed::Look(_) | Deed::Group(_))) => {
                        e.on = Some(f.is_on(c))
                    }
                    _ => {}
                }
            }
            Spot::Preview => e.on = Some(f.beside.on),
            Spot::Below(p) => e.on = Some(f.panes()[p].is_below()),
            Spot::Fold => e.open = Some(!f.is_folded()),
            Spot::Pin(_) | Spot::Place(_) | Spot::Drive(_) => {
                let here = f.pane().shown_path(f.now);
                if f.leads_to(spot).is_some_and(|p| p == here) {
                    e.chosen = Some(true)
                }
                if let Spot::Drive(i) = spot {
                    e.help = self.room_of(i)
                }
            }
            Spot::Cell(p, k) => {
                let Some(cell) = f.cell_at(p, k) else { return };
                let same = |c: &&::files::Cell| c.section == cell.section;
                let all = f.layout.panes[p].cells.iter();
                let before = all.clone().take(k).filter(same).count();
                e.place = Some((before as i32 + 1, all.filter(same).count() as i32));
                e.chosen = Some(f.cell_on(p) == Some(k));
                e.help = match cell.section {
                    Section::Drives => self.room_of(cell.of),
                    // What it is, and where.
                    section => {
                        let holder = cell.path.parent().unwrap_or(Path::new(""));
                        let of = match section {
                            Section::Used => words::USED,
                            _ => words::PINNED,
                        };
                        format!("{of}, {}", holder.display())
                    }
                }
            }
            _ => {}
        }
    }
    /// What is known of the room of a drive.
    fn room_of(&self, drive: usize) -> String {
        let shared = self.files.shared.borrow();
        shared.drives.get(drive).map_or(String::new(), |d| {
            words::room(d, shared.ejecting.contains(&d.root), true)
        })
    }
    fn pane(&mut self, i: usize, long: &mut Vec<Arc<dyn Long>>) {
        let files = self.files;
        let (p, Some(l)) = (&files.panes()[i], files.layout.panes.get(i)) else {
            return;
        };
        let name = files.name_of(p.shown_path(files.now));
        if l.header.h > 0. {
            let head = blank(HEADER + i as i32, Part::Toolbar, words::COLUMNS);
            let head = self.put(0, head, l.header);
            let mine = |s: Spot| matches!(s, Spot::Column(p, _) if p == i);
            self.controls(head, Part::Button, mine)
        }
        if let Some(state) = files.state(i) {
            let words = [state.title, state.more].join(" ");
            let text = blank(STATE + i as i32, Part::Text, words.trim());
            self.put(0, text, l.list);
            return self.controls(0, Part::Button, |s| s == Spot::Step(i));
        }
        let called = match p.page {
            Some(_) => name,
            None if p.is_found() => words::found_below(&name),
            None => words::files_in(&name),
        };
        let list = blank(LIST + i as i32, Part::List, called);
        let list = self.put(0, list, l.list);
        if p.page.is_some() {
            let mine = |s: Spot| matches!(s, Spot::Cell(p, _) if p == i);
            self.controls(list, Part::ListItem, mine);
            let out = |s: Spot| matches!(s, Spot::Out(p, _) if p == i);
            return self.controls(0, Part::Button, out);
        }
        let Some(f) = p.folder.as_ref() else { return };
        let rows = Rows::of(files, i, f);
        let seen = l.rows.clone();
        // The keyboard may have been left behind by the wheel.
        let cursor = f.cursor_row().filter(|r| !seen.contains(r));
        let above = cursor.filter(|r| *r < seen.start);
        let below = cursor.filter(|r| *r >= seen.end);
        let mut heads = self.heads(i, f).into_iter().peekable();
        for row in above.into_iter().chain(seen.clone()).chain(below) {
            while let Some((_, e, at)) = heads.next_if(|h| h.0 <= row) {
                self.put(list, e, at);
            }
            let Some(e) = rows.element(row) else { continue };
            let at = files.place(i, row);
            let (top, foot) = (at.y.max(l.list.y), at.foot().min(l.list.foot()));
            let at = if seen.contains(&row) && foot > top {
                ::files::Rect::new(at.x, top, at.w, foot - top)
            } else {
                Default::default()
            };
            self.put(list, e, at);
        }
        for (_, e, at) in heads {
            self.put(list, e, at);
        }
        long.push(Arc::new(rows));
        if i == files.at_pane() {
            self.controls(list, Part::Edit, |s| s == Spot::Naming)
        }
    }
    /// The headings of a pane that are in sight, and the one the keyboard is
    /// on: each with the first row below it and its place in the window.
    fn heads(&self, pane: usize, f: &Folder) -> Vec<(usize, Element, ::files::Rect)> {
        let files = self.files;
        let spot = |of| Spot::Group(pane, of);
        let mut heads: Vec<usize> = files.layout.panes[pane]
            .headings
            .iter()
            .map(|h| h.of)
            .collect();
        heads.extend(f.on_head.filter(|of| !heads.contains(of)));
        // Their numbers go the way they stand.
        heads.sort_unstable();
        let runs = f.runs();
        let element = |of: usize| {
            let (k, all) = f.place_among(of)?;
            let mut e = blank(number(spot(of))?, Part::Group, f.said_of(of)?);
            e.what = Some(What::Files);
            e.chosen = Some(f.is_whole(of));
            e.open = Some(!f.is_folded(of));
            e.place = Some((k as i32 + 1, all as i32));
            let at = files.control(spot(of)).map(|c| c.at);
            Some((runs[k].0, e, at.unwrap_or_default()))
        };
        heads.into_iter().filter_map(element).collect()
    }
    /// The sheet for the names of several files: the fields, the old and the
    /// new names in sight, and the buttons.
    fn sheet(&mut self) {
        let files = self.files;
        let (Some(b), Some(l)) = (files.batch(), &files.layout.batch) else {
            return;
        };
        let mut sheet = blank(SHEET, Part::Group, words::rename_many(b.count()));
        if b.bad > 0 {
            sheet.help = words::clashes(b.bad)
        }
        let sheet = self.put(0, sheet, l.at);
        let field = |s: Spot| matches!(s, Spot::Batch(Naming::Field(_)));
        self.controls(sheet, Part::Edit, field);
        let list = blank(NAMES, Part::List, words::BATCH[0]);
        let list = self.put(sheet, list, l.list);
        for i in l.rows.clone() {
            let (old, new, bad) = b.line(i);
            let mut e = blank(
                numbered(NAME_LINE, 0, i),
                Part::ListItem,
                words::renamed(old, new),
            );
            e.help = bad.map(words::bad_line).unwrap_or_default().into();
            e.place = Some((i as i32 + 1, b.count() as i32));
            self.put(list, e, b.place(l, i));
        }
        self.controls(sheet, Part::Button, |s| {
            matches!(s, Spot::Batch(_)) && !field(s)
        })
    }
    /// The line about a job: what it does, how far it is, and what can be
    /// done about it.
    fn job(&mut self) {
        let files = self.files;
        let l = &files.layout;
        for (id, d, line) in [(JOB, files.doing(), l.doing), (ALSO, files.also(), l.also)] {
            let (Some(d), Some(line)) = (d, line) else {
                continue;
            };
            let mut e = blank(id, Part::Group, d.what.clone());
            e.help = words::DOING.into();
            e.value = (!d.far.is_empty()).then(|| d.far.clone());
            let job = self.put(0, e, line.at);
            self.controls(job, Part::Button, |s| match s {
                Spot::Doing(_) => id == JOB,
                Spot::Also(_) => id == ALSO,
                _ => false,
            })
        }
    }
    /// The sheet with what a job asks or tells: its files, each with what can
    /// be answered, and the buttons for all of them.
    fn asks(&mut self) {
        let files = self.files;
        let (Some(b), Some(l)) = (files.ledger(), &files.layout.ledger) else {
            return;
        };
        let sheet = blank(ASKS, Part::Group, b.say.title.clone());
        let sheet = self.put(0, sheet, l.at);
        let list = blank(ASKED, Part::List, b.say.title.clone());
        let list = self.put(sheet, list, l.list);
        let on = files.ledger_stop();
        for i in l.rows.clone() {
            let spot = ledger::Press::Row(i);
            let row = &b.say.rows[i];
            let Some(id) = number(Spot::Ledger(spot)) else {
                continue;
            };
            let mut e = blank(id, Part::ListItem, row.name.clone());
            e.what = Some(What::Files);
            e.help = [row.more.clone(), self.two(b, i)].join(". ");
            e.chosen = Some(on == Some(spot));
            e.place = Some((i as i32 + 1, b.say.rows.len() as i32));
            let line = self.put(list, e, b.place(l, i));
            self.controls(
                line,
                Part::Button,
                |s| matches!(s, Spot::Ledger(ledger::Press::Act(row, _)) if row == i),
            )
        }
        self.controls(sheet, Part::Button, |s| {
            matches!(s, Spot::Ledger(ledger::Press::Foot(_)))
        })
    }
    /// What tells the two files of a question apart.
    fn two(&self, b: &ledger::Ledger, row: usize) -> String {
        let Some(two) = b.say.rows[row].two else {
            return String::new();
        };
        let f = self.files;
        let shared = f.shared.borrow();
        let marks = b.marks(row);
        let names = [words::COMES, words::THERE];
        let say = |(k, name): (usize, &str)| {
            let i = two[k] as usize;
            let (mut size, mut time) = (String::new(), String::new());
            words::size(b.say.list.size(i), &mut size);
            let m = Moment::of(b.say.list.time(i));
            words::moment(m, f.today, shared.day_first, shared.whole_day, &mut time);
            let (newer, larger) = marks[k];
            let marks = [(newer, words::NEWER), (larger, words::LARGER)];
            let marks = marks.iter().filter(|m| m.0).map(|m| m.1.to_owned());
            let all: Vec<String> = [size, time].into_iter().chain(marks).collect();
            format!("{name}: {}", all.join(", "))
        };
        names
            .into_iter()
            .enumerate()
            .map(say)
            .collect::<Vec<_>>()
            .join(". ")
    }
    /// A file that is looked into: what is said of it, the words that are in
    /// sight, and what can be pressed.
    fn look(&mut self, over: bool) {
        let l = &self.files.layout;
        let at = if over { l.peek } else { l.beside };
        let (Some(view), Some(at)) = (self.files.view(over), at) else {
            return;
        };
        let n = i32::from(over);
        let group = self.put(0, blank(LOOK + n, Part::Group, words::PREVIEW), at);
        self.items[group].help = view.spoken();
        if let Some(words) = view.reads() {
            self.put(group, blank(WORDS + n, Part::Text, words), at);
        }
        self.controls(group, Part::Button, |s| match s {
            Spot::ClosePeek => over,
            Spot::LookAt(on, _) => on == over,
            _ => false,
        })
    }
}
/// The element the keyboard is on.
fn focus(f: &Files) -> Option<i32> {
    if let Some(a) = &f.address {
        return match (a.at, a.under) {
            (Some(i), _) => number(Spot::Choice(i)),
            (_, Some(under)) => number(under.by),
            _ => number(Spot::Path(a.pane)),
        };
    }
    if let Some(on) = f.ledger_stop() {
        return number(Spot::Ledger(on));
    }
    if let Some(on) = f.batch().and_then(|b| b.on()) {
        return number(Spot::Batch(on));
    }
    // A box that was scrolled away is found again by its file.
    if f.control(Spot::Naming).is_some() {
        return number(Spot::Naming);
    }
    let pane = f.at_pane();
    match f.part {
        ::files::Part::List if f.pane().page.is_some() && f.state(pane).is_none() => {
            match f.cell_on(pane) {
                Some(k) => number(Spot::Cell(pane, k)),
                None => Some(LIST + pane as i32),
            }
        }
        ::files::Part::List => match f.pane().folder.as_ref() {
            Some(folder) if f.state(pane).is_none() => match (folder.on_head, folder.cursor) {
                (Some(of), _) => number(Spot::Group(pane, of)),
                (_, Some(entry)) => Some(row_number(&folder.list, folder.search, entry, pane)),
                _ => Some(LIST + pane as i32),
            },
            _ => number(Spot::Step(pane)),
        },
        ::files::Part::Filter => number(Spot::Filter(pane)),
        // A preview without a button is read: the words in sight, or what is
        // known of the file.
        ::files::Part::Look if f.stop_at().is_none() => {
            let words = f.view(false).and_then(|v| v.reads());
            Some(if words.is_some() { WORDS } else { LOOK })
        }
        _ => f.stop_at().and_then(number),
    }
}
/// A window as it stands, with its corner on the screen at `from`.
pub(super) fn tree(files: &Files, from: (i32, i32)) -> Tree {
    let mut m = Maker {
        files,
        from,
        items: vec![],
    };
    let whole = ::files::Rect::new(0., 0., files.size.0, files.size.1);
    m.put(0, blank(0, Part::Window, files.title(files.tab)), whole);
    let l = &files.layout;
    let title = ::files::Rect::new(0., 0., l.tabs, ::files::TITLE);
    let tabs = m.put(0, blank(TABS, Part::Tabs, words::TABS), title);
    m.controls(tabs, Part::Tab, |s| matches!(s, Spot::Tab(_)));
    m.controls(0, Part::Button, |s| {
        matches!(
            s,
            Spot::CloseTab(_) | Spot::NewTab | Spot::Least | Spot::Most | Spot::Close
        )
    });
    let bar = ::files::Rect::new(0., ::files::TITLE, files.size.0, l.side.y - ::files::TITLE);
    let bar = m.put(0, blank(BAR, Part::Toolbar, words::PATH), bar);
    let button = |s: Spot| {
        matches!(
            s,
            Spot::Back
                | Spot::Forward
                | Spot::Up
                | Spot::Crumb(..)
                | Spot::Inside(..)
                | Spot::ClearFilter(_)
                | Spot::Below(_)
                | Spot::View
                | Spot::Split
                | Spot::Preview
        )
    };
    m.controls(bar, Part::Button, button);
    let edit = |s: Spot| matches!(s, Spot::Path(_) | Spot::Filter(_));
    m.controls(bar, Part::Edit, edit);
    if let Some(at) = l.choices {
        let choices = m.put(0, blank(CHOICES, Part::List, files.choices_name()), at);
        m.controls(choices, Part::ListItem, |s| matches!(s, Spot::Choice(_)));
        let trouble = files.address.as_ref().and_then(|a| a.trouble.as_ref());
        if let Some(t) = trouble {
            m.put(choices, blank(STATE + 2, Part::Text, t.title.clone()), at);
        }
    }
    let places = m.put(0, blank(PLACES, Part::Toolbar, words::PLACES), l.side);
    let place = |s: Spot| {
        matches!(
            s,
            Spot::Pin(_) | Spot::Place(_) | Spot::Drive(_) | Spot::Eject(_) | Spot::Fold
        )
    };
    m.controls(places, Part::Button, place);
    let mut long = vec![];
    for i in 0..files.panes().len() {
        m.pane(i, &mut long)
    }
    m.look(false);
    m.look(true);
    m.sheet();
    m.asks();
    m.job();
    let status = blank(STATUS, Part::Text, files.status().0);
    if !status.name.is_empty() {
        m.put(0, status, l.foot);
    }
    Tree {
        items: m.items,
        focus: focus(files),
        long,
    }
}

impl Manager {
    /// A client asked for a window's list, or for something in it.
    pub fn answer_access(&mut self, hwnd: HWND) {
        let Some(i) = self.at(hwnd) else { return };
        for (id, verb) in access::jobs(hwnd) {
            let can = self.can();
            let f = &mut self.windows[i].files;
            (f.now, f.can) = (now(), can);
            asked(f, id, verb);
            f.lay();
            self.windows[i].dirty = true
        }
        let f = &self.windows[i].files;
        access::hand(hwnd, tree(f, frame::on_screen(hwnd, (0, 0))));
        self.serve(hwnd)
    }
    /// A window was drawn. Clients that follow it hear of it a moment later,
    /// and of many pictures only once.
    pub fn drawn_for_access(&mut self, i: usize) {
        let w = &mut self.windows[i];
        if !access::is_followed(w.hwnd, w.files.active) {
            // What nobody was there to hear is not told later.
            w.files.told = None
        } else if w.tells.is_none() {
            w.tells = Some(now() + TELL)
        }
    }
    pub fn tell(&mut self, i: usize) {
        let w = &mut self.windows[i];
        w.tells = None;
        if !access::is_followed(w.hwnd, w.files.active) {
            return;
        }
        access::hand(w.hwnd, tree(&w.files, frame::on_screen(w.hwnd, (0, 0))));
        let said = w.heard.next(&mut w.files, self.prefs.announce);
        // Of a window behind others nobody is told anything.
        for (say, text) in said.into_iter().filter(|_| w.files.active) {
            access::say(w.hwnd, &text, say)
        }
    }
}
/// What a screen reader was told of a window, so that nothing is told twice.
#[derive(Default)]
pub(super) struct Heard {
    at: Option<At>,
    /// The file in the preview over the list, and all that was known of it.
    looked: Option<(PathBuf, String)>,
    /// What went wrong, or is asked, and what a job does.
    noted: Option<(Say, String)>,
    /// How many folders the path box had found.
    found: usize,
}
/// Where somebody is, as far as it is worth a word when it changes.
#[derive(PartialEq)]
struct At {
    tab: (usize, usize),
    pane: usize,
    path: PathBuf,
    filter: String,
    /// What the pane says in the place of files.
    state: Option<String>,
    /// More files are on their way.
    reads: bool,
}
impl Heard {
    /// What there is to say by now, in its order. `all` says whether what
    /// went well is told too. What is wrong always is.
    fn next(&mut self, f: &mut Files, all: bool) -> Vec<(Say, String)> {
        let mut said = vec![];
        let told = f.told.take();
        let f = &*f;
        let (pane, state) = (f.pane(), f.state(f.at_pane()));
        let at = At {
            tab: (f.tab, f.tabs.len()),
            pane: f.at_pane(),
            path: pane.path.clone(),
            filter: pane.filter.text.clone(),
            state: state.as_ref().map(|s| s.title.clone()),
            reads: pane.reads_on(),
        };
        // What a command did, and the folder that came up or what a filter
        // left of it. Of these only the last one matters.
        let mut now: Vec<String> = told.into_iter().collect();
        // One that is still on its way is told when it is there.
        let there = state.is_some() || pane.folder.is_some() || pane.page.is_some();
        if there && self.at.as_ref() != Some(&at) {
            self.at = Some(at);
            // What a search finds is told once, when it is over, and it says
            // that itself.
            let searches = pane.is_below() && (pane.looks_below() || !now.is_empty());
            if !searches {
                now.push(match state {
                    Some(state) => [state.title, state.more].join(" ").trim().into(),
                    None => words::arrived(&f.title(f.tab), &f.tally()),
                })
            }
        }
        let wrong = pane.trouble.is_some() || pane.is_slow(f.now);
        if !now.is_empty() && (all || wrong) {
            said.push((Say::Place, now.join(". ")))
        }
        // How many folders there are for what is typed. One that is chosen
        // among them is read by itself.
        let box_open = f.address.as_ref().filter(|a| a.under.is_none());
        let found = box_open.filter(|a| a.at.is_none() && a.trouble.is_none());
        let found = found.map_or(0, |a| a.choices.len());
        if std::mem::replace(&mut self.found, found) != found && found > 0 && all {
            said.push((Say::Place, words::suggestions(found)))
        }
        // What came over the list, once it is known what is in it. Whoever
        // goes on to the next file with it open hears that one from the list.
        match f.view(true) {
            None => self.looked = None,
            Some(v) if v.waits() => {}
            Some(v) => {
                let (path, now) = (v.facts().map(|is| is.path.clone()), v.spoken());
                let old = self.looked.take();
                let same = |o: &(PathBuf, String)| Some(&o.0) == path.as_ref();
                let counts = matches!(v.body(), Some(Body::Folder(s)) if !s.whole);
                let news = match &old {
                    None => Some(now.clone()),
                    // A folder is counted for as long as it takes.
                    Some(o) if same(o) && (counts || o.1 == now) => None,
                    Some(_) => Some(v.adds()).filter(|t| !t.is_empty()),
                };
                said.extend(news.map(|t| (Say::Look, t)));
                self.looked = path.map(|p| (p, now))
            }
        }
        // What is wrong, about a name or a path that is written or whatever
        // was done, and what waits for an answer.
        let trouble = f.address.as_ref().and_then(|a| a.trouble.as_ref());
        let noted = match (f.naming(), f.batch(), trouble) {
            (Some(n), ..) if n.note.is_some() => n.note.clone(),
            (_, Some(b), _) if b.bad > 0 => Some(words::clashes(b.bad)),
            (.., Some(t)) => Some([&*t.title, &*t.more].join(" ").trim().into()),
            _ => f.question().or_else(|| f.note.clone()),
        };
        let noted = noted.map(|t| (Say::News, t)).or_else(|| of_job(f));
        if self.noted != noted {
            self.noted = noted;
            let quiet = |say: &Say| matches!(say, Say::Step | Say::End(true));
            said.extend(self.noted.clone().filter(|n| all || !quiet(&n.0)))
        }
        said
    }
}
/// What a job asks, does or has done. How far it is changes all the time and
/// is only read.
fn of_job(f: &Files) -> Option<(Say, String)> {
    if let Some(l) = f.ledger() {
        let text = match &l.say.rows[..] {
            [one] => format!("{}. {}. {}", l.say.title, one.name, one.more),
            _ => l.say.title.clone(),
        };
        return Some((
            if l.say.asks {
                Say::Ask
            } else {
                Say::End(false)
            },
            text,
        ));
    }
    // What came to its end or calls is news, and the one that goes on is not.
    let d = f.also().or(f.doing())?;
    let has = |step: Step| d.steps.iter().any(|s| s.0 == step);
    let say = match d.loud {
        true if has(Step::Decide) => Say::Ask,
        true => Say::End(false),
        false if has(Step::Cancel) => Say::Step,
        false => Say::End(true),
    };
    Some((say, d.what.clone()))
}
/// Do what a client asked of an element.
pub(super) fn asked(f: &mut Files, id: i32, verb: Verb) {
    if id & ROW != 0 {
        let pane = usize::from(id & PANE != 0);
        let folder = f.panes().get(pane).and_then(|p| p.folder.as_ref());
        let row = folder.and_then(|folder| {
            let is = |i: &u32| row_number(&folder.list, folder.search, *i, pane) == id;
            folder.rows.iter().position(is)
        });
        let Some(row) = row else { return };
        let how = match verb {
            Verb::Press => Reach::Open,
            Verb::Choose => Reach::Only,
            Verb::Add(on) => Reach::Add(on),
            Verb::Focus => Reach::Go,
            Verb::Reveal => Reach::See,
            _ => return,
        };
        return f.reach_row(pane, row, how);
    }
    if let (GROUP, Verb::Add(on)) = (id >> 20, &verb) {
        return f.reach_group(id as usize >> 19 & 1, id as usize & 0x7ffff, *on);
    }
    let mut controls = f.layout.controls.iter();
    let Some(spot) = controls
        .find(|c| number(c.spot) == Some(id))
        .map(|c| c.spot)
    else {
        return;
    };
    match verb {
        // On a page, one thing can be chosen without being opened.
        Verb::Choose if matches!(spot, Spot::Cell(..)) => f.reach(spot),
        Verb::Press | Verb::Choose | Verb::Flip => f.reach_press(spot),
        // The bar at the side, and the lists under some of the buttons.
        Verb::Open(on) if spot == Spot::Fold => {
            if on == f.is_folded() {
                f.reach_press(spot)
            }
        }
        Verb::Open(on) => f.reach_list(spot, on),
        Verb::Focus => f.reach(spot),
        Verb::Write(text) => f.reach_write(spot, &text),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_win::listing::{Drive, DriveKind, Trouble, Typed, Used};

    /// Home as a screen reader has it: a list whose things say what they are,
    /// where they are, and which of how many.
    #[test]
    fn a_page_is_read_as_a_list() {
        super::super::stage::on_stage(read_a_page)
    }
    fn read_a_page() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let mut f = Files::new(shared.clone(), Rc::new(Renderer::new().unwrap()));
        let pin = |path: &str| Pin {
            home: None,
            path: path.into(),
        };
        let mut known = shared.borrow_mut();
        known.pins = vec![pin(r"C:\Work"), pin(r"C:\Work\Pictures")];
        known.drives = vec![Drive {
            root: r"E:\".into(),
            letter: 'E',
            label: "Stick".into(),
            kind: DriveKind::Removable,
            room: Some((1 << 30, 1 << 34)),
            comes_out: true,
        }];
        known.used = vec![Used {
            path: r"C:\Work\plan.docx".into(),
            folder: false,
            time: 1,
        }];
        drop(known);
        f.show(&Place::Home.path(), vec![]);
        f.lay();
        f.key(::files::Key::Down, Default::default(), false);
        f.key(::files::Key::Right, Default::default(), false);
        f.lay();
        let t = tree(&f, (0, 0));
        let list = t.items.iter().position(|e| e.id == LIST).unwrap();
        assert_eq!(
            (t.items[list].part, &*t.items[list].name),
            (Part::List, "Home")
        );
        // A page has no columns.
        assert!(!t.items.iter().any(|e| e.id == HEADER));
        let on = t.items.iter().filter(|e| e.parent == list);
        let read = |e: &Element| (e.name.clone(), e.place, e.chosen, e.help.clone());
        let on: Vec<_> = on.map(read).collect();
        let room = words::room(&shared.borrow().drives[0], false, true);
        let all = [
            ("Work", (1, 2), false, format!(r"{}, C:\", words::PINNED)),
            (
                "Pictures",
                (2, 2),
                true,
                format!(r"{}, C:\Work", words::PINNED),
            ),
            ("Stick (E:)", (1, 1), false, room),
            (
                "plan.docx",
                (1, 1),
                false,
                format!(r"{}, C:\Work", words::USED),
            ),
        ];
        let all = all
            .map(|(name, place, chosen, help)| (name.to_string(), Some(place), Some(chosen), help));
        assert_eq!(on, all);
        // The keyboard is on what is chosen, and everything has a number.
        let focus = t.focus.unwrap();
        let at = t.items.iter().find(|e| e.id == focus).unwrap();
        assert_eq!(at.name, "Pictures");
        let mut ids: Vec<i32> = t.items.iter().map(|e| e.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), t.items.len());
        // The button that takes the drive out says which one, at the side and
        // on the page.
        let out = words::eject("Stick (E:)");
        assert_eq!(t.items.iter().filter(|e| e.name == out).count(), 2)
    }
    type File<'a> = (&'a str, u64, i64, u32);
    /// A window without a window, in which a folder comes up.
    fn window(path: &str, files: &[File]) -> Files {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let mut f = Files::new(shared, Rc::new(Renderer::new().unwrap()));
        f.now = 100.;
        f.lay();
        f.show(Path::new(path), vec![]);
        give(&mut f, files);
        f
    }
    fn give(f: &mut Files, files: &[File]) {
        for want in f.wants() {
            if let Want::Read {
                ticket, path, sort, ..
            } = want
            {
                let list = Listing::sample(files.iter().copied());
                let names = platform_win::listing::by_name(&list);
                let order = platform_win::listing::arranged(&list, &names, sort, &[]);
                let loaded = ::files::Loaded {
                    path,
                    list: Arc::new(list),
                    names: Arc::new(names),
                    order: Arc::new(order),
                    groups: None,
                    sort,
                    at: None,
                    free: None,
                };
                f.loaded(ticket, Ok(loaded));
            }
        }
        f.lay()
    }
    const THREE: [File; 3] = [("one", 1, 1, 0), ("two", 1, 1, 0), (".cache", 1, 1, 2)];
    /// What is told next, whatever kind it is of.
    fn told(h: &mut Heard, f: &mut Files) -> Vec<String> {
        f.lay();
        h.next(f, true).into_iter().map(|s| s.1).collect()
    }
    #[test]
    fn what_a_command_changed_is_told_once() {
        super::super::stage::on_stage(|| {
            let (mut f, mut h) = (window(r"C:\Photos", &THREE), Heard::default());
            assert_eq!(told(&mut h, &mut f), ["Photos, 2 items"]);
            assert!(told(&mut h, &mut f).is_empty());
            let done = |deed: Deed, h: &mut Heard, f: &mut Files| {
                f.act(deed);
                let said = told(h, f);
                assert!(told(h, f).is_empty(), "{deed:?} is told twice");
                said
            };
            for (deed, said) in [
                (Deed::Hidden, "Hidden files shown, 3 items"),
                (Deed::Hidden, "Hidden files not shown, 2 items"),
                (Deed::SelectAll, "2 of 2 selected, 2 B"),
                (Deed::SelectNone, "2 items"),
                (Deed::Sort(By::Size), "Size, sorted, largest first"),
                (Deed::Sort(By::Size), "Size, sorted, smallest first"),
                (Deed::Look(::files::Shape::Icons(96)), "Large icons"),
                (Deed::Group(Some(By::Kind)), "Group by type"),
                (Deed::Side, words::side_bar(false)),
                (Deed::Beside, words::preview_pane(true)),
                (Deed::Show(By::Kind), "Type not shown"),
                (Deed::Split, "Two panes"),
            ] {
                assert_eq!(done(deed, &mut h, &mut f), [said], "{deed:?}")
            }
            // The same folder comes up in the second pane.
            give(&mut f, &THREE);
            assert_eq!(told(&mut h, &mut f), ["Photos, 2 items"]);
            let one = done(Deed::Split, &mut h, &mut f);
            assert_eq!(one, ["One pane. Photos, 2 items"]);
            // Who is on the button hears it from the button.
            f.reach(Spot::Fold);
            assert!(done(Deed::Side, &mut h, &mut f).is_empty());
            // Somebody who wants none of it hears only what is wrong.
            f.act(Deed::Hidden);
            f.lay();
            assert!(h.next(&mut f, false).is_empty())
        })
    }
    #[test]
    fn a_folder_that_comes_late_or_not_at_all_is_told() {
        super::super::stage::on_stage(|| {
            let (mut f, mut h) = (window(r"C:\Photos", &THREE), Heard::default());
            told(&mut h, &mut f);
            f.show(Path::new(r"\\far\away"), vec![]);
            f.now += 5.;
            f.lay();
            let said = h.next(&mut f, false);
            assert!(said[0].1.starts_with("Waiting for "), "{said:?}");
            assert!(told(&mut h, &mut f).is_empty());
            let wants = f.wants();
            let ticket = wants.iter().find_map(|w| match w {
                Want::Read { ticket, .. } => Some(*ticket),
                _ => None,
            });
            f.loaded(ticket.unwrap(), Err(Trouble::Away));
            f.lay();
            // The same place, and no longer waited for.
            let said = h.next(&mut f, false);
            assert!(said[0].1.contains("isn’t responding"), "{said:?}");
            f.act(Deed::Refresh);
            give(&mut f, &THREE);
            assert_eq!(told(&mut h, &mut f).len(), 1);
            // A note that comes with a folder is told once, and not with it.
            f.show(Path::new(r"C:\Other"), vec![]);
            give(&mut f, &THREE);
            f.note = Some(words::drive_gone("Stick"));
            assert_eq!(
                told(&mut h, &mut f),
                ["Other, 2 items", "Stick is no longer connected"]
            )
        })
    }
    #[test]
    fn what_the_path_box_finds_and_what_is_asked_is_told() {
        super::super::stage::on_stage(|| {
            let (mut f, mut h) = (window(r"C:\Photos", &THREE), Heard::default());
            told(&mut h, &mut f);
            f.act(Deed::EditPath);
            f.reach_write(Spot::Path(0), "pho");
            assert!(told(&mut h, &mut f).is_empty());
            let wants = f.wants();
            let ticket = wants.iter().rev().find_map(|w| match w {
                Want::Complete { ticket, .. } => Some(*ticket),
                _ => None,
            });
            f.completed(
                ticket.unwrap(),
                vec![r"C:\Photos".into(), r"C:\Phones".into()],
            );
            assert_eq!(told(&mut h, &mut f), ["2 suggestions"]);
            f.key(::files::Key::Down, Default::default(), false);
            f.lay();
            let t = tree(&f, (0, 0));
            let line = t.items.iter().find(|e| Some(e.id) == t.focus).unwrap();
            assert_eq!((&*line.name, line.place), ("Photos", Some((1, 2))));
            assert!(told(&mut h, &mut f).is_empty());
            // What leads nowhere says so.
            f.reach_write(Spot::Path(0), r"C:\nowhere");
            f.key(::files::Key::Enter, Default::default(), false);
            let ticket = f.wants().iter().rev().find_map(|w| match w {
                Want::Follow { ticket, .. } => Some(*ticket),
                _ => None,
            });
            told(&mut h, &mut f);
            let gone = Typed::Trouble(Trouble::Gone(r"C:\".into()));
            f.followed(ticket.unwrap(), gone);
            let said = told(&mut h, &mut f);
            assert!(said[0].starts_with("nowhere wasn’t found"), "{said:?}");
            f.leave_address();
            // And so does a question.
            let many: Vec<String> = (0..99).map(|i| format!("{i}")).collect();
            let many: Vec<File> = many.iter().map(|n| (&**n, 1, 1, 0)).collect();
            f.show(Path::new(r"C:\Many"), vec![]);
            give(&mut f, &many);
            f.act(Deed::SelectAll);
            told(&mut h, &mut f);
            f.key(::files::Key::Enter, Default::default(), false);
            assert_eq!(told(&mut h, &mut f), [words::open_many(99)])
        })
    }
    /// Whoever goes from file to file with the preview open has heard the row,
    /// and hears of the preview only what the row does not say.
    #[test]
    fn a_preview_says_what_the_list_has_not() {
        super::super::stage::on_stage(|| {
            use ::files::{
                preview::{Script, Told},
                Key,
            };
            use platform_win::insides::{Coding, Text};
            let (mut f, mut h) = (window(r"C:\Photos", &THREE), Heard::default());
            f.motion = false;
            told(&mut h, &mut f);
            let answer = |f: &mut Files, lines: usize| {
                f.lay();
                let text = Text {
                    text: "a line\n".repeat(lines),
                    coding: Coding::Utf8,
                    cut: false,
                };
                let body = Body::Text(Arc::new(Script::new(text, "")));
                for want in f.wants() {
                    if let Want::Peek(ask) = want {
                        f.peeked(ask.ticket, Told::Body(body.clone()));
                    }
                }
                f.lay()
            };
            let key = |f: &mut Files, key| {
                f.key(key, Default::default(), false);
                f.lay()
            };
            key(&mut f, Key::Down);
            key(&mut f, Key::Space);
            // Nothing is said of it before it is known.
            assert!(told(&mut h, &mut f).is_empty());
            answer(&mut f, 3);
            let first = told(&mut h, &mut f);
            assert!(
                first[0].starts_with("one, ") && first.len() == 1,
                "{first:?}"
            );
            key(&mut f, Key::Down);
            assert!(told(&mut h, &mut f).is_empty());
            answer(&mut f, 400);
            let next = told(&mut h, &mut f);
            assert!(
                next[0].starts_with(&words::text_lines(400, false)),
                "{next:?}"
            );
            assert!(!next[0].contains("two") && next.len() == 1);
            key(&mut f, Key::Escape);
            // The pane at the right has the keyboard, and its words are read.
            f.act(Deed::Beside);
            answer(&mut f, 400);
            told(&mut h, &mut f);
            key(&mut f, Key::F(6));
            let read = |f: &Files| {
                let t = tree(f, (0, 0));
                let on = t.items.into_iter().find(|e| Some(e.id) == t.focus);
                on.unwrap()
            };
            let (on, whole) = (read(&f), "a line\n".len());
            assert_eq!((on.id, on.part), (WORDS, Part::Text));
            assert!(on.name.starts_with("a line") && on.name.len() > 5 * whole);
            assert!(told(&mut h, &mut f).is_empty())
        })
    }
    #[test]
    fn everything_says_which_of_how_many_it_is() {
        super::super::stage::on_stage(|| {
            let mut f = window(r"C:\Photos", &THREE);
            f.act(Deed::NewTab);
            f.shared.borrow_mut().drives = vec![Drive {
                root: r"E:\".into(),
                letter: 'E',
                label: "Stick".into(),
                kind: DriveKind::Removable,
                room: None,
                comes_out: false,
            }];
            f.lay();
            let t = tree(&f, (0, 0));
            let place = |spot: Spot| {
                let mut all = t.items.iter();
                all.find(|e| Some(e.id) == number(spot)).unwrap().place
            };
            assert_eq!(place(Spot::Tab(1)), Some((2, 2)));
            assert_eq!(place(Spot::Place(2)), Some((3, 3)));
            assert_eq!(place(Spot::Drive(0)), Some((1, 1)))
        })
    }
    /// More of what is found: the way to each, and its name.
    fn found(f: &mut Files, ticket: u64, files: &[(&str, &str)], end: bool) {
        let list = files.iter().map(|(way, name)| (*way, *name, 1, 1, 0));
        let list = Listing::sample_below(list);
        let sort = f.pane().sort();
        let names = listing::by_name(&list);
        let order = listing::arranged(&list, &names, sort, &[]);
        let loaded = ::files::Loaded {
            path: f.pane().path.clone(),
            list: Arc::new(list),
            names: Arc::new(names),
            order: Arc::new(order),
            groups: None,
            sort,
            at: None,
            free: None,
        };
        let part = ::files::Found {
            loaded,
            reached: Default::default(),
            end,
            held: Arc::new(()),
        };
        assert!(f.found(ticket, Ok(part)));
        f.lay()
    }
    fn sought(f: &mut Files) -> u64 {
        let asked = |w: &Want| match w {
            Want::Below { ticket, .. } => Some(*ticket),
            _ => None,
        };
        f.wants().iter().find_map(asked).expect("a search")
    }
    /// Three files have one name. Each is read with its folder, no number of
    /// one goes over to another, and what there is is told once, at the end.
    #[test]
    fn what_a_search_finds_is_told_once_and_each_with_its_folder() {
        const SAME: [(&str, &str); 3] = [
            ("", "same.txt"),
            ("Old", "same.txt"),
            (r"Photos\2024", "same.txt"),
        ];
        super::super::stage::on_stage(|| {
            let mut f = window(r"C:\work", &[("other", 1, 1, 0), ("same.txt", 1, 1, 0)]);
            let mut h = Heard::default();
            f.act(Deed::Filter);
            f.write("same");
            told(&mut h, &mut f);
            let switch = |f: &Files| {
                let t = tree(f, (0, 0));
                let at = t
                    .items
                    .iter()
                    .find(|e| Some(e.id) == number(Spot::Below(0)));
                let at = at.expect("the reader has the step below");
                (at.name.clone(), at.on)
            };
            assert_eq!(switch(&f), (words::BELOW.into(), Some(false)));
            // A client presses it.
            asked(&mut f, number(Spot::Below(0)).unwrap(), Verb::Flip);
            let ticket = sought(&mut f);
            assert_eq!(told(&mut h, &mut f), [words::AND_BELOW]);
            assert_eq!(switch(&f), (words::BELOW.into(), Some(true)));
            for n in 1..3 {
                found(&mut f, ticket, &SAME[..n], false);
                assert!(told(&mut h, &mut f).is_empty(), "told in between")
            }
            found(&mut f, ticket, &SAME, true);
            assert_eq!(told(&mut h, &mut f), [words::found(3)]);
            assert!(told(&mut h, &mut f).is_empty());
            let rows = |f: &Files| {
                let t = tree(f, (0, 0));
                let list = t.items.iter().find(|e| e.id == LIST).unwrap();
                assert_eq!(list.name, words::found_below("work"));
                let rows = t.items.iter().filter(|e| e.id & ROW != 0);
                let rows = rows.map(|e| (e.id, e.name.clone(), e.help.clone()));
                rows.collect::<Vec<_>>()
            };
            let first = rows(&f);
            assert_eq!(first.len(), 3);
            for ((_, name, help), (way, _)) in first.iter().zip(SAME) {
                assert_eq!(name, "same.txt");
                let said = help.starts_with("in ");
                assert_eq!(said, !way.is_empty(), "{help}");
                assert!(way.is_empty() || help.starts_with(&words::found_in(way)))
            }
            // A client opens the one it has read, and no other.
            asked(&mut f, first[2].0, Verb::Choose);
            let folder = f.pane().folder.as_ref().unwrap();
            let picked = folder.picked().into_iter().map(|i| folder.path_of(i));
            let picked: Vec<PathBuf> = picked.collect();
            assert_eq!(picked, [PathBuf::from(r"C:\work\Photos\2024\same.txt")]);
            // The next search counts from the beginning. Who still has a
            // number of the last one reaches nobody with it.
            f.act(Deed::Refresh);
            let ticket = sought(&mut f);
            found(&mut f, ticket, &SAME[1..], true);
            let next = rows(&f);
            assert_eq!(next.len(), 2);
            assert!(next.iter().all(|n| first.iter().all(|o| o.0 != n.0)));
            let chosen = |f: &Files| f.pane().folder.as_ref().unwrap().picked();
            let before = chosen(&f);
            asked(&mut f, first[1].0, Verb::Choose);
            assert_eq!(chosen(&f), before)
        })
    }
    /// Its letters stand the other way round for whoever sees them, and
    /// nobody hears that.
    #[test]
    fn a_name_that_hides_something_says_so() {
        super::super::stage::on_stage(|| {
            let f = window(r"C:\Photos", &[("cute\u{202e}gpj.exe", 1, 1, 0)]);
            let t = tree(&f, (0, 0));
            let row = t.items.iter().find(|e| e.id & ROW != 0).unwrap();
            assert!(row.help.starts_with(&words::hides_signs("exe")))
        })
    }
    /// The lists under the arrows and the header, opened by a client.
    #[test]
    fn a_list_under_a_button_is_read_and_answered() {
        super::super::stage::on_stage(read_the_lists)
    }
    fn read_the_lists() {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let mut f = Files::new(shared, Rc::new(Renderer::new().unwrap()));
        f.show(&Place::Home.path(), vec![]);
        f.show(&Place::Pc.path(), vec![]);
        f.lay();
        let read = |f: &Files, spot: Spot| {
            let t = tree(f, (0, 0));
            let mut items = t.items.into_iter();
            (items.find(|e| Some(e.id) == number(spot)), t.focus)
        };
        // Nothing lies ahead, so that arrow opens nothing.
        assert_eq!(read(&f, Spot::Forward).0.unwrap().open, None);
        assert_eq!(read(&f, Spot::Back).0.unwrap().open, Some(false));
        let back = number(Spot::Back).unwrap();
        asked(&mut f, back, Verb::Open(true));
        f.lay();
        let (line, focus) = read(&f, Spot::Choice(0));
        let line = line.unwrap();
        assert_eq!((&*line.name, &*line.help), ("Home", "Home"));
        assert_eq!((line.chosen, focus), (Some(true), Some(line.id)));
        assert_eq!(read(&f, Spot::Back).0.unwrap().open, Some(true));
        let name = |f: &Files| {
            let t = tree(f, (0, 0));
            t.items
                .into_iter()
                .find(|e| e.id == CHOICES)
                .map(|e| e.name)
        };
        assert_eq!(name(&f).as_deref(), Some(words::VISITS.0));
        asked(&mut f, back, Verb::Open(false));
        f.lay();
        assert_eq!((name(&f), read(&f, Spot::Back).1), (None, Some(back)));
        asked(&mut f, back, Verb::Open(true));
        f.lay();
        asked(&mut f, line.id, Verb::Press);
        assert_eq!(f.pane().path, Place::Home.path())
    }
}
