//! Native out-of-process screen recorder engine: WGC + D3D11 + Media Foundation
//! (`IMFSinkWriter` H.264 MP4) + optional WASAPI loopback audio.
//!
//! Designed to execute exclusively inside `sable.exe --record-host` so
//! that stopping a recording exits the child process and returns the shell to
//! 1 process, <= 45 MiB WS, 0.0% CPU, and 0 leaked encoder/D3D11 handles.

use crate::frame::{self, Monitor, Rect};
use platform_win::files;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, sync_channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::MediaFoundation::{
    IMFByteStream, IMFMediaBuffer, IMFSinkWriter, MFAudioFormat_AAC, MFAudioFormat_PCM,
    MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFShutdown, MFStartup,
    MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoPrimaries_BT709,
    MFVideoTransferMatrix_BT709, MFSTARTUP_FULL, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SINK_WRITER_DISABLE_THROTTLING, MF_VERSION,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

mod nv12;
#[cfg(test)]
mod offline;
mod timing;
pub use nv12::bgra_to_nv12;
use timing::{frames, packet_start, ticks, Cadence, SECOND};

/// Commands sent from parent `sable.exe` to `--record-host` over stdin (JSON lines).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum RecordCmd {
    Start {
        rect: [i32; 4],
        out_path: PathBuf,
        thumb_path: Option<PathBuf>,
        fps: u32,
        audio: bool,
        cursor: bool,
    },
    Stop {
        save: bool,
    },
}

/// Events emitted by `--record-host` to parent over stdout (JSON lines).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum RecordEvent {
    Started {
        w: u32,
        h: u32,
        pid: u32,
    },
    Saved {
        path: PathBuf,
        w: u32,
        h: u32,
        dur_ms: u32,
        bytes: u64,
    },
    Cancelled,
    Error {
        message: String,
    },
}

fn emit(ev: &RecordEvent) {
    if let Ok(line) = serde_json::to_string(ev) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

/// Entry point for `sable.exe --record-host`.
/// Reads a `RecordCmd::Start` line on stdin, records until `RecordCmd::Stop` or EOF,
/// finalizes the MP4 cleanly, emits `RecordEvent`, and exits.
pub fn run_host() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = std::io::stdin().lock().lines();
    let Some(Ok(first_line)) = lines.next() else {
        return Ok(());
    };
    let start = match serde_json::from_str::<RecordCmd>(&first_line) {
        Ok(RecordCmd::Start {
            rect,
            out_path,
            thumb_path,
            fps,
            audio,
            cursor,
        }) => StartConfig {
            rect: Rect {
                l: rect[0],
                t: rect[1],
                r: rect[2],
                b: rect[3],
            },
            out_path,
            thumb_path,
            fps: fps.clamp(10, 60),
            audio,
            cursor,
        },
        Ok(_) => {
            emit(&RecordEvent::Error {
                message: "Expected start command".into(),
            });
            return Ok(());
        }
        Err(e) => {
            emit(&RecordEvent::Error {
                message: format!("Invalid start command: {e}"),
            });
            return Ok(());
        }
    };
    drop(lines);

    if !files::allowed(&start.out_path)
        || start
            .thumb_path
            .as_deref()
            .is_some_and(|p| !files::allowed(p))
    {
        emit(&RecordEvent::Error {
            message: "Recording path on this drive is refused".into(),
        });
        return Ok(());
    }

    let (cmd_tx, cmd_rx) = mpsc::channel::<bool>();
    std::thread::Builder::new()
        .name("sable-record-ctl".into())
        .spawn(move || {
            for line in std::io::stdin()
                .lock()
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Ok(RecordCmd::Stop { save }) = serde_json::from_str::<RecordCmd>(&line) {
                    let _ = cmd_tx.send(save);
                    return;
                }
            }
            // Stdin closed unexpectedly: cancel cleanly rather than hanging.
            let _ = cmd_tx.send(false);
        })?;

    match unsafe { record_session(start, cmd_rx) } {
        Ok(Some(done)) => emit(&RecordEvent::Saved {
            path: done.path,
            w: done.w,
            h: done.h,
            dur_ms: done.dur_ms,
            bytes: done.bytes,
        }),
        Ok(None) => emit(&RecordEvent::Cancelled),
        Err(message) => emit(&RecordEvent::Error { message }),
    }
    Ok(())
}

struct StartConfig {
    rect: Rect,
    out_path: PathBuf,
    thumb_path: Option<PathBuf>,
    fps: u32,
    audio: bool,
    cursor: bool,
}

struct Done {
    path: PathBuf,
    w: u32,
    h: u32,
    dur_ms: u32,
    bytes: u64,
}

fn qpc_100ns() -> i64 {
    static FREQ: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let f = *FREQ.get_or_init(|| unsafe {
        let mut f = 0i64;
        let _ = QueryPerformanceFrequency(&mut f);
        f.max(1)
    });
    unsafe {
        let mut c = 0i64;
        let _ = QueryPerformanceCounter(&mut c);
        ((c as i128 * 10_000_000) / f as i128) as i64
    }
}

/// Resolve the monitor and even-dimensioned local capture area for `rect`.
fn resolve_target(rect: Rect) -> Result<(Monitor, Rect), String> {
    let mons = frame::monitors();
    let (cx, cy) = rect.center();
    let mon = frame::monitor_at(&mons, cx, cy)
        .or_else(|| mons.first())
        .cloned()
        .ok_or_else(|| "No monitor available for recording".to_string())?;
    let clamped = rect
        .intersect(&mon.rect)
        .ok_or_else(|| "Recording area lies outside the display".to_string())?;
    let w = clamped.w() - (clamped.w() % 2);
    let h = clamped.h() - (clamped.h() % 2);
    if w < 16 || h < 16 {
        return Err("Recording area is too small (minimum 16 × 16)".into());
    }
    let area = Rect {
        l: clamped.l - mon.rect.l,
        t: clamped.t - mon.rect.t,
        r: clamped.l - mon.rect.l + w,
        b: clamped.t - mon.rect.t + h,
    };
    Ok((mon, area))
}

unsafe fn record_session(
    cfg: StartConfig,
    stop_rx: Receiver<bool>,
) -> Result<Option<Done>, String> {
    let ro_init = RoInitialize(RO_INIT_MULTITHREADED).is_ok();
    struct RoGuard(bool);
    impl Drop for RoGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() };
            }
        }
    }
    let _ro = RoGuard(ro_init);

    let (mon, area) = resolve_target(cfg.rect)?;
    let (w, h) = (area.w() as u32, area.h() as u32);

    if let Some(parent) = cfg.out_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not prepare output dir: {e}"))?;
    }

    let (d3d, ctx) = create_d3d_device()
        .map_err(|e| format!("No graphics device for recording ({})", e.message()))?;
    let dxgi: IDXGIDevice = d3d.cast().map_err(|e| e.message().to_string())?;
    let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
        .and_then(|i| i.cast())
        .map_err(|e| e.message().to_string())?;
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(|e| e.message().to_string())?;
    let item: GraphicsCaptureItem = interop
        .CreateForMonitor(HMONITOR(mon.hmon as *mut _))
        .map_err(|e| e.message().to_string())?;
    let size = item.Size().map_err(|e| e.message().to_string())?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &winrt,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        size,
    )
    .map_err(|e| e.message().to_string())?;

    let staging = {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut tex = None;
        d3d.CreateTexture2D(&desc, None, Some(&mut tex))
            .map_err(|e| e.message().to_string())?;
        tex.ok_or_else(|| "Staging texture creation failed".to_string())?
    };

    let mut audio = if cfg.audio {
        Loopback::new().ok()
    } else {
        None
    };

    let _mf = MediaFoundation::start()?;
    let mut mp4 = Mp4::new(
        &cfg.out_path,
        None,
        w,
        h,
        cfg.fps,
        audio.as_ref().map(|a| (a.track.rate, a.track.channels)),
    )?;

    // Keep only the newest unconsumed surface. If the writer stalls, a
    // FIFO would pin the whole WGC pool and play old captures on recovery.
    let latest = Arc::new(Mutex::new(None::<Direct3D11CaptureFrame>));
    let slot = latest.clone();
    let (ftx, frx) = sync_channel(1);
    let handler = TypedEventHandler::new(
        move |p: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
            if let Some(p) = p.as_ref() {
                if let Ok(f) = p.TryGetNextFrame() {
                    let _old = slot.lock().unwrap().replace(f);
                    let _ = ftx.try_send(());
                }
            }
            Ok(())
        },
    );
    let session = pool
        .FrameArrived(&handler)
        .and_then(|_| pool.CreateCaptureSession(&item))
        .map_err(|e| format!("Recording could not start ({})", e.message()))?;
    let _ = session.SetIsBorderRequired(false);
    let _ = session.SetIsCursorCaptureEnabled(cfg.cursor);
    session
        .StartCapture()
        .map_err(|e| format!("Recording could not start ({})", e.message()))?;

    let t0 = qpc_100ns();
    audio = audio.filter(|a| mp4.audio.is_some() && a.client.Start().is_ok());

    emit(&RecordEvent::Started {
        w,
        h,
        pid: std::process::id(),
    });

    let mut cadence = Cadence::new(cfg.fps);
    let mut image = platform_win::icons::Image {
        width: w,
        height: h,
        pixels: vec![0u8; w as usize * h as usize * 4],
    };
    let thumbnail = |img: &platform_win::icons::Image| {
        if let Some(tp) = cfg.thumb_path.as_deref() {
            let small = frame::downscale(img, 384, 240);
            let _ = write_png_wic(tp, small.width, small.height, &small.pixels);
        }
    };
    let save = loop {
        if let Ok(s) = stop_rx.try_recv() {
            break Ok(s);
        }
        let now_t = (qpc_100ns() - t0).max(0);
        if let Some(a) = audio.as_mut() {
            if let Err(e) = a.pump(&mp4, t0, now_t, false) {
                break Err(e);
            }
        }
        if let Err(e) = mp4.hold(now_t) {
            break Err(e);
        }
        let wait_ms = if audio.is_some() { 10 } else { 25 };
        let quiet = frx.recv_timeout(Duration::from_millis(wait_ms)).is_err();
        let Some(frame) = latest.lock().unwrap().take() else {
            continue;
        };
        let ft = frame
            .SystemRelativeTime()
            .ok()
            .map(|t| t.Duration)
            .filter(|t| *t > 0)
            .unwrap_or_else(qpc_100ns);
        let t = match cadence.pick((ft - t0).max(0), quiet.then(|| qpc_100ns() - t0)) {
            timing::Pick::Show(t) => t,
            timing::Pick::Stale => continue,
            timing::Pick::Wait => {
                // Reuse the single pending slot. The callback is free to
                // replace it and may already have posted something newer.
                let mut pending = latest.lock().unwrap();
                if pending.is_none() {
                    *pending = Some(frame);
                }
                continue;
            }
        };
        let Ok(src) = frame
            .Surface()
            .and_then(|s| s.cast::<IDirect3DDxgiInterfaceAccess>())
            .and_then(|a| a.GetInterface::<ID3D11Texture2D>())
        else {
            continue;
        };
        let mut sd = D3D11_TEXTURE2D_DESC::default();
        src.GetDesc(&mut sd);
        if area.r as u32 > sd.Width || area.b as u32 > sd.Height {
            continue;
        }
        let bx = D3D11_BOX {
            left: area.l as u32,
            top: area.t as u32,
            front: 0,
            right: area.r as u32,
            bottom: area.b as u32,
            back: 1,
        };
        ctx.CopySubresourceRegion(&staging, 0, 0, 0, 0, &src, 0, Some(&bx));
        drop((src, frame));
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        if ctx
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))
            .is_err()
        {
            continue;
        }
        let changed = copy_if_changed(
            map.pData as *const u8,
            map.RowPitch as usize,
            &mut image.pixels,
            w as usize,
            h as usize,
        );
        ctx.Unmap(&staging, 0);

        if mp4.pending.is_none() {
            thumbnail(&image);
        } else if !changed {
            continue;
        }
        if let Err(e) = mp4.write(&image.pixels, w as usize, h as usize, t) {
            break Err(e);
        }
    };

    let last = mp4.pending.as_ref().map_or(0, |(t, _)| *t);
    let end_t = (qpc_100ns() - t0).max(last + ticks(1, cfg.fps));
    let _ = session.Close();
    let _ = pool.Close();
    if let Some(a) = &audio {
        let _ = a.client.Stop();
    }
    if save != Ok(true) {
        let _ = mp4.writer.Finalize();
        drop(mp4);
        save?;
        let _ = std::fs::remove_file(&cfg.out_path);
        if let Some(tp) = cfg.thumb_path.as_deref() {
            let _ = std::fs::remove_file(tp);
        }
        return Ok(None);
    }
    if let Some(a) = &mut audio {
        a.pump(&mp4, t0, end_t, true)?;
    }
    drop(audio);

    // Fallback if a completely static display did not deliver a WGC frame before stop:
    // grab one clean BitBlt snapshot of the region so the clip still encodes validly.
    if mp4.pending.is_none() {
        let screen_rect = Rect {
            l: mon.rect.l + area.l,
            t: mon.rect.t + area.t,
            r: mon.rect.l + area.r,
            b: mon.rect.t + area.b,
        };
        if let Some(img) = frame::bitblt(screen_rect).and_then(|f| f.crop(screen_rect)) {
            if img.width == w && img.height == h && img.pixels.len() == image.pixels.len() {
                thumbnail(&img);
                mp4.write(&img.pixels, w as usize, h as usize, 0)?;
            }
        }
    }

    let has_video = mp4.pending.is_some();
    mp4.finish(end_t)?;
    drop(mp4);
    drop((staging, ctx, d3d, item, pool, session));
    if !has_video {
        let _ = std::fs::remove_file(&cfg.out_path);
        return Err("Nothing was recorded: no video frame arrived".into());
    }
    let bytes = std::fs::metadata(&cfg.out_path)
        .map(|m| m.len())
        .unwrap_or(0);
    let dur_ms = ((end_t / 10_000).max(1)) as u32;
    Ok(Some(Done {
        path: cfg.out_path,
        w,
        h,
        dur_ms,
        bytes,
    }))
}

unsafe fn create_d3d_device() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut d3d = None;
    let mut ctx = None;
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
    if D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        Default::default(),
        flags,
        None,
        D3D11_SDK_VERSION,
        Some(&mut d3d),
        None,
        Some(&mut ctx),
    )
    .is_err()
    {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            Default::default(),
            flags,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            Some(&mut ctx),
        )?;
    }
    Ok((d3d.unwrap(), ctx.unwrap()))
}

unsafe fn write_png_wic(path: &Path, w: u32, h: u32, bgra: &[u8]) -> Result<(), String> {
    if !files::allowed(path) || w == 0 || h == 0 {
        return Err("Invalid thumbnail path or size".into());
    }
    let factory: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.message().to_string())?;
    let stream = factory
        .CreateStream()
        .map_err(|e| e.message().to_string())?;
    let wp = HSTRING::from(path.as_os_str());
    stream
        .InitializeFromFilename(&wp, GENERIC_WRITE.0)
        .map_err(|e| e.message().to_string())?;
    let enc = factory
        .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
        .map_err(|e| e.message().to_string())?;
    enc.Initialize(&stream, WICBitmapEncoderNoCache)
        .map_err(|e| e.message().to_string())?;
    let mut frame = None;
    let mut props = None;
    enc.CreateNewFrame(&mut frame, &mut props)
        .map_err(|e| e.message().to_string())?;
    let frame = frame.ok_or_else(|| "WIC frame missing".to_string())?;
    frame
        .Initialize(props.as_ref())
        .map_err(|e| e.message().to_string())?;
    frame.SetSize(w, h).map_err(|e| e.message().to_string())?;
    let mut fmt = GUID_WICPixelFormat32bppBGRA;
    frame
        .SetPixelFormat(&mut fmt)
        .map_err(|e| e.message().to_string())?;
    frame
        .WritePixels(h, w * 4, bgra)
        .map_err(|e| e.message().to_string())?;
    frame.Commit().map_err(|e| e.message().to_string())?;
    enc.Commit().map_err(|e| e.message().to_string())
}

/// Copies mapped BGRA rows (`pitch` bytes/row) into `buf`, reporting whether any pixel differed.
unsafe fn copy_if_changed(
    src: *const u8,
    pitch: usize,
    buf: &mut [u8],
    w: usize,
    h: usize,
) -> bool {
    let row = w * 4;
    let src_row = |y: usize| std::slice::from_raw_parts(src.add(y * pitch), row);
    let mut y = 0;
    while y < h && src_row(y) == &buf[y * row..(y + 1) * row] {
        y += 1;
    }
    let changed = y < h;
    for y in y..h {
        buf[y * row..(y + 1) * row].copy_from_slice(src_row(y));
    }
    changed
}

// ---------------------------------------------------------------------------
// Media Foundation IMFSinkWriter H.264 MP4 + AAC

struct MediaFoundation;

impl MediaFoundation {
    unsafe fn start() -> Result<Self, String> {
        mf(MFStartup(MF_VERSION, MFSTARTUP_FULL))?;
        Ok(Self)
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

struct Mp4 {
    writer: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    fps: u32,
    pending: Option<(i64, IMFMediaBuffer)>,
}

fn mf<T>(r: windows::core::Result<T>) -> Result<T, String> {
    r.map_err(|e| format!("Media Foundation encoder error ({})", e.message()))
}

impl Mp4 {
    unsafe fn new(
        path: &Path,
        stream: Option<&IMFByteStream>,
        w: u32,
        h: u32,
        fps: u32,
        audio: Option<(u32, u16)>,
    ) -> Result<Self, String> {
        let mut attrs = None;
        mf(MFCreateAttributes(&mut attrs, 2))?;
        let attrs = attrs.ok_or_else(|| "MF attributes missing".to_string())?;
        mf(attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1))?;
        mf(attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1))?;
        let wp = HSTRING::from(path.as_os_str());
        let writer = mf(MFCreateSinkWriterFromURL(
            PCWSTR(wp.as_ptr()),
            stream,
            &attrs,
        ))?;

        let size = ((w as u64) << 32) | h as u64;
        let rate = ((fps as u64) << 32) | 1;
        let bitrate =
            ((w as f64 * h as f64 * fps as f64 * 0.1) as u32).clamp(1_500_000, 30_000_000);

        let out = mf(MFCreateMediaType())?;
        mf(out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video))?;
        mf(out.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264))?;
        mf(out.SetUINT32(&MF_MT_AVG_BITRATE, bitrate))?;
        mf(out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32))?;
        mf(out.SetUINT64(&MF_MT_FRAME_SIZE, size))?;
        mf(out.SetUINT64(&MF_MT_FRAME_RATE, rate))?;
        mf(out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1))?;
        let _ = out.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
        let _ = out.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
        let video = mf(writer.AddStream(&out))?;

        let inp = mf(MFCreateMediaType())?;
        mf(inp.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video))?;
        mf(inp.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12))?;
        mf(inp.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32))?;
        mf(inp.SetUINT64(&MF_MT_FRAME_SIZE, size))?;
        mf(inp.SetUINT64(&MF_MT_FRAME_RATE, rate))?;
        mf(inp.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1))?;
        let _ = inp.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
        writer
            .SetInputMediaType(video, &inp, None)
            .map_err(|e| format!("H.264 encoder refused {} × {} ({})", w, h, e.message()))?;

        let mut audio_stream = None;
        if let Some((sr, ch)) = audio {
            let aout = mf(MFCreateMediaType())?;
            mf(aout.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio))?;
            mf(aout.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC))?;
            mf(aout.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sr))?;
            mf(aout.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch as u32))?;
            mf(aout.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16))?;
            mf(aout.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000))?;

            let ain = mf(MFCreateMediaType())?;
            mf(ain.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio))?;
            mf(ain.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM))?;
            mf(ain.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sr))?;
            mf(ain.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch as u32))?;
            mf(ain.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16))?;
            mf(ain.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, ch as u32 * 2))?;
            mf(ain.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, sr * ch as u32 * 2))?;

            if let Ok(i) = writer
                .AddStream(&aout)
                .and_then(|i| writer.SetInputMediaType(i, &ain, None).map(|_| i))
            {
                audio_stream = Some(i);
            }
        }

        mf(writer.BeginWriting())?;
        Ok(Self {
            writer,
            video,
            audio: audio_stream,
            fps,
            pending: None,
        })
    }

    /// Keep one converted frame until its successor gives us the exact
    /// duration. The first image covers capture startup. Later images stay
    /// on the recording clock, even if conversion or the writer fell behind.
    unsafe fn write(&mut self, bgra: &[u8], w: usize, h: usize, t: i64) -> Result<(), String> {
        let start = match &self.pending {
            None => 0,
            // A delayed surface can cross a still-image heartbeat. Replace
            // that pending image instead of losing the change forever.
            Some((prev, _)) if t <= *prev => *prev,
            Some(_) => {
                self.advance(t)?;
                t
            }
        };
        let len = w * h * 3 / 2;
        let buf = mf(MFCreateMemoryBuffer(len as u32))?;
        let mut p = std::ptr::null_mut();
        mf(buf.Lock(&mut p, None, None))?;
        // Convert directly into the sample. After Unlock we never mutate
        // these pixels again, even when a still image spans several samples.
        nv12::convert(bgra, w, h, p, len, true);
        mf(buf.Unlock())?;
        mf(buf.SetCurrentLength(len as u32))?;
        self.pending = Some((start, buf));
        Ok(())
    }

    unsafe fn advance(&mut self, end: i64) -> Result<(), String> {
        if let Some((t, buf)) = &mut self.pending {
            let sample = mf(MFCreateSample())?;
            mf(sample.AddBuffer(&*buf))?;
            mf(sample.SetSampleTime(*t))?;
            mf(sample.SetSampleDuration(end - *t))?;
            mf(self.writer.WriteSample(self.video, &sample))?;
            *t = end;
        }
        Ok(())
    }

    /// Keep the muxer moving alongside audio when WGC stops delivering
    /// frames. Leave room for a capture that's still in flight.
    unsafe fn hold(&mut self, now: i64) -> Result<(), String> {
        if let Some((t, _)) = &self.pending {
            if now - t >= SECOND {
                self.advance(ticks(frames(now, self.fps) - 2, self.fps))?;
            }
        }
        Ok(())
    }

    unsafe fn write_audio(&self, pcm: &[i16], t: i64, dur: i64) -> Result<(), String> {
        let Some(stream) = self.audio else {
            return Ok(());
        };
        let len = std::mem::size_of_val(pcm);
        let buf = mf(MFCreateMemoryBuffer(len as u32))?;
        let mut p = std::ptr::null_mut();
        mf(buf.Lock(&mut p, None, None))?;
        std::ptr::copy_nonoverlapping(pcm.as_ptr().cast::<u8>(), p, len);
        mf(buf.Unlock())?;
        mf(buf.SetCurrentLength(len as u32))?;
        let sample = mf(MFCreateSample())?;
        mf(sample.AddBuffer(&buf))?;
        mf(sample.SetSampleTime(t))?;
        mf(sample.SetSampleDuration(dur))?;
        mf(self.writer.WriteSample(stream, &sample))
    }

    unsafe fn finish(&mut self, end: i64) -> Result<(), String> {
        // Some encoders infer the last duration from the nominal rate. End
        // a long still with one normal frame, never an overlapping duplicate.
        let interval = ticks(1, self.fps);
        if self
            .pending
            .as_ref()
            .is_some_and(|(t, _)| end - t >= 2 * interval)
        {
            self.advance(end - interval)?;
        }
        self.advance(end)?;
        mf(self.writer.Finalize())
    }
}

// ---------------------------------------------------------------------------
// Optional WASAPI loopback capture for system sound

struct Loopback {
    client: IAudioClient,
    cap: IAudioCaptureClient,
    ch_in: u16,
    float: bool,
    track: AudioTrack,
    clock: timing::PacketClock,
    pcm: Vec<i16>,
}

struct AudioTrack {
    rate: u32,
    channels: u16,
    written: i64,
}

impl AudioTrack {
    unsafe fn write(&mut self, mp4: &Mp4, pcm: &[i16]) -> Result<(), String> {
        let end = self.written + (pcm.len() / self.channels as usize) as i64;
        let t = ticks(self.written, self.rate);
        mp4.write_audio(pcm, t, ticks(end, self.rate) - t)?;
        self.written = end;
        Ok(())
    }

    unsafe fn pad(&mut self, mp4: &Mp4, until: i64) -> Result<(), String> {
        const SILENCE: [i16; 4096] = [0; 4096];
        let channels = self.channels as usize;
        while self.written < until {
            let count = ((until - self.written) as usize).min(SILENCE.len() / channels);
            self.write(mp4, &SILENCE[..count * channels])?;
        }
        Ok(())
    }

    unsafe fn packet(
        &mut self,
        mp4: &Mp4,
        pcm: &[i16],
        stamp: Option<i64>,
        limit: i64,
    ) -> Result<(), String> {
        let start = packet_start(self.written, self.rate, stamp);
        self.pad(mp4, start.min(limit))?;
        let channels = self.channels as usize;
        let end = (start + (pcm.len() / channels) as i64).min(limit);
        if end > self.written {
            let from = (self.written - start) as usize * channels;
            let to = (end - start) as usize * channels;
            self.write(mp4, &pcm[from..to])?;
        }
        Ok(())
    }
}

impl Loopback {
    unsafe fn new() -> Result<Self, String> {
        let err = |e: windows::core::Error| e.message().to_string();
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).map_err(err)?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).map_err(err)?;
        let fmt = client.GetMixFormat().map_err(err)?;
        let f = *fmt;
        let tag = f.wFormatTag as u32;
        let float = tag == 3
            || (tag == 0xFFFE && {
                let ext = &*(fmt as *const WAVEFORMATEXTENSIBLE);
                let sub = ext.SubFormat;
                sub == GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71)
            });
        let (rate, ch_in, bits) = (f.nSamplesPerSec, f.nChannels, f.wBitsPerSample);
        let init = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            10_000_000,
            0,
            fmt,
            None,
        );
        CoTaskMemFree(Some(fmt.cast()));
        init.map_err(err)?;
        if ch_in == 0 || bits != if float { 32 } else { 16 } {
            return Err(format!("Unsupported loopback format ({bits}-bit)"));
        }
        if rate != 44_100 && rate != 48_000 {
            return Err(format!("Unsupported loopback sample rate ({rate} Hz)"));
        }
        let cap: IAudioCaptureClient = client.GetService().map_err(err)?;
        Ok(Self {
            client,
            cap,
            ch_in,
            float,
            clock: Default::default(),
            track: AudioTrack {
                rate,
                channels: ch_in.min(2),
                written: 0,
            },
            pcm: Vec::new(),
        })
    }

    unsafe fn pump(&mut self, mp4: &Mp4, t0: i64, now: i64, stopping: bool) -> Result<(), String> {
        let limit = if stopping {
            frames(now, self.track.rate)
        } else {
            i64::MAX
        };
        while let Ok(next) = self.cap.GetNextPacketSize() {
            if next == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut count = 0u32;
            let mut flags = 0u32;
            let mut qpc = 0u64;
            let mut position = 0u64;
            if self
                .cap
                .GetBuffer(
                    &mut data,
                    &mut count,
                    &mut flags,
                    Some(&mut position),
                    Some(&mut qpc),
                )
                .is_err()
                || count == 0
            {
                break;
            }
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            self.pcm.clear();
            for f in 0..count as usize {
                for c in 0..self.track.channels as usize {
                    let v = if silent {
                        0
                    } else if self.float {
                        let p = data as *const f32;
                        (*p.add(f * self.ch_in as usize + c) * 32767.0).clamp(-32768.0, 32767.0)
                            as i16
                    } else {
                        *(data as *const i16).add(f * self.ch_in as usize + c)
                    };
                    self.pcm.push(v);
                }
            }
            // Release the endpoint packet before the encoder can block.
            let _ = self.cap.ReleaseBuffer(count);
            let stamp = (flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0
                && qpc > 0
                && qpc <= (t0 + now + SECOND / 10) as u64)
                .then(|| qpc as i64 - t0);
            let continuity = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 == 0;
            let stamp = self.clock.observe(
                self.track.rate,
                self.track.written,
                (continuity && stamp.is_some()).then_some(position),
                count,
                stamp,
                now,
            );
            self.track.packet(mp4, &self.pcm, stamp, limit)?;
        }

        // An idle loopback device may supply no packets. Leave 100 ms for
        // late packets while recording, then drain and pad to the video end.
        let until = if stopping {
            limit
        } else {
            frames(now - SECOND / 10, self.track.rate)
        };
        self.clock.idle |= until > self.track.written;
        self.track.pad(mp4, until)
    }
}

/// Inspect top-level ISO BMFF / MP4 box headers, returning `(has_ftyp, has_moov)`.
pub fn inspect_mp4_boxes(bytes: &[u8]) -> (bool, bool) {
    let mut has_ftyp = false;
    let mut has_moov = false;
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        let size32 =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as u64;
        let kind = &bytes[pos + 4..pos + 8];
        if kind == b"ftyp" {
            has_ftyp = true;
        } else if kind == b"moov" {
            has_moov = true;
        }
        let step = if size32 == 0 {
            bytes.len() - pos
        } else if size32 == 1 {
            if pos + 16 > bytes.len() {
                break;
            }
            let size64 = u64::from_be_bytes([
                bytes[pos + 8],
                bytes[pos + 9],
                bytes[pos + 10],
                bytes[pos + 11],
                bytes[pos + 12],
                bytes[pos + 13],
                bytes[pos + 14],
                bytes[pos + 15],
            ]);
            if size64 < 16 {
                break;
            }
            size64 as usize
        } else if size32 < 8 {
            break;
        } else {
            size32 as usize
        };
        match pos.checked_add(step) {
            Some(next) if next > pos && next <= bytes.len() => pos = next,
            _ => break,
        }
    }
    (has_ftyp, has_moov)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_ipc_roundtrip_and_mp4_atom_parser() {
        let start = RecordCmd::Start {
            rect: [10, 20, 650, 380],
            out_path: PathBuf::from(r"C:\Temp\clip.mp4"),
            thumb_path: Some(PathBuf::from(r"C:\Temp\thumb.png")),
            fps: 30,
            audio: true,
            cursor: true,
        };
        let encoded = serde_json::to_string(&start).unwrap();
        assert_eq!(serde_json::from_str::<RecordCmd>(&encoded).unwrap(), start);

        let stop = RecordCmd::Stop { save: true };
        assert_eq!(
            serde_json::from_str::<RecordCmd>(&serde_json::to_string(&stop).unwrap()).unwrap(),
            stop
        );

        let saved = RecordEvent::Saved {
            path: PathBuf::from(r"C:\Temp\clip.mp4"),
            w: 640,
            h: 360,
            dur_ms: 1500,
            bytes: 48_000,
        };
        assert_eq!(
            serde_json::from_str::<RecordEvent>(&serde_json::to_string(&saved).unwrap()).unwrap(),
            saved
        );

        // Synthetic ISO BMFF container with ftyp + mdat (64-bit extended size) + moov.
        let mut mp4 = Vec::new();
        mp4.extend_from_slice(&16u32.to_be_bytes());
        mp4.extend_from_slice(b"ftypisom");
        mp4.extend_from_slice(&[0, 0, 0, 0]);
        mp4.extend_from_slice(&1u32.to_be_bytes());
        mp4.extend_from_slice(b"mdat");
        mp4.extend_from_slice(&20u64.to_be_bytes());
        mp4.extend_from_slice(&[1, 2, 3, 4]);
        mp4.extend_from_slice(&12u32.to_be_bytes());
        mp4.extend_from_slice(b"moov");
        mp4.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(inspect_mp4_boxes(&mp4), (true, true));
        assert_eq!(inspect_mp4_boxes(b"not an mp4"), (false, false));
    }

    #[test]
    fn nv12_limited_range_black_and_white() {
        let (w, h) = (4, 2);
        let mut src = vec![255u8; w * h * 4];
        for px in src[..w * 4].as_chunks_mut::<4>().0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        }
        let mut dst = vec![0u8; w * h * 3 / 2];
        bgra_to_nv12(&src, w, h, &mut dst);
        assert_eq!(dst[0], 16);
        assert!((234..=236).contains(&dst[w]));
        assert!((126..=130).contains(&dst[w * h]));
    }
}
