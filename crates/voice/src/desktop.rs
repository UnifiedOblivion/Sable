//! Local commands come only from a fresh Ask transcript. Never parse a model
//! reply, screen text, clipboard, follow-up or image prompt as a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Settings(crate::spoken_settings::Change),
    Open(String),
    Close(String),
    Quit(String),
    Minimize(String),
    Find(String, String),
    Volume(String, i32, bool),
    Photo(String),
    Playlist(String),
    Note(String),
    Reminder(String, String),
    Alarm(String),
    Timer(String),
    StopTimer,
    Notebook,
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
/// Strip a suffix case-insensitively.
fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> &'a str {
    let lower = s.to_ascii_lowercase();
    if lower.ends_with(suffix) {
        &s[..s.len() - suffix.len()]
    } else {
        s
    }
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
    // has the same syntax as Find. Require an actual local app for these.
    pub fn targets_installed_app(&self, known: &std::collections::HashSet<String>) -> bool {
        let name = match self {
            Self::Find(name, _) | Self::Close(name) | Self::Quit(name) | Self::Minimize(name)
                if current_window(name) =>
            {
                return true
            }
            Self::Find(name, _)
            | Self::Close(name)
            | Self::Quit(name)
            | Self::Minimize(name)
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
        if !matches!(self, Self::Quit(_)) {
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
    if let Some(body) = arg(&[
        "set volume in ",
        "set the volume in ",
        "set volume for ",
        "set ",
    ]) {
        let (app, val) = split(body, " to ")?;
        if lower.contains("volume") {
            let app = strip_suffix_ci(&app, " volume")
                .trim_end_matches("'s")
                .trim_end_matches("’s")
                .trim();
            let level = strip_suffix_ci(val.trim(), " percent")
                .trim_end_matches('%')
                .trim()
                .parse::<i32>()
                .ok()?;
            return (0..=100)
                .contains(&level)
                .then(|| Volume(app.into(), level, false));
        }
    }
    for (prefix, delta) in [
        ("turn down ", -10),
        ("turn up ", 10),
        ("lower ", -10),
        ("raise ", 10),
        ("turn the volume down in ", -10),
        ("turn the volume up in ", 10),
    ] {
        if let Some(a) =
            arg(&[prefix]).filter(|_| lower.contains("volume") || prefix.starts_with("turn "))
        {
            let a = strip_prefix_ci(a, "the ");
            let a = strip_prefix_ci(a, "volume in ");
            let a = strip_prefix_ci(a, "volume for ");
            let a = strip_suffix_ci(a, " volume")
                .trim_end_matches("'s")
                .trim_end_matches("’s")
                .trim();
            if !a.is_empty() {
                return Some(Volume(a.into(), delta, true));
            }
        }
    }
    if lower.starts_with("start by ")
        || lower.starts_with("start with ")
        || lower.starts_with("open ended ")
        || lower.starts_with("close to ")
    {
        return None;
    }
    if let Some(a) = arg(&[
        "force quit ",
        "force close ",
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
    assert_eq!(parse("Force quit Spotify"), Some(Quit("Spotify".into())));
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
