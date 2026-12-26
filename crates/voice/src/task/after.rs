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
