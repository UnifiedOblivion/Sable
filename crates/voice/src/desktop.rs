//! Local commands come only from a fresh Ask transcript. Never parse a model
//! reply, screen text, clipboard, follow-up or image prompt as a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Settings(crate::spoken_settings::Change),
    Open(String),
    Close(String),
    Quit(String),
    /// Ended even if work is lost. Only the word "force" asks for it, and
    /// the host asks the person before it.
    ForceQuit(String),
    Minimize(String),
    Find(String, String),
    /// The sound of one app: a level, or a step from where it is.
    Volume(String, i32, bool),
    Mute(String, bool),
    /// The sound of the PC itself.
    PcVolume(i32, bool),
    PcMute(bool),
    Media(Media),
    Photo(String),
    Playlist(String),
    Note(String),
    Reminder(String, String),
    Alarm(String),
    Timer(String),
    StopTimer,
    Notebook,
}
/// What can be asked of whatever plays now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Play,
    Pause,
    Next,
    Previous,
}
pub fn app_key(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    match s.as_str() {
        "vscode" | "visualstudiocode" => "code".into(),
        "microsoftedge" | "edge" => "msedge".into(),
        "googlechrome" | "chrome" => "chrome".into(),
        "firefoxbrowser" | "mozillafirefox" | "firefox" => "firefox".into(),
        "microsoftword" | "word" => "winword".into(),
        "microsoftexcel" | "excel" => "excel".into(),
        "microsoftpowerpoint" | "powerpoint" => "powerpnt".into(),
        "microsoftoutlook" | "outlook" | "olk" => "outlook".into(),
        "microsoftteams" | "teams" | "msteams" => "msteams".into(),
        "windowsterminal" | "terminal" | "wt" => "windowsterminal".into(),
        "obsstudio" | "obs" | "obs64" | "obs32" => "obs64".into(),
        "t3code" | "t3codenightly" => "t3code".into(),
        "fileexplorer" => "explorer".into(),
        "taskmanager" => "taskmgr".into(),
        _ => s,
    }
}
pub fn current_window(name: &str) -> bool {
    matches!(
        app_key(name).as_str(),
        "this"
            | "thiswindow"
            | "thewindow"
            | "currentwindow"
            | "thecurrentwindow"
            | "activewindow"
            | "thisapp"
            | "theapp"
            | "currentapp"
            | "thecurrentapp"
            | "activeapp"
            | "thisapplication"
            | "thisprogram"
    )
}
/// Strip natural PC/whole-app qualifiers from a spoken app target, returning
/// `(cleaned_name, whole_app_modifier, had_app_qualifier)`. Rejects paths,
/// quotes, command-line flags and empty names.
fn strip_app_target(raw: &str) -> Option<(String, bool, bool)> {
    let mut s = raw.trim().trim_end_matches(['.', '?', '!']).trim();
    if s.is_empty()
        || s.len() > 160
        || s.contains(['\\', '/', '"', '\'', ';', '\n', '\r'])
        || s.contains("..")
        || s.starts_with('-')
    {
        return None;
    }
    let mut whole = false;
    let mut qualified = false;
    let lower_init = s.to_ascii_lowercase();
    if let Some(rest) = lower_init.strip_prefix("all ") {
        if !rest.is_empty() {
            s = s[4..].trim_start();
            whole = true;
        }
    }
    for _ in 0..5 {
        let lower = s.to_ascii_lowercase();
        let whole_suffix = [
            " all the way",
            " entirely",
            " completely",
            " fully",
            " altogether",
            " for good",
            " from the tray",
            " from system tray",
            " from the system tray",
            " in the background",
            " windows",
        ]
        .iter()
        .find(|p| lower.ends_with(**p));
        if let Some(suf) = whole_suffix {
            s = s[..s.len() - suf.len()].trim_end_matches([',', ' ']);
            whole = true;
            qualified = true;
            continue;
        }
        let loc_suffix = [
            " on my pc",
            " on my computer",
            " on this pc",
            " on this computer",
            " on windows",
            " on my system",
            " right now",
            " now",
            " for me",
            " please",
            " thanks",
            " thank you",
            " application",
            " program",
            " process",
            " app",
        ]
        .iter()
        .find(|p| lower.ends_with(**p));
        if let Some(suf) = loc_suffix {
            let trimmed = s[..s.len() - suf.len()].trim_end_matches([',', ' ']);
            // Keep "this app" / "the app" / "current app" intact for current_window().
            if *suf == " app"
                && matches!(
                    trimmed.to_ascii_lowercase().as_str(),
                    "this" | "the" | "current" | "the current" | "active"
                )
            {
                break;
            }
            s = trimmed;
            qualified = true;
            continue;
        }
        break;
    }
    if !current_window(s) {
        let lower = s.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("the ") {
            if !rest.is_empty() {
                s = s[4..].trim_start();
            }
        }
    }
    let s = s.trim();
    if s.is_empty()
        || s.contains(" --")
        || matches!(
            app_key(s).as_str(),
            "pc" | "mypc"
                | "thispc"
                | "computer"
                | "mycomputer"
                | "thiscomputer"
                | "windows"
                | "system"
                | "mysystem"
                | "everything"
                | "allapps"
        )
    {
        return None;
    }
    Some((s.to_owned(), whole, qualified))
}
/// Strip a prefix case-insensitively.
fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> &'a str {
    let lower = s.to_ascii_lowercase();
    if lower.starts_with(prefix) {
        &s[prefix.len()..]
    } else {
        s
    }
}
impl Command {
    // An ordinary question like "Find the capital of France in Europe"
    // has the same syntax as Find, and "Turn down his offer politely" that
    // of a volume. Require an actual local app for these.
    pub fn targets_installed_app(&self, known: &std::collections::HashSet<String>) -> bool {
        let name = match self {
            Self::Find(name, _)
            | Self::Close(name)
            | Self::Quit(name)
            | Self::ForceQuit(name)
            | Self::Minimize(name)
                if current_window(name) =>
            {
                return true
            }
            Self::Find(name, _)
            | Self::Close(name)
            | Self::Quit(name)
            | Self::ForceQuit(name)
            | Self::Minimize(name)
            | Self::Volume(name, ..)
            | Self::Mute(name, _)
            | Self::Open(name) => name,
            _ => return true,
        };
        let key = app_key(name);
        !key.is_empty() && known.contains(&key)
    }
    /// True when the spoken phrase unambiguously asked to quit a PC app
    /// (with explicit whole-app or PC phrasing) so an unrecognized app gets a
    /// local explanation instead of falling through to a chat model saying it
    /// cannot control the PC.
    pub fn explicit_local_quit(&self, raw: &str) -> bool {
        if !matches!(self, Self::Quit(_) | Self::ForceQuit(_)) {
            return false;
        }
        let lower = raw.to_ascii_lowercase();
        [
            "force quit",
            "force close",
            "entirely",
            "completely",
            "fully",
            "on my pc",
            "on my computer",
            "on this pc",
            " app",
            " application",
            " program",
            " process",
        ]
        .iter()
        .any(|m| lower.contains(m))
    }
}
fn split(s: &str, separator: &str) -> Option<(String, String)> {
    let index = s.to_ascii_lowercase().rfind(separator)?;
    let (a, b) = (&s[..index], &s[index + separator.len()..]);
    (!a.trim().is_empty() && !b.trim().is_empty()).then(|| (a.trim().into(), b.trim().into()))
}
/// Take the everyday words off the end of a request that has no text of its
/// own to keep.
pub(crate) fn without_manners(mut s: &str) -> &str {
    loop {
        let lower = s.to_ascii_lowercase();
        let Some(words) = [
            " please",
            " for me",
            " right now",
            " now",
            " thanks",
            " thank you",
            " on my pc",
            " on my computer",
            " on this pc",
            " on this computer",
        ]
        .iter()
        .find(|p| lower.ends_with(**p)) else {
            return s;
        };
        s = s[..s.len() - words.len()].trim_end_matches([',', '.', ' ']);
    }
}
/// A level from 0 to 100, in figures or in words.
fn percent(s: &str) -> Option<i32> {
    let lower = s.trim().to_ascii_lowercase();
    let mut said = lower.as_str();
    for unit in [" volume", "%", " percent", " per cent"] {
        said = said.strip_suffix(unit).unwrap_or(said).trim_end();
    }
    if let Ok(n) = said.parse::<i32>() {
        return (0..=100).contains(&n).then_some(n);
    }
    const SMALL: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let small = |w: &str| SMALL.iter().position(|n| *n == w).map(|n| n as i32);
    match said {
        "half" => return Some(50),
        "max" | "maximum" | "full" | "hundred" | "a hundred" | "one hundred" => return Some(100),
        _ => {}
    }
    let (first, second) = said
        .split_once([' ', '-'])
        .map_or((said, None), |(a, b)| (a, Some(b)));
    let tens = TENS.iter().position(|n| *n == first);
    match (tens, second) {
        (Some(t), None) => Some((t as i32 + 2) * 10),
        (Some(t), Some(unit)) => small(unit)
            .filter(|n| (1..10).contains(n))
            .map(|n| (t as i32 + 2) * 10 + n),
        (None, None) => small(first),
        (None, Some(_)) => None,
    }
}
/// Whose sound a request means.
enum Of {
    Pc,
    App(String),
}
/// Read "the volume", "Spotify", "Spotify's volume" or "the sound in Slack".
/// The second value tells whether the words speak of sound at all.
fn sound_of(what: &str) -> Option<(Of, bool)> {
    fn owner(name: &str) -> Option<Of> {
        let name = strip_prefix_ci(name.trim(), "the ")
            .trim_end_matches("'s")
            .trim_end_matches("’s")
            .trim();
        let lower = name.to_ascii_lowercase();
        if matches!(
            lower.strip_prefix("my ").unwrap_or(&lower),
            "pc" | "computer" | "laptop" | "system" | "windows" | "master" | "main" | "everything"
        ) {
            return Some(Of::Pc);
        }
        strip_app_target(name).map(|(name, ..)| Of::App(name))
    }
    let what = strip_prefix_ci(what.trim(), "the ").trim();
    let lower = what.to_ascii_lowercase();
    match lower.as_str() {
        "" => return None,
        "volume" | "sound" | "audio" | "music" => return Some((Of::Pc, true)),
        // Alone it can only be what is heard: nothing else was named.
        "it" => return Some((Of::Pc, false)),
        _ => {}
    }
    for noun in ["volume", "sound", "audio"] {
        if let Some(rest) = lower.strip_prefix(noun) {
            if let Some(link) = [" of ", " in ", " on ", " for "]
                .iter()
                .find(|l| rest.starts_with(**l))
            {
                return Some((owner(&what[noun.len() + link.len()..])?, true));
            }
        }
        if let Some(name) = lower.strip_suffix(noun).filter(|n| n.ends_with(' ')) {
            return Some((owner(&what[..name.len()])?, true));
        }
    }
    Some((owner(what)?, false))
}
/// A request about sound, in any of the usual word orders. The name in it is
/// an app only if this PC has one: see `targets_installed_app`.
fn sound(s: &str) -> Option<Command> {
    let after = |s: &str, verbs: &[&str]| {
        let lower = s.to_ascii_lowercase();
        verbs
            .iter()
            .find(|v| lower.starts_with(**v))
            .map(|v| s[v.len()..].trim().to_owned())
    };
    let before = |s: &str, end: &str| {
        s.to_ascii_lowercase()
            .ends_with(end)
            .then(|| s[..s.len() - end.len()].trim().to_owned())
    };
    let level = |of: Of, n: i32, step: bool| match of {
        Of::Pc => Command::PcVolume(n, step),
        Of::App(name) => Command::Volume(name, n, step),
    };
    let mut s = without_manners(s).to_owned();
    let mut step = 10;
    if let Some((rest, by)) = split(&s, " by ").and_then(|(a, by)| Some((a, percent(&by)?))) {
        (s, step) = (rest, by)
    } else if let Some((rest, by)) = [
        (" a little bit", 5),
        (" a little", 5),
        (" slightly", 5),
        (" a bit", 10),
        (" a lot", 20),
    ]
    .iter()
    .find_map(|(words, by)| Some((before(&s, words)?, *by)))
    {
        (s, step) = (rest, by)
    }
    match s.to_ascii_lowercase().as_str() {
        "louder" => return Some(Command::PcVolume(step, true)),
        "quieter" | "softer" => return Some(Command::PcVolume(-step, true)),
        "max volume" | "maximum volume" | "full volume" => {
            return Some(Command::PcVolume(100, false))
        }
        "mute" => return Some(Command::PcMute(true)),
        "unmute" => return Some(Command::PcMute(false)),
        _ => {}
    }
    for (verb, on) in [("unmute ", false), ("mute ", true)] {
        if let Some(what) = after(&s, &[verb]) {
            return Some(match sound_of(&what)?.0 {
                Of::Pc => Command::PcMute(on),
                Of::App(name) => Command::Mute(name, on),
            });
        }
    }
    // A level. "Turn it up to 40" names one too.
    let said = after(
        &s,
        &["set ", "change ", "adjust ", "put ", "make ", "turn "],
    );
    let to = said.as_ref().and_then(|said| {
        [" to ", " at "]
            .iter()
            .find_map(|link| split(said, link))
            .and_then(|(what, n)| Some((what, percent(&n)?)))
    });
    if let Some((what, n)) = to {
        let turned = before(&what, " up").or_else(|| before(&what, " down"));
        // "Set it to 50" may mean anything that was talked about.
        if turned.is_none() && what.eq_ignore_ascii_case("it") {
            return None;
        }
        return Some(level(sound_of(&turned.unwrap_or(what))?.0, n, false));
    }
    // "Volume 20" and "Spotify volume to 20" need no verb.
    let lower = s.to_ascii_lowercase();
    if let Some(end) = lower
        .starts_with("volume ")
        .then_some("volume".len())
        .or_else(|| lower.find(" volume ").map(|i| i + " volume".len()))
        .filter(|_| said.is_none())
    {
        let n = s[end..].trim();
        let n = strip_prefix_ci(strip_prefix_ci(n, "to "), "at ");
        if let Some(n) = percent(n) {
            return Some(level(sound_of(&s[..end])?.0, n, false));
        }
    }
    // A step: before the name, after it, or between the two.
    if let Some(what) = after(&s, &["turn "]) {
        for (way, by) in [("up", step), ("down", -step)] {
            let named = after(&what, &[&format!("{way} ")])
                .or_else(|| before(&what, &format!(" {way}")))
                .or_else(|| {
                    [" of ", " in ", " on ", " for "].iter().find_map(|link| {
                        let (what, name) = split(&what, &format!(" {way}{link}"))?;
                        Some(format!("{what}{link}{name}"))
                    })
                });
            if let Some(named) = named {
                return Some(level(sound_of(&named)?.0, by, true));
            }
        }
        return None;
    }
    if let Some(what) = after(&s, &["make "]) {
        return [(" louder", step), (" quieter", -step), (" softer", -step)]
            .iter()
            .find_map(|(end, by)| Some(level(sound_of(&before(&what, end)?)?.0, *by, true)));
    }
    // These verbs are for many things. Only a word for sound makes them this.
    for (verbs, by) in [
        (&["raise ", "increase "][..], step),
        (&["lower ", "decrease ", "reduce "][..], -step),
    ] {
        if let Some(what) = after(&s, verbs) {
            return match sound_of(&what)? {
                (of, true) => Some(level(of, by, true)),
                _ => None,
            };
        }
    }
    [(" up", step), (" down", -step)]
        .iter()
        .find_map(|(end, by)| match sound_of(&before(&s, end)?)? {
            (of, true) => Some(level(of, *by, true)),
            _ => None,
        })
}
/// A request to whatever plays now. Only these: "play Blinding Lights" asks
/// for a song, which this cannot find.
fn media(s: &str) -> Option<Media> {
    let lower = without_manners(s).to_ascii_lowercase();
    let said = lower.replace(" the ", " ").replace(" this ", " ");
    Some(match said.as_str() {
        "play" | "play music" | "play some music" | "resume" | "resume music" | "resume song"
        | "resume playback" | "unpause" | "unpause music" | "keep playing" | "continue playing" => {
            Media::Play
        }
        "pause" | "pause it" | "pause this" | "pause music" | "pause song" | "pause video"
        | "pause playback" | "stop music" | "stop song" | "stop playing" | "stop playing music" => {
            Media::Pause
        }
        "next" | "next song" | "next track" | "play next song" | "play next track" | "skip"
        | "skip it" | "skip this" | "skip song" | "skip track" | "skip to next song"
        | "skip to next track" | "go to next song" => Media::Next,
        "previous"
        | "previous song"
        | "previous track"
        | "play previous song"
        | "play previous track"
        | "go to previous song"
        | "go back a song"
        | "go back one song"
        | "go back a track" => Media::Previous,
        _ => return None,
    })
}
/// The request without what people put before it: "Hey Sable, could you…".
pub(crate) fn after_address(mut s: &str) -> &str {
    for _ in 0..6 {
        let lower = s.to_ascii_lowercase();
        let Some(prefix) = [
            "hey sable",
            "hey",
            "okay",
            "ok",
            "sable",
            "please",
            "can you",
            "could you",
            "would you",
            "will you",
            "i want you to",
            "i need you to",
            "i'd like you to",
            "i’d like you to",
            "i would like you to",
            "go ahead and",
            "just",
        ]
        .iter()
        .find(|p| {
            lower
                .strip_prefix(**p)
                .is_some_and(|r| r.starts_with([' ', ',']))
        }) else {
            break;
        };
        s = s[prefix.len()..].trim_start_matches([' ', ',']);
    }
    s
}
pub fn parse(s: &str) -> Option<Command> {
    use Command::*;
    let mut s = s.trim().trim_end_matches(['.', '?', '!']).trim();
    if s.len() > 8000 || s.contains([';', '\n', '\r']) {
        return None;
    }
    let init_lower = s.to_ascii_lowercase();
    if [
        "what ", "why ", "how ", "when ", "where ", "who ", "should ", "do i ", "does ", "is ",
        "are ", "if ", "don't ", "don’t ", "dont ", "do not ", "never ",
    ]
    .iter()
    .any(|q| init_lower.starts_with(q))
    {
        return None;
    }
    s = after_address(s);
    if s.to_ascii_lowercase().ends_with(" please") {
        s = s[..s.len() - 7].trim_end_matches([',', ' ']);
    }
    let lower = s.to_ascii_lowercase();
    if [
        "don't ", "don’t ", "dont ", "do not ", "never ", "not ", "if ",
    ]
    .iter()
    .any(|q| lower.starts_with(q))
    {
        return None;
    }
    if matches!(
        lower.as_str(),
        "open notes" | "show reminders" | "open my notes" | "show my notes" | "show alarms"
    ) {
        return Some(Notebook);
    }
    let arg = |prefixes: &[&str]| {
        prefixes
            .iter()
            .find(|p| {
                lower.strip_prefix(**p).is_some_and(|suffix| {
                    p.ends_with([' ', ':']) || suffix.starts_with([' ', ':', ','])
                })
            })
            .map(|p| s[p.len()..].trim_start_matches([' ', ':', ',']))
            .filter(|s| !s.is_empty())
    };
    if let Some(body) = arg(&[
        "take a note",
        "make a note",
        "save a note",
        "save note:",
        "note that ",
        "add a note",
    ]) {
        return Some(Note(body.into()));
    }
    if let Some(body) = arg(&["remind me "]) {
        let folded = body.to_ascii_lowercase();
        if folded.starts_with("in ") || folded.starts_with("at ") {
            if let Some(i) = folded.find(" to ") {
                return Some(Reminder(
                    body[i + 4..].trim().into(),
                    body[..i].trim_end_matches(',').into(),
                ));
            }
        }
        let body = if folded.starts_with("to ") {
            &body[3..]
        } else {
            body
        };
        let lower = body.to_ascii_lowercase();
        if let Some((i, sep)) = [" in ", " at "]
            .iter()
            .filter_map(|s| lower.rfind(s).map(|i| (i, *s)))
            .max_by_key(|x| x.0)
        {
            let what = body[..i].trim_end_matches([',', ' ']);
            if !what.is_empty() {
                return Some(Reminder(
                    what.into(),
                    format!("{}{}", sep.trim_start(), body[i + sep.len()..].trim()),
                ));
            }
        }
        return Some(Reminder(body.into(), String::new()));
    }
    if let Some(t) = arg(&["set an alarm ", "set alarm "]) {
        return Some(Alarm(t.into()));
    }
    if matches!(
        lower.as_str(),
        "stop timer"
            | "stop my timer"
            | "cancel timer"
            | "stop the timer"
            | "cancel the timer"
            | "cancel my timer"
    ) {
        return Some(StopTimer);
    }
    if let Some(t) = arg(&[
        "set a timer ",
        "start a timer ",
        "start timer ",
        "set timer ",
    ]) {
        return Some(Timer(t.into()));
    }
    if lower.ends_with(" timer") {
        if let Some(t) = arg(&[
            "set a ",
            "start a ",
            "set an ",
            "start an ",
            "set ",
            "start ",
        ]) {
            if t.len() > " timer".len() && !t.eq_ignore_ascii_case("the timer") {
                return Some(Timer(t[..t.len() - " timer".len()].to_owned()));
            }
        }
    }
    if s.contains([';', '\n', '\r']) || lower.contains(" and then ") {
        return None;
    }
    if let Some(q) = arg(&[
        "find photos of ",
        "find photos named ",
        "find pictures of ",
        "look for photos of ",
        "find a photo of ",
        "find my photos of ",
    ]) {
        return Some(Photo(q.into()));
    }
    if let Some(q) = arg(&[
        "create a playlist of ",
        "make a playlist of ",
        "create a playlist for ",
        "make a playlist for ",
        "create a playlist with ",
    ]) {
        return Some(Playlist(q.into()));
    }
    if let Some(body) = arg(&["search for ", "find "]) {
        let (q, app) = split(body, " in ")?;
        return Some(Find(app, q));
    }
    if let Some(body) = arg(&["search "]) {
        let (app, q) = split(body, " for ")?;
        return Some(Find(app, q));
    }
    if let Some(command) = sound(s).or_else(|| media(s).map(Media)) {
        return Some(command);
    }
    if lower.starts_with("start by ")
        || lower.starts_with("start with ")
        || lower.starts_with("open ended ")
        || lower.starts_with("close to ")
    {
        return None;
    }
    if let Some(a) = arg(&["force quit ", "force close ", "force-quit ", "force-close "]) {
        let (target, _, _) = strip_app_target(a)?;
        return Some(ForceQuit(target));
    }
    if let Some(a) = arg(&[
        "fully quit ",
        "completely quit ",
        "entirely quit ",
        "completely close ",
        "entirely close ",
        "fully close ",
        "close out of ",
        "close out ",
        "close all ",
        "quit out of ",
        "exit out of ",
        "quit ",
        "exit ",
        "shut down ",
        "terminate ",
        "kill ",
        "end ",
    ]) {
        let (target, _, _) = strip_app_target(a)?;
        return Some(Quit(target));
    }
    if let Some(a) = arg(&["open ", "launch ", "start "]) {
        let (target, _, _) = strip_app_target(a)?;
        return Some(Open(target));
    }
    if let Some(a) = arg(&["close "]) {
        let (target, whole, _) = strip_app_target(a)?;
        return Some(if whole { Quit(target) } else { Close(target) });
    }
    if let Some(a) = arg(&["minimize ", "minimise "]) {
        let (target, _, _) = strip_app_target(a)?;
        return Some(Minimize(target));
    }
    None
}
#[test]
fn command_boundaries() {
    assert_eq!(
        parse("Start a 25-minute timer."),
        Some(Command::Timer("25-minute".into()))
    );
    assert_eq!(
        parse("Set a timer for five minutes"),
        Some(Command::Timer("for five minutes".into()))
    );
    assert_eq!(parse("Stop my timer"), Some(Command::StopTimer));
    assert_eq!(
        parse("Set an alarm for 8:00 AM"),
        Some(Command::Alarm("for 8:00 AM".into()))
    );
    use Command::*;
    assert_eq!(parse("Can you open VS Code?"), Some(Open("VS Code".into())));
    assert_eq!(
        parse("remind me to phone Kai in 15 minutes."),
        Some(Reminder("phone Kai".into(), "in 15 minutes".into()))
    );
    assert_eq!(
        parse("Set Slack volume to 25%"),
        Some(Volume("Slack".into(), 25, false))
    );
    assert_eq!(
        parse("Search Notepad for OpenAI"),
        Some(Find("Notepad".into(), "OpenAI".into()))
    );
    assert_eq!(
        parse("take a note: Close Slack"),
        Some(Note("Close Slack".into()))
    );
    let known = ["notepad".to_string()].into_iter().collect();
    assert!(!parse("Find the capital of France in Europe")
        .unwrap()
        .targets_installed_app(&known));
    assert!(parse("Find France in Notepad")
        .unwrap()
        .targets_installed_app(&known));
    assert!(parse("Find Paris in this window")
        .unwrap()
        .targets_installed_app(&known));
    assert_eq!(parse("What happens if I close Slack?"), None);
    assert_eq!(
        parse("Sable, can you please open Notepad?"),
        Some(Open("Notepad".into()))
    );
    assert_eq!(
        parse("Remind me to check in at 9 PM"),
        Some(Reminder("check in".into(), "at 9 PM".into()))
    );
    assert_eq!(
        parse("Remind me in 10 minutes to go to the store"),
        Some(Reminder("go to the store".into(), "in 10 minutes".into()))
    );
    assert_eq!(parse("Start by explaining recursion."), None);
    assert_eq!(parse("Take a notebook and summarize it."), None);
    assert_eq!(parse("open Slack and then close Word"), None);
    // Whole-app Quit grammar, natural PC qualifiers, aliases, and safety guards.
    assert_eq!(
        parse("Can you quit Discord entirely on my PC?"),
        Some(Quit("Discord".into()))
    );
    // The words people put around it do not become part of the name.
    for said in [
        "Can you quit out of Discord for me?",
        "Okay, I want you to quit out of Discord for me, please.",
        "Hey Sable, could you just quit Discord right now for me? ",
        "I'd like you to completely quit Discord, thank you.",
        "Will you close out of the Discord app for me",
    ] {
        assert_eq!(parse(said), Some(Quit("Discord".into())), "{said}");
    }
    assert_eq!(parse("Open Discord for me"), Some(Open("Discord".into())));
    // A note keeps every word of its own.
    assert_eq!(
        parse("Take a note: get this for me, thanks"),
        Some(Note("get this for me, thanks".into()))
    );
    assert_eq!(parse("Okay, don't quit Discord for me"), None);
    assert_eq!(
        parse("Close Chrome completely"),
        Some(Quit("Chrome".into()))
    );
    // Only the word "force" may cost work. "Kill" is said of any app.
    for said in ["Force quit Spotify", "force-quit Spotify for me"] {
        assert_eq!(parse(said), Some(ForceQuit("Spotify".into())), "{said}");
    }
    assert_eq!(parse("Kill Spotify"), Some(Quit("Spotify".into())));
    assert_eq!(parse("Exit Slack app"), Some(Quit("Slack".into())));
    assert_eq!(parse("Close all Edge windows"), Some(Quit("Edge".into())));
    assert_eq!(parse("Quit this app"), Some(Quit("this app".into())));
    assert_eq!(parse("Close Notepad"), Some(Close("Notepad".into())));
    assert_eq!(parse("Shut down my PC"), None);
    assert_eq!(parse("Don't quit Discord"), None);
    assert_eq!(parse("How do I quit Discord?"), None);
    assert_eq!(parse("Should I quit Chrome?"), None);
    assert_eq!(parse("Quit C:\\Windows\\notepad.exe"), None);
    assert_eq!(
        parse("Set Slack's Volume to 40 Percent"),
        Some(Volume("Slack".into(), 40, false))
    );
    assert_eq!(
        parse("Turn down Spotify’s Volume"),
        Some(Volume("Spotify".into(), -10, true))
    );
    assert_eq!(app_key("Edge"), app_key("Microsoft Edge"));
    assert_eq!(app_key("Word"), app_key("Microsoft Word"));
    assert_eq!(app_key("Teams"), app_key("Microsoft Teams"));
    assert_eq!(app_key("Terminal"), app_key("Windows Terminal"));
    assert_eq!(app_key("T3 Code"), app_key("T3 Code (Nightly)"));
}
#[test]
fn sound_is_the_pcs_unless_an_app_is_named() {
    use Command::*;
    let app = |n: i32, step: bool| Some(Volume("Apple Music".into(), n, step));
    for (said, want) in [
        ("Turn up the volume", Some(PcVolume(10, true))),
        ("Volume up", Some(PcVolume(10, true))),
        ("Could you turn it down?", Some(PcVolume(-10, true))),
        ("Turn it up by 15 percent", Some(PcVolume(15, true))),
        ("Turn it down to 20", Some(PcVolume(20, false))),
        ("Set the volume to 30", Some(PcVolume(30, false))),
        ("Set the volume to thirty-five", Some(PcVolume(35, false))),
        ("Volume 50 percent", Some(PcVolume(50, false))),
        ("Turn the music down", Some(PcVolume(-10, true))),
        (
            "Turn down the volume on my computer",
            Some(PcVolume(-10, true)),
        ),
        ("Mute", Some(PcMute(true))),
        ("Unmute my PC, please", Some(PcMute(false))),
        ("Turn Apple Music down", app(-10, true)),
        ("Turn the volume up in Apple Music", app(10, true)),
        ("Turn down the volume of Apple Music", app(-10, true)),
        ("Apple Music volume down", app(-10, true)),
        ("Set Apple Music to 30", app(30, false)),
        ("Apple Music volume to 30 percent", app(30, false)),
        ("Turn the Apple Music app down to 30", app(30, false)),
        ("Mute Discord", Some(Mute("Discord".into(), true))),
        // Out of range, or no level at all.
        ("Set the volume to 130", None),
        ("Set the volume to -5", None),
        // "It" was something else a moment ago, and 100 may be loud.
        ("Set it to 50", None),
        ("Change it to full", None),
        ("Volume of a sphere", None),
        ("Lower the bar for new hires", None),
        ("Set Apple Music to shuffle", None),
        ("Turn up", None),
    ] {
        assert_eq!(parse(said), want, "{said}");
    }
    // These have the form of a volume. No app is called that, so the model
    // gets them.
    let known = ["applemusic".to_owned()].into_iter().collect();
    for said in [
        "Turn down his offer politely in one line",
        "Turn up the heat in this paragraph",
        "Turn it down politely",
        "Mute my mic",
        "Mute everything except Apple Music",
        "Turn down Apple Music and Spotify",
    ] {
        assert!(
            parse(said).is_none_or(|c| !c.targets_installed_app(&known)),
            "{said}"
        );
    }
    assert!(parse("Turn Apple Music down")
        .unwrap()
        .targets_installed_app(&known));
}
#[test]
fn whole_requests_reach_the_player() {
    for (said, want) in [
        ("Pause", Some(Media::Pause)),
        ("Stop the music, please", Some(Media::Pause)),
        ("Can you skip this song for me?", Some(Media::Next)),
        ("Go back a song", Some(Media::Previous)),
        ("Resume the music", Some(Media::Play)),
        ("Play Blinding Lights", None),
        ("Pause Spotify", None),
        ("Skip the intro of my essay", None),
        ("Stop", None),
    ] {
        assert_eq!(parse(said), want.map(Command::Media), "{said}");
    }
}
