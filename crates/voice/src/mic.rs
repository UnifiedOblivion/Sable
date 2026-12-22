//! Event-driven WASAPI microphone capture on an on-demand thread.
//!
//! Spawns a dedicated thread only when voice capture starts, resamples to
//! 16 kHz mono `i16` PCM on the fly (~1.83 MiB/min), feeds a 1024-point FFT
//! into lock-free atomics for the Notch visualizers, and joins + releases all
//! COM/WASAPI objects cleanly on stop or cancel. Zero threads and zero audio
//! sessions remain alive at rest.

use crate::bands::{Analyzer, LiveSpectrum};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc, Arc,
};
use std::thread::JoinHandle;
use std::time::Instant;
use windows::core::{Interface, GUID};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, AudioSessionStateActive, IAudioCaptureClient, IAudioClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    DEVICE_STATE_ACTIVE, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, SetEvent, WaitForMultipleObjects,
};

pub const TARGET_RATE: u32 = 16_000;
/// The host submits the take at this boundary. Allow two seconds for dispatch.
pub const TAKE_SECONDS: usize = 30 * 60;
const MAX_SAMPLES: usize = TARGET_RATE as usize * (TAKE_SECONDS + 2);
const WAVE_FORMAT_PCM_TAG: u16 = 1;
/// Standard `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` (`{00000003-0000-0010-8000-00aa00389b71}`).
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

static ACTIVE_THREADS: AtomicUsize = AtomicUsize::new(0);

/// Number of WASAPI capture threads currently running. Strictly 0 at rest.
pub fn active_threads() -> usize {
    ACTIVE_THREADS.load(Ordering::SeqCst)
}

/// Completed capture returned when `MicSession::stop` finishes.
#[derive(Debug, Clone)]
pub struct CaptureResult {
    pub samples: Vec<i16>,
    pub wav: Vec<u8>,
    pub duration_ms: u32,
    pub peak: f32,
    pub open_ms: f64,
}

/// RAII Win32 HANDLE wrapper.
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

/// Sendable raw handle wrapper solely for signaling the capture stop event.
#[derive(Clone, Copy)]
struct SignalHandle(isize);
impl SignalHandle {
    fn signal(self) {
        if self.0 != 0 {
            unsafe {
                let _ = SetEvent(HANDLE(self.0 as *mut _));
            }
        }
    }
}

/// Active on-demand WASAPI microphone session.
pub struct MicSession {
    pub(crate) feed: Arc<Feed>,
    stop_flag: Arc<AtomicBool>,
    stop_event: SignalHandle,
    open_ms: f64,
    thread: Option<JoinHandle<CaptureResult>>,
}

#[derive(Default)]
pub(crate) struct Feed {
    pub pcm: std::sync::Mutex<Vec<i16>>,
    pub ready: std::sync::Condvar,
    pub closed: AtomicBool,
}
impl MicSession {
    /// Open the default capture endpoint on a dedicated thread and start
    /// event-driven recording. Blocks briefly until the stream starts (or fails)
    /// so cold mic open latency is measured accurately.
    pub fn start(spectrum: Arc<LiveSpectrum>) -> Result<Self, String> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let feed = Arc::new(Feed::default());
        let stream = feed.clone();
        let stop_flag_t = stop_flag.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(f64, SignalHandle), String>>();

        ACTIVE_THREADS.fetch_add(1, Ordering::SeqCst);
        let thread = std::thread::Builder::new()
            .name("sable-wasapi-mic".into())
            .spawn(move || {
                struct Guard;
                impl Drop for Guard {
                    fn drop(&mut self) {
                        ACTIVE_THREADS.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                let _guard = Guard;
                let capture = capture_thread(spectrum, stop_flag_t, ready_tx, &stream);
                stream.closed.store(true, Ordering::Release);
                stream.ready.notify_all();
                capture
            })
            .map_err(|e| {
                ACTIVE_THREADS.fetch_sub(1, Ordering::SeqCst);
                format!("Failed to start mic thread: {e}")
            })?;

        match ready_rx.recv() {
            Ok(Ok((open_ms, stop_event))) => Ok(Self {
                feed,
                stop_flag,
                stop_event,
                open_ms,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err("Microphone thread exited unexpectedly".into())
            }
        }
    }

    pub fn open_ms(&self) -> f64 {
        self.open_ms
    }

    /// Stop recording, join the capture thread, release WASAPI completely, and
    /// return the normalized 16 kHz WAV recording.
    pub fn stop(mut self) -> CaptureResult {
        self.stop_flag.store(true, Ordering::Release);
        self.stop_event.signal();
        match self.thread.take() {
            Some(h) => h.join().unwrap_or(CaptureResult {
                samples: vec![],
                wav: vec![],
                duration_ms: 0,
                peak: 0.0,
                open_ms: self.open_ms,
            }),
            None => CaptureResult {
                samples: vec![],
                wav: vec![],
                duration_ms: 0,
                peak: 0.0,
                open_ms: self.open_ms,
            },
        }
    }

    /// Cancel recording, join the capture thread, and discard all samples.
    pub fn cancel(self) {
        let _ = self.stop();
    }
}

impl Drop for MicSession {
    fn drop(&mut self) {
        if let Some(h) = self.thread.take() {
            self.stop_flag.store(true, Ordering::Release);
            self.stop_event.signal();
            let _ = h.join();
        }
    }
}

#[derive(Clone, Copy)]
enum SampleKind {
    F32,
    I16,
    I32,
}

fn inspect_format(fmt: *const WAVEFORMATEX) -> Result<(u32, usize, SampleKind), String> {
    let wf = unsafe { &*fmt };
    let rate = wf.nSamplesPerSec;
    let channels = wf.nChannels as usize;
    let bits = wf.wBitsPerSample;
    if rate == 0 || channels == 0 {
        return Err("Invalid microphone wave format".into());
    }
    let tag = wf.wFormatTag;
    let kind = if tag as u32 == WAVE_FORMAT_IEEE_FLOAT && bits == 32 {
        SampleKind::F32
    } else if tag == WAVE_FORMAT_PCM_TAG && bits == 16 {
        SampleKind::I16
    } else if tag == WAVE_FORMAT_PCM_TAG && bits == 32 {
        SampleKind::I32
    } else if tag as u32 == WAVE_FORMAT_EXTENSIBLE && wf.cbSize >= 22 {
        let ext = unsafe { &*(fmt as *const WAVEFORMATEXTENSIBLE) };
        let sub = unsafe { std::ptr::addr_of!(ext.SubFormat).read_unaligned() };
        if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
            SampleKind::F32
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM && bits == 16 {
            SampleKind::I16
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM && bits == 32 {
            SampleKind::I32
        } else {
            return Err(format!("Unsupported microphone format ({bits}-bit)"));
        }
    } else {
        return Err(format!(
            "Unsupported microphone wave tag {tag} ({bits}-bit)"
        ));
    };
    Ok((rate, channels, kind))
}

fn downmix_packet(
    ptr: *const u8,
    frames: usize,
    channels: usize,
    kind: SampleKind,
    silent: bool,
    out: &mut Vec<f32>,
) {
    out.clear();
    if frames == 0 {
        return;
    }
    if silent || ptr.is_null() {
        out.resize(frames, 0.0);
        return;
    }
    out.reserve(frames);
    let inv = 1.0 / channels as f32;
    unsafe {
        match kind {
            SampleKind::F32 => {
                let data = std::slice::from_raw_parts(ptr as *const f32, frames * channels);
                if channels == 1 {
                    out.extend_from_slice(data);
                } else if channels == 2 {
                    for f in data.as_chunks::<2>().0 {
                        out.push((f[0] + f[1]) * 0.5);
                    }
                } else {
                    for f in data.chunks_exact(channels) {
                        out.push(f.iter().copied().sum::<f32>() * inv);
                    }
                }
            }
            SampleKind::I16 => {
                let data = std::slice::from_raw_parts(ptr as *const i16, frames * channels);
                for f in data.chunks_exact(channels) {
                    let sum: f32 = f.iter().map(|&s| s as f32 / 32768.0).sum();
                    out.push(sum * inv);
                }
            }
            SampleKind::I32 => {
                let data = std::slice::from_raw_parts(ptr as *const i32, frames * channels);
                for f in data.chunks_exact(channels) {
                    let sum: f32 = f.iter().map(|&s| s as f32 / 2_147_483_648.0).sum();
                    out.push(sum * inv);
                }
            }
        }
    }
}

fn capture_thread(
    spectrum: Arc<LiveSpectrum>,
    stop_flag: Arc<AtomicBool>,
    ready_tx: mpsc::Sender<Result<(f64, SignalHandle), String>>,
    stream: &Feed,
) -> CaptureResult {
    let t0 = Instant::now();
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();

    let result = capture_inner(&spectrum, &stop_flag, ready_tx, t0, stream);

    spectrum.clear();
    if com_ok {
        unsafe { CoUninitialize() };
    }
    result
}

fn capture_inner(
    spectrum: &Arc<LiveSpectrum>,
    stop_flag: &Arc<AtomicBool>,
    ready_tx: mpsc::Sender<Result<(f64, SignalHandle), String>>,
    t0: Instant,
    stream: &Feed,
) -> CaptureResult {
    let empty = |open_ms| CaptureResult {
        samples: vec![],
        wav: vec![],
        duration_ms: 0,
        peak: 0.0,
        open_ms,
    };

    let stop_ev = match unsafe { CreateEventW(None, true, false, None) } {
        Ok(h) => OwnedHandle(h),
        Err(e) => {
            let _ = ready_tx.send(Err(format!("CreateEventW failed: {e}")));
            return empty(0.0);
        }
    };
    let packet_ev = match unsafe { CreateEventW(None, false, false, None) } {
        Ok(h) => OwnedHandle(h),
        Err(e) => {
            let _ = ready_tx.send(Err(format!("CreateEventW failed: {e}")));
            return empty(0.0);
        }
    };

    let open =
        (|| -> Result<(IAudioClient, IAudioCaptureClient, u32, usize, SampleKind), String> {
            unsafe {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .map_err(|e| format!("Audio enumerator unavailable: {e}"))?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eCapture, eConsole)
                    .map_err(|_| "No default microphone found".to_string())?;
                let client: IAudioClient = device
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|e| format!("Could not activate microphone: {e}"))?;
                let mix_fmt = client
                    .GetMixFormat()
                    .map_err(|e| format!("GetMixFormat failed: {e}"))?;
                let parsed = inspect_format(mix_fmt);
                let init_res = if parsed.is_ok() {
                    // 50 ms shared-mode buffer driven by event callback.
                    client
                        .Initialize(
                            AUDCLNT_SHAREMODE_SHARED,
                            AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                            500_000,
                            0,
                            mix_fmt,
                            None,
                        )
                        .map_err(|e| format!("WASAPI Initialize failed: {e}"))
                } else {
                    Ok(())
                };
                CoTaskMemFree(Some(mix_fmt.cast()));
                let (rate, channels, kind) = parsed?;
                init_res?;
                client
                    .SetEventHandle(packet_ev.0)
                    .map_err(|e| format!("SetEventHandle failed: {e}"))?;
                let capture: IAudioCaptureClient = client
                    .GetService()
                    .map_err(|e| format!("GetService(IAudioCaptureClient) failed: {e}"))?;
                client
                    .Start()
                    .map_err(|e| format!("WASAPI Start failed: {e}"))?;
                Ok((client, capture, rate, channels, kind))
            }
        })();

    let (client, capture, rate, channels, kind) = match open {
        Ok(v) => v,
        Err(e) => {
            let _ = ready_tx.send(Err(e));
            return empty(0.0);
        }
    };

    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let started_at = Instant::now();
    if ready_tx
        .send(Ok((open_ms, SignalHandle(stop_ev.0 .0 as isize))))
        .is_err()
    {
        unsafe {
            let _ = client.Stop();
        }
        return empty(open_ms);
    }

    let mut analyzer = Analyzer::new(rate);
    let mut resampler = StreamingResampler::new(rate, TARGET_RATE);
    let mut mono = Vec::<f32>::with_capacity(2048);
    let mut fresh = Vec::<i16>::with_capacity(2048);
    let mut kept = 0usize;
    let mut peak = 0.0f32;
    let handles = [stop_ev.0, packet_ev.0];

    let mut stopping = false;
    while !stopping {
        let wait = unsafe { WaitForMultipleObjects(&handles, false, 200) };
        // The end of the last word may still be in the device buffer when the
        // key goes up. Read it once more, then stop.
        stopping = wait == WAIT_OBJECT_0 || stop_flag.load(Ordering::Acquire);
        // Bounded, so a device that keeps filling cannot hold the stop.
        for _ in 0..64 {
            let packet_frames = match unsafe { capture.GetNextPacketSize() } {
                Ok(n) if n > 0 => n,
                _ => break,
            };
            let _ = packet_frames;
            let mut data_ptr = std::ptr::null_mut();
            let mut num_frames = 0u32;
            let mut flags = 0u32;
            if unsafe { capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None) }
                .is_err()
            {
                break;
            }
            let silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
            downmix_packet(
                data_ptr,
                num_frames as usize,
                channels,
                kind,
                silent,
                &mut mono,
            );
            unsafe {
                let _ = capture.ReleaseBuffer(num_frames);
            }
            for &s in &mono {
                let a = s.abs();
                if a > peak {
                    peak = a;
                }
            }
            analyzer.push(&mono, spectrum);
            if kept < MAX_SAMPLES {
                fresh.clear();
                resampler.push_i16(&mono, &mut fresh, MAX_SAMPLES - kept);
                kept += fresh.len();
                stream.pcm.lock().unwrap().extend_from_slice(&fresh);
                stream.ready.notify_all();
            }
        }
    }

    // Explicitly stop and drop WASAPI interfaces before handles & COM teardown.
    unsafe {
        let _ = client.Stop();
    }
    drop(capture);
    drop(client);

    let duration_ms = started_at.elapsed().as_millis().min(u32::MAX as u128) as u32;
    // The preview read the same samples as they came in. It has been told to
    // stop, so the take is handed over and never held twice.
    stream.closed.store(true, Ordering::Release);
    let mut pcm_16k = std::mem::take(&mut *stream.pcm.lock().unwrap());
    normalize_i16_in_place(&mut pcm_16k);
    let wav = encode_wav(&pcm_16k, TARGET_RATE);
    CaptureResult {
        samples: pcm_16k,
        wav,
        duration_ms,
        peak,
        open_ms,
    }
}

/// Anti-aliased streaming resampler from `src_rate` Hz `f32` mono straight to
/// `dst_rate` Hz `i16` mono without storing the full device-rate buffer.
pub struct StreamingResampler {
    ratio: f64,
    filter_width: usize,
    pos: f64,
    window: Vec<f32>,
}

impl StreamingResampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        let ratio = src_rate.max(1) as f64 / dst_rate.max(1) as f64;
        let filter_width = if ratio > 1.0 {
            ratio.round().max(1.0) as usize
        } else {
            1
        };
        Self {
            ratio,
            filter_width,
            pos: 0.0,
            window: Vec::with_capacity(2048),
        }
    }

    pub fn push_i16(&mut self, input: &[f32], out: &mut Vec<i16>, max_add: usize) {
        if input.is_empty() || max_add == 0 {
            return;
        }
        if (self.ratio - 1.0).abs() < 1e-6 {
            for &s in input.iter().take(max_add) {
                out.push(f32_to_i16(s));
            }
            return;
        }
        self.window.extend_from_slice(input);
        let len = self.window.len();
        let w = self.filter_width;
        let mut added = 0usize;
        while added < max_add {
            let idx = self.pos as usize;
            if idx + 1 >= len {
                break;
            }
            let frac = (self.pos - idx as f64) as f32;
            let sample_at = |k: usize| -> f32 {
                let lo = (k + 1).saturating_sub(w);
                let hi = k + 1;
                let n = (hi - lo).max(1) as f32;
                self.window[lo..hi].iter().copied().sum::<f32>() / n
            };
            let x = sample_at(idx);
            let y = sample_at(idx + 1);
            out.push(f32_to_i16(x + (y - x) * frac));
            self.pos += self.ratio;
            added += 1;
        }
        let consume = (self.pos as usize).saturating_sub(w);
        if consume > 0 && consume <= self.window.len() {
            self.window.drain(..consume);
            self.pos -= consume as f64;
        }
    }
}

fn f32_to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * 32767.0) as i16
}

/// Peak-normalize quiet recordings up to ~-3 dBFS in place.
fn normalize_i16_in_place(samples: &mut [i16]) {
    let peak = samples.iter().fold(0i32, |m, &s| m.max((s as i32).abs())) as f32 / 32768.0;
    let gain = if peak > 0.0005 && peak < 0.5 {
        (0.7 / peak).min(12.0)
    } else {
        1.0
    };
    if (gain - 1.0).abs() < 1e-6 {
        return;
    }
    for s in samples {
        *s = (*s as f32 * gain).clamp(-32768.0, 32767.0) as i16;
    }
}

/// Peak-normalize quiet recordings up to ~-3 dBFS before encoding WAV.
pub fn normalize_i16(input: &[i16]) -> Vec<i16> {
    let mut out = input.to_vec();
    normalize_i16_in_place(&mut out);
    out
}

/// Encode mono 16-bit PCM samples as a standard 44-byte header RIFF/WAVE blob.
pub fn encode_wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // NumChannels = 1 (mono)
    out.extend_from_slice(&rate.to_le_bytes()); // SampleRate
    out.extend_from_slice(&(rate * 2).to_le_bytes()); // ByteRate
    out.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign
    out.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    #[cfg(target_endian = "little")]
    {
        // SAFETY: i16 has no padding bits and little-endian representation matches to_le_bytes().
        let bytes =
            unsafe { std::slice::from_raw_parts(samples.as_ptr().cast::<u8>(), samples.len() * 2) };
        out.extend_from_slice(bytes);
    }
    #[cfg(not(target_endian = "little"))]
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// The samples of a recording `encode_wav` wrote at `TARGET_RATE`: mono,
/// 16-bit, a 44-byte header. Anything else is refused, so a file that was
/// changed on disk is never sent for transcription as if it were a take.
pub fn decode_wav(wav: &[u8]) -> Option<Vec<i16>> {
    let field = |at: usize, len: usize| wav.get(at..at + len);
    let word = |at: usize| Some(u16::from_le_bytes(field(at, 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(field(at, 4)?.try_into().ok()?));
    let shaped = field(0, 4)? == b"RIFF"
        && field(8, 8)? == b"WAVEfmt "
        && long(16)? == 16
        && word(20)? == 1
        && word(22)? == 1
        && long(24)? == TARGET_RATE
        && word(34)? == 16
        && field(36, 4)? == b"data";
    let data = wav.get(44..)?;
    if !shaped || data.is_empty() || long(40)? as usize != data.len() || data.len() % 2 != 0 {
        return None;
    }
    Some(
        data.as_chunks::<2>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes(*s))
            .collect(),
    )
}

#[test]
fn a_saved_take_reads_back_and_a_changed_file_is_refused() {
    let samples: Vec<i16> = (0..3200).map(|i| ((i * 37) % 2000 - 1000) as i16).collect();
    let wav = encode_wav(&samples, TARGET_RATE);
    assert_eq!(decode_wav(&wav).as_deref(), Some(samples.as_slice()));
    assert!(decode_wav(&wav[..wav.len() - 1]).is_none());
    assert!(decode_wav(&encode_wav(&samples, 44_100)).is_none());
    assert!(decode_wav(&encode_wav(&[], TARGET_RATE)).is_none());
    assert!(decode_wav(b"RIFF").is_none());
    let mut stereo = wav.clone();
    stereo[22] = 2;
    assert!(decode_wav(&stereo).is_none());
}

/// Count active WASAPI audio sessions belonging to this process across all
/// active capture and render endpoints. Used by proofs to verify 0 leaked sessions.
pub fn active_self_audio_sessions() -> usize {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let count = count_self_sessions();
    if com_ok {
        unsafe { CoUninitialize() };
    }
    count
}

fn count_self_sessions() -> usize {
    unsafe {
        let self_pid = GetCurrentProcessId();
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return 0;
        };
        let mut active = 0usize;
        for flow in [eCapture, eRender] {
            let Ok(list) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
                continue;
            };
            let n = list.GetCount().unwrap_or(0);
            for i in 0..n {
                let Ok(dev) = list.Item(i) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sessions) = mgr.GetSessionEnumerator() else {
                    continue;
                };
                let count = sessions.GetCount().unwrap_or(0);
                for j in 0..count {
                    let Ok(ctl) = sessions.GetSession(j) else {
                        continue;
                    };
                    let Ok(info) = ctl.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    if info.GetProcessId().unwrap_or(0) == self_pid
                        && info.GetState() == Ok(AudioSessionStateActive)
                    {
                        active += 1;
                    }
                }
            }
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_and_pcm_encoding_are_standard() {
        let pcm = [0i16, 16384, -16384, 32767, -32768];
        let wav = encode_wav(&pcm, TARGET_RATE);
        assert_eq!(wav.len(), 44 + pcm.len() * 2);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 10);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[16..20].try_into().unwrap()), 16);
        assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1); // PCM
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1); // Mono
        assert_eq!(
            u32::from_le_bytes(wav[24..28].try_into().unwrap()),
            TARGET_RATE
        );
        assert_eq!(
            u32::from_le_bytes(wav[28..32].try_into().unwrap()),
            TARGET_RATE * 2
        );
        assert_eq!(u16::from_le_bytes(wav[32..34].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 10);
        for (i, &sample) in pcm.iter().enumerate() {
            let off = 44 + i * 2;
            assert_eq!(
                i16::from_le_bytes(wav[off..off + 2].try_into().unwrap()),
                sample
            );
        }
    }

    #[test]
    fn streaming_resampler_reduces_48k_to_16k_without_clicks() {
        let mut r = StreamingResampler::new(48_000, TARGET_RATE);
        let mut out = Vec::new();
        // Feed 1 second of 48 kHz audio in 10 ms packets (480 samples).
        let mut idx = 0usize;
        for _ in 0..100 {
            let chunk: Vec<f32> = (0..480)
                .map(|_| {
                    let s = (std::f32::consts::TAU * 440.0 * idx as f32 / 48_000.0).sin() * 0.5;
                    idx += 1;
                    s
                })
                .collect();
            r.push_i16(&chunk, &mut out, MAX_SAMPLES);
        }
        // 16,000 samples (32 KB/sec = ~1.83 MiB/min).
        assert!(
            (15_990..=16_005).contains(&out.len()),
            "got {} samples",
            out.len()
        );
        assert!((31..=32).contains(&(out.len() * 2 / 1000))); // ~32 KB/s
                                                              // Verify smooth continuity across packet boundaries (440 Hz @ 16 kHz, peak ~16384 -> max step < 3000).
        let max_delta = out
            .windows(2)
            .map(|w| (w[1] as i32 - w[0] as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(
            max_delta < 3_500,
            "packet boundary click detected: max_delta={max_delta}"
        );
    }

    #[test]
    fn quiet_audio_is_normalized() {
        let quiet = [100i16, -200, 500, -500];
        let normed = normalize_i16(&quiet);
        let peak = normed.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 5_000, "expected gain boost, got peak {peak}");
    }
}
