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

#[test]
fn one_gesture_keeps_the_original_z_order_after_moving_its_origin_to_the_front() {
    let mut items = sample(4);
    assert_eq!(start(&mut items, 3, false), Some(1));
    assert_eq!(
        items.iter().map(|e| e.raw).collect::<Vec<_>>(),
        [3, 1, 2, 4]
    );
    assert_eq!(start(&mut items, 3, true), Some(3));
    assert_eq!(start(&mut items, 99, false), Some(0));
    assert_eq!(start(&mut items[..1], 3, false), Some(0));
    assert_eq!(start(&mut [], 0, false), None);
}

#[test]
fn navigation_wraps_on_partial_last_rows_and_every_step_is_reversible() {
    for count in 1..64 {
        for columns in 1..=count {
            for i in 0..count {
                for (a, b) in [(Next, Previous), (Left, Right), (Down, Up)] {
                    let j = step(i, count, columns, a);
                    assert!(j < count);
                    assert_eq!(step(j, count, columns, b), i);
                }
            }
        }
    }
    assert_eq!(step(6, 7, 3, Down), 0);
    assert_eq!(step(1, 7, 3, Up), 4);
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
    let prefs = Preferences::default();
    let layout = face::layout(24, (1024., 640.), &prefs);
    let count = layout.slots.len();
    assert!((1..24).contains(&count));
    panel.0 = Some(Session {
        origin: 1,
        entries: sample(24),
        selected: count,
        layout,
        bounds: RECT::default(),
        scale: 1.,
        private: false,
        reveal: 10.125,
        panel: None,
        pointer: None,
        check: 10.25,
        missed_release: false,
    });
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
