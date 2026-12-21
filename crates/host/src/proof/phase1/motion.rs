use super::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;

pub(super) fn animations(app: &mut App) -> AnyResult<Value> {
    let mut result = json!({});
    let mut ok = true;
    for (i, name) in [(1, "dock"), (0, "notch")] {
        let mut samples = Vec::with_capacity(60);
        let mut blank = 0;
        if i == 0 {
            let island = app.island_mut();
            island.state = State::Glance;
            island.update(1., true);
            island.energy = Some(0.82);
        }
        let flips = native::STYLE_CHANGES.get();
        for frame in 0..60 {
            let start = now();
            if i == 1 {
                let at = app.dock().center(app.dock().suite_count());
                app.dock_mut().hover = (frame < 20).then_some(at);
            } else {
                let island = app.island_mut();
                island.state = if frame < 42 {
                    State::Active
                } else {
                    State::Expanded
                };
                island.mood = match frame {
                    0..=12 => avatar::Mood::Listening,
                    13..=25 => avatar::Mood::Speaking,
                    _ => avatar::Mood::Searching,
                };
            }
            let t = counter();
            if i == 1 {
                app.dock_mut().update(1. / 60., false);
            } else {
                app.island_mut().update(1. / 60., false);
            }
            app.rest(i)?;
            samples.push(elapsed_ms(t));
            if i == 0
                && !app
                    .surface(i)
                    .cache
                    .as_ref()
                    .unwrap()
                    .has_ink(app.island().size.0.x, app.island().size.1.x)
            {
                blank += 1;
            }
            pump();
            let remaining = 1. / 60. - (now() - start);
            if remaining > 0. {
                std::thread::sleep(Duration::from_secs_f64(remaining))
            }
        }
        let flips = native::STYLE_CHANGES.get() - flips;
        let mut metrics = distribution(samples);
        metrics["gwl_exstyle_flips"] = json!(flips);
        if i == 0 {
            metrics["blank_morph_frames"] = json!(blank)
        }
        metrics["scale"] = json!(app.scale(i));
        ok &= flips == 0 && blank == 0 && metrics["p95_ms"].as_f64().unwrap() < 3.;
        result[name] = metrics;
    }
    let [gentle, balanced, crisp, ultra, custom] = [
        ExitSmoothness::Gentle,
        ExitSmoothness::Balanced,
        ExitSmoothness::Crisp,
        ExitSmoothness::UltraGentle,
        ExitSmoothness::Custom,
    ]
    .map(dock::return_ms);
    ok &= (450..=600).contains(&gentle)
        && (250..=350).contains(&balanced)
        && (140..=210).contains(&crisp)
        && (680..=760).contains(&ultra)
        && (270..=330).contains(&custom);
    result["dock"]["return_90_ms"] = json!({"UltraGentle":ultra,"Gentle":gentle,"Balanced":balanced,"Crisp":crisp,"Custom_300":custom});
    result["dock"]["hover_reach"] = json!(app.dock().prefs.hover_reach);
    // Drive the real layered search HWND without activating it. Keep the
    // query and opacity through an interrupted close, then verify deferred hide.
    app.open(true)?;
    app.bar.set("display");
    app.tick(0.18)?;
    app.bar.show_menu(None);
    app.tick(0.13)?;
    app.key(VK_ESCAPE.0)?;
    app.tick(0.05)?;
    let menu_fading = app
        .bar
        .exiting
        .as_ref()
        .is_some_and(|m| m.reveal.x > 0. && m.reveal.x < 1.);
    app.tick(0.06)?;
    let menu_hidden = app.bar.exiting.is_none();
    app.close(false, false)?;
    app.tick(0.07)?;
    let mid = app.bar.reveal.x;
    let shown = unsafe { IsWindowVisible(app.win(SEARCH)).as_bool() };
    app.open(true)?;
    let reversed =
        app.bar.query == "display" && mid == app.bar.reveal.x && (0.45..0.55).contains(&mid);
    app.tick(0.18)?;
    app.close(false, false)?;
    app.tick(0.15)?;
    let hidden = unsafe { !IsWindowVisible(app.win(SEARCH)).as_bool() };
    ok &= shown && reversed && hidden && menu_fading && menu_hidden;
    result["search"] = json!({"deferred_hide":shown && hidden,"reversed":reversed,"menu_fade":menu_fading && menu_hidden});
    result["gate"] = json!(status(ok));
    app.reset_islands();
    app.dock_mut().update(1., true);
    app.layout()?;
    println!("Animations {result}");
    Ok(result)
}

// Follow only this Settings browser and its descendants. Other applications
// using Edge on the same desktop do not belong to the shell.
pub(in crate::proof) fn browsers(root: u32, known: &mut Vec<u32>) -> Result<usize> {
    unsafe {
        let snap = Process(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        Process32FirstW(snap.0, &mut p)?;
        let mut found = vec![];
        loop {
            let end = p
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(p.szExeFile.len());
            if String::from_utf16_lossy(&p.szExeFile[..end])
                .eq_ignore_ascii_case("msedgewebview2.exe")
            {
                found.push((p.th32ProcessID, p.th32ParentProcessID))
            }
            if Process32NextW(snap.0, &mut p).is_err() {
                break;
            }
        }
        loop {
            let n = known.len();
            for &(pid, parent) in &found {
                if (pid == root || known.contains(&parent)) && !known.contains(&pid) {
                    known.push(pid)
                }
            }
            if n == known.len() {
                break;
            }
        }
        Ok(found.iter().filter(|(pid, _)| known.contains(pid)).count())
    }
}
fn until(app: &mut App, condition: impl Fn(&App) -> bool) -> AnyResult<()> {
    let deadline = now() + 20.;
    while !condition(app) {
        if now() >= deadline || !app.ui.visible() {
            return Err("WebView2 did not complete the requested operation".into());
        }
        pump();
        app.settings_messages()?;
        // The proof pumps window messages only, so collect the device
        // reading here and pass it on to the page.
        app.poll_hardware();
        if app.ui.visible() && app.ui.ready && app.ui.dirty {
            app.paint_settings()?
        }
        if !condition(app) {
            native::wait(None, Some(0.05), HANDLE::default())?;
        }
    }
    Ok(())
}
/// This process's open handles counted by kernel object type, so a change in
/// the handle count can be named: a thread, a file, a registry key.
pub(in crate::proof) fn handle_types() -> std::collections::BTreeMap<String, i64> {
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryObject(
            handle: isize,
            class: u32,
            info: *mut core::ffi::c_void,
            size: u32,
            used: *mut u32,
        ) -> i32;
    }
    let mut types = std::collections::BTreeMap::new();
    // The type record opens with a counted string: its length in bytes in
    // the first two bytes, and the pointer to its text eight bytes in.
    let mut record = [0u64; 64];
    for handle in (4..0x10000isize).step_by(4) {
        let mut used = 0;
        let found = unsafe { NtQueryObject(handle, 2, record.as_mut_ptr().cast(), 512, &mut used) };
        let (chars, text) = ((record[0] & 0xffff) as usize / 2, record[1] as *const u16);
        if found < 0 || text.is_null() {
            continue;
        }
        let name = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, chars) });
        *types.entry(name).or_default() += 1
    }
    types
}
/// Further Settings visits after the measured one, to tell a leak from the
/// handles Windows moves on its own.
const REPEATS: u32 = 8;
/// Handles those visits may add in total. One leaked per visit adds nine.
const ALLOWED: u32 = 3;
pub(super) fn webview(app: &mut App, out: &Path) -> AnyResult<(Value, Value)> {
    if app.bar.writable {
        return Err("Cannot run Settings proof on persistent preferences".into());
    }
    let mut known = vec![];
    browsers(0, &mut known)?;
    app.trim_idle();
    let cold = Stats::read()?;
    let prefs = app.bar.prefs.clone();
    // First visit exercises real Svelte controls and IPC in the non-writable
    // session. Compare subsequent visits to this initialized process and
    // report the first-use delta separately.
    let first_start = counter();
    app.ui.start(Some(out))?;
    until(app, |app| app.ui.ready)?;
    let first_hydrate_ms = elapsed_ms(first_start);
    app.ui.send(json!({"exercise":true}));
    until(app, |app| {
        app.island().state == State::Active && app.island().mood == avatar::Mood::Searching
    })?;
    // The page's changes reach every display's Dock, not only the first.
    if app
        .screens
        .iter()
        .filter_map(|s| s.dock.as_ref())
        .any(|d| d.1.prefs.dock_shape != DockShape::Rectangular)
        || app.island().voice != VoiceVisual::Halftone
    {
        return Err("Svelte changes did not reach native surfaces".into());
    }
    app.island_mut().update(1., true);
    if app.island().morph.x != 1. {
        return Err("Desktop preview did not morph".into());
    }
    let first_pid = app.ui.browser;
    if browsers(first_pid, &mut known)? == 0 {
        return Err("No WebView2 processes during hydration".into());
    }
    // The Hardware page reads the devices and fetches the icons of apps
    // with sound open. Do both once here, so the measured visit is compared
    // with a process that has already done them.
    app.ui
        .send(json!({"tab":cockpit::HARDWARE_PAGE,"capture":true}));
    until(app, |app| app.ui.captures.contains(&cockpit::HARDWARE_PAGE))?;
    app.ui.captures.clear();
    app.ui.send(json!({"close":true}));
    until(app, |app| !app.ui.visible())?;
    let deadline = now() + 15.;
    while browsers(first_pid, &mut known)? > 0 && now() < deadline {
        native::wait(None, Some(0.05), HANDLE::default())?;
        pump()
    }
    if !app.ui.closed || browsers(first_pid, &mut known)? > 0 {
        return Err("First WebView2 session did not shut down".into());
    }
    app.bar.prefs = prefs;
    app.reset_islands();
    app.layout()?;
    let first_close = Stats::read()?;
    // Shell extension workers retire around 30s after icon extraction.
    // Take the baseline after that churn so released handles cannot mask
    // a leak during the measured visit.
    app.trim_idle();
    let settle = now() + 32.;
    while now() < settle {
        native::wait(None, Some(settle - now()), HANDLE::default())?;
        pump();
    }
    let before = Stats::read()?;
    let types_before = handle_types();
    println!("Settings first visit {cold:?} to {before:?}");
    let start = counter();
    app.ui.start(Some(out))?;
    until(app, |app| app.ui.ready)?;
    let hydrate_ms = elapsed_ms(start);
    let pid = app.ui.browser;
    let open = browsers(pid, &mut known)?;
    println!("Settings ready after {hydrate_ms} ms. Browser PID {pid}, processes {open}");
    for tab in 0..webview_settings::PAGES.len() {
        app.ui.send(json!({"tab":tab,"capture":true}));
        until(app, |app| app.ui.captures.contains(&tab))?;
    }
    let close = counter();
    app.ui.send(json!({"close":true}));
    until(app, |app| !app.ui.visible())?;
    let mut remaining = browsers(pid, &mut known)?;
    while remaining > 0 && elapsed_ms(close) < 15000. {
        native::wait(None, Some(0.05), HANDLE::default())?;
        pump();
        remaining = browsers(pid, &mut known)?;
    }
    let teardown_ms = elapsed_ms(close);
    let at_close = Stats::read()?;
    let immediate = idle(app, None, None)?;
    remaining = browsers(pid, &mut known)?;
    let after = Stats::read()?;
    // The baseline was taken 32 seconds after the first visit closed. Follow
    // this visit for as long, so the two samples are alike, and keep every
    // reading on the way: a leak stays, a worker Windows retires does not.
    let closed_at = now() - immediate["settle_seconds"].as_f64().unwrap_or(20.);
    let mut trail = vec![json!([0, at_close.handles]), json!([20, after.handles])];
    for seconds in [24., 28., 32.] {
        while now() < closed_at + seconds {
            native::wait(None, Some(closed_at + seconds - now()), HANDLE::default())?;
            pump();
            // The desktop loop joins a finished device reading when its
            // message arrives. This loop pumps window messages only.
            app.poll_hardware()
        }
        trail.push(json!([seconds as u32, Stats::read()?.handles]))
    }
    let settled = Stats::read()?;
    let changed = || {
        let mut types = handle_types();
        for (name, count) in &types_before {
            *types.entry(name.clone()).or_default() -= count
        }
        types.retain(|_, change| *change != 0);
        types
    };
    let one_visit = changed();
    let (ready, closed) = (app.ui.ready, app.ui.closed);
    // The report counts the pages the measured visit captured. Each repeat
    // starts a new session, so keep that list and put it back afterwards.
    // A repeat opens Settings, fills it, reads the devices and closes. It
    // captures no page, so the pictures stay the measured visit's.
    let captures = app.ui.captures.clone();
    // One visit ends a few handles up or down whatever the shell does:
    // Windows keeps and retires RPC ports, events and pool threads on its own
    // clock. A leak grows with use. So visit eight more times, settle for as
    // long as the baseline did, and compare with that same baseline.
    for _ in 0..REPEATS {
        app.ui.start(Some(out))?;
        until(app, |app| app.ui.ready)?;
        let pid = app.ui.browser;
        app.read_hardware();
        until(app, |app| app.hw_read.is_none())?;
        app.ui.send(json!({"close":true}));
        until(app, |app| !app.ui.visible())?;
        let deadline = now() + 15.;
        while browsers(pid, &mut known)? > 0 && now() < deadline {
            native::wait(None, Some(0.05), HANDLE::default())?;
            pump()
        }
        if !app.ui.closed || browsers(pid, &mut known)? > 0 {
            return Err("A repeat WebView2 session did not shut down".into());
        }
    }
    app.ui.captures = captures;
    let settle = now() + 32.;
    while now() < settle {
        native::wait(None, Some(settle - now()), HANDLE::default())?;
        pump();
        app.poll_hardware()
    }
    let repeated = Stats::read()?;
    let many_visits = changed();
    let grown = |s: &Stats| {
        [
            s.gdi.saturating_sub(before.gdi),
            s.user.saturating_sub(before.user),
            s.handles.saturating_sub(before.handles),
        ]
    };
    let (once, leaks) = (grown(&settled), grown(&repeated));
    let gate = status(
        closed
            && ready
            && open > 0
            && remaining == 0
            && after.processes == 1
            && repeated.processes == 1
            && after.ws_mib <= 45.
            && at_close.gdi <= before.gdi
            && at_close.user <= before.user
            && once[..2] == [0; 2]
            && leaks[..2] == [0; 2]
            && leaks[2] <= ALLOWED
            && immediate["cpu_100ns"] == 0,
    );
    let result = json!({"at_close":at_close,"first_open_baseline":cold,"first_close":first_close,"baseline_settle_seconds":32,"bridge_exercised":true,"gate":gate,"hydrated":ready,"first_hydrate_ms":first_hydrate_ms,"hydrate_ms":hydrate_ms,"teardown_ms":teardown_ms,
        "closed":closed,"browser_pid":pid,"webview_processes_open":open,"webview_children":remaining,
        "cpu_percent":immediate["cpu_percent"],"before":before,"after":after,
        "settled":settled,"settled_seconds":32,"handles_after_close":trail,
        "one_visit":{"gdi":once[0],"user":once[1],"handles":settled.handles as i64 - before.handles as i64,"handle_types_changed":one_visit},
        "repeat_visits":{"visits":REPEATS,"settle_seconds":32,"stats":repeated,"handles":repeated.handles as i64 - before.handles as i64,"handle_types_changed":many_visits},
        "workers_not_collected":{"hardware_read":app.hw_read.is_some(),"hardware_action":app.hw_act.is_some(),"settings_read":app.settings.is_some(),"control":app.control.is_some()},
        "leaks":{"gdi":leaks[0],"user":leaks[1],"handles":leaks[2],"visits":REPEATS + 1,"handles_allowed":ALLOWED}});
    println!("Settings teardown {result}");
    Ok((result, immediate))
}
