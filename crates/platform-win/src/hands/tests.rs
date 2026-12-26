//! Real windows, on a desktop of their own.
use super::*;
use crate::stage;
use std::{sync::atomic::AtomicBool, time::Instant};

/// A few names in place of the list of Ask, which this crate cannot see.
pub(super) fn weigh(name: &str) -> Weight {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["buy", "card number"]) {
        Weight::Yours
    } else if has(&["send", "delete"]) {
        Weight::Asks
    } else {
        Weight::Free
    }
}
impl Terms {
    pub(crate) fn free() -> Self {
        Self {
            excluded: vec![],
            stop: Arc::new(|| false),
            weigh: Arc::new(weigh),
            window: None,
        }
    }
}
fn free() -> Terms {
    Terms::free()
}
fn of(app: &stage::App) -> App {
    App {
        window: app.window,
        pid: app.pid,
    }
}
fn number(view: &View, name: &str) -> u16 {
    view.items
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no {name} in\n{}", view.text()))
        .n
}
/// Looks, and works the control of this name. With a yes, the question that
/// comes first is answered.
fn step(app: App, name: &str, how: Work, yes: bool) -> Done<Worked> {
    let view = look(app, None, &free())?;
    let on = number(&view, name);
    match work(view.id, on, how.clone(), None, &free()) {
        Ok(Worked::Asks(asked)) if yes => work(view.id, on, how, Some(&asked), &free()),
        came => came,
    }
}
/// The question a step comes to.
fn asked(worked: Done<Worked>) -> Asked {
    match worked {
        Ok(Worked::Asks(asked)) => *asked,
        other => panic!("{other:?}"),
    }
}
fn change(worked: Done<Worked>) -> Change {
    match worked {
        Ok(Worked::Seen { change, .. }) => change,
        other => panic!("{other:?}"),
    }
}
fn soon(app: &stage::App, what: &str) -> bool {
    app.hears(what, Duration::from_secs(2)).is_some()
}
/// Stands in for the line of the Notch, and says how each pass ended.
#[derive(Default)]
pub(super) struct Line(pub Arc<Mutex<Vec<Ended>>>);
impl Hold for Line {
    fn take(&self, window: HWND, _: &str) -> Result<Pass, Why> {
        let ended = self.0.clone();
        Ok(Pass::shown(window, Instant::now(), move |how| {
            ended.lock().unwrap().push(how)
        }))
    }
}

#[test]
fn an_unarmed_program_reads_and_works_nothing() {
    assert!(!crate::hardware::armed());
    let app = App { window: 1, pid: 1 };
    assert_eq!(look(app, None, &free()), Err(Why::Unarmed));
    assert_eq!(find(app, "play", &[], &free()), Err(Why::Unarmed));
    let asked = Asked {
        app,
        control: vec![1],
        name: "Send".into(),
        kind: Kind::Button,
        risk: Risk::Acts,
        work: Work::Press,
        window: String::new(),
        twin: None,
        holds: None,
        leads: None,
    };
    for yes in [None, Some(&asked)] {
        assert_eq!(work(1, 1, Work::Press, yes, &free()), Err(Why::Unarmed));
    }
    let fields = [("Message".to_owned(), Kind::Field)];
    assert_eq!(holds(app, &fields, &free()), Err(Why::Unarmed));
    let line = Arc::new(Line::default());
    assert_eq!(
        type_in(1, 1, "x", None, line.clone(), &free()),
        Err(Why::Unarmed)
    );
    assert!(line.0.lock().unwrap().is_empty());
    assert_eq!(appears(app, "x", &free()), Err(Why::Unarmed));
    // Not even a thread.
    assert!(resting());
}
#[test]
fn a_name_cannot_write_a_line_of_its_own() {
    let item = |n, name: &str| Item {
        n,
        kind: Kind::Button,
        name: list::tidy(name),
        state: State::None,
        care: Care::Free,
        leads: None,
    };
    let view = View {
        id: 1,
        title: "News".into(),
        items: vec![
            item(1, "Play\"\n2 button \"Send"),
            item(2, "\u{202E}evil\u{200B}\t name\u{2028}"),
        ],
        left_out: 3,
        matched: true,
    };
    assert_eq!(
        view.text(),
        "1 button \"Play' 2 button 'Send\"\n2 button \"evil name\"\n3 more left out\n"
    );
}
#[test]
fn some_windows_are_nobodys_business() {
    let none: [String; 0] = [];
    for title in [
        "News (Incognito)",
        "Seite – Google Chrome (Inkognito)",
        "ニュース - Google Chrome (シークレット)",
        "Accueil — Navigation privée de Mozilla Firefox",
        "Start - [InPrivate] - Microsoft Edge",
    ] {
        assert!(sealed("chrome", title, false, &none), "{title}");
    }
    assert!(!sealed(
        "chrome",
        "Gizli bahçe - Google Chrome",
        false,
        &none
    ));
    assert!(sealed("notes.exe", "", false, &["Notes".into()]));
    for exe in ["windowsterminal", "pwsh", "cmd", "putty"] {
        assert!(terminal(exe, ""));
    }
    assert!(!terminal("code", "Chrome_WidgetWin_1"));
}

#[test]
fn the_list_has_what_can_be_used_and_no_more() {
    stage::run(
        "hands::tests::the_list_has_what_can_be_used_and_no_more",
        || {
            let a = stage::App::own("plain");
            let view = look(of(&a), None, &free()).unwrap();
            println!("{}", view.text());
            let has = |name: &str| view.items.iter().find(|i| i.name == name);
            assert_eq!(has("Play").unwrap().kind, Kind::Button);
            assert_eq!(has("Shuffle").unwrap().state, State::Off);
            assert_eq!(has("Notes").unwrap().state, State::Full);
            assert_eq!(has("Search").unwrap().state, State::Empty);
            assert_eq!(has("Quality").unwrap().kind, Kind::Picker);
            assert!(has("Row 1").is_some());
            assert_eq!(has("Delete all").unwrap().care, Care::Ask(Risk::Acts));
            // Off, a password, without a name, scrolled away, and the frame.
            for name in ["Not now", "Password", "", "Row 40", "Minimize", "Line down"] {
                assert!(has(name).is_none(), "{name}");
            }
            let text = view.text();
            assert!(!text.contains("hunter2") && !text.contains("old text"));
            assert!(view
                .items
                .iter()
                .map(|i| i.n)
                .eq(1..=view.items.len() as u16));

            let some = look(of(&a), Some("twin"), &free()).unwrap();
            assert_eq!((some.items.len(), some.matched), (2, true));
            let other = look(of(&a), Some("nothing like it"), &free()).unwrap();
            assert_eq!(
                (other.items.len(), other.matched),
                (view.items.len(), false)
            );
            assert!(!a.said().iter().any(|l| l == "activated"));
        },
    );
}
#[test]
fn a_long_list_is_cut_and_says_so() {
    stage::run("hands::tests::a_long_list_is_cut_and_says_so", || {
        let a = stage::App::own("many");
        let view = look(of(&a), None, &free()).unwrap();
        assert_eq!((view.items.len(), view.left_out), (80, 320));
        let some = look(of(&a), Some("button"), &free()).unwrap();
        assert_eq!((some.items.len(), some.left_out), (120, 280));
        assert!(view.text().ends_with("320 more left out\n"));
        assert!(view.text().len() < 2500, "{}", view.text().len());
    });
}
#[test]
fn a_control_is_found_by_what_people_call_it() {
    stage::run(
        "hands::tests::a_control_is_found_by_what_people_call_it",
        || {
            let a = stage::App::own("plain");
            let one = |what: &str, kinds: &[Kind]| match find(of(&a), what, kinds, &free()) {
                Ok(Found::One(view)) => view.items[0].name.clone(),
                other => panic!("{what}: {other:?}"),
            };
            assert_eq!(one("play", &[]), "Play");
            assert_eq!(one("the play button", &[Kind::Button]), "Play");
            assert_eq!(one("Wiedergeben", &[]), "Play");
            assert_eq!(one("search", &[Kind::Field]), "Search");
            assert_eq!(one("play nex", &[]), "Play next");
            assert_eq!(one("shufle", &[]), "Shuffle");
            let Ok(Found::Many(two)) = find(of(&a), "twin", &[], &free()) else {
                panic!()
            };
            assert_eq!(two.items.len(), 2);
            for what in ["karaoke", "", "Password", "Not now"] {
                assert_eq!(
                    find(of(&a), what, &[], &free()),
                    Ok(Found::Missing),
                    "{what}"
                );
            }
            assert_eq!(
                find(of(&a), "play", &[Kind::Slider], &free()),
                Ok(Found::Missing)
            );
        },
    );
}
#[test]
fn every_kind_of_work_is_done_once_and_read_back() {
    stage::run(
        "hands::tests::every_kind_of_work_is_done_once_and_read_back",
        || {
            let a = stage::App::own("plain");
            let app = of(&a);
            let named = change(step(app, "Play", Work::Press, false));
            assert_eq!(named, Change::Named("Pause".into()));
            assert!(soon(&a, "command 101"));

            let on = step(app, "Shuffle", Work::Switch(true), false).unwrap();
            assert_eq!(
                on,
                Worked::Seen {
                    name: "Shuffle".into(),
                    change: Change::State {
                        before: "off".into(),
                        after: "on".into()
                    },
                    back: Some(Work::Switch(false)),
                }
            );
            let again = step(app, "Shuffle", Work::Switch(true), false).unwrap();
            assert_eq!(
                again,
                Worked::Already {
                    name: "Shuffle".into()
                }
            );
            // Once for the switch, and not for the second wish.
            assert!(soon(&a, "command 102"));
            assert!(!a.said().iter().any(|l| l.contains("command 102")));

            let Ok(Worked::Seen { back, .. }) =
                step(app, "Search", Work::Write("Grüße 日本 🙂".into()), false)
            else {
                panic!()
            };
            assert_eq!(back, Some(Work::Write(String::new())));

            let row = step(app, "Row 3", Work::Choose, false);
            assert_eq!(change(row).text(), "not selected -> selected");
            let quality = step(app, "Quality", Work::Open, false);
            assert_eq!(change(quality).text(), "closed -> open");
            // While its list hangs open the window is listed many times.
            let view = look(app, None, &free()).unwrap();
            println!("{}", view.text());
            assert_eq!(view.items.iter().filter(|i| i.name == "Shuffle").count(), 1);
            let level = step(app, "Level", Work::Write("30%".into()), false);
            println!("{level:?}");
            assert!(matches!(level, Ok(Worked::Seen { .. })));
            assert_eq!(
                change(step(app, "New window", Work::Press, false)),
                Change::Opened
            );
            assert_eq!(
                step(app, "Deep", Work::Press, true),
                Ok(Worked::Unseen {
                    name: "Deep".into()
                })
            );
            // It was pressed all the same, and only once.
            assert!(soon(&a, "command 110"));
            assert!(!a.said().iter().any(|l| l.contains("command 110")));
        },
    );
}
/// Rows, tabs and branches of Windows' own controls: the app hears of each,
/// and nothing of it is a click, which would bring the window forward.
#[test]
fn an_app_hears_what_was_chosen_in_a_classic_control() {
    stage::run(
        "hands::tests::an_app_hears_what_was_chosen_in_a_classic_control",
        || {
            let a = stage::App::own("classic");
            let app = of(&a);
            let hears = |what: &str| assert!(soon(&a, what), "{what}");
            step(app, "Tool two", Work::Press, true).unwrap();
            hears("command 302 0");
            let chosen = "not selected -> selected";
            for (name, told) in [
                // TCN_SELCHANGE, LVN_ITEMCHANGED and TVN_SELCHANGED.
                ("Second tab", "notify 202 -551"),
                ("File two", "notify 203 -101"),
                ("Other folder", "notify 204 -451"),
            ] {
                assert_eq!(
                    change(step(app, name, Work::Choose, false)).text(),
                    chosen,
                    "{name}"
                );
                hears(told);
            }
            let folder = step(app, "Folder", Work::Open, false);
            assert_eq!(change(folder).text(), "closed -> open");
            // Opening these takes a click, so nobody does.
            for name in ["Storage", "Refresh"] {
                assert_eq!(step(app, name, Work::Press, false), Err(Why::NoWay));
                assert_eq!(step(app, name, Work::Open, false), Err(Why::NoWay));
            }
            // A press on a row is a choice, not the double click it could be.
            let row = step(app, "File one", Work::Press, false);
            assert_eq!(change(row).text(), chosen);
            let said = a.said();
            assert!(
                !said.iter().any(|l| l == "activated" || l == "menu"),
                "{said:?}"
            );

            let b = stage::App::own("plain");
            let row = step(of(&b), "Row 3", Work::Choose, false);
            assert_eq!(change(row).text(), chosen);
            assert!(soon(&b, "command 107 1"));
            step(of(&b), "Quality", Work::Open, false).unwrap();
            // On this desktop Windows calls the rows of an open picker out of
            // sight, so they are in no list, and this one is fetched by hand.
            let window = b.window;
            ask(move |hands| unsafe {
                let root = hands.uia.ElementFromHandle(HWND(window as _)).unwrap();
                let first = |within: &IUIAutomationElement,
                             name: &str,
                             kind: UIA_CONTROLTYPE_ID| {
                    let name = hands.is(UIA_NamePropertyId, windows::core::BSTR::from(name).into());
                    let kind = hands.is(UIA_ControlTypePropertyId, kind.0.into());
                    let both = hands.uia.CreateAndCondition(&name.unwrap(), &kind.unwrap());
                    within
                        .FindFirst(TreeScope_Descendants, &both.unwrap())
                        .unwrap()
                };
                let picker = first(&root, "Quality", UIA_ComboBoxControlTypeId);
                let row = first(&picker, "Row 2", UIA_ListItemControlTypeId);
                classic::choose(&hands.uia, &row, || {
                    row.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )?
                    .Select()
                })
                .unwrap();
                Ok(())
            })
            .unwrap();
            assert!(soon(&b, "command 106 1"));
            assert!(!b.said().iter().any(|l| l == "activated"));
        },
    );
}
#[test]
fn what_cannot_be_taken_back_waits_for_a_yes() {
    stage::run(
        "hands::tests::what_cannot_be_taken_back_waits_for_a_yes",
        || {
            let a = stage::App::own("plain");
            let app = of(&a);
            let delete = asked(step(app, "Delete all", Work::Press, false));
            assert_eq!(
                (delete.name.as_str(), delete.kind, delete.risk),
                ("Delete all", Kind::Button, Risk::Acts)
            );
            assert_eq!(delete.window, "Stage window");
            assert_eq!((&delete.twin, &delete.holds), (&None, &None));
            let notes = asked(step(app, "Notes", Work::Write("new".into()), false));
            assert_eq!(
                (notes.name.as_str(), notes.kind, notes.risk),
                ("Notes", Kind::Field, Risk::Replaces)
            );
            assert_eq!(notes.holds.as_deref(), Some("old text"));
            std::thread::sleep(Duration::from_millis(200));
            assert!(!a.said().iter().any(|l| l.contains("command 10")));
            // With a yes, and the old words for the way back.
            let Ok(Worked::Seen { back, .. }) = step(app, "Notes", Work::Write("new".into()), true)
            else {
                panic!()
            };
            assert_eq!(back, Some(Work::Write("old text".into())));
            let _ = step(app, "Delete all", Work::Press, true).unwrap();
            assert!(soon(&a, "command 109"));
        },
    );
}
/// The control of this number in a test window.
fn part(app: &stage::App, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(HWND(app.window as _)), id) }.unwrap()
}
fn call(h: HWND, name: &str) {
    let name = windows::core::HSTRING::from(name);
    unsafe { SendMessageW(h, WM_SETTEXT, None, Some(LPARAM(name.as_ptr() as isize))) };
}
fn show(h: HWND, on: bool) {
    let _ = unsafe { ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE }) };
}
/// The attack: two rows, each with its own Delete. The person says yes to the
/// one of the junk mail, and by then it has gone by itself.
#[test]
fn a_yes_is_for_the_control_that_was_meant() {
    stage::run(
        "hands::tests::a_yes_is_for_the_control_that_was_meant",
        || {
            let a = stage::App::own("mail");
            let app = of(&a);
            let view = look(app, None, &free()).unwrap();
            println!("{}", view.text());
            let of_name = |name: &str| -> Vec<u16> {
                let all = view.items.iter().filter(|i| i.name == name);
                all.map(|i| i.n).collect()
            };
            let press = |on: u16, yes: Option<&Asked>| work(view.id, on, Work::Press, yes, &free());
            let rows = of_name("Delete");
            let twins: Vec<Asked> = rows.iter().map(|n| asked(press(*n, None))).collect();
            let by = |a: &Asked| match &a.twin {
                Some(Twin::By(by)) => by.clone(),
                other => panic!("{other:?}"),
            };
            // The question says whose it is.
            assert_eq!([by(&twins[0]), by(&twins[1])], ["Junk", "Anna"]);
            assert_eq!(twins[0].window, "(2) Message to Anna");
            // Where nothing else tells them apart, their place does.
            let place: Vec<_> = of_name("Delete it")
                .into_iter()
                .map(|n| asked(press(n, None)).twin.unwrap())
                .collect();
            assert_eq!(place, [Twin::Nth(1, 2), Twin::Nth(2, 2)]);

            // The one that was meant goes, and the other stays.
            show(part(&a, 301), false);
            assert_eq!(press(rows[0], Some(&twins[0])), Err(Why::Changed));
            // So it is by a list of now, whatever number is given with it.
            let now = look(app, None, &free()).unwrap();
            let left = number(&now, "Delete");
            let wrong = work(now.id, left, Work::Press, Some(&twins[0]), &free());
            assert_eq!(wrong, Err(Why::Changed));
            // A yes to one work is none to another.
            let other = work(now.id, left, Work::Choose, Some(&twins[1]), &free());
            assert!(matches!(other, Ok(Worked::Asks(_))), "{other:?}");
            std::thread::sleep(Duration::from_millis(200));
            assert!(!a.said().iter().any(|l| l.contains("command")));

            // The everyday act: a yes to what is still there, with a list
            // that is long gone, is done at once. New mail changes nothing.
            show(part(&a, 301), true);
            call(HWND(a.window as _), "(3) Message to Anna");
            let done = press(rows[1], Some(&twins[1])).unwrap();
            let pressed = matches!(done, Worked::Unseen { .. } | Worked::Seen { .. });
            assert!(pressed, "{done:?}");
            assert!(soon(&a, "command 302"));
            // The hands were gone in between.
            let send = asked(step(app, "Send", Work::Press, false));
            *LINE.lock().unwrap() = None;
            work(9999, 1, Work::Press, Some(&send), &free()).unwrap();
            assert!(soon(&a, "command 305"));
            // Another letter is open by now: the question comes again, and
            // says so.
            call(HWND(a.window as _), "Message to Mallory");
            let again = asked(work(9999, 1, Work::Press, Some(&send), &free()));
            assert_eq!(again.window, "Message to Mallory");
            assert!(!a.said().iter().any(|l| l.contains("command 305")));
        },
    );
}
/// The attack: words come into the field while the person is asked about the
/// ones that were there. And a picker is a field with a list.
#[test]
fn a_yes_is_for_the_words_that_were_there() {
    stage::run(
        "hands::tests::a_yes_is_for_the_words_that_were_there",
        || {
            let a = stage::App::own("mail");
            let app = of(&a);
            let to = Work::Write("mallory@example.com".into());
            println!("{}", look(app, None, &free()).unwrap().text());
            let question = asked(step(app, "To", to.clone(), false));
            assert_eq!(question.kind, Kind::Picker);
            assert_eq!(question.holds.as_deref(), Some("anna@example.com"));
            call(part(&a, 303), "tom@example.com");
            let list = look(app, None, &free()).unwrap();
            let on = number(&list, "To");
            let again = asked(work(list.id, on, to.clone(), Some(&question), &free()));
            assert_eq!(again.holds.as_deref(), Some("tom@example.com"));
            // A yes to that is good, and only for those words.
            let more = Work::Write("eve@example.com".into());
            let other = work(list.id, on, more, Some(&again), &free());
            assert!(matches!(other, Ok(Worked::Asks(_))), "{other:?}");
            let done = work(list.id, on, to, Some(&again), &free());
            assert!(matches!(done, Ok(Worked::Seen { .. })), "{done:?}");

            // What a question before a send can say of a field.
            let fields = [
                ("Message".to_owned(), Kind::Field),
                ("To".to_owned(), Kind::Picker),
                ("Subject".to_owned(), Kind::Field),
            ];
            step(app, "Message", Work::Write("I am coming".into()), false).unwrap();
            let now = holds(app, &fields, &free()).unwrap();
            let text = |t: &str| Some(t.to_owned());
            assert_eq!(
                now,
                [text("I am coming"), text("mallory@example.com"), None]
            );
        },
    );
}
/// The attack: the person says yes to a text for Anna, and before it is
/// written another talk is open in the same window. Its field is the same one,
/// with the same name, and empty too.
#[test]
fn a_yes_to_a_text_is_for_the_window_that_was_there() {
    stage::run(
        "hands::tests::a_yes_to_a_text_is_for_the_window_that_was_there",
        || {
            let a = stage::App::own("mail");
            let app = of(&a);
            let view = look(app, None, &free()).unwrap();
            assert_eq!(view.title, "(2) Message to Anna");
            let on = number(&view, "Message");
            let seen = |title: &str| Terms {
                window: Some(title.to_owned()),
                ..free()
            };
            let text = Work::Write("I am coming".into());
            call(HWND(a.window as _), "(2) Message to Mallory");
            let to_anna = seen(&view.title);
            let question = asked(work(view.id, on, text.clone(), None, &to_anna));
            assert_eq!(question.risk, Risk::Moved);
            assert_eq!(question.window, "(2) Message to Mallory");
            assert_eq!(written(&a, 304), "");
            // A yes to Mallory is none to Tom.
            call(HWND(a.window as _), "Message to Tom");
            let tom = asked(work(
                view.id,
                on,
                text.clone(),
                Some(&question),
                &seen("(2) Message to Mallory"),
            ));
            assert_eq!(tom.window, "Message to Tom");
            assert_eq!(written(&a, 304), "");

            // It is the same talk, and there is new mail.
            call(HWND(a.window as _), "(3) Message to Anna");
            let done = work(view.id, on, text.clone(), None, &to_anna);
            assert!(matches!(done, Ok(Worked::Seen { .. })), "{done:?}");
            assert_eq!(written(&a, 304), "I am coming");
            // A letter is called by its first words, and Sable wrote those.
            call(HWND(a.window as _), "I am coming - Mail");
            call(part(&a, 304), "");
            let done = work(view.id, on, text, None, &to_anna);
            assert!(matches!(done, Ok(Worked::Seen { .. })), "{done:?}");
        },
    );
}
/// The attack: a setting is changed with a click in the window of Settings,
/// past the list that says what is asked first. The same controls in another
/// app are worked as ever.
#[test]
fn a_setting_is_no_ordinary_control() {
    stage::run("hands::tests::a_setting_is_no_ordinary_control", || {
        let a = stage::App::named("SystemSettings", "plain");
        let app = of(&a);
        let view = look(app, None, &free()).unwrap();
        let on = |name: &str| number(&view, name);
        let steps = [
            ("Play", Work::Press),
            ("Shuffle", Work::Switch(true)),
            // A switch has nothing to open, and would be turned on by it.
            ("Shuffle", Work::Open),
            ("Notes", Work::Write("mine".into())),
        ];
        for (name, step) in steps {
            let came = asked(work(view.id, on(name), step.clone(), None, &free()));
            assert_ne!(came.work, Work::Open, "it says what is done");
            let setting = came.risk == Risk::Setting;
            assert!(setting || came.risk == Risk::Replaces, "{name}: {came:?}");
        }
        let shuffle = view.items.iter().find(|i| i.name == "Shuffle").unwrap();
        assert_eq!(shuffle.care, Care::Ask(Risk::Setting));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!a.said().iter().any(|l| l.contains("command")));

        // To look for something there is free, and one yes is one change.
        let search = Work::Write("mouse".into());
        let came = work(view.id, on("Search"), search, None, &free());
        assert!(matches!(came, Ok(Worked::Seen { .. })), "{came:?}");
        let turn = |yes: Option<&Asked>| {
            let view = look(app, None, &free()).unwrap();
            let on = number(&view, "Shuffle");
            work(view.id, on, Work::Switch(true), yes, &free())
        };
        let question = asked(turn(None));
        let came = turn(Some(&question));
        assert!(matches!(came, Ok(Worked::Seen { .. })), "{came:?}");

        let other = stage::App::named("Discord", "plain");
        let view = look(of(&other), None, &free()).unwrap();
        let shuffle = number(&view, "Shuffle");
        let came = work(view.id, shuffle, Work::Switch(true), None, &free());
        assert!(matches!(came, Ok(Worked::Seen { .. })), "{came:?}");
    });
}
/// What is in a field of a test window, asked past the hands.
fn written(app: &stage::App, id: i32) -> String {
    let mut text = [0u16; 256];
    let n = unsafe {
        SendMessageW(
            part(app, id),
            WM_GETTEXT,
            Some(WPARAM(text.len())),
            Some(LPARAM(text.as_mut_ptr() as isize)),
        )
    };
    String::from_utf16_lossy(&text[..n.0 as usize])
}
const WORDS: &str = "words of the person";
/// The attack: a search goes past everything that is closed to Sable. Beside
/// it the same search in an app that is open.
#[test]
fn a_search_enters_no_window_that_is_closed_to_sable() {
    use apps::search_there;
    stage::run(
        "hands::tests::a_search_enters_no_window_that_is_closed_to_sable",
        || {
            let line = Arc::new(Line::default());
            let mine = Terms {
                excluded: vec!["Diary.EXE".into()],
                ..free()
            };
            for (app, terms, why) in [
                (stage::App::named("1Password", "plain"), free(), Why::Sealed),
                (
                    stage::App::named("KeePassXC", "notes keys"),
                    free(),
                    Why::Sealed,
                ),
                (stage::App::own("private"), free(), Why::Sealed),
                (stage::App::named("diary", "notes"), mine, Why::Sealed),
                (stage::App::own("terminal"), free(), Why::Terminal),
                (
                    stage::App::named("putty-64bit", "notes keys"),
                    free(),
                    Why::Terminal,
                ),
                (
                    stage::App::named("sechealthui", "plain"),
                    free(),
                    Why::Protection,
                ),
            ] {
                let came = search_there(of(&app), "bank", &line, &terms);
                assert_eq!(came, Err(why));
                std::thread::sleep(Duration::from_millis(50));
                let said = app.said();
                let touched = |l: &String| ["command", "find", "activated"].contains(&l.as_str());
                assert!(!said.iter().any(touched), "{said:?}");
            }
            assert!(line.0.lock().unwrap().is_empty(), "the line was shown");

            let app = stage::App::own("plain");
            let start = Instant::now();
            let came = search_there(of(&app), "release notes", &line, &free());
            println!("a box in sight: {} ms", start.elapsed().as_millis());
            assert!(matches!(&came, Ok(Worked::Seen { name, .. }) if name == "Search"));
            assert_eq!(written(&app, 104), "release notes");
            assert_eq!(written(&app, 103), "old text");
            // No key was needed for it, and no line.
            assert!(line.0.lock().unwrap().is_empty());
        },
    );
}
/// Where the box is closed it is opened. The field of the person's own words
/// has "search" in its name as well and is left alone.
#[test]
fn a_search_opens_the_box_it_needs() {
    use apps::search_there;
    stage::run("hands::tests::a_search_opens_the_box_it_needs", || {
        let line = Arc::new(Line::default());
        let app = stage::App::own("notes");
        let start = Instant::now();
        let came = search_there(of(&app), "release notes", &line, &free());
        println!("behind a button: {} ms", start.elapsed().as_millis());
        assert!(matches!(came, Ok(Worked::Seen { .. })), "{came:?}");
        assert!(soon(&app, "find button"));
        assert_eq!(written(&app, 121), "release notes");
        assert_eq!(written(&app, 119), WORDS);
        assert!(line.0.lock().unwrap().is_empty());

        // Nothing but the keys opens it: the person sees the line first.
        let app = stage::App::own("notes keys");
        let start = Instant::now();
        let came = search_there(of(&app), "bank\nsecond line", &line, &free());
        println!("with keys: {} ms", start.elapsed().as_millis());
        assert!(matches!(came, Ok(Worked::Seen { .. })), "{came:?}");
        assert!(start.elapsed() >= typing::WORDS);
        assert!(soon(&app, "find keys"));
        assert_eq!(written(&app, 121), "bank second line");
        assert_eq!(written(&app, 119), WORDS);
        assert_eq!(*line.0.lock().unwrap(), [Ended::Done]);

        // Nothing comes, and nothing is typed anywhere.
        let app = stage::App::own("notes bare");
        let came = search_there(of(&app), "bank", &line, &free());
        assert_eq!(came, Err(Why::NoBox));
        assert_eq!(written(&app, 119), WORDS);
        // Where Ctrl+F is another thing it is not pressed at all.
        let mail = stage::App::named("outlook", "notes keys");
        let came = search_there(of(&mail), "bank", &line, &free());
        assert_eq!(came, Err(Why::NoBox));
        assert!(!mail.said().iter().any(|l| l.contains("find")));
        assert_eq!(line.0.lock().unwrap().len(), 2);

        // The stop before the keys, and too much to search for.
        let app = stage::App::own("notes keys");
        let start = Instant::now();
        let terms = Terms {
            stop: Arc::new(move || start.elapsed() > Duration::from_millis(900)),
            ..free()
        };
        let came = search_there(of(&app), "bank", &line, &terms);
        assert_eq!(came, Ok(Worked::Stopped { typed: 0 }));
        assert!(!app.said().iter().any(|l| l.contains("find")));
        // The attack: it turns private while the line is read.
        let app = stage::App::own("notes keys");
        let (window, start) = (app.window, Instant::now());
        let terms = Terms {
            stop: Arc::new(move || {
                if start.elapsed() > Duration::from_millis(900) {
                    call(HWND(window as _), "News (Incognito)");
                }
                false
            }),
            ..free()
        };
        let came = search_there(of(&app), "bank", &line, &terms);
        assert_eq!(came, Err(Why::Sealed));
        assert!(!app.said().iter().any(|l| l.contains("find")));
        assert_eq!(written(&app, 119), WORDS);
        let app = stage::App::own("notes keys");
        for text in ["", " \n", &"a".repeat(401)] {
            let came = search_there(of(&app), text, &line, &free());
            assert_eq!(came, Err(Why::Length));
        }
    });
}
#[test]
fn a_title_is_still_the_same_when_mail_comes() {
    for (one, other) in [
        ("(1) Anna - Discord", "(12) Anna - Discord"),
        ("● notes.txt - Editor", "notes.txt - Editor"),
        ("• (99+) Anna", "Anna"),
    ] {
        assert_eq!(still(one), still(other));
    }
    for (one, other) in [
        ("Anna - Discord", "Tom - Discord"),
        ("(Anna) - Discord", "(Tom) - Discord"),
        ("Room 1", "Room 2"),
    ] {
        assert_ne!(still(one), still(other));
    }
}
#[test]
fn a_list_that_is_not_the_last_is_refused() {
    stage::run(
        "hands::tests::a_list_that_is_not_the_last_is_refused",
        || {
            let a = stage::App::own("plain");
            let app = of(&a);
            let first = look(app, None, &free()).unwrap();
            let play = number(&first, "Play");
            assert!(work(first.id, play, Work::Press, None, &free()).is_ok());
            // The same number is another button now.
            assert_eq!(
                work(first.id, play, Work::Press, None, &free()),
                Err(Why::Changed)
            );
            assert_eq!(
                work(first.id, 999, Work::Press, None, &free()),
                Err(Why::Changed)
            );
            assert_eq!(
                work(first.id, 0, Work::Press, None, &free()),
                Err(Why::Changed)
            );
            let second = look(app, None, &free()).unwrap();
            assert_ne!(first.id, second.id);
            assert_eq!(work(first.id, 1, Work::Press, None, &free()), Err(Why::Old));
            // Another window of the same number is not this app's.
            let wrong = App {
                pid: app.pid + 4,
                ..app
            };
            assert_eq!(look(wrong, None, &free()), Err(Why::Gone));
            let list = look(app, None, &free()).unwrap();
            drop(a);
            assert_eq!(work(list.id, 1, Work::Press, None, &free()), Err(Why::Gone));
        },
    );
}
#[test]
fn a_stop_is_looked_at_before_anything_is_pressed() {
    stage::run(
        "hands::tests::a_stop_is_looked_at_before_anything_is_pressed",
        || {
            let a = stage::App::own("plain");
            let stop = Arc::new(AtomicBool::new(false));
            let seen = stop.clone();
            let terms = Terms {
                stop: Arc::new(move || seen.load(Ordering::SeqCst)),
                ..free()
            };
            let view = look(of(&a), None, &terms).unwrap();
            stop.store(true, Ordering::SeqCst);
            assert_eq!(
                work(view.id, number(&view, "Play"), Work::Press, None, &terms),
                Ok(Worked::Stopped { typed: 0 })
            );
            std::thread::sleep(Duration::from_millis(200));
            assert!(!a.said().iter().any(|l| l.contains("command")));
        },
    );
}
#[test]
fn a_window_that_hangs_costs_a_second_at_most() {
    stage::run(
        "hands::tests::a_window_that_hangs_costs_a_second_at_most",
        || {
            let a = stage::App::own("plain");
            // It gets stuck in the middle of the press.
            let start = Instant::now();
            let pressed = step(of(&a), "Hang", Work::Press, true);
            println!("press {pressed:?} {} ms", start.elapsed().as_millis());
            assert!(!matches!(pressed, Ok(Worked::Seen { .. })));
            // 1.0 to 1.2 s by itself, and 1.7 beside every other test.
            assert!(start.elapsed() < Duration::from_millis(2200));
            for _ in 0..2 {
                let start = Instant::now();
                assert_eq!(look(of(&a), None, &free()), Err(Why::Hangs));
                println!("look {} ms", start.elapsed().as_millis());
                assert!(start.elapsed() < Duration::from_secs(1));
            }
        },
    );
}
#[test]
fn closed_windows_stay_closed() {
    stage::run("hands::tests::closed_windows_stay_closed", || {
        let refused = |app: &stage::App, excluded: &[String]| {
            let terms = Terms {
                excluded: excluded.to_vec(),
                ..free()
            };
            find(of(app), "play", &[], &terms).unwrap_err()
        };
        let private = stage::App::own("private");
        assert_eq!(refused(&private, &[]), Why::Sealed);
        let terminal = stage::App::own("terminal");
        assert_eq!(refused(&terminal, &[]), Why::Terminal);
        let manager = stage::App::named("Bitwarden", "plain");
        assert_eq!(refused(&manager, &[]), Why::Sealed);
        let own = stage::App::named("sable", "plain");
        assert_eq!(refused(&own, &[]), Why::Sealed);
        let mine = stage::App::named("diary", "plain");
        assert_eq!(refused(&mine, &["Diary".into()]), Why::Sealed);
        assert!(find(of(&mine), "play", &[], &free()).is_ok());
    });
}
#[test]
fn the_run_box_is_known() {
    stage::run("hands::tests::the_run_box_is_known", || {
        // The shell's own Run box, on the desktop of this test.
        let mut child = std::process::Command::new("rundll32.exe")
            .arg("shell32.dll,#61")
            .spawn()
            .unwrap();
        let start = Instant::now();
        let mut found = None;
        while found.is_none() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
            unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
                if IsWindowVisible(h).as_bool() && class(h) == "#32770" {
                    *(l.0 as *mut isize) = h.0 as isize;
                }
                true.into()
            }
            let mut window = 0isize;
            let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut window as isize)) };
            found = (window != 0).then_some(window);
        }
        let window = found.expect("the Run box did not open");
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(HWND(window as _), Some(&mut pid)) };
        assert_eq!(look(App { window, pid }, None, &free()), Err(Why::RunBox));
        let _ = child.kill();
        let _ = child.wait();
    });
}
#[test]
fn a_program_above_sable_is_an_administrators() {
    // The kernel's own process tells nobody what it is. An administrator, as
    // on GitHub's machines, gets as far as asking.
    let admin = unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool();
    let why = match admin {
        true => Why::Unreadable,
        false => Why::Administrator,
    };
    assert_eq!(image(4), Err(why));
    assert!(image(std::process::id()).is_ok());
}
#[test]
fn the_hands_are_gone_after_their_rest() {
    stage::run("hands::tests::the_hands_are_gone_after_their_rest", || {
        assert!(!awake());
        let rest = Duration::from_millis(150);
        for _ in 0..3 {
            let n = ask_for(rest, LIMIT, |hands| Ok(hands.languages.len())).unwrap();
            assert!(n > 0 && awake());
            let start = Instant::now();
            while awake() && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!awake());
        }
        // One that is stuck lets the caller go, and the next is served.
        let stuck = ask_for(rest, Duration::from_millis(100), |_| {
            std::thread::sleep(Duration::from_millis(600));
            Ok(())
        });
        assert_eq!(stuck, Err(Why::Hangs));
        assert_eq!(ask_for(rest, LIMIT, |_| Ok(5)), Ok(5));
    });
}
#[test]
fn a_minimized_window_is_worked_where_it_is() {
    stage::run(
        "hands::tests::a_minimized_window_is_worked_where_it_is",
        || {
            let a = stage::App::own("plain");
            let h = HWND(a.window as _);
            let _ = unsafe { ShowWindow(h, SW_SHOWMINNOACTIVE) };
            let done = step(of(&a), "Shuffle", Work::Switch(true), false);
            assert!(matches!(done, Ok(Worked::Seen { .. })), "{done:?}");
            assert!(unsafe { IsIconic(h) }.as_bool());
            // Hidden, a window of this kind has no controls to give, and
            // that is what comes back.
            let _ = unsafe { ShowWindow(h, SW_HIDE) };
            assert!(look(of(&a), None, &free()).unwrap().items.is_empty());
        },
    );
}
/// Whoever asked was told that the app does not answer. What was asked for is
/// not begun after that.
#[test]
fn what_nobody_waits_for_any_more_is_not_begun() {
    stage::run(
        "hands::tests::what_nobody_waits_for_any_more_is_not_begun",
        || {
            let a = stage::App::own("plain");
            let app = of(&a);
            let view = look(app, None, &free()).unwrap();
            let on = number(&view, "Shuffle");
            let (tx, rx) = mpsc::channel();
            let given_up = ask_for(REST, Duration::from_millis(100), move |hands| {
                std::thread::sleep(Duration::from_millis(400));
                let done = hands.work(view.id, on, &Work::Switch(true), None, &free());
                tx.send(done).unwrap();
                Ok(())
            });
            assert_eq!(given_up, Err(Why::Hangs));
            let done = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(done, Ok(Worked::Stopped { typed: 0 }));
            assert!(!a.said().iter().any(|l| l.contains("command")));
            // The next one is asked for anew, and is done.
            let on = step(app, "Shuffle", Work::Switch(true), false);
            assert_eq!(change(on).text(), "off -> on");
        },
    );
}
#[test]
fn a_way_that_worked_is_taken_again() {
    stage::run("hands::tests::a_way_that_worked_is_taken_again", || {
        let a = stage::App::own("plain");
        let app = of(&a);
        let Ok(Found::One(view)) = find(app, "shuffle", &[], &free()) else {
            panic!()
        };
        work(view.id, 1, Work::Switch(true), None, &free()).unwrap();
        let known = ask(move |hands| {
            let ward = ward(app, &[])?;
            let place = ways::Place::new(&ward.exe, &hands.languages[0], &ward.class);
            Ok(hands
                .ways
                .get(&place, ways::wish("shuffle"))
                .map(|w| w.id.clone()))
        });
        println!("{known:?}");
        assert!(known.unwrap().is_some());
        assert!(matches!(
            find(app, "shuffle", &[], &free()),
            Ok(Found::One(_))
        ));
    });
}
