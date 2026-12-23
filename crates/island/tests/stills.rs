//! Contact sheets of the Notch for a craft pass: every voice state, every
//! view of the panel, the resting line, each visualizer and the morphs, on
//! the skins that differ most. Nothing here opens a microphone or a window.
//! Set `SABLE_STILLS` to a folder, then:
//! `cargo test -p island --test stills -- --ignored --nocapture`
//! `SABLE_SKIN` keeps to the skins whose names it is a part of.
use avatar::Mood;
use island::*;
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
    SKINS
        .into_iter()
        .take(most)
        .filter(move |s| s.0.contains(&asked))
        .map(|(name, style, material)| (name, skin(style, material)))
}

struct Skin {
    prefs: Preferences,
    palette: Palette,
    hue: u32,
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
