//! The doors between an act and this PC. There is one for each thing Ask may
//! read or change, so that a test can stand in for the whole PC and see what
//! would have been done to it. Every door that changes something is closed
//! until the program is armed, whatever stands behind it.
use crate::{
    desktop::{self, Ended, Forced, Leaving},
    media::asks::{Answer, Players, Which},
    native,
};
use platform_win::{
    discovery::{self, Application},
    hardware::{self, AudioDevice, MediaKey},
    insert::WindowIdentity,
    sound::{self, Change, Flow, Headset, Heard, Moved, Roles, Source, Want, Why},
    tune::{self, Setting, Value},
};
use std::hash::{DefaultHasher, Hash, Hasher};
use voice::acts::{Key, Outcome, Stop};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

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

pub trait Pc: Send + Sync {
    /// Gives every app the windows it has open now.
    fn windows(&self, apps: &mut Vec<Application>);
    /// The names of all programs that run, with a window or without.
    fn programs(&self) -> Vec<String>;
    fn front(&self) -> Front;
    fn start(&self, app: &Application) -> bool;
    fn forward(&self, window: Window) -> bool;
    /// Nothing where the window is gone or belongs to an administrator.
    fn shown(&self, window: Window) -> Option<Shown>;
    fn show(&self, window: Window, how: Shown) -> bool;
    /// Whether that window is still there, and still of the same process.
    fn same(&self, window: &Seen) -> bool;
    fn close(&self, leaving: &Leaving) -> (Outcome, Option<Ended>);
    fn quit(&self, leaving: &Leaving) -> (Outcome, Option<Ended>);
    /// What would be ended by force. Ends nothing.
    fn force(&self, leaving: &Leaving) -> Result<(String, Forced), Outcome>;
    fn end(&self, forced: Forced) -> (Outcome, Option<Ended>);
    fn find_in(&self, window: Window, text: &str) -> Outcome;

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
    /// Whether anything can be heard now, of a player or not.
    fn sounds(&self) -> bool;
    fn media_key(&self, key: MediaKey) -> bool;

    fn setting(&self, s: &'static Setting) -> tune::Outcome;
    /// `yes` is the person's own, to the question this gave before.
    fn change(&self, s: &'static Setting, to: &Value, yes: bool, stop: &Stop) -> tune::Outcome;
    fn undo(&self, change: u64, stop: &Stop) -> tune::Outcome;
    fn keep(&self, change: u64) -> bool;
    fn page(&self, address: &str) -> bool;
    /// An `https` address or a folder.
    fn open(&self, what: &str) -> bool;
    fn files(&self, pictures: bool, of: &str, stop: &Stop) -> Outcome;
}

/// This PC itself.
pub struct Windows {
    pub players: Players,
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
        hardware::armed() && app.invoke(true, "")
    }
    fn forward(&self, window: Window) -> bool {
        hardware::armed() && discovery::focus_window(window.0, window.1)
    }
    fn shown(&self, window: Window) -> Option<Shown> {
        let h = HWND(window.0 as _);
        let known = WindowIdentity::inspect(h).filter(|w| w.pid == window.1 && !w.elevated);
        if known.is_none() || !discovery::window_ok(window.0, window.1) {
            return None;
        }
        Some(unsafe {
            if IsIconic(h).as_bool() {
                Shown::Small
            } else if IsZoomed(h).as_bool() {
                Shown::Full
            } else {
                Shown::Normal
            }
        })
    }
    fn show(&self, window: Window, how: Shown) -> bool {
        if !hardware::armed() || self.shown(window).is_none() {
            return false;
        }
        let h = HWND(window.0 as _);
        unsafe {
            let how = match how {
                Shown::Full => SW_MAXIMIZE,
                Shown::Normal => SW_RESTORE,
                // Windows brings the next window forward. That is right only
                // where this one was in front.
                Shown::Small if GetForegroundWindow() == h => SW_MINIMIZE,
                Shown::Small => SW_SHOWMINNOACTIVE,
            };
            ShowWindowAsync(h, how).as_bool()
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
    fn find_in(&self, window: Window, text: &str) -> Outcome {
        match hardware::armed() {
            true => desktop::find_in(HWND(window.0 as _), text),
            false => super::not(super::OFF),
        }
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
    fn page(&self, address: &str) -> bool {
        tune::open(address)
    }
    fn open(&self, what: &str) -> bool {
        hardware::armed() && native::launch(what, "")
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
