//! The menu of a right click, of the menu key and of Shift+F10: what stands
//! in it, where, and what the pointer and the keys do to it. It knows no
//! window of Windows' and calls no other program. What was chosen comes out
//! as a [`Do`].
//!
//! Our own rows stand first and are there with the first picture. What other
//! programs add comes last, into rows that are kept for it: whenever their
//! answer comes, nothing that is already shown moves.
use crate::{Deed, Folder, Key, Mods, Rect, Verb};
use platform_win::listing::{Binned, By, Listing, Place, FOLDER};
use render::{Glyph, Image, Spring};
use std::{
    borrow::Cow,
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};

mod here;
mod look;
#[cfg(test)]
mod review;
mod rows;
#[cfg(test)]
mod tests;
pub mod words;
pub use here::is_able;
pub use look::MenuSkin;

/// Files and folders that are chosen in a folder. Their names are written out
/// only when somebody needs them: there may be a hundred thousand.
#[derive(Clone, Debug)]
pub struct Picked {
    /// The folder all of them lie in. Where a search has found them in
    /// several, the one that was looked through.
    pub folder: PathBuf,
    /// They lie in several folders, so none of them is said by that one and a
    /// name.
    pub scattered: bool,
    /// The folder that was read, or looked through.
    top: PathBuf,
    list: Arc<Listing>,
    rows: Vec<u32>,
    pub folders: usize,
    /// Those that were given another name since the folder was read.
    called: HashMap<u32, OsString>,
}
impl Picked {
    pub fn new(top: PathBuf, list: Arc<Listing>, rows: Vec<u32>) -> Self {
        let is_folder = |i: &&u32| list.is(**i as usize, FOLDER);
        let folders = rows.iter().filter(is_folder).count();
        let within = |i: &u32| list.folder(*i as usize);
        let first = rows.first().filter(|_| list.is_search());
        let scattered = first.is_some_and(|f| rows.iter().any(|i| within(i) != within(f)));
        let folder = match first.filter(|_| !scattered) {
            Some(i) => list.folder_in(&top, *i as usize),
            None => top.clone(),
        };
        Self {
            folder,
            scattered,
            top,
            list,
            rows,
            folders,
            called: HashMap::new(),
        }
    }
    /// What is chosen in an open folder.
    fn of(f: &Folder, rows: Vec<u32>) -> Self {
        let called = |i: &u32| Some((*i, f.called.get(i)?.name.clone().into()));
        let called = rows.iter().filter_map(called).collect();
        Self {
            called,
            ..Self::new(f.path.clone(), f.list.clone(), rows)
        }
    }
    fn name(&self, i: u32) -> OsString {
        let called = self.called.get(&i).cloned();
        called.unwrap_or_else(|| self.list.part(i as usize))
    }
    /// One file that is in no list of a folder: it stands on a page.
    fn one(path: &Path) -> Option<Self> {
        let list = Listing::sample([(path.file_name()?.to_str()?, 0, 0, 0)]);
        Some(Self::new(path.parent()?.into(), Arc::new(list), vec![0]))
    }
    pub fn count(&self) -> usize {
        self.rows.len()
    }
    /// A search has found them.
    pub fn is_found(&self) -> bool {
        self.list.is_search()
    }
    pub fn files(&self) -> usize {
        self.rows.len() - self.folders
    }
    /// What they are called in [`folder`](Self::folder). None where they lie in
    /// several: a name would not say which of two is meant.
    pub fn names(&self) -> Option<Vec<OsString>> {
        let names = || self.rows.iter().map(|i| self.name(*i)).collect();
        (!self.scattered).then(names)
    }
    /// Where they are. What lies in the bin goes by where it was.
    pub fn paths(&self) -> Vec<PathBuf> {
        let path = |i: &u32| match self.list.binned(*i as usize) {
            Some(binned) => binned.from.clone(),
            None => {
                let folder = self.list.folder_in(&self.top, *i as usize);
                folder.join(self.name(*i))
            }
        };
        self.rows.iter().map(path).collect()
    }
    fn binned(&self) -> Vec<Binned> {
        let binned = |i: &u32| self.list.binned(*i as usize).cloned();
        self.rows.iter().filter_map(binned).collect()
    }
    /// The ending all of them share, in lower case. None where they differ.
    pub fn ending(&self) -> Option<&str> {
        let kind = |i: u32| self.list.kind(i as usize);
        let first = kind(*self.rows.first()?);
        let same = self.folders == 0 && self.rows.iter().all(|i| kind(*i) == first);
        same.then(|| self.list.extension(first))
    }
}
/// What the menu is for.
#[derive(Clone, Debug)]
pub enum On {
    Files(Picked),
    /// What is chosen in the bin. Nothing opens, changes or shares it there.
    Binned(Picked),
    /// The empty space of a folder, or of the bin.
    Folder(PathBuf),
    /// The empty space among what a search has found below this folder. It is
    /// no folder that something could be put into.
    Found(PathBuf),
    /// A folder or a drive at the side or on a page, or one of the places.
    Place(PathBuf),
    /// A tab by its place, and the folder it shows.
    Tab(usize, PathBuf),
    /// Files that the right button let go over this folder, and what can be
    /// done with them there.
    Dropped(PathBuf, Vec<Verb>),
}
impl On {
    /// The one folder it is about: the one files are in, or itself.
    pub fn folder(&self) -> &PathBuf {
        match self {
            On::Files(p) | On::Binned(p) => &p.folder,
            On::Folder(p) | On::Found(p) | On::Place(p) | On::Tab(_, p) | On::Dropped(p, _) => p,
        }
    }
    /// Everything it is about.
    pub fn paths(&self) -> Vec<PathBuf> {
        match self {
            On::Files(p) | On::Binned(p) => p.paths(),
            _ => vec![self.folder().clone()],
        }
    }
    /// The place that it is, or is in, where that is no folder on a drive.
    /// Another program could not follow there, so it is never asked.
    pub fn place(&self) -> Option<Place> {
        Place::of(self.folder())
    }
}
/// A menu somebody asks for.
#[derive(Clone, Debug)]
pub struct Wish {
    pub on: On,
    /// What it opens beside, in units of the window: the point under the
    /// pointer, or the row or control the keyboard is on.
    pub at: Rect,
    /// It was asked for with the keyboard, which then has the first row.
    pub keys: bool,
    /// Windows' own menu at once, for Shift was held.
    pub whole: bool,
    /// The keys for this row were pressed. It asks to be pressed twice, so
    /// the menu opens with it, waiting for the second time.
    pub asks: Option<Act>,
}
/// What there is somebody for. A row nobody would carry out does not stand in
/// a menu, and its key does nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// Files can be put on the clipboard as copies.
    pub copy: bool,
    /// There is a process that changes files.
    pub change: bool,
    pub rename: bool,
    /// What lies in the bin can be put back, and the bin be emptied.
    pub bin: bool,
    /// The clipboard holds files that can be put into a folder.
    pub paste: bool,
    /// The code of other makers can be run, in a process of its own.
    pub guest: bool,
}
/// What only the one process that changes files may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Cut(Vec<PathBuf>),
    Copy(Vec<PathBuf>),
    /// Put what is on the clipboard into a folder.
    Paste(PathBuf),
    /// Files, and what each is to be called, as one change that one step back
    /// undoes. Some may get the name another one of them has now. What came
    /// of it is told by [`Files::renamed`](crate::Files::renamed) with this
    /// number.
    Rename(u64, Vec<(PathBuf, String)>),
    Recycle(Vec<PathBuf>),
    /// For good. It was pressed for twice.
    Delete(Vec<PathBuf>),
    /// Make a folder in this one.
    NewFolder(PathBuf),
    /// These come out of the bin, each to where it was.
    Restore(Vec<Binned>),
    /// All that lies in the bin of this user goes for good. Whoever does it
    /// asks the user before.
    EmptyBin,
}
/// Why a file has not got its new name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another one has it.
    Taken,
    /// A program is using the file.
    Busy,
    Denied,
    /// The file is there no more.
    Missing,
    /// The drive takes no such name.
    Name,
    Other,
}
/// What the process with other makers' code does for a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// Start a program as an administrator. Windows asks for that.
    Admin(PathBuf),
    /// Windows' own choice of programs for a file.
    Choose(PathBuf),
    Share(Vec<PathBuf>),
    /// Windows' own window with what is known of them.
    Properties(Vec<PathBuf>),
}
/// The kinds of [`Change`], as rows and keys name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Cut,
    Copy,
    Paste,
    Rename,
    Recycle,
    Delete,
    NewFolder,
    Restore,
    EmptyBin,
}
/// Another page of the menu, in the place of the one before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// Open with.
    With,
    Sort,
    /// What had no room among the rows of other programs.
    Rest,
    /// What a row of another program opens, by the names that lead there.
    /// Their numbers change with every answer.
    Theirs(Vec<String>),
}
/// What a row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Open,
    OpenTab,
    OpenWindow,
    Deed(Deed),
    CloseTab,
    CloseOthers,
    CloseRight,
    TabWindow,
    Act(Act),
    /// Do this with the files that were let go.
    Drop(Verb),
    CopyPath,
    Terminal,
    Admin,
    /// Open with the program that has this number.
    With(u32),
    Choose,
    Share,
    Properties,
    /// Windows' whole menu, in the same place.
    Whole,
    /// Something another program does, by its number.
    Theirs(u32),
    /// Ask a program again that was left out, by its place among those.
    Again(usize),
    Page(Page),
    Back,
    /// The menu goes, and nothing else happens.
    Leave,
    Nothing,
}
#[derive(Clone, Debug, Default)]
pub enum Mark {
    #[default]
    None,
    Glyph(Glyph),
    /// Another program's own.
    Image(Arc<Image>),
}
/// What a row shows at its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trail {
    #[default]
    None,
    /// It opens another page.
    More,
    Check(bool),
    Radio(bool),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stand {
    #[default]
    Ready,
    /// It was there the last time. A press waits until its program has said
    /// that it still is.
    Soon,
    /// Its program says that it cannot be used now.
    Off,
    /// Room that is kept, and nothing in it yet.
    Kept,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub what: Do,
    pub name: Cow<'static, str>,
    pub mark: Mark,
    pub keys: &'static str,
    /// It begins a group: a line stands above it.
    pub group: bool,
    pub trail: Trail,
    /// It destroys something, and is drawn in rose.
    pub danger: bool,
    /// What it destroys cannot be had back, so it is pressed twice.
    pub twice: bool,
    pub stand: Stand,
    /// Quiet words at its end: the page it was found on, while someone types.
    pub aside: Cow<'static, str>,
}
/// Something another program adds.
#[derive(Clone, Debug, Default)]
pub struct Their {
    /// The number the process that asked it knows it by. Nought while it has
    /// not answered, and what is shown is from the last time.
    pub id: u32,
    pub name: String,
    pub icon: Option<Arc<Image>>,
    /// It is on or off, for one that says so.
    pub on: Option<bool>,
    pub off: bool,
    /// It opens these.
    pub more: Vec<Their>,
    /// It begins a group of its own.
    pub group: bool,
}
/// How far the question to other programs is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Asked {
    /// There is nobody to ask.
    #[default]
    No,
    Waits,
    Done,
}
/// A program a file can be opened with.
#[derive(Clone, Debug)]
pub struct With {
    pub id: u32,
    pub name: String,
    pub icon: Option<Arc<Image>>,
    /// Windows opens files of this type with it.
    pub usual: bool,
}
/// What comes of a key or a press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Stay,
    /// The menu goes, and nothing is done.
    Go,
    Do(Do),
}

pub const WIDTH: f32 = 304.;
/// How high a row is. The shell's own lists of this length have the same.
pub const PITCH: f32 = 32.;
/// Above the first row and below the last.
const EDGE: f32 = 8.;
/// What the line above a group takes.
const LINE: f32 = 9.;
/// Rows kept for other programs before anything is known of them.
const KEPT: usize = 3;
/// Rows of other programs that stand on the first page. The rest is a page
/// away.
const SHOWN: usize = 8;
/// Two presses closer together than this are one double click, and answer a
/// question that has not been read yet.
const ONE_PRESS: f64 = 0.45;
/// A row that has just come up under the pointer is not pressed by a hand
/// that was on its way already.
const FRESH: f64 = 0.25;
/// Whoever is asked for longer than this is said to be asked.
pub const SLOW: f64 = 0.3;

pub struct Menu {
    pub wish: Wish,
    /// Our own rows of the first page.
    own: Vec<Row>,
    theirs: Vec<Their>,
    /// So many rows are kept for them until all have answered.
    kept: usize,
    pub asked: Asked,
    /// Who did not answer, or ended, and is not asked any more.
    left: Vec<String>,
    with: Vec<With>,
    /// Whether the programs for Open with have been found.
    with_asked: Asked,
    sort: By,
    pages: Vec<Page>,
    /// What was typed to find a row.
    pub typed: String,
    /// The rows in sight.
    pub rows: Vec<Row>,
    /// The row that is chosen, by the pointer or the keyboard.
    pub at: Option<usize>,
    /// The keyboard chose it.
    pub by_keys: bool,
    pressed: Option<usize>,
    /// A row that waits for its second press, and since when.
    armed: Option<(usize, f64)>,
    /// A row that was pressed before its program had answered.
    waits: Option<String>,
    /// The highest the card may be.
    room: f32,
    scroll: f32,
    /// Where the pointer is on the card.
    pointer: Option<(f32, f32)>,
    /// When it opened, by the window's clock.
    pub now: f64,
    since: f64,
    /// When another row came up under the pointer, and when a page did.
    came: f64,
    turned: f64,
    highlight: Spring,
    press: Spring,
    flood: Spring,
    /// Seconds since the row under the plate was chosen or asked, for its
    /// mark.
    shown: f32,
}
impl Menu {
    /// Put the page together that is to be shown now.
    fn fill(&mut self) {
        self.rows = if self.typed.is_empty() {
            self.page_rows()
        } else {
            self.found()
        };
        let last = self.rows.len().checked_sub(1);
        self.at = self.at.and_then(|i| Some(i.min(last?)));
        self.scroll = self.scroll.clamp(0., self.most());
    }
    fn page(&self) -> Option<&Page> {
        self.pages.last()
    }
    /// The top of a row on the card, not yet scrolled.
    pub fn top(&self, i: usize) -> f32 {
        let lines = self.rows.iter().take(i + 1).filter(|r| r.group).count();
        // Nothing stands above the first row to part it from.
        let lines = lines - usize::from(self.rows.first().is_some_and(|r| r.group));
        EDGE + self.head() + i as f32 * PITCH + lines as f32 * LINE
    }
    /// What was typed stands above the rows.
    pub fn head(&self) -> f32 {
        if self.typed.is_empty() {
            0.
        } else {
            PITCH + 2.
        }
    }
    /// How high all of it is.
    fn whole(&self) -> f32 {
        match self.rows.len() {
            0 => 2. * EDGE + self.head() + PITCH,
            n => self.top(n - 1) + PITCH + EDGE,
        }
    }
    pub fn height(&self) -> f32 {
        self.whole().min(self.room).ceil()
    }
    fn most(&self) -> f32 {
        (self.whole() - self.height()).max(0.)
    }
    /// The highest the card may be from now on. Rows of other programs that
    /// have no room go behind one that leads to them.
    pub fn set_room(&mut self, room: f32) {
        self.room = room;
        self.fill()
    }
    /// A row as it is seen on the card. Those scrolled away have none.
    pub fn row_at(&self, i: usize) -> Rect {
        Rect::new(
            render::MENU_INSET,
            self.top(i) - self.scroll,
            WIDTH - 2. * render::MENU_INSET,
            PITCH,
        )
    }
    pub fn hit(&self, at: (f32, f32)) -> Option<usize> {
        let (from, to) = (EDGE / 2. + self.head(), self.height() - EDGE / 2.);
        if !(from..to).contains(&at.1) {
            return None;
        }
        (0..self.rows.len()).find(|i| self.row_at(*i).has(at))
    }
    /// Whether a row can be chosen at all.
    fn can(&self, i: usize) -> bool {
        self.rows
            .get(i)
            .is_some_and(|r| !matches!(r.stand, Stand::Off | Stand::Kept) && r.what != Do::Nothing)
    }
    pub fn is_armed(&self, i: usize) -> bool {
        self.armed.is_some_and(|a| a.0 == i)
    }
    /// It was pressed and waits for its program's word.
    pub fn is_waiting(&self) -> bool {
        self.waits.is_some()
    }

    /// The pointer is at a place on the card, or has left it. True when it
    /// looks different.
    pub fn moved(&mut self, at: Option<(f32, f32)>) -> bool {
        self.pointer = at;
        let over = at.and_then(|at| self.hit(at)).filter(|i| self.can(*i));
        if over == self.at || (over.is_none() && self.by_keys) || self.is_waiting() {
            return false;
        }
        self.by_keys = false;
        self.choose(over);
        true
    }
    fn choose(&mut self, to: Option<usize>) {
        if self.at.is_none() {
            if let Some(i) = to {
                // It comes up where it is needed, from nowhere else.
                self.highlight = Spring::new(self.top(i))
            }
        }
        if self.at != to {
            self.shown = 0.
        }
        self.at = to;
        if self.armed.is_some_and(|a| Some(a.0) != to) {
            self.armed = None
        }
    }
    /// Bring the keyboard to a row, as a screen reader does.
    pub fn reach(&mut self, i: usize) {
        self.by_keys = true;
        if self.can(i) {
            self.choose(Some(i));
            self.reveal()
        }
    }
    pub fn down(&mut self, at: (f32, f32)) {
        self.moved(Some(at));
        self.pressed = self.hit(at).filter(|i| self.can(*i))
    }
    pub fn up(&mut self, at: (f32, f32)) -> Said {
        let pressed = self.pressed.take();
        match self.hit(at).filter(|i| pressed == Some(*i)) {
            Some(i) => self.take(i),
            None => Said::Stay,
        }
    }
    pub fn wheel(&mut self, rows: f32) {
        self.scroll = (self.scroll + rows * PITCH).clamp(0., self.most())
    }
    /// A row was pressed, by whatever.
    pub fn take(&mut self, i: usize) -> Said {
        if !self.can(i) || self.is_waiting() {
            return Said::Stay;
        }
        let row = &self.rows[i];
        let own = self.pages.is_empty() && i < self.own.len();
        let came = if own {
            self.turned
        } else {
            self.turned.max(self.came)
        };
        if !self.by_keys && self.now - came < FRESH {
            return Said::Stay;
        }
        if row.stand == Stand::Soon {
            self.waits = Some(row.name.to_string());
            return Said::Stay;
        }
        if row.twice {
            match self.armed {
                Some((k, since)) if k == i => {
                    if self.now - since < ONE_PRESS {
                        return Said::Stay;
                    }
                }
                _ => {
                    self.choose(Some(i));
                    self.armed = Some((i, self.now));
                    self.shown = 0.;
                    return Said::Stay;
                }
            }
        }
        match row.what.clone() {
            Do::Page(page) => {
                self.turn(Some(page));
                Said::Stay
            }
            Do::Back => {
                self.turn(None);
                Said::Stay
            }
            Do::Leave => Said::Go,
            what => Said::Do(what),
        }
    }
    /// Go to another page, or back to the one before.
    fn turn(&mut self, to: Option<Page>) {
        let from = match to {
            Some(page) => {
                self.pages.push(page);
                None
            }
            None => self.pages.pop(),
        };
        self.typed.clear();
        self.armed = None;
        self.scroll = 0.;
        self.at = None;
        self.turned = self.now;
        self.fill();
        // Back at the row one came from, or on the first one behind Back.
        let came = |r: &Row| matches!(&r.what, Do::Page(p) if Some(p) == from.as_ref());
        let at = match from {
            Some(_) => self.rows.iter().position(came),
            None => (1..self.rows.len()).find(|i| self.can(*i)).or(Some(0)),
        };
        if self.by_keys {
            self.choose(at);
            self.reveal()
        } else {
            self.moved(self.pointer);
        }
    }
    /// The next row that can be chosen, from one end to the other and round.
    fn step(&mut self, by: isize) {
        let n = self.rows.len() as isize;
        let mut i = match (self.at, by > 0) {
            (Some(i), _) => i as isize,
            (None, true) => -1,
            (None, false) => n,
        };
        for _ in 0..n {
            i = (i + by).rem_euclid(n.max(1));
            if self.can(i as usize) {
                self.choose(Some(i as usize));
                break;
            }
        }
        self.reveal()
    }
    fn reveal(&mut self) {
        let Some(i) = self.at else { return };
        let (top, view) = (self.top(i), self.height());
        let (first, last) = (top - EDGE - self.head(), top + PITCH + EDGE - view);
        self.scroll = self.scroll.min(first).max(last).clamp(0., self.most())
    }
    pub fn key(&mut self, key: Key, m: Mods, again: bool) -> Said {
        self.by_keys = true;
        if let Some(i) = self.named(key, m) {
            self.choose(Some(i));
            self.reveal();
            return if again { Said::Stay } else { self.take(i) };
        }
        match key {
            Key::Down => self.step(1),
            Key::Up => self.step(-1),
            Key::Tab => self.step(if m.shift { -1 } else { 1 }),
            Key::Home | Key::PageUp => {
                self.at = None;
                self.step(1)
            }
            Key::End | Key::PageDown => {
                self.at = None;
                self.step(-1)
            }
            Key::Right => {
                let opens = |i: &usize| self.rows[*i].trail == Trail::More;
                if let Some(i) = self.at.filter(opens) {
                    return self.take(i);
                }
            }
            Key::Left if self.typed.is_empty() && !self.pages.is_empty() => self.turn(None),
            Key::Enter if !again => {
                if let Some(i) = self.at {
                    return self.take(i);
                }
            }
            Key::Escape if !self.typed.is_empty() => self.retype(String::new()),
            Key::Escape if !self.pages.is_empty() => self.turn(None),
            Key::Escape | Key::Menu | Key::F(10) => return Said::Go,
            Key::Backspace if !self.typed.is_empty() => {
                let mut typed = self.typed.clone();
                typed.pop();
                self.retype(typed)
            }
            Key::Backspace if !self.pages.is_empty() => self.turn(None),
            _ => {}
        }
        Said::Stay
    }
    /// The row that says it has these keys. They work here as in the window.
    fn named(&self, key: Key, m: Mods) -> Option<usize> {
        let keys = words::keys_of(key, m)?;
        let is = |i: &usize| self.rows[*i].keys == keys;
        (0..self.rows.len()).filter(|i| self.can(*i)).find(is)
    }
    /// A letter that was typed. A space by itself presses the row.
    pub fn letter(&mut self, c: char) -> Said {
        if c.is_control() {
            return Said::Stay;
        }
        self.by_keys = true;
        if c == ' ' && self.typed.is_empty() {
            return self.at.map_or(Said::Stay, |i| self.take(i));
        }
        self.retype(format!("{}{c}", self.typed));
        Said::Stay
    }
    /// Show what fits what was typed, the best of it chosen.
    fn retype(&mut self, typed: String) {
        self.typed = typed;
        self.armed = None;
        self.scroll = 0.;
        self.at = None;
        self.fill();
        let first = (0..self.rows.len()).find(|i| self.can(*i));
        self.choose(first)
    }

    /// Other programs have answered. The rows that were kept for them are
    /// filled, and none of those above moves. A row that was pressed before
    /// this is done now, if it is still there.
    pub fn answer(&mut self, found: Vec<Their>, left: Vec<String>) -> Said {
        self.take_up(found, left, true)
    }
    /// The same while some of them still take their time: all that is known
    /// so far. The others keep the room they had.
    pub fn answer_so_far(&mut self, found: Vec<Their>, left: Vec<String>) -> Said {
        self.take_up(found, left, false)
    }
    /// Ask once more. What stands there stays, and waits for its program.
    pub fn ask_again(&mut self) {
        rows::forget(&mut self.theirs);
        self.left.clear();
        // The one that is asked again may add something.
        self.kept = self.theirs.len() + 1;
        (self.asked, self.since) = (Asked::Waits, self.now);
        self.fill()
    }
    fn take_up(&mut self, found: Vec<Their>, left: Vec<String>, all: bool) -> Said {
        let before: Vec<Do> = self.rows.iter().map(|r| r.what.clone()).collect();
        self.theirs = rows::settle(std::mem::take(&mut self.theirs), found, all);
        self.left = left;
        if all {
            self.asked = Asked::Done
        }
        self.fill();
        let other = |i: usize| before.get(i) != self.rows.get(i).map(|r| &r.what);
        if self.pointer.and_then(|p| self.hit(p)).is_some_and(other) {
            self.came = self.now
        }
        // What the plate was on may be one that cannot be used.
        let at = self.at.filter(|i| self.can(*i));
        self.choose(at);
        if !self.by_keys {
            self.moved(self.pointer);
        }
        let Some(name) = self.waits.take() else {
            return Said::Stay;
        };
        let is = |r: &Row| r.name == name && r.stand == Stand::Ready;
        match self.rows.iter().position(is) {
            Some(i) => {
                self.came = f64::NEG_INFINITY;
                self.take(i)
            }
            None => {
                // Its program may still answer.
                self.waits = (!all).then_some(name);
                Said::Stay
            }
        }
    }
    /// The programs a file can be opened with.
    pub fn answer_with(&mut self, with: Vec<With>) {
        self.with = with;
        self.with_asked = Asked::Done;
        self.fill()
    }
    /// Whether anybody waits for the programs of Open with.
    pub fn wants_with(&self) -> bool {
        self.with_asked == Asked::Waits
    }
    /// Icons came after their rows.
    pub fn icon(&mut self, id: u32, icon: Arc<Image>) {
        fn find(all: &mut [Their], id: u32) -> Option<&mut Their> {
            for t in all {
                if t.id == id {
                    return Some(t);
                }
                if let Some(t) = find(&mut t.more, id) {
                    return Some(t);
                }
            }
            None
        }
        if let Some(t) = find(&mut self.theirs, id) {
            t.icon = Some(icon);
            self.fill()
        }
    }
    /// What other programs added, to be remembered for the next time.
    pub fn theirs(&self) -> &[Their] {
        &self.theirs
    }

    /// Move what is on its way for the next picture. True while there is more
    /// to come.
    pub fn update(&mut self, dt: f32, how: render::Manner, still: bool) -> bool {
        let down = self.pressed.is_some() || self.is_waiting();
        let to = self.at.map_or(self.highlight.x, |i| self.top(i));
        self.highlight.step(to, 52., dt, still)
            | self.press.step(if down { 1. } else { 0. }, 60., dt, still)
            | self.flood.fade(self.armed.is_some(), 0.2, 0.12, dt, still)
            | self.play(dt, how)
    }
    /// What a screen reader says of a row: its name, its keys, and what is to
    /// be known beside them.
    pub fn row_words(&self, i: usize) -> Option<(&str, &str, String)> {
        let row = self.rows.get(i)?;
        let name = match row.stand {
            Stand::Kept if i > 0 && self.rows[i - 1].stand == Stand::Kept => return None,
            Stand::Kept => words::ASKING,
            _ if self.is_armed(i) => words::ARMED,
            _ => &row.name,
        };
        let stand = match row.stand {
            Stand::Soon => words::SOON,
            Stand::Off if row.what != Do::Nothing => words::OFF,
            _ => "",
        };
        let more = [&*row.aside, stand].into_iter().filter(|w| !w.is_empty());
        let more: Vec<&str> = more.collect();
        Some((name, row.keys, more.join(", ")))
    }
    /// When it looks different although nothing happens.
    pub fn wake_at(&self) -> Option<f64> {
        let slow = self.since + SLOW;
        (self.asked == Asked::Waits && self.now < slow).then_some(slow)
    }
    /// It takes longer than anybody should have to wonder about.
    fn is_slow(&self) -> bool {
        self.asked == Asked::Waits && self.now >= self.since + SLOW
    }
}

/// Where a card of this size stands beside `at`, on a display whose free part
/// is `work`, and how much higher it may grow there. All in one unit. It opens
/// down and to the right, and to the other side where there is no room.
pub fn stand(at: Rect, (w, h): (f32, f32), work: Rect) -> ((f32, f32), f32) {
    // Beside a row the keyboard is on there is a little air.
    let air = if at.h > 0. { 2. } else { 0. };
    let left = if at.x + w <= work.right() {
        at.x
    } else {
        at.right() - w
    };
    let x = left.min(work.right() - w).max(work.x);
    let below = at.foot() + air;
    if below + h <= work.foot() {
        return ((x, below), work.foot() - below);
    }
    let above = at.y - air - h;
    if above >= work.y {
        // It may not grow here: that would be over the pointer.
        return ((x, above), h);
    }
    // Neither has room, so it stands beside the pointer from edge to edge.
    let high = h.min(work.h);
    let beside = if at.right() + w <= work.right() {
        at.right()
    } else {
        (at.x - w).max(work.x)
    };
    ((beside, work.foot() - high), high)
}
