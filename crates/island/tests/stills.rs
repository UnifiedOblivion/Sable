//! Contact sheets of the Notch for a craft pass: every voice state, every
//! view of the panel, the resting line, each visualizer and the morphs, on
//! the skins that differ most. Nothing here opens a microphone or a window.
//! Set `SABLE_STILLS` to a folder, then:
//! `cargo test -p island --test stills -- --ignored --nocapture`
//! `SABLE_SKIN` keeps to the skins whose names it is a part of.
use avatar::Mood;
use island::{grip::Grip, steps::*, *};
use render::*;
use std::sync::Arc;

const SKINS: [(&str, InterfaceStyle, Material); 8] = [
    ("sable-glass", InterfaceStyle::Sable, Material::LiquidGlass),
    (
        "sable-light",
        InterfaceStyle::Sable,
        Material::LightLiquidGlass,
    ),
    (
        "dither-dark",
        InterfaceStyle::Dither,
        Material::DarkLiquidGlass,
    ),
    ("focus", InterfaceStyle::Focus, Material::Graphite),
    (
        "sable-dark",
        InterfaceStyle::Sable,
        Material::DarkLiquidGlass,
    ),
    (
        "dither-pitch",
        InterfaceStyle::Dither,
        Material::PitchObsidian,
    ),
    (
        "focus-light",
        InterfaceStyle::Focus,
        Material::LightLiquidGlass,
    ),
    (
        "sable-obsidian",
        InterfaceStyle::Sable,
        Material::PureObsidian,
    ),
];
const FRAME: f32 = 1. / 60.;
/// The first `most` skins, or those that were asked for by name.
fn skins(most: usize) -> impl Iterator<Item = (&'static str, Skin)> {
    let asked = std::env::var("SABLE_SKIN").unwrap_or_default();
    let most = if asked.is_empty() { most } else { SKINS.len() };
    let own = SKINS
        .into_iter()
        .take(most)
        .map(|(name, style, material)| (name, skin(style, material)));
    // The two contrast themes that differ most, only by their name.
    let theme = |window, text, highlight, chosen| ContrastTheme {
        window,
        text,
        highlight,
        chosen,
    };
    let themes = [
        ("theme-night", theme(0, 0xffffff, 0x1aebff, 0)),
        ("theme-day", theme(0xffffff, 0, 0x37006e, 0xffffff)),
    ];
    let named = asked.contains("theme");
    let themes = themes.into_iter().filter(move |_| named).map(|(name, t)| {
        let plain = skin(InterfaceStyle::Sable, Material::Graphite);
        let palette = plain.palette.themed(t);
        let skin = Skin {
            palette,
            hue: t.highlight,
            theme: Some(t),
            ..plain
        };
        (name, skin)
    });
    own.chain(themes).filter(move |s| s.0.contains(&asked))
}

struct Skin {
    prefs: Preferences,
    palette: Palette,
    hue: u32,
    theme: Option<ContrastTheme>,
}
fn skin(style: InterfaceStyle, material: Material) -> Skin {
    let prefs = Preferences {
        interface_style: style,
        material,
        circle_while_dictating: true,
        ..Default::default()
    };
    let live = prefs.accent.ramp().live;
    let palette = Palette::for_preferences(
        Look {
            material,
            ..Default::default()
        },
        true,
        &prefs,
        live,
    );
    let hue = if palette.light {
        prefs.accent.on(material.accent_surface()).1
    } else {
        live
    };
    Skin {
        prefs,
        palette,
        hue,
        theme: None,
    }
}
/// What the host sets on a Notch from the preferences.
fn dress(i: &mut Island, s: &Skin) {
    i.wear(&s.prefs);
    i.signal = SignalStyle::from_prefs(&s.prefs, s.hue);
    i.dither = s.prefs.dither();
    i.edge.mode = s.prefs.edge_light;
    i.circle_enabled = true;
    i.hue = s.hue;
    i.avatar_hue = Some(s.prefs.accent.ramp().live);
    i.elasticity = s.prefs.notch_elasticity as f32 / 100.;
    i.transition_rate = s.prefs.notch_response as f32 / 100.;
    i.speed = s.prefs.animation_speed.factor();
}
fn desktop(c: &Canvas, w: f32, h: f32, light: bool) {
    let stops = if light {
        [(0., 0x9fb4d6, 1.), (0.5, 0xd9cbe6, 1.), (1., 0xf1e4da, 1.)]
    } else {
        [(0., 0x1d2440, 1.), (0.5, 0x4a3a78, 1.), (1., 0x8a5f86, 1.)]
    };
    c.linear(0., 0., w, h, 0., false, &stops);
    c.glow(w * 0.75, h * 0.3, w * 0.4, h * 0.3, 0xffb27d, 0.35);
}
/// Speech as the analyser hears it: three formants that wander, in syllables.
fn speech(t: f32, loud: f32) -> ([f32; 28], f32) {
    let syllable = (t * 11.).sin().max(0.).powf(0.6) * (0.55 + 0.45 * (t * 2.3).sin().abs());
    let level = loud * syllable;
    let bands = std::array::from_fn(|i| {
        let x = (i as f32 + 0.5) / 28.;
        let f = |c: f32, r: f32| (-((x - c) / r).powi(2)).exp();
        let voice = f(0.2 + 0.06 * (t * 3.).sin(), 0.1)
            + 0.8 * f(0.46 + 0.1 * (t * 2.1).cos(), 0.1)
            + 0.5 * f(0.74, 0.09);
        (level * voice * (0.8 + 0.2 * (i as f32 * 2.1 + t * 9.).sin())).clamp(0., 1.)
    });
    (bands, (level * 0.72).clamp(0., 1.))
}
fn talk(i: &mut Island, seconds: f32, loud: f32) {
    let mut t = 0.;
    while t < seconds {
        let (bands, level) = speech(t, loud);
        i.spectrum = Some(bands);
        i.energy = Some(level);
        i.update(FRAME, false);
        t += FRAME;
    }
}
fn preview(label: &str, text: &str, interim: &str, streaming: bool) -> Option<LivePreview> {
    Some(LivePreview {
        label: label.into(),
        text: text.into(),
        interim: interim.into(),
        style: "Email".into(),
        streaming,
    })
}
const LONG: &str = "Please send the design review to the team and include the notes from Monday. \
     I would like the new timeline to go out before Friday, with the updated print samples attached.";
const ANSWER: &str =
    "The new shortcuts are in Voice & Assistant. You can change when Sable starts \
     listening, how long your answer stays visible, and which microphone sounds play when you \
     release a key. Hold the key to talk, or tap it once to keep the microphone open.";

fn voice(n: usize, s: &Skin, c: &Canvas) -> Island {
    let mut i = Island {
        state: State::Active,
        mood: Mood::Listening,
        elapsed: 18.,
        context_badge: "VS Code".into(),
        ..Default::default()
    };
    dress(&mut i, s);
    match n {
        0 => {}
        1 => i.live_preview = preview("Live dictation", LONG, "and the samples", true),
        2 => {
            i.mood = Mood::Thinking;
            i.live_preview = preview("Live dictation", LONG, "", false)
        }
        3 => {
            i.mood = Mood::Searching;
            i.asking = true;
            i.live_preview = preview("Web Ask", "What changed in the latest release?", "", false)
        }
        4 => {
            i.mood = Mood::Idle;
            i.asking = true;
            i.reply_question = "Where can I change my voice shortcuts?".into();
            i.answer_status = "4 web sources".into();
            i.sources = [
                "example.com",
                "docs.example.org",
                "news.example.net",
                "d.example",
            ]
            .map(|s| (s.to_owned(), format!("https://{s}/")))
            .into();
            i.live_preview = preview("Assistant reply", ANSWER, "", false)
        }
        5 | 6 => {
            i.mood = Mood::Idle;
            i.editing = true;
            i.reviewing = true;
            i.numbers_changed = true;
            i.reply_question = "Make it more concise".into();
            let before = "We might want to ship ElevenLabs on May 12, but only if Jo approves the \
                 $40 limit. Please do not announce it to anyone yet.";
            let after = "We might ship ElevenLabs on May 12, if Jo approves the $45 limit. Please \
                 don’t announce it yet.";
            i.review_marks = ReviewMarks::compare(before, after);
            i.live_preview = if n == 5 {
                preview("Revision", after, "", false)
            } else {
                preview("Original", before, "", false)
            }
        }
        7 => {
            i.live_preview = preview("Live dictation", "Send the review", "to the team", true);
            i.style_open = true;
            i.hands_free = true
        }
        8 => {
            i.mood = Mood::Thinking;
            i.asking = true
        }
        9 => {
            i.recording = true;
            i.elapsed = 74.
        }
        10 | 11 => {
            i.company = if n == 10 {
                Companion::Sphere
            } else {
                Companion::Sign
            };
            i.live_preview = preview("Live dictation", "Send the review", "to the team", true)
        }
        12 => {
            i.mood = Mood::Searching;
            i.asking = true;
            i.connector = Some(ConnectorCard::Read(vec![
                (Brand::GitHub, "GitHub".into()),
                (Brand::Context7, "Context7".into()),
            ]));
            i.live_preview = preview(
                "Voice Ask",
                "Three open pull requests touch the release notes.",
                "",
                true,
            )
        }
        _ => {
            i.mood = Mood::Idle;
            i.asking = true;
            i.connector = Some(ConnectorCard::Write {
                brand: Brand::Slack,
                name: "Slack".into(),
                summary: "Send message to #sable-releases".into(),
            });
            i.live_preview = preview(
                "Assistant reply",
                "The release notes are ready for review, with the new timeline attached.",
                "",
                false,
            )
        }
    }
    i.update(1., true);
    i.measure_preview(c);
    i.update(1., true);
    if i.mood == Mood::Listening && !i.recording {
        talk(&mut i, 1.33, 0.95)
    } else {
        for _ in 0..90 {
            i.update(FRAME, false);
        }
    }
    i
}
fn art() -> Arc<Image> {
    let pixels = (0..96 * 96)
        .flat_map(|n| {
            let (x, y) = ((n % 96) as f32 / 96., (n / 96) as f32 / 96.);
            let sun = (1. - ((x - 0.62).hypot(y - 0.4) * 3.4)).clamp(0., 1.);
            let ch = |a: f32, b: f32| ((a + (b - a) * y) * (1. - sun) + 255. * sun) as u8;
            [ch(120., 50.), ch(60., 30.), ch(240., 90.), 255]
        })
        .collect();
    Arc::new(Image {
        width: 96,
        height: 96,
        pixels,
    })
}
fn track(title: &str) -> Player {
    Player {
        title: title.into(),
        artist: "Sable Sound Sessions".into(),
        art: Some(art()),
        rate: 1.,
        duration: 232.,
        position: 91.,
        buttons: [true; 3],
        seek: true,
        ..Default::default()
    }
}
fn cell(id: usize, name: &str, value: &str) -> (usize, String, String) {
    (id, name.into(), value.into())
}
/// Stands where the shell would draw one of its widgets.
fn stand_in(name: &'static str) -> HubWidget {
    let draw = move |c: &Canvas, (w, h): (f32, f32), p: Palette, hue: u32| {
        c.text(name, 14., 18., w - 28., 12., 1, p.secondary_ink());
        c.text("72", 14., h - 24., 60., 26., 1, WHITE);
        let gauge = RingGauge {
            x: w - 30.,
            y: h - 28.,
            r: 14.,
            width: 4.,
            value: 0.62,
            done: 0.,
        };
        c.ring_gauge(gauge, None, hue, p)
    };
    HubWidget {
        name,
        words: String::new(),
        draw: Arc::new(draw),
    }
}
fn agents() -> Arc<[AgentSession]> {
    [
        (AgentStatus::Waiting, "Review the search results", ""),
        (
            AgentStatus::Working,
            "Improve voice editing",
            "Editing voice.rs",
        ),
        (AgentStatus::Completed, "Write release notes", ""),
        (AgentStatus::Error, "Deploy preview", ""),
    ]
    .into_iter()
    .map(|(state, title, activity)| {
        let asks = state == AgentStatus::Waiting;
        AgentSession {
            id: title.into(),
            title: title.into(),
            // The one that asks can be answered from here.
            host: if asks {
                Default::default()
            } else {
                AgentHost::T3Code
            },
            approval_id: asks.then(|| "check".into()),
            pending_prompt: asks.then(|| "Run cargo test in crates/voice".into()),
            activity: activity.into(),
            model: "sample-model".into(),
            project: r"C:\Projects\sable".into(),
            state,
            started_at: 40,
            updated_at: 90,
            ..Default::default()
        }
    })
    .collect()
}
fn hub(n: usize, s: &Skin) -> Island {
    let mut i = Island {
        state: State::Expanded,
        engine_label: "Local",
        style_label: "Default",
        beside: true,
        controls: vec![
            cell(9, "Volume", "42%"),
            cell(3, "Brightness", "71%"),
            cell(2, "Dark Mode", "On"),
        ],
        ..Default::default()
    };
    dress(&mut i, s);
    let item = |id: u64, tag: &'static str, thumb: bool| ShelfItem {
        id,
        tag,
        title: format!("Studio poster {id}"),
        thumb: thumb.then(art),
        glyph: Glyph::File,
        pile: false,
        detail: if tag == "Clip" {
            "0:14".into()
        } else {
            String::new()
        },
    };
    match n {
        0 => i.hover.target = Some(Control::HubShortcut(1)),
        1 => i.set_player(track("Evening Walk")),
        2 => {
            i.set_player(track("The Long Way Home Through the Pines, Part Two"));
            // As the painter would have measured it, some way into its run.
            i.title_wide = (398., 304.);
            i.title_at = 3.4;
            i.alternate_hub = true;
            i.hover.target = Some(Control::Scrub)
        }
        3 => {
            i.tab = 1;
            i.shelf = vec![
                item(1, "Shot", true),
                item(2, "Note", false),
                item(3, "Clip", true),
                item(4, "OCR", false),
                item(5, "File", false),
            ];
            i.hover.target = Some(Control::Item(0))
        }
        4 => {
            i.tab = 1;
            i.dropping = true
        }
        5 => {
            i.tab = 2;
            i.hover.target = Some(Control::Level(0));
            i.drawer = vec![
                cell(0, "Wi-Fi", "On"),
                cell(1, "Bluetooth", "Off"),
                cell(12, "Microphone", "On"),
                cell(14, "Lock", ""),
                cell(11, "Ethernet", "1 Gbps"),
            ]
        }
        6 | 9 => {
            i.tab = 3;
            i.agents.compact = n == 9;
            i.agents.now = 100;
            i.agents.time = 1.3;
            i.agents.rows = agents()
        }
        8 => {
            let names = ["Weather", "Battery", "Focus"];
            i.widgets = names.map(stand_in).into();
            i.hover.target = Some(Control::Widget(1))
        }
        10 => {
            i.tab = 4;
            i.tray.power = true;
            i.tray.armed = Some(3);
            i.hover.target = Some(Control::PowerChoice(1))
        }
        11 => {
            i.tab = 3;
            i.agents.now = 100;
            i.agents.time = 1.3;
            // One that a delegate holds up, one whose sub-agents are at work.
            let kid = |title: &str, state| AgentChild {
                title: title.into(),
                model: "sample-model".into(),
                state,
                started_at: 60,
                ..Default::default()
            };
            let mut rows = agents()[..2].to_vec();
            rows[0].host = AgentHost::T3Code;
            rows[0].approval_id = None;
            rows[0].pending_prompt = None;
            rows[1].children = vec![
                kid("Read the transcript", AgentStatus::Working),
                kid("Check the contrast", AgentStatus::Completed),
                kid("Measure the frames", AgentStatus::Waiting),
            ];
            i.agents.rows = rows.into()
        }
        _ => {
            i.tab = 4;
            i.tray.rows = [
                "Sync",
                "Audio tools",
                "Messenger",
                "A long utility name to trim",
            ]
            .into_iter()
            .map(|name| TrayApp {
                name: name.into(),
                status: "System tray".into(),
                icon: None,
            })
            .collect();
            i.hover.target = Some(Control::TrayItem(1, false))
        }
    }
    i.update(1., true);
    for _ in 0..30 {
        i.update(FRAME, false);
    }
    i
}
fn rest(n: usize, s: &Skin) -> Island {
    let mut i = Island {
        rest_width: 132.,
        ..Default::default()
    };
    dress(&mut i, s);
    let full = |time: &str| Readout {
        time: time.into(),
        date: "Thu 17".into(),
        sky: Some(WeatherSky::PartlyCloudy),
        temp: "72°F".into(),
        ..Default::default()
    };
    let timer = |seconds, total| Readout {
        countdown: Some(Countdown {
            id: 1,
            seconds,
            total,
        }),
        ..Default::default()
    };
    match n {
        0 => {}
        1 => i.readout = full("9:41 AM"),
        2 => {
            i.readout = full("20:41");
            i.style = NotchStyle::FloatingPill;
            i.set_player(track("Evening Walk"))
        }
        3 => i.readout = timer(833, 1500),
        4 => {
            i.readout = timer(3723, 7200);
            i.set_player(track("Evening Walk"));
            i.hover.target = Some(Control::StopTimer(1))
        }
        5 => {
            i.style = NotchStyle::FloatingPill;
            i.agents.now = 100;
            i.agents.rows = Arc::from([AgentSession {
                state: AgentStatus::Working,
                host: AgentHost::T3Code,
                ..Default::default()
            }])
        }
        6 => {
            i.state = State::Glance;
            i.notice = Some("Saved to Shelf".into())
        }
        7 => {
            i.state = State::Glance;
            i.set_player(track("Evening Walk"))
        }
        8 => {
            i.readout = full("9:41 AM");
            i.set_player(track("Evening Walk"))
        }
        9 => {
            i.readout = timer(833, 1500);
            i.recording = true;
            i.elapsed = 74.
        }
        10 => {
            i.readout = full("9:41 AM");
            i.readout.countdown = timer(833, 1500).countdown;
            i.agents.now = 100;
            i.agents.rows = agents()[..1].into()
        }
        11 => {
            i.readout = full("9:41 AM");
            i.errand = Some(Errand::Update(62));
            i.set_player(track("Evening Walk"))
        }
        12 => {
            i.readout = full("9:41 AM");
            i.errand = Some(Errand::LowBattery(9));
            i.shoulders = NotchShoulder::Broad
        }
        13 => {
            i.readout = full("9:41 AM");
            i.agents.now = 92;
            i.agents.rows = agents()[2..3].into();
            i.shoulders = NotchShoulder::Tight
        }
        14 => {
            i.style = NotchStyle::MinimalHairline;
            i.rest_width = 112.
        }
        _ => {
            i.readout = full("9:41 AM");
            i.set_player(track("Evening Walk"));
            i.hover.target = Some(Control::Expand)
        }
    }
    i.readout.matrix = s.prefs.matrix_numerals();
    i.update(1., true);
    i.update(FRAME, false);
    i
}
/// Stands in for the icon of an app that is installed.
fn app(top: u32, foot: u32, sign: Glyph) -> Arc<Image> {
    let (r, _) = headless(16, 16).unwrap();
    let icon = r.snapshot(96., 96., 1., |c| {
        let face = [(0., top, 1.), (1., foot, 1.)];
        c.linear(6., 6., 84., 84., 24., false, &face);
        c.glyph(sign, 24., 24., 48., 0xffffff)
    });
    Arc::new(icon.unwrap())
}
struct Apps {
    chat: Arc<Image>,
    music: Arc<Image>,
    write: Arc<Image>,
}
fn apps() -> &'static Apps {
    static APPS: std::sync::OnceLock<Apps> = std::sync::OnceLock::new();
    APPS.get_or_init(|| Apps {
        chat: app(0x6b78ff, 0x4450d8, Glyph::Reply),
        music: app(0xff6a7e, 0xe0294c, Glyph::Music),
        write: app(0x4b9bff, 0x1f58c8, Glyph::File),
    })
}
fn of(img: &Arc<Image>) -> Option<Face> {
    Some(Face::Image(img.clone()))
}
fn step(says: &str, face: Option<Face>, mark: At) -> Step {
    Step {
        says: says.into(),
        face,
        mark,
        ..Default::default()
    }
}
fn done(says: &str, face: Option<Face>, key: Option<Key>) -> End {
    End {
        says: says.into(),
        face,
        mark: At::Seen,
        key,
        ..Default::default()
    }
}
/// Seconds that had gone when the picture was taken.
fn after(i: &mut Island, gone: f32, long: f32) {
    i.steps.span = Span {
        at: None,
        gone,
        long,
    }
}
const DEEDS: usize = 14;
/// What Ask did and does, on the resting line.
fn deed(n: usize, s: &Skin) -> Island {
    let mut i = rest(1, s);
    let a = apps();
    let now = std::time::Instant::now();
    let moon = Some(Face::Glyph(Glyph::Moon));
    let undo = Some(Key::Undo);
    match n {
        0 => i.steps.end(done("Dark mode is on", moon, None), now, 0.),
        1 => i
            .steps
            .end(done("Discord closed", of(&a.chat), undo), now, 10.),
        2..=4 => {
            if n == 3 {
                i.set_player(track("Evening Walk"))
            }
            if n == 4 {
                i.agents.now = 100;
                i.agents.rows = agents()[1..2].into();
                i.agents.priority = AgentEarPriority::AlwaysShow
            }
            i.steps
                .end(done("Discord closed", of(&a.chat), undo), now, 10.);
            i.steps.fold();
            after(&mut i, 4., 10.)
        }
        5 => i.steps.step(step(
            "Searching Apple Music for Discovery",
            of(&a.music),
            At::Doing,
        )),
        6 => {
            i.agents.now = 100;
            i.agents.rows = agents()[..1].into();
            i.steps
                .step(step("Reading the window", of(&a.write), At::Doing))
        }
        7 => i.steps.end(
            End {
                says: "Discord is still open".into(),
                next: "It may be asking you something.".into(),
                face: of(&a.chat),
                mark: At::Failed,
                key: Some(Key::Offer("Show it".into())),
            },
            now,
            0.,
        ),
        8 => i.steps.end(
            End {
                says: "Added Discovery to Road Trip".into(),
                next: "Apple Music hasn’t confirmed it.".into(),
                face: of(&a.music),
                mark: At::Unseen,
                key: Some(Key::Offer("Open playlist".into())),
            },
            now,
            0.,
        ),
        9 => i.steps.end(
            End {
                says: "Sable can’t change the default browser. Windows keeps that for you.".into(),
                mark: At::Failed,
                ..Default::default()
            },
            now,
            0.,
        ),
        10 => {
            for (says, mark) in [("Opened Apple Music", At::Seen), ("x", At::Failed)] {
                i.steps.step(step(says, of(&a.music), mark))
            }
            i.steps.end(
                End {
                    says: "Stopped after 2 of 4 steps".into(),
                    next: "Not done: add it to Road Trip.".into(),
                    face: of(&a.music),
                    mark: At::Left,
                    key: None,
                },
                now,
                0.,
            )
        }
        11 => {
            i.readout.countdown = Some(Countdown {
                id: 1,
                seconds: 833,
                total: 1500,
            });
            i.steps
                .end(done("Apple Music at 30%", of(&a.music), undo), now, 10.);
            after(&mut i, 1., 10.)
        }
        12 => i.steps.end(
            End {
                says: "Volume at 40%".into(),
                next: "Couldn’t read it back.".into(),
                face: Some(Face::Glyph(Glyph::Volume)),
                mark: At::Unseen,
                key: None,
            },
            now,
            0.,
        ),
        _ => {
            i.style = NotchStyle::FloatingPill;
            i.steps
                .end(done("Word closed", of(&a.write), undo), now, 10.);
            i.hover.target = Some(Control::Undo);
            after(&mut i, 6., 10.)
        }
    }
    i
}
const ASKED: usize = 10;
/// The line with its sheet: questions, choices and the steps of a run.
fn asked(n: usize, s: &Skin) -> Island {
    let mut i = rest(1, s);
    i.state = State::Steps;
    let a = apps();
    let now = std::time::Instant::now();
    let may = |no: &str, yes: &str| Ask::May {
        no: no.into(),
        yes: yes.into(),
    };
    let answer = |name: &str, face: &Arc<Image>| Answer {
        name: name.into(),
        face: of(face),
    };
    let run = |i: &mut Island, many: usize| {
        let all = [
            ("Opened Apple Music", At::Seen),
            ("Searched for Discovery", At::Seen),
            ("Chose the album by Daft Punk", At::Seen),
            ("Opened the menu of the song", At::Seen),
            ("Added it to Road Trip", At::Unseen),
            ("Turned the volume down to 30%", At::Seen),
            ("Closed the window", At::Failed),
        ];
        for (says, mark) in &all[..many] {
            i.steps.step(step(says, of(&a.music), *mark))
        }
    };
    match n {
        0 => i.steps.ask(
            "Restart this PC now?".into(),
            Some(Face::Glyph(Glyph::Restart)),
            may("Not now", "Restart"),
            now,
            30.,
        ),
        1 => i.steps.ask(
            "Send “On my way, I will be there in ten minutes” to the open chat with Alex Morgan?"
                .into(),
            of(&a.chat),
            may("Don’t send", "Send"),
            now,
            30.,
        ),
        2 => {
            run(&mut i, 2);
            i.steps.ask(
                "Delete the playlist “Road Trip” from Apple Music?".into(),
                None,
                may("Keep it", "Delete"),
                now,
                30.,
            );
            i.hover.target = Some(Control::Answer(0))
        }
        3 => {
            i.steps.ask(
                "Quit Word? “Report” has not been saved.".into(),
                of(&a.write),
                may("Keep open", "Quit anyway"),
                now,
                30.,
            );
            i.steps.hear(true)
        }
        4 | 5 => {
            let mut names = vec![
                answer("Microsoft Teams", &a.chat),
                answer("Microsoft Teams (work or school)", &a.write),
                answer("Teams Meeting Recorder", &a.music),
            ];
            names.truncate(n - 2);
            i.steps
                .ask("Which Teams?".into(), None, Ask::Which(names), now, 30.);
            i.hover.target = Some(Control::Answer(1))
        }
        6 => {
            run(&mut i, 3);
            i.steps.step(step(
                "Adding it to the playlist Road Trip",
                of(&a.music),
                At::Doing,
            ))
        }
        7 => {
            run(&mut i, 7);
            i.steps
                .step(step("Left the last message unsent", of(&a.music), At::Left));
            i.steps.end(
                End {
                    says: "Stopped after 5 of 7 steps".into(),
                    face: of(&a.music),
                    mark: At::Left,
                    ..Default::default()
                },
                now,
                0.,
            )
        }
        8 => {
            run(&mut i, 2);
            i.steps
                .end(done("Playing Discovery", of(&a.music), None), now, 0.)
        }
        _ => {
            i.style = NotchStyle::FloatingPill;
            i.steps.ask(
                "Empty the Recycle Bin? 214 files are gone for good.".into(),
                Some(Face::Glyph(Glyph::Trash)),
                may("Keep them", "Empty"),
                now,
                30.,
            )
        }
    }
    if i.steps.ask.is_some() {
        after(&mut i, [9., 20., 3., 15., 12., 2., 0., 0., 0., 26.][n], 30.)
    }
    i
}
const SIGNS: usize = 14;
/// Jobs that change files, on the resting line: their one sign beside all else
/// there is, and what came of them.
fn filed(n: usize, s: &Skin) -> Island {
    let mut i = rest(if n < 8 { 1 } else { 0 }, s);
    let now = std::time::Instant::now();
    let glyph = |g| Some(Face::Glyph(g));
    let end = |i: &mut Island, says: &str, next: &str, face, mark, key| {
        i.steps.pass_on(true);
        i.steps.end(
            End {
                says: says.into(),
                next: next.into(),
                face,
                mark,
                key,
            },
            now,
            10.,
        )
    };
    let undo = Some(Key::Undo);
    i.errand = match n {
        0 => Some(Errand::Files(None)),
        1..=3 => Some(Errand::Files(Some(45))),
        4..=7 => Some(Errand::FilesAsk),
        _ => None,
    };
    match n {
        2 | 6 => i.set_player(track("Evening Walk")),
        3 | 7 => {
            i.readout.countdown = Some(Countdown {
                id: 1,
                seconds: 833,
                total: 1500,
            })
        }
        5 => {
            i.agents.now = 100;
            i.agents.rows = agents()[..1].into()
        }
        8 => end(
            &mut i,
            "“Report.docx” copied",
            "",
            glyph(Glyph::Copy),
            At::Seen,
            undo,
        ),
        9 => end(
            &mut i,
            "1,204 items moved",
            "",
            glyph(Glyph::Folder),
            At::Seen,
            undo,
        ),
        10 => end(
            &mut i,
            "38 items copied, 2 not",
            "“Budget 2026.xlsx”: Excel is using it",
            glyph(Glyph::Copy),
            At::Failed,
            undo,
        ),
        11 => end(
            &mut i,
            "Nothing was changed",
            "“דוח שנתי.docx”: Windows doesn’t allow this here",
            glyph(Glyph::Trash),
            At::Failed,
            Some(Key::Offer("Show".into())),
        ),
        12 => end(
            &mut i,
            "Copying 40 items to Backup",
            "The drive is not here. Connect it again to go on",
            glyph(Glyph::Copy),
            At::Failed,
            Some(Key::Offer("Try again".into())),
        ),
        13 => {
            end(
                &mut i,
                "“Report.docx” copied",
                "",
                glyph(Glyph::Copy),
                At::Seen,
                undo,
            );
            i.steps.fold();
            i.set_player(track("Evening Walk"));
            after(&mut i, 4., 10.)
        }
        _ => {}
    }
    i
}
const SHEETS: usize = 10;
/// The same with something under the line: what is asked, and how far each is.
fn filing(n: usize, s: &Skin) -> Island {
    let mut i = rest(1, s);
    i.state = State::Steps;
    let now = std::time::Instant::now();
    let glyph = |g| Some(Face::Glyph(g));
    i.steps.pass_on(true);
    let ask = |i: &mut Island, says: &str, face, all: &[(&str, Glyph)]| {
        let answer = |(name, sign): &(&str, Glyph)| Answer {
            name: (*name).into(),
            face: glyph(*sign),
        };
        let all = Ask::Which(all.iter().map(answer).collect());
        i.errand = Some(Errand::FilesAsk);
        i.steps.ask(says.into(), glyph(face), all, now, 0.);
        after(i, 2., 0.)
    };
    let (both, skip) = (("Keep both", Glyph::Copy), ("Skip", Glyph::Right));
    let taken = [both, skip, ("Replace", Glyph::Paste)];
    match n {
        0 => {
            ask(
                &mut i,
                "“Report.docx” is in “Documents” already",
                Glyph::Copy,
                &taken,
            );
            i.hover.target = Some(Control::Answer(0))
        }
        1 => ask(
            &mut i,
            "214 names are taken already",
            Glyph::Folder,
            &[
                both,
                ("Skip all", Glyph::Right),
                ("Replace all", Glyph::Paste),
            ],
        ),
        2 => ask(
            &mut i,
            "Delete “Holiday in the mountains, the second week, all of it.zip” for good?",
            Glyph::Trash,
            &[skip, ("Delete for good", Glyph::Trash)],
        ),
        3 => {
            i.agents.now = 100;
            i.agents.rows = agents()[..1].into();
            ask(
                &mut i,
                "“תמונות.zip” is in “Backup” already",
                Glyph::Folder,
                &taken,
            )
        }
        4 | 5 => {
            let job = |says: &str, far: &str, sign| Step {
                says: says.into(),
                far: far.into(),
                face: glyph(sign),
                mark: At::Doing,
            };
            let beside = [
                job("Moving 12 items to Pictures", "80%", Glyph::Folder),
                job("Deleting 3 items", "Waiting", Glyph::Trash),
                job(
                    "Copying “A film with a long name.mkv” to Backup",
                    "1 file needs an answer",
                    Glyph::Copy,
                ),
            ];
            let first = job(
                "Copying 1,204 items to Backup",
                "45%, 210 MB/s, 3 minutes left",
                Glyph::Copy,
            );
            i.errand = Some(Errand::Files(Some(45)));
            if n == 4 {
                i.steps.job(first, beside.into())
            } else {
                i.state = State::Rest;
                i.steps.job(first, vec![])
            }
        }
        6 => {
            i.style = NotchStyle::FloatingPill;
            ask(
                &mut i,
                "Another program is using “Budget 2026.xlsx”",
                Glyph::Copy,
                &[("Try again", Glyph::Restart), both, skip],
            )
        }
        7 => ask(
            &mut i,
            "Delete 1,284 items for good? 3.2 GB",
            Glyph::Trash,
            &[skip, ("Empty the Recycle Bin", Glyph::Trash)],
        ),
        8 => {
            let job = |says: &str, far: &str, sign| Step {
                says: says.into(),
                far: far.into(),
                face: glyph(sign),
                mark: At::Doing,
            };
            i.errand = Some(Errand::Files(None));
            i.steps.job(
                job(
                    "Emptying the Recycle Bin",
                    "Waiting for Windows to finish another job",
                    Glyph::Trash,
                ),
                vec![job(
                    "Copying “A film with a long name.mkv” to Backup",
                    "Stops here, and goes on when Sable is back",
                    Glyph::Copy,
                )],
            )
        }
        _ => {
            ask(
                &mut i,
                "The Recycle Bin can’t take 14 items",
                Glyph::Trash,
                &[
                    ("Skip all", Glyph::Right),
                    ("Delete for good", Glyph::Trash),
                ],
            );
            i.hover.target = Some(Control::Dismiss)
        }
    }
    i
}
#[test]
#[ignore]
fn files() {
    let Some(dir) = folder() else { return };
    let all: Vec<_> = skins(SKINS.len()).collect();
    std::thread::scope(|on| {
        for (scale, of) in [(1., 100), (1.5, 150), (2., 200)] {
            let (dir, all) = (&dir, &all);
            on.spawn(move || {
                for (name, s) in all {
                    let at = |what: &str| dir.join(format!("notch-{what}-{name}-{of}.png"));
                    let draw = |i: Island, c: &Canvas| seat(i, c).draw(c, s.palette);
                    let cell = (500., 66.);
                    sheet(&at("signs"), (2, SIGNS), cell, scale, s, |c, n| {
                        draw(filed(n, s), c)
                    });
                    let cell = (500., 214.);
                    sheet(&at("asks"), (2, SHEETS), cell, scale, s, |c, n| {
                        draw(filing(n, s), c)
                    })
                }
            });
        }
    })
}
const PILES: usize = 6;
/// Files that lie on the Shelf as one, and what is said of those that are
/// gone when it is their turn.
fn piled(n: usize, s: &Skin) -> Island {
    if n > 1 {
        let (says, next) = [
            (
                "“Budget 2026.xlsx” is not where it was",
                "The other 4 went along",
            ),
            (
                "6 items are not where they were",
                "“Budget 2026.xlsx”, “Notes.md”, “Plan.pdf”, “Tour.mp4” and 2 more",
            ),
            ("“תמונות.zip” is not where it was", ""),
            ("“Old archive.zip” can’t go on the Shelf", ""),
        ][n - 2];
        let mut i = rest(1, s);
        i.steps.pass_on(true);
        let end = End {
            says: says.into(),
            next: next.into(),
            face: Some(Face::Glyph(Glyph::File)),
            mark: At::Failed,
            key: None,
        };
        i.steps.end(end, std::time::Instant::now(), 0.);
        return i;
    }
    let mut i = hub(3, s);
    let item = |id, tag, title: &str, thumb: bool, pile| ShelfItem {
        id,
        tag,
        title: title.into(),
        thumb: thumb.then(art),
        glyph: Glyph::File,
        pile,
        detail: String::new(),
    };
    i.shelf = vec![
        item(1, "File", "5 items", false, true),
        item(2, "File", "12 items", true, true),
        item(3, "Cut", "1,204 items", false, true),
        item(4, "Cut", "Notes.md", false, false),
        item(5, "Shot", "Studio poster", true, false),
        item(6, "Cut", "תמונות.zip", false, false),
        item(7, "Cut", "3 items", true, true),
    ];
    i.hover.target = Some(Control::Item(n));
    i
}
#[test]
#[ignore]
fn piles() {
    let Some(dir) = folder() else { return };
    let all: Vec<_> = skins(SKINS.len()).collect();
    std::thread::scope(|on| {
        for (scale, of) in [(1., 100), (1.5, 150), (2., 200)] {
            let (dir, all) = (&dir, &all);
            on.spawn(move || {
                for (name, s) in all {
                    let file = dir.join(format!("shelf-piles-{name}-{of}.png"));
                    sheet(&file, (2, PILES), (500., 214.), scale, s, |c, n| {
                        seat(piled(n, s), c).draw(c, s.palette)
                    })
                }
            });
        }
    })
}
/// As the shell shows it once it has come to rest.
fn seat(mut i: Island, c: &Canvas) -> Island {
    i.update(1., true);
    i.measure_preview(c);
    i.update(1., true);
    for _ in 0..70 {
        i.update(FRAME, false);
    }
    i
}
/// The movements of Ask's line, a row of moments for each.
const MOVES: usize = 6;
const MOMENTS: [f32; 10] = [0., 0.05, 0.1, 0.15, 0.2, 0.26, 0.34, 0.45, 0.6, 0.9];
fn moved(n: usize, moment: f32, s: &Skin, c: &Canvas) -> Island {
    let a = apps();
    let now = std::time::Instant::now();
    let done = |says: &str| {
        let undo = Some(Key::Undo);
        done(says, of(&a.chat), undo)
    };
    let doing = |says: &str| step(says, of(&a.music), At::Doing);
    let mut i = rest(1, s);
    let ask = |i: &mut Island| {
        i.steps.ask(
            "Delete the playlist “Road Trip”?".into(),
            None,
            Ask::May {
                no: "Keep it".into(),
                yes: "Delete".into(),
            },
            now,
            30.,
        );
        i.state = State::Steps
    };
    // Where it comes from.
    match n {
        0 => {}
        1 => i.steps.end(done("Discord closed"), now, 10.),
        2 | 3 => i.steps.step(doing("Opening Apple Music")),
        4 => {
            i.steps.step(doing("Opening Apple Music"));
            ask(&mut i);
            after(&mut i, 4., 30.)
        }
        _ => {
            i.steps
                .step(step("Opened Apple Music", of(&a.music), At::Seen));
            i.steps.step(doing("Searching for Discovery"));
            i.state = State::Steps
        }
    }
    let mut i = seat(i, c);
    // Where it goes to.
    match n {
        0 => i.steps.end(done("Discord closed"), now, 10.),
        1 => i.steps.fold(),
        2 => i.steps.step(doing("Searching for Discovery")),
        3 => {
            ask(&mut i);
            after(&mut i, moment, 30.)
        }
        4 => {
            i.steps.end(done("Playlist deleted"), now, 10.);
            i.state = State::Rest
        }
        _ => {
            i.steps.run[1].mark = At::Seen;
            i.steps.run[1].says = "Searched for Discovery".into();
            i.steps.step(doing("Choosing the album"))
        }
    }
    let mut left = moment;
    while left > 0. {
        i.update(FRAME.min(left), false);
        if i.needs_measure {
            i.needs_measure = false;
            i.measure_preview(c)
        }
        left -= FRAME
    }
    i
}
#[test]
#[ignore]
fn moves() {
    let Some(dir) = folder() else { return };
    for (name, s) in skins(SKINS.len()) {
        sheet(
            &dir.join(format!("moves-{name}.png")),
            (5, MOVES * MOMENTS.len()),
            (500., 140.),
            1.,
            &s,
            |c, n| {
                let moment = MOMENTS[n % MOMENTS.len()];
                moved(n / MOMENTS.len(), moment, &s, c).draw(c, s.palette)
            },
        )
    }
}
/// The line on the rim that tells who has the keys: its forms, and then its
/// movements, a row of moments for each.
const GRIPS: usize = 8;
fn grip(n: usize, s: &Skin) -> Island {
    let a = apps();
    let mut i = rest(1, s);
    match n {
        0 | 4 | 5 | 6 => {
            i.steps.step(step(
                "Using the keyboard in Discord",
                of(&a.chat),
                At::Doing,
            ));
            i.steps.hold(Grip::Closed)
        }
        1 | 7 => {
            i.steps
                .step(step("The keyboard is yours", of(&a.chat), At::Doing));
            i.steps.hold(Grip::Open)
        }
        _ => {
            i = asked(if n == 2 { 1 } else { 9 }, s);
            i.steps.hold(Grip::Asks)
        }
    }
    match n {
        4 => i.style = NotchStyle::FloatingPill,
        5 => {
            i.steps.step(step("Opened Discord", of(&a.chat), At::Seen));
            i.steps
                .step(step("Writing to Alex Morgan", of(&a.chat), At::Doing));
            i.state = State::Steps
        }
        6 => i.set_player(track("Evening Walk")),
        7 => i.style = NotchStyle::FloatingPill,
        _ => {}
    }
    i
}
fn gripped(n: usize, moment: f32, s: &Skin, c: &Canvas) -> Island {
    let (from, to) = [
        (Grip::Free, Grip::Closed),
        (Grip::Closed, Grip::Open),
        (Grip::Open, Grip::Closed),
        (Grip::Closed, Grip::Free),
    ][n];
    let mut i = grip(0, s);
    i.steps.hold(from);
    let mut i = seat(i, c);
    i.steps.hold(to);
    let mut left = moment;
    while left > 0. {
        i.update(FRAME.min(left), false);
        left -= FRAME
    }
    i
}
#[test]
#[ignore]
fn grips() {
    let Some(dir) = folder() else { return };
    const TIMES: [f32; 7] = [0., 0.05, 0.1, 0.15, 0.2, 0.25, 0.4];
    for (name, s) in skins(SKINS.len()) {
        for scale in [1., 1.25, 1.5, 2.] {
            let file = format!("grip-{}-{name}.png", scale * 100.);
            sheet(
                &dir.join(file),
                (2, GRIPS),
                (500., 196.),
                scale,
                &s,
                |c, n| seat(grip(n, &s), c).draw(c, s.palette),
            )
        }
        sheet(
            &dir.join(format!("grip-moves-{name}.png")),
            (4, 4 * TIMES.len()),
            (330., 52.),
            1.5,
            &s,
            |c, n| {
                let i = gripped(n % 4, TIMES[n / 4], &s, c);
                i.draw(c, s.palette)
            },
        )
    }
}
#[test]
#[ignore]
fn deeds() {
    let Some(dir) = folder() else { return };
    for (name, s) in skins(SKINS.len()) {
        for (scale, file) in [(1., "deeds-100"), (2., "deeds")] {
            sheet(
                &dir.join(format!("{file}-{name}.png")),
                (2, DEEDS),
                (500., 66.),
                scale,
                &s,
                |c, n| seat(deed(n, &s), c).draw(c, s.palette),
            );
        }
    }
}
#[test]
#[ignore]
fn questions() {
    let Some(dir) = folder() else { return };
    for (name, s) in skins(SKINS.len()) {
        for (scale, file) in [(1., "asked-100"), (2., "asked")] {
            sheet(
                &dir.join(format!("{file}-{name}.png")),
                (2, ASKED),
                (500., 214.),
                scale,
                &s,
                |c, n| seat(asked(n, &s), c).draw(c, s.palette),
            );
        }
    }
}
fn folder() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("SABLE_STILLS")?);
    std::fs::create_dir_all(&dir).unwrap();
    Some(dir)
}
/// Lay `count` cells of the Notch out in columns and save them as one image.
fn sheet(
    path: &std::path::Path,
    (columns, count): (usize, usize),
    (w, h): (f32, f32),
    scale: f32,
    s: &Skin,
    draw: impl Fn(&Canvas, usize),
) {
    let desk = |c: &Canvas, w: f32, h: f32| desktop(c, w, h, s.palette.light);
    sheet_over(path, (columns, count), (w, h), scale, s, desk, draw)
}
fn sheet_over(
    path: &std::path::Path,
    (columns, count): (usize, usize),
    (w, h): (f32, f32),
    scale: f32,
    s: &Skin,
    desk: impl Fn(&Canvas, f32, f32),
    draw: impl Fn(&Canvas, usize),
) {
    let (r, _) = headless(16, 16).unwrap();
    r.set_tools(&s.prefs);
    r.set_theme(s.theme);
    let rows = count.div_ceil(columns);
    let (tw, th) = (w * columns as f32, h * rows as f32);
    // Punched glass clears what is under it, so the Notch is drawn apart.
    let top = r
        .snapshot(tw, th, scale, |c| {
            for n in 0..count {
                let (x, y) = (w * (n % columns) as f32, h * (n / columns) as f32);
                c.local(x + (w - 500.) / 2., y, 1., || draw(c, n))
            }
        })
        .unwrap();
    let image = r
        .snapshot(tw, th, scale, |c| {
            desk(c, tw, th);
            c.image(&top, 0., 0., tw, th);
        })
        .unwrap();
    std::fs::write(path, encode_png(&image).unwrap()).unwrap();
}

#[test]
#[ignore]
fn voices() {
    let Some(dir) = folder() else { return };
    for (name, s) in skins(SKINS.len()) {
        sheet(
            &dir.join(format!("voice-{name}.png")),
            (2, 14),
            (500., 256.),
            1.5,
            &s,
            |c, n| voice(n, &s, c).draw(c, s.palette),
        );
    }
}
#[test]
#[ignore]
fn views() {
    let Some(dir) = folder() else { return };
    for (name, s) in skins(SKINS.len()) {
        sheet(
            &dir.join(format!("hub-{name}.png")),
            (2, 12),
            (500., 262.),
            1.5,
            &s,
            |c, n| hub(n, &s).draw(c, s.palette),
        );
    }
}
#[test]
#[ignore]
fn resting() {
    let Some(dir) = folder() else { return };
    for (name, s) in skins(SKINS.len()) {
        // At 100% as the owner's displays show it, then from closer by.
        for (scale, file) in [(1., "rest-100"), (2., "rest")] {
            sheet(
                &dir.join(format!("{file}-{name}.png")),
                (2, 16),
                (500., 60.),
                scale,
                &s,
                |c, n| rest(n, &s).draw(c, s.palette),
            );
        }
    }
}
/// The hardest pair for words: the light sheet over a black desktop, as the
/// live plate behind the glass tones it.
#[test]
#[ignore]
fn light_over_dark() {
    let Some(dir) = folder() else { return };
    let (_, style, material) = SKINS[1];
    let s = skin(style, material);
    let floor = (s.palette.tone[2].clamp(0., 1.) * 255.) as u32 * 0x010101;
    sheet_over(
        &dir.join("light-over-dark.png"),
        (2, 8),
        (500., 262.),
        1.5,
        &s,
        |c, w, h| c.fill(0., 0., w, h, 0., floor, 1.),
        |c, n| {
            if n % 2 == 0 {
                hub([0, 2, 6, 7][n / 2], &s).draw(c, s.palette)
            } else {
                voice([1, 3, 4, 5][n / 2], &s, c).draw(c, s.palette)
            }
        },
    );
}

#[test]
#[ignore]
fn visualizers() {
    let Some(dir) = folder() else { return };
    for (name, s) in skins(4) {
        let all = VoiceVisual::ALL;
        // Down: each visualizer. Across: quiet, a word, and mid sentence.
        sheet(
            &dir.join(format!("visualizers-{name}.png")),
            (3, 3 * all.len()),
            (500., 78.),
            1.5,
            &s,
            |c, n| {
                let mut i = Island {
                    state: State::Active,
                    mood: Mood::Listening,
                    voice: all[n / 3],
                    ..Default::default()
                };
                dress(&mut i, &s);
                i.update(1., true);
                let (seconds, loud) = [(0.4, 0.04), (0.72, 0.8), (1.9, 1.)][n % 3];
                talk(&mut i, seconds, loud);
                i.draw(c, s.palette)
            },
        );
    }
}

/// Twelve frames of a change of state, `step` display frames apart.
#[test]
#[ignore]
fn filmstrips() {
    let Some(dir) = folder() else { return };
    type Move = (&'static str, fn(&mut Island), fn(&mut Island));
    let line = |i: &mut Island| {
        i.readout = Readout {
            time: "9:41 AM".into(),
            date: "Thu 17".into(),
            sky: Some(WeatherSky::PartlyCloudy),
            temp: "72°F".into(),
            ..Default::default()
        }
    };
    let moves: [Move; 8] = [
        (
            "rest-to-near",
            |_| {},
            |i| i.hover.target = Some(Control::Expand),
        ),
        (
            "rest-to-activity",
            |_| {},
            |i| i.set_player(track("Evening Walk")),
        ),
        (
            "rest-to-message",
            |_| {},
            |i| {
                i.state = State::Glance;
                i.notice = Some("Saved to Shelf".into())
            },
        ),
        (
            "activity-to-panel",
            |i| i.set_player(track("Evening Walk")),
            |i| i.state = State::Expanded,
        ),
        (
            "view-to-view",
            |i| {
                i.state = State::Expanded;
                i.agents.now = 100;
                i.agents.rows = agents()
            },
            |i| i.tab = 3,
        ),
        (
            "panel-to-rest",
            |i| {
                i.set_player(track("Evening Walk"));
                i.state = State::Expanded
            },
            |i| i.state = State::Rest,
        ),
        (
            "rest-to-listening",
            |_| {},
            |i| {
                i.state = State::Active;
                i.mood = Mood::Listening;
                i.live_preview = preview("Live dictation", "", "", true)
            },
        ),
        (
            "thinking-to-answer",
            |i| {
                i.state = State::Active;
                i.mood = Mood::Thinking;
                i.asking = true;
                i.live_preview = preview("Voice Ask", "Where are my voice shortcuts?", "", false)
            },
            |i| {
                i.mood = Mood::Idle;
                i.reply_question = "Where are my voice shortcuts?".into();
                i.answer_status = "4 web sources".into();
                i.live_preview = preview("Assistant reply", ANSWER, "", false)
            },
        ),
    ];
    for (skin_name, s) in skins(4) {
        for (n, (name, from, to)) in moves.into_iter().enumerate() {
            // The first three never leave the top of the window.
            let (tall, scale) = if n < 3 { (64., 1.5) } else { (262., 1.) };
            sheet(
                &dir.join(format!("film-{}-{name}-{skin_name}.png", n + 1)),
                (4, 12),
                (500., tall),
                scale,
                &s,
                |c, n| {
                    let mut i = Island {
                        engine_label: "Local",
                        beside: true,
                        elapsed: 3.,
                        controls: vec![
                            cell(9, "Volume", "42%"),
                            cell(3, "Brightness", "71%"),
                            cell(2, "Dark Mode", "On"),
                        ],
                        ..Default::default()
                    };
                    dress(&mut i, &s);
                    line(&mut i);
                    from(&mut i);
                    i.update(1., true);
                    i.measure_preview(c);
                    i.update(1., true);
                    talk(&mut i, 0.2, 0.7);
                    to(&mut i);
                    for f in 0..[1, 2, 4, 6, 8, 10, 13, 16, 20, 24, 30, 40][n] {
                        let (bands, level) = speech(0.2 + f as f32 * FRAME, 0.8);
                        i.spectrum = Some(bands);
                        i.energy = Some(level);
                        i.update(FRAME, false);
                        i.measure_preview(c);
                    }
                    i.draw(c, s.palette)
                },
            );
        }
    }
}
