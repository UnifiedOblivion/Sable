//! 2× material and interaction proofs. Read the pin sequence, but never
//! use real window counts, saved settings or network data for the stills.
use super::*;
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
};

fn save(dir: &Path, name: &str, image: &Image) -> AnyResult<()> {
    fs::write(
        dir.join(name),
        encode_png(image).ok_or("PNG encoding failed")?,
    )?;
    Ok(())
}
fn palette(light: bool) -> Palette {
    Palette::of(
        Look {
            material: if light {
                Material::LightLiquidGlass
            } else {
                Material::PitchObsidian
            },
            ..Default::default()
        },
        false,
    )
}
fn backdrop(c: &Canvas, w: f32, h: f32, light: bool) {
    let (a, b) = if light {
        (0x9baec6, 0xe2dbfb)
    } else {
        (0x182035, 0x0d0b17)
    };
    c.linear(0., 0., w, h, 0., false, &[(0., a, 1.), (1., b, 1.)]);
    c.glow(0.78 * w, 0.6 * h, 0.5 * w, h, 0x8461df, 0.16);
}
fn draw(c: &Canvas, dock: &mut Dock, w: f32, floor: f32, light: bool) {
    let p = &dock.prefs;
    let time = native::clock_text(20, 39, p.clock_format);
    dock.weather = Some((
        WeatherSky::PartlyCloudy,
        format_temp(22., p.temperature_unit),
    ));
    dock.update(1., true);
    let row = dock.layout();
    let scale = ((w - 80.) / (row.right - row.left)).min(1.);
    c.local(
        (w - dock::WIDTH * scale) / 2.,
        floor - dock::FLOOR * scale,
        scale,
        || dock.draw(c, palette(light), &time),
    )
}
fn image(a: &discovery::Application) -> Option<Arc<Image>> {
    platform_win::icons::extract(&a.icon)
        .or_else(|| {
            (!a.executable.is_empty())
                .then(|| platform_win::icons::extract(&a.executable))
                .flatten()
        })
        .map(Arc::new)
}
pub fn run(dir: &Path) -> AnyResult<()> {
    if !files::allowed(dir) {
        return Err("Unsafe review directory".into());
    }
    fs::create_dir_all(dir)?;
    let mut app = App::new(false)?;
    let mut inventory = discovery::discover();
    let pins = storage::Pins::restore(&[], &mut inventory.apps);
    let mut tiles = Vec::new();
    for pin in &pins.0 {
        let a = inventory
            .apps
            .iter()
            .find(|a| a.id == pin.id)
            .ok_or("Missing pin")?;
        tiles.push(dock::Tile {
            id: a.id.clone(),
            name: a.name.clone(),
            icon: Some(image(a).ok_or("Missing pin artwork")?),
            ..Default::default()
        });
    }
    if tiles.is_empty() {
        return Err("No taskbar or inventory applications".into());
    }
    println!(
        "Windows pin order: {:?}",
        tiles.iter().map(|t| &t.name).collect::<Vec<_>>()
    );
    let mut dock = Dock::default();
    dock.set_apps(tiles.clone());
    assert_eq!(dock.suite_count(), 0);
    assert!(dock
        .apps
        .iter()
        .map(|t| &t.id)
        .eq(pins.0.iter().map(|p| &p.id)));
    let w = 940.;
    let still = app.renderer.snapshot(w, 864., 2., |c| {
        for (k, light) in [false, true].into_iter().enumerate() {
            c.local(0., k as f32 * 432., 1., || {
                backdrop(c, w, 432., light);
                let ink = palette(light).ink();
                c.text(
                    if light {
                        "Light Liquid Glass"
                    } else {
                        "Pitch Obsidian"
                    },
                    32.,
                    30.,
                    420.,
                    17.,
                    2,
                    ink,
                );
                c.text_right(
                    "Windows taskbar with Sable tools hidden",
                    w - 400.,
                    30.,
                    368.,
                    12.,
                    1,
                    ink,
                );
                for (i, label) in [
                    "12-hour clock on the right (US)",
                    "12-hour clock on the left (US)",
                    "24-hour clock on the right (Metric)",
                ]
                .iter()
                .enumerate()
                {
                    dock.prefs.clock_position = if i == 1 {
                        ClockPosition::Left
                    } else {
                        ClockPosition::Right
                    };
                    dock.prefs.clock_format = if i == 2 {
                        ClockFormat::Hour24
                    } else {
                        ClockFormat::Hour12
                    };
                    dock.prefs.temperature_unit = if i == 2 {
                        TemperatureUnit::Celsius
                    } else {
                        TemperatureUnit::Fahrenheit
                    };
                    let y = 54. + 124. * i as f32;
                    c.text_center(label, 0., y + 10., w, 12., 1, ink);
                    draw(c, &mut dock, w, y + 112., light);
                    c.fill(0., y + 112., w, c.px, 0., ink, 0.16);
                }
            });
        }
    })?;
    save(dir, "dock-default-and-sides-2x.png", &still)?;
    let mut opened = Vec::new();
    for preferred in [
        "Terminal",
        "Visual Studio Code",
        "Discord",
        "Google Chrome",
        "Spotify",
        "Vivaldi",
        "File Explorer",
    ] {
        if let Some(a) = inventory.apps.iter().find(|a| {
            a.name.eq_ignore_ascii_case(preferred)
                && taskbar::eligible(a)
                && pins.position(&a.id).is_none()
        }) {
            let mut a = a.clone();
            a.windows = vec![(1, 1)];
            opened.push(a);
            if opened.len() == 2 {
                break;
            }
        }
    }
    if opened.is_empty() {
        return Err("No unpinned showcase app".into());
    }
    app.items.append_open(&mut tiles, &opened, |id| {
        image(opened.iter().find(|a| a.id == id)?)
    });
    assert!(
        tiles[pins.0.len()].spacer() && tiles.last().is_some_and(|t| t.open_only && t.windows == 1)
    );
    dock.set_apps(tiles.clone());
    dock.prefs = Preferences::default();
    let still = app.renderer.snapshot(w, 1000., 2., |c| {
        backdrop(c, w, 1000., false);
        for (i, all) in [false, true].into_iter().enumerate() {
            dock.prefs.dock_suite = if all {
                DockSuiteIcons::all(true)
            } else {
                DockSuiteIcons {
                    capture: true,
                    settings: true,
                    ..Default::default()
                }
            };
            let y = i as f32 * 144.;
            c.text(
                if all {
                    "All four tools"
                } else {
                    "Capture and Settings"
                },
                32.,
                y + 28.,
                400.,
                16.,
                2,
                WHITE,
            );
            c.text_right(
                "Open apps after the divider",
                w - 330.,
                y + 28.,
                298.,
                12.,
                1,
                LIGHT,
            );
            draw(c, &mut dock, w, y + 132., false);
            c.fill(0., y + 132., w, c.px, 0., WHITE, 0.16);
        }
        for (i, light) in [false, true].into_iter().enumerate() {
            c.local(0., 296. + i as f32 * 134., 1., || {
                let p = palette(light);
                c.panel(28., 0., w - 56., 122., 14., p);
                for (j, sky) in WeatherSky::ALL.iter().enumerate() {
                    let step = (w - 72.) / WeatherSky::ALL.len() as f32;
                    let x = 36. + j as f32 * step;
                    c.inked(light, || {
                        c.weather(*sky, x + step * 0.5 - 29., 16., 58., 0., 0.)
                    });
                    c.text_center(
                        [
                            "Clear day",
                            "Clear night",
                            "Partly cloudy",
                            "Cloudy night",
                            "Cloudy",
                            "Rain",
                            "Storm",
                            "Snow",
                            "Fog",
                        ][j],
                        x,
                        96.,
                        step,
                        12.,
                        1,
                        p.ink(),
                    );
                }
            });
        }
        for (i, metric) in [false, true].into_iter().enumerate() {
            let mut p = Preferences::default();
            if metric {
                p.measurement_system = MeasurementSystem::Metric;
                p.temperature_unit = TemperatureUnit::Celsius
            }
            let monday = weather::observation("2026-12-14T20:39").unwrap_or_default();
            let sample = weather::WeatherReading::sample();
            let blank = widgets::Blank::default();
            let sources = widgets::Sources {
                weather: Some(&sample),
                ..blank.sources(&p, monday)
            };
            let mut card = menu::Card::of(WidgetKind::Weather, &sources, (0, 0));
            card.x = w / 2. - menu::WIDTH - 16. + (menu::WIDTH + 32.) * i as f32;
            card.y = 618.;
            card.reveal = Spring::new(1.);
            c.text_center(
                if metric { "Metric" } else { "US" },
                card.x,
                590.,
                menu::WIDTH,
                14.,
                2,
                WHITE,
            );
            menu::SKIN.set(palette(metric).lifted());
            card.draw(c, VIOLET);
        }
    })?;
    save(dir, "dock-tools-open-weather-2x.png", &still)?;
    app.bar.prefs.dock_suite = DockSuiteIcons {
        capture: true,
        settings: true,
        ..Default::default()
    };
    app.apply_preferences();
    app.dock_mut().set_apps(tiles);
    let mut icons = serde_json::Map::new();
    for tile in &app.dock().apps {
        if let Some(img) = &tile.icon {
            icons.insert(tile.id.clone(), json!(data_url(img)));
        }
    }
    settings(dir, app.settings_state(), json!({"assets":{"icons":icons}}))
}

fn settings(dir: &Path, state: serde_json::Value, assets: serde_json::Value) -> AnyResult<()> {
    for (tab, section, name) in [
        (webview_settings::SIDE_PAGE, "side_notch_scale", "side"),
        (1, "dock_widget_delay_ms", "dock"),
    ] {
        capture_settings(
            dir,
            state.clone(),
            assets.clone(),
            "--instrument-review",
            json!({"tab":tab, "section":section, "capture":true}),
        )?;
        fs::copy(
            dir.join(format!("phase15_settings_{name}.png")),
            dir.join(format!("settings-{section}-2x.png")),
        )?;
    }
    capture_settings(
        dir,
        state,
        assets,
        "--dock-review",
        json!({"tab":1,"section":"dock_suite","capture":true}),
    )?;
    fs::copy(
        dir.join("phase15_settings_dock.png"),
        dir.join("settings-dock-2x.png"),
    )?;
    Ok(())
}

pub(super) fn capture_settings(
    dir: &Path,
    state: serde_json::Value,
    assets: serde_json::Value,
    review: &str,
    request: serde_json::Value,
) -> AnyResult<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--settings-host")
        .arg(dir)
        .arg(review)
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("No settings input")?;
    let output = child.stdout.take().ok_or("No settings output")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut captured = false;
    let expect_action = (review == "--studio-review"
        && request["overview"] == true
        && request["tab"] == 9
        && state["state"]["update"]["ready"] != true)
        .then(|| {
            if state["state"]["update"]["available"].is_null() {
                "check"
            } else {
                "download"
            }
        });
    let mut received_action = None;
    let mut copied = false;
    let review_answers = request["section"] == "answers" && request["tab"] == 11;
    while let Ok(line) = rx.recv_timeout(Duration::from_secs(20)) {
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        match msg["cmd"].as_str() {
            Some("hydrate") => writeln!(input, "{assets}\n{state}")?,
            Some("ready") => writeln!(input, "{request}")?,
            Some("page") if review_answers && msg["tab"] == 11 => {
                let turns = &state["proof_turns"];
                writeln!(input, "{}", serde_json::json!({"reader":{"rows":turns}}))?;
            }
            Some("memory") if request["tab"] == 12 && msg["op"]["action"] == "list" => {
                let data = serde_json::json!({"memory":{"available":true,"paused":false,"learn":"Suggest","cloud_default":false,"dismissed":0,"rows":[
                    {"id":3,"body":"For Sable, use Rust examples that run on Windows.","topics":"Sable, desktop apps","enabled":true,"cloud":false,"automatic":false},
                    {"id":2,"body":"I prefer concise answers.","topics":"","enabled":true,"cloud":true,"automatic":false},
                    {"id":1,"body":"I prefer metric units.","topics":"","enabled":true,"cloud":false,"automatic":true}],
                    "pending":[{"key":"Clock24","body":"I prefer 24-hour time."}]}});
                writeln!(input, "{data}")?;
            }
            Some("answer") if review_answers => {
                copied = msg["action"] == "copy" && msg["id"] == 6;
            }
            Some("voice_try_phrase") => {
                let prefs = serde_json::from_value(state["state"]["preferences"].clone())?;
                let style = serde_json::from_value(msg["style"].clone())?;
                if let Some(result) = webview_settings::phrase_result(
                    &prefs,
                    msg["text"].as_str().unwrap_or_default(),
                    msg["id"].as_u64().unwrap_or_default() as u32,
                    style,
                ) {
                    writeln!(input, "{result}")?;
                }
            }
            Some("update") => {
                // Never forward proof actions to the live updater.
                received_action = msg["action"].as_str().map(str::to_owned)
            }
            Some("captured") => {
                captured = true;
                break;
            }
            _ => {}
        }
    }
    let _ = writeln!(input, "{{\"close\":true}}");
    drop(input);
    if !child.wait()?.success()
        || !captured
        || (review_answers && !copied)
        || received_action.as_deref() != expect_action
    {
        return Err("Settings capture failed".into());
    }
    Ok(())
}
