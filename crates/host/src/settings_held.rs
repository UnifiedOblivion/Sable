//! Files that another program holds, by way of the calls the shell makes.
//! Each test runs once more as a process of its own, with a data folder of
//! its own: the usual one holds the settings of whoever runs the tests.
use super::*;
use std::{fs, os::windows::fs::OpenOptionsExt, path::Path, path::PathBuf};

/// The data folder, in the process of its own. Nothing in the first one,
/// which has then run the test there.
fn alone(name: &str) -> Option<PathBuf> {
    apart(&format!("settings_held::{name}"))
}
/// The same for a test of any other file, by its whole name.
pub fn apart(test: &str) -> Option<PathBuf> {
    const MARK: &str = "SABLE_TEST_DATA";
    if let Some(root) = std::env::var_os(MARK).map(PathBuf::from) {
        assert_eq!(storage::data_dir().unwrap(), root.join("Sable"));
        return Some(root.join("Sable"));
    }
    let root = std::env::temp_dir().join(platform_win::agents::unique().unwrap());
    fs::create_dir_all(root.join("Sable")).unwrap();
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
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
/// What every start does once the settings are known, in time or late. A
/// step that is added or taken out changes this list too.
const STEPS: [&str; 6] = [
    "shortcuts",
    "files",
    "stores",
    "dictations",
    "agents",
    "updates",
];
/// The shell that saves, with no window that comes on screen.
fn shell() -> App {
    let mut app = App::new(false).unwrap();
    for screen in &mut app.screens {
        screen.connected = false
    }
    app.bar.writable = true;
    app
}
fn apps(ids: &[&str]) -> Vec<discovery::Application> {
    let app = |id: &&str| discovery::Application {
        id: id.to_string(),
        name: id.to_string(),
        ..Default::default()
    };
    ids.iter().map(app).collect()
}
fn notice(app: &App) -> Option<&str> {
    app.island().notice.as_deref()
}
/// Let go of a held file while the shell waits for it.
fn soon(held: fs::File, wait: impl FnOnce()) {
    std::thread::scope(|threads| {
        threads.spawn(|| {
            std::thread::sleep(Duration::from_millis(150));
            drop(held)
        });
        wait()
    })
}
/// No file can be written beside the settings, as on a full disk, until this
/// folder is gone: it has the name of the one each save begins with.
fn no_room(dir: &Path) -> PathBuf {
    let taken = dir.join(format!("state.{}.tmp", std::process::id()));
    fs::create_dir(&taken).unwrap();
    taken
}

/// A setting changed before the first scan of apps is saved into the file as
/// it stands, and that is held just then.
#[test]
fn a_save_before_the_first_scan_waits_for_the_file() {
    let Some(dir) = alone("a_save_before_the_first_scan_waits_for_the_file") else {
        return;
    };
    let path = dir.join("state.json");
    let mut saved = theirs(&Preferences::default());
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    let mut bar = Launcher::new(true);
    bar.writable = true;
    bar.prefs = Preferences::restore(&storage::read_state().unwrap());
    assert!(bar.inventory.apps.is_empty() && bar.prefs.fades);
    // Someone else has written the file since, so what was read before is
    // not enough: the change is saved beside what is in it now.
    saved["newer"] = serde_json::json!({"kept": "later"});
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    bar.prefs.fades = false;
    soon(hold(&path), || bar.persist());
    let now = read(&path);
    assert_eq!(now["fades"], false);
    for name in REST {
        assert_eq!(now[name], saved[name], "{name}")
    }
    assert!(!bar.owed.take());
    // For longer than a save waits nothing is saved. It is owed.
    bar.prefs.fades = true;
    let held = hold(&path);
    bar.persist();
    drop(held);
    assert_eq!(read(&path), now);
    assert!(bar.owed.take() && storage::held());
    assert!(storage::read_again(Duration::ZERO));
    assert_eq!(read(&path)["fades"], true);
    assert_eq!(read(&path)["usage"], saved["usage"]);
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
    let mut app = shell();
    app.notebook = notebook::Notebook::open(true);
    assert!(app.settings_at_start().is_none());
    assert!(!app.bar.prefs.hide_windows_taskbar && !app.bar.prefs.check_updates);
    app.start(false);
    assert!(app.begun.is_empty());
    // It promises nothing: a change made now is not kept.
    assert_eq!(
        notice(&app),
        Some("Couldn’t read your settings. Retrying. Changes made now won’t be kept.")
    );
    app.end_notice();
    // The scan of apps ends, and gives the Dock pins that are not theirs.
    app.bar.inventory.apps = apps(&["Mine", "Other"]);
    app.bar.pins = storage::Pins::sample(&app.bar.inventory.apps);
    // A scan is on its way, so no real one starts.
    app.scan = Some(items::spawn(WM_NULL, Default::default));
    app.sync_windows_taskbar();
    // A session is begun and words are counted, before their files are open.
    assert!(app.desk.focus.start(&mut app.notebook));
    let session = app.desk.focus.timer();
    app.activity.record(5);
    app.ask_again(10.).unwrap();
    assert_eq!(app.unread_at, Some(10. + AGAIN));
    // Said once, for as long as it lasts.
    assert_eq!(notice(&app), None);
    drop(held);
    app.bar.prefs.fades = false;
    app.bar.persist();
    assert_eq!(read(&path), saved);
    assert!(app.begun.is_empty() && !app.windows_taskbar.active());
    app.ask_again(13.).unwrap();
    assert_eq!(app.begun, STEPS);
    assert!(!app.unread_stores() && app.unread_at.is_none() && app.rescan);
    assert_eq!(notice(&app), Some("Your settings are back"));
    // Both go on, and are in their files now.
    assert!(session.is_some() && app.desk.focus.timer() == session);
    assert_eq!(
        read(&dir.join("focus-session.json"))["session"]["id"],
        session.unwrap()
    );
    let counts = read(&dir.join("dictation-counts.json"));
    assert!(counts.as_object().unwrap().values().eq([&5]));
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

/// A save that fails is told once and made good: by the timer, as Sable
/// closes, or as the user signs out. A scan of the apps in between takes
/// nothing back.
#[test]
fn a_failed_save_outlives_a_scan() {
    let Some(dir) = alone("a_failed_save_outlives_a_scan") else {
        return;
    };
    let _com = events::Apartment::enter();
    let path = dir.join("state.json");
    let saved = theirs(&Preferences::default());
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    let mut app = shell();
    let state = app.settings_at_start().unwrap();
    app.bar.prefs = Preferences::restore(&state);
    // The usual start takes the same steps as the late one.
    app.start(true);
    assert_eq!(app.begun, STEPS);
    assert!(!app.unread_stores() && app.unread_at.is_none());
    assert_eq!(notice(&app), None);
    let scan = |app: &mut App| {
        app.bar.install(discovery::Inventory {
            apps: apps(&["Mine", "Other"]),
            ..Default::default()
        })
    };
    let pins = |state: &serde_json::Value| {
        let pins = state["dock_pins"].as_array().unwrap().iter();
        pins.map(|pin| pin["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    scan(&mut app);
    assert_eq!(app.bar.pins.position("Mine"), Some(0));
    // An app dropped on the Dock, and a name given to it, on a full disk.
    let room = no_room(&dir);
    let other = storage::DockItem::app("Other", None);
    assert!(app.bar.pins.insert(0, other));
    app.bar.search.alias(1, "o");
    app.pin_changed();
    app.due(now()).unwrap();
    assert_eq!(
        notice(&app),
        Some("Couldn’t save your settings. Trying again in a moment.")
    );
    assert!(app.unread_at.is_some());
    assert_eq!(read(&path), saved);
    scan(&mut app);
    assert_eq!(app.bar.pins.position("Other"), Some(0));
    let learned: serde_json::Value = serde_json::from_slice(&app.bar.search.save()).unwrap();
    assert_eq!(
        learned["aliases"],
        serde_json::json!({"mine": "m", "App:Other:": "o"})
    );
    assert_eq!(learned["usage"], saved["usage"]);
    // Still no room. It is not said again.
    app.end_notice();
    app.bar.prefs.fades = false;
    app.pin_changed();
    app.ask_again(10.).unwrap();
    assert_eq!((notice(&app), app.unread_at), (None, Some(10. + AGAIN)));
    fs::remove_dir(&room).unwrap();
    app.ask_again(13.).unwrap();
    assert_eq!((notice(&app), app.unread_at), (None, None));
    let made = read(&path);
    assert_eq!(pins(&made), ["Other", "Mine", "shortcut:this-pc"]);
    assert_eq!(made["fades"], false);
    assert_eq!(made["newer"], saved["newer"]);
    // The next one that fails is news again. Sable closes before the timer.
    fs::create_dir(&room).unwrap();
    assert!(app.bar.pins.remove("Mine"));
    app.pin_changed();
    app.due(now()).unwrap();
    assert_eq!(
        notice(&app),
        Some("Couldn’t save your settings. Trying again in a moment.")
    );
    fs::remove_dir(&room).unwrap();
    assert_eq!(read(&path), made);
    app.end();
    assert_eq!(pins(&read(&path)), ["Other", "shortcut:this-pc"]);
    // Or Windows ends the session.
    fs::create_dir(&room).unwrap();
    assert!(app.bar.pins.remove("Other"));
    app.pin_changed();
    fs::remove_dir(&room).unwrap();
    unsafe {
        SendMessageW(app.search.hwnd(), WM_ENDSESSION, Some(WPARAM(1)), None);
    }
    assert_eq!(pins(&read(&path)), ["shortcut:this-pc"]);
}

/// Notes, memory, counts, focus and the Shelf, held all through the start:
/// Sable says so, writes to none of them, and reads each once it is free.
#[test]
fn files_held_at_the_start_are_read_once_free() {
    let Some(dir) = alone("files_held_at_the_start_are_read_once_free") else {
        return;
    };
    let _com = events::Apartment::enter();
    fs::create_dir(dir.join("artifacts")).unwrap();
    let files = [
        (
            "notebook.json",
            r#"[{"id":7,"body":"Milk","due":0,"alarm":false,"done":false}]"#,
        ),
        ("memory.v1", "no memory"),
        ("dictation-counts.json", r#"{"2026-01-02":5}"#),
        (
            "focus.json",
            r#"{"2026-01-02":{"minutes":30,"sessions":1}}"#,
        ),
        (
            "focus-session.json",
            r#"{"minutes":45,"session":{"name":"Before","id":0,"due":0,"total":2700000,
                "left":1200000,"runs":[{"end":1767355200000,"ms":1500000}]}}"#,
        ),
        (
            "artifacts/index.jsonl",
            r#"{"op":"add","a":{"id":3,"kind":"Note","at":1,"title":"Kept"}}"#,
        ),
    ];
    for (name, text) in files {
        fs::write(dir.join(name), text).unwrap()
    }
    let mut held = files.map(|(name, _)| Some(hold(&dir.join(name))));
    let began = std::time::Instant::now();
    let mut app = shell();
    app.notebook = notebook::Notebook::open(true);
    app.memory = memory::Store::open(true);
    assert!(app.settings_at_start().is_none());
    app.start(false);
    // They share one wait, and are not each waited for.
    assert!(began.elapsed() < Duration::from_secs(8));
    assert!(app.notebook.held && app.memory.held && app.unread_stores());
    assert!(notice(&app).is_none() && app.unread_at.is_some());
    app.ask_again(7.).unwrap();
    assert_eq!(
        notice(&app),
        Some("Couldn’t read some files. Trying again in a moment.")
    );
    assert_eq!(app.unread_at, Some(7. + AGAIN));
    app.end_notice();
    assert!(!app.notebook.edit(0, "Bread".into(), 0, false, false));
    // The notes are free first. A session is begun and words are counted
    // while the rest is held.
    held[0] = None;
    app.ask_again(10.).unwrap();
    assert_eq!(app.notebook.entries[0].body, "Milk");
    assert_eq!((notice(&app), app.unread_at), (None, Some(10. + AGAIN)));
    app.desk.focus.choose(15);
    assert!(app.desk.focus.start(&mut app.notebook));
    let session = app.desk.focus.timer();
    app.activity.record(4);
    drop(held);
    app.desk.focus.call("Now");
    app.activity.record(4);
    for (name, text) in &files[1..] {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), *text, "{name}")
    }
    app.ask_again(13.).unwrap();
    assert!(!app.unread_stores() && app.unread_at.is_none());
    let counts = read(&dir.join("dictation-counts.json"));
    assert_eq!(counts["2026-01-02"], 5);
    assert!(counts.as_object().unwrap().values().any(|n| n == 8));
    // The session from before is logged as far as it ran. The new one goes
    // on, and its timer still has an owner.
    let days = read(&dir.join("focus.json"));
    let minutes = |day: &serde_json::Value| day["minutes"].as_u64().unwrap();
    assert_eq!(
        days.as_object().unwrap().values().map(minutes).sum::<u64>(),
        55
    );
    assert!(session.is_some() && app.desk.focus.timer() == session);
    let now = read(&dir.join("focus-session.json"));
    assert_eq!(now["session"]["name"], "Now");
    assert_eq!(now["session"]["id"], session.unwrap());
    let shelf = app.bar.shelf.store.as_ref().unwrap();
    assert_eq!(shelf.rows().next().unwrap().title.as_ref(), "Kept");
    assert!(app.notebook.edit(0, "Bread".into(), 0, false, false));
    assert_eq!(read(&dir.join("notebook.json"))[2]["body"], "Milk");
}

/// Settings and notes that are damaged, with no copy of either: the user
/// hears of both, one after the other, and where the old files are.
#[test]
fn what_is_damaged_is_set_aside_and_named() {
    let Some(dir) = alone("what_is_damaged_is_set_aside_and_named") else {
        return;
    };
    let _com = events::Apartment::enter();
    let notes = dir.join("notebook.json");
    fs::write(dir.join("state.json"), "{\"fades\":fal").unwrap();
    fs::write(&notes, "[{\"id\":").unwrap();
    // A program that lets nobody move the file: nothing is written over it.
    const FILE_SHARE_READ: u32 = 1;
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&notes)
        .unwrap();
    let mut app = shell();
    app.notebook = notebook::Notebook::open(true);
    assert!(app.notebook.held && app.notebook.aside.is_none());
    drop(held);
    let state = app.settings_at_start();
    app.start(state.is_some());
    assert_eq!(
        notice(&app),
        Some("Couldn’t read your settings. Using defaults. Your old file is kept.")
    );
    assert!(!app.notebook.held);
    app.end_notice();
    app.check_state();
    assert_eq!(
        notice(&app),
        Some("Couldn’t read your notes. Starting fresh. Your old file is kept.")
    );
    let (settings, aside) = (
        dir.join("state.damaged.json"),
        dir.join("notebook.damaged.json"),
    );
    assert_eq!(
        app.lost,
        [
            ("Your settings", settings.clone()),
            ("Your notes", aside.clone())
        ]
    );
    assert_eq!(fs::read(settings).unwrap(), b"{\"fades\":fal");
    assert_eq!(fs::read(aside).unwrap(), b"[{\"id\":");
    assert!(app.notebook.edit(0, "Bread".into(), 0, false, false));
    app.end_notice();
    app.check_state();
    assert_eq!(notice(&app), None);
    // The next start finds both in order.
    assert_eq!(notebook::Notebook::open(true).entries.len(), 1);
}
