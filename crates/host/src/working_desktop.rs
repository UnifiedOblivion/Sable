//! What a desktop at work costs, measured whole: the shell's own loop with
//! real windows, glass and presents on two 144 Hz displays, and the observer
//! reading a made-up T3 Code profile that changes as a busy one does.
//!
//! The displays stand far outside the real desktop, so nothing shows, and
//! nothing takes the focus, the pointer, a shortcut or a saved setting.
//!
//! `cargo test --release --locked -p sable --bin sable -- --ignored
//! --nocapture bench_working_desktop`
use super::*;
use platform_win::agents::{t3::Observer, Session, Status, Store};
use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CStr, CString},
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
};
use windows::Win32::System::Diagnostics::ToolHelp::*;

const SAMPLE: &str = include_str!("../../platform-win/src/agents/t3-sample.sql");
/// Hook records an owner's profile gathers in a few weeks.
const RECORDS: usize = 109;

#[link(name = "winsqlite3")]
extern "C" {
    fn sqlite3_open_v2(f: *const c_char, db: *mut *mut c_void, n: i32, v: *const c_char) -> i32;
    fn sqlite3_close(db: *mut c_void) -> i32;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: *const c_void,
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
}

struct Db(*mut c_void);
unsafe impl Send for Db {}
impl Db {
    fn make(path: &std::path::Path) -> Self {
        let name = CString::new(path.to_str().unwrap()).unwrap();
        let mut db = ptr::null_mut();
        assert_eq!(
            unsafe { sqlite3_open_v2(name.as_ptr(), &mut db, 6, ptr::null()) },
            0
        );
        let db = Self(db);
        db.run(SAMPLE);
        // T3 keeps some three hundred and fifty tables, indexes and
        // triggers, and every fresh connection reads the list of them.
        for i in 0..80 {
            db.run(&format!(
                "CREATE TABLE filler_{i}(id TEXT PRIMARY KEY,thread_id TEXT NOT NULL,run_id TEXT,status TEXT NOT NULL,
                 created_at TEXT NOT NULL,updated_at TEXT NOT NULL,payload_json TEXT NOT NULL);
                 CREATE INDEX filler_{i}_a ON filler_{i}(thread_id,status,run_id);
                 CREATE INDEX filler_{i}_b ON filler_{i}(thread_id,json_extract(payload_json,'$.a')) WHERE json_valid(payload_json);
                 CREATE INDEX filler_{i}_c ON filler_{i}(run_id,updated_at DESC,id DESC) WHERE status='completed';"
            ))
        }
        db
    }
    fn run(&self, sql: &str) {
        let sql = CString::new(sql).unwrap();
        let mut error = ptr::null_mut();
        let rc = unsafe {
            sqlite3_exec(
                self.0,
                sql.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
                &mut error,
            )
        };
        assert_eq!(rc, 0, "{:?}", unsafe {
            (!error.is_null()).then(|| CStr::from_ptr(error))
        });
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0) };
    }
}

fn cycles(thread: HANDLE) -> u64 {
    let mut n = 0;
    unsafe { QueryThreadCycleTime(thread, &mut n) };
    n
}
/// Cycle time runs at one fixed rate. A few short busy waits give it.
fn rate() -> f64 {
    (0..9)
        .map(|_| {
            let me = unsafe { GetCurrentThread() };
            let (c, t) = (cycles(me), now());
            while now() - t < 0.02 {}
            (cycles(me) - c) as f64 / (now() - t)
        })
        .fold(0., f64::max)
}
/// Exact cycles, and the kernel and user time Windows samples on its ticks.
type Spent = (u64, u64, u64);
struct Reading {
    process: u64,
    threads: HashMap<u32, (String, Spent)>,
    at: f64,
}
/// The process's threads. Windows lists every thread on the PC for this, so
/// it stays outside what is measured.
fn threads() -> Vec<u32> {
    let mut ids = vec![];
    unsafe {
        let snap = Process(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).unwrap());
        let mut e = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(snap.0, &mut e);
        while more.is_ok() {
            if e.th32OwnerProcessID == GetCurrentProcessId() {
                ids.push(e.th32ThreadID)
            }
            more = Thread32Next(snap.0, &mut e);
        }
    }
    ids
}
fn spent(id: u32) -> Option<(String, Spent)> {
    unsafe {
        let h = Process(OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id).ok()?);
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        let _ = GetThreadTimes(h.0, a, b, k, u);
        let f = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        let name = GetThreadDescription(h.0)
            .ok()
            .and_then(|s| s.to_string().ok())
            .unwrap_or_default();
        Some((name, (cycles(h.0), f(t[2]), f(t[3]))))
    }
}
fn read(ids: &[u32]) -> Reading {
    let mut process = 0;
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut process) };
    Reading {
        process,
        threads: ids
            .iter()
            .filter_map(|id| Some((*id, spent(*id)?)))
            .collect(),
        at: now(),
    }
}
fn report(label: &str, a: &Reading, b: &Reading, hz: f64, passes: usize) {
    let wall = b.at - a.at;
    let me = unsafe { GetCurrentThreadId() };
    let zero = (0, 0, 0);
    let spent = |keep: &dyn Fn(u32, &str) -> bool| -> (f64, f64, f64) {
        b.threads
            .iter()
            .filter(|(id, (name, _))| keep(**id, name))
            .map(|(id, (_, v))| {
                let was = a.threads.get(id).map_or(zero, |t| t.1);
                (
                    (v.0 - was.0) as f64 / hz * 1e3 / wall,
                    (v.1 - was.1) as f64 / 1e4 / wall,
                    (v.2 - was.2) as f64 / 1e4 / wall,
                )
            })
            .fold((0., 0., 0.), |s, v| (s.0 + v.0, s.1 + v.1, s.2 + v.2))
    };
    // The thread that plays T3 is not Sable's.
    let writer = spent(&|_, name| name == "sample T3");
    let main = spent(&|id, _| id == me);
    let observer = spent(&|_, name| name == "T3 activity");
    let all = (b.process - a.process) as f64 / hz * 1e3 / wall - writer.0;
    let line = |name: &str, v: (f64, f64, f64)| {
        // Ticks fall unevenly on a thread that wakes with the clock, so they
        // give only the share. The amount is the exact one.
        let share = v.1 / (v.1 + v.2).max(1e-9);
        println!(
            "  {name:10} {:6.2} ms/s   kernel {:6.2}  user {:6.2}",
            v.0,
            v.0 * share,
            v.0 * (1. - share)
        )
    };
    println!(
        "{label}: {all:.2} ms of processor time a second, {:.0} passes a second",
        passes as f64 / wall
    );
    line("main", main);
    line("observer", observer);
    println!(
        "  {:10} {:6.2} ms/s",
        "drawing",
        (all - main.0 - observer.0).max(0.)
    );
}

/// Two displays far to the right of any real one.
fn displays() -> Vec<screens::Display> {
    (0..2)
        .map(|i| {
            let left = 20_000 + i * 2560;
            let rect = |bottom| RECT {
                left,
                top: 10_000,
                right: left + 2560,
                bottom,
            };
            screens::Display {
                key: MonitorKey {
                    name: format!("Sample {i}"),
                    path: format!("sample-{i}"),
                    ..Default::default()
                },
                name: format!("Sample {i}"),
                screen: rect(11_440),
                work: rect(11_440),
                scale: 1.,
                primary: i == 0,
            }
        })
        .collect()
}
fn tiles(renderer: &Renderer) -> Vec<dock::Tile> {
    let icon = Arc::new(
        renderer
            .snapshot(48., 48., 1., |c| c.brand(Brand::T3Code, 0., 0., 48.))
            .unwrap(),
    );
    (0..12)
        .map(|i| dock::Tile {
            id: format!("app-{i}"),
            name: if i == 3 {
                "T3 Code".into()
            } else {
                format!("Application {i}")
            },
            icon: Some(icon.clone()),
            windows: usize::from(i % 2 == 1),
            ..Default::default()
        })
        .collect()
}
/// The owner's look: Dark Liquid Glass, Dither, Balanced motion, and a Dock
/// and a Notch on every display.
fn style() -> Preferences {
    Preferences {
        notch_screens: platform_win::preferences::Screens::All,
        material: Material::DarkLiquidGlass,
        interface_style: InterfaceStyle::Dither,
        balanced_motion: true,
        follow_windows_motion: false,
        follow_windows_transparency: false,
        monitor_agents: true,
        monitor_t3: true,
        agent_activity: true,
        side_notch: true,
        show_weather: false,
        show_clock: false,
        ..Default::default()
    }
}
/// Gate each side of startup in turn. The settings read has to begin on
/// the other side before the gate can open, even when it returns nothing.
#[test]
fn settings_are_read_once_while_windows_or_stores_are_still_opening() {
    for held_stores in [false, true] {
        let main = std::thread::current().id();
        let (send, receive) = std::sync::mpsc::channel();
        let gate = std::sync::Mutex::new(receive);
        let wait = || {
            let reader = gate
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
            assert_eq!(reader == main, held_stores);
        };
        let expected = held_stores.then(|| b"{}".to_vec());
        let (_, _, state) = open_profile(
            || {
                if !held_stores {
                    wait()
                }
                Ok(())
            },
            || {
                if held_stores {
                    wait()
                }
            },
            || {
                send.send(std::thread::current().id()).unwrap();
                expected.clone()
            },
        )
        .unwrap();
        assert_eq!(state, expected);
        assert!(gate.into_inner().unwrap().try_recv().is_err());
    }
}
/// A slow first catalog must not cost a blank Dock on either display, or a
/// Search drawing before the first idle pass. No real apps or profile.
#[test]
fn first_layout_draws_only_the_visible_surfaces() {
    let _ole = Ole::start();
    let mut app = App::create(false).unwrap();
    app.displays = Some(displays());
    let prefs = Preferences {
        material: Material::Graphite,
        surface_overrides: false,
        dock_screens: platform_win::preferences::Screens::All,
        ..style()
    };
    let state = serde_json::to_vec(&prefs).unwrap();
    let expected = Preferences::restore(&state);
    let (send, receive) = std::sync::mpsc::channel();
    let scan = live::Worker::start(native::CATALOG_READY, move || {
        receive
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_default()
    })
    .unwrap();
    app.take_first_scan(scan, now());
    app.first_layout(Some(&state)).unwrap();
    assert_eq!(app.layouts, 1);
    assert_eq!(app.screens.len(), 2);
    for screen in &app.screens {
        assert!(screen.notch_surface().shown && screen.notch_surface().cache.is_some());
        assert!(!screen.dock_surface().shown && screen.dock_surface().cache.is_none());
        assert_eq!(screen.dock().prefs, expected);
    }
    assert!(app.search.cache.is_none());
    // The loop's idle pass can draw the right size even before discovery
    // returns. The window stays hidden and the deadline stays put.
    let deadline = app.apps_by;
    app.rest(SEARCH).unwrap();
    assert!(app.search.cache.is_some() && !app.search.shown);
    assert_eq!(app.apps_by, deadline);
    app.bar.writable = false;
    send.send(discovery::Inventory::default()).unwrap();
    app.finish_scan();
    assert!(!app.awaits_apps() && app.scan.is_none());
}
/// The shell on those displays, and the timer its loop waits on.
fn desk(style: Preferences) -> (App, Process) {
    // Refused where an earlier test in this process has asked already.
    let _ = dpi_aware();
    let mut app = App::create(false).unwrap();
    app.displays = Some(displays());
    app.bar.prefs = style;
    app.first_layout(None).unwrap();
    let tiles = tiles(&app.renderer);
    for screen in &mut app.screens {
        let hz = 144f64;
        screen.dock_clock.set_rate(hz);
        screen.notch_clock.set_rate(hz.min(edges::NOTCH_FASTEST));
        let (surface, dock) = screen.dock.as_mut().unwrap();
        dock.set_apps(tiles.clone());
        surface.dirty = true
    }
    let timer = Process(
        unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .unwrap(),
    );
    (app, timer)
}
/// The loop as `events` runs it, without the tray icon and the hooks. The
/// hook records are read where there are any.
fn run(app: &mut App, records: Option<&Store>, seconds: f64, timer: HANDLE) -> usize {
    paced(app, records, seconds, timer).0
}
/// The passes, and the seconds that were neither asked for as a wait nor
/// could be: what the passes took, and how late Windows woke the loop.
fn paced(app: &mut App, records: Option<&Store>, seconds: f64, timer: HANDLE) -> (usize, f64) {
    let (end, mut last, mut passes) = (now() + seconds, now(), 0);
    let mut lost = 0.;
    while now() < end {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if let Some(records) = records.filter(|_| msg.message == agents::CHANGED) {
                let moment = platform_win::agents::seconds();
                let rows = records.snapshot_with(&mut app.agents.records, moment);
                std::hint::black_box(rows.unwrap());
                app.refresh_agents()
            } else {
                unsafe { DispatchMessageW(&msg) };
            }
        }
        let t = now();
        app.due(t).unwrap();
        let cockpit = app.step(t, last).unwrap();
        last = t;
        let next = now();
        let frame = app.next_frame(t, next);
        let timeout = app.patience(next, (end - next).max(0.), cockpit);
        let began = now();
        native::wait(frame, Some(timeout), timer).unwrap();
        let asked = frame.map_or(timeout, |f| f.min(timeout)).max(0.);
        lost += began - t + (now() - began - asked).max(0.);
        passes += 1
    }
    (passes, lost)
}

#[test]
#[ignore = "runs the shell's loop for most of a minute"]
fn bench_working_desktop() {
    let ole = Ole::start();
    let root = std::env::temp_dir().join(platform_win::agents::unique().unwrap());
    std::fs::create_dir_all(root.join("userdata")).unwrap();
    let db = Db::make(&root.join("userdata").join("statev2.sqlite"));
    std::env::set_var("T3CODE_HOME", &root);
    let records = Store::at(root.join("agents")).unwrap();
    for i in 0..RECORDS {
        records
            .save(&Session {
                id: format!("record-{i}"),
                state: if i % 5 < 2 {
                    Status::Working
                } else {
                    Status::Completed
                },
                project: r"C:\Work\sample".into(),
                updated_at: 1_700_000_000,
                ..Default::default()
            })
            .unwrap()
    }

    let (mut app, timer) = desk(style());
    let hz = rate();
    let measure = |app: &mut App, label: &str, seconds: f64| {
        run(app, Some(&records), 2., timer.0);
        let a = read(&threads());
        let passes = run(app, Some(&records), seconds, timer.0);
        // The threads known at the start are read first. One that began
        // since then counts under "drawing", from the whole.
        let b = read(&a.threads.keys().copied().collect::<Vec<_>>());
        report(label, &a, &b, hz, passes)
    };
    measure(&mut app, "At rest, no agents", 6.);

    // T3 as it is while agents work: a commit twice a second, and a new
    // step in one of its five threads every other second.
    let stop = Arc::new(AtomicBool::new(false));
    let done = stop.clone();
    let writer = std::thread::Builder::new()
        .name("sample T3".into())
        .spawn(move || {
            let mut n = 0;
            while !done.load(Relaxed) {
                n += 1;
                let thread = n / 4 % 5 + 1;
                db.run(&if n % 4 == 0 {
                    format!(
                        "INSERT INTO orchestration_v2_projection_turn_items
                         VALUES('new-{n}','thread-{thread}','run-{}',NULL,NULL,NULL,NULL,{},'dynamic_tool','running','2026-01-01',
                         json_object('toolName','Read','input',json_object('file_path','C:\\Work\\sample\\part-{n}.rs')));",
                        11995 + thread,
                        10_000 + n
                    )
                } else {
                    format!("UPDATE filler_1 SET status='{n}'; INSERT OR REPLACE INTO filler_1 VALUES('a','b','c','{n}','','','{{}}');")
                });
                std::thread::sleep(Duration::from_millis(500))
            }
        })
        .unwrap();
    app.agents.t3 =
        Some(Observer::start(unsafe { GetCurrentThreadId() }, agents::CHANGED).unwrap());
    app.agents.t3.as_ref().unwrap().follow_steps(true);
    measure(&mut app, "Five agents at work, two displays", 24.);
    assert_eq!(app.agents.rows.len(), 5, "the observer reads the sample");
    assert!(app.side_notch.pulsing() && app.screens.iter().all(|s| s.dock_lights.is_some()));
    app.seen_changed(seen::Change::Saving(true));
    measure(&mut app, "The same, with energy saver on", 8.);
    app.seen_changed(seen::Change::Saving(false));
    app.seen_changed(seen::Change::Locked(true));
    measure(&mut app, "The same, with the PC locked", 8.);
    app.seen_changed(seen::Change::Locked(false));
    run(&mut app, Some(&records), 0.5, timer.0);

    // What the pieces cost on the main thread, one at a time.
    let part = |name: &str, work: &mut dyn FnMut()| {
        let me = unsafe { GetCurrentThread() };
        let from = cycles(me);
        for _ in 0..20 {
            work()
        }
        let ms = (cycles(me) - from) as f64 / hz * 1e3 / 20.;
        println!("  one {name}: {ms:.3} ms")
    };
    // What every report of the mouse costs, wherever on the desktop it is.
    app.seen_changed(seen::Change::Locked(true));
    part("pass of the loop with nothing due", &mut || {
        let t = now();
        app.due(t).unwrap();
        let cockpit = app.step(t, t).unwrap();
        std::hint::black_box((app.next_frame(t, t), app.patience(t, 60., cockpit)));
    });
    app.seen_changed(seen::Change::Locked(false));
    let moment = platform_win::agents::seconds();
    let seen = &mut app.agents.records;
    part("look at the hook records", &mut || {
        std::hint::black_box(records.snapshot_with(seen, moment).unwrap());
    });
    part("Dock drawn whole", &mut || app.rest_dock(0).unwrap());
    part("Notch drawn whole", &mut || app.rest_notch(0).unwrap());
    let (surface, _) = app.screens[0].dock.as_ref().unwrap();
    let patch = RECT {
        left: 500,
        top: 100,
        right: 544,
        bottom: 144,
    };
    part("present of a patch", &mut || {
        let cache = surface.cache.as_ref().unwrap();
        cache
            .submit_dirty(surface.hwnd(), surface.bounds, 255, Some(patch))
            .unwrap()
    });

    let stats = Stats::read().unwrap();
    println!(
        "memory: {:.1} MiB in use, {:.1} MiB private, {} handles",
        stats.ws_mib, stats.private_mib, stats.handles
    );
    app.agents.t3 = None;
    stop.store(true, Relaxed);
    writer.join().unwrap();
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
    drop(ole)
}

/// Music playing with no agent at work, so the bars dance in both Notches.
#[test]
#[ignore = "runs the shell's loop for a quarter of a minute"]
fn bench_playing_music() {
    let _ole = Ole::start();
    let (mut app, timer) = desk(style());
    let hz = rate();
    let player = island::Player {
        title: "Sample".into(),
        artist: "Sample".into(),
        duration: 240.,
        rate: 1.,
        at: Some(std::time::Instant::now()),
        ..Default::default()
    };
    for calm in [true, false] {
        app.bar.prefs.balanced_motion = calm;
        app.layout().unwrap();
        for screen in &mut app.screens {
            let (surface, island) = screen.notch.as_mut().unwrap();
            island.set_player(player.clone());
            surface.dirty = true
        }
        run(&mut app, None, 1.5, timer.0);
        let a = read(&threads());
        let passes = run(&mut app, None, 5., timer.0);
        let b = read(&a.threads.keys().copied().collect::<Vec<_>>());
        let name = if calm { "Balanced" } else { "Full" };
        report(&format!("Music, {name} motion"), &a, &b, hz, passes)
    }
}

/// Six instruments on both Docks, with a track that plays and nothing else
/// at work: the load is read again, and the track goes on bar by bar.
#[test]
#[ignore = "runs the shell's loop for most of a minute"]
fn bench_dock_instruments() {
    use platform_win::preferences::WidgetKind::*;
    let _ole = Ole::start();
    let (mut app, timer) = desk(Preferences {
        dock_widgets: vec![Weather, Clock, Timer, Media, System, Battery],
        show_weather: true,
        show_clock: true,
        ..style()
    });
    let hz = rate();
    app.weather.reading = Some(weather::WeatherReading::sample());
    app.media.player = island::Player {
        title: "Sample".into(),
        artist: "Sample".into(),
        duration: 240.,
        rate: 1.,
        at: Some(std::time::Instant::now()),
        ..Default::default()
    };
    app.instruments.reset();
    run(&mut app, None, 2., timer.0);
    let a = read(&threads());
    let passes = run(&mut app, None, 30., timer.0);
    let b = read(&a.threads.keys().copied().collect::<Vec<_>>());
    report("Six instruments on two Docks", &a, &b, hz, passes)
}

/// What one opening, one wave and one drag cost, each as whole as the user
/// sees it: every frame at 144 Hz with its glass and its present. The steps
/// are counted and not waited for, so a busy PC draws the same frames.
#[test]
#[ignore = "runs every movement of the shell"]
fn bench_moves() {
    let _ole = Ole::start();
    let (mut app, _timer) = desk(style());
    let hz = rate();
    let player = island::Player {
        title: "Sample".into(),
        artist: "Sample".into(),
        duration: 240.,
        ..Default::default()
    };
    give(
        &mut app,
        &[session("a", Status::Working), session("b", Status::Waiting)],
    );
    app.island_mut().set_player(player);
    // From here on the clock stands still and only `tick` moves the shell.
    app.bar.writable = false;
    const STEP: f32 = 1. / 144.;
    let notch = |state: State| {
        move |app: &mut App, n: usize| {
            if n == 0 {
                app.island_mut().state = state;
                app.screens[0].notch_surface_mut().dirty = true
            }
            app.tick(STEP).unwrap();
            // The bars of the music and an agent's lights never end.
            n < 100
        }
    };
    let dock = |at: fn(usize) -> Option<f32>| {
        move |app: &mut App, n: usize| {
            let dock = app.dock_mut();
            let (from, to) = (dock.center(0), dock.center(11));
            dock.hover = at(n).map(|k| from + (to - from) * k);
            app.screens[0].dock_surface_mut().dirty = true;
            app.tick(STEP).unwrap();
            n < 143
        }
    };
    let drag = |app: &mut App, n: usize| {
        let dock = app.dock_mut();
        let (from, to) = (dock.center(2), dock.center(9));
        match n {
            0 => dock.start(from, dock::FLOOR - 20.),
            143 => dock.cancel(),
            _ => {
                let k = n as f32 / 143.;
                dock.pointer(from + (to - from) * k, dock::FLOOR - 60. * k)
            }
        }
        app.screens[0].dock_surface_mut().dirty = true;
        app.tick(STEP).unwrap();
        n < 143
    };
    let side = |open: bool| {
        move |app: &mut App, n: usize| {
            app.side_notch.open = open;
            let t = app.side_painted + f64::from(STEP);
            app.paint_side(t).unwrap();
            n < 100
        }
    };
    let search = |app: &mut App, n: usize| {
        if n == 0 {
            app.open(true).unwrap()
        }
        app.tick(STEP).unwrap();
        n < 60
    };
    let typed = |app: &mut App, n: usize| {
        if n.is_multiple_of(12) {
            app.bar.set(&"display"[..=n / 12]);
            app.search.dirty = true
        }
        app.tick(STEP).unwrap();
        n < 83
    };
    let shut = |app: &mut App, n: usize| {
        if n == 0 {
            app.bar.set("");
            app.close(false, false).unwrap()
        }
        app.tick(STEP).unwrap();
        app.closing
    };
    type Move<'a> = &'a dyn Fn(&mut App, usize) -> bool;
    let moves: [(&str, Move); 10] = [
        ("Notch opens", &notch(State::Expanded)),
        ("Notch shuts", &notch(State::Rest)),
        (
            "Dock, a wave from end to end",
            &dock(|n| Some(n as f32 / 143.)),
        ),
        ("Dock settles", &dock(|_| None)),
        ("Dock, a drag over seven places", &drag),
        ("Side Notch opens", &side(true)),
        ("Side Notch shuts", &side(false)),
        ("Search opens", &search),
        ("Search, seven letters", &typed),
        ("Search shuts", &shut),
    ];
    let mut costs = vec![vec![]; moves.len()];
    for round in 0..6 {
        for (cost, (_, step)) in costs.iter_mut().zip(&moves) {
            let me = unsafe { GetCurrentThread() };
            let all = || {
                let mut n = 0;
                unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
                n
            };
            let (from, main) = (all(), cycles(me));
            let mut n = 0;
            while step(&mut app, n) {
                n += 1
            }
            let ms = |cycles: u64| cycles as f64 / hz * 1e3;
            // The first round fills what the others find ready.
            if round > 0 {
                cost.push((ms(all() - from), ms(cycles(me) - main), n + 1))
            }
        }
    }
    for (mut cost, (name, _)) in costs.into_iter().zip(moves) {
        cost.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (all, main, frames) = cost[cost.len() / 2];
        println!(
            "{name:32} {all:7.1} ms in all, {main:7.1} on the main thread, {frames:3} frames, {:.2} ms each",
            all / frames as f64
        )
    }
}

/// What Search costs in the shell's own loop, where a frame comes when the
/// loop says so: opened, typed in and shut, and then left open with nobody
/// touching it, so that the caret breathes and nothing else moves.
#[test]
#[ignore = "runs the shell's loop for a quarter of a minute"]
fn bench_open_search() {
    let _ole = Ole::start();
    let (mut app, timer) = desk(style());
    let hz = rate();
    let mut costs = [(0, 0); 3];
    for round in 0..6 {
        for (k, cost) in costs.iter_mut().enumerate() {
            let all = || {
                let mut n = 0;
                unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
                n
            };
            let (from, mut passes) = (all(), 0);
            match k {
                0 => {
                    app.open(true).unwrap();
                    passes += run(&mut app, None, 0.45, timer.0)
                }
                1 => {
                    for n in 0..7 {
                        app.bar.set(&"display"[..=n]);
                        app.search.dirty = true;
                        passes += run(&mut app, None, 0.08, timer.0)
                    }
                }
                _ => {
                    app.close(false, false).unwrap();
                    passes += run(&mut app, None, 0.3, timer.0)
                }
            }
            // The first round fills what the others find ready.
            if round > 0 {
                *cost = (cost.0 + all() - from, cost.1 + passes)
            }
        }
    }
    let names = ["opens", "takes seven letters", "shuts"];
    for (name, (spent, passes)) in names.into_iter().zip(costs) {
        let ms = spent as f64 / hz * 1e3 / 5.;
        println!("Search {name}: {ms:.0} ms, {} passes", passes / 5)
    }
    app.open(true).unwrap();
    run(&mut app, None, 1.5, timer.0);
    let a = read(&threads());
    let passes = run(&mut app, None, 6., timer.0);
    let b = read(&a.threads.keys().copied().collect::<Vec<_>>());
    report("Search open, nobody types", &a, &b, hz, passes)
}

/// Private bytes, and those the process heap has handed out, in MiB.
fn held() -> (f64, f64) {
    use windows::Win32::System::Memory::{GetProcessHeap, HeapSummary, HEAP_SUMMARY};
    let mut heap = HEAP_SUMMARY {
        cb: size_of::<HEAP_SUMMARY>() as u32,
        ..Default::default()
    };
    unsafe { HeapSummary(GetProcessHeap().unwrap(), 0, &mut heap).unwrap() };
    let private = Stats::read().unwrap().private_mib;
    (private, heap.cbAllocated as f64 / 1048576.)
}
/// What the shell holds at rest, by the part that brought it, in the order
/// the shell starts. It reads this PC's installed apps and their icons.
///
/// Copy the test program into an empty folder beside a `sable.portable`
/// file and run it there with `--ignored --nocapture bench_memory`, twice:
/// the second run finds its icons saved, as a second start does.
#[test]
#[ignore = "reads installed applications, from an isolated portable directory"]
fn bench_memory() {
    assert!(
        storage::portable(),
        "run from an isolated portable directory"
    );
    let _ole = Ole::start();
    let mut last = held();
    println!(
        "at the start: {:.1} private, {:.1} in the heap",
        last.0, last.1
    );
    let mut stage = |name: &str| {
        let (now, stats) = (held(), Stats::read().unwrap());
        println!(
            "{name:34} {:+6.1} private {:+6.1} in the heap, {:.1} and {:.1} MiB in all",
            now.0 - last.0,
            now.1 - last.1,
            now.0,
            now.1
        );
        println!(
            "{:34} {:.1} MiB in use, {} handles, {} GDI and {} USER objects, {} threads",
            "",
            stats.ws_mib,
            stats.handles,
            stats.gdi,
            stats.user,
            threads().len()
        );
        last = now
    };
    // The loop, with the messages that bring a worker's result.
    let settle = |app: &mut App, seconds: f64| {
        let (end, mut last) = (now() + seconds, now());
        while now() < end {
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                match msg.message {
                    native::CATALOG_READY => app.finish_scan(),
                    native::SETTINGS_READY => app.finish_settings(),
                    native::ICON_READY => app.sync_icons(false),
                    native::FILES_READY => app.receive_files(),
                    _ => unsafe {
                        DispatchMessageW(&msg);
                    },
                }
            }
            let t = now();
            app.due(t).unwrap();
            app.step(t, last).unwrap();
            last = t;
            unsafe { MsgWaitForMultipleObjectsEx(None, 5, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        }
    };
    let start = now();
    let mut app = App::create(true).unwrap();
    app.displays = Some(displays());
    app.bar.prefs = style();
    let made = now() - start;
    stage("windows and the renderer");
    let start = now();
    app.first_layout(None).unwrap();
    let first = now() - start;
    app.step(now(), now()).unwrap();
    stage("Docks, Notches and glass");
    println!(
        "first Dock and Notch frames {:.1} ms after the start, {:.1} of them in the layout",
        (made + first) * 1e3,
        first * 1e3
    );
    app.bar.files = Some(live::FileWorker::new(app.bar.prefs.clone()));
    app.watch(None);
    app.scan();
    settle(&mut app, 6.);
    stage("installed apps and their icons");
    app.read_settings();
    settle(&mut app, 2.);
    stage("Windows settings for Search");
    app.rest(SEARCH).unwrap();
    stage("Search made ready");
    app.open(true).unwrap();
    settle(&mut app, 0.6);
    stage("Search opened");
    app.close(false, false).unwrap();
    settle(&mut app, 0.8);
    app.trim_at = None;
    stage("Search closed");
    let start = now();
    app.trim_idle();
    let took = (now() - start) * 1e3;
    stage("trimmed");
    println!("the trim took {took:.2} ms");
    let icons = app.bar.icons.as_ref().unwrap();
    println!(
        "{} apps, {} icons in use at {:.1} MiB, {} on disk",
        app.bar.inventory.apps.len(),
        icons.images.len(),
        icons.counts.decoded_bytes as f64 / 1048576.,
        icons.counts.persisted
    );
    drop(app)
}

struct Ole;
impl Ole {
    fn start() -> Self {
        unsafe { windows::Win32::System::Ole::OleInitialize(None).unwrap() };
        Self
    }
}
impl Drop for Ole {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Ole::OleUninitialize() }
    }
}
/// A session in T3 Code, whose tile is on the sample Dock.
fn session(id: &str, state: Status) -> Session {
    Session {
        id: id.into(),
        host: AgentHost::T3Code,
        state,
        title: format!("Task {id}"),
        started_at: 1_700_000_000,
        updated_at: platform_win::agents::seconds(),
        ..Default::default()
    }
}
fn give(app: &mut App, rows: &[Session]) {
    app.agents.rows = rows.into();
    app.sync_agents()
}
/// All that is drawn on the first display, and in the Side Notch.
fn pictures(app: &App) -> [Vec<u8>; 3] {
    let screen = &app.screens[0];
    let pixels = |s: &Surface| s.cache.as_ref().unwrap().pixels().to_vec();
    [
        pixels(screen.notch_surface()),
        pixels(screen.dock_surface()),
        pixels(&app.side),
    ]
}

/// On opaque surfaces. The shell draws glass on one thread for as long as it
/// runs, each test has a thread of its own, and the compositor does not
/// start again on a second.
#[test]
fn a_desktop_draws_what_changed_and_what_can_be_seen() {
    let _ole = Ole::start();
    let (mut app, timer) = desk(Preferences {
        material: Material::Graphite,
        ..style()
    });
    assert!(app.glass.is_none());
    lights_nobody_can_see_hold_still(&mut app, timer.0);
    what_is_not_drawn_again_would_have_been_the_same_picture(&mut app)
}
/// Out of sight the lights hold the picture they had and the loop sleeps.
/// News is drawn all the same, and in sight again the lights go on.
fn lights_nobody_can_see_hold_still(app: &mut App, timer: HANDLE) {
    give(app, &[session("a", Status::Working)]);
    let run = |app: &mut App, seconds| run(app, None, seconds, timer);
    // The passes of half a second. A busy PC can hold the loop up, and the
    // time it took is counted as the passes that would have fitted in it.
    // Other programs and other tests can wake the loop as well, so a count
    // outside `fair` is taken again. Lights at the wrong pace are so every
    // time.
    let passes = |app: &mut App, fair: std::ops::RangeInclusive<usize>| {
        let mut n = 0;
        for _ in 0..12 {
            let (count, lost) = paced(app, None, 0.5, timer);
            n = count.max((count + (lost * 15.) as usize).min(*fair.start()));
            if fair.contains(&n) {
                break;
            }
        }
        n
    };
    run(app, 1.5);
    let steps = passes(app, 5..=12);
    assert!((5..=12).contains(&steps), "fifteen a second: {steps}");

    // Motion that news began runs to its end where it can be seen, and a
    // frame that is owed is drawn. No frame moves a spring on by more than
    // 18 ms, so on a busy PC both can take longer than the time given above.
    // Only once nothing but lights is left is there a picture to hold.
    let settle = |app: &mut App| {
        for _ in 0..200 {
            let s = &app.screens[0];
            let (notch, dock) = (s.island(), s.dock());
            let owed = s.notch_surface().dirty || s.dock_surface().dirty || app.side.dirty;
            let lights = notch.ambient || notch.ambient_ear_only;
            if !owed && lights && dock.ambient_badge_only && !app.side.motion {
                return;
            }
            run(app, 0.05);
        }
        panic!("what the news began never came to an end")
    };

    use seen::Change::*;
    for (hide, show) in [
        (Locked(true), Locked(false)),
        (Dark(true), Dark(false)),
        (Saving(true), Saving(false)),
    ] {
        settle(app);
        app.seen_changed(hide);
        let held = pictures(app);
        let woke = passes(app, 0..=2);
        assert!(woke <= 2, "{hide:?}: {woke} passes with nothing to do");
        let after = pictures(app);
        for (i, name) in ["Notch", "Dock", "Side Notch"].iter().enumerate() {
            assert!(after[i] == held[i], "{hide:?}: the {name}'s picture moved")
        }

        give(app, &[session("a", Status::Waiting)]);
        run(app, 0.4);
        let news = pictures(app);
        for (i, name) in ["Notch", "Dock", "Side Notch"].iter().enumerate() {
            assert!(news[i] != held[i], "{hide:?}: the {name} kept its news")
        }

        app.seen_changed(show);
        give(app, &[session("a", Status::Working)]);
        run(app, 0.8);
        let on = pictures(app);
        run(app, 0.5);
        let later = pictures(app);
        for (i, name) in ["Notch", "Dock", "Side Notch"].iter().enumerate() {
            assert!(on[i] != later[i], "{show:?}: the {name} stays still")
        }
    }
}

/// An agent at work keeps its lights, also on a display that a full-screen
/// app covered for a while or that was away.
#[test]
fn lights_go_on_where_the_shell_comes_back() {
    let _ole = Ole::start();
    let (mut app, timer) = desk(Preferences {
        material: Material::Graphite,
        side_notch: false,
        ..style()
    });
    let run = |app: &mut App, seconds| run(app, None, seconds, timer.0);
    let moves = |app: &mut App, s: usize, when: &str| {
        let shot = |app: &App| {
            let of = |s: &Surface| s.cache.as_ref().unwrap().pixels().to_vec();
            let s = &app.screens[s];
            [of(s.notch_surface()), of(s.dock_surface())]
        };
        // What the return itself set in motion comes to its end first.
        run(app, 1.2);
        let held = shot(app);
        let mut seen = [false; 2];
        for _ in 0..60 {
            run(app, 0.05);
            let now = shot(app);
            (0..2).for_each(|i| seen[i] |= now[i] != held[i]);
            if seen == [true; 2] {
                return;
            }
        }
        panic!("{when}: the lights of Notch and Dock move: {seen:?}")
    };
    let cover = |app: &mut App, covers: Vec<bool>| {
        app.covers = Some(covers);
        app.check_covers().unwrap()
    };
    give(&mut app, &[session("a", Status::Working)]);
    cover(&mut app, vec![false, false]);
    moves(&mut app, 0, "at work");
    cover(&mut app, vec![true, false]);
    run(&mut app, 1.);
    assert!(!app.screens[0].notch_surface().shown);
    cover(&mut app, vec![false, false]);
    moves(&mut app, 0, "after full screen");

    let all = app.displays.clone().unwrap();
    app.displays.as_mut().unwrap().truncate(1);
    app.covers = Some(vec![false]);
    app.layout().unwrap();
    run(&mut app, 0.5);
    app.displays = Some(all);
    app.covers = Some(vec![false, false]);
    app.layout().unwrap();
    moves(&mut app, 1, "after it was plugged in again")
}
/// A slide that cannot end does not keep the loop awake: on a display that
/// was unplugged meanwhile, or on a locked PC. It ends once it can.
#[test]
fn a_slide_nobody_can_see_wakes_nothing() {
    let _ole = Ole::start();
    let (mut app, timer) = desk(Preferences {
        material: Material::Graphite,
        side_notch: false,
        ..style()
    });
    app.covers = Some(vec![false, false]);
    run(&mut app, None, 1.5, timer.0);
    let due = |app: &mut App| {
        run(app, None, 0.3, timer.0);
        let t = now();
        app.next_frame(t, t)
    };
    app.displays.as_mut().unwrap().truncate(1);
    app.covers = Some(vec![false]);
    app.layout().unwrap();
    assert!(due(&mut app).is_none());
    app.screens[1].edges.moving = true;
    assert!(due(&mut app).is_none() && !app.moving());

    app.seen_changed(seen::Change::Locked(true));
    app.screens[0].edges.moving = true;
    let t = now();
    assert!(app.next_frame(t, t).is_none() && !app.moving());
    app.seen_changed(seen::Change::Locked(false));
    assert!(app.next_frame(t, t).is_some() && app.moving());
    assert!(due(&mut app).is_none() && !app.screens[0].edges.moving)
}
/// The Music card above the Dock says what plays now, and its window is as
/// tall as that needs.
#[test]
fn the_music_card_follows_what_plays() {
    use platform_win::preferences::WidgetKind;
    let _ole = Ole::start();
    let (mut app, timer) = desk(Preferences {
        material: Material::Graphite,
        side_notch: false,
        dock_widgets: vec![WidgetKind::Media],
        ..style()
    });
    run(&mut app, None, 0.5, timer.0);
    let id = dock::instrument_id(WidgetKind::Media);
    let song = |rate: f32| island::Player {
        title: "Song".into(),
        artist: "Band".into(),
        duration: 200.,
        position: 20.,
        rate,
        buttons: [true; 3],
        ..Default::default()
    };
    let none = island::Player::default;
    let look = |app: &App| {
        let b = app.menu.bounds;
        let card = app.card.as_ref().unwrap().height();
        let pixels = app.menu.cache.as_ref().unwrap().pixels().to_vec();
        (card, b.bottom - b.top, pixels)
    };
    for (from, to, what) in [
        (song(0.), song(1.), "paused, then playing"),
        (none(), song(1.), "nothing, then playing"),
        (song(1.), none(), "playing, then nothing"),
    ] {
        app.hide_card();
        run(&mut app, None, 0.5, timer.0);
        app.media.tell(from);
        app.media_ready();
        app.show_card(0, &id).unwrap();
        run(&mut app, None, 0.6, timer.0);
        app.media.tell(to);
        app.media_ready();
        run(&mut app, None, 0.6, timer.0);
        let followed = look(&app);
        app.show_card(0, &id).unwrap();
        run(&mut app, None, 0.3, timer.0);
        let anew = look(&app);
        assert_eq!((followed.0, followed.1), (anew.0, anew.1), "{what}");
        // While it plays the time runs on between the two.
        assert!(
            what != "playing, then nothing" || followed.2 == anew.2,
            "{what}"
        )
    }
}

/// A resting Notch or a Dock is drawn again only when what it shows of the
/// agents changed. Whatever moves from one list to another and is not drawn
/// has to be a picture that is the same to the last pixel.
fn what_is_not_drawn_again_would_have_been_the_same_picture(app: &mut App) {
    let (a, b) = (session("a", Status::Working), session("b", Status::Working));
    let step = Session {
        activity: "Reading part.rs".into(),
        detail: "In progress".into(),
        title: "Another name".into(),
        model: "Sample".into(),
        ..a.clone()
    };
    let busy = Session {
        children: vec![Default::default(); 3],
        ..a.clone()
    };
    let hook = Session {
        host: AgentHost::WindowsTerminal,
        ..a.clone()
    };
    let codex = Session {
        harness: AgentHarness::Codex,
        ..a.clone()
    };
    let lists = [
        vec![],
        vec![a.clone()],
        vec![step.clone()],
        vec![busy],
        vec![hook],
        vec![codex],
        vec![a.clone(), b.clone()],
        vec![step, b.clone()],
        vec![session("a", Status::Waiting), b.clone()],
        vec![b, session("a", Status::Completed)],
        vec![session("a", Status::Completed)],
        vec![session("a", Status::Error)],
    ];
    // Drawn whole, with every spring at its end and the lights at the same
    // moment, so the lists are all that can differ.
    let drawn = |app: &mut App, rows: &[Session]| {
        give(app, rows);
        let screen = &mut app.screens[0];
        let (surface, island) = screen.notch.as_mut().unwrap();
        let notch = std::mem::take(&mut surface.dirty);
        island.update(1., true);
        island.agents.time = 1.;
        island.update(0., false);
        let (surface, dock) = screen.dock.as_mut().unwrap();
        let bar = std::mem::take(&mut surface.dirty);
        dock.update(1., true);
        dock.update(0., false);
        app.rest_notch(0).unwrap();
        app.rest_dock(0).unwrap();
        let screen = &app.screens[0];
        let pixels = |s: &Surface| s.cache.as_ref().unwrap().pixels().to_vec();
        (
            [notch, bar],
            [
                pixels(screen.notch_surface()),
                pixels(screen.dock_surface()),
            ],
        )
    };
    let mut skipped = [0; 2];
    for (i, from) in lists.iter().enumerate() {
        for (j, to) in lists.iter().enumerate() {
            let (_, before) = drawn(app, from);
            let (owed, after) = drawn(app, to);
            for (k, name) in ["Notch", "Dock"].iter().enumerate() {
                if !owed[k] {
                    skipped[k] += 1;
                    assert!(before[k] == after[k], "{name}: list {i} to list {j}")
                }
            }
        }
    }
    // Twelve lists stay as they are. More than that were spared a drawing.
    assert!(skipped.iter().all(|n| *n > 12), "{skipped:?}");
}
