//! The window as a screen reader has it. What is in sight is a list of
//! elements, built from the same places the pointer goes by. A folder of a
//! hundred thousand is handed over as it is, and its rows out of sight are
//! found and read one at a time on the reader's own thread.
use super::*;
use crate::access::{self, Element, Long, Sought, Tree, Verb, What};
use ::files::{
    batch::Press as Naming, ledger, preview::Press, Choice, Chosen, Deed, Folder, Reach, Section,
    Step,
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
/// The line about a job, the sheet with what it asks or tells, and the files
/// on that.
const JOB: i32 = 19;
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
        Spot::Naming => (30, 0, 0),
        Spot::Batch(Naming::Field(i)) => (31, 0, i),
        Spot::Batch(Naming::Old) => (32, 0, 0),
        Spot::Batch(Naming::Number) => (33, 0, 0),
        Spot::Batch(Naming::Cancel) => (34, 0, 0),
        Spot::Batch(Naming::Rename) => (35, 0, 0),
        Spot::Group(p, of) => (GROUP, p, of),
        Spot::Doing(step) => (38, 0, step_number(step)),
        Spot::Ledger(ledger::Press::Foot(i)) => (39, 0, i),
        Spot::Ledger(ledger::Press::Row(i)) => (40, 0, i),
        // As many kinds as a row has buttons.
        Spot::Ledger(ledger::Press::Act(row, k)) => (41 + k.min(7) as i32, 0, row),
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
        Step::Holder(i) => 7 + i,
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
/// come and go beside it.
fn row_number(list: &Listing, entry: u32, pane: usize) -> i32 {
    let own = match list.id(entry as usize) {
        0 => entry as u64,
        id => id,
    };
    ROW | if pane > 0 { PANE } else { 0 } | (own & 0x1fff_ffff) as i32
}

/// One pane's files as they stood.
struct Rows {
    pane: usize,
    list: Arc<Listing>,
    /// The few that are called otherwise by now.
    given: HashMap<u32, String>,
    rows: Arc<Vec<u32>>,
    chosen: Chosen,
    cut: Chosen,
    columns: Vec<By>,
    today: Moment,
    day_first: bool,
    whole_day: bool,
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
            given: f.given(),
            rows: f.rows.clone(),
            chosen: f.chosen.clone(),
            cut: f.cut.clone(),
            columns,
            today: files.today,
            day_first: shared.day_first,
            whole_day: shared.whole_day,
            px: files.px_of(p.shape),
            across: (!g.is_list()).then_some(g.across),
            runs: runs.collect(),
            places: OnceLock::new(),
        }
    }
    fn name(&self, entry: u32) -> Cow<'_, str> {
        match self.given.get(&entry) {
            Some(name) => name.into(),
            None => self.list.shown(entry as usize),
        }
    }
    fn row_of(&self, id: i32) -> Option<u32> {
        let all = self.places.get_or_init(|| {
            let mut all = HashMap::with_capacity(self.rows.len());
            for (row, i) in self.rows.iter().enumerate() {
                // Of two with one number the first counts, as everywhere.
                let number = row_number(&self.list, *i, self.pane);
                all.entry(number).or_insert(row as u32);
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
            is(FOLDER).then_some(words::FOLDER),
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
            ..blank(
                row_number(&self.list, entry, self.pane),
                Part::ListItem,
                self.name(entry),
            )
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
        Some(row_number(&self.list, *entry, self.pane))
    }
    fn chosen(&self, most: usize) -> Vec<i32> {
        if self.chosen.count() == 0 {
            return vec![];
        }
        let chosen = self.rows.iter().filter(|i| self.chosen.has(**i));
        let number = |i: &u32| row_number(&self.list, *i, self.pane);
        chosen.take(most).map(number).collect()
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
        Some(row_number(&self.list, *entry, self.pane))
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
        match spot {
            Spot::Tab(i) => e.chosen = Some(i == f.tab),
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
        let (Some(d), Some(line)) = (files.doing(), &files.layout.doing) else {
            return;
        };
        let mut e = blank(JOB, Part::Group, d.what.clone());
        e.help = words::DOING.into();
        e.value = (!d.far.is_empty()).then(|| d.far.clone());
        let job = self.put(0, e, line.at);
        self.controls(job, Part::Button, |s| matches!(s, Spot::Doing(_)))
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
                (_, Some(entry)) => Some(row_number(&folder.list, entry, pane)),
                _ => Some(LIST + pane as i32),
            },
            _ => number(Spot::Step(pane)),
        },
        ::files::Part::Filter => number(Spot::Filter(pane)),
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
        if w.tells.is_none() && access::is_followed(w.hwnd, w.files.active) {
            w.tells = Some(now() + TELL)
        }
    }
    pub fn tell(&mut self, i: usize) {
        let w = &mut self.windows[i];
        w.tells = None;
        if !access::is_followed(w.hwnd, w.files.active) {
            return;
        }
        let f = &w.files;
        access::hand(w.hwnd, tree(f, frame::on_screen(w.hwnd, (0, 0))));
        // A folder that came up, or what a filter left of it.
        let said = match f.state(f.at_pane()) {
            Some(state) => format!("{} {}", state.title, state.more),
            None => words::arrived(&f.title(f.tab), &f.status().0),
        };
        let of = (f.pane().path.clone(), f.pane().filter.text.clone());
        if w.said.as_ref() != Some(&of) {
            w.said = Some(of);
            if self.prefs.announce && f.active {
                access::say(w.hwnd, said.trim())
            }
        }
        // What came over the list, once it is known what is in it.
        let looked = f.view(true).filter(|v| !v.waits()).map(|v| v.spoken());
        if w.looked != looked {
            w.looked = looked;
            if let Some(said) = w.looked.as_ref().filter(|_| f.active) {
                access::say(w.hwnd, said)
            }
        }
        // What is wrong, about a name that is written or whatever was done,
        // and what a job asks, does and has done. How far it is changes all
        // the time and is only read.
        let asked = f.ledger().map(|l| match &l.say.rows[..] {
            [one] => format!("{}. {}. {}", l.say.title, one.name, one.more),
            _ => l.say.title.clone(),
        });
        let doing = || f.doing().map(|d| d.what.clone());
        let noted = match (f.naming(), f.batch()) {
            (Some(n), _) if n.note.is_some() => n.note.clone(),
            (_, Some(b)) if b.bad > 0 => Some(words::clashes(b.bad)),
            _ => f.note.clone().or(asked).or_else(doing),
        };
        if w.noted != noted {
            w.noted = noted;
            if let Some(said) = w.noted.as_ref().filter(|_| f.active) {
                access::say(w.hwnd, said)
            }
        }
    }
}
/// Do what a client asked of an element.
pub(super) fn asked(f: &mut Files, id: i32, verb: Verb) {
    if id & ROW != 0 {
        let pane = usize::from(id & PANE != 0);
        let folder = f.panes().get(pane).and_then(|p| p.folder.as_ref());
        let row = folder.and_then(|folder| {
            let is = |i: &u32| row_number(&folder.list, *i, pane) == id;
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
    use platform_win::listing::{Drive, DriveKind, Used};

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
