//! Reproducible native review, isolated from the live session store and user hooks.
use super::*;
use serde_json::json;
use std::{fs, path::Path, sync::Arc};

pub(super) fn scene() -> Arc<[AgentSession]> {
    [
        AgentSession {
            id: "t3:review".into(),
            harness: AgentHarness::Claude,
            host: AgentHost::T3Code,
            project: r"C:\Projects\sable".into(),
            title: "Review the search results".into(),
            provider: "claudeAgent".into(),
            model: "claude-fable-5-2".into(),
            state: AgentStatus::Waiting,
            ..Default::default()
        },
        AgentSession {
            id: "t3:work".into(),
            harness: AgentHarness::Codex,
            host: AgentHost::T3Code,
            project: r"C:\Projects\vellum".into(),
            worktree: "long-edits".into(),
            title: "Improve voice editing in long documents".into(),
            model: "gpt-6.3-astra".into(),
            provider: "codex".into(),
            state: AgentStatus::Working,
            activity: "Editing live_stt.rs".into(),
            started_at: 18,
            children: vec![
                AgentChild {
                    title: "Trace the caret after a paste".into(),
                    model: "gpt-6.2-sol".into(),
                    started_at: 41,
                    ..Default::default()
                },
                AgentChild {
                    title: "Review the undo history".into(),
                    model: "claude-opus-5-5".into(),
                    state: AgentStatus::Completed,
                    started_at: 30,
                    updated_at: 96,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        AgentSession {
            id: "standalone".into(),
            harness: AgentHarness::OpenCode,
            host: AgentHost::WindowsTerminal,
            project: "ScreenCut".into(),
            detail: "Testing the recorder".into(),
            started_at: 31,
            ..Default::default()
        },
        AgentSession {
            id: "done".into(),
            harness: AgentHarness::OpenCode,
            host: AgentHost::Orca,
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
                i.signal = render::SignalStyle::from_prefs(&Preferences::default(), i.hue);
                i.dither = Preferences::default().dither();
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
    app.agents.rows = scene();
    app.agents.t3_status = "Connected · Read-only";
    app.bar.prefs.monitor_t3 = true;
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

/// Render the same cached plates and live Voice Ask cards the host uses.
/// This scene has no credentials and never starts a connector.
pub fn connectors(dir: &Path) -> AnyResult<()> {
    if !files::allowed(dir) {
        return Err("Unsafe review path".into());
    }
    fs::create_dir_all(dir)?;
    let mut app = App::new(false)?;
    let r = &app.renderer;
    let plates = r.snapshot(1100., 456., 2., |c| {
        for (row, light) in [false, true].into_iter().enumerate() {
            c.local(0., 228. * row as f32, 1., || {
                let p = sheet(light);
                backdrop(c, 1100., 228., light);
                c.surface(12., 12., 1076., 204., 16., p);
                c.text(title(light), 34., 36., 300., 15., 1, p.ink());
                for (i, preset) in ConnectorPreset::ALL
                    .iter()
                    .copied()
                    .map(Some)
                    .chain([None])
                    .enumerate()
                {
                    let name = preset
                        .map(|p| p.info().config.name)
                        .unwrap_or_else(|| "Custom MCP".into());
                    let x = 82. + i as f32 * 117.;
                    for (size, y) in [(64., 57.), (32., 134.)] {
                        c.brand(preset.into(), x - size / 2., y, size);
                    }
                    c.text_center(&name, x - 58., 190., 116., 12., 1, p.ink());
                }
            });
        }
    })?;
    fs::write(
        dir.join("connectors-plates-2x.png"),
        encode_png(&plates).ok_or("PNG encoding failed")?,
    )?;
    let notch=r.snapshot(1080.,608.,2.,|c|{
        for (col,light) in [false,true].into_iter().enumerate(){
            c.local(540.*col as f32,0.,1.,||{
                let p=sheet(light);
                backdrop(c,540.,608.,light);
                c.text(title(light),34.,26.,300.,15.,1,p.ink());
                for write in [false,true]{
                    let mut island=Island{
                        state:State::Active,mood:avatar::Mood::Thinking,engine_label:"Cloud",
                        hue:if light{0x5533ab}else{0xb59bff},avatar_hue:Some(VIOLET),
                        connector:Some(if write{
                            island::ConnectorCard::Write{brand:Brand::Slack,name:"Slack".into(),summary:"Send message to #sable-releases".into()}
                        }else{
                            island::ConnectorCard::Read(vec![(Brand::GitHub,"Reading GitHub".into()),(Brand::Context7,"Reading Context7".into())])
                        }),
                        live_preview:Some(island::LivePreview{label:"Voice Ask".into(),streaming:!write,text:if write{
                            "Sable release summary\nThe dictation strip now separates live text from the final transcript. Screen Context stays off until you enable it."
                        }else{"Sable has two open PRs, one for the Notch rim and one for Dock spacing. For rounded Direct2D strokes, set both end caps to round in the stroke style."}.into(),..Default::default()}),
                        ..Default::default()
                    };
                    island.update(1.,true);
                    c.local(20.,if write{330.}else{51.},1.,||island.draw(c,p));
                }
            });
        }
    })?;
    fs::write(
        dir.join("connectors-notch-2x.png"),
        encode_png(&notch).ok_or("PNG encoding failed")?,
    )?;
    for preset in [
        ConnectorPreset::GitHub,
        ConnectorPreset::Context7,
        ConnectorPreset::Slack,
    ] {
        app.bar.prefs.connectors.push(ConnectorConfig {
            enabled: true,
            access: if preset == ConnectorPreset::Context7 {
                ConnectorAccess::ReadOnly
            } else {
                ConnectorAccess::DefaultPolicy
            },
            cached_tools: vec![
                ConnectorToolSummary {
                    read_only: true,
                    ..Default::default()
                },
                ConnectorToolSummary::default(),
            ],
            ..preset.info().config
        });
    }
    export_taskbar::capture_settings(
        dir,
        app.settings_state(),
        json!({"assets":{"icons":{}}}),
        "--connectors-review",
        json!({"tab":8,"capture":true}),
    )?;
    fs::copy(
        dir.join("phase15_settings_connectors.png"),
        dir.join("settings-connectors-2x.png"),
    )?;
    Ok(())
}
