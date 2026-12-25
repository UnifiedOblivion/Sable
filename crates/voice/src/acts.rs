//! Everything Ask can do on this PC, as one closed list. The reader of a
//! person's own words and the model both end here, and nothing else acts.
//! Names stay as they were said until the host finds them on this PC, so no
//! list of apps ever leaves it.
use platform_win::hands::Leads;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case", deny_unknown_fields)]
pub enum Act {
    /// Brings an app forward, and starts it where it does not run.
    Open {
        app: String,
    },
    /// Closes one window. `None` is the window in front when Ask began.
    Close {
        app: Option<String>,
    },
    /// Ends an app with all it has in the tray. `force` comes from the
    /// person's own words alone, never from a model.
    Quit {
        app: Option<String>,
        force: bool,
    },
    Place {
        app: Option<String>,
        to: Place,
    },
    Level {
        of: Of,
        to: Level,
    },
    Mute {
        of: Of,
        on: bool,
    },
    Media {
        player: Option<String>,
        key: Key,
    },
    /// Finds something in a player, then plays it, shows it or puts it into
    /// a playlist.
    Music {
        player: Option<String>,
        what: Music,
        then: Then,
    },
    /// A setting of Windows and what it should be, in the words they were
    /// said in. The table of settings reads both.
    Setting {
        name: String,
        to: String,
    },
    /// A page of Windows' own settings.
    Page {
        name: String,
    },
    Power {
        kind: Power,
    },
    /// A web address, a site by its name or a folder the person named.
    Link {
        to: String,
    },
    /// Something in a browser: the one that is named, or else the one in front
    /// when Ask began, or else the one Windows opens links with.
    Web {
        browser: Option<String>,
        what: Web,
    },
    /// Text for the search field of an app.
    Find {
        app: Option<String>,
        text: String,
    },
    /// One of Sable's own settings, in the person's words.
    Sable {
        words: String,
    },
    Note {
        text: String,
    },
    Remind {
        text: String,
        when: String,
    },
    Alarm {
        when: String,
    },
    Timer {
        length: String,
    },
    StopTimer,
    Notebook,
    Photos {
        of: String,
    },
    /// Songs on this PC as a playlist file.
    Songs {
        of: String,
    },
    /// Reads the controls of one window. What it finds is material and can
    /// add no act of its own.
    Look {
        app: String,
        find: Option<String>,
        picture: bool,
    },
    /// Works controls of the window that was last read, in order, up to the
    /// first one that is not as it was.
    Work {
        view: u32,
        steps: Vec<Step>,
    },
    Undo,
    /// What Sable has no way to do, with the page that comes closest.
    Cannot {
        wish: String,
        page: Option<String>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Minimized,
    Maximized,
    Restored,
    Left,
    Right,
    NextScreen,
    OnTop,
    NotOnTop,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    Pc,
    /// Whatever plays music now.
    Player,
    App(String),
    Microphone,
    Screen,
}
/// In hundredths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    To(u8),
    By(i8),
    /// Of what it is now: "half as loud" is 50.
    Of(u8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Play,
    Pause,
    Next,
    Previous,
    Stop,
    /// To a second of the song.
    Seek(u32),
    /// So many seconds on, or back.
    Skip(i32),
    Shuffle(bool),
    RepeatOff,
    RepeatOne,
    RepeatAll,
    Favourite(bool),
    /// What is playing? Changes nothing.
    Now,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Music {
    /// What is playing now.
    This,
    Song {
        title: String,
        by: Option<String>,
    },
    Album {
        title: String,
        by: Option<String>,
    },
    Artist(String),
    Playlist(String),
    /// Words for the player's own search.
    Words(String),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Then {
    Play,
    Show,
    AddTo(String),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Web {
    /// The browser itself.
    Show,
    /// An address or a site by its name, in a tab of its own.
    Open(String),
    /// Words for the search of a site, or without one of the web. `first`:
    /// the first result is opened as well.
    Search {
        site: Option<String>,
        text: String,
        first: bool,
    },
    NewTab,
    /// The tab in front, or one by words of its name.
    CloseTab(Option<String>),
    /// "Close it", where nobody can tell which tab that is. Nothing is done.
    WhichTab,
    Tab(String),
    NextTab,
    PreviousTab,
    Back,
    Forward,
    Reload,
}
impl Web {
    /// Whether the window of the browser is read or worked for it. To open a
    /// page takes no more than its address.
    pub fn inside(&self) -> bool {
        !matches!(
            self,
            Self::Show
                | Self::Open(_)
                | Self::Search { first: false, .. }
                | Self::NewTab
                | Self::WhichTab
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Power {
    Lock,
    ScreenOff,
    Sleep,
    Restart,
    ShutDown,
    SignOut,
    EmptyBin,
}
/// One step inside a window: `on` is the number of a control in the list
/// that was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub on: u16,
    pub work: Work,
    /// A control that has to be there before the next step.
    pub then: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    Press,
    Switch(bool),
    Write(String),
    Choose,
    Open,
    Reveal,
}

/// How much an act asks of the person. It is set here and raised where the
/// target is known, by a control named "Send" for one. Nothing lowers it,
/// and no model has a say in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    AtOnce,
    /// Done at once, with the way back in sight.
    Undoable,
    /// Only after a yes to the exact target.
    Ask,
    Never,
}
impl Act {
    pub fn class(&self) -> Class {
        match self {
            Self::Quit { force: true, .. } => Class::Ask,
            Self::Quit { .. } => Class::Undoable,
            Self::Music {
                then: Then::AddTo(_),
                ..
            } => Class::Undoable,
            Self::Power { kind } => match kind {
                Power::Lock | Power::ScreenOff => Class::AtOnce,
                _ => Class::Ask,
            },
            _ => Class::AtOnce,
        }
    }
}

/// What came of an act, from the state that was read back. The words are
/// Sable's own: what a model says it did is never shown as done.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done {
        says: String,
        undo: Option<Undo>,
    },
    /// It was so before. Nothing was changed.
    Already {
        says: String,
    },
    /// It was tried, and the state did not follow in time. Never tried again
    /// without a look first.
    Unseen {
        says: String,
    },
    /// What was read, for an answer or for the model.
    Read {
        text: String,
    },
    /// The same of a window that is to be worked.
    Listed(Listed),
    Not {
        says: String,
        offer: Option<Offer>,
    },
    /// Two fit. The person is asked, and the model is not told.
    Which {
        asks: String,
        answers: Vec<String>,
    },
    /// The host holds the exact target under this number until the answer.
    Confirm {
        asks: String,
        yes: String,
        no: String,
        held: u64,
    },
    Stopped,
}
/// The controls of a window. Only their text goes to a model. The rest is for
/// the rules, and for whoever is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub text: String,
    /// The window as a question names it: by its title, in its quotes, and by
    /// its app where the title does not say that.
    pub window: String,
    /// Where its links lead, by their numbers.
    pub links: Vec<(u16, Leads)>,
}
impl Outcome {
    /// What was read, with as much as is known of where that was.
    pub fn listed(self) -> Listed {
        match self {
            Self::Listed(listed) => listed,
            Self::Read { text } => Listed {
                text,
                ..Default::default()
            },
            _ => Default::default(),
        }
    }
}
/// The number of a change in the host's journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Undo(pub u64);
/// The nearest thing that can be done instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub label: String,
    pub act: Box<Act>,
}

/// One line of a run, as the Notch shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub says: String,
    pub app: Option<String>,
    pub at: At,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Doing,
    Seen,
    Unseen,
    Failed,
}

/// The one way to end a run: the Ask key, the Notch, Esc and the person's own
/// hand all set it, and every step looks at it first.
#[derive(Clone, Default)]
pub struct Stop(Arc<(AtomicBool, Mutex<()>, Condvar)>);
/// It travels with every act in a `VoiceEvent`, which can be printed.
impl std::fmt::Debug for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Stop({})", self.stopped())
    }
}
impl Stop {
    pub fn stop(&self) {
        let (on, lock, bell) = &*self.0;
        let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
        on.store(true, Ordering::Release);
        bell.notify_all()
    }
    pub fn stopped(&self) -> bool {
        self.0 .0.load(Ordering::Acquire)
    }
    /// For code that knows no `Stop`: to be read there, and never set.
    pub fn flag(&self) -> &AtomicBool {
        &self.0 .0
    }
    /// Waits, and comes back at once with `true` when it is stopped.
    pub fn wait(&self, time: Duration) -> bool {
        let (_, lock, bell) = &*self.0;
        let held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = bell.wait_timeout_while(held, time, |_| !self.stopped());
        self.stopped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn an_act_is_read_strictly() {
        let read = |s: &str| serde_json::from_str::<Act>(s);
        assert_eq!(
            read(r#"{"act":"open","app":"Discord"}"#).unwrap(),
            Act::Open {
                app: "Discord".into()
            }
        );
        for wrong in [
            r#"{"act":"open"}"#,
            r#"{"act":"open","app":"Discord","path":"C:\\x.exe"}"#,
            r#"{"act":"run","app":"Discord"}"#,
            r#"{"act":"level","of":"pc","to":{"to":300}}"#,
        ] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
        for act in [
            Act::Level {
                of: Of::App("Apple Music".into()),
                to: Level::By(-10),
            },
            Act::Media {
                player: None,
                key: Key::Skip(-30),
            },
            Act::Music {
                player: None,
                what: Music::This,
                then: Then::AddTo("Gym".into()),
            },
            Act::StopTimer,
        ] {
            let text = serde_json::to_string(&act).unwrap();
            assert_eq!(read(&text).unwrap(), act, "{text}");
        }
    }
    #[test]
    fn what_ends_work_is_asked_first() {
        let quit = |force| Act::Quit { app: None, force }.class();
        assert_eq!((quit(false), quit(true)), (Class::Undoable, Class::Ask));
        let power = |kind| Act::Power { kind }.class();
        assert_eq!(power(Power::Lock), Class::AtOnce);
        for kind in [
            Power::Sleep,
            Power::Restart,
            Power::ShutDown,
            Power::SignOut,
            Power::EmptyBin,
        ] {
            assert_eq!(power(kind), Class::Ask, "{kind:?}");
        }
        assert!(Class::Never > Class::Ask && Class::Ask > Class::Undoable);
    }
    #[test]
    fn a_stop_ends_a_wait_at_once() {
        let stop = Stop::default();
        assert!(!stop.wait(Duration::from_millis(1)));
        let (other, start) = (stop.clone(), Instant::now());
        let bell = std::thread::spawn(move || other.stop());
        assert!(stop.wait(Duration::from_secs(20)));
        assert!(start.elapsed() < Duration::from_secs(10));
        bell.join().unwrap();
        assert!(stop.stopped());
    }
}
