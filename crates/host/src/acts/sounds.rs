//! What Ask does to sound and to players. Each outcome is told from what
//! Windows or the player said afterwards.
use super::{
    already, done, not, players, unseen,
    work::{theirs, to_page, told, Here, Not, Way, Worked},
    OFF,
};
use crate::media::asks::{Answer, Back, Playing, State, Which};
use platform_win::{
    hardware::MediaKey,
    sound::{AppId, Change, Flow, Headset, Moved, Source, Want, Why},
    tune::{self, Setting, Value},
};
use std::time::Duration;
use voice::{
    acts::{Key, Level, Of, Outcome},
    apps::Among,
    task::asks::quoted,
};

/// How long the sound of something no player answers for may take to follow
/// a media key.
const KEY: Duration = Duration::from_millis(1500);
/// How long headphones may take from their connection to be an output.
const OUTPUT: Duration = Duration::from_secs(3);
const LOOK: Duration = Duration::from_millis(100);

/// One source of sound, and what to call its level and itself.
struct Heard {
    source: Source,
    level: String,
    noun: String,
    app: Option<String>,
}
fn plain(source: Source) -> Heard {
    let (level, noun) = match source {
        Source::Microphone => ("The microphone", "The microphone"),
        _ => ("The volume", "The sound"),
    };
    Heard {
        source,
        level: level.into(),
        noun: noun.into(),
        app: None,
    }
}
fn of_app(id: AppId, name: String) -> Heard {
    Heard {
        source: Source::App(id),
        level: format!("{name} volume"),
        noun: name.clone(),
        app: Some(name),
    }
}
fn source(here: &Here, of: &Of) -> Result<Heard, Not> {
    Ok(match of {
        Of::Microphone => plain(Source::Microphone),
        Of::App(said) => {
            let (name, app) = here.app(said, Among::Running)?;
            of_app(AppId::of(app), name)
        }
        // The music is whatever plays, by the app behind it.
        Of::Player => match here.pc.player(&Which::Any, Key::Now, &here.stop) {
            Answer::Already(now) => {
                let id = AppId::of_player(&now.player, here.known().entries());
                let name = id.name.clone();
                of_app(id, name)
            }
            Answer::Stopped => return Err(Outcome::Stopped.into()),
            // Something plays that shows Windows no player, or nothing does.
            _ => plain(Source::Pc),
        },
        Of::Pc | Of::Screen => plain(Source::Pc),
    })
}
fn why(heard: &Heard, why: Why) -> Worked {
    match why {
        Why::Off => not(OFF),
        Why::Silent => not(&format!(
            "Start playing audio in {} and try again",
            heard.noun
        )),
        Why::NoDevice => not(match heard.source {
            Source::Microphone => "No microphone found",
            _ => "No speakers or headphones found",
        }),
        Why::Refused => refused("sound"),
        Why::Unseen(change) => unseen(format!(
            "Asked Windows, and {} is at {}%",
            small(&heard.level),
            change.percent()
        )),
        Why::Late => unseen("Windows didn’t respond in time".into()),
        Why::Stopped => Outcome::Stopped,
    }
    .into()
}
/// Windows or a driver said no, and its own page is the way left.
fn refused(page: &str) -> Outcome {
    Outcome::Not {
        says: "Windows didn’t apply the change".into(),
        offer: Some(to_page(page)),
    }
}
/// "The volume" inside a sentence.
fn small(name: &str) -> String {
    match name.strip_prefix("The ") {
        Some(rest) => format!("the {rest}"),
        None => name.into(),
    }
}
fn set(here: &Here, heard: Heard, want: Want) -> Worked {
    let change = match here.pc.sound(&heard.source, want) {
        Ok(change) => change,
        Err(no) => {
            // It is something else than before, if not what was asked.
            let moved = match &no {
                Why::Unseen(change) if !change.nothing() => Some(change.clone()),
                _ => None,
            };
            let mut worked = why(&heard, no);
            worked.back = moved.map(|change| Way::Sound(heard.source, change));
            worked.app = heard.app;
            return worked;
        }
    };
    let (level, n) = (&heard.level, change.percent());
    let same = change.nothing();
    let says = match want {
        Want::Mute(true) if same => format!("{} is already muted", heard.noun),
        Want::Mute(true) => format!("{} is muted", heard.noun),
        Want::Mute(false) if same => format!("{level} is already on at {n}%"),
        Want::Mute(false) => format!("{level} is back on at {n}%"),
        _ if change.muted() => format!("{level} is now {n}%, still muted"),
        _ if same => format!("{level} is already at {n}%"),
        _ => format!("{level} is now {n}%"),
    };
    let mut worked: Worked = match same {
        true => already(&says).into(),
        false => Worked::from(done(says)).with(Some(Way::Sound(heard.source, change))),
    };
    worked.app = heard.app;
    worked
}
pub fn level(here: &Here, of: &Of, to: Level) -> Result<Worked, Not> {
    if *of == Of::Screen {
        return Ok(brightness(here, to));
    }
    let want = match to {
        Level::To(n) => Want::To(n.min(100)),
        Level::By(n) => Want::By(n),
        Level::Of(n) => Want::Of(n),
    };
    Ok(set(here, source(here, of)?, want))
}
pub fn mute(here: &Here, of: &Of, on: bool) -> Result<Worked, Not> {
    if *of == Of::Screen {
        return Ok(not("A screen has no sound to mute").into());
    }
    Ok(set(here, source(here, of)?, Want::Mute(on)))
}
fn brightness(here: &Here, to: Level) -> Worked {
    let Some(s) = tune::setting("brightness_panel") else {
        return refused("display").into();
    };
    let to = match to {
        Level::To(n) => Value::To(n.min(100).into()),
        Level::By(n) => Value::By(n.into()),
        // A part of what it is now, so that has to be known.
        Level::Of(n) => {
            let now = here.pc.setting(s);
            let tune::Outcome::Read { says } = &now else {
                return told(s, &Value::Do, now);
            };
            let digits: String = says.chars().filter(char::is_ascii_digit).collect();
            let Some(now) = digits.parse::<i32>().ok().filter(|n| *n <= 100) else {
                return refused("display").into();
            };
            Value::To((now * i32::from(n) / 100).clamp(0, 100))
        }
    };
    told(s, &to, here.pc.change(s, &to, false, &here.stop))
}

// ---- The rows of the settings that are about sound ----

/// A sound row of the table of settings. Those without a door get their page.
pub fn row(here: &Here, s: &'static Setting, to: &Value) -> Result<Worked, Not> {
    let of = match s.id {
        "mic_volume" | "mic_mute" => Of::Microphone,
        _ => Of::Pc,
    };
    match (s.id, to) {
        ("volume" | "mic_volume", Value::To(n)) => {
            level(here, &of, Level::To((*n).clamp(0, 100) as u8))
        }
        ("volume" | "mic_volume", Value::By(n)) => {
            level(here, &of, Level::By((*n).clamp(-100, 100) as i8))
        }
        ("mute" | "mic_mute", Value::On(on)) => mute(here, &of, *on),
        ("mute" | "mic_mute", Value::Flip) => {
            let heard = source(here, &of)?;
            match here.pc.heard(&heard.source) {
                Ok(now) => {
                    let on = !now.iter().all(|h| h.muted);
                    Ok(set(here, heard, Want::Mute(on)))
                }
                Err(no) => Ok(why(&heard, no)),
            }
        }
        ("sound_output", Value::Name(name)) => device(here, s, Flow::Output, name),
        ("sound_input", Value::Name(name)) => device(here, s, Flow::Input, name),
        _ => Ok(no_door(s)),
    }
}
fn no_door(s: &Setting) -> Worked {
    Outcome::Not {
        says: format!("Sable can’t change {} yet", s.title),
        offer: Some(to_page(s.title)),
    }
    .into()
}
/// What one of those rows is now.
pub fn is(here: &Here, s: &'static Setting) -> Result<Worked, Not> {
    let of = match s.id {
        "mic_volume" | "mic_mute" => Of::Microphone,
        "volume" | "mute" => Of::Pc,
        "sound_output" | "sound_input" => {
            let flow = flow(s);
            let all = here.pc.devices(flow);
            return Ok(match all.iter().find(|d| d.default) {
                Some(d) if flow == Flow::Output => read(format!("Sound goes to {}", d.name)),
                Some(d) => read(format!("The microphone is {}", d.name)),
                None => not("No matching audio device is connected").into(),
            });
        }
        _ => return Ok(no_door(s)),
    };
    let heard = source(here, &of)?;
    Ok(match here.pc.heard(&heard.source) {
        Ok(now) => {
            let n = now.iter().map(|h| h.percent()).max().unwrap_or(0);
            let muted = now.iter().all(|h| h.muted);
            let muted = if muted { ", muted" } else { "" };
            read(format!("{} is at {n}%{muted}", heard.level))
        }
        Err(no) => why(&heard, no),
    })
}
fn read(text: String) -> Worked {
    Outcome::Read { text }.into()
}

// ---- Devices ----

fn flow(s: &Setting) -> Flow {
    match s.id {
        "sound_input" => Flow::Input,
        _ => Flow::Output,
    }
}
/// The names that what was said can mean. A whole name goes first, then every
/// word of it, then the kind of thing it is.
fn fits(names: &[&str], said: &str) -> Vec<usize> {
    let low = |s: &str| s.to_lowercase();
    let is = |test: &dyn Fn(&str) -> bool| -> Vec<usize> {
        let mut all = vec![];
        for (i, name) in names.iter().enumerate() {
            if test(&low(name)) {
                all.push(i)
            }
        }
        all
    };
    let said = low(said);
    let whole = is(&|name| name == said);
    if whole.len() == 1 {
        return whole;
    }
    let words: Vec<&str> = said
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !matches!(*w, "" | "my" | "the" | "a" | "to"))
        .collect();
    if words.is_empty() {
        return vec![];
    }
    let every = is(&|name| words.iter().all(|w| name.contains(w)));
    if !every.is_empty() {
        return every;
    }
    const KINDS: [&[&str]; 2] = [
        &[
            "headphone",
            "headset",
            "earphone",
            "earbud",
            "airpod",
            "buds",
        ],
        &["speaker"],
    ];
    let [word] = words.as_slice() else {
        return vec![];
    };
    let kind = KINDS
        .iter()
        .find(|kind| kind.iter().any(|k| word.contains(k)));
    kind.map_or(vec![], |kind| {
        is(&|name| kind.iter().any(|k| name.contains(k)))
    })
}
/// Whether the word names headphones of any make, and no one of them.
fn any_headphones(said: &str) -> bool {
    let said = said.to_lowercase();
    ["headphones", "headset", "earphones", "earbuds"]
        .iter()
        .any(|w| said.trim_start_matches("my ") == *w)
}
fn which(s: &'static Setting, names: &[&str], fit: &[usize]) -> Worked {
    Worked {
        values: Some((s, Value::Name(String::new()))),
        ..Outcome::Which {
            asks: "Which device?".into(),
            answers: fit.iter().map(|i| names[*i].to_owned()).collect(),
        }
        .into()
    }
}
/// The devices there are, where none was named.
pub fn choose(here: &Here, s: &'static Setting) -> Result<Worked, Not> {
    if !matches!(s.id, "sound_output" | "sound_input") {
        return Ok(no_door(s));
    }
    let all = here.pc.devices(flow(s));
    let names: Vec<_> = all.iter().map(|d| d.name.as_str()).collect();
    Ok(match names.as_slice() {
        [] => not("No audio device is available").into(),
        [one] => already(&format!("{one} is the only available device")).into(),
        _ => which(s, &names, &(0..names.len()).collect::<Vec<_>>()),
    })
}
fn device(here: &Here, s: &'static Setting, flow: Flow, said: &str) -> Result<Worked, Not> {
    let all = here.pc.devices(flow);
    let names: Vec<_> = all.iter().map(|d| d.name.as_str()).collect();
    match fits(&names, said).as_slice() {
        [one] => Ok(use_device(
            here,
            flow,
            &all[*one].id,
            &all[*one].name,
            vec![],
        )),
        [] => {
            // Headphones that are paired and off, or with another device.
            let sets: Vec<_> = here
                .pc
                .headsets()
                .into_iter()
                .filter(|h| !h.connected)
                .collect();
            let Some(set) = one_of(&sets, said) else {
                return Ok(Outcome::Not {
                    says: format!("Couldn’t find a device named {said}"),
                    offer: Some(to_page(s.title)),
                }
                .into());
            };
            match here.pc.connect(&set.id, true, &here.stop) {
                Ok(_) => {}
                Err(no) => return Ok(not_connected(set, no)),
            }
            let connected = vec![Way::Headset(set.clone())];
            let now = std::cell::RefCell::new(None);
            let came = here.until(OUTPUT, LOOK, || {
                let mut all = here.pc.devices(flow).into_iter();
                *now.borrow_mut() = all.find(|d| d.name.contains(&set.name));
                now.borrow().is_some()
            });
            if let Err(mut no) = came {
                no.back = Some(Way::All(connected));
                return Err(no);
            }
            Ok(match now.into_inner() {
                Some(d) => use_device(here, flow, &d.id, &set.name, connected),
                None => Worked::from(unseen(format!(
                    "{} is connected, but Windows doesn’t list it yet",
                    set.name
                )))
                .with(connected.into_iter().next()),
            })
        }
        many => Ok(which(s, &names, many)),
    }
}
/// `before` is what already had to be done for it, to be taken back as well.
fn use_device(here: &Here, flow: Flow, id: &str, name: &str, before: Vec<Way>) -> Worked {
    let says = match flow {
        Flow::Output => format!("Sound goes to {name}"),
        Flow::Input => format!("The microphone is {name}"),
    };
    match here.pc.use_device(flow, id) {
        Ok(moved) if moved.nothing() && before.is_empty() => {
            already(&format!("{says} already")).into()
        }
        Ok(moved) => {
            let mut all = vec![Way::Device(moved)];
            all.extend(before);
            Worked::from(done(says)).with(Some(Way::All(all)))
        }
        Err(no) => why(
            &plain(match flow {
                Flow::Output => Source::Pc,
                Flow::Input => Source::Microphone,
            }),
            no,
        )
        .with((!before.is_empty()).then_some(Way::All(before))),
    }
}
fn one_of<'a>(sets: &'a [Headset], said: &str) -> Option<&'a Headset> {
    let names: Vec<_> = sets.iter().map(|h| h.name.as_str()).collect();
    match (fits(&names, said).as_slice(), sets) {
        ([one], _) => Some(&sets[*one]),
        // Whoever has one pair calls it "my headphones", whatever its name.
        ([], [one]) if any_headphones(said) => Some(one),
        _ => None,
    }
}
fn not_connected(set: &Headset, no: Why) -> Worked {
    let bluetooth = Some(to_page("bluetooth"));
    match no {
        Why::Off => not(OFF),
        Why::Stopped => Outcome::Stopped,
        Why::Late => Outcome::Not {
            says: format!(
                "{} isn’t responding. It may be off or out of range",
                set.name
            ),
            offer: bluetooth,
        },
        _ => Outcome::Not {
            says: format!("Windows couldn’t connect to {}", set.name),
            offer: bluetooth,
        },
    }
    .into()
}
/// "Connect my AirPods", and "disconnect" before the name lets them go.
pub fn connect(here: &Here, s: &'static Setting, said: &str) -> Result<Worked, Not> {
    let (on, said) = match said.strip_prefix("disconnect ") {
        Some(rest) => (false, rest),
        None => (true, said),
    };
    let sets = here.pc.headsets();
    let names: Vec<_> = sets.iter().map(|h| h.name.as_str()).collect();
    let Some(set) = one_of(&sets, said) else {
        let mut fit = fits(&names, said);
        if fit.is_empty() && any_headphones(said) {
            fit = (0..sets.len()).collect()
        }
        if fit.len() > 1 {
            let mut asks = which(s, &names, &fit);
            if !on {
                asks.values = Some((s, Value::Name("disconnect ".into())))
            }
            return Ok(asks);
        }
        return Ok(Outcome::Not {
            says: format!("Couldn’t find a paired audio device named {said}"),
            offer: Some(to_page("bluetooth")),
        }
        .into());
    };
    let word = if on { "connected" } else { "disconnected" };
    Ok(match here.pc.connect(&set.id, on, &here.stop) {
        Ok(true) => {
            let back = Way::Headset(set.clone());
            Worked::from(done(format!("{} is {word}", set.name))).with(Some(back))
        }
        Ok(false) => already(&format!("{} is already {word}", set.name)).into(),
        Err(no) => not_connected(set, no),
    })
}

// ---- Players ----

pub fn media(here: &Here, player: Option<&str>, key: Key) -> Result<Worked, Not> {
    let mut named = None;
    let which = match player {
        Some(said) => {
            let (name, app) = here.app(said, Among::Running)?;
            named = Some(name);
            Which::Named(AppId::of(app))
        }
        None => Which::Any,
    };
    let answer = here.pc.player(&which, key, &here.stop);
    if answer == Answer::NoPlayer && named.is_none() {
        return by_key(here, key);
    }
    // The key would start the player that rests, so what sounds is left to
    // whoever plays it.
    let rests = matches!(&answer, Answer::Already(now) if now.state != State::Playing);
    if named.is_none() && matches!(key, Key::Pause | Key::Stop) && rests && here.pc.sounds() {
        let says = "The media player is already paused. Another app is playing sound";
        return Ok(already(says).into());
    }
    let app = named.or_else(|| app_behind(here, &answer));
    // What it does not let Windows do, its own window may still have.
    let there = match (&answer, &app) {
        (Answer::NotOffered(now), Some(app)) => players::in_window(here, app, Some(now), key),
        (Answer::NoPlayer, Some(app)) if key == Key::Play => players::begins(here, app),
        (Answer::NoPlayer, Some(app)) => players::in_window(here, app, None, key),
        _ => None,
    };
    let mut worked = there.unwrap_or_else(|| told_by(key, answer, app.as_deref()));
    worked.app = app;
    Ok(worked)
}
fn app_behind(here: &Here, answer: &Answer) -> Option<String> {
    let now = match answer {
        Answer::Done { now, .. }
        | Answer::Already(now)
        | Answer::NotOffered(now)
        | Answer::Unsure(now) => now,
        _ => return None,
    };
    let name = AppId::of_player(&now.player, &here.apps).name;
    (!name.is_empty()).then_some(name)
}
fn told_by(key: Key, answer: Answer, app: Option<&str>) -> Worked {
    let who = app.unwrap_or("The player");
    match answer {
        Answer::Done { now, back } => {
            Worked::from(done(shows(key, &now))).with(back.map(Way::Player))
        }
        Answer::Already(now) if key == Key::Now => read(playing(&now, app)),
        Answer::Already(now) => already(&match (key, now.state) {
            (Key::Pause | Key::Stop, _) => "Nothing is playing".to_owned(),
            (Key::Play, _) => format!("{who} is already playing"),
            _ => format!("{} already", shows(key, &now)),
        })
        .into(),
        Answer::NotOffered(_) => not(&format!("{who} doesn’t support that control")).into(),
        Answer::Unsure(_) => unseen(format!("Asked {who}, but nothing changed yet")).into(),
        Answer::NoPlayer => not(&format!("{who} has nothing to play")).into(),
        Answer::Off => not(OFF).into(),
        Answer::Stopped => Outcome::Stopped.into(),
    }
}
/// What a player shows after it was asked.
pub fn shows(key: Key, now: &Playing) -> String {
    let (title, by) = (players::bare(&now.title), players::bare(&now.artist));
    let song = match (title.is_empty(), by.is_empty()) {
        (true, _) => None,
        (_, true) => Some(title),
        _ => Some(format!("{title} by {by}")),
    };
    let on = |on: bool| if on { "on" } else { "off" };
    match key {
        Key::Pause => "Paused".into(),
        Key::Stop => "Stopped".into(),
        Key::Seek(_) | Key::Skip(_) => {
            let at = now.position.unwrap_or(0.) as u32;
            format!("Now at {}:{:02}", at / 60, at % 60)
        }
        Key::Shuffle(is) => format!("Shuffle is {}", on(is)),
        Key::RepeatOff => "Repeat is off".into(),
        Key::RepeatOne => "This song repeats".into(),
        Key::RepeatAll => "Repeat is on".into(),
        Key::Play | Key::Next | Key::Previous | Key::Favourite(_) | Key::Now => {
            song.map_or("Playing".into(), |song| format!("Playing {song}"))
        }
    }
}
fn playing(now: &Playing, app: Option<&str>) -> String {
    if now.title.is_empty() {
        return "Nothing is playing".into();
    }
    let by = match now.artist.is_empty() {
        true => String::new(),
        false => format!(" by {}", players::bare(&now.artist)),
    };
    let from = app.map_or(String::new(), |app| format!(", in {app}"));
    let state = match now.state {
        State::Playing => "",
        _ => " It’s paused.",
    };
    format!("{}{by}{from}.{state}", quoted(&now.title))
}
/// Something can be heard that shows Windows no player, like a game or an old
/// player. The keys of a keyboard may still reach it.
fn by_key(here: &Here, key: Key) -> Result<Worked, Not> {
    let sounds = here.pc.sounds();
    let (press, until) = match key {
        Key::Pause | Key::Stop if sounds => (MediaKey::PlayPause, Some(false)),
        Key::Next if sounds => (MediaKey::Next, None),
        Key::Previous if sounds => (MediaKey::Prev, None),
        Key::Play if sounds => return Ok(already("Something is already playing").into()),
        Key::Now => return Ok(read("Nothing is playing".into())),
        // With no player there is nothing that the key could start, and no
        // telling what else it would.
        _ => return Ok(not("Nothing is playing").into()),
    };
    if !here.pc.media_key(press) {
        return Ok(not("Windows didn’t accept the media key").into());
    }
    let asked = || {
        let says = "Pressed the media key. This player doesn’t report what’s playing";
        unseen(says.into())
    };
    let Some(silent) = until else {
        return Ok(asked().into());
    };
    Ok(
        match here.until(KEY, LOOK, || here.pc.sounds() == silent)? {
            true => done("Paused".into()),
            false => asked(),
        }
        .into(),
    )
}

// ---- The way back ----

pub fn sound_back(here: &Here, source: &Source, change: &Change) -> Worked {
    let heard = match source {
        Source::App(id) => of_app(id.clone(), id.name.clone()),
        other => plain(other.clone()),
    };
    let now = match here.pc.heard(source) {
        Ok(now) => now,
        Err(no) => return why(&heard, no),
    };
    // Windows and some devices round a level a little.
    let moved = change.after.iter().any(|made| {
        let same =
            |h: &&platform_win::sound::Heard| h.device == made.device && h.session == made.session;
        let now = now.iter().find(same);
        now.is_some_and(|h| h.muted != made.muted || (h.level - made.level).abs() > 0.035)
    });
    if moved {
        return theirs(&heard.level);
    }
    match here.pc.sound_back(change) {
        Ok(back) if back.muted() => done(format!("{} is muted again", heard.noun)).into(),
        Ok(back) => done(format!("{} is back to {}%", heard.level, back.percent())).into(),
        Err(no) => {
            // From where it is now, for another try.
            let rest = match &no {
                Why::Unseen(now) => Some(Change {
                    before: change.before.clone(),
                    after: now.after.clone(),
                }),
                _ => None,
            };
            Worked {
                rest: rest.map(|change| Way::Sound(source.clone(), change)),
                ..why(&heard, no)
            }
        }
    }
}
pub fn device_back(here: &Here, moved: &Moved) -> Worked {
    if here.pc.roles(moved.flow) != moved.after {
        return theirs("The sound device");
    }
    match here.pc.device_back(moved) {
        Ok(_) => {
            let all = here.pc.devices(moved.flow);
            let name = all.iter().find(|d| d.default).map(|d| d.name.as_str());
            let name = name.unwrap_or("the previous device");
            done(match moved.flow {
                Flow::Output => format!("Sound goes to {name} again"),
                Flow::Input => format!("The microphone is {name} again"),
            })
            .into()
        }
        Err(no) => why(&plain(Source::Pc), no),
    }
}
/// `set` holds how it was before.
pub fn let_go(here: &Here, set: &Headset) -> Worked {
    let now = here.pc.headsets();
    match now.iter().find(|h| h.id == set.id) {
        Some(now) if now.connected != set.connected => {}
        _ => return theirs(&set.name),
    }
    let word = match set.connected {
        true => "connected",
        false => "disconnected",
    };
    match here.pc.connect(&set.id, set.connected, &here.stop) {
        Ok(_) => done(format!("{} is {word} again", set.name)).into(),
        Err(no) => not_connected(set, no),
    }
}
pub fn player_back(here: &Here, back: &Back) -> Worked {
    let which = Which::This(back.player.clone());
    if let Some(title) = &back.title {
        let now = here.pc.player(&which, Key::Now, &here.stop);
        if matches!(&now, Answer::Already(now) if now.title != *title) {
            return theirs("The song");
        }
    }
    let answer = here.pc.player(&which, back.key, &here.stop);
    // Sent twice, "previous" goes two songs back.
    let over = matches!(answer, Answer::Unsure(_) | Answer::NotOffered(_));
    let app = app_behind(here, &answer);
    Worked {
        over,
        ..told_by(back.key, answer, app.as_deref()).outcome.into()
    }
}
