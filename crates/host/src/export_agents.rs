//! Reproducible native review, isolated from the live session store and user hooks.
use super::*;
use serde_json::json;
use std::{fs, path::Path, sync::Arc};

fn scene() -> Arc<[AgentSession]> {
    [
        AgentSession {
            id: "approval".into(),
            harness: AgentHarness::Claude,
            host: AgentHost::Orca,
            project: "Sable".into(),
            state: AgentStatus::Waiting,
            pending_prompt: Some("Run cargo test?".into()),
            approval_id: Some("demo".into()),
            ..Default::default()
        },
        AgentSession {
            id: "work".into(),
            harness: AgentHarness::Codex,
            host: AgentHost::WindowsTerminal,
            project: "Vellum".into(),
            state: AgentStatus::Working,
            detail: "Editing live_stt.rs".into(),
            started_at: 18,
            ..Default::default()
        },
        AgentSession {
            id: "done".into(),
            harness: AgentHarness::OpenCode,
            host: AgentHost::T3Code,
            project: "ScreenCut".into(),
            state: AgentStatus::Completed,
            started_at: 21,
            updated_at: 99,
            ..Default::default()
        },
    ]
    .into()
}
fn backdrop(c: &Canvas, w: f32, h: f32, light: bool) {
    let (a, b) = if light {
        (0xc2d6f9, 0xeadfec)
    } else {
        (0x24243b, 0x10111c)
    };
    c.linear(0., 0., w, h, 0., false, &[(0., a, 1.), (1., b, 1.)]);
    c.glow(w * 0.8, h * 0.4, w * 0.5, h * 0.81, 0x8369c1, 0.17);
}
fn sheet(light: bool) -> Palette {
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
fn title(light: bool) -> &'static str {
    if light {
        "Light Liquid Glass"
    } else {
        "Pitch Obsidian"
    }
}
pub fn run(dir: &Path) -> AnyResult<()> {
    if !files::allowed(dir) {
        return Err("Unsafe review path".into());
    }
    fs::create_dir_all(dir)?;
    let mut app = App::new(false)?;
    let r = &app.renderer;
    let mut tiles = vec![];
    let mut icons = serde_json::Map::new();
    for (name, brand) in [
        ("T3 Code", Some(Brand::T3Code)),
        ("Terminal", None),
        ("Orca", Some(Brand::Orca)),
        ("Cursor", Some(Brand::Cursor)),
    ] {
        let icon = Arc::new(r.snapshot(48., 48., 2., |c| {
            if let Some(brand) = brand {
                c.brand(brand, 0., 0., 48.)
            } else {
                c.fill(0., 3., 48., 42., 7., 0xc6c8d4, 1.);
                c.fill(1., 6., 46., 38., 6., 0x23232b, 1.);
                c.glyph(Glyph::Terminal, 7., 9., 32., WHITE)
            }
        })?);
        icons.insert(name.to_owned(), json!(data_url(&icon)));
        tiles.push(dock::Tile {
            id: name.into(),
            name: name.into(),
            icon: Some(icon),
            windows: 1,
            ..Default::default()
        })
    }
    let mut dock = Dock::default();
    dock.prefs.show_clock = false;
    dock.prefs.show_weather = false;
    dock.agents = scene();
    dock.agent_now = 100;
    dock.set_apps(tiles.clone());
    dock.update(1., true);
    let review = r.snapshot(1080., 490., 2., |c| {
        for (col, light) in [false, true].into_iter().enumerate() {
            c.local(540. * col as f32, 0., 1., || {
                let p = sheet(light);
                backdrop(c, 540., 490., light);
                c.text(title(light), 26., 26., 165., 13., 1, p.ink());
                let mut i = Island {
                    hue: if light { 0x5533ab } else { 0xb59bff },
                    avatar_hue: Some(VIOLET),
                    ..Default::default()
                };
                i.agents.rows = scene();
                i.agents.now = 100;
                i.agents.time = 1.;
                i.update(1., true);
                c.local(20., 0., 1., || i.draw(c, p));
                i.state = State::Expanded;
                i.tab = 3;
                i.update(1., true);
                c.local(20., 86., 1., || i.draw(c, p));
                c.local(270. - dock::WIDTH / 2., 490. - dock::FLOOR, 1., || {
                    dock.draw(c, p, "")
                })
            });
        }
    })?;
    fs::write(
        dir.join("agents-notch-dock-2x.png"),
        encode_png(&review).ok_or("PNG encoding failed")?,
    )?;
    let review = r.snapshot(1110., 464., 2., |c| {
        for (row, light) in [false, true].into_iter().enumerate() {
            c.local(0., 232. * row as f32, 1., || {
                let p = sheet(light);
                backdrop(c, 1110., 232., light);
                c.surface(12., 12., 1086., 208., 16., p);
                c.text(title(light), 35., 36., 300., 15., 1, p.ink());
                for (n, label) in [
                    "Claude",
                    "Codex",
                    "OpenCode",
                    "Kiro",
                    "Cursor",
                    "T3 Code",
                    "Orca",
                    "Working",
                    "Waiting",
                    "Completed",
                    "Error",
                ]
                .iter()
                .enumerate()
                {
                    let x = 85. + 94. * n as f32;
                    for (size, y) in [(56., 62.), (28., 136.)] {
                        if n < 7 {
                            c.brand(
                                [
                                    Brand::Claude,
                                    Brand::Codex,
                                    Brand::OpenCode,
                                    Brand::Kiro,
                                    Brand::Cursor,
                                    Brand::T3Code,
                                    Brand::Orca,
                                ][n],
                                x - size / 2.,
                                y,
                                size,
                            )
                        } else {
                            c.emblem(
                                [
                                    AgentStatus::Working,
                                    AgentStatus::Waiting,
                                    AgentStatus::Completed,
                                    AgentStatus::Error,
                                ][n - 7],
                                x - size / 2.,
                                y,
                                size,
                                None,
                                false,
                            )
                        }
                    }
                    c.text_center(label, x - 46., 190., 92., 12., 1, p.ink());
                }
            });
        }
    })?;
    fs::write(
        dir.join("agents-plates-2x.png"),
        encode_png(&review).ok_or("PNG encoding failed")?,
    )?;
    app.dock_mut().set_apps(tiles);
    app.agents.inventory = platform_win::agents::launch::Inventory::detect();
    export_taskbar::capture_settings(
        dir,
        app.settings_state(),
        json!({"assets":{"icons":icons}}),
        "--agents-review",
        json!({"tab":webview_settings::AGENTS_PAGE,"capture":true}),
    )?;
    fs::copy(
        dir.join("phase15_settings_agents.png"),
        dir.join("settings-agents-2x.png"),
    )?;
    Ok(())
}
