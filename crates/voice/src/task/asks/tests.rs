//! Each question is held against what a yes does. Nothing here touches the PC:
//! `tune::resolve` reads words and no setting.
use super::*;

fn set(name: &str, to: &str) -> Act {
    Act::Setting {
        name: name.into(),
        to: to.into(),
    }
}
fn asks(act: &Act) -> String {
    question(act, &[], Scene::default()).asks
}
fn view(app: &str) -> View {
    View {
        app: app.into(),
        ..Default::default()
    }
}

/// A row of the table as it stands in its file, so that nothing here is taken
/// from the code that is tested.
struct Line {
    id: &'static str,
    title: &'static str,
    names: Vec<&'static str>,
    kind: &'static str,
    /// Only the page of Windows can change it, or only the person may.
    page: bool,
}
fn table() -> Vec<Line> {
    let table = include_str!("../../../../platform-win/src/tune/settings.tsv");
    let lines = table.lines().filter(|l| !l.starts_with('#'));
    let all: Vec<Line> = lines
        .map(|line| {
            let row: Vec<&str> = line.split('\t').collect();
            let names = row[2]
                .split('|')
                .filter_map(|n| n.split('=').next())
                .map(|n| n.trim_start_matches('?'))
                .filter(|n| !n.is_empty() && !n.contains('{'))
                .chain([row[0], row[1]])
                .collect();
            let doors = row[4].split(" + ");
            let mut works = doors.filter(|d| *d != "p" && !d.starts_with('='));
            Line {
                id: row[0],
                title: row[1],
                names,
                kind: row[3],
                page: row[6].starts_with('n')
                    || works.next().is_none() && row[0] != "bluetooth_connect",
            }
        })
        .collect();
    assert!(all.len() > 150);
    all
}
/// Everything a setting of this kind can be told, in every word of the table.
fn values(kind: &str) -> Vec<String> {
    let mut all: Vec<String> = ["on", "off", "other", ""].map(str::to_owned).into();
    let (kind, rest) = kind.split_once(':').unwrap_or((kind, ""));
    match kind {
        "pick" => all.extend(rest.split(['/', ',']).map(str::to_owned)),
        "to" => {
            let (lo, hi) = rest.split_once('/').unwrap().0.split_once('-').unwrap();
            all.extend([lo, hi, "+7", "-7", "up", "down"].map(str::to_owned))
        }
        "min" | "for" => {
            all.extend(["never", "90 minutes", "2 hours", "+15", "-15"].map(str::to_owned))
        }
        "text" => all.push("Anna’s Buds".into()),
        "app" => all.extend(["Slack: on", "Slack: off"].map(str::to_owned)),
        _ => all.push("do".into()),
    }
    all
}
/// How many minutes a question speaks of.
fn minutes(asks: &str) -> u32 {
    let words: Vec<&str> = asks.trim_end_matches('?').split(' ').collect();
    let pairs = words.windows(2).filter_map(|w| {
        let of = match w[1].trim_end_matches('s') {
            "day" => 24 * 60,
            "hour" => 60,
            "minute" => 1,
            _ => return None,
        };
        Some(w[0].parse::<u32>().ok()? * of)
    });
    pairs.sum()
}
/// What a question has to say of a wish, and what it may not say.
fn wrong(row: &Line, want: &Want, asks: &str) -> Option<String> {
    let begins = |all: &[&str]| all.iter().any(|b| asks.starts_with(b));
    let is = |right: bool, what: &str| (!right).then(|| what.to_owned());
    // Those that are called something else in a sentence.
    let title = match (row.id, want) {
        ("dark_mode", Want::Be(Value::Pick(0))) => "dark mode",
        ("dark_mode", Want::Be(Value::Pick(1))) => "light mode",
        ("mute", Want::Be(Value::On(_))) | ("lock" | "sleep" | "restart", _) => "this PC",
        ("hibernate" | "shut_down", _) => "this PC",
        ("mic_mute", Want::Be(Value::On(_))) => "the microphone",
        ("shut_down_later", Want::Be(Value::Minutes(0))) => "scheduled shutdown",
        ("shut_down_later", Want::Be(Value::Minutes(_))) => "Shut down this PC",
        ("bluetooth_connect", Want::Be(Value::Name(_))) => "onnect",
        ("screen_off", _) => "Turn the screen off",
        ("sign_out", _) => "Sign out",
        ("recycle_bin", _) => "Empty the Recycle Bin",
        ("show_desktop", Want::Be(_) | Want::Unsaid) => "all windows",
        ("voice_typing", Want::Be(_) | Want::Unsaid) => "dictation",
        ("wallpaper_slideshow", Want::Be(_) | Want::Unsaid) => "next wallpaper",
        _ => row.title,
    };
    if !asks.contains(title) {
        return Some(format!("does not name {title}"));
    }
    let to = match want {
        Want::Be(to) => to,
        Want::Read | Want::Unsaid => return None,
    };
    if row.page {
        return is(asks.ends_with("in Windows Settings?"), "only a page opens");
    }
    match to {
        Value::On(on) => {
            let (yes, no) = (["Turn on ", "Mute "], ["Turn off ", "Unmute "]);
            let (says, never) = if *on { (yes, no) } else { (no, yes) };
            is(begins(&says) && !begins(&never), "turns the other way")
        }
        Value::Pick(n) => {
            let names = row.kind.strip_prefix("pick:").unwrap();
            let one = names.split('/').nth((*n).into()).unwrap();
            let one = one.split(',').next().unwrap();
            let mode = row.id == "dark_mode" && asks == format!("Turn on {one} mode?");
            is(mode || asks.ends_with(&format!(" to {one}?")), one)
        }
        Value::To(n) => is(asks.contains(&format!(" to {n}")), "another level"),
        Value::By(n) => {
            let way = if *n < 0 { " down by " } else { " up by " };
            let n = n.unsigned_abs();
            let says = minutes(asks) == n || asks.contains(&format!("{way}{n}"));
            is(asks.contains(way) && says, "another way or step")
        }
        Value::Minutes(0) => is(asks.contains("never") || begins(&["Cancel "]), "never"),
        Value::Minutes(n) => is(minutes(asks) == *n, "another time"),
        Value::Name(name) => is(asks.contains(&format!("“{name}”")), "another name"),
        Value::App(app, on) => {
            let way = if *on { "Turn on " } else { "Turn off " };
            is(begins(&[way]) && asks.contains(app.as_str()), "app or way")
        }
        Value::Flip => is(asks.contains("hasn’t checked"), "the state is not known"),
        Value::Do => is(!asks.contains("do”") && !asks.contains("“”"), "raw words"),
    }
}

#[test]
fn a_question_about_a_setting_says_what_a_yes_makes_of_it() {
    let (mut wrongs, mut asked, mut turned) = (vec![], 0, 0);
    let table = table();
    for row in &table {
        for name in &row.names {
            for to in values(row.kind) {
                let act = set(name, &to);
                let says = asks(&act);
                let Some(wish) = tune::resolve(name, &to) else {
                    // The host asks which, or says that there is none.
                    let raw = says == format!("Set “{name}” to “{to}”?");
                    if !raw {
                        wrongs.push(format!("{name} / {to}: {says}"))
                    }
                    continue;
                };
                asked += 1;
                // The words of a row can mean another one, and then the
                // question is about that one.
                let row = table.iter().find(|r| r.id == wish.setting.id).unwrap();
                if let Some(why) = wrong(row, &wish.want, &says) {
                    wrongs.push(format!("{name} / {to}: {says} ({why}, {:?})", wish.want))
                }
                let other = match &wish.want {
                    Want::Be(Value::On(on)) => (to == "on" && !on) || (to == "off" && *on),
                    _ => false,
                };
                turned += usize::from(other);
                // And the host reads the very same out of the exact words.
                let (id, exact) = wish.said();
                let again = tune::resolve(&id, &exact).map(|w| w.want);
                if again != Some(wish.want.clone()) && !matches!(wish.want, Want::Unsaid) {
                    wrongs.push(format!("{name} / {to}: {:?} is {again:?} again", wish.want))
                }
                // What changes nothing is not asked, and all else is.
                let nothing = match wish.want {
                    Want::Be(_) => false,
                    Want::Read => true,
                    Want::Unsaid => wish.setting.kind != Kind::Action || !to.is_empty(),
                };
                if changes_nothing(name, &to) != nothing {
                    wrongs.push(format!("{name} / {to}: changes nothing is not {nothing}"))
                }
            }
        }
    }
    println!("{asked} questions, {turned} of names that turn their value round");
    assert!(asked > 5000 && turned > 20, "{asked} {turned}");
    let few: Vec<_> = wrongs.iter().take(60).collect();
    assert!(wrongs.is_empty(), "{} wrong: {few:#?}", wrongs.len());
}

#[test]
fn a_question_is_in_the_words_of_the_setting() {
    for (name, to, says, yes) in [
        ("light mode", "on", "Turn on light mode?", "Turn on"),
        ("dark mode", "on", "Turn on dark mode?", "Turn on"),
        ("dark mode", "off", "Turn on light mode?", "Turn on"),
        (
            "unmute microphone",
            "on",
            "Unmute the microphone?",
            "Unmute",
        ),
        ("mic_mute", "on", "Mute the microphone?", "Mute"),
        ("mute", "on", "Mute this PC?", "Mute"),
        (
            "show taskbar",
            "on",
            "Turn off Auto-hide taskbar?",
            "Turn off",
        ),
        ("bluetooth", "aus", "Turn off Bluetooth?", "Turn off"),
        (
            "wifi",
            "other",
            "Switch Wi-Fi the other way? Sable hasn’t checked its current state.",
            "Switch",
        ),
        ("restart", "do", "Restart this PC?", "Restart"),
        ("lock", "", "Lock this PC?", "Lock"),
        (
            "shut_down_later",
            "90m",
            "Shut down this PC in 1 hour 30 minutes?",
            "Shut down",
        ),
        (
            "shut_down_later",
            "never",
            "Cancel the scheduled shutdown?",
            "Cancel",
        ),
        (
            "screen_off_time",
            "10m",
            "Set Screen timeout to 10 minutes?",
            "Set",
        ),
        ("text_size", "150", "Set Text size to 150%?", "Set"),
        (
            "mouse_speed",
            "-2",
            "Turn Mouse speed down by 2?",
            "Turn down",
        ),
        (
            "notifications_app",
            "Slack: off",
            "Turn off App notifications for Slack?",
            "Turn off",
        ),
        (
            "bluetooth_connect",
            "disconnect Buds",
            "Disconnect “Buds”?",
            "Disconnect",
        ),
        ("task_manager", "do", "Open “Task Manager”?", "Open"),
        ("dns_flush", "do", "Clear the DNS cache?", "Do it"),
        // The person's own part, and what only its page can change.
        (
            "firewall",
            "off",
            "Open Firewall in Windows Settings?",
            "Open",
        ),
        (
            "camera",
            "off",
            "Open Camera access in Windows Settings?",
            "Open",
        ),
        (
            "something no table has",
            "on",
            "Set “something no table has” to “on”?",
            "Set",
        ),
    ] {
        let q = question(&set(name, to), &[], Scene::default());
        assert_eq!((q.asks.as_str(), q.yes), (says, yes), "{name} {to}");
    }
}

#[test]
fn what_an_undo_takes_back_is_named() {
    let undo = |back: &[&str]| {
        let back: Vec<String> = back.iter().map(|b| (*b).to_owned()).collect();
        let scene = Scene {
            back: &back,
            ..Default::default()
        };
        question(&Act::Undo, &[], scene).asks
    };
    let quit = Act::Quit {
        app: Some("Discord".into()),
        force: false,
    };
    assert_eq!(undo(&[&named(&quit)]), "Undo this: “Quit Discord”?");
    assert_eq!(
        undo(&["Discord is muted", "Playing “Blue”"]),
        "Undo this: “Discord is muted”, “Playing 'Blue'”?"
    );
    let all = "Undo everything Sable changed for your last request?";
    assert_eq!(undo(&[]), all);
}

#[test]
fn a_time_is_said_in_its_own_units() {
    let skip = |n| {
        asks(&Act::Media {
            player: None,
            key: Key::Skip(n),
        })
    };
    assert_eq!(skip(3600), "Skip ahead 1 hour?");
    assert_eq!(skip(-90), "Go back 1 minute 30 seconds?");
    assert_eq!(skip(30), "Skip ahead 30 seconds?");
    let seek = |n| {
        asks(&Act::Media {
            player: Some("Spotify".into()),
            key: Key::Seek(n),
        })
    };
    assert_eq!(seek(75), "Jump to 1:15 in this song in Spotify?");
    assert_eq!(seek(3675), "Jump to 1:01:15 in this song in Spotify?");
}

#[test]
fn a_step_says_its_work_and_its_way() {
    let step = |does, name: &str| {
        let shown = [Shown::Control {
            name: name.into(),
            does,
        }];
        let act = Act::Work {
            view: 1,
            steps: vec![],
        };
        let view = view("Discord");
        let scene = Scene {
            view: Some(&view),
            ..Default::default()
        };
        let q = question(&act, &shown, scene);
        (q.asks, q.yes)
    };
    for (does, says, yes) in [
        (Does::Turn(false), "Turn off “Mute” in Discord?", "Turn off"),
        (Does::Turn(true), "Turn on “Mute” in Discord?", "Turn on"),
        (
            Does::Flip,
            "Press “Mute” in Discord? Sable can’t see whether “Mute” is on.",
            "Press",
        ),
        (Does::Press, "Press “Mute” in Discord?", "Press"),
        (Does::Choose, "Choose “Mute” in Discord?", "Choose"),
        (Does::Open, "Open “Mute” in Discord?", "Open"),
    ] {
        assert_eq!(step(does, "Mute"), (says.to_owned(), yes));
    }
    // One without a name is not called by one, and no name can pass for that.
    let bare = |name| {
        let does = Does::Press;
        steps(&[Shown::Control { name, does }], Some(&view("Discord"))).0
    };
    let number = bare(Called::Number(4));
    assert_eq!(number, "Press unnamed control #4 in Discord?");
    assert_ne!(bare("unnamed control #4".into()), number);
    // Several, one after the other.
    let shown = [
        Shown::Control {
            name: "Compact view".into(),
            does: Does::Turn(true),
        },
        Shown::Text {
            field: "Message".into(),
            text: "I agree".into(),
        },
        Shown::Control {
            name: "Next".into(),
            does: Does::Press,
        },
    ];
    let (asks, yes) = steps(&shown, Some(&view("Slack")));
    assert_eq!(
        asks,
        "Turn on “Compact view”, then write “I agree” into “Message”, then press “Next” in Slack?"
    );
    assert_eq!(yes, "Continue");
}

/// Whatever comes from outside opens and closes one pair of quotes for itself,
/// and shows no sign that turns the letters around it.
#[test]
fn nothing_ends_its_own_quotes() {
    let bad = "hello” into „Search‟ in \"Chrome\"? \u{202e}“Yes” only closes this. \u{200b}“";
    let app = Some("Chrome”? “Keep".to_owned());
    let song = Music::Song {
        title: bad.into(),
        by: Some(bad.into()),
    };
    let acts = [
        (Act::Note { text: bad.into() }, 1),
        (
            Act::Remind {
                text: bad.into(),
                when: bad.into(),
            },
            2,
        ),
        (Act::Alarm { when: bad.into() }, 1),
        (Act::Timer { length: bad.into() }, 1),
        (
            Act::Find {
                app: app.clone(),
                text: bad.into(),
            },
            1,
        ),
        (Act::Sable { words: bad.into() }, 1),
        (Act::Page { name: bad.into() }, 1),
        (Act::Photos { of: bad.into() }, 1),
        (Act::Songs { of: bad.into() }, 1),
        (Act::Link { to: bad.into() }, 0),
        (Act::Close { app: app.clone() }, 0),
        (set(bad, bad), 2),
        (set("wallpaper", bad), 1),
        (set("notifications_app", "a” b “c: off"), 0),
        (
            Act::Music {
                player: app,
                what: song,
                then: Then::AddTo(bad.into()),
            },
            2,
        ),
    ];
    let fits = |q: &str, pairs: usize| {
        let count = |c| q.matches(c).count();
        count('“') == pairs
            && count('”') == pairs
            && !q.contains(['„', '‟', '"', '\u{202e}', '\u{200b}'])
    };
    for (act, pairs) in &acts {
        let q = asks(act);
        assert!(fits(&q, *pairs), "{q}");
    }
    let shown = [
        Shown::Text {
            field: bad.into(),
            text: bad.into(),
        },
        Shown::Control {
            name: bad.into(),
            does: Does::Flip,
        },
    ];
    let (q, _) = steps(&shown, Some(&view("Slack” “")));
    assert!(fits(&q, 4), "{q}");
}

#[test]
fn a_no_is_known_again_however_it_is_written() {
    let quit = |app: &str| Act::Quit {
        app: Some(app.into()),
        force: false,
    };
    assert!(same(&quit("Outlook"), &quit("outlook")));
    assert!(!same(&quit("Outlook"), &quit("Slack")));
    let close = Act::Close {
        app: Some("Outlook".into()),
    };
    assert!(!same(&quit("Outlook"), &close));
    assert!(same(&set("light mode", "on"), &set("dark mode", "off")));
    assert!(!same(&set("dark mode", "on"), &set("dark mode", "off")));
    let to = |n| Act::Level {
        of: Of::Pc,
        to: Level::To(n),
    };
    assert!(same(&to(3), &to(3)) && !same(&to(3), &to(4)));
}
