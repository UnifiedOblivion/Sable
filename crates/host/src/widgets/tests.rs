//! A desktop's worth of data to draw with, and what must hold for every
//! kind, face, size and style.
use super::focus::Stage;
use super::*;

/// Everything `Sources` borrows, owned.
pub struct Set {
    pub prefs: Preferences,
    pub now: SYSTEMTIME,
    pub ms: u64,
    pub weather: Option<WeatherReading>,
    pub fetching: bool,
    pub entries: Vec<Entry>,
    pub focus: Focus,
    pub player: Player,
    pub vitals: system::History,
    pub power: Option<vitals::Power>,
    pub drives: Option<System>,
    pub agents: Option<Vec<AgentSession>>,
}
pub fn plan(size: WidgetSize, face: usize) -> Plan {
    let (w, h) = extent(size);
    Plan {
        size,
        face,
        w,
        h,
        r: SHEET,
        matrix: false,
    }
}
/// A cover with a colour of its own.
pub fn cover() -> std::sync::Arc<Image> {
    const SIDE: usize = 96;
    let mut pixels = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (u, v) = (x as f32 / SIDE as f32, y as f32 / SIDE as f32);
            let sun = 1. - ((u - 0.62).hypot(v - 0.4) * 3.4).min(1.);
            let band = if v > 0.62 { 0.55 } else { 1. };
            let mut push = |low: f32, high: f32, glow: f32| {
                pixels.push(((low + (high - low) * v) * band + glow * sun).min(255.) as u8)
            };
            push(120., 60., 20.);
            push(40., 70., 140.);
            push(70., 210., 60.);
            pixels.push(255)
        }
    }
    std::sync::Arc::new(Image {
        width: SIDE as u32,
        height: SIDE as u32,
        pixels,
    })
}
impl Set {
    pub fn new(style: InterfaceStyle) -> Self {
        let prefs = Preferences {
            interface_style: style,
            focus_desktop: true,
            focus_goal_hours: 10,
            ..Default::default()
        };
        let mut set = Self {
            prefs,
            now: SYSTEMTIME::default(),
            ms: 0,
            weather: Some(WeatherReading::sample()),
            fetching: false,
            entries: vec![],
            focus: Focus::default(),
            player: Player {
                title: "Slow Light".into(),
                artist: "The Quiet Hours".into(),
                art: Some(cover()),
                duration: 252.,
                position: 96.,
                at: None,
                rate: 1.,
                seek: true,
                buttons: [true; 3],
            },
            vitals: system::History::default(),
            power: Some(vitals::Power {
                charge: 72,
                charging: false,
                plugged: false,
                left: Some(3 * 3600 + 1500),
            }),
            drives: Some(drives()),
            agents: Some(agents()),
        };
        for i in 0..52 {
            let t = i as f32;
            set.vitals.push(platform_win::vitals::Reading {
                cpu: (0.26
                    + 0.16 * (t * 0.41).sin()
                    + 0.12 * (t * 0.17).cos()
                    + if i % 13 == 7 { 0.36 } else { 0. })
                .clamp(0., 1.),
                memory: 0.52 + 0.05 * (t * 0.09).sin(),
                memory_used: 17 << 30,
                memory_total: 32 << 30,
            })
        }
        set.day(2026, 12, 21);
        set.stage(Stage::Running);
        set.notes();
        set
    }
    /// The evening of this day.
    pub fn day(&mut self, year: u16, month: u16, day: u16) {
        self.now = SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDay: day,
            wDayOfWeek: when::weekday(when::number(year.into(), month.into(), day.into())) as u16,
            wHour: 20,
            wMinute: 39,
            ..Default::default()
        };
        self.ms = when::moment(&self.now).unwrap()
    }
    pub fn stage(&mut self, stage: Stage) {
        self.focus = Focus::sample(stage, self.ms)
    }
    fn notes(&mut self) {
        const HOUR: u64 = 3_600_000;
        let day = when::DAY_MS;
        // The newest first, as the notebook keeps them.
        self.entries = [
            (
                "Ideas for the launch\nA short film with no voice. Three scenes, one for each \
                 style, and the same desk in all of them. Ask about music that nobody has \
                 used yet.\nShow the timer closing its ring at the end.",
                0,
                0,
            ),
            ("Call the studio about the final mix", HOUR / 2, 0),
            ("Tea", 4 * 60_000, 5 * 60_000),
            ("Send the invoice", 13 * HOUR, 0),
            ("Water the plants", day + 14 * HOUR, 0),
            ("# Groceries\nBread, pears, coffee", 0, 0),
            ("Dentist", 4 * day, 0),
            ("The name of that typeface from the museum poster", 0, 0),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (body, due, timer_ms))| Entry {
            id: 100 - i as u64,
            body: body.into(),
            due: if due > 0 { self.ms + due } else { 0 },
            alarm: false,
            timer_ms,
            done: false,
        })
        .collect()
    }
    /// The longest words and the largest numbers each widget has to hold.
    pub fn long(&mut self) {
        let long = "An unreasonably long name that goes on well past every edge there is to it";
        let w = self.weather.as_mut().unwrap();
        w.city = "San Fernando del Valle de Catamarca".into();
        (w.c, w.sky) = (-75., WeatherSky::PartlyCloudyNight);
        w.range = Some((-61., -78.));
        for e in &mut self.entries {
            e.body = long.into()
        }
        self.focus.call(long);
        self.player.title = long.into();
        self.player.artist = long.into();
        self.player.duration = 36_000.;
        for a in self.agents.as_mut().unwrap() {
            a.title = long.into();
            a.activity = long.into()
        }
        let drives = self.drives.as_mut().unwrap();
        drives.drives.push(files::Space {
            root: r"Z:\".into(),
            free: 1023 << 30,
            total: 1023 << 40,
        });
        if let Some(e) = &mut drives.network.ethernet {
            e.name = long.into()
        }
    }
    /// A shell that has only just started, or has nothing.
    pub fn bare(&mut self) {
        self.weather = None;
        self.entries.clear();
        self.stage(Stage::Idle);
        self.player = Player::default();
        self.vitals = system::History::default();
        self.power = None;
        self.drives = None;
        self.agents = Some(vec![]);
    }
    pub fn sources(&self) -> Sources<'_> {
        Sources {
            prefs: &self.prefs,
            now: self.now,
            ms: self.ms,
            weather: self.weather.as_ref(),
            fetching: self.fetching,
            entries: &self.entries,
            focus: &self.focus,
            player: &self.player,
            vitals: &self.vitals,
            power: self.power,
            drives: self.drives.as_ref(),
            agents: self.agents.as_deref(),
        }
    }
}
pub fn drives() -> System {
    let drive = |root: &str, free: u64, total: u64| files::Space {
        root: root.into(),
        free: free << 30,
        total: total << 30,
    };
    System {
        drives: vec![
            drive(r"C:\", 132, 931),
            drive(r"E:\", 1204, 1863),
            drive(r"F:\", 18, 476),
        ],
        network: settings::Network {
            has_wifi: true,
            ethernet: Some(settings::EthernetInfo {
                name: "Ethernet 2".into(),
                connected: true,
                speed: "2.5 Gbps".into(),
            }),
        },
    }
}
pub fn agents() -> Vec<AgentSession> {
    use AgentStatus::*;
    [
        (
            "Improve voice editing",
            "vellum",
            Working,
            "Editing live_stt.rs",
        ),
        ("Review the search results", "sable", Waiting, ""),
        (
            "Test the recorder",
            "screencut",
            Working,
            "Running a command",
        ),
        ("Tidy the release notes", "sable", Completed, ""),
        ("Port the installer", "sable", Error, ""),
    ]
    .into_iter()
    .map(|(title, project, state, activity)| AgentSession {
        title: title.into(),
        project: format!(r"C:\Projects\{project}"),
        state,
        activity: activity.into(),
        ..Default::default()
    })
    .collect()
}

/// Every kind, size and face there is.
pub fn all() -> Vec<(WidgetKind, WidgetSize, u8)> {
    WidgetKind::ALL
        .iter()
        .flat_map(|&kind| {
            WidgetSize::ALL.iter().flat_map(move |&size| {
                (0..kind.faces().len() as u8).map(move |face| (kind, size, face))
            })
        })
        .collect()
}
pub const STYLES: [InterfaceStyle; 3] = [
    InterfaceStyle::Sable,
    InterfaceStyle::Dither,
    InterfaceStyle::Focus,
];
pub fn dress(prefs: &Preferences, material: Material) -> (Palette, u32) {
    crate::cards_review::dress(prefs, material)
}

/// How far words may come to the edge of the sheet, and into each other.
const EDGE: f32 = 7.9;
fn overlap(a: Box4, b: Box4) -> bool {
    let x = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let y = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    // A digit's box is the height of its line and not of its ink.
    x > 1. && y > 2.5
}
/// Check the words of one widget. What is wrong with them, if anything.
fn faults(widget: &Widget, c: &Canvas, p: Palette) -> Vec<String> {
    let words = widget.words(c, p, VIOLET);
    let (w, h) = (widget.at.w, widget.at.h);
    let mut out = vec![];
    for (i, (a, text)) in words.iter().enumerate() {
        if a.0 < EDGE || a.1 < EDGE || a.0 + a.2 > w - EDGE || a.1 + a.3 > h - EDGE {
            out.push(format!("{text:?} leaves the sheet at {a:?}"))
        }
        for (b, other) in &words[i + 1..] {
            if overlap(*a, *b) {
                out.push(format!("{text:?} at {a:?} meets {other:?} at {b:?}"))
            }
        }
        for spot in &widget.spots {
            // Words stand clear of the buttons, or are the button's own.
            let whole = spot.at.2 >= w - 20. || spot.at.3 > 44. || spot.action.points();
            let own = matches!(
                spot.action,
                Action::AddFive
                    | Action::Length(_)
                    | Action::Start
                    | Action::Note(_)
                    | Action::Agent(_)
            );
            if !whole && !own && overlap(*a, spot.at) {
                out.push(format!("{text:?} at {a:?} is under {spot:?}"))
            }
        }
    }
    if words.is_empty() && widget.kind != WidgetKind::Timer && widget.kind != WidgetKind::Clock {
        // A dial and a grid of lights say it without words.
        let silent = widget.kind == WidgetKind::Agents && widget.at.small();
        if !silent {
            out.push("says nothing".into())
        }
    }
    out
}
#[test]
fn nothing_leaves_its_sheet_or_meets_another_word() {
    let (r, _) = headless(400, 400).unwrap();
    let mut wrong = vec![];
    r.snapshot(400., 400., 1., |c| {
        for style in STYLES {
            for (what, form) in [
                ("as it is", 0),
                ("with long words", 1),
                ("with nothing", 2),
                ("on 24 hours and metric", 3),
                ("while it waits", 4),
                ("without agents", 5),
            ] {
                let mut set = Set::new(style);
                match form {
                    1 => set.long(),
                    2 => set.bare(),
                    3 => {
                        set.prefs.clock_format = ClockFormat::Hour24;
                        set.prefs.measurement_system = MeasurementSystem::Metric;
                        set.prefs.temperature_unit = TemperatureUnit::Celsius;
                        set.prefs.weather_hours = false;
                        set.stage(Stage::Idle)
                    }
                    4 => {
                        set.weather = None;
                        set.fetching = true;
                        set.stage(Stage::Paused)
                    }
                    5 => {
                        set.agents = None;
                        set.stage(Stage::Done)
                    }
                    _ => {}
                }
                let (p, _) = dress(&set.prefs, Material::PureObsidian);
                let s = set.sources();
                for (kind, size, face) in all() {
                    let widget = Widget::new(kind, size, Some(face), &s);
                    for fault in faults(&widget, c, p) {
                        let name = kind.faces()[usize::from(face)];
                        wrong.push(format!(
                            "{style:?} {kind:?} {name} {size:?} {what}: {fault}"
                        ))
                    }
                }
                // The cards above the Dock are narrower, and as tall as
                // they ask to be.
                for kind in WidgetKind::ALL {
                    for face in 0..kind.faces().len() as u8 {
                        let mut prefs = set.prefs.clone();
                        prefs.widget_faces.insert(*kind, face);
                        let s = Sources {
                            prefs: &prefs,
                            ..set.sources()
                        };
                        let widget = Widget::card(*kind, 304., &s);
                        for fault in faults(&widget, c, p) {
                            let name = kind.faces()[usize::from(face)];
                            wrong.push(format!("{style:?} {kind:?} {name} card {what}: {fault}"))
                        }
                    }
                }
            }
        }
    })
    .unwrap();
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"))
}
#[test]
fn every_target_can_be_hit_and_lies_on_its_sheet() {
    for stage in [Stage::Idle, Stage::Running, Stage::Paused, Stage::Done] {
        let mut set = Set::new(InterfaceStyle::Sable);
        set.stage(stage);
        let s = set.sources();
        for (kind, size, face) in all() {
            let mut w = Widget::new(kind, size, Some(face), &s);
            let name = format!("{kind:?} {size:?} {face} {stage:?}");
            assert!(!w.spots.is_empty(), "{name}");
            for spot in w.spots.clone() {
                let (x, y, sw, sh) = spot.at;
                assert!(sw >= 24. && sh >= 24., "{name}: {spot:?}");
                assert!(
                    x >= 0. && y >= 0. && x + sw <= w.at.w + 0.1 && y + sh <= w.at.h + 0.1,
                    "{name}: {spot:?}"
                );
                // The first spot at its middle is this one, or a button that
                // lies on it.
                let at = (x + sw / 2., y + sh / 2.);
                let hit = w.hit(at.0, at.1).unwrap();
                assert!(
                    hit == spot.action || (sw > 100. || sh > 60.),
                    "{name}: {spot:?}"
                );
                if hit == spot.action && !hit.points() {
                    assert!(w.press(at.0, at.1));
                    let done = w.release(at.0, at.1).unwrap();
                    assert_eq!(
                        std::mem::discriminant(&done),
                        std::mem::discriminant(&spot.action)
                    );
                    // Let go somewhere else, it is not a click.
                    w.press(at.0, at.1);
                    assert_eq!(w.release(-9., -9.), None)
                }
            }
        }
    }
}
#[test]
fn a_widget_can_be_heard() {
    let set = Set::new(InterfaceStyle::Focus);
    let s = set.sources();
    for (kind, size, face) in all() {
        let said = Widget::new(kind, size, Some(face), &s).say();
        assert_eq!(said.name, kind.label());
        assert!(!said.value.is_empty(), "{kind:?}");
        assert!(said.actions.iter().all(|(_, name)| !name.is_empty()));
        assert!(!said.actions.is_empty(), "{kind:?} {size:?} {face}")
    }
    let timer = Widget::new(WidgetKind::Timer, WidgetSize::Medium, Some(0), &s).say();
    assert!(timer
        .value
        .starts_with("Draft the launch plan, 9:32, Ends 8:4"));
    let names: Vec<_> = timer.actions.iter().map(|a| a.1.as_str()).collect();
    assert_eq!(
        names,
        [
            "Pause",
            "Add 5 minutes",
            "Finish and log",
            "Discard",
            "Open"
        ]
    )
}
#[test]
fn nothing_is_due_sooner_than_it_changes() {
    let mut set = Set::new(InterfaceStyle::Dither);
    let due = |set: &Set, kind, face| {
        WidgetSize::ALL
            .iter()
            .map(|size| Widget::new(kind, *size, Some(face), &set.sources()).due())
            .fold(f64::INFINITY, f64::min)
    };
    use WidgetKind::*;
    for face in 0..4 {
        assert_eq!(due(&set, Clock, face), 60.)
    }
    assert_eq!(due(&set, System, 0), 2.);
    assert_eq!(due(&set, Weather, 0), f64::INFINITY);
    assert_eq!(due(&set, Agents, 0), f64::INFINITY);
    assert!(due(&set, Storage, 0) >= 600. && due(&set, Battery, 0) >= 60.);
    assert!(
        due(&set, Media, 1) > 1. && due(&set, Media, 2) == f64::INFINITY
            || due(&set, Media, 2) > 1.
    );
    // A session counts its seconds, and nothing else does.
    assert_eq!(due(&set, Timer, 0), 1.);
    for stage in [Stage::Idle, Stage::Paused] {
        set.stage(stage);
        assert!(due(&set, Timer, 0) > 3600.)
    }
    set.player.rate = 0.;
    assert_eq!(due(&set, Media, 1), f64::INFINITY);
    set.power = None;
    assert_eq!(due(&set, Battery, 0), f64::INFINITY)
}
#[test]
fn at_rest_nothing_moves_and_the_same_facts_draw_nothing() {
    for style in STYLES {
        let set = Set::new(style);
        let s = set.sources();
        let (p, _) = dress(&set.prefs, Material::PureObsidian);
        for (kind, size, face) in all() {
            let mut w = Widget::new(kind, size, Some(face), &s);
            let name = format!("{style:?} {kind:?} {size:?} {face}");
            assert!(!w.feed(&s), "{name} changed by itself");
            let mut steps = 0;
            while w.update(0.05, Motion::Full, p) {
                steps += 1;
                assert!(steps < 40, "{name} never settles")
            }
            // Only a record that plays moves by itself.
            assert_eq!(w.lit(), kind == WidgetKind::Media && face == 2, "{name}");
            // Under the pointer lights may run, and they stop when it goes.
            w.point(Some((82., 82.)));
            for _ in 0..200 {
                w.update(0.1, Motion::Full, p);
                w.light(0.1)
            }
            if !(kind == WidgetKind::Media && face == 2) {
                assert!(!w.lit(), "{name} runs on under a pointer at rest")
            }
            // Where motion is reduced nothing runs at all.
            let mut w = Widget::new(kind, size, Some(face), &s);
            w.point(Some((82., 82.)));
            assert!(!w.update(0.01, Motion::Reduced, p) && !w.lit(), "{name}")
        }
    }
}
#[test]
fn another_face_or_size_gives_way_and_settles() {
    let set = Set::new(InterfaceStyle::Dither);
    let s = set.sources();
    let (p, _) = dress(&set.prefs, Material::PureObsidian);
    let mut w = Widget::new(WidgetKind::Clock, WidgetSize::Small, Some(0), &s);
    w.wear(WidgetSize::Small, Some(0), &s);
    assert!(w.leaving.is_none());
    w.wear(WidgetSize::Large, Some(1), &s);
    assert_eq!((w.at.w, w.at.h, w.at.face), (LONG, LONG, 1));
    assert!(w.update(0.1, Motion::Balanced, p));
    let mut left = 20;
    while w.update(0.05, Motion::Balanced, p) {
        left -= 1;
        assert!(left > 0)
    }
    assert!(w.leaving.is_none());
    w.wear(WidgetSize::Medium, None, &s);
    assert_eq!(w.at.face, 0);
    assert!(!w.update(0.01, Motion::Reduced, p))
}
