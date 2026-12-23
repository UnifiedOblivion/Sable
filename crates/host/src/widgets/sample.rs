//! A desktop's worth of data to draw widgets with where the real thing would
//! be personal or is not at hand: the pictures in Settings, and the tests.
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
/// A moment of the calendar.
pub fn moment((year, month, day): (u16, u16, u16), (hour, minute): (u16, u16)) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day,
        wDayOfWeek: when::weekday(when::number(year.into(), month.into(), day.into())) as u16,
        wHour: hour,
        wMinute: minute,
        ..Default::default()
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
    pub fn of(prefs: Preferences, now: SYSTEMTIME) -> Self {
        let mut set = Self {
            prefs,
            now,
            ms: when::moment(&now).unwrap_or_default(),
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
        set.stage(Stage::Running);
        set.notes();
        set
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
