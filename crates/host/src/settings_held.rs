//! Settings that another program holds, by way of the calls the shell makes.
//! Each test runs once more as a process of its own, with a data folder of
//! its own: the usual one holds the settings of whoever runs the tests.
use super::*;
use std::{fs, os::windows::fs::OpenOptionsExt, path::Path, path::PathBuf};

/// The data folder, in the process of its own. Nothing in the first one,
/// which has then run the test there.
fn alone(name: &str) -> Option<PathBuf> {
    const MARK: &str = "SABLE_TEST_DATA";
    if let Some(root) = std::env::var_os(MARK).map(PathBuf::from) {
        assert_eq!(storage::data_dir().unwrap(), root.join("Sable"));
        return Some(root.join("Sable"));
    }
    let root = std::env::temp_dir().join(platform_win::agents::unique().unwrap());
    fs::create_dir_all(root.join("Sable")).unwrap();
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("settings_held::{name}"), "--nocapture"])
        .env(MARK, &root)
        .env("LOCALAPPDATA", &root)
        .env("USERPROFILE", &root)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stdout);
    let failed = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{said}{failed}");
    assert!(said.contains("1 passed"), "{said}");
    fs::remove_dir_all(root).unwrap();
    None
}
fn hold(path: &Path) -> fs::File {
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}
fn read(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
/// What a user has: pins, an alias, a count of one app, and a setting only
/// a newer Sable knows.
fn theirs(prefs: &Preferences) -> serde_json::Value {
    let rest = serde_json::json!({
        "dock_pins": [{"id": "Mine"}, {"id": "shortcut:this-pc", "kind": "Shortcut"}],
        "aliases": {"mine": "m"},
        "usage": {"mine": {"visits": 7, "last": 1, "day": 3, "hours": [0, 0, 7, 0, 0, 0],
            "queries": [0, 0, 0, 0], "process": 0}},
        "newer": {"kept": true}
    });
    serde_json::from_slice(&prefs.merge(&serde_json::to_vec(&rest).unwrap())).unwrap()
}
const REST: [&str; 4] = ["dock_pins", "aliases", "usage", "newer"];

/// A setting changed before the first scan of apps is saved into the file as
/// it stands, and that is held just then.
#[test]
fn a_save_before_the_first_scan_waits_for_the_file() {
    let Some(dir) = alone("a_save_before_the_first_scan_waits_for_the_file") else {
        return;
    };
    let path = dir.join("state.json");
    let saved = theirs(&Preferences::default());
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    let mut bar = Launcher::new(true);
    bar.writable = true;
    bar.prefs = Preferences::restore(&storage::read_state().unwrap());
    assert!(bar.inventory.apps.is_empty() && bar.prefs.fades);
    bar.prefs.fades = false;
    // For longer than a save waits: nothing is lost, and nothing is saved.
    let held = hold(&path);
    bar.persist();
    drop(held);
    assert_eq!(read(&path), saved);
    // For a moment: the change is saved, beside all the rest.
    let held = hold(&path);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            std::thread::sleep(Duration::from_millis(150));
            drop(held)
        });
        bar.persist()
    });
    let now = read(&path);
    assert_eq!(now["fades"], false);
    for name in REST {
        assert_eq!(now[name], saved[name], "{name}")
    }
}

/// Settings held all through the start: Sable says so, saves nothing and
/// leaves the Windows taskbar alone. Once they are free it goes by them as
/// if they had been there from the start.
#[test]
fn settings_held_at_the_start_are_taken_once_free() {
    let Some(dir) = alone("settings_held_at_the_start_are_taken_once_free") else {
        return;
    };
    let _com = events::Apartment::enter();
    let path = dir.join("state.json");
    let chosen = Preferences {
        clock_format: ClockFormat::Hour24,
        monitor_agents: false,
        ..Default::default()
    };
    assert!(chosen.hide_windows_taskbar);
    let saved = theirs(&chosen);
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    let held = hold(&path);
    let mut app = App::new(false).unwrap();
    // No window of this test comes on screen.
    for screen in &mut app.screens {
        screen.connected = false
    }
    app.bar.writable = true;
    assert!(app.settings_at_start().is_none());
    assert!(!app.bar.prefs.hide_windows_taskbar && !app.bar.prefs.check_updates);
    app.check_state();
    let notice = app.island().notice.clone();
    assert_eq!(notice.as_deref(), Some("Settings busy. Not saving yet"));
    // The scan of apps ends, and gives the Dock pins that are not theirs.
    let app_of = |id: &str| discovery::Application {
        id: id.into(),
        name: id.into(),
        ..Default::default()
    };
    app.bar.inventory.apps = vec![app_of("Mine"), app_of("Other")];
    app.bar.pins = storage::Pins::sample(&app.bar.inventory.apps);
    // A scan is on its way, so no real one starts.
    app.scan = Some(items::spawn(WM_NULL, Default::default));
    app.sync_windows_taskbar();
    app.ask_again(10.).unwrap();
    assert_eq!(app.unread_at, Some(10. + AGAIN));
    drop(held);
    app.bar.persist();
    assert_eq!(read(&path), saved);
    assert!(!app.begun && !app.windows_taskbar.active());
    app.ask_again(13.).unwrap();
    assert!(app.begun && app.unread_at.is_none() && app.rescan);
    assert_eq!(
        app.bar.prefs,
        Preferences::restore(&fs::read(&path).unwrap())
    );
    assert_eq!(app.bar.prefs.clock_format, ClockFormat::Hour24);
    assert!(app.windows_taskbar.active());
    assert_eq!(app.bar.pins.position("Mine"), Some(0));
    let now = read(&path);
    for name in REST {
        assert_eq!(now[name], saved[name], "{name}")
    }
    // And from here on it saves.
    app.bar.prefs.fades = false;
    app.bar.persist();
    assert_eq!(read(&path)["fades"], false);
}
