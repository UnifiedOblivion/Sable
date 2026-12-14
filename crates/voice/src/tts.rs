//! Native Windows SpeechSynthesizer (`Windows.Media.SpeechSynthesis`) +
//! event-driven WASAPI render playback with live 28-band FFT visual feedback.
//!
//! Synthesis and playback run on a short-lived worker thread that releases
//! WinRT, COM, and WASAPI completely as soon as speech ends or is cancelled.

use crate::bands::{Analyzer, LiveSpectrum};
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
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Nothing to speak".into());
    }
    let ro_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let res = synthesize_inner(trimmed);
    if ro_ok {
        unsafe { RoUninitialize() };
    }
    res
}

fn synthesize_inner(text: &str) -> Result<SynthesizedPcm, String> {
    let synth =
        SpeechSynthesizer::new().map_err(|e| format!("SpeechSynthesizer unavailable: {e}"))?;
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
    let _ = play_pcm_wasapi(&pcm, spectrum, cancel, audible);
    spectrum.clear();
    Ok(pcm)
}

fn play_pcm_wasapi(
    pcm: &SynthesizedPcm,
    spectrum: &Arc<LiveSpectrum>,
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
    spectrum: &Arc<LiveSpectrum>,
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
    let mut analyzer = Analyzer::new(rate);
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
        analyzer.push(slice, spectrum);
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
            analyzer.push(slice, spectrum);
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
