//! Tests of the lists, of what the keys do with them, and of a real client.
//! No window of these is on a display, none takes the keyboard, and none
//! registers a shortcut.
use super::{
    keys::{step, Way},
    lists::*,
    *,
};
use island::{ConnectorCard, Control, HubIcon, HubTile, LivePreview, Player, ShelfItem, TrayApp};
use launcher::Launcher;
use platform_win::discovery::{Application, Inventory};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    collections::HashSet,
};
use windows::{
    core::{IUnknown, Interface, BSTR},
    Win32::System::{
        Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetUBound},
        Variant::VARIANT,
    },
};

mod review;

thread_local! {
    /// Stands in for UI Automation's own answer, so no test depends on what
    /// else runs on this PC.
    pub static LISTENING: Cell<Option<bool>> = const { Cell::new(None) };
    /// Times this thread asked for memory. A program has one allocator, so
    /// every test that counts reads this.
    pub static CALLS: Cell<usize> = const { Cell::new(0) };
}
struct Counter;
// SAFETY: all calls are forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.set(CALLS.get() + 1);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
}
#[global_allocator]
static HEAP: Counter = Counter;

// ---- What must hold of every list ----

/// A window whose own units are not pixels, away from the desktop's corner.
fn frame(w: f32, h: f32) -> Frame {
    Frame {
        window: RECT {
            left: -900,
            top: 40,
            right: -900 + (w * 1.5) as i32,
            bottom: 40 + (h * 1.5) as i32,
        },
        scale: 1.5,
    }
}
fn sound(tree: &Tree) {
    let ids: HashSet<i32> = tree.items.iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), tree.items.len(), "two elements share a number");
    assert_eq!((tree.items[0].id, tree.items[0].parent), (0, 0));
    for (i, e) in tree.items.iter().enumerate().skip(1) {
        assert!(e.parent < i, "{} comes before what holds it", e.name);
        assert!(
            e.part == Part::Separator || !e.name.trim().is_empty(),
            "{:?} has no name",
            e.what
        );
        if e.what.is_none() {
            assert!(!e.reachable());
            continue;
        }
        let (b, p) = (e.bounds, e.point);
        assert!(
            b.right > b.left && b.bottom > b.top,
            "{} has no size",
            e.name
        );
        assert!(
            (b.left..=b.right).contains(&p.x) && (b.top..=b.bottom).contains(&p.y),
            "{} is pressed outside itself",
            e.name
        );
        assert!(
            tree.items[e.parent].what.is_none(),
            "{} is inside a control",
            e.name
        );
        assert!(
            [
                UIA_InvokePatternId,
                UIA_TogglePatternId,
                UIA_SelectionItemPatternId,
                UIA_RangeValuePatternId,
                UIA_ValuePatternId
            ]
            .iter()
            .any(|p| e.answers(*p)),
            "nothing can be done to {}",
            e.name
        );
    }
}
/// The list and the surface's hit test say the same of every place. `aside`
/// names the targets that are for the pointer alone. `shift` is where the hit
/// test's origin is in the window.
fn agrees(
    tree: &Tree,
    f: Frame,
    shift: f32,
    hit: impl Fn(f32, f32) -> Option<What>,
    aside: impl Fn(What) -> bool,
) {
    sound(tree);
    const GRID: f32 = 2.;
    let at = |x: i32, y: i32| {
        (
            (x - f.window.left) as f32 / f.scale - shift,
            (y - f.window.top) as f32 / f.scale - shift,
        )
    };
    // The box each target is given, and the box of the clicks that find it.
    let mut seen: Vec<(What, [f32; 4], [f32; 4])> = Vec::new();
    let (w, h) = f.area();
    for row in 0..(h / GRID) as i32 {
        for column in 0..(w / GRID) as i32 {
            let (x, y) = (column as f32 * GRID + 0.5, row as f32 * GRID + 0.5);
            let Some(what) = hit(x, y).filter(|w| !aside(*w)) else {
                continue;
            };
            let i = seen.iter().position(|s| s.0 == what).unwrap_or_else(|| {
                let e = tree.items.iter().find(|e| e.what == Some(what));
                let e = e.unwrap_or_else(|| panic!("{what:?} can be clicked and is not listed"));
                let (l, t) = at(e.bounds.left, e.bounds.top);
                let (r, u) = at(e.bounds.right, e.bounds.bottom);
                seen.push((what, [l, t, r, u], [r, u, l, t]));
                seen.len() - 1
            });
            let (_, of, b) = &mut seen[i];
            if x < of[0] - 1. || y < of[1] - 1. || x > of[2] + 1. || y > of[3] + 1. {
                // Only a sliver of a target lies outside its box.
                let round = [(-4., 0.), (4., 0.), (0., -4.), (0., 4.)];
                assert!(
                    round.iter().any(|d| hit(x + d.0, y + d.1) != Some(what)),
                    "{what:?} is {of:?} and is found at {x}, {y}"
                );
                continue;
            }
            *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
        }
    }
    for (what, of, b) in &seen {
        for (edge, click) in of.iter().zip(b) {
            assert!(
                (edge - click).abs() <= GRID + 1.,
                "{what:?} is {of:?} and is found in {b:?}"
            );
        }
    }
    for e in &tree.items {
        let Some(what) = e.what else { continue };
        let (x, y) = at(e.point.x, e.point.y);
        assert_eq!(hit(x, y), Some(what), "{} is not where it says", e.name);
    }
}
fn never(_: What) -> bool {
    false
}
fn named<'a>(tree: &'a Tree, name: &str) -> &'a Element {
    tree.items
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| {
            let all: Vec<_> = tree.items.iter().map(|e| &e.name).collect();
            panic!("{name} is not in {all:?}")
        })
}
fn count(tree: &Tree, part: Part) -> usize {
    tree.items.iter().filter(|e| e.part == part).count()
}

// ---- The surfaces ----

fn tiles() -> Vec<dock::Tile> {
    let app = |name: &str, windows| dock::Tile {
        id: name.into(),
        name: name.into(),
        windows,
        kind: ItemKind::App,
        ..Default::default()
    };
    vec![
        app("Editor", 1),
        app("Mail", 0),
        dock::Tile {
            id: "spacer".into(),
            kind: ItemKind::Spacer,
            style: SpacerStyle::Divider,
            ..Default::default()
        },
        app("Files", 3),
        dock::Tile {
            id: dock::VOLUME.into(),
            name: "Volume".into(),
            kind: ItemKind::Widget,
            level: 0.42,
            on: false,
            ..Default::default()
        },
    ]
}
fn dock_with(prefs: &Preferences) -> Dock {
    let mut d = Dock::default();
    d.restyle(prefs);
    d.set_apps(tiles());
    d.update(1., true);
    d
}
#[test]
fn the_dock_lists_what_can_be_clicked() {
    let around = Around {
        clock: "9:41, Wednesday 23 December".into(),
        weather: "Partly cloudy, 72°".into(),
        said: vec![(WidgetKind::Timer, "Draft the plan, 9:32".into())],
        front: Some("Files".into()),
        keys: [
            "Alt+Space".into(),
            String::new(),
            String::new(),
            String::new(),
        ],
    };
    for (clock, weather) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut d = dock_with(&Preferences {
            show_clock: clock,
            show_weather: weather,
            dock_suite: DockSuiteIcons::all(true),
            ..Default::default()
        });
        let f = frame(dock::WIDTH, dock::HEIGHT);
        let tree = dock_list(&d, f, &around);
        sound(&tree);
        assert_eq!(count(&tree, Part::Separator), 1);
        assert_eq!(named(&tree, "Dictate").keys, "Alt+Space");
        assert_eq!(named(&tree, "Editor, 1 window open").part, Part::Button);
        named(&tree, "Files, 3 windows open, in front");
        named(&tree, "Mail");
        let sound = named(&tree, "Volume");
        assert_eq!((sound.part, sound.on), (Part::Slider, Some(false)));
        assert_eq!(sound.level.map(|l| (l.now, l.most)), Some((42., 100.)));
        let shown = tree
            .items
            .iter()
            .filter(|e| matches!(e.what, Some(What::Instrument(_))))
            .count();
        assert_eq!(shown, clock as usize + weather as usize);
        // The pointer finds each where the list has it.
        for e in &tree.items {
            let to = |x: i32| (x - f.window.left) as f32 / f.scale;
            for x in [
                to(e.bounds.left) + 3.,
                to(e.point.x),
                to(e.bounds.right) - 3.,
            ] {
                match e.what {
                    Some(What::Tile(i)) => {
                        d.hover = Some(x);
                        assert_eq!(d.index(), Some(i), "{} at {x}", e.name)
                    }
                    Some(What::Instrument(part)) => {
                        assert_eq!(d.utility_at(x), Some(part), "{} at {x}", e.name)
                    }
                    _ => {}
                }
            }
            d.hover = None
        }
    }
    // An app that flashes for its user says so, until it is the one in use.
    let mut asking = tiles();
    for tile in &mut asking {
        tile.asks = tile.windows > 0
    }
    let mut d = dock_with(&Preferences::default());
    d.set_apps(asking);
    d.update(1., true);
    let tree = dock_list(&d, frame(dock::WIDTH, dock::HEIGHT), &around);
    named(&tree, "Editor, 1 window open, needs you");
    named(&tree, "Files, 3 windows open, in front");
    // The other instruments are read by what they say, in their order.
    let d = dock_with(&Preferences {
        show_clock: true,
        show_weather: true,
        dock_widgets: vec![
            WidgetKind::Timer,
            WidgetKind::Weather,
            WidgetKind::Battery,
            WidgetKind::Clock,
        ],
        ..Default::default()
    });
    let tree = dock_list(&d, frame(dock::WIDTH, dock::HEIGHT), &around);
    sound(&tree);
    let read: Vec<_> = tree
        .items
        .iter()
        .filter(|e| matches!(e.what, Some(What::Instrument(_))))
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(
        read,
        [
            "Focus timer, Draft the plan, 9:32",
            "Weather, Partly cloudy, 72°",
            "Battery",
            "9:41, Wednesday 23 December",
        ]
    )
}

/// The Notch's window, with room for its tallest view.
const NOTCH_AREA: (f32, f32) = (500., 420.);
fn settled(mut n: Island) -> Island {
    for _ in 0..120 {
        n.update(1. / 60., true);
    }
    n
}
fn notch(n: &Island) -> Tree {
    let f = frame(NOTCH_AREA.0, NOTCH_AREA.1);
    let tree = notch_list(n, f);
    let hit = |x: f32, y: f32| n.control(x, y).map(What::Notch);
    agrees(&tree, f, 0., hit, never);
    tree
}
fn hub(tab: usize) -> Island {
    let cell = |id: u32, name: &str, value: &str| (id as _, name.into(), value.into());
    let mut n = Island {
        state: State::Expanded,
        tab,
        engine_label: "Local",
        style_label: "Default",
        beside: true,
        controls: vec![
            cell(9, "Volume", "42%"),
            cell(3, "Brightness", "71%"),
            cell(2, "Dark Mode", "On"),
        ],
        drawer: vec![cell(0, "Wi-Fi", "On"), cell(1, "Bluetooth", "Off")],
        hub: ["Search", "Night Light"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| HubTile {
                label: label.into(),
                icon: HubIcon::Tool(HubAction::Search),
                on: (i == 1).then_some(true),
            })
            .collect(),
        ..Default::default()
    };
    n.agents.rows = [
        (AgentStatus::Waiting, "Review the results"),
        (AgentStatus::Working, "Improve editing"),
    ]
    .into_iter()
    .map(|(state, title)| AgentSession {
        id: title.into(),
        title: title.into(),
        project: "sable".into(),
        approval_id: (state == AgentStatus::Waiting).then(|| "a".into()),
        pending_prompt: (state == AgentStatus::Waiting).then(|| "Run the build?".into()),
        state,
        ..Default::default()
    })
    .collect();
    n.tray.rows = ["Sync", "Audio"]
        .into_iter()
        .map(|name| TrayApp {
            name: name.into(),
            status: "Ready".into(),
            icon: None,
        })
        .collect();
    n.shelf = (1..=2)
        .map(|id| ShelfItem {
            id,
            tag: "Shot",
            title: format!("Poster {id}"),
            thumb: None,
            glyph: Glyph::File,
            pile: false,
            detail: String::new(),
        })
        .collect();
    n
}
fn track(n: &mut Island) {
    n.set_player(Player {
        title: "Evening Walk".into(),
        artist: "The Pines".into(),
        duration: 200.,
        buttons: [true; 3],
        seek: true,
        ..Default::default()
    });
    n.progress = 0.25
}
#[test]
fn every_tab_of_the_notch_lists_what_can_be_clicked() {
    for tab in 0..5 {
        let tree = notch(&settled(hub(tab)));
        assert_eq!(count(&tree, Part::Tab), 5, "tab {tab}");
        let chosen: Vec<_> = tree
            .items
            .iter()
            .filter(|e| e.part == Part::Tab && e.chosen == Some(true))
            .map(|e| e.place)
            .collect();
        assert_eq!(chosen, [Some((tab as i32 + 1, 5))]);
        // The way to the settings and the way out come last.
        let names: Vec<_> = tree.items.iter().map(|e| e.name.as_str()).collect();
        assert!(names.ends_with(&["Settings", "Close"]), "{names:?}");
    }
    let home = notch(&settled(hub(0)));
    assert_eq!(named(&home, "Night Light").on, Some(true));
    assert_eq!(named(&home, "Search").on, None);
    let shelf = notch(&settled(hub(1)));
    assert_eq!(count(&shelf, Part::ListItem), 2);
    let quick = notch(&settled(hub(2)));
    let volume = named(&quick, "Volume");
    assert_eq!(volume.part, Part::Slider);
    assert_eq!(volume.level.map(|l| l.now), Some(42.));
    assert_eq!(named(&quick, "Bluetooth").on, Some(false));
    let agents = notch(&settled(hub(3)));
    named(&agents, "Review the results, Waiting");
    assert_eq!(count(&agents, Part::ListItem), 2);
    let tray = notch(&settled(hub(4)));
    assert_eq!(named(&tray, "Sync").help, "Ready");
}
/// Each widget in the Hub is one button that says what it shows.
#[test]
fn the_widgets_of_the_hub_are_read() {
    let mut n = hub(0);
    n.widgets = [("Weather", "72°, clear"), ("Focus", "")]
        .map(|(name, words)| island::HubWidget {
            name,
            words: words.into(),
            draw: std::sync::Arc::new(|_, _, _, _| {}),
        })
        .into();
    let tree = notch(&settled(n));
    let weather = named(&tree, "Weather");
    assert_eq!(weather.part, Part::Button);
    assert_eq!(weather.what, Some(What::Notch(Control::Widget(0))));
    assert_eq!(weather.value.as_deref(), Some("72°, clear"));
    assert_eq!(named(&tree, "Focus").value, None);
}
#[test]
fn the_player_reads_its_place_and_can_be_set() {
    let mut n = hub(0);
    track(&mut n);
    n.alternate_hub = true;
    let tree = notch(&settled(n));
    let place = named(&tree, "Position");
    assert_eq!(place.part, Part::Slider);
    assert_eq!(place.level.map(|l| (l.now, l.most)), Some((50., 200.)));
    named(&tree, "Evening Walk, The Pines");
}
#[test]
fn a_number_stays_with_its_thing() {
    let one = notch(&settled(hub(3)));
    let mut n = hub(3);
    // Another agent comes in above.
    let mut rows = n.agents.rows.to_vec();
    rows.rotate_left(1);
    n.agents.rows = rows.into();
    let two = notch(&settled(n));
    for name in ["Review the results, Waiting", "Improve editing, Working"] {
        assert_eq!(named(&one, name).id, named(&two, name).id)
    }
}
/// Dictation, an answer, an edit to review, a write to approve, a recording.
fn voices() -> [Island; 5] {
    let said = |label: &str, text: &str, streaming| {
        Some(LivePreview {
            label: label.into(),
            text: text.into(),
            interim: String::new(),
            style: "Email".into(),
            streaming,
        })
    };
    let active = || Island {
        state: State::Active,
        mood: avatar::Mood::Listening,
        elapsed: 4.,
        ..Default::default()
    };
    let mut heard = active();
    heard.live_preview = said("Live dictation", "Send the review to the team.", true);
    let mut answer = active();
    answer.live_preview = said("Assistant reply", "It is in Settings.", false);
    answer.reply_question = "Where is it?".into();
    let mut edit = active();
    edit.reviewing = true;
    edit.live_preview = said("Edited", "A shorter line.", false);
    let mut write = active();
    write.live_preview = said("Confirm Write", "Print samples are late", false);
    write.connector = Some(ConnectorCard::Write {
        brand: Brand::GitHub,
        name: "Create an issue".into(),
        summary: "Print samples are late".into(),
    });
    let mut record = active();
    record.recording = true;
    [heard, answer, edit, write, record].map(settled)
}
#[test]
fn the_voice_views_list_their_words_and_their_buttons() {
    let want: [&[&str]; 5] = [
        &[
            "Listening",
            "Send the review to the team.",
            "Cancel",
            "Finish",
        ],
        &[
            "You asked, Where is it?",
            "It is in Settings.",
            "Copy answer",
            "Close answer",
        ],
        &["Apply", "Copy", "Cancel"],
        &[
            "Create an issue, Print samples are late",
            "Approve",
            "Cancel",
        ],
        &["Recording the screen", "Stop and save", "Discard recording"],
    ];
    for (n, want) in voices().iter().zip(want) {
        let tree = notch(n);
        for name in want {
            named(&tree, name);
        }
    }
}
#[test]
fn the_resting_notch_reads_its_line() {
    let mut n = Island {
        rest_width: 132.,
        ..Default::default()
    };
    n.readout.time = "9:41".into();
    n.readout.temp = "72°".into();
    let tree = notch(&settled(n));
    let line = named(&tree, "Notch, 9:41, 72°");
    assert_eq!(line.open, Some(false));
    assert_eq!(line.what, Some(What::Notch(Control::Expand)));
}
/// What Ask does is on the list where it is on the screen, with a name and a
/// key for all that can be done about it.
#[test]
fn a_reader_hears_the_steps_and_the_answers_of_ask() {
    use island::steps::{Answer, Ask, At, End, Key, Step};
    let now = Instant::now;
    let step = |says: &str, mark| Step {
        says: says.into(),
        mark,
        ..Default::default()
    };
    let first = |t: &Tree| {
        let e = t.items.iter().find(|e| e.reachable()).unwrap();
        e.name.clone()
    };
    let mut n = Island {
        rest_width: 132.,
        ..Default::default()
    };
    n.steps.step(step("Opened Apple Music", At::Seen));
    n.steps.step(step("Added it to Road Trip", At::Unseen));
    n.steps.step(step("Turning it down", At::Doing));
    let mut n = settled(n);
    let tree = notch(&n);
    let line = named(&tree, "Notch, Turning it down");
    assert_eq!(line.what, Some(What::Notch(Control::Steps)));
    assert_eq!(line.open, Some(false));
    assert_eq!(first(&tree), "Stop");
    n.state = State::Steps;
    let mut n = settled(n);
    let tree = notch(&n);
    named(&tree, "Turning it down");
    named(&tree, "Opened Apple Music");
    named(&tree, "Added it to Road Trip, Not confirmed");
    assert_eq!(named(&tree, "Close steps").open, Some(true));

    let may = Ask::May {
        no: "Keep it".into(),
        yes: "Delete".into(),
    };
    n.steps.ask("Delete it?".into(), None, may, now(), 30.);
    let mut n = settled(n);
    let tree = notch(&n);
    named(&tree, "Delete it?");
    assert_eq!(first(&tree), "Keep it", "the safe answer comes first");
    assert_eq!(named(&tree, "Keep it").keys, "Esc");
    named(&tree, "Delete");
    named(&tree, "Stop");

    let answers = ["Teams", "Teams (work)"].map(|name| Answer {
        name: name.into(),
        face: None,
    });
    n.steps.ask(
        "Which Teams?".into(),
        None,
        Ask::Which(answers.into()),
        now(),
        30.,
    );
    let mut n = settled(n);
    let tree = notch(&n);
    let second = named(&tree, "Teams (work)");
    assert_eq!((second.keys.as_str(), second.place), ("2", Some((2, 2))));
    named(&tree, "None of these");

    n.state = State::Rest;
    n.steps.end(
        End {
            says: "Discord closed".into(),
            mark: At::Seen,
            key: Some(Key::Undo),
            ..Default::default()
        },
        now(),
        10.,
    );
    let mut n = settled(n);
    let tree = notch(&n);
    assert_eq!(first(&tree), "Undo");
    assert!(tree.items.iter().any(|e| e.name.contains("Discord closed")));
    n.steps.end(
        End {
            says: "Discord is still open".into(),
            mark: At::Failed,
            key: Some(Key::Offer("Show it".into())),
            ..Default::default()
        },
        now(),
        0.,
    );
    named(&notch(&settled(n)), "Show it");
}
/// Files that are being changed have a sign to press, and a question of theirs
/// can wait: that is what its last button says.
#[test]
fn a_reader_hears_of_the_jobs_with_files() {
    use island::steps::{Answer, Ask, Step};
    let mut n = Island {
        rest_width: 132.,
        ..Default::default()
    };
    n.errand = Some(island::Errand::Files(Some(45)));
    let mut n = settled(n);
    let sign = named(&notch(&n), "Changing files, 45%").what;
    assert_eq!(sign, Some(What::Notch(Control::Jobs)));
    n.errand = Some(island::Errand::FilesAsk);
    let mut n = settled(n);
    named(&notch(&n), "Files need a decision");
    n.steps.pass_on(true);
    let job = |says: &str, far: &str| Step {
        says: says.into(),
        far: far.into(),
        ..Default::default()
    };
    let beside = vec![job("Deleting 3 items", "80%")];
    n.steps.job(job("Copying 9 items", "45%"), beside);
    n.state = State::Steps;
    let mut n = settled(n);
    let tree = notch(&n);
    named(&tree, "Copying 9 items. 45%");
    named(&tree, "Deleting 3 items, 80%");
    assert_eq!(named(&tree, "Stop").keys, "", "Esc only puts it away");
    let answers = ["Keep both", "Skip"].map(|name| Answer {
        name: name.into(),
        face: None,
    });
    let ask = Ask::Which(answers.into());
    n.steps.pass_on(true);
    n.steps
        .ask("“a” is there".into(), None, ask, Instant::now(), 0.);
    named(&notch(&settled(n)), "Later");
}
/// What is under way is read with the line, also where only a sign shows it.
#[test]
fn the_resting_notch_reads_what_is_under_way() {
    let mut n = Island {
        rest_width: 132.,
        recording: true,
        ..Default::default()
    };
    n.readout.countdown = Some(island::Countdown {
        id: 7,
        seconds: 90,
        total: 300,
    });
    n.errand = Some(island::Errand::Update(62));
    let tree = notch(&settled(n));
    let stop = named(&tree, "Stop timer");
    assert_eq!(stop.what, Some(What::Notch(Control::StopTimer(7))));
    let open = |e: &&Element| e.what == Some(What::Notch(Control::Expand));
    let line = &tree.items.iter().find(open).unwrap().name;
    for said in ["Recording the screen", "left", "Update 62% downloaded"] {
        assert!(line.contains(said), "{line}")
    }
}

fn found(layout: SearchLayout) -> Launcher {
    let mut bar = Launcher::new(true);
    bar.prefs.search_layout = layout;
    bar.install(Inventory {
        apps: (0..14)
            .map(|i| Application {
                id: format!("app-{i}"),
                name: format!("Studio {i}"),
                target: "C:/Apps/Studio.exe".into(),
                windows: vec![(1, 1)],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    bar.set("studio");
    while bar.update(1. / 60., true) {}
    bar
}
fn searched(bar: &Launcher, in_results: bool) -> Tree {
    let f = frame(bar.width() + 40., bar.height() + 40.);
    let tree = search_list(bar, f, in_results);
    let hit = |x: f32, y: f32| bar.hit(x, y).map(What::Search);
    let pointer = |w: What| matches!(w, What::Search(launcher::Hit::Divider));
    agrees(&tree, f, 20., hit, pointer);
    tree
}
#[test]
fn search_lists_its_field_its_results_and_its_menu() {
    for layout in [SearchLayout::Classic, SearchLayout::Streamlined] {
        for preview in [false, true] {
            let mut bar = found(layout);
            bar.preview = preview;
            while bar.update(1. / 60., true) {}
            let tree = searched(&bar, false);
            let field = tree.focused().expect("the field has the keyboard");
            assert_eq!(field.part, Part::Edit);
            assert_eq!(field.value.as_deref(), Some("studio"));
            named(&tree, &format!("{} results", bar.found()));
            let all = bar.search.hits.len() as i32;
            let first = named(&tree, "Studio 0");
            assert_eq!(first.part, Part::ListItem);
            assert!(first.place.is_some_and(|p| p.1 == all));
            // Moving down the results moves the keyboard with it.
            bar.select(2);
            let tree = searched(&bar, true);
            let row = tree.focused().expect("a result has the keyboard");
            assert_eq!((row.chosen, row.place), (Some(true), Some((3, all))));
        }
        let mut bar = found(layout);
        bar.show_menu(None);
        while bar.update(1. / 60., true) {}
        let tree = searched(&bar, false);
        assert!(count(&tree, Part::MenuItem) > 1);
        assert_eq!(tree.focused().map(|e| e.part), Some(Part::MenuItem));
        // A sum shows its answer in place of results.
        let mut bar = found(layout);
        bar.set("12*12");
        while bar.update(1. / 60., true) {}
        searched(&bar, false);
        // Nothing typed yet, and nothing found.
        for text in ["", "zzzqqq"] {
            let mut bar = found(layout);
            bar.set(text);
            while bar.update(1. / 60., true) {}
            searched(&bar, false);
        }
    }
}
/// A file that is looked at stands in the place of the results.
#[test]
fn search_lists_the_file_that_is_looked_at() {
    let (r, _) = render::headless(8, 8).unwrap();
    for layout in [SearchLayout::Classic, SearchLayout::Streamlined] {
        let mut bar = found(layout);
        bar.set("zzzqqq");
        let info = search::FileInfo {
            bytes: 8,
            modified_ms: None,
        };
        let (s, path) = (&mut bar.search, r"C:\one\zzzqqq.txt");
        s.add_file_with_info(s.generation, "zzzqqq.txt", path, "", Some(info));
        // The web is offered beside it.
        let is = |h: &search::Hit| s.entry(h.id).unwrap().file_info.is_some();
        let file = s.hits.iter().position(is);
        bar.select(file.unwrap());
        bar.looks = true;
        assert!(bar.look(0., true));
        let mut t = 0.;
        let mut rest = |bar: &mut Launcher| loop {
            t += 0.1;
            if !bar.step_look(0.1, t, &r, 1.5, true) {
                break;
            }
        };
        rest(&mut bar);
        let tree = searched(&bar, true);
        let file = tree.focused().expect("the file has the keyboard");
        assert_eq!(
            (file.name.as_str(), file.chosen),
            ("zzzqqq.txt", Some(true))
        );
        assert_eq!(file.part, Part::ListItem);
        assert_eq!(named(&tree, "Close preview").keys, "Space");
        bar.look_away();
        rest(&mut bar);
        let tree = searched(&bar, true);
        assert_eq!(tree.focused().map(|e| e.part), Some(Part::ListItem));
        assert!(tree.items.iter().all(|e| e.name != "Close preview"))
    }
}
#[test]
fn a_menu_reads_its_shortcuts_and_its_place() {
    let mut m = menu::Menu::new(menu::generic_items(true), None, 0);
    m.selected = 1;
    while m.update(1. / 60., true) {}
    let f = frame(320., m.height() + 20.);
    let tree = menu_list(&m, f);
    let hit = |x: f32, y: f32| m.hit(x, y).map(What::Menu);
    agrees(&tree, f, 0., hit, never);
    let at = tree.focused().expect("a row has the keyboard");
    assert_eq!(at.name, "Copy Name");
    assert_eq!((at.keys.as_str(), at.place), ("Ctrl C", Some((2, 3))));
}
/// Every button of every widget is listed where a click finds it, under the
/// words it shows.
#[test]
fn every_widget_is_read_and_pressed() {
    let set = widgets::tests::Set::new(InterfaceStyle::Sable);
    let s = set.sources();
    let pad = widgets::desk::PAD;
    for (kind, size, face) in widgets::tests::all() {
        let w = widgets::Widget::new(kind, size, Some(face), &s);
        let f = frame(w.at.w + 2. * pad, w.at.h + 2. * pad);
        let tree = widget_list(&w, (pad, pad), f);
        let hit = |x, y| w.hit(x, y).map(What::Widget);
        let aside = |what| !matches!(what, What::Widget(a) if a.presses());
        agrees(&tree, f, pad, hit, aside);
        assert_eq!(tree.items[0].name, kind.label());
        assert_eq!(tree.items[1].name, w.value());
        let mut names = HashSet::new();
        for e in &tree.items[2..] {
            assert!(names.insert(&e.name), "{kind:?} says {} twice", e.name)
        }
    }
    // Agents and notes are told apart by what they are about.
    let list = |kind| {
        let w = widgets::Widget::new(kind, WidgetSize::Large, Some(0), &s);
        let f = frame(w.at.w + 2. * pad, w.at.h + 2. * pad);
        let tree = widget_list(&w, (pad, pad), f);
        tree.items.into_iter().map(|e| e.name).collect::<Vec<_>>()
    };
    let agents = list(WidgetKind::Agents);
    assert!(
        agents.iter().any(|n| n.ends_with(", Waiting for you")),
        "{agents:?}"
    );
    let notes = list(WidgetKind::Notes);
    assert!(notes.iter().any(|n| n == "Send the invoice"), "{notes:?}");
}
#[test]
fn a_card_and_the_previews_are_read() {
    let prefs = Preferences::default();
    let blank = widgets::Blank::default();
    let drives = items::System {
        drives: vec![files::Space {
            root: "C:\\".into(),
            free: 105 << 30,
            total: 931 << 30,
        }],
        ..Default::default()
    };
    let now = widgets::Sources {
        drives: Some(&drives),
        ..blank.sources(&prefs, widgets::when::now())
    };
    let card = menu::Card::of(WidgetKind::Storage, &now, (0, 0));
    let tree = widget_list(&card.widget, (0., 0.), frame(320., card.height()));
    sound(&tree);
    let read: Vec<_> = tree.items.iter().map(|e| e.name.as_str()).collect();
    assert!(read[0].starts_with("Storage"), "{read:?}");
    assert!(read.iter().any(|w| w.contains("105")), "{read:?}");

    let tiles = ["Draft", "Notes"]
        .iter()
        .enumerate()
        .map(|(i, t)| window_preview::Tile::sample(t, (1600, 900), i == 1))
        .collect();
    let mut card =
        window_preview::Card::new("Editor".into(), None, tiles, (240., 184., 148.), 1200.);
    card.hover = Some(window_preview::Spot::Tile(1));
    let f = frame(card.layout.w, card.layout.h);
    let tree = preview_list(&card, f);
    let hit = |x: f32, y: f32| card.hit(x, y).map(What::Preview);
    agrees(&tree, f, 0., hit, never);
    assert_eq!(tree.focused().map(|e| e.name.as_str()), Some("Notes"));
    assert_eq!(named(&tree, "Notes").help, "Minimized");
    named(&tree, "Close Draft");
}
/// The card over a folder, with its files, with none, and with one of them
/// that is looked at.
#[test]
fn a_folder_of_the_dock_lists_its_files() {
    use ::files::glance::{Glance, Spot};
    use platform_win::listing::{Latest, Newest};
    let file = |name: &str| Newest {
        name: name.into(),
        time: 0,
        size: 2_400_000,
        flags: 0,
    };
    let path = std::path::PathBuf::from(r"C:\one\Downloads");
    let room = (1200., 900.);
    let mut card = Glance::new(path, "Downloads".into(), Default::default(), room);
    let list = |card: &Glance| {
        let (w, h) = card.size();
        let f = frame(w, h);
        let tree = folder_list(card, f);
        let what = |spot| What::Preview(window_preview::Spot::Folder(spot));
        agrees(&tree, f, 0., |x, y| card.hit(x, y).map(what), never);
        tree
    };
    named(&list(&card), "No answer yet");
    card.read(&Ok(Latest {
        folders: 1,
        files: 2,
        newest: vec![file("report.pdf"), file("notes.txt")],
        at: None,
    }));
    card.over = Some(Spot::File(1));
    let tree = list(&card);
    assert_eq!(tree.focused().map(|e| e.name.as_str()), Some("notes.txt"));
    assert_eq!(named(&tree, "report.pdf").place, Some((1, 2)));
    named(&tree, "Preview report.pdf");
    named(&tree, "Open Downloads");
    card.look(1, 0.);
    card.over = Some(Spot::Body);
    let tree = list(&card);
    assert_eq!(tree.focused().map(|e| e.place), Some(Some((2, 2))));
    named(&tree, "Back");
    named(&tree, "Open");
}
#[test]
fn a_capture_lists_its_tools_where_they_are() {
    use capture::{
        frame::{Monitor, Rect},
        overlay::{Intent, Scene},
    };
    let rect = Rect {
        l: -1920,
        t: 0,
        r: 0,
        b: 1080,
    };
    let screen = Monitor {
        rect,
        work: rect,
        scale: 1.,
        hmon: 0,
    };
    let window = RECT {
        left: rect.l,
        top: rect.t,
        right: rect.r,
        bottom: rect.b,
    };
    let mut scene = Scene::new(vec![screen], vec![], Intent::Capture, -900, 500);
    let before = capture_list(scene.bar().as_ref(), None, window);
    sound(&before);
    assert_eq!(count(&before, Part::Button), 0);
    scene.down(-900, 500);
    scene.up(-900, 500);
    let bar = scene.bar().expect("a chosen display offers its tools");
    let act = bar.buttons[1].0;
    let tree = capture_list(Some(&bar), Some(act), window);
    sound(&tree);
    assert_eq!(count(&tree, Part::Button), bar.buttons.len());
    // How large it is, and the keys that change that, before the tools.
    assert_eq!(tree.items[1].name, "Region, 1920 by 1080");
    assert!(tree.items[1].help.contains("Shift and arrows"));
    assert_eq!(
        tree.focused().map(|e| e.what),
        Some(Some(What::Capture(act)))
    );
    for (act, r) in &bar.buttons {
        let (x, y) = r.center();
        let e = &tree.items[tree.at(x, y).expect("a tool")];
        assert_eq!(e.what, Some(What::Capture(*act)))
    }
}

// ---- The keys over a list ----

fn go(tree: &Tree, from: &str, way: Way) -> String {
    let at = tree.items.iter().position(|e| e.name == from).unwrap();
    let to = step(tree, at, way).unwrap_or(at);
    tree.items[to].name.clone()
}
#[test]
fn arrows_walk_a_row_and_tab_walks_the_groups() {
    let d = dock_with(&Preferences {
        show_clock: true,
        show_weather: false,
        dock_suite: DockSuiteIcons::all(true),
        ..Default::default()
    });
    let around = Around {
        clock: "9:41".into(),
        ..Default::default()
    };
    let tree = dock_list(&d, frame(dock::WIDTH, dock::HEIGHT), &around);
    // A separator is stepped over, and the row is one row for the arrows.
    let mut names = vec!["Dictate".to_string()];
    loop {
        let next = go(&tree, names.last().unwrap(), Way::Right);
        if &next == names.last().unwrap() {
            break;
        }
        names.push(next)
    }
    let mut want: Vec<_> = tree.items.iter().filter(|e| e.reachable()).collect();
    want.sort_by_key(|e| e.bounds.left);
    let from = want.iter().position(|e| e.name == "Dictate").unwrap();
    let want: Vec<_> = want[from..].iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, want);
    assert_eq!(go(&tree, "Mail", Way::First), "Editor, 1 window open");
    assert_eq!(go(&tree, "Mail", Way::Last), "Volume");
    // Tab goes from group to group and comes round again.
    let mut at = "Dictate".to_string();
    let mut round = HashSet::new();
    for _ in 0..3 {
        at = go(&tree, &at, Way::Next);
        round.insert(at.clone());
    }
    assert_eq!((at.as_str(), round.len()), ("Dictate", 3));
    assert_eq!(
        go(&tree, "Dictate", Way::Back),
        go(&tree, &go(&tree, "Dictate", Way::Next), Way::Next)
    );
}
#[test]
fn every_control_of_the_notch_can_be_reached() {
    let mut played = hub(0);
    track(&mut played);
    played.alternate_hub = true;
    for n in (0..5).map(hub).chain([played]) {
        let tab = n.tab;
        let tree = notch(&settled(n));
        let start = (1..tree.items.len())
            .find(|i| tree.items[*i].reachable())
            .unwrap();
        let mut met = HashSet::from([start]);
        let mut open = vec![start];
        while let Some(at) = open.pop() {
            for way in [
                Way::Left,
                Way::Right,
                Way::Up,
                Way::Down,
                Way::First,
                Way::Last,
                Way::Next,
                Way::Back,
            ] {
                if let Some(to) = step(&tree, at, way).filter(|to| met.insert(*to)) {
                    open.push(to)
                }
            }
        }
        for (i, e) in tree.items.iter().enumerate() {
            assert!(!e.reachable() || met.contains(&i), "tab {tab}: {}", e.name)
        }
    }
}

// ---- The shell, away from every display ----

struct Shell {
    app: App,
    _com: Com,
}
struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        LISTENING.set(None);
        unsafe { CoUninitialize() }
    }
}
/// A shell laid out on a display that no monitor shows.
fn shell(listening: Option<bool>) -> Shell {
    LISTENING.set(listening);
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    let _com = Com;
    let mut app = App::create(false).unwrap();
    let screen = RECT {
        left: -31000,
        top: -31000,
        right: -29080,
        bottom: -29920,
    };
    app.displays = Some(vec![screens::Display {
        key: Default::default(),
        name: "Nowhere".into(),
        screen,
        work: screen,
        scale: 1.,
        primary: true,
    }]);
    app.bar.prefs.side_notch = true;
    app.bar.prefs.dock_suite = DockSuiteIcons::all(true);
    app.reduce = true;
    app.layout().unwrap();
    app.dock_mut().set_apps(tiles());
    app.dock_mut().update(1., true);
    // The Side Notch comes with its first frame, and no frame is drawn here.
    app.side_notch.away = false;
    app.side.shown = true;
    Shell { app, _com }
}
impl Shell {
    /// Let what opens finish opening, with nothing drawn.
    fn settle(&mut self) {
        for _ in 0..240 {
            self.app.island_mut().update(1. / 60., true);
            self.app.side_notch.update(1. / 60., true);
        }
        self.app.keys_settle()
    }
    fn press(&mut self, key: VIRTUAL_KEY) {
        self.app.keys_key(key, false, false, false).unwrap()
    }
    fn at(&self) -> Option<(Place, What)> {
        self.app.access.keys.as_ref().map(|k| (k.place, k.what))
    }
}
#[test]
fn second_full_search_field_draws_and_refuses_overflow() {
    let mut s = shell(Some(false));
    for chunk in ["x", "a word. "] {
        let full = chunk.repeat(8192 / chunk.len());
        s.app.bar.set("");
        s.app.bar.paste(&full);
        assert_eq!(s.app.bar.query, full);
        s.app.bar.update(1., true);
        s.app.rest(SEARCH).unwrap();
        s.app.rest(SEARCH).unwrap();
        s.app.bar.select_all = true;
        s.app.bar.paste(&"x".repeat(100_000));
        assert_eq!(s.app.bar.query, full);
        assert_eq!(s.app.bar.status, "Too long to paste into Search");
        s.app.bar.status.clear();
        s.app.bar.set(&"x".repeat(8193));
        assert_eq!(s.app.bar.query, full);
        assert!(!s.app.bar.status.is_empty());
        s.app.rest(SEARCH).unwrap();
    }
}

#[test]
fn second_finished_dispatch_survives_a_lost_message() {
    let mut s = shell(Some(false));
    let code = crate::agents::DISPATCHED;
    s.app.agents.dispatch =
        Some(crate::live::Worker::start(code, || Err(std::io::Error::other("Stopped"))).unwrap());
    let end = Instant::now() + Duration::from_secs(3);
    while !unsafe { PeekMessageW(&mut MSG::default(), None, code, code, PM_REMOVE).as_bool() } {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    s.app.collect();
    assert!(s.app.agents.dispatch.is_none());
    assert_eq!(s.app.agents.notice, Some((false, "Stopped".into())));
}

#[test]
fn third_old_launch_failure_does_not_appear_late() {
    let mut s = shell(Some(false));
    s.app.island_mut().state = State::Expanded;
    s.app.launch_notice("Launch failed");
    s.app.island_mut().state = State::Rest;
    s.app.shelf_tick(now() + 10.).unwrap();
    assert!(s.app.island().notice.is_none());
}
#[test]
fn third_finished_prompt_cannot_outlive_its_owner() {
    use platform_win::shell::Prompt;
    let mut s = shell(Some(false));
    s.app.island_mut().state = State::Expanded;
    s.app.windows_prompt(1, Prompt::Administrator as usize);
    s.app.windows_prompt(1, Prompt::Ended as usize);
    s.app.island_mut().state = State::Rest;
    s.app.shelf_tick(now()).unwrap();
    assert!(s.app.island().notice.is_none());
    s.app.windows_prompt(2, Prompt::Security as usize);
    s.app.windows_prompt(3, Prompt::Administrator as usize);
    s.app.windows_prompt(2, Prompt::Ended as usize);
    assert!(s
        .app
        .island()
        .notice
        .as_deref()
        .unwrap()
        .contains("administrator"));
    s.app.windows_prompt(3, Prompt::Ended as usize);
    assert!(s.app.island().notice.is_none());
    s.app.windows_prompt(4, Prompt::Security as usize);
    s.app.windows_prompt(5, Prompt::Administrator as usize);
    s.app.windows_prompt(5, Prompt::Ended as usize);
    assert!(s
        .app
        .island()
        .notice
        .as_deref()
        .unwrap()
        .contains("waiting"));
    s.app.windows_prompt(4, Prompt::Ended as usize);
    assert!(s.app.island().notice.is_none());
}
#[test]
fn third_prompt_temporarily_replaces_only_its_own_progress_line() {
    use platform_win::shell::Prompt;
    let mut s = shell(Some(false));
    let line = |says: &str| voice::acts::Line {
        says: says.into(),
        app: None,
        at: voice::acts::At::Doing,
    };
    s.app.deed_now(line("Checking"));
    s.app.windows_prompt(1, Prompt::Setting as usize);
    assert!(s.app.deed_steps().words().contains("administrator"));
    s.app.windows_prompt(1, Prompt::Ended as usize);
    assert_eq!(s.app.deed_steps().words(), "Checking");
    s.app.windows_prompt(2, Prompt::Setting as usize);
    s.app.deed_now(line("Next step"));
    s.app.windows_prompt(2, Prompt::Ended as usize);
    assert_eq!(s.app.deed_steps().words(), "Next step");
}
#[test]
fn third_prompt_lasts_until_answer_or_timeout() {
    use platform_win::shell::Prompt;
    let mut s = shell(Some(false));
    s.app.windows_prompt(4, Prompt::Security as usize);
    s.app.shelf_tick(now() + 30.).unwrap();
    assert!(s.app.island().notice.is_some());
    s.app.shelf_tick(now() + 60.).unwrap();
    assert!(s.app.island().notice.is_none());
    s.app.island_mut().state = State::Steps;
    s.app.windows_prompt(5, Prompt::Administrator as usize);
    s.app.island_mut().state = State::Rest;
    s.app.shelf_tick(now() + 60.).unwrap();
    assert!(s.app.island().notice.is_none());
}
#[test]
fn second_launch_notice_waits_for_a_resting_notch() {
    let mut s = shell(Some(false));
    for state in [State::Expanded, State::Active, State::Steps] {
        s.app.island_mut().state = state;
        s.app.launch_notice("First");
        s.app.launch_notice("Latest");
        s.app.shelf_tick(0.).unwrap();
        assert!(s.app.island().notice.is_none());
        s.app.island_mut().state = State::Rest;
        s.app.shelf_tick(0.).unwrap();
        assert_eq!(s.app.island().notice.as_deref(), Some("Latest"));
        s.app.end_notice();
        s.app.shelf_tick(0.).unwrap();
        assert!(s.app.island().notice.is_none());
    }
}
#[test]
fn direct_web_search_finishes_at_handoff() {
    let mut s = shell(Some(false));
    for named_command in [false, true] {
        s.app.visible = true;
        s.app.bar.set("ab");
        s.app.bar.web_row = !named_command;
        if named_command {
            s.app.bar.argument = Some("ab".into());
        }
        s.app.search_web(|_, _| false).unwrap();
        assert_eq!(s.app.bar.status, "Browser unavailable");
        assert!(s.app.visible);
        s.app
            .search_web(|url, args| {
                assert!(url.ends_with("?q=%61%62") && args.is_empty());
                true
            })
            .unwrap();
        assert!(!s.app.visible);
        assert_eq!(s.app.island().state, State::Rest);
    }
}
#[test]
fn direct_approval_keeps_the_shell_running() {
    let mut s = shell(Some(false));
    s.app.agents.rows = [AgentSession {
        id: "review".into(),
        state: AgentStatus::Waiting,
        project: "Studio".into(),
        approval_id: Some("request".into()),
        updated_at: platform_win::agents::seconds(),
        pending_prompt: Some("Build the index\nand check the results".into()),
        ..Default::default()
    }]
    .into();
    s.app.sync_agents();
    // The attention sign and the Agents tab lead to the same controls.
    s.app.island_mut().agents.paused = false;
    s.app.island_mut().agents.priority = platform_win::preferences::AgentEarPriority::AlwaysShow;
    s.app.open_default_tab();
    assert_eq!(s.app.island().tab, 3);
    s.settle();
    s.app.bar.prefs.agent_approvals = true;
    let place = Place::Notch(s.app.notch_at);
    s.app
        .keys_on(place, What::Notch(Control::Decision(0, true)))
        .unwrap();
    s.app.bar.writable = true;
    s.press(VK_RETURN);
    s.app.bar.writable = false;
    s.settle();
    let tree = notch(s.app.island());
    assert!(tree.items.iter().any(|e| e.name == "Close"
        && e.what == Some(What::Notch(Control::Review(island::Review::Cancel)))));
    assert!(
        !named(&tree, "Confirm approval").reachable(),
        "Approve is still locked"
    );
    assert!(named(&tree, "Confirm approval")
        .help
        .contains("and check the results"));
    let point = named(&tree, "Confirm approval").point;
    let (window, root) = given(tree);
    let root: IRawElementProviderFragmentRoot = root.cast().unwrap();
    let approve: IRawElementProviderSimple =
        unsafe { root.ElementProviderFromPoint(point.x as f64, point.y as f64) }
            .unwrap()
            .cast()
            .unwrap();
    let enabled = || {
        bool::try_from(&unsafe { approve.GetPropertyValue(UIA_IsEnabledPropertyId) }.unwrap())
            .unwrap()
    };
    assert!(!enabled());
    let invoke: IInvokeProvider = unsafe { approve.GetPatternProvider(UIA_InvokePatternId) }
        .unwrap()
        .cast()
        .unwrap();
    assert_eq!(
        unsafe { invoke.Invoke() }.unwrap_err().code().0 as u32,
        UIA_E_ELEMENTNOTENABLED
    );
    assert_eq!(
        s.at(),
        Some((place, What::Notch(Control::Review(island::Review::Cancel))))
    );
    // A second click landing on the new button cannot consume the review.
    s.app
        .island_click(Control::Review(island::Review::Confirm))
        .unwrap();
    assert!(s.app.island().agents.approval.is_some());
    // A worker wakes the same queue as the live event loop. While the
    // question waits we can drain it, edit Search and tick the other surfaces.
    let ready = crate::native::FILES_READY;
    let task = crate::live::Worker::start(ready, || 7).unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(3);
    while !unsafe { PeekMessageW(&mut MSG::default(), None, ready, ready, PM_REMOVE).as_bool() } {
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
    s.app.receive_files();
    assert_eq!(task.join(), Some(7));
    s.app.bar.set("clock");
    s.app.dock_mut().update(1., true);
    s.settle();
    assert_eq!(s.app.bar.query, "clock");
    assert!(s.app.island().agents.approval.is_some());
    assert!(s
        .app
        .island()
        .agents
        .approval
        .as_ref()
        .unwrap()
        .deadline()
        .is_none());
    s.app.rest(NOTCH).unwrap();
    let at = s.app.notch_at;
    s.app.screens[at].notch_surface_mut().dirty = false;
    let deadline = s
        .app
        .island()
        .agents
        .approval
        .as_ref()
        .unwrap()
        .deadline()
        .unwrap();
    assert!(s.app.agent_timeout(30.) < 30.);
    s.app.review_clock(deadline);
    assert!(s.app.screens[at].notch_surface().dirty);
    let tree = notch(s.app.island());
    assert!(named(&tree, "Confirm approval").reachable());
    assert!(named(&tree, "Deny").reachable());
    known(window.hwnd()).unwrap().give(Arc::new(tree));
    assert!(enabled());
    unsafe { invoke.Invoke() }.unwrap();
    assert_eq!(held(&known(window.hwnd()).unwrap().state).jobs.len(), 1);
    s.press(VK_ESCAPE);
    assert!(s.app.island().agents.approval.is_none());
    assert_eq!(s.app.island().state, State::Expanded);
}
#[test]
fn third_next_keeps_keyboard_focus_until_the_last_page() {
    let mut s = shell(Some(false));
    let row = AgentSession {
        id: "review".into(),
        state: AgentStatus::Waiting,
        project: "Studio".into(),
        approval_id: Some("request".into()),
        updated_at: platform_win::agents::seconds(),
        pending_prompt: Some("One more line.\n".repeat(14)),
        ..Default::default()
    };
    s.app.agents.rows = [row.clone()].into();
    s.app.sync_agents();
    s.app.island_mut().tab = 3;
    s.app.island_state(State::Expanded);
    let card = island::Approval::new(&s.app.renderer, row, 420., 5, Duration::from_millis(500));
    s.app.island_mut().agents.approval = Some(card);
    s.settle();
    let place = Place::Notch(s.app.notch_at);
    let next = What::Notch(Control::Review(island::Review::Next));
    let ready = |s: &mut Shell| {
        s.app.rest(NOTCH).unwrap();
        let deadline = s
            .app
            .island()
            .agents
            .approval
            .as_ref()
            .unwrap()
            .deadline()
            .unwrap();
        s.app.review_clock(deadline);
    };
    ready(&mut s);
    s.app.keys_on(place, next).unwrap();
    s.press(VK_RETURN);
    assert_eq!(s.at(), Some((place, next)));
    assert!(!named(&notch(s.app.island()), "Next").enabled);
    s.press(VK_RETURN);
    assert_eq!(s.at(), Some((place, next)));
    ready(&mut s);
    s.app.keys_key(VK_RETURN, false, false, true).unwrap();
    assert_eq!(s.at(), Some((place, next)));
    assert!(named(&notch(s.app.island()), "Next").enabled);
    s.press(VK_RETURN);
    assert_eq!(
        s.at(),
        Some((place, What::Notch(Control::Review(island::Review::Cancel))))
    );
    assert!(!named(&notch(s.app.island()), "Confirm approval").enabled);
}
#[test]
fn direct_review_on_the_side_tracks_the_exact_request() {
    let mut s = shell(Some(false));
    let row = AgentSession {
        id: "review".into(),
        state: AgentStatus::Waiting,
        project: "Studio".into(),
        approval_id: Some("request".into()),
        updated_at: platform_win::agents::seconds(),
        pending_prompt: Some(format!(
            "{}\nLast line",
            "Review the local draft.\n".repeat(26)
        )),
        ..Default::default()
    };
    s.app.agents.rows = [row.clone()].into();
    s.app.side_notch.items = vec![side::Item {
        tone: side::Tone::Waiting,
        target: side::Target::Agent(0),
        title: "Review".into(),
        asks: true,
        ..Default::default()
    }];
    s.app.open_side_page(SideView::Live);
    s.settle();
    s.app
        .keys_on(Place::Side, What::Side(side::Hit::Decide(0, true)))
        .unwrap();
    s.app.bar.prefs.agent_approvals = true;
    s.app.bar.writable = true;
    s.press(VK_RETURN);
    s.settle();
    let list = |s: &Shell| {
        let n = &s.app.side_notch;
        side_list(n, frame(n.area().0, n.area().1))
    };
    assert!(named(&list(&s), "Next").help.ends_with("Last line"));
    assert_eq!(
        s.at(),
        Some((
            Place::Side,
            What::Side(side::Hit::Review(island::Review::Cancel))
        ))
    );
    let paint = |s: &mut Shell| {
        s.app.paint_side(1.).unwrap();
        s.app
            .side_notch
            .approval
            .as_ref()
            .unwrap()
            .deadline()
            .unwrap()
    };
    let deadline = paint(&mut s);
    assert!(!named(&list(&s), "Next").enabled);
    s.app.review_clock(deadline);
    assert!(named(&list(&s), "Next").enabled);
    let next = What::Side(side::Hit::Review(island::Review::Next));
    s.app.keys_on(Place::Side, next).unwrap();
    for _ in 0..12 {
        s.app.side_wheel(-4. / 120.);
    }
    assert!(!list(&s).items.iter().any(|e| e.name == "Back"));
    s.app.keys_key(VK_NEXT, false, false, true).unwrap();
    assert!(!list(&s).items.iter().any(|e| e.name == "Back"));
    for _ in 0..18 {
        s.app.side_wheel(-4. / 120.);
    }
    named(&list(&s), "Back");
    s.app.keys_settle();
    assert_eq!(s.at(), Some((Place::Side, next)));
    assert!(!named(&list(&s), "Next").enabled);
    for _ in 0..8 {
        if !list(&s).items.iter().any(|e| e.name == "Next") {
            break;
        }
        let deadline = paint(&mut s);
        s.app.review_clock(deadline);
        s.press(VK_NEXT);
    }
    assert!(!named(&list(&s), "Confirm approval").enabled);
    assert!(!named(&list(&s), "Deny").enabled);
    s.app.agents.rows = [AgentSession {
        updated_at: row.updated_at + 1,
        activity: "Checking".into(),
        ..row.clone()
    }]
    .into();
    s.app.sync_agents();
    let deadline = paint(&mut s);
    s.app.side.dirty = false;
    assert!(s.app.agent_timeout(30.) < 30.);
    s.app.review_clock(deadline);
    assert!(s.app.side.dirty);
    assert!(named(&list(&s), "Confirm approval").reachable());
    assert!(named(&list(&s), "Deny").reachable());
    assert_eq!(
        s.at(),
        Some((
            Place::Side,
            What::Side(side::Hit::Review(island::Review::Cancel))
        ))
    );
    s.app.agents.rows = [AgentSession {
        pending_prompt: Some("Changed".into()),
        ..row
    }]
    .into();
    s.app.sync_agents();
    assert!(s.app.side_notch.approval.is_none());
    s.app.review_agent(0, true);
    assert!(s.app.side_notch.approval.is_some());
    s.app.side_press(side::Hit::Tab).unwrap();
    assert!(s.app.side_notch.approval.is_none());
    s.app.bar.writable = false;
}
#[test]
fn recording_and_voice_take_turns_in_the_same_notch() {
    let mut s = shell(Some(false));
    let app = &mut s.app;
    let at = app.notch_at;
    app.voice_start = 11.;
    app.recording_panel(None, None);
    assert!(app.island().recording_controls());
    assert_eq!(app.voice_start, 11.);
    // There is no child on this desktop. Its two buttons must not take
    // either of the voice paths, even when the child has already gone.
    for control in [Control::Close, Control::Accept] {
        app.island_click(control).unwrap();
        assert!(app.island().recording_controls());
    }
    app.island_mut().pressed = Some(Control::Close);
    app.island_mut().recording_saving = true;
    app.voice(avatar::Mood::Listening);
    let start = app.voice_start;
    app.island_mut().elapsed = 2.;
    app.island_mut().live_preview = Some(LivePreview::default());
    assert!(app.island().pressed.is_none());
    assert!(!app.island().recording && !app.island().recording_saving);
    // Starting the recorder during a take, or visiting the Notch by
    // keyboard, must leave the take and its clock alone.
    for key in [None, Some(at)] {
        app.recording_panel(None, key);
        assert_eq!(app.voice_state(), Voice::Listening);
        assert_eq!((app.voice_start, app.island().elapsed), (start, 2.));
        assert!(app.island().live_preview.is_some());
    }
    app.island_mut().pressed = Some(Control::Accept);
    app.clear_active_voice_notch();
    app.recording_panel(None, None);
    assert!(app.island().recording_controls());
    assert!(app.island().pressed.is_none());
    assert_eq!(app.voice_start, start);
    app.island_state(State::Expanded);
    assert!(!app.island().recording_controls());
    app.island_click(Control::Close).unwrap();
    assert_eq!(app.island().state, State::Rest);
}

#[test]
fn recording_controls_stay_for_a_press_and_the_keyboard() {
    let mut s = shell(Some(false));
    let at = s.app.notch_at;
    let rect = s.app.screens[at].rect;
    let top = POINT {
        x: (rect.left + rect.right) / 2,
        y: rect.top,
    };
    s.app.bar.prefs.record_hover = true;
    s.app.screens[at].record_hover = true;
    for full in [false, true, false, true] {
        s.app.screens[at].fullscreen = full;
        assert!(!s.app.screens[at].notch_visible());
    }
    s.app.recording_panel(Some(top), None);
    assert!(s.app.screens[at].notch_visible());
    s.app.island_mut().pressed = Some(Control::Accept);
    s.app.recording_panel(None, None);
    assert!(s.app.island().recording_controls());
    s.app.island_mut().pressed = None;
    s.app.recording_panel(None, None);
    assert_eq!(s.app.island().state, State::Rest);
    assert!(s.app.sync_recording().is_infinite());

    // Enter through the same path as the Reach shortcut, without taking
    // the keyboard or registering a key. Save is reached before Discard.
    s.app.recording_panel(None, Some(at));
    s.settle();
    let tree = notch(s.app.island());
    let place = Place::Notch(at);
    let mut keys = Keys::on_element(place, &tree, named(&tree, "Discard recording"));
    keys.id = 0;
    s.app.access.keys = Some(keys);
    s.app.keys_settle();
    assert_eq!(s.at(), Some((place, What::Notch(Control::Accept))));
    s.app.recording_panel(None, None);
    assert!(s.app.island().recording_controls());
    s.app.keys_leave(false);
    s.app.recording_panel(None, None);
    assert_eq!(s.app.island().state, State::Rest);
    s.app.screens[at].notch_wanted = false;
    s.app.recording_panel(Some(top), None);
    assert!(s.app.listener().is_none());
}

#[test]
fn the_shortcut_goes_round_the_surfaces_and_esc_goes_back() {
    let mut s = shell(Some(false));
    let dock = Place::Dock(s.app.dock_at);
    s.app.reach().unwrap();
    assert_eq!(s.at(), Some((dock, What::Tile(0))));
    assert!(s.app.screens[s.app.dock_at].edges.keyed);
    assert!(s.app.screens[s.app.dock_at].dock_visible());
    s.press(VK_RIGHT);
    assert_eq!(s.at(), Some((dock, What::Tile(1))));
    s.press(VK_HOME);
    assert_eq!(s.at(), Some((dock, What::Tile(0))));

    s.app.reach().unwrap();
    s.settle();
    assert!(!s.app.screens[s.app.dock_at].edges.keyed);
    assert_eq!(s.app.island().state, State::Expanded);
    let tab = s.app.island().tab;
    assert!(matches!(s.at(), Some((Place::Notch(_), What::Notch(Control::Tab(t)))) if t == tab));
    // Going along the tabs shows each.
    s.press(VK_HOME);
    s.press(VK_RIGHT);
    s.settle();
    assert_eq!(s.app.island().tab, 1);

    s.app.reach().unwrap();
    s.settle();
    assert_eq!(s.app.island().state, State::Rest);
    assert!(s.app.side_notch.open);
    assert!(matches!(s.at(), Some((Place::Side, What::Side(_)))));
    s.press(VK_ESCAPE);
    assert!(s.at().is_none() && !s.app.side_notch.open);
    // Nothing of the shell came to the front, here or in a test beside this
    // one. Which other window is there is up to whoever uses the PC.
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut owner)) };
    assert_ne!(owner, std::process::id());
}
#[test]
fn a_menu_opens_at_the_keyboard_and_gives_it_back() {
    let mut s = shell(Some(false));
    s.app.reach().unwrap();
    let at = s.app.access.keys.as_ref().unwrap().at;
    s.press(VK_APPS);
    assert!(s.app.popup.is_some());
    // The menu is up, and the user's own window keeps the keyboard.
    assert_ne!(unsafe { GetForegroundWindow() }, s.app.menu.hwnd());
    let point = s.app.menu_point().unwrap();
    assert!((at.left..at.right).contains(&point.x));
    s.app.dismiss_popup();
    s.app.keys_pass().unwrap();
    assert_eq!(s.at(), Some((Place::Dock(s.app.dock_at), What::Tile(0))));
}
#[test]
fn every_side_view_lists_what_can_be_clicked() {
    let mut s = shell(Some(false));
    s.app.side_notch.items = vec![side::Item {
        tone: side::Tone::Working,
        title: "Write the notes".into(),
        detail: "sable".into(),
        ..Default::default()
    }];
    let check = |n: &side::Side| {
        let f = frame(n.area().0, n.area().1);
        let tree = side_list(n, f);
        let back = |w: What| w == What::Side(side::Hit::Panel);
        let hit = |x: f32, y: f32| n.hit(x, y).map(What::Side);
        agrees(&tree, f, 0., hit, back);
        tree
    };
    s.settle();
    let shut = check(&s.app.side_notch);
    assert_eq!(count(&shut, Part::Button), 1);
    named(&shut, "Side Notch, 1 working");
    s.app.open_side();
    for (i, view) in SideView::ALL.iter().enumerate() {
        s.app.side_press(side::Hit::View(*view)).unwrap();
        s.settle();
        let tree = check(&s.app.side_notch);
        let tab = tree.items.iter().find(|e| e.chosen == Some(true)).unwrap();
        assert_eq!((tab.part, tab.place), (Part::Tab, Some((i as i32 + 1, 4))));
        assert_eq!(named(&tree, "Keep open").on, Some(false));
    }
}
#[test]
fn the_side_notch_is_answered_written_in_and_timed_from_its_list() {
    let mut s = shell(Some(false));
    s.app.side_notch.items = vec![side::Item {
        tone: side::Tone::Waiting,
        title: "Review".into(),
        wants: "May I run the tests?".into(),
        asks: true,
        ..Default::default()
    }];
    let list = |app: &App| {
        let n = &app.side_notch;
        side_list(n, frame(n.area().0, n.area().1))
    };
    s.app.open_side();
    s.app.side_press(side::Hit::View(SideView::Live)).unwrap();
    s.settle();
    let tree = list(&s.app);
    for (name, yes) in [("Deny, Review", false), ("Approve, Review", true)] {
        let what = What::Side(side::Hit::Decide(0, yes));
        assert_eq!(named(&tree, name).what, Some(what));
    }
    // The keyboard goes to the field, and letters are typed there.
    s.app.side_press(side::Hit::View(SideView::Ask)).unwrap();
    s.settle();
    s.app.side_press(side::Hit::Write).unwrap();
    assert!(s.app.side_typing());
    for unit in "Which one 🙂".encode_utf16() {
        s.app.side_char(unit)
    }
    s.press(VK_BACK);
    s.press(VK_HOME);
    s.press(VK_DELETE);
    s.settle();
    let tree = list(&s.app);
    let field = tree.items.iter().find(|e| e.part == Part::Edit).unwrap();
    assert_eq!(field.value.as_deref(), Some("hich one "));
    named(&tree, "Ask");
    // A question that is not taken stays where it was typed.
    s.press(VK_RETURN);
    assert_eq!(s.app.side_notch.typed(), "hich one ");
    s.app.side_write("What is left?");
    assert_eq!(s.app.side_notch.typed(), "What is left?");
    // Esc leaves the field, and the words wait there.
    s.press(VK_ESCAPE);
    assert!(!s.app.side_typing());
    assert_eq!(s.app.side_notch.typed(), "What is left?");

    s.app.open_side();
    s.app.side_press(side::Hit::View(SideView::Tools)).unwrap();
    s.settle();
    named(&list(&s.app), "Start a timer, 5 minutes");
    s.app.side_notch.clock = Some((1, 90_000, 60_000));
    s.app.side_notch.now_ms = 30_000;
    named(&list(&s.app), "Stop the timer, 1:00");
}

// ---- What the ring and a contrast theme are drawn with ----

/// A shell that never starts the compositor. That keeps a queue on this
/// thread, which would outlast the COM of one test and break the next.
fn without_glass() -> Shell {
    let mut s = shell(Some(false));
    s.app.glass_failed = true;
    s
}
/// Pixels of the ring that stand out from one flat colour behind it.
fn standing_out(app: &App, i: usize, hue: u32, ground: u32) -> usize {
    let around = Ring {
        x: 12.,
        y: 12.,
        w: 40.,
        h: 24.,
    };
    let image = app
        .renderer
        .snapshot(64., 48., 1., |c| {
            c.inked(false, || c.fill(0., 0., 64., 48., 0., ground, 1.));
            draw_ring(c, app.palettes[i], hue, around, None)
        })
        .unwrap();
    let rgb = |px: &[u8]| (px[2] as u32) << 16 | (px[1] as u32) << 8 | px[0] as u32;
    let own = rgb(&image.pixels[..4]);
    image
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| platform_win::accent::contrast(rgb(*px), own) >= 3.)
        .count()
}
#[test]
fn the_ring_stands_out_from_anything_behind_it() {
    let mut s = without_glass();
    let greys = (0..=15).map(|i| i * 0x111111);
    let hues = [0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff];
    let grounds: Vec<u32> = greys.chain(hues).collect();
    for &style in InterfaceStyle::ALL {
        for material in [
            Material::PitchObsidian,
            Material::DarkLiquidGlass,
            Material::LightLiquidGlass,
            Material::LiquidGlass,
        ] {
            for turn in 0..6 {
                let prefs = &mut s.app.bar.prefs;
                prefs.interface_style = style;
                prefs.material = material;
                prefs.accent.hue = turn as f32 * 60.;
                s.app.layout().unwrap();
                let hue = s.app.dock().accent;
                for &ground in &grounds {
                    // The box is 46 by 30, so half of its outline is 76.
                    let n = standing_out(&s.app, DOCK, hue, ground);
                    assert!(
                        n >= 76,
                        "{style:?} {material:?} {hue:06x} on {ground:06x}: {n}"
                    )
                }
            }
        }
    }
    for theme in [review::NIGHT, review::DESERT] {
        s.app.theme = Some(theme);
        s.app.layout().unwrap();
        for ground in [theme.window, theme.text, theme.highlight] {
            let n = standing_out(&s.app, DOCK, theme.highlight, ground);
            assert!(n >= 76, "{theme:?} on {ground:06x}: {n}")
        }
    }
    s.app.theme = None;
    s.app.layout().unwrap();
}
#[test]
fn a_contrast_theme_reaches_every_surface_and_leaves_no_trace() {
    let mut s = without_glass();
    s.app.bar.prefs.material = Material::LiquidGlass;
    s.app.layout().unwrap();
    let hues = |app: &App| [app.bar.hue, app.dock().accent, app.island().hue];
    let before = (s.app.palettes, hues(&s.app));
    for theme in [review::NIGHT, review::DESERT] {
        s.app.theme = Some(theme);
        s.app.layout().unwrap();
        for p in s.app.palettes {
            assert!(p.contrast && !p.glass && p.alpha == 1.);
            assert_eq!((p.base, p.light), (theme.window, theme.light()))
        }
        assert_eq!(hues(&s.app), [theme.highlight; 3]);
        assert_eq!(capture::gfx::theme(), Some(theme));
    }
    s.app.theme = None;
    s.app.layout().unwrap();
    assert!((s.app.palettes, hues(&s.app)) == before);
    assert_eq!(capture::gfx::theme(), None);
}

// ---- What it costs with no client ----

#[test]
fn with_no_client_nothing_is_built_kept_or_allocated() {
    let mut s = shell(Some(false));
    s.app.bar.prefs.announce = true;
    let moods = [avatar::Mood::Listening, avatar::Mood::Thinking];
    s.app.island_mut().state = State::Active;
    s.app.access_pass(0.).unwrap();
    let before = CALLS.get();
    for i in 0..200 {
        s.app.island_mut().mood = moods[i % 2];
        s.app.access_pass(i as f64).unwrap();
        s.app.announce("Saved to the Shelf", false);
        s.app.trim_access();
    }
    assert_eq!(CALLS.get(), before, "a wake with no client allocates");
    assert_eq!(s.app.access.built, 0);
    assert_eq!(s.app.access.look_at, None);
    assert!(known(s.app.search.hwnd()).is_none());
    // The shortcut itself builds a list, and keeps none.
    s.app.reach().unwrap();
    assert_eq!(s.app.access.built, 0, "a list was made for a client");
    let dock = s.app.screens[s.app.dock_at].dock_surface().hwnd();
    assert!(known(dock).is_none());
}

// ---- What a client is given ----

/// A window of this thread that is never shown, with a list handed over.
/// On the window's own thread an element answers from that list at once.
fn given(tree: Tree) -> (Surface, IRawElementProviderFragment) {
    let window = Surface::new(false).unwrap();
    let win = record(window.hwnd());
    win.give(Arc::new(tree));
    let root = provider::root(win).cast().unwrap();
    (window, root)
}
fn word(e: &IRawElementProviderFragment, property: UIA_PROPERTY_ID) -> String {
    let e: IRawElementProviderSimple = e.cast().unwrap();
    unsafe { e.GetPropertyValue(property) }.unwrap().to_string()
}
fn beside(
    e: &IRawElementProviderFragment,
    way: NavigateDirection,
) -> Option<IRawElementProviderFragment> {
    unsafe { e.Navigate(way) }.ok()
}
/// Every element, in the order a client walks them.
fn walk(e: &IRawElementProviderFragment, into: &mut Vec<String>) {
    into.push(word(e, UIA_NamePropertyId));
    let mut child = beside(e, NavigateDirection_FirstChild);
    while let Some(c) = child {
        // Each knows what holds it.
        let up = beside(&c, NavigateDirection_Parent).unwrap();
        assert_eq!(word(&up, UIA_NamePropertyId), word(e, UIA_NamePropertyId));
        walk(&c, into);
        child = beside(&c, NavigateDirection_NextSibling)
    }
}
#[test]
fn a_client_walks_the_whole_list_both_ways() {
    let tree = notch(&settled(hub(2)));
    let mut names: Vec<_> = tree.items.iter().map(|e| e.name.clone()).collect();
    let (_window, root) = given(tree);
    let mut seen = Vec::new();
    walk(&root, &mut seen);
    assert_eq!(seen.len(), names.len());
    seen.sort();
    names.sort();
    assert_eq!(seen, names);
    let count = |first, next| {
        let mut n = 0;
        let mut at = beside(&root, first);
        while let Some(e) = at {
            n += 1;
            at = beside(&e, next)
        }
        n
    };
    assert_eq!(
        count(NavigateDirection_FirstChild, NavigateDirection_NextSibling),
        count(
            NavigateDirection_LastChild,
            NavigateDirection_PreviousSibling
        )
    );
    assert!(beside(&root, NavigateDirection_Parent).is_none());
}
#[test]
fn an_element_answers_for_what_can_be_done_to_it() {
    let tree = notch(&settled(hub(2)));
    let level = named(&tree, "Volume").clone();
    let switch = named(&tree, "Bluetooth").clone();
    let tab = tree
        .items
        .iter()
        .find(|e| e.chosen == Some(true))
        .unwrap()
        .clone();
    let (window, root) = given(tree);
    let root: IRawElementProviderFragmentRoot = root.cast().unwrap();
    let at = |e: &Element| -> IRawElementProviderSimple {
        let (x, y) = (e.point.x as f64, e.point.y as f64);
        let found = unsafe { root.ElementProviderFromPoint(x, y) }.unwrap();
        assert_eq!(word(&found, UIA_NamePropertyId), e.name);
        found.cast().unwrap()
    };
    let has = |e: &IRawElementProviderSimple, p| unsafe { e.GetPatternProvider(p) }.is_ok();
    unsafe {
        let e = at(&level);
        assert!(!has(&e, UIA_InvokePatternId) && !has(&e, UIA_TogglePatternId));
        let range: IRangeValueProvider = e
            .GetPatternProvider(UIA_RangeValuePatternId)
            .unwrap()
            .cast()
            .unwrap();
        assert_eq!(
            (range.Value().unwrap(), range.Maximum().unwrap()),
            (42., 100.)
        );
        assert!(!range.IsReadOnly().unwrap().as_bool());
        assert!(range.SetValue(140.).is_err() && range.SetValue(f64::NAN).is_err());
        range.SetValue(55.).unwrap();

        let e = at(&switch);
        assert!(!has(&e, UIA_InvokePatternId) && !has(&e, UIA_RangeValuePatternId));
        let toggle: IToggleProvider = e
            .GetPatternProvider(UIA_TogglePatternId)
            .unwrap()
            .cast()
            .unwrap();
        assert_eq!(toggle.ToggleState().unwrap(), ToggleState_Off);

        let e = at(&tab);
        let item: ISelectionItemProvider = e
            .GetPatternProvider(UIA_SelectionItemPatternId)
            .unwrap()
            .cast()
            .unwrap();
        assert!(item.IsSelected().unwrap().as_bool());
        let holder = item.SelectionContainer().unwrap();
        let holder: ISelectionProvider = holder
            .GetPatternProvider(UIA_SelectionPatternId)
            .unwrap()
            .cast()
            .unwrap();
        // The set names the chosen one.
        let list = holder.GetSelection().unwrap();
        assert_eq!(SafeArrayGetUBound(list, 1).unwrap(), 0);
        let mut raw = std::ptr::null_mut::<std::ffi::c_void>();
        SafeArrayGetElement(list, &0, (&raw mut raw).cast()).unwrap();
        let chosen = IUnknown::from_raw(raw);
        let chosen: IRawElementProviderFragment = chosen.cast().unwrap();
        assert_eq!(word(&chosen, UIA_NamePropertyId), tab.name);
        SafeArrayDestroy(list).unwrap();
    }
    // What was asked for waits for the window's thread.
    let win = known(window.hwnd()).unwrap();
    assert_eq!(held(&win.state).jobs, [(level.id, Verb::Level(55.))]);
}
#[test]
fn the_keyboard_is_where_the_list_says() {
    let bar = found(SearchLayout::Streamlined);
    let tree = search_list(&bar, frame(bar.width() + 40., bar.height() + 40.), false);
    let (_window, root) = given(tree);
    let root: IRawElementProviderFragmentRoot = root.cast().unwrap();
    let field = unsafe { root.GetFocus() }.unwrap();
    assert_eq!(word(&field, UIA_NamePropertyId), "Search");
    let field: IRawElementProviderSimple = field.cast().unwrap();
    unsafe {
        let value: IValueProvider = field
            .GetPatternProvider(UIA_ValuePatternId)
            .unwrap()
            .cast()
            .unwrap();
        assert_eq!(value.Value().unwrap(), BSTR::from("studio"));
        let focus = field
            .GetPropertyValue(UIA_HasKeyboardFocusPropertyId)
            .unwrap();
        assert!(bool::try_from(&focus).unwrap());
    }
}
#[test]
fn what_outlives_its_window_says_so() {
    let tree = notch(&settled(hub(0)));
    let (window, root) = given(tree);
    let child = beside(&root, NavigateDirection_FirstChild).unwrap();
    let raw = window.hwnd();
    drop(window);
    assert!(known(raw).is_none());
    for e in [&root, &child] {
        let gone = windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32);
        unsafe {
            assert_eq!(e.BoundingRectangle().unwrap_err().code(), gone);
            assert_eq!(
                e.Navigate(NavigateDirection_NextSibling)
                    .unwrap_err()
                    .code(),
                gone
            );
            let simple: IRawElementProviderSimple = e.cast().unwrap();
            assert_eq!(
                simple
                    .GetPropertyValue(UIA_NamePropertyId)
                    .unwrap_err()
                    .code(),
                gone
            );
            assert!(simple.GetPatternProvider(UIA_InvokePatternId).is_err());
        }
    }
}
#[test]
fn an_element_that_has_gone_says_so() {
    let (window, root) = given(notch(&settled(hub(1))));
    let find = |name: &str| {
        let mut open = vec![root.clone()];
        while let Some(e) = open.pop() {
            if word(&e, UIA_NamePropertyId).starts_with(name) {
                return Some(e);
            }
            let mut child = beside(&e, NavigateDirection_FirstChild);
            while let Some(c) = child {
                child = beside(&c, NavigateDirection_NextSibling);
                open.push(c)
            }
        }
        None
    };
    let item = find("Poster 1").unwrap();
    let mut n = hub(1);
    n.shelf.remove(0);
    known(window.hwnd())
        .unwrap()
        .give(Arc::new(notch(&settled(n))));
    assert!(find("Poster 1").is_none());
    let error = unsafe { item.BoundingRectangle() }.unwrap_err();
    assert_eq!(error.code().0 as u32, UIA_E_ELEMENTNOTAVAILABLE)
}
/// A menu of Windows' own can hold the shell's loop. A client is then kept a
/// bounded time, and told what was last known.
#[test]
fn a_held_shell_does_not_hold_its_client() {
    let (window, _root) = given(notch(&settled(hub(0))));
    let win = known(window.hwnd()).unwrap();
    held(&win.state).built = None;
    let client = std::thread::spawn(move || {
        let time = |win: &Win| {
            let from = Instant::now();
            let items = win.tree().unwrap().items.len();
            (from.elapsed(), items)
        };
        [time(&win), time(&win), time(&win)]
    });
    // This thread answers nothing.
    let [first, next, last] = client.join().unwrap();
    assert!(first.0 >= PATIENCE && first.0 < PATIENCE * 2, "{first:?}");
    assert!(next.0 < PATIENCE / 2 && last.0 < PATIENCE / 2);
    assert!(first.1 > 1 && first.1 == last.1)
}

/// UI Automation itself, as Narrator uses it, on a shell of its own that no
/// display shows. Run it by hand:
/// `cargo test -p sable a_real_client -- --ignored`
#[test]
#[ignore = "needs a desktop session"]
fn a_real_client_reads_and_presses() {
    use std::sync::mpsc;
    let mut s = shell(None);
    s.app.island_state(State::Expanded);
    s.settle();
    let notch = s.app.screens[s.app.notch_at].notch_surface().hwnd().0 as isize;
    let (say, heard) = mpsc::channel::<&'static str>();
    let (go, wait) = mpsc::channel::<()>();
    let client = std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let root = uia.ElementFromHandle(HWND(notch as _)).unwrap();
        assert_eq!(root.CurrentName().unwrap(), BSTR::from("Notch"));
        let find = |name: &str| {
            let is = uia
                .CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(name))
                .unwrap();
            root.FindFirst(TreeScope_Descendants, &is)
        };
        let all = uia.CreateTrueCondition().unwrap();
        let all = root.FindAll(TreeScope_Descendants, &all).unwrap();
        assert!(all.Length().unwrap() > 6);
        // Press another tab, and see it chosen.
        let name = island::Island::tab_name(1);
        let tab = find(name).unwrap();
        assert_eq!(tab.CurrentControlType().unwrap(), UIA_TabItemControlTypeId);
        let item: IUIAutomationSelectionItemPattern =
            tab.GetCurrentPatternAs(UIA_SelectionItemPatternId).unwrap();
        assert!(!item.CurrentIsSelected().unwrap().as_bool());
        item.Select().unwrap();
        let from = Instant::now();
        while !item.CurrentIsSelected().unwrap().as_bool() {
            assert!(
                from.elapsed() < Wait::from_secs(3),
                "the tab was not chosen"
            );
            std::thread::sleep(Wait::from_millis(20))
        }
        let b = tab.CurrentBoundingRectangle().unwrap();
        assert!(b.right > b.left && b.left < -29000);
        // The way out is an ordinary button.
        let close = find("Close").unwrap();
        let press: IUIAutomationInvokePattern =
            close.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
        press.Invoke().unwrap();
        say.send("pressed").unwrap();
        wait.recv().unwrap();
        // The window has been destroyed. What is still held of it says so.
        assert!(tab.CurrentName().is_err());
        assert!(item.Select().is_err());
        CoUninitialize();
    });
    let from = Instant::now();
    let mut shut = false;
    while !shut || heard.try_recv().is_err() {
        assert!(
            from.elapsed() < Wait::from_secs(20),
            "the client got no answer"
        );
        assert!(!client.is_finished(), "the client failed");
        pump(&mut s.app);
        s.app.island_mut().update(1. / 60., true);
        shut = s.app.island().state != State::Expanded;
        std::thread::sleep(Wait::from_millis(5))
    }
    assert_eq!(s.app.island().tab, 1);
    drop(s);
    go.send(()).unwrap();
    client.join().unwrap();
}
/// The part of the shell's loop that a client needs.
fn pump(app: &mut App) {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == ASK {
                app.answer_access(msg.hwnd).unwrap()
            } else {
                DispatchMessageW(&msg);
            }
        }
    }
}
