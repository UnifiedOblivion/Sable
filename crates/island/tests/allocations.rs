use island::{Control, Island, LivePreview, State};
use render::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {static COUNT:Cell<usize>=const{Cell::new(0)};}
struct Counter;
// SAFETY: forward all allocations and deallocations to the same system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.set(COUNT.get() + 1);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counter = Counter;

#[test]
fn warmed_connector_frames_and_write_targets() {
    let (r, bounds) = headless(1000, 532).unwrap();
    let mut cache = None;
    for material in [Material::PitchObsidian, Material::LightLiquidGlass] {
        let p = Palette::of(
            Look {
                material,
                ..Default::default()
            },
            false,
        );
        for write in [true, false] {
            let mut island = Island {
                state: State::Active,
                connector: Some(if write {
                    island::ConnectorCard::Write {
                        brand: Brand::Slack,
                        name: "Slack".into(),
                        summary: "Send message to #sable-releases".into(),
                    }
                } else {
                    island::ConnectorCard::Read(vec![
                        (Brand::GitHub, "Reading GitHub".into()),
                        (Brand::Context7, "Reading Context7".into()),
                    ])
                }),
                live_preview: Some(LivePreview {
                    text: "Sable release summary".into(),
                    streaming: !write,
                    ..Default::default()
                }),
                ..Default::default()
            };
            island.update(1., true);
            assert_eq!(
                island.control(318., 224.),
                write.then_some(Control::WriteDecision(false))
            );
            assert_eq!(
                island.control(406., 224.),
                write.then_some(Control::WriteDecision(true))
            );
            assert_eq!(island.control(363., 224.), None);
            let mut draw = || {
                island.update(1. / 60., false);
                r.frame(&mut cache, bounds, 2., |c| {
                    island.draw(c, p);
                    for (i, preset) in ConnectorPreset::ALL
                        .iter()
                        .copied()
                        .map(Some)
                        .chain([None])
                        .enumerate()
                    {
                        c.brand(preset.into(), i as f32 * 40., 0., 32.);
                    }
                })
                .unwrap();
            };
            draw();
            draw();
            COUNT.set(0);
            for _ in 0..60 {
                draw()
            }
            assert_eq!(COUNT.get(), 0);
        }
    }
}

#[test]
fn waiting_emphasis_stays_on_the_leading_edge() {
    let (renderer, _) = headless(1000, 512).unwrap();
    let mut notch = Island {
        state: State::Expanded,
        tab: 3,
        ..Default::default()
    };
    notch.agents.rows = std::sync::Arc::from([AgentSession {
        state: AgentStatus::Waiting,
        approval_id: Some("check".into()),
        ..Default::default()
    }]);
    notch.update(1., true);
    for scale in [1_usize, 2] {
        let mut render = |style| {
            notch.agents.style = style;
            renderer
                .snapshot(500., 244., scale as f32, |c| {
                    notch.draw(
                        c,
                        Palette::of(
                            Look {
                                material: Material::PitchObsidian,
                                ..Default::default()
                            },
                            false,
                        ),
                    )
                })
                .unwrap()
                .pixels
        };
        let quiet = render(AgentAttentionStyle::Quiet);
        let soft = render(AgentAttentionStyle::SoftTint);
        // Between the edge of the card and the mark of what the session runs
        // in, and the part of the card that holds most of the words.
        let pixel = |x: usize| (74 * scale * 500 * scale + x) * 4;
        let leading = pixel(42 * scale)..pixel(48 * scale);
        let body = pixel(240 * scale)..pixel(455 * scale);
        assert_ne!(soft[leading.clone()], quiet[leading.clone()]);
        assert_eq!(soft[body.clone()], quiet[body]);
        let bright = |pixels: &[u8]| {
            pixels[leading.clone()]
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[2] > 200 && p[1] > 100 && p[0] < 125)
                .count()
        };
        assert_eq!((bright(&quiet), bright(&soft)), (0, 0));
    }
}

#[test]
fn agent_frames_and_all_cuts_are_allocation_free() {
    let (renderer, bounds) = headless(1000, 532).unwrap();
    let mut cache = None;
    let mut notch = Island {
        state: State::Expanded,
        tab: 3,
        ..Default::default()
    };
    notch.agents.now = 82;
    notch.agents.rows = [
        AgentStatus::Waiting,
        AgentStatus::Working,
        AgentStatus::Completed,
    ]
    .into_iter()
    .enumerate()
    .map(|(j, state)| AgentSession {
        harness: AgentHarness::ALL[j],
        state,
        project: "Sable".into(),
        detail: "Editing live_stt.rs".into(),
        approval_id: Some("a".into()),
        // The working row carries sub-agents, so their lines are drawn too.
        host: if j == 1 {
            AgentHost::T3Code
        } else {
            Default::default()
        },
        worktree: "notch-rim".into(),
        model: "sample-model".into(),
        children: if j == 1 {
            [
                AgentStatus::Working,
                AgentStatus::Completed,
                AgentStatus::Error,
                AgentStatus::Waiting,
                AgentStatus::Working,
            ]
            .map(|state| AgentChild {
                title: "Read the transcript".into(),
                model: "sample-model".into(),
                state,
                ..Default::default()
            })
            .into()
        } else {
            vec![]
        },
        ..Default::default()
    })
    .collect();
    notch.update(1., true);
    // Every attention style, with full rows and with one line to a session.
    for (style, compact) in AgentAttentionStyle::ALL
        .iter()
        .flat_map(|style| [(style, false), (style, true)])
    {
        notch.agents.style = *style;
        notch.agents.compact = compact;
        let mut draw = || {
            notch.agents.now += 1;
            notch.update(1. / 60., false);
            renderer
                .frame(&mut cache, bounds, 2., |c| {
                    notch.draw(c, Palette::of(Default::default(), false));
                    for (j, brand) in [
                        Brand::Claude,
                        Brand::Codex,
                        Brand::OpenCode,
                        Brand::Kiro,
                        Brand::Cursor,
                        Brand::T3Code,
                        Brand::Orca,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        c.brand(brand, 32. * j as f32, 200., 32.)
                    }
                    for (j, status) in [
                        AgentStatus::Working,
                        AgentStatus::Waiting,
                        AgentStatus::Error,
                        AgentStatus::Completed,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        c.emblem(
                            status,
                            40. * j as f32,
                            140.,
                            38.,
                            Some(notch.agents.time),
                            false,
                        )
                    }
                })
                .unwrap();
        };
        draw();
        draw();
        COUNT.set(0);
        for _ in 0..30 {
            draw()
        }
        assert_eq!(COUNT.get(), 0, "{style:?} compact {compact}");
    }

    // Resting agent-ear dirty-rect overlay patching and ambient light checks allocate nothing.
    let mut rest = Island {
        state: State::Rest,
        signal: SignalStyle::from_prefs(&Preferences::default(), VIOLET),
        ..Default::default()
    };
    rest.agents.rows = std::sync::Arc::from([AgentSession {
        state: AgentStatus::Working,
        host: AgentHost::T3Code,
        ..Default::default()
    }]);
    rest.update(1., true);
    rest.update(1. / 30., false);
    assert!(rest.ambient_ear_only);
    let patch = rest.ear_patch().unwrap();
    let palette = Palette::of(
        Look {
            material: Material::DarkLiquidGlass,
            ..Default::default()
        },
        true,
    );
    let mut overlay_cache = None;
    renderer
        .frame_with_overlay(
            &mut overlay_cache,
            bounds,
            2.,
            patch,
            |c| rest.draw_ear_base(c, palette),
            |c| rest.draw_ear_overlay(c, palette),
        )
        .unwrap();
    COUNT.set(0);
    for _ in 0..30 {
        rest.update(1. / 30., false);
        let _ = rest.ambient_lights();
        assert!(renderer
            .patch_overlay(&mut overlay_cache, bounds, 2., |c| {
                rest.draw_ear_overlay(c, palette)
            })
            .unwrap()
            .is_some());
    }
    assert_eq!(COUNT.get(), 0);
}

/// A run with its list open, and a question whose time runs out.
#[test]
fn the_steps_and_the_questions_of_ask_do_not_allocate() {
    use island::steps::{Ask, Step};
    let (renderer, bounds) = headless(1000, 460).unwrap();
    let mut cache = None;
    for material in [
        Material::PitchObsidian,
        Material::LightLiquidGlass,
        Material::DarkLiquidGlass,
    ] {
        let look = Look {
            material,
            ..Default::default()
        };
        let p = Palette::of(look, false);
        for asks in [false, true] {
            let mut notch = Island {
                state: State::Steps,
                ..Default::default()
            };
            for says in ["Opened Apple Music", "Searched for it", "Adding it"] {
                notch.steps.step(Step {
                    says: says.into(),
                    ..Default::default()
                })
            }
            if asks {
                let may = Ask::May {
                    no: "Keep it".into(),
                    yes: "Delete".into(),
                };
                let at = std::time::Instant::now();
                notch.steps.ask("Delete it?".into(), None, may, at, 30.)
            }
            notch.update(1., true);
            let mut draw = || {
                notch.update(1. / 60., false);
                renderer
                    .frame(&mut cache, bounds, 2., |c| notch.draw(c, p))
                    .unwrap();
            };
            // Once round with the light, so every step of it has been drawn.
            for _ in 0..120 {
                draw()
            }
            COUNT.set(0);
            for _ in 0..60 {
                draw()
            }
            assert_eq!(COUNT.get(), 0, "{material:?} {asks}");
        }
    }
}
#[test]
fn warm_live_voice_frames_do_not_allocate() {
    let (renderer, bounds) = headless(1000, 460).unwrap();
    let mut cache = None;
    for material in [Material::PitchObsidian, Material::LightLiquidGlass] {
        let p = Palette::of(
            Look {
                material,
                ..Default::default()
            },
            false,
        );
        let mut strip = Island {
            state: State::Active,
            mood: avatar::Mood::Listening,
            engine_label: "Whisper",
            context_badge: "VS Code".into(),
            energy: Some(0.14),
            spectrum: Some([0.6; 28]),
            preview_edits: vec![(1, 2), (3, 4)],
            preview_fresh: 3,
            live_preview: Some(LivePreview {
                label: "Live dictation".into(),
                style: "Clean".into(),
                text: "Connect OpenRouter to useEffect and verify".into(),
                interim: "the latest results".into(),
                streaming: true,
            }),
            ..Default::default()
        };
        strip.update(1., true);
        // The words are read, and the line under them is pressed.
        assert_eq!(strip.control(430., 70.), None);
        let style = |y: &f32| strip.control(430., *y) == Some(Control::VoiceStyle);
        assert!((0..266).map(|y| y as f32).filter(style).count() >= 24);
        for (idx, voice) in VoiceVisual::ALL.iter().enumerate() {
            strip.style_open = idx % 2 == 1;
            strip.update(1., true);
            strip.voice = *voice;
            let mut draw = || {
                strip.edit_age = 0.09;
                strip.update(1. / 60., false);
                renderer
                    .frame(&mut cache, bounds, 2., |c| strip.draw(c, p))
                    .unwrap();
            };
            draw();
            draw();
            COUNT.set(0);
            for _ in 0..30 {
                draw()
            }
            assert_eq!(COUNT.get(), 0, "{material:?} {voice:?}");
        }
    }
}
