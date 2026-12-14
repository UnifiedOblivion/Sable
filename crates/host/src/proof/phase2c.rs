//! Proof of Phase 2C:
//! - 2C.1: Out-of-process Screen Recorder (`--record-host`, Media Foundation H.264 MP4,
//!   2 processes while recording -> 1 process on exit, valid `ftyp`+`moov` boxes,
//!   `Kind::Clip` in Shelf & Tier 0 Search, 0 leaked handles).
//! - 2C.2: On-demand WebView2 Screenshot Annotation Editor (`--editor-host`, live canvas
//!   annotations + `phase2c_annotation_editor.png` capture + composited PNG `Save to Shelf`
//!   roundtrip with `parent` link + complete `N -> 0` WebView2 teardown).
//! - 2C.3: Active Notch Live Dictation Preview Strip, all 5 Cleanup Styles, Deepgram
//!   secret isolation, and read-only ScreenCut & Vellum fixture importers (0 mutations on
//!   source fixtures, 0 duplicates on re-import, strict `D:` refusal).

use super::*;
use artifacts::{
    import::{self, VellumFixtureRow},
    Kind as Made, Store,
};
use launcher::Hit;
use menu::Action;
use platform_win::preferences::CleanupStyle;
use std::path::{Path, PathBuf};

fn held(before: &Stats, after: &Stats) -> bool {
    after.gdi <= before.gdi && after.user <= before.user && after.handles <= before.handles
}

fn rest(app: &mut App, seconds: f64) -> AnyResult<()> {
    let end = now() + seconds;
    while now() < end {
        native::wait(None, Some((end - now()).min(0.05)), HANDLE::default())?;
        pump();
        app.shelf_tick(0.)?;
        app.voice_tick(now());
        app.record_messages();
        app.editor_messages()?;
    }
    Ok(())
}

fn settled(app: &mut App, before: &Stats, seconds: f64) -> AnyResult<Stats> {
    let end = now() + seconds;
    loop {
        rest(app, 0.25)?;
        let after = Stats::read()?;
        if held(before, &after) || now() > end {
            return Ok(after);
        }
    }
}

fn quiet(app: &mut App) -> AnyResult<()> {
    let end = now() + 12.;
    loop {
        pump();
        app.shelf_tick(0.)?;
        app.record_messages();
        app.editor_messages()?;
        if shelf::workers() == 0 && capture::ocr::workers() == 0 {
            return Ok(());
        }
        if now() > end {
            return Err("Shelf worker did not settle".into());
        }
        native::wait(None, Some(0.02), HANDLE::default())?;
    }
}

fn drawn(
    renderer: &Renderer,
    out: &Path,
    w: u32,
    h: u32,
    draw: impl FnOnce(&Canvas),
) -> AnyResult<Image> {
    let file = out.join("phase2c-draw.tmp.png");
    renderer.png(&file, w, h, draw)?;
    let img = render::decode_png(&std::fs::read(&file)?).ok_or("Could not decode drawn image")?;
    let _ = std::fs::remove_file(&file);
    Ok(img)
}

fn snapshot_tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(bytes) = std::fs::read(&p) {
                let rel = p.strip_prefix(base).unwrap_or(&p).to_path_buf();
                out.push((rel, bytes));
            }
        }
    }
    walk(root, root, &mut files);
    files
}

// ---- 2C.1: Out-of-process Screen Recorder (`--record-host`) ----

pub(super) fn recorder_proof(app: &mut App, stage_rect: capture::Rect) -> AnyResult<(Value, u64)> {
    // Warm-up + discard cycle first: verifies Cancel (`save = false`) leaves zero
    // artifact behind AND settles first-use Windows process/pipe pool handles before
    // measuring steady-state handle delta (matching captures() and mic_and_fft()).
    let count_before_cancel = app.bar.shelf.store.as_ref().map_or(0, Store::len);
    app.start_recording(stage_rect, true)?;
    let warm_deadline = now() + 10.0;
    while !app.recorder.is_started() && app.recorder.is_active() && now() < warm_deadline {
        native::wait(None, Some(0.02), HANDLE::default())?;
        pump();
        app.record_messages();
    }
    app.stop_recording(false);
    let warm_end = now() + 10.0;
    while (app.recorder.is_active() || record_host::active_readers() > 0) && now() < warm_end {
        native::wait(None, Some(0.02), HANDLE::default())?;
        pump();
        app.record_messages();
    }
    let warm_exit = now() + 8.0;
    while Stats::read()?.processes > 1 && now() < warm_exit {
        rest(app, 0.05)?;
    }
    let cancel_clean = app.bar.shelf.store.as_ref().map_or(0, Store::len) == count_before_cancel
        && !app.recorder.is_active()
        && record_host::active_readers() == 0;
    app.end_notice();
    app.island_state(State::Rest);
    rest(app, 1.0)?;

    let before = Stats::read()?;
    let types_before = phase1::handle_types();

    app.start_recording(stage_rect, true)?;
    let start_deadline = now() + 10.0;
    while !app.recorder.is_started() && app.recorder.is_active() && now() < start_deadline {
        native::wait(None, Some(0.02), HANDLE::default())?;
        pump();
        app.record_messages();
    }
    let started_ok = app.recorder.is_started() && app.recorder.is_active();
    let notch_recording = app.island().recording && app.island().state == State::Active;
    let during_stats = Stats::read()?;
    let two_processes_while_recording = during_stats.processes == 2;

    // Record ~1.6 s of live frames from the proof's test stage window.
    rest(app, 1.6)?;
    app.stop_recording(true);

    let finish_deadline = now() + 15.0;
    while (app.recorder.is_active() || record_host::active_readers() > 0) && now() < finish_deadline
    {
        native::wait(None, Some(0.02), HANDLE::default())?;
        pump();
        app.record_messages();
    }

    // Allow child process teardown to finish cleanly before measuring recorder handle delta.
    let exit_deadline = now() + 8.0;
    while Stats::read()?.processes > 1 && now() < exit_deadline {
        rest(app, 0.1)?;
    }
    app.end_notice();
    app.island_state(State::Rest);
    app.trim_idle();

    let after = settled(app, &before, 10.)?;
    let types_after = phase1::handle_types();
    let mut moved = serde_json::Map::new();
    for (name, n) in &types_after {
        let d = n - types_before.get(name).copied().unwrap_or(0);
        if d != 0 {
            moved.insert(name.clone(), json!(d));
        }
    }
    let one_process_after = after.processes == 1 && record_host::active_readers() == 0;
    let handles_ok = held(&before, &after);

    let clip_id = app
        .recorder
        .last_saved_id
        .ok_or_else(|| format!("Recorder did not save clip: {:?}", app.recorder.last_error))?;
    let clip = app
        .bar
        .shelf
        .get(clip_id)
        .cloned()
        .ok_or("Saved clip missing from artifact store")?;
    let clip_path = clip.file.clone().ok_or("Clip has no file path")?;
    let mp4_bytes = std::fs::read(&clip_path)?;
    let (has_ftyp, has_moov) = capture::record::inspect_mp4_boxes(&mp4_bytes);
    let thumb_exists = clip_path
        .parent()
        .is_some_and(|d| d.join("thumb.png").is_file());
    let mp4_valid = has_ftyp
        && has_moov
        && mp4_bytes.len() > 2048
        && clip.kind == Made::Clip
        && clip.w >= 64
        && clip.h >= 64
        && clip.dur_ms >= 500
        && files::allowed(&clip_path);

    // Verify Clip appears in Tier 0 Search with duration/resolution/Open/Copy/Reveal preview.
    app.open(true)?;
    app.bar.preview = true;
    app.bar.set("recording");
    let hit_idx = app.bar.search.hits.iter().enumerate().find_map(|(i, h)| {
        let e = app.bar.search.entry(h.id)?;
        (app.bar.artifact(e)?.id == clip_id).then_some(i)
    });
    let mut preview_ok = false;
    let mut clip_buttons_ok = false;
    if let Some(i) = hit_idx {
        app.bar.select(i);
        app.tick(0.016)?;
        quiet(app)?;
        preview_ok = app
            .bar
            .shelf
            .preview
            .as_ref()
            .is_some_and(|p| p.0 == clip_id);
        clip_buttons_ok = [
            (594., Hit::Button(Action::Primary)),
            (707., Hit::Button(Action::CopyItem)),
            (825., Hit::Button(Action::Location)),
        ]
        .iter()
        .all(|(x, hit)| app.bar.hit(*x + 30., 385.) == Some(*hit));
    }
    app.close(false, false)?;
    app.tick(1.)?;
    app.end_notice();
    app.island_state(State::Rest);
    app.trim_idle();

    let record_keys = [
        app.hotkeys
            .key(HotkeyAction::RecordRegion)
            .unwrap_or_default()
            .to_owned(),
        app.hotkeys
            .key(HotkeyAction::RecordScreen)
            .unwrap_or_default()
            .to_owned(),
    ];
    let hotkeys_ok = record_keys.iter().all(|k| !k.is_empty());

    let report = json!({
        "cancel_discard_clean": cancel_clean,
        "started": started_ok,
        "notch_recording_state": notch_recording,
        "processes_while_recording": during_stats.processes,
        "processes_after_stop": after.processes,
        "active_readers_after": record_host::active_readers(),
        "clip_id": clip_id,
        "clip_size_bytes": mp4_bytes.len(),
        "clip_dims": [clip.w, clip.h],
        "clip_dur_ms": clip.dur_ms,
        "mp4_ftyp": has_ftyp,
        "mp4_moov": has_moov,
        "thumb_exists": thumb_exists,
        "search_found": hit_idx.is_some(),
        "search_preview_loaded": preview_ok,
        "search_clip_buttons": clip_buttons_ok,
        "record_hotkeys": record_keys,
        "before": before,
        "after": after,
        "handle_types_moved": moved,
        "gates": {
            "recorder_two_processes": status(started_ok && notch_recording && two_processes_while_recording),
            "recorder_valid_mp4": status(mp4_valid && thumb_exists),
            "recorder_search_and_shelf": status(hit_idx.is_some() && preview_ok && clip_buttons_ok),
            "recorder_clean_exit": status(cancel_clean && one_process_after && handles_ok && !app.recorder.is_active()),
            "recorder_hotkeys": status(hotkeys_ok),
        }
    });
    Ok((report, clip_id))
}

// ---- 2C.2: On-demand WebView2 Annotation Editor (`--editor-host`) ----

pub(super) fn annotation_editor_proof(
    app: &mut App,
    out: &Path,
    source_shot_id: u64,
) -> AnyResult<Value> {
    let shot = app
        .bar
        .shelf
        .get(source_shot_id)
        .cloned()
        .ok_or("Missing source screenshot for annotation editor proof")?;
    let src_path = shot.file.clone().ok_or("Source shot has no file")?;
    let src_png = std::fs::read(&src_path)?;

    rest(app, 0.5)?;
    let before = Stats::read()?;

    app.open_editor_png(
        &src_png,
        shot.w,
        shot.h,
        Some(source_shot_id),
        shot.title.to_string(),
        Some(out),
    )?;

    let ready_deadline = now() + 25.0;
    while !(app.editor.ready && app.editor.browser != 0) && now() < ready_deadline {
        native::wait(None, Some(0.05), HANDLE::default())?;
        pump();
        app.editor_messages()?;
    }
    let hydrated = app.editor.ready && app.editor.browser != 0;
    let open_stats = Stats::read()?;
    let mut known_browsers = Vec::new();
    let webview_open_count = if app.editor.browser != 0 {
        phase1::browsers(app.editor.browser, &mut known_browsers)?
    } else {
        0
    };

    if hydrated {
        app.editor
            .send(json!({ "exercise": true, "capture": true }));
    }

    // Wait for CapturePreview + Save to Shelf + automatic clean close.
    let done_deadline = now() + 25.0;
    while (app.editor.visible() || editor_host::active_readers() > 0) && now() < done_deadline {
        native::wait(None, Some(0.05), HANDLE::default())?;
        pump();
        app.editor_messages()?;
        app.shelf_tick(0.)?;
    }
    if app.editor.visible() {
        app.editor.send(json!({ "close": true }));
        let close_deadline = now() + 10.0;
        while app.editor.visible() && now() < close_deadline {
            native::wait(None, Some(0.05), HANDLE::default())?;
            pump();
            app.editor_messages()?;
        }
    }

    // Wait for all WebView2 processes to tear down back to 0 (total processes == 1).
    let teardown_deadline = now() + 12.0;
    while (phase1::browsers(app.editor.browser, &mut known_browsers)? > 0
        || Stats::read()?.processes > 1)
        && now() < teardown_deadline
    {
        rest(app, 0.15)?;
    }

    let _ = std::fs::remove_dir_all(out.join("EditorWebView"));
    let after = Stats::read()?;
    let webview_after_count = phase1::browsers(app.editor.browser, &mut known_browsers)?;

    let shot_png_path = out.join("phase2c_annotation_editor.png");
    let captured_ok = app.editor.captured && shot_png_path.is_file();

    let saved_id = app.editor.last_saved_id;
    let saved_artifact = saved_id.and_then(|id| app.bar.shelf.get(id).cloned());
    let (saved_ok, pixels_changed) = match saved_artifact {
        Some(ref a) => {
            let path_ok = a.file.as_deref().is_some_and(Path::is_file);
            let saved_bytes = a
                .file
                .as_deref()
                .and_then(|p| std::fs::read(p).ok())
                .unwrap_or_default();
            let decoded = render::decode_png(&saved_bytes);
            let changed = saved_bytes != src_png && decoded.is_some();
            (
                a.kind == Made::Shot
                    && a.parent == Some(source_shot_id)
                    && a.title.starts_with("Annotated ")
                    && path_ok,
                changed,
            )
        }
        None => (false, false),
    };

    let teardown_ok = open_stats.processes > 1
        && webview_open_count > 0
        && webview_after_count == 0
        && after.processes == 1
        && app.editor.closed
        && !app.editor.visible()
        && editor_host::active_readers() == 0;

    app.end_notice();
    app.trim_idle();

    Ok(json!({
        "hydrated": hydrated,
        "captured": captured_ok,
        "saved_id": saved_id,
        "saved_parent_link": saved_ok,
        "composited_png_differs_from_original": pixels_changed,
        "processes_before": before.processes,
        "processes_while_open": open_stats.processes,
        "webview2_while_open": webview_open_count,
        "webview2_after_close": webview_after_count,
        "processes_after_close": after.processes,
        "closed_event": app.editor.closed,
        "gates": {
            "editor_hydrated_and_captured": status(hydrated && captured_ok),
            "editor_save_roundtrip": status(saved_ok && pixels_changed),
            "editor_webview2_teardown": status(teardown_ok),
        }
    }))
}

// ---- 2C.3: Live Dictation Strip, Cleanup Styles & Read-Only Fixture Importers ----

pub(super) fn dictation_cleanup_and_importers(app: &mut App, out: &Path) -> AnyResult<Value> {
    // 1. Live Dictation Preview Strip renders directly beneath Active Notch (pure Direct2D).
    let mut strip_island = Island {
        state: State::Active,
        mood: avatar::Mood::Listening,
        elapsed: 6.4,
        energy: Some(0.55),
        live_preview: Some(island::LivePreview {
            label: "Live dictation".into(),
            style: "Clean".into(),
            text: "Ship Sable desktop Phase 2C with zero idle overhead".into(),
            interim: "and native recording".into(),
            streaming: true,
        }),
        ..Default::default()
    };
    strip_island.update(1.0, true);
    let rendered = drawn(&app.renderer, out, 500, 266, |c| {
        strip_island.draw(c, app.palettes[NOTCH]);
    })?;
    // Verify pixels below y=76 (beneath the 64px Active Notch) are non-transparent.
    let mut strip_lit_pixels = 0usize;
    for y in 76..180u32 {
        for x in 80..420u32 {
            let idx = ((y * rendered.width + x) * 4 + 3) as usize;
            if rendered.pixels.get(idx).copied().unwrap_or(0) > 200 {
                strip_lit_pixels += 1;
            }
        }
    }
    let strip_ok = strip_lit_pixels > 4_000
        && strip_island
            .live_preview
            .as_ref()
            .is_some_and(|p| p.word_count() == 12);

    // 2. All 5 Cleanup Styles deterministic local tidy + OpenRouter cleanup payload.
    let raw_out = voice::cleanup::apply_local("  um, test test  ", CleanupStyle::Raw);
    let clean_out = voice::cleanup::apply_local(
        "um, we we should ship , uh, tomorrow .",
        CleanupStyle::Clean,
    );
    let concise_out = voice::cleanup::apply_local(
        "um basically you know we should actually deploy kind of now.",
        CleanupStyle::Concise,
    );
    let email_out = voice::cleanup::apply_local(
        "hi Alex, um please check the build. Thanks, Oblivion",
        CleanupStyle::Email,
    );
    let code_out = voice::cleanup::apply_local(
        "um call artifacts double colon Store open paren root close paren semicolon",
        CleanupStyle::Code,
    );
    let payloads_ok = CleanupStyle::ALL.iter().all(|&style| {
        let p = voice::http::build_cleanup_payload(voice::http::DEFAULT_ASK_MODEL, "um hi", style);
        p["messages"][0]["content"] == voice::cleanup::cleanup_prompt(style)
    });
    let cleanup_ok = raw_out == "um, test test"
        && clean_out == "We should ship, tomorrow."
        && concise_out == "We should deploy now."
        && email_out == "Hi Alex,\n\nPlease check the build.\n\nThanks, Oblivion."
        && code_out == "call artifacts::Store(root);"
        && payloads_ok;

    // 3. Deepgram Credential Manager isolation (safe non-secret JSON status only).
    let key_status_json = serde_json::to_string(&voice::secrets::status())?;
    let deepgram_safe = key_status_json.contains("has_deepgram_key")
        && key_status_json.contains("vellum_deepgram_key_available")
        && !key_status_json.contains("sk-")
        && !key_status_json.contains("dg-");

    // 4. Strictly Read-Only ScreenCut & Vellum Importers against isolated proof fixtures.
    let fixture_root = out.join("import-fixtures");
    let _ = std::fs::remove_dir_all(&fixture_root);
    let sc_dir = fixture_root.join("screencut");
    let vel_dir = fixture_root.join("vellum");
    let import_store_dir = fixture_root.join("imported-store");
    std::fs::create_dir_all(&sc_dir)?;
    std::fs::create_dir_all(&vel_dir)?;

    // Build synthetic ScreenCut fixture (Shot, Clip, OCR Text, and D: entry to be refused).
    let s1 = sc_dir.join("1710000001000");
    std::fs::create_dir_all(&s1)?;
    std::fs::write(s1.join("original.png"), b"\x89PNG\r\n\x1a\nsc-shot")?;
    std::fs::write(s1.join("thumb.png"), b"\x89PNG\r\n\x1a\nsc-thumb")?;
    std::fs::write(
        s1.join("meta.json"),
        r#"{"name":"ScreenCut Architecture Shot","w":1280,"h":720,"ext":"png","video":false,"edited":false}"#,
    )?;
    let s2 = sc_dir.join("1710000002000");
    std::fs::create_dir_all(&s2)?;
    std::fs::write(s2.join("original.mp4"), b"\x00\x00\x00\x18ftypmp42moov")?;
    std::fs::write(
        s2.join("meta.json"),
        r#"{"name":"ScreenCut Demo Clip","w":1920,"h":1080,"ext":"mp4","video":true,"durationMs":3100}"#,
    )?;
    let s3 = sc_dir.join("1710000003000");
    std::fs::create_dir_all(&s3)?;
    std::fs::write(
        s3.join("meta.json"),
        r#"{"name":"ScreenCut OCR Note","kind":"text","ocr":"Build green: 0 warnings"}"#,
    )?;
    let s4 = sc_dir.join("1710000004000");
    std::fs::create_dir_all(&s4)?;
    std::fs::write(s4.join("original.png"), b"\x89PNG\r\n\x1a\nsc-d-drive")?;
    std::fs::write(
        s4.join("meta.json"),
        r#"{"name":"Refused D Shot","w":640,"h":480,"ext":"png","saved":"D:\\ScreenCut\\bad.png"}"#,
    )?;

    // Build synthetic Vellum history.db fixture via native winsqlite3.dll.
    let vel_db = vel_dir.join("history.db");
    import::create_vellum_fixture_db(
        &vel_db,
        &[
            VellumFixtureRow {
                id: "vel-proof-1",
                created_at: 1_710_000_100_000,
                mode: "dictate",
                raw: "um prepare sable phase 2c release",
                text: "Prepare Sable Phase 2C release.",
                duration_ms: 2400,
                status: "ok",
                audio_path: "",
            },
            VellumFixtureRow {
                id: "vel-proof-2",
                created_at: 1_710_000_200_000,
                mode: "ask",
                raw: "how does winsqlite3 stay read only",
                text: "Open with SQLITE_OPEN_READONLY and immutable=1 URI mode.",
                duration_ms: 1500,
                status: "ok",
                audio_path: "",
            },
            VellumFixtureRow {
                id: "vel-proof-d",
                created_at: 1_710_000_300_000,
                mode: "dictate",
                raw: "forbidden d drive audio",
                text: "Must be refused because audio_path is on D:.",
                duration_ms: 900,
                status: "ok",
                audio_path: r"D:\Vellum\audio\forbidden.wav",
            },
        ],
    )?;

    let sc_before = snapshot_tree(&sc_dir);
    let vel_before = snapshot_tree(&vel_dir);

    let mut import_store = Store::open(&import_store_dir, storage::save)?;
    let d_sc_refused =
        import::import_screencut(&mut import_store, Path::new(r"D:\ScreenCut\captures")).is_err();
    let d_vel_refused =
        import::import_vellum(&mut import_store, Path::new(r"D:\Vellum\history.db")).is_err();

    let sc_first = import::import_screencut(&mut import_store, &sc_dir)?;
    let sc_second = import::import_screencut(&mut import_store, &sc_dir)?;
    let vel_first = import::import_vellum(&mut import_store, &vel_db)?;
    let vel_second = import::import_vellum(&mut import_store, &vel_db)?;

    let sc_unchanged = snapshot_tree(&sc_dir) == sc_before;
    let vel_unchanged = snapshot_tree(&vel_dir) == vel_before;
    let importers_ok = d_sc_refused
        && d_vel_refused
        && sc_first.imported == 3
        && sc_first.refused_d_drive == 1
        && sc_second.imported == 0
        && sc_second.skipped_existing == 3
        && vel_first.imported == 2
        && vel_first.refused_d_drive == 1
        && vel_second.imported == 0
        && vel_second.skipped_existing == 2
        && sc_unchanged
        && vel_unchanged
        && import_store.len() == 5;

    Ok(json!({
        "live_dictation_strip_pixels": strip_lit_pixels,
        "cleanup_samples": {
            "raw": raw_out,
            "clean": clean_out,
            "concise": concise_out,
            "email": email_out,
            "code": code_out,
        },
        "screencut_import": {
            "first": sc_first,
            "second": sc_second,
            "source_unchanged": sc_unchanged,
            "d_root_refused": d_sc_refused,
        },
        "vellum_import": {
            "first": vel_first,
            "second": vel_second,
            "source_unchanged": vel_unchanged,
            "d_root_refused": d_vel_refused,
        },
        "gates": {
            "live_dictation_strip": status(strip_ok),
            "cleanup_styles_all_five": status(cleanup_ok),
            "deepgram_secret_isolation": status(deepgram_safe),
            "importers_readonly_dedup_no_d": status(importers_ok),
        }
    }))
}

// ---- Phase 2C Proof Stills ----

pub(super) fn stills_2c(app: &mut App, out: &Path, clip_id: u64) -> AnyResult<()> {
    let pitch = app.palettes[NOTCH];
    let search_pal = app.palettes[SEARCH];
    let bg = phase1::wallpaper(2480, 1720);
    let backdrop = |c: &Canvas, w, h| {
        c.image(&bg, 0., 0., w, h);
        c.fill(0., 0., w, h, 0., 0x050506, 0.48);
    };
    let heading = |c: &Canvas, text: &str, x: f32, y: f32, w: f32| {
        c.text(text, x, y, w, 15., 1, WHITE);
        c.fill(x, y + 17., w, c.px, 0., WHITE, 0.28);
    };

    // 1. phase2c_recording_notch_and_clip.png:
    //    Active Notch Recording state + Glance Saved confirmation + Shelf with Clip + Search Clip preview.
    app.open_shelf();
    quiet(app)?;
    let shelf_items = app.bar.shelf.items();
    app.island_state(State::Rest);

    let mut rec_notch = Island {
        state: State::Active,
        recording: true,
        elapsed: 14.3,
        phase: 1.6,
        ..Default::default()
    };
    rec_notch.update(1.0, true);

    let mut saved_glance = Island {
        state: State::Glance,
        notice: Some("Saved recording · 0:14".into()),
        ..Default::default()
    };
    saved_glance.update(1.0, true);

    let mut shelf_notch = Island {
        state: State::Expanded,
        tab: 1,
        shelf: shelf_items,
        ..Default::default()
    };
    shelf_notch.update(1.0, true);

    // Render Search showing the saved Clip artifact with preview pane open.
    app.open(true)?;
    app.bar.preview = true;
    app.place_search(app.search_monitor());
    app.bar.set("recording");
    if let Some(i) = app.bar.search.hits.iter().enumerate().find_map(|(i, h)| {
        let e = app.bar.search.entry(h.id)?;
        (app.bar.artifact(e)?.id == clip_id).then_some(i)
    }) {
        app.bar.select(i);
    }
    app.tick(0.016)?;
    quiet(app)?;
    app.bar.update(1.0, true);
    app.bar.reveal = Spring::new(1.0);
    let search_clip = drawn(&app.renderer, out, 1000, 524, |c| {
        app.bar.draw(c, search_pal)
    })?;
    app.close(false, false)?;
    app.tick(1.0)?;
    pump();

    app.renderer.png(
        &out.join("phase2c_recording_notch_and_clip.png"),
        1280,
        1090,
        |c| {
            backdrop(c, 1280., 1090.);
            heading(
                c,
                "Active Notch Recording State  ·  pulsing crimson indicator, elapsed clock, Cancel & Stop",
                48.,
                34.,
                1184.,
            );
            c.local(70., 66., 1.15, || rec_notch.draw(c, pitch));
            c.text("Glance confirmation on stop", 805., 76., 400., 12.5, 0, LIGHT);
            c.local(670., 96., 1.05, || saved_glance.draw(c, pitch));

            heading(
                c,
                "Notch File Shelf  ·  saved MP4 clip tile with video thumbnail",
                48.,
                186.,
                1184.,
            );
            c.local(380., 216., 1.04, || shelf_notch.draw(c, pitch));

            heading(
                c,
                "Tier 0 Search  ·  saved Clip with duration, resolution, Open / Copy / Reveal",
                48.,
                512.,
                1184.,
            );
            c.image(&search_clip, 140., 538., 1000., 524.);
        },
    )?;

    // 2. phase2c_live_dictation_strip.png:
    //    Active Notch with Live Dictation Preview Card underneath + Cleanup Style variations.
    let mut wave = [0.08f32; 28];
    for (i, v) in wave.iter_mut().enumerate() {
        let d = (i as f32 - 13.5).abs() / 13.5;
        *v = (0.85 * (1.0 - d * d) + 0.14 * ((i as f32) * 0.9).sin().abs()).clamp(0.08, 0.96);
    }
    let make_preview = |mood: avatar::Mood,
                        label: &str,
                        style: &str,
                        text: &str,
                        interim: &str,
                        streaming: bool| {
        let mut island = Island {
            state: State::Active,
            mood,
            elapsed: 8.2,
            phase: 1.1,
            spectrum: (mood == avatar::Mood::Listening).then_some(wave),
            energy: Some(0.66),
            live_preview: Some(island::LivePreview {
                label: label.into(),
                style: style.into(),
                text: text.into(),
                interim: interim.into(),
                streaming,
            }),
            ..Default::default()
        };
        island.update(1.0, true);
        island
    };

    let hero = make_preview(
        avatar::Mood::Listening,
        "Live dictation",
        "Clean",
        "Ship the out-of-process screen recorder and annotation editor cleanly",
        "with zero idle overhead",
        true,
    );
    let concise = make_preview(
        avatar::Mood::Listening,
        "Live dictation",
        "Concise",
        "Deploy release notes and verify zero leaked handles.",
        "",
        false,
    );
    let email = make_preview(
        avatar::Mood::Listening,
        "Live dictation",
        "Email",
        "Hi Alex, please review the Phase 2C proof stills today. Thanks!",
        "",
        false,
    );
    let code = make_preview(
        avatar::Mood::Listening,
        "Live dictation",
        "Code",
        "call artifacts::import::import_vellum(&mut store, &db_path);",
        "",
        false,
    );
    let ask_web = make_preview(
        avatar::Mood::Searching,
        "Voice Ask · Web",
        "Clean",
        "What Windows 11 APIs encode H.264 MP4 without FFmpeg?",
        "",
        true,
    );

    app.renderer.png(
        &out.join("phase2c_live_dictation_strip.png"),
        1240,
        820,
        |c| {
            backdrop(c, 1240., 820.);
            heading(
                c,
                "Active Notch  ·  Pure-Direct2D Live Dictation Preview Strip (word count, cleanup chip & caret)",
                52.,
                34.,
                1136.,
            );
            c.local(310., 68., 1.24, || hero.draw(c, pitch));

            heading(
                c,
                "Cleanup Style Presets & Voice Ask Web Preview",
                52.,
                352.,
                1136.,
            );
            c.local(56., 386., 1.0, || concise.draw(c, pitch));
            c.local(640., 386., 1.0, || email.draw(c, pitch));
            c.local(56., 598., 1.0, || code.draw(c, pitch));
            c.local(640., 598., 1.0, || ask_web.draw(c, pitch));
        },
    )?;

    Ok(())
}
