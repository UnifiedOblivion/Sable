//! Local commands come only from a fresh Ask transcript. Never parse a model
//! reply, screen text, clipboard, follow-up or image prompt as a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Settings(crate::spoken_settings::Change),
    Open(String),
    Close(String),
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
        "microsoftedge" => "msedge".into(),
        "googlechrome" => "chrome".into(),
        "firefoxbrowser" => "firefox".into(),
        "microsoftword" => "winword".into(),
        "microsoftteams" => "msteams".into(),
        _ => s,
    }
}
pub fn current_window(name: &str) -> bool {
    matches!(
        app_key(name).as_str(),
        "this" | "thiswindow" | "thewindow" | "currentwindow" | "thecurrentwindow" | "thisapp"
    )
}
impl Command {
    // An ordinary question like "Find the capital of France in Europe"
    // has the same syntax as Find. Require an actual local app for these.
    pub fn targets_installed_app(&self, known: &std::collections::HashSet<String>) -> bool {
        let name = match self {
            Self::Find(name, _) | Self::Close(name) | Self::Minimize(name)
                if current_window(name) =>
            {
                return true
            }
            Self::Find(name, _) | Self::Close(name) | Self::Minimize(name) | Self::Open(name) => {
                name
            }
            _ => return true,
        };
        let key = app_key(name);
        !key.is_empty() && known.contains(&key)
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
    if s.len() > 8000 {
        return None;
    }
    for _ in 0..3 {
        let lower = s.to_ascii_lowercase();
        let Some(prefix) = [
            "hey sable",
            "sable",
            "please",
            "can you",
            "could you",
            "would you",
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
            let app = app
                .strip_suffix(" volume")
                .unwrap_or(&app)
                .trim_end_matches("'s");
            let level = val
                .trim_end_matches(" percent")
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
            let a = a
                .trim_start_matches("the ")
                .trim_start_matches("volume in ")
                .trim_start_matches("volume for ")
                .trim_end_matches(" volume")
                .trim_end_matches("'s");
            return Some(Volume(a.into(), delta, true));
        }
    }
    if lower.starts_with("start by ")
        || lower.starts_with("start with ")
        || lower.starts_with("open ended ")
        || lower.starts_with("close to ")
    {
        return None;
    }
    if let Some(a) = arg(&["open ", "launch ", "start "]) {
        return Some(Open(a.into()));
    }
    if let Some(a) = arg(&["close "]) {
        return Some(Close(a.into()));
    }
    if let Some(a) = arg(&["minimize ", "minimise "]) {
        return Some(Minimize(a.into()));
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
}
