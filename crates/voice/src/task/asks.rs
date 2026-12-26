//! The question before an act that the words do not order by themselves.
//!
//! It is written from what a yes will do, and never from how a model put it: a
//! setting by its title and the value it gets, a control by the work on it and
//! the way it turns. The host reads the two texts of a setting with the same
//! `tune::resolve`, so the question and the act are one thing.
//!
//! What comes out of a window, a text or a model stands in quotes, and cannot
//! end them.
use super::{
    app_of,
    frame::{Called, Does, Shown, View},
    tools,
};
use crate::{acts::*, desktop::app_key};
use platform_win::tune::{self, Back, Kind, Setting, Value, Want};

/// A question about one act, the word that says yes to it, and what stands
/// over it where it is too long for the Notch.
pub struct Question {
    pub asks: String,
    pub yes: &'static str,
    pub head: String,
}
/// Where a question is asked.
#[derive(Clone, Copy, Default)]
pub struct Scene<'a> {
    pub view: Option<&'a View>,
    /// The app in front.
    pub front: Option<&'a str>,
    /// What an undo takes back, as far as it is known.
    pub back: &'a [String],
}

pub fn question(act: &Act, shown: &[Shown], scene: Scene) -> Question {
    let (asks, yes) = asked(act, shown, scene);
    let head = match (act, shown) {
        (Act::Work { .. }, [Shown::Text { field, .. }]) => {
            format!("Write into {} in {}:", called(field), window(scene.view))
        }
        // The question stands below it, whole.
        _ => "Confirm this action:".into(),
    };
    Question { asks, yes, head }
}
/// The act as one of its own names it: "Mute Discord".
pub fn named(act: &Act) -> String {
    let asks = asked(act, &[], Scene::default()).0;
    asks.trim_end_matches('?').to_owned()
}

/// Whether two acts are one, however a model writes the name of the app or of
/// the setting. The steps in a window go by their question instead.
pub fn same(a: &Act, b: &Act) -> bool {
    let wish = |a: &Act| match a {
        Act::Setting { name, to } => tune::resolve(name, to).map(|w| w.said()),
        _ => None,
    };
    let key = |a: &Act| app_of(a).map(app_key).unwrap_or_default();
    let bare = |a: &Act| super::with_app(a.clone(), String::new());
    a == b
        || wish(a).is_some_and(|wish_a| wish(b) == Some(wish_a))
        || !key(a).is_empty() && key(a) == key(b) && bare(a) == bare(b)
}

/// Words from outside as they stand in a question. They must not end their own
/// quotes and go on as if Sable had said the rest, and what turns or hides a
/// letter shows another text than the one that is meant.
pub fn plain(words: &str) -> String {
    let words = words.chars().filter(|c| !tools::hidden(*c));
    words
        .map(|c| match c {
            '“' | '”' | '„' | '‟' | '"' => '\'',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_owned()
}
/// A whole text, whatever its length: it is what they say yes to.
fn whole(text: &str) -> String {
    format!("“{}”", plain(text))
}
/// A name on one line.
fn name(name: &str) -> String {
    let words = plain(name);
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// A name out of a window, which can be of any length.
pub fn quoted(words: &str) -> String {
    let mut words = name(words);
    if words.chars().count() > 80 {
        words = words.chars().take(79).chain(['…']).collect()
    }
    format!("“{words}”")
}
/// Only what the window calls it stands in quotes.
fn called(control: &Called) -> String {
    match control {
        Called::Name(name) => quoted(name),
        Called::Number(n) => format!("unnamed control #{n}"),
    }
}
/// The host has put the title into its quotes already, and nothing in it can
/// end them.
fn window(view: Option<&View>) -> String {
    match view {
        None => "the window".into(),
        Some(v) if v.window.is_empty() => name(v.named()),
        Some(v) => v.named().to_owned(),
    }
}
/// A length of time in words: "1 hour 30 minutes".
fn length(seconds: u32) -> String {
    let some = |n: u32, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {one}s")),
    };
    let all = [
        some(seconds / 86_400, "day"),
        some(seconds / 3600 % 24, "hour"),
        some(seconds / 60 % 60, "minute"),
        some(seconds % 60, "second"),
    ];
    let all: Vec<_> = all.into_iter().flatten().collect();
    match all.is_empty() {
        true => "0 seconds".into(),
        false => all.join(" "),
    }
}

fn asked(act: &Act, shown: &[Shown], scene: Scene) -> (String, &'static str) {
    let front = || match scene.front {
        Some(front) => format!("{} (active window)", name(front)),
        None => "the active window".into(),
    };
    let app = app_of(act).map_or_else(front, name);
    // Players and their songs: the one that plays, unless one was named.
    let on = app_of(act).map_or(String::new(), |a| format!(" in {}", name(a)));
    match act {
        Act::Open { .. } => (format!("Open {app}?"), "Open"),
        Act::Close { .. } => (format!("Close {app}?"), "Close"),
        Act::Quit { .. } => (format!("Quit {app}?"), "Quit"),
        Act::Place { to, .. } => match to {
            Place::Minimized => (format!("Minimize {app}?"), "Minimize"),
            Place::Maximized => (format!("Maximize {app}?"), "Maximize"),
            Place::Restored => (format!("Restore the size of {app}?"), "Restore"),
            Place::Left => (format!("Move {app} to the left?"), "Move"),
            Place::Right => (format!("Move {app} to the right?"), "Move"),
            Place::NextScreen => (format!("Move {app} to the next screen?"), "Move"),
            Place::OnTop => (format!("Keep {app} on top?"), "Keep"),
            Place::NotOnTop => (format!("Stop keeping {app} on top?"), "Stop"),
        },
        Act::Level { of, to } => {
            let of = match of {
                Of::Pc => "the volume".to_owned(),
                Of::Player => "music volume".into(),
                Of::App(_) => format!("the volume of {app}"),
                Of::Microphone => "microphone volume".into(),
                Of::Screen => "the brightness".into(),
            };
            match to {
                Level::To(n) => (format!("Set {of} to {n}%?"), "Set"),
                Level::By(n) if *n < 0 => (
                    format!("Turn {of} down by {}%?", n.unsigned_abs()),
                    "Turn down",
                ),
                Level::By(n) => (format!("Turn {of} up by {n}%?"), "Turn up"),
                Level::Of(n) => (format!("Set {of} to {n}% of its current level?"), "Set"),
            }
        }
        Act::Mute { of, on } => {
            let of = match of {
                Of::App(_) => app.as_str(),
                Of::Player => "the music",
                Of::Microphone => "the microphone",
                Of::Pc | Of::Screen => "this PC",
            };
            mutes(of, *on)
        }
        Act::Media { key, .. } => match key {
            Key::Play => (format!("Play the music{on}?"), "Play"),
            Key::Pause => (format!("Pause the music{on}?"), "Pause"),
            Key::Stop => (format!("Stop the music{on}?"), "Stop"),
            Key::Next => (format!("Skip to the next song{on}?"), "Skip"),
            Key::Previous => (format!("Go back to the previous song{on}?"), "Go back"),
            Key::Seek(n) => {
                let (hours, minutes, seconds) = (n / 3600, n / 60 % 60, n % 60);
                let at = match hours {
                    0 => format!("{minutes}:{seconds:02}"),
                    hours => format!("{hours}:{minutes:02}:{seconds:02}"),
                };
                (format!("Jump to {at} in this song{on}?"), "Jump")
            }
            Key::Skip(n) if *n < 0 => (
                format!("Go back {}{on}?", length(n.unsigned_abs())),
                "Go back",
            ),
            Key::Skip(n) => (
                format!("Skip ahead {}{on}?", length(n.unsigned_abs())),
                "Skip",
            ),
            Key::Shuffle(true) => (format!("Turn shuffle on{on}?"), "Turn on"),
            Key::Shuffle(false) => (format!("Turn shuffle off{on}?"), "Turn off"),
            Key::RepeatOff => (format!("Turn repeat off{on}?"), "Turn off"),
            Key::RepeatOne => (format!("Repeat this song{on}?"), "Repeat"),
            Key::RepeatAll => (format!("Repeat all songs{on}?"), "Repeat"),
            Key::Favourite(true) => (format!("Add this song to favorites{on}?"), "Add"),
            Key::Favourite(false) => (format!("Remove this song from favorites{on}?"), "Remove"),
            Key::Now => (format!("Check what’s playing{on}?"), "Check"),
        },
        Act::Music { what, then, .. } => {
            let by = |by: &Option<String>| match by {
                Some(by) => format!(" by {}", name(by)),
                None => String::new(),
            };
            let what = match what {
                Music::This => "this song".into(),
                Music::Song { title, by: b } => format!("{}{}", whole(title), by(b)),
                Music::Album { title, by: b } => format!("the album {}{}", whole(title), by(b)),
                Music::Artist(artist) => format!("music by {}", name(artist)),
                Music::Playlist(list) => format!("the playlist {}", whole(list)),
                Music::Words(words) => format!("music matching {}", whole(words)),
            };
            match then {
                Then::Play => (format!("Play {what}{on}?"), "Play"),
                Then::Show => (format!("Show {what}{on}?"), "Show"),
                Then::AddTo(list) => (format!("Add {what} to {}{on}?", whole(list)), "Add"),
            }
        }
        Act::Setting { name, to } => match tune::resolve(name, to) {
            Some(wish) => setting(wish.setting, &wish.want),
            // No setting is known by that name, or more than one. The host
            // says so, or asks which.
            None => (format!("Set {} to {}?", whole(name), whole(to)), "Set"),
        },
        Act::Page { name } if name == "home" => ("Open Windows Settings?".into(), "Open"),
        Act::Page { name } => page(&whole(name)),
        Act::Sable { words } => (format!("Change this in Sable: {}?", whole(words)), "Change"),
        Act::Power { kind } => power(*kind),
        // Where it leads, and not only what it is called.
        Act::Link { to } => {
            let to = crate::links::named(to).unwrap_or(to.clone());
            (format!("Open {}?", name(&to)), "Open")
        }
        Act::Find { text, .. } => (format!("Search {app} for {}?", whole(text)), "Search"),
        Act::Web { browser, what } => {
            let on = browser
                .as_deref()
                .map_or(String::new(), |b| format!(" in {}", name(b)));
            let site = |to: &str| name(&crate::links::title(to).unwrap_or(to.to_owned()));
            match what {
                Web::Show => (
                    match browser {
                        Some(browser) => format!("Open {}?", name(browser)),
                        None => "Open your browser?".into(),
                    },
                    "Open",
                ),
                Web::Open(to) => {
                    let to = crate::links::named(to).unwrap_or(to.clone());
                    (format!("Open {}{on}?", name(&to)), "Open")
                }
                Web::Search {
                    site: to,
                    text,
                    first,
                } => {
                    let to = to.as_deref().map_or("the web".into(), site);
                    let text = whole(text);
                    match first {
                        true => (
                            format!("Search {to} for {text}{on} and open the first result?"),
                            "Search",
                        ),
                        false => (format!("Search {to} for {text}{on}?"), "Search"),
                    }
                }
                Web::NewTab => (format!("Open a new tab{on}?"), "Open"),
                Web::CloseTab(None) | Web::WhichTab => (format!("Close this tab{on}?"), "Close"),
                Web::CloseTab(Some(tab)) => (format!("Close the tab {}{on}?", whole(tab)), "Close"),
                Web::Tab(tab) => (format!("Switch to the tab {}{on}?", whole(tab)), "Switch"),
                Web::NextTab => (format!("Switch to the next tab{on}?"), "Switch"),
                Web::PreviousTab => (format!("Switch to the previous tab{on}?"), "Switch"),
                Web::Back => (format!("Go back a page{on}?"), "Go back"),
                Web::Forward => (format!("Go forward a page{on}?"), "Go forward"),
                Web::Reload => (format!("Reload the page{on}?"), "Reload"),
            }
        }
        Act::Photos { of } => (format!("Find photos of {}?", whole(of)), "Find"),
        Act::Songs { of } => (format!("Create a playlist of {}?", whole(of)), "Create"),
        Act::Note { text } => (format!("Save this note: {}?", whole(text)), "Save"),
        Act::Remind { text, when } if when.is_empty() => {
            (format!("Save this reminder: {}?", whole(text)), "Save")
        }
        Act::Remind { text, when } => (
            format!("Set a reminder for {} ({})?", whole(text), whole(when)),
            "Set",
        ),
        Act::Alarm { when } => (format!("Set an alarm: {}?", whole(when)), "Set"),
        Act::Timer { length } => (format!("Set a timer: {}?", whole(length)), "Set"),
        Act::StopTimer => ("Stop the timer?".into(), "Stop"),
        Act::Notebook => ("Open Notes & Alerts?".into(), "Open"),
        Act::Undo => {
            // The host takes back all that was changed for one request.
            let asks = match scene.back {
                [] => "Undo everything Sable changed for your last request?".into(),
                back => {
                    let back: Vec<_> = back.iter().map(|b| quoted(b)).collect();
                    format!("Undo this: {}?", back.join(", "))
                }
            };
            (asks, "Undo")
        }
        Act::Cannot { .. } => ("Open the nearest Windows Settings page?".into(), "Open"),
        Act::Look { .. } => (format!("Read {app}’s window?"), "Read"),
        Act::Work { .. } => steps(shown, scene.view),
    }
}

fn mutes(of: &str, on: bool) -> (String, &'static str) {
    match on {
        true => (format!("Mute {of}?"), "Mute"),
        false => (format!("Unmute {of}?"), "Unmute"),
    }
}
fn page(of: &str) -> (String, &'static str) {
    (format!("Open {of} in Windows Settings?"), "Open")
}
fn power(kind: Power) -> (String, &'static str) {
    let (asks, yes) = match kind {
        Power::Lock => ("Lock this PC?", "Lock"),
        Power::ScreenOff => ("Turn the screen off?", "Turn off"),
        Power::Sleep => ("Put this PC to sleep?", "Sleep"),
        Power::Restart => ("Restart this PC?", "Restart"),
        Power::ShutDown => ("Shut down this PC?", "Shut down"),
        Power::SignOut => ("Sign out of Windows?", "Sign out"),
        Power::EmptyBin => ("Empty the Recycle Bin?", "Empty"),
    };
    (asks.into(), yes)
}

/// Whether a wish leaves the setting as it is: it is only read, or its words
/// do not say what it is to be. The host then says so and does no more.
pub fn changes_nothing(name: &str, to: &str) -> bool {
    match tune::resolve(name, to) {
        Some(wish) => match wish.want {
            Want::Read => true,
            // What is done and not set needs no value.
            Want::Unsaid => wish.setting.kind != Kind::Action || !plain(to).is_empty(),
            Want::Be(_) => false,
        },
        None => false,
    }
}
/// What a yes makes of a setting, by the wish the host will read as well.
fn setting(s: &'static Setting, want: &Want) -> (String, &'static str) {
    let title = s.title;
    let to = match want {
        Want::Be(to) => to,
        Want::Unsaid if s.kind == Kind::Action => &Value::Do,
        Want::Unsaid => return (format!("Ask what to set {title} to?"), "Ask"),
        Want::Read => return (format!("Show what {title} is set to?"), "Show"),
    };
    // Sable cannot change these, or leaves them to the person. A headset is
    // connected by another way than the table knows.
    let theirs = s.risk == tune::Risk::Never || !s.changeable();
    if theirs && s.id != "bluetooth_connect" {
        return page(title);
    }
    let unit = match s.kind {
        Kind::Level { unit, .. } => unit,
        _ => "",
    };
    let minutes = |n: u32| length(n.saturating_mul(60));
    match (s.id, to) {
        ("mute", Value::On(on)) => mutes("this PC", *on),
        ("mic_mute", Value::On(on)) => mutes("the microphone", *on),
        ("dark_mode", Value::Pick(0)) => ("Turn on dark mode?".into(), "Turn on"),
        ("dark_mode", Value::Pick(1)) => ("Turn on light mode?".into(), "Turn on"),
        ("shut_down_later", Value::Minutes(0)) => {
            ("Cancel the scheduled shutdown?".into(), "Cancel")
        }
        ("shut_down_later", Value::Minutes(n)) => (
            format!("Shut down this PC in {}?", minutes(*n)),
            "Shut down",
        ),
        ("bluetooth_connect", Value::Name(named)) => match named.strip_prefix("disconnect ") {
            Some(named) => (format!("Disconnect {}?", whole(named)), "Disconnect"),
            None => (format!("Connect {}?", whole(named)), "Connect"),
        },
        (_, Value::On(true)) => (format!("Turn on {title}?"), "Turn on"),
        (_, Value::On(false)) => (format!("Turn off {title}?"), "Turn off"),
        (_, Value::App(app, true)) => (format!("Turn on {title} for {}?", name(app)), "Turn on"),
        (_, Value::App(app, false)) => (format!("Turn off {title} for {}?", name(app)), "Turn off"),
        // Which way that is shows only once the host has read it.
        (_, Value::Flip) => (
            format!("Switch {title} the other way? Sable hasn’t checked its current state."),
            "Switch",
        ),
        (_, Value::Pick(_)) => {
            let wish = tune::Wish {
                setting: s,
                want: want.clone(),
                score: 1.,
                denied: false,
            };
            (format!("Set {title} to {}?", wish.said().1), "Set")
        }
        (_, Value::To(n)) => (format!("Set {title} to {n}{unit}?"), "Set"),
        (_, Value::By(n)) => {
            let by = match s.kind {
                Kind::Minutes { .. } => minutes(n.unsigned_abs()),
                _ => format!("{}{unit}", n.unsigned_abs()),
            };
            match *n < 0 {
                true => (format!("Turn {title} down by {by}?"), "Turn down"),
                false => (format!("Turn {title} up by {by}?"), "Turn up"),
            }
        }
        (_, Value::Minutes(0)) => (format!("Set {title} to never?"), "Set"),
        (_, Value::Minutes(n)) if s.kind == Kind::Awhile => {
            (format!("Turn on {title} for {}?", minutes(*n)), "Turn on")
        }
        (_, Value::Minutes(n)) => (format!("Set {title} to {}?", minutes(*n)), "Set"),
        (_, Value::Name(named)) => (format!("Set {title} to {}?", whole(named)), "Set"),
        (id, Value::Do) => match id {
            "lock" => power(Power::Lock),
            "screen_off" => power(Power::ScreenOff),
            "sleep" => power(Power::Sleep),
            "restart" => power(Power::Restart),
            "shut_down" => power(Power::ShutDown),
            "sign_out" => power(Power::SignOut),
            "recycle_bin" => power(Power::EmptyBin),
            "hibernate" => ("Hibernate this PC?".into(), "Hibernate"),
            "show_desktop" => ("Minimize all windows?".into(), "Minimize"),
            "voice_typing" => ("Start dictation?".into(), "Start"),
            "wallpaper_slideshow" => ("Show the next wallpaper?".into(), "Show"),
            _ if s.back == Back::Opens => (format!("Open {}?", quoted(title)), "Open"),
            // "Clear the DNS cache": the title says what is done.
            _ => (format!("{title}?"), "Do it"),
        },
    }
}

/// The steps in a window, each with its work and the way it turns.
fn steps(shown: &[Shown], view: Option<&View>) -> (String, &'static str) {
    if shown.is_empty() {
        return (format!("Work in {}?", window(view)), "Continue");
    }
    let mut list = String::new();
    let mut unknown = Vec::new();
    for (n, one) in shown.iter().enumerate() {
        let step = match one {
            Shown::Control { name, does } => {
                if *does == Does::Flip {
                    unknown.push(called(name))
                }
                format!("{} {}", verb(*does), called(name))
            }
            Shown::Text { field, text } if text.is_empty() => {
                format!("Write nothing into {}", called(field))
            }
            Shown::Text { field, text } => {
                format!("Write {} into {}", whole(text), called(field))
            }
        };
        if n == 0 {
            list.push_str(&step)
        } else {
            let mut letters = step.chars();
            let first = letters.next().map(|c| c.to_ascii_lowercase());
            list.push_str(", then ");
            list.extend(first);
            list.push_str(letters.as_str())
        }
    }
    let yes = match shown {
        [Shown::Control { does, .. }] => verb(*does),
        all if all.iter().all(|s| matches!(s, Shown::Text { .. })) => "Write",
        _ => "Continue",
    };
    let mut asks = format!("{list} in {}?", window(view));
    if !unknown.is_empty() {
        let names = unknown.join(", ");
        asks.push_str(&format!(" Sable can’t see whether {names} is on."))
    }
    (asks, yes)
}
fn verb(does: Does) -> &'static str {
    match does {
        Does::Turn(true) => "Turn on",
        Does::Turn(false) => "Turn off",
        Does::Flip | Does::Press => "Press",
        Does::Choose => "Choose",
        Does::Open => "Open",
        Does::Show => "Show",
    }
}

#[cfg(test)]
mod tests;
