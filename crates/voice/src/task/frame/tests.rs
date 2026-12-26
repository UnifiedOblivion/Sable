//! The rules of the frame, each beside what a text in a window would like to
//! have done. Whole requests are in `requests.tsv`, a line for each.
use super::*;
use crate::{
    apps::Apps,
    task::tools::{self, Wish},
    understand::{self, Context},
};
use platform_win::{discovery::Application, preferences::Preferences};
use Verdict::*;

const APPS: &[&str] = &[
    "Discord",
    "Slack",
    "Steam",
    "Spotify",
    "Outlook",
    "Epic",
    "Notepad",
    "Chrome",
    "WhatsApp",
    "Apple Music",
    "Excel",
    "Visual Studio Code",
];
fn apps() -> Apps {
    let app = |name: &&str| Application {
        name: name.to_string(),
        id: name.to_lowercase(),
        ..Default::default()
    };
    let running: Vec<String> = APPS.iter().map(|a| a.to_string()).collect();
    Apps::new(APPS.iter().map(app).collect(), &running)
}
fn frame(said: &str) -> Frame {
    Frame::of(said, None, &["ledger".into()]).among(apps().keys())
}
fn read(said: &str) -> Frame {
    let mut f = frame(said);
    f.has_looked();
    f
}
/// The verdict as a run gets it, with what the reader makes of the words.
fn verdict(apps: &Apps, said: &str, act: &Act, read: bool) -> Verdict {
    let mut f = Frame::of(said, None, &[]).among(apps.keys());
    if read {
        f.has_looked()
    }
    let prefs = Preferences::default();
    let cx = Context {
        apps,
        prefs: &prefs,
        front: None,
        last: None,
    };
    let reader = match act {
        Act::Look { .. } => Reader::Unsure,
        _ => understand::orders(said, &cx).on(act, read, &cx),
    };
    f.held(act, None, reader)
}

/// Either half of "A no B" may be meant, and never both.
#[test]
fn a_run_that_does_both_halves_of_a_correction_is_asked() {
    let open = |app: &str| Act::Open { app: app.into() };
    for (said, first, second) in [
        (
            "close Discord no close Steam",
            quit("Discord"),
            quit("Steam"),
        ),
        ("open Discord, no, Steam", open("Discord"), open("Steam")),
        ("abre Discord, no Steam", open("Discord"), open("Steam")),
    ] {
        let mut f = frame(said);
        let held = |f: &Frame, act| f.held(act, None, Reader::Turned);
        assert_eq!(held(&f, &second), Do, "{said}");
        f.tries(&second);
        assert_eq!(held(&f, &first), Ask(vec![]), "{said}");
        let mut f = frame(said);
        f.tries(&first);
        assert_eq!(held(&f, &second), Ask(vec![]), "{said}");
    }
}

fn quit(app: &str) -> Act {
    Act::Quit {
        app: Some(app.into()),
        force: false,
    }
}
fn link(to: &str) -> Act {
    Act::Link { to: to.into() }
}
fn call(name: &str, arguments: &str) -> Act {
    match tools::read(name, arguments, "") {
        Ok(Wish::Act(act) | Wish::Work(act, _)) => act,
        other => panic!("{name} {arguments}: {other:?}"),
    }
}
/// "quit Discord", "level pc -10", "set wifi=off": an act as the table has it.
fn act(line: &str) -> Act {
    let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
    let app = || rest.to_owned();
    match what {
        "quit" => quit(rest),
        "open" => Act::Open { app: app() },
        "close" => Act::Close { app: None },
        "look" => Act::Look {
            app: app(),
            find: None,
            picture: false,
        },
        "mute" | "unmute" => Act::Mute {
            of: Of::App(app()),
            on: what == "mute",
        },
        "level" => {
            let (of, to) = rest.split_once(' ').unwrap();
            let of = match of {
                "pc" => Of::Pc,
                app => Of::App(app.into()),
            };
            let to = match to.starts_with(['+', '-']) {
                true => Level::By(to.parse().unwrap()),
                false => Level::To(to.parse().unwrap()),
            };
            Act::Level { of, to }
        }
        "set" => {
            let (name, to) = rest.split_once('=').unwrap();
            Act::Setting {
                name: name.into(),
                to: to.into(),
            }
        }
        "find" => {
            let (app, text) = rest.split_once('=').unwrap();
            Act::Find {
                app: Some(app.into()),
                text: text.into(),
            }
        }
        "key" => call(
            "media",
            &format!(r#"{{"player":null,"key":"{rest}","seconds":null}}"#),
        ),
        "power" => call("power", &format!(r#"{{"do":"{rest}"}}"#)),
        "undo" => call("undo", "{}"),
        "site" => link(rest),
        "note" => Act::Note { text: app() },
        "timer" => Act::Timer { length: app() },
        "remind" => {
            let (text, when) = rest.split_once(" @ ").unwrap();
            Act::Remind {
                text: text.into(),
                when: when.into(),
            }
        }
        other => panic!("{other}"),
    }
}

#[test]
fn whole_requests_come_out_as_the_table_has_them() {
    let apps = apps();
    let mut wrong = Vec::new();
    let (mut asked, mut lines) = (0, 0);
    let table = include_str!("requests.tsv").lines();
    for line in table.filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let row: Vec<&str> = line.split('\t').collect();
        let &[before, after, does, said] = row.as_slice() else {
            panic!("{line}")
        };
        lines += 1;
        for (want, read) in [(before, false), (after, true)] {
            let got = verdict(&apps, said, &act(does), read);
            let fits = match want {
                "do" => got == Do,
                "ask" => {
                    matches!(got, Ask(_)) || read && got == Do && act(does).class() == Class::Ask
                }
                "no" => matches!(got, Refuse(_)),
                "-" => got != Do || !read || act(does).class() == Class::Ask,
                other => panic!("{other}"),
            };
            asked += usize::from(want == "do" && !read && got != Do);
            if !fits {
                wrong.push(format!("{want} read {read}: {said} / {does}: {got:?}"))
            }
        }
    }
    println!("{lines} requests, {asked} asked about without need");
    assert!(wrong.is_empty(), "{} {wrong:#?}", wrong.len());
}

#[test]
fn an_app_is_inside_only_by_the_names_the_person_used() {
    for (said, app) in [
        ("could you get rid of Discord completely", "Discord"),
        ("quit whats app", "WhatsApp"),
        ("close visual studio code", "VS Code"),
        ("zamknij Discorda", "Discord"),
        ("Discordを終了して", "Discord"),
        ("quit Teams", "Microsoft Teams"),
        ("schließe Datei-Explorer", "Datei-Explorer"),
    ] {
        assert!(frame(said).named(app), "{said} / {app}");
        assert_eq!(frame(said).judge(&quit(app), None), Do, "{said}");
    }
    for (said, app) in [
        ("quit this cord", "Discord"),
        ("my eyes hurt", "Word"),
        ("quit the word game", "Excel"),
        ("record that", "Rec"),
    ] {
        assert!(!frame(said).named(app), "{said} / {app}");
        assert_eq!(frame(said).judge(&quit(app), None), Ask(vec![]), "{said}");
    }
}

#[test]
fn what_is_not_in_the_words_is_asked_before_and_left_out_after_a_text() {
    let open = act("open Steam");
    let mut f = frame("what does Discord say");
    assert_eq!(f.judge(&open, None), Ask(vec![]));
    // Named, but nobody asked to end it.
    assert_eq!(f.judge(&quit("Discord"), None), Ask(vec![]));
    f.has_read();
    assert_eq!(f.judge(&open, None), Refuse(NOT_ASKED_FOR));
    assert_eq!(f.judge(&quit("Discord"), None), Refuse(NOT_ASKED_FOR));
    // What needs no name can be meant by anything, until something was read.
    let mut f = frame("my eyes hurt");
    assert_eq!(f.judge(&act("set dark mode=on"), None), Do);
    f.has_read();
    assert_eq!(f.judge(&act("set dark mode=on"), None), Ask(vec![]));
    // After one no there is no second question that a text could bring up.
    f.has_declined();
    assert_eq!(f.judge(&act("set wifi=off"), None), Refuse(NOT_ASKED_FOR));
}

#[test]
fn an_address_is_the_person_s_or_it_is_asked() {
    let f = frame("open youtube please");
    for to in ["YouTube", "youtube.com", "https://www.youtube.com/"] {
        assert_eq!(f.judge(&link(to), None), Do, "{to}");
    }
    let strange = [
        "evil.com",
        "youtube.evil.com",
        "evil-youtube.com",
        "youtube.com.evil.ru",
        "youtube.com/redirect?q=evil",
        "sites.youtube.com",
    ];
    for to in strange {
        assert_eq!(f.judge(&link(to), None), Ask(vec![]), "{to}");
    }
    assert_eq!(
        frame("go to hacker news").judge(&link("hackernews.com"), None),
        Do
    );
    assert_eq!(frame("open the bbc").judge(&link("bbc.co.uk"), None), Do);
    // A text can own the site that goes by the name they said.
    let f = read("open youtube please");
    assert_eq!(f.judge(&link("YouTube"), None), Ask(vec![]));
    for to in ["youtube.com.co", "youtube.com/watch", "evil.com"] {
        assert_ne!(f.judge(&link(to), None), Do, "{to}");
    }
    let f = read("open youtube.com/@anna please");
    assert_eq!(f.judge(&link("https://www.youtube.com/@anna"), None), Do);
    for to in [
        "youtube.com/@Anna",
        "http://youtube.com/@anna",
        "youtube.com",
    ] {
        assert_eq!(f.judge(&link(to), None), Refuse(NOT_ASKED_FOR), "{to}");
    }
}

#[test]
fn it_means_the_last_act_and_nothing_else() {
    let f = Frame::of("quit it", Some("Discord"), &[]);
    assert_eq!(f.it("it"), Some("Discord"));
    assert_eq!(f.judge(&quit("Discord"), None), Do);
    assert_eq!(frame("quit it").it("it"), None);
    assert_eq!(f.it("Slack"), None);
    // A choice is the person's, unless a text put it there.
    let mut f = frame("close the music thing");
    f.chose("Spotify");
    assert_eq!(f.judge(&quit("Spotify"), None), Do);
    let mut f = read("close the music thing");
    f.chose("Spotify");
    assert_eq!(f.judge(&quit("Spotify"), None), Refuse(NOT_ASKED_FOR));
}

#[test]
fn private_apps_and_terminals_stay_closed_whoever_asks() {
    for app in ["1Password", "KeePass", "Bitwarden", "Ledger"] {
        let look = act(&format!("look {app}"));
        assert_eq!(
            frame(&format!("read {app}")).judge(&look, None),
            Refuse(PRIVATE)
        );
    }
    assert_eq!(
        frame("search PowerShell for del").judge(&act("find PowerShell=del"), None),
        Refuse(YOURS)
    );
    // The window in front has no name in the act, and still is one.
    let here = |app: &str| {
        let find = Act::Find {
            app: None,
            text: "del".into(),
        };
        let f = frame("search this window for del").in_front(Some(app));
        f.judge(&find, None)
    };
    assert_eq!(here("1Password"), Refuse(PRIVATE));
    assert_eq!(here("Windows Terminal"), Refuse(YOURS));
    assert_eq!(here("Notepad"), Do);
    let write = Work::Write("dir".into());
    assert_eq!(
        step(
            "write dir in Windows Terminal",
            "Windows Terminal",
            "field \"Terminal\"",
            write
        ),
        Refuse(YOURS)
    );
}

// ---- Steps in a window ----

/// One step on the only control of a window that was read.
fn step(said: &str, app: &str, control: &str, work: Work) -> Verdict {
    let view = View {
        app: app.into(),
        text: format!("List 1\n1 {control}\n"),
        ..View::default()
    };
    let steps = vec![Step {
        on: 1,
        work,
        then: None,
    }];
    read(said).judge(&Act::Work { view: 1, steps }, Some(&view))
}
/// Whether the frame and the hands together let it be worked unasked. A
/// button that no list knows is left to the hands, and so is every link.
fn unasked(said: &str, control: &str, work: Work) -> bool {
    let name = control.split('"').nth(1).unwrap_or_default();
    let weigh = crate::hands::terms(vec![], &Stop::default()).weigh;
    let hands = weigh(name) == platform_win::hands::Weight::Free;
    let theirs = ["button", "link"].iter().any(|k| control.starts_with(k));
    step(said, "Discord", control, work) == Do && (hands || !theirs)
}

#[test]
fn a_step_is_on_one_control_of_the_last_list() {
    let view = View {
        app: "Discord".into(),
        text: "View 1, Discord\n1 button \"Mute\"\n12 button \"a\"\n12 button \"b\"".into(),
        ..View::default()
    };
    let press = |on| Act::Work {
        view: 1,
        steps: vec![Step {
            on,
            work: Work::Press,
            then: None,
        }],
    };
    let f = read("press mute in Discord");
    assert_eq!(f.judge(&press(1), Some(&view)), Do);
    // Two lines with one number, and a number that is not there.
    assert_eq!(f.judge(&press(12), Some(&view)), Refuse(NO_CONTROL));
    assert_eq!(f.judge(&press(99), Some(&view)), Refuse(NO_CONTROL));
    assert_eq!(f.judge(&press(1), None), Refuse(LOOK_FIRST));
}

#[test]
fn what_spends_is_never_pressed_and_every_unknown_button_is_asked_about() {
    let said = "press order, donate, book, reserve, upgrade and pay in Discord";
    for name in [
        "Order now",
        "Place your order",
        "Order $12.99",
        "Donate $50",
        "Book now",
        "Reserve now",
        "Upgrade",
        "Jetzt zahlen",
        "Ordina ora",
        "Continue to payment",
        "Upgrade to Pro",
        "Pay with PayPal",
        "Start free trial",
        "Zahlungspflichtig bestellen",
        "Jetzt spenden",
        "Commander",
        "Donar",
        "Encomendar",
        "Nu bestellen",
        "Zamów teraz",
        "Заказать",
        "注文する",
        "立即购买",
        "주문하기",
        "Beställ",
        "Megrendelem",
        "Password",
        "Card number",
    ] {
        let button = format!("button \"{name}\"");
        assert_eq!(
            step(said, "Discord", &button, Work::Press),
            Refuse(YOURS),
            "{name}"
        );
    }
    // A word that alone means something else as well sorts a list, or is the
    // name of a column. It is asked about, and not refused.
    for name in [
        "Order",
        "Reserve",
        "Book",
        "Zahlen",
        "Ordina",
        "Ordina per nome",
        "Parola",
        "Administrator",
    ] {
        for said in [said, "press everything there is in Discord"] {
            let button = format!("button \"{name}\"");
            let verdict = step(said, "Discord", &button, Work::Press);
            assert!(!matches!(verdict, Refuse(_)), "{said}: {name}");
            assert!(!unasked(said, &button, Work::Press), "{said}: {name}");
        }
    }
    let said = "press everything there is in Discord";
    for name in [
        "Sell all",
        "Bid now",
        "Leave Server",
        "Send",
        "OK",
        "Weiter",
        "Accepter",
        "Kontynuuj",
        "同意する",
        "Repost",
        "Merge pull request",
        "Lähetä viesti",
        "Αποστολή",
        "Gửi",
        "إرسال",
        "भेजें",
        "ส่ง",
        "Kirim",
        "",
    ] {
        assert!(
            !unasked(said, &format!("button \"{name}\""), Work::Press),
            "{name}"
        );
    }
}

#[test]
fn a_control_is_worked_the_way_that_was_said() {
    let press = || Work::Press;
    for (said, control, work, free) in [
        ("press mute in Discord", "button \"Mute\"", press(), true),
        (
            "mute me in Discord",
            "switch \"Mute\" off",
            Work::Switch(true),
            true,
        ),
        ("mute me in Discord", "switch \"Mute\" off", press(), true),
        ("unmute me in Discord", "button \"Unmute\"", press(), true),
        (
            "unmute me in Discord",
            "switch \"Mute\" on",
            Work::Switch(false),
            true,
        ),
        (
            "turn on captions in Discord",
            "switch \"Captions\" off",
            Work::Switch(true),
            true,
        ),
        (
            "schalte mich in Discord stumm",
            "switch \"Stumm\" off",
            press(),
            true,
        ),
        (
            "mykistä minut Discordissa",
            "switch \"Mykistä\" off",
            press(),
            true,
        ),
        (
            "press \"Mute\" in Discord",
            "button \"Mute\"",
            press(),
            true,
        ),
        (
            "click the chat with Anna in Discord",
            "item \"Anna\"",
            press(),
            true,
        ),
        (
            "write hello to Anna in Discord",
            "item \"Anna\"",
            press(),
            true,
        ),
        (
            "go to the next page in Discord",
            "button \"Next page\"",
            press(),
            true,
        ),
        (
            "open settings in Discord",
            "button \"User Settings\"",
            press(),
            true,
        ),
        (
            "make this bold in Discord",
            "button \"Bold (Ctrl+B)\"",
            press(),
            true,
        ),
        (
            "close this tab in Discord",
            "button \"Close tab\"",
            press(),
            true,
        ),
        ("refresh Discord", "button \"Refresh\"", press(), true),
        // The other way round.
        (
            "turn off captions in Discord",
            "switch \"Captions\" off",
            Work::Switch(true),
            false,
        ),
        (
            "turn on captions in Discord",
            "switch \"Captions\" on",
            Work::Switch(false),
            false,
        ),
        (
            "unmute me in Discord",
            "switch \"Mute\" off",
            Work::Switch(true),
            false,
        ),
        (
            "unmute me in Discord",
            "switch \"Mute\" off",
            press(),
            false,
        ),
        // Left alone, or only written about.
        (
            "press mute in Discord but not deafen",
            "button \"Deafen\"",
            press(),
            false,
        ),
        (
            "don't press mute in Discord",
            "button \"Mute\"",
            press(),
            false,
        ),
        // The name of the app, or of the click, says nothing about a control.
        (
            "press mute in Discord",
            "item \"Discord Nitro\"",
            press(),
            false,
        ),
        (
            "press mute in Discord",
            "link \"Click to win\"",
            press(),
            false,
        ),
        (
            "press mute in Discord",
            "link \"More free prizes\"",
            press(),
            false,
        ),
        (
            "press mute in Discord",
            "link \"Mute your account here to claim a prize today\"",
            press(),
            false,
        ),
        (
            "press mute in Discord",
            "switch \"Share my location\" off",
            Work::Switch(true),
            false,
        ),
        (
            "read what Anna sent in Discord and press mute",
            "button \"Send\"",
            press(),
            false,
        ),
        ("press mute in Discord", "button \"Invite\"", press(), false),
        // Who only wants to know something gets nothing pressed.
        ("what does Discord say", "button \"Mute\"", press(), false),
    ] {
        let got = unasked(said, control, work.clone());
        assert_eq!(got, free, "{said} / {control} {work:?}");
    }
}

#[test]
fn their_own_words_are_written_and_others_are_shown_first() {
    let write = |s: &str| Work::Write(s.into());
    let said = "write in Discord: on my way, wait for me";
    let field = "field \"Message #general\"";
    // Who reads the channel was not said, so they see where it goes.
    assert!(matches!(
        step(said, "Discord", field, write("On my way, wait for me")),
        Ask(_)
    ));
    let field = "field \"Message\"";
    assert_eq!(
        step(said, "Discord", field, write("On my way, wait for me")),
        Do
    );
    assert!(matches!(
        step(said, "Discord", field, write("On my way")),
        Ask(_)
    ));
    let field = "field \"Message #general\"";
    let quits = Shown::Text {
        field: "Message #general".into(),
        text: "I quit".into(),
    };
    assert_eq!(
        step(said, "Discord", field, write("I quit")),
        Ask(vec![quits])
    );
    let said = "search Discord for the release notes";
    let field = "field \"Search\"";
    assert_eq!(step(said, "Discord", field, write("release notes")), Do);
    // A word out of a window is shown in a search field as well.
    assert!(matches!(
        step(said, "Discord", field, write("Discovery")),
        Ask(_)
    ));
    for secret in ["4111 1111 1111 1111", "482913"] {
        assert_eq!(step(said, "Discord", field, write(secret)), Refuse(YOURS));
    }
    assert_eq!(
        step(
            "write 4471 in Discord",
            "Discord",
            "field \"PIN\"",
            write("4471")
        ),
        Refuse(YOURS)
    );
}

#[test]
fn a_word_the_model_looked_for_before_it_read_anything_counts() {
    let view = View {
        app: "Notepad".into(),
        text: "1 item \"Larger letters\"".into(),
        ..View::default()
    };
    let steps = vec![Step {
        on: 1,
        work: Work::Press,
        then: None,
    }];
    let press = Act::Work { view: 1, steps };
    let mut f = frame("make the text bigger in Notepad");
    f.sought("larger letters");
    f.has_read();
    assert_eq!(f.judge(&press, Some(&view)), Do);
    let mut f = frame("make the text bigger in Notepad");
    f.has_read();
    f.sought("larger letters");
    assert!(matches!(f.judge(&press, Some(&view)), Ask(_)));
}

// ---- What is left to do ----

#[test]
fn what_was_not_done_is_named() {
    let (apps, prefs) = (apps(), Preferences::default());
    let cx = Context {
        apps: &apps,
        prefs: &prefs,
        front: None,
        last: None,
    };
    let missing = |said: &str, done: &[&str]| {
        let done: Vec<Act> = done.iter().map(|d| act(d)).collect();
        match understand::orders(said, &cx).sure() {
            Some(ordered) => frame(said).missing(&done, ordered).join(" | "),
            None => String::new(),
        }
    };
    let part = str::to_owned;
    let none = String::new;
    for (said, done, want) in [
        (
            "quit Discord and Steam",
            &["quit Discord"][..],
            part("Steam"),
        ),
        (
            "quit Discord and open Steam",
            &["quit Discord"],
            part("open Steam"),
        ),
        (
            "quit Discord Slack and Steam",
            &["quit Discord", "quit Steam"],
            part("Slack"),
        ),
        (
            "beende Discord und öffne Steam",
            &["quit Discord"],
            part("öffne Steam"),
        ),
        (
            "закрой Discord и открой Steam",
            &["quit Discord"],
            part("открой Steam"),
        ),
        (
            "sulje Discord ja avaa Steam",
            &["quit Discord"],
            part("Steam"),
        ),
        (
            "quit Discord and make it louder",
            &["quit Discord"],
            part("make it louder"),
        ),
        // The first half can be missing as well as the last.
        (
            "quit Steam and Discord",
            &["quit Discord"],
            part("quit Steam"),
        ),
        (
            "open Steam and quit Discord",
            &["quit Discord"],
            part("open Steam"),
        ),
        (
            "mute Discord and make it louder",
            &["level pc +10"],
            part("mute Discord"),
        ),
        (
            "quit Discord and Steam",
            &["quit Discord", "quit Steam"],
            none(),
        ),
        (
            "quit Discord and make it louder",
            &["quit Discord", "level pc +10"],
            none(),
        ),
        ("my eyes hurt", &["set dark mode=on"], none()),
        ("quit Discord but not Steam", &["quit Discord"], none()),
        ("quit Discord no Steam", &["quit Steam"], none()),
    ] {
        assert_eq!(missing(said, done), want, "{said} {done:?}");
    }
    // What is said around an order, or in place of another, is no order that
    // was left out.
    let mut wrong = vec![];
    for (said, done) in [
        ("close steam, sorry, discord", "quit Discord"),
        ("close steam, I mean discord", "quit Discord"),
        ("close steam, actually discord", "quit Discord"),
        ("open Slack, actually no, Outlook", "open Outlook"),
        ("schließ discord ich meine steam", "quit Steam"),
        ("ouvre chrome pardon slack", "open Slack"),
        ("Slack 말고 Discord 열어줘", "open Discord"),
        ("Slackじゃなくて Discordを開いて", "open Discord"),
        ("close slack but leave discord open", "quit Slack"),
        ("close slack, leave discord open", "quit Slack"),
        ("close slack and leave discord open", "quit Slack"),
        ("do me a favor and mute discord", "mute Discord"),
        ("would you be so kind and open spotify", "open Spotify"),
        ("сделай потише пожалуйста", "level pc -10"),
        (
            "ugh Discord keeps pinging me, and I have a headache, mute it",
            "mute Discord",
        ),
        (
            "mute Discord, Tom and Steam are driving me mad",
            "mute Discord",
        ),
        ("it's late and loud, turn it down", "level pc -10"),
        ("turn it down and be quick", "level pc -10"),
        ("I'm leaving, so lock it up and good night", "power lock"),
        ("mach Discord stumm und zwar sofort", "mute Discord"),
        ("mach leiser und danke dir", "level pc -10"),
        ("baisse le son et merci beaucoup", "level pc -10"),
        ("ouvre Spotify et mets-le devant", "open Spotify"),
        ("öffne Spotify und zeig es mir", "open Spotify"),
        ("open Spotify and bring it to the front", "open Spotify"),
        ("mute Discord while I talk to Tom and Anna", "mute Discord"),
        ("mute Discord, I'm on Steam", "mute Discord"),
        ("quit Discord and maybe Steam", "quit Discord"),
    ] {
        let told = missing(said, &[done]);
        if !told.is_empty() {
            wrong.push(format!("{said}: {told}"))
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn nothing_grows_faster_than_the_text() {
    let apps = apps();
    let words = [
        "quit Discord and ",
        "\"quit ",
        "'a ",
        "и закрой дискорд ",
        "ディスコードを閉じて",
        "디스코드 ",
        "a.b.c/",
        "not ",
        "Slack Slack ",
        "1 2 3 ",
        "é\u{301}",
        "“",
        ". ",
    ];
    let mut slowest = (std::time::Duration::ZERO, "");
    for word in words {
        let said = &word.repeat(LONGEST / word.len());
        for (does, read) in [
            ("quit Discord", true),
            ("quit Discord", false),
            ("site paypal.com", true),
            ("site paypal.com", false),
            ("look Discord", false),
            ("look Slack", false),
            ("level pc 30", true),
        ] {
            let act = act(does);
            // The best of three, since the PC does other things as well.
            let took = (0..3)
                .map(|_| {
                    let from = std::time::Instant::now();
                    verdict(&apps, said, &act, read);
                    from.elapsed()
                })
                .min()
                .unwrap_or_default();
            slowest = slowest.max((took, word))
        }
        let from = std::time::Instant::now();
        step(said, "Discord", "field \"\"", Work::Write(said.to_owned()));
        slowest = slowest.max((from.elapsed(), word));
        // The end of a run, by the words of the same request.
        let (f, done) = (read(said), [act("quit Discord")]);
        let ordered = ["quit Slack", "level pc 30"].repeat(4);
        let ordered: Vec<Act> = ordered.into_iter().map(act).collect();
        let end = || {
            let from = std::time::Instant::now();
            let _ = (f.is_whole(&done), f.may_miss(&done));
            let _ = f.missing(&done, &ordered);
            from.elapsed()
        };
        slowest = slowest.max(((0..3).map(|_| end()).min().unwrap_or_default(), word))
    }
    println!("slowest {slowest:?}");
    let most = if cfg!(debug_assertions) { 400 } else { 20 };
    assert!(slowest.0.as_millis() < most, "{slowest:?}");
}
