//! Windows' own settings: what people call them, and how each one is read,
//! changed, checked and put back.
//!
//! One table holds them all (`tune/settings.tsv`). A row names its doors in
//! the order they are tried: a documented call, a registry value with the
//! message that makes Windows notice, Windows' own handler in a short-lived
//! child, and at last the page in Settings. A change is done when it was read
//! back, and not before. What did not follow in time is put back as it was.
//!
//! Nothing here runs at rest: no thread, no timer and no listener.
use crate::hardware;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

mod apps;
mod child;
mod clock;
mod doors;
mod facts;
mod index;
mod journal;
mod net;
mod night;
mod registry;
mod say;
mod screen;
mod time;
mod words;

pub use child::serve;
pub use index::{pages, Page};
pub use journal::{last, Change, Stage};
pub use words::{find, resolve};

const TABLE: &str = include_str!("tune/settings.tsv");

/// Whether a change may be made, needs a yes first, or is the person's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    Free,
    Ask,
    Never,
}
/// What can be said about a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Switch,
    /// A switch that can also be on for so many minutes.
    Awhile,
    /// One of a few. Each has its names, the first of them is shown.
    Pick(&'static str),
    Level {
        lo: i32,
        hi: i32,
        /// What "brighter" adds, in the unit of the row.
        step: i32,
        unit: &'static str,
    },
    /// Minutes, or never.
    Minutes {
        step: u32,
    },
    /// A name, a place or a file the person said.
    Name,
    /// A switch that every app has for itself.
    App,
    Action,
    /// Only read.
    Fact,
}
/// Why a row has no way back, or that it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    Undo,
    /// It only opens something.
    Opens,
    /// What is deleted cannot come back. Always asked first.
    Gone,
    /// Nothing is changed that anyone would want back.
    Nothing,
    /// Only read.
    Read,
    /// The person changes it on the page.
    Page,
    /// It ends the work on this PC. Waking it is the way back.
    Ends,
}
#[derive(Debug)]
pub struct Setting {
    pub id: &'static str,
    /// What a person reads.
    pub title: &'static str,
    pub(crate) say: &'static str,
    pub kind: Kind,
    doors: &'static str,
    page: &'static str,
    pub risk: Risk,
    /// Needs an administrator each time: one prompt, one act.
    pub admin: bool,
    /// Goes back by itself unless it is kept.
    pub returns: bool,
    /// Windows shows it after the next sign-in or start.
    pub later: bool,
    /// How long the change may take to be seen.
    settle: Duration,
    /// The first build of Windows that has it.
    pub build: u32,
    pub back: Back,
}

/// What a setting is, or is to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    On(bool),
    /// The other way round.
    Flip,
    Pick(u8),
    /// In the unit of the row.
    To(i32),
    By(i32),
    /// Zero is never.
    Minutes(u32),
    Name(String),
    App(String, bool),
    Do,
}
/// What the words asked of a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    Be(Value),
    /// A question. It changes nothing.
    Read,
    /// The setting was named, and not what it should be.
    Unsaid,
}
#[derive(Clone, Debug)]
pub struct Wish {
    pub setting: &'static Setting,
    pub want: Want,
    /// How much of what was said this explains, from 0 to 1.
    pub score: f32,
    /// There is a "not" or a "never" in it that the name of the setting does
    /// not explain. "Don't mute my microphone" asks for nothing, and "never
    /// go to sleep" is a way to say it.
    pub denied: bool,
}

/// Why a door did not do it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// This process may not change anything: a test or a proof.
    Unarmed,
    /// This PC has no such thing.
    NotHere(&'static str),
    /// It is there, and cannot be this. What it can be, where that is short.
    Wrong(String),
    /// Several fit the name that was said.
    Which(Vec<String>),
    /// Windows keeps it from other programs, or the rights are missing.
    Refused,
    /// Only the page can do it on this PC.
    Page,
    Declined,
    Stopped,
    Failed(u32),
}
pub type Res<T> = Result<T, Fault>;
impl From<windows::core::Error> for Fault {
    fn from(e: windows::core::Error) -> Self {
        Self::from(e.code())
    }
}
impl From<windows::core::HRESULT> for Fault {
    fn from(code: windows::core::HRESULT) -> Self {
        const DENIED: i32 = 0x8007_0005_u32 as i32;
        if code.0 == DENIED {
            Self::Refused
        } else {
            Self::Failed(code.0 as u32)
        }
    }
}
impl From<windows::Win32::Foundation::WIN32_ERROR> for Fault {
    fn from(code: windows::Win32::Foundation::WIN32_ERROR) -> Self {
        Self::from(code.to_hresult())
    }
}

/// One way to a setting. A state is the exact text of what is there, with
/// `-` for a value that is absent: that is not the same as its default, and
/// putting it back removes it again.
trait Door {
    /// The state now. The wish names the app or the place where the row alone
    /// does not.
    fn read(&self, want: Option<&Value>) -> Res<String>;
    /// The state now of the very thing another state is about: the same
    /// screen, the same app.
    fn again(&self, _like: &str) -> Res<String> {
        self.read(None)
    }
    fn write(&self, state: &str) -> Res<()>;
    /// The state that is this value. Only absolute values arrive here.
    fn aim(&self, want: &Value, now: &str) -> Res<String>;
    fn means(&self, state: &str) -> Option<Value>;
    fn fits(&self, want: &str, got: &str) -> bool {
        want == got
    }
    /// Where a relative change starts when Windows holds no value yet.
    fn start(&self) -> Option<i32> {
        None
    }
    /// The next value that way, where not every number exists.
    fn next(&self, _now: &str, _up: bool) -> Option<i32> {
        None
    }
    /// Harmless enough to go without the question of its row.
    fn gentle(&self, _to: &str) -> bool {
        false
    }
    /// The name of the very thing a state is about, where a PC can have
    /// several and nobody said which: the network, the adapter. The first
    /// word of such a state is its number.
    fn about(&self, _state: &str) -> Option<String> {
        None
    }
    /// Keep what until now was only tried.
    fn keep(&self, _state: &str) -> Res<()> {
        Ok(())
    }
    /// Whether an administrator child may set this state.
    fn allowed(&self, _state: &str) -> bool {
        false
    }
    /// Only for reading: a change goes to the next door.
    fn read_only(&self) -> bool {
        false
    }
}

/// What came of it, always from the state that was read back.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// It was so before. Nothing was changed.
    Already {
        says: String,
    },
    Changed {
        says: String,
        /// The number of the change, for `undo` and `keep`.
        change: Option<u64>,
        /// It goes back by itself after this, unless it is kept.
        returns: Option<Duration>,
    },
    /// It was started, and there is nothing to read back.
    Opened {
        says: String,
    },
    /// Only after a yes to exactly this.
    Ask {
        asks: String,
        yes: String,
    },
    /// Nothing was changed. The page is where it can be, when there is one.
    Page {
        says: String,
        page: Option<String>,
        opened: bool,
    },
    /// Nothing was changed, and no page helps.
    Not {
        says: String,
    },
    /// To an undo: there is nothing left that it could put back. Somebody
    /// changed the setting since, or it is as it was already.
    Over {
        says: String,
    },
    /// Several fit.
    Which {
        asks: String,
        answers: Vec<String>,
    },
    /// It was tried, the state did not follow, and it could not be put back.
    Unseen {
        says: String,
        /// The number of the change. An undo can still put it back later.
        change: Option<u64>,
    },
    Read {
        says: String,
    },
    /// Another part of Sable does this one.
    Elsewhere(Part),
    Stopped,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Volume, mute, microphone and devices.
    Sound,
    Dictation,
    /// The windows that are open, all of them.
    Windows,
}

/// How a change is waited for: it sleeps so long, and says at once when the
/// person stopped it.
pub type Wait<'a> = &'a dyn Fn(Duration) -> bool;
/// For callers with nothing to stop them.
pub fn patient(time: Duration) -> bool {
    std::thread::sleep(time);
    false
}
/// How often a state is read again.
const LOOK: Duration = Duration::from_millis(15);
/// How long a screen change stays without a word, as in Windows itself.
pub const RETURNS: Duration = Duration::from_secs(15);

/// Every row of the table. Read once, when somebody first asks.
pub fn rows() -> &'static [Setting] {
    static ROWS: LazyLock<Vec<Setting>> = LazyLock::new(|| TABLE.lines().filter_map(row).collect());
    &ROWS
}
pub fn setting(id: &str) -> Option<&'static Setting> {
    rows().iter().find(|s| s.id == id)
}
fn row(line: &'static str) -> Option<Setting> {
    let mut parts = line.split('\t');
    let mut next = || parts.next();
    let (id, title, say, kind, doors) = (next()?, next()?, next()?, next()?, next()?);
    let (page, flags, build, back) = (next()?, next()?, next()?, next()?);
    let (flags, settle) = flags.split_once(':').unwrap_or((flags, "1000"));
    Some(Setting {
        id,
        title,
        say,
        kind: kind_of(kind)?,
        doors,
        page,
        risk: match flags.chars().next()? {
            'f' => Risk::Free,
            'a' => Risk::Ask,
            'n' => Risk::Never,
            _ => return None,
        },
        admin: flags.contains('A'),
        returns: flags.contains('B'),
        later: flags.contains('S'),
        settle: Duration::from_millis(settle.parse().ok()?),
        build: if build.is_empty() {
            0
        } else {
            build.parse().ok()?
        },
        back: match back {
            "-" => Back::Undo,
            "o" => Back::Opens,
            "g" => Back::Gone,
            "n" => Back::Nothing,
            "r" => Back::Read,
            "p" => Back::Page,
            "e" => Back::Ends,
            _ => return None,
        },
    })
}
fn kind_of(text: &'static str) -> Option<Kind> {
    let (name, rest) = text.split_once(':').unwrap_or((text, ""));
    Some(match name {
        "on" => Kind::Switch,
        "for" => Kind::Awhile,
        "pick" if !rest.is_empty() => Kind::Pick(rest),
        "to" => {
            let (range, step) = rest.split_once('/')?;
            let (lo, hi) = range.split_once('-')?;
            let digits = step.bytes().take_while(u8::is_ascii_digit).count();
            Kind::Level {
                lo: lo.parse().ok()?,
                hi: hi.parse().ok()?,
                step: step[..digits].parse().ok()?,
                unit: &step[digits..],
            }
        }
        "min" => Kind::Minutes {
            step: rest.parse().ok()?,
        },
        "text" => Kind::Name,
        "app" => Kind::App,
        "do" => Kind::Action,
        "ask" => Kind::Fact,
        _ => return None,
    })
}
/// The names of a choice, each with its other names.
fn options(names: &'static str) -> impl Iterator<Item = &'static str> {
    names.split('/')
}

impl Setting {
    /// The page of Settings this is on.
    pub fn page(&self) -> String {
        format!("ms-settings:{}", self.page)
    }
    /// Whether the change is made by another part of Sable.
    pub fn part(&self) -> Option<Part> {
        match self.doors {
            "sound" => Some(Part::Sound),
            "dictation" => Some(Part::Dictation),
            "windows" => Some(Part::Windows),
            _ => None,
        }
    }
    fn specs(&self) -> impl Iterator<Item = &'static str> {
        self.doors.split(" + ")
    }
    fn ways(&self) -> Vec<Box<dyn Door>> {
        self.specs()
            .filter_map(|spec| doors::door(spec, self.kind))
            .collect()
    }
    /// Whether Sable has any door that can change it.
    pub fn changeable(&self) -> bool {
        self.part().is_some()
            || self
                .specs()
                .any(|spec| spec != "p" && !spec.starts_with('=') && !spec.starts_with("q:"))
    }
}
impl Wish {
    /// The two texts of `Act::Setting`. `resolve` reads them back.
    pub fn said(&self) -> (String, String) {
        let to = match &self.want {
            Want::Be(v) => say::exact(self.setting, v),
            Want::Read => "?".into(),
            Want::Unsaid => String::new(),
        };
        (self.setting.id.into(), to)
    }
}

/// Changes are made one after the other. Two at once could each save what the
/// other had only half done.
static ONE: Mutex<()> = Mutex::new(());
fn alone() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}
/// COM for as long as somebody asks or changes something. What makes the
/// components of Windows is kept from its first use on, for every thread, but
/// their code went with the last thread that left COM, and the next question
/// ran into nothing: a crash. So it stays from the first question on. That is
/// a count, and no thread.
fn com() -> crate::Apartment {
    static KEPT: std::sync::Once = std::sync::Once::new();
    KEPT.call_once(|| {
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
    });
    crate::Apartment::enter()
}
/// The build of this Windows.
pub fn build() -> u32 {
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| {
        registry::text(r"L\SOFTWARE\Microsoft\Windows NT\CurrentVersion\CurrentBuild")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    })
}

/// Read a setting. Changes nothing.
pub fn read(s: &Setting) -> Outcome {
    let _own = com();
    if let Some(part) = s.part() {
        return Outcome::Elsewhere(part);
    }
    if let Some(name) = s.doors.strip_prefix("q:") {
        return match facts::answer(name) {
            Ok(says) => Outcome::Read { says },
            Err(why) => Outcome::Not {
                says: say::fault(s, &why),
            },
        };
    }
    match state(s) {
        Ok((door, state)) => match door.means(&state) {
            Some(value) => Outcome::Read {
                says: say::is(s, &value),
            },
            None => Outcome::Read {
                says: say::standard(s),
            },
        },
        Err(why) => Outcome::Not {
            says: say::fault(s, &why),
        },
    }
}
/// The first door that answers, with what it says.
fn state(s: &Setting) -> Res<(Box<dyn Door>, String)> {
    let mut why = Fault::Page;
    for door in s.ways() {
        match door.read(None) {
            Ok(state) => return Ok((door, state)),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// Make a setting what was asked. `yes` is the person's answer to `Ask`, and
/// comes from nobody else.
pub fn change(s: &'static Setting, want: &Value, yes: bool, wait: Wait) -> Outcome {
    let _own = com();
    if let Some(part) = s.part() {
        return Outcome::Elsewhere(part);
    }
    if s.back == Back::Read {
        return read(s);
    }
    if s.risk == Risk::Never {
        return page(s, say::never(s));
    }
    if s.build > build() {
        return page(s, say::newer(s));
    }
    if s.kind == Kind::Action {
        return act(s, yes, wait);
    }
    let _alone = alone();
    let Some(journal) = journal::Journal::here() else {
        return Outcome::Not {
            says: say::unsaved(s),
        };
    };
    turn(s, &s.ways(), &journal, want, yes, wait)
}
/// The doors in turn. Apart from `change` so that a test can stand in for
/// every one of them.
fn turn(
    s: &'static Setting,
    ways: &[Box<dyn Door>],
    journal: &journal::Journal,
    want: &Value,
    yes: bool,
    wait: Wait,
) -> Outcome {
    let mut why = Fault::Page;
    for (n, door) in ways.iter().enumerate() {
        if door.read_only() {
            // It can still say that there is nothing to do.
            if let Ok(now) = door.read(Some(want)) {
                if let Some(value) = door.means(&now).filter(|v| v == want) {
                    return Outcome::Already {
                        says: say::is(s, &value),
                    };
                }
            }
            continue;
        }
        if wait(Duration::ZERO) {
            return Outcome::Stopped;
        }
        match pass(s, n, door.as_ref(), journal, want, yes, wait) {
            Ok(outcome) => return outcome,
            // Asking somebody else would not change these.
            Err(Fault::Stopped) => return Outcome::Stopped,
            Err(Fault::Which(answers)) => {
                return Outcome::Which {
                    asks: say::which(s),
                    answers,
                }
            }
            Err(e @ (Fault::Wrong(_) | Fault::Declined | Fault::Unarmed)) => {
                return Outcome::Not {
                    says: say::fault(s, &e),
                }
            }
            Err(e) => why = e,
        }
    }
    page(s, say::fault(s, &why))
}
/// The setting the person was last asked about, and the number of the very
/// thing they were shown, where it has a name.
static ASKED: Mutex<Option<(&'static str, String)>> = Mutex::new(None);
/// One door: save, change, read until it fits, or put it back.
fn pass(
    s: &'static Setting,
    n: usize,
    door: &dyn Door,
    journal: &journal::Journal,
    want: &Value,
    yes: bool,
    wait: Wait,
) -> Res<Outcome> {
    let was = door.read(Some(want))?;
    let value = settled(s, door, want, &was)?;
    let to = door.aim(&value, &was)?;
    let shown = door.means(&to).unwrap_or(value);
    if door.fits(&to, &was) {
        return Ok(Outcome::Already {
            says: say::is(s, &shown),
        });
    }
    if s.risk == Risk::Ask && !door.gentle(&to) {
        let name = door.about(&was);
        let number = was.split(' ').next().unwrap_or_default();
        let about = name.as_ref().map(|_| (s.id, number.to_owned()));
        let mut last = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let asked = last.take_if(|(id, _)| *id == s.id);
        // The yes was for what the person was shown. A PC can be in another
        // network by then.
        if !yes || asked.is_some() && asked != about {
            *last = about;
            return Ok(Outcome::Ask {
                asks: say::asks(s, &shown, name.as_deref()),
                yes: say::yes(s, &shown),
            });
        }
    }
    // An administrator's act that could not be taken back is not begun.
    if s.admin && !child::permitted(s, &was) {
        return Err(Fault::Page);
    }
    // Saved before the first write, so that nothing that happens after it can
    // lose what was there. No journal, no change.
    let number = journal
        .begin(s.id, n, &was, &to)
        .map_err(|_| Fault::Failed(0))?;
    let done = put(s, door, &to, wait);
    if done == Ok(true) {
        let returns = s.returns.then_some(RETURNS);
        journal.done(number, returns);
        if returns.is_some() {
            clock::at(clock::Key::Return(number), RETURNS);
        }
        return Ok(Outcome::Changed {
            says: say::changed(s, &shown),
            change: Some(number),
            returns,
        });
    }
    // The person's stop ends the change and not the way back.
    let back = match door.again(&was) {
        Ok(now) if door.fits(&was, &now) => true,
        _ => put(s, door, &was, &patient) == Ok(true),
    };
    if !back {
        journal.done(number, None);
        journal.left(number, door.again(&was).ok());
        return Ok(Outcome::Unseen {
            says: say::unseen(s),
            change: Some(number),
        });
    }
    journal.drop(number);
    match done {
        Err(e) => Err(e),
        Ok(_) if wait(Duration::ZERO) => Err(Fault::Stopped),
        Ok(_) => Err(Fault::Refused),
    }
}
/// Write a state and read it until it is there. False when the time is over
/// or it was stopped.
fn put(s: &Setting, door: &dyn Door, state: &str, wait: Wait) -> Res<bool> {
    if s.admin {
        child::elevated(s, state)?
    } else {
        door.write(state)?
    }
    // Counted from here: a prompt of Windows waits for the person.
    let end = Instant::now() + s.settle;
    loop {
        if door.again(state).is_ok_and(|now| door.fits(state, &now)) {
            return Ok(true);
        }
        if Instant::now() >= end || wait(LOOK) {
            return Ok(false);
        }
    }
}
/// A wish as a plain value: "brighter" from what it is now, and nothing that
/// is off the scale.
fn settled(s: &Setting, door: &dyn Door, want: &Value, now: &str) -> Res<Value> {
    let means = door.means(now);
    Ok(match (want, s.kind) {
        (Value::Flip, _) => match means {
            Some(Value::On(on)) => Value::On(!on),
            Some(Value::Pick(n)) => Value::Pick(u8::from(n == 0)),
            _ => return Err(Fault::Page),
        },
        (Value::By(by), Kind::Level { lo, hi, .. }) => {
            let from = match means {
                Some(Value::To(n)) => n,
                _ => door.start().ok_or(Fault::Page)?,
            };
            let to = from.saturating_add(*by).clamp(lo, hi);
            Value::To(match door.next(now, *by > 0) {
                // At least one notch, where the step is smaller than that.
                Some(n) if (n > to) == (*by > 0) => n,
                _ => to,
            })
        }
        (Value::By(by), Kind::Minutes { .. }) => match means {
            Some(Value::Minutes(0)) => Value::Minutes(0),
            Some(Value::Minutes(n)) => {
                Value::Minutes((n as i32).saturating_add(*by).clamp(1, 24 * 60) as u32)
            }
            _ => return Err(Fault::Page),
        },
        (Value::To(n), Kind::Level { lo, hi, unit, .. }) if *n < lo || *n > hi => {
            return Err(Fault::Wrong(format!("{lo} to {hi}{unit}")))
        }
        (v, _) => v.clone(),
    })
}
/// Something that is done and not set.
fn act(s: &'static Setting, yes: bool, wait: Wait) -> Outcome {
    let spec = s.doors;
    if spec == "p" {
        return page(s, say::by_hand(s));
    }
    if s.risk == Risk::Ask && !yes {
        return Outcome::Ask {
            asks: say::asks(s, &Value::Do, None),
            yes: say::yes(s, &Value::Do),
        };
    }
    let done = if s.admin {
        child::elevated(s, "do")
    } else {
        doors::act(spec, s.settle, wait)
    };
    match done {
        Ok(()) if s.back == Back::Opens => Outcome::Opened {
            says: say::opened(s),
        },
        Ok(()) => Outcome::Changed {
            says: say::changed(s, &Value::Do),
            change: None,
            returns: None,
        },
        Err(Fault::Stopped) => Outcome::Stopped,
        Err(e @ (Fault::Declined | Fault::Unarmed)) => Outcome::Not {
            says: say::fault(s, &e),
        },
        Err(e) => page(s, say::fault(s, &e)),
    }
}
/// The page, with the plain word that nothing was changed.
fn page(s: &Setting, says: String) -> Outcome {
    let page = s.page();
    let opened = open(&page);
    Outcome::Page {
        says,
        page: Some(page),
        opened,
    }
}
/// Open a page of Windows' settings. Refused in a test or a proof.
pub fn open(page: &str) -> bool {
    page.starts_with("ms-settings:")
        && page
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":-?=&_.!".contains(&b))
        && doors::start(page, "").is_ok()
}

/// Put a change back: this one, or the last that still can. Only while the
/// setting is what Sable made it. What somebody changed since is theirs.
pub fn undo(change: Option<u64>, wait: Wait) -> Outcome {
    let _own = com();
    let _alone = alone();
    let nothing = || Outcome::Over {
        says: say::nothing_to_undo(),
    };
    let Some(journal) = journal::Journal::here() else {
        return nothing();
    };
    let Some(entry) = journal.find(change) else {
        return nothing();
    };
    let Some(s) = setting(&entry.setting) else {
        return nothing();
    };
    let Some(door) = s.ways().into_iter().nth(entry.door) else {
        return page(s, say::by_hand(s));
    };
    back(s, door.as_ref(), &journal, &entry, wait)
}
fn back(
    s: &Setting,
    door: &dyn Door,
    journal: &journal::Journal,
    entry: &Change,
    wait: Wait,
) -> Outcome {
    clock::cancel(clock::Key::Return(entry.id));
    match door.again(&entry.to) {
        Ok(now) if door.fits(&entry.was, &now) => {
            journal.undone(entry.id);
            return Outcome::Already {
                says: say::back(s, door.means(&entry.was).as_ref()),
            };
        }
        Ok(now) if door.fits(&entry.to, &now) => {}
        // Neither the one nor the other, and Sable itself left it so.
        Ok(now) if entry.left.as_ref().is_some_and(|l| door.fits(l, &now)) => {}
        Ok(_) => {
            journal.undone(entry.id);
            return Outcome::Over {
                says: say::theirs(s),
            };
        }
        Err(why) => {
            return Outcome::Not {
                says: say::fault(s, &why),
            }
        }
    }
    let done = put(s, door, &entry.was, wait);
    if done != Ok(true) {
        // It can be asked for again, and then this is no change of anybody's.
        journal.left(entry.id, door.again(&entry.to).ok())
    }
    match done {
        Ok(true) => {
            // One that was kept is kept the way it was before as well.
            if s.returns && entry.until.is_none() {
                let _ = door.keep(&entry.was);
            }
            journal.undone(entry.id);
            Outcome::Changed {
                says: say::back(s, door.means(&entry.was).as_ref()),
                change: None,
                returns: None,
            }
        }
        Ok(false) if wait(Duration::ZERO) => Outcome::Stopped,
        Ok(false) => Outcome::Unseen {
            says: say::unseen(s),
            change: Some(entry.id),
        },
        Err(why @ (Fault::Declined | Fault::Unarmed)) => Outcome::Not {
            says: say::fault(s, &why),
        },
        Err(why) => page(s, say::fault(s, &why)),
    }
}
/// Keep a screen change that would go back by itself. False when it is too
/// late for that.
pub fn keep(change: u64) -> bool {
    let _own = com();
    let _alone = alone();
    if !clock::cancel(clock::Key::Return(change)) {
        return false;
    }
    let Some(journal) = journal::Journal::here() else {
        return false;
    };
    let Some(entry) = journal.find(Some(change)) else {
        return false;
    };
    if let Some(door) = setting(&entry.setting).and_then(|s| s.ways().into_iter().nth(entry.door)) {
        // Kept for the session all the same when Windows does not store it.
        let _ = door.keep(&entry.to);
    }
    journal.kept(change);
    true
}
/// What a crash left behind, put right at the next start: a change that was
/// under way and a screen that never went back. Cheap when there is nothing,
/// and for a worker, never for the thread of the windows.
pub fn recover() {
    let Some(journal) = journal::Journal::here().filter(|_| hardware::armed()) else {
        return;
    };
    let _own = com();
    let _alone = alone();
    for entry in journal.open() {
        let door =
            setting(&entry.setting).and_then(|s| Some((s, s.ways().into_iter().nth(entry.door)?)));
        match door {
            Some((s, door)) => mend(s, door.as_ref(), &journal, &entry),
            None => journal.drop(entry.id),
        }
    }
}
fn mend(s: &Setting, door: &dyn Door, journal: &journal::Journal, entry: &Change) {
    let Ok(now) = door.again(&entry.to) else {
        // Unreadable now, perhaps a screen that is unplugged. The entry
        // stays, for an undo that is asked for.
        return journal.done(entry.id, None);
    };
    if door.fits(&entry.was, &now) {
        journal.drop(entry.id)
    } else if door.fits(&entry.to, &now) && !s.returns {
        // It was done, and nobody was told. The way back is still there.
        journal.done(entry.id, None)
    } else if entry.until.is_some() && !door.fits(&entry.to, &now) {
        // It was seen to be there. What it is instead is somebody's choice.
        journal.undone(entry.id)
    } else if s.admin {
        // No prompt out of nowhere at a start.
        journal.done(entry.id, None)
    } else if put(s, door, &entry.was, &patient) == Ok(true) {
        journal.drop(entry.id)
    } else {
        journal.done(entry.id, None)
    }
}
/// Called as Sable ends: what waits to go back goes back now, and nothing
/// keeps the PC awake any more.
pub fn end() {
    for key in clock::take() {
        if let clock::Key::Return(id) = key {
            undo(Some(id), &patient);
        }
    }
    doors::rest()
}
/// What happens by itself, some time after it was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// This screen change went back.
    Back(u64),
    /// The PC shuts down in a minute.
    Leaves,
    /// The PC slept when it was to shut down, and now it stays on.
    Missed,
}
/// The sentence that belongs to it.
pub use say::news;
/// How long until the shutdown that was asked for, where one was.
pub fn leaves_in() -> Option<Duration> {
    clock::left(clock::Key::ShutDown)
}
/// There is no shutdown any more. For the moment one is due where Sable may
/// not change this PC any longer.
pub fn stay_on() {
    clock::cancel(clock::Key::Warn);
    clock::cancel(clock::Key::ShutDown);
}
pub fn on_news(hears: fn(News)) {
    let _ = HEARS.set(hears);
}
static HEARS: OnceLock<fn(News)> = OnceLock::new();
fn tell(news: News) {
    #[cfg(test)]
    clock::tests::TOLD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(news);
    if let Some(hears) = HEARS.get() {
        hears(news)
    }
}
fn returned(change: u64) {
    if let Outcome::Changed { .. } | Outcome::Already { .. } = undo(Some(change), &patient) {
        tell(News::Back(change))
    }
}

/// The one guard: only the armed session changes this PC. Every door asks it
/// again at the last moment before it writes.
fn may() -> Res<()> {
    if hardware::armed() {
        Ok(())
    } else {
        Err(Fault::Unarmed)
    }
}

/// For the session with the owner: every change is tried on the real PC and
/// taken back, by the same code that people get.
pub mod trial {
    use super::*;
    /// The exact state by every door that answers, whichever of them made the
    /// change: what is put back has to look the same through all of them. The
    /// value names the app or the place where the row alone does not.
    pub fn exact(s: &Setting, want: Option<&Value>) -> Option<Vec<String>> {
        let _own = com();
        let all: Vec<_> = s.ways().iter().filter_map(|d| d.read(want).ok()).collect();
        (!all.is_empty()).then_some(all)
    }
    /// A value that is not the present one and close to it.
    pub fn other(s: &Setting) -> Option<Value> {
        let _own = com();
        let (door, now) = s
            .ways()
            .into_iter()
            .filter(|d| !d.read_only())
            .find_map(|d| {
                let now = d.read(None).ok()?;
                Some((d, now))
            })?;
        let is = door.means(&now);
        Some(match (s.kind, is) {
            (Kind::Switch | Kind::Awhile, Some(Value::On(on))) => Value::On(!on),
            (Kind::Pick(names), Some(Value::Pick(n))) => Value::Pick(if n > 0 {
                n - 1
            } else {
                u8::from(options(names).count() > 1)
            }),
            (Kind::Pick(_), None) => Value::Pick(0),
            (Kind::Level { lo, hi, step, .. }, Some(Value::To(n))) => {
                let small = (step / 2).max(1);
                Value::By(if n + small <= hi && n > lo {
                    small
                } else {
                    -small
                })
            }
            // Windows holds no value yet, and "a bit more" works all the same.
            (Kind::Level { step, .. }, None) if door.start().is_some() => {
                Value::By((step / 2).max(1))
            }
            (Kind::Minutes { .. }, Some(Value::Minutes(n))) => {
                Value::Minutes(if n == 0 { 60 } else { n + 1 })
            }
            _ => return None,
        })
    }
    pub fn text(s: &Setting, v: &Value) -> String {
        say::exact(s, v)
    }
    pub fn doors(s: &Setting) -> &'static str {
        s.doors
    }
}

#[cfg(test)]
mod tests;
