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
/// Looks, and works the control of this name.
fn step(app: App, name: &str, how: Work, yes: bool) -> Done<Worked> {
    let view = look(app, None, &free())?;
    work(view.id, number(&view, name), how, yes, &free())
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
    assert_eq!(work(1, 1, Work::Press, true, &free()), Err(Why::Unarmed));
    let line = Arc::new(Line::default());
    assert_eq!(
        type_in(1, 1, "x", true, line.clone(), &free()),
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
    };
    let view = View {
        id: 1,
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
            assert_eq!(change(row).text(), "not chosen -> chosen");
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
                step(app, "Deep", Work::Press, false),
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
            step(app, "Tool two", Work::Press, false).unwrap();
            hears("command 302 0");
            let chosen = "not chosen -> chosen";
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
            assert_eq!(
                step(app, "Delete all", Work::Press, false),
                Ok(Worked::Asks {
                    name: "Delete all".into(),
                    kind: Kind::Button,
                    risk: Risk::Acts
                })
            );
            assert_eq!(
                step(app, "Notes", Work::Write("new".into()), false),
                Ok(Worked::Asks {
                    name: "Notes".into(),
                    kind: Kind::Field,
                    risk: Risk::Replaces
                })
            );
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
#[test]
fn a_list_that_is_not_the_last_is_refused() {
    stage::run(
        "hands::tests::a_list_that_is_not_the_last_is_refused",
        || {
            let a = stage::App::own("plain");
            let app = of(&a);
            let first = look(app, None, &free()).unwrap();
            let play = number(&first, "Play");
            assert!(work(first.id, play, Work::Press, false, &free()).is_ok());
            // The same number is another button now.
            assert_eq!(
                work(first.id, play, Work::Press, false, &free()),
                Err(Why::Changed)
            );
            assert_eq!(
                work(first.id, 999, Work::Press, false, &free()),
                Err(Why::Changed)
            );
            assert_eq!(
                work(first.id, 0, Work::Press, false, &free()),
                Err(Why::Changed)
            );
            let second = look(app, None, &free()).unwrap();
            assert_ne!(first.id, second.id);
            assert_eq!(
                work(first.id, 1, Work::Press, false, &free()),
                Err(Why::Old)
            );
            // Another window of the same number is not this app's.
            let wrong = App {
                pid: app.pid + 4,
                ..app
            };
            assert_eq!(look(wrong, None, &free()), Err(Why::Gone));
            let list = look(app, None, &free()).unwrap();
            drop(a);
            assert_eq!(
                work(list.id, 1, Work::Press, false, &free()),
                Err(Why::Gone)
            );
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
                work(view.id, number(&view, "Play"), Work::Press, false, &terms),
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
            let view = look(of(&a), None, &free()).unwrap();
            // It gets stuck in the middle of the press.
            let start = Instant::now();
            let pressed = work(view.id, number(&view, "Hang"), Work::Press, false, &free());
            println!("press {pressed:?} {} ms", start.elapsed().as_millis());
            assert!(!matches!(pressed, Ok(Worked::Seen { .. })));
            assert!(start.elapsed() < Duration::from_millis(1500));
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
    // The kernel's own process tells nobody what it is.
    assert_eq!(image(4), Err(Why::Administrator));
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
#[test]
fn a_way_that_worked_is_taken_again() {
    stage::run("hands::tests::a_way_that_worked_is_taken_again", || {
        let a = stage::App::own("plain");
        let app = of(&a);
        let Ok(Found::One(view)) = find(app, "shuffle", &[], &free()) else {
            panic!()
        };
        work(view.id, 1, Work::Switch(true), false, &free()).unwrap();
        let known = ask(move |hands| {
            let ward = ward(app, &[])?;
            let place = ways::Place {
                app: ward.exe,
                language: hands.languages[0].clone(),
                class: ward.class,
            };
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
