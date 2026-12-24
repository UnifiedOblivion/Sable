//! What the Notch keeps to as one body, whatever it shows.
use super::*;
use NotchStyle::*;

pub(super) fn player() -> Player {
    Player {
        title: "Track".into(),
        duration: 100.,
        position: 20.,
        rate: 1.,
        at: None,
        seek: true,
        buttons: [true; 3],
        ..Default::default()
    }
}

#[test]
fn two_lines_are_never_read_through_each_other() {
    assert_eq!((handover(1., true), handover(1., false)), (1., 1.));
    assert_eq!((handover(0., true), handover(0., false)), (0., 0.));
    for n in 0..=100 {
        let q = n as f32 / 100.;
        let (comes, leaves) = (handover(q, true), handover(1. - q, false));
        assert!(comes.min(leaves) < 0.1, "{q}");
        // The place is never quite empty.
        assert!(comes.max(leaves) > 0.04, "{q}");
    }
}
#[test]
fn the_ribbon_keeps_loud_consonants_at_every_gain() {
    for gain in [0.6, 1., 1.15, 2.] {
        let bar = |v| ribbon_level(mic_response(v, gain), 0.35);
        assert!(bar(0.55) < bar(0.72) && bar(0.72) < bar(0.92) && bar(0.92) < bar(1.));
        assert!(bar(1.) <= 1.);
        assert_eq!(ribbon_level(mic_response(0., gain), 0.), 0.);
    }
}
#[test]
fn acoustic_envelope() {
    let mut i = Island {
        state: State::Active,
        energy: Some(0.),
        ..Default::default()
    };
    i.update(1., true);
    assert!(i.bands.iter().all(|b| *b < 0.06));
    i.energy = Some(1.);
    i.update(0.01, false);
    assert!(i.bands.iter().all(|b| *b < 0.25));
    for _ in 0..25 {
        i.update(0.01, false);
    }
    assert!(i.bands.iter().any(|b| *b > 0.5));
    i.energy = Some(0.);
    i.update(0.01, false);
    assert!(i.bands.iter().any(|b| *b > 0.44));
    for _ in 0..150 {
        i.update(0.01, false);
    }
    assert!(i.bands.iter().all(|b| *b < 0.06));
}
#[test]
fn a_real_spectrum_drives_the_bands_directly() {
    let mut i = Island {
        state: State::Active,
        mood: Mood::Listening,
        spectrum: Some([0.; 28]),
        energy: Some(0.),
        ..Default::default()
    };
    i.update(0.1, true);
    assert!(i.bands.iter().all(|&b| b == 0.));
    assert_eq!(i.level(), 0.);

    let mut spec = [0.; 28];
    spec[14] = 0.92;
    i.spectrum = Some(spec);
    i.energy = Some(0.65);
    i.update(0.1, true);
    assert!((i.bands[14] - 0.92).abs() < 0.001);
    assert!(i.bands[0] == 0. && i.bands[27] == 0.);
    assert!((i.level() - 0.65).abs() < 0.001);

    i.mood = Mood::Speaking;
    i.energy = Some(0.42);
    i.update(0.1, true);
    assert!((i.level() - 0.42).abs() < 0.001);
    assert!((i.bands[14] - 0.92).abs() < 0.001);
}

/// Each resting style has its own shape and target, opens on hover the same
/// way and offers the same controls once open.
#[test]
fn resting_styles() {
    for (style, size, float) in [
        (HardwareNotch, (112., 24.), 0.),
        (FloatingPill, (112., 24.), 1.),
        (MinimalHairline, (64., 5.), 1.),
    ] {
        let mut i = Island {
            style,
            ..Default::default()
        };
        assert!(!i.update(1., true));
        assert_eq!((i.size.0.x, i.size.1.x, i.float.x), (size.0, size.1, float));
        assert_eq!(i.control(250., 3.), Some(Control::Expand));
        assert_eq!(i.control(250., 40.), None);
        let (b, start, path) = i.figure(size.0, size.1);
        // Attached shoulders reach past the body at the screen edge. A
        // floating Notch starts below the edge with round corners.
        assert_eq!(start.1, 6. * float);
        assert_eq!(start.0 < 250. - size.0 / 2., float == 0.);
        assert!(b <= size.1 / 2. + 1. && matches!(path[0], Line(..)));

        // It swells a little as the pointer comes near, and settles there.
        i.hover.target = Some(Control::Expand);
        for _ in 0..150 {
            i.update(0.01, false);
        }
        assert!(!i.update(0.01, false));
        let near = if style == MinimalHairline { 24. } else { 27. };
        assert_eq!((i.size.0.x, i.size.1.x), (122., near));
        i.peek = false;
        i.update(1., true);
        assert_eq!((i.size.0.x, i.size.1.x), size);

        i.state = State::Expanded;
        i.update(1., true);
        let (top, h) = (6. * float, i.panel_height());
        assert_eq!(i.control(60., 19. + top), Some(Control::Tab(0)));
        assert_eq!(i.control(452., 19. + top), Some(Control::Close));
        assert!(i.hit(250., h - 1. + top) && !i.hit(250., h + 1. + top))
    }
    // A hairline keeps a target a hand can find, and no more.
    let mut i = Island {
        style: MinimalHairline,
        ..Default::default()
    };
    i.update(1., true);
    assert!(i.hit(250., 12.) && i.hit(284., 0.));
    assert!(!i.hit(250., 17.) && !i.hit(290., 8.))
}
/// Changing the style or the state on the way never tears the outline, and
/// every change comes to rest.
#[test]
fn one_body_changes_shape_from_wherever_it_is() {
    for state in STATES {
        for (from, to) in [
            (HardwareNotch, FloatingPill),
            (FloatingPill, MinimalHairline),
            (MinimalHairline, HardwareNotch),
        ] {
            let mut i = Island {
                style: from,
                state,
                ..Default::default()
            };
            i.update(1., true);
            i.style = to;
            let mut last = i.float.x;
            let rising = to != HardwareNotch;
            for frame in 0..600 {
                if frame == 6 {
                    // As a click during the change would.
                    i.state = STATES[(state as usize + 1) % 4]
                }
                let was = (i.size.0.x, i.size.1.x);
                let moving = i.update(1. / 120., false);
                assert!((0. ..=1.).contains(&i.float.x));
                assert!(if rising {
                    i.float.x >= last
                } else {
                    i.float.x <= last
                });
                last = i.float.x;
                let (w, h) = (i.size.0.x, i.size.1.x);
                assert!(w > 40. && h > 4.);
                // No jump, however it was interrupted.
                assert!((w - was.0).abs() < 34. && (h - was.1).abs() < 24.);
                let (b, start, path) = i.figure(w, h);
                let (Line(right, _), Curve(.., corner), Line(_, side)) =
                    (path[0], path[1], path[2])
                else {
                    panic!()
                };
                assert!(start.0 < right && corner <= side + 0.001 && b > 0.);
                if !moving && i.state != State::Active {
                    break;
                }
                assert!(frame < 599 || i.state == State::Active)
            }
            assert_eq!(i.float.x, if rising { 1. } else { 0. })
        }
    }
}
/// A view on its way that is called back returns from where it is.
#[test]
fn a_change_that_is_called_back_turns_round() {
    let mut i = Island {
        state: State::Expanded,
        ..Default::default()
    };
    i.update(1., true);
    i.tab = 2;
    for _ in 0..6 {
        assert!(i.update(1. / 120., false));
    }
    let share = i.tabs.share(2);
    assert!(share > 0. && share < 1.);
    i.tab = 0;
    i.update(1. / 120., false);
    assert!((i.tabs.share(2) - share).abs() < 0.12);
    let mut frames = 0;
    while i.update(1. / 120., false) {
        frames += 1;
        assert!(frames < 600)
    }
    assert!(i.tabs.settled() && i.tabs.aim() == 0);
    assert_eq!(i.indicator.x, i.tab_cell(0).0);
    // Reduced motion is there at once.
    i.tab = 4;
    assert!(!i.update(1. / 60., true));
    assert_eq!((i.tabs.aim(), i.size.1.x), (4, i.panel_height()));
}
#[test]
fn the_line_widens_for_music_and_an_answer_settles() {
    let mut i = Island::default();
    assert!(!i.update(1., false));
    let idle = i.size.0.x;
    i.set_player(player());
    assert!(i.update(1., false));
    assert_eq!(i.target(), i.rest_size());
    assert!(!i.update(0., true));
    i.set_player(Player::default());
    for _ in 0..240 {
        i.update(1. / 60., false);
    }
    assert!(!i.update(1. / 60., false));
    assert_eq!(i.size.0.x, idle);
    i.state = State::Active;
    i.live_preview = Some(LivePreview {
        label: "Assistant reply".into(),
        ..Default::default()
    });
    i.mood = Mood::Idle;
    assert!(i.update(0.1, false));
    let before = i.reply_age;
    assert!(i.update(0.1, false));
    assert!(i.reply_age > before);
    for _ in 0..240 {
        i.update(1. / 60., false);
    }
    assert!(!i.update(1. / 60., false));
    assert_eq!(i.reply_age, 1.27);
}
/// A message holds still once it has landed. A track keeps its meter going.
#[test]
fn a_message_is_read_not_watched() {
    let mut i = Island {
        state: State::Glance,
        notice: Some("Copied 61 characters".into()),
        ..Default::default()
    };
    i.update(1., true);
    assert!(!i.update(0.01, false));
    i.notice = None;
    i.set_player(player());
    i.update(1., true);
    assert!(i.update(0.01, false) && i.ambient);
}

/// Frame cost per state on the CPU surface. Run with
/// `cargo test -p island -- --ignored --nocapture bench`.
#[test]
#[ignore]
fn bench() {
    let (r, bounds) = headless(500, 266).unwrap();
    let p = Palette::of(Look::default(), false);
    for (state, mood, voice) in [
        (State::Rest, Mood::Idle, VoiceVisual::Aurora),
        (State::Glance, Mood::Idle, VoiceVisual::Aurora),
        (State::Active, Mood::Listening, VoiceVisual::Aurora),
        (State::Active, Mood::Speaking, VoiceVisual::Halftone),
        (State::Active, Mood::Listening, VoiceVisual::StudioBars),
        (State::Active, Mood::Listening, VoiceVisual::Horizon),
        (State::Active, Mood::Listening, VoiceVisual::Ripple),
        (State::Active, Mood::Thinking, VoiceVisual::Aurora),
        (State::Active, Mood::Searching, VoiceVisual::Aurora),
        (State::Expanded, Mood::Idle, VoiceVisual::Aurora),
    ] {
        let mut island = Island {
            state,
            mood,
            voice,
            energy: Some(0.8),
            controls: vec![
                (2, "Dark Mode".into(), "On".into()),
                (9, "Volume".into(), "68%".into()),
                (11, "Ethernet".into(), "2.5 Gbps".into()),
            ],
            ..Default::default()
        };
        island.update(1., true);
        let mut cache = None;
        let mut times = vec![];
        for _ in 0..200 {
            island.update(1. / 165., false);
            let t = std::time::Instant::now();
            r.frame(&mut cache, bounds, 1., |c| island.draw(c, p))
                .unwrap();
            times.push(t.elapsed().as_secs_f64() * 1000.);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{state:?} {mood:?} {voice:?}: p50 {:.3} p95 {:.3} ms",
            times[100], times[190]
        );
    }
}
/// The same second of opening, listening, answering, searching and the Hub
/// that `docs/performance.md` times on the desktop, on each material.
#[test]
#[ignore]
fn bench_morph() {
    let (r, bounds) = headless(500, 266).unwrap();
    for material in [
        Material::PitchObsidian,
        Material::DarkLiquidGlass,
        Material::LightLiquidGlass,
    ] {
        let look = Look {
            material,
            ..Default::default()
        };
        let p = Palette::of(look, true);
        let (mut times, mut cache) = (vec![], None);
        for _ in 0..5 {
            let mut island = Island {
                state: State::Glance,
                ..Default::default()
            };
            island.update(1., true);
            island.energy = Some(0.82);
            for frame in 0..60 {
                island.state = if frame < 42 {
                    State::Active
                } else {
                    State::Expanded
                };
                island.mood = match frame {
                    0..=12 => Mood::Listening,
                    13..=25 => Mood::Speaking,
                    _ => Mood::Searching,
                };
                let t = std::time::Instant::now();
                island.update(1. / 60., false);
                r.frame(&mut cache, bounds, 1., |c| island.draw(c, p))
                    .unwrap();
                times.push(t.elapsed().as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        println!(
            "morph {material:?}: p50 {:.3} p95 {:.3} ms",
            times[150], times[285]
        );
    }
}

/// Drawing only the piece that moves gives the frame a whole drawing would,
/// at every scale, material and style, for an agent and for music.
#[test]
fn the_patch_and_the_skip_are_pixel_identical() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let size = |n: f32| (n * scale).round() as i32;
        let (r, bounds) = headless(size(500.), size(266.)).unwrap();
        for &(material, style, full, mode) in &[
            (
                Material::PitchObsidian,
                HardwareNotch,
                false,
                SignalMode::Matrix,
            ),
            (
                Material::DarkLiquidGlass,
                FloatingPill,
                false,
                SignalMode::Matrix,
            ),
            (
                Material::LightLiquidGlass,
                FloatingPill,
                true,
                SignalMode::Matrix,
            ),
            (
                Material::DarkLiquidGlass,
                HardwareNotch,
                true,
                SignalMode::Classic,
            ),
        ] {
            for music in [false, true] {
                let what = format!("{scale} {material:?} {style:?} {full} {mode:?} {music}");
                let look = Look {
                    material,
                    ..Default::default()
                };
                let p = Palette::of(look, true);
                let prefs = Preferences {
                    signal_mode: mode,
                    ..Default::default()
                };
                let mut i = Island {
                    style,
                    signal: SignalStyle::from_prefs(&prefs, VIOLET),
                    ..Default::default()
                };
                if full {
                    i.readout = Readout {
                        time: "12:45 PM".into(),
                        sky: Some(WeatherSky::ClearDay),
                        temp: "72°".into(),
                        ..Default::default()
                    }
                }
                if music {
                    i.set_player(player())
                } else {
                    i.agents.rows = std::sync::Arc::from([AgentSession {
                        state: AgentStatus::Working,
                        host: AgentHost::T3Code,
                        ..Default::default()
                    }]);
                }
                i.play_age = 1.;
                i.update(1., true);
                assert!(i.update(1. / 30., false));
                assert!(i.ambient_ear_only, "{what}");
                let patch = i.ear_patch().unwrap();
                let (mut whole, mut parts) = (None, None);
                r.frame(&mut whole, bounds, scale, |c| i.draw(c, p))
                    .unwrap();
                r.frame_with_overlay(
                    &mut parts,
                    bounds,
                    scale,
                    patch,
                    |c| i.draw_ear_base(c, p),
                    |c| i.draw_ear_overlay(c, p),
                )
                .unwrap();
                let same = |a: &Option<Cache>, b: &Option<Cache>| {
                    a.as_ref().unwrap().pixels() == b.as_ref().unwrap().pixels()
                };
                assert!(same(&whole, &parts), "first {what}");
                let mut last = i.ambient_lights();
                for step in 0..32 {
                    assert!(i.update(1. / 60., false));
                    assert!(i.ambient_ear_only);
                    r.frame(&mut whole, bounds, scale, |c| i.draw(c, p))
                        .unwrap();
                    let lights = i.ambient_lights();
                    if lights.is_none() || lights != last {
                        last = lights;
                        let dirty = r
                            .patch_cycle(&mut parts, bounds, scale, lights, |c| {
                                i.draw_ear_overlay(c, p)
                            })
                            .unwrap();
                        assert!(dirty.is_some());
                    }
                    assert!(same(&whole, &parts), "step {step} {what}");
                }
            }
        }
    }
}
