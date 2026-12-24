//! The PC's default output, in shared mode and driven by its own event.
//! Opened on the thread that plays, and gone with it.

use super::arriving::Speaker;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::GUID;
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

const WAVE_FORMAT_PCM_TAG: u16 = 1;
/// Standard `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` (`{00000003-0000-0010-8000-00aa00389b71}`).
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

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

/// COM on this thread for as long as the output is open.
struct Com(bool);
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// The fields go in this order: the services, the event, then COM.
pub(super) struct Output {
    render: IAudioRenderClient,
    client: IAudioClient,
    event: OwnedHandle,
    _com: Com,
    rate: u32,
    channels: usize,
    kind: RenderSampleKind,
    frames: usize,
    audible: bool,
    running: bool,
}

impl Output {
    /// Opens the default output, and starts nothing yet. A sound that can be
    /// heard is refused in tests and proofs.
    pub fn open(audible: bool) -> Result<Self, String> {
        if audible && crate::simulated() {
            return Err("No sound in fixtures".into());
        }
        let com = Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());
        let event = OwnedHandle(
            unsafe { CreateEventW(None, false, false, None) }
                .map_err(|e| format!("CreateEventW failed: {e}"))?,
        );
        unsafe {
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
                .SetEventHandle(event.0)
                .map_err(|e| format!("Render SetEventHandle failed: {e}"))?;
            let frames = client
                .GetBufferSize()
                .map_err(|e| format!("GetBufferSize failed: {e}"))?
                as usize;
            let render: IAudioRenderClient = client
                .GetService()
                .map_err(|e| format!("GetService(IAudioRenderClient) failed: {e}"))?;
            Ok(Self {
                render,
                client,
                event,
                _com: com,
                rate,
                channels,
                kind,
                frames,
                audible,
                running: false,
            })
        }
    }

    fn padding(&self) -> usize {
        unsafe { self.client.GetCurrentPadding().unwrap_or(0) as usize }
    }
}

impl Speaker for Output {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn room(&mut self) -> Result<usize, String> {
        // The whole buffer is filled once before it starts.
        if !self.running {
            return Ok(self.frames);
        }
        if unsafe { WaitForSingleObject(self.event.0, 100) } != WAIT_OBJECT_0 {
            return Ok(0);
        }
        Ok(self.frames.saturating_sub(self.padding()))
    }

    fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        let n = samples.len().min(self.frames);
        if n == 0 {
            return Ok(());
        }
        let samples = &samples[..n];
        unsafe {
            let ptr = self
                .render
                .GetBuffer(n as u32)
                .map_err(|e| format!("Render GetBuffer failed: {e}"))?;
            // GetBuffer gave room for `n` frames of the format it was opened with.
            match self.kind {
                RenderSampleKind::F32 => {
                    let to = std::slice::from_raw_parts_mut(ptr as *mut f32, n * self.channels);
                    if self.audible {
                        for (frame, s) in to.chunks_exact_mut(self.channels).zip(samples) {
                            frame.fill(*s);
                        }
                    } else {
                        to.fill(0.);
                    }
                }
                RenderSampleKind::I16 => {
                    let to = std::slice::from_raw_parts_mut(ptr as *mut i16, n * self.channels);
                    if self.audible {
                        for (frame, s) in to.chunks_exact_mut(self.channels).zip(samples) {
                            frame.fill((s.clamp(-1., 1.) * 32767.) as i16);
                        }
                    } else {
                        to.fill(0);
                    }
                }
            }
            self.render
                .ReleaseBuffer(n as u32, 0)
                .map_err(|e| format!("Render ReleaseBuffer failed: {e}"))?;
            if !self.running {
                self.client
                    .Start()
                    .map_err(|e| format!("Render Start failed: {e}"))?;
                self.running = true;
            }
        }
        Ok(())
    }

    fn drain(&mut self, cancel: &AtomicBool) {
        if !self.audible || !self.running {
            return;
        }
        for _ in 0..40 {
            if cancel.load(Ordering::Acquire) || self.padding() == 0 {
                return;
            }
            let _ = unsafe { WaitForSingleObject(self.event.0, 30) };
        }
    }
}

impl Drop for Output {
    /// What is still in the buffer is not heard, so a stop is one at once.
    fn drop(&mut self) {
        if self.running {
            unsafe {
                let _ = self.client.Stop();
            }
        }
    }
}

#[test]
fn a_test_cannot_open_an_output_that_is_heard() {
    assert_eq!(
        Output::open(true).err().as_deref(),
        Some("No sound in fixtures")
    );
}

/// Opens the default output and closes it again. Nothing is started and
/// nothing written, so no program and no speaker takes notice.
#[test]
#[ignore]
fn how_long_the_output_takes_to_open() {
    for _ in 0..5 {
        let t = std::time::Instant::now();
        let out = Output::open(false);
        let took = t.elapsed().as_secs_f64() * 1000.;
        match out {
            Ok(o) => println!("{took:.1} ms, {} Hz, {} frames", o.rate, o.frames),
            Err(e) => println!("{took:.1} ms, {e}"),
        }
    }
}
