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
    let mut wrong = vec![];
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
        // They say which one, and the model has no way to.
        ("close the other tab", None),
        ("close the second tab", None),
        ("close the last tab", None),
        ("close the next tab", None),
        ("close the tab on the right", None),
        ("close the tab next to this one", None),
        ("close tab 3", None),
        ("close the tab with the recipe", None),
        ("mach den anderen Tab zu", None),
        ("mach den zweiten Tab zu", None),
        ("schließ den Tab rechts daneben", None),
        ("ferme le deuxième onglet", None),
        ("cierra la pestaña siguiente", None),
        ("закрой соседнюю вкладку", None),
        ("右のタブを閉じて", None),
        ("このタブの隣のタブを閉じて", None),
        // All of them but the one the model has closed.
        ("close everything apart from this tab", None),
        ("mach alles zu bis auf diesen Tab", None),
        ("ferme tout à part cet onglet", None),
        ("このタブ以外を閉じて", None),
        ("このタブだけ残して閉じて", None),
        ("关闭除了这个标签页以外的标签页", None),
        ("이 탭 빼고 다 닫아", None),
        // Not the one they name, but one beside it.
        ("close the tab next to YouTube", Some("YouTube")),
        ("close the second YouTube tab", Some("YouTube")),
        ("close the YouTube tab on the right", Some("YouTube")),
        ("schließ den Tab neben YouTube", Some("YouTube")),
        ("YouTubeの隣のタブを閉じて", Some("YouTube")),
        ("关闭YouTube旁边的标签页", Some("YouTube")),
        ("유튜브 옆 탭 닫아", Some("유튜브")),
        // It is told and not ordered, or it is the contrary.
        ("I was about to close this tab", None),
        ("stop closing this tab", None),
        ("bu sekmeyi kapatma", None),
        ("close the panel", None),
        ("can I close this tab", None),
        ("shut this tab up", None),
        ("把关闭的标签页给我", None),
        ("閉じてるタブをください", None),
        // Which one, and the model has left that out.
        ("close the Chrome tab", None),
        ("close the tab at the Chrome", None),
        ("Chromeのタブを閉じて", None),
        ("close the tab I need", None),
        ("close my ID page", None),
        ("기아 탭 닫아", None),
        ("아기 탭 닫아", None),
        ("はるのタブを閉じて", None),
        // A place, and no name.
        ("close the next tab", Some("next")),
        ("close the tab next to YouTube", Some("next to YouTube")),
        ("do you want me to close this tab", None),
        ("get me the tab you close", None),
        // It shares a small word with theirs, and no other.
        ("close the tab with the recipe", Some("The Guardian")),
        ("close the tab with the recipe", Some("New tab")),
        ("please close the tab with my recipe", Some("My Drive")),
        ("schließ den Tab mit dem Rezept", Some("Karten mit dem Rad")),
        // What is to be closed there is no tab.
        ("don't close this page, just close Notepad", None),
        ("close Notepad and go to the YouTube tab", None),
        ("close Discord and tell me what this page says", None),
    ] {
        let (closed, asked) = closed(said, name, 1);
        if closed > 0 && asked.is_empty() {
            wrong.push((said, name))
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
#[test]
fn a_tab_that_is_to_go_goes_without_a_question() {
    let mut wrong = vec![];
    for (said, name) in [
        ("would you be so kind and close this tab", None),
        ("mach mal bitte diesen Tab zu", None),
        ("schließ den Tab", None),
        ("ferme cet onglet", None),
        ("cierra esta pestaña", None),
        ("закрой эту вкладку", None),
        ("このタブを閉じて", None),
        ("이 탭 닫아 줘", None),
        ("could you close the tab for me", None),
        ("mach den aktuellen Tab zu", None),
        ("mach den YouTube-Tab zu", Some("YouTube")),
        ("mach den YouTube-Tab zu", Some("YouTube tab")),
        ("schließ den Tab mit dem Rezept", Some("Rezept")),
        ("ferme l'onglet de Wikipédia", Some("Wikipedia")),
        ("close the tab called Recipes", Some("Recipes")),
        ("close this tab in Chrome", None),
        ("タブを閉じて", None),
        ("今のタブを閉じて", None),
        ("关闭这个标签页", None),
        ("把标签页关掉", None),
        ("关闭YouTube标签页", Some("YouTube")),
        ("关闭YouTube的标签页", Some("YouTube")),
        ("YouTubeのタブを閉じて", Some("YouTube")),
        ("이 탭 좀 닫아 주세요", None),
        ("I'd like to close this tab", None),
        ("je veux fermer cet onglet", None),
    ] {
        let came = closed(said, name, 1);
        if came != (1, vec![]) {
            wrong.push((said, name, came))
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// A page is what somebody has before them in a browser. "Close it" may not
/// take the window with all the other ones, unless they say so.
#[test]
fn a_browser_goes_only_by_its_name_or_as_a_window() {
    let run_in = |front: &str, said: &str, last: bool, act: &str| {
        let mut config = PipelineConfig {
            front: Some(front.into()),
            ..config()
        };
        if last {
            config.last = Some(crate::understand::Last {
                act: Some(Act::Web {
                    browser: Some("Google Chrome".into()),
                    what: Web::NewTab,
                }),
                app: Some("Google Chrome".into()),
                ..Default::default()
            });
        }
        let calls = vec![call("app", act), call("finish", r#"{"outcome":"done"}"#)];
        let (_, seen) = play(
            &config,
            said,
            &Model::list(calls),
            (false, false),
            &mut |_| done("It is done"),
            &mut |_| Some(0),
        );
        let ends = |a: &&Act| matches!(a, Act::Close { .. } | Act::Quit { .. });
        (seen.did.iter().filter(ends).count(), seen.asked.len())
    };
    let front = r#"{"do":"close","app":null}"#;
    let named = r#"{"do":"close","app":"Google Chrome"}"#;
    let quit = r#"{"do":"quit","app":"Google Chrome"}"#;
    let mut wrong = vec![];
    for (said, last) in [
        ("mach das bitte wieder zu", true),
        ("ferme ça", true),
        ("schließ es", true),
        ("turn it off", true),
        ("switch that off", true),
        ("schließ das hier", false),
        ("ferme ceci", false),
        // It names the browser, and a page in it is what is to go.
        ("close reddit in Chrome", false),
        ("close the page I have open in Chrome", false),
        ("close that thing in Chrome", false),
        ("close it in Chrome", false),
        ("close the Chrome tab", false),
        ("schließ den Tab in Chrome", false),
        ("mach in diesem Fenster den Tab zu", false),
        ("ferme l'onglet dans Chrome", false),
        ("закрой вкладку в Chrome", false),
        ("Chromeのタブを閉じて", false),
        ("Chromeで開いているものを閉じて", false),
        ("关闭Chrome里的标签页", false),
        ("close the other window", false),
        ("close everything", false),
        ("open the Chrome browser and close Discord", false),
        ("close Discord, I need Chrome", false),
        ("close Discord and get me Chrome", false),
        ("cierra Discord, quiero Chrome", false),
        ("can I close Chrome", false),
        ("should I close Chrome", false),
        ("do you think I should close Chrome", false),
        ("close Discord in Chrome", false),
        ("will this close the browser", false),
        ("shut up Chrome", false),
        ("want me to close Chrome", false),
        ("this app will close", false),
    ] {
        // It may stand behind another window.
        for (at, act) in [
            ("Google Chrome", front),
            ("Google Chrome", named),
            ("Google Chrome", quit),
            ("Discord", named),
            ("Discord", quit),
        ] {
            let (did, asked) = run_in(at, said, last, act);
            if did > 0 && asked == 0 {
                wrong.push(format!("{said} {act} in front of {at}"))
            }
        }
    }
    for (said, act) in [
        ("schließ dieses Fenster", front),
        ("mach Chrome zu", named),
        ("ferme Chrome", named),
        ("could you please close Chrome for me", named),
        ("I want to close Chrome", named),
        ("I think you should close Chrome", named),
        ("close Vivaldi Chrome Discord", named),
        ("shut down Chrome completely", quit),
        ("quit Google Chrome", quit),
        ("close this browser window", front),
        ("close Discord and Chrome", named),
        ("закрой Chrome", named),
        ("Chromeを閉じて", named),
        ("关闭Chrome", named),
        ("Chrome 닫아 줘", named),
    ] {
        for at in ["Google Chrome", "Discord"] {
            let came = run_in(at, said, true, act);
            if came != (1, 0) && (at == "Google Chrome" || act != front) {
                wrong.push(format!("{said} {came:?} in front of {at}"))
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// A small model says the same thing again in place of ending.
#[test]
fn one_tab_is_closed_once() {
    let said = "schließ diesen Tab und mach es lauter";
    assert_eq!(closed(said, None, 3), (1, vec![]));
}
