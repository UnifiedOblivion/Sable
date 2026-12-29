//! What Narrator, NVDA, Voice Access and every other UI Automation client
//! see of the shell, and the way into it from the keyboard.
//!
//! A surface is a list of [`Element`]s, built from what it shows and from its
//! own hit test. The list is built on the thread that owns the window, and
//! only when a client asks for it or the keyboard is on that surface. Clients
//! call in on threads of UI Automation's own. Those never touch the shell:
//! they post a request to the window's thread, wait a bounded time for the
//! list, and read an immutable copy. The window's thread never waits for
//! them, so neither can hold the other.
use super::*;
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration as Wait, Instant},
};
use windows::Win32::UI::Accessibility::*;

mod keys;
mod lists;
mod provider;
mod ring;
mod scan;
#[cfg(test)]
pub mod tests;

pub use keys::{Keys, Place};
pub use lists::agent_name;
pub use provider::Say;
pub use ring::{draw_ring, notch_shape, Ring};

/// Asks the thread of a window for its list, or for something to be done.
pub const ASK: u32 = WM_APP + 70;
/// A list this young is handed out again. Reading one control takes a client
/// a dozen calls, and they should not each wake the shell.
const FRESH: Wait = Wait::from_millis(120);
/// The longest a client's call waits for the shell. A menu of Windows' own or
/// a drag can hold its loop. The client then gets the last list, if any.
const PATIENCE: Wait = Wait::from_millis(700);
/// The wait while the shell is known to be held, and how long one missed
/// answer counts as that. A client that reads a whole tree makes hundreds of
/// calls, and may not be kept waiting for each.
const HELD: (Wait, Wait) = (Wait::from_millis(30), Wait::from_secs(2));
/// The most characters of an answer that are announced.
const SPOKEN: usize = 1200;
/// A surface is watched for changes this long after a client last read it.
const ATTENTION: Wait = Wait::from_secs(10);

/// What an element is, in UI Automation's own vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// One that Windows gives a frame.
    Window,
    Pane,
    Toolbar,
    Group,
    List,
    ListItem,
    Tabs,
    Tab,
    Button,
    Slider,
    Edit,
    Text,
    Menu,
    MenuItem,
    Separator,
}
/// A value on a scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub now: f64,
    pub most: f64,
    /// The least a key moves it, in the same unit.
    pub step: f64,
}
/// What pressing an element does. Each surface's own hit test names it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// A Dock tile, by its index.
    Tile(usize),
    Instrument(WidgetKind),
    Notch(island::Control),
    Side(side::Hit),
    Search(launcher::Hit),
    Menu(usize),
    Preview(window_preview::Spot),
    Switcher(usize),
    Capture(capture::Act),
    /// On a card above the Dock or a widget on the desktop.
    Widget(widgets::Action),
    /// In a window of Sable Files, which knows its own by their numbers.
    Files,
}
/// One thing on a surface.
#[derive(Clone, Debug)]
pub struct Element {
    /// The same thing keeps the same number while the surface lives.
    pub id: i32,
    /// The place of its container in the list. The first element is the
    /// surface itself.
    pub parent: usize,
    pub part: Part,
    pub name: String,
    /// More than the name says, read after it.
    pub help: String,
    /// The shortcut that does the same.
    pub keys: String,
    /// What it holds, for a field or a control that shows a word.
    pub value: Option<String>,
    /// In screen pixels.
    pub bounds: RECT,
    /// A place on it that a click lands on.
    pub point: POINT,
    pub what: Option<What>,
    pub enabled: bool,
    /// A switch, and whether it is on.
    pub on: Option<bool>,
    /// One of a set of which one is chosen, and whether it is.
    pub chosen: Option<bool>,
    /// Opens something, and whether that is open.
    pub open: Option<bool>,
    pub level: Option<Level>,
    /// Its place among how many. For a list that shows a part of itself.
    pub place: Option<(i32, i32)>,
}
/// A list too long to hand over whole, as it stood when it was read. The rows
/// in sight are elements like all others. The rest can be asked for one at a
/// time, on any thread, and each has a number of its own.
pub trait Long: Send + Sync {
    /// The number of the list they are in.
    fn list(&self) -> i32;
    /// A row by its number. One out of sight has no place on the screen.
    fn row(&self, id: i32) -> Option<Element>;
    /// The first row after one, or from the top, that is what is sought.
    fn after(&self, id: Option<i32>, sought: &Sought) -> Option<i32>;
    /// Every row that is chosen, up to so many.
    fn chosen(&self, most: usize) -> Vec<i32>;
    /// Where its things stand beside one another: how many lines it has, and
    /// how many of them fit into one. None where each has a line to itself.
    fn grid(&self) -> Option<(i32, i32)>;
    /// What stands in a line and a column of it, and where one stands.
    fn at(&self, line: i32, column: i32) -> Option<i32>;
    fn place(&self, id: i32) -> Option<(i32, i32)>;
}
pub enum Sought {
    Any,
    Name(String),
    Chosen(bool),
}
/// A surface as it stood when it was read.
#[derive(Default)]
pub struct Tree {
    pub items: Vec<Element>,
    /// The element the keyboard is on.
    pub focus: Option<i32>,
    /// Lists of which only the rows in sight are among the items.
    pub long: Vec<Arc<dyn Long>>,
}
impl Tree {
    pub fn find(&self, id: i32) -> Option<usize> {
        self.items.iter().position(|e| e.id == id)
    }
    /// A row out of sight, with what it lies in and nothing else.
    fn far(&self, id: i32) -> Option<Self> {
        let (long, mut row) = self.long.iter().find_map(|l| Some((l, l.row(id)?)))?;
        let mut list = self.items.get(self.find(long.list())?)?.clone();
        (list.parent, row.parent) = (0, 1);
        Some(Self {
            items: vec![self.items.first()?.clone(), list, row],
            focus: self.focus,
            long: self.long.clone(),
        })
    }
    pub fn children(&self, of: usize) -> impl DoubleEndedIterator<Item = usize> + '_ {
        (1..self.items.len()).filter(move |i| self.items[*i].parent == of)
    }
    /// The element at a point of the screen: the smallest one there, since a
    /// control lies within what holds it.
    pub fn at(&self, x: i32, y: i32) -> Option<usize> {
        let area = |r: &RECT| (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
        (0..self.items.len())
            .filter(|i| {
                let r = &self.items[*i].bounds;
                (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
            })
            .min_by_key(|i| (area(&self.items[*i].bounds), std::cmp::Reverse(*i)))
    }
    fn focused(&self) -> Option<&Element> {
        self.items.get(self.find(self.focus?)?)
    }
}
/// What a client asked to have done to an element.
#[derive(Clone, Debug, PartialEq)]
pub enum Verb {
    Press,
    /// Take a switch from one side to the other.
    Flip,
    Choose,
    /// Choose it beside what is chosen already, or no longer.
    Add(bool),
    /// Bring the keyboard here.
    Focus,
    /// Scroll it into sight.
    Reveal,
    Open(bool),
    Level(f64),
    Write(String),
}

/// A window that a client has asked about.
pub(crate) struct Win {
    hwnd: isize,
    /// The thread that owns it.
    thread: u32,
    state: Mutex<Shared>,
    ready: Condvar,
}
/// What a window's thread and its clients pass to each other.
#[derive(Default)]
struct Shared {
    tree: Option<Arc<Tree>>,
    built: Option<Instant>,
    /// How many lists have been handed over. Tells a wait that one arrived.
    serial: u64,
    /// The window's thread has been asked and has not answered.
    asked: bool,
    /// When a client last waited in vain.
    late: Option<Instant>,
    read: Option<Instant>,
    jobs: Vec<(i32, Verb)>,
    /// The window has been destroyed.
    gone: bool,
}
/// Every window asked about so far: a handful, and none until a client comes.
static WINDOWS: Mutex<Vec<Arc<Win>>> = Mutex::new(Vec::new());
/// A lock that a panicking holder left behind is still good: what it guards
/// is replaced whole.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}
fn known(hwnd: HWND) -> Option<Arc<Win>> {
    let raw = hwnd.0 as isize;
    held(&WINDOWS).iter().find(|w| w.hwnd == raw).cloned()
}
/// The record of a window. Called on the window's own thread.
fn record(hwnd: HWND) -> Arc<Win> {
    if let Some(win) = known(hwnd) {
        return win;
    }
    let win = Arc::new(Win {
        hwnd: hwnd.0 as isize,
        thread: unsafe { GetCurrentThreadId() },
        state: Default::default(),
        ready: Condvar::new(),
    });
    held(&WINDOWS).push(win.clone());
    win
}
fn failed(code: u32) -> windows::core::Error {
    windows::core::Error::from_hresult(windows::core::HRESULT(code as i32))
}
fn unavailable() -> windows::core::Error {
    failed(UIA_E_ELEMENTNOTAVAILABLE)
}
impl Win {
    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as _)
    }
    /// The surface as it stands. On a client's thread this waits for the
    /// window's thread to build it. On the window's own thread, where UI
    /// Automation calls back while an event is raised, it never waits.
    fn tree(&self) -> Result<Arc<Tree>> {
        let mut state = held(&self.state);
        if state.gone {
            return Err(unavailable());
        }
        if unsafe { GetCurrentThreadId() } == self.thread {
            return state.tree.clone().ok_or_else(unavailable);
        }
        state.read = Some(Instant::now());
        if let (Some(tree), Some(built)) = (&state.tree, state.built) {
            if built.elapsed() < FRESH {
                return Ok(tree.clone());
            }
        }
        let before = state.serial;
        if !state.asked {
            self.post(&mut state)?
        }
        let held = state.late.is_some_and(|at| at.elapsed() < HELD.1);
        let patience = if held { HELD.0 } else { PATIENCE };
        let (mut state, _) = self
            .ready
            .wait_timeout_while(state, patience, |s| s.serial == before && !s.gone)
            .unwrap_or_else(|e| e.into_inner());
        if state.gone {
            return Err(unavailable());
        }
        if state.serial == before {
            // Ask again next time: this request may have been swallowed by a
            // loop that is not the shell's.
            state.asked = false;
            if !held {
                state.late = Some(Instant::now())
            }
        }
        state.tree.clone().ok_or_else(|| failed(UIA_E_TIMEOUT))
    }
    fn post(&self, state: &mut Shared) -> Result<()> {
        unsafe { PostMessageW(Some(self.hwnd()), ASK, WPARAM(0), LPARAM(0)) }
            .map_err(|_| unavailable())?;
        state.asked = true;
        Ok(())
    }
    /// Leave something to be done by the window's thread. UI Automation wants
    /// an answer at once, before what it asked for has happened.
    fn leave(&self, id: i32, verb: Verb) -> Result<()> {
        let mut state = held(&self.state);
        if state.gone {
            return Err(unavailable());
        }
        // A client that floods a held loop does not grow this without end.
        if state.jobs.len() < 64 {
            state.jobs.push((id, verb))
        }
        // What it changes should be read afresh.
        state.built = None;
        self.post(&mut state)
    }
    fn give(&self, tree: Arc<Tree>) -> Option<Arc<Tree>> {
        let mut state = held(&self.state);
        state.serial += 1;
        state.asked = false;
        state.late = None;
        state.built = Some(Instant::now());
        let old = state.tree.replace(tree);
        drop(state);
        self.ready.notify_all();
        old
    }
    /// A client read it a moment ago.
    fn read_lately(&self) -> bool {
        held(&self.state)
            .read
            .is_some_and(|at| at.elapsed() < ATTENTION)
    }
}

/// Answer `WM_GETOBJECT`. None leaves it to Windows.
pub fn object(hwnd: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    (l.0 as i32 == UiaRootObjectId).then(|| {
        let root = provider::root(record(hwnd));
        unsafe { UiaReturnRawElementProvider(hwnd, w, l, &root) }
    })
}
/// A window is being destroyed. What clients still hold of it answers that
/// the element is no longer available.
pub fn gone(hwnd: HWND) {
    let Some(win) = known(hwnd) else { return };
    held(&WINDOWS).retain(|w| !Arc::ptr_eq(w, &win));
    let mut state = held(&win.state);
    *state = Shared {
        gone: true,
        ..Default::default()
    };
    drop(state);
    win.ready.notify_all();
    unsafe {
        // Windows' own rule for a window that has given out a provider.
        UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
    }
}
/// What clients left to be done in a window that is not the shell's.
pub fn jobs(hwnd: HWND) -> Vec<(i32, Verb)> {
    known(hwnd).map_or(vec![], |win| std::mem::take(&mut held(&win.state).jobs))
}
/// Hand over what such a window shows, and tell clients what changed in it.
pub fn hand(hwnd: HWND, tree: Tree) {
    let (win, tree) = (record(hwnd), Arc::new(tree));
    let old = win.give(tree.clone());
    if listening() {
        provider::raise(&win, old.as_deref(), &tree)
    }
}
/// Whether a client follows such a window: it has the keyboard, or it was
/// read a moment ago.
pub fn is_followed(hwnd: HWND, active: bool) -> bool {
    listening() && (active || known(hwnd).is_some_and(|w| w.read_lately()))
}
/// Have a screen reader say something about such a window.
pub fn say(hwnd: HWND, text: &str, say: Say) {
    if listening() {
        provider::notify(&record(hwnd), text, say)
    }
}
/// Whether any client is there to hear of a change. Nothing below builds,
/// keeps or raises anything while this is false.
pub fn listening() -> bool {
    #[cfg(test)]
    if let Some(on) = tests::LISTENING.get() {
        return on;
    }
    unsafe { UiaClientsAreListening() }.as_bool()
}

/// What the shell keeps about its own accessibility: nothing but these few
/// words while no client is there and the keyboard is elsewhere.
#[derive(Default)]
pub struct Access {
    pub keys: Option<Keys>,
    /// When to compare what a watched surface shows with what was last told.
    pub look_at: Option<f64>,
    /// What the voice views were doing at the last pass.
    voice: Voice,
    /// The arrow keys are in Search's results, not in its field.
    pub in_results: bool,
    /// Lists built, for the tests.
    #[cfg(test)]
    pub built: u32,
}
/// The states of the voice views worth saying aloud.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Voice {
    #[default]
    Quiet,
    Recording,
    Listening,
    Thinking,
    Searching,
    Answered,
    Review,
    Confirm,
}

impl App {
    /// The list of one of the shell's windows. A window that is not on screen
    /// has nothing on it.
    fn access_tree(&mut self, hwnd: HWND) -> Tree {
        #[cfg(test)]
        {
            self.access.built += 1;
        }
        let mut tree = self.list_of(hwnd);
        // Search and menus say for themselves which row the keyboard is on.
        if let Some(keys) = self.access.keys.as_ref().filter(|k| k.on(self, hwnd)) {
            tree.focus = tree.find(keys.id).map(|_| keys.id)
        }
        tree
    }
    /// A client has asked for a window's list, or for something on it.
    pub fn answer_access(&mut self, hwnd: HWND) -> Result<()> {
        let Some(win) = known(hwnd) else {
            return Ok(());
        };
        let jobs = std::mem::take(&mut held(&win.state).jobs);
        for (id, verb) in jobs {
            let tree = self.access_tree(hwnd);
            // It may have gone since the client saw it.
            if let Some(e) = tree
                .find(id)
                .and_then(|i| tree.items.get(i))
                .filter(|e| e.enabled)
            {
                self.access_do(hwnd, e, verb)?
            }
        }
        self.tell(&win);
        Ok(())
    }
    /// Build a window's list, hand it over, and raise what changed since the
    /// last one.
    fn tell(&mut self, win: &Arc<Win>) {
        let tree = Arc::new(self.access_tree(win.hwnd()));
        let old = win.give(tree.clone());
        if listening() {
            provider::raise(win, old.as_deref(), &tree)
        }
    }
    /// Something woke the loop. Look at what changed on the surfaces a client
    /// is reading and on the one the keyboard is on, at most eight times a
    /// second. One look follows each wake and none follows a look, so a shell
    /// that sleeps is left asleep.
    pub fn access_pass(&mut self, t: f64) -> Result<()> {
        self.voice_news();
        self.keys_pass()?;
        if let Some(at) = self.access.look_at {
            if at <= t {
                self.look();
                // What still moves is looked at once more where it stops.
                let moving = self.side.motion
                    || self.search.motion
                    || self.screens.iter().any(|s| {
                        s.dock.as_ref().is_some_and(|d| d.0.motion)
                            || s.notch.as_ref().is_some_and(|n| n.0.motion)
                    });
                self.access.look_at = moving.then_some(t + FRESH.as_secs_f64())
            }
            return Ok(());
        }
        // Search and a menu have the keyboard themselves. A client follows
        // the row it is on without asking again.
        let typing = (self.visible || self.popup.is_some()) && listening();
        let watched = || held(&WINDOWS).iter().any(|w| w.read_lately());
        if self.access.keys.is_some() || typing || watched() {
            self.access.look_at = Some(t + FRESH.as_secs_f64())
        }
        Ok(())
    }
    fn look(&mut self) {
        self.keys_settle();
        if !listening() {
            return;
        }
        let front = unsafe { GetForegroundWindow() };
        let windows: Vec<_> = held(&WINDOWS).clone();
        for win in windows {
            if win.thread == unsafe { GetCurrentThreadId() }
                && (win.hwnd() == front || win.read_lately())
            {
                self.tell(&win)
            }
        }
    }
    /// Say something that no key press asked for. Once, and politely unless
    /// it needs an answer.
    pub fn announce(&mut self, text: &str, urgent: bool) {
        self.announce_as(text, if urgent { Say::Urgent } else { Say::News })
    }
    pub fn announce_as(&mut self, text: &str, say: Say) {
        if !self.bar.writable || !self.bar.prefs.announce || text.is_empty() || !listening() {
            return;
        }
        // It comes from Search's window, which is never unplugged or closed.
        provider::notify(&record(self.search.hwnd()), text, say)
    }
    /// The voice views went from one state to the next.
    fn voice_news(&mut self) {
        let now = self.voice_state();
        if std::mem::replace(&mut self.access.voice, now) == now {
            return;
        }
        if !self.bar.prefs.announce || !listening() {
            return;
        }
        let said = match now {
            Voice::Quiet => return,
            Voice::Recording => "Recording the screen".into(),
            Voice::Listening => "Listening".into(),
            Voice::Thinking => "Thinking".into(),
            Voice::Searching => "Searching the web".into(),
            // Sable reads its answers aloud unless that is switched off. Two
            // voices at once would drown each other.
            Voice::Answered if self.bar.prefs.voice_speak_replies => "Answer ready".into(),
            Voice::Answered => self.reply_text(),
            Voice::Review => format!("Review the edit. {}, Esc to cancel", self.way_in()),
            Voice::Confirm => format!("Sable needs your approval to write. {}", self.way_in()),
        };
        self.announce(&said, matches!(now, Voice::Review | Voice::Confirm))
    }
    fn voice_state(&self) -> Voice {
        let Some(island) = self.listener().map(|s| self.screens[s].island()) else {
            return if self.recorder.is_active() {
                Voice::Recording
            } else {
                Voice::Quiet
            };
        };
        use avatar::Mood;
        if island.recording {
            Voice::Recording
        } else if island.connector.is_some() && self.write_reply.is_some() {
            Voice::Confirm
        } else if island.reviewing {
            Voice::Review
        } else if island.is_reply() {
            // An answer that is still arriving is not one yet.
            match &island.live_preview {
                Some(p) if !p.streaming && !p.text.is_empty() => Voice::Answered,
                _ => Voice::Thinking,
            }
        } else {
            match island.mood {
                Mood::Listening => Voice::Listening,
                Mood::Thinking => Voice::Thinking,
                Mood::Searching => Voice::Searching,
                _ => Voice::Quiet,
            }
        }
    }
    /// How to get to what waits in the Notch, in words.
    pub fn way_in(&self) -> String {
        match self.hotkeys.key(HotkeyAction::Reach) {
            Some(keys) => format!("{keys} twice to choose"),
            None => "Choose in the Notch".into(),
        }
    }
    fn reply_text(&self) -> String {
        let text = self
            .listener()
            .and_then(|s| self.screens[s].island().live_preview.as_ref())
            .map(|p| p.text.as_str())
            .unwrap_or_default();
        // A long answer is read from the Notch, at the reader's own pace.
        let start: String = text.chars().take(SPOKEN).collect();
        format!("Answer. {start}")
    }
    /// Let go of what clients read, once the shell is idle.
    pub fn trim_access(&mut self) {
        for win in held(&WINDOWS).iter().filter(|w| !w.read_lately()) {
            held(&win.state).tree = None
        }
    }
}
