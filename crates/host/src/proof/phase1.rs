use super::*;
mod displays;
mod motion;
mod surfaces;
use displays::*;
use motion::*;
pub(super) use motion::{browsers, handle_types};
use surfaces::*;

#[test]
fn first_layout_restores_the_profile_before_creating_surfaces() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
    let mut profile = Preferences {
        surface_overrides: false,
        material: Material::LightLiquidGlass,
        interface_style: InterfaceStyle::Focus,
        notch_width: 261,
        dock_shape: DockShape::Rectangular,
        ..Default::default()
    };
    profile.accent.hue = 166.;
    let saved = serde_json::to_vec(&profile).unwrap();
    for state in [Some(saved.as_slice()), Some(b"{".as_slice()), None] {
        let mut app = App::create(false).unwrap();
        assert!(app.screens.is_empty());
        app.first_layout(state).unwrap();
        let expected = state.map(Preferences::restore).unwrap_or_default();
        assert_eq!(app.layouts, 1);
        assert!(app.bar.writable);
        assert_eq!(app.bar.prefs, expected);
        assert_eq!(app.dock().prefs, expected);
        assert_eq!(app.island().rest_width, expected.notch_width as f32);
        let initial = (app.dock().accent, app.island().hue);
        // A later layout used to correct the initial default accent.
        app.layout().unwrap();
        assert_eq!(initial, (app.dock().accent, app.island().hue));
        assert!(app
            .search
            .cache
            .as_ref()
            .unwrap()
            .pixels()
            .iter()
            .all(|&v| v == 0));
        app.reduce = state.is_none();
        app.bar.prefs.fades = state.is_some();
        app.open(true).unwrap();
        if state.is_some() {
            assert_eq!(app.bar.reveal.x, 0.);
            app.tick(1. / 60.).unwrap();
        }
        assert!(app.bar.reveal.x > 0.);
        assert!(app
            .search
            .cache
            .as_ref()
            .unwrap()
            .pixels()
            .iter()
            .any(|&v| v != 0));
        app.finish_close();
    }
    unsafe { CoUninitialize() };
}

/// Use an isolated profile, no hotkey registrations and no hardware changes.
/// Run once per release-test process to include renderer and window creation.
#[test]
#[ignore = "creates the native desktop surfaces"]
fn profile_first_frame() {
    assert!(
        storage::portable(),
        "run from an isolated portable directory"
    );
    dpi_aware().unwrap();
    unsafe { windows::Win32::System::Ole::OleInitialize(None).unwrap() };
    let profile = Preferences {
        surface_overrides: false,
        material: Material::Graphite,
        show_clock: false,
        show_weather: false,
        notch_clock: false,
        notch_width: 261,
        dock_shape: DockShape::Rectangular,
        ..Default::default()
    };
    let saved = serde_json::to_vec(&profile).unwrap();
    let start = counter();
    let mut app = App::create(true).unwrap();
    app.first_layout(Some(&saved)).unwrap();
    let first = elapsed_ms(start);
    assert_eq!(app.layouts, 1);
    println!("saved_frame_ms={first:.3} layouts={}", app.layouts);
    assert!(!hardware::armed());
    assert_eq!(app.dock().prefs, app.bar.prefs);
    assert_eq!(app.island().rest_width, app.bar.prefs.notch_width as f32);
    assert_eq!(app.island().hue, app.bar.prefs.accent.ramp().live);
    assert_eq!(app.dock().accent, app.bar.prefs.accent.ramp().live);
    assert!(app.surface(DOCK).cache.is_some());
    assert!(app.surface(NOTCH).cache.is_some());
    // Match the first idle pass. No fade isolates the cost of drawing
    // the first visible frame once the user invokes the shortcut.
    let start = counter();
    app.rest(SEARCH).unwrap();
    println!("prepare_search_ms={:.3}", elapsed_ms(start));
    assert!(!app.search.shown);
    app.reduce = true;
    let start = counter();
    app.open(true).unwrap();
    println!("first_search_ms={:.3}", elapsed_ms(start));
    assert_eq!(app.bar.reveal.x, 1.);
    app.finish_close();
    drop(app);
    unsafe { windows::Win32::System::Ole::OleUninitialize() };
}

/// Isolate work done by the shell from the separate WebView2 process.
/// Only timings are printed. No profile is opened for writing.
#[test]
#[ignore = "reads installed applications and Settings capabilities"]
fn profile_settings_snapshot() {
    assert!(
        storage::portable(),
        "run from an isolated portable directory"
    );
    dpi_aware().unwrap();
    unsafe { windows::Win32::System::Ole::OleInitialize(None).unwrap() };
    let mut app = App::new(false).unwrap();
    let start = counter();
    app.agents.inventory = platform_win::agents::launch::Inventory::detect();
    let inventory = elapsed_ms(start);
    let start = counter();
    app.paint_settings().unwrap();
    let first = elapsed_ms(start);
    let start = counter();
    for _ in 0..20 {
        app.paint_settings().unwrap();
    }
    let steady = elapsed_ms(start) / 20.;
    println!("inventory_ms={inventory:.3} first_state_ms={first:.3} update_ms={steady:.3}");
    assert!(!app.bar.writable && !hardware::armed());
    drop(app);
    unsafe { windows::Win32::System::Ole::OleUninitialize() };
}

fn tier(s: &mut search::Search) -> Value {
    let data = s.catalog.load_full();
    let terms = [
        "code", "display", "wifi", "terminal", "sound", "dsply", "volume", "app", "chrome",
        "power", "dark", "screen", "w", "settings",
    ];
    let mut times = Vec::with_capacity(500);
    for i in 0..500 {
        let title = &data.rows[(i * 37) % data.rows.len()].title;
        let q = match i % 5 {
            0 | 1 => terms[i % terms.len()],
            2 => title,
            _ => &title[..title.floor_char_boundary(7.min(title.len()))],
        };
        let start = counter();
        s.personalized(q, 0);
        std::hint::black_box(s.enter());
        times.push(elapsed_ms(start))
    }
    distribution(times)
}
pub fn phase1(app: &mut App, out: &Path) -> AnyResult<()> {
    std::fs::create_dir_all(out)?;
    let _tray = native::Tray::new(app.win(SEARCH), &app.hotkeys.name)?;

    let start = counter();
    // Every display's Dock takes dropped files, each through its own window.
    app.take_drops();
    app.watch(Some(out));
    app.bar.files = Some(live::FileWorker::new(app.bar.prefs.clone()));
    app.scan();
    app.read_settings();
    app.finish_scan();
    let discovery_ms = elapsed_ms(start);
    app.finish_settings();
    app.sync_icons(true);
    let fresh = std::mem::take(&mut app.bar.icons.as_mut().unwrap().counts);
    app.bar.icons = Some(platform_win::icons::Cache::new(
        unsafe { GetCurrentThreadId() },
        native::ICON_READY,
        false,
        Some(out.to_owned()),
    ));
    app.bar.queue_icons();
    app.sync_icons(true);
    let explorer = app
        .bar
        .inventory
        .apps
        .iter()
        .find(|a| a.name == "File Explorer")
        .ok_or("Missing Explorer")?
        .icon
        .clone();
    let read_icon = || -> AnyResult<()> {
        platform_win::icons::extract(&explorer).ok_or("Missing Shell icon")?;
        platform_win::icons::fallback(&explorer).ok_or("Missing fallback icon")?;
        Ok(())
    };
    read_icon()?;
    app.layout()?;
    // What this PC's devices report before the proof does anything, to
    // compare with the same reading at the end.
    let (_, devices_before) = devices(app)?;
    let animations = animations(app)?;
    let ready_ms = elapsed_ms(start);

    let real = tier(&mut app.bar.search);
    let synthetic = tier(&mut search::Search::new(
        search::CatalogSnapshot::synthetic(),
    ));
    app.bar.set("");
    app.bar.reveal = Spring::new(1.);
    app.rest(2)?;

    app.open(true)?;
    app.close(false, false)?;
    pump();
    let mut warm = vec![];
    for _ in 0..50 {
        let mut msg = MSG::default();
        let t = counter();
        unsafe {
            PostThreadMessageW(GetCurrentThreadId(), WM_HOTKEY, WPARAM(1), LPARAM(0))?;
            if !GetMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY).as_bool() {
                return Err("No hotkey message".into());
            }
        }
        app.open(true)?;
        warm.push(elapsed_ms(t));
        app.close(false, false)?;
        pump()
    }
    let warm = distribution(warm);
    for _ in 0..20 {
        app.open(true)?;
        read_icon()?;
        app.rest(2)?;
        app.close(false, false)?;
        pump()
    }
    // Submit the same Direct2D popup to the hidden HWND. Do not take focus,
    // launch a process, change a setting or dispatch a destructive action.
    let popup_cycle = |app: &mut App| -> AnyResult<()> {
        app.prepare_popup(app.dock().suite_count())?;
        app.popup_key(VK_DOWN)?;
        app.paint_popup(1.)?;
        if app.popup.as_ref().is_none_or(|m| m.selected != 1) {
            return Err("Popup navigation failed".into());
        }
        app.popup_key(VK_ESCAPE)?;
        app.paint_popup(0.11)?;
        if app.popup.is_some() || app.exiting_popup.is_some() {
            return Err("Popup dismissal failed".into());
        }
        Ok(())
    };
    popup_cycle(app)?;
    let before = Stats::read()?;
    let mut samples = vec![];
    for cycle in 1..=1000 {
        popup_cycle(app)?;
        read_icon()?;
        app.open(true)?;
        // Reuse the WIC target and redraw all visible icon bitmaps each cycle.
        app.rest(2)?;
        app.close(false, false)?;
        pump();
        if cycle % 100 == 0 || cycle == 1 {
            samples.push((cycle, Stats::read()?.handles))
        }
    }
    let after = Stats::read()?;
    // Glass and previews come and go before the idle measurement, so the
    // idle figures below are the default opaque shell with both released.
    let glass = glass(app, out)?;
    println!("Glass {glass}");
    let previews = previews(app)?;
    println!("Previews {previews}");
    // Every display, a display unplugged and back a hundred times, and the
    // shell at rest with every widget listening. All of it is undone before
    // the idle measurement below, which is of the default Dock.
    let multi = displays(app)?;
    println!("Displays {multi}");
    // Exercise the busy shell before waiting for idle. This keeps the icon
    // stress loop from mixing cold shell worker startup with warm redraws
    // and includes every native surface in the final idle footprint.
    let before_trim = Stats::read()?;
    let (webview, immediate) = webview(app, out)?;
    let cache = app.bar.icons.as_ref().unwrap();
    let dock:Vec<_>=app.dock().apps.iter().map(|a|json!({"name":a.name,"running":a.windows>0,"width":a.icon.as_ref().map(|img|img.width)})).collect();
    let settings_count = app
        .bar
        .search
        .catalog
        .load()
        .rows
        .iter()
        .filter(|e| e.kind == search::Kind::Settings)
        .count();
    let (hardware_report, devices_after) = devices(app)?;
    let unchanged = untouched(&devices_before, &devices_after);
    let gates = json!({
        "animations":animations["gate"], "settings_teardown":webview["gate"],
        "liquid_glass":glass["gate"],"window_previews":previews["gate"],
        "multi_monitor":multi["gate"],"multi_monitor_reflow":multi["reflow"]["gate"],
        "independent_hover":multi["independent_hover_gate"],
        "fullscreen_per_display":multi["fullscreen_gate"],
        "dock_widgets":multi["widgets_gate"],
        "two_display_idle_ws":multi["widgets"]["idle"]["ws_gate"],
        "two_display_idle_cpu":multi["widgets"]["idle"]["cpu_gate"],
        "hardware_read":status(!devices_after.monitors.is_empty()),
        "settings_untouched":status(unchanged && !hardware::armed()),
        "settings_pages_captured":status(app.ui.captures.len()==webview_settings::PAGES.len()),
        "immediate_ws":immediate["ws_gate"],"immediate_cpu":immediate["cpu_gate"],"immediate_process":immediate["process_gate"],
        "real_tier0":status(real["p95_ms"].as_f64().unwrap()<1.),"synthetic_tier0":status(synthetic["p95_ms"].as_f64().unwrap()<1.),
        "warm":status(warm["p95_ms"].as_f64().unwrap()<15.),
        "handles":status(after.gdi<=before.gdi && after.user<=before.user && after.handles<=before.handles),
        "icons":status(fresh.extracted>=4 && cache.counts.hits>=4 && app.dock().apps.len()>=4 && app.dock().apps.iter().all(|t|t.icon.is_some())),
        "drop_preview":status(app.drop_preview()),
        "catalog":status(settings_count>=220 && app.bar.inventory.unique_apps>=4)
    });
    let report = json!({"ImmediateGpuRelease":immediate,"before_idle_trim":before_trim,"discovery":app.bar.inventory,"discovery_ms":discovery_ms,"ready_ms":ready_ms,
        "animations":animations,"webview2":webview,"settings_tabs_checked":app.ui.captures.len(),"network":app.bar.network,"quick_controls":app.bar.controls(),"audio_output":app.bar.states[7],
        "liquid_glass":glass,"window_previews":previews,"multi_monitor":multi,"hardware":hardware_report,
        "defaults":{"notch":app.bar.prefs.look(SurfaceId::Notch).material,"dock":app.bar.prefs.look(SurfaceId::Dock).material,
            "search":app.bar.prefs.look(SurfaceId::Search).material,"popups":app.bar.prefs.look(SurfaceId::Popups).material,
            "accent":app.bar.prefs.accent,"ramp":app.bar.prefs.accent.ramp()},
        "control_placement":{"notch":app.bar.placed(|c|c.notch),"search":app.bar.placed(|c|c.search),"drawer":app.bar.placed(|c|c.drawer)},"everything":files::running(),"fixed_drives":files::drives(),"settings_pages":settings_count,"controls":app.bar.states.len(),"readable_controls":app.bar.states.iter().filter(|v|*v!="Settings").count(),
        "catalog_size":app.bar.search.catalog.load().rows.len(),"icons":fresh,"disk_reload":cache.counts,"dock":dock,"tier0_real":real,"tier0_10000":synthetic,
        "warm_posted_hotkey":warm,"stress":{"cycles":1000,"popup_cycles":1000,"handle_samples":samples,"before":before,"after":after,
        "delta":{"gdi":after.gdi as i64-before.gdi as i64,"user":after.user as i64-before.user as i64,"handles":after.handles as i64-before.handles as i64}},"gates":gates});
    std::fs::write(
        out.join("phase1-report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{report}");
    images(app, out)?;
    if gates.as_object().unwrap().values().any(|v| v != "pass") {
        return Err("Phase 1 gate failed".into());
    }
    Ok(())
}
// Layered, folded ribbons. Generate at output resolution to retain the fine light ridges.
pub(crate) fn wallpaper(w: u32, h: u32) -> Image {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    let mut seed = 9321541u32;
    for j in 0..h {
        let y = j as f32 / h as f32;
        for i in 0..w {
            let x = i as f32 / w as f32;
            let u = x + 0.13 * (y * 4.2 + x * 2.).sin();
            let v = y + 0.26 * (x * 3.9 + y * 0.7).sin() - 0.13 * x;
            let a = (-((x - 0.8).powi(2) * 6. + (y - 0.15).powi(2) * 4.)).exp();
            let b = (-((x - 0.07).powi(2) * 5. + (y - 0.79).powi(2) * 3.)).exp();
            let mut rgb = [
                19. + 54. * a + 32. * b,
                19. + 30. * a + 54. * b,
                43. + 99. * a + 113. * b,
            ];
            for (k, (pos, amplitude, shade)) in [
                (0.08, 0.31, [58., 77., 177.]),
                (0.24, 0.36, [108., 79., 214.]),
                (0.39, 0.38, [90., 65., 199.]),
                (0.59, 0.34, [140., 85., 216.]),
                (0.78, 0.27, [75., 95., 210.]),
                (0.93, 0.28, [58., 119., 205.]),
            ]
            .into_iter()
            .enumerate()
            {
                let f = k as f32;
                let d = v - pos - amplitude * (u * 4.4 + f * 0.58 - 2.1).cos();
                let l = 0.52 + 0.43 * (x * 4. - f * 1.37 + y * 2.).cos();
                if d >= 0. {
                    let light = l
                        * (0.63 * (-d * 8.).exp()
                            + 0.62 * (-d * 50.).exp()
                            + 0.33 * (-d * 360.).exp());
                    let tint = [12. + a * 28., 14. + b * 23., 35. + a * 58. + b * 60.];
                    for c in 0..3 {
                        rgb[c] = tint[c] + light * shade[c]
                    }
                } else {
                    let value = (d * 16.).exp();
                    for c in 0..3 {
                        rgb[c] = rgb[c] * (1. - value * 0.54) + shade[c] * l * 0.19 * value
                    }
                }
            }
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = (seed as u8 as f32 - 128.) / 88.;
            pixels.extend([
                (rgb[2] * 0.65 + noise) as u8,
                (rgb[1] * 0.76 + noise) as u8,
                (rgb[0] * 0.72 + noise) as u8,
                255,
            ])
        }
    }
    Image {
        width: w,
        height: h,
        pixels,
    }
}
fn images(app: &mut App, out: &Path) -> AnyResult<()> {
    use avatar::Mood;
    // Only the stills use this three-window scene. The report, including the
    // real DWM thumbnail stress test, has already been written. Match the
    // three mock windows in showcase without depending on the user's desktop.
    let apps = &mut app.bar.inventory.apps;
    let run = apps
        .iter()
        .position(|a| a.can_elevate())
        .ok_or("Showcase needs a desktop app")?;
    for app in apps.iter_mut() {
        app.windows.clear()
    }
    apps[run].windows.resize(3, (0, 0));
    let id = app.bar.inventory.apps[run].id.clone();
    if app.bar.pins.position(&id).is_none() {
        app.bar.pins.0[0] = storage::DockItem::app(id.clone(), None)
    }
    let index = app.bar.pins.position(&id).unwrap() + app.dock().suite_count();
    // The stills are drawn from one display's Dock and Notch.
    let (k, n) = (app.dock_at, app.notch_at);
    // Seed one historical launch in the isolated proof session. Never persist or invoke it.
    app.bar
        .search
        .record(run as u32, "", (search::timestamp() / 86400) as u32);
    app.bar.set("");
    app.sync_icons(true);
    app.bar.update(1., true);
    app.screens[k].dock_mut().hover = Some(app.screens[k].dock_mut().center(index));
    app.screens[k].dock_mut().update(1., true);
    app.screens[n].island_mut().state = State::Active;
    app.screens[n].island_mut().elapsed = 18.;
    app.screens[n].island_mut().energy = Some(0.93);
    app.screens[n].island_mut().phase = 5.6;
    app.screens[n].island_mut().update(0., true);
    let bg = wallpaper(2880, 1620);
    let backdrop = |c: &Canvas, w, h| {
        c.image(&bg, 0., 0., w, h);
        c.fill(0., 0., w, h, 0., 0x050506, 0.46)
    };
    showcase(app, out, &bg, index)?;
    items_showcase(app, out, &bg)?;
    let p = Palette::of(Look::default(), false);
    // The defaults: Pitch Obsidian on the Notch, Pure Obsidian elsewhere.
    let pitch = app.palettes[0];
    let r = &app.renderer;
    r.png(&out.join("phase1_desktop_hero.png"), 1440, 810, |c| {
        backdrop(c, 1440., 810.);
        c.local(470., 0., 1., || app.screens[n].island_mut().draw(c, pitch));
        c.local(220., 102., 1., || app.bar.draw(c, app.palettes[2]));
        c.local((1440. - dock::WIDTH) / 2., 806. - dock::FLOOR, 1., || {
            app.screens[k]
                .dock_mut()
                .draw(c, app.palettes[1], &app.clock)
        })
    })?;
    // One shape per row, each with its own size, spacing and running mark.
    let saved = app.screens[k].dock_mut().prefs.clone();
    r.png(&out.join("phase1_dock_shapes.png"), 1030, 760, |c| {
        backdrop(c, 1030., 760.);
        for (i, shape) in DockShape::ALL.iter().enumerate() {
            let y = 28. + i as f32 * 244.;
            let prefs = &mut app.screens[k].dock_mut().prefs;
            prefs.dock_shape = *shape;
            prefs.dock_icon_size = DockIconSize::ALL[i];
            prefs.dock_spacing = DockSpacing::ALL[i];
            prefs.running_indicator = RunningIndicator::ALL[i];
            prefs.show_clock = i != 1;
            app.screens[k].dock_mut().update(1., true);
            app.screens[k].dock_mut().hover = Some(app.screens[k].dock_mut().center(index));
            app.screens[k].dock_mut().update(1., true);
            app.screens[k].dock_mut().hover = None;
            app.screens[k].dock_mut().update(0.065, false);
            c.text(
                [
                    "Standard Nook with luminous bar",
                    "Compact rectangle with tight spacing, window tabs and no clock",
                    "Large pill with airy spacing and minimal line",
                ][i],
                64.,
                y + 24.,
                640.,
                15.,
                1,
                WHITE,
            );
            c.local((1030. - dock::WIDTH) / 2., y + 18., 1., || {
                app.screens[k].dock_mut().draw(c, p, &app.clock)
            });
            if i == 0 {
                c.fill(0., y + 198., 1030., c.px, 0., WHITE, 0.28)
            }
        }
    })?;
    app.screens[k].dock_mut().prefs = saved;
    app.screens[k].dock_mut().hover = Some(app.screens[k].dock_mut().center(index));
    app.screens[k].dock_mut().update(1., true);
    r.png(
        &out.join("phase1_notch_visuals_avatar.png"),
        940,
        1210,
        |c| {
            backdrop(c, 940., 1210.);
            // The three resting styles, then one with the pointer on it.
            c.text(
                "Hardware notch, floating pill, minimal hairline and hover peek at rest",
                65.,
                53.,
                820.,
                15.,
                1,
                WHITE,
            );
            c.fill(64., 78. - c.px, 812., c.px, 0., WHITE, 0.32);
            for (i, style) in NotchStyle::ALL
                .iter()
                .chain([&NotchStyle::FloatingPill])
                .enumerate()
            {
                app.screens[n].island_mut().style = *style;
                app.screens[n].island_mut().state = State::Rest;
                app.screens[n].island_mut().hover.target =
                    (i == 3).then_some(island::Control::Expand);
                app.screens[n].island_mut().update(1., true);
                c.local(170. + i as f32 * 200. - 275., 78., 1.1, || {
                    app.screens[n].island_mut().draw(c, p)
                })
            }
            app.screens[n].island_mut().style = NotchStyle::HardwareNotch;
            app.screens[n].island_mut().hover.target = None;
            for (i, (m, style, label, y)) in [
                (Mood::Listening, VoiceVisual::Aurora, "Aurora Silk", 188.),
                (
                    Mood::Speaking,
                    VoiceVisual::Halftone,
                    "Halftone Matrix",
                    348.,
                ),
                (
                    Mood::Listening,
                    VoiceVisual::StudioBars,
                    "Studio Bars",
                    508.,
                ),
                (Mood::Thinking, VoiceVisual::Aurora, "Thinking", 658.),
                (
                    Mood::Searching,
                    VoiceVisual::StudioBars,
                    "Celestial Meridian",
                    792.,
                ),
                (Mood::Idle, VoiceVisual::Aurora, "Expanded hub", 900.),
            ]
            .into_iter()
            .enumerate()
            {
                app.screens[n].island_mut().mood = m;
                app.screens[n].island_mut().voice = style;
                app.screens[n].island_mut().state = if i == 5 {
                    State::Expanded
                } else {
                    State::Active
                };
                app.screens[n].island_mut().phase = 5.6 + i as f32 * 1.9;
                app.screens[n].island_mut().elapsed = 18. + i as f32 * 7.;
                app.screens[n].island_mut().update(0., true);
                c.text(label, 65., y - 25., 320., 15., 1, WHITE);
                c.fill(64., y - c.px, 812., c.px, 0., WHITE, 0.32);
                c.local(195., y, 1.1, || app.screens[n].island_mut().draw(c, p))
            }
        },
    )?;
    // Use real files in an isolated proof tree so captures never expose private filenames.
    let root = std::env::current_dir()?.join(out).join("Projects");
    for name in [
        "Studio/Display notes.txt",
        "Studio/Display layout.csv",
        "Shell/Display profile.json",
        "Shell/Display checklist.md",
        "Shell/Display sizes.txt",
        "Studio/Display setup.txt",
    ] {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap())?;
        if !path.exists() {
            std::fs::write(path, b"{}")?
        }
    }
    app.bar.prefs.search_scope = SearchScopePreset::Deep;
    app.bar.prefs.search_roots = vec![root];
    app.bar.files = Some(live::FileWorker::new(app.bar.prefs.clone()));
    app.bar.set("display");
    let start = now();
    let split = app.bar.search.hits.len();
    while app.bar.search.hits.len() < split + 6 && now() - start < 4. {
        std::thread::sleep(Duration::from_millis(10));
        app.receive_files();
    }
    if app.bar.search.hits.len() < split + 6 {
        return Err("Missing scoped file matches".into());
    }
    app.bar.select(split + 3);
    app.bar.update(1., true);
    app.bar.queue_icons();
    app.sync_icons(true);
    let file_icons = app
        .bar
        .rows()
        .iter()
        .filter_map(|(i, _, _)| app.bar.search.entry(app.bar.search.hits[*i].id))
        .filter(|e| {
            e.kind == search::Kind::File
                && app
                    .bar
                    .icons
                    .as_ref()
                    .unwrap()
                    .images
                    .contains_key(e.target.as_ref())
        })
        .count();
    println!(
        "Scoped search: {} files, {file_icons} visible icons",
        app.bar.search.hits.len() - split
    );
    if file_icons == 0 {
        return Err("No Windows file icons were loaded".into());
    }
    app.bar.update(1., true);
    app.bar.scrollbar = 0.65;
    app.renderer.png(
        &out.join("phase1_launcher_extended_scope.png"),
        1120,
        638,
        |c| {
            backdrop(c, 1120., 638.);
            c.local(60., 57., 1., || app.bar.draw(c, p))
        },
    )?;
    // Right-click menus on a search row and on a Dock icon. Both are drawn
    // from the real menus. Nothing is invoked.
    let name = app.bar.inventory.apps[run].name.clone();
    app.bar.set(&name);
    let row = app
        .bar
        .search
        .hits
        .iter()
        .position(|h| h.id == run as u32)
        .ok_or("Running app is missing from its own search")?;
    app.bar.select(row);
    app.bar.update(1., true);
    app.sync_icons(true);
    let top = app
        .bar
        .rows()
        .iter()
        .find(|r| r.0 == row)
        .map_or(92., |r| r.1);
    app.bar.show_menu(Some((286., top + 30.)));
    if let Some(m) = &mut app.bar.menu {
        m.selected = m.rows.len() - 1
    }
    app.bar.update(1., true);
    app.screens[k].dock_mut().hover = None;
    app.screens[k].dock_mut().update(1., true);
    let shown = app.screens[k].dock();
    let tile = &shown.apps[index - shown.suite_count()];
    let mut popup = menu::Menu::new(
        menu::app_items(&app.bar.inventory.apps[run], true, true),
        Some(index),
        tile.windows,
    );
    popup.selected = popup.rows.len() - 1;
    popup.hover = Some(popup.selected);
    popup.update(1., true);
    let dock_x = (1120. - dock::WIDTH) / 2.;
    let dock_y = 900. - dock::FLOOR;
    popup.x = dock_x + app.screens[k].dock_mut().center(index) - menu::WIDTH / 2.;
    popup.y = dock_y + app.screens[k].dock_mut().layout().top - 14. - popup.height();
    app.renderer.png(
        &out.join("phase1_launcher_context_menu.png"),
        1120,
        900,
        |c| {
            backdrop(c, 1120., 900.);
            c.local(60., 24., 1., || app.bar.draw(c, p));
            c.local(dock_x, dock_y, 1., || {
                app.screens[k].dock_mut().draw(c, p, &app.clock)
            });
            popup.draw(c)
        },
    )?;
    app.bar.dismiss_menu();
    app.bar.exiting = None;
    app.bar.set("");
    Ok(())
}
