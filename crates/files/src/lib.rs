//! One window of Sable Files: what it shows, what a key or the pointer does
//! to that, and how it is drawn. It knows no window of Windows' and asks
//! nothing of a drive. What it wants done goes out as a [`Want`], and the
//! answer comes back by its ticket, whenever that is.
use platform_win::listing::{By, Ejected, Head, Listing, Moment, Place, Sort, Trouble};
use render::{Image, Renderer};
use std::{
    cell::RefCell,
    ffi::OsString,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

mod along;
pub mod batch;
mod below;
mod choices;
mod chosen;
mod doing;
mod drag;
mod draw;
mod expect;
mod field;
mod folder;
pub mod glance;
mod grid;
mod groups;
mod keys;
mod layout;
pub mod ledger;
pub mod menu;
mod mouse;
pub mod names;
mod page;
mod pane;
mod path;
mod peek;
pub mod preview;
mod reach;
mod rename;
#[cfg(test)]
mod review;
mod shared;
mod sheet;
mod shown;
mod tabs;
#[cfg(test)]
mod tests;
mod tile;
mod under;
mod well;
pub mod words;
pub use along::led;
pub use batch::Batch;
pub use below::Found;
pub use choices::{Choices, Seen, Value};
pub use chosen::Chosen;
pub use doing::{Doing, Step};
pub use drag::{Cargo, May, Not, Verb};
pub use draw::Skin;
pub use expect::Cut;
pub use field::Field;
pub use folder::{matches, Folder, Loaded};
pub use grid::{Grid, Room, Shape};
pub use groups::{Heading, GROUPS};
pub use layout::{Control, Layout, PaneLayout, Rect, Spot, CAPTION, TITLE};
pub use mouse::Button;
pub use page::{Cell, Page, Section};
pub use pane::{Column, Columns, Ordered, Pane};
pub use path::{Address, Choice};
pub use peek::{Beside, Peek};
pub use reach::Reach;
pub use rename::Naming;
pub use shared::{is_root, Known, Pin, Shared, View, Views};
pub use shown::Picture;
pub use tabs::Tab;
pub use tile::{has_hidden_signs, told, Tile};
pub use under::Under;

/// The keys held down with another, or with a button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    F(u8),
    /// A letter in capitals, a figure or a sign, as the keyboard has it.
    Letter(char),
    /// Plus among the figures at the side of the keyboard.
    Plus,
    /// The key beside the right Ctrl that opens a menu.
    Menu,
}
/// Everything that can be done by a key or from the list behind `>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Back,
    Forward,
    Up,
    Refresh,
    NewTab,
    CloseTab,
    ReopenTab,
    NextTab,
    PreviousTab,
    Tab(u8),
    NewWindow,
    EditPath,
    Commands,
    Filter,
    /// The filter goes on into the folders below, or no longer.
    Below,
    /// Show a file that was found there in its folder.
    Reveal,
    SelectAll,
    SelectNone,
    Invert,
    Hidden,
    CopyPath,
    Side,
    Split,
    /// Show what is in the chosen file over the list.
    Preview,
    /// Do so at the right, for as long as that is on.
    Beside,
    OtherPane,
    /// Show the folder in rows, or as pictures of a size.
    Look(Shape),
    Denser,
    Looser,
    Fit,
    FullScreen,
    NextPart,
    PreviousPart,
    Terminal,
    Go(Place),
    /// Take what is chosen out of the bin, back to where it was.
    Restore,
    EmptyBin,
    /// Take the last change to files back, or do it again.
    Undo,
    Redo,
    Sort(By),
    /// Put the files together by something, or no longer.
    Group(Option<By>),
    Show(By),
    /// List the folders to go back to, or forward.
    Visits(bool),
}
/// The part of the window the keyboard is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    List,
    /// The buttons before the path, the path and those after it.
    Bar,
    Filter,
    Header,
    Side,
    Tabs,
    /// What is in a file: the sheet over the list while it is open, or else
    /// the pane at the right.
    Look,
    /// The line about a job, below everything.
    Foot,
}
/// What the window wants done by someone who may wait.
pub enum Want {
    /// Read a folder. [`Files::first`] says what will be seen of it.
    Read {
        ticket: u64,
        path: PathBuf,
        sort: Sort,
        restoring: bool,
    },
    /// Look for files in a folder and in all below it, by the words of a
    /// filter. What is found is told by [`Files::found`], again and again.
    Below {
        ticket: u64,
        path: PathBuf,
        text: String,
        sort: Sort,
    },
    /// Nobody waits for a ticket any more.
    Stop(u64),
    /// A page came up: ask anew for the pinned folders, the drives and what
    /// was used last.
    Look,
    /// Take a drive out. The answer is told by [`Files::ejected`].
    Eject(PathBuf),
    Order {
        ticket: u64,
        list: Arc<Listing>,
        names: Arc<Vec<u32>>,
        sort: Sort,
    },
    /// Find out where typed text leads.
    Follow {
        ticket: u64,
        text: String,
        here: PathBuf,
    },
    Complete {
        ticket: u64,
        text: String,
        here: PathBuf,
    },
    Open(Vec<PathBuf>),
    /// Start a program where a folder is.
    Start(&'static str, PathBuf),
    /// The same for one that somebody has written the name of, by its path.
    Run(PathBuf, PathBuf),
    /// Show a page of the web in the browser. Somebody has written its
    /// address.
    Page(String),
    Copy(String),
    /// The text to paste into the field that is written in.
    Paste,
    /// Find out what is in a file, to show it. The answer is told by
    /// [`Files::peeked`].
    Peek(preview::Ask),
    /// Nobody waits for that ticket any more.
    Unpeek(u64),
    /// A menu for files, a folder, a place or a tab.
    Menu(menu::Wish),
    /// Something that changes files. Nothing here ever does that itself.
    Change(menu::Change),
    /// These files hang on the pointer now. With true it was the right button.
    Drag(menu::Picked, bool),
    /// This was chosen for files the right button has let go here.
    Drop(Verb),
    /// One change back, or with true forward again.
    Turn(bool),
    /// Something about the job with this number.
    Step(u128, Step),
    /// The same about one row of what it has told, by the row's own number.
    About(u128, u32, Step),
    /// What it asked is answered, each question by its number.
    Answer(u128, Vec<(u32, ledger::Pick)>),
    /// Something that runs the code of other makers.
    Errand(menu::Errand),
    Window(Whole),
    /// Columns, order or a pane changed and should be kept.
    Keep,
    /// The user has chosen something that holds in all windows. It is in
    /// [`Shared::choices`].
    Choose,
}
/// What is asked of the window as a whole.
pub enum Whole {
    Least,
    Most,
    Close,
    Full,
    New(Option<PathBuf>),
    /// A tab was pulled out, and let go at a place in this window.
    Out(Box<Tab>, f32, f32),
}
static TICKET: AtomicU64 = AtomicU64::new(1);
/// A number no other question of this process has.
fn ticket() -> u64 {
    TICKET.fetch_add(1, Ordering::Relaxed)
}
/// How high a row is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Row {
    Low,
    #[default]
    Middle,
    High,
}
impl Row {
    pub fn height(self) -> f32 {
        match self {
            Self::Low => 24.,
            Self::Middle => 28.,
            Self::High => 36.,
        }
    }
    pub fn icon(self) -> f32 {
        if self == Self::High {
            24.
        } else {
            16.
        }
    }
}
/// A pane shows a state in the place of its rows after this long.
pub const PATIENCE: f64 = 0.3;
/// More files than this are not opened without a question.
const MANY: usize = 15;
/// Files of a folder that are in sight without their own icon, and the size
/// it is wanted in, in pixels.
pub struct Iconless {
    pub list: Arc<Listing>,
    pub px: u32,
    pub files: Vec<(u32, PathBuf)>,
}
/// What will be seen first of a folder that is read.
#[derive(Clone, Debug)]
pub struct First {
    pub grid: Grid,
    /// Of an icon, in pixels.
    pub px: u32,
    pub top: f64,
    pub high: f32,
    /// The groups that were folded when somebody was there last.
    pub(crate) folded: Vec<Head>,
}

pub struct Files {
    pub shared: Rc<RefCell<Shared>>,
    pub renderer: Rc<Renderer>,
    pub tabs: Vec<Tab>,
    pub tab: usize,
    shut: Vec<Tab>,
    /// Where the next tab opened behind this one goes.
    grown: Option<usize>,
    /// In units, without the frame Windows draws.
    pub size: (f32, f32),
    pub scale: f32,
    pub row: Row,
    /// The side bar shows icons only.
    pub folded: bool,
    /// How far the places in it are scrolled.
    side_top: f32,
    pub part: Part,
    /// Which of the part's controls the keyboard is on.
    pub place: usize,
    /// The keyboard was used last, so its place is shown.
    pub by_keys: bool,
    /// The pointer has moved since the last key, so what it is on is meant.
    points: bool,
    pub active: bool,
    pub maximized: bool,
    pub over: Option<Spot>,
    pub pointer: Option<(f32, f32)>,
    held: mouse::Held,
    /// How far the wheel was turned with Ctrl held, in parts of a notch.
    zoom: f32,
    /// What is in the chosen file, over the list and at the right.
    peek: Option<Peek>,
    pub beside: Beside,
    pub address: Option<Address>,
    /// New names for several files.
    batch: Option<Batch>,
    /// What a job asks, or has to tell.
    ledger: Option<ledger::Ledger>,
    /// A file whose name was pressed once more, and when its box comes up
    /// unless that is the first half of a double click.
    slow: Option<(PathBuf, f64)>,
    /// How far apart the two presses of a double click may be, in seconds.
    pub double: f64,
    /// Since when the window has the keyboard.
    active_since: f64,
    /// One line about what went wrong, until the next thing is done.
    pub note: Option<String>,
    /// What the last command has changed, for whoever does not see it. Read
    /// once by whoever has somebody to tell it to.
    pub told: Option<String>,
    /// Folders and files that wait for a yes before they are opened.
    asking: Option<keys::Opening>,
    /// Files that are dragged over it.
    drag: Option<drag::Over>,
    /// The job in the line at the foot, and what stands before it.
    doing: Option<Doing>,
    also: Option<Doing>,
    /// What a step back would take back, and a step forward do again, as the
    /// menu says it. None while nobody has asked what was done last.
    pub turns: Option<[Option<String>; 2]>,
    /// How often something was pressed, typed or scrolled here.
    acts: u64,
    pub layout: Layout,
    /// Seconds by the clock of whoever owns the window.
    pub now: f64,
    /// The moment on the wall, for what was written today.
    pub today: Moment,
    /// Things may move on their own way.
    pub motion: bool,
    /// What there is somebody for, among what a menu offers.
    pub can: menu::Can,
    /// Icons of folders, drives and places that the last picture had to do
    /// without, and their size in pixels.
    wished: RefCell<Vec<(Box<str>, u32)>>,
    wants: Vec<Want>,
}
impl Files {
    pub fn new(shared: Rc<RefCell<Shared>>, renderer: Rc<Renderer>) -> Self {
        Self::with(shared, renderer, Tab::new(Pane::new()))
    }
    /// A window for a tab that was in another one.
    pub fn with(shared: Rc<RefCell<Shared>>, renderer: Rc<Renderer>, tab: Tab) -> Self {
        Self {
            shared,
            renderer,
            tabs: vec![tab],
            tab: 0,
            shut: vec![],
            grown: None,
            size: (1180., 760.),
            scale: 1.,
            row: Row::default(),
            folded: false,
            side_top: 0.,
            part: Part::List,
            place: 0,
            by_keys: false,
            points: false,
            active: true,
            maximized: false,
            over: None,
            pointer: None,
            held: Default::default(),
            zoom: 0.,
            peek: None,
            beside: Beside::default(),
            address: None,
            batch: None,
            ledger: None,
            slow: None,
            double: 0.5,
            active_since: 0.,
            note: None,
            told: None,
            asking: None,
            drag: None,
            doing: None,
            also: None,
            turns: None,
            acts: 0,
            layout: Layout::default(),
            now: 0.,
            today: Moment::now(),
            motion: true,
            can: Default::default(),
            wished: Default::default(),
            wants: vec![],
        }
    }
    pub fn wants(&mut self) -> Vec<Want> {
        std::mem::take(&mut self.wants)
    }
    pub(crate) fn want(&mut self, want: Want) {
        self.wants.push(want)
    }
    /// A picture may want something too: another search, once the keys rest.
    pub fn has_wants(&self) -> bool {
        !self.wants.is_empty()
    }
    pub fn pane(&self) -> &Pane {
        let tab = &self.tabs[self.tab];
        &tab.panes[tab.pane]
    }
    pub fn pane_mut(&mut self) -> &mut Pane {
        let tab = &mut self.tabs[self.tab];
        &mut tab.panes[tab.pane]
    }
    /// The panes in sight.
    pub fn panes(&self) -> &[Pane] {
        &self.tabs[self.tab].panes
    }
    pub(crate) fn panes_mut(&mut self) -> &mut Vec<Pane> {
        &mut self.tabs[self.tab].panes
    }
    fn every_pane(&mut self) -> impl Iterator<Item = &mut Pane> {
        self.tabs.iter_mut().flat_map(|t| &mut t.panes)
    }
    /// The window has the keyboard now, or another one has. Names that are
    /// being written stay, for whoever comes back.
    pub fn set_active(&mut self, on: bool) {
        if on && !self.active {
            self.active_since = self.now
        }
        self.active = on;
        if !on {
            self.slow = None;
            self.let_loose();
            self.leave_list()
        }
    }
    /// Which of the panes in sight the keyboard belongs to.
    pub fn at_pane(&self) -> usize {
        self.tabs[self.tab].pane
    }
    /// What a pane has for its files. One that is not in sight is measured by
    /// the first that is.
    pub(crate) fn room(&self, pane: usize) -> Room {
        let all = &self.layout.panes;
        let list = all.get(pane).or(all.first()).map(|p| p.list);
        let list = list.unwrap_or(Rect::new(0., 0., self.size.0 - 208., self.size.1 - 128.));
        self.room_in(list)
    }
    pub(crate) fn room_in(&self, list: Rect) -> Room {
        Room {
            row: self.row,
            wide: list.w,
            high: list.h,
            px: 1. / self.scale,
        }
    }
    /// Where the files of a pane stand.
    pub fn grid(&self, pane: usize) -> Grid {
        self.panes()[pane].grid(self.room(pane))
    }
    /// The name of a folder, as its tab and its crumb say it.
    pub fn name_of(&self, path: &Path) -> String {
        self.shared.borrow().name_of(path)
    }

    /// Show a folder in the pane the keyboard is in, with some of its files
    /// chosen.
    pub fn show(&mut self, path: &Path, names: Vec<OsString>) {
        self.leave_wells();
        self.part = Part::List;
        self.grown = None;
        let view = self.shared.borrow_mut().views.of(path);
        let now = self.now;
        let wants = self.pane_mut().go(path.into(), names, view, now);
        self.wants.extend(wants)
    }
    /// The answer to a [`Want::Read`]. False when nobody waits for it.
    pub fn loaded(&mut self, ticket: u64, answer: Result<Loaded, Trouble>) -> bool {
        let (choices, room) = (self.choices(), self.room(self.pane_of(ticket)));
        let (acts, now, shared) = (self.acts, self.now, self.shared.clone());
        let waits = |p: &&mut Pane| p.going.as_ref().is_some_and(|g| g.ticket == ticket);
        let Some(pane) = self.every_pane().find(waits) else {
            return false;
        };
        // A filter that was there before the files goes on.
        let sought = pane.seeks();
        let mut wants: Vec<Want> = pane.arrive(answer, choices, room).into_iter().collect();
        if let Some((sought, chosen)) = sought.filter(|_| pane.folder.is_some()) {
            // It was looked below it as well when somebody went away.
            wants.extend(pane.look_again_for(&sought, chosen, acts, now))
        }
        pane.mark_cut(&shared.borrow());
        let (named, folder) = (pane.meet(acts, now, room), pane.path.clone());
        self.wants.extend(wants);
        self.begin_name(named, &folder);
        true
    }
    /// The first files of a folder that takes long. The answer follows.
    pub fn begun(&mut self, ticket: u64, some: Loaded) {
        let (choices, room) = (self.choices(), self.room(self.pane_of(ticket)));
        let waits = |p: &&mut Pane| p.going.as_ref().is_some_and(|g| g.ticket == ticket);
        let Some(pane) = self.every_pane().find(waits) else {
            return;
        };
        let order = pane.begin(some, choices, room);
        self.wants.extend(order)
    }
    pub fn choices(&self) -> Choices {
        self.shared.borrow().choices
    }
    /// The user has chosen something for all windows by a key.
    pub fn decide(&mut self, what: impl FnOnce(&mut Choices)) {
        let mut choices = self.choices();
        what(&mut choices);
        self.shared.borrow_mut().choose(choices);
        self.take_choices();
        self.want(Want::Choose)
    }
    /// Look as [`Shared::choices`] says from now on. A folder with a view of
    /// its own keeps that.
    pub fn take_choices(&mut self) {
        let choices = self.choices();
        self.row = choices.row;
        let (room, shared) = (self.room(0), self.shared.clone());
        let (now, mut wants) = (self.now, vec![]);
        for pane in self.every_pane() {
            pane.slide = None;
            let view = {
                let views = &mut shared.borrow_mut().views;
                views.is_plain(&pane.path).then(|| views.of(&pane.path))
            };
            let Some(f) = &mut pane.folder else { continue };
            let seen = f.choices.seen();
            f.choose_other(choices);
            if pane.is_below() && seen != choices.seen() {
                // Folders that are hidden were not entered, or are not to be.
                wants.extend(pane.look_anew(now))
            }
            if let Some(view) = view {
                pane.shape = view.shape;
                let sort = pane.sort();
                if sort.group != view.sort.group {
                    let group = view.sort.group;
                    wants.extend(pane.sort_by(Sort { group, ..sort }, room))
                }
            }
            let g = pane.grid(room);
            if let Some(f) = &mut pane.folder {
                f.top = f.top.min(f.most(&g, room.high))
            }
        }
        self.wants.extend(wants)
    }
    /// The place of the pane that waits for a ticket: the first where it is
    /// not in sight.
    fn pane_of(&self, ticket: u64) -> usize {
        let waits = |p: &Pane| p.going.as_ref().is_some_and(|g| g.ticket == ticket);
        self.panes().iter().position(waits).unwrap_or(0)
    }
    /// What will be seen first of a folder that was asked for.
    pub fn first(&self, ticket: u64) -> Option<First> {
        let room = self.room(self.pane_of(ticket));
        let mut panes = self.tabs.iter().flat_map(|t| &t.panes);
        let (shape, visit) = panes.find_map(|p| p.bound_to(ticket))?;
        Some(First {
            grid: shape.grid(room),
            px: self.px_of(shape),
            top: visit.top,
            high: room.high,
            folded: visit.folded.clone(),
        })
    }
    /// How far a folder has been read that takes its time.
    pub fn so_far(&mut self, ticket: u64, n: usize) {
        for pane in self.every_pane() {
            if let Some(going) = pane.going.as_mut().filter(|g| g.ticket == ticket) {
                going.so_far = n
            }
        }
    }
    /// The answer to a [`Want::Order`].
    pub fn ordered(&mut self, ticket: u64, order: Ordered) {
        let room = self.room(0);
        for pane in self.every_pane() {
            pane.ordered(ticket, &order, room)
        }
    }
    /// Icons of files that have their own, in the size they were asked for.
    /// None says that one has none.
    pub fn icons(&mut self, list: &Arc<Listing>, px: u32, icons: Vec<(u32, Option<Arc<Image>>)>) {
        let (row, scale) = (self.row, self.scale);
        let shown = |p: &&mut Pane| p.list().is_some_and(|l| Arc::ptr_eq(l, list));
        let pane = self.every_pane().find(shown);
        let pane = pane.filter(|p| p.shape.px(row, scale) == px);
        if let Some(f) = pane.and_then(|p| p.folder.as_mut()) {
            // A folder of ten thousand programs shows only some at a time.
            if f.icons.len() > 2000 {
                f.icons.clear()
            }
            f.icons.extend(icons)
        }
    }
    /// Files in sight whose own icon is not there yet, by pane, and types
    /// nobody has asked Windows about, with the size their icon is wanted in.
    /// Folders, drives and places are among those by their path.
    pub fn missing(&self) -> (Vec<Iconless>, Vec<(Box<str>, u32)>) {
        let shared = self.shared.borrow();
        let mut own = vec![];
        let mut kinds: Vec<(Box<str>, u32)> = vec![];
        let mut unknown = |ending: &str, px: u32| {
            let known = shared.kinds.of(ending, px).is_some();
            if !known && !kinds.iter().any(|(k, p)| **k == *ending && *p == px) {
                kinds.push((ending.into(), px))
            }
        };
        for (pane, l) in self.panes().iter().zip(&self.layout.panes) {
            for used in l.cells.iter().filter_map(|c| c.used(&shared)) {
                if !used.folder {
                    unknown(&page::ending(&used.path), self.icon_px())
                }
            }
            let Some(f) = &pane.folder else { continue };
            let px = self.px_of(pane.shape);
            let may_look = shared.may_look(&f.path);
            let mut files = vec![];
            for entry in l.rows.clone().filter_map(|r| f.entry(r)) {
                let i = entry as usize;
                if f.list.is(i, platform_win::listing::FOLDER) {
                    continue;
                }
                let ending = f.list.extension(f.list.kind(i));
                unknown(ending, px);
                // What is online only is not fetched for its icon.
                let here = !f.list.is(i, platform_win::listing::AWAY);
                if here
                    && may_look
                    && platform_win::listing::has_own_icon(ending)
                    && !f.icons.contains_key(&entry)
                {
                    files.push((entry, f.lies_at(entry)))
                }
            }
            if !files.is_empty() {
                let list = f.list.clone();
                own.push(Iconless { list, px, files })
            }
        }
        for (key, px) in self.wished.borrow().iter() {
            unknown(key, *px)
        }
        (own, kinds)
    }
    /// The size of an icon in a row, in pixels.
    pub fn icon_px(&self) -> u32 {
        self.px_of(Shape::Details)
    }
    /// The same for a folder that is shown in some way.
    pub fn px_of(&self, shape: Shape) -> u32 {
        shape.px(self.row, self.scale)
    }
    /// Types of files look otherwise now. Every file in sight is asked about
    /// again.
    pub fn forget_icons(&mut self) {
        self.shared.borrow_mut().bare.clear();
        for f in self.every_pane().filter_map(|p| p.folder.as_mut()) {
            f.icons.clear();
            // Somebody may make pictures now where nobody did.
            f.pictures.retain(|_, p| p.image.is_some())
        }
    }
    /// Whether one of its panes waits for the answer to a ticket.
    pub fn awaits(&self, ticket: u64) -> bool {
        self.tickets().contains(&ticket)
    }
    /// Whether one of the panes in sight waits for the files of this folder.
    pub fn reads(&self, path: &Path) -> bool {
        let going = self.panes().iter().filter_map(|p| p.going.as_ref());
        { going }.any(|g| g.path == path)
    }
    /// Something changed in a folder. The panes in sight that show it read it
    /// again, and nothing on screen changes until that is done.
    pub fn look_again(&mut self, path: &Path) {
        let now = self.now;
        let mut wants = vec![];
        for pane in self.panes_mut().iter_mut().filter(|p| p.path == path) {
            match pane.is_found() {
                // It is read when somebody comes back to it.
                true => pane.is_stale(),
                false => wants.extend(pane.again(now)),
            }
        }
        self.wants.extend(wants)
    }
    /// What came of a [`Want::Eject`] from this window.
    pub fn ejected(&mut self, drive: &str, how: &Ejected) {
        self.note = Some(words::ejected(drive, how))
    }
    /// Stop reading on a drive that is asked to go, and say whom to tell. What
    /// was there before stays in sight.
    pub fn stop_on(&mut self, root: &Path) -> Vec<u64> {
        let mut wants: Vec<Want> = vec![];
        for p in self.every_pane() {
            if p.path.starts_with(root) {
                wants.extend(p.end_below())
            }
            let reads = p.going.as_ref();
            if reads.is_some_and(|g| g.path.starts_with(root)) {
                wants.extend(p.stop())
            }
        }
        let ticket = |w: Want| match w {
            Want::Stop(ticket) => Some(ticket),
            _ => None,
        };
        wants.into_iter().filter_map(ticket).collect()
    }
    /// A drive is there no more. What was on it goes to This PC, in every tab.
    /// True where one of them was in sight.
    pub fn drive_gone(&mut self, root: &Path) -> bool {
        let now = self.now;
        let (here, mut seen, mut wants) = (self.tab, false, vec![]);
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            for pane in &mut tab.panes {
                if pane.bound_for().starts_with(root) {
                    seen |= i == here;
                    wants.extend(pane.go(Place::Pc.path(), vec![], View::default(), now))
                }
            }
        }
        self.wants.extend(wants);
        seen
    }
    /// The files in sight, and what is known of each folder.
    pub fn in_sight(&self) -> impl Iterator<Item = &Folder> {
        self.panes().iter().filter_map(|p| p.folder.as_ref())
    }
    /// Let go of long folders in tabs nobody is looking at. They are read
    /// again when their tab is chosen.
    pub fn rest(&mut self) {
        let here = self.tab;
        let away = self.tabs.iter_mut().enumerate().filter(|(i, _)| *i != here);
        for pane in away.flat_map(|(_, t)| &mut t.panes) {
            if pane.list().is_some_and(|l| l.len() > LONG) {
                self.wants.extend(pane.let_go())
            }
        }
        for tab in &mut self.shut {
            for pane in &mut tab.panes {
                self.wants.extend(pane.let_go())
            }
        }
    }
}
/// A folder of more files is not kept in memory behind another tab.
const LONG: usize = 2000;
