//! What stands in the menu: our rows for each thing it can be for, those of
//! other programs, the pages behind them, and what typing finds.
use super::*;
use crate::Files;

/// More files than this are not handed to other programs.
const MANY: usize = 5000;
/// Programs and scripts Windows starts as an administrator when asked.
const PROGRAMS: [&str; 6] = ["exe", "com", "bat", "cmd", "msc", "cpl"];

impl Row {
    fn new(
        what: Do,
        name: impl Into<Cow<'static, str>>,
        mark: impl Into<Mark>,
        keys: &'static str,
    ) -> Self {
        Self {
            what,
            name: name.into(),
            mark: mark.into(),
            keys,
            group: false,
            trail: Trail::None,
            danger: false,
            twice: false,
            stand: Stand::Ready,
            aside: Cow::Borrowed(""),
        }
    }
    fn act(act: Act, glyph: Glyph) -> Self {
        Self::new(Do::Act(act), words::act(act), glyph, words::act_keys(act))
    }
    fn page(page: Page, name: impl Into<Cow<'static, str>>, mark: impl Into<Mark>) -> Self {
        Self {
            trail: Trail::More,
            ..Self::new(Do::Page(page), name, mark, "")
        }
    }
    /// Room for a row that is not known yet.
    fn kept() -> Self {
        Self {
            stand: Stand::Kept,
            ..Self::new(Do::Nothing, "", Mark::None, "")
        }
    }
    fn of(t: &Their, path: &[String], asked: Asked) -> Self {
        let mark = t.icon.clone().map_or(Mark::None, Mark::Image);
        let mut row = if t.more.is_empty() {
            Self::new(Do::Theirs(t.id), t.name.clone(), mark, "")
        } else {
            let path = path.iter().chain([&t.name]).cloned().collect();
            Self::page(Page::Theirs(path), t.name.clone(), mark)
        };
        if let Some(on) = t.on {
            row.trail = Trail::Check(on)
        }
        row.group = t.group;
        row.stand = match (t.off, asked) {
            (_, Asked::Waits) if t.id == 0 => Stand::Soon,
            (true, _) => Stand::Off,
            _ => Stand::Ready,
        };
        row
    }
    /// What fits what was typed best comes first. None fits not at all.
    fn fits(&self, typed: &str) -> Option<u8> {
        let name = self.name.to_lowercase();
        let mut words = name.split(|c: char| !c.is_alphanumeric());
        if name.starts_with(typed) {
            Some(0)
        } else if words.any(|w| w.starts_with(typed)) {
            Some(1)
        } else {
            name.contains(typed).then_some(2)
        }
    }
}
impl From<Glyph> for Mark {
    fn from(g: Glyph) -> Self {
        Self::Glyph(g)
    }
}
/// Rows in groups, with a line between them. An empty group leaves none.
fn groups<const N: usize>(all: [Vec<Row>; N]) -> Vec<Row> {
    let mut out: Vec<Row> = vec![];
    for mut group in all {
        if let Some(first) = group.first_mut() {
            first.group = !out.is_empty()
        }
        out.append(&mut group)
    }
    out
}
/// Keep a row only where somebody would carry it out.
fn only_if(is: bool, row: Row) -> Option<Row> {
    is.then_some(row)
}

/// Their numbers are of a question that is over.
pub(super) fn forget(all: &mut [Their]) {
    for t in all {
        t.id = 0;
        forget(&mut t.more)
    }
}
/// The rows other programs added the last time, with what they say now. One
/// that is still there keeps its place, whatever came or went beside it.
/// Until `all` have answered, one that is not there may still come.
pub(super) fn settle(old: Vec<Their>, mut new: Vec<Their>, all: bool) -> Vec<Their> {
    let mut out: Vec<Their> = vec![];
    for was in old {
        match new.iter().position(|n| n.name == was.name) {
            Some(i) => {
                let mut now = new.remove(i);
                now.icon = now.icon.or(was.icon);
                out.push(now)
            }
            None if !all => out.push(was),
            None => out.push(Their {
                id: 0,
                off: true,
                more: vec![],
                ..was
            }),
        }
    }
    if !all {
        out.extend(new);
        return out;
    }
    let mut new = new.into_iter();
    for gone in out.iter_mut().filter(|t| t.id == 0) {
        match new.next() {
            Some(n) => *gone = n,
            None => break,
        }
    }
    out.extend(new);
    // At the end nothing below has to be held in its place.
    while out.last().is_some_and(|t| t.id == 0) {
        out.pop();
    }
    out
}

fn of_files(p: &Picked, can: Can) -> Vec<Row> {
    let guest = can.guest && p.count() <= MANY;
    let one = p.count() == 1;
    let folder = one && p.folders == 1;
    let file = one && p.folders == 0;
    let program = file && p.ending().is_some_and(|e| PROGRAMS.contains(&e));
    let open = if folder {
        vec![
            Row::new(Do::Open, words::OPEN, Glyph::FolderOpen, words::OPEN_KEYS),
            Row::new(
                Do::OpenTab,
                words::OPEN_TAB,
                Glyph::Plus,
                words::OPEN_TAB_KEYS,
            ),
            Row::new(Do::OpenWindow, words::OPEN_WINDOW, Glyph::Window, ""),
        ]
    } else if p.files() == 0 {
        vec![Row::new(
            Do::Open,
            words::OPEN_TABS,
            Glyph::FolderOpen,
            words::OPEN_KEYS,
        )]
    } else {
        [
            Some(Row::new(
                Do::Open,
                words::OPEN,
                Glyph::External,
                words::OPEN_KEYS,
            )),
            only_if(
                file && !program && guest,
                Row::page(Page::With, words::OPEN_WITH, Glyph::Grid),
            ),
            only_if(
                program && guest,
                Row::new(Do::Admin, words::ADMIN, Glyph::Shield, ""),
            ),
        ]
        .into_iter()
        .flatten()
        .collect()
    };
    // Its keys put things into the folder that is open, not into this one.
    let into = Row {
        keys: "",
        ..Row::act(Act::Paste, Glyph::Paste)
    };
    let path = if one {
        words::COPY_PATH
    } else {
        words::COPY_PATHS
    };
    let reveal = only_if(
        p.is_found() && !p.scattered,
        Row::new(Do::Deed(Deed::Reveal), words::REVEAL, Glyph::Folder, ""),
    );
    let open = open.into_iter().chain(reveal).collect();
    groups([
        open,
        [
            only_if(can.change, Row::act(Act::Cut, Glyph::Cut)),
            only_if(can.copy, Row::act(Act::Copy, Glyph::Copy)),
            only_if(folder && can.change && can.paste, into),
            Some(copy_path(path, "Ctrl+Shift+C")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        [
            only_if(can.rename, Row::act(Act::Rename, Glyph::Pencil)),
            only_if(can.change, Row::act(Act::Recycle, Glyph::Trash)),
            only_if(
                can.change,
                Row {
                    danger: true,
                    twice: true,
                    ..Row::act(Act::Delete, Glyph::Close)
                },
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
        [
            only_if(
                guest && p.folders == 0,
                Row::new(Do::Share, words::SHARE, Glyph::Share, ""),
            ),
            only_if(folder, terminal()),
            only_if(guest, properties(words::PROPERTIES_KEYS)),
        ]
        .into_iter()
        .flatten()
        .collect(),
        // Windows' menu is always that of one folder.
        only_if(guest && !p.scattered, whole())
            .into_iter()
            .collect(),
    ])
}
fn terminal() -> Row {
    Row::new(Do::Terminal, words::TERMINAL, Glyph::Terminal, "")
}
fn properties(keys: &'static str) -> Row {
    Row::new(Do::Properties, words::PROPERTIES, Glyph::Sliders, keys)
}
fn whole() -> Row {
    Row::new(Do::Whole, words::MORE, Glyph::More, "")
}
fn copy_path(name: &'static str, keys: &'static str) -> Row {
    Row::new(Do::CopyPath, name, Glyph::Identifier, keys)
}
fn refresh() -> Row {
    let keys = crate::words::deed(Deed::Refresh).1;
    let what = Do::Deed(Deed::Refresh);
    Row::new(what, words::REFRESH, Glyph::Restart, keys)
}
/// Nobody can take that back, and whoever does it asks first.
fn empty_bin() -> Row {
    Row {
        danger: true,
        ..Row::act(Act::EmptyBin, Glyph::Trash)
    }
}
/// What is chosen in the bin. It goes by where it was, and nothing is done
/// with it there but to bring it back.
fn of_binned(p: &Picked, can: Can) -> Vec<Row> {
    let path = match p.count() {
        1 => words::COPY_PATH,
        _ => words::COPY_PATHS,
    };
    let back = only_if(can.bin, Row::act(Act::Restore, Glyph::Return));
    groups([
        back.into_iter().collect(),
        vec![copy_path(path, "Ctrl+Shift+C")],
    ])
}
fn of_bin(can: Can) -> Vec<Row> {
    groups([
        vec![Row::page(Page::Sort, words::SORT, Glyph::Down), refresh()],
        only_if(can.bin, empty_bin()).into_iter().collect(),
    ])
}
fn of_dropped(verbs: &[Verb]) -> Vec<Row> {
    let row = |v: &Verb| {
        let glyph = match v {
            Verb::Copy => Glyph::Plus,
            Verb::Link => Glyph::External,
            Verb::Move | Verb::Bin => Glyph::Right,
        };
        Row::new(Do::Drop(*v), words::drop_here(*v), glyph, "")
    };
    groups([
        verbs.iter().map(row).collect(),
        vec![Row::new(Do::Leave, words::CANCEL, Glyph::Close, "Esc")],
    ])
}
/// What a menu for this can hold of ours. A key does what its row does, and
/// nothing where there is none.
pub(super) fn own(files: &Files, on: &On) -> Vec<Row> {
    // Nothing is written on a page.
    let can = Can {
        rename: files.can.rename && !files.has_page(),
        ..files.can
    };
    match on {
        On::Files(p) => of_files(p, can),
        On::Binned(p) => of_binned(p, can),
        On::Folder(_) if on.place() == Some(Place::Bin) => of_bin(can),
        On::Folder(_) => of_folder(files, can, false),
        On::Found(_) => of_folder(files, can, true),
        On::Place(_) => of_place(on.place(), can),
        On::Tab(i, _) => of_tab(files, *i, on.place().is_none()),
        On::Dropped(_, verbs) => of_dropped(verbs),
    }
}
/// `found` where it is no folder, but what was found below one. Nothing can be
/// put there, and the rows for that say so.
fn of_folder(files: &Files, can: Can, found: bool) -> Vec<Row> {
    let into = |act, glyph| match found {
        true => Row {
            stand: Stand::Off,
            keys: "",
            aside: words::NOT_FOUND.into(),
            ..Row::act(act, glyph)
        },
        false => Row::act(act, glyph),
    };
    let guest = can.guest && !found;
    let hidden = Row {
        trail: Trail::Check(files.choices().hidden),
        ..Row::new(
            Do::Deed(Deed::Hidden),
            words::HIDDEN,
            Glyph::Eye,
            crate::words::deed(Deed::Hidden).1,
        )
    };
    groups([
        vec![
            Row::page(Page::Sort, words::SORT, Glyph::Down),
            hidden,
            refresh(),
        ],
        [
            only_if(can.change && can.paste, into(Act::Paste, Glyph::Paste)),
            only_if(can.change, into(Act::NewFolder, Glyph::Folder)),
            only_if(files.can(Deed::Undo), turn(files, false)),
            only_if(files.can(Deed::Redo), turn(files, true)),
        ]
        .into_iter()
        .flatten()
        .collect(),
        [
            Some(copy_path(words::COPY_PATH, "Ctrl+Shift+C")),
            Some(terminal()),
            only_if(can.guest, properties(words::PROPERTIES_KEYS)),
        ]
        .into_iter()
        .flatten()
        .collect(),
        only_if(guest, whole()).into_iter().collect(),
    ])
}
/// A step back, or forward again. It says what that is about.
fn turn(files: &Files, redo: bool) -> Row {
    let deed = if redo { Deed::Redo } else { Deed::Undo };
    let name = files
        .turns
        .as_ref()
        .and_then(|t| t[usize::from(redo)].clone());
    let name = name.map_or(Cow::Borrowed(words::UNDO), Cow::Owned);
    let mark = match redo {
        true => Mark::None,
        false => Mark::Glyph(Glyph::Return),
    };
    Row::new(Do::Deed(deed), name, mark, crate::words::deed(deed).1)
}
fn of_place(place: Option<Place>, can: Can) -> Vec<Row> {
    let open = vec![
        Row::new(Do::Open, words::OPEN, Glyph::FolderOpen, ""),
        Row::new(Do::OpenTab, words::OPEN_TAB, Glyph::Plus, ""),
        Row::new(Do::OpenWindow, words::OPEN_WINDOW, Glyph::Window, ""),
    ];
    if let Some(place) = place {
        let empty = only_if(place == Place::Bin && can.bin, empty_bin());
        return groups([open, empty.into_iter().collect()]);
    }
    groups([
        open,
        [
            // The keys for these are about what is chosen in the folder.
            Some(copy_path(words::COPY_PATH, "")),
            Some(terminal()),
            only_if(can.guest, properties("")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        only_if(can.guest, whole()).into_iter().collect(),
    ])
}
/// `has_path` where it shows a folder that other programs find as well.
fn of_tab(files: &Files, tab: usize, has_path: bool) -> Vec<Row> {
    let n = files.tabs.len();
    let here = files.tab == tab;
    let keys = |deed| crate::words::deed(deed).1;
    groups([
        [
            Some(Row::new(
                Do::Deed(Deed::NewTab),
                words::NEW_TAB,
                Glyph::Plus,
                keys(Deed::NewTab),
            )),
            only_if(
                files.can_reopen(),
                Row::new(
                    Do::Deed(Deed::ReopenTab),
                    words::REOPEN,
                    Glyph::Reply,
                    keys(Deed::ReopenTab),
                ),
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
        [
            only_if(
                n > 1,
                Row::new(Do::TabWindow, words::TAB_WINDOW, Glyph::Window, ""),
            ),
            only_if(has_path, copy_path(words::COPY_PATH, "")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        [
            Some(Row::new(
                Do::CloseTab,
                words::CLOSE_TAB,
                Glyph::Close,
                if here { keys(Deed::CloseTab) } else { "" },
            )),
            only_if(
                n > 1,
                Row::new(Do::CloseOthers, words::CLOSE_OTHERS, Mark::None, ""),
            ),
            only_if(
                tab + 1 < n,
                Row::new(Do::CloseRight, words::CLOSE_RIGHT, Mark::None, ""),
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
    ])
}

impl Menu {
    /// The menu a window opens. `last` is what other programs added the last
    /// time to something of this kind, and nothing when nobody has been asked.
    pub fn new(files: &Files, wish: Wish, mut last: Option<Vec<Their>>) -> Self {
        if let Some(last) = &mut last {
            // A row whose program no longer had it is not shown once more.
            last.retain(|t| t.id != 0);
            forget(last)
        }
        let own = own(files, &wish.on);
        let has = |what: &Do| own.iter().any(|r| r.what == *what);
        let asks = |is| if is { Asked::Waits } else { Asked::No };
        let mut menu = Self {
            asked: asks(has(&Do::Whole)),
            with_asked: asks(has(&Do::Page(Page::With))),
            kept: if last.is_none() { KEPT } else { 0 },
            theirs: last.filter(|_| has(&Do::Whole)).unwrap_or_default(),
            by_keys: wish.keys,
            wish,
            own,
            left: vec![],
            with: vec![],
            sort: files.pane().sort().by,
            pages: vec![],
            typed: String::new(),
            rows: vec![],
            at: None,
            pressed: None,
            armed: None,
            waits: None,
            room: f32::MAX,
            scroll: 0.,
            now: files.now,
            since: files.now,
            pointer: None,
            came: f64::NEG_INFINITY,
            turned: f64::NEG_INFINITY,
            highlight: Spring::default(),
            press: Spring::default(),
            flood: Spring::default(),
            shown: 0.,
        };
        menu.fill();
        if menu.by_keys {
            menu.choose(Some(0))
        }
        if let Some(act) = menu.wish.asks {
            let is = |r: &Row| r.what == Do::Act(act);
            if let Some(i) = menu.rows.iter().position(is) {
                menu.take(i);
            }
        }
        menu
    }
    fn back(&self) -> Row {
        Row::new(Do::Back, words::BACK, Glyph::Left, "")
    }
    pub(super) fn page_rows(&self) -> Vec<Row> {
        let Some(page) = self.page() else {
            let mut rows = self.own.clone();
            let (shown, rest) = self.first_theirs();
            rows.extend(shown);
            if !rest.is_empty() {
                let name = words::rest(rest.len());
                rows.push(Row::page(Page::Rest, name, Mark::None))
            }
            return rows;
        };
        let mut rows = vec![self.back()];
        let behind = match page {
            Page::With => self.with_rows(),
            Page::Sort => self.sort_rows(),
            Page::Rest => self.first_theirs().1,
            Page::Theirs(path) => {
                let all = self.within(path).iter();
                all.map(|t| Row::of(t, path, self.asked)).collect()
            }
        };
        rows.extend(behind);
        if let Some(first) = rows.get_mut(1) {
            first.group = true
        }
        rows
    }
    /// What a row of another program opens.
    fn within(&self, path: &[String]) -> &[Their] {
        let mut all = &self.theirs[..];
        for name in path {
            match all.iter().find(|t| t.name == *name) {
                Some(t) => all = &t.more,
                None => return &[],
            }
        }
        all
    }
    fn their_rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = match self.asked {
            Asked::No => return vec![],
            asked => self
                .theirs
                .iter()
                .map(|t| Row::of(t, &[], asked))
                .map(|r| Row { group: false, ..r })
                .collect(),
        };
        if self.asked == Asked::Waits {
            rows.extend((rows.len()..self.kept).map(|_| Row::kept()));
            return rows;
        }
        let left = self.left.iter().enumerate();
        rows.extend(
            left.map(|(i, name)| Row::new(Do::Again(i), words::left_out(name), Glyph::Restart, "")),
        );
        rows
    }
    /// The rows of other programs that have room on the first page, and those
    /// that have not.
    fn first_theirs(&self) -> (Vec<Row>, Vec<Row>) {
        let mut rows = self.their_rows();
        let lines = self.own.iter().filter(|r| r.group).count() + 1;
        let used = 2. * EDGE + self.own.len() as f32 * PITCH + lines as f32 * LINE;
        let fit = ((self.room - used) / PITCH).clamp(1., SHOWN as f32) as usize;
        let rest = if rows.len() > fit {
            // The one that leads to them takes a place as well.
            rows.split_off(fit - 1)
        } else {
            vec![]
        };
        if let Some(first) = rows.first_mut() {
            first.group = true
        }
        (rows, rest)
    }
    fn with_rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = match self.with_asked {
            Asked::Waits => (0..KEPT).map(|_| Row::kept()).collect(),
            _ => self
                .with
                .iter()
                .map(|w| {
                    let mark = w.icon.clone().map_or(Mark::None, Mark::Image);
                    let aside = if w.usual { words::USUAL } else { "" };
                    Row {
                        aside: aside.into(),
                        ..Row::new(Do::With(w.id), w.name.clone(), mark, "")
                    }
                })
                .collect(),
        };
        rows.push(Row {
            group: true,
            ..Row::new(Do::Choose, words::CHOOSE, Glyph::Grid, "")
        });
        rows
    }
    fn sort_rows(&self) -> Vec<Row> {
        let bin = self.wish.on.place() == Some(Place::Bin);
        [By::Name, By::From, By::Modified, By::Kind, By::Size]
            .into_iter()
            .filter(|by| bin || *by != By::From)
            .map(|by| Row {
                trail: Trail::Radio(by == self.sort),
                ..Row::new(
                    Do::Deed(Deed::Sort(by)),
                    crate::words::column(by, bin),
                    Mark::None,
                    "",
                )
            })
            .collect()
    }
    /// Every row that fits what was typed, from whatever page it is on.
    pub(super) fn found(&self) -> Vec<Row> {
        fn deep(all: &[Their], path: &mut Vec<String>, asked: Asked, out: &mut Vec<Row>) {
            for t in all {
                let aside = path.last().map_or(String::new(), |p| words::on(p));
                out.push(Row {
                    aside: aside.into(),
                    ..Row::of(t, path, asked)
                });
                path.push(t.name.clone());
                deep(&t.more, path, asked, out);
                path.pop();
            }
        }
        let mut all = self.own.clone();
        for (page, name, rows) in [
            (Page::Sort, words::SORT, self.sort_rows()),
            (Page::With, words::OPEN_WITH, self.with_rows()),
        ] {
            if self.own.iter().any(|r| r.what == Do::Page(page.clone())) {
                all.extend(rows.into_iter().map(|r| Row {
                    aside: words::on(name).into(),
                    ..r
                }))
            }
        }
        deep(&self.theirs, &mut vec![], self.asked, &mut all);
        let typed = self.typed.to_lowercase();
        let mut found: Vec<(u8, Row)> = all
            .into_iter()
            .filter(|r| r.stand != Stand::Kept)
            .filter_map(|r| Some((r.fits(&typed)?, r)))
            .collect();
        found.sort_by_key(|f| f.0);
        if found.is_empty() {
            let none = Row::new(Do::Nothing, words::NO_MATCH, Mark::None, "");
            return vec![Row {
                stand: Stand::Off,
                ..none
            }];
        }
        found
            .into_iter()
            .map(|(_, r)| Row { group: false, ..r })
            .collect()
    }
}
