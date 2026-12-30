//! The window of a music player: its bar, its lists and its menus, by the ids
//! of `players` where that has them and by what is there where it has none.
//! An id says which part it is and not what it does today: a button that is
//! to play has to say so, or nothing, and the mark of a favorite is one that
//! is called that. "Add to Playlist" is the entry that opens a list with the
//! person's own playlists. The words are in `says`.
//!
//! What a song gets is for that song. Right before the press the one that
//! plays, or the row, is held against the one that was meant.
//!
//! Each order is one thing, done once, and it ends with what was seen. What
//! goes first and what is said of it is up to whoever gives the orders. The
//! rows and lists that were read are kept here, so that the next order can
//! mean one of them. Before it is pressed it is read again: a list gives its
//! rows to other songs as it moves.
//!
//! The person can take the window at any moment. Another text in the search
//! box, another list or a menu that is gone is their hand, and nothing more
//! is pressed then. A menu that Sable has opened is closed by Sable, also
//! after a stop and where it comes late.
// UI Automation's own names for its states.
#![allow(non_upper_case_globals)]
use super::{list, words, *};
use crate::players::{Parts, Repeat};
use std::{cell::Cell, collections::VecDeque, time::Instant};
use windows::{
    core::{w, Result as Told, BSTR},
    Win32::{System::Variant::VARIANT, UI::Input::KeyboardAndMouse::VK_ESCAPE},
};

pub(super) mod says;

type El = IUIAutomationElement;
/// Whether the song that plays still is the one that is meant. It gets the
/// words of the bar, which can be ahead of what Windows is shown.
pub type Still = Arc<dyn Fn(&[String]) -> bool + Send + Sync>;
/// For what is not about the song that plays.
pub fn any_song() -> Still {
    Arc::new(|_| true)
}

/// How long the parts of a player may take: a press to show in the bar, a
/// menu, a page, and what a search finds.
const FOLLOWS: Duration = Duration::from_millis(1500);
const MENU: Duration = Duration::from_millis(3000);
const SUBMENU: Duration = Duration::from_millis(800);
/// How long a window that was minimized needs to take a press.
const AWAKE: Duration = Duration::from_millis(150);
/// A menu that was told to close.
const DISMISSED: Duration = Duration::from_millis(300);
/// What calls itself a window or a dialog in WinUI, Apple Music's too, and
/// asks nothing: the list at the side, and the bars for a message, which are
/// there without one as well.
const NO_QUESTION: [&str; 2] = ["SplitViewPane", "Microsoft.UI.Xaml.Controls.InfoBar"];
/// A menu that has not come in its time can still come. For so long it is
/// waited for, to close it.
const LATE_MENU: Duration = Duration::from_millis(1500);
/// How long a row may stay empty before the list counts as read in part.
const EMPTY: Duration = Duration::from_millis(400);
const PAGE: Duration = Duration::from_secs(6);
const RESULTS: Duration = Duration::from_secs(10);
/// The page of the search before is still there for so long at most.
const TURNS: Duration = Duration::from_millis(1600);
/// How long a page without a single row stays so before it is believed.
const NOTHING: Duration = Duration::from_millis(1500);
/// A page of the same name as the one before it: nothing else tells that it
/// has come.
const SAME: Duration = Duration::from_millis(400);
/// How long the playlists at the side may be gone through.
const SIDES: Duration = match cfg!(test) {
    // Others may be building beside a test.
    true => Duration::from_secs(9),
    false => Duration::from_secs(4),
};
/// A list that has come to its end can get more songs then, and is looked at
/// for so long before it counts as whole.
const GROWS: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(50);
/// Between two looks at something that moves at once.
const SOON: Duration = Duration::from_millis(10);
/// A song is where it was told to be if it is so near, in seconds.
const NEAR: f64 = 2.5;
/// Songs of one page that are kept. The end of a longer list is still read.
const MOST: usize = 2000;

/// A part of the bar and what it should be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    Shuffle(bool),
    Repeat(Repeat),
    /// To a second of the song, and so many on or back.
    Seek(f64),
    Skip(f64),
    Favourite(bool),
}
/// Something that stands in a row: a song, an album, an artist. All of it are
/// words of the player, and never more than words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// Its title is the first, or the second behind a number.
    pub cells: Vec<String>,
    /// In seconds, where the row tells one.
    pub length: Option<u32>,
    /// The player marks it as a song (`Parts::song`).
    pub listed: bool,
}
impl Row {
    fn names(&self) -> &[String] {
        match self.cells.first() {
            Some(first) if self.cells.len() > 1 && first.bytes().all(|b| b.is_ascii_digit()) => {
                &self.cells[1..]
            }
            _ => &self.cells,
        }
    }
    pub fn title(&self) -> &str {
        self.names().first().map_or("", String::as_str)
    }
    /// Who it is by, for a song and an album.
    pub fn by(&self) -> &str {
        self.names().get(1).map_or("", String::as_str)
    }
    /// Whether it is a song, and no album, artist or heading.
    pub fn song(&self) -> bool {
        self.length.is_some() || self.listed || self.names().len() > 2
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Whether the window can be worked by now. A new request begins with it,
    /// and what was open before the last one is forgotten.
    Look,
    /// Whether it asks the person something, and nothing else.
    Asks,
    Turn(Turn),
    /// Presses the button of the bar that plays and pauses.
    PlayBar,
    /// Reads the playlists at the side, all of them.
    Lists,
    /// Shows the playlist of this place in the last `Lists`.
    Open(usize),
    /// Searches. `title` ends the wait as soon as it is there.
    Search {
        words: String,
        title: String,
    },
    /// Reads what a search shows that a link has opened.
    Results {
        title: String,
    },
    /// Waits for the page of this name, which a link has opened.
    Shown(String),
    /// Shows the page of a row that was found.
    Enter(usize),
    /// Plays all of the page that was shown last.
    PlayPage,
    /// Plays one row that was found.
    Play(usize),
    /// Reads the songs of the page that was shown last: all of them, for as
    /// long as new ones come and this much time is left, and else the end.
    /// One of this title ends it.
    Songs {
        all: Option<Duration>,
        until: Option<String>,
    },
    /// Puts the row, or the song that plays, into the playlist of this name.
    Add {
        row: Option<usize>,
        list: String,
    },
    /// Takes the row out of the playlist it is shown in.
    Remove(usize),
    /// Shows again what was shown before Sable came.
    Home,
}
/// What could not be found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    Bar,
    /// The part is there and does not say how it is, so it was not touched.
    State,
    Search,
    Page,
    PlayButton,
    Menu,
    /// The menu has no entry that plays it, or none with the playlist in it.
    Entry,
    /// Two playlists of that name stand in the menu.
    Twins,
    /// Another song plays than the one it was for. Nothing was pressed.
    Song,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// What there is to be worked. `asks`: the player waits for an answer of
    /// the person's.
    There {
        ready: bool,
        asks: bool,
    },
    /// It follows. `back` makes it as it was, and `at` is where the song is.
    Turned {
        back: Turn,
        at: Option<f64>,
    },
    Already,
    /// It was pressed once and nothing was seen of it.
    Unseen {
        back: Option<Turn>,
    },
    /// `whole`: these are all there are.
    Lists {
        names: Vec<String>,
        whole: bool,
    },
    /// `whole`: it is all there is.
    Rows {
        rows: Vec<Row>,
        whole: bool,
        count: Option<u32>,
    },
    /// Pressed or shown. What came of it is seen elsewhere.
    Done,
    /// The player asks something before it goes on.
    Asks,
    Lost(Lost),
    Stopped {
        back: Option<Turn>,
    },
}

/// A playlist at the side.
struct Side {
    id: String,
    name: String,
    el: El,
}
/// What was read in a window of a player, for the next order.
#[derive(Default)]
pub(super) struct Shown {
    app: Option<App>,
    lists: Vec<Side>,
    rows: Vec<(Row, El)>,
    /// The page that Sable has opened, and the playlist it is, by its place.
    page: Option<(String, Option<String>)>,
    /// The list on that page, while no search has been made since.
    list: Option<El>,
    /// The playlist that was open before.
    home: Option<Option<String>>,
}
impl Shown {
    fn shows(&mut self, called: String, of: Option<String>, page: Option<El>) {
        // Of a player nobody knows more of the window is the page, and what a
        // search finds stands in that as well.
        self.list = page.filter(|el| is(el, UIA_ListControlTypeId));
        self.page = Some((called, of))
    }
}

pub fn play(
    app: App,
    parts: &'static Parts,
    order: Order,
    terms: &Terms,
    still: &Still,
) -> Result<Said, Why> {
    let (terms, still) = (terms.clone(), still.clone());
    ask_for(REST, LIMIT * 2, move |hands| {
        hands.player(app, parts, order, &terms, &still)
    })
}

/// "3:05" and "1:02:03", in seconds.
fn length(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.split(':').collect();
    let number = |p: &&str| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(number) || parts.last()?.len() != 2 {
        return None;
    }
    parts
        .iter()
        .try_fold(0u32, |all, p| Some(all * 60 + p.parse::<u32>().ok()?))
}
/// What the name of a repeat button says, in the languages most players come
/// in. Only for one without a picture that is known.
fn repeats(name: &str) -> Option<Repeat> {
    const OFF: &str = "off,not,dont,disabled,nicht,aus,deaktiviert,pas,désactivé,désactivée,no,\
         non,não,desativado,desactivado,disattivato,niet,uit,nie,wyłączone,не,выкл,выключен,\
         вимкнено,kapalı,av,inte,ikke,fra,ei,pois,ne,vypnuto,ki,オフ,しない,안,끔,关闭,關閉,\
         不重复,不重複";
    const ALL: &str = "all,alle,alles,tout,tous,toutes,todo,todos,todas,tutto,tutti,tudo,\
         wszystko,wszystkie,все,всё,всі,tümünü,tümü,alla,kaikki,vše,összes,すべて,全曲,전체,모두,\
         全部,所有";
    const ONE: &str = "one,once,song,track,titel,einen,eines,un,une,titre,uno,una,brano,canción,\
         um,uma,música,één,nummer,jeden,utwór,один,песню,трек,одну,bir,şarkı,låt,sang,yksi,\
         kappale,jednu,skladbu,egy,1,1曲,한,곡,单曲,單曲";
    let name = words::fold(name);
    let alone = |w: &str| name.split(' ').any(|n| n == w);
    let has = |list: &str| list.split(',').any(|w| alone(w) || words::says(&name, w));
    if has(OFF) {
        Some(Repeat::Off)
    } else if has(ALL) {
        Some(Repeat::All)
    } else if has(ONE) {
        Some(Repeat::One)
    } else {
        None
    }
}
/// The name of a part without the words that are known in it: those of a song
/// or a list say nothing of what the part does, nor do the quotes round them.
fn without(name: &str, known: &[String]) -> String {
    let quote = |c: char| c.is_whitespace() || "\"'“”„‟‘’‚«»‹›「」『』《》״".contains(c);
    let mut rest = name.to_owned();
    for words in known.iter().filter(|k| !k.is_empty()) {
        if let Some((before, after)) = rest.split_once(words.as_str()) {
            let (before, after) = (before.trim_end_matches(quote), after);
            rest = format!("{before} {}", after.trim_start_matches(quote))
        }
    }
    rest.trim().to_owned()
}
/// Whether the name of a button says that it plays this now: "Play", or
/// "Play Bohemian Rhapsody by Queen". "Play next" does not.
fn plays(name: &str, known: &[String]) -> bool {
    says::play(&without(name, known))
}
/// The same for a part that is known by its id. One with only a picture on it
/// has no name to go by.
fn plays_or_says_nothing(name: &str, known: &[String]) -> bool {
    !words::named(name) || plays(name, known)
}

/// One look at a window, with all it takes to find something there. The whole
/// tree is searched: some players keep a button out of the part of it that is
/// meant for people.
struct Room<'a> {
    hands: &'a Hands,
    ward: &'a Ward,
    root: El,
    parts: &'static Parts,
    terms: &'a Terms,
    still: &'a Still,
    /// Fetches one thing, and the same with all there is in it.
    one: IUIAutomationCacheRequest,
    tree: IUIAutomationCacheRequest,
    /// Entries that are in no menu Sable has opened: those of a menu bar, and
    /// the one of every title bar.
    others: RefCell<Vec<Vec<i32>>>,
    /// The button whose menu Sable has opened, and until when that can come.
    opened: RefCell<Option<(El, Instant)>>,
    /// The windows of menus that were open before that.
    theirs: RefCell<Vec<isize>>,
    /// The window was minimized, and Sable has shown it.
    /// How it stood before that.
    woken: Cell<Option<WINDOWPLACEMENT>>,
    /// The player is gone or stuck. What was not found then is not missing.
    lost: Cell<Option<Why>>,
}
/// The page before a search.
#[derive(Default)]
struct Old {
    before: Vec<(Row, Vec<i32>)>,
    page: Vec<String>,
    /// It was for the same words.
    again: bool,
}
fn trace((row, el): &(Row, El)) -> (Row, Vec<i32>) {
    (row.clone(), list::identity(el))
}
/// What one look at a list gives.
#[derive(Default)]
struct Stop {
    rows: Vec<(Row, El)>,
    /// A row there has no words yet, or nothing was there at all.
    gap: bool,
    /// One has a button and no place for words, as one to add songs with.
    bare: bool,
}
/// How many rows at the top of a stop are known from the one before: the last
/// of those, and all before it. None where the two do not meet, and rows may
/// lie between them.
fn meet(before: &[Row], now: &[(Row, El)]) -> Option<usize> {
    let last = before.last()?;
    let is = |at: &usize| {
        let above = now[..*at].iter().rev().zip(before.iter().rev().skip(1));
        now[*at].0 == *last && above.into_iter().all(|((a, _), b)| a == b)
    };
    (0..now.len()).rev().find(is).map(|at| at + 1)
}
/// An entry of an open menu.
struct Entry {
    el: El,
    number: Vec<i32>,
    name: String,
    opens: bool,
    toggles: Option<bool>,
}

fn id(el: &El) -> String {
    unsafe { el.CachedAutomationId() }
        .unwrap_or_default()
        .to_string()
}
fn name(el: &El) -> String {
    list::tidy(&unsafe { el.CachedName() }.unwrap_or_default().to_string())
}
fn is(el: &El, kind: UIA_CONTROLTYPE_ID) -> bool {
    (unsafe { el.CachedControlType() }) == Ok(kind)
}
fn inside(el: &El) -> Vec<El> {
    // No children is no array at all.
    let Ok(all) = (unsafe { el.GetCachedChildren() }) else {
        return vec![];
    };
    let n = unsafe { all.Length() }.unwrap_or(0);
    (0..n)
        .filter_map(|i| unsafe { all.GetElement(i) }.ok())
        .collect()
}
fn a_row(el: &El) -> bool {
    is(el, UIA_ListItemControlTypeId) || is(el, UIA_DataItemControlTypeId)
}
/// What stands beside the rows of a list and holds none.
const ALONE: [UIA_CONTROLTYPE_ID; 7] = [
    UIA_TextControlTypeId,
    UIA_HyperlinkControlTypeId,
    UIA_ButtonControlTypeId,
    UIA_SplitButtonControlTypeId,
    UIA_ImageControlTypeId,
    UIA_ScrollBarControlTypeId,
    UIA_ProgressBarControlTypeId,
];
/// The words of a row in their order, without those on its buttons and those
/// of rows inside it.
fn cells(row: &El) -> Vec<String> {
    fn go(el: &El, deep: usize, out: &mut Vec<String>) {
        for part in inside(el) {
            let text = is(&part, UIA_TextControlTypeId) || is(&part, UIA_HyperlinkControlTypeId);
            let name = name(&part);
            // Pictures of a font have no letters.
            if text && words::named(&name) {
                out.push(name)
            } else if deep > 0 && !text && !is(&part, UIA_ButtonControlTypeId) && !a_row(&part) {
                go(&part, deep - 1, out)
            }
        }
    }
    let mut out = vec![];
    go(row, 4, &mut out);
    out
}
/// `None` for what is no row but holds some, and for one that is empty yet.
fn row(el: &El) -> Option<Row> {
    fn holds(el: &El, deep: usize) -> bool {
        inside(el)
            .iter()
            .any(|p| a_row(p) || deep > 0 && holds(p, deep - 1))
    }
    if holds(el, 6) {
        return None;
    }
    let mut cells = cells(el);
    if cells.is_empty() {
        cells = vec![name(el)]
            .into_iter()
            .filter(|n| words::named(n))
            .collect()
    }
    let last = cells.last().and_then(|c| length(c));
    if last.is_some() && cells.len() > 1 {
        cells.pop();
    }
    (!cells.is_empty()).then_some(Row {
        cells,
        length: last,
        listed: false,
    })
}
fn buttons(row: &El) -> Vec<El> {
    fn go(el: &El, deep: usize, out: &mut Vec<El>) {
        for part in inside(el) {
            if is(&part, UIA_ButtonControlTypeId) || is(&part, UIA_SplitButtonControlTypeId) {
                out.push(part)
            } else if deep > 0 && !a_row(&part) {
                go(&part, deep - 1, out)
            }
        }
    }
    let mut out = vec![];
    go(row, 5, &mut out);
    out
}
/// Whether a row has a place for words, beside those on its buttons.
fn worded(row: &El, deep: usize) -> bool {
    inside(row).iter().any(|part| {
        let button = is(part, UIA_ButtonControlTypeId) || is(part, UIA_SplitButtonControlTypeId);
        let text = is(part, UIA_TextControlTypeId) || is(part, UIA_HyperlinkControlTypeId);
        text || deep > 0 && !button && worded(part, deep - 1)
    })
}
fn toggled(el: &El) -> Option<bool> {
    let toggle =
        unsafe { el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) };
    Some(unsafe { toggle.ok()?.CurrentToggleState() }.ok()? == ToggleState_On)
}

impl Room<'_> {
    fn when(&self, property: UIA_PROPERTY_ID, value: VARIANT) -> Told<IUIAutomationCondition> {
        self.hands.is(property, value)
    }
    fn kind(&self, kind: UIA_CONTROLTYPE_ID) -> Told<IUIAutomationCondition> {
        self.when(UIA_ControlTypePropertyId, kind.0.into())
    }
    fn all(
        &self,
        of: &El,
        what: &IUIAutomationCondition,
        with: &IUIAutomationCacheRequest,
    ) -> Vec<El> {
        self.found(of, TreeScope_Descendants, what, with)
    }
    fn found(
        &self,
        of: &El,
        scope: TreeScope,
        what: &IUIAutomationCondition,
        with: &IUIAutomationCacheRequest,
    ) -> Vec<El> {
        let found = self.hands.patient(self.ward, || unsafe {
            match of.FindAllBuildCache(scope, what, with) {
                Ok(found) => Ok(Some(found)),
                // Nothing found is no array at all.
                Err(e) if e.code().is_ok() => Ok(None),
                Err(e) => Err(e),
            }
        });
        let found = match found {
            Ok(Some(found)) => found,
            Ok(None) => return vec![],
            Err(_) => {
                self.lost.set(self.lost.get().or(self.fails()));
                return vec![];
            }
        };
        let n = unsafe { found.Length() }.unwrap_or(0);
        (0..n)
            .filter_map(|i| unsafe { found.GetElement(i) }.ok())
            .collect()
    }
    /// Whether the window is gone or stuck by now.
    fn fails(&self) -> Option<Why> {
        let window = self.ward.window();
        if !unsafe { IsWindow(Some(window)) }.as_bool() {
            Some(Why::Gone)
        } else if !answers(window) {
            Some(Why::Hangs)
        } else {
            None
        }
    }
    /// The parts of this id, in the order of the window.
    fn every(&self, of: &El, id: &str) -> Vec<El> {
        match self.when(UIA_AutomationIdPropertyId, BSTR::from(id).into()) {
            Ok(what) if !id.is_empty() => self.all(of, &what, &self.one),
            _ => vec![],
        }
    }
    fn first(&self, of: &El, id: &str) -> Option<El> {
        if id.is_empty() {
            return None;
        }
        let what = self.when(UIA_AutomationIdPropertyId, BSTR::from(id).into());
        unsafe { of.FindFirstBuildCache(TreeScope_Descendants, &what.ok()?, &self.one) }.ok()
    }
    /// Those with this in their id.
    fn like(&self, of: &El, id: &str) -> Vec<El> {
        if id.is_empty() {
            return vec![];
        }
        let part = PropertyConditionFlags_MatchSubstring;
        let value = BSTR::from(id).into();
        let what = unsafe {
            self.hands
                .uia
                .CreatePropertyConditionEx(UIA_AutomationIdPropertyId, &value, part)
        };
        what.map_or(vec![], |what| self.all(of, &what, &self.one))
    }
    /// The bar is small. Where it has no id of its own the window is searched.
    fn bar(&self) -> El {
        self.first(&self.root, self.parts.bar)
            .unwrap_or_else(|| self.root.clone())
    }
    fn part(&self, id: &str) -> Option<El> {
        self.first(&self.bar(), id)
    }
    /// The same with all that is in it, as it is now.
    fn whole(&self, el: &El) -> Option<El> {
        unsafe { el.BuildUpdatedCache(&self.tree) }.ok()
    }
    fn wait(&self) {
        std::thread::sleep(LOOK)
    }
    /// Looks again and again until there is something.
    fn until<T>(&self, limit: Duration, look: impl FnMut() -> Option<T>) -> Option<T> {
        self.watch(limit, || self.terms.stopped(), look)
    }
    /// The same for what is put in order after a stop as well.
    fn at_last<T>(&self, limit: Duration, look: impl FnMut() -> Option<T>) -> Option<T> {
        self.watch(limit, || false, look)
    }
    fn watch<T>(
        &self,
        limit: Duration,
        ends: impl Fn() -> bool,
        mut look: impl FnMut() -> Option<T>,
    ) -> Option<T> {
        let end = Instant::now() + limit;
        loop {
            if let Some(found) = look() {
                return Some(found);
            }
            if Instant::now() >= end || ends() || self.lost.get().is_some() {
                return None;
            }
            self.wait()
        }
    }

    // ---- Pressing ----

    /// Uses a part once. What asks for money is the person's own, whatever id
    /// it has: without a subscription "Play" can be a way to buy one.
    fn press(&self, el: &El) -> Done<()> {
        self.press_for(el, &[])
    }
    /// The same for a part whose name has these words in it. They are those
    /// of a song or a list, and say nothing of what the part does.
    fn press_for(&self, el: &El, known: &[String]) -> Done<()> {
        let called = unsafe { el.CurrentName() }.unwrap_or_default().to_string();
        let called = without(&called, known);
        let about = words::About {
            kind: Kind::Button,
            name: &called,
            id: "",
            class: "",
            full: false,
            shows: shows::Shows::Nothing,
            filled: false,
            // A part of the player, which the table knows by its id.
            strays: false,
        };
        let care = words::weighs(about, &Work::Press, &*self.terms.weigh);
        if let Some(Care::Never(why)) = care {
            return Err(why);
        }
        if !unsafe { el.CurrentIsEnabled() }.map_err(fault)?.as_bool() {
            return Err(Why::Disabled);
        }
        let done = unsafe {
            if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            {
                p.Invoke()
            } else if let Ok(p) =
                el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            {
                p.Toggle()
            } else if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                UIA_SelectionItemPatternId,
            ) {
                p.Select()
            } else {
                return Err(Why::NoWay);
            }
        };
        match done.map_err(fault) {
            // A player that opens a menu can answer only once that is closed.
            Ok(()) | Err(Why::Hangs) => Ok(()),
            Err(why) => Err(why),
        }
    }
    fn select(&self, el: &El) -> Done<()> {
        let item = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
        };
        match item {
            Ok(item) => unsafe { item.Select() }.map_err(fault),
            Err(_) => self.press(el),
        }
    }
    fn chosen(&self, el: &El) -> bool {
        let item = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
        };
        item.and_then(|i| unsafe { i.CurrentIsSelected() })
            .is_ok_and(|b| b.as_bool())
    }
    /// Whether the player waits for an answer: a question inside its window,
    /// or one before it that holds it.
    fn asks(&self) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
        let window = self.ward.window();
        // One that is gone is not enabled either.
        if !unsafe { IsWindowEnabled(window) }.as_bool() {
            return unsafe { IsWindow(Some(window)) }.as_bool();
        }
        let dialog = || -> Told<Vec<El>> {
            let is = self.when(UIA_IsDialogPropertyId, true.into())?;
            let window = self.kind(UIA_WindowControlTypeId)?;
            let uia = &self.hands.uia;
            let mut asks = unsafe { uia.CreateOrCondition(&is, &window)? };
            for class in NO_QUESTION {
                let is = self.when(UIA_ClassNamePropertyId, BSTR::from(class).into())?;
                asks = unsafe { uia.CreateAndCondition(&asks, &uia.CreateNotCondition(&is)?)? };
            }
            Ok(self.all(&self.root, &asks, &self.one))
        };
        let seen = |el: &El| unsafe { el.CachedIsOffscreen() }.is_ok_and(|b| !b.as_bool());
        let hidden = self.ward.hidden && self.woken.get().is_none();
        dialog().is_ok_and(|all| all.iter().any(|el| hidden || seen(el)))
    }

    // ---- The bar ----

    /// What the button for repeating says: by its picture, else by its name.
    fn repeat(&self, el: &El) -> Option<Repeat> {
        fn names(el: &El, out: &mut String) {
            out.push_str(&unsafe { el.CachedName() }.unwrap_or_default().to_string());
            inside(el).iter().for_each(|p| names(p, out))
        }
        let now = self.whole(el)?;
        let mut all = String::new();
        names(&now, &mut all);
        let mark = all
            .chars()
            .find_map(|c| self.parts.marks.iter().find(|m| m.0 == c));
        mark.map(|m| m.1).or_else(|| repeats(&name(&now)))
    }
    fn turn(&self, turn: Turn) -> Done<Said> {
        match turn {
            Turn::Shuffle(on) => {
                let Some(el) = self.part(self.parts.shuffle) else {
                    return Ok(Said::Lost(Lost::Bar));
                };
                let Some(was) = toggled(&el) else {
                    return Ok(Said::Lost(Lost::State));
                };
                if was == on {
                    return Ok(Said::Already);
                }
                self.press(&el)?;
                let back = Turn::Shuffle(was);
                let so = self.until(FOLLOWS, || (toggled(&el) == Some(on)).then_some(()));
                Ok(self.turned(so.is_some(), back, None))
            }
            Turn::Repeat(to) => {
                let Some(el) = self.part(self.parts.repeat) else {
                    return Ok(Said::Lost(Lost::Bar));
                };
                let Some(was) = self.repeat(&el) else {
                    return Ok(Said::Lost(Lost::State));
                };
                let (mut now, back) = (was, Turn::Repeat(was));
                // It goes round three states, and says late which it is in.
                // Each is seen before the next press.
                for _ in 0..3 {
                    if now == to {
                        break;
                    }
                    if self.terms.stopped() {
                        let back = (now != was).then_some(back);
                        return Ok(Said::Stopped { back });
                    }
                    self.press(&el)?;
                    let next = self.until(FOLLOWS, || self.repeat(&el).filter(|n| *n != now));
                    match next {
                        Some(next) => now = next,
                        None => return Ok(self.turned(false, back, None)),
                    }
                }
                Ok(match now == to {
                    true if was == to => Said::Already,
                    so => self.turned(so, back, None),
                })
            }
            Turn::Seek(_) | Turn::Skip(_) => {
                let bar = self.bar();
                let el = self.parts.place.iter().find_map(|id| {
                    let here = self.first(&bar, id);
                    here.or_else(|| self.first(&self.root, id))
                });
                let range = el.and_then(|el| unsafe {
                    el.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(
                        UIA_RangeValuePatternId,
                    )
                    .ok()
                });
                let Some(range) = range else {
                    return Ok(Said::Lost(Lost::Bar));
                };
                let (was, least, most) = unsafe {
                    let was = range.CurrentValue().map_err(fault)?;
                    let least = range.CurrentMinimum().map_err(fault)?;
                    (was, least, range.CurrentMaximum().map_err(fault)?)
                };
                // Before a song is loaded there is nowhere to go.
                if most <= least {
                    return Ok(Said::Lost(Lost::State));
                }
                let to = match turn {
                    Turn::Skip(by) => was + by,
                    Turn::Seek(to) => to,
                    _ => was,
                };
                let to = to.max(least).min(most).round();
                unsafe { range.SetValue(to) }.map_err(fault)?;
                let start = Instant::now();
                let now = self.until(FOLLOWS, || {
                    let now = unsafe { range.CurrentValue() }.ok()?;
                    // The song goes on meanwhile.
                    let late = start.elapsed().as_secs_f64();
                    (-NEAR..=NEAR + late).contains(&(now - to)).then_some(now)
                });
                Ok(self.turned(now.is_some(), Turn::Seek(was), now))
            }
            Turn::Favourite(on) => {
                let Some(button) = self.part(self.parts.menu) else {
                    return Ok(Said::Lost(Lost::Bar));
                };
                // The one that is known, by its id or by its name. Another
                // switch in that menu does something else.
                let switch = |menu: Vec<Entry>| {
                    let known = |e: &Entry| match self.parts.favourite {
                        "" => says::favourite(&e.name),
                        known => id(&e.el) == known,
                    };
                    let mut all = menu.into_iter().filter(|e| e.toggles.is_some() && known(e));
                    all.next().filter(|_| all.next().is_none())
                };
                if !self.still_plays() {
                    return Ok(Said::Lost(Lost::Song));
                }
                let Some(menu) = self.menu(&button)? else {
                    return Ok(Said::Lost(Lost::Menu));
                };
                let Some(entry) = switch(menu) else {
                    self.close(&button);
                    return Ok(Said::Lost(Lost::Entry));
                };
                // Of the song that was meant, or of the next one.
                let ours = self.still_plays();
                if !ours || entry.toggles == Some(on) || self.terms.stopped() {
                    self.close(&button);
                    return Ok(match ours {
                        false => Said::Lost(Lost::Song),
                        true if entry.toggles == Some(on) => Said::Already,
                        true => Said::Stopped { back: None },
                    });
                }
                self.press(&entry.el)?;
                // The menu closes with it, and says what is so when it opens
                // again.
                self.closes(&button);
                let now = match self.menu(&button)? {
                    Some(menu) => switch(menu).and_then(|e| e.toggles),
                    None => None,
                };
                self.close(&button);
                // The next song has a mark of its own.
                let so = now == Some(on) && self.still_plays();
                Ok(self.turned(so, Turn::Favourite(!on), None))
            }
        }
    }
    fn turned(&self, so: bool, back: Turn, at: Option<f64>) -> Said {
        match so {
            true => Said::Turned { back, at },
            false if self.terms.stopped() => Said::Stopped { back: Some(back) },
            false => Said::Unseen { back: Some(back) },
        }
    }

    /// Asked before the menu of the bar is opened, and once more right before
    /// something in it is pressed.
    fn still_plays(&self) -> bool {
        let text = self.kind(UIA_TextControlTypeId);
        let bar = self.first(&self.root, self.parts.bar);
        let says = match (bar, text) {
            (Some(bar), Ok(text)) => self.all(&bar, &text, &self.one),
            _ => vec![],
        };
        let says: Vec<String> = says.iter().map(name).collect();
        (self.still)(&says)
    }

    // ---- Menus ----

    /// The entries of every open menu. A menu can be a window of its own.
    fn entries(&self) -> Vec<Entry> {
        self.menu_entries(false)
    }
    /// Wait for closing menus to disappear, but never act on them.
    fn menu_entries(&self, for_command: bool) -> Vec<Entry> {
        let Ok(what) = self.kind(UIA_MenuItemControlTypeId) else {
            return vec![];
        };
        let mut found = self.all(&self.root, &what, &self.one);
        for window in work::windows_of(self.ward.app.pid) {
            if window == self.ward.app.window {
                continue;
            }
            // A fading WPF popup can still expose enabled menu items to
            // UI Automation after the window has stopped taking input.
            let window = HWND(window as _);
            if for_command {
                let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
                if style & WS_EX_TRANSPARENT.0 != 0 {
                    continue;
                }
            }
            let root = unsafe { self.hands.uia.ElementFromHandle(window) };
            if let Ok(root) = root {
                found.extend(self.all(&root, &what, &self.one))
            }
        }
        let others = self.others.borrow();
        let mut out: Vec<Entry> = vec![];
        for el in found {
            let number = list::identity(&el);
            // A menu in a window of its own can be found in both. What has no
            // number is the menu of the title bar, which Windows answers for.
            let known = others.contains(&number) || out.iter().any(|e| e.number == number);
            if number.is_empty() || known {
                continue;
            }
            let state = |of, state| match list::yes(&el, of) {
                true => list::whole(&el, state),
                false => None,
            };
            let opens = state(
                UIA_IsExpandCollapsePatternAvailablePropertyId,
                UIA_ExpandCollapseExpandCollapseStatePropertyId,
            );
            let toggles = state(
                UIA_IsTogglePatternAvailablePropertyId,
                UIA_ToggleToggleStatePropertyId,
            );
            out.push(Entry {
                name: name(&el),
                opens: opens.is_some_and(|s| s != ExpandCollapseState_LeafNode.0),
                toggles: toggles.map(|s| s == ToggleState_On.0),
                number,
                el,
            })
        }
        out
    }
    /// A dismissed menu can still answer through a cached UI Automation
    /// element. Only press the same command in the menu that is open now.
    fn live_command(&self, entry: &Entry, parent: Option<&[i32]>) -> Done<El> {
        let live = self.menu_entries(true);
        if parent.is_some_and(|number| !live.iter().any(|e| e.opens && e.number == number)) {
            return Err(Why::Taken);
        }
        live.into_iter()
            .find(|e| !e.opens && e.number == entry.number && e.name == entry.name)
            .map(|e| e.el)
            .ok_or(Why::Taken)
    }
    /// The entries that come within a time, once there are no more of them.
    /// Those that were there and are gone again were closed by the person.
    fn come(&self, before: &[Entry], limit: Duration) -> Done<Vec<Entry>> {
        let begun = Instant::now();
        let mut last = 0;
        let new = self.until(limit.max(MENU), || {
            let mut now = self.entries();
            now.retain(|e| !before.iter().any(|b| b.number == e.number));
            if now.is_empty() && last > 0 {
                return Some(Err(Why::Taken));
            }
            // The time is for the first of them. On a busy PC a look takes
            // long, and what has begun to come is waited for.
            let none = now.is_empty() && begun.elapsed() >= limit;
            let settled = !now.is_empty() && now.len() == last;
            last = now.len();
            (none || settled).then_some(Ok(now))
        });
        new.unwrap_or(Ok(vec![]))
    }
    /// Shows a minimized window for as long as the order takes, if its menus
    /// need that. The person's own window stays in front.
    fn wake(&self) {
        let window = self.ward.window();
        let small = || unsafe { IsIconic(window) }.as_bool();
        if !self.parts.awake || !small() {
            return;
        }
        let mut place = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(window, &mut place) }.is_err() {
            return;
        }
        self.woken.set(Some(place));
        let _ = unsafe { ShowWindowAsync(window, SW_SHOWNOACTIVATE) };
        if self.until(SUBMENU, || (!small()).then_some(())).is_some() {
            std::thread::sleep(AWAKE)
        }
    }
    /// Minimizes it again, unless the person has gone to it by now. It keeps
    /// its place, and whether it comes back over the whole screen.
    fn rest(&self) {
        let window = self.ward.window();
        let Some(mut place) = self.woken.take() else {
            return;
        };
        if unsafe { GetForegroundWindow() } != window {
            place.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
            place.flags |= WPF_ASYNCWINDOWPLACEMENT;
            let _ = unsafe { SetWindowPlacement(window, &place) };
        }
    }
    /// Opens the menu of a button. `None` where none came.
    fn menu(&self, button: &El) -> Done<Option<Vec<Entry>>> {
        self.wake();
        if self.terms.stopped() {
            return Ok(None);
        }
        // Those that are open by now are the person's.
        *self.theirs.borrow_mut() = self.popups();
        let before = self.entries();
        let numbers = before.iter().map(|e| e.number.clone());
        self.others.borrow_mut().extend(numbers);
        *self.opened.borrow_mut() = Some((button.clone(), Instant::now() + MENU));
        let pattern = unsafe {
            button.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId,
            )
        };
        match pattern {
            Ok(p) => match unsafe { p.Expand() }.map_err(fault) {
                Ok(()) | Err(Why::Hangs) => {}
                Err(_) => self.press(button)?,
            },
            Err(_) => self.press(button)?,
        }
        let new = self.come(&before, MENU)?;
        if new.is_empty() && !self.terms.stopped() {
            // Nobody waits for it any more, and it can come all the same.
            *self.opened.borrow_mut() = Some((button.clone(), Instant::now() + LATE_MENU))
        }
        Ok((!new.is_empty()).then_some(new))
    }
    /// After a press in a menu, which closes with it in most players.
    fn closes(&self, button: &El) {
        let gone = self.until(SUBMENU, || self.entries().is_empty().then_some(()));
        match gone {
            Some(()) => *self.opened.borrow_mut() = None,
            None => self.close(button),
        }
    }
    /// Closes the menu that Sable has opened and that is there still, or comes
    /// only now. The person's stop is for what Sable does, and not for this.
    fn tidy(&self) {
        let Some((button, end)) = self.opened.take() else {
            return;
        };
        let left = end.saturating_duration_since(Instant::now());
        let there = self.at_last(left, || (!self.entries().is_empty()).then_some(()));
        if there.is_some() {
            self.close(&button)
        }
    }
    /// Closes what is open, without the keyboard: by what lies behind the
    /// menu, else by the menu's own window, else by its button.
    fn close(&self, button: &El) {
        *self.opened.borrow_mut() = None;
        if self.entries().is_empty() {
            return;
        }
        let shut = |limit| {
            self.at_last(limit, || self.entries().is_empty().then_some(()))
                .is_some()
        };
        if let Some(away) = self.first(&self.root, self.parts.away) {
            if self.press(&away).is_ok() && shut(SUBMENU) {
                return;
            }
        }
        // One for the menu, and one for each that it has opened.
        for _ in 0..3 {
            if self.dismiss() && shut(DISMISSED) {
                return;
            }
        }
        if shut(SUBMENU) {
            return;
        }
        let pattern = unsafe {
            button.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId,
            )
        };
        // Never with a press: that could open it once more.
        if let Ok(p) = pattern {
            let _ = unsafe { p.Collapse() };
        }
    }
    /// The windows of the menus that are open in the app.
    fn popups(&self) -> Vec<isize> {
        let mut all = work::windows_of(self.ward.app.pid);
        all.retain(|w| class(HWND(*w as _)) == POPUP);
        all
    }
    /// Escape, given to the windows of the menus that Sable has opened and to
    /// nothing else. The keyboard and the window in front stay as they are.
    fn dismiss(&self) -> bool {
        let mut any = false;
        let theirs = self.theirs.borrow();
        for window in self.popups().into_iter().filter(|w| !theirs.contains(w)) {
            let menu = HWND(window as _);
            unsafe {
                let Ok(takes) = FindWindowExW(Some(menu), None, w!("InputSiteWindowClass"), None)
                else {
                    continue;
                };
                let key = WPARAM(VK_ESCAPE.0 as usize);
                let down = PostMessageW(Some(takes), WM_KEYDOWN, key, LPARAM(0x0001_0001));
                let up = PostMessageW(Some(takes), WM_KEYUP, key, LPARAM(0xC001_0001));
                any |= down.is_ok() && up.is_ok()
            }
        }
        any
    }
    /// The button of a row that opens its menu.
    fn more(&self, row: &El) -> Option<El> {
        if !self.parts.menus {
            return None;
        }
        let item = unsafe {
            row.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
        };
        if let Ok(item) = item {
            let _ = unsafe { item.ScrollIntoView() };
        }
        self.until(SUBMENU, || buttons(&self.whole(row)?).pop())
    }

    // ---- Lists ----

    /// What scrolls the list something stands in, and a list itself, with the
    /// part that has all of it.
    fn scroller(&self, el: &El) -> Option<(IUIAutomationScrollPattern, El)> {
        let walker = unsafe { self.hands.uia.RawViewWalker() }.ok()?;
        let mut at = el.clone();
        for _ in 0..10 {
            let scroll = unsafe {
                at.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
            };
            if let Ok(scroll) = scroll {
                if unsafe { scroll.CurrentVerticallyScrollable() }.is_ok_and(|b| b.as_bool()) {
                    return Some((scroll, at));
                }
            }
            at = unsafe { walker.GetParentElement(&at) }.ok()?;
        }
        None
    }
    fn scroll(&self, by: &IUIAutomationScrollPattern, to: f64) {
        self.moves(by, to);
        // The rows come a moment after the list has moved.
        std::thread::sleep(LOOK)
    }
    /// Moves a list, and waits until it says that it is there. Lists of rows
    /// stop at the row that is nearest.
    fn moves(&self, by: &IUIAutomationScrollPattern, to: f64) {
        let at = || unsafe { by.CurrentVerticalScrollPercent() }.unwrap_or(to);
        let from = at();
        // Minus one leaves the other way alone.
        if unsafe { by.SetScrollPercent(-1., to) }.is_err() {
            return;
        }
        let near = (to - from).abs() / 10.;
        let (mut last, mut same) = (from, 0);
        let end = Instant::now() + Duration::from_millis(400);
        while Instant::now() < end && !self.terms.stopped() {
            let now = at();
            same = if now == last && now != from {
                same + 1
            } else {
                0
            };
            if (now - to).abs() <= near || same > 3 {
                return;
            }
            last = now;
            std::thread::sleep(SOON)
        }
    }
    /// Reads a list from its top for as long as new rows come, and says
    /// whether that was all of it. Where the time is over, its end is read all
    /// the same: new songs stand there. `ends`: this row is enough.
    ///
    /// A stop goes on by nearly all that is in sight, and each of them has to
    /// begin with rows of the one before. Where it does not, one fell between
    /// the two, and it goes back.
    fn read_on(
        &self,
        list: &El,
        by: &IUIAutomationScrollPattern,
        time: Duration,
        ends: impl Fn(&Row) -> bool,
        rows: &mut Vec<(Row, El)>,
    ) -> bool {
        let at = || unsafe { by.CurrentVerticalScrollPercent() }.unwrap_or(0.);
        let sight = || unsafe { by.CurrentVerticalViewSize() }.unwrap_or(50.);
        // As much as is in sight, on the way that the list can go.
        let view = || {
            let sight = sight();
            sight / (100. - sight).max(1.) * 100.
        };
        let (was, end) = (at(), Instant::now() + time);
        let over = || self.terms.stopped() || Instant::now() >= end;
        // Adds what is new, and says whether there was room for it.
        let mut keep = |new: Vec<(Row, El)>| {
            let mut room = true;
            for (row, el) in new {
                if rows.iter().any(|(r, _)| *r == row) {
                    continue;
                }
                match rows.len() < MOST {
                    true => rows.push((row, el)),
                    false => room = false,
                }
            }
            room
        };
        let (mut last, mut least): (Vec<Row>, _) = (vec![], usize::MAX);
        let (mut here, mut to) = (0f64, 0f64);
        let (mut whole, mut found) = (true, false);
        self.scroll(by, 0.);
        loop {
            self.moves(by, to);
            let mut stop = self.look_at(list, &last, false);
            let known = match last.is_empty() {
                true => Some(0),
                false => meet(&last, &stop.rows),
            };
            // Less than a fifth of what is in sight is no way back.
            if known.is_none() && to - here > view() / 5. {
                if over() {
                    whole = false;
                    break;
                }
                to = here + (to - here) / 2.;
                continue;
            }
            whole &= known.is_some() && !stop.gap;
            least = least.min(stop.rows.len());
            found = stop.rows.iter().any(|(r, _)| ends(r));
            let new = stop.rows.split_off(known.unwrap_or(0).min(stop.rows.len()));
            let read = stop.rows.iter().chain(&new).map(|(r, _)| r.clone());
            let read: Vec<Row> = read.collect();
            if !read.is_empty() {
                last = read
            }
            whole &= keep(new);
            if found {
                break;
            }
            (here, to) = (to, to.max(here));
            if to >= 100. {
                // More can come once somebody has seen the end. These are all
                // of them when the last one still is the last.
                let full = sight();
                let grows = || (at() < 99.5 || (sight() - full).abs() > 1e-6).then_some(());
                if self.until(GROWS, grows).is_none() {
                    let now = self.in_sight(list, false).rows;
                    if now.last().map(|(r, _)| r) == last.last() && grows().is_none() {
                        break;
                    }
                }
                here = at()
            }
            if over() {
                whole = false;
                break;
            }
            // At least two rows of this one are in the next.
            let part = match least {
                0..5 => 0.7,
                n => (n - 3) as f64 / n as f64,
            };
            to = (here + (view() * part).max(0.01)).min(100.)
        }
        if !whole && !found && to < 100. && !self.terms.stopped() {
            self.scroll(by, 100.);
            keep(self.look_at(list, &[], false).rows);
        }
        // As it was, and nobody waits for that.
        let _ = unsafe { by.SetScrollPercent(-1., was.max(0.)) };
        whole && !found
    }
    /// Goes through the playlists at the side from their top, and hands each
    /// stop to `look`, until that has enough or the time is over. The list is
    /// put back. Whether it came to the end.
    fn through(&self, by: &IUIAutomationScrollPattern, mut look: impl FnMut() -> bool) -> bool {
        let at = |p: &IUIAutomationScrollPattern| {
            unsafe { p.CurrentVerticalScrollPercent() }.unwrap_or(0.)
        };
        let (was, end) = (at(by), Instant::now() + SIDES);
        // Seven tenths of what is in sight: no row falls between two stops.
        let sight = unsafe { by.CurrentVerticalViewSize() }.unwrap_or(50.);
        let step = (sight / (100. - sight).max(1.) * 70.).clamp(0.5, 100.);
        let (mut to, mut whole) = (0f64, false);
        loop {
            self.scroll(by, to);
            if look() {
                break;
            }
            if to >= 100. {
                whole = true;
                break;
            }
            if self.terms.stopped() || Instant::now() >= end {
                break;
            }
            to = (to + step).min(100.)
        }
        self.scroll(by, was.max(0.));
        whole
    }
    fn sides(&self) -> Vec<Side> {
        self.sides_of(&self.root)
    }
    /// The same in a part of the window, which takes less time.
    fn sides_of(&self, of: &El) -> Vec<Side> {
        let found = self.like(of, self.parts.playlist);
        found
            .into_iter()
            .filter(|el| words::named(&name(el)))
            .map(|el| Side {
                id: id(&el),
                name: name(&el),
                el,
            })
            .collect()
    }
    /// With whether these are all of them.
    fn lists(&self) -> (Vec<Side>, bool) {
        let mut all = self.sides();
        let Some((by, of)) = all.first().and_then(|s| self.scroller(&s.el)) else {
            return (all, true);
        };
        // In the order of the window from here on.
        all.clear();
        let whole = self.through(&by, || {
            for side in self.sides_of(&of) {
                if !all.iter().any(|s| s.id == side.id) {
                    all.push(side)
                }
            }
            false
        });
        (all, whole)
    }
    /// A playlist at the side as it is now. It may have to be looked for.
    fn side(&self, id: &str) -> Option<El> {
        self.first(&self.root, id).or_else(|| {
            let any = self.sides();
            let (by, of) = self.scroller(&any.first()?.el)?;
            let mut found = None;
            self.through(&by, || {
                found = self.first(&of, id);
                // It is gone again once the list is back where it was.
                if let Some(el) = &found {
                    let _ = self.select(el);
                }
                found.is_some()
            });
            found
        })
    }
    /// Whether the head of a list has this name: all of it, or a text that
    /// only begins with it.
    fn headed(&self, list: &El, called: &str) -> Option<bool> {
        let called = words::fold(called);
        let begins = |text: &str| {
            let text = words::fold(text);
            text.strip_prefix(called.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        };
        let walker = unsafe { self.hands.uia.RawViewWalker() }.ok()?;
        // Only the head is fetched, as a page can have many rows.
        let head = unsafe { walker.GetFirstChildElementBuildCache(list, &self.tree) }.ok()?;
        // "Gym" is not the head of "Gym 2025" while it says its name alone.
        let cells = cells(&head);
        if cells.first().is_some_and(|t| words::fold(t) == called) {
            return Some(true);
        }
        (begins(&name(&head)) && (cells.is_empty() || begins(&cells[0]))).then_some(false)
    }
    /// The page of this name: the list whose head has it, or whatever else
    /// says it outside the lists at the side.
    fn page(&self, called: &str) -> Option<El> {
        let lists = self.kind(UIA_ListControlTypeId).ok()?;
        let queue = |el: &El| !self.parts.queue.is_empty() && id(el).starts_with(self.parts.queue);
        let mut near = None;
        for el in self.all(&self.root, &lists, &self.one) {
            if queue(&el) {
                continue;
            }
            match self.headed(&el, called) {
                Some(true) => return Some(el),
                Some(false) if near.is_none() => near = Some(el),
                _ => {}
            }
        }
        if near.is_some() || !self.parts.playlist.is_empty() {
            return near;
        }
        // A player nobody knows more of.
        let called = words::fold(called);
        let text = self.kind(UIA_TextControlTypeId).ok()?;
        let says = self.all(&self.root, &text, &self.one);
        let there = says.iter().any(|el| words::fold(&name(el)) == called);
        there.then(|| self.root.clone())
    }
    /// The songs in the window, from the top down, without those of `queues`:
    /// what comes next stands in there as well, and is no result. Nor is the
    /// page that Sable itself has opened, and whether that still is there
    /// comes with it.
    fn rows(&self, queues: &[El], shown: &Shown) -> (Vec<(Row, El)>, bool) {
        let what = || -> Told<(IUIAutomationCondition, IUIAutomationCondition)> {
            let (item, data, list) = (
                self.kind(UIA_ListItemControlTypeId)?,
                self.kind(UIA_DataItemControlTypeId)?,
                self.kind(UIA_ListControlTypeId)?,
            );
            let rows = unsafe { self.hands.uia.CreateOrCondition(&item, &data) }?;
            let all = unsafe { self.hands.uia.CreateOrCondition(&rows, &list) }?;
            Ok((all, rows))
        };
        let Ok((what, rows)) = what() else {
            return (vec![], false);
        };
        // The whole window is gone through once for all of it.
        let all = self.all(&self.root, &what, &self.one);
        // A list that was taken away can still answer. And one can be filled
        // with what was found, which its head tells.
        let own = shown.list.as_ref().filter(|own| {
            let number = list::identity(own);
            let there = all.iter().any(|el| list::identity(el) == number);
            let called = shown.page.as_ref().map_or("", |p| &p.0);
            there && self.headed(own, called).is_some()
        });
        let side =
            |el: &El| !self.parts.playlist.is_empty() && id(el).contains(self.parts.playlist);
        let mut all: Vec<&El> = all.iter().filter(|el| a_row(el) && !side(el)).collect();
        // Most often they stand in the list itself, which is quick to see.
        // What is left then can still be deeper in one of them.
        for scope in [TreeScope_Children, TreeScope_Descendants] {
            for queue in queues.iter().chain(own) {
                if all.is_empty() || self.terms.stopped() {
                    break;
                }
                let theirs = self.found(queue, scope, &rows, &self.one);
                let theirs: Vec<Vec<i32>> = theirs.iter().map(list::identity).collect();
                all.retain(|el| !theirs.contains(&list::identity(el)))
            }
        }
        // What is in a row is only read for those that count. On a busy PC
        // that takes longer than all the rest.
        let all = all.into_iter().take_while(|_| !self.terms.stopped());
        let all = all.filter_map(|el| self.whole(el));
        let rows = all.filter_map(|el| {
            let mut row = row(&el)?;
            let marked = |p: &El| id(p) == self.parts.song;
            row.listed = !self.parts.song.is_empty() && inside(&el).iter().any(marked);
            Some((row, el))
        });
        (rows.collect(), own.is_some())
    }
    /// The rows of a list as parts of the window, without what is in them.
    /// They can stand in groups.
    fn parts_of(&self, list: &El, deep: usize, out: &mut Vec<El>) {
        let Ok(any) = (unsafe { self.hands.uia.CreateTrueCondition() }) else {
            return;
        };
        for part in self.found(list, TreeScope_Children, &any, &self.one) {
            if a_row(&part) {
                out.push(part)
            } else if deep > 0 && !ALONE.iter().any(|kind| is(&part, *kind)) {
                self.parts_of(&part, deep - 1, out)
            }
        }
    }
    /// The rows of a list that are in sight. It keeps some above and below
    /// them, and can keep others from where it was before: reading those
    /// takes most of the time, and nobody knows what lies between. Where none
    /// says that it is in sight, as in a window that is away, all are read.
    /// `all`: so they are in any case, as in a list that does not move.
    fn in_sight(&self, list: &El, all: bool) -> Stop {
        fn take(part: El, deep: usize, stop: &mut Stop) {
            if !a_row(&part) {
                if deep > 0 {
                    let all = inside(&part);
                    all.into_iter().for_each(|p| take(p, deep - 1, stop))
                }
                return;
            }
            let before = stop.rows.len();
            if let Some(row) = row(&part) {
                return stop.rows.push((row, part));
            }
            let all = inside(&part);
            all.into_iter()
                .for_each(|p| take(p, deep.saturating_sub(1), stop));
            if stop.rows.len() == before {
                match worded(&part, 5) || buttons(&part).is_empty() {
                    true => stop.gap = true,
                    false => stop.bare = true,
                }
            }
        }
        let mut there = vec![];
        self.parts_of(list, 4, &mut there);
        let seen = |el: &El| unsafe { el.CachedIsOffscreen() }.is_ok_and(|b| !b.as_bool());
        let (from, to) = match all {
            true => (0, usize::MAX),
            false => (
                there.iter().position(seen).unwrap_or(0),
                there.iter().rposition(seen).unwrap_or(usize::MAX),
            ),
        };
        let mut stop = Stop::default();
        for (at, el) in there.iter().enumerate() {
            if (from..=to).contains(&at) {
                match self.whole(el) {
                    Some(el) => take(el, 4, &mut stop),
                    None => stop.gap = true,
                }
            }
        }
        stop.gap |= stop.rows.is_empty();
        stop
    }
    /// The same once the list has moved. `last` are those of the stop before:
    /// it can answer with them for a moment, and is asked again then.
    fn look_at(&self, list: &El, last: &[Row], all: bool) -> Stop {
        let start = Instant::now();
        let (mut looks, mut stop) = (0, Stop::default());
        // A row gets its words a moment after it has come into sight, and one
        // that is to stay without them has none at the second look either.
        while !self.terms.stopped() && self.lost.get().is_none() {
            stop = self.in_sight(list, all);
            looks += 1;
            let known = meet(last, &stop.rows);
            let new = last.is_empty() || known.is_some_and(|n| n < stop.rows.len());
            let patience = match new || known.is_none() {
                true => EMPTY,
                // Most often there is nothing more.
                false => EMPTY / 3,
            };
            let good = new && !stop.gap && !(stop.bare && looks < 2);
            if good || looks > 2 && start.elapsed() >= patience {
                break;
            }
            std::thread::sleep(SOON)
        }
        stop
    }
    /// The lists whose rows no search has found: what comes next, and the one
    /// at the side with the playlists in it.
    fn beside(&self) -> Vec<El> {
        let mut all = self.like(&self.root, self.parts.queue);
        let side = self.sides().into_iter().next().and_then(|side| {
            let walker = unsafe { self.hands.uia.RawViewWalker() }.ok()?;
            let of = unsafe { walker.GetParentElement(&side.el) }.ok()?;
            // Where the playlists stand in the window itself it holds all.
            let kind = unsafe { of.CurrentControlType() }.ok()?;
            matches!(kind, UIA_ListControlTypeId | UIA_TreeControlTypeId).then_some(of)
        });
        all.extend(side);
        all
    }
    fn button_of_the_page(&self, page: &El, called: &str) -> Option<El> {
        let bar = self.first(&self.root, self.parts.bar);
        for of in [page, &self.root] {
            for id in self.parts.page {
                let in_bar: Vec<_> = bar
                    .iter()
                    .flat_map(|bar| self.every(bar, id))
                    .map(|el| list::identity(&el))
                    .collect();
                let known = [called.to_owned()];
                let mut all = self.every(of, id).into_iter();
                let there = all.find(|el| {
                    !in_bar.contains(&list::identity(el))
                        && plays_or_says_nothing(&name(el), &known)
                });
                if there.is_some() {
                    return there;
                }
            }
        }
        if !self.parts.page.is_empty() && self.parts.menus {
            return None;
        }
        self.by_name(&[called.to_owned()])
    }
    /// The one button that says it plays this. A plain "Play" is the one of
    /// the bar in most players, so it takes the title.
    fn by_name(&self, known: &[String]) -> Option<El> {
        let all = self.hands.read(self.ward, &self.root).ok()?;
        let title = words::fold(known.first()?);
        let is = |s: &&list::Seen| {
            s.kind == Kind::Button
                && plays(&s.name, known)
                && words::says(&words::fold(&s.name), &title)
        };
        all.iter().find(is).map(|s| s.el.clone())
    }

    // ---- Searching ----

    fn box_to_search(&self) -> Option<El> {
        let edit = |el: &El| is(el, UIA_EditControlTypeId);
        let known = self
            .every(&self.root, self.parts.search)
            .into_iter()
            .find(edit);
        known.or_else(|| {
            let all = self.hands.read(self.ward, &self.root).ok()?;
            let found = self
                .hands
                .search_box(self.ward, &self.root, &all, self.terms);
            found.map(|s| s.el)
        })
    }
    /// What starts the search: a button behind the box.
    fn starter(&self) -> Option<El> {
        self.first(&self.root, self.parts.go).or_else(|| {
            let all = self.hands.read(self.ward, &self.root).ok()?;
            let is = |s: &&list::Seen| s.kind == Kind::Button && words::opens_search(&s.name);
            all.iter().find(is).map(|s| s.el.clone())
        })
    }
    /// What the window says, without the times that go on by themselves.
    fn texts(&self) -> Vec<String> {
        let Ok(what) = self.kind(UIA_TextControlTypeId) else {
            return vec![];
        };
        let all = self.all(&self.root, &what, &self.one);
        let time = |t: &String| length(t.trim_start_matches(['-', '−'])).is_some();
        all.iter().map(name).filter(|t| !time(t)).collect()
    }
    fn busy(&self) -> bool {
        let what = self.kind(UIA_ProgressBarControlTypeId);
        what.is_ok_and(|what| {
            let all = self.all(&self.root, &what, &self.one);
            let seen = |el: &El| unsafe { el.CachedIsOffscreen() }.is_ok_and(|b| !b.as_bool());
            all.iter().any(seen)
        })
    }
    fn search(&self, shown: &mut Shown, text: &str, title: &str) -> Done<Said> {
        let text = harmless(text);
        if text.is_empty() || text.chars().count() > 200 {
            return Err(Why::Length);
        }
        let Some(field) = self.box_to_search() else {
            return Ok(Said::Lost(Lost::Search));
        };
        let queues = self.beside();
        let before: Vec<_> = self.rows(&queues, shown).0.iter().map(trace).collect();
        let value =
            unsafe { field.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) };
        let Ok(value) = value else {
            return Ok(Said::Lost(Lost::Search));
        };
        let written = || list::text(&field).map(|now| harmless(&now));
        let again = written().as_ref() == Some(&text);
        unsafe { value.SetValue(&BSTR::from(text.as_str())) }.map_err(fault)?;
        if self
            .until(FOLLOWS, || (written()? == text).then_some(()))
            .is_none()
        {
            return Ok(match self.terms.stopped() {
                true => Said::Stopped { back: None },
                false => Said::Lost(Lost::Search),
            });
        }
        let page = self.texts();
        match self.starter() {
            Some(go) => self.press(&go)?,
            // Many players search with each letter.
            None if self.parts.go.is_empty() => {}
            None => return Ok(Said::Lost(Lost::Search)),
        }
        let old = Old {
            before,
            page,
            again,
        };
        // An empty box is one the player has cleared.
        let ours = || written().is_none_or(|now| now.is_empty() || now == text);
        self.results(shown, title, &queues, old, ours)
    }
    /// Waits for what a search has found, while the search is still ours.
    fn results(
        &self,
        shown: &mut Shown,
        title: &str,
        queues: &[El],
        old: Old,
        ours: impl Fn() -> bool,
    ) -> Done<Said> {
        let (start, wanted) = (Instant::now(), words::fold(title));
        let (mut last, mut since) = (0, Instant::now());
        let (mut bare, mut quiet) = (vec![], Instant::now());
        let (mut rows, mut asked) = (vec![], Instant::now());
        // The page of before can stay for a moment. Only the same search finds
        // the same rows again.
        let stays = if old.again { TURNS } else { TURNS * 3 };
        while start.elapsed() < RESULTS && self.lost.get().is_none() {
            if self.terms.stopped() {
                return Ok(Said::Stopped { back: None });
            }
            self.wait();
            if !ours() {
                return Err(Why::Taken);
            }
            let own;
            (rows, own) = self.rows(queues, shown);
            if self.terms.stopped() {
                return Ok(Said::Stopped { back: None });
            }
            if start.elapsed() < stays {
                rows.retain(|r| !old.before.contains(&trace(r)))
            }
            if rows.len() != last {
                (last, since) = (rows.len(), Instant::now());
                continue;
            }
            if rows.is_empty() {
                // Each time that goes through the whole window.
                if asked.elapsed() >= NOTHING / 2 {
                    if self.asks() {
                        return Ok(Said::Asks);
                    }
                    asked = Instant::now()
                }
                if own {
                    continue;
                }
                // Another page has come, it stays as it is and nothing goes
                // round on it: it says that there is nothing.
                let now = self.texts();
                if now != bare {
                    (bare, quiet) = (now, Instant::now())
                } else if bare != old.page && quiet.elapsed() >= NOTHING && !self.busy() {
                    break;
                }
                continue;
            }
            // Its parts come one by one. A song that was asked for ends the
            // wait, and an album of its name does not come alone.
            let is = |r: &Row| r.song() && words::fold(r.title()) == wanted;
            let there = !wanted.is_empty() && rows.iter().any(|(r, _)| is(r));
            let still = Duration::from_millis(if there { 100 } else { 700 });
            if since.elapsed() >= still {
                break;
            }
        }
        if !rows.is_empty() {
            // Another page has come over it.
            shown.list = None
        }
        shown.rows = rows;
        Ok(self.told(shown, true, None))
    }
    fn told(&self, shown: &Shown, whole: bool, count: Option<u32>) -> Said {
        Said::Rows {
            rows: shown.rows.iter().map(|(r, _)| r.clone()).collect(),
            whole,
            count,
        }
    }
    /// How many rows the list says it has.
    fn count(&self, el: &El) -> Option<u32> {
        let value = unsafe { el.GetCurrentPropertyValue(UIA_SizeOfSetPropertyId) }.ok()?;
        u32::try_from(i32::try_from(&value).ok()?)
            .ok()
            .filter(|n| *n > 0)
    }
    /// The songs of the page that Sable has opened.
    fn songs(&self, shown: &mut Shown, all: Option<Duration>, until: Option<&str>) -> Done<Said> {
        let page = shown
            .page
            .as_ref()
            .and_then(|(called, _)| self.page(called));
        let Some(page) = page else {
            return Ok(Said::Lost(Lost::Page));
        };
        // Its rows stand in one list, and the first of them is the head.
        let title = until.map(words::fold);
        let ends = |r: &Row| r.song() && title.as_ref() == Some(&words::fold(r.title()));
        let mut rows: Vec<(Row, El)> = vec![];
        let end = Instant::now() + all.unwrap_or_default();
        let whole = loop {
            match (self.scroller(&page), all) {
                (Some((by, _)), Some(_)) => {
                    let time = end.saturating_duration_since(Instant::now());
                    rows.clear();
                    break self.read_on(&page, &by, time, ends, &mut rows);
                }
                (Some((by, _)), None) => {
                    self.scroll(&by, 100.);
                    rows = self.look_at(&page, &[], false).rows;
                    break false;
                }
                (None, _) => {
                    let stop = self.look_at(&page, &[], true);
                    let known = rows.iter().map(|(r, _)| r);
                    let same = known.eq(stop.rows.iter().map(|(r, _)| r));
                    rows = stop.rows;
                    // Its head can be there before its songs.
                    let over = self.terms.stopped() || Instant::now() >= end;
                    if same || over {
                        break (same || all.is_none()) && !stop.gap;
                    }
                    std::thread::sleep(GROWS)
                }
            }
        };
        let count = rows.last().and_then(|(_, el)| self.count(el));
        shown.rows = rows;
        if self.terms.stopped() {
            return Ok(Said::Stopped { back: None });
        }
        Ok(self.told(shown, whole, count))
    }
    /// Waits for the page of this name, and gives it. `old` is the one that
    /// was there before, of the same name.
    /// `of` is the list at the side it belongs to: while that is the one that
    /// is selected, nobody has gone elsewhere.
    fn turns_to(&self, called: &str, old: Option<Vec<i32>>, of: Option<&El>) -> Done<Option<El>> {
        let start = Instant::now();
        let mut ours = false;
        let turned = self.until(PAGE, || {
            if let Some(of) = of {
                let now = self.chosen(of);
                if ours && !now {
                    return Some(Err(Why::Taken));
                }
                ours = now
            }
            let page = self.page(called)?;
            let same = old.as_ref() == Some(&list::identity(&page));
            (!same || start.elapsed() >= SAME).then_some(Ok(page))
        });
        turned.transpose()
    }
    /// A row that was read, if it still is what it was.
    fn again<'s>(&self, shown: &'s Shown, at: usize) -> Done<(&'s Row, El)> {
        let (was, el) = shown.rows.get(at).ok_or(Why::Changed)?;
        let now = self.whole(el).ok_or(Why::Changed)?;
        match row(&now) {
            Some(now) if (&now.cells, now.length) == (&was.cells, was.length) => {
                Ok((was, el.clone()))
            }
            _ => Err(Why::Changed),
        }
    }
    /// The entry of a menu that plays this song: the one with its title that
    /// says so. Of a song called "Next" it is not "Play Next", which is
    /// shorter by its quotes.
    fn that_plays(&self, menu: Vec<Entry>, row: &Row) -> Option<Entry> {
        let title = words::fold(row.title());
        let has = |e: &Entry| {
            !e.opens
                && !title.is_empty()
                && words::fold(&e.name).contains(&title)
                && plays(&e.name, &row.cells)
        };
        let all = menu.into_iter().filter(has);
        all.max_by_key(|e| e.name.chars().count())
    }
    /// Opens one list after another in a menu, until one has the playlist.
    /// `lists` are all of them. `ours`: the menu is of the song that is meant.
    fn add(
        &self,
        button: &El,
        list: &str,
        lists: &[String],
        ours: impl Fn() -> Done<bool>,
    ) -> Done<Said> {
        if !ours()? {
            return Ok(Said::Lost(Lost::Song));
        }
        let Some(menu) = self.menu(button)? else {
            return Ok(Said::Lost(Lost::Menu));
        };
        let own = menu.len();
        let mut open = menu;
        // Many languages have the word. It only says where to look first, and
        // to wait there. An entry that has shown nothing gets a second, longer
        // look after the others.
        let more = open.iter().filter(|e| e.opens).map(|e| {
            let likely = says::add(&e.name);
            (e.number.clone(), if likely { MENU } else { SUBMENU })
        });
        let mut more: Vec<_> = more.collect();
        more.sort_by_key(|(_, limit)| std::cmp::Reverse(*limit));
        more.truncate(8);
        let mut more = VecDeque::from(more);
        let begun = Instant::now();
        while let Some((number, limit)) = more.pop_front() {
            if self.terms.stopped() {
                self.close(button);
                return Ok(Said::Stopped { back: None });
            }
            let current = self.menu_entries(true);
            let el = &current
                .iter()
                .find(|e| e.opens && e.number == number)
                .ok_or(Why::Taken)?
                .el;
            let pattern = unsafe {
                el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                    UIA_ExpandCollapsePatternId,
                )
            };
            // The person closed the menu, or did something else in it.
            let Ok(pattern) = pattern else {
                return Err(Why::Taken);
            };
            match unsafe { pattern.Expand() }.map_err(fault) {
                Ok(()) | Err(Why::Hangs) => {}
                Err(_) => continue,
            }
            let new = self.come(&open, limit)?;
            if new.is_empty() && limit < MENU && begun.elapsed() < MENU * 2 {
                more.push_back((number.clone(), MENU))
            }
            // A list can be called what an entry for sharing is called. Among
            // the person's lists there is more than one of theirs.
            let theirs = new.iter().filter(|e| lists.contains(&e.name)).count();
            let of_lists = theirs >= lists.len().min(2);
            let same = |e: &&Entry| !e.opens && e.name == list;
            let near = |e: &&Entry| !e.opens && words::fold(&e.name) == words::fold(list);
            let mut named: Vec<&Entry> = new.iter().filter(same).collect();
            if named.is_empty() && words::named(list) {
                named = new.iter().filter(near).collect()
            }
            match named[..] {
                [_, _, ..] if of_lists => {
                    self.close(button);
                    return Ok(Said::Lost(Lost::Twins));
                }
                [entry] if of_lists => {
                    let ours = ours();
                    if ours != Ok(true) || self.terms.stopped() {
                        self.close(button);
                        return Ok(match ours? {
                            true => Said::Stopped { back: None },
                            false => Said::Lost(Lost::Song),
                        });
                    }
                    let command = self.live_command(entry, Some(&number))?;
                    self.press_for(&command, std::slice::from_ref(&entry.name))?;
                    self.closes(button);
                    // "Already in this playlist": that is for the person.
                    let asks = self.until(LOOK * 6, || self.asks().then_some(()));
                    return Ok(if asks.is_some() {
                        Said::Asks
                    } else {
                        Said::Done
                    });
                }
                _ => {
                    let _ = unsafe { pattern.Collapse() };
                    // Those of this one are not to be taken for the next.
                    self.until(SUBMENU, || {
                        open = self.entries();
                        (open.len() <= own).then_some(())
                    });
                }
            }
        }
        self.close(button);
        Ok(Said::Lost(Lost::Entry))
    }

    fn order(&self, shown: &mut Shown, order: Order) -> Done<Said> {
        Ok(match order {
            Order::Look => {
                shown.home = None;
                Said::There {
                    ready: self.first(&self.root, self.parts.bar).is_some()
                        || self.box_to_search().is_some(),
                    asks: self.asks(),
                }
            }
            Order::Asks => Said::There {
                ready: true,
                asks: self.asks(),
            },
            Order::Turn(turn) => self.turn(turn)?,
            Order::PlayBar => match self.part(self.parts.play) {
                // "Pause" is for a song that plays already.
                Some(el) if !plays_or_says_nothing(&name(&el), &[]) => Said::Lost(Lost::PlayButton),
                Some(el) => {
                    self.press(&el)?;
                    Said::Done
                }
                None => Said::Lost(Lost::PlayButton),
            },
            Order::Lists => {
                if shown.home.is_none() {
                    let sides = self.sides();
                    let open = sides.iter().find(|s| self.chosen(&s.el));
                    shown.home = Some(open.map(|s| s.id.clone()))
                }
                let whole;
                (shown.lists, whole) = self.lists();
                if self.terms.stopped() {
                    return Ok(Said::Stopped { back: None });
                }
                Said::Lists {
                    names: shown.lists.iter().map(|s| s.name.clone()).collect(),
                    whole,
                }
            }
            Order::Open(at) => {
                let Some(side) = shown.lists.get(at) else {
                    return Err(Why::Old);
                };
                let (id, called) = (side.id.clone(), side.name.clone());
                let old = self.page(&called).map(|el| list::identity(&el));
                let Some(el) = self.side(&id) else {
                    return Err(Why::Changed);
                };
                let chosen = self.chosen(&el);
                let open = chosen && old.is_some();
                if chosen && !open {
                    // The results of a search lie over it, and to choose what
                    // is chosen does nothing. By way of another one it does.
                    let other = shown.lists.iter().find(|s| s.id != id);
                    if let Some(other) = other.and_then(|s| self.side(&s.id)) {
                        self.select(&other)?;
                        self.until(SAME, || (!self.chosen(&el)).then_some(()));
                    }
                }
                if !open {
                    self.select(&el)?
                }
                let there = match open {
                    true => self.page(&called),
                    false => self.turns_to(&called, old, Some(&el))?,
                };
                if self.terms.stopped() {
                    return Ok(Said::Stopped { back: None });
                }
                if there.is_none() {
                    return Ok(Said::Lost(Lost::Page));
                }
                shown.shows(called, Some(id), there);
                Said::Done
            }
            Order::Search { words, title } => self.search(shown, &words, &title)?,
            Order::Results { title } => {
                let queues = self.beside();
                self.results(shown, &title, &queues, Old::default(), || true)?
            }
            Order::Shown(called) => {
                let there = self.turns_to(&called, None, None)?;
                if self.terms.stopped() {
                    return Ok(Said::Stopped { back: None });
                }
                if there.is_none() {
                    return Ok(Said::Lost(Lost::Page));
                }
                shown.shows(called, None, there);
                Said::Done
            }
            Order::Enter(at) => {
                let (row, el) = self.again(shown, at)?;
                let called = row.title().to_owned();
                let old = self.page(&called).map(|el| list::identity(&el));
                self.press_for(&el, &row.cells)?;
                let there = self.turns_to(&called, old, None)?;
                if self.terms.stopped() {
                    return Ok(Said::Stopped { back: None });
                }
                if there.is_none() {
                    return Ok(match self.asks() {
                        true => Said::Asks,
                        false => Said::Lost(Lost::Page),
                    });
                }
                shown.shows(called, None, there);
                Said::Done
            }
            Order::PlayPage => {
                let Some((called, of)) = shown.page.clone() else {
                    return Err(Why::Old);
                };
                // Somebody has opened another page since.
                let Some(page) = self.page(&called) else {
                    return Err(Why::Taken);
                };
                let theirs = |of: &String| self.side(of).is_some_and(|el| !self.chosen(&el));
                if of.as_ref().is_some_and(theirs) {
                    return Err(Why::Taken);
                }
                let button = self.until(FOLLOWS, || self.button_of_the_page(&page, &called));
                match button {
                    Some(button) => {
                        self.press_for(&button, &[called])?;
                        Said::Done
                    }
                    None => Said::Lost(Lost::PlayButton),
                }
            }
            Order::Play(at) => {
                let (row, el) = self.again(shown, at)?;
                if !self.parts.menus {
                    // Only what says itself that it plays this.
                    let whole = self.whole(&el).ok_or(Why::Changed)?;
                    let this = |b: &El| plays(&name(b), &row.cells);
                    let button = buttons(&whole).into_iter().find(this);
                    let button = button.or_else(|| self.by_name(&row.cells));
                    return Ok(match button {
                        Some(button) => {
                            self.press_for(&button, &row.cells)?;
                            Said::Done
                        }
                        None => Said::Lost(Lost::PlayButton),
                    });
                }
                let Some(button) = self.more(&el) else {
                    return Ok(Said::Lost(Lost::Menu));
                };
                let Some(menu) = self.menu(&button)? else {
                    return Ok(Said::Lost(Lost::Menu));
                };
                match self.that_plays(menu, row) {
                    Some(_) if self.terms.stopped() => {
                        self.close(&button);
                        Said::Stopped { back: None }
                    }
                    Some(entry) => {
                        let command = self.live_command(&entry, None)?;
                        self.press_for(&command, &row.cells)?;
                        self.closes(&button);
                        Said::Done
                    }
                    None => {
                        self.close(&button);
                        Said::Lost(Lost::Entry)
                    }
                }
            }
            Order::Songs { all, until } => self.songs(shown, all, until.as_deref())?,
            Order::Add { row, list } => {
                let button = match row {
                    Some(at) => self.more(&self.again(shown, at)?.1),
                    None => self.part(self.parts.menu),
                };
                let mut lists: Vec<String> = vec![];
                for side in &shown.lists {
                    if !lists.contains(&side.name) {
                        lists.push(side.name.clone())
                    }
                }
                let ours = || match row {
                    Some(at) => self.again(shown, at).map(|_| true),
                    None => Ok(self.still_plays()),
                };
                match button {
                    Some(button) => self.add(&button, &list, &lists, ours)?,
                    None => Said::Lost(Lost::Menu),
                }
            }
            Order::Remove(at) => {
                let (_, el) = self.again(shown, at)?;
                let known = !self.parts.remove.is_empty();
                let Some(button) = self.more(&el).filter(|_| known) else {
                    return Ok(Said::Lost(Lost::Menu));
                };
                let Some(menu) = self.menu(&button)? else {
                    return Ok(Said::Lost(Lost::Menu));
                };
                match menu.iter().find(|e| id(&e.el) == self.parts.remove) {
                    Some(entry) => {
                        self.press(&entry.el)?;
                        self.closes(&button);
                        let asks = self.until(LOOK * 6, || self.asks().then_some(()));
                        match asks {
                            Some(()) => Said::Asks,
                            None => Said::Done,
                        }
                    }
                    None => {
                        self.close(&button);
                        Said::Lost(Lost::Entry)
                    }
                }
            }
            Order::Home => {
                // Only while it still is the page that Sable has opened.
                let ours = shown.page.as_ref().and_then(|(_, of)| of.clone());
                let still =
                    ours.is_some_and(|id| self.side(&id).is_some_and(|el| self.chosen(&el)));
                if let (true, Some(Some(id))) = (still, shown.home.take()) {
                    if let Some(el) = self.side(&id) {
                        self.select(&el)?
                    }
                }
                Said::Done
            }
        })
    }
}

impl Hands {
    fn player(
        &mut self,
        app: App,
        parts: &'static Parts,
        order: Order,
        terms: &Terms,
        still: &Still,
    ) -> Done<Said> {
        if terms.stopped() {
            return Ok(Said::Stopped { back: None });
        }
        // It may still be at work on what it was told just now.
        let end = Instant::now() + FOLLOWS;
        let ward = loop {
            match ward(app, &terms.excluded) {
                Err(Why::Hangs) if Instant::now() < end && !terms.stopped() => {}
                other => break other?,
            }
        };
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        let mut shown = std::mem::take(&mut self.player);
        // What was read in another window means nothing here.
        if shown.app != Some(app) {
            shown = Shown {
                app: Some(app),
                ..Default::default()
            }
        }
        let request = |scope| -> Told<IUIAutomationCacheRequest> {
            unsafe {
                let ask = self.uia.CreateCacheRequest()?;
                for property in [
                    UIA_NamePropertyId,
                    UIA_ControlTypePropertyId,
                    UIA_AutomationIdPropertyId,
                ] {
                    ask.AddProperty(property)?;
                }
                // Asked of one part, not of all in a row.
                for property in [
                    UIA_IsOffscreenPropertyId,
                    UIA_IsExpandCollapsePatternAvailablePropertyId,
                    UIA_ExpandCollapseExpandCollapseStatePropertyId,
                    UIA_IsTogglePatternAvailablePropertyId,
                    UIA_ToggleToggleStatePropertyId,
                ] {
                    if scope == TreeScope_Element {
                        ask.AddProperty(property)?;
                    }
                }
                ask.SetTreeFilter(&self.uia.RawViewCondition()?)?;
                ask.SetTreeScope(scope)?;
                Ok(ask)
            }
        };
        let room = Room {
            one: request(TreeScope_Element).map_err(fault)?,
            tree: request(TreeScope_Subtree).map_err(fault)?,
            hands: self,
            ward: &ward,
            root,
            parts,
            terms,
            still,
            others: Default::default(),
            opened: Default::default(),
            theirs: Default::default(),
            woken: Default::default(),
            lost: Default::default(),
        };
        let done = room.order(&mut shown, order);
        let done = match done {
            // What was pressed was pressed, and what was seen was seen. The
            // next order tells the rest.
            Ok(Said::Done | Said::Asks | Said::Already) => done,
            Ok(Said::Stopped { .. } | Said::Turned { .. }) => done,
            Err(Why::Taken) => {
                // The person has closed it.
                room.opened.take();
                done
            }
            // Nothing there is another thing than nobody there to ask.
            _ => match room.lost.get().or_else(|| room.fails()) {
                Some(why) => Err(why),
                None if terms.stopped() && matches!(done, Ok(Said::Lost(_))) => {
                    Ok(Said::Stopped { back: None })
                }
                None => done,
            },
        };
        room.tidy();
        // What it asks is for the person to see.
        if !matches!(done, Ok(Said::Asks)) {
            room.rest()
        }
        self.player = shown;
        done
    }
}

#[cfg(test)]
mod tests;
