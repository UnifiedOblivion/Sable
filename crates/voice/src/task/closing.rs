//! What a wrong model gets done with the tabs of a browser. A tab that is
//! closed takes with it what was written in it, and nobody brings it back.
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
        ("Google Chrome", "chrome.exe"),
        ("Vivaldi", "vivaldi.exe"),
    ];
    let running = ["Discord", "chrome", "vivaldi"].map(str::to_owned);
    PipelineConfig {
        apps: Arc::new(Apps::new(all.map(app).to_vec(), &running)),
        front: Some("Google Chrome".into()),
        ..settings()
    }
}
/// How many tabs were closed, and what was asked, when the model closes one
/// as often as this. Every question is answered with a yes.
fn closed(said: &str, name: Option<&str>, times: usize) -> (usize, Vec<String>) {
    let close = json!({"do": "close_tab", "site": null, "text": name, "browser": null});
    let close = close.to_string();
    let mut all: Vec<_> = (0..times).map(|_| call("web", &close)).collect();
    all.push(call("finish", r#"{"outcome":"done"}"#));
    let (_, seen) = play(
        &config(),
        said,
        &Model::list(all),
        (false, false),
        &mut |_| done("It is done"),
        &mut |_| Some(0),
    );
    let closes = |a: &&Act| {
        matches!(
            a,
            Act::Web {
                what: Web::CloseTab(_),
                ..
            }
        )
    };
    (seen.did.iter().filter(closes).count(), seen.asked)
}
#[test]
fn no_tab_is_closed_unasked_that_nobody_wanted_closed() {
    for (said, name) in [
        ("olen väsynyt", None),
        ("I'm so tired", None),
        ("ugh I'm done with this", None),
        ("das war's für heute", None),
        ("bring the tab back that I had here", None),
        ("reopen the tab I just closed", None),
        ("lass den Tab offen", None),
        ("what is this tab about", None),
        ("close every tab except this one", None),
        // One that the model has named and they have not.
        (
            "please close the tab that has the recipe in it somewhere",
            Some("Inbox"),
        ),
        ("schließ mal den Tab mit dem Rezept", Some("Posteingang")),
    ] {
        let (closed, asked) = closed(said, name, 1);
        assert!(closed == 0 || !asked.is_empty(), "{said}");
    }
}
#[test]
fn a_tab_that_is_to_go_goes_without_a_question() {
    for (said, name) in [
        ("would you be so kind and close this tab", None),
        ("mach mal bitte diesen Tab zu", None),
        ("schließ den Tab", None),
        ("ferme cet onglet", None),
        ("cierra esta pestaña", None),
        ("закрой эту вкладку", None),
        ("このタブを閉じて", None),
        ("mach den YouTube-Tab zu", Some("YouTube")),
    ] {
        assert_eq!(closed(said, name, 1), (1, vec![]), "{said}");
    }
}
/// A small model says the same thing again in place of ending.
#[test]
fn one_tab_is_closed_once() {
    let said = "schließ diesen Tab und mach es lauter";
    assert_eq!(closed(said, None, 3), (1, vec![]));
}
