use super::*;
use SwitchEvent::*;

fn sample(count: usize) -> Vec<Entry> {
    (0..count)
        .map(|i| Entry {
            raw: i + 1,
            pid: 123,
            title: format!("Document {} — Notes", i + 1),
            app: "Notes".into(),
            icon: None,
            minimized: i == 2,
        })
        .collect()
}

fn session(count: usize, prefs: &Preferences) -> Session {
    Session {
        origin: 1,
        entries: sample(count),
        selected: 1,
        find: None,
        layout: face::layout(count, (1024., 640.), prefs),
        bounds: RECT::default(),
        scale: 1.,
        private: masked(prefs),
        reveal: 10.125,
        panel: None,
        pointer: None,
        check: 10.25,
        missed_release: false,
    }
}

#[test]
fn one_gesture_keeps_the_original_z_order_after_moving_its_origin_to_the_front() {
    let mut items = sample(4);
    assert_eq!(start(&mut items, 3, false, None), Some(1));
    assert_eq!(
        items.iter().map(|e| e.raw).collect::<Vec<_>>(),
        [3, 1, 2, 4]
    );
    assert_eq!(start(&mut items, 3, true, None), Some(3));
    assert_eq!(start(&mut items, 99, false, None), Some(0));
    items.truncate(1);
    assert_eq!(start(&mut items, 3, false, None), Some(0));
    assert_eq!(start(&mut Vec::new(), 0, false, None), None);
}

fn app(id: &str) -> discovery::Application {
    discovery::Application {
        id: id.into(),
        name: "Notes".into(),
        ..Default::default()
    }
}

#[test]
fn grouped_taps_choose_the_most_recent_window_of_the_next_or_previous_app() {
    let (a, b, c) = (app("z"), app("a"), app("b"));
    let apps = WindowApps::from([
        ((1, 123), &b),
        ((2, 123), &a),
        ((3, 123), &a),
        ((4, 123), &b),
        ((5, 123), &c),
        ((6, 456), &a),
        ((7, 123), &c),
        ((8, 123), &b),
    ]);
    for (reverse, target) in [(false, 1), (true, 5)] {
        let mut items = sample(8);
        items[5].pid = 456;
        let selected = start(&mut items, 3, reverse, Some(&apps)).unwrap();
        assert_eq!(items[selected].raw, target);
        assert_eq!(
            items.iter().map(|e| e.raw).collect::<Vec<_>>(),
            [3, 2, 6, 1, 4, 8, 5, 7]
        );
        // Tab, the wheel and horizontal arrows all visit individual windows.
        for key in [Next, Previous, Right, Left] {
            let mut at = selected;
            let mut seen = std::collections::HashSet::new();
            for _ in &items {
                assert!(seen.insert(items[at].raw));
                at = step(at, items.len(), 3, 6, key);
            }
            assert_eq!(at, selected);
        }
    }
}

#[test]
fn unknown_empty_and_stale_identities_stay_separate_even_in_private_mode() {
    let (known, empty) = (app("notes"), app(""));
    let apps = WindowApps::from([
        ((2, 123), &known),
        ((3, 123), &empty),
        ((4, 999), &known),
        ((6, 123), &empty),
        ((7, 123), &known),
    ]);
    let mut items = sample(7);
    for item in &mut items {
        item.title.clear();
    }
    assert_eq!(start(&mut items, 1, false, Some(&apps)), Some(1));
    assert_eq!(
        items.iter().map(|e| e.raw).collect::<Vec<_>>(),
        [1, 2, 7, 3, 4, 5, 6]
    );
    assert!(items.iter().all(|e| e.title.is_empty()));
}

#[test]
fn grouped_taps_fall_back_to_windows_for_one_app_or_an_absent_origin() {
    let a = app("notes");
    let mut apps = WindowApps::from([((1, 123), &a), ((2, 123), &a), ((3, 123), &a)]);
    assert_eq!(start(&mut sample(3), 1, false, Some(&apps)), Some(1));
    assert_eq!(start(&mut sample(3), 1, true, Some(&apps)), Some(2));
    assert_eq!(start(&mut sample(1), 1, true, Some(&apps)), Some(0));
    assert_eq!(start(&mut sample(0), 1, false, Some(&apps)), None);
    apps.remove(&(2, 123));
    assert_eq!(start(&mut sample(3), 99, false, Some(&apps)), Some(0));
    assert_eq!(start(&mut sample(3), 99, true, Some(&apps)), Some(2));
}

#[test]
fn navigation_wraps_on_partial_last_rows_and_every_step_is_reversible() {
    for count in 1..64 {
        for columns in 1..=count {
            for i in 0..count {
                for (a, b) in [(Next, Previous), (Left, Right), (Down, Up)] {
                    let j = step(i, count, columns, count, a);
                    assert!(j < count);
                    assert_eq!(step(j, count, columns, count, b), i);
                }
            }
        }
    }
    assert_eq!(step(6, 7, 3, 6, Down), 0);
    assert_eq!(step(1, 7, 3, 6, Up), 4);
}

#[test]
fn page_keys_move_by_visible_slots_and_clamp_at_the_ends() {
    let jump = |i, key| step(i, 14, 3, 6, key);
    assert_eq!(jump(8, Home), 0);
    assert_eq!(jump(8, End), 13);
    assert_eq!(jump(4, PageDown), 10);
    assert_eq!(jump(10, PageUp), 4);
    assert_eq!(jump(10, PageDown), 13);
    assert_eq!(jump(13, PageDown), 13);
    assert_eq!(jump(13, PageUp), 7);
    assert_eq!(jump(4, PageUp), 0);
    assert_eq!(jump(0, PageUp), 0);
    for key in [Home, End, PageUp, PageDown] {
        assert_eq!(step(0, 1, 1, 1, key), 0);
    }
}

#[test]
fn find_ranks_each_window_once_and_cycles_without_reordering_the_snapshot() {
    let mut s = session(6, &Preferences::default());
    for (entry, (app, title)) in s.entries.iter_mut().zip([
        ("Inbox", "Unread"),
        ("Editor", "Weekly BOX list"),
        ("Box", "Box 2"),
        ("Files", "bOx archive"),
        ("Mailbox", "Inbox — Box"),
        ("Calendar", "Monday"),
    ]) {
        entry.app = app.into();
        entry.title = title.into();
    }
    let layout = s.layout.clone();
    s.navigate(Character('B'));
    s.navigate(Backspace);
    assert!(s.find.is_none());
    s.navigate(Find);
    assert_eq!(s.selected, 1);
    for c in "BOX".chars() {
        s.navigate(Character(c));
    }
    assert_eq!(s.selected, 2);
    assert_eq!(s.find.as_ref().unwrap().matches.len(), 5);
    for i in [3, 1, 4, 0, 2] {
        s.navigate(Next);
        assert_eq!(s.selected, i);
    }
    for i in [0, 4, 1, 3, 2] {
        s.navigate(Previous);
        assert_eq!(s.selected, i);
    }
    assert_eq!(s.layout, layout);
    assert!(s.entries.iter().enumerate().all(|(i, e)| e.raw == i + 1));
    assert!(s.panel.is_none());
}

#[test]
fn find_edits_redraw_without_moving_and_no_match_cannot_be_accepted() {
    let mut s = session(24, &Preferences::default());
    s.navigate(Find);
    for c in "DOCUMENT 24".chars() {
        s.navigate(Character(c));
    }
    assert_eq!(s.selected, 23);
    let first = s.first();
    assert!(first > 0);
    assert_eq!(s.target().unwrap().raw, 24);
    let f = s.find.as_mut().unwrap();
    assert_eq!(f.query, "document 24");
    f.changed = false;
    s.navigate(Character(' '));
    assert_eq!(s.target().unwrap().raw, 24);
    assert!(s.find.as_ref().unwrap().changed);
    s.navigate(Backspace);
    s.navigate(Character('X'));
    for key in [Next, Previous] {
        s.navigate(key);
        assert_eq!(s.selected, 23);
        assert_eq!(s.first(), first);
        assert!(s.target().is_none());
    }
    s.navigate(Backspace);
    assert_eq!(s.target().unwrap().raw, 24);
    for _ in 0..12 {
        s.navigate(Backspace);
    }
    assert!(s.find.as_ref().unwrap().query.is_empty());
    assert!(s.target().is_some());
    let at = s.selected;
    s.navigate(Next);
    assert_eq!(s.selected, (at + 1) % 24);
}

#[test]
fn search_does_not_accept_a_nonmatch_on_hover_or_key_release_but_clicks_still_work() {
    let mut s = session(12, &Preferences::default());
    s.navigate(Find);
    s.navigate(Character('2'));
    assert_eq!(s.match_count(), Some(2));
    assert!(s.announcement().ends_with(", 2 matches"));
    for k in [Left, Right, Home, End, PageUp, PageDown, Up, Down] {
        s.navigate(k);
        assert!(matches!(s.target().unwrap().raw, 2 | 12));
    }
    assert!(!s.choose(3, false));
    assert!(s.choose(11, false));
    assert_eq!(s.target().unwrap().raw, 12);
    s.navigate(Character('x'));
    assert!(!s.choose(2, false));
    assert!(s.target().is_none());
    assert_eq!(s.announcement(), "No matches. Release Alt to cancel");
    assert!(!s.choose(12, true));
    assert!(s.target().is_none());
    assert!(s.choose(2, true));
    assert_eq!(s.target().unwrap().raw, 3);
    assert!(s.announcement().ends_with(", Minimized"));
}

#[test]
fn find_ignores_titles_under_either_privacy_setting_even_with_a_populated_title() {
    for (preview_private, switcher_private) in [(true, false), (false, true), (true, true)] {
        let mut s = session(
            3,
            &Preferences {
                preview_private,
                switcher_private,
                ..Default::default()
            },
        );
        s.navigate(Find);
        s.navigate(Character('D'));
        assert_eq!(s.selected, 1);
        assert!(s.target().is_none());
        s.navigate(Backspace);
        s.navigate(Character('N'));
        assert_eq!(s.find.as_ref().unwrap().matches.len(), 3);
        assert_eq!(s.target().unwrap().raw, 1);
    }
}

#[test]
fn accessible_names_follow_the_visible_private_cards() {
    let mut item = sample(1).pop().unwrap();
    assert_eq!(item.label(0), "Document 1 — Notes, Notes");
    item.title.clear();
    assert_eq!(item.label(4), "Notes, Window 5");
    item.app = "Window".into();
    assert_eq!(item.label(4), "Window 5");
}

#[test]
#[ignore = "Reads only window identity and state on the interactive desktop"]
fn inspect_private_switcher_snapshot() {
    let front = unsafe { GetForegroundWindow() }.0 as usize;
    let t = std::time::Instant::now();
    let all = discovery::switch_windows(front, false, true, true);
    let elapsed = t.elapsed();
    let local = discovery::switch_windows(front, true, false, true);
    assert!(all.iter().chain(&local).all(|w| w.title.is_empty()));
    assert!(local.iter().all(|w| !w.minimized));
    let mut ids = std::collections::HashSet::new();
    assert!(all.iter().all(|w| ids.insert(w.raw)));
    println!("Eligible windows {}, foreground included {}, active display non-minimized {}, first snapshot {elapsed:?}",
        all.len(), ids.contains(&front), local.len());
}

#[test]
fn either_privacy_setting_protects_the_switcher_even_when_dock_previews_are_off() {
    for preview_private in [true, false] {
        for switcher_private in [true, false] {
            let p = Preferences {
                preview_private,
                switcher_private,
                window_previews: false,
                ..Default::default()
            };
            assert_eq!(masked(&p), preview_private || switcher_private);
        }
    }
}

#[test]
fn a_tap_before_the_deadline_needs_no_window_and_idle_needs_no_timer() {
    let mut panel = Switcher::default();
    assert_eq!(panel.wait(10., 45.), 45.);
    let mut s = session(24, &Preferences::default());
    let count = s.layout.slots.len();
    assert!((1..24).contains(&count));
    s.selected = count;
    panel.0 = Some(s);
    assert_eq!(panel.wait(10., 45.), 0.125);
    let mut s = panel.0.take().unwrap();
    assert_eq!(s.first(), count);
    let (r, _) = headless(16, 16).unwrap();
    let skin = Palette::solid(0x232326, 0x18181a);
    assert!(!s.paint(&r, skin, 10.08, true).unwrap());
    assert!(s.panel.is_none());
    assert_eq!(panel.wait(10.1, 45.), 45.);
}

#[test]
fn pictures_fit_without_stretching_on_scaled_displays() {
    let area = Rect {
        x: 10.,
        y: 10.,
        w: 200.,
        h: 160.,
    };
    let wide = fit(area, (1920, 1080), 1.5);
    assert_eq!(
        (wide.left, wide.right, wide.top, wide.bottom),
        (15, 315, 51, 219)
    );
    let narrow = fit(area, (450, 900), 2.);
    assert_eq!(
        (narrow.left, narrow.right, narrow.top, narrow.bottom),
        (140, 300, 20, 340)
    );
}
