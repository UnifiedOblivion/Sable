//! Native Windows SpeechSynthesizer (`Windows.Media.SpeechSynthesis`) +
//! event-driven WASAPI render playback with live 28-band FFT visual feedback.
//!
//! Synthesis and playback run on a short-lived worker thread that releases
//! WinRT, COM, and WASAPI completely as soon as speech ends or is cancelled.

use crate::bands::{Analyzer, LiveSpectrum};
use platform_win::preferences::{Preferences, SpeechProvider};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::{GUID, HSTRING};
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

const WAVE_FORMAT_PCM_TAG: u16 = 1;
/// Standard `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` (`{00000003-0000-0010-8000-00aa00389b71}`).
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

/// Decoded mono PCM produced by Windows SpeechSynthesizer.
#[derive(Debug, Clone)]
pub struct SynthesizedPcm {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    pub wav_bytes: usize,
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Synthesize `text` to mono `f32` PCM via Windows `SpeechSynthesizer`.
/// Runs WinRT initialization and tears down `SpeechSynthesizer` & stream cleanly.
pub fn synthesize_pcm(text: &str) -> Result<SynthesizedPcm, String> {
    windows_speech(text, &Preferences::default())
}
fn windows_speech(text: &str, p: &Preferences) -> Result<SynthesizedPcm, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Nothing to speak".into());
    }
    let ro_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let res = synthesize_inner(trimmed, p);
    if ro_ok {
        unsafe { RoUninitialize() };
    }
    res
}

pub fn windows_voices() -> Vec<String> {
    let init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let list = SpeechSynthesizer::AllVoices()
        .map(|v| {
            v.into_iter()
                .filter_map(|voice| voice.DisplayName().ok().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    if init {
        unsafe { RoUninitialize() };
    }
    list
}
fn synthesize_inner(text: &str, p: &Preferences) -> Result<SynthesizedPcm, String> {
    let synth =
        SpeechSynthesizer::new().map_err(|e| format!("SpeechSynthesizer unavailable: {e}"))?;
    if !p.windows_voice.is_empty() {
        if let Ok(voices) = SpeechSynthesizer::AllVoices() {
            if let Some(v) = voices
                .into_iter()
                .find(|v| v.DisplayName().is_ok_and(|s| s == p.windows_voice.as_str()))
            {
                synth.SetVoice(&v).map_err(|e| e.to_string())?;
            }
        }
    }
    if let Ok(options) = synth.Options() {
        let _ = options.SetSpeakingRate(p.speech_speed as f64 / 100.);
    }
    let stream = synth
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))
        .map_err(|e| format!("SynthesizeTextToStreamAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("Speech synthesis failed: {e}"))?;

    let size = stream
        .Size()
        .map_err(|e| format!("Stream size failed: {e}"))? as usize;
    let mut wav = vec![0u8; size];
    if size > 0 {
        let input = stream
            .GetInputStreamAt(0)
            .map_err(|e| format!("GetInputStreamAt failed: {e}"))?;
        let reader = DataReader::CreateDataReader(&input)
            .map_err(|e| format!("CreateDataReader failed: {e}"))?;
        reader
            .LoadAsync(size as u32)
            .map_err(|e| format!("DataReader LoadAsync failed: {e}"))?
            .join()
            .map_err(|e| format!("DataReader load failed: {e}"))?;
        reader
            .ReadBytes(&mut wav)
            .map_err(|e| format!("DataReader ReadBytes failed: {e}"))?;
        let _ = reader.Close();
        let _ = input.Close();
    }
    let _ = stream.Close();
    let _ = synth.Close();
    drop(stream);
    drop(synth);

    let (sample_rate, samples) = parse_wav_mono_f32(&wav)?;
    Ok(SynthesizedPcm {
        sample_rate,
        samples,
        wav_bytes: wav.len(),
    })
}

/// Parse a RIFF/WAVE buffer (handling arbitrary subchunks before `data`) into
/// mono `f32` samples and its sample rate.
pub fn parse_wav_mono_f32(wav: &[u8]) -> Result<(u32, Vec<f32>), String> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("Invalid WAV header".into());
    }
    let mut offset = 12usize;
    let mut format_tag = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while offset + 8 <= wav.len() {
        let id = &wav[offset..offset + 4];
        let size = u32::from_le_bytes(wav[offset + 4..offset + 8].try_into().unwrap()) as usize;
        offset += 8;
        let end = (offset + size).min(wav.len());
        let chunk = &wav[offset..end];
        if id == b"fmt " && chunk.len() >= 16 {
            format_tag = u16::from_le_bytes(chunk[0..2].try_into().unwrap());
            channels = u16::from_le_bytes(chunk[2..4].try_into().unwrap());
            sample_rate = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
            bits_per_sample = u16::from_le_bytes(chunk[14..16].try_into().unwrap());
        } else if id == b"data" {
            data_slice = Some(chunk);
            break;
        }
        // Chunks are word-aligned (padded to even byte boundary).
        offset += size + (size & 1);
    }

    let data = data_slice.ok_or_else(|| "WAV missing data chunk".to_string())?;
    if sample_rate == 0 || channels == 0 {
        return Err("WAV missing fmt chunk".into());
    }
    let ch = channels as usize;
    let inv = 1.0 / ch as f32;
    let mut mono = Vec::new();
    match (format_tag, bits_per_sample) {
        (1, 16) => {
            let frames = data.len() / (2 * ch);
            mono.reserve(frames);
            for frame in data.chunks_exact(2 * ch) {
                let mut sum = 0.0f32;
                for c in 0..ch {
                    let s = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]);
                    sum += s as f32 / 32768.0;
                }
                mono.push(sum * inv);
            }
        }
        (3, 32) => {
            let frames = data.len() / (4 * ch);
            mono.reserve(frames);
            for frame in data.chunks_exact(4 * ch) {
                let mut sum = 0.0f32;
                for c in 0..ch {
                    let s = f32::from_le_bytes(frame[c * 4..c * 4 + 4].try_into().unwrap());
                    sum += s;
                }
                mono.push(sum * inv);
            }
        }
        _ => {
            return Err(format!(
                "Unsupported synthesized WAV format tag={format_tag} bits={bits_per_sample}"
            ))
        }
    }
    Ok((sample_rate, mono))
}

#[derive(Clone, Copy)]
enum RenderSampleKind {
    F32,
    I16,
}

fn inspect_render_format(
    fmt: *const WAVEFORMATEX,
) -> Result<(u32, usize, RenderSampleKind), String> {
    let wf = unsafe { &*fmt };
    let rate = wf.nSamplesPerSec;
    let channels = wf.nChannels as usize;
    let bits = wf.wBitsPerSample;
    let tag = wf.wFormatTag;
    if rate == 0 || channels == 0 {
        return Err("Invalid output wave format".into());
    }
    let kind = if tag as u32 == WAVE_FORMAT_IEEE_FLOAT && bits == 32 {
        RenderSampleKind::F32
    } else if tag == WAVE_FORMAT_PCM_TAG && bits == 16 {
        RenderSampleKind::I16
    } else if tag as u32 == WAVE_FORMAT_EXTENSIBLE && wf.cbSize >= 22 {
        let ext = unsafe { &*(fmt as *const WAVEFORMATEXTENSIBLE) };
        let sub = unsafe { std::ptr::addr_of!(ext.SubFormat).read_unaligned() };
        if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
            RenderSampleKind::F32
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM && bits == 16 {
            RenderSampleKind::I16
        } else {
            return Err(format!("Unsupported output format ({bits}-bit)"));
        }
    } else {
        return Err(format!("Unsupported output wave tag {tag} ({bits}-bit)"));
    };
    Ok((rate, channels, kind))
}

fn resample_mono(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let out_len = (input.len() as f64 / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = (pos as usize).min(input.len() - 1);
        let next = (idx + 1).min(input.len() - 1);
        let frac = (pos - idx as f64) as f32;
        out.push(input[idx] + (input[next] - input[idx]) * frac);
    }
    out
}

/// Synthesize and play `text` via WASAPI render while feeding live 28-band FFT
/// and RMS into `spectrum`. When `audible` is false (proof mode), exercises the
/// real SpeechSynthesizer, FFT feed, and WASAPI render open/write/stop/release
/// with silent output frames so automated proofs never disturb the desktop speakers.
pub fn speak_with_spectrum(
    text: &str,
    spectrum: &Arc<LiveSpectrum>,
    cancel: &Arc<AtomicBool>,
    audible: bool,
) -> Result<SynthesizedPcm, String> {
    if cancel.load(Ordering::Acquire) {
        return Err("Cancelled".into());
    }
    let pcm = synthesize_pcm(text)?;
    if cancel.load(Ordering::Acquire) {
        return Ok(pcm);
    }
    // Feed spectrum and exercise WASAPI render cleanly.
    let _ = play_pcm_wasapi(&pcm, Some(spectrum), cancel, audible);
    spectrum.clear();
    Ok(pcm)
}

fn decode_speech(mime: &str, data: &[u8]) -> Result<SynthesizedPcm, String> {
    if data.starts_with(b"RIFF") {
        let (sample_rate, samples) = parse_wav_mono_f32(data)?;
        return Ok(SynthesizedPcm {
            sample_rate,
            samples,
            wav_bytes: data.len(),
        });
    }
    let mime = mime.to_ascii_lowercase();
    if !(mime.starts_with("audio/pcm")
        || mime.starts_with("audio/l16")
        || mime.starts_with("application/octet-stream")
        || mime.starts_with("audio/x-pcm"))
        || data.len() < 2
    {
        return Err("Voice needs 16-bit PCM audio".into());
    }
    let field = |name: &str| {
        mime.split(';')
            .find_map(|p| p.trim().strip_prefix(name)?.parse::<u32>().ok())
    };
    let sample_rate = field("rate=").unwrap_or(24000);
    let channels = field("channels=").unwrap_or(1) as usize;
    if !(8000..=96000).contains(&sample_rate)
        || !(1..=2).contains(&channels)
        || !data.len().is_multiple_of(2 * channels)
    {
        return Err("Unexpected speech format".into());
    }
    let samples = data
        .chunks_exact(2 * channels)
        .map(|frame| {
            frame
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| i16::from_le_bytes(*v) as f32 / 32768.)
                .sum::<f32>()
                / channels as f32
        })
        .collect();
    Ok(SynthesizedPcm {
        sample_rate,
        samples,
        wav_bytes: data.len(),
    })
}

/// Synthesize without opening an audio device. Used for the explicit provider check.
pub fn synthesize_configured(
    text: &str,
    p: &Preferences,
    cancel: &AtomicBool,
) -> Result<SynthesizedPcm, String> {
    synthesize_with_key(text, p, cancel, None)
}
/// Test credentials against the selected voice before changing the saved secret.
pub fn verify_eleven(key: &str, prefs: &Preferences) -> Result<SynthesizedPcm, String> {
    let mut p = prefs.clone();
    p.speech_provider = SpeechProvider::ElevenLabs;
    synthesize_with_key("The sky is blue.", &p, &AtomicBool::new(false), Some(key))
}
fn synthesize_with_key(
    text: &str,
    p: &Preferences,
    cancel: &AtomicBool,
    key: Option<&str>,
) -> Result<SynthesizedPcm, String> {
    if p.speech_provider == SpeechProvider::Windows {
        return windows_speech(text, p);
    }
    let speed = p.speech_speed as f64 / 100.;
    let (body, id) = if p.speech_provider == SpeechProvider::ElevenLabs {
        (
            serde_json::json!({"text":text,"model_id":p.eleven_model,"voice_settings":{"speed":speed}}),
            Some(p.eleven_voice.as_str()),
        )
    } else {
        let mut req = serde_json::json!({"model":p.router_speech_model,"input":text,"voice":p.router_voice,"response_format":"pcm"});
        if p.speech_speed != 100 {
            req["speed"] = speed.into();
        }
        (req, None)
    };
    let (mime, data) = crate::http::speech(body, id, key, cancel)?;
    decode_speech(&mime, &data)
}

pub fn speak_configured(
    text: &str,
    spectrum: &Arc<LiveSpectrum>,
    cancel: &Arc<AtomicBool>,
    audible: bool,
    p: &Preferences,
) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) || (audible && p.speech_volume == 0) {
        return Ok(());
    }
    let mut pcm = if audible {
        synthesize_configured(text, p, cancel)?
    } else {
        windows_speech(text, p)?
    };
    if cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    for s in &mut pcm.samples {
        *s *= (p.speech_volume as f32 / 100.).powf(1.45);
    }
    let result = play_pcm_wasapi(&pcm, Some(spectrum), cancel, audible);
    spectrum.clear();
    result
}

use platform_win::preferences::CuePalette;
#[derive(Clone, Copy)]
pub enum Cue {
    Locked,
    Listen,
    Ask,
    Edit,
    Submit,
    Cancel,
    Success,
    Capture,
    Alert,
    /// An agent finished its turn, or stopped on an error.
    AgentDone,
    AgentFailed,
    /// An answer to a spoken question, and a research report, are ready.
    AnswerReady,
    ReportReady,
    /// A Notch timer reached zero.
    TimerDone,
    /// Ask did what it was asked to do, has a question first, or could not.
    Done,
    Asks,
    NotDone,
}
/// One note of a figure: when it begins, in seconds, how high it is beside
/// the recording, how loud, and how long it sounds before it fades.
type Note = (f32, f32, f32, f32);
/// The figures of Ask's acts, made of the palette's single note as the other
/// figures were. Done is that note, small and high, over before it is
/// noticed. A question goes up and is left open. What was not done comes
/// down, softly: it is news, not an alarm.
fn figure(cue: Cue) -> Option<&'static [Note]> {
    Some(match cue {
        Cue::Done => &[(0., 1.498, 1., 0.2)],
        Cue::Asks => &[(0., 1., 0.8, 0.22), (0.15, 1.335, 1., 0.6)],
        Cue::NotDone => &[(0., 0.891, 1., 0.22), (0.16, 0.749, 0.85, 0.5)],
        _ => return None,
    })
}
/// Play `notes` from one recording, each at its own pitch.
fn play_notes(take: &[f32], rate: f32, notes: &[Note]) -> Vec<f32> {
    const FADE: f32 = 0.12;
    let mut all = Vec::new();
    for &(at, pitch, loud, long) in notes {
        let start = (at * rate) as usize;
        let whole = (take.len() as f32 / pitch) as usize;
        let n = whole.min(((long + FADE) * rate) as usize);
        if all.len() < start + n {
            all.resize(start + n, 0.)
        }
        for i in 0..n {
            let (x, t) = (i as f32 * pitch, i as f32 / rate);
            let (j, part) = (x as usize, x.fract());
            let sample = |j: usize| take.get(j).copied().unwrap_or_default();
            // It dies away like a note that is let go.
            let fade = (1. - (t - long).max(0.) / FADE).clamp(0., 1.);
            let s = sample(j) + (sample(j + 1) - sample(j)) * part;
            all[start + i] += s * loud * fade * fade
        }
    }
    all
}
/// Every palette is a set of recordings made for Sable with ElevenLabs
/// Sound Effects, mono 16-bit at 32 kHz, with its whole tail and set to one
/// level. A palette is one material, and an event has one shape in all of
/// them: a rising glide to listen, a falling pair for sent, a rising pair
/// for text, a double knock for attention, a chord upward for an agent that
/// finished and a low falling pair for one that failed, a single note for an
/// answer, a climb that settles for a report, and two double rings for a
/// timer. In Soft, Glass, Wood and Pulse the figures of several notes are
/// the palette's own recorded note played at other pitches. A cue with no
/// recording of its own plays the listening sound at another pitch.
fn tone(cue: Cue, volume: u8, palette: CuePalette) -> SynthesizedPcm {
    const RATE: f32 = 32000.;
    macro_rules! set {
        ($folder:literal) => {
            set!($folder: "listen", "submit", "cancel", "success", "capture", "alert", "agent_done",
                "agent_failed", "answer_ready", "report_ready", "timer_done")
        };
        ($folder:literal: $($name:literal),*) => {
            [$(&include_bytes!(concat!("../assets/cues/", $folder, "/", $name, ".pcm"))[..]),*]
        };
    }
    let takes: [&[u8]; 11] = match palette {
        CuePalette::Soft => set!("soft"),
        CuePalette::Glass => set!("glass"),
        CuePalette::Wood => set!("wood"),
        CuePalette::Pulse => set!("pulse"),
        CuePalette::Studio => set!("studio"),
    };
    let (take, pitch) = match cue {
        Cue::Listen => (0, 1.),
        Cue::Ask => (0, 1.19),
        Cue::Edit => (0, 0.84),
        Cue::Locked => (0, 1.33),
        Cue::Submit => (1, 1.),
        Cue::Cancel => (2, 1.),
        Cue::Success => (3, 1.),
        Cue::Capture => (4, 1.),
        Cue::Alert => (5, 1.),
        Cue::AgentDone => (6, 1.),
        Cue::AgentFailed => (7, 1.),
        Cue::AnswerReady => (8, 1.),
        Cue::ReportReady => (9, 1.),
        Cue::TimerDone => (10, 1.),
        // The single note, which `figure` plays.
        Cue::Done | Cue::Asks | Cue::NotDone => (8, 1.),
    };
    let bytes = takes[take];
    let gain = volume as f32 * 0.009 / 32768. * level(cue, palette);
    let mut samples: Vec<f32> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes(*s) as f32 * gain)
        .collect();
    if let Some(notes) = figure(cue) {
        samples = play_notes(&samples, RATE, notes)
    }
    SynthesizedPcm {
        sample_rate: (RATE * pitch) as u32,
        wav_bytes: samples.len() * 2,
        samples,
    }
}
/// The gain that sets every sound at one level, so that changing the
/// palette, or the event, never changes how loud Sable is. Each figure is a
/// measured difference in dB: the loudest tenth of a second, K weighted.
/// The test below measures every sound again.
fn level(cue: Cue, palette: CuePalette) -> f32 {
    let db = match (palette, cue) {
        // These four palettes' files share one loudness. Only the listening
        // sound played at another pitch moves from it.
        (CuePalette::Glass, Cue::Locked) => -1.2,
        (CuePalette::Glass, Cue::Ask) => -1.6,
        (CuePalette::Glass, Cue::Edit) => -2.6,
        (CuePalette::Pulse, Cue::Locked) => -1.3,
        (CuePalette::Pulse, Cue::Ask) => -1.7,
        (CuePalette::Pulse, Cue::Edit) => -2.4,
        // Notes that are short or laid over each other.
        (CuePalette::Soft, Cue::Done) => -1.7,
        (CuePalette::Soft, Cue::Asks) => -2.6,
        (CuePalette::Soft, Cue::NotDone) => -2.3,
        (CuePalette::Glass, Cue::Done) => -1.2,
        (CuePalette::Glass, Cue::Asks) => -1.8,
        (CuePalette::Glass, Cue::NotDone) => -1.6,
        (CuePalette::Wood, Cue::Done) => -1.2,
        (CuePalette::Wood, Cue::Asks) => -2.3,
        (CuePalette::Wood, Cue::NotDone) => -2.4,
        (CuePalette::Pulse, Cue::Done | Cue::NotDone) => -2.5,
        (CuePalette::Pulse, Cue::Asks) => -3.2,
        (CuePalette::Soft | CuePalette::Glass | CuePalette::Wood | CuePalette::Pulse, _) => -2.1,
        (CuePalette::Studio, cue) => match cue {
            Cue::Locked => 1.3,
            Cue::Listen => 0.5,
            Cue::Ask => 1.,
            Cue::Edit => 0.3,
            Cue::Submit => -1.3,
            Cue::Cancel => 3.2,
            Cue::Success => -2.3,
            Cue::Capture => 1.9,
            Cue::Alert => -0.9,
            Cue::AgentDone => -1.8,
            Cue::AgentFailed => -0.3,
            // A little under the rest: an answer arrives while you wait
            // for it, so it need not call for attention.
            Cue::AnswerReady => -2.9,
            Cue::ReportReady => -1.7,
            Cue::TimerDone => -2.1,
            Cue::Done => -2.3,
            Cue::Asks => -3.7,
            Cue::NotDone => -4.4,
        },
    };
    10f32.powf(db / 20.)
}
/// Play a saved dictation back at the voice volume, on the caller's
/// thread, until it ends or `cancel` is set.
pub fn play_recording(
    samples: &[i16],
    rate: u32,
    volume: u8,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    let gain = (volume as f32 / 100.).powf(1.45) / 32768.;
    let mut samples: Vec<f32> = samples.iter().map(|s| *s as f32 * gain).collect();
    // The same rest after the last sample that a sound gets.
    samples.extend(std::iter::repeat_n(0., rate as usize / 5));
    let pcm = SynthesizedPcm {
        sample_rate: rate,
        wav_bytes: samples.len() * 2,
        samples,
    };
    play_pcm_wasapi(&pcm, None, cancel, true)
}
pub fn cue(cue: Cue, volume: u8, palette: CuePalette) {
    if volume == 0 || crate::simulated() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("sable-cue".into())
        .spawn(move || {
            // The stream stops when its last sample is handed over, while a
            // wireless headset or a virtual mixer still holds the end of
            // the sound. A little silence after it keeps the tail whole.
            let mut pcm = tone(cue, volume, palette);
            let rest = pcm.sample_rate as usize / 5;
            pcm.samples.extend(std::iter::repeat_n(0., rest));
            pcm.wav_bytes = pcm.samples.len() * 2;
            let _ = play_pcm_wasapi(&pcm, None, &Arc::new(AtomicBool::new(false)), true);
        });
}

#[test]
fn speech_format_and_cue_levels() {
    let pcm = decode_speech("audio/pcm;rate=22050;channels=2", &[0, 32, 0, 0]).unwrap();
    assert_eq!((pcm.sample_rate, pcm.samples), (22050, vec![0.125]));
    assert!(decode_speech("application/json", b"{}").is_err());
    assert!(decode_speech("audio/pcm", &[0, 1, 2]).is_err());
    assert!(tone(Cue::Listen, 0, CuePalette::Wood)
        .samples
        .iter()
        .all(|s| *s == 0.));
    assert!(tone(Cue::Ask, 100, CuePalette::Glass)
        .samples
        .iter()
        .all(|s| s.abs() < 0.55));
}

/// How loud a short sound is heard, in dB: the loudest tenth of a second
/// after the K weighting of ITU-R BS.1770, which leans toward the
/// frequencies the ear favours. A sound's onset decides how loud it seems,
/// so its length and tail do not count against it.
#[cfg(test)]
fn loudness(pcm: &SynthesizedPcm) -> f32 {
    use std::f32::consts::TAU;
    let rate = pcm.sample_rate as f32;
    let shelf = {
        let (a, w) = (10f32.powf(3.999_843_8 / 40.), TAU * 1_681.974_5 / rate);
        let (cos, alpha) = (w.cos(), w.sin() / (2. * 0.707_175_25));
        let root = 2. * a.sqrt() * alpha;
        let a0 = (a + 1.) - (a - 1.) * cos + root;
        [
            a * ((a + 1.) + (a - 1.) * cos + root) / a0,
            -2. * a * ((a - 1.) + (a + 1.) * cos) / a0,
            a * ((a + 1.) + (a - 1.) * cos - root) / a0,
            2. * ((a - 1.) - (a + 1.) * cos) / a0,
            ((a + 1.) - (a - 1.) * cos - root) / a0,
        ]
    };
    let pass = {
        let w = TAU * 38.135_47 / rate;
        let (cos, alpha) = (w.cos(), w.sin() / (2. * 0.500_327_05));
        let a0 = 1. + alpha;
        [
            (1. + cos) / 2. / a0,
            -(1. + cos) / a0,
            (1. + cos) / 2. / a0,
            -2. * cos / a0,
            (1. - alpha) / a0,
        ]
    };
    let filter = |k: [f32; 5], input: &[f32]| {
        let (mut x1, mut x2, mut y1, mut y2) = (0., 0., 0., 0.);
        input
            .iter()
            .map(|&x| {
                let y = k[0] * x + k[1] * x1 + k[2] * x2 - k[3] * y1 - k[4] * y2;
                (x2, x1, y2, y1) = (x1, x, y1, y);
                y * y
            })
            .collect::<Vec<f32>>()
    };
    let weighted: Vec<f32> = {
        let (mut x1, mut x2, mut y1, mut y2) = (0., 0., 0., 0.);
        pcm.samples
            .iter()
            .map(|&x| {
                let k = shelf;
                let y = k[0] * x + k[1] * x1 + k[2] * x2 - k[3] * y1 - k[4] * y2;
                (x2, x1, y2, y1) = (x1, x, y1, y);
                y
            })
            .collect()
    };
    let power = filter(pass, &weighted);
    let window = (rate / 10.) as usize;
    let (mut sum, mut most) = (0., 0f32);
    for i in 0..power.len() {
        sum += power[i];
        if i >= window {
            sum -= power[i - window]
        }
        most = most.max(sum / window as f32)
    }
    10. * most.max(1e-12).log10()
}

#[test]
fn every_sound_in_every_palette_is_as_loud_as_the_next() {
    // Soft is the palette Sable starts with, so it sets the level.
    // The level Sable's sounds have had at full volume since its first
    // palette, so the volume setting keeps its meaning.
    let soft = -21.05;
    for palette in [
        CuePalette::Soft,
        CuePalette::Glass,
        CuePalette::Wood,
        CuePalette::Pulse,
        CuePalette::Studio,
    ] {
        let levels = ALL_CUES.map(|cue| loudness(&tone(cue, 100, palette)) - soft);
        println!("{palette:?}: {levels:.1?}");
        for (n, (cue, level)) in ALL_CUES.iter().zip(levels).enumerate() {
            // A decibel is about the least change in level the ear notices.
            assert!(level.abs() <= 1., "{palette:?} sound {n}: {level:.2}");
            // Full volume never clips, and half volume is half the level.
            let peak = |volume| {
                tone(*cue, volume, palette)
                    .samples
                    .iter()
                    .fold(0f32, |a, s| a.max(s.abs()))
            };
            assert!(peak(100) < 0.9, "{palette:?} sound {n}: {}", peak(100));
            assert!((peak(50) * 2. - peak(100)).abs() < 1e-3);
        }
    }
}
#[cfg(test)]
const ALL_CUES: [Cue; 17] = [
    Cue::Locked,
    Cue::Listen,
    Cue::Ask,
    Cue::Edit,
    Cue::Submit,
    Cue::Cancel,
    Cue::Success,
    Cue::Capture,
    Cue::Alert,
    Cue::AgentDone,
    Cue::AgentFailed,
    Cue::AnswerReady,
    Cue::ReportReady,
    Cue::TimerDone,
    Cue::Done,
    Cue::Asks,
    Cue::NotDone,
];

#[test]
fn every_cue_has_a_recording_in_every_palette() {
    for palette in [
        CuePalette::Soft,
        CuePalette::Glass,
        CuePalette::Wood,
        CuePalette::Pulse,
        CuePalette::Studio,
    ] {
        for cue in ALL_CUES {
            let full = tone(cue, 100, palette);
            let seconds = full.samples.len() as f32 / full.sample_rate as f32;
            // Short, and begun and ended in silence. The test above holds
            // each to one level and keeps it from clipping.
            assert!((0.1..1.7).contains(&seconds), "{palette:?} {seconds}");
            assert!(full.samples[0].abs() < 0.02 && full.samples.last().unwrap().abs() < 0.005);
            assert!(full.samples.iter().any(|s| s.abs() > 0.05));
            assert!(tone(cue, 0, palette).samples.iter().all(|s| *s == 0.));
        }
    }
}

fn play_pcm_wasapi(
    pcm: &SynthesizedPcm,
    spectrum: Option<&Arc<LiveSpectrum>>,
    cancel: &Arc<AtomicBool>,
    audible: bool,
) -> Result<(), String> {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let res = play_pcm_inner(pcm, spectrum, cancel, audible);
    if com_ok {
        unsafe { CoUninitialize() };
    }
    res
}

fn play_pcm_inner(
    pcm: &SynthesizedPcm,
    spectrum: Option<&Arc<LiveSpectrum>>,
    cancel: &Arc<AtomicBool>,
    audible: bool,
) -> Result<(), String> {
    let ev = OwnedHandle(
        unsafe { CreateEventW(None, false, false, None) }
            .map_err(|e| format!("CreateEventW failed: {e}"))?,
    );

    let (client, render, rate, channels, kind, buf_frames) = unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("Render enumerator failed: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|_| "No default audio output device".to_string())?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Render activate failed: {e}"))?;
        let mix_fmt = client
            .GetMixFormat()
            .map_err(|e| format!("Render GetMixFormat failed: {e}"))?;
        let parsed = inspect_render_format(mix_fmt);
        let init = if parsed.is_ok() {
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    500_000,
                    0,
                    mix_fmt,
                    None,
                )
                .map_err(|e| format!("Render Initialize failed: {e}"))
        } else {
            Ok(())
        };
        CoTaskMemFree(Some(mix_fmt.cast()));
        let (rate, channels, kind) = parsed?;
        init?;
        client
            .SetEventHandle(ev.0)
            .map_err(|e| format!("Render SetEventHandle failed: {e}"))?;
        let buf_frames = client
            .GetBufferSize()
            .map_err(|e| format!("GetBufferSize failed: {e}"))? as usize;
        let render: IAudioRenderClient = client
            .GetService()
            .map_err(|e| format!("GetService(IAudioRenderClient) failed: {e}"))?;
        (client, render, rate, channels, kind, buf_frames)
    };

    let resampled = resample_mono(&pcm.samples, pcm.sample_rate, rate);
    // In non-audible proof mode, exercise ~60 ms of render lifecycle so proofs run fast and silently.
    let total = if audible {
        resampled.len()
    } else {
        resampled.len().min((rate as usize / 16).max(1024))
    };
    let mut analyzer = spectrum.map(|_| Analyzer::new(rate));
    let mut cursor = 0usize;

    let write_chunk = |render: &IAudioRenderClient,
                       slice: &[f32],
                       channels: usize,
                       kind: RenderSampleKind,
                       audible: bool|
     -> Result<(), String> {
        let n = slice.len() as u32;
        if n == 0 {
            return Ok(());
        }
        unsafe {
            let ptr = render
                .GetBuffer(n)
                .map_err(|e| format!("Render GetBuffer failed: {e}"))?;
            match kind {
                RenderSampleKind::F32 => {
                    let dst =
                        std::slice::from_raw_parts_mut(ptr as *mut f32, slice.len() * channels);
                    if audible {
                        for (i, &s) in slice.iter().enumerate() {
                            for c in 0..channels {
                                dst[i * channels + c] = s;
                            }
                        }
                    } else {
                        dst.fill(0.0);
                    }
                }
                RenderSampleKind::I16 => {
                    let dst =
                        std::slice::from_raw_parts_mut(ptr as *mut i16, slice.len() * channels);
                    if audible {
                        for (i, &s) in slice.iter().enumerate() {
                            let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                            for c in 0..channels {
                                dst[i * channels + c] = v;
                            }
                        }
                    } else {
                        dst.fill(0);
                    }
                }
            }
            render
                .ReleaseBuffer(n, 0)
                .map_err(|e| format!("Render ReleaseBuffer failed: {e}"))?;
        }
        Ok(())
    };

    // Pre-fill initial buffer before Start.
    let initial = buf_frames.min(total);
    if initial > 0 {
        let slice = &resampled[..initial];
        if let (Some(analyzer), Some(spec)) = (analyzer.as_mut(), spectrum) {
            analyzer.push(slice, spec);
        }
        write_chunk(&render, slice, channels, kind, audible)?;
        cursor += initial;
    }

    unsafe {
        client
            .Start()
            .map_err(|e| format!("Render Start failed: {e}"))?;
    }

    while cursor < total && !cancel.load(Ordering::Acquire) {
        let wait = unsafe { WaitForSingleObject(ev.0, 100) };
        if cancel.load(Ordering::Acquire) {
            break;
        }
        if wait != WAIT_OBJECT_0 {
            continue;
        }
        let padding = unsafe { client.GetCurrentPadding().unwrap_or(0) as usize };
        let avail = buf_frames.saturating_sub(padding);
        let to_write = avail.min(total - cursor);
        if to_write > 0 {
            let slice = &resampled[cursor..cursor + to_write];
            if let (Some(analyzer), Some(spec)) = (analyzer.as_mut(), spectrum) {
                analyzer.push(slice, spec);
            }
            write_chunk(&render, slice, channels, kind, audible)?;
            cursor += to_write;
        }
    }

    // Drain queued frames while audible (interruptible by cancel).
    if audible && !cancel.load(Ordering::Acquire) {
        for _ in 0..40 {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            let padding = unsafe { client.GetCurrentPadding().unwrap_or(0) };
            if padding == 0 {
                break;
            }
            let _ = unsafe { WaitForSingleObject(ev.0, 30) };
        }
    }

    unsafe {
        let _ = client.Stop();
    }
    drop(render);
    drop(client);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_wav_into_mono_f32() {
        let pcm = [0i16, 16384, -16384, 32767];
        let wav = crate::mic::encode_wav(&pcm, 16_000);
        let (rate, out) = parse_wav_mono_f32(&wav).unwrap();
        assert_eq!(rate, 16_000);
        assert_eq!(out.len(), 4);
        assert!((out[1] - 0.5).abs() < 0.001);
        assert!((out[2] + 0.5).abs() < 0.001);
    }

    /// Opens this PC's default output and writes silence to it: every step
    /// a sound takes, with nothing to hear.
    #[test]
    #[ignore]
    fn default_output_accepts_a_silent_sound() {
        let pcm = tone(Cue::Listen, 60, CuePalette::Soft);
        let silent = play_pcm_wasapi(
            &pcm,
            Some(&Arc::new(LiveSpectrum::new())),
            &Arc::new(AtomicBool::new(false)),
            false,
        );
        println!("silent playback: {silent:?}");
        silent.unwrap();
    }

    #[test]
    fn speech_synthesizer_generates_pcm_and_releases() {
        let pcm = synthesize_pcm("Sable ready.").expect("SpeechSynthesizer should produce PCM");
        assert!(pcm.sample_rate >= 8_000);
        assert!(
            pcm.samples.len() > 1_000,
            "too few samples: {}",
            pcm.samples.len()
        );
        assert!(pcm.wav_bytes > 44);
    }
}
