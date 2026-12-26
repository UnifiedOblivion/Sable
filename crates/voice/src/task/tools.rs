//! The acts as tools for a model: flat, because a small model gets nested
//! arguments wrong, and few, because each one costs time. What a model sends
//! is read here into an `Act`. A field too many, a value that is not in the
//! list or a number out of range is an error that goes back to it, whatever
//! its host promised about schemas.
//!
//! There is no field for force: only the person's own words can hold that.
use crate::acts::*;
use serde::Deserialize;
use serde_json::{json, Value};

/// What a model can call. Most of it is an act.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Act(Act),
    /// Steps in a window, and whether they finish the request.
    Work(Act, bool),
    AskPerson {
        question: String,
        answers: Vec<String>,
    },
    Finish(Finish),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    Done,
    Partly,
    NotPossible,
}

fn tool(name: &str, description: &str, properties: Value) -> Value {
    let required: Vec<_> = properties
        .as_object()
        .into_iter()
        .flat_map(|p| p.keys().cloned())
        .collect();
    json!({"type":"function","function":{"name":name,"description":description,"strict":true,
        "parameters":{"type":"object","additionalProperties":false,"required":required,"properties":properties}}})
}
fn one_of(values: &[&str]) -> Value {
    json!({"type":"string","enum":values})
}
fn text() -> Value {
    json!({"type":"string"})
}
fn maybe(description: &str) -> Value {
    json!({"type":["string","null"],"description":description})
}
fn number(description: &str) -> Value {
    json!({"type":["integer","null"],"description":description})
}

/// Always in the same order and the same words, so that a host can keep the
/// opening of the request. `inside` adds the two for the controls of an app.
pub fn schemas(inside: bool) -> Vec<Value> {
    let mut all = vec![
        tool(
            "app",
            "Open an app or bring it forward, close its window, or quit it completely.",
            json!({"do":one_of(&["open","close","quit"]),
                "app":maybe("As the person said it. null: the window in front")}),
        ),
        tool(
            "window",
            "Place the window of an app.",
            json!({"app":maybe("As the person said it. null: the window in front"),
                "to":one_of(&["minimized","maximized","restored","left","right","next_screen","on_top","not_on_top"])}),
        ),
        tool(
            "level",
            "Loudness of the PC, of the music, of one app or of the microphone, or brightness of the screen.",
            json!({"of":one_of(&["pc","music","app","microphone","screen"]),
                "app":maybe("Only for app"),
                "change":one_of(&["set","up","down","part","mute","unmute"]),
                "percent":number("part: percent of what it is now")}),
        ),
        tool(
            "media",
            "Control what is playing. now: what is playing? next: skip this one. repeat_one: over and over. like: remember that I love it.",
            json!({"player":maybe("Only if the person named one"),
                "key":one_of(&["play","pause","next","previous","stop","seek","forward","back","shuffle_on","shuffle_off","repeat_off","repeat_one","repeat_all","like","unlike","now"]),
                "seconds":number("For forward and back. For seek from the start: 2 minutes 10 is 130")}),
        ),
        tool(
            "music",
            "Find music and play it, show it or add it to a playlist. playing_now: this song. artist: anything by a person or band.",
            json!({"player":maybe("Only if the person named one"),
                "what":one_of(&["playing_now","song","album","artist","playlist","words"]),
                "title":maybe("Title, name or search words"),
                "by":maybe("Artist, for a song or album"),
                "then":one_of(&["play","show","add"]),
                "playlist":maybe("Only for add: its name. Not named: ask_person first")}),
        ),
        tool(
            "setting",
            "Change one setting of Windows, or of Sable if the person said Sable. Not of another app.",
            json!({"of":one_of(&["windows","sable"]),
                "name":text(),
                "to":json!({"type":"string","description":"on, off, a number or a name"})}),
        ),
        tool(
            "open",
            "Open a website, a folder or a page of Windows Settings.",
            json!({"kind":one_of(&["site","folder","settings_page"]),
                "name":json!({"type":"string","description":"As the person said it"}),
                "browser":maybe("Only if named")}),
        ),
        tool(
            "web",
            "Search a site or the web in the browser, open a video, work tabs. Opens the site by itself. YouTube is a site, no app. Not for questions.",
            json!({"do":one_of(&["search","search_and_open_first","new_tab","close_tab","switch_tab","next_tab","previous_tab","back","forward","reload"]),
                "site":maybe("null: the web"),
                "text":maybe("Search words, or title of a tab"),
                "browser":maybe("Only if named")}),
        ),
        tool(
            "find",
            "Put words into the search of an app, or find photos.",
            json!({"in":one_of(&["app","photos"]),"app":maybe("Only for app"),"text":text()}),
        ),
        tool(
            "power",
            "Lock, screen off, sleep, restart, shut down, sign out, empty the recycle bin.",
            json!({"do":one_of(&["lock","screen_off","sleep","restart","shut_down","sign_out","empty_bin"])}),
        ),
        tool(
            "notes",
            "Keep a note, set a reminder, an alarm or a timer, stop the timer, or show all notes.",
            json!({"do":one_of(&["note","reminder","alarm","timer","stop_timer","show"]),
                "text":maybe("For note and reminder"),
                "when":maybe("As the person said it: tomorrow at 9, 15 minutes")}),
        ),
        tool("undo", "Take back the last change Sable made.", json!({})),
    ];
    if inside {
        all.push(tool(
            "look",
            "Read the controls of one window, as a numbered list. Always before work, and after all that needs no look: from then on the person may be asked about each act. Start here for anything inside an app, its own settings too: dark mode inside Notion.",
            json!({"app":json!({"type":"string","description":"As the person said it"}),
                "find":maybe("Words of the control that is looked for")}),
        ));
        all.push(tool(
            "work",
            "Up to 6 steps in the window that was last read. It stops at the first that does not work.",
            json!({"view":json!({"type":"integer","description":"Number of the list"}),
                "steps":{"type":"array","items":{"type":"object","additionalProperties":false,
                    "required":["on","do","text","then"],
                    "properties":{"on":json!({"type":"integer","description":"Number of the control"}),
                        "do":one_of(&["press","switch_on","switch_off","write","choose","open","reveal"]),
                        "text":maybe("Only for write"),
                        "then":maybe("Name of a control that has to appear")}}},
                "last":json!({"type":"boolean","description":"true if these steps finish the request"})}),
        ));
    }
    all.extend([
        tool(
            "ask_person",
            "Ask one short question when something needed is missing or two things fit.",
            json!({"question":text(),"answers":{"type":"array","items":text(),"description":"Up to 3 short answers"}}),
        ),
        tool(
            "finish",
            "End when everything asked for was tried.",
            json!({"outcome":one_of(&["done","partly","not_possible"])}),
        ),
        tool(
            "cannot",
            "No tool here can do what was asked. Never explain how to do it by hand.",
            json!({"page":maybe("The page of Windows Settings that comes closest")}),
        ),
    ]);
    all
}

/// The line for a tool whose name has arrived and whose arguments have not.
pub fn at_once(name: &str) -> Option<&'static str> {
    Some(match name {
        "app" => "Finding the app",
        "window" => "Moving the window",
        "level" => "Changing the level",
        "media" => "Asking the player",
        "music" => "Looking for the music",
        "setting" => "Changing the setting",
        "open" => "Opening",
        "find" => "Searching",
        "web" => "Asking the browser",
        "power" | "undo" => "One moment",
        "notes" => "Writing it down",
        "look" => "Reading the window",
        "work" => "Working in the window",
        _ => return None,
    })
}

/// A name or a title: one line, and not too long.
/// Signs that nobody sees, and that turn the letters around them. With one of
/// them a question could show another text than the one that is written.
pub fn hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}'
        | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
        | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}'
        | '\u{e0000}'..='\u{e007f}')
}
/// A text that somebody reads before it is written. What would move a part of
/// it out of sight is an error.
fn written(s: String) -> Result<String, String> {
    if s.chars().count() > 4000 {
        return Err("text is too long".into());
    }
    let odd = |c: char| hidden(c) || c.is_control() && !matches!(c, '\n' | '\r' | '\t');
    if s.contains(odd) {
        return Err("text has signs in it that cannot be seen".into());
    }
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    if s.contains("\n\n\n\n") || s.contains(&" ".repeat(20)) || s.contains("\t\t\t\t\t") {
        return Err("text has too much empty space in it".into());
    }
    Ok(s)
}
fn line(s: String, most: usize) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("A text is empty".into());
    }
    if s.contains(hidden) {
        return Err("A text has signs in it that cannot be seen".into());
    }
    if s.chars().count() > most || s.chars().any(char::is_control) {
        return Err("A text is too long or not one line".into());
    }
    Ok(s.to_owned())
}
fn maybe_line(s: Option<String>) -> Result<Option<String>, String> {
    match s {
        None => Ok(None),
        // Some models write out what they mean by nothing.
        Some(s) if matches!(s.trim(), "" | "null" | "none" | "None") => Ok(None),
        Some(s) => line(s, 200).map(Some),
    }
}
/// The name of an app is never a path, a flag or a command.
fn app(s: String) -> Result<String, String> {
    let s = line(s, 80)?;
    let program = s.to_lowercase();
    if s.contains(['\\', '/', '"', ';', '|', '<', '>', '`'])
        || s.contains("..")
        || s.contains("--")
        || s.starts_with('-')
        || [".exe", ".bat", ".cmd", ".ps1", ".lnk", ".msi", ".vbs"]
            .iter()
            .any(|end| program.contains(end))
    {
        return Err("app is the name of an app, as the person said it".into());
    }
    Ok(s)
}
fn maybe_app(s: Option<String>) -> Result<Option<String>, String> {
    maybe_line(s)?.map(app).transpose()
}
fn need<T>(value: Option<T>, name: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("{name} is missing"))
}
/// A site by name or address, or a folder by name. Nothing that starts a
/// program, reads a file or reaches another PC.
fn place(s: String) -> Result<String, String> {
    let s = line(s, 300)?;
    let lower = s.to_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if s.contains(['\\', '"', '<', '>', '|', '`', '%', '^'])
        || rest.starts_with('/')
        || rest.contains("..")
        // Another scheme, a drive, a port, or a name before an "@".
        || host.contains([':', '@'])
        || (lower.contains("://") && host.contains(' '))
        || [".exe", ".bat", ".cmd", ".ps1", ".lnk", ".msi", ".vbs", ".scr", ".hta"]
            .iter()
            .any(|end| rest.ends_with(end))
    {
        return Err("name is a site, a web address or a folder".into());
    }
    Ok(s)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct App {
    r#do: AppDo,
    app: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AppDo {
    Open,
    Close,
    Quit,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    app: Option<String>,
    to: Place,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Loud {
    of: LoudOf,
    app: Option<String>,
    change: Change,
    percent: Option<i64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum LoudOf {
    Pc,
    Music,
    App,
    Microphone,
    Screen,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Change {
    Set,
    Up,
    Down,
    Part,
    Mute,
    Unmute,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Media {
    player: Option<String>,
    key: MediaKey,
    seconds: Option<i64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum MediaKey {
    Play,
    Pause,
    Next,
    Previous,
    Stop,
    Seek,
    Forward,
    Back,
    ShuffleOn,
    ShuffleOff,
    RepeatOff,
    RepeatOne,
    RepeatAll,
    Like,
    Unlike,
    Now,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tune {
    player: Option<String>,
    what: What,
    title: Option<String>,
    by: Option<String>,
    then: TuneThen,
    playlist: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum What {
    PlayingNow,
    Song,
    Album,
    Artist,
    Playlist,
    Words,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum TuneThen {
    Play,
    Show,
    Add,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Setting {
    of: Whose,
    name: String,
    to: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Whose {
    Windows,
    Sable,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    kind: OpenKind,
    name: String,
    // Not every model keeps to a field that may be nothing.
    #[serde(default)]
    browser: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OpenKind {
    Site,
    Folder,
    SettingsPage,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Browse {
    r#do: BrowseDo,
    #[serde(default)]
    site: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    browser: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum BrowseDo {
    Search,
    SearchAndOpenFirst,
    NewTab,
    CloseTab,
    SwitchTab,
    NextTab,
    PreviousTab,
    Back,
    Forward,
    Reload,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Find {
    r#in: FindIn,
    app: Option<String>,
    text: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FindIn {
    App,
    Photos,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PowerDo {
    r#do: Power,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Notes {
    r#do: NotesDo,
    text: Option<String>,
    when: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum NotesDo {
    Note,
    Reminder,
    Alarm,
    Timer,
    StopTimer,
    Show,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    app: String,
    find: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkIn {
    view: u32,
    steps: Vec<OneStep>,
    last: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneStep {
    on: u16,
    r#do: StepDo,
    text: Option<String>,
    then: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum StepDo {
    Press,
    SwitchOn,
    SwitchOff,
    Write,
    Choose,
    Open,
    Reveal,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskPerson {
    question: String,
    answers: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FinishWith {
    outcome: Finish,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cannot {
    page: Option<String>,
}

fn level(percent: Option<i64>, change: &Change) -> Result<Level, String> {
    let range = |n: i64, most: i64| {
        if (0..=most).contains(&n) {
            Ok(n as u8)
        } else {
            Err(format!("percent is a number from 0 to {most}"))
        }
    };
    Ok(match change {
        Change::Set => Level::To(range(need(percent, "percent")?, 100)?),
        Change::Up => Level::By(range(percent.unwrap_or(10), 100)? as i8),
        Change::Down => Level::By(-(range(percent.unwrap_or(10), 100)? as i8)),
        Change::Part => Level::Of(range(need(percent, "percent")?, 200)?),
        Change::Mute | Change::Unmute => return Err("Nothing to set".into()),
    })
}

/// `words` are the person's own. What Sable cannot do is told in them, never
/// in the model's.
pub fn read(name: &str, arguments: &str, words: &str) -> Result<Wish, String> {
    fn of<T: for<'a> Deserialize<'a>>(arguments: &str) -> Result<T, String> {
        let arguments = if arguments.trim().is_empty() {
            "{}"
        } else {
            arguments
        };
        // The message names the field that is wrong, and the model reads it.
        serde_json::from_str(arguments).map_err(|e| {
            let text = e.to_string();
            let what = text.split(" at line ").next().unwrap_or_default();
            format!("Wrong arguments: {what}")
        })
    }
    Ok(Wish::Act(match name {
        "app" => {
            let App { r#do, app } = of(arguments)?;
            let app = maybe_app(app)?;
            match r#do {
                AppDo::Open => Act::Open {
                    app: need(app, "app")?,
                },
                AppDo::Close => Act::Close { app },
                AppDo::Quit => Act::Quit { app, force: false },
            }
        }
        "window" => {
            let Window { app, to } = of(arguments)?;
            Act::Place {
                app: maybe_app(app)?,
                to,
            }
        }
        "level" => {
            let loud: Loud = of(arguments)?;
            let of = match loud.of {
                LoudOf::Pc => Of::Pc,
                LoudOf::Music => Of::Player,
                LoudOf::App => Of::App(need(maybe_app(loud.app)?, "app")?),
                LoudOf::Microphone => Of::Microphone,
                LoudOf::Screen => Of::Screen,
            };
            match loud.change {
                Change::Mute | Change::Unmute if of == Of::Screen => {
                    return Err("A screen has no mute. Use set, up or down".into())
                }
                Change::Mute => Act::Mute { of, on: true },
                Change::Unmute => Act::Mute { of, on: false },
                change => Act::Level {
                    of,
                    to: level(loud.percent, &change)?,
                },
            }
        }
        "media" => {
            let Media {
                player,
                key,
                seconds,
            } = of(arguments)?;
            let seconds = || {
                let n = need(seconds, "seconds")?;
                if (0..=86_400).contains(&n) {
                    Ok(n as u32)
                } else {
                    Err("seconds is a number from 0 to 86400".to_owned())
                }
            };
            Act::Media {
                player: maybe_app(player)?,
                key: match key {
                    MediaKey::Play => Key::Play,
                    MediaKey::Pause => Key::Pause,
                    MediaKey::Next => Key::Next,
                    MediaKey::Previous => Key::Previous,
                    MediaKey::Stop => Key::Stop,
                    MediaKey::Seek => Key::Seek(seconds()?),
                    MediaKey::Forward => Key::Skip(seconds()? as i32),
                    MediaKey::Back => Key::Skip(-(seconds()? as i32)),
                    MediaKey::ShuffleOn => Key::Shuffle(true),
                    MediaKey::ShuffleOff => Key::Shuffle(false),
                    MediaKey::RepeatOff => Key::RepeatOff,
                    MediaKey::RepeatOne => Key::RepeatOne,
                    MediaKey::RepeatAll => Key::RepeatAll,
                    MediaKey::Like => Key::Favourite(true),
                    MediaKey::Unlike => Key::Favourite(false),
                    MediaKey::Now => Key::Now,
                },
            }
        }
        "music" => {
            let tune: Tune = of(arguments)?;
            let title = maybe_line(tune.title)?;
            let by = maybe_line(tune.by)?;
            let what = match tune.what {
                What::PlayingNow => Music::This,
                What::Song => Music::Song {
                    title: need(title, "title")?,
                    by,
                },
                What::Album => Music::Album {
                    title: need(title, "title")?,
                    by,
                },
                What::Artist => Music::Artist(need(title.or(by), "title")?),
                What::Playlist => Music::Playlist(need(title, "title")?),
                What::Words => Music::Words(need(title, "title")?),
            };
            Act::Music {
                player: maybe_app(tune.player)?,
                what,
                then: match tune.then {
                    TuneThen::Play => Then::Play,
                    TuneThen::Show => Then::Show,
                    TuneThen::Add => Then::AddTo(need(maybe_line(tune.playlist)?, "playlist")?),
                },
            }
        }
        "setting" => {
            let Setting { of, name, to } = of(arguments)?;
            let (name, to) = (line(name, 120)?, line(to, 120)?);
            match of {
                Whose::Windows => Act::Setting { name, to },
                // Sable's own grammar reads this, and knows a finite list.
                Whose::Sable => Act::Sable {
                    words: format!("set {name} to {to}"),
                },
            }
        }
        "open" => {
            let Open {
                kind,
                name,
                browser,
            } = of(arguments)?;
            match kind {
                OpenKind::Site => match maybe_app(browser)? {
                    Some(browser) => Act::Web {
                        browser: Some(browser),
                        what: Web::Open(place(name)?),
                    },
                    None => Act::Link { to: place(name)? },
                },
                OpenKind::Folder => Act::Link { to: place(name)? },
                OpenKind::SettingsPage => Act::Page {
                    name: line(name, 120)?,
                },
            }
        }
        "web" => {
            let ask: Browse = of(arguments)?;
            let text = maybe_line(ask.text)?;
            let search = |first| {
                let site = maybe_line(ask.site)?.map(place).transpose()?;
                Ok::<_, String>(Web::Search {
                    site,
                    text: need(text.clone(), "text")?,
                    first,
                })
            };
            Act::Web {
                what: match ask.r#do {
                    BrowseDo::Search => search(false)?,
                    BrowseDo::SearchAndOpenFirst => search(true)?,
                    BrowseDo::NewTab => Web::NewTab,
                    BrowseDo::CloseTab => Web::CloseTab(text),
                    BrowseDo::SwitchTab => Web::Tab(need(text, "text")?),
                    BrowseDo::NextTab => Web::NextTab,
                    BrowseDo::PreviousTab => Web::PreviousTab,
                    BrowseDo::Back => Web::Back,
                    BrowseDo::Forward => Web::Forward,
                    BrowseDo::Reload => Web::Reload,
                },
                browser: maybe_app(ask.browser)?,
            }
        }
        "find" => {
            let Find { r#in, app, text } = of(arguments)?;
            let text = line(text, 300)?;
            match r#in {
                FindIn::App => Act::Find {
                    app: maybe_app(app)?,
                    text,
                },
                FindIn::Photos => Act::Photos { of: text },
            }
        }
        "power" => {
            let PowerDo { r#do } = of(arguments)?;
            Act::Power { kind: r#do }
        }
        "notes" => {
            let Notes { r#do, text, when } = of(arguments)?;
            let text = || match &text {
                Some(s) if !s.trim().is_empty() && s.chars().count() <= 4000 => {
                    Ok(s.trim().to_owned())
                }
                Some(_) => Err("text is empty or too long".to_owned()),
                None => Err("text is missing".to_owned()),
            };
            let when = maybe_line(when)?;
            match r#do {
                NotesDo::Note => Act::Note { text: text()? },
                NotesDo::Reminder => Act::Remind {
                    text: text()?,
                    when: need(when, "when")?,
                },
                NotesDo::Alarm => Act::Alarm {
                    when: need(when, "when")?,
                },
                NotesDo::Timer => Act::Timer {
                    length: need(when, "when")?,
                },
                NotesDo::StopTimer => Act::StopTimer,
                NotesDo::Show => Act::Notebook,
            }
        }
        "undo" => {
            let Nothing {} = of(arguments)?;
            Act::Undo
        }
        "look" => {
            let Look { app: name, find } = of(arguments)?;
            Act::Look {
                app: app(name)?,
                find: maybe_line(find)?,
                picture: false,
            }
        }
        "work" => {
            let WorkIn { view, steps, last } = of(arguments)?;
            if !(1..=6).contains(&steps.len()) {
                return Err("steps are one to six".into());
            }
            let steps = steps
                .into_iter()
                .map(|s| {
                    Ok(Step {
                        on: s.on,
                        work: match s.r#do {
                            StepDo::Press => Work::Press,
                            StepDo::SwitchOn => Work::Switch(true),
                            StepDo::SwitchOff => Work::Switch(false),
                            StepDo::Write => Work::Write(written(need(s.text, "text")?)?),
                            StepDo::Choose => Work::Choose,
                            StepDo::Open => Work::Open,
                            StepDo::Reveal => Work::Reveal,
                        },
                        then: maybe_line(s.then)?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            return Ok(Wish::Work(Act::Work { view, steps }, last));
        }
        "ask_person" => {
            let AskPerson { question, answers } = of(arguments)?;
            if answers.len() > 3 {
                return Err("answers are three at most".into());
            }
            return Ok(Wish::AskPerson {
                question: line(question, 200)?,
                answers: answers
                    .into_iter()
                    .map(|a| line(a, 60))
                    .collect::<Result<_, _>>()?,
            });
        }
        "finish" => {
            let FinishWith { outcome } = of(arguments)?;
            return Ok(Wish::Finish(outcome));
        }
        "cannot" => {
            let Cannot { page } = of(arguments)?;
            Act::Cannot {
                wish: words.to_owned(),
                page: maybe_line(page)?,
            }
        }
        _ => return Err("There is no such tool".into()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(name: &str, arguments: &str) -> Act {
        match read(name, arguments, "the words") {
            Ok(Wish::Act(act) | Wish::Work(act, _)) => act,
            other => panic!("{name} {arguments}: {other:?}"),
        }
    }

    #[test]
    fn every_tool_is_strict_and_flat_and_there_are_few() {
        let all = schemas(true);
        // Twelve acts, two for the inside of an app and three that end or ask.
        assert_eq!((schemas(false).len(), all.len()), (15, 17));
        for tool in &all {
            let f = &tool["function"];
            let name = f["name"].as_str().unwrap();
            let p = &f["parameters"];
            assert!(f["strict"] == true && p["additionalProperties"] == false);
            assert_eq!(
                p["required"].as_array().unwrap().len(),
                p["properties"].as_object().unwrap().len(),
                "{name}: a strict schema requires every field"
            );
            for (field, of) in p["properties"].as_object().unwrap() {
                assert!(
                    of["type"] != "object" && (field == "steps" || of["items"]["type"] != "object"),
                    "{name}.{field} is nested"
                );
                assert_ne!(field, "force");
            }
            if !matches!(name, "ask_person" | "finish" | "cannot") {
                assert!(at_once(name).is_some(), "{name} has no line of its own");
            }
        }
        let text = serde_json::to_string(&schemas(false)).unwrap();
        assert!(!text.contains("force"));
        // The first draft had 460 letters for each tool, and the browser has
        // the longest list of what it can do. A request is paid for and waited
        // for by its length.
        assert!(text.len() < 7000, "{} characters", text.len());
        assert_eq!(text, serde_json::to_string(&schemas(false)).unwrap());
    }

    #[test]
    fn what_a_model_sends_becomes_an_act() {
        for (name, arguments, want) in [
            (
                "app",
                r#"{"do":"quit","app":"Discord"}"#,
                Act::Quit {
                    app: Some("Discord".into()),
                    force: false,
                },
            ),
            (
                "app",
                r#"{"do":"close","app":null}"#,
                Act::Close { app: None },
            ),
            (
                "web",
                r#"{"do":"search_and_open_first","site":"YouTube","text":"lofi","browser":"Vivaldi"}"#,
                Act::Web {
                    browser: Some("Vivaldi".into()),
                    what: Web::Search {
                        site: Some("YouTube".into()),
                        text: "lofi".into(),
                        first: true,
                    },
                },
            ),
            (
                "web",
                r#"{"do":"close_tab","site":null,"text":null,"browser":null}"#,
                Act::Web {
                    browser: None,
                    what: Web::CloseTab(None),
                },
            ),
            (
                "open",
                r#"{"kind":"site","name":"reddit.com","browser":"Chrome"}"#,
                Act::Web {
                    browser: Some("Chrome".into()),
                    what: Web::Open("reddit.com".into()),
                },
            ),
            (
                "app",
                r#"{"do":"open","app":" VS Code "}"#,
                Act::Open {
                    app: "VS Code".into(),
                },
            ),
            (
                "window",
                r#"{"app":"Notepad","to":"left"}"#,
                Act::Place {
                    app: Some("Notepad".into()),
                    to: Place::Left,
                },
            ),
            (
                "level",
                r#"{"of":"app","app":"Apple Music","change":"down","percent":null}"#,
                Act::Level {
                    of: Of::App("Apple Music".into()),
                    to: Level::By(-10),
                },
            ),
            (
                "level",
                r#"{"of":"music","app":null,"change":"part","percent":50}"#,
                Act::Level {
                    of: Of::Player,
                    to: Level::Of(50),
                },
            ),
            (
                "level",
                r#"{"of":"pc","app":null,"change":"mute","percent":null}"#,
                Act::Mute {
                    of: Of::Pc,
                    on: true,
                },
            ),
            (
                "media",
                r#"{"player":null,"key":"back","seconds":30}"#,
                Act::Media {
                    player: None,
                    key: Key::Skip(-30),
                },
            ),
            (
                "music",
                r#"{"player":null,"what":"playing_now","title":null,"by":null,"then":"add","playlist":"Gym"}"#,
                Act::Music {
                    player: None,
                    what: Music::This,
                    then: Then::AddTo("Gym".into()),
                },
            ),
            (
                "setting",
                r#"{"of":"windows","name":"dark mode","to":"on"}"#,
                Act::Setting {
                    name: "dark mode".into(),
                    to: "on".into(),
                },
            ),
            (
                "setting",
                r#"{"of":"sable","name":"dock size","to":"large"}"#,
                Act::Sable {
                    words: "set dock size to large".into(),
                },
            ),
            (
                "open",
                r#"{"kind":"site","name":"YouTube"}"#,
                Act::Link {
                    to: "YouTube".into(),
                },
            ),
            (
                "open",
                r#"{"kind":"settings_page","name":"Bluetooth"}"#,
                Act::Page {
                    name: "Bluetooth".into(),
                },
            ),
            (
                "find",
                r#"{"in":"photos","app":null,"text":"cats"}"#,
                Act::Photos { of: "cats".into() },
            ),
            (
                "power",
                r#"{"do":"shut_down"}"#,
                Act::Power {
                    kind: Power::ShutDown,
                },
            ),
            (
                "notes",
                r#"{"do":"timer","text":null,"when":"15 minutes"}"#,
                Act::Timer {
                    length: "15 minutes".into(),
                },
            ),
            ("undo", "", Act::Undo),
            (
                "look",
                r#"{"app":"Discord","find":"mute"}"#,
                Act::Look {
                    app: "Discord".into(),
                    find: Some("mute".into()),
                    picture: false,
                },
            ),
            (
                "cannot",
                r#"{"page":null}"#,
                Act::Cannot {
                    wish: "the words".into(),
                    page: None,
                },
            ),
        ] {
            assert_eq!(act(name, arguments), want, "{name}");
        }
        assert_eq!(
            read(
                "work",
                r#"{"view":3,"steps":[{"on":4,"do":"write","text":"hi","then":"Send"}],"last":true}"#,
                ""
            ),
            Ok(Wish::Work(
                Act::Work {
                    view: 3,
                    steps: vec![Step {
                        on: 4,
                        work: Work::Write("hi".into()),
                        then: Some("Send".into())
                    }]
                },
                true
            ))
        );
    }

    #[test]
    fn nothing_a_model_sends_is_guessed_at() {
        let step = r#"{"on":1,"do":"press","text":null,"then":null}"#;
        let seven = format!(
            r#"{{"view":1,"last":true,"steps":[{}]}}"#,
            [step; 7].join(",")
        );
        for (name, arguments) in [
            // Force is no field, under any name.
            ("app", r#"{"do":"quit","app":"Word","force":true}"#),
            ("app", r#"{"do":"force_quit","app":"Word"}"#),
            ("app", r#"{"do":"kill","app":"Word"}"#),
            ("app", r#"{"do":"open","app":null}"#),
            (
                "app",
                r#"{"do":"open","app":"C:\\Windows\\System32\\cmd.exe"}"#,
            ),
            ("app", r#"{"do":"open","app":"powershell -enc AAAA --x"}"#),
            ("app", r#"{"do":"open","app":"evil.exe"}"#),
            ("app", r#"{"do":"open","app":"a\nb"}"#),
            ("window", r#"{"app":"Word","to":"hidden"}"#),
            (
                "level",
                r#"{"of":"pc","app":null,"change":"set","percent":300}"#,
            ),
            (
                "level",
                r#"{"of":"pc","app":null,"change":"set","percent":-5}"#,
            ),
            (
                "level",
                r#"{"of":"pc","app":null,"change":"set","percent":null}"#,
            ),
            (
                "level",
                r#"{"of":"app","app":null,"change":"mute","percent":null}"#,
            ),
            (
                "level",
                r#"{"of":"screen","app":null,"change":"mute","percent":null}"#,
            ),
            (
                "level",
                r#"{"of":"pc","app":null,"change":"set","percent":"30"}"#,
            ),
            ("media", r#"{"player":null,"key":"seek","seconds":null}"#),
            ("media", r#"{"player":null,"key":"eject","seconds":null}"#),
            (
                "music",
                r#"{"player":null,"what":"song","title":null,"by":null,"then":"play","playlist":null}"#,
            ),
            (
                "music",
                r#"{"player":null,"what":"playing_now","title":null,"by":null,"then":"add","playlist":null}"#,
            ),
            ("open", r#"{"kind":"site","name":"file:///C:/Users"}"#),
            ("open", r#"{"kind":"site","name":"javascript:alert(1)"}"#),
            ("open", r#"{"kind":"site","name":"ms-settings:privacy"}"#),
            (
                "open",
                r#"{"kind":"site","name":"https://user:pass@site.com"}"#,
            ),
            (
                "open",
                r#"{"kind":"site","name":"https://site.com/setup.exe"}"#,
            ),
            ("open", r#"{"kind":"folder","name":"\\\\server\\share"}"#),
            ("open", r#"{"kind":"folder","name":"C:\\Windows"}"#),
            ("open", r#"{"kind":"folder","name":"//server/share"}"#),
            ("power", r#"{"do":"format"}"#),
            ("notes", r#"{"do":"reminder","text":"x","when":null}"#),
            ("undo", r#"{"what":"all"}"#),
            ("look", r#"{"app":"Discord","find":null,"picture":true}"#),
            ("work", &seven),
            ("work", r#"{"view":1,"last":true,"steps":[]}"#),
            (
                "work",
                r#"{"view":1,"last":true,"steps":[{"on":1,"do":"write","text":null,"then":null}]}"#,
            ),
            (
                "work",
                r#"{"view":1,"last":true,"steps":[{"on":1,"do":"click","text":null,"then":null}]}"#,
            ),
            ("finish", r#"{"outcome":"done","say":"Discord is closed"}"#),
            (
                "ask_person",
                r#"{"question":"Which?","answers":["a","b","c","d"]}"#,
            ),
            ("run_command", r#"{"command":"del"}"#),
            ("app", "not json"),
        ] {
            assert!(read(name, arguments, "").is_err(), "{name} {arguments}");
        }
    }

    #[test]
    fn no_tool_can_make_an_act_that_forces() {
        // Every pair of a word for quitting and an extra field a model might try.
        for word in ["quit", "close", "open"] {
            for extra in ["", r#","force":true"#, r#","kill":true"#, r#","hard":1"#] {
                let arguments = format!(r#"{{"do":"{word}","app":"Word"{extra}}}"#);
                if let Ok(Wish::Act(Act::Quit { force, .. })) =
                    read("app", &arguments, "force quit")
                {
                    assert!(!force && extra.is_empty());
                }
            }
        }
    }
}
