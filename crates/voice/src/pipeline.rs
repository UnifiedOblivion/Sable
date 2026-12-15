//! Voice pipeline orchestrating Listening -> Thinking -> Searching -> Speaking -> Idle.
//!
//! Zero persistent threads or sockets exist at rest. Each active voice capture or
//! request runs on a short-lived worker thread that posts typed events to the host
//! thread and exits immediately on completion.

use crate::bands::LiveSpectrum;
use crate::cleanup;
use crate::http::{
    AskRequest, CleanupRequest, SttRequest, Transport, WinHttpTransport, DEFAULT_ASK_MODEL,
    DEFAULT_STT_MODEL,
};
use crate::mic::{self, CaptureResult, MicSession};
use crate::tts;
use crate::{context::ScreenContext, live_stream::Stabilizer, local::Local, sapi};
use artifacts::{Artifact, Writer};
use platform_win::preferences::CleanupStyle;
use platform_win::{
    insert::WindowIdentity,
    preferences::{LocalSttEngine, Preferences, ScreenContextMode, VoiceMode},
};
use std::sync::Mutex;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc, Arc,
};

static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);

/// Number of in-flight voice pipeline worker threads (HTTP / TTS). Strictly 0 at rest.
pub fn active_workers() -> usize {
    ACTIVE_WORKERS.load(Ordering::SeqCst)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dictate,
    Ask { web_search: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Listening,
    Thinking,
    Searching,
    Speaking,
}

#[derive(Clone, Debug)]
pub struct PipelineConfig {
    pub connectors: Vec<platform_win::preferences::ConnectorConfig>,
    pub write_safety: platform_win::preferences::ConnectorWriteSafety,
    pub screen: ScreenContext,
    pub local_ai: bool,
    pub animate_final: bool,
    pub stt_model: String,
    pub ask_model: String,
    pub speak_replies: bool,
    /// When false (proof/test), TTS generates real PCM & exercises WASAPI render silently.
    pub audible_tts: bool,
    /// Dictation cleanup style (`Raw`, `Clean`, `Concise`, `Email`, `Code`).
    pub cleanup_style: CleanupStyle,
    /// Whether to stream interim/final preview text into the Active Notch card.
    pub live_preview: bool,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            connectors: Vec::new(),
            write_safety: Default::default(),
            screen: ScreenContext::default(),
            local_ai: false,
            animate_final: false,
            stt_model: DEFAULT_STT_MODEL.into(),
            ask_model: DEFAULT_ASK_MODEL.into(),
            speak_replies: true,
            audible_tts: true,
            cleanup_style: CleanupStyle::Clean,
            live_preview: true,
        }
    }
}

#[derive(Debug, Clone)]
pub enum VoiceEvent {
    Lookup {
        preset: Option<platform_win::preferences::ConnectorPreset>,
        name: String,
    },
    ConfirmWrite {
        preset: Option<platform_win::preferences::ConnectorPreset>,
        name: String,
        summary: String,
        preview: String,
        reply: mpsc::Sender<bool>,
    },
    ConnectorDone,
    Context(String),
    Hypothesis(String),
    Phase(Phase),
    LivePreview {
        label: String,
        text: String,
        interim: String,
        style: String,
        streaming: bool,
    },
    Dictated {
        text: String,
        artifact: Option<Artifact>,
        duration_ms: u32,
    },
    Answered {
        question: String,
        answer: String,
        sources: Vec<(String, String)>,
        artifact: Option<Artifact>,
    },
    Notice(String),
    Error(String),
    Done,
}

/// Optional callback notified whenever an event is pushed to the channel
/// (typically `PostThreadMessageW` to wake the host Win32 loop).
pub type WakeFn = Arc<dyn Fn() + Send + Sync>;

/// Owns the active voice session (if any) on the UI thread.
pub struct Engine {
    pub stabilizer: Stabilizer,
    screen: Arc<Mutex<ScreenContext>>,
    preview_stop: Arc<AtomicBool>,
    pub spectrum: Arc<LiveSpectrum>,
    tx: mpsc::Sender<VoiceEvent>,
    rx: mpsc::Receiver<VoiceEvent>,
    wake: WakeFn,
    phase: Phase,
    mode: Option<Mode>,
    mic: Option<MicSession>,
    cancel: Arc<AtomicBool>,
    last_open_ms: Option<f64>,
}

impl Engine {
    pub fn new(wake: WakeFn) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            stabilizer: Stabilizer::default(),
            screen: Default::default(),
            preview_stop: Arc::new(AtomicBool::new(false)),
            spectrum: Arc::new(LiveSpectrum::new()),
            tx,
            rx,
            wake,
            phase: Phase::Idle,
            mode: None,
            mic: None,
            cancel: Arc::new(AtomicBool::new(false)),
            last_open_ms: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn mode(&self) -> Option<Mode> {
        self.mode
    }

    pub fn is_recording(&self) -> bool {
        self.mic.is_some()
    }

    pub fn is_active(&self) -> bool {
        self.phase != Phase::Idle || self.mic.is_some()
    }

    pub fn last_open_ms(&self) -> Option<f64> {
        self.last_open_ms
    }

    /// Drain pending events from pipeline workers and keep `self.phase` synchronized.
    pub fn drain(&mut self) -> Vec<VoiceEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            match &ev {
                VoiceEvent::Phase(p) => self.phase = *p,
                VoiceEvent::Done => {
                    self.phase = Phase::Idle;
                    self.mode = None;
                    self.screen = Default::default();
                    self.stabilizer = Stabilizer::default();
                }
                _ => {}
            }
            out.push(ev);
        }
        out
    }

    /// Begin live WASAPI microphone recording in `mode`.
    pub fn start_recording(&mut self, mode: Mode) -> Result<f64, String> {
        self.cancel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel;
        let session = MicSession::start(self.spectrum.clone())?;
        let open_ms = session.open_ms();
        self.last_open_ms = Some(open_ms);
        self.mic = Some(session);
        self.mode = Some(mode);
        self.phase = Phase::Listening;
        Ok(open_ms)
    }

    pub fn screen(&self) -> ScreenContext {
        self.screen.lock().unwrap().clone()
    }

    /// Replacing the receiver drops late results from a cancelled turn, even
    /// when a WinHTTP read was already in progress when the user switched.
    fn reset_events(&mut self) {
        (self.tx, self.rx) = mpsc::channel();
    }

    pub fn preview(&mut self, p: &Preferences, target: Option<WindowIdentity>, capture: bool) {
        let Some(session) = &self.mic else { return };
        let stream = session.feed.clone();
        self.preview_stop.store(true, Ordering::Release);
        self.reset_events();
        self.preview_stop = Arc::new(AtomicBool::new(false));
        self.stabilizer = Stabilizer::default();
        if crate::simulated() {
            return;
        }
        if capture {
            self.screen = Default::default();
            if p.screen_context_mode != ScreenContextMode::Off {
                let (screen, p, tx, wake) = (
                    self.screen.clone(),
                    p.clone(),
                    self.tx.clone(),
                    self.wake.clone(),
                );
                let target = target.map(|t| (t.hwnd, t.pid, t.process));
                spawn_worker("sable-voice-context", move || {
                    let sc = crate::context::capture(&p, target.as_ref());
                    let badge = sc.badge();
                    *screen.lock().unwrap() = sc;
                    emit(&tx, &wake, VoiceEvent::Context(badge));
                });
            }
        }
        if !p.voice_live_preview {
            return;
        }
        let (p, screen, stop, tx, wake) = (
            p.clone(),
            self.screen.clone(),
            self.preview_stop.clone(),
            self.tx.clone(),
            self.wake.clone(),
        );
        spawn_worker("sable-live-text", move || {
            let publish = |text: String| {
                if !stop.load(Ordering::Acquire) && !text.is_empty() {
                    emit(&tx, &wake, VoiceEvent::Hypothesis(text))
                }
            };
            if p.voice_mode == VoiceMode::Local
                && crate::local::effective(&p) == LocalSttEngine::WindowsOffline
            {
                let _ = sapi::recognize(stream, stop.clone(), publish);
                return;
            }
            let deepgram = p.voice_mode == VoiceMode::Cloud && crate::secrets::has_deepgram_key();
            if deepgram && crate::http::deepgram_stream(&stream, &stop, publish).is_ok() {
                return;
            }
            let stride = if deepgram { 12800 } else { 24000 };
            let mut next = stride;
            let mut offset = 0;
            let mut prefix = String::new();
            loop {
                let mut pcm = stream.pcm.lock().unwrap();
                while pcm.len() < next
                    && !stop.load(Ordering::Acquire)
                    && !stream.closed.load(Ordering::Acquire)
                {
                    pcm = stream
                        .ready
                        .wait_timeout(pcm, std::time::Duration::from_millis(100))
                        .unwrap()
                        .0;
                }
                if stop.load(Ordering::Acquire) || stream.closed.load(Ordering::Acquire) {
                    break;
                }
                let end = pcm.len().min(offset + 16 * 16000);
                let samples = pcm[offset..end].to_vec();
                drop(pcm);
                next = end + stride;
                if !samples.iter().any(|s| s.unsigned_abs() > 150) {
                    offset = end;
                    continue;
                }
                let wav = mic::encode_wav(&mic::normalize_i16(&samples), mic::TARGET_RATE);
                let req = SttRequest {
                    model: &p.voice_stt_model,
                    wav: &wav,
                };
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let result = if p.voice_mode == VoiceMode::Local {
                    let context = screen.lock().unwrap().clone();
                    Local {
                        prefs: p.clone(),
                        screen: context,
                        stop: stop.clone(),
                    }
                    .transcribe(&req)
                } else if deepgram {
                    crate::http::deepgram_transcribe_wav(&wav)
                } else {
                    WinHttpTransport.transcribe(&req)
                };
                if let Ok(text) = result {
                    let full = format!("{prefix}{text}");
                    publish(full.clone());
                    if end - offset >= 16 * 16000 {
                        prefix = format!("{full} ");
                        offset = end
                    }
                } else if end - offset >= 16 * 16000 {
                    offset = end
                }
            }
        });
    }

    pub fn finish_recording(
        &mut self,
        mut config: PipelineConfig,
        writer: Option<Writer>,
        p: &Preferences,
    ) {
        self.preview_stop.store(true, Ordering::Release);
        self.reset_events();
        config.screen = self.screen();
        let mode = self.mode.unwrap_or(Mode::Dictate);
        let Some(session) = self.mic.take() else {
            return;
        };
        let capture = session.stop();
        let (mode, transport): (Mode, Arc<dyn Transport>) = if p.voice_mode == VoiceMode::Local {
            let mode = if matches!(mode, Mode::Ask { .. }) {
                Mode::Ask { web_search: false }
            } else {
                mode
            };
            (
                mode,
                Arc::new(Local {
                    prefs: p.clone(),
                    screen: config.screen.clone(),
                    stop: self.cancel.clone(),
                }),
            )
        } else {
            (mode, Arc::new(WinHttpTransport))
        };
        self.launch(capture, mode, config, writer, transport);
    }

    /// Stop recording and process it with an injected `Transport`.
    pub fn finish_recording_with(
        &mut self,
        config: PipelineConfig,
        writer: Option<Writer>,
        transport: Arc<dyn Transport>,
    ) {
        let Some(session) = self.mic.take() else {
            return;
        };
        let mode = self.mode.unwrap_or(Mode::Dictate);
        let capture = session.stop();
        self.submit_capture(capture, mode, config, writer, transport);
    }

    /// Run a complete pipeline against pre-captured WAV audio (used by scripted
    /// tests and `--phase2-proof` to verify STT, Ask+Web, artifacts, and TTS
    /// cleanly without requiring someone to speak into a live microphone).
    pub fn submit_capture(
        &mut self,
        capture: CaptureResult,
        mode: Mode,
        config: PipelineConfig,
        writer: Option<Writer>,
        transport: Arc<dyn Transport>,
    ) {
        self.cancel();
        self.cancel = Arc::new(AtomicBool::new(false));
        self.launch(capture, mode, config, writer, transport);
    }
    fn launch(
        &mut self,
        capture: CaptureResult,
        mode: Mode,
        config: PipelineConfig,
        writer: Option<Writer>,
        transport: Arc<dyn Transport>,
    ) {
        let cancel = self.cancel.clone();
        self.mode = Some(mode);
        self.phase = Phase::Thinking;

        let tx = self.tx.clone();
        let wake = self.wake.clone();
        let spectrum = self.spectrum.clone();

        spawn_worker("sable-voice-pipeline", move || {
            run_pipeline(
                capture, mode, config, writer, transport, spectrum, cancel, &tx, &wake,
            );
        });
    }

    /// Speak arbitrary text (e.g., from Search Preview Pane `Speak` button) on a
    /// short-lived TTS worker feeding `self.spectrum`.
    pub fn speak_text(&mut self, text: String, audible: bool) {
        self.cancel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel.clone();
        self.phase = Phase::Speaking;

        let tx = self.tx.clone();
        let wake = self.wake.clone();
        let spectrum = self.spectrum.clone();

        spawn_worker("sable-voice-tts", move || {
            emit(&tx, &wake, VoiceEvent::Phase(Phase::Speaking));
            if let Err(e) = tts::speak_with_spectrum(&text, &spectrum, &cancel, audible) {
                if !cancel.load(Ordering::Acquire) {
                    emit(&tx, &wake, VoiceEvent::Error(e));
                }
            }
            spectrum.clear();
            emit(&tx, &wake, VoiceEvent::Phase(Phase::Idle));
            emit(&tx, &wake, VoiceEvent::Done);
        });
    }

    /// Cancel any active recording, network request, or speech playback.
    pub fn cancel(&mut self) {
        self.preview_stop.store(true, Ordering::Release);
        self.reset_events();
        self.screen = Default::default();
        self.stabilizer = Stabilizer::default();
        self.cancel.store(true, Ordering::Release);
        if let Some(mic) = self.mic.take() {
            mic.cancel();
        }
        self.spectrum.clear();
        self.phase = Phase::Idle;
        self.mode = None;
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn spawn_worker(name: &str, f: impl FnOnce() + Send + 'static) {
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
        }
    }
    ACTIVE_WORKERS.fetch_add(1, Ordering::SeqCst);
    let _ = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let _guard = Guard;
            f();
        })
        .map_err(|_| {
            ACTIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
        });
}

fn emit(tx: &mpsc::Sender<VoiceEvent>, wake: &WakeFn, ev: VoiceEvent) {
    let _ = tx.send(ev);
    wake();
}

#[allow(clippy::too_many_arguments)]
fn run_pipeline(
    capture: CaptureResult,
    mode: Mode,
    config: PipelineConfig,
    writer: Option<Writer>,
    transport: Arc<dyn Transport>,
    spectrum: Arc<LiveSpectrum>,
    cancel: Arc<AtomicBool>,
    tx: &mpsc::Sender<VoiceEvent>,
    wake: &WakeFn,
) {
    if cancel.load(Ordering::Acquire) {
        emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
        emit(tx, wake, VoiceEvent::Done);
        return;
    }

    if capture.wav.len() <= 44 || capture.samples.is_empty() {
        emit(tx, wake, VoiceEvent::Notice("No audio captured".into()));
        emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
        emit(tx, wake, VoiceEvent::Done);
        return;
    }

    emit(tx, wake, VoiceEvent::Phase(Phase::Thinking));
    let stt_res = transport.transcribe(&SttRequest {
        model: &config.stt_model,
        wav: &capture.wav,
    });
    if cancel.load(Ordering::Acquire) {
        emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
        emit(tx, wake, VoiceEvent::Done);
        return;
    }

    let text = match stt_res {
        Ok(t) => t.trim().to_owned(),
        Err(e) => {
            emit(tx, wake, VoiceEvent::Error(e.to_string()));
            emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
            emit(tx, wake, VoiceEvent::Done);
            return;
        }
    };

    if text.is_empty() {
        emit(tx, wake, VoiceEvent::Notice("Didn't catch anything".into()));
        emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
        emit(tx, wake, VoiceEvent::Done);
        return;
    }

    let style_chip = cleanup::style_label(config.cleanup_style).to_owned();
    match mode {
        Mode::Dictate => {
            let ai = cleanup::needs_llm_cleanup(config.cleanup_style)
                || (config.local_ai && config.cleanup_style == CleanupStyle::Clean);
            if config.live_preview && ai {
                emit(
                    tx,
                    wake,
                    VoiceEvent::LivePreview {
                        label: "Live dictation".into(),
                        text: text.clone(),
                        interim: String::new(),
                        style: style_chip.clone(),
                        streaming: true,
                    },
                );
            }
            let cleaned = if config.cleanup_style == CleanupStyle::Raw {
                cleanup::apply_local(&text, CleanupStyle::Raw)
            } else if ai {
                transport
                    .cleanup(&CleanupRequest {
                        screen: &config.screen,
                        model: &config.ask_model,
                        raw: &text,
                        style: config.cleanup_style,
                    })
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .map(|t| cleanup::correct_terms(&t, &config.screen.terms))
                    .unwrap_or_else(|| cleanup::format(&text, config.cleanup_style, &config.screen))
            } else {
                cleanup::format(&text, config.cleanup_style, &config.screen)
            };
            if cancel.load(Ordering::Acquire) {
                emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
                emit(tx, wake, VoiceEvent::Done);
                return;
            }
            if config.live_preview {
                emit(
                    tx,
                    wake,
                    VoiceEvent::LivePreview {
                        label: "Live dictation".into(),
                        text: cleaned.clone(),
                        interim: String::new(),
                        style: style_chip,
                        streaming: false,
                    },
                );
            }
            if config.live_preview && config.animate_final {
                std::thread::sleep(std::time::Duration::from_millis(280));
                if cancel.load(Ordering::Acquire) {
                    return;
                }
            }
            let cleaned = if config.cleanup_style != CleanupStyle::Raw
                && config.screen.before_caret.ends_with(char::is_alphanumeric)
                && cleaned.starts_with(char::is_alphanumeric)
            {
                format!(" {cleaned}")
            } else {
                cleaned
            };
            let artifact = writer
                .as_ref()
                .and_then(|w| w.transcript(&cleaned, capture.duration_ms).ok());
            emit(
                tx,
                wake,
                VoiceEvent::Dictated {
                    text: cleaned,
                    artifact,
                    duration_ms: capture.duration_ms,
                },
            );
            emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
            emit(tx, wake, VoiceEvent::Done);
        }
        Mode::Ask { web_search } => {
            let prompt = cleanup::format(&text, CleanupStyle::Clean, &config.screen);
            if config.live_preview {
                emit(
                    tx,
                    wake,
                    VoiceEvent::LivePreview {
                        label: if web_search {
                            "Web Ask".into()
                        } else {
                            "Voice Ask".into()
                        },
                        text: prompt.clone(),
                        interim: String::new(),
                        style: style_chip.clone(),
                        streaming: true,
                    },
                );
            }
            // `Phase::Searching` (Celestial Meridian Globe) is active STRICTLY while
            // the web-search network request is in flight.
            if web_search {
                emit(tx, wake, VoiceEvent::Phase(Phase::Searching));
            }
            let request = AskRequest {
                screen: &config.screen,
                model: &config.ask_model,
                prompt: &prompt,
                web_search,
            };
            let reply_res = if config.connectors.iter().any(|c| {
                c.enabled && c.access != platform_win::preferences::ConnectorAccess::Disabled
            }) {
                crate::connectors::ask(&config, &request, transport.as_ref(), &cancel, |ev| {
                    emit(tx, wake, ev)
                })
            } else {
                transport.ask(&request)
            };
            // Immediately exit Searching as soon as the web call completes.
            if web_search && !cancel.load(Ordering::Acquire) {
                emit(tx, wake, VoiceEvent::Phase(Phase::Thinking));
            }
            if cancel.load(Ordering::Acquire) {
                emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
                emit(tx, wake, VoiceEvent::Done);
                return;
            }
            let reply = match reply_res {
                Ok(r) if !r.text.trim().is_empty() => r,
                Ok(_) => {
                    emit(tx, wake, VoiceEvent::Notice("No answer returned".into()));
                    emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
                    emit(tx, wake, VoiceEvent::Done);
                    return;
                }
                Err(e) => {
                    emit(tx, wake, VoiceEvent::Error(e.to_string()));
                    emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
                    emit(tx, wake, VoiceEvent::Done);
                    return;
                }
            };

            let artifact = writer
                .as_ref()
                .and_then(|w| w.note(&prompt, &reply.text).ok());
            let answer_text = reply.text.clone();
            if config.live_preview {
                emit(
                    tx,
                    wake,
                    VoiceEvent::LivePreview {
                        label: "Assistant reply".into(),
                        text: answer_text.clone(),
                        interim: String::new(),
                        style: style_chip,
                        streaming: false,
                    },
                );
            }
            emit(
                tx,
                wake,
                VoiceEvent::Answered {
                    question: prompt,
                    answer: reply.text,
                    sources: reply.sources,
                    artifact,
                },
            );

            if config.speak_replies && !cancel.load(Ordering::Acquire) {
                emit(tx, wake, VoiceEvent::Phase(Phase::Speaking));
                let _ =
                    tts::speak_with_spectrum(&answer_text, &spectrum, &cancel, config.audible_tts);
                spectrum.clear();
            }
            emit(tx, wake, VoiceEvent::Phase(Phase::Idle));
            emit(tx, wake, VoiceEvent::Done);
        }
    }
}

/// Helper to build a synthetic `CaptureResult` (e.g., 1 kHz tone) for scripted tests/proofs.
pub fn synthetic_capture(freq_hz: f32, duration_ms: u32) -> CaptureResult {
    let n = (mic::TARGET_RATE as usize * duration_ms as usize) / 1000;
    let samples: Vec<i16> = (0..n)
        .map(|i| {
            let v = (std::f32::consts::TAU * freq_hz * i as f32 / mic::TARGET_RATE as f32).sin();
            (v * 20_000.0) as i16
        })
        .collect();
    let wav = mic::encode_wav(&samples, mic::TARGET_RATE);
    CaptureResult {
        samples,
        wav,
        duration_ms,
        peak: 0.61,
        open_ms: 0.0,
    }
}

/// Wait until all voice capture and pipeline workers have exited.
pub fn workers_alive() -> usize {
    mic::active_threads() + active_workers()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{AskReply, VoiceError};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    struct ScriptedTransport {
        transcript: String,
        answer: String,
        log: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Transport for ScriptedTransport {
        fn transcribe(&self, _req: &SttRequest<'_>) -> Result<String, VoiceError> {
            self.log.lock().unwrap().push("stt_start");
            std::thread::sleep(Duration::from_millis(15));
            self.log.lock().unwrap().push("stt_end");
            Ok(self.transcript.clone())
        }

        fn ask(&self, req: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
            self.log.lock().unwrap().push(if req.web_search {
                "web_start"
            } else {
                "ask_start"
            });
            std::thread::sleep(Duration::from_millis(20));
            self.log
                .lock()
                .unwrap()
                .push(if req.web_search { "web_end" } else { "ask_end" });
            Ok(AskReply {
                text: self.answer.clone(),
                sources: vec![("https://example.com".into(), "Example".into())],
            })
        }
    }

    #[test]
    fn searching_phase_is_strictly_bounded_to_web_request() {
        let log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let transport = Arc::new(ScriptedTransport {
            transcript: "What is the current Rust release?".into(),
            answer: "Rust 1.94 is the latest stable release.".into(),
            log: log.clone(),
        });
        let mut engine = Engine::new(Arc::new(|| {}));
        let root = std::env::temp_dir().join(format!("sable-voice-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let save = |p: &std::path::Path, d: &[u8]| std::fs::write(p, d);
        let store = artifacts::Store::open(&root, save).unwrap();

        engine.submit_capture(
            synthetic_capture(1000.0, 250),
            Mode::Ask { web_search: true },
            PipelineConfig {
                speak_replies: true,
                audible_tts: false,
                ..Default::default()
            },
            Some(store.writer()),
            transport,
        );

        let mut phases = Vec::new();
        let mut answered = None;
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            for ev in engine.drain() {
                match ev {
                    VoiceEvent::Phase(p) => phases.push(p),
                    VoiceEvent::Answered {
                        question,
                        answer,
                        artifact,
                        ..
                    } => answered = Some((question, answer, artifact)),
                    VoiceEvent::Done => break,
                    _ => {}
                }
            }
            if !engine.is_active() && workers_alive() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(workers_alive(), 0);
        // Verify exact phase sequence: Thinking (STT) -> Searching (web call) -> Thinking -> Speaking -> Idle.
        let search_idx = phases.iter().position(|&p| p == Phase::Searching).unwrap();
        assert_eq!(phases[0], Phase::Thinking);
        assert_eq!(phases[search_idx - 1], Phase::Thinking);
        assert_eq!(phases[search_idx + 1], Phase::Thinking);
        assert!(phases[search_idx + 2..].contains(&Phase::Speaking));
        assert_eq!(phases.last(), Some(&Phase::Idle));
        assert_eq!(phases.iter().filter(|&&p| p == Phase::Searching).count(), 1);

        let (q, a, art) = answered.expect("answered event");
        assert_eq!(q, "What is the current Rust release?");
        assert_eq!(a, "Rust 1.94 is the latest stable release.");
        let art = art.expect("saved note artifact");
        assert_eq!(art.kind, artifacts::Kind::Note);
        assert!(art.file.as_deref().unwrap().is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dictate_saves_transcript_and_never_enters_searching() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let transport = Arc::new(ScriptedTransport {
            transcript: "Ship Phase 2B cleanly.".into(),
            answer: String::new(),
            log,
        });
        let mut engine = Engine::new(Arc::new(|| {}));
        let root = std::env::temp_dir().join(format!("sable-voice-dictate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let save = |p: &std::path::Path, d: &[u8]| std::fs::write(p, d);
        let store = artifacts::Store::open(&root, save).unwrap();

        engine.submit_capture(
            synthetic_capture(1000.0, 300),
            Mode::Dictate,
            PipelineConfig::default(),
            Some(store.writer()),
            transport,
        );

        let mut phases = Vec::new();
        let mut dictated = None;
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            for ev in engine.drain() {
                match ev {
                    VoiceEvent::Phase(p) => phases.push(p),
                    VoiceEvent::Dictated { text, artifact, .. } => {
                        dictated = Some((text, artifact))
                    }
                    VoiceEvent::Done => break,
                    _ => {}
                }
            }
            if !engine.is_active() && workers_alive() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(workers_alive(), 0);
        assert!(!phases.contains(&Phase::Searching));
        assert_eq!(phases.last(), Some(&Phase::Idle));
        let (text, art) = dictated.expect("dictated event");
        assert_eq!(text, "Ship Phase 2B cleanly.");
        let art = art.expect("transcript artifact");
        assert_eq!(art.kind, artifacts::Kind::Transcript);
        assert_eq!(art.dur_ms, 300);
        let _ = std::fs::remove_dir_all(&root);
    }
}
