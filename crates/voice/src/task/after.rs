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
