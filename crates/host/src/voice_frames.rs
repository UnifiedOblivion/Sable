//! Exercise the live panel without opening a microphone or contacting a provider.
use super::*;
use avatar::Mood;
use island::LivePreview;
use voice::bands::{Analyzer, LiveSpectrum};

fn panel(mood: Mood, asking: bool) -> Island {
    let metering = matches!(mood, Mood::Listening | Mood::Speaking);
    let label = match mood {
        Mood::Speaking | Mood::Idle => "Assistant reply",
        Mood::Searching => "Web Ask",
        _ if asking => "Voice Ask",
        _ => "Live dictation",
    };
    let sentence = "Please send the design review to the team and include the notes from Monday. ";
    let mut i = Island {
        state: State::Active,
        mood,
        asking,
        live_preview: Some(LivePreview {
            label: label.into(),
            style: "Default".into(),
            text: sentence.repeat(3),
            interim: "Before Friday".into(),
            streaming: mood == Mood::Listening,
        }),
        spectrum: metering.then_some([0.; 28]),
        energy: metering.then_some(0.),
        ..Default::default()
    };
    let p = Preferences {
        voice_visual: VoiceVisual::StudioBars,
        transcript_lines: 4,
        waveform_gain: 115,
        avatar_tempo: 110,
        ..Default::default()
    };
    App::style_island(&mut i, &p, p.accent.ramp().live);
    i.update(1., true);
    i
}

/// A closed Notch that shows one agent at work, and nothing else in motion.
fn watching(mode: SignalMode) -> Island {
    let mut i = Island::default();
    let p = Preferences {
        signal_mode: mode,
        ..Default::default()
    };
    App::style_island(&mut i, &p, p.accent.ramp().live);
    i.agents.rows = [AgentSession {
        id: "one".into(),
        project: r"C:\Projects\sable".into(),
        started_at: 40,
        ..Default::default()
    }]
    .into();
    i.agents.now = 100;
    i.update(1., true);
    for _ in 0..240 {
        i.update(1. / 120., false);
    }
    i
}

#[test]
fn a_working_agent_steps_its_lights_and_turns_a_drawn_mark_smoothly() {
    // Lights are drawn in steps, so the host may skip display frames.
    let mut lights = watching(SignalMode::Matrix);
    assert!(lights.agent_ear().is_some());
    let before = lights.agents.time;
    assert!(lights.update(1. / 30., false));
    assert!(lights.ambient);
    assert!((lights.agents.time - before - 1. / 30.).abs() < 1e-4);
    // The pointer has every frame back the moment it arrives.
    lights.hover.target = Some(island::Control::Expand);
    assert!(lights.update(1. / 144., false));
    assert!(!lights.ambient);
    // The classic mark turns smoothly and keeps every frame.
    let mut mark = watching(SignalMode::Classic);
    assert!(mark.update(1. / 144., false));
    assert!(!mark.ambient);
    // Lights that hold still, and reduced motion, ask for no frames at all.
    let mut still = watching(SignalMode::Still);
    assert!(!still.update(1. / 144., false) && !still.ambient);
    assert!(!lights.update(1., true) && !lights.ambient);
}

#[test]
#[ignore = "Measures the Windows layered window path. Run alone on an interactive desktop."]
fn timed_agent_frames() -> Result<()> {
    let scale = NotchScale::Expansive.factor();
    let (renderer, bounds) = headless((500. * scale) as i32, (266. * scale) as i32)?;
    let window = native::window(false)?;
    let p = Palette::of(
        Look {
            material: Material::PitchObsidian,
            ..Default::default()
        },
        false,
    );
    for mode in [SignalMode::Matrix, SignalMode::Classic] {
        let mut i = watching(mode);
        let mut cache = None;
        let mut work = Vec::new();
        for n in 0..417 {
            let t = now();
            i.update(1. / 144., false);
            renderer.frame(&mut cache, bounds, scale, |c| {
                i.measure_preview(c);
                i.draw(c, p)
            })?;
            cache.as_ref().unwrap().submit(window.0, bounds, 255)?;
            if n >= 17 {
                work.push((now() - t) * 1000.);
            }
        }
        work.sort_by(f64::total_cmp);
        let mean = work.iter().sum::<f64>() / work.len() as f64;
        println!(
            "{mode:?} frame_ms p50={:.3} p95={:.3} mean={mean:.3}; ms of work a second at 165={:.1} 144={:.1} 28.8={:.1}",
            work[200],
            work[380],
            mean * 165.,
            mean * 144.,
            mean * 28.8
        );
    }
    Ok(())
}

#[test]
fn live_input_keeps_repainting_without_new_transcript_events() {
    for (mood, ask) in [
        (Mood::Listening, false),
        (Mood::Listening, true),
        (Mood::Speaking, true),
    ] {
        for reduce in [true, false] {
            let mut i = panel(mood, ask);
            let mut redraw = true;
            let mut changes = 0;
            let start = i.phase;
            for n in 1..=144 {
                if !redraw {
                    continue;
                }
                let level = n as f32 / 144.;
                i.spectrum = Some([level; 28]);
                i.energy = Some(level);
                let before = i.bands[4];
                redraw = i.update(1. / 144., reduce);
                changes += usize::from(before != i.bands[4]);
            }
            println!("{mood:?} ask={ask} reduce={reduce} changing meter frames={changes}/144");
            assert!(changes >= 140);
            if reduce {
                assert_eq!(i.phase, start)
            } else {
                assert!(i.phase > start)
            }
        }
    }
}

#[test]
fn real_audio_interpolates_between_packets_and_settles_after_release() {
    for mood in [Mood::Listening, Mood::Speaking] {
        let mut i = panel(mood, false);
        i.energy = Some(1.);
        i.spectrum = Some([1.; 28]);
        let mut previous = 0.;
        for _ in 0..4 {
            i.update(1. / 144., false);
            assert!(i.meter_level > previous && i.meter_level - previous < 0.25);
            previous = i.meter_level;
        }
        assert!(i.meter_level > 0.45);
        i.energy = Some(0.);
        for _ in 0..60 {
            i.update(1. / 144., false);
        }
        assert!(i.meter_level < 0.01);
        i.state = State::Rest;
        assert!(!i.update(1., true));
        assert_eq!(i.meter_level, 0.);
    }
}

#[test]
fn only_live_meters_need_frames_in_reduced_motion() {
    for mood in [Mood::Thinking, Mood::Searching, Mood::Idle] {
        let mut i = panel(mood, true);
        assert!(!i.update(1., true));
    }
    let mut i = panel(Mood::Speaking, true);
    assert!(i.update(1., true));
    i.mood = Mood::Idle;
    assert!(!i.update(1., true));
}

#[test]
fn listening_pixels_move_even_between_audio_packets() -> Result<()> {
    let (renderer, _) = headless(500, 266)?;
    let p = Palette::of(
        Look {
            material: Material::PitchObsidian,
            ..Default::default()
        },
        false,
    );
    for ask in [false, true] {
        let mut i = panel(Mood::Listening, ask);
        i.energy = Some(0.48);
        i.spectrum = Some(std::array::from_fn(|k| 0.25 + (k % 8) as f32 * 0.09));
        let mut previous: Option<Vec<u8>> = None;
        let mut changed = [0; 2];
        for _ in 0..17 {
            assert!(i.update(1. / 144., false));
            let image = renderer.snapshot(500., 266., 1., |c| {
                i.measure_preview(c);
                i.draw(c, p);
            })?;
            if let Some(prev) = &previous {
                // Avatar and Studio Bars. The state tile steps on its own
                // clock, and the caret and elapsed label can move despite a
                // frozen meter, so none of those is counted.
                for (k, (x, y, w, h)) in
                    [(28, 6, 46, 50), (82, 27, 290, 30)].into_iter().enumerate()
                {
                    changed[k] += usize::from((y..y + h).any(|row| {
                        let offset = 4 * (row * 500 + x);
                        let span = offset..offset + w * 4;
                        image.pixels[span.clone()] != prev[span]
                    }));
                }
            }
            previous = Some(image.pixels);
        }
        println!("ask={ask} avatar, waveform changed frames out of 16: {changed:?}");
        assert!(changed.iter().all(|count| *count >= 12));
    }
    Ok(())
}

#[test]
#[ignore = "Measures the Windows layered window path. Run alone on an interactive desktop."]
fn timed_voice_frames() -> Result<()> {
    let scale = NotchScale::Expansive.factor();
    let (renderer, bounds) = headless((500. * scale) as i32, (266. * scale) as i32)?;
    let window = native::window(false)?;
    let timer = Process(unsafe {
        CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )?
    });
    let mut cache = None;
    let p = Palette::of(
        Look {
            material: Material::PitchObsidian,
            ..Default::default()
        },
        false,
    );
    let spec = LiveSpectrum::new();
    let mut analyzer = Analyzer::new(48000);
    for (mood, ask) in [
        (Mood::Listening, false),
        (Mood::Listening, true),
        (Mood::Thinking, true),
        (Mood::Searching, true),
        (Mood::Speaking, true),
    ] {
        let mut i = panel(mood, ask);
        let mut work = Vec::new();
        let mut steps = Vec::new();
        let mut last = now();
        let mut packet = 0;
        for n in 0..177 {
            let t = now();
            let dt = (t - last) as f32;
            last = t;
            if matches!(mood, Mood::Listening | Mood::Speaking) && n % 2 == 0 {
                let pcm: [f32; 582] = std::array::from_fn(|j| {
                    let s = (packet * 582 + j) as f32 / 48000.;
                    (s * 1300.).sin() * (0.13 + 0.12 * (s * 19.).sin())
                });
                packet += 1;
                analyzer.push(&pcm, &spec);
                if let Some((bands, rms)) = spec.snapshot() {
                    i.spectrum = Some(bands);
                    i.energy = Some(rms);
                }
            }
            assert!(i.update(dt.min(0.018), false));
            renderer.frame(&mut cache, bounds, scale, |c| {
                i.measure_preview(c);
                i.draw(c, p)
            })?;
            cache.as_ref().unwrap().submit(window.0, bounds, 255)?;
            let elapsed = now() - t;
            if n >= 17 {
                work.push(elapsed * 1000.);
                steps.push(dt * 1000.);
            }
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            native::wait(
                Some(native::frame_interval(false) - (now() - t)),
                None,
                timer.0,
            )?;
        }
        work.sort_by(f64::total_cmp);
        steps.sort_by(f32::total_cmp);
        println!(
            "{mood:?} ask={ask} paint_ms p50={:.2} p95={:.2}, frame_interval_ms p50={:.2} p95={:.2} worst={:.2}, {:.1} submissions/s",
            work[80], work[152], steps[80], steps[152], steps[159], 160000. / steps.iter().sum::<f32>()
        );
    }
    Ok(())
}
