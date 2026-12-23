//! What the surfaces cost while agents are at work.
use super::tests::working;
use super::*;
use std::sync::Arc;

fn thread_cpu_100ns() -> u64 {
    let (mut c, mut e, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u);
    }
    let f = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    f(k) + f(u)
}
fn sleep_until(timer: HANDLE, seconds: f64) {
    if seconds <= 0. {
        return;
    }
    let due = -((seconds * 1e7) as i64).max(1);
    unsafe {
        let _ = SetWaitableTimer(timer, &due, 0, None, None, false);
        let _ = WaitForSingleObject(timer, INFINITE);
    }
}
fn make_dock(mode: SignalMode, icon: &Arc<Image>) -> Dock {
    let mut d = Dock::default();
    d.prefs.signal_mode = mode;
    d.prefs.dock_suite = DockSuiteIcons::all(true);
    d.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
    let mut apps: Vec<dock::Tile> = (0..11)
        .map(|i| dock::Tile {
            id: format!("app-{i}"),
            name: format!("Application {i}"),
            icon: Some(icon.clone()),
            windows: usize::from(i % 2 == 0),
            ..Default::default()
        })
        .collect();
    apps.insert(
        3,
        dock::Tile {
            id: "t3".into(),
            name: "T3 Code".into(),
            icon: Some(icon.clone()),
            windows: 1,
            ..Default::default()
        },
    );
    d.set_apps(apps);
    d.agents = Arc::from([AgentSession {
        state: AgentStatus::Working,
        host: AgentHost::T3Code,
        ..Default::default()
    }]);
    d.update(1., true);
    d
}
fn make_notch(mode: SignalMode) -> Island {
    let prefs = Preferences {
        signal_mode: mode,
        ..Default::default()
    };
    let mut n = Island {
        state: State::Rest,
        signal: SignalStyle::from_prefs(&prefs, VIOLET),
        ..Default::default()
    };
    n.agents.rows = Arc::from([AgentSession {
        state: AgentStatus::Working,
        host: AgentHost::T3Code,
        ..Default::default()
    }]);
    n.update(1., true);
    n
}

/// Dual-display 144 Hz ambient-agent CPU benchmark: compares full-surface
/// software WIC repaints (v0.4.2 and 3bbc8ae) against quantized LED skip +
/// dirty-rect overlay patching on the real Dock, Notch, and Side Notch.
/// Run with:
/// `cargo test --release --locked -p sable --bin sable -- --ignored --nocapture bench_ambient_cpu`
#[test]
#[ignore]
fn bench_ambient_cpu() {
    let (r, dock_b) = headless(dock::WIDTH as i32, dock::HEIGHT as i32).unwrap();
    let notch_b = RECT {
        left: 0,
        top: 0,
        right: 500,
        bottom: 266,
    };
    let side_b = RECT {
        left: 0,
        top: 0,
        right: W as i32,
        bottom: TALLEST as i32,
    };
    let icon = Arc::new(
        r.snapshot(48., 48., 1., |c| c.brand(Brand::T3Code, 0., 0., 48.))
            .unwrap(),
    );
    let timer = unsafe {
        CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
        .unwrap()
    };
    // The name, the material, the lights, whether the Side Notch is there,
    // and whether only what moves is drawn.
    use Material::{DarkLiquidGlass as Glass, PitchObsidian as Solid};
    use SignalMode::{Classic, Matrix};
    let cases = [
        ("v042_solid_full", Solid, Matrix, false, false),
        ("v042_glass_full", Glass, Matrix, false, false),
        ("3bbc8ae_solid_full", Solid, Matrix, true, false),
        ("3bbc8ae_glass_full", Glass, Matrix, true, false),
        ("fixed_solid_matrix", Solid, Matrix, true, true),
        ("fixed_glass_matrix", Glass, Matrix, true, true),
        ("cycle_glass_matrix", Glass, Matrix, true, true),
        ("fixed_glass_classic", Glass, Classic, true, true),
    ];

    for (label, material, mode, with_side, optimized) in cases {
        let reuse = label == "cycle_glass_matrix";
        let look = Look {
            material,
            ..Default::default()
        };
        let p = Palette::of(look, true);
        let side_skin = p.reading_surface();
        let mut docks = [make_dock(mode, &icon), make_dock(mode, &icon)];
        let mut notches = [make_notch(mode), make_notch(mode)];
        let mut side = working(2);
        let mut dock_c = [None, None];
        let mut notch_c = [None, None];
        let mut side_c = None;
        let mut dock_lights = [None, None];
        let mut notch_lights = [None, None];
        let mut side_breath = None;

        // Warm up all surfaces once before timing.
        for k in 0..2 {
            docks[k].update(1. / 144., false);
            notches[k].update(1. / 28.8, false);
            if optimized {
                let dp = docks[k].badge_patch(1.).unwrap();
                r.frame_with_overlay(
                    &mut dock_c[k],
                    dock_b,
                    1.,
                    dp,
                    |c| docks[k].draw_badge_base(c, p, "12:45 PM"),
                    |c| docks[k].draw_badge_overlay(c, p),
                )
                .unwrap();
                dock_lights[k] = docks[k].badge_lights();
                let np = notches[k].ear_patch().unwrap();
                r.frame_with_overlay(
                    &mut notch_c[k],
                    notch_b,
                    1.,
                    np,
                    |c| notches[k].draw_ear_base(c, p),
                    |c| notches[k].draw_ear_overlay(c, p),
                )
                .unwrap();
                notch_lights[k] = notches[k].ambient_lights();
            } else {
                r.frame(&mut dock_c[k], dock_b, 1., |c| {
                    docks[k].draw(c, p, "12:45 PM")
                })
                .unwrap();
                r.frame(&mut notch_c[k], notch_b, 1., |c| notches[k].draw(c, p))
                    .unwrap();
            }
        }
        if with_side {
            if optimized {
                r.frame_with_overlay(
                    &mut side_c,
                    side_b,
                    1.,
                    side.overlay_box(),
                    |c| side.draw_base(c, side_skin, VIOLET),
                    |c| side.draw_overlay(c, side_skin, VIOLET),
                )
                .unwrap();
                side_breath = Some(side.marks());
            } else {
                r.frame(&mut side_c, side_b, 1., |c| side.draw(c, side_skin, VIOLET))
                    .unwrap();
            }
        }

        // Let WARP worker threads settle briefly before sampling.
        std::thread::sleep(Duration::from_millis(250));
        let proc0 = cpu_time().unwrap();
        let main0 = thread_cpu_100ns();
        let t0 = now();
        let mut next_tick = t0;
        let mut side_acc = 0.0_f64;
        let notch_every = if mode == Matrix { 5usize } else { 1 };
        let (mut full_draws, mut patch_draws, mut skips) = (0usize, 0usize, 0usize);

        let ticks = 144 * 5; // 5.0 seconds at 144 Hz
        for step in 0..ticks {
            next_tick += 1. / 144.;
            sleep_until(timer, next_tick - now());
            for k in 0..2 {
                docks[k].update(1. / 144., false);
                if optimized {
                    let lights = docks[k].badge_lights();
                    if lights.is_some() && dock_lights[k] == lights {
                        skips += 1;
                    } else {
                        let key = lights.filter(|_| reuse);
                        r.patch_cycle(&mut dock_c[k], dock_b, 1., key, |c| {
                            docks[k].draw_badge_overlay(c, p)
                        })
                        .unwrap();
                        dock_lights[k] = lights;
                        patch_draws += 1;
                    }
                } else {
                    r.frame(&mut dock_c[k], dock_b, 1., |c| {
                        docks[k].draw(c, p, "12:45 PM")
                    })
                    .unwrap();
                    full_draws += 1;
                }
                if step % notch_every != 0 {
                    continue;
                }
                notches[k].update(notch_every as f32 / 144., false);
                if optimized {
                    let lights = notches[k].ambient_lights();
                    if lights.is_some() && notch_lights[k] == lights {
                        skips += 1;
                    } else {
                        let key = lights.filter(|_| reuse);
                        r.patch_cycle(&mut notch_c[k], notch_b, 1., key, |c| {
                            notches[k].draw_ear_overlay(c, p)
                        })
                        .unwrap();
                        notch_lights[k] = lights;
                        patch_draws += 1;
                    }
                } else {
                    r.frame(&mut notch_c[k], notch_b, 1., |c| notches[k].draw(c, p))
                        .unwrap();
                    full_draws += 1;
                }
            }
            side_acc += 1. / 144.;
            if !with_side || side_acc < 1. / 30. {
                continue;
            }
            side.breathe(side_acc as f32, false);
            side_acc = 0.;
            if optimized {
                let marks = Some(side.marks());
                if side_breath == marks {
                    skips += 1;
                } else {
                    let key = marks.filter(|_| reuse);
                    r.patch_cycle(&mut side_c, side_b, 1., key, |c| {
                        side.draw_overlay(c, side_skin, VIOLET)
                    })
                    .unwrap();
                    side_breath = marks;
                    patch_draws += 1;
                }
            } else {
                r.frame(&mut side_c, side_b, 1., |c| side.draw(c, side_skin, VIOLET))
                    .unwrap();
                full_draws += 1;
            }
        }
        let wall = now() - t0;
        let proc_s = (cpu_time().unwrap() - proc0) as f64 / 1e7;
        let main_s = (thread_cpu_100ns() - main0) as f64 / 1e7;
        let pool_s = (proc_s - main_s).max(0.);
        let stats = Stats::read().unwrap();
        println!(
            "{label:20} wall={wall:.2}s total={:.3}c (main={:.3}c pool={:.3}c) full={full_draws:4} patch={patch_draws:4} skip={skips:4} ws={:.1}MiB",
            proc_s / wall,
            main_s / wall,
            pool_s / wall,
            stats.ws_mib
        );
    }
    unsafe {
        let _ = CloseHandle(timer);
    }
}

/// What a panel left open costs: five agents at work, fifteen steps a second,
/// as only what moves is drawn and as all of it would be.
/// `cargo test --locked -p sable --bin sable -- --ignored --nocapture bench_open_panel`
#[test]
#[ignore]
fn bench_open_panel() {
    let bounds = RECT {
        left: 0,
        top: 0,
        right: W as i32,
        bottom: TALLEST as i32,
    };
    let (r, _) = headless(16, 16).unwrap();
    for style in [
        InterfaceStyle::Sable,
        InterfaceStyle::Dither,
        InterfaceStyle::Focus,
    ] {
        let (skin, prefs) = sheets::skin(Material::DarkLiquidGlass, style);
        let mut n = working(5);
        sheets::dress(&mut n, &skin, &prefs);
        for item in &mut n.items {
            item.doing = "Reading the renderer".into()
        }
        n.turn_to(SideView::Live);
        n.lay();
        super::tests::settle(&mut n);
        let mut cache = None;
        r.frame_with_overlay(
            &mut cache,
            bounds,
            1.,
            n.overlay_box(),
            |c| n.draw_base(c, skin, VIOLET),
            |c| n.draw_overlay(c, skin, VIOLET),
        )
        .unwrap();
        let steps = 90;
        let start = thread_cpu_100ns();
        for _ in 0..steps {
            n.breathe(1. / 15., false);
            r.patch_overlay(&mut cache, bounds, 1., |c| n.draw_overlay(c, skin, VIOLET))
                .unwrap();
        }
        let patch = (thread_cpu_100ns() - start) as f64 / 1e4 / steps as f64;
        let start = thread_cpu_100ns();
        for _ in 0..steps {
            n.breathe(1. / 15., false);
            r.frame(&mut cache, bounds, 1., |c| n.draw(c, skin, VIOLET))
                .unwrap();
        }
        let full = (thread_cpu_100ns() - start) as f64 / 1e4 / steps as f64;
        println!("{style:?}: {patch:.2} ms a step for what moves, {full:.2} ms for all");
    }
}
