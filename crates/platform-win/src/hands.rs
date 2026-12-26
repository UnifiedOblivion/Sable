//! Sable's hands: how it sees and works the controls of any app, through UI
//! Automation and nothing else. The focus and the pointer stay the person's.
//!
//! Everything here happens because somebody asked for it just now. Reading a
//! Chromium window leaves its accessibility on until that app restarts, so
//! nothing is ever read in advance. The one thread this needs is made on the
//! first request and gone half a minute after the last, with the client and
//! all it held.
//!
//! What a window says is material: names are cut, cleaned and handed on. A
//! control is worked without a question only where its state shows and can be
//! put back, or where its name is on the list of those that hurt nobody.
//! Every other one is asked about, also in a language nobody here reads.
//! Three doors
//! lead to a control, and each only to one that was read: [`look`] and
//! [`find`] give a numbered list, [`work`] works a number of it. Where only
//! real keys help, [`work`] says so and [`type_in`] does it. A browser has a
//! door of its own: [`browser`].
pub mod browser;
mod classic;
mod find;
mod harmless;
mod leads;
mod list;
pub mod player;
mod price;
mod sealed;
mod shows;
mod system;
mod typing;
mod ways;
mod words;
mod work;
use crate::{insert, Process};
pub use leads::Leads;
pub use list::sealed_inside;
use list::Held;
#[doc(hidden)]
pub use list::Offers;
pub use sealed::{browser as is_browser, inside as private_inside, sealed};
use serde::{Deserialize, Serialize};
#[doc(hidden)]
pub use shows::Looks;
use std::{
    cell::RefCell,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
pub use typing::harmless;
use windows::{
    core::{Interface, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        System::{Com::*, Threading::*},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

/// One window of an app, as the shell knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct App {
    pub window: isize,
    pub pid: u32,
}
/// What every request brings with it.
#[derive(Clone)]
pub struct Terms {
    /// Apps the person has closed to Sable's eyes.
    pub excluded: Vec<String>,
    /// Asked before every step.
    pub stop: Arc<dyn Fn() -> bool + Send + Sync>,
    /// What a control does, by its name. The list behind it is the one all of
    /// Ask goes by, which this crate cannot see.
    pub weigh: Arc<dyn Fn(&str) -> Weight + Send + Sync>,
    /// What the window was called when the person, or the model for them, was
    /// told what is in it. Words are for whoever a talk was with by then.
    pub window: Option<String>,
}
/// How much a name weighs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Free,
    /// Others notice it, it cannot be taken back, or nobody knows. The hands
    /// ask by a rule of their own, and this is for whoever plans the steps.
    Asks,
    /// The person does this themselves, whoever asks for it.
    Yours,
}
thread_local! {
    /// Whether whoever asked for what this thread does was let go meanwhile.
    static LATE: RefCell<Arc<AtomicBool>> = RefCell::default();
}
impl Terms {
    /// What nobody waits for any more is not begun: they were told that the
    /// app does not answer.
    fn stopped(&self) -> bool {
        (self.stop)() || LATE.with_borrow(|late| late.load(Ordering::SeqCst))
    }
}
/// Shows the person that Sable has the keyboard in one window: a closed line
/// round it, and the words on the Notch. No line, no hands: this is the only
/// way to a [`Pass`], and nothing is typed or moved without one.
pub trait Hold: Send + Sync {
    /// Comes back when the line stands on the screen.
    fn take(&self, window: HWND, app: &str) -> Result<Pass, Why>;
}
/// How a pass came to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The person's own hand. Only the person starts it again, and then the
    /// window is read anew.
    Touched,
    Stopped,
    /// There is a question to the person first.
    Asked,
    Done,
}
/// The right to use real keys in one window, for as long as its line is
/// closed. Every copy ends with the first that ends it, for good.
#[derive(Clone)]
pub struct Pass(Arc<Right>);
struct Right {
    window: isize,
    said: Instant,
    ended: AtomicBool,
    tell: Box<dyn Fn(Ended) + Send + Sync>,
}
impl Pass {
    /// Only for what shows the line, once it is on the screen. `said` is when
    /// the person was told. `tell` is called once, at the end, and maybe in
    /// the middle of a key of the person's: it may post a message and no more.
    pub fn shown(
        window: HWND,
        said: Instant,
        tell: impl Fn(Ended) + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Right {
            window: window.0 as isize,
            said,
            ended: AtomicBool::new(false),
            tell: Box::new(tell),
        }))
    }
    pub fn valid(&self) -> bool {
        !self.0.ended.load(Ordering::SeqCst)
    }
    pub fn end(&self, how: Ended) {
        if !self.0.ended.swap(true, Ordering::SeqCst) {
            (self.0.tell)(how)
        }
    }
    /// Whether it is good for this window now.
    fn fits(&self, window: isize) -> bool {
        self.valid() && self.0.window == window
    }
    /// How long ago the person was told, while it is good.
    fn told(&self) -> Option<Duration> {
        self.valid().then(|| self.0.said.elapsed())
    }
}
/// The six ways to work a control. The same as in the list of acts, which
/// this crate cannot see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    Press,
    Switch(bool),
    /// Into a field, or a number for a slider.
    Write(String),
    Choose,
    Open,
    Reveal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Button,
    Switch,
    /// One of several, of which one is chosen.
    Choice,
    Field,
    Link,
    /// Something that stands in a list, a table or a tree.
    Item,
    Tab,
    /// An entry of a menu.
    Entry,
    Slider,
    /// A field that opens a list.
    Picker,
    /// Something without a name for what it is, that can be worked.
    Part,
}
impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Switch => "switch",
            Self::Choice => "choice",
            Self::Field => "field",
            Self::Link => "link",
            Self::Item => "item",
            Self::Tab => "tab",
            Self::Entry => "menu entry",
            Self::Slider => "slider",
            Self::Picker => "picker",
            Self::Part => "control",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    None,
    On,
    Off,
    Mixed,
    Chosen,
    Open,
    Closed,
    /// A field, and whether anything is in it. What is in it stays there.
    Empty,
    Full,
    At(String),
}
impl State {
    pub fn word(&self) -> &str {
        match self {
            Self::None => "",
            Self::On => "on",
            Self::Off => "off",
            Self::Mixed => "partially on",
            Self::Chosen => "selected",
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Empty => "empty",
            Self::Full => "has text",
            Self::At(text) => text,
        }
    }
}
/// Why a control is asked about first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    /// By its name it does something that others notice or that cannot be
    /// taken back, or nothing says that it does not.
    Acts,
    /// Has no name anybody could say.
    Unnamed,
    /// Writes over words that are there.
    Replaces,
    /// Changes something in Windows' own settings.
    Setting,
    /// Words for a window that is called something else by now: the talk in it
    /// may be with somebody else.
    Moved,
}
/// What working a control asks of the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care {
    Free,
    Ask(Risk),
    Never(Why),
}
/// One line of the list. The number holds only for this list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub n: u16,
    pub kind: Kind,
    pub name: String,
    pub state: State,
    /// What the plainest use of it asks: a press, or words for a field.
    pub care: Care,
    /// Where it leads, if it is a link that says so. For the person and for
    /// the rules, and no part of the text: a model has no use for it.
    pub leads: Option<Leads>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub id: u32,
    /// What the window is called, on one line.
    pub title: String,
    pub items: Vec<Item>,
    /// Usable controls that did not fit.
    pub left_out: usize,
    /// Whether the word that was looked for is in any of the names. When it
    /// is in none, the list is what the window has.
    pub matched: bool,
}
impl View {
    /// The list as a model reads it. A name is always inside its quotes and
    /// on its own line, whatever the window calls it.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for i in &self.items {
            let state = i.state.word();
            let gap = if state.is_empty() { "" } else { " " };
            out += &format!("{} {} \"{}\"{gap}{state}\n", i.n, i.kind.word(), i.name);
        }
        if self.left_out > 0 {
            out += &format!("{} more left out\n", self.left_out);
        }
        out
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// A list of one.
    One(View),
    /// Several fit alike. The person says which.
    Many(View),
    Missing,
}
/// What was seen to follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The control itself: "off", then "on".
    State { before: String, after: String },
    /// It is called this now, as Play becomes Pause.
    Named(String),
    /// It is not there any more.
    Gone,
    /// A window of the app came.
    Opened,
    /// A window of the app went.
    Closed,
    /// Other controls came or went. The names are the window's words.
    Page { new: Vec<String>, gone: usize },
}
impl Change {
    /// For a model, which needs no second look with it.
    pub fn text(&self) -> String {
        match self {
            Self::State { before, after } => format!("{before} -> {after}"),
            Self::Named(name) => format!("now called \"{name}\""),
            Self::Gone => "gone".into(),
            Self::Opened => "a window opened".into(),
            Self::Closed => "a window closed".into(),
            Self::Page { new, gone } => format!(
                "new: {}; gone: {gone}",
                new.iter()
                    .map(|n| format!("\"{n}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}
/// What came of one step. The name is always the one the window gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Worked {
    Seen {
        name: String,
        change: Change,
        /// Takes it back, on the same control.
        back: Option<Work>,
    },
    /// It was so before. Nothing was done.
    Already { name: String },
    /// Done once, and nothing was seen to change. Never done again without
    /// a new look.
    Unseen { name: String },
    /// Nothing was done. It needs a yes to exactly this.
    Asks(Box<Asked>),
    /// Nothing was done. Only real keys reach this field, and the person
    /// has to be told before they are used. [`type_in`] finds it there.
    Keys { name: String, view: u32, on: u16 },
    /// After so many letters. Nothing at all but for typing.
    Stopped { typed: usize },
}
/// Everything the person has to know to say yes to one step, and so the one
/// thing their yes is good for: this control, this work, in this window as it
/// was. It is handed back with the yes and held against what is there then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub app: App,
    /// Windows' own number for the control. No other has it while this one
    /// lives, whatever it is called and wherever it stands.
    pub control: Vec<i32>,
    pub name: String,
    pub kind: Kind,
    pub risk: Risk,
    pub work: Work,
    /// What the title of the window says.
    pub window: String,
    /// Where others have the same name, which of them it is.
    pub twin: Option<Twin>,
    /// The words that would be written over.
    pub holds: Option<String>,
    /// Where it leads, if it is a link that says so.
    pub leads: Option<Leads>,
}
impl Asked {
    /// Whether a yes to this is a yes to that as well.
    fn covers(&self, now: &Self) -> bool {
        let same = |a: &Self, b: &Self| {
            a.app == b.app
                && a.control == b.control
                && a.name == b.name
                && a.kind == b.kind
                && a.work == b.work
                && a.twin == b.twin
                && a.holds == b.holds
                && a.leads == b.leads
                && still(&a.window) == still(&b.window)
        };
        !self.control.is_empty() && same(self, now)
    }
}
/// What tells a control from others of its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Twin {
    /// What it belongs to: the name of its row, or what stands beside it.
    By(String),
    /// Nothing but its place: the second of three.
    Nth(usize, usize),
}
/// A title without what comes and goes while nothing happens to the window:
/// the count of what is new, and the mark of what was not saved or read.
fn still(title: &str) -> &str {
    let mut rest = title.trim();
    loop {
        let before = rest;
        rest = rest
            .trim_start_matches(['•', '●', '*', '∙', '·', '!'])
            .trim_start();
        if let Some((count, after)) = rest.strip_prefix('(').and_then(|r| r.split_once(')')) {
            let count = count.trim_end_matches('+');
            if !count.is_empty() && count.chars().all(|c| c.is_ascii_digit()) {
                rest = after.trim_start()
            }
        }
        if rest == before {
            return rest;
        }
    }
}
/// Why nothing was done. Each has its own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Proofs and tests work nothing.
    Unarmed,
    /// The window is gone, or is another's now.
    Gone,
    /// A password manager, a private window, an app the person closed to
    /// Sable, or Sable itself.
    Sealed,
    /// It may be a private one: Vivaldi says that beside its address, and
    /// shows none, as in full screen.
    Unclear,
    Administrator,
    Terminal,
    RunBox,
    /// Windows Security.
    Protection,
    /// A store app Windows has put to sleep, or a page that was never read
    /// while it was in sight. Once its window is open it can be read.
    Asleep,
    Hangs,
    /// Windows would not let the window be read.
    Unreadable,
    /// The list is not the last one, or half a minute old.
    Old,
    /// The control is not what it was in the list.
    Changed,
    Disabled,
    Password,
    /// Payments, codes and whatever else is the person's own part.
    Yours,
    /// The control offers no way to do this.
    NoWay,
    /// Nothing to search with, and nothing that opens it.
    NoBox,
    ReadOnly,
    /// The person has done something else in the window meanwhile.
    Taken,
    // For typing alone.
    /// Nothing to type, or too much.
    Length,
    /// The person is using the keyboard or the pointer.
    Busy,
    /// The line round the window could not be shown.
    Unshown,
    Unwatched,
    /// Windows did not let the window come to the front.
    Behind,
    /// The keyboard did not go into the field.
    Outside,
    /// Windows took no keys for it.
    Refuses,
    // For places alone.
    OneScreen,
    /// The display it is to return to is unplugged.
    NoDisplay,
    /// A window that keeps its size.
    Fixed,
    /// Minimized, or it came out in one colour.
    NoPicture,
}
impl Why {
    pub fn says(self) -> &'static str {
        match self {
            Self::Unarmed => "Windows actions are off.",
            Self::Gone => "That window is no longer open.",
            Self::Sealed => "Sable doesn’t read this window.",
            Self::Unclear => {
                "Sable can’t tell whether this is a private window. \
                 Leave full screen or show the address bar, then try again."
            }
            Self::Administrator => "Windows won’t let Sable control administrator windows.",
            Self::Terminal => "Sable doesn’t type into terminals.",
            Self::RunBox => "Sable doesn’t use the Run box.",
            Self::Protection => "Sable leaves Windows Security to you.",
            Self::Asleep => "This app is asleep. Open its window first.",
            Self::Hangs => "The app isn’t responding.",
            Self::Unreadable => "Sable can’t read this window.",
            Self::Old => "The window may have changed since Sable looked.",
            Self::Changed => "That control isn’t there anymore.",
            Self::Disabled => "That control is disabled right now.",
            Self::Password => "Passwords are yours to type.",
            Self::Yours => "Sable leaves this part to you.",
            Self::NoWay => "The app doesn’t support that here.",
            Self::NoBox => "Couldn’t find the app’s Find box, so nothing was typed.",
            Self::ReadOnly => "This field can’t be edited.",
            Self::Taken => "You were using the window, so Sable stopped.",
            Self::Length => "Nothing to type, or the text is too long.",
            Self::Busy => "You were using the keyboard or mouse. Nothing was typed.",
            Self::Unshown => "Sable couldn’t show that it has the keyboard. Nothing was typed.",
            Self::Unwatched => "Sable couldn’t watch for your keys. Nothing was typed.",
            Self::Behind => "Windows didn’t bring the window to the front.",
            Self::Outside => "The field didn’t accept keyboard focus.",
            Self::Refuses => "Windows didn’t accept keys for this window.",
            Self::OneScreen => "There’s only one display.",
            Self::NoDisplay => "The display it was on isn’t connected.",
            Self::Fixed => "This window can’t be resized.",
            Self::NoPicture => "Sable couldn’t capture this window.",
        }
    }
}

type Done<T> = Result<T, Why>;

/// Whether anything outside this process may be touched. The interactive
/// session arms it. A test may only on a desktop of its own.
pub(crate) fn may() -> bool {
    #[cfg(test)]
    if crate::stage::here() {
        return true;
    }
    crate::hardware::armed()
}

/// Where a line of text is an order to the PC.
fn terminal(exe: &str, class: &str) -> bool {
    matches!(
        exe,
        "windowsterminal"
            | "wt"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "powershell_ise"
            | "conhost"
            | "openconsole"
            | "bash"
            | "wsl"
            | "wslg"
            | "ubuntu"
            | "nu"
            | "mintty"
            | "alacritty"
            | "wezterm-gui"
            | "ghostty"
            | "hyper"
            | "tabby"
            | "terminus"
            | "warp"
            | "wave"
            | "waveterm"
            | "rio"
            | "contour"
            | "extraterm"
            | "far"
            | "conemu"
            | "conemu64"
            | "conemuc"
            | "conemuc64"
            | "cmder"
            | "console"
            | "superputty"
            | "solar-putty"
            | "mremoteng"
            | "securecrt"
            | "xshell"
            | "termius"
            | "teraterm"
            | "ttermpro"
            | "zoc"
            | "zoc8"
            | "zoc9"
            | "fluentterminal"
            | "fluentterminal.app"
    )
        // Those that carry their version or their kind in the name of their
        // file: "putty-64bit", "MobaXterm_Personal_25.1".
        || ["putty", "kitty", "mobaxterm", "wezterm", "windowsterminal"]
            .iter()
            .any(|t| exe.starts_with(t))
        || matches!(
            class,
            "ConsoleWindowClass"
                | "CASCADIA_HOSTING_WINDOW_CLASS"
                | "mintty"
                | "VirtualConsoleClass"
                | "PuTTY"
                | "KiTTY"
                | "VTWin32"
                | "PseudoConsoleWindow"
        )
}

/// A window that may be worked, and what is known of it.
struct Ward {
    app: App,
    /// The program's file, without folder and ending, in lower case.
    exe: String,
    version: u64,
    class: String,
    /// Nobody can see it: in the tray, minimized or cloaked. Such a window
    /// tells its state late.
    hidden: bool,
    /// It is a window of Windows' own settings.
    system: bool,
}
impl Ward {
    fn window(&self) -> HWND {
        HWND(self.app.window as _)
    }
    /// What working this control in this window asks of the person.
    fn care(&self, uia: &IUIAutomation, s: &list::Seen, work: &Work, terms: &Terms) -> Care {
        self.asks(s.about(work, Some(uia)), work, terms)
    }
    fn asks(&self, mut about: words::About, work: &Work, terms: &Terms) -> Care {
        about.filled = work::filled(self.app.pid);
        match self.system {
            true => system::care(&self.exe, about, work, &*terms.weigh),
            false => words::care(about, work, &*terms.weigh),
        }
    }
}
/// The whole of it. That a window is private stands at the very end, behind
/// what a page calls itself, and pages may have names of any length.
pub(crate) fn title(h: HWND) -> String {
    unsafe {
        let mut text = vec![0u16; GetWindowTextLengthW(h).clamp(0, 0x7FFE) as usize + 1];
        let n = GetWindowTextW(h, &mut text).max(0) as usize;
        String::from_utf16_lossy(&text[..n])
    }
}
/// The window in which a WinUI app shows a menu that is open.
pub(crate) const POPUP: &str = "Microsoft.UI.Content.PopupWindowSiteBridge";
pub(crate) fn class(h: HWND) -> String {
    let mut text = [0u16; 256];
    let n = unsafe { GetClassNameW(h, &mut text) }.max(0) as usize;
    String::from_utf16_lossy(&text[..n])
}
/// The file of a program that this one may talk to.
pub(crate) fn image(pid: u32) -> Done<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|e| {
            if e.code() == E_ACCESSDENIED {
                Why::Administrator
            } else {
                Why::Gone
            }
        })?;
        let process = Process(process);
        if insert::above(process.0) {
            return Err(Why::Administrator);
        }
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut len,
        )
        .map_err(|_| Why::Unreadable)?;
        Ok(String::from_utf16_lossy(&name[..len as usize]))
    }
}
/// The window of the app that a store app's frame is around.
fn framed(frame: HWND) -> Option<u32> {
    let mut pid = 0;
    unsafe {
        let core = FindWindowExW(
            Some(frame),
            None,
            windows::core::w!("Windows.UI.Core.CoreWindow"),
            None,
        )
        .ok()?;
        GetWindowThreadProcessId(core, Some(&mut pid));
    }
    (pid != 0).then_some(pid)
}
/// The Run box of the shell: a dialog whose one field has this number.
fn runs_programs(h: HWND, class: &str) -> bool {
    const FIELD: i32 = 12298;
    class == "#32770"
        && unsafe { GetDlgItem(Some(h), FIELD) }
            .is_ok_and(|field| self::class(field).eq_ignore_ascii_case("ComboBox"))
}
/// What a window is closed to Sable for, by its program, class and title. A
/// caller who knows the program alone can ask with that, before anything.
pub fn closed(exe: &str, class: &str, title: &str, excluded: &[String]) -> Option<Why> {
    if sealed(exe, title, false, excluded) {
        return Some(Why::Sealed);
    }
    let exe = exe.to_lowercase();
    let exe = exe.strip_suffix(".exe").unwrap_or(&exe);
    if terminal(exe, class) {
        return Some(Why::Terminal);
    }
    (exe == "sechealthui").then_some(Why::Protection)
}
/// Everything that is looked at before a window is touched, each time it is.
fn ward(app: App, excluded: &[String]) -> Done<Ward> {
    ward_unless(app, |exe, class, title| closed(exe, class, title, excluded))
}
/// The same with another rule for what is closed to Sable.
fn ward_unless(app: App, closed: impl Fn(&str, &str, &str) -> Option<Why>) -> Done<Ward> {
    if !may() {
        return Err(Why::Unarmed);
    }
    let h = HWND(app.window as _);
    let mut pid = 0;
    unsafe {
        if !IsWindow(Some(h)).as_bool() || GetAncestor(h, GA_ROOT) != h {
            return Err(Why::Gone);
        }
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    if pid == 0 || pid != app.pid {
        return Err(Why::Gone);
    }
    let class = class(h);
    if class == "ApplicationFrameWindow" {
        pid = framed(h).ok_or(Why::Asleep)?;
    }
    if pid == std::process::id() {
        return Err(Why::Sealed);
    }
    let file = image(pid)?;
    let file = Path::new(&file);
    let exe = file
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if let Some(why) = closed(&exe, &class, &title(h)) {
        return Err(why);
    }
    if runs_programs(h, &class) {
        return Err(Why::RunBox);
    }
    if !answers(h) {
        return Err(Why::Hangs);
    }
    let version = file
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_secs());
    Ok(Ward {
        app,
        system: system::is(&exe, &class, h),
        exe,
        version,
        class,
        hidden: unseen(h),
    })
}
/// Whether a window is alive. One that is stuck is found by this, before
/// anything else waits for it.
pub(crate) fn answers(h: HWND) -> bool {
    let answer = unsafe {
        SendMessageTimeoutW(
            h,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ANSWER.as_millis() as u32,
            None,
        )
    };
    answer.0 != 0
}
/// Whether a picture of this window may be taken. Asks what a look asks.
pub(crate) fn may_see(app: App, terms: &Terms) -> Done<()> {
    let terms = terms.clone();
    ask(move |hands| {
        let ward = ward(app, &terms.excluded)?;
        hands.root(&ward, &terms).map(|_| ())
    })
}
fn unseen(h: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        cloaked != 0 || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool()
    }
}
/// How long a window may take to say that it is there.
const ANSWER: Duration = Duration::from_millis(250);
/// How long UI Automation waits for an app, to reach it and for an answer.
/// A window that got stuck since it was asked costs this once.
const CONNECT: u32 = 600;
const REPLY: u32 = 700;
/// The same for a window that answers and is slow to be read. The app still
/// works on what it was asked before, and that comes on top.
const SLOW: u32 = 3000;
/// How long the hands stay after the last request.
const REST: Duration = Duration::from_secs(30);
/// Longer than anything here takes. Whoever asked is let go then.
const LIMIT: Duration = Duration::from_secs(12);

/// What went wrong between UI Automation and the app.
fn fault(e: windows::core::Error) -> Why {
    match e.code().0 as u32 {
        UIA_E_TIMEOUT => Why::Hangs,
        // Firefox says of a control that is gone that nothing is connected.
        UIA_E_ELEMENTNOTAVAILABLE | 0x8004_01FD => Why::Changed,
        UIA_E_ELEMENTNOTENABLED => Why::Disabled,
        _ => Why::Unreadable,
    }
}

/// Lives on its own thread, which has no window.
struct Hands {
    uia: IUIAutomation,
    /// The same client, where its limits are set.
    limits: IUIAutomation2,
    ask: IUIAutomationCacheRequest,
    /// The last window that took long to read, and was alive.
    slow: std::cell::Cell<Option<App>>,
    /// The last list, with the controls themselves.
    held: Option<Held>,
    /// What was read in the window of a music player.
    player: player::Shown,
    /// Chromium windows whose page has answered.
    woken: Vec<App>,
    /// Which of the last ones are a browser's.
    browsers: RefCell<Vec<(App, bool)>>,
    /// What was worked in a window nobody sees, and not seen to change: it
    /// waits until the window can be seen.
    unsure: Vec<(App, Kind, String, String)>,
    /// What is worked is a tab of the browser itself. It is called as its page
    /// is, "Buy milk" too, and to show a tab does nothing on its page.
    strip: bool,
    ways: ways::Ways,
    languages: Vec<String>,
}
impl Hands {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            let limits: IUIAutomation2 = uia.cast()?;
            // It is on by default, and moves the focus to whatever is
            // worked. Without this there are no hands at all.
            limits.SetAutoSetFocus(false)?;
            limits.SetConnectionTimeout(CONNECT)?;
            limits.SetTransactionTimeout(REPLY)?;
            let ask = list::request(&uia)?;
            // Tests leave the person's file alone.
            let file = crate::hardware::armed()
                .then(crate::storage::data_dir)
                .flatten()
                .map(|dir| dir.join("hands.json"));
            Ok(Self {
                uia,
                limits,
                ask,
                slow: Default::default(),
                held: None,
                player: Default::default(),
                woken: Vec::new(),
                browsers: Default::default(),
                unsure: Vec::new(),
                strip: false,
                ways: ways::Ways::load(file),
                languages: languages(),
            })
        }
    }
}
/// The languages Windows shows, and English, which many apps show instead.
fn languages() -> Vec<String> {
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let mut buffer = [0u16; 512];
    let (mut count, mut len) = (0, buffer.len() as u32);
    let read = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
    };
    let mut out: Vec<String> = Vec::new();
    if read.is_ok() {
        for tag in String::from_utf16_lossy(&buffer[..len as usize]).split('\0') {
            let tag = match tag.split('-').next().unwrap_or("") {
                "no" | "nn" => "nb",
                tag => tag,
            };
            if !tag.is_empty() && !out.iter().any(|t| t == tag) {
                out.push(tag.into());
            }
        }
    }
    if !out.iter().any(|t| t == "en") {
        out.push("en".into());
    }
    out
}

type Job = Box<dyn FnOnce(&mut Hands) + Send>;
/// The way to the thread, and which thread it is.
static LINE: Mutex<Option<(u32, mpsc::Sender<Job>)>> = Mutex::new(None);
static BORN: AtomicU32 = AtomicU32::new(0);
fn awake() -> bool {
    LINE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}
/// Whether there is no thread, no client and no hook, as it has to be while
/// nobody asks for anything.
pub fn resting() -> bool {
    !awake() && typing::watches() == 0
}
fn start(rest: Duration) -> Option<(u32, mpsc::Sender<Job>)> {
    let (tx, rx) = mpsc::channel::<Job>();
    let me = BORN.fetch_add(1, Ordering::Relaxed);
    std::thread::Builder::new()
        .name("sable-hands".into())
        .spawn(move || {
            struct Room;
            impl Drop for Room {
                fn drop(&mut self) {
                    unsafe { CoUninitialize() }
                }
            }
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                return;
            }
            // Dropped last, after everything that came through it.
            let _room = Room;
            let Ok(mut hands) = Hands::new() else {
                return;
            };
            loop {
                match rx.recv_timeout(rest) {
                    Ok(job) => job(&mut hands),
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {
                        let mut line = LINE.lock().unwrap_or_else(|e| e.into_inner());
                        // One may have come in as the time ran out.
                        if let Ok(job) = rx.try_recv() {
                            drop(line);
                            job(&mut hands);
                            continue;
                        }
                        if line.as_ref().is_some_and(|(id, _)| *id == me) {
                            *line = None;
                        }
                        return;
                    }
                }
            }
        })
        .ok()?;
    Some((me, tx))
}
/// Has it done on the thread of the hands, and waits. One request at a time.
fn ask<T: Send + 'static>(
    work: impl FnOnce(&mut Hands) -> Result<T, Why> + Send + 'static,
) -> Result<T, Why> {
    ask_for(REST, LIMIT, work)
}
fn ask_for<T: Send + 'static>(
    rest: Duration,
    limit: Duration,
    work: impl FnOnce(&mut Hands) -> Result<T, Why> + Send + 'static,
) -> Result<T, Why> {
    if !may() {
        return Err(Why::Unarmed);
    }
    let (tx, rx) = mpsc::channel();
    let late = Arc::new(AtomicBool::new(false));
    let told = late.clone();
    let mut job: Job = Box::new(move |hands| {
        LATE.set(told);
        let _ = tx.send(work(hands));
    });
    let mut to = 0;
    let mut line = LINE.lock().unwrap_or_else(|e| e.into_inner());
    // The second time there is a new thread, or none can be had.
    for _ in 0..2 {
        if line.is_none() {
            *line = start(rest);
        }
        let Some((id, sender)) = line.as_ref() else {
            return Err(Why::Unreadable);
        };
        to = *id;
        match sender.send(job) {
            Ok(()) => break,
            Err(back) => {
                job = back.0;
                *line = None;
            }
        }
    }
    drop(line);
    match rx.recv_timeout(limit) {
        Ok(done) => done,
        Err(RecvTimeoutError::Disconnected) => Err(Why::Unreadable),
        Err(RecvTimeoutError::Timeout) => {
            late.store(true, Ordering::SeqCst);
            // It is stuck where no limit reaches. The next request gets
            // hands of its own, and these go when they are let go.
            let mut line = LINE.lock().unwrap_or_else(|e| e.into_inner());
            if line.as_ref().is_some_and(|(id, _)| *id == to) {
                *line = None;
            }
            Err(Why::Hangs)
        }
    }
}

/// The controls of one window that can be used now, numbered. With a word,
/// only those with it in their name.
pub fn look(app: App, word: Option<&str>, terms: &Terms) -> Result<View, Why> {
    let (word, terms) = (word.map(str::to_owned), terms.clone());
    ask(move |hands| hands.look(app, word.as_deref(), &terms))
}
/// One control by what the person called it. No kind given means any.
pub fn find(app: App, what: &str, kinds: &[Kind], terms: &Terms) -> Result<Found, Why> {
    let (what, kinds, terms) = (what.to_owned(), kinds.to_vec(), terms.clone());
    ask(move |hands| hands.find(app, &what, &kinds, &terms))
}
/// Works one control of the last list, once. With a `yes` it is the control
/// the person was asked about, wherever the list is by now: it is that one
/// and as it was, or it is asked about anew, or it is gone.
pub fn work(
    view: u32,
    on: u16,
    work: Work,
    yes: Option<&Asked>,
    terms: &Terms,
) -> Result<Worked, Why> {
    let (yes, terms) = (yes.cloned(), terms.clone());
    ask(move |hands| hands.work(view, on, &work, yes.as_ref(), &terms))
}
/// What fields of a window hold now, each by its name and kind. `None` for
/// one that is not there, that is there twice, or that says nothing. For the
/// question before something is sent, and for nothing else: a model never
/// gets this.
pub fn holds(
    app: App,
    fields: &[(String, Kind)],
    terms: &Terms,
) -> Result<Vec<Option<String>>, Why> {
    let (fields, terms) = (fields.to_vec(), terms.clone());
    ask(move |hands| hands.holds(app, &fields, &terms))
}
/// Types into a field that [`work`] has called [`Worked::Keys`], with real
/// keys, while `line` shows it. It never presses Enter, and ends at the
/// person's first key or movement. After that the list is void: what goes on
/// from there begins with a new look.
pub fn type_in(
    view: u32,
    on: u16,
    text: &str,
    yes: Option<&Asked>,
    line: Arc<dyn Hold>,
    terms: &Terms,
) -> Result<Worked, Why> {
    let terms = terms.clone();
    let letter = work::Letter {
        view,
        on,
        text: text.to_owned(),
        yes: yes.cloned(),
    };
    // Four thousand letters take about eight seconds.
    ask_for(REST, LIMIT * 3, move |hands| {
        hands.type_in(letter, &*line, &terms, |body, window, text, over| {
            typing::write(body, window, text, over)
        })
    })
}
/// Writes into the search box of an app and leaves the person there. Where
/// the box is closed it is opened, with a button, a menu, or Ctrl+F at last:
/// real keys, so `line` shows them.
pub fn search(app: App, text: &str, line: Arc<dyn Hold>, terms: &Terms) -> Result<Worked, Why> {
    let (text, terms) = (text.to_owned(), terms.clone());
    ask_for(REST, LIMIT * 2, move |hands| {
        hands.search(
            app,
            &text,
            &*line,
            &terms,
            |body, window| typing::find(body, window),
            |body, window, text, over| typing::write(body, window, text, over),
        )
    })
}
/// Waits until a control of this name is there, for a second and a half at
/// most: what a step expects before the next one.
pub fn appears(app: App, name: &str, terms: &Terms) -> Result<bool, Why> {
    let (name, terms) = (name.to_owned(), terms.clone());
    ask(move |hands| hands.appears(app, &name, &terms))
}

/// What a window is called now, as a [`View`] and a question have it. It asks
/// Windows and not the app, and works nothing.
pub fn called(app: App) -> String {
    list::tidy(&title(HWND(app.window as _)))
}

/// Whether a control of this name hurts nobody, whatever its app: it shows,
/// plays or formats something. The one list there is of such names, for the
/// hands and for what a model's steps are held against.
pub fn hurts_nobody(name: &str) -> bool {
    harmless::harmless(name, false)
}

/// What a control would ask that is in no window, by the rule for those that
/// are. The rule needs both halves, its own and what Ask brings in `terms`,
/// and only who has both can measure it with the names of many apps.
#[doc(hidden)]
pub fn would(name: &str, looks: &Looks, work: &Work, filled: bool, terms: &Terms) -> Care {
    let about = words::About {
        kind: looks.kind,
        name,
        id: "",
        class: "",
        full: false,
        shows: shows::shows(looks, work),
        filled,
        strays: looks
            .address
            .and_then(|to| leads::leads(to, looks.page.unwrap_or_default()))
            .is_some_and(|l| !l.stays),
    };
    words::care(about, work, &*terms.weigh)
}

#[cfg(test)]
mod apps;
#[cfg(test)]
mod tests;
