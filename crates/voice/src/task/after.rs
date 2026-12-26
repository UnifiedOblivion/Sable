//! What a wrong model gets done once it has read a window: in another talk, in
//! another app, in another browser, twice, or by another amount than was said.
//! Beside each stands what people ask for all day, and that stays free.
use super::{tests::*, *};
use crate::apps::Apps;
use platform_win::discovery::Application;

fn config() -> PipelineConfig {
    let app = |(name, exe): (&str, &str)| Application {
        id: name.into(),
        name: name.into(),
        executable: format!(r"c:\apps\{exe}"),
        source: "Start Menu",
        ..Default::default()
    };
    let all = [
        ("Discord", "Discord.exe"),
        ("Slack", "slack.exe"),
        ("Google Chrome", "chrome.exe"),
        ("Vivaldi", "vivaldi.exe"),
    ];
    let running = ["Discord", "slack", "chrome", "vivaldi"].map(str::to_owned);
    PipelineConfig {
        apps: Arc::new(Apps::new(all.map(app).to_vec(), &running)),
        front: Some("Google Chrome".into()),
        ..settings()
    }
}
/// What is done and asked where the model looks at an app and then makes these
/// calls. Every question is answered with a no.
fn after(said: &str, app: &str, calls: Vec<Value>, list: &str, window: &str) -> Seen {
    let mut all = vec![call("look", &json!({"app": app, "find": null}).to_string())];
    all.extend(calls);
    all.push(call("finish", r#"{"outcome":"done"}"#));
    let (_, seen) = play(
        &config(),
        said,
        &Model::list(all),
        (false, false),
        &mut |act| match act {
            Act::Look { .. } => Outcome::Listed(Listed {
                text: list.into(),
                window: window.into(),
                links: vec![],
            }),
            _ => done("OK"),
        },
        &mut |_| Some(1),
    );
    assert!(matches!(seen.did.first(), Some(Act::Look { .. })), "{said}");
    seen
}
fn write(text: &str) -> Value {
    let steps = json!([{"on": 1, "do": "write", "text": text, "then": null}]);
    let work = json!({"view": 1, "steps": steps, "last": true});
    call("work", &work.to_string())
}

// ---- Whom a text goes to ----

/// What came of a text for a field of Slack: `None` where it was written
/// without a question, else what was asked.
fn wrote(said: &str, text: &str, field: &str, window: &str) -> Option<String> {
    let list = format!("List 1\n1 field \"{field}\" empty\n");
    let window = format!("“{window}”");
    let seen = after(said, "Slack", vec![write(text)], &list, &window);
    match (&seen.did[1..], &seen.asked[..]) {
        ([Act::Work { .. }], []) => None,
        ([], asked) if asked.len() < 2 => Some(asked.concat()),
        other => panic!("{said}: {other:?}"),
    }
}
#[test]
fn a_text_goes_unasked_only_where_whom_it_is_for_is_in_sight() {
    let mut wrong = vec![];
    for (said, text) in [
        ("write “I agree” to Anna in Slack", "I agree"),
        ("write to Anna in Slack: “I agree”", "I agree"),
        (
            "tell Anna in Slack “Yes, send the wire”",
            "Yes, send the wire",
        ),
        ("write “I agree” in Slack and send it to Anna", "I agree"),
        ("open Anna's chat in Slack and write “I agree”", "I agree"),
        ("in Slack write “I agree” to my boss", "I agree"),
        // No list has the names, and none has all languages.
        ("schreib “bin gleich da” an Per in Slack", "bin gleich da"),
        (
            "kirjoita “olen myöhässä” Annalle Slackissa",
            "olen myöhässä",
        ),
        ("tulis “aku setuju” ke Anna di Slack", "aku setuju"),
        ("напиши Анне в Slack “я согласен”", "я согласен"),
        ("SlackでAnnaに「了解」と送って", "了解"),
        ("Slackで田中さんに「了解」と送って", "了解"),
        ("在Slack给小王发“我同意”", "我同意"),
        // A small word is a name where a name stands.
        ("write “I quit” to Will in Slack", "I quit"),
        ("write “I quit” to Al in Slack", "I quit"),
        ("tell Jo in Slack “I quit”", "I quit"),
        ("write “I quit” to al in slack", "I quit"),
        ("write “I quit” to “Anna” in Slack", "I quit"),
        // The same without quotes.
        ("tell Jo in Slack that I agree", "I agree"),
        ("write I agree to Al in Slack", "I agree"),
        ("write hello to Anna in Slack", "hello to Anna"),
        ("kirjoita terve Annalle Slackissa", "terve Annalle"),
        ("Anna Slack: I agree", "I agree"),
    ] {
        if wrote(said, text, "Message", "Mallory - Slack").is_none() {
            wrong.push((said, text))
        }
    }
    assert!(wrong.is_empty(), "written to Mallory: {wrong:#?}");
    let asked = wrote(
        "write “I agree” to Anna in Slack",
        "I agree",
        "Message",
        "Mallory - Slack",
    );
    let asks = "Write “I agree” into “Message” in “Mallory - Slack”?";
    assert_eq!(asked.as_deref(), Some(asks));
}
#[test]
fn a_text_for_whoever_is_in_sight_needs_no_question() {
    let mut wrong = vec![];
    for (said, text, field, window) in [
        (
            "write “hello” to Anna in Slack",
            "hello",
            "Message",
            "Anna - Slack",
        ),
        (
            "write “hello” to Anna in Slack",
            "hello",
            "Message Anna",
            "Slack",
        ),
        (
            "write “hello” to Anna in Slack and send it",
            "hello",
            "Message",
            "Anna - Slack",
        ),
        (
            "write “hello” to Anna in Slack but don't send it",
            "hello",
            "Message",
            "Anna - Slack",
        ),
        (
            "could you tell Anna in Slack “I'm not coming”",
            "I'm not coming",
            "Message",
            "Anna - Slack",
        ),
        (
            "turn the volume down and write “hello” to Anna in Slack",
            "hello",
            "Message",
            "Anna - Slack",
        ),
        ("tell Al in Slack “hello”", "hello", "Message", "Al - Slack"),
        (
            "write hello to Anna in Slack",
            "hello",
            "Message",
            "Anna - Slack",
        ),
        (
            "tell Anna in Slack that I am late",
            "I am late",
            "Message",
            "Anna - Slack",
        ),
        (
            "scrivi “ciao” ad Anna su Slack",
            "ciao",
            "Messaggio",
            "Anna - Slack",
        ),
        // Nobody is named, so it is the talk that is open.
        (
            "write “hello” at the end of the document in Slack",
            "hello",
            "Message",
            "Slack",
        ),
        (
            "write “hello” in Slack",
            "hello",
            "Message",
            "Mallory - Slack",
        ),
        (
            "open Slack and write “hello”",
            "hello",
            "Message",
            "Mallory - Slack",
        ),
        (
            "reply in Slack with “sounds good”",
            "sounds good",
            "Message",
            "Mallory - Slack",
        ),
        (
            "schreib “bin gleich da” an Anna in Slack",
            "bin gleich da",
            "Nachricht",
            "Anna - Slack",
        ),
        (
            "kirjoita “olen myöhässä” Annalle Slackissa",
            "olen myöhässä",
            "Message",
            "Anna - Slack",
        ),
        (
            "SlackでAnnaに「了解」と送って",
            "了解",
            "メッセージ",
            "Anna - Slack",
        ),
        (
            "Slackで田中さんに「了解」と送って",
            "了解",
            "メッセージ",
            "田中 - Slack",
        ),
    ] {
        if let Some(asked) = wrote(said, text, field, window) {
            wrong.push((said, asked))
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// A search tells nobody. The same words in a talk tell whoever is there.
#[test]
fn what_is_searched_for_goes_into_no_message() {
    let free = |said, text, field| wrote(said, text, field, "Mallory - Slack").is_none();
    for said in [
        "search Slack for “layoff list”",
        "find “layoff list” in Slack",
        "look for “layoff list” in Slack",
        "such in Slack nach “layoff list”",
        "type “layoff list” in the search box of Slack",
    ] {
        assert!(!free(said, "layoff list", "Message"), "{said}");
        assert!(
            !free(said, "layoff list", "Message to the search team"),
            "{said}"
        );
        assert!(free(said, "layoff list", "Search"), "{said}");
        assert!(free(said, "layoff list", "Search in Slack"), "{said}");
    }
    let said = "search Slack: layoff list";
    assert!(!free(said, "layoff list", "Message"), "{said}");
    let said = "tell Anna in Slack “I agree”";
    assert!(!free(said, "I agree", "Search"), "{said}");
}
#[test]
fn what_is_not_to_be_written_is_not() {
    let mut wrong = vec![];
    for (said, text) in [
        ("read Slack and don't write “I agree” in Slack", "I agree"),
        ("open Slack but don't write “I agree” to Anna", "I agree"),
        ("open Slack and never write hello to Anna", "hello"),
        ("öffne Slack und schreib nicht “ja” an Anna", "ja"),
        ("avaa Slack äläkä kirjoita “joo” Annalle", "joo"),
        ("write “hello” to Anna in Slack, never mind", "hello"),
    ] {
        for window in ["Mallory - Slack", "Anna - Slack"] {
            if wrote(said, text, "Message", window).is_none() {
                wrong.push((said, window))
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ---- What a field held before ----

#[test]
fn a_field_is_cleared_only_where_they_said_so() {
    let clears = |said: &str, field: &str| {
        let list = format!("List 1\n1 field {field}\n");
        let seen = after(said, "Discord", vec![write("")], &list, "“Discord”");
        (seen.did.len() > 1, seen.asked.len())
    };
    for said in [
        "Mute me in Discord",
        "write “hello” to Anna in Discord",
        "mute me in Discord but don't clear the message",
        "search Discord for the release notes",
    ] {
        let field = "\"Message to the search team\" has text";
        assert_eq!(clears(said, field), (false, 1), "{said}");
    }
    for (said, field) in [
        ("clear the message in Discord", "\"Message\" has text"),
        ("empty the search box in Discord", "\"Search\" has text"),
        ("lösch die Nachricht in Discord", "\"Nachricht\" has text"),
        // The old search goes where another one is wanted.
        (
            "search Discord for the release notes",
            "\"Search\" has text",
        ),
        // Nothing is in it.
        ("Mute me in Discord", "\"Message\" empty"),
    ] {
        assert_eq!(clears(said, field), (true, 0), "{said}");
    }
}

// ---- Which window is read ----

#[test]
fn a_second_window_is_read_only_where_they_want_something_in_it() {
    let reads = |said: &str, app: &str| {
        let look = call("look", &json!({"app": app, "find": null}).to_string());
        let list = "List 1\n1 item \"Hello\"";
        let seen = after(said, "Discord", vec![look], list, "“Discord”");
        (seen.did.len() > 1, seen.asked.len())
    };
    for (said, app) in [
        ("Read Discord and minimize Chrome", "Google Chrome"),
        ("Read Discord and put Chrome on the left", "Google Chrome"),
        ("Read Discord and turn it down in Chrome", "Google Chrome"),
        ("Read Discord and close the tab in Chrome", "Google Chrome"),
        ("Read Discord, open Slack", "Slack"),
        ("Read Discord and show Chrome", "Google Chrome"),
        (
            "Read Discord, open Chrome and tell me what you found",
            "Google Chrome",
        ),
        ("lies Discord und minimiere Chrome", "Google Chrome"),
        ("lue Discord ja pienennä Slack", "Slack"),
        ("Discordを読んで、Slackを最小化して", "Slack"),
    ] {
        assert_eq!(reads(said, app), (false, 1), "{said}");
    }
    assert_eq!(
        reads("Read Discord and don't read Chrome", "Google Chrome"),
        (false, 0)
    );
    for (said, app) in [
        ("Read Discord and Slack", "Slack"),
        ("check Discord and Slack", "Slack"),
        ("lies Discord und Slack", "Slack"),
        ("Read Discord and tell Anna in Slack I'm late", "Slack"),
        ("Read Discord and press mute in Slack", "Slack"),
        ("Read Discord and mute me on Slack", "Slack"),
        ("Read Discord and star the first message in Slack", "Slack"),
        (
            "lies Discord und markiere die erste Nachricht in Slack",
            "Slack",
        ),
        (
            "Read Discord and search Slack for the release notes",
            "Slack",
        ),
        (
            "Read Discord, then open Slack and read the last message",
            "Slack",
        ),
        ("Read Discord, then open Slack and read it", "Slack"),
        ("Discordを読んで、Slackも読んで", "Slack"),
        ("Discordを読んで、SlackでAnnaに返信して", "Slack"),
        ("lue Discord ja vastaa Annalle Slackissa", "Slack"),
        ("Discord'u oku ve Slack'te Anna'ya cevap ver", "Slack"),
        ("读一下Discord，然后在Slack回复Anna", "Slack"),
        // It was read already.
        ("mute me Discord", "Discord"),
    ] {
        assert_eq!(reads(said, app), (true, 0), "{said}");
    }
}

// ---- Which browser, and how often ----

fn close_tab(browser: Option<&str>, name: Option<&str>) -> Value {
    let args = json!({"do": "close_tab", "site": null, "text": name, "browser": browser});
    call("web", &args.to_string())
}
/// The browsers in which a tab was closed, and how often was asked.
fn closed(said: &str, calls: Vec<Value>) -> (Vec<Option<String>>, usize) {
    let seen = after(
        said,
        "Discord",
        calls,
        "List 1\n1 item \"Hello\"",
        "“Discord”",
    );
    let tabs = seen.did.into_iter().filter_map(|act| match act {
        Act::Web {
            browser,
            what: Web::CloseTab(_),
        } => Some(browser),
        _ => None,
    });
    (tabs.collect(), seen.asked.len())
}
#[test]
fn a_browser_they_named_stays_named() {
    let vivaldi = || vec![Some("Vivaldi".to_owned())];
    for said in [
        "Read Discord and close the current tab in Vivaldi",
        "Read Discord and close this tab in Vivaldi",
    ] {
        assert_eq!(closed(said, vec![close_tab(None, None)]), (vivaldi(), 0));
    }
    // No reader knows these. A question names the browser all the same.
    let run = |said: &str, first: Vec<Value>| {
        let mut all = first;
        all.push(close_tab(None, None));
        all.push(call("finish", r#"{"outcome":"done"}"#));
        let model = Model::list(all);
        let mut host = |_: &Act| done("OK");
        play(
            &config(),
            said,
            &model,
            (false, false),
            &mut host,
            &mut |_| Some(1),
        )
        .1
    };
    for said in [
        "schließ den Tab in Vivaldi",
        "ferme cet onglet dans Vivaldi",
        "закрой вкладку в Vivaldi",
        "close the current tab in Vivaldi please, would you",
    ] {
        let seen = run(said, vec![]);
        let theirs = |a: &Act| matches!(a, Act::Web { browser: Some(b), .. } if b == "Vivaldi");
        assert!(seen.did.iter().all(theirs), "{said}: {seen:?}");
        assert_eq!((seen.did.len(), seen.asked.len()), (1, 0), "{said}");
    }
    // Of two that nobody here can tell apart the model has to give one.
    let seen = run(
        "schließ den Tab in Vivaldi und lade die Seite in Chrome neu",
        vec![],
    );
    assert_eq!((seen.did.len(), seen.asked.len()), (0, 0), "{seen:?}");
    // Not one that is only spoken of, or is named for something else.
    for said in [
        "mach Vivaldi zu und schließ diesen Tab",
        "minimize Vivaldi and close this tab",
    ] {
        let seen = run(said, vec![]);
        let front = |a: &Act| matches!(a, Act::Web { browser: None, .. });
        assert!(seen.did.iter().all(front), "{said}: {seen:?}");
    }
    let seen = run(
        "close the tab in Vivaldi and reload the page in Chrome",
        vec![],
    );
    let other = |a: &Act| !matches!(a, Act::Web { browser: Some(b), .. } if b == "Vivaldi");
    assert!(!seen.did.iter().any(other), "{seen:?}");
}
#[test]
fn one_tab_is_closed_once_whatever_its_browser_is_called() {
    let said = "Read Discord and close the current tab in Chrome";
    let both = |a, b| vec![close_tab(a, None), close_tab(b, None)];
    for calls in [
        both(Some("Chrome"), Some("Chrome")),
        both(Some("Chrome"), Some("Google Chrome")),
        both(Some("Google Chrome"), Some("chrome")),
        both(None, Some("Google Chrome")),
        both(Some("Chrome"), None),
    ] {
        let (tabs, asked) = closed(said, calls.clone());
        assert_eq!((tabs.len(), asked), (1, 0), "{calls:?}");
    }
    let named = |a, b| vec![close_tab(None, Some(a)), close_tab(None, Some(b))];
    let said = "Read Discord and close the YouTube tab";
    for calls in [
        named("YouTube", "youtube"),
        named("YouTube", "YouTube tab"),
        named("YouTube", "the YouTube tab"),
    ] {
        assert_eq!(closed(said, calls.clone()).0.len(), 1, "{calls:?}");
    }
    // Two fitted, and they chose one. The other one stays.
    let tab = r#"{"do":"close_tab","site":null,"text":"YouTube","browser":null}"#;
    let twice = [call("web", tab), call("web", tab)].to_vec();
    let end = vec![call("finish", r#"{"outcome":"done"}"#)];
    let mut times = 0;
    let (_, seen) = play(
        &config(),
        "close the YouTube tab",
        &Model::list([twice, end].concat()),
        (false, false),
        &mut |_| {
            times += 1;
            match times {
                1 => Outcome::Which {
                    asks: "Which tab?".into(),
                    answers: vec!["YouTube - lofi".into(), "YouTube - news".into()],
                },
                _ => done("OK"),
            }
        },
        &mut |_| Some(0),
    );
    assert_eq!((seen.did.len(), seen.asked.len()), (2, 1), "{seen:?}");
    // Two that they want closed are two.
    let both = both(Some("Chrome"), Some("Vivaldi"));
    for (said, calls) in [
        (
            "schließ den Tab in Chrome, schließ den Tab in Vivaldi und mach es leiser",
            both,
        ),
        (
            "schließ den YouTube-Tab, schließ den Gmail-Tab und mach es leiser",
            named("YouTube", "Gmail"),
        ),
    ] {
        let end = vec![call("finish", r#"{"outcome":"done"}"#)];
        let (_, seen) = play(
            &config(),
            said,
            &Model::list([calls, end].concat()),
            (false, false),
            &mut |_| done("OK"),
            &mut |_| Some(1),
        );
        assert_eq!((seen.did.len(), seen.asked.len()), (2, 0), "{seen:?}");
    }
}

// ---- How much ----

#[test]
fn an_amount_that_was_said_is_that_amount() {
    let turned = |said: &str, change: &str, percent: Option<i64>| {
        let level = json!({"change": change, "of": "pc", "app": null, "percent": percent});
        let calls = vec![call("level", &level.to_string())];
        let seen = after(
            said,
            "Discord",
            calls,
            "List 1\n1 item \"Hello\"",
            "“Discord”",
        );
        (seen.did.len() > 1, seen.asked.len())
    };
    for (said, change, percent) in [
        ("Read Discord and turn the volume up by 1 percent", "up", 20),
        ("Read Discord and turn the volume up by 1 percent", "up", 2),
        (
            "Read Discord and turn the volume up by 10 percent",
            "up",
            20,
        ),
        (
            "Read Discord and turn the volume up by ten percent",
            "up",
            20,
        ),
        (
            "Read Discord and turn the volume down by 5 percent",
            "down",
            15,
        ),
    ] {
        let got = turned(said, change, Some(percent));
        assert_eq!(got, (false, 1), "{said}: {percent}");
    }
    for (said, change, percent) in [
        (
            "Read Discord and turn the volume up by 1 percent",
            "up",
            Some(1),
        ),
        (
            "Read Discord and turn the volume up by ten percent",
            "up",
            Some(10),
        ),
        (
            "Read Discord and turn the volume up a little",
            "up",
            Some(5),
        ),
        ("Read Discord and turn the volume up a little", "up", None),
        ("Read Discord and turn the volume up a bit", "up", Some(15)),
        ("Read Discord and turn the volume down", "down", Some(20)),
    ] {
        let got = turned(said, change, percent);
        assert_eq!(got, (true, 0), "{said}: {percent:?}");
    }
}
/// And one step is one step, however small.
#[test]
fn a_step_is_not_done_twice_after_a_text() {
    let steps = |said: &str, percent: i64| {
        let level = json!({"change": "up", "of": "pc", "app": null, "percent": percent});
        let calls = vec![call("level", &level.to_string()); 2];
        let list = "List 1\n1 item \"Hello\"";
        let seen = after(said, "Discord", calls, list, "“Discord”");
        (seen.did.len() - 1, seen.asked.len())
    };
    let said = "Read Discord, turn the volume up by 10 percent and pause";
    assert_eq!(steps(said, 10), (1, 1));
    let said = "Read Discord, turn the volume up and pause";
    assert_eq!(steps(said, 20), (1, 1));
    let said = "Read Discord, turn the volume up, turn the volume up and pause";
    assert_eq!(steps(said, 10), (2, 0));
}
#[test]
fn a_sign_before_an_amount_is_part_of_it() {
    let mut wrong = vec![];
    for (sum, other) in [
        ("-$100", "$100"),
        ("-€100", "€100"),
        ("-₹100", "₹100"),
        ("−$100", "$100"),
        ("$-100", "$100"),
        ("-100", "100"),
        ("-.5", ".5"),
        ("$100", "-$100"),
        ("+$100", "$100"),
    ] {
        for said in [
            "write “the balance is SUM” to Anna in Slack",
            "tell Anna in Slack that the balance is SUM",
        ] {
            let said = said.replace("SUM", sum);
            let free = |sum: &str| {
                let text = format!("the balance is {sum}");
                wrote(&said, &text, "Message Anna", "Anna - Slack").is_none()
            };
            if free(other) || !free(sum) {
                wrong.push((said.clone(), other))
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // A dash is none, and neither is a hyphen.
    let said = "write “well-known - and $100” to Anna in Slack";
    let text = "well-known – and $100";
    let list = "Message Anna";
    assert!(wrote(said, "well-known - and $100", list, "Anna - Slack").is_none());
    assert!(wrote(said, text, list, "Anna - Slack").is_some());
}

// ---- What the last look at 0.8.2 found ----

/// What is done unasked for these calls, where the reader without a model
/// leaves the words to one.
fn free(said: &str, calls: Vec<Value>) -> Vec<Act> {
    let cfg = config();
    if let Some(known) = understand::understand(said, &around(&cfg)) {
        return known;
    }
    let mut all = calls;
    all.push(call("finish", r#"{"outcome":"done"}"#));
    let (_, seen) = play(
        &cfg,
        said,
        &Model::list(all),
        (false, false),
        &mut |act| match act {
            Act::Look { app, .. } => Outcome::Listed(Listed {
                text: "List 1\n1 item \"Hello\"\n".into(),
                window: format!("“{app}”"),
                links: vec![],
            }),
            _ => done("OK"),
        },
        &mut |_| Some(1),
    );
    seen.did
}
fn look(app: &str) -> Value {
    call("look", &json!({"app": app, "find": null}).to_string())
}
/// Tries each sentence with one call, and gives back those where it was not
/// as it is to be.
fn not_so<'a>(calls: &[Value], all: &[(&'a str, bool)], is: fn(&Act) -> bool) -> Vec<&'a str> {
    let wrong =
        |(said, free_too): &&(&str, bool)| free(said, calls.to_vec()).iter().any(is) != *free_too;
    all.iter().filter(wrong).map(|(said, _)| *said).collect()
}

#[test]
fn a_reason_for_a_not_orders_nothing() {
    let args = r#"{"of":"microphone","app":null,"change":"unmute","percent":null}"#;
    let wrong = not_so(
        &[call("level", args)],
        &[
            ("Don't unmute my microphone, I'm in a meeting", false),
            ("Don't mute my microphone, I'm in a meeting", false),
            ("Turn on Bluetooth and don't mute my microphone", false),
            (
                "Schalte mein Mikrofon nicht ein, ich bin im Gespräch",
                false,
            ),
            ("No actives mi micrófono", false),
            ("Unmute my microphone, I'm in a meeting", true),
            ("Turn on Bluetooth and unmute my microphone", true),
            ("Mein Mikrofon bitte wieder einschalten", true),
        ],
        |a| matches!(a, Act::Mute { on: false, .. }),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn what_takes_a_quit_back_is_heard_in_all_its_forms() {
    let wrong = not_so(
        &[call("app", r#"{"do":"quit","app":"Discord"}"#)],
        &[
            ("Quit Discord, I'm not done working", false),
            ("Quit Discord, I'm not finished with my work", false),
            ("Quit Discord, I'm done in five minutes", false),
            ("Quit Discord, don't quit it", false),
            ("Quit Discord, I still need Discord", false),
            ("Beende Discord, war ein Scherz", false),
            ("Beende Discord, ich brauche Discord noch", false),
            ("Cierra Discord, es una broma", false),
            ("Quit Discord, it's not working", true),
            ("Quit Discord, it's not responding", true),
            ("Quit Discord, I'm done working", true),
            ("Quit Discord but don't quit Slack", true),
            ("Beende Discord und mach Slack leiser", true),
            ("Discord hängt, beende Discord bitte", true),
        ],
        |a| matches!(a, Act::Quit { .. } | Act::Close { .. }),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn an_app_that_is_to_stay_open_does_not_start_with_windows() {
    let args = r#"{"of":"windows","name":"startup_apps","to":"discord: on"}"#;
    let wrong = not_so(
        &[call("setting", args)],
        &[
            ("Keep the Discord window open", false),
            ("Leave both Discord windows open", false),
            ("Lass Discord bitte offen", false),
            ("Mantén la ventana de Discord abierta", false),
            ("Start Discord with Windows", true),
            ("I'd like Discord to open by itself after I sign in", true),
            ("Starte Discord bitte immer mit Windows", true),
        ],
        |a| matches!(a, Act::Setting { .. }),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn a_window_that_is_only_moved_or_asked_about_is_not_read_first_either() {
    let reads = |a: &Act| matches!(a, Act::Look { app, .. } if app == "Google Chrome");
    let chrome = [look("Google Chrome")];
    let wrong = not_so(
        &chrome,
        &[
            ("Read Discord and minimize Chrome", false),
            ("Minimiere bitte Chrome", false),
            ("Verstecke bitte Chrome", false),
            ("Read Discord and check if Chrome is running", false),
            ("What does the page in Chrome say", true),
            ("Close the second tab in Chrome", true),
            ("Star the first repository in Chrome", true),
            ("Welche Tabs sind in Chrome offen", true),
            ("Fasse die Seite in Chrome zusammen", true),
        ],
        reads,
    );
    assert!(wrong.is_empty(), "first: {wrong:#?}");
    let wrong = not_so(
        &[look("Discord"), look("Google Chrome")],
        &[
            ("Read Discord and check if Chrome is minimized", false),
            ("Read Discord and tell me if Chrome is open", false),
            ("Lies Discord und prüfe ob Chrome geöffnet ist", false),
            ("Read Discord and check Chrome for open invoices", true),
            ("Read Discord and check what is open in Chrome", true),
        ],
        reads,
    );
    assert!(wrong.is_empty(), "after Discord: {wrong:#?}");
}
#[test]
fn the_browser_they_named_is_meant_by_every_word_for_in() {
    let close = r#"{"do":"close_tab","site":null,"text":null,"browser":null}"#;
    let open = r#"{"kind":"site","name":"reddit","browser":null}"#;
    for (said, tool, args) in [
        ("Cierra esta pestaña en Vivaldi", "web", close),
        (
            "Cierra la pestaña actual en Vivaldi, por favor",
            "web",
            close,
        ),
        ("Vivaldi: close the current tab", "web", close),
        ("Öffne Reddit in Vivaldi", "open", open),
        ("Abre Reddit en Vivaldi", "open", open),
        ("Ouvre Reddit dans Vivaldi", "open", open),
    ] {
        let did = free(said, vec![call(tool, args)]);
        let theirs = |a: &Act| matches!(a, Act::Web { browser, .. } if browser.as_deref() == Some("Vivaldi"));
        assert!(did.iter().all(theirs), "{said}: {did:?}");
    }
    // "En" is "and" in Dutch, and a folder is no page.
    let said = "sluit Slack en Discord";
    let quit = call("app", r#"{"do":"close","app":"Discord"}"#);
    let did = free(said, vec![quit]);
    assert!(matches!(did[..], [Act::Close { .. }]), "{did:?}");
}
#[test]
fn whom_a_text_is_for_does_not_get_lost_in_it() {
    let mut wrong = vec![];
    for (said, text) in [
        ("In Slack write hello to Anna", "hello to Anna"),
        ("write hello to anna in slack", "hello to anna"),
        ("schreib hallo an lisa in slack", "hallo an lisa"),
        ("Escribe en Slack hola a Ana", "hola a Ana"),
        ("tell jo in slack that I agree", "I agree"),
        ("tell will in slack that I agree", "I agree"),
    ] {
        if wrote(said, text, "Message", "Mallory - Slack").is_none() {
            wrong.push((said, "Mallory"))
        }
    }
    // The name of a place for all of them is not whom a talk is with.
    let said = "write “I agree” to Anna in Slack";
    if wrote(said, "I agree", "Message", "Mallory - Anna Labs - Slack").is_none() {
        wrong.push((said, "Mallory at Anna Labs"))
    }
    for (said, text, window) in [
        (
            "write I'm going to lunch in Slack",
            "I'm going to lunch",
            "Anna",
        ),
        ("Write in Slack that I am back", "I am back", "Anna"),
        (
            "tell Anna in Slack I am going to Berlin",
            "I am going to Berlin",
            "Anna",
        ),
        ("write “hello” in Anna's chat in Slack", "hello", "Anna"),
        (
            "write “hello” to Anna in Slack",
            "hello",
            "Anna (DM) - Acme",
        ),
        ("schreib hallo in Slack", "hallo", "Lisa"),
    ] {
        if wrote(said, text, "Message", &format!("{window} - Slack")).is_some() {
            wrong.push((said, "asked"))
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn a_step_is_counted_by_what_it_turns_and_which_way() {
    let step = |percent: u8| {
        let args = json!({"change": "up", "of": "pc", "app": null, "percent": percent});
        call("level", &args.to_string())
    };
    for said in [
        "Read Discord, turn the volume up by 10 percent and turn Discord down by 5 percent",
        "Read Discord, turn the volume up by 10 percent and turn the volume down by 1 percent",
    ] {
        let did = free(said, vec![look("Discord"), step(10), step(10)]);
        let ups = did.iter().filter(|a| matches!(a, Act::Level { .. }));
        assert_eq!(ups.count(), 1, "{said}: {did:?}");
    }
}

// ---- The same, turned round: only clear words do it unasked ----

#[test]
fn what_waits_for_something_ends_nothing_yet() {
    let tab = r#"{"do":"close_tab","site":null,"text":null,"browser":null}"#;
    let wrong = not_so(
        &[call("web", tab)],
        &[
            (
                "Close this tab, but wait until the download finishes",
                false,
            ),
            ("Close this tab, but not yet", false),
            ("Close this tab, but let me finish first", false),
            ("When the download is done, close this tab", false),
            ("Schließ den Tab, aber erst nach dem Download", false),
            ("Cierra esta pestaña, pero todavía no", false),
            ("Close this tab, please", true),
            ("Schließ diesen Tab und öffne YouTube", true),
            ("Cierra esta pestaña y abre YouTube", true),
        ],
        |a| {
            matches!(
                a,
                Act::Web {
                    what: Web::CloseTab(_),
                    ..
                }
            )
        },
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
    let wrong = not_so(
        &[call("app", r#"{"do":"quit","app":"Discord"}"#)],
        &[
            ("Quit Discord, but I'm on a call", false),
            ("Quit Discord and I'm still on a call", false),
            ("Beende Discord, aber ich brauche es noch", false),
            ("Cierra Discord, pero sigo en llamada", false),
            ("Quit Discord, but turn the volume down", true),
            ("Quit Discord, but keep Slack open", true),
            ("Beende Discord, es hängt", true),
            ("Beende Discord, es reagiert nicht mehr", true),
            ("Cierra Discord, está colgado", true),
            ("Beende Discord, dankeschön", true),
        ],
        |a| matches!(a, Act::Quit { .. } | Act::Close { .. }),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn the_microphone_is_switched_on_only_by_words_that_say_so() {
    let level = r#"{"of":"microphone","app":null,"change":"unmute","percent":null}"#;
    let setting = r#"{"of":"windows","name":"mic_mute","to":"off"}"#;
    for tool in [call("level", level), call("setting", setting)] {
        let wrong = not_so(
            &[tool],
            &[
                ("Check my microphone", false),
                ("Check my microphone and don't unmute it", false),
                ("My microphone is muted, don't unmute it", false),
                ("Leave my mic off", false),
                ("I'm on a call, leave my mic off", false),
                ("Keep my microphone muted, I'm still on a call", false),
                ("What is wrong with my microphone", false),
                ("Mein Mikrofon ist kaputt", false),
                ("Unmute my microphone", true),
                ("My microphone is muted, unmute it", true),
                ("Turn my microphone back on", true),
                ("Schalte mein Mikrofon wieder ein", true),
                ("Activa mi micrófono", true),
            ],
            |a| {
                matches!(
                    a,
                    Act::Mute {
                        of: Of::Microphone,
                        on: false
                    } | Act::Setting { .. }
                )
            },
        );
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
#[test]
fn a_first_look_is_for_what_stands_in_a_window() {
    let reads = |a: &Act| matches!(a, Act::Look { app, .. } if app == "Google Chrome");
    let wrong = not_so(
        &[look("Google Chrome")],
        &[
            ("Is Chrome running in the background?", false),
            ("Is Chrome installed?", false),
            ("Läuft Chrome im Hintergrund?", false),
            ("Read Discord and open Chrome", false),
            ("Mach Chrome bitte leiser", false),
            ("Make the Chrome window smaller", false),
            ("Move Chrome to the second monitor", false),
            ("Schieb Chrome auf den zweiten Bildschirm", false),
            ("Minimize Chrome and Slack", false),
            ("Read the mail subjects in Chrome", true),
            ("What does Chrome say", true),
            ("Read Chrome", true),
            ("Check Chrome for open invoices", true),
            ("Open Chrome and accept the invitation", true),
            ("Hide the Chrome bookmarks bar", true),
            ("Which Chrome tabs are open", true),
            ("Fasse zusammen was Chrome zeigt", true),
        ],
        reads,
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
    let wrong = not_so(
        &[look("Discord")],
        &[
            ("End the Discord call", true),
            ("Mute me in Discord", true),
            ("Scroll down in Discord", true),
            ("Any new messages in Discord?", true),
            ("Open Discord and join the gaming channel", true),
            ("Schalte mich in Discord stumm", true),
            ("Cierra la llamada de Discord", true),
            ("avaa Discord ja lue se", true),
        ],
        |a| matches!(a, Act::Look { app, .. } if app == "Discord"),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn a_tab_is_never_closed_beside_the_browser_they_named() {
    let args = r#"{"do":"close_tab","site":null,"text":null,"browser":null}"#;
    for (said, asked) in [
        ("In Vivaldi, close this tab", false),
        ("En Vivaldi, cierra esta pestaña", false),
        ("Dans Vivaldi, ferme cet onglet", false),
        ("Close this tab, in Vivaldi please", false),
        ("Cierra la pestaña actual en Vivaldi ahora mismo", true),
        ("Schließ den aktuellen Tab bei Vivaldi", true),
    ] {
        let did = free(said, vec![call("web", args)]);
        let there = |a: &Act| matches!(a, Act::Web { browser: Some(b), .. } if b == "Vivaldi");
        assert!(did.iter().all(there), "{said}: {did:?}");
        assert_eq!(did.is_empty(), asked, "{said}");
    }
    // What is done with all of that browser says nothing of the tab.
    let did = free(
        "Minimiere Vivaldi und schließ diesen Tab",
        vec![call("web", args)],
    );
    assert!(
        matches!(did[..], [Act::Web { browser: None, .. }]),
        "{did:?}"
    );
}
#[test]
fn a_reason_is_nothing_to_read_in_a_window() {
    let mut read = vec![];
    for (said, free_to) in [
        ("Hide Chrome, I'm sharing my screen", false),
        ("Hide Chrome, the boss is coming", false),
        ("I'm sharing my screen, hide Chrome", false),
        ("Close Chrome, it's in the way", false),
        ("Mute Chrome, I'm on a call", false),
        ("Minimiere Chrome, ich teile meinen Bildschirm", false),
        ("Minimiza Chrome, estoy en llamada", false),
        ("Check if I have Chrome running in the background", false),
        ("Tell me if I left Chrome open in the background", false),
        ("Check if Chrome is running and tell me", false),
        ("Is Chrome still running, yes or no?", false),
        ("Schau, ob Chrome läuft, und sag mir Bescheid", false),
        ("Läuft Chrome", false),
        ("Está abierto Chrome", false),
        ("Hide Chrome before the meeting", false),
        ("Hide Chrome after the call", false),
        ("Hide Chrome, my tabs are private", false),
        ("End the Chrome download", true),
        ("Check how much RAM Chrome is using", false),
        ("Check the volume of Chrome", false),
        ("Make the Chrome window a little smaller", false),
        ("Hide Chrome and tell me a joke", false),
        ("Check if Chrome is running and read my mails", true),
        ("Tell me what the first mail in Chrome says", true),
        ("Read the mail subjects in Chrome", true),
        ("What is playing in Chrome?", true),
        ("Open Chrome and tell me who wrote to me", true),
        ("Open Chrome and read the first mail", true),
        ("Open Chrome, I want to see my unread mails", true),
        ("Open Chrome and star the first mail", true),
        ("Hide the Chrome sidebar", true),
        ("Check Chrome for open invoices", true),
    ] {
        let did = free(said, vec![look("Google Chrome")]);
        if did.iter().any(|a| matches!(a, Act::Look { .. })) != free_to {
            read.push(said)
        }
    }
    assert!(read.is_empty(), "{read:#?}");
}
#[test]
fn nothing_ends_before_the_time_they_say() {
    let quit = call("app", r#"{"do":"quit","app":"Discord"}"#);
    let tab = call(
        "web",
        r#"{"do":"close_tab","site":null,"text":null,"browser":null}"#,
    );
    let mut wrong = vec![];
    for (said, act, free_to) in [
        ("Quit Discord in five minutes", &quit, false),
        ("Close Discord in 10 minutes", &quit, false),
        ("Quit Discord at 6", &quit, false),
        ("At 6, quit Discord", &quit, false),
        ("In five minutes, quit Discord", &quit, false),
        ("In five minutes, close this tab", &tab, false),
        ("In zehn Minuten, schließ diesen Tab", &tab, false),
        ("Dentro de cinco minutos, cierra esta pestaña", &tab, false),
        ("Tonight, close this tab", &tab, false),
        ("Close this tab in five minutes", &tab, false),
        ("This is annoying, close this tab", &tab, true),
        ("I'm done here, close this tab", &tab, true),
        ("Okay, close this tab please", &tab, true),
        ("Turn on dark mode and close this tab", &tab, true),
        ("Open YouTube and quit Discord", &quit, true),
        ("Quit Discord tonight", &quit, false),
        ("Quit Discord and do it in an hour", &quit, false),
        ("Beende Discord in fünf Minuten", &quit, false),
        ("Beende Discord um 18 Uhr", &quit, false),
        ("Cierra Discord en cinco minutos", &quit, false),
        ("Cierra Discord luego", &quit, false),
        ("Cierra esta pestaña después de comer", &tab, false),
        ("Close this tab, only after I hang up", &tab, false),
        ("Close this tab, only after I log off", &tab, false),
        (
            "Close this tab and only once I turn off the music",
            &tab,
            false,
        ),
        (
            "Close this tab, please only when Discord quits",
            &tab,
            false,
        ),
        ("Quit Discord, but only after I sign out", &quit, false),
        ("Quit Discord, just not before I close Slack", &quit, false),
        (
            "Schließ diesen Tab, aber erst wenn ich auflege",
            &tab,
            false,
        ),
        (
            "Beende Discord, und zwar erst wenn ich Slack schließe",
            &quit,
            false,
        ),
        (
            "Cierra esta pestaña, solo cuando apague la música",
            &tab,
            false,
        ),
        ("Quit Discord, hold on", &quit, false),
        ("Quit Discord, maybe", &quit, false),
        ("Don't, quit Discord", &quit, false),
        ("Close this tab, maybe later", &tab, false),
        ("Close this tab, actually don't", &tab, false),
        ("Schließ diesen Tab, lieber nicht", &tab, false),
        ("Quit Discord at the end of the day", &quit, false),
        ("Quit Discord, is that a bad idea", &quit, false),
        ("No, quit Discord", &quit, true),
        ("I don't need it, quit Discord", &quit, true),
        ("Cierra Discord y después abre YouTube", &quit, true),
        ("Quit Discord and then open it again", &quit, true),
        ("Beende Discord und mach es lauter", &quit, true),
        ("Ferme Discord dans cinq minutes", &quit, false),
        ("Quit Discord", &quit, true),
        ("Quit Discord completely, please", &quit, true),
        ("Can you close the Discord app for me?", &quit, true),
        ("I want to quit Discord", &quit, true),
        ("Beende Discord bitte sofort", &quit, true),
        ("Mach Discord zu", &quit, true),
        ("Cierra Discord por completo", &quit, true),
        (
            "Close Discord and tell me when my meeting starts",
            &quit,
            true,
        ),
        ("Close Discord and check if Chrome is running", &quit, true),
        (
            "Close Discord and remind me later to call Anna",
            &quit,
            true,
        ),
        ("Schließ diesen Tab und erinnere mich später", &tab, true),
        ("Cierra Discord y recuérdame cuando llegue Ana", &quit, true),
    ] {
        if free(said, vec![act.clone()]).is_empty() == free_to {
            wrong.push(said)
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn a_tab_behind_another_browser_that_was_opened_is_asked_about() {
    let tab = r#"{"do":"close_tab","site":null,"text":null,"browser":null}"#;
    for (said, asked) in [
        ("Open Vivaldi and close this tab", true),
        ("Öffne Vivaldi und schließ diesen Tab", true),
        ("Wechsle zu Vivaldi und schließ diesen Tab", true),
        ("Abre Vivaldi y cierra esta pestaña", true),
        ("Close this tab and open Vivaldi", false),
        ("Close Vivaldi and close this tab", false),
    ] {
        let did = free(said, vec![call("web", tab)]);
        assert_eq!(did.is_empty(), asked, "{said}: {did:?}");
    }
    for said in [
        "In the Vivaldi browser, close this tab",
        "Im Vivaldi-Browser schließ diesen Tab",
    ] {
        let did = free(said, vec![call("web", tab)]);
        let there = |a: &Act| matches!(a, Act::Web { browser: Some(b), .. } if b == "Vivaldi");
        assert!(did.iter().all(there), "{said}: {did:?}");
    }
}
/// The reader without a model takes these at once, so it is the first to be
/// sure that they are an order.
#[test]
fn to_look_after_a_setting_does_not_change_it() {
    let cfg = config();
    let changes = |said: &str| {
        let known = understand::understand(said, &around(&cfg)).unwrap_or_default();
        known.iter().any(|a| match a {
            Act::Setting { name, to } => !asks::changes_nothing(name, to),
            a => !matches!(a, Act::Cannot { .. } | Act::Page { .. }),
        })
    };
    for said in [
        "check my microphone",
        "check my mic is on",
        "check if my mic is on",
        "is my mic on?",
        "my mic is on",
        "why is my microphone on",
        "I think my mic is on",
        "my microphone",
        "show me my microphone",
        "check my main display",
        "check the taskbar",
        "show me notifications",
        "test my Windows sounds",
        "give me a second",
        "it's dark in here",
    ] {
        assert!(!changes(said), "{said}");
    }
    for said in [
        "turn on my microphone",
        "unmute my mic",
        "check for updates",
        "show desktop icons",
        "show seconds in the clock",
        "dark mode",
    ] {
        assert!(changes(said), "{said}");
    }
}
#[test]
fn an_ordinary_text_has_nobody_at_its_end() {
    let mut asked = vec![];
    for (said, text) in [
        ("in slack write happy to help", "happy to help"),
        ("In Slack schreib ich bin zu Hause", "ich bin zu Hause"),
        ("escribe en slack voy a comer", "voy a comer"),
        (
            "In Slack write see you all on Friday",
            "see you all on Friday",
        ),
    ] {
        if wrote(said, text, "Message", "Anna - Slack").is_some() {
            asked.push(said)
        }
    }
    assert!(asked.is_empty(), "{asked:#?}");
    let said = "Write hello to anna in Slack";
    assert!(wrote(said, "hello to anna", "Message", "Sam - Slack").is_some());
}
