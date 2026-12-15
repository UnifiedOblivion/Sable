//! Synthetic review cases use the same Direct2D and embedded Atelier code paths.
use super::*;
use serde_json::json;
use std::{fs, path::Path};
use voice::{
    context::{ScreenContext, ScreenContextState},
    live_stream::Stabilizer,
};

fn demo(c: &render::Canvas, p: Palette, light: bool, col: usize) {
    let ask = light && col == 1;
    let mut screen = ScreenContext {
        state: ScreenContextState::Active,
        app: "VS Code".into(),
        terms: vec!["OpenRouter".into(), "useEffect".into()],
        ..Default::default()
    };
    let (early, late) = if col == 0 {
        (
            "um connect open router to the use effect hook comma then check the latest",
            "um connect open router to the use effect hook comma then check the updated response",
        )
    } else if ask {
        screen.app = "Chrome".into();
        screen.snippet = "The release changes the defaults for response caching.".into();
        (
            "summarize the release notes on this page and find a",
            "summarize the release notes on this page and find related coverage",
        )
    } else {
        screen = ScreenContext {
            state: ScreenContextState::Protected,
            ..Default::default()
        };
        (
            "send the revised timeline to the design team comma and include",
            "send the revised timeline to the design team comma with the new dates",
        )
    };
    let mut flow = Stabilizer::default();
    flow.update(early, CleanupStyle::Clean, &screen);
    let frame = flow.update(late, CleanupStyle::Clean, &screen);
    let mut island = Island {
        state: State::Active,
        mood: avatar::Mood::Listening,
        engine_label: if col == 0 {
            "Local · Whisper"
        } else {
            "Cloud"
        },
        live_preview: Some(island::LivePreview {
            label: if ask {
                "Voice Ask · Web"
            } else {
                "Live dictation"
            }
            .into(),
            style: "Clean".into(),
            text: frame.committed,
            interim: frame.tentative,
            streaming: true,
        }),
        context_badge: screen.badge(),
        preview_edits: frame.edits,
        preview_fresh: frame.fresh,
        energy: Some(0.16),
        spectrum: Some(std::array::from_fn(|i| {
            (0.45 + 0.34 * (i as f32 * 0.63).sin()) * (1. - i as f32 / 62.)
        })),
        elapsed: 13.,
        ..Default::default()
    };
    island.update(1., true);
    for _ in 0..15 {
        island.update(0.016, false);
    }
    island.edit_age = 0.114;
    c.local(20. + 540. * col as f32, 57., 1., || island.draw(c, p));
}

fn row(c: &render::Canvas, light: bool) {
    let material = if light {
        Material::LightLiquidGlass
    } else {
        Material::PitchObsidian
    };
    let p = Palette::of(
        Look {
            material,
            ..Default::default()
        },
        false,
    );
    let (a, b) = if light {
        (0xb0bfd8, 0xede6fe)
    } else {
        (0x191d32, 0x0d0b17)
    };
    c.linear(0., 0., 1080., 253., 0., false, &[(0., a, 1.), (1., b, 1.)]);
    c.glow(890., 138., 430., 210., 0x8969f5, 0.13);
    let (title, caption) = if light {
        (
            "Light Liquid Glass",
            "Local dictation   /   Voice Ask · Full Snippet",
        )
    } else {
        ("Pitch Obsidian", "Local dictation   /   Cloud · Protected")
    };
    c.text(title, 34., 26., 310., 15., 1, p.ink());
    c.text_right(caption, 535., 26., 510., 12., 1, p.ink());
    for col in 0..2 {
        demo(c, p, light, col);
    }
}

pub fn run(dir: &Path) -> AnyResult<()> {
    if !files::allowed(dir) {
        return Err("Unsafe review path".into());
    }
    fs::create_dir_all(dir)?;
    let mut app = App::new(false)?;
    let image = app.renderer.snapshot(1080., 506., 2., |c| {
        row(c, false);
        c.local(0., 253., 1., || row(c, true));
    })?;
    fs::write(
        dir.join("live-dictation-choreography-2x.png"),
        encode_png(&image).ok_or("PNG encoding failed")?,
    )?;
    for local in [true, false] {
        app.bar.prefs.voice_mode = if local {
            VoiceMode::Local
        } else {
            VoiceMode::Cloud
        };
        app.bar.prefs.local_llm_mode = LocalLlmMode::LocalServer;
        app.bar.prefs.screen_context_excluded_apps = vec!["finance".into(), "journal".into()];
        let mut state = app.settings_state();
        let mut library = voice::local::library();
        for entry in &mut library {
            entry.installed = matches!(
                entry.asset,
                voice::local::Asset::Runtime
                    | voice::local::Asset::Model(
                        LocalWhisperModel::BaseEn | LocalWhisperModel::TinyEn
                    )
            );
        }
        let voice = &mut state["state"]["voice"];
        voice["library"] = json!(library);
        voice["has_key"] = true.into();
        voice["has_deepgram_key"] = true.into();
        voice["vellum_key_available"] = false.into();
        voice["vellum_deepgram_key_available"] = false.into();
        voice["writable"] = true.into();
        export_taskbar::capture_settings(
            dir,
            state,
            json!({"assets":{"icons":{}}}),
            if local {
                "--voice-local-review"
            } else {
                "--voice-cloud-review"
            },
            json!({"tab":4,"capture":true}),
        )?;
        fs::copy(
            dir.join("phase15_settings_voice.png"),
            dir.join(if local {
                "settings-voice-local-2x.png"
            } else {
                "settings-voice-cloud-2x.png"
            }),
        )?;
    }
    Ok(())
}
