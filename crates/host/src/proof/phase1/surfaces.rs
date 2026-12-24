//! Proof of the surfaces added with the material engine: the glass behind
//! a surface, window previews, and what the Hardware page reads. Every step
//! here reads or draws. None changes a Windows setting, focuses a window
//! that is not the proof's own, or closes one.
use super::*;
use window_preview::{Card, Spot, Tile};
use windows::Win32::{
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, ProcessStatus::EmptyWorkingSet},
};

fn settle(seconds: f64) -> AnyResult<()> {
    let end = now() + seconds;
    while now() < end {
        native::wait(None, Some(end - now()), HANDLE::default())?;
        pump()
    }
    Ok(())
}
/// Working set with cold pages given back and the hot ones faulted in
/// again, the same way for every sample so two of them can be compared.
fn settled(app: &mut App) -> AnyResult<Stats> {
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
    app.rest(0)?;
    app.rest(1)?;
    settle(0.7)?;
    Ok(Stats::read()?)
}
/// A window of the proof's own, drawn with the shell's renderer.
fn panel(app: &App, bounds: RECT, draw: impl FnOnce(&Canvas)) -> AnyResult<(Window, Cache)> {
    unsafe {
        // The preview's class: it ignores WM_CLOSE and quits nothing.
        drop(window_preview::Previews::default());
        let win = Window(CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            windows::core::w!("STATIC"),
            windows::core::w!("Sable proof"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            None,
        )?);
        frameless(win.0);
        let mut cache = None;
        app.renderer.frame(&mut cache, bounds, 1., draw)?;
        let cache = cache.unwrap();
        cache.submit(win.0, bounds, 255)?;
        Ok((win, cache))
    }
}
/// Read back a rectangle of the composed screen. Used only over a rectangle
/// the proof has covered with its own windows.
fn grab(r: RECT) -> Option<Image> {
    unsafe {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let screen = GetDC(None);
        let dc = MemoryDc(CreateCompatibleDC(Some(screen)));
        let bitmap = Bitmap(CreateCompatibleBitmap(screen, w, h));
        let old = SelectObject(dc.0, bitmap.0.into());
        let copied = BitBlt(
            dc.0,
            0,
            0,
            w,
            h,
            Some(screen),
            r.left,
            r.top,
            SRCCOPY | CAPTUREBLT,
        )
        .is_ok();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        SelectObject(dc.0, old);
        let rows = GetDIBits(
            dc.0,
            bitmap.0,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        for p in pixels.as_chunks_mut::<4>().0 {
            p[3] = 255
        }
        (copied && rows == h).then_some(Image {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }
}
/// Mean step in brightness between neighbouring pixels along part of a row.
/// Sharp stripes score high. The same stripes through a blur score low.
fn sharpness(img: &Image, y: i32, x0: i32, x1: i32) -> f64 {
    let luma = |x: i32| {
        let i = ((y * img.width as i32 + x) * 4) as usize;
        let p = &img.pixels[i..i + 3];
        p[0] as f64 * 0.114 + p[1] as f64 * 0.587 + p[2] as f64 * 0.299
    };
    let (x0, x1) = (x0.max(0), x1.min(img.width as i32 - 1));
    if y < 0 || y >= img.height as i32 || x1 <= x0 {
        return 0.;
    }
    (x0..x1).map(|x| (luma(x + 1) - luma(x)).abs()).sum::<f64>() / (x1 - x0) as f64
}
/// Maximum RGB channel difference between two pixels in a BGRA image.
fn px_diff(a: &[u8], b: &[u8]) -> u8 {
    a[0].abs_diff(b[0])
        .max(a[1].abs_diff(b[1]))
        .max(a[2].abs_diff(b[2]))
}
/// Check that row `y` (the top edge of the Dock HWND) matches clean stripe row
/// `ref_y` across the whole width — catching any Windows 11 DWM rounded corner
/// clip or outer border outline drawn around the transparent Dock bounds.
fn dock_top_edge_clean(img: &Image, ref_y: i32) -> (bool, u8) {
    let w = img.width as usize;
    let h = img.height as i32;
    if w == 0 || ref_y < 0 || ref_y >= h {
        return (false, 255);
    }
    let mut worst = 0u8;
    for x in 0..w {
        let top = x * 4;
        let clean = (ref_y as usize * w + x) * 4;
        worst = worst.max(px_diff(
            &img.pixels[top..top + 4],
            &img.pixels[clean..clean + 4],
        ));
    }
    (worst <= 2, worst)
}
/// Check that the outer bottom, left, right, and top-corner edges of the resting
/// Notch HWND match an interior backdrop pixel from the same capture — proving
/// no Windows 11 DWM outline box, rounded corner clip, or shadow extends beyond
/// the Notch silhouette (while remaining immune to Night Light / ICC profiles).
fn notch_outer_edges_clean(img: &Image) -> (bool, u8) {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 100 || h < 48 {
        return (false, 255);
    }
    let ref_idx = ((h - 24) * w + w / 2) * 4;
    let want = &img.pixels[ref_idx..ref_idx + 4];
    let mut worst = 0u8;
    for x in 0..w {
        let bottom = ((h - 1) * w + x) * 4;
        worst = worst.max(px_diff(&img.pixels[bottom..bottom + 4], want));
    }
    for x in (0..40).chain(w - 40..w) {
        let top = x * 4;
        worst = worst.max(px_diff(&img.pixels[top..top + 4], want));
    }
    for y in 0..h {
        let left = (y * w) * 4;
        let right = (y * w + (w - 1)) * 4;
        worst = worst
            .max(px_diff(&img.pixels[left..left + 4], want))
            .max(px_diff(&img.pixels[right..right + 4], want));
    }
    (worst <= 2, worst)
}
/// Turn glass on for every surface, measure what it costs and what the
/// compositor puts behind the Dock, then turn it off and measure again.
pub(super) fn glass(app: &mut App, out: &Path) -> AnyResult<Value> {
    let saved = app.bar.prefs.clone();
    let solid = settled(app)?;
    // Sharp stripes behind the Dock. Whatever the compositor shows through
    // the glass is these stripes, so the read-back holds nothing of the
    // user's desktop.
    let b = app.bounds(DOCK);
    let (w, h) = ((b.right - b.left) as f32, (b.bottom - b.top) as f32);
    let (stripes, pixels) = panel(app, b, |c| {
        c.fill(0., 0., w, h, 0., 0xffffff, 1.);
        let mut x = 0.;
        while x < w {
            c.fill(x, 0., 4., h, 0., 0x101014, 1.);
            x += 8.
        }
    })?;
    let nb = app.bounds(NOTCH);
    let (nw, nh) = ((nb.right - nb.left) as f32, (nb.bottom - nb.top) as f32);
    const NOTCH_BG: u32 = 0x18344c;
    let (notch_bg, notch_pixels) = panel(app, nb, |c| {
        c.fill(0., 0., nw, nh, 0., NOTCH_BG, 1.);
    })?;
    unsafe {
        // Under the Dock and Notch, so each glass plate lands between the two.
        let _ = SetWindowPos(
            stripes.0,
            Some(app.win(DOCK)),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = SetWindowPos(
            notch_bg.0,
            Some(app.win(NOTCH)),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    settle(0.1)?;
    let (notch_solid_clean, notch_solid_diff) = grab(nb)
        .as_ref()
        .map_or((false, 255), notch_outer_edges_clean);
    app.bar.prefs.material = Material::LiquidGlass;
    app.bar.prefs.surface_overrides = false;
    app.layout()?;
    let plates = app.glass.as_ref().map_or(0, glass::Glass::count);
    let available = !app.glass_failed;
    let on = settled(app)?;
    let l = app.dock().layout();
    let s = app.scale(DOCK);
    let px = |v: f32| (v * s).round() as i32;
    let shot = grab(b);
    let (dock_edge_clean, dock_edge_diff) = shot.as_ref().map_or((false, 255), |img| {
        dock_top_edge_clean(img, px(l.top - 16.))
    });
    let (notch_glass_clean, notch_glass_diff) = grab(nb)
        .as_ref()
        .map_or((false, 255), notch_outer_edges_clean);
    let (inside, outside) = shot.as_ref().map_or((0., 0.), |img| {
        (
            // A band of the panel above the icons, and a band above the panel.
            sharpness(img, px(l.top + 5.), px(l.left + 30.), px(l.right - 30.)),
            sharpness(img, px(l.top - 16.), px(l.left + 30.), px(l.right - 30.)),
        )
    });
    if let Some(img) = &shot {
        let (w, h) = (img.width.div_ceil(2), img.height.div_ceil(2));
        app.renderer
            .png(&out.join("phase1_liquid_glass_live.png"), w, h, |c| {
                c.image(img, 0., 0., img.width as f32 / 2., img.height as f32 / 2.)
            })?
    }
    drop((stripes, pixels, notch_bg, notch_pixels));
    app.bar.prefs = saved.clone();
    app.layout()?;
    let torn_down = app.glass.is_none();
    let off = settled(app)?;
    // The first use loads the Windows composition runtime, which stays in
    // the process. A second round shows what each later use leaves behind.
    app.bar.prefs.material = Material::LiquidGlass;
    app.bar.prefs.surface_overrides = false;
    app.layout()?;
    let again = settled(app)?;
    let plates_again = app.glass.as_ref().map_or(0, glass::Glass::count);
    app.bar.prefs = saved;
    app.layout()?;
    let torn_down = torn_down && app.glass.is_none();
    let off_again = settled(app)?;
    // The stripes read back sharp where nothing covers them. Through the
    // glass they must be smoothed, or the compositor gave no blur.
    let blurred = outside > 20. && inside < outside * 0.35;
    let left = |a: &Stats, b: &Stats| {
        json!({"gdi":a.gdi as i64-b.gdi as i64,"user":a.user as i64-b.user as i64,
            "handles":a.handles as i64-b.handles as i64})
    };
    let leak_free = off_again.gdi <= off.gdi
        && off_again.user <= off.user
        && off_again.handles <= off.handles
        && plates_again == plates;
    let frameless_clean = dock_edge_clean && notch_solid_clean && notch_glass_clean;
    Ok(json!({
        "strategy":"Windows.UI.Composition host backdrop, one click-through plate per glass surface",
        "available":available,"plates_while_on":plates,
        "solid":solid,"glass_on":on,"after_teardown":off,
        "second_round":{"glass_on":again,"after_teardown":off_again,
            "left_behind":left(&off_again, &off)},
        "first_use_left_behind":left(&off, &solid),
        "working_set_delta_on_mib":on.ws_mib-solid.ws_mib,
        "private_delta_on_mib":on.private_mib-solid.private_mib,
        "working_set_delta_after_teardown_mib":off.ws_mib-solid.ws_mib,
        "private_delta_after_teardown_mib":off.private_mib-solid.private_mib,
        "torn_down":torn_down,
        "live_readback":{"captured":shot.is_some(),"edge_step_through_glass":inside,
            "edge_step_beside_glass":outside,"blurred":blurred,
            "dock_top_edge_clean":dock_edge_clean,"dock_top_edge_max_diff":dock_edge_diff,
            "notch_solid_edge_clean":notch_solid_clean,"notch_solid_edge_max_diff":notch_solid_diff,
            "notch_glass_edge_clean":notch_glass_clean,"notch_glass_edge_max_diff":notch_glass_diff,
            "image":"phase1_liquid_glass_live.png"},
        "capture_loops":0,"gate":status(available && plates>=2 && torn_down && leak_free && frameless_clean && off.ws_mib<=45.),
        "blur_gate":status(blurred)
    }))
}
/// Open and close a preview many times over two windows of the proof's
/// own. Each cycle registers two DWM thumbnails and releases them.
pub(super) fn previews(app: &mut App) -> AnyResult<Value> {
    // On the display of the Dock the card hangs from.
    let work = app.screens[app.dock_at].work;
    let mut demo = vec![];
    for i in 0..2 {
        let left = work.left + 60 + i * 380;
        let bounds = RECT {
            left,
            top: work.top + 90,
            right: left + 360,
            bottom: work.top + 90 + 226,
        };
        let (win, cache) = panel(app, bounds, |c| {
            c.fill(0., 0., 360., 226., 10., 0x1b1c24, 1.);
            c.fill(0., 0., 360., 30., 10., 0x2a2c38, 1.);
            c.text(
                &format!("Proof window {}", i + 1),
                14.,
                15.,
                300.,
                13.,
                1,
                WHITE,
            );
            c.fill(18., 52., 200., 12., 6., WHITE, 0.3);
            c.fill(18., 78., 290., 12., 6., WHITE, 0.16);
            c.fill(18., 104., 240., 12., 6., WHITE, 0.16)
        })?;
        unsafe {
            let _ = ShowWindow(win.0, SW_SHOWNOACTIVATE);
        }
        demo.push((win, cache))
    }
    settle(0.3)?;
    let pid = unsafe { GetCurrentProcessId() };
    let list: Vec<(usize, u32)> = demo.iter().map(|(w, _)| (w.0 .0 as usize, pid)).collect();
    // The shell's own windows are refused as untrusted on the live path.
    let refused = !list
        .iter()
        .any(|&(raw, pid)| discovery::window_ok(raw, pid));
    let (b, s) = (app.bounds(DOCK), app.scale(DOCK));
    let anchor = (
        b.left as f32 + app.dock().center(app.dock().suite_count()) * s,
        b.top as f32 + app.dock().layout().top * s,
    );
    let edges = app.bar.prefs.preview_size.edges();
    let cycle = |app: &mut App| -> AnyResult<(usize, usize)> {
        app.previews.show(
            app.dock().suite_count(),
            "Proof".into(),
            None,
            &list,
            anchor,
            work,
            s,
            edges,
            true,
        )?;
        app.previews
            .paint(&app.renderer, app.palettes[MENU], now(), 1., true)?;
        let counts = app.previews.counts();
        if let Some(p) = app.previews.place() {
            app.previews.hover(Some((p.left + 60, p.top + 70)));
            app.previews
                .paint(&app.renderer, app.palettes[MENU], now(), 0.016, true)?;
        }
        pump();
        app.previews.hide(true);
        pump();
        Ok(counts)
    };
    for _ in 0..3 {
        cycle(app)?;
    }
    let before = Stats::read()?;
    let mut live = usize::MAX;
    let mut tiles = 0;
    let mut times = vec![];
    for _ in 0..200 {
        let t = counter();
        let (thumbnails, count) = cycle(app)?;
        times.push(elapsed_ms(t));
        live = live.min(thumbnails);
        tiles = count
    }
    let after = Stats::read()?;
    app.previews.release();
    drop(demo);
    pump();
    let released = Stats::read()?;
    let leaks = [
        after.gdi as i64 - before.gdi as i64,
        after.user as i64 - before.user as i64,
        after.handles as i64 - before.handles as i64,
    ];
    let ok = leaks.iter().all(|v| *v <= 0) && live == 2 && tiles == 2 && refused;
    Ok(
        json!({"cycles":200,"windows":tiles,"live_thumbnails_each_cycle":live,
        "own_windows_refused_on_live_path":refused,
        "cycle":distribution(times),"before":before,"after":after,"after_release":released,
        "leaks":{"gdi":leaks[0],"user":leaks[1],"handles":leaks[2]},"gate":status(ok)}),
    )
}
/// What the Hardware page reads from this PC. Reads only.
pub(super) fn devices(app: &App) -> AnyResult<(Value, hardware::Hardware)> {
    let alias = app.bar.network.ethernet.as_ref().map(|e| e.name.clone());
    let start = counter();
    let hw = std::thread::spawn(move || unsafe {
        let ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let hw = hardware::read(alias.as_deref());
        if ok {
            CoUninitialize()
        }
        hw
    })
    .join()
    .map_err(|_| "Hardware read failed")?;
    let ms = elapsed_ms(start);
    let monitors: Vec<_> = hw
        .monitors
        .iter()
        .map(|m| {
            json!({"name":m.name,"detail":m.detail,"primary":m.primary,"ddc_ci":m.ddc,
            "brightness_percent":m.brightness,"probe_ms":m.probe_ms})
        })
        .collect();
    let default =
        |list: &[hardware::AudioDevice]| list.iter().find(|d| d.default).map(|d| d.name.clone());
    let report = json!({"read_ms":ms,"armed":hardware::armed(),
        "monitors":monitors,"ddc_ci_monitors":hw.monitors.iter().filter(|m|m.ddc).count(),
        "audio_outputs":hw.outputs.len(),"default_output":default(&hw.outputs),
        "audio_inputs":hw.inputs.len(),"default_input":default(&hw.inputs),
        "master_volume_percent":hw.volume,"muted":hw.muted,"microphone_muted":hw.mic_muted,
        "app_sessions":hw.sessions.len(),
        "app_session_names":hw.sessions.iter().map(|s|s.name.clone()).collect::<Vec<_>>(),
        "dark_mode":{"apps":hw.dark_apps,"windows":hw.dark_windows},
        "ethernet":app.bar.network.ethernet,"ipv4_read":hw.ipv4.is_some(),
        "wifi_present":app.bar.network.has_wifi,"battery_present":hw.has_battery});
    Ok((report, hw))
}
/// Whether anything a proof could have changed is as it was at the start.
pub(super) fn untouched(a: &hardware::Hardware, b: &hardware::Hardware) -> bool {
    let default =
        |list: &[hardware::AudioDevice]| list.iter().find(|d| d.default).map(|d| d.id.clone());
    let levels =
        |hw: &hardware::Hardware| -> Vec<_> { hw.monitors.iter().map(|m| m.brightness).collect() };
    (a.dark_apps, a.dark_windows) == (b.dark_apps, b.dark_windows)
        && a.volume == b.volume
        && a.muted == b.muted
        && a.mic_muted == b.mic_muted
        && default(&a.outputs) == default(&b.outputs)
        && default(&a.inputs) == default(&b.inputs)
        && levels(a) == levels(b)
}
/// A stand-in for a window's picture in a still, where there is no
/// compositor to scale the real one.
fn mock_window(c: &Canvas, i: usize, r: window_preview::Rect) {
    let tones = [
        (0x20222e, 0x8b7af0),
        (0x1c2530, 0x5fb4d8),
        (0x2a2130, 0xe09a6a),
    ];
    let (body, accent) = tones[i % tones.len()];
    c.fill(r.x, r.y, r.w, r.h, 0., body, 1.);
    c.fill(r.x, r.y, r.w, r.h * 0.13, 0., 0xffffff, 0.07);
    let u = r.w / 100.;
    c.fill(
        r.x + 5. * u,
        r.y + r.h * 0.24,
        24. * u,
        r.h * 0.62,
        2.,
        0xffffff,
        0.06,
    );
    c.fill(
        r.x + 34. * u,
        r.y + r.h * 0.24,
        44. * u,
        3.2 * u,
        1.6 * u,
        accent,
        0.9,
    );
    for k in 0..4 {
        c.fill(
            r.x + 34. * u,
            r.y + r.h * (0.4 + 0.12 * k as f32),
            (58. - 9. * k as f32) * u,
            2.2 * u,
            1.1 * u,
            0xffffff,
            0.22,
        )
    }
}
/// The six materials and the window previews, as stills.
pub(super) fn showcase(app: &mut App, out: &Path, bg: &Image, index: usize) -> AnyResult<()> {
    let saved = app.bar.prefs.clone();
    // The stills are drawn from one display's Dock and Notch.
    let (k, n) = (app.dock_at, app.notch_at);
    let (island, hover) = (app.island().state, app.dock().hover);
    // What the compositor would put behind a glass surface: the same
    // desktop, blurred. A still has no compositor, so this stands in.
    let soft = blurred(bg, 44);
    let (w, h) = (1440., 742.);
    let dim = |c: &Canvas| c.fill(0., 0., w, h, 0., 0x050506, 0.46);
    let under = |c: &Canvas, o: &Outline, ox: f32, oy: f32, k: f32| {
        c.local(ox, oy, k, || {
            if let Some(s) = c.shape_of(o, true) {
                c.image_in(&s, &soft, -ox / k, -oy / k, w / k, h / k);
                c.solid(&s, 0x050506, 0.46, 0.)
            }
        })
    };
    app.screens[n].island_mut().state = State::Glance;
    app.screens[n].island_mut().update(1., true);
    app.screens[k].dock_mut().previewing = true;
    app.screens[k].dock_mut().hover = Some(app.screens[k].dock().center(index));
    app.screens[k].dock_mut().update(1., true);
    let mut cells = vec![];
    for m in Material::ALL {
        app.bar.prefs.material = *m;
        app.bar.prefs.surface_overrides = false;
        app.apply_preferences();
        cells.push((
            *m,
            app.palettes[0],
            app.palettes[1],
            app.screens[n].island().hue,
            app.screens[k].dock().accent,
        ))
    }
    let (screens, clock, at) = (&mut app.screens, &app.clock, k);
    app.renderer
        .png(&out.join("phase1_materials_showcase.png"), 1440, 742, |c| {
            c.image(bg, 0., 0., w, h);
            dim(c);
            for (i, (m, notch, dock, hue, accent)) in cells.iter().enumerate() {
                let (cx, cy) = (720. * (i % 2) as f32, 14. + 242. * (i / 2) as f32);
                c.text(m.label(), cx + 36., cy + 26., 300., 15., 1, WHITE);
                c.text(
                    if m.is_glass() {
                        "Liquid Glass (simulated blur)"
                    } else {
                        "Opaque"
                    },
                    cx + 36.,
                    cy + 46.,
                    300.,
                    12.,
                    0,
                    LIGHT,
                );
                let (nx, ny) = (cx + 360. - 250., cy + 8.);
                let k = 0.6;
                let (dx, dy) = (cx + (720. - dock::WIDTH * k) / 2., cy + 86.);
                let mut island = Island {
                    state: State::Glance,
                    hue: *hue,
                    ..Default::default()
                };
                island.update(1., true);
                screens[at].dock_mut().accent = *accent;
                let shown = screens[at].dock();
                if m.is_glass() {
                    // Render each glass surface onto its own transparent layer so
                    // `punch` removes only its own drop shadow, not the blurred
                    // wallpaper stand-in beneath it.
                    under(c, &island.outline(), nx, ny, 1.);
                    if let Ok(img) = c
                        .renderer()
                        .snapshot(500., 266., 2., |sc| island.draw(sc, *notch))
                    {
                        c.image(&img, nx, ny, 500., 266.)
                    }
                    under(c, &shown.outline(), dx, dy, k);
                    if let Ok(img) =
                        c.renderer()
                            .snapshot(dock::WIDTH, dock::HEIGHT, 2. * k, |sc| {
                                shown.draw(sc, *dock, clock)
                            })
                    {
                        c.image(&img, dx, dy, dock::WIDTH * k, dock::HEIGHT * k)
                    }
                } else {
                    c.local(nx, ny, 1., || island.draw(c, *notch));
                    c.local(dx, dy, k, || shown.draw(c, *dock, clock))
                }
            }
        })?;
    app.bar.prefs = saved;
    app.apply_preferences();
    // Window previews: one window, then several with one minimized and the
    // pointer on a close button.
    let (w, h) = (1280., 560.);
    let (dx, dy) = ((w - dock::WIDTH) / 2., h - dock::FLOOR - 12.);
    let skin = app.palettes[MENU];
    let edges = app.bar.prefs.preview_size.edges();
    let shown = app.screens[k].dock();
    let tile = &shown.apps[index - shown.suite_count()];
    let (name, icon) = (tile.name.clone(), tile.icon.clone());
    let mut many = Card::new(
        name.clone(),
        icon.clone(),
        vec![
            Tile::sample("Quarterly plan", (1920, 1080), false),
            Tile::sample("Release notes", (1400, 1000), false),
            Tile::sample("Archive", (1280, 720), true),
        ],
        edges,
        w - 24.,
    );
    many.hover = Some(Spot::Close(0));
    let other = (shown.suite_count()..shown.suite_count() + shown.apps.len())
        .find(|i| *i != index && i.abs_diff(index) >= 4)
        .unwrap_or(shown.suite_count());
    let single_tile = &shown.apps[other - shown.suite_count()];
    let single = Card::new(
        single_tile.name.clone(),
        single_tile.icon.clone(),
        vec![Tile::sample(&single_tile.name, (2560, 1080), false)],
        edges,
        w - 24.,
    );
    let place = |card: &Card, tile: usize| {
        let (ax, ay) = shown.anchor(tile).unwrap_or((0., 0.));
        (
            (dx + ax - card.layout.w / 2.).clamp(12., w - 12. - card.layout.w),
            dy + ay - 10. - card.layout.h,
        )
    };
    let (mx, my) = place(&many, index);
    // Only one card is ever open. The single-window card is shown apart
    // from the Dock, at its true size, so the two do not overlap.
    let (sx, sy) = (w - 36. - single.layout.w, 98.);
    app.renderer
        .png(&out.join("phase1_dock_hover_preview.png"), 1280, 560, |c| {
            c.image(bg, 0., 0., w, h * 1.3);
            c.fill(0., 0., w, h, 0., 0x050506, 0.46);
            c.text(
                "Window previews at 240 and 184 px with a minimized window",
                36.,
                34.,
                900.,
                15.,
                1,
                WHITE,
            );
            c.text(
                "Pictures here are stand-ins. On the desktop they are live DWM thumbnails.",
                36.,
                56.,
                900.,
                12.,
                0,
                LIGHT,
            );
            c.local(dx, dy, 1., || shown.draw(c, app.palettes[DOCK], &app.clock));
            for (label, x, y) in [
                ("One window at 240 px", sx + 4., sy - 14.),
                ("Three 184 px previews, one minimized", mx + 4., my - 14.),
            ] {
                c.text(label, x, y, 420., 12., 0, LIGHT)
            }
            for (card, x, y) in [(&single, sx, sy), (&many, mx, my)] {
                let pose = window_preview::Pose::rest(card, x, y, card.layout.w / 2.);
                card.draw_base(c, skin, pose);
                card.draw_over(c, skin, pose, Some(&mock_window))
            }
        })?;
    let dock = app.screens[k].dock_mut();
    dock.previewing = false;
    dock.hover = hover;
    dock.update(1., true);
    app.screens[n].island_mut().state = island;
    app.screens[n].island_mut().update(1., true);
    Ok(())
}
