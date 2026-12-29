use super::*;

fn icon(name: &str, n: i32, overflow: bool) -> Key {
    Key {
        name: name.into(),
        id: "NotifyItemIcon".into(),
        overflow,
        chevron: false,
        explorer: 42,
        runtime: Some(vec![5, 42, n]),
        registration: None,
    }
}

#[test]
fn pinned_and_hidden_apps_survive_different_xaml_providers() {
    use Zone::*;
    let pinned = Bar
        .inside("SystemTray.NotificationAreaIcons", "")
        .inside("Grid", "");
    let hidden = Bar
        .inside("", "NotificationAreaOverflow")
        .inside("", "NotificationAreaIcons");
    for (zone, class, id) in [
        (Bar, "SystemTray.NormalButton", "NotifyItemIcon"),
        (Bar, "SystemTray.NotifyIconView", "SystemTrayIcon"),
        (Bar, "SystemTray.NotifyIconView", ""),
        (Bar, "Button", "NotifyItemIcon"),
        (pinned, "SystemTray.NormalButton", "SystemTrayIcon"),
        (pinned, "Button", ""),
        (hidden, "SystemTray.NormalButton", ""),
        (hidden, "Button", ""),
        (Overflow, "ToolbarWindow32", "7"),
        (Legacy.inside("ToolbarWindow32", ""), "ToolbarWindow32", "9"),
    ] {
        assert_eq!(zone.role(class, id, true), Some(Role::App), "{class} {id}");
    }
}

#[test]
fn generic_taskbar_controls_and_the_chevron_are_never_apps() {
    use Zone::*;
    for (class, id) in [
        ("Taskbar.TaskListButton", "Appid:Test"),
        ("SystemTray.OmniButton", "ControlCenterButton"),
        ("SystemTray.OmniButtonRight", "SystemTrayIcon"),
        ("SystemTray.IconView", "SystemTrayIcon"),
        ("Button", ""),
        ("Button", "1502"),
    ] {
        assert_eq!(Bar.role(class, id, true), None);
    }
    assert_eq!(Bar.role("Image", "NotifyItemIcon", false), None);
    assert_eq!(Overflow.role("SystemTray.ChevronIconView", "", true), None);
    for (zone, class, id) in [
        (Bar, "SystemTray.ChevronIconView", ""),
        (Bar, "SystemTray.NormalButton", "SystemTrayIcon"),
        (Bar, "Button", "ChevronButton"),
        (Legacy, "Button", "1502"),
    ] {
        assert_eq!(zone.role(class, id, true), Some(Role::Chevron));
    }
}

#[test]
fn mirrored_providers_collapse_but_same_named_icons_are_distinct() {
    let first = icon("SteelSeries Sonar", 1, false);
    let mirror = icon("SteelSeries Sonar", 1, true);
    let second = icon("SteelSeries Sonar", 2, false);
    assert!(first.same_element(&mirror));
    assert!(!first.same_element(&second));
    assert!(first.mirrored_on_another_bar(&second));
    assert!(!first.mirrored_on_another_bar(&mirror));
    assert_eq!(
        selected([&second, &first].into_iter(), Some(&first)),
        Some(1)
    );
}

#[test]
fn activation_follows_the_icon_when_status_location_and_order_change() {
    let shown = icon("SteelSeries Sonar\nConnected", 1, true);
    let current = icon("SteelSeries Sonar\nMuted", 1, false);
    let amd = icon("AMD Software: Adrenalin Edition", 2, false);
    assert_eq!(
        selected([&amd, &current].into_iter(), Some(&shown)),
        Some(1)
    );
    let reused = icon("Other", 1, true);
    let mut restarted = shown.clone();
    restarted.explorer += 1;
    let replaced = icon(&shown.name, 3, true);
    assert_eq!(
        selected([&reused, &restarted, &replaced].into_iter(), Some(&shown)),
        None
    );
}

#[test]
fn missing_or_ambiguous_targets_cannot_redirect_a_menu_or_open_an_app() {
    let mut app = icon("SteelSeries Sonar", 1, false);
    app.runtime = None;
    let mut arrow = icon("", 2, false);
    arrow.chevron = true;
    assert!(!app.same_element(&app));
    assert_eq!(selected([&app].into_iter(), Some(&app)), Some(0));
    assert_eq!(selected([&app, &app].into_iter(), Some(&app)), None);
    assert_eq!(selected([&app].into_iter(), None), None);
    assert_eq!(selected([&app, &arrow].into_iter(), None), Some(1));
    assert_eq!(selected([&arrow, &arrow].into_iter(), None), None);
}

#[test]
fn opening_the_overflow_waits_for_more_than_the_first_icon() {
    let pinned = icon("AMD Software: Adrenalin Edition", 1, false);
    let one = icon("Chat", 2, true);
    let two = icon("SteelSeries Sonar", 3, true);
    let ready = [&pinned, &one, &two];
    assert!(!settled([&pinned].into_iter(), [&pinned].into_iter()));
    assert!(!settled([&pinned, &one].into_iter(), ready.into_iter()));
    assert!(!settled(ready.into_iter(), [&one].into_iter()));
    assert!(settled(ready.into_iter(), ready.into_iter()));
}
