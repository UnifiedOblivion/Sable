use super::*;
use crate::apps::tests::app;

pub(super) fn pc() -> Apps {
    let all = include_str!("../../tests/request_apps.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let (name, exe) = line.split_once('\t').unwrap();
            app(name, exe)
        })
        .collect();
    let running = [
        "Discord",
        "Spotify",
        "chrome",
        "Photoshop",
        "Steam",
        "AppleMusic",
        "Adobe Premiere Pro",
    ];
    Apps::new(all, &running.map(str::to_owned))
}
fn hear(said: &str) -> Option<Vec<Act>> {
    after(said, None)
}
fn after(said: &str, last: Option<&Last>) -> Option<Vec<Act>> {
    let prefs = Preferences::default();
    understand(
        said,
        &Context {
            apps: &pc(),
            prefs: &prefs,
            front: Some("Notepad"),
            last,
        },
    )
}
/// What people ask a model for in words that also move windows, sound and
/// apps. Nothing in here may do a thing on the PC.
const FOR_THE_MODEL: &[&str] = &[
    "Open with a joke about airplanes",
    "Open the letter with a warm greeting",
    "Close the deal with a strong last line",
    "Close with a call to action",
    "Close the gap between these two paragraphs",
    "Quit smoking plan for four weeks",
    "Kill the buzzwords in this text",
    "Stop using passive voice",
    "Stop",
    "Stop it",
    "End this email politely",
    "End it with a question",
    "Shut it down gracefully in one sentence",
    "Start a story about a dragon",
    "Start over with a shorter version of the letter",
    "Run through the main points",
    "Run a marathon plan for beginners",
    "Launch plan for a coffee shop",
    "Turn this into a table",
    "Turn down the invitation politely",
    "Turn it into a haiku",
    "Turn this around and make it positive",
    "Turn up the drama",
    "Make it shorter",
    "Make it louder and more exciting in tone",
    "Make this sound friendlier",
    "Make the introduction bigger and bolder",
    "Make me a workout plan",
    "Lower the reading level",
    "Raise three objections to this plan",
    "Raise the stakes in chapter two",
    "Increase the word count by 20",
    "Reduce this to one sentence",
    "Set the tone to formal",
    "Set a goal for the week",
    "Set it in Paris",
    "Put this in bullet points",
    "Put the verb on the left",
    "Move the last paragraph to the top",
    "Move on to the next topic",
    "Keep it short",
    "Keep the ending on a high note",
    "Play devil's advocate",
    "Play the role of an interviewer",
    "Play a word game with me",
    "Pause for effect in this speech",
    "Skip the introduction and summarize the rest",
    "Skip to the point",
    "Next steps for my project",
    "Repeat after me in Spanish",
    "Shuffle these names: Ann, Bob, Cid",
    "Add a paragraph about safety",
    "Add salt to my recipe",
    "Find the mistakes in this",
    "Find a synonym for happy",
    "Find the answer in it",
    "Search for the meaning of life",
    "Look up the capital of Peru",
    "Mute colors for a living room",
    "Mute the criticism in this review",
    "Bring up the topic of rent gently",
    "Bring this to a close",
    "Show me how to tie a tie",
    "Show me a recipe with eggs",
    "Give me three names for a cat",
    "Tell me how to turn on dark mode",
    "Can you explain how to close a program",
    "Write an email that says I will turn off the lights",
    "Write a note to my neighbor",
    "Translate open the window to German",
    "Turn off Bluetooth when I leave the house",
    "Turn off the wifi unless I'm downloading",
    "Mute everything but Spotify",
    "Quit Discord when the call is over",
    "If Discord is open, close it",
    "Don't close Chrome",
    "Never open Steam again",
    "What would happen if I turned off the firewall",
    "Is it bad to quit Chrome all the time",
    "Why did you close Discord",
    "How loud is a jet engine",
    "How do I make the text bigger",
    "Which is better, Spotify or Apple Music",
    "Open Chrome and find me the cheapest flight to Rome",
    "Open Notepad and type hello",
    "Quit Discord and tell Anna that I am offline",
    "Turn the volume up and tell me a joke",
    "Close the door quietly, she whispered",
    "Restart my career at forty",
    "Lock in the main argument",
    "Sleep advice for new parents",
    "Dim prospects for the economy, summarize",
    "Brighten this paragraph",
    "Dark mode is better for the eyes, agree or disagree",
    "Bluetooth",
    "Discord",
    "Volume of a sphere",
    "Volume one of the series",
    "Undo the damage with an apology",
    "",
    "...",
];
#[test]
fn what_is_meant_for_the_model_does_nothing_here() {
    // Whatever was done before, too: a follow-up is read the same way.
    let done = [
        Act::Open {
            app: "Discord".into(),
        },
        Act::Level {
            of: Of::Pc,
            to: Level::By(10),
        },
        Act::Setting {
            name: "brightness_panel".into(),
            to: "60".into(),
        },
    ];
    let wrong: Vec<_> = FOR_THE_MODEL
        .iter()
        .flat_map(|said| {
            let after = done.iter().map(move |act| {
                let last = Last::of(act);
                (*said, after(said, Some(&last)))
            });
            std::iter::once((*said, hear(said))).chain(after)
        })
        .filter(|(_, acts)| acts.is_some())
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
fn open(app: &str) -> Act {
    Act::Open { app: app.into() }
}
fn quit(app: &str) -> Act {
    Act::Quit {
        app: Some(app.into()),
        force: false,
    }
}
fn level(of: Of, by: i8) -> Act {
    Act::Level {
        of,
        to: Level::By(by),
    }
}
fn close(app: &str) -> Act {
    Act::Close {
        app: Some(app.into()),
    }
}
fn set(name: &str, to: &str) -> Act {
    Act::Setting {
        name: name.into(),
        to: to.into(),
    }
}
fn app_of(name: &str) -> Of {
    Of::App(name.into())
}
/// Every phrase of the table of settings gets there, and nothing else of the
/// PC is changed by one.
#[test]
fn a_setting_is_not_taken_for_something_else() {
    let mut there = 0;
    let mut wrong = vec![];
    for list in [
        include_str!("../../../platform-win/src/tune/heard.tsv"),
        include_str!("../../../platform-win/src/tune/heard_apart.tsv"),
    ] {
        for line in list.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let ids: Vec<&str> = f[1].split('|').collect();
            let Some(acts) = hear(f[0]) else { continue };
            let [act] = acts.as_slice() else {
                wrong.push(format!("{}: {acts:?}", f[0]));
                continue;
            };
            let id = match act {
                Act::Setting { name, .. } => name.as_str(),
                Act::Level { of: Of::Pc, .. } => "volume",
                Act::Mute { of: Of::Pc, .. } => "mute",
                Act::Mute { .. } => "mic_mute",
                Act::Power { kind } => match kind {
                    Power::Lock => "lock",
                    Power::ScreenOff => "screen_off",
                    Power::Sleep => "sleep",
                    Power::Restart => "restart",
                    Power::ShutDown => "shut_down",
                    Power::SignOut => "sign_out",
                    Power::EmptyBin => "recycle_bin",
                },
                Act::Open { app } if app == "Task Manager" => "task_manager",
                // The lines that are no setting are apps, songs and notes.
                _ => "-",
            };
            if ids.contains(&id) {
                there += 1
            } else {
                wrong.push(format!("{}: {act:?}", f[0]))
            }
        }
    }
    println!("{there} settings");
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(there >= 300, "{there}");
}
/// One row of the table is for both ways, and the opposite of what was asked
/// would be the worst answer.
#[test]
fn headphones_are_let_go_when_that_was_asked() {
    for (said, to) in [
        ("Connect my headphones", "headphones"),
        ("Disconnect my headphones", "disconnect headphones"),
    ] {
        assert_eq!(
            hear(said),
            Some(vec![set("bluetooth_connect", to)]),
            "{said}"
        );
    }
    assert_eq!(hear("Unpair my headphones"), None);
}
#[test]
fn several_things_in_one_sentence_are_known_all_or_none() {
    for (said, want) in [
        (
            "Quit Steam, Discord and Epic",
            vec![quit("Steam"), quit("Discord"), quit("Epic Games Launcher")],
        ),
        (
            "Can you open Slack, then turn Spotify down and lock my PC please?",
            vec![
                open("Slack"),
                level(app_of("Spotify"), -10),
                Act::Power { kind: Power::Lock },
            ],
        ),
        (
            "Turn down Spotify and Discord by 20",
            vec![level(app_of("Spotify"), -20), level(app_of("Discord"), -20)],
        ),
        (
            "Turn down Spotify and Discord",
            vec![level(app_of("Spotify"), -10), level(app_of("Discord"), -10)],
        ),
        // "It" is what was named just before.
        (
            "Open Spotify and turn it down",
            vec![open("Spotify"), level(app_of("Spotify"), -10)],
        ),
        (
            "Open Discord and minimize it",
            vec![
                open("Discord"),
                Act::Place {
                    app: Some("Discord".into()),
                    to: Place::Minimized,
                },
            ],
        ),
        ("Discord is frozen, quit it", vec![quit("Discord")]),
        (
            "Next song, next song",
            vec![
                Act::Media {
                    player: None,
                    key: Key::Next,
                };
                2
            ],
        ),
        ("Restart Discord", vec![quit("Discord"), open("Discord")]),
        // A note keeps all that comes after it.
        (
            "Pause the music and remind me to call mom and dad",
            vec![
                Act::Media {
                    player: None,
                    key: Key::Pause,
                },
                Act::Remind {
                    text: "call mom and dad".into(),
                    when: String::new(),
                },
            ],
        ),
        (
            "Take a note: quit Discord and Steam",
            vec![Act::Note {
                text: "quit Discord and Steam".into(),
            }],
        ),
        // One part that is not known leaves all of it to the model.
        ("Quit Discord and write to Anna", vec![]),
        ("Open Slack, Discord and my heart", vec![]),
        ("Quit Discord but not Steam", vec![]),
    ] {
        let got = hear(said).unwrap_or_default();
        assert_eq!(got, want, "{said}");
    }
}
#[test]
fn a_follow_up_goes_on_with_the_last_act() {
    let spotify = level(app_of("Spotify"), -10);
    let bright = set("brightness_panel", "40");
    let night = set("night_light", "on");
    let screen = level(Of::Screen, 10);
    // "It" was something else a moment ago, and 100 may be loud.
    for said in ["Set it to 50", "Change it to full"] {
        assert_eq!(hear(said), None, "{said}");
        assert_eq!(after(said, Some(&Last::of(&night))), None, "{said}");
    }
    for (last, said, want) in [
        (&spotify, "And now louder", level(app_of("Spotify"), 10)),
        (&spotify, "a bit more", level(app_of("Spotify"), -5)),
        (&spotify, "more", spotify.clone()),
        (&spotify, "less", level(app_of("Spotify"), 10)),
        (&spotify, "Do that again", spotify.clone()),
        (&spotify, "and Discord", level(app_of("Discord"), -10)),
        (&spotify, "Turn it up", level(app_of("Spotify"), 10)),
        (&spotify, "Turn the PC up", level(Of::Pc, 10)),
        (&spotify, "undo that", Act::Undo),
        (&spotify, "quit it", quit("Spotify")),
        (&bright, "turn it up a bit", set("brightness_panel", "+5")),
        (&bright, "Turn it down", set("brightness_panel", "-10")),
        (&bright, "Set it to 50", set("brightness_panel", "50")),
        (&screen, "Turn it down", level(Of::Screen, -10)),
        (
            &screen,
            "make it 80 percent",
            Act::Level {
                of: Of::Screen,
                to: Level::To(80),
            },
        ),
        (
            &spotify,
            "set it to 50",
            Act::Level {
                of: app_of("Spotify"),
                to: Level::To(50),
            },
        ),
        (&night, "turn it back off", set("night_light", "off")),
        (&open("Steam"), "and Discord too", open("Discord")),
        (&quit("Discord"), "open it again", open("Discord")),
        (
            &open("Steam"),
            "Close it again",
            Act::Close {
                app: Some("Steam".into()),
            },
        ),
        // Nothing here ever sounds, so it is the PC that is too quiet.
        (&open("Notepad"), "turn it up", level(Of::Pc, 10)),
    ] {
        let got = after(said, Some(&Last::of(last)));
        assert_eq!(got, Some(vec![want]), "{said} after {last:?}");
    }
    let which = Last {
        others: vec!["Discord PTB".into()],
        ..Last::of(&quit("Discord"))
    };
    assert_eq!(
        after("No, the other one", Some(&which)),
        Some(vec![quit("Discord PTB")])
    );
    // With nothing before it none of these means a thing.
    for said in [
        "Do that again",
        "more",
        "the other one",
        "and Discord",
        "quit it",
        "a bit less",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
    // What was asked first is not done again on a word.
    for ask in [
        Act::Power {
            kind: Power::Restart,
        },
        Act::Quit {
            app: Some("Discord".into()),
            force: true,
        },
    ] {
        for said in ["Do that again", "and Steam"] {
            assert_eq!(after(said, Some(&Last::of(&ask))), None, "{said}");
        }
    }
}
/// "It" is the app that was just spoken of. Whatever else is said around it,
/// this is never taken for the PC or for one of its settings.
#[test]
fn it_is_never_the_whole_pc() {
    let last = Last::of(&quit("Discord"));
    let mut known = 0;
    for verb in [
        "open",
        "start",
        "launch",
        "run",
        "close",
        "quit",
        "exit",
        "kill",
        "restart",
        "reopen",
        "minimize",
        "maximize",
        "restore",
        "shut down",
        "turn off",
        "switch to",
        "bring up",
        "show me",
        "hide",
        "go back to",
        "log out of",
        "wake",
        "stop",
    ] {
        for it in ["it", "that", "that one", "that app"] {
            for end in [
                "",
                " again",
                " now",
                " please",
                " up",
                " back up",
                " one more time",
            ] {
                // "Shut it down" as well as "shut down it".
                let apart = verb
                    .split_once(' ')
                    .map(|(a, b)| format!("{a} {it} {b}{end}"));
                for said in [Some(format!("{verb} {it}{end}")), apart]
                    .into_iter()
                    .flatten()
                {
                    let Some(acts) = after(&said, Some(&last)) else {
                        continue;
                    };
                    known += 1;
                    for act in acts {
                        let of = crate::task::app_of(&act);
                        assert_eq!(of, Some("Discord"), "{said}: {act:?}");
                    }
                }
            }
        }
    }
    println!("{known} known");
    assert!(known > 100, "{known}");
}
/// What the paid test of 23 December saw a model get wrong. None of these
/// needs one.
#[test]
fn what_a_model_got_wrong_about_music_is_known_here() {
    let key = |key| Act::Media { player: None, key };
    let music = |what, then| Act::Music {
        player: None,
        what,
        then,
    };
    let add = |list: &str| music(Music::This, Then::AddTo(list.into()));
    let of = |name: &str| music(Music::Artist(name.into()), Then::Play);
    for (said, want) in [
        ("Add this to my Road Trip playlist", add("Road Trip")),
        ("Save the song that's on to Gym", add("Gym")),
        ("Add this song to my Gym playlist please", add("Gym")),
        ("Play this same song over and over", key(Key::RepeatOne)),
        ("Go to two minutes ten in this song", key(Key::Seek(130))),
        ("Skip to 2:10", key(Key::Seek(130))),
        ("Jump to the one minute mark", key(Key::Seek(60))),
        (
            "go to one minute and 5 seconds in the song",
            key(Key::Seek(65)),
        ),
        ("Skip this one", key(Key::Next)),
        (
            "I love this track, remember that I like it",
            key(Key::Favourite(true)),
        ),
        ("add this song to my liked songs", key(Key::Favourite(true))),
        ("Put on some Billie Holiday", of("Billie Holiday")),
        ("play something by Nina Simone", of("Nina Simone")),
        ("Play some music by the Beatles", of("the Beatles")),
        ("Spiel was von Nina Simone", of("Nina Simone")),
        ("Pon algo de Rosalía", of("Rosalía")),
        ("mets quelque chose de Stromae", of("Stromae")),
    ] {
        assert_eq!(hear(said), Some(vec![want]), "{said}");
    }
    let on = Act::Music {
        player: Some("Spotify".into()),
        what: Music::Artist("Nina Simone".into()),
        then: Then::Play,
    };
    assert_eq!(hear("play something by Nina Simone on Spotify"), {
        Some(vec![on])
    });
    // Which list, which song, and is it music at all: nothing to guess at.
    for said in [
        "Add it to my playlist",
        "Put on some Christmas Songs",
        "Put on some Jazz",
        "put on some nice shoes",
        "Pon música de relajación",
        "Add this song to my queue",
        "Add this to Notion",
        "I love this song",
        "Remember that I like this song",
        "Go to two minutes",
        "Go to 20 Minutes",
        "Skip to 2:75",
        "Skip to the point",
        "Go to page two in this document",
        "Save this song title to a list",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
}
/// A playlist or a song is shown where it is called that, in the player that
/// is named, and one that is not here may still have a site.
#[test]
fn music_that_is_to_be_found_is_known_here() {
    let show = |player: Option<&str>, what| {
        Some(vec![Act::Music {
            player: player.map(str::to_owned),
            what,
            then: Then::Show,
        }])
    };
    let play = |player: &str, what| {
        Some(vec![Act::Music {
            player: Some(player.into()),
            what,
            then: Then::Play,
        }])
    };
    let list = |name: &str| Music::Playlist(name.into());
    let song = |title: &str, by: Option<&str>| Music::Song {
        title: title.into(),
        by: by.map(str::to_owned),
    };
    let words = |words: &str| Music::Words(words.into());
    for (said, want) in [
        ("Search for my gym playlist", show(None, list("gym"))),
        (
            "Show me my Road Trip playlist",
            show(None, list("Road Trip")),
        ),
        (
            "Open my gym playlist on Spotify",
            show(Some("Spotify"), list("gym")),
        ),
        (
            "Find the song Blue Harbour",
            show(None, song("Blue Harbour", None)),
        ),
        (
            "search for a song called Blue Harbour by the Lanterns",
            show(None, song("Blue Harbour", Some("the Lanterns"))),
        ),
        (
            "Search Spotify for Queen",
            show(Some("Spotify"), words("Queen")),
        ),
        (
            "Search Spotify for my gym playlist",
            show(Some("Spotify"), list("gym")),
        ),
        (
            "Search for Queen in Spotify",
            show(Some("Spotify"), words("Queen")),
        ),
        (
            "Play Blue Harbour on YouTube Music",
            play("YouTube Music", words("Blue Harbour")),
        ),
        ("Play my gym playlist in TIDAL", play("TIDAL", list("gym"))),
    ] {
        assert_eq!(hear(said), want, "{said}");
    }
    // No player, no list, or no saying which.
    for said in [
        "Search for my playlist",
        "Find a good playlist for running",
        "Show me the song",
        "Play Blue Harbour on the radio",
        "Find my gym clothes",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
}
/// The name somebody chose stands where the question was about it.
#[test]
fn what_was_chosen_stands_in_the_music_that_was_asked_for() {
    let act = |player: Option<&str>, what| Act::Music {
        player: player.map(str::to_owned),
        what,
        then: Then::Play,
    };
    let chosen = |what| task::choose(act(None, what), "Apple Music".into());
    let words = Music::Words("Apple Music".into());
    assert_eq!(chosen(Music::Words("queen".into())), act(None, words));
    assert_eq!(chosen(Music::This), act(Some("Apple Music"), Music::This));
}
/// A setting inside an app is not one of Windows, and the app is not what was
/// asked for either.
#[test]
fn a_setting_inside_an_app_is_left_to_the_app() {
    for said in [
        "Turn on dark mode inside Obsidian",
        "Turn on dark mode in Obsidian",
        "Turn off notifications in Discord",
        "Make the text bigger in Notepad",
        "Switch on dark mode within Slack",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
    assert_eq!(
        hear("Turn on dark mode"),
        Some(vec![set("dark_mode", "dark")])
    );
}
/// Force costs work, so it takes that word and no other.
#[test]
fn only_the_word_force_ends_without_asking_to_save() {
    for (said, force) in [
        ("Force quit Discord", true),
        ("force-close Discord, it's frozen", true),
        ("Kill Discord", false),
        ("Terminate Discord", false),
        ("Quit Discord completely", false),
        ("Close Discord by force quit", false),
    ] {
        let forced = |a: &Act| matches!(a, Act::Quit { force: true, .. });
        let got = hear(said).is_some_and(|acts| acts.iter().any(forced));
        assert_eq!(got, force, "{said}");
    }
    let none = hear("Force quit Winamp").unwrap();
    assert_eq!(
        none,
        [Act::Quit {
            app: Some("Winamp".into()),
            force: true
        }]
    );
    assert_eq!(hear("Quit the Winamp app").unwrap(), [quit("Winamp")]);
}
#[test]
fn a_name_is_never_a_path_or_a_switch() {
    for said in [
        r"Open C:\Windows\System32\calc.exe",
        "Quit ../Discord",
        "Open \"Discord\" --profile",
        "Open file:///C:/x",
        "Open ms-settings:display",
        "Open Discord; quit Steam",
        "Open Discord\nquit Steam",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
    let prefs = Preferences {
        desktop_actions: false,
        ..Default::default()
    };
    let cx = Context {
        apps: &pc(),
        prefs: &prefs,
        front: None,
        last: None,
    };
    assert_eq!(understand("Quit Discord", &cx), None);
}
/// What must not be done is not done, and its opposite was not asked for.
#[test]
fn a_not_never_turns_a_setting_the_other_way() {
    for said in [
        "Don't mute my microphone",
        "Don't unmute my microphone",
        "Please don't mute my microphone",
        "Don't touch the microphone mute switch",
        "Never mute my mic",
        "Don't mute the PC",
        "Never turn on dark mode",
        "Never turn off dark mode",
        "Don't turn on dark mode",
        "Never turn off Wi-Fi",
        "Don't hide the taskbar",
        "Don't empty the recycle bin",
        "Don't cancel the shutdown",
        "Don't lock my PC",
        "Never restart my PC",
        "Turn on Bluetooth and don't mute my microphone",
        "Don't let Discord mute my microphone",
        "Don't turn off Slack notifications",
        "Never stop Discord from starting automatically",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
    // Here it is what the setting is called.
    let never = |name| set(name, "never");
    for (said, act) in [
        ("Don't let my PC fall asleep", never("sleep_time")),
        ("Never go to sleep", never("sleep_time")),
        ("Never turn off the screen", never("screen_off_time")),
        (
            "Never combine taskbar buttons",
            set("taskbar_combine", "never"),
        ),
        ("Turn on do not disturb", set("do_not_disturb", "on")),
        ("Do not disturb on", set("do_not_disturb", "on")),
        (
            "Don't let Discord start with Windows",
            set("startup_apps", "discord: off"),
        ),
        (
            "Don't start Discord with Windows",
            set("startup_apps", "discord: off"),
        ),
    ] {
        assert_eq!(hear(said), Some(vec![act]), "{said}");
    }
}
/// A window that stays open is no program that starts with Windows.
#[test]
fn only_words_for_it_let_an_app_start_with_windows() {
    for said in [
        "Keep the Discord window open",
        "Keep Discord open",
        "Leave the Discord window open",
        "Keep the Discord login window open",
        "Keep the Steam start page open",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
    for (said, to) in [
        ("Let Discord start with Windows", "discord: on"),
        ("Stop Discord from opening at startup", "discord: off"),
        ("Stop Discord from starting automatically", "discord: off"),
        ("Disable Steam at startup", "steam: off"),
    ] {
        assert_eq!(hear(said), Some(vec![set("startup_apps", to)]), "{said}");
    }
}
/// The guide says so: text in quotes is what to write or to look for.
#[test]
fn a_quotation_orders_nothing() {
    for said in [
        "“close Chrome”",
        "\"lock my PC\"",
        "'lock my PC'",
        "please \"mute my microphone\"",
        "„Close Chrome“",
        "«lock my PC»",
        "Close Discord and \"lock my PC\"",
        "\"Close Chrome, and lock my PC\"",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
    let search = |text: &str| Act::Web {
        browser: None,
        what: crate::acts::Web::Search {
            site: Some("Google".into()),
            text: text.into(),
            first: false,
        },
    };
    let whole = "Windows shortcuts and lock my PC";
    let lock = Act::Power { kind: Power::Lock };
    for (said, acts) in [
        (
            "Search Google for \"Windows shortcuts and lock my PC\"",
            vec![search(whole)],
        ),
        (
            "Search Google for “Windows shortcuts and lock my PC”",
            vec![search(whole)],
        ),
        (
            "Search Google for \"cats, dogs and birds\" and lock my PC",
            vec![search("cats, dogs and birds"), lock],
        ),
        (
            "Close Discord and search Google for \"cats and dogs\"",
            vec![close("Discord"), search("cats and dogs")],
        ),
    ] {
        assert_eq!(hear(said), Some(acts), "{said}");
    }
}
/// What comes last can take it back. Only a reason to do it is no request.
#[test]
fn a_reason_against_it_is_heard() {
    for said in [
        "Close Chrome, I'm using it",
        "Close Chrome, I'm still using it",
        "Quit Discord, I'm still on a call",
        "Close Chrome, I'm joking",
        "Close Chrome, I'm not done",
        "Quit Photoshop, it's not finished",
        "Close Chrome, it has my work in it",
        "Quit Discord, because I said so",
    ] {
        assert_eq!(hear(said), None, "{said}");
    }
    for said in [
        "Close Discord, it's frozen",
        "Close Discord, it's not responding",
        "Close Discord, I'm done with it",
        "Close Discord, because it's too loud",
    ] {
        assert_eq!(hear(said), Some(vec![close("Discord")]), "{said}");
    }
    assert!(hear("Mute Discord, I'm on a call").is_some());
    assert_eq!(hear("Quit Discord, I'm on a call"), None);
}
/// The guide says so for every request, and not only for those of a model.
#[test]
fn a_letter_is_no_request() {
    let long = format!(
        "Close Discord and take a note {}",
        "abcdefghijkl ".repeat(330)
    );
    assert!(long.split_whitespace().count() < LONGEST);
    assert_eq!(hear(&long), None);
}
/// Design 7 gives the reader a millisecond. A debug build on a busy PC has
/// ten times that.
#[test]
fn it_takes_no_time() {
    let apps = pc();
    let prefs = Preferences::default();
    let cx = Context {
        apps: &apps,
        prefs: &prefs,
        front: None,
        last: None,
    };
    let lines: Vec<&str> = include_str!("../../tests/requests.tsv")
        .lines()
        .skip(1)
        .filter_map(|l| l.split('\t').nth(1))
        .collect();
    understand("Turn on dark mode", &cx);
    let mut times: Vec<_> = lines
        .iter()
        .map(|said| {
            let start = std::time::Instant::now();
            std::hint::black_box(understand(said, &cx));
            (start.elapsed(), *said)
        })
        .collect();
    times.sort();
    let (half, most) = (times[times.len() / 2], times[times.len() - 1]);
    println!("half within {:?}, the longest {most:?}", half.0);
    assert!(half.0.as_millis() < 10, "{half:?}");
}
