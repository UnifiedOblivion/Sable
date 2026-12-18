use super::*;
use serde_json::{json, Value};
use std::path::Path;
fn status(pass: bool) -> &'static str {
    if pass {
        "pass"
    } else {
        "fail"
    }
}
fn distribution(mut samples: Vec<f64>) -> Value {
    samples.sort_by(f64::total_cmp);
    let pick = |p: usize| samples[(p * samples.len()).div_ceil(100) - 1];
    json!({"samples":samples.len(),"p50_ms":pick(50),"p95_ms":pick(95),"p99_ms":pick(99)})
}
fn pump() {
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
}
fn gpu_frame(app: &App, hwnd: HWND, gpu: &Gpu, i: usize) -> Result<()> {
    let s = gpu.attach(&app.renderer, hwnd, app.bounds(i), app.scale(i))?;
    gpu.frame(&app.renderer, &s, app.scale(i), |c| app.draw(i, c))
}
fn idle(app: &mut App, probe: Option<HWND>, retained: Option<&Gpu>) -> AnyResult<Value> {
    let untrimmed = Stats::read()?;
    let live = app.bar.icons.is_some();
    if live {
        // Unlike the desktop loop, the proof does not normally advance frames
        // between actions. Let pending fades finish before the idle policy runs.
        // Fail an unsettled sample rather than timing a frozen animation.
        for _ in 0..180 {
            app.tick(1. / 60.)?;
            pump();
            if !app.moving() {
                break;
            }
        }
        if app.moving() {
            return Err(format!(
                "Idle sample still animating: search {}, menu {}, displays {:?}",
                app.search.motion,
                app.menu.motion,
                app.screens
                    .iter()
                    .map(|s| (
                        s.edges.moving,
                        s.dock.as_ref().is_some_and(|d| d.0.motion),
                        s.notch.as_ref().is_some_and(|n| n.0.motion)
                    ))
                    .collect::<Vec<_>>()
            )
            .into());
        }
    }
    app.trim_idle();
    if let Some(h) = probe {
        if let Some(device) = retained {
            gpu_frame(app, h, device, 1)?;
            device.retire_surfaces();
        } else {
            gpu_frame(app, h, &Gpu::new()?, 1)?
        }
    }
    // Apply the live idle policy after GPU activity. Keep the driver cost
    // visible in the report, and fault hot WIC pages back in before sampling.
    let post_gpu = Stats::read()?;
    if probe.is_some() {
        app.trim_idle();
    }
    app.rest(1)?;
    pump();
    // Give shell extension workers time to finish teardown before sampling idle CPU.
    if live {
        let deadline = now() + 3.;
        while now() < deadline {
            native::wait(None, Some(deadline - now()), HANDLE::default())?;
            pump()
        }
    }
    // Keep the process snapshot and counter collection outside the CPU interval.
    let start_cpu = cpu_time()?;
    let start = now();
    // A single 15.625 ms Windows accounting tick resolves to <0.1% over 20 s.
    let end = start + if live { 20. } else { 3. };
    while now() < end {
        native::wait(None, Some(end - now()), HANDLE::default())?;
        pump();
    }
    let elapsed = now() - start;
    let ticks = cpu_time()? - start_cpu;
    let cpu = ticks as f64 / 1e5 / elapsed;
    let after = Stats::read()?;
    Ok(
        json!({"untrimmed":untrimmed,"post_activity":post_gpu,"settle_seconds":elapsed,"cpu_100ns":ticks,"cpu_percent":cpu,"stats":after,"gpu_retained":retained.is_some(),"ws_gate":status(after.ws_mib<=45.),"cpu_gate":status(cpu<0.1),"process_gate":status(after.processes==1)}),
    )
}
fn images(app: &mut App, out: &Path) -> AnyResult<()> {
    let r = &app.renderer;
    let p = Palette::of(Look::default(), false);
    let bg = |c: &Canvas, w, h| {
        c.fill(0., 0., w, h, 0., 0x242530, 1.);
    };
    r.png(&out.join("island_states.png"), 646, 659, |c| {
        bg(c, 646., 659.);
        for (i, (label, y)) in [
            ("Rest", 51.),
            ("Glance", 145.),
            ("Active", 252.),
            ("Expanded", 385.),
        ]
        .iter()
        .enumerate()
        {
            c.transform(0., 0., 1.);
            c.text(label, 40., y - 23., 253., 14., 1, WHITE);
            c.fill(40., *y - c.px, 566., c.px, 0., WHITE, 0.2);
            c.transform(73., *y, 1.);
            let mut island = Island {
                state: island::STATES[i],
                phase: 2.4,
                energy: Some(0.68),
                controls: vec![
                    (2, "Dark Mode".into(), "On".into()),
                    (9, "Volume".into(), "68%".into()),
                    (3, "Brightness".into(), "42%".into()),
                ],
                ..Default::default()
            };
            island.update(1., true);
            island.draw(c, p)
        }
    })?;
    r.png(&out.join("dock_states.png"), 796, 436, |c| {
        bg(c, 796., 436.);
        for (i, label) in ["Resting", "Magnified"].iter().enumerate() {
            c.transform((796. - dock::WIDTH) / 2., 12. + i as f32 * 204., 1.);
            c.text(label, 205., 12., 300., 15., 1, WHITE);
            let mut dock = Dock::default();
            dock.prefs.dock_suite = DockSuiteIcons::all(true);
            dock.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
            dock.set_apps(vec![dock::Tile::default(); 5]);
            dock.hover = (i == 1).then(|| dock.center(3));
            dock.update(1., true);
            dock.draw(c, p, &app.clock)
        }
    })?;
    app.bar.states = settings::read();
    for (file, mat, query, action) in [
        (
            "launcher_obsidian.png",
            Material::PureObsidian,
            "dark",
            None,
        ),
        (
            "launcher_graphite_actions.png",
            Material::Graphite,
            "code",
            Some(1),
        ),
    ] {
        app.bar.set(query);
        if let Some(i) = action {
            app.bar.show_menu(None);
            if let Some(m) = &mut app.bar.menu {
                m.selected = i
            }
        }
        app.bar.update(1., true);
        app.bar.reveal = Spring::new(1.);
        r.png(&out.join(file), 740, 524, |c| {
            bg(c, 740., 524.);
            app.bar.draw(
                c,
                Palette::of(
                    Look {
                        material: mat,
                        ..Default::default()
                    },
                    false,
                ),
            )
        })?;
    }
    Ok(())
}
pub fn run(app: &mut App, out: &Path) -> AnyResult<()> {
    let _tray = native::Tray::new(app.win(SEARCH), &app.hotkeys.name)?;
    let startup = process_age_ms()?;
    let acrylic_accepted = backdrop(app.win(SEARCH), true, false);
    let mica_accepted = backdrop(app.win(SEARCH), true, true);
    backdrop(app.win(SEARCH), false, false);
    std::fs::create_dir_all(out)?;
    let baseline = Stats::read()?;
    let probe = native::gpu_probe()?;
    let immediate = idle(app, Some(probe.0), None)?;
    let gpu = Gpu::new()?;
    let device_only = Stats::read()?;
    let keep = idle(app, Some(probe.0), Some(&gpu))?;
    let warp = gpu.warp;
    drop(gpu);
    let mut cold = vec![];
    for _ in 0..15 {
        let start = counter();
        let gpu = Gpu::new()?;
        gpu_frame(app, probe.0, &gpu, 0)?;
        cold.push(elapsed_ms(start));
        app.rest(0)?;
        drop(gpu);
        pump();
    }
    // Exercise the launcher swap chain and handoff with a populated query.
    app.open(true)?;
    app.bar.set("terminal");
    let initial = app.bar.search.enter();
    app.key(VK_DOWN.0)?;
    app.key(VK_UP.0)?;
    if app.bar.search.enter() != initial {
        return Err("Selection did not round-trip".into());
    }
    app.key(VK_TAB.0)?;
    if app.bar.argument.is_none() {
        return Err("Tab did not enter argument mode".into());
    }
    app.key(VK_ESCAPE.0)?;
    if app.bar.argument.is_some() || !app.visible {
        return Err("Esc closed the wrong layer".into());
    }
    app.bar.reveal.step(1., 65., 0.05, false);
    gpu_frame(app, probe.0, &Gpu::new()?, 2)?;
    app.bar.reveal = Spring::new(1.);
    app.rest(2)?;
    app.close(false, false)?;
    app.tick(0.2)?;
    pump();
    let mut warm = vec![];
    for _ in 0..50 {
        let mut msg = MSG::default();
        let start = counter();
        unsafe {
            PostThreadMessageW(GetCurrentThreadId(), WM_HOTKEY, WPARAM(1), LPARAM(0))?;
            if !GetMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY).as_bool() {
                return Err("Hotkey was not delivered".into());
            }
        }
        app.open(true)?;
        warm.push(elapsed_ms(start));
        app.close(false, false)?;
        pump();
    }
    let warm = distribution(warm);
    let cold = distribution(cold);
    let mut tier = Vec::with_capacity(500);
    let data = app.bar.search.catalog.load_full();
    let cases = [
        "terminal",
        "code",
        "teams",
        "sound",
        "display",
        "screen",
        "record",
        "wifi",
        "bt",
        "dark",
        "vs",
        "pow",
        "w",
        "dev",
        "dsply",
        "settings",
        "screen capture",
        "sound mixer",
        "telegram",
        "photos",
    ];
    for i in 0..500 {
        let q = match i % 5 {
            0 | 1 => cases[(i / 5 * 2 + i % 5) % cases.len()],
            2 => &data.rows[(i * 37) % 290].title,
            3 => &data.rows[(i * 109) % 10000].title,
            _ => &data.rows[(i * 103) % 10000].title[..7],
        };
        let t = counter();
        app.bar.search.personalized(q, 0);
        std::hint::black_box(app.bar.search.enter());
        tier.push(elapsed_ms(t));
    }
    let tier = distribution(tier);
    let relevance = search::corpus(&mut app.bar.search);
    app.bar.set("");
    pump();
    let before = Stats::read()?;
    for _ in 0..1000 {
        app.open(true)?;
        app.close(false, false)?;
        pump()
    }
    let after = Stats::read()?;
    let leak_free =
        after.gdi <= before.gdi && after.user <= before.user && after.handles <= before.handles;
    let gates = json!({
"immediate_ws":immediate["ws_gate"],"immediate_cpu":immediate["cpu_gate"],"immediate_process":immediate["process_gate"],
"keepalive_ws":keep["ws_gate"],"keepalive_cpu":keep["cpu_gate"],"keepalive_process":keep["process_gate"],
"warm":status(warm["p95_ms"].as_f64().unwrap()<15.),"tier0":status(tier["p95_ms"].as_f64().unwrap()<1.),
"handles":status(leak_free),"alias":status(relevance.alias.passes(100)),"app":status(relevance.app.passes(99)),
"settings":status(relevance.settings.passes(98)),"acronym":status(relevance.acronym.passes(95)),"typo":status(relevance.typo.passes(90)),"race":status(relevance.wrong==0 && relevance.races>=500)});
    images(app, out)?;
    let elapsed = process_age_ms()?;
    let report = json!({"dwm_attributes":{"acrylic":acrylic_accepted,"mica":mica_accepted},"device_only":device_only,"before_gpu":baseline,"cold_start_ms":startup,"elapsed_ms":elapsed,"hotkey":app.hotkeys.name,"conflicts":app.hotkeys.conflicts,"adapter":if warp{"WARP"}else{"Hardware"},
"ImmediateGpuRelease":immediate,"KeepaliveGpu":keep,
"warm_posted_hotkey":warm,"cold_gpu":cold,"tier0":tier,"catalog_size":data.rows.len(),"relevance":relevance,
"stress":{"cycles":1000,"before":before,"after":after,"ws_delta_mib":after.ws_mib-before.ws_mib},
"gates":gates,"proof_deadline":status(elapsed<=15000.)});
    std::fs::write(
        out.join("phase0-report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("Cold start {startup:.3} ms. Proof {elapsed:.3} ms.");
    for key in ["ImmediateGpuRelease", "KeepaliveGpu"] {
        let r = &report[key];
        println!(
            "{key}  WS {} MiB  Private {} MiB  CPU {}%  GDI {}  USER {}  OS {}  Processes {}",
            r["stats"]["ws_mib"],
            r["stats"]["private_mib"],
            r["cpu_percent"],
            r["stats"]["gdi"],
            r["stats"]["user"],
            r["stats"]["handles"],
            r["stats"]["processes"]
        )
    }
    for key in ["warm_posted_hotkey", "cold_gpu", "tier0"] {
        let r = &report[key];
        println!(
            "{key}  p50 {}  p95 {}  p99 {} ms",
            r["p50_ms"], r["p95_ms"], r["p99_ms"]
        )
    }
    println!("Relevance {relevance:?}\nStress {before:?} -> {after:?}\nGates {gates}");
    if gates.as_object().unwrap().values().any(|v| v != "pass") || elapsed > 15000. {
        return Err("Phase 0 gate failed".into());
    }
    Ok(())
}
mod phase1;
pub use phase1::phase1;
pub(crate) use phase1::wallpaper;
mod phase2;
mod phase2b;
mod phase2c;
pub use phase2::phase2;
