//! The doors between an act and this PC. There is one for each thing Ask may
//! read or change, so that a test can stand in for the whole PC and see what
//! would have been done to it. Every door that changes something is closed
//! until the program is armed, whatever stands behind it.
use super::players::lookup::{self, Known, Of};
use crate::{
    desktop::{self, Ended, Forced, Leaving},
    hold,
    media::asks::{Answer, Players, Playing, Which},
};
use platform_win::{
    discovery::{self, Application},
    hands::{
        self,
        browser::{Closed, First, Steer, Steered, Tab, To},
        player::{Order, Said, Still},
        Terms, View,
    },
    hardware::{self, AudioDevice, MediaKey},
    insert::WindowIdentity,
    places::{self, Placed, Spot},
    players::{self, Parts},
    sound::{self, Change, Flow, Headset, Heard, Moved, Roles, Source, Want, Why},
    tune::{self, Setting, Value},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};
use voice::acts::{Key, Outcome, Place, Stop};
use windows::Win32::{
    Foundation::{HWND, RECT},
    System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
    UI::WindowsAndMessaging::*,
};

/// A window with the process it belongs to.
pub type Window = (usize, u32);
/// The window in front, as far as it takes to see that it is another one. Its
/// title is somebody's, so only a number made of it is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Front {
    pub window: Window,
    title: u64,
}
#[cfg(test)]
impl Front {
    pub fn at(window: Window, title: u64) -> Self {
        Self { window, title }
    }
}
/// A window as it was seen when Ask began, in a form that a worker can have.
#[derive(Clone, Debug)]
pub struct Seen {
    pub window: Window,
    birth: u64,
    process: String,
    elevated: bool,
}
impl Seen {
    pub fn of(w: &WindowIdentity) -> Self {
        Self {
            window: (w.hwnd as usize, w.pid),
            birth: w.birth,
            process: w.process.clone(),
            elevated: w.elevated,
        }
    }
    pub fn identity(&self) -> WindowIdentity {
        WindowIdentity {
            hwnd: self.window.0 as isize,
            pid: self.window.1,
            birth: self.birth,
            process: self.process.clone(),
            elevated: self.elevated,
            focus_target: None,
        }
    }
}
/// How a window can be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Small,
    Normal,
    Full,
}
/// How a window is shown, and its edges: left, top, right and bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stands(pub Shown, pub [i32; 4]);
impl Stands {
    /// Whether it is where it was left. Some apps settle by a few pixels
    /// afterwards, and nobody moves a window by so little.
    pub fn still(&self, left: &Self) -> bool {
        let near = |(a, b): (&i32, &i32)| a.abs_diff(*b) <= 8;
        self.0 == left.0 && (self.0 == Shown::Small || self.1.iter().zip(&left.1).all(near))
    }
}
/// What puts a window back.
#[derive(Clone, Copy, Debug)]
pub enum Stood {
    Here(Spot),
    #[cfg(test)]
    Told(Window, Stands),
}
#[derive(Clone, Copy, Debug)]
pub enum Put {
    Done(Stood),
    Already,
    /// Asked for once, and not seen to follow.
    Unseen(Stood),
}
impl From<Placed> for Put {
    fn from(placed: Placed) -> Self {
        match placed {
            Placed::Done { back } => Self::Done(Stood::Here(back)),
            Placed::Already => Self::Already,
            Placed::Unseen { back } => Self::Unseen(Stood::Here(back)),
        }
    }
}
fn app_at(window: Window) -> hands::App {
    hands::App {
        window: window.0 as isize,
        pid: window.1,
    }
}

pub trait Pc: Send + Sync {
    /// Gives every app the windows it has open now.
    fn windows(&self, apps: &mut Vec<Application>);
    /// The names of all programs that run, with a window or without.
    fn programs(&self) -> Vec<String>;
    fn front(&self) -> Front;
    fn start(&self, app: &Application) -> bool;
    fn forward(&self, window: Window) -> bool;
    /// Nothing where the window is gone or belongs to an administrator.
    fn stands(&self, window: Window) -> Option<Stands>;
    /// Moves it and waits until it is there.
    fn place(&self, window: Window, to: Place) -> Result<Put, hands::Why>;
    fn put_back(&self, stood: &Stood) -> Result<Put, hands::Why>;

    /// The controls of a window, as a numbered list. With a word, those that
    /// have it in their name.
    fn look(&self, window: Window, word: Option<&str>, terms: &Terms) -> Result<View, hands::Why>;
    fn find(
        &self,
        window: Window,
        name: &str,
        kind: hands::Kind,
        terms: &Terms,
    ) -> Result<hands::Found, hands::Why>;
    /// Works one control of the last list, once. `yes` is the person's own,
    /// to exactly this, and leads to the control they were asked about.
    fn work(
        &self,
        view: u32,
        on: u16,
        work: &hands::Work,
        yes: Option<&hands::Asked>,
        terms: &Terms,
    ) -> Result<hands::Worked, hands::Why>;
    /// What is in fields of a window now, for the question before it is sent.
    fn holds(
        &self,
        window: Window,
        fields: &[(String, hands::Kind)],
        terms: &Terms,
    ) -> Result<Vec<Option<String>>, hands::Why>;
    /// The same with real keys, where nothing else reaches the field. The
    /// person is told first.
    fn type_in(
        &self,
        view: u32,
        on: u16,
        text: &str,
        yes: Option<&hands::Asked>,
        terms: &Terms,
    ) -> Result<hands::Worked, hands::Why>;
    /// Whether a control of that name comes in time.
    fn appears(&self, window: Window, name: &str, terms: &Terms) -> Result<bool, hands::Why>;
    /// What the window is called now.
    fn title(&self, window: Window) -> String;
    /// Shows the person in which window Sable works.
    fn works(&self, window: Window);

    /// Whether that window is still there, and still of the same process.
    fn same(&self, window: &Seen) -> bool;
    fn close(&self, leaving: &Leaving) -> (Outcome, Option<Ended>);
    fn quit(&self, leaving: &Leaving) -> (Outcome, Option<Ended>);
    /// What would be ended by force. Ends nothing.
    fn force(&self, leaving: &Leaving) -> Result<(String, Forced), Outcome>;
    fn end(&self, forced: Forced) -> (Outcome, Option<Ended>);
    /// Fills the search box of a window, and opens it first where it has to.
    fn find_in(
        &self,
        window: Window,
        text: &str,
        terms: &Terms,
    ) -> Result<hands::Worked, hands::Why>;

    fn heard(&self, source: &Source) -> Result<Vec<Heard>, Why>;
    fn sound(&self, source: &Source, want: Want) -> Result<Change, Why>;
    fn sound_back(&self, change: &Change) -> Result<Change, Why>;
    fn devices(&self, flow: Flow) -> Vec<AudioDevice>;
    fn roles(&self, flow: Flow) -> Roles;
    fn use_device(&self, flow: Flow, id: &str) -> Result<Moved, Why>;
    fn device_back(&self, moved: &Moved) -> Result<Moved, Why>;
    fn headsets(&self) -> Vec<Headset>;
    fn connect(&self, id: &str, on: bool, stop: &Stop) -> Result<bool, Why>;

    fn player(&self, which: &Which, key: Key, stop: &Stop) -> Answer;
    /// All that show themselves to Windows, the ones that rest too.
    fn players(&self, stop: &Stop) -> Vec<Playing>;
    /// Works the window of a player by the facts of its row, once.
    fn in_player(
        &self,
        window: Window,
        parts: &'static Parts,
        order: Order,
        terms: &Terms,
        still: &Still,
    ) -> Result<Said, hands::Why>;
    /// Has a player open one of its own links.
    fn show_in(&self, app: &Application, link: &str, stop: &Stop) -> bool;
    /// What Apple's public search knows for these words, and whether they
    /// were sent there for it.
    fn known(&self, words: &str, of: Of, stop: &Stop) -> (Vec<Known>, bool);
    /// Whether anything can be heard now, of a player or not.
    fn sounds(&self) -> bool;
    fn media_key(&self, key: MediaKey) -> bool;

    fn setting(&self, s: &'static Setting) -> tune::Outcome;
    /// `yes` is the person's own, to the question this gave before.
    fn change(&self, s: &'static Setting, to: &Value, yes: bool, stop: &Stop) -> tune::Outcome;
    fn undo(&self, change: u64, stop: &Stop) -> tune::Outcome;
    fn keep(&self, change: u64) -> bool;
    /// How long until the PC shuts down, where that was asked for.
    fn leaves_in(&self) -> Option<std::time::Duration>;
    fn page(&self, address: &str) -> bool;
    /// An `https` address or a folder.
    fn open(&self, what: &str) -> bool;
    /// The program that Windows opens links with, as its file.
    fn browser(&self) -> Option<String>;
    /// Hands a browser an address, or words for its search engine.
    fn browse(&self, app: &Application, what: &str) -> bool;
    /// Whether a window of a browser is a private one. `inside`: Sable may
    /// read it.
    fn private(&self, window: Window, inside: bool, terms: &Terms) -> Result<bool, hands::Why>;
    /// Tells the window of a browser one thing.
    fn steer(&self, window: Window, what: Steer, terms: &Terms) -> Result<Steered, hands::Why>;
    /// What its tabs are called.
    fn tabs(&self, window: Window, terms: &Terms) -> Result<Vec<String>, hands::Why>;
    fn tab(&self, window: Window, to: &To, terms: &Terms) -> Result<Tab, hands::Why>;
    /// Closes the tab in front, or the one with this name.
    fn close_tab(
        &self,
        window: Window,
        name: Option<&str>,
        terms: &Terms,
    ) -> Result<Closed, hands::Why>;
    /// Opens the first result of the search that was opened there just now.
    fn first(
        &self,
        window: Window,
        address: &str,
        mark: &str,
        terms: &Terms,
    ) -> Result<First, hands::Why>;
    fn files(&self, pictures: bool, of: &str, stop: &Stop) -> Outcome;
}

/// This PC itself.
pub struct Windows {
    pub players: Players,
    /// The line round a window that Sable works in. Without one nothing is
    /// typed.
    pub line: Option<Arc<hold::Line>>,
}
/// What goes through the shell wants a thread of the one kind, and an act on
/// a player runs on one of the other.
fn by_shell(starts: impl FnOnce() -> bool + Send) -> bool {
    let on_it = || {
        // Let go again on the same thread, and only where it was taken.
        let taken = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let started = starts();
        if taken {
            unsafe { CoUninitialize() }
        }
        started
    };
    std::thread::scope(|s| s.spawn(on_it).join().unwrap_or(false))
}
fn wait(stop: &Stop) -> impl Fn(std::time::Duration) -> bool + '_ {
    |time| stop.wait(time)
}
fn off<T>() -> (Outcome, Option<T>) {
    (super::not(super::OFF), None)
}
impl Pc for Windows {
    fn windows(&self, apps: &mut Vec<Application>) {
        discovery::running(apps);
    }
    fn programs(&self) -> Vec<String> {
        discovery::user_process_stems()
    }
    fn front(&self) -> Front {
        unsafe {
            let h = GetAncestor(GetForegroundWindow(), GA_ROOT);
            let (mut pid, mut title) = (0, [0u16; 256]);
            GetWindowThreadProcessId(h, Some(&mut pid));
            let n = GetWindowTextW(h, &mut title).max(0) as usize;
            let mut hash = DefaultHasher::new();
            title[..n].hash(&mut hash);
            Front {
                window: (h.0 as usize, pid),
                title: hash.finish(),
            }
        }
    }
    fn start(&self, app: &Application) -> bool {
        hardware::armed() && by_shell(|| app.invoke(true, ""))
    }
    fn forward(&self, window: Window) -> bool {
        hardware::armed() && discovery::focus_window(window.0, window.1)
    }
    fn stands(&self, window: Window) -> Option<Stands> {
        let h = HWND(window.0 as _);
        let known = WindowIdentity::inspect(h).filter(|w| w.pid == window.1 && !w.elevated);
        if known.is_none() || !discovery::window_ok(window.0, window.1) {
            return None;
        }
        let mut r = RECT::default();
        let how = unsafe {
            GetWindowRect(h, &mut r).ok()?;
            if IsIconic(h).as_bool() {
                Shown::Small
            } else if IsZoomed(h).as_bool() {
                Shown::Full
            } else {
                Shown::Normal
            }
        };
        Some(Stands(how, [r.left, r.top, r.right, r.bottom]))
    }
    // From here on each asks by itself whether it is armed.
    fn place(&self, window: Window, to: Place) -> Result<Put, hands::Why> {
        let to = match to {
            Place::Minimized => places::To::Minimized,
            Place::Maximized => places::To::Maximized,
            Place::Restored => places::To::Restored,
            Place::Left => places::To::Left,
            Place::Right => places::To::Right,
            Place::NextScreen => places::To::NextScreen,
            Place::OnTop => places::To::OnTop,
            Place::NotOnTop => places::To::NotOnTop,
        };
        places::place(app_at(window), to).map(Put::from)
    }
    fn put_back(&self, stood: &Stood) -> Result<Put, hands::Why> {
        match stood {
            Stood::Here(spot) => places::put_back(spot).map(Put::from),
            #[cfg(test)]
            Stood::Told(..) => Err(hands::Why::Gone),
        }
    }

    fn look(&self, window: Window, word: Option<&str>, terms: &Terms) -> Result<View, hands::Why> {
        hands::look(app_at(window), word, terms)
    }
    fn find(
        &self,
        window: Window,
        name: &str,
        kind: hands::Kind,
        terms: &Terms,
    ) -> Result<hands::Found, hands::Why> {
        hands::find(app_at(window), name, &[kind], terms)
    }
    fn work(
        &self,
        view: u32,
        on: u16,
        work: &hands::Work,
        yes: Option<&hands::Asked>,
        terms: &Terms,
    ) -> Result<hands::Worked, hands::Why> {
        hands::work(view, on, work.clone(), yes, terms)
    }
    fn holds(
        &self,
        window: Window,
        fields: &[(String, hands::Kind)],
        terms: &Terms,
    ) -> Result<Vec<Option<String>>, hands::Why> {
        hands::holds(app_at(window), fields, terms)
    }
    fn type_in(
        &self,
        view: u32,
        on: u16,
        text: &str,
        yes: Option<&hands::Asked>,
        terms: &Terms,
    ) -> Result<hands::Worked, hands::Why> {
        let line = self.line.clone().ok_or(hands::Why::Unshown)?;
        hands::type_in(view, on, text, yes, line, terms)
    }
    fn appears(&self, window: Window, name: &str, terms: &Terms) -> Result<bool, hands::Why> {
        hands::appears(app_at(window), name, terms)
    }
    fn title(&self, window: Window) -> String {
        hands::called(app_at(window))
    }
    fn works(&self, window: Window) {
        if let Some(line) = &self.line {
            line.works(HWND(window.0 as _))
        }
    }
    fn same(&self, window: &Seen) -> bool {
        let now = WindowIdentity::inspect(HWND(window.window.0 as _));
        now.is_some_and(|now| now.matches(&window.identity()))
    }
    fn close(&self, leaving: &Leaving) -> (Outcome, Option<Ended>) {
        match hardware::armed() {
            true => leaving.close(),
            false => off(),
        }
    }
    fn quit(&self, leaving: &Leaving) -> (Outcome, Option<Ended>) {
        match hardware::armed() {
            true => leaving.quit(),
            false => off(),
        }
    }
    fn force(&self, leaving: &Leaving) -> Result<(String, Forced), Outcome> {
        leaving.force()
    }
    fn end(&self, forced: Forced) -> (Outcome, Option<Ended>) {
        match hardware::armed() {
            true => forced.end(),
            false => off(),
        }
    }
    fn find_in(
        &self,
        window: Window,
        text: &str,
        terms: &Terms,
    ) -> Result<hands::Worked, hands::Why> {
        let line = self.line.clone().ok_or(hands::Why::Unshown)?;
        hands::search(app_at(window), text, line, terms)
    }

    fn heard(&self, source: &Source) -> Result<Vec<Heard>, Why> {
        sound::read(source)
    }
    fn sound(&self, source: &Source, want: Want) -> Result<Change, Why> {
        sound::set(source, want)
    }
    fn sound_back(&self, change: &Change) -> Result<Change, Why> {
        sound::put_back(change)
    }
    fn devices(&self, flow: Flow) -> Vec<AudioDevice> {
        hardware::endpoints(flow == Flow::Output)
    }
    fn roles(&self, flow: Flow) -> Roles {
        sound::roles(flow)
    }
    fn use_device(&self, flow: Flow, id: &str) -> Result<Moved, Why> {
        sound::set_device(flow, id)
    }
    fn device_back(&self, moved: &Moved) -> Result<Moved, Why> {
        sound::put_back_device(moved)
    }
    fn headsets(&self) -> Vec<Headset> {
        sound::headsets()
    }
    fn connect(&self, id: &str, on: bool, stop: &Stop) -> Result<bool, Why> {
        sound::connect(id, on, &|| stop.stopped())
    }

    fn player(&self, which: &Which, key: Key, stop: &Stop) -> Answer {
        self.players.ask(which, key, stop)
    }
    fn players(&self, stop: &Stop) -> Vec<Playing> {
        self.players.all(stop)
    }
    fn in_player(
        &self,
        window: Window,
        parts: &'static Parts,
        order: Order,
        terms: &Terms,
        still: &Still,
    ) -> Result<Said, hands::Why> {
        hands::player::play(app_at(window), parts, order, terms, still)
    }
    fn show_in(&self, app: &Application, link: &str, stop: &Stop) -> bool {
        let open = || players::open(app, link, &|| stop.stopped());
        hardware::armed()
            && match app.aumid.is_empty() {
                true => by_shell(open),
                // Not through the shell, and it is waited for.
                false => open(),
            }
    }
    fn known(&self, words: &str, of: Of, stop: &Stop) -> (Vec<Known>, bool) {
        lookup::ask(words, of, stop)
    }
    fn sounds(&self) -> bool {
        hardware::sessions().iter().any(|s| s.active && !s.muted)
    }
    fn media_key(&self, key: MediaKey) -> bool {
        // Asks by itself whether it is armed.
        hardware::apply(&hardware::Action::Media { key }, &Default::default())
    }

    fn setting(&self, s: &'static Setting) -> tune::Outcome {
        tune::read(s)
    }
    fn change(&self, s: &'static Setting, to: &Value, yes: bool, stop: &Stop) -> tune::Outcome {
        tune::change(s, to, yes, &wait(stop))
    }
    fn undo(&self, change: u64, stop: &Stop) -> tune::Outcome {
        tune::undo(Some(change), &wait(stop))
    }
    fn keep(&self, change: u64) -> bool {
        tune::keep(change)
    }
    fn leaves_in(&self) -> Option<std::time::Duration> {
        tune::leaves_in()
    }
    fn page(&self, address: &str) -> bool {
        tune::open(address)
    }
    fn open(&self, what: &str) -> bool {
        hardware::armed() && by_shell(|| platform_win::shell::open(what, "", "", false).is_ok())
    }
    fn browser(&self) -> Option<String> {
        players::opener("https")
    }
    fn browse(&self, app: &Application, what: &str) -> bool {
        hardware::armed() && by_shell(|| app.invoke(true, what))
    }
    // The hands ask by themselves whether they are armed.
    fn private(&self, window: Window, inside: bool, terms: &Terms) -> Result<bool, hands::Why> {
        hands::browser::is_private(app_at(window), inside, terms)
    }
    fn steer(&self, window: Window, what: Steer, terms: &Terms) -> Result<Steered, hands::Why> {
        hands::browser::steer(app_at(window), what, terms)
    }
    fn tabs(&self, window: Window, terms: &Terms) -> Result<Vec<String>, hands::Why> {
        hands::browser::names(app_at(window), terms)
    }
    fn close_tab(
        &self,
        window: Window,
        name: Option<&str>,
        terms: &Terms,
    ) -> Result<Closed, hands::Why> {
        hands::browser::close(app_at(window), name, terms)
    }
    fn tab(&self, window: Window, to: &To, terms: &Terms) -> Result<Tab, hands::Why> {
        hands::browser::tab(app_at(window), to, terms)
    }
    fn first(
        &self,
        window: Window,
        address: &str,
        mark: &str,
        terms: &Terms,
    ) -> Result<First, hands::Why> {
        hands::browser::first(app_at(window), address, mark, terms)
    }
    fn files(&self, pictures: bool, of: &str, stop: &Stop) -> Outcome {
        if !hardware::armed() {
            return super::not(super::OFF);
        }
        desktop::media_files(pictures, of, stop).unwrap_or_else(|| {
            super::not(if pictures {
                "Sable can’t read your Pictures folder"
            } else {
                "Sable can’t read your Music folder"
            })
        })
    }
}
