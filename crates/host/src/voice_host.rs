//! Host integration for `crates/voice`: WASAPI recording, 28-band FFT visualizers,
//! OpenRouter STT / Ask / Web Search, SpeechSynthesizer TTS, gated text insertion,
//! and hold-to-talk / tap toggle hotkeys.

use super::*;
use native::VOICE_EVENT;
use std::sync::Arc;
use voice::pipeline::{EditChoice, Engine, Mode, Origin, Phase, PipelineConfig, VoiceEvent};
use voice::tts::Cue;
pub const WRITE_ESCAPE: i32 = 0x51b;

#[cfg(test)]
mod tests;

/// Tracks an active modifier-only chord gesture (`Ctrl+Win`, `Ctrl+Win+Shift`, `RightCtrl`, ...)
/// delivered by `WH_KEYBOARD_LL` so hold >= 280 ms finishes on release, tap < 280 ms stays
/// follows the chosen latch gesture, and extra keys (`Ctrl+Win+D` / `Ctrl+Win+Left`) abort silently.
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
    Engine::new(wake())
}

/// The background research runner, waking the same thread.
pub fn new_desk() -> voice::research::Desk {
    voice::research::Desk::new(wake())
}

fn wake() -> voice::pipeline::WakeFn {
    let tid = unsafe { GetCurrentThreadId() };
    Arc::new(move || unsafe {
        let _ = PostThreadMessageW(tid, VOICE_EVENT, WPARAM(0), LPARAM(0));
    })
}

/// How a research run ended, kept until the Notch is free to say so.
pub enum ResearchNews {
    Ready(Box<voice::research::Finished>),
    Failed { question: String, message: String },
}

#[derive(Debug, PartialEq)]
enum Release {
    Submit,
    Lock,
    WaitForSecondTap,
}
fn release_action(gesture: platform_win::preferences::DictationGesture, held: f64) -> Release {
    use platform_win::preferences::DictationGesture::*;
    if held >= 0.28 || gesture == Hold {
        Release::Submit
    } else if gesture == SingleTap {
        Release::Lock
    } else {
        Release::WaitForSecondTap
    }
}
#[test]
fn a_short_tap_does_not_stop_a_new_double_tap_recording() {
    use platform_win::preferences::DictationGesture::*;
    assert_eq!(release_action(DoubleTap, 0.11), Release::WaitForSecondTap);
    assert_eq!(release_action(SingleTap, 0.11), Release::Lock);
    assert_eq!(release_action(Hold, 0.11), Release::Submit);
    for g in [DoubleTap, SingleTap, Hold] {
        assert_eq!(release_action(g, 0.28), Release::Submit);
    }
}
impl App {
    pub fn cue(&self, cue: Cue) {
        if self.bar.writable {
            let p = &self.bar.prefs;
            // Each kind of event has its own switch. The shortcut cues go
            // by the volume alone.
            let on = match cue {
                Cue::Capture => p.cue_capture,
                Cue::Success => p.cue_success,
                Cue::AgentDone => p.cue_agent_done,
                Cue::AgentFailed => p.cue_agent_failed,
                Cue::AnswerReady => p.cue_answer,
                Cue::ReportReady => p.cue_report,
                Cue::TimerDone => p.cue_timer,
                Cue::Done | Cue::Asks | Cue::NotDone => p.cue_acts,
                _ => true,
            };
            if !on {
                return;
            }
            voice::tts::cue(cue, p.sound_volume, p.cue_palette);
        }
    }
    pub(super) fn effective_style(&self) -> CleanupStyle {
        if self.voice_engine.mode() != Some(Mode::Dictate) {
            return CleanupStyle::Clean;
        }
        if let Some(style) = self.session_style {
            return style;
        }
        self.voice_target
            .as_ref()
            .map_or(self.bar.prefs.voice_cleanup_style, |w| {
                self.bar.prefs.writing_style(&w.process)
            })
    }

    pub(super) fn restyle_dictation(&mut self) {
        let sc = self.voice_engine.screen();
        let selected = self.effective_style();
        let frame = self
            .voice_engine
            .stabilizer
            .dictation(None, selected, &sc, &self.bar.prefs);
        let style = voice::cleanup::style_label(selected);
        let island = self.island_mut();
        if let Some(lp) = &mut island.live_preview {
            lp.style = style.into();
            lp.text = frame.committed;
            lp.interim = frame.tentative;
            island.preview_edits = frame.edits;
            island.preview_fresh = frame.fresh;
            island.edit_age = 0.;
        }
        self.mark_notches();
    }
    /// What may be said by name in a take. The likeliest come first in each
    /// list.
    fn names_now(&self) -> voice::names::Known {
        let p = &self.bar.prefs;
        if !p.voice_send_names || p.voice_mode != VoiceMode::Cloud {
            return Default::default();
        }
        voice::names::Known {
            open: self.open_names(),
            own: p.dictionary.iter().map(|w| w.written.clone()).collect(),
        }
    }
    pub fn voice_config(&self) -> PipelineConfig {
        PipelineConfig {
            names: self.names_now(),
            apps: if matches!(self.voice_engine.mode(), Some(Mode::Ask { .. })) {
                self.apps_now()
            } else {
                Default::default()
            },
            previous: None,
            // The engine knows, and sets it as it starts.
            previous_from: Default::default(),
            memory: Default::default(),
            previous_id: self.previous_turn.as_ref().and(self.reply_id),
            preferences: self.bar.prefs.clone(),
            edit_target: self
                .voice_target
                .as_ref()
                .map(|w| (w.hwnd, w.pid, w.process.clone())),
            connectors: self.bar.prefs.connectors.clone(),
            write_safety: self.bar.prefs.connector_write_safety,
            screen: Default::default(),
            local_ai: self.bar.prefs.voice_mode == VoiceMode::Local
                && self.bar.prefs.local_llm_mode == LocalLlmMode::LocalServer,
            animate_final: self.bar.writable && !self.reduce,
            stt_model: self.bar.prefs.voice_stt_model.clone(),
            ask_model: self.bar.prefs.voice_ask_model.clone(),
            research_model: self.bar.prefs.voice_research_model.clone(),
            research_busy: self.research.running().map(|(q, _)| q.to_owned()),
            speak_replies: self.bar.prefs.voice_speak_replies,
            audible_tts: self.bar.writable,
            cleanup_style: self.effective_style(),
            live_preview: self.bar.prefs.voice_live_preview,
            typed: None,
            acts: true,
            last: self.acts.last(),
            front: self.front_app(),
            stop: Default::default(),
        }
    }

    pub fn refresh_voice(&mut self, capture: bool) {
        if !self.voice_engine.is_recording() {
            return;
        }
        let p = &self.bar.prefs;
        self.voice_engine.preview(
            p,
            self.voice_target.clone(),
            capture && self.previous_turn.is_none(),
        );
        let label = match self.voice_engine.mode() {
            Some(Mode::Edit) => "Edit selection",
            Some(Mode::EditClipboard(_)) => "Edit clipboard",
            Some(Mode::Ask { .. }) if self.previous_turn.is_some() => "Follow-up",
            Some(Mode::Ask { .. }) => "Voice Ask",
            _ => "Live dictation",
        };
        let badge = if self.voice_engine.has_reference() {
            if self.voice_engine.mode() == Some(Mode::Dictate) {
                "Local OCR"
            } else {
                "Image"
            }
            .into()
        } else {
            self.voice_engine.screen().badge()
        };
        let (engine, hint) = voice::local::label_and_fallback(p);
        let lp = p.voice_live_preview.then(|| island::LivePreview {
            label: label.into(),
            style: voice::cleanup::style_label(self.effective_style()).into(),
            streaming: true,
            ..Default::default()
        });
        let gain = p.waveform_gain as f32 / 100.;
        let counts = p.show_word_count;
        let island = self.island_mut();
        island.waveform_gain = gain;
        island.show_word_count = counts;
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
        self.begin_voice(mode, hold_vk, false, None, None)
    }
    fn answer_route(&self) -> (VoiceMode, String) {
        let p = &self.bar.prefs;
        (
            p.voice_mode,
            if p.voice_mode == VoiceMode::Local {
                p.local_llm_url.clone()
            } else {
                String::new()
            },
        )
    }
    pub(super) fn continue_answer(&mut self, id: u64, question: String, answer: String) -> bool {
        if self.voice_engine.is_active() || self.edit_review.is_some() || self.write_reply.is_some()
        {
            return false;
        }
        self.begin_voice(
            Mode::Ask { web_search: false },
            None,
            false,
            None,
            Some((question, answer)),
        );
        if !self.voice_engine.is_recording() {
            return false;
        }
        self.reply_route = Some(self.answer_route());
        self.reply_id = Some(id);
        true
    }
    /// Ask what was typed in the Side Notch or in Search. The answer comes in
    /// the Notch, as it does to a spoken question. False where it cannot be
    /// asked, and the Notch has said why.
    pub fn ask_typed(&mut self, words: String) -> bool {
        self.ask_with(words, None)
    }
    /// The same with another model, for this once.
    pub(super) fn ask_with(&mut self, words: String, model: Option<String>) -> bool {
        if !self.bar.writable {
            return false;
        }
        self.ask_opens();
        let apps = self.apps_now();
        let p = &self.bar.prefs;
        // What is known here is done here, and needs no key.
        let last = self.acts.last();
        let known = || {
            let cx = voice::understand::Context {
                apps: &apps,
                prefs: p,
                front: None,
                last: last.as_ref(),
            };
            voice::understand::understand(&words, &cx).is_some()
        };
        if p.voice_mode == VoiceMode::Cloud && !voice::secrets::has_key() && !known() {
            self.notice("No OpenRouter key yet. Add one in Voice & Assistant.");
            return false;
        }
        if p.voice_mode == VoiceMode::Local
            && !p.desktop_actions
            && p.local_llm_mode == LocalLlmMode::Off
        {
            self.notice("Local Server is off. Turn it on in Voice & Assistant.");
            return false;
        }
        let busy = self.write_reply.is_some() || self.edit_review.is_some();
        if busy || self.voice_engine.is_active() {
            self.cancel_voice()
        }
        self.dictation_tap = None;
        self.redirect = None;
        self.voice_target = None;
        self.previous_turn = None;
        self.session_style = None;
        self.reply_until = None;
        self.reply_id = None;
        self.reply_route = Some(self.answer_route());
        self.deed_dropped();
        self.aim_notch();
        self.voice_start = now();
        let mut cfg = self.voice_config();
        if let Some(model) = model {
            cfg.ask_model = model
        }
        cfg.apps = apps;
        cfg.memory = self.memory.context();
        let writer = self.bar.shelf.writer();
        let island = self.island_mut();
        island.editing = false;
        island.clipboard_edit = false;
        island.asking = true;
        island.answer_status.clear();
        island.sources.clear();
        island.reply_question.clear();
        island.hands_free = false;
        island.style_open = false;
        island.scroll = None;
        island.context_icon = None;
        island.context_badge.clear();
        island.recording = false;
        island.recording_saving = false;
        island.live_preview = None;
        island.mood = avatar::Mood::Thinking;
        island.elapsed = 0.;
        island.spectrum = None;
        island.energy = None;
        self.island_state(State::Active);
        self.cue(Cue::Submit);
        self.voice_engine
            .ask_typed(words, cfg, writer, &self.bar.prefs);
        true
    }
    pub(super) fn follow_up(&mut self) {
        if !self.island().is_reply() || self.island().reply_question.is_empty() {
            return;
        }
        if self.reply_route.as_ref() != Some(&self.answer_route()) {
            self.notice("Voice provider changed. Start a new Ask.");
            return;
        }
        let Some(reply) = self.island().live_preview.as_ref() else {
            return;
        };
        let pair = (self.island().reply_question.clone(), reply.text.clone());
        self.begin_voice(
            Mode::Ask { web_search: false },
            None,
            false,
            None,
            Some(pair),
        );
    }
    fn prepare_crop(&mut self, image: capture::Image, mode: Mode) -> bool {
        use voice::context::{Crop, ScreenContext};
        let ready = self
            .voice_engine
            .attach_reference(self.bar.prefs.voice_mode);
        let started = if mode == Mode::Dictate {
            capture::ocr::start(image, move |text| {
                // Lack of readable text must not discard the user's dictation.
                // Only local hints are optional. Never fall back to a wider capture.
                ready(Ok(ScreenContext::from_local_ocr(&text.unwrap_or_default())));
            })
        } else {
            std::thread::Builder::new()
                .name("sable-reference".into())
                .spawn(move || {
                    let small = capture::frame::downscale(&image, 1920, 1920);
                    ready(
                        render::encode_png(&small)
                            .filter(|bytes| bytes.len() <= 8 * 1024 * 1024)
                            .map(|bytes| {
                                ScreenContext::from_crop(Crop::png(voice::http::base64_encode(
                                    &bytes,
                                )))
                            })
                            .ok_or_else(|| "Select a smaller area".into()),
                    );
                })
        };
        started.is_ok()
    }
    pub(super) fn open_voice_circle(&mut self) -> bool {
        if !self.voice_engine.is_active() {
            return true;
        }
        if !self.bar.prefs.circle_while_dictating
            || !self.voice_engine.is_recording()
            || self.voice_engine.mode() != Some(Mode::Dictate)
        {
            self.notice("Voice is already in use. Finish or cancel it first.");
            return false;
        }
        self.voice_hold = None;
        self.voice_chord = VoiceChord::None;
        if !self.island().hands_free {
            self.lock_dictation();
        }
        true
    }
    pub(super) fn start_reference(&mut self, image: capture::Image, ask: bool) {
        if self.voice_engine.is_recording()
            && self.voice_engine.mode() == Some(Mode::Dictate)
            && self.bar.prefs.circle_while_dictating
        {
            if ask
                && self.bar.prefs.voice_mode == VoiceMode::Local
                && self.bar.prefs.local_llm_mode == LocalLlmMode::Off
            {
                self.notice("Still dictating. Turn on Local Server in Settings to ask.");
                return;
            }
            self.voice_engine.reference_mode(ask);
            let mode = self.voice_engine.mode().unwrap();
            if !self.prepare_crop(image, mode) {
                self.cancel_voice_inner(false);
                self.notice("Couldn’t use the selection. Select the area again.");
                return;
            }
            // Keep the live transcript and microphone. The eventual request uses
            // only this crop, replacing all automatically gathered context.
            let island = self.island_mut();
            island.asking = ask;
            island.context_icon = None;
            island.context_badge = if ask { "Image" } else { "Local OCR" }.into();
            if let Some(lp) = &mut island.live_preview {
                lp.label = if ask { "Voice Ask" } else { "Live dictation" }.into();
            }
            self.mark_notches();
            return;
        }
        if self.voice_engine.is_active() {
            self.notice("Voice is already in use. Finish or cancel it first.");
            return;
        }
        let mode = if ask {
            Mode::Ask { web_search: false }
        } else {
            Mode::Dictate
        };
        self.begin_voice(mode, None, false, Some(image), None);
    }

    fn begin_voice(
        &mut self,
        mode: Mode,
        hold_vk: Option<u16>,
        chord: bool,
        reference: Option<capture::Image>,
        previous: Option<(String, String)>,
    ) {
        if mode == Mode::Edit && self.bar.prefs.screen_context_mode == ScreenContextMode::Off {
            self.notice("Edit needs screen context. Turn it on in Voice & Assistant.");
            return;
        }
        if self.bar.writable
            && self.bar.prefs.voice_mode == VoiceMode::Cloud
            && !voice::secrets::has_key()
        {
            self.notice("No OpenRouter key yet. Add one in Voice & Assistant.");
            return;
        }
        if self.bar.prefs.voice_mode == VoiceMode::Local
            && mode != Mode::Dictate
            && !(matches!(mode, Mode::Ask { .. })
                && self.bar.prefs.desktop_actions
                && reference.is_none())
            && self.bar.prefs.local_llm_mode == LocalLlmMode::Off
        {
            self.notice("Local Server is off. Turn it on in Voice & Assistant.");
            return;
        }
        if self.write_reply.is_some() || self.edit_review.is_some() {
            self.cancel_voice();
        }
        self.dictation_tap = None;
        self.redirect = None;
        self.voice_target = insert::WindowIdentity::capture();
        // A new take ends what the last one still had under way.
        self.deed_dropped();
        self.aim_notch();
        match self.voice_engine.start_recording(mode) {
            Ok(_) => {
                if matches!(mode, Mode::Ask { .. }) {
                    self.ask_opens()
                }
                self.previous_turn = previous;
                self.session_style = None;
                if let Some(image) = reference {
                    if !self.prepare_crop(image, mode) {
                        self.cancel_voice_inner(false);
                        self.notice("Couldn’t use the selection. Select the area again.");
                        return;
                    }
                }
                self.reply_until = None;
                self.voice_start = now();
                self.voice_hold = hold_vk.map(|vk| (vk, self.voice_start));
                self.meter = None;
                let island = self.island_mut();
                island.editing = mode.editing();
                island.clipboard_edit = matches!(mode, Mode::EditClipboard(_));
                island.asking = matches!(mode, Mode::Ask { .. });
                island.answer_status.clear();
                island.sources.clear();
                island.reply_question.clear();
                island.hands_free = hold_vk.is_none();
                island.style_open = false;
                island.style_reveal = Default::default();
                island.scroll = None;
                island.context_icon = None;
                island.recording = false;
                island.recording_saving = false;
                island.mood = avatar::Mood::Listening;
                island.elapsed = 0.;
                island.spectrum = Some([0.; 28]);
                island.energy = Some(0.);
                self.refresh_voice(true);
                self.island_state(State::Active);
                if self.previous_turn.is_none()
                    && !matches!(mode, Mode::EditClipboard(_))
                    && self.bar.prefs.screen_context_mode != ScreenContextMode::Off
                {
                    self.refresh_context_icon(true);
                }
                let cue = match mode {
                    Mode::Dictate => Cue::Listen,
                    Mode::Ask { .. } => Cue::Ask,
                    Mode::Edit | Mode::EditClipboard(_) => Cue::Edit,
                };
                // Capture immediately, give Ctrl+Win+Shift a beat to resolve
                // before playing the sound for a shorter modifier chord.
                if chord {
                    self.pending_voice_cue = Some((self.voice_start + 0.10, cue));
                } else {
                    self.cue(cue);
                }
            }
            Err(e) => {
                self.voice_target = None;
                self.voice_hold = None;
                self.notice(e);
            }
        }
    }

    fn lock_dictation(&mut self) {
        self.dictation_tap = None;
        self.pending_voice_cue = None;
        self.island_mut().hands_free = true;
        self.cue(Cue::Locked);
        self.mark_notches();
    }
    fn voice_released(&mut self, held: f64) {
        use platform_win::preferences::DictationGesture::*;
        let gesture = if self.voice_engine.mode() == Some(Mode::Dictate) {
            self.bar.prefs.dictation_gesture
        } else {
            SingleTap
        };
        match release_action(gesture, held) {
            Release::Submit => self.finish_voice(),
            Release::Lock => self.lock_dictation(),
            Release::WaitForSecondTap => self.dictation_tap = Some(now() + 0.36),
        }
    }
    fn second_tap(&mut self, mode: Mode) -> bool {
        if mode == Mode::Dictate
            && self.dictation_tap.is_some_and(|due| now() <= due)
            && self.voice_engine.is_recording()
        {
            self.lock_dictation();
            return true;
        }
        false
    }

    /// Standard `WM_HOTKEY` voice entry (when bound to a non-modifier-only shortcut):
    /// start with hold-to-talk, or finish recording / interrupt playback when already active.
    pub fn toggle_voice_hotkey(&mut self, mode: Mode, hold_vk: u16) {
        if self.second_tap(mode) {
            return;
        }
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
        if self.second_tap(mode) {
            return;
        }
        if self.voice_engine.is_recording() {
            self.voice_chord = VoiceChord::Stopping(action);
        } else if self.voice_engine.is_active() {
            self.voice_chord = VoiceChord::Canceling(action);
        } else {
            self.begin_voice(mode, None, true, None, None);
            if self.voice_engine.is_recording() {
                self.island_mut().hands_free = false;
                self.voice_chord = VoiceChord::Held {
                    action,
                    down_at: now(),
                };
            }
        }
    }

    /// Modifier-only chord release: hold >= 280 ms finishes immediately (push-to-talk),
    /// short taps follow the selected hands-free gesture.
    pub fn voice_chord_up(&mut self, action: HotkeyAction) {
        match self.voice_chord {
            VoiceChord::Held {
                action: active,
                down_at,
            } if active == action => {
                self.voice_chord = VoiceChord::None;
                self.voice_released(now() - down_at);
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
                self.cancel_voice_inner(false);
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
        self.pending_voice_cue = None;
        if let Some(s) = self.listener() {
            self.notch_at = s;
        }
        self.voice_hold = None;
        self.voice_chord = VoiceChord::None;
        if !self.voice_engine.is_recording() {
            return;
        }
        self.dictation_tap = None;
        if self.voice_engine.mode() == Some(Mode::Dictate) && self.bar.prefs.follow_focus {
            // Freeze the intended window on release. Never follow a later switch while STT runs.
            if let Some(next) = insert::WindowIdentity::capture() {
                if self
                    .voice_target
                    .as_ref()
                    .is_none_or(|old| !old.matches(&next))
                {
                    self.redirect = Some(voice::context::redirect_target(&next, &self.bar.prefs));
                    self.voice_target = Some(next);
                }
            }
        }
        let mut cfg = self.voice_config();
        if matches!(self.voice_engine.mode(), Some(Mode::Ask { .. })) {
            let route = self.answer_route();
            if self.previous_turn.is_some() && self.reply_route.as_ref() != Some(&route) {
                self.cancel_voice_inner(false);
                self.notice("Voice provider changed. Start a new Ask.");
                return;
            }
            cfg.previous = self.previous_turn.take();
            if cfg.previous.is_none()
                && self.voice_engine.mode() == Some(Mode::Ask { web_search: false })
                && !self.voice_engine.has_reference()
            {
                cfg.memory = self.memory.context()
            }
            self.reply_route = Some(route);
        }
        if let Some(Mode::EditClipboard(seq)) = self.voice_engine.mode() {
            // Read once, only for the explicit Search command, when the user submits.
            let original = if seq != 0 && clipboard::sequence() == seq {
                clipboard::read_text(self.search.hwnd(), 8001)
            } else {
                None
            };
            let Some(text) = original.filter(|s| {
                !s.trim().is_empty()
                    && s.encode_utf16().count() <= 8000
                    && clipboard::sequence() == seq
            }) else {
                self.cancel_voice_inner(false);
                self.notice(if clipboard::sequence() != seq {
                    "Clipboard changed. Edit cancelled."
                } else {
                    "Nothing to edit. Copy up to 8,000 characters first."
                });
                return;
            };
            cfg.screen.selection = text;
            cfg.edit_target = None;
        }
        self.cue(Cue::Submit);
        let writer = self.bar.shelf.writer();
        let island = self.island_mut();
        island.hands_free = false;
        island.scroll = None;
        if let Some(lp) = island.live_preview.as_mut() {
            lp.streaming = false;
        }
        island.mood = avatar::Mood::Thinking;
        island.spectrum = None;
        island.energy = None;
        self.screens[self.notch_at].notch_surface_mut().dirty = true;
        self.voice_engine
            .finish_recording(cfg, writer, &self.bar.prefs);
    }

    /// Cancel active voice capture, request, or TTS playback and return Notch to Rest.
    pub fn cancel_voice(&mut self) {
        self.cancel_voice_inner(true)
    }
    pub(super) fn cancel_voice_inner(&mut self, notify: bool) {
        self.dictation_tap = None;
        if let Some(s) = self.listener() {
            self.notch_at = s;
        }
        self.pending_voice_cue = None;
        let pending = self.write_reply.is_some();
        if notify {
            self.cue(Cue::Cancel);
        }
        self.voice_hold = None;
        self.voice_chord = VoiceChord::None;
        self.voice_target = None;
        self.voice_engine.cancel();
        self.deed_dropped();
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
            self.notice("Nothing to read aloud. This item has no text.");
            return;
        }
        if self.write_reply.is_some() || self.edit_review.is_some() {
            self.cancel_voice();
        }
        self.deed_dropped();
        self.aim_notch();
        self.voice_start = now();
        let island = self.island_mut();
        island.mood = avatar::Mood::Speaking;
        island.elapsed = 0.;
        island.spectrum = Some([0.; 28]);
        island.energy = Some(0.);
        self.island_state(State::Active);
        self.voice_engine.speak_text(
            trimmed.to_owned(),
            self.bar.writable,
            self.bar.prefs.clone(),
        );
    }

    pub(super) fn compare_edit(&mut self) {
        let Some((alternate, _)) = &mut self.edit_review else {
            return;
        };
        // Compare the exact selection used by the worker. It may have
        // recovered the selection after the initial context read timed out.
        let island = self.screens[self.notch_at].island_mut();
        let Some(preview) = island.live_preview.as_mut() else {
            return;
        };
        std::mem::swap(&mut preview.text, alternate);
        preview.label = if preview.label == "Original" {
            "Revision"
        } else {
            "Original"
        }
        .into();
        island.scroll = Some(0);
        self.mark_notches();
    }

    pub(super) fn decide_edit(&mut self, choice: EditChoice) {
        if let Some((_, reply)) = self.edit_review.take() {
            unsafe {
                let _ = UnregisterHotKey(None, WRITE_ESCAPE);
            }
            let island = self.island_mut();
            island.reviewing = false;
            island.review_marks = Default::default();
            island.pressed = None;
            island.mood = avatar::Mood::Thinking;
            if island.asking {
                // Ask goes on with its own lines, and the text is not one.
                island.live_preview = None;
                island.numbers_changed = false;
                island.reply_question.clear()
            }
            let _ = reply.send(choice);
            self.mark_notches();
        }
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

    pub(super) fn clear_active_voice_notch(&mut self) {
        self.session_style = None;
        self.previous_turn = None;
        self.reply_route = None;
        self.reply_id = None;
        self.decide_edit(EditChoice::Cancel);
        self.decide_write(false);
        self.reply_until = None;
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                island.spectrum = None;
                island.energy = None;
                island.live_preview = None;
                island.editing = false;
                island.transcribing = None;
                island.numbers_changed = false;
                island.reviewing = false;
                island.clipboard_edit = false;
                island.asking = false;
                island.hands_free = false;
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
        if self.voice_engine.is_recording()
            && t - self.voice_start >= voice::mic::TAKE_SECONDS as f64
        {
            self.finish_voice();
        }
        if self.dictation_tap.is_some_and(|due| t >= due) {
            self.cancel_voice_inner(false);
        }
        if self.voice_engine.is_active() {
            if let Some(s) = self.listener() {
                self.notch_at = s;
            }
        }
        if let Some((_, cue)) = self.pending_voice_cue.filter(|(due, _)| t >= *due) {
            self.pending_voice_cue = None;
            if self.voice_engine.is_recording() {
                self.cue(cue);
            }
        }
        // Another app can already own Escape. Poll only while approval is pending.
        if self.edit_review.is_some() && unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0 {
            self.decide_edit(EditChoice::Cancel);
        }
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
            }
        }
        if let Some((vk, down_at)) = self.voice_hold {
            if !self.voice_engine.is_recording() {
                self.voice_hold = None;
            } else {
                let held = unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
                if !held {
                    self.voice_hold = None;
                    self.voice_released(t - down_at);
                }
            }
        }

        let events = self.voice_engine.drain();
        for ev in events {
            // Ask waits for the answer to a review, and says nothing while it
            // does. What comes now comes after it: nobody answered in time.
            if self.edit_review.is_some()
                && self.island().asking
                && !matches!(ev, VoiceEvent::Context(_) | VoiceEvent::Hypothesis(_))
            {
                self.decide_edit(EditChoice::Cancel)
            }
            match ev {
                VoiceEvent::Known { spoken } => self.deed_known(spoken),
                VoiceEvent::Act { act, stop, reply } => self.act(act, stop, acts::To::Run(reply)),
                VoiceEvent::Held {
                    held,
                    yes,
                    stop,
                    reply,
                } => self.held(held, yes, stop, acts::To::Run(reply)),
                VoiceEvent::Run(lines) => self.deed_run(lines),
                VoiceEvent::Question {
                    asks,
                    answers,
                    may,
                    reply,
                } => self.deed_question(asks, answers, may, reply),
                VoiceEvent::Consented { what, yes } => self.deed_consented(what, yes),
                VoiceEvent::Ran { says, how } => self.deed_ran(says, how),
                VoiceEvent::Instead(instead) => self.deed_instead(instead),
                VoiceEvent::MemoryDraft(text) => {
                    self.clear_active_voice_notch();
                    self.remember_draft(text)
                }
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
                    if self.write_reply.take().is_some() {
                        unsafe {
                            let _ = UnregisterHotKey(None, WRITE_ESCAPE);
                        }
                    }
                    self.island_mut().connector = None;
                    self.mark_notches();
                }
                VoiceEvent::Research(job) => {
                    // A proof or a read-only run starts nothing on the network.
                    if self.bar.writable {
                        let writer = self
                            .bar
                            .shelf
                            .writer()
                            .filter(|_| self.bar.prefs.keep_answers);
                        self.research_news = None;
                        self.research
                            .start(job, Arc::new(voice::http::WinHttpTransport), writer);
                        self.sync_side()
                    }
                }
                VoiceEvent::StopResearch => {
                    self.research.stop();
                    self.research_news = None;
                    self.sync_side()
                }
                VoiceEvent::Transcribing(route) => {
                    self.island_mut().transcribing = route;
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
                        self.deed_gives_way();
                        let island = self.island_mut();
                        island.mood = avatar::Mood::Searching;
                        island.spectrum = None;
                        island.energy = None;
                        self.island_state(State::Active);
                    }
                    // What is read out stands on the line of Ask already.
                    Phase::Speaking if self.deeds.told.ended => {}
                    Phase::Speaking => {
                        let island = self.island_mut();
                        island.mood = avatar::Mood::Speaking;
                        island.spectrum = Some([0.; 28]);
                        island.energy = Some(0.);
                        self.island_state(State::Active);
                    }
                    Phase::Idle => {
                        if self.island().is_reply() {
                            self.island_mut().mood = avatar::Mood::Idle;
                            self.reply_until = Some(t + self.bar.prefs.reply_seconds as f64);
                            self.mark_notches();
                        } else if self.reply_until.is_none() {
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
                    let style = self.effective_style();
                    let frame = if self.voice_engine.mode() == Some(Mode::Dictate) {
                        self.voice_engine.stabilizer.dictation(
                            Some(&raw),
                            style,
                            &sc,
                            &self.bar.prefs,
                        )
                    } else {
                        self.voice_engine.stabilizer.update(&raw, style, &sc)
                    };
                    let reference = self.voice_engine.has_reference();
                    let island = self.island_mut();
                    if !reference || sc.state == voice::context::ScreenContextState::LocalOcr {
                        island.context_badge = sc.badge();
                    }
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
                    if label == "Assistant reply" {
                        self.deed_gives_way()
                    }
                    if self.bar.prefs.voice_live_preview || label == "Assistant reply" {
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
                VoiceEvent::ReviewEdit {
                    original,
                    revision,
                    instruction,
                    numbers_changed,
                    reply,
                } => {
                    // Ask shows a text here that is too long for a question,
                    // to be written into a field or sent. There is no older
                    // one to compare it with, and a yes to it is always there.
                    let asked = self.island().asking;
                    let marks = if asked {
                        Default::default()
                    } else {
                        island::ReviewMarks::compare(&original, &revision)
                    };
                    self.edit_review = Some((original, reply));
                    // A test takes no key from whoever is at the PC.
                    if !cfg!(test) {
                        unsafe {
                            let _ = RegisterHotKey(
                                None,
                                WRITE_ESCAPE,
                                MOD_NOREPEAT,
                                VK_ESCAPE.0 as u32,
                            );
                        }
                    }
                    let copy_only =
                        !asked && self.bar.prefs.voice_insert_mode == InsertBehavior::CopyOnly;
                    let island = self.island_mut();
                    island.reviewing = true;
                    island.review_marks = marks;
                    island.numbers_changed = numbers_changed;
                    island.copy_only = copy_only;
                    island.editing = !asked;
                    island.pressed = None;
                    island.reply_question = instruction;
                    island.mood = avatar::Mood::Idle;
                    island.scroll = Some(0);
                    island.preview_edits.clear();
                    island.preview_fresh = usize::MAX;
                    island.live_preview = Some(island::LivePreview {
                        label: "Revision".into(),
                        text: revision,
                        ..Default::default()
                    });
                    self.island_state(State::Active);
                    self.mark_notches();
                }
                VoiceEvent::CopyEdit {
                    text,
                    expected,
                    note,
                } => {
                    self.clear_active_voice_notch();
                    let result = if !self.bar.writable {
                        Ok(false)
                    } else if let Some(seq) = expected {
                        clipboard::replace_text(self.search.hwnd(), &text, seq)
                    } else {
                        clipboard::text(self.search.hwnd(), &text).map(|_| true)
                    };
                    match result {
                        Ok(true) => {
                            self.cue(Cue::Success);
                            if let Some(note) = note {
                                self.notice(&format!("Revision copied. {note}"));
                            } else {
                                self.notice("Revision copied");
                            }
                        }
                        Ok(false) => self.notice("Clipboard changed. Edit cancelled."),
                        Err(_) => {
                            self.notice("Couldn’t copy the edit. The clipboard is busy. Try again.")
                        }
                    }
                }
                VoiceEvent::TakeFailed {
                    message,
                    duration_ms,
                    wav,
                } => {
                    let app = self
                        .voice_target
                        .as_ref()
                        .map_or(String::new(), |w| w.process.clone());
                    self.keep_failed(message, duration_ms, app, wav)
                }
                VoiceEvent::Dictated {
                    multiline_selection,
                    text,
                    artifact,
                    words,
                    duration_ms,
                    raw,
                    wav,
                    style,
                } => {
                    let shelf_id = artifact.as_ref().map(|a| a.id);
                    let app = self
                        .voice_target
                        .as_ref()
                        .map_or(String::new(), |w| w.process.clone());
                    if let (Some(a), Some(store)) = (artifact, &mut self.bar.shelf.store) {
                        store.insert(a);
                        self.shelf_changed();
                    }
                    let target = self
                        .voice_target
                        .take()
                        .filter(|_| self.redirect.take().is_none_or(|rx| rx.try_recv().is_ok()));
                    let mode: insert::InsertMode = self.bar.prefs.voice_insert_mode.into();
                    self.bar.shelf.copied = Some(shelf::Copied::Text(text.clone()));
                    self.clear_active_voice_notch();
                    if self.bar.writable {
                        let outcome = insert::insert_text(
                            self.search.hwnd(),
                            target.as_ref(),
                            &text,
                            mode,
                            multiline_selection,
                        );
                        self.voice_last_insert = Some(outcome);
                        self.cue(Cue::Success);
                        self.notice(outcome.notice());
                        if words > 0 {
                            self.activity.record(words);
                            self.ui.dirty = true;
                        }
                        // An edited selection has no raw text and is not a dictation.
                        if !raw.is_empty() {
                            self.keep_dictated(
                                raw,
                                &text,
                                style,
                                duration_ms,
                                Some(outcome),
                                app,
                                shelf_id,
                                wav,
                            );
                        }
                    } else {
                        self.notice("Copied");
                    }
                }
                VoiceEvent::Answered {
                    memories,
                    preference,
                    question,
                    answer,
                    artifact,
                    sources,
                    // The engine keeps it in mind for a follow-up.
                    from: _,
                } => {
                    // "It" is not what an answer spoke of.
                    self.acts.moved_on();
                    self.reply_id = artifact.as_ref().map(|a| a.id);
                    self.cue(Cue::AnswerReady);
                    if let (Some(a), Some(store)) = (artifact, &mut self.bar.shelf.store) {
                        store.insert(a);
                        self.shelf_changed();
                    }
                    self.bar.shelf.copied = Some(shelf::Copied::Text(answer));
                    self.island_mut().reply_question =
                        question.split_whitespace().collect::<Vec<_>>().join(" ");
                    self.island_mut().sources = answers::card_sources(&sources);
                    let status = preference.and_then(|p| self.preference_heard(p));
                    self.island_mut().answer_status = match sources.len() {
                        0 => status.map(str::to_owned).unwrap_or_else(|| match memories {
                            0 => String::new(),
                            1 => "1 memory included".into(),
                            n => format!("{n} memories included"),
                        }),
                        1 => "1 web source".into(),
                        n => format!("{n} web sources"),
                    };
                    self.mark_notches();
                }
                VoiceEvent::SpeechStatus(msg) => {
                    self.ui.voice_notice = Some((false, msg.clone()));
                    self.ui.dirty = true;
                    self.island_mut().answer_status = msg;
                    self.mark_notches();
                }
                VoiceEvent::Notice(msg) | VoiceEvent::Error(msg) if self.deed_broke(&msg) => {}
                VoiceEvent::Notice(msg) | VoiceEvent::Error(msg) => {
                    self.cue(Cue::Alert);
                    self.voice_hold = None;
                    self.voice_target = None;
                    if self.listener().is_some() && self.island().asking {
                        let island = self.island_mut();
                        island.answer_status = "Couldn’t complete Ask".into();
                        island.mood = avatar::Mood::Idle;
                        island.live_preview = Some(island::LivePreview {
                            label: "Assistant reply".into(),
                            text: msg,
                            ..Default::default()
                        });
                        self.reply_until = Some(t + self.bar.prefs.reply_seconds as f64);
                        self.mark_notches();
                    } else {
                        self.clear_active_voice_notch();
                        self.notice(msg);
                    }
                }
                VoiceEvent::Done => {
                    self.deed_over();
                    self.voice_hold = None;
                    self.voice_target = None;
                    self.trim_at = Some(now() + 2.);
                }
            }
        }
        let heard = self.research.drain();
        let news = !heard.is_empty();
        for update in heard {
            use voice::research::Update;
            match update {
                Update::Step(step) => self.side_notch.step = Some(step),
                Update::Ready(done) => self.research_news = Some(ResearchNews::Ready(done)),
                Update::Failed { question, message } => {
                    self.research_news = Some(ResearchNews::Failed { question, message })
                }
            }
        }
        if news {
            // Its row in the Side Notch follows, or goes.
            self.sync_side()
        }
        self.tell_research(t);
    }

    /// Say how the research ended: a short spoken summary on the reply card,
    /// with the full report one click away in Ask history. It waits for a
    /// free Notch, so it never talks over dictation, a review or a reply.
    fn tell_research(&mut self, t: f64) {
        if self.research_news.is_none()
            || self.voice_engine.is_active()
            || self.edit_review.is_some()
            || self.write_reply.is_some()
            || self.reply_until.is_some()
            || self.recorder.is_active()
            // A Notch in use is not free. One at rest is.
            || self.listener().is_some()
            || self.island().state == State::Expanded
        {
            return;
        }
        let (title, text, status, body, artifact) = match self.research_news.take().unwrap() {
            ResearchNews::Ready(done) => {
                let voice::research::Finished {
                    report, artifact, ..
                } = *done;
                // It came from the web, so a follow-up may go back there with
                // it: with the lines on the card, or from Ask history.
                self.voice_engine.came(&report.summary, Origin::Away);
                self.voice_engine.came(&report.body, Origin::Away);
                let n = report.sources.len();
                let status = format!(
                    "Research ready · {n} {}",
                    if n == 1 { "source" } else { "sources" }
                );
                (
                    report.title,
                    report.summary,
                    status,
                    Some(report.body),
                    artifact,
                )
            }
            ResearchNews::Failed { question, message } => (
                question.split_whitespace().collect::<Vec<_>>().join(" "),
                format!("I couldn’t finish that research. {message}"),
                "Research failed".to_owned(),
                None,
                None,
            ),
        };
        self.clear_active_voice_notch();
        self.reply_id = artifact.as_ref().map(|a| a.id);
        if let (Some(a), Some(store)) = (artifact, &mut self.bar.shelf.store) {
            store.insert(a);
            self.shelf_changed();
        }
        // Copy takes the whole report, not only the lines that were spoken.
        self.bar.shelf.copied = Some(shelf::Copied::Text(body.unwrap_or_else(|| text.clone())));
        self.reply_route = Some(self.answer_route());
        self.aim_notch();
        self.cue(if status == "Research failed" {
            Cue::Alert
        } else {
            Cue::ReportReady
        });
        let speak = self.bar.prefs.voice_speak_replies && self.bar.prefs.speech_volume > 0;
        let island = self.island_mut();
        island.asking = true;
        island.reply_question = title;
        island.answer_status = status;
        island.sources.clear();
        island.mood = avatar::Mood::Idle;
        island.scroll = None;
        island.live_preview = Some(island::LivePreview {
            label: "Assistant reply".into(),
            text: text.clone(),
            ..Default::default()
        });
        self.island_state(State::Active);
        self.mark_notches();
        if speak {
            self.voice_start = now();
            self.voice_engine
                .speak_text(text, self.bar.writable, self.bar.prefs.clone());
        } else {
            self.reply_until = Some(t + self.bar.prefs.reply_seconds as f64);
        }
    }
}
