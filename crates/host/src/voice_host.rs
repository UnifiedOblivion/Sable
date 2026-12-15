//! Host integration for `crates/voice`: WASAPI recording, 28-band FFT visualizers,
//! OpenRouter STT / Ask / Web Search, SpeechSynthesizer TTS, gated text insertion,
//! and hold-to-talk / tap toggle hotkeys.

use super::*;
use native::VOICE_EVENT;
use std::sync::Arc;
use voice::pipeline::{Engine, Mode, Phase, PipelineConfig, VoiceEvent};
pub const WRITE_ESCAPE: i32 = 0x51b;

/// Tracks an active modifier-only chord gesture (`Ctrl+Win`, `Ctrl+Win+Shift`, `RightCtrl`, ...)
/// delivered by `WH_KEYBOARD_LL` so hold >= 280 ms finishes on release, tap < 280 ms stays
/// hands-free, and extra keys (`Ctrl+Win+D` / `Ctrl+Win+Left`) abort silently.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum VoiceChord {
    #[default]
    None,
    Held {
        action: HotkeyAction,
        down_at: f64,
    },
    Stopping(HotkeyAction),
    Canceling(HotkeyAction),
}

/// Create a `voice::pipeline::Engine` whose wake callback posts `VOICE_EVENT`
/// to the calling Win32 UI thread.
pub fn new_engine() -> Engine {
    let tid = unsafe { GetCurrentThreadId() };
    let wake = Arc::new(move || unsafe {
        let _ = PostThreadMessageW(tid, VOICE_EVENT, WPARAM(0), LPARAM(0));
    });
    Engine::new(wake)
}

impl App {
    pub fn voice_config(&self) -> PipelineConfig {
        PipelineConfig {
            connectors: self.bar.prefs.connectors.clone(),
            write_safety: self.bar.prefs.connector_write_safety,
            screen: Default::default(),
            local_ai: self.bar.prefs.voice_mode == VoiceMode::Local
                && self.bar.prefs.local_llm_mode == LocalLlmMode::LocalServer,
            animate_final: self.bar.writable && !self.reduce,
            stt_model: self.bar.prefs.voice_stt_model.clone(),
            ask_model: self.bar.prefs.voice_ask_model.clone(),
            speak_replies: self.bar.prefs.voice_speak_replies,
            audible_tts: self.bar.writable,
            cleanup_style: self.bar.prefs.voice_cleanup_style,
            live_preview: self.bar.prefs.voice_live_preview,
        }
    }

    pub fn refresh_voice(&mut self, capture: bool) {
        if !self.voice_engine.is_recording() {
            return;
        }
        let p = &self.bar.prefs;
        self.voice_engine
            .preview(p, self.voice_target.clone(), capture);
        let label = match self.voice_engine.mode() {
            Some(Mode::Ask { web_search: true }) if p.voice_mode == VoiceMode::Cloud => "Web Ask",
            Some(Mode::Ask { .. }) => "Voice Ask",
            _ => "Live dictation",
        };
        let badge = self.voice_engine.screen().badge();
        let (engine, hint) = voice::local::label_and_fallback(p);
        let lp = p.voice_live_preview.then(|| island::LivePreview {
            label: label.into(),
            style: voice::cleanup::style_label(p.voice_cleanup_style).into(),
            streaming: true,
            ..Default::default()
        });
        let island = self.island_mut();
        island.context_badge = badge;
        island.engine_label = engine;
        island.preview_edits.clear();
        island.fallback_hint = hint;
        island.live_preview = lp;
        self.mark_notches();
    }

    /// Start live WASAPI voice capture in `mode`. When `hold_vk` is `Some(vk)`,
    /// releasing `vk` after >= 280 ms submits immediately (hold-to-talk), while
    /// a short tap (< 280 ms) switches into hands-free mode until pressed again
    /// or the Notch check button is clicked.
    pub fn start_voice(&mut self, mode: Mode, hold_vk: Option<u16>) {
        if self.bar.writable
            && self.bar.prefs.voice_mode == VoiceMode::Cloud
            && !voice::secrets::has_key()
        {
            self.notice("Add OpenRouter key in Voice Settings");
            return;
        }
        if self.bar.prefs.voice_mode == VoiceMode::Local
            && matches!(mode, Mode::Ask { .. })
            && self.bar.prefs.local_llm_mode == LocalLlmMode::Off
        {
            self.notice("Enable Local Server in Voice Settings for Ask");
            return;
        }
        if self.write_reply.is_some() {
            self.cancel_voice();
        }
        self.voice_target = insert::WindowIdentity::capture();
        self.aim_notch();
        match self.voice_engine.start_recording(mode) {
            Ok(_) => {
                self.voice_start = now();
                self.voice_hold = hold_vk.map(|vk| (vk, self.voice_start));
                self.meter = None;
                let island = self.island_mut();
                island.recording = false;
                island.recording_saving = false;
                island.mood = avatar::Mood::Listening;
                island.elapsed = 0.;
                island.spectrum = Some([0.; 28]);
                island.energy = Some(0.);
                self.refresh_voice(true);
                self.island_state(State::Active);
            }
            Err(e) => {
                self.voice_target = None;
                self.voice_hold = None;
                self.notice(e);
            }
        }
    }

    /// Standard `WM_HOTKEY` voice entry (when bound to a non-modifier-only shortcut):
    /// start with hold-to-talk, or finish recording / interrupt playback when already active.
    pub fn toggle_voice_hotkey(&mut self, mode: Mode, hold_vk: u16) {
        if self.voice_engine.is_recording() {
            self.finish_voice();
        } else if self.voice_engine.is_active() {
            self.cancel_voice();
        } else {
            self.start_voice(mode, Some(hold_vk));
        }
    }

    /// Modifier-only chord key-down (`Ctrl+Win` / `Ctrl+Win+Shift` / `RightCtrl`):
    /// starts recording immediately with zero polling, or arms stop/cancel on release
    /// so OS shortcuts like `Ctrl+Win+Left` during hands-free dictation abort harmlessly.
    pub fn voice_chord_down(&mut self, action: HotkeyAction, mode: Mode) {
        if self.voice_engine.is_recording() {
            self.voice_chord = VoiceChord::Stopping(action);
        } else if self.voice_engine.is_active() {
            self.voice_chord = VoiceChord::Canceling(action);
        } else {
            self.start_voice(mode, None);
            if self.voice_engine.is_recording() {
                self.voice_chord = VoiceChord::Held {
                    action,
                    down_at: now(),
                };
            }
        }
    }

    /// Modifier-only chord release: hold >= 280 ms finishes immediately (push-to-talk),
    /// tap < 280 ms leaves recording running hands-free.
    pub fn voice_chord_up(&mut self, action: HotkeyAction) {
        match self.voice_chord {
            VoiceChord::Held {
                action: active,
                down_at,
            } if active == action => {
                self.voice_chord = VoiceChord::None;
                if (now() - down_at) * 1000.0 >= 280.0 {
                    self.finish_voice();
                }
            }
            VoiceChord::Stopping(active) if active == action => {
                self.voice_chord = VoiceChord::None;
                self.finish_voice();
            }
            VoiceChord::Canceling(active) if active == action => {
                self.voice_chord = VoiceChord::None;
                self.cancel_voice();
            }
            _ => {}
        }
    }

    /// Modifier-only chord aborted (e.g. `Ctrl+Win+D`, `Ctrl+Win+Left`, or upgrading
    /// `Ctrl+Win` -> `Ctrl+Win+Shift`): silently cancels a fresh hold recording without
    /// triggering STT or text insertion.
    pub fn voice_chord_abort(&mut self, action: HotkeyAction) {
        match self.voice_chord {
            VoiceChord::Held { action: active, .. } if active == action => {
                self.voice_chord = VoiceChord::None;
                self.cancel_voice();
            }
            VoiceChord::Stopping(active) | VoiceChord::Canceling(active) if active == action => {
                self.voice_chord = VoiceChord::None;
            }
            _ => {}
        }
    }

    /// Click / Search command entry: hands-free toggle without hold-to-talk.
    pub fn toggle_voice_click(&mut self, mode: Mode) {
        if self.voice_engine.is_recording() {
            self.finish_voice();
        } else if self.voice_engine.is_active() {
            self.cancel_voice();
        } else {
            self.start_voice(mode, None);
        }
    }

    /// Stop active recording and run STT (+ Ask/Web/TTS when in Ask mode).
    pub fn finish_voice(&mut self) {
        self.voice_hold = None;
        self.voice_chord = VoiceChord::None;
        if !self.voice_engine.is_recording() {
            return;
        }
        let cfg = self.voice_config();
        let writer = self.bar.shelf.writer();
        let island = self.island_mut();
        island.mood = avatar::Mood::Thinking;
        island.spectrum = None;
        island.energy = None;
        self.screens[self.notch_at].notch_surface_mut().dirty = true;
        self.voice_engine
            .finish_recording(cfg, writer, &self.bar.prefs);
    }

    /// Cancel active voice capture, request, or TTS playback and return Notch to Rest.
    pub fn cancel_voice(&mut self) {
        let pending = self.write_reply.is_some();
        self.voice_hold = None;
        self.voice_chord = VoiceChord::None;
        self.voice_target = None;
        self.voice_engine.cancel();
        self.clear_active_voice_notch();
        if pending {
            self.notice("Write cancelled. Nothing was sent.")
        }
        self.trim_at = Some(now() + 2.);
    }

    /// Speak arbitrary text via `SpeechSynthesizer` + WASAPI render, driving the
    /// Notch Speaking visualizer from live PCM FFT bands.
    pub fn speak_text(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.notice("Nothing to speak");
            return;
        }
        if self.write_reply.is_some() {
            self.cancel_voice();
        }
        self.aim_notch();
        self.voice_start = now();
        let island = self.island_mut();
        island.mood = avatar::Mood::Speaking;
        island.elapsed = 0.;
        island.spectrum = Some([0.; 28]);
        island.energy = Some(0.);
        self.island_state(State::Active);
        self.voice_engine
            .speak_text(trimmed.to_owned(), self.bar.writable);
    }

    pub(crate) fn decide_write(&mut self, approve: bool) {
        if let Some(reply) = self.write_reply.take() {
            unsafe {
                let _ = UnregisterHotKey(None, WRITE_ESCAPE);
            }
            let island = self.island_mut();
            island.connector = None;
            island.pressed = None;
            island.live_preview = Some(island::LivePreview {
                label: "Voice Ask".into(),
                text: if approve {
                    "Sending approved action…"
                } else {
                    "Write cancelled"
                }
                .into(),
                streaming: approve,
                ..Default::default()
            });
            self.mark_notches();
            let _ = reply.send(approve);
        }
    }

    fn clear_active_voice_notch(&mut self) {
        self.decide_write(false);
        self.reply_until = None;
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                island.spectrum = None;
                island.energy = None;
                island.live_preview = None;
                island.connector = None;
                if island.state == State::Active && !island.recording {
                    island.hover.target = None;
                    island.state = State::Rest;
                    surface.dirty = true;
                }
            }
        }
        for s in self.all_notches() {
            let _ = self.reveal(s);
        }
    }

    /// Poll hold-to-talk key release (ONLY while recording with `voice_hold` set)
    /// and drain pipeline events into Notch state, Shelf store, and gated insert.
    pub fn voice_tick(&mut self, t: f64) {
        // Another app can already own Escape. Poll only while approval is pending.
        if self.write_reply.is_some() && unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0 {
            self.decide_write(false);
        }
        if self.reply_until.is_some_and(|until| t >= until) {
            self.reply_until = None;
            if self.listener().is_some_and(|s| {
                self.screens[s]
                    .island()
                    .live_preview
                    .as_ref()
                    .is_some_and(|lp| lp.label == "Assistant reply")
                    && !self.screens[s].island().recording
            }) {
                self.clear_active_voice_notch();
                self.notice("Saved answer to Shelf");
            }
        }
        if let Some((vk, down_at)) = self.voice_hold {
            if !self.voice_engine.is_recording() {
                self.voice_hold = None;
            } else {
                let held = unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
                if !held {
                    self.voice_hold = None;
                    // >= 280 ms hold-to-talk finishes on release; < 280 ms tap stays hands-free.
                    if (t - down_at) * 1000.0 >= 280.0 {
                        self.finish_voice();
                    }
                }
            }
        }

        let events = self.voice_engine.drain();
        for ev in events {
            match ev {
                VoiceEvent::Lookup { preset, name } => {
                    let island = self.island_mut();
                    let mut sources = match island.connector.take() {
                        Some(island::ConnectorCard::Read(s)) => s,
                        _ => vec![],
                    };
                    let label = format!("Reading {name}");
                    sources.retain(|(_, s)| s != &label);
                    if sources.len() == 2 {
                        sources.remove(0);
                    }
                    sources.push((preset.into(), label));
                    island.connector = Some(island::ConnectorCard::Read(sources));
                    island.live_preview = Some(island::LivePreview {
                        label: "Voice Ask".into(),
                        streaming: true,
                        ..Default::default()
                    });
                    self.island_state(State::Active);
                    self.mark_notches();
                }
                VoiceEvent::ConfirmWrite {
                    preset,
                    name,
                    summary,
                    preview,
                    reply,
                } => {
                    self.decide_write(false);
                    self.write_reply = Some(reply);
                    unsafe {
                        let _ =
                            RegisterHotKey(None, WRITE_ESCAPE, MOD_NOREPEAT, VK_ESCAPE.0 as u32);
                    }
                    let style = self.bar.prefs.agent_attention_style;
                    let island = self.island_mut();
                    island.agents.style = style;
                    island.pressed = None;
                    island.connector = Some(island::ConnectorCard::Write {
                        brand: preset.into(),
                        name,
                        summary,
                    });
                    island.live_preview = Some(island::LivePreview {
                        label: "Confirm Write".into(),
                        text: preview,
                        ..Default::default()
                    });
                    self.island_state(State::Active);
                    self.mark_notches();
                }
                VoiceEvent::ConnectorDone => {
                    self.island_mut().connector = None;
                    self.mark_notches();
                }
                VoiceEvent::Phase(phase) => match phase {
                    Phase::Listening => {
                        self.reply_until = None;
                        self.aim_notch();
                        self.voice_start = now();
                        let island = self.island_mut();
                        island.mood = avatar::Mood::Listening;
                        island.elapsed = 0.;
                        island.spectrum = Some([0.; 28]);
                        island.energy = Some(0.);
                        self.island_state(State::Active);
                    }
                    Phase::Thinking => {
                        let island = self.island_mut();
                        island.mood = avatar::Mood::Thinking;
                        island.spectrum = None;
                        island.energy = None;
                        self.island_state(State::Active);
                    }
                    Phase::Searching => {
                        let island = self.island_mut();
                        island.mood = avatar::Mood::Searching;
                        island.spectrum = None;
                        island.energy = None;
                        self.island_state(State::Active);
                    }
                    Phase::Speaking => {
                        let island = self.island_mut();
                        island.mood = avatar::Mood::Speaking;
                        island.spectrum = Some([0.; 28]);
                        island.energy = Some(0.);
                        self.island_state(State::Active);
                    }
                    Phase::Idle => {
                        if self.reply_until.is_none() {
                            self.clear_active_voice_notch();
                        }
                    }
                },
                VoiceEvent::Context(badge) => {
                    self.island_mut().context_badge = badge;
                    self.mark_notches();
                }
                VoiceEvent::Hypothesis(raw) => {
                    let sc = self.voice_engine.screen();
                    let frame = self.voice_engine.stabilizer.update(
                        &raw,
                        self.bar.prefs.voice_cleanup_style,
                        &sc,
                    );
                    let island = self.island_mut();
                    island.context_badge = sc.badge();
                    if let Some(lp) = &mut island.live_preview {
                        if lp.text != frame.committed || lp.interim != frame.tentative {
                            lp.text = frame.committed;
                            lp.interim = frame.tentative;
                            island.preview_edits = frame.edits;
                            island.preview_fresh = frame.fresh;
                            island.edit_age = 0.;
                            self.mark_notches();
                        }
                    }
                }
                VoiceEvent::LivePreview {
                    label,
                    text,
                    interim,
                    style,
                    streaming,
                } => {
                    if self.bar.prefs.voice_live_preview {
                        let frame = self.voice_engine.stabilizer.finish(&text);
                        let island = self.island_mut();
                        island.preview_edits = frame.edits;
                        island.preview_fresh = frame.fresh;
                        island.edit_age = 0.;
                        island.live_preview = Some(island::LivePreview {
                            label,
                            text,
                            interim,
                            style,
                            streaming,
                        });
                        self.screens[self.notch_at].notch_surface_mut().dirty = true;
                    }
                }
                VoiceEvent::Dictated { text, artifact, .. } => {
                    if let (Some(a), Some(store)) = (artifact, &mut self.bar.shelf.store) {
                        store.insert(a);
                        self.shelf_changed();
                    }
                    let target = self.voice_target.take();
                    let mode: insert::InsertMode = self.bar.prefs.voice_insert_mode.into();
                    self.bar.shelf.copied = Some(shelf::Copied::Text(text.clone()));
                    self.clear_active_voice_notch();
                    if self.bar.writable {
                        let outcome =
                            insert::insert_text(self.search.hwnd(), target.as_ref(), &text, mode);
                        self.voice_last_insert = Some(outcome);
                        self.notice(outcome.notice());
                    } else {
                        self.notice("Copied");
                    }
                }
                VoiceEvent::Answered {
                    answer, artifact, ..
                } => {
                    if let (Some(a), Some(store)) = (artifact, &mut self.bar.shelf.store) {
                        store.insert(a);
                        self.shelf_changed();
                    }
                    self.bar.shelf.copied = Some(shelf::Copied::Text(answer));
                    if !self.bar.prefs.voice_speak_replies {
                        // The pipeline can emit the reply and Idle in the same drain.
                        // Keep the final strip through its single caustic sweep.
                        if self.bar.prefs.voice_live_preview
                            && self
                                .island()
                                .live_preview
                                .as_ref()
                                .is_some_and(|lp| lp.label == "Assistant reply")
                        {
                            self.island_mut().mood = avatar::Mood::Idle;
                            self.reply_until = Some(t + 1.55);
                        } else {
                            self.clear_active_voice_notch();
                            self.notice("Saved answer to Shelf");
                        }
                    }
                }
                VoiceEvent::Notice(msg) | VoiceEvent::Error(msg) => {
                    self.voice_hold = None;
                    self.voice_target = None;
                    self.clear_active_voice_notch();
                    self.notice(msg);
                }
                VoiceEvent::Done => {
                    self.voice_hold = None;
                    self.voice_target = None;
                    self.trim_at = Some(now() + 2.);
                }
            }
        }
    }
}
