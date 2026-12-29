use super::*;

fn icons(names: &[&str]) -> IconList {
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            (
                Key {
                    name: (*name).into(),
                    id: "NotifyItemIcon".into(),
                    explorer: 42,
                    runtime: Some(vec![42, i as i32]),
                    registration: None,
                    chevron: false,
                    overflow: false,
                },
                None,
            )
        })
        .collect()
}

fn open_tray() -> App {
    let mut app = App::new(false).unwrap();
    let notch = app.island_mut();
    notch.state = State::Expanded;
    notch.tab = 4;
    app
}

fn shown(app: &App) -> Vec<&str> {
    app.island()
        .tray
        .rows
        .iter()
        .map(|r| r.name.as_str())
        .collect()
}

#[test]
fn settings_keeps_only_distinct_app_names_even_when_the_tray_has_closed() {
    let _com = events::Apartment::enter();
    let mut app = App::new(false).unwrap();
    app.bar.prefs.tray_hidden = vec!["Chat".into()];
    app.sync_tray_icons();
    assert!(app.tray_names().is_empty());
    assert!(app.area.worker.is_none());

    let mut keys = icons(&[
        " Chat \r\nConnected",
        "CHAT\nOffline",
        "Drive\u{2028}Syncing",
        "\nPrivate status",
        " \r\nAnother status",
        "Bad\0Name",
        "   ",
        "More",
    ]);
    keys.last_mut().unwrap().0.chevron = true;
    app.ui.dirty = false;
    app.tray_list(keys);
    assert_eq!(app.tray_names(), ["Chat", "Drive"]);
    assert!(app.ui.dirty);
    assert!(app.area.activation(0, false).is_none());

    app.ui.dirty = false;
    app.tray_list(icons(&["Chat\nAway", "Drive\rIdle"]));
    assert!(!app.ui.dirty);
    let old = app.area.revision;
    app.area.requested = true;
    app.area.worker = Some(items::spawn(WM_NULL, || {
        Ok(Reply::List(icons(&["Chat", "Drive"])))
    }));
    app.tray_ready();
    assert!(app.ui.dirty && !app.area.unavailable && app.area.revision != old);
    app.area.requested = true;
    app.area.worker = Some(items::spawn(WM_NULL, || Err(E_FAIL.into())));
    app.tray_ready();
    assert!(app.area.unavailable);
    assert_eq!(app.tray_names(), ["Chat", "Drive"]);
    app.area.worker = Some(items::spawn(WM_NULL, || Ok(Reply::Activated)));
    app.tray_ready();
    assert_eq!(app.tray_names(), ["Chat", "Drive"]);

    let notch = app.island_mut();
    notch.state = State::Expanded;
    notch.tab = 4;
    app.area.worker = Some(items::spawn(WM_NULL, || Err(E_FAIL.into())));
    app.tray_ready();
    app.sync_tray_icons();
    assert_eq!(app.island().tray.status, "Windows tray unavailable");
    assert_eq!(app.tray_names(), ["Chat", "Drive"]);
    app.tray_list(vec![]);
    assert!(app.tray_names().is_empty());
    assert!(app.island().tray.status.is_empty());
}

#[test]
fn favorites_keep_their_exact_icons_for_clicks_and_menus() {
    let _com = events::Apartment::enter();
    let mut app = open_tray();
    app.bar.prefs.tray_favorites = ["Missing", " chAt ", "écho", "CHAT", "Feed"]
        .map(String::from)
        .into();
    app.bar.prefs.tray_hidden = [" FEED ", "Online", "Music\nPlaying", "Chat Beta\0"]
        .map(String::from)
        .into();
    let mut keys = icons(&[
        "Music\nPlaying",
        "Chat Beta",
        "Feed",
        "Écho",
        " Chat \r\nOnline",
        "CHAT\nAway",
    ]);
    keys[5].0.overflow = true;
    let expected = [4, 5, 3, 0, 1].map(|i| keys[i].0.clone());
    app.tray_list(keys);
    assert_eq!(
        app.tray_names(),
        ["Music", "Chat Beta", "Feed", "Écho", "Chat"]
    );
    assert_eq!(shown(&app), ["Chat", "CHAT", "Écho", "Music", "Chat Beta"]);
    assert_eq!(app.island().tray.rows[0].status, "Online");
    for (i, wanted) in expected.iter().enumerate() {
        for menu in [false, true] {
            let Some(Job::Activate(key, context)) = app.area.activation(i, menu) else {
                panic!("missing row {i}")
            };
            assert!(&key == wanted);
            assert_eq!(context, menu);
        }
    }
    assert!(app.area.activation(expected.len(), true).is_none());

    app.island_mut().pressed = Some(island::Control::TrayItem(0, false));
    app.bar.prefs.tray_favorites.clear();
    app.bar.prefs.tray_hidden.clear();
    app.sync_tray_icons();
    assert!(app.island().pressed.is_none());
    assert_eq!(
        shown(&app),
        ["Music", "Chat Beta", "Feed", "Écho", "Chat", "CHAT"]
    );
    assert!(app.area.worker.is_none());
}

#[test]
fn a_menu_refresh_and_hiding_apps_clamp_the_filtered_page() {
    let _com = events::Apartment::enter();
    let mut app = open_tray();
    app.bar.prefs.tray_favorites = vec!["H".into()];
    app.bar.prefs.tray_hidden = vec!["A".into()];
    app.tray_list(icons(&["A", "B", "C", "D", "E", "F", "G", "H"]));
    app.island_mut().tray.next();
    assert_eq!(app.island().tray.page, 1);

    app.tray_list(icons(&["G", "F", "E", "H\nReady", "D", "C", "B", "A"]));
    assert_eq!(app.island().tray.page, 1);
    assert_eq!(app.island().tray.rows[0].status, "Ready");
    let Some(Job::Activate(key, true)) = app.area.activation(6, true) else {
        panic!("missing menu on the second page")
    };
    assert_eq!(key.name, "B");
    app.bar.prefs.tray_hidden.push("B".into());
    app.sync_tray_icons();
    assert_eq!(app.island().tray.page, 0);
    assert!(app.area.activation(6, true).is_none());

    app.bar.prefs.tray_hidden = app.tray_names();
    app.sync_tray_icons();
    assert!(shown(&app).is_empty());
    assert_eq!(app.island().tray.page, 0);
    assert!(app.island().tray.status.is_empty());
    assert!(app.area.activation(0, false).is_none());
    assert_eq!(app.tray_names().len(), 8);
    app.bar.prefs.tray_hidden.clear();
    app.sync_tray_icons();
    assert_eq!(shown(&app), ["H", "G", "F", "E", "D", "C", "B", "A"]);
    assert!(app.area.worker.is_none());

    app.island_mut().tray.next();
    app.tray_list(icons(&["A", "B", "C", "D", "E", "F"]));
    assert_eq!(app.island().tray.page, 0);
    assert_eq!(shown(&app), ["A", "B", "C", "D", "E", "F"]);
}
