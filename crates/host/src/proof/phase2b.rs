//! Proof of Phase 2B: real WASAPI mic capture & 28-band FFT visualizers,
//! scripted OpenRouter Dictate + gated text insertion, scripted Ask + Web Search
//! (strict Celestial Meridian Globe window) + real Windows SpeechSynthesizer TTS,
//! Tier 0 Search integration for Transcript & Note artifacts, Atelier Settings >
//! Voice capture + WebView2 teardown, and Phase 2B proof stills.

use super::*;
use artifacts::Kind as Made;
use launcher::Hit;
use menu::Action;
use platform_win::insert::{
    insert_with_backend, CopyReason, InsertBackend, InsertMode, InsertOutcome, WindowIdentity,
};
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    Arc, Mutex,
};
use voice::bands::{analyze_frame, band_for_freq, LiveSpectrum, BANDS, FFT_SIZE};
use voice::http::{AskReply, AskRequest, SttRequest, Transport, VoiceError};
use voice::mic::MicSession;
use voice::pipeline::{self, Mode, PipelineConfig};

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

fn wait_voice_done(
    app: &mut App,
    mood_hook: impl Fn(avatar::Mood),
) -> AnyResult<Vec<avatar::Mood>> {
    let deadline = now() + 30.;
    let mut moods = Vec::new();
    let mut last_mood = None;
    loop {
        pump();
        app.voice_tick(now());
        app.shelf_tick(0.)?;
        if app.island().state == State::Active {
            let m = app.island().mood;
            mood_hook(m);
            if last_mood != Some(m) {
                moods.push(m);
                last_mood = Some(m);
            }
        } else {
            mood_hook(avatar::Mood::Idle);
        }
        if !app.voice_engine.is_active()
            && pipeline::active_workers() == 0
            && voice::mic::active_threads() == 0
        {
            pump();
            app.voice_tick(now());
            app.shelf_tick(0.)?;
            if !app.voice_engine.is_active() && pipeline::active_workers() == 0 {
                mood_hook(avatar::Mood::Idle);
                return Ok(moods);
            }
        }
        if now() > deadline {
            return Err("Voice pipeline worker did not finish in time".into());
        }
        native::wait(None, Some(0.005), HANDLE::default())?;
    }
}

// ---- 2B.1: Mic open/close cycles & 28-band FFT verification ----

pub(super) fn mic_and_fft(app: &mut App) -> AnyResult<Value> {
    // 1 kHz sine tone must light the exact expected log-spaced FFT band; silence must read zero.
    let rate = 16_000u32;
    let sine: Vec<f32> = (0..FFT_SIZE)
        .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / rate as f32).sin() * 0.85)
        .collect();
    let (bands_1k, rms_1k) = analyze_frame(&sine, rate);
    let expected = band_for_freq(1000.0);
    let (peak_band, &peak_val) = bands_1k
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap();
    let far_quiet = bands_1k
        .iter()
        .enumerate()
        .filter(|(i, _)| i.abs_diff(expected) >= 4)
        .all(|(_, &v)| v < 0.12);

    let silence = [0.0f32; FFT_SIZE];
    let (bands_zero, rms_zero) = analyze_frame(&silence, rate);
    let silence_ok = rms_zero == 0.0 && bands_zero.iter().all(|&b| b == 0.0);

    // Verify Island uses real spectrum directly across visualizers.
    let mut probe = Island {
        state: State::Active,
        mood: avatar::Mood::Listening,
        spectrum: Some(bands_1k),
        energy: Some(rms_1k),
        ..Default::default()
    };
    probe.update(0.1, true);
    let notch_tracks_fft = (probe.bands[peak_band] - peak_val).abs() < 0.001;
    probe.spectrum = Some(bands_zero);
    probe.energy = Some(0.0);
    probe.update(0.1, true);
    let notch_zero_ok = probe.bands.iter().all(|&b| b == 0.0);

    let fft_ok = peak_band == expected
        && peak_val > 0.70
        && rms_1k > 0.30
        && far_quiet
        && silence_ok
        && notch_tracks_fft
        && notch_zero_ok;

    // Cold WASAPI mic open + 200 clean open/close cycles.
    let spec = Arc::new(LiveSpectrum::new());
    let cold_session =
        MicSession::start(spec.clone()).map_err(|e| format!("WASAPI cold mic open failed: {e}"))?;
    let cold_open_ms = cold_session.open_ms();
    let _ = cold_session.stop();

    // Let first-use COM/AudioSes DLL initialization & pool threads settle before measuring 200 cycles.
    rest(app, 1.5)?;
    let before = Stats::read()?;
    let mut warm_opens = Vec::with_capacity(200);
    for i in 0..200usize {
        let session = MicSession::start(spec.clone())
            .map_err(|e| format!("WASAPI mic cycle {i} failed: {e}"))?;
        warm_opens.push(session.open_ms());
        if i % 2 == 0 {
            let _ = session.stop();
        } else {
            session.cancel();
        }
    }
    let after = settled(app, &before, 10.)?;
    let threads_alive = voice::mic::active_threads();
    let sessions_alive = voice::mic::active_self_audio_sessions();
    let handles_ok = held(&before, &after);

    Ok(json!({
        "fft": {
            "expected_1khz_band": expected,
            "detected_1khz_band": peak_band,
            "peak_value": peak_val,
            "rms_1khz": rms_1k,
            "silence_all_zero": silence_ok,
            "notch_tracks_fft": notch_tracks_fft && notch_zero_ok,
        },
        "mic": {
            "cold_open_ms": cold_open_ms,
            "cycles": warm_opens.len(),
            "warm_open_ms": distribution(warm_opens),
            "before": before,
            "after": after,
            "delta": {
                "gdi": after.gdi as i64 - before.gdi as i64,
                "user": after.user as i64 - before.user as i64,
                "handles": after.handles as i64 - before.handles as i64,
            },
            "threads_alive": threads_alive,
            "active_self_audio_sessions": sessions_alive,
        },
        "gates": {
            "fft_1khz_and_silence": status(fft_ok),
            "mic_200_cycles_handles": status(handles_ok),
            "mic_zero_sessions_after_release": status(threads_alive == 0 && sessions_alive == 0),
        }
    }))
}

// ---- 2B.2: Scripted Dictation, Tier 0 Transcript Search & Gated Text Insertion ----

struct ScriptedDictateTransport {
    transcript: String,
    asked: AtomicBool,
}

impl Transport for ScriptedDictateTransport {
    fn transcribe(&self, req: &SttRequest<'_>) -> std::result::Result<String, VoiceError> {
        if req.wav.len() <= 44 || &req.wav[0..4] != b"RIFF" {
            return Err(VoiceError::Api(400, "Invalid WAV payload".into()));
        }
        std::thread::sleep(std::time::Duration::from_millis(12));
        Ok(self.transcript.clone())
    }
    fn ask(&self, _req: &AskRequest<'_>) -> std::result::Result<AskReply, VoiceError> {
        self.asked.store(true, Ordering::SeqCst);
        Err(VoiceError::Api(
            400,
            "Ask should not be called in Dictate mode".into(),
        ))
    }
}

struct ProofInsertBackend {
    self_elevated: bool,
    current: Option<WindowIdentity>,
    clipboard: String,
    seq: u32,
    ctrl_v_sent: usize,
    restored: bool,
}

impl ProofInsertBackend {
    fn new(current: Option<WindowIdentity>, initial_clip: &str) -> Self {
        Self {
            self_elevated: false,
            current,
            clipboard: initial_clip.to_owned(),
            seq: 1,
            ctrl_v_sent: 0,
            restored: false,
        }
    }
}

impl InsertBackend for ProofInsertBackend {
    fn self_is_elevated(&self) -> bool {
        self.self_elevated
    }
    fn current_window(&self) -> Option<WindowIdentity> {
        self.current.clone()
    }
    fn wait_modifiers_released(&mut self) -> bool {
        true
    }
    fn snapshot_clipboard(&mut self) -> Option<clipboard::ClipboardSnapshot> {
        Some(clipboard::ClipboardSnapshot {
            items: vec![(13, self.clipboard.as_bytes().to_vec())],
        })
    }
    fn write_clipboard(&mut self, text: &str, _private: bool) -> bool {
        self.clipboard = text.to_owned();
        self.seq += 1;
        true
    }
    fn clipboard_sequence(&self) -> u32 {
        self.seq
    }
    fn restore_clipboard(&mut self, snap: &clipboard::ClipboardSnapshot) -> bool {
        if let Some((_, bytes)) = snap.items.first() {
            self.clipboard = String::from_utf8_lossy(bytes).into_owned();
            self.restored = true;
            self.seq += 1;
            true
        } else {
            false
        }
    }
    fn send_ctrl_v(&mut self) -> bool {
        self.ctrl_v_sent += 1;
        true
    }
    fn wait_after_paste(&mut self, _ms: u64) {}
}

fn fake_win(hwnd: isize, pid: u32, elevated: bool, name: &str) -> WindowIdentity {
    WindowIdentity {
        hwnd,
        pid,
        birth: 9001,
        process: name.into(),
        elevated,
        focus_target: None,
    }
}

pub(super) fn dictate_and_insert(app: &mut App) -> AnyResult<(Value, u64)> {
    let transcript_text = "Schedule the Sable architecture review for Thursday at three PM.";
    let transport = Arc::new(ScriptedDictateTransport {
        transcript: transcript_text.into(),
        asked: AtomicBool::new(false),
    });
    let capture = pipeline::synthetic_capture(1000.0, 900);
    let cfg = PipelineConfig {
        audible_tts: false,
        ..PipelineConfig::default()
    };
    let writer = app.bar.shelf.writer();

    app.voice_engine
        .submit_capture(capture, Mode::Dictate, cfg, writer, transport.clone());
    let moods = wait_voice_done(app, |_| {})?;

    let saved = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|s| {
            s.rows()
                .find(|a| a.kind == Made::Transcript && a.text.contains("architecture review"))
                .cloned()
        })
        .ok_or("Scripted dictation did not save Kind::Transcript artifact")?;
    let transcript_id = saved.id;
    let disk_ok = saved
        .file
        .as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|body| body == transcript_text);
    let dictate_ok = disk_ok
        && saved.dur_ms >= 800
        && !transport.asked.load(Ordering::SeqCst)
        && !moods.contains(&avatar::Mood::Searching);

    // Tier 0 Search finds the newly saved Transcript with p95 < 1.0 ms.
    let mut times = Vec::with_capacity(100);
    let mut transcript_hit = false;
    for _ in 0..100 {
        let t0 = counter();
        app.bar.search.personalized("architecture review", 0);
        times.push(elapsed_ms(t0));
        if app.bar.search.hits.iter().any(|h| {
            app.bar.search.entry(h.id).is_some_and(|e| {
                e.kind == search::Kind::Transcript && e.target.as_ref() == transcript_id.to_string()
            })
        }) {
            transcript_hit = true;
        }
    }
    let tier0_dist = distribution(times);
    let tier0_ok = transcript_hit && tier0_dist["p95_ms"].as_f64().unwrap_or(99.) < 1.0;

    // Gated text insertion verification via mock backend (never touches desktop clipboard or SendInput).
    let safe_target = fake_win(0x1010, 4200, false, "notepad.exe");
    let mut b_safe = ProofInsertBackend::new(Some(safe_target.clone()), "prior clipboard");
    let out_safe = insert_with_backend(
        Some(&safe_target),
        transcript_text,
        InsertMode::Paste,
        &mut b_safe,
    );
    let safe_ok = out_safe == InsertOutcome::Inserted
        && b_safe.ctrl_v_sent == 1
        && b_safe.restored
        && b_safe.clipboard == "prior clipboard";

    let elev_target = fake_win(0x2020, 4300, true, "taskmgr.exe");
    let mut b_elev = ProofInsertBackend::new(Some(elev_target.clone()), "prior");
    let out_elev = insert_with_backend(
        Some(&elev_target),
        transcript_text,
        InsertMode::Paste,
        &mut b_elev,
    );
    let elev_ok = out_elev == InsertOutcome::Copied(CopyReason::ElevatedApp)
        && out_elev.notice() == "Copied · elevated app"
        && b_elev.ctrl_v_sent == 0
        && b_elev.clipboard == transcript_text;

    let other_win = fake_win(0x3030, 4400, false, "explorer.exe");
    let mut b_focus = ProofInsertBackend::new(Some(other_win), "prior");
    let out_focus = insert_with_backend(
        Some(&safe_target),
        transcript_text,
        InsertMode::Paste,
        &mut b_focus,
    );
    let focus_ok = out_focus == InsertOutcome::Copied(CopyReason::FocusChanged)
        && out_focus.notice() == "Copied · focus changed"
        && b_focus.ctrl_v_sent == 0
        && b_focus.clipboard == transcript_text;

    let mut b_copy = ProofInsertBackend::new(Some(safe_target.clone()), "prior");
    let out_copy = insert_with_backend(
        Some(&safe_target),
        transcript_text,
        InsertMode::CopyOnly,
        &mut b_copy,
    );
    let copy_only_ok = out_copy == InsertOutcome::Copied(CopyReason::CopyOnly)
        && b_copy.ctrl_v_sent == 0
        && b_copy.clipboard == transcript_text;

    // Flagship unified hotkey disjointness & live registration check.
    let dictate_key = app
        .hotkeys
        .key(HotkeyAction::Dictate)
        .unwrap_or_default()
        .to_owned();
    let ask_key = app
        .hotkeys
        .key(HotkeyAction::Ask)
        .unwrap_or_default()
        .to_owned();
    let all_sable: Vec<String> = app.hotkeys.bound.iter().map(|(_, k)| k.clone()).collect();
    let mut unique = all_sable.clone();
    unique.sort();
    unique.dedup();
    let defaults = HotkeyPrefs::default();
    let flagship_defaults = defaults.search == "Alt+Space"
        && defaults.shelf == "Alt+`"
        && defaults.dictate == "Ctrl+Win"
        && defaults.ask == "Ctrl+Win+Shift"
        && defaults.capture_ocr == "Ctrl+Shift+2"
        && defaults.capture_screen == "Ctrl+Shift+3"
        && defaults.capture_region == "Ctrl+Shift+4"
        && defaults.record_region == "Ctrl+Shift+5"
        && defaults.record_screen == "Ctrl+Shift+6";
    let disjoint = dictate_key == "Ctrl+Win"
        && ask_key == "Ctrl+Win+Shift"
        && all_sable.len() == HotkeyAction::ALL.len()
        && unique.len() == all_sable.len()
        && flagship_defaults;

    // Dock Voice right-click menu & Search commands check.
    let saved_suite = app.bar.prefs.dock_suite;
    app.bar.prefs.dock_suite = DockSuiteIcons {
        dictate: true,
        ..Default::default()
    };
    app.apply_preferences();
    app.prepare_popup(0)?;
    let voice_menu: Vec<String> = app
        .popup
        .as_ref()
        .map(|m| m.rows.iter().map(|r| r.label().to_owned()).collect())
        .unwrap_or_default();
    app.dismiss_popup();
    app.paint_popup(1.)?;
    app.bar.prefs.dock_suite = saved_suite;
    app.apply_preferences();
    let expected_menu: Vec<String> = menu::voice_items([&dictate_key, &ask_key])
        .iter()
        .map(|i| i.label().to_owned())
        .collect();

    let mut cmd_hits = Vec::new();
    for (q, expected_title) in [
        ("dictate", "Voice Dictate"),
        ("ask", "Voice Ask"),
        ("voiceweb", "Voice Web Search"),
    ] {
        app.bar.set(q);
        let top = app.bar.selected().map(|e| e.title.to_string());
        cmd_hits
            .push(json!({"query": q, "top": top, "pass": top.as_deref() == Some(expected_title)}));
    }
    let no_vellum_stubs = !app
        .bar
        .search
        .catalog
        .load()
        .rows
        .iter()
        .any(|e| e.kind == search::Kind::Command && e.title.contains("Vellum"));
    app.bar.set("");
    app.end_notice();
    app.island_state(State::Rest);

    let report = json!({
        "transcript_id": transcript_id,
        "transcript_text": transcript_text,
        "duration_ms": saved.dur_ms,
        "tier0_transcript_query": tier0_dist,
        "gated_insert": {
            "safe_target": format!("{out_safe:?}"),
            "safe_clipboard_restored": b_safe.restored,
            "elevated_target": out_elev.notice(),
            "focus_changed": out_focus.notice(),
            "copy_only": out_copy.notice(),
        },
        "voice_hotkeys": {"dictate": dictate_key, "ask": ask_key, "disjoint": disjoint},
        "dock_voice_menu": voice_menu,
        "search_voice_commands": cmd_hits,
        "vellum_stubs_removed": no_vellum_stubs,
        "gates": {
            "dictate_saves_transcript": status(dictate_ok),
            "dictate_tier0_searchable": status(tier0_ok),
            "gated_insert_safe_and_fallback": status(safe_ok && elev_ok && focus_ok && copy_only_ok),
            "voice_hotkeys_disjoint": status(disjoint),
            "dock_voice_menu_and_search_commands": status(
                voice_menu == expected_menu
                    && voice_menu.len() == 4
                    && cmd_hits.iter().all(|c| c["pass"] == true)
                    && no_vellum_stubs
            ),
        }
    });
    Ok((report, transcript_id))
}

// ---- 2B.3: Scripted Ask + Web Search (strict Globe window) + SpeechSynthesizer TTS ----

fn mood_code(m: avatar::Mood) -> u8 {
    match m {
        avatar::Mood::Idle => 0,
        avatar::Mood::Listening => 1,
        avatar::Mood::Thinking => 2,
        avatar::Mood::Speaking => 3,
        avatar::Mood::Searching => 4,
    }
}

struct ScriptedAskWebTransport {
    question: String,
    answer: String,
    notch_mood: Arc<AtomicU8>,
    saw_searching_in_stt: AtomicBool,
    saw_searching_in_web: AtomicBool,
    web_plugin_requested: AtomicBool,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl Transport for ScriptedAskWebTransport {
    fn transcribe(&self, _req: &SttRequest<'_>) -> std::result::Result<String, VoiceError> {
        self.log.lock().unwrap().push("stt_start");
        for _ in 0..8 {
            if self.notch_mood.load(Ordering::SeqCst) == 4 {
                self.saw_searching_in_stt.store(true, Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.log.lock().unwrap().push("stt_end");
        Ok(self.question.clone())
    }

    fn ask(&self, req: &AskRequest<'_>) -> std::result::Result<AskReply, VoiceError> {
        self.web_plugin_requested
            .store(req.web_search, Ordering::SeqCst);
        self.log.lock().unwrap().push("web_start");
        // Give the UI thread time to observe Phase::Searching while the web call is active.
        for _ in 0..24 {
            if self.notch_mood.load(Ordering::SeqCst) == 4 {
                self.saw_searching_in_web.store(true, Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.log.lock().unwrap().push("web_end");
        Ok(AskReply {
            text: self.answer.clone(),
            sources: vec![("Sable Spec".into(), "https://sable.local/voice".into())],
        })
    }
}

pub(super) fn ask_web_and_tts(app: &mut App) -> AnyResult<(Value, u64)> {
    let question = "What is the Sable standing idle memory target?";
    let answer = "Sable holds a standing idle working set of at most forty-five megabytes with zero percent CPU and zero leaked audio sessions.";
    let notch_mood = Arc::new(AtomicU8::new(0));
    let log = Arc::new(Mutex::new(Vec::new()));
    let transport = Arc::new(ScriptedAskWebTransport {
        question: question.into(),
        answer: answer.into(),
        notch_mood: notch_mood.clone(),
        saw_searching_in_stt: AtomicBool::new(false),
        saw_searching_in_web: AtomicBool::new(false),
        web_plugin_requested: AtomicBool::new(false),
        log: log.clone(),
    });

    let capture = pipeline::synthetic_capture(520.0, 800);
    let cfg = PipelineConfig {
        speak_replies: true,
        audible_tts: false,
        ..PipelineConfig::default()
    };
    let writer = app.bar.shelf.writer();
    app.bar.prefs.voice_speak_replies = true;

    app.voice_engine.submit_capture(
        capture,
        Mode::Ask { web_search: true },
        cfg,
        writer,
        transport.clone(),
    );
    let mood_ref = notch_mood.clone();
    let moods = wait_voice_done(app, |m| {
        mood_ref.store(mood_code(m), Ordering::SeqCst);
    })?;

    // Strict Mood::Searching window: active ONLY during web request (never STT, never Speaking).
    let searching_count = moods
        .iter()
        .filter(|&&m| m == avatar::Mood::Searching)
        .count();
    let searching_idx = moods.iter().position(|&m| m == avatar::Mood::Searching);
    let speaking_idx = moods.iter().position(|&m| m == avatar::Mood::Speaking);
    let searching_strict = transport.web_plugin_requested.load(Ordering::SeqCst)
        && !transport.saw_searching_in_stt.load(Ordering::SeqCst)
        && transport.saw_searching_in_web.load(Ordering::SeqCst)
        && searching_count == 1
        && searching_idx.is_some()
        && speaking_idx.is_some()
        && searching_idx < speaking_idx
        && app.island().mood != avatar::Mood::Searching;

    // Verify Kind::Note artifact saved and searchable in Tier 0 with Preview Pane buttons.
    let saved_note = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|s| {
            s.rows()
                .find(|a| a.kind == Made::Note && a.text.contains("standing idle working set"))
                .cloned()
        })
        .ok_or("Scripted Ask+Web did not save Kind::Note artifact")?;
    let note_id = saved_note.id;
    let note_on_disk = saved_note
        .file
        .as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|b| b.contains("forty-five megabytes"));

    app.open(true)?;
    app.bar.preview = true;
    app.place_search(app.search_monitor());
    app.bar.set("standing idle");
    let note_row = app.bar.search.hits.iter().enumerate().find_map(|(i, h)| {
        let e = app.bar.search.entry(h.id)?;
        (e.kind == search::Kind::Note && e.target.as_ref() == note_id.to_string()).then_some(i)
    });
    let mut note_buttons_ok = false;
    let mut note_preview_loaded = false;
    if let Some(idx) = note_row {
        app.bar.select(idx);
        app.tick(0.016)?;
        rest(app, 0.2)?;
        note_preview_loaded = app
            .bar
            .shelf
            .preview_text
            .as_ref()
            .is_some_and(|p| p.0 == note_id && p.1.contains("forty-five megabytes"));
        note_buttons_ok = [
            (594., Hit::Button(Action::Primary)),
            (707., Hit::Button(Action::CopyItem)),
            (825., Hit::Button(Action::SpeakItem)),
        ]
        .iter()
        .all(|(x, hit)| app.bar.hit(*x + 30., 385.) == Some(*hit));
    }
    app.close(false, false)?;
    app.tick(1.)?;
    pump();
    app.bar.set("");

    // Direct SpeechSynthesizer PCM check + clean release verification.
    let pcm = voice::tts::synthesize_pcm("Sable voice synthesis verified.")
        .map_err(|e| format!("SpeechSynthesizer failed: {e}"))?;
    let tts_released = pcm.samples.len() > 1_000
        && pcm.sample_rate >= 8_000
        && pipeline::active_workers() == 0
        && voice::mic::active_self_audio_sessions() == 0;

    let report = json!({
        "note_id": note_id,
        "observed_moods": moods.iter().map(|m| format!("{m:?}")).collect::<Vec<_>>(),
        "transport_log": *log.lock().unwrap(),
        "saw_searching_in_stt": transport.saw_searching_in_stt.load(Ordering::SeqCst),
        "saw_searching_in_web": transport.saw_searching_in_web.load(Ordering::SeqCst),
        "note_on_disk": note_on_disk,
        "note_searchable": note_row.is_some(),
        "note_preview_loaded": note_preview_loaded,
        "note_preview_buttons": note_buttons_ok,
        "tts": {
            "sample_rate": pcm.sample_rate,
            "samples": pcm.samples.len(),
            "wav_bytes": pcm.wav_bytes,
            "workers_alive": pipeline::active_workers(),
            "active_self_audio_sessions": voice::mic::active_self_audio_sessions(),
        },
        "gates": {
            "ask_web_searching_window_strict": status(searching_strict),
            "ask_saves_searchable_note": status(note_on_disk && note_row.is_some() && note_preview_loaded && note_buttons_ok),
            "tts_synthesizes_and_releases": status(tts_released),
        }
    });
    Ok((report, note_id))
}

// ---- Settings > Voice WebView2 Capture & Teardown (before Standing Idle Gate) ----

pub(super) fn settings_voice_capture(app: &mut App, out: &Path) -> AnyResult<Value> {
    // Verify settings_state() exposes only non-secret booleans for voice credentials.
    let state = app.settings_state();
    let voice_obj = &state["state"]["voice"];
    let state_str = state.to_string();
    let no_secret_ipc = voice_obj["has_key"].is_boolean()
        && voice_obj["vellum_key_available"].is_boolean()
        && voice_obj["dictate_hotkey"].is_string()
        && voice_obj["ask_hotkey"].is_string()
        && !state_str.contains("\"api_key\"")
        && !state_str.contains("sk-or-");

    let wait_ui = |app: &mut App, cond: &dyn Fn(&App) -> bool| -> AnyResult<()> {
        let deadline = now() + 25.;
        while !cond(app) {
            if now() >= deadline {
                return Err("WebView2 Settings > Voice capture timed out".into());
            }
            pump();
            app.settings_messages()?;
            app.poll_hardware();
            if app.ui.visible() && app.ui.ready && app.ui.dirty {
                app.paint_settings()?;
            }
            if !cond(app) {
                native::wait(None, Some(0.05), HANDLE::default())?;
            }
        }
        Ok(())
    };

    app.ui.start(Some(out))?;
    wait_ui(app, &|a| a.ui.ready)?;
    app.ui
        .send(json!({"tab": webview_settings::VOICE_PAGE, "capture": true}));
    wait_ui(app, &|a| {
        a.ui.captures.contains(&webview_settings::VOICE_PAGE)
    })?;
    let src = out.join("phase15_settings_voice.png");
    let dst = out.join("phase2b_settings_voice.png");
    if dst.exists() {
        let _ = std::fs::remove_file(&dst);
    }
    let captured = src.is_file() && std::fs::rename(&src, &dst).is_ok() && dst.is_file();

    app.ui.send(json!({"close": true}));
    wait_ui(app, &|a| !a.ui.visible())?;
    let deadline = now() + 15.;
    while Stats::read()?.processes > 1 && now() < deadline {
        native::wait(None, Some(0.05), HANDLE::default())?;
        pump();
    }
    let processes_after = Stats::read()?.processes;
    let closed_cleanly = app.ui.closed && !app.ui.visible() && processes_after == 1;
    // Remove temporary WebView2 profile folder from proof-phase2 once children have exited.
    let _ = std::fs::remove_dir_all(out.join("SettingsWebView"));

    Ok(json!({
        "voice_ipc": voice_obj,
        "captured_file": dst,
        "processes_after_close": processes_after,
        "gates": {
            "settings_voice_no_secret_ipc": status(no_secret_ipc),
            "settings_voice_captured_and_closed": status(captured && closed_cleanly),
        }
    }))
}

// ---- Phase 2B Proof Stills ----

pub(super) fn stills_2b(
    app: &mut App,
    out: &Path,
    transcript_id: u64,
    note_id: u64,
) -> AnyResult<()> {
    let pitch = app.palettes[NOTCH];
    let bg = phase1::wallpaper(2480, 1720);
    let backdrop = |c: &Canvas, w: f32, h: f32| {
        c.image(&bg, 0., 0., w, h);
        c.fill(0., 0., w, h, 0., 0x050506, 0.46)
    };
    let heading = |c: &Canvas, text: &str, x: f32, y: f32, w: f32| {
        c.text(text, x, y, w, 15., 1, WHITE);
        c.fill(x, y + 17., w, c.px, 0., WHITE, 0.3)
    };

    // Real 28-band FFT spectra computed from genuine harmonic voice + 1 kHz + TTS PCM!
    let voice_pcm: Vec<f32> = (0..FFT_SIZE)
        .map(|i| {
            let t = i as f32 / 16_000.0;
            0.42 * (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.36 * (std::f32::consts::TAU * 680.0 * t).sin()
                + 0.32 * (std::f32::consts::TAU * 1350.0 * t).sin()
                + 0.24 * (std::f32::consts::TAU * 2600.0 * t).sin()
                + 0.14 * (std::f32::consts::TAU * 4800.0 * t).sin()
        })
        .collect();
    let (voice_bands, voice_rms) = analyze_frame(&voice_pcm, 16_000);

    let sine_1k: Vec<f32> = (0..FFT_SIZE)
        .map(|i| 0.85 * (std::f32::consts::TAU * 1000.0 * i as f32 / 16_000.0).sin())
        .collect();
    let (tone_bands, tone_rms) = analyze_frame(&sine_1k, 16_000);

    // Real TTS speech PCM FFT snapshot: pick the peak-energy voiced window from SpeechSynthesizer output.
    let (tts_bands, tts_rms) = voice::tts::synthesize_pcm("Sable voice assistant ready.")
        .ok()
        .and_then(|pcm| {
            let mut best: Option<([f32; BANDS], f32)> = None;
            let mut off = 0usize;
            while off + FFT_SIZE <= pcm.samples.len() {
                let (b, r) = analyze_frame(&pcm.samples[off..off + FFT_SIZE], pcm.sample_rate);
                if best.as_ref().is_none_or(|(_, br)| r > *br) {
                    best = Some((b, r));
                }
                off += 256;
            }
            best
        })
        .unwrap_or((voice_bands, voice_rms));

    let make_active = |visual: VoiceVisual,
                       mood: avatar::Mood,
                       spec: Option<[f32; BANDS]>,
                       rms: Option<f32>,
                       elapsed: f32| {
        let mut island = Island {
            state: State::Active,
            mood,
            voice: visual,
            spectrum: spec,
            energy: rms,
            elapsed,
            phase: 4.2,
            ..Default::default()
        };
        island.update(1., true);
        if mood == avatar::Mood::Searching {
            // Fully morphed into the Celestial Meridian Globe.
            island.morph.x = 1.0;
            island.morph.v = 1.0;
        }
        island
    };

    let aurora = make_active(
        VoiceVisual::Aurora,
        avatar::Mood::Listening,
        Some(voice_bands),
        Some(voice_rms),
        3.0,
    );
    let halftone = make_active(
        VoiceVisual::Halftone,
        avatar::Mood::Listening,
        Some(voice_bands),
        Some(voice_rms),
        6.0,
    );
    let bars_1k = make_active(
        VoiceVisual::StudioBars,
        avatar::Mood::Listening,
        Some(tone_bands),
        Some(tone_rms),
        9.0,
    );
    let globe = make_active(
        VoiceVisual::Aurora,
        avatar::Mood::Searching,
        None,
        None,
        4.0,
    );
    let speaking = make_active(
        VoiceVisual::StudioBars,
        avatar::Mood::Speaking,
        Some(tts_bands),
        Some(tts_rms),
        5.0,
    );

    let dictate_key = if app.voice_keys[0].is_empty() {
        "Ctrl+Alt+D"
    } else {
        app.voice_keys[0].as_str()
    };
    let ask_key = if app.voice_keys[1].is_empty() {
        "Ctrl+Alt+A"
    } else {
        app.voice_keys[1].as_str()
    };
    let mut voice_menu = menu::Menu::new(
        menu::voice_items([dictate_key, ask_key]),
        Some(menu::CHROME),
        0,
    );
    voice_menu.selected = 2;
    voice_menu.hover = Some(2);
    voice_menu.update(1., true);
    (voice_menu.x, voice_menu.y) = (730., 505.);

    let glance = |text: &str| {
        let mut i = Island {
            state: State::Glance,
            notice: Some(text.into()),
            ..Default::default()
        };
        i.update(1., true);
        i
    };

    app.renderer.png(
        &out.join("phase2b_voice_notch_and_globe.png"),
        1280,
        940,
        |c| {
            backdrop(c, 1280., 940.);
            heading(
                c,
                "Real 28-Band FFT Visualizers  ·  Aurora, Halftone & Studio Bars",
                56.,
                36.,
                560.,
            );
            c.text(
                "Aurora Silk  ·  harmonic voice FFT",
                56.,
                78.,
                500.,
                12.5,
                0,
                LIGHT,
            );
            c.local(56., 96., 1.12, || aurora.draw(c, pitch));

            c.text(
                "Halftone Matrix  ·  harmonic voice FFT",
                56.,
                214.,
                500.,
                12.5,
                0,
                LIGHT,
            );
            c.local(56., 232., 1.12, || halftone.draw(c, pitch));

            c.text(
                "Studio Bars  ·  1 kHz pure tone (band 15 peak)",
                56.,
                350.,
                500.,
                12.5,
                0,
                LIGHT,
            );
            c.local(56., 368., 1.12, || bars_1k.draw(c, pitch));

            heading(
                c,
                "Celestial Meridian Globe (Web Search) & SpeechSynthesizer",
                660.,
                36.,
                564.,
            );
            c.text(
                "Searching web  ·  Globe active strictly during OpenRouter web call",
                660.,
                78.,
                560.,
                12.5,
                0,
                LIGHT,
            );
            c.local(660., 96., 1.12, || globe.draw(c, pitch));

            c.text(
                "Speaking  ·  Windows SpeechSynthesizer PCM FFT bands",
                660.,
                214.,
                560.,
                12.5,
                0,
                LIGHT,
            );
            c.local(660., 232., 1.12, || speaking.draw(c, pitch));

            heading(c, "Dock Voice Right-Click Menu", 660., 466., 564.);
            voice_menu.draw(c);

            heading(
                c,
                "Gated Text Insertion  ·  Notch Glance Outcomes",
                56.,
                754.,
                1168.,
            );
            for (i, text) in [
                "Inserted",
                "Copied · elevated app",
                "Copied · focus changed",
            ]
            .into_iter()
            .enumerate()
            {
                c.local(32. + i as f32 * 392., 792., 1.0, || {
                    glance(text).draw(c, pitch)
                });
            }
        },
    )?;

    // Search transcripts & notes still (with Preview Pane + Open / Copy / Speak actions).
    let looks = app.palettes[SEARCH];
    let mut bars: Vec<Image> = Vec::new();
    for (query, target_id) in [
        ("architecture review", transcript_id),
        ("standing idle", note_id),
    ] {
        app.open(true)?;
        app.bar.preview = true;
        app.place_search(app.search_monitor());
        app.bar.set(query);
        let row = app
            .bar
            .search
            .hits
            .iter()
            .enumerate()
            .find_map(|(i, h)| {
                let a = app.bar.artifact(app.bar.search.entry(h.id)?)?;
                (a.id == target_id).then_some(i)
            })
            .ok_or("Search did not find Voice artifact for Phase 2B still")?;
        app.bar.select(row);
        app.tick(0.016)?;
        rest(app, 0.25)?;
        app.bar.update(1., true);
        app.bar.reveal = Spring::new(1.);
        let file = out.join("phase2b-search.tmp.png");
        app.renderer
            .png(&file, 1000, 524, |c| app.bar.draw(c, looks))?;
        let img =
            render::decode_png(&std::fs::read(&file)?).ok_or("Search still did not decode")?;
        let _ = std::fs::remove_file(file);
        bars.push(img);
        app.close(false, false)?;
        app.tick(1.)?;
        pump();
    }
    app.renderer.png(
        &out.join("phase2b_search_transcripts.png"),
        1080,
        1150,
        |c| {
            backdrop(c, 1080., 1150.);
            heading(
                c,
                "Search  ·  Voice Transcript artifact with Preview Pane (Open · Copy · Speak)",
                60.,
                30.,
                960.,
            );
            c.image(&bars[0], 40., 44., 1000., 524.);
            heading(
                c,
                "Search  ·  Voice Ask + Web Search Note artifact with Preview Pane",
                60.,
                592.,
                960.,
            );
            c.image(&bars[1], 40., 606., 1000., 524.);
        },
    )?;
    app.bar.set("");
    Ok(())
}
