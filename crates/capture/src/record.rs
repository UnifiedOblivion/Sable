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
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSinkWriter, MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateAttributes, MFCreateMediaType,
    MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Audio,
    MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive, MFVideoPrimaries_BT709, MFVideoTransferMatrix_BT709,
    MFSTARTUP_FULL, MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE,
    MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX,
    MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SINK_WRITER_DISABLE_THROTTLING, MF_VERSION,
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

    let mut mp4 = Mp4::new(
        &cfg.out_path,
        w,
        h,
        cfg.fps,
        audio.as_ref().map(|a| (a.rate, a.ch_out)),
    )?;

    let (ftx, frx) = sync_channel::<Direct3D11CaptureFrame>(2);
    let handler = TypedEventHandler::new(
        move |p: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
            if let Some(p) = p.as_ref() {
                if let Ok(f) = p.TryGetNextFrame() {
                    let _ = ftx.try_send(f);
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

    if let Some(a) = &audio {
        let _ = a.client.Start();
    }

    emit(&RecordEvent::Started {
        w,
        h,
        pid: std::process::id(),
    });

    let interval = 10_000_000 / cfg.fps as i64;
    let t0 = qpc_100ns();
    let mut last_t: Option<i64> = None;
    let mut buf = vec![0u8; w as usize * h as usize * 4];
    let mut thumb_written = false;
    let save = loop {
        if let Ok(s) = stop_rx.try_recv() {
            break s;
        }
        let now_t = (qpc_100ns() - t0).max(0);
        if let Some(a) = audio.as_mut() {
            a.pump(&mp4, now_t);
        }
        let wait_ms = if audio.is_some() { 10 } else { 25 };
        let Ok(frame) = frx.recv_timeout(Duration::from_millis(wait_ms)) else {
            continue;
        };
        let ft = frame
            .SystemRelativeTime()
            .map(|t| t.Duration)
            .unwrap_or_else(|_| qpc_100ns());
        let t = (ft - t0).max(0);
        if let Some(prev) = last_t {
            if t - prev < interval * 3 / 4 {
                continue;
            }
        }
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
        drop(frame);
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
            &mut buf,
            w as usize,
            h as usize,
        );
        ctx.Unmap(&staging, 0);

        if !thumb_written {
            thumb_written = true;
            if let Some(tp) = cfg.thumb_path.as_deref() {
                let first = platform_win::icons::Image {
                    width: w,
                    height: h,
                    pixels: buf.clone(),
                };
                let small = frame::downscale(&first, 384, 240);
                let _ = write_png_wic(tp, small.width, small.height, &small.pixels);
            }
        }

        if !changed && last_t.is_some() {
            continue;
        }
        if mp4.write(&buf, w as usize, h as usize, t).is_ok() {
            last_t = Some(t);
        }
    };

    let end_t = (qpc_100ns() - t0).max(interval);

    // Fallback if a completely static display did not deliver a WGC frame before stop:
    // grab one clean BitBlt snapshot of the region so the clip still encodes validly.
    if save && last_t.is_none() {
        let screen_rect = Rect {
            l: mon.rect.l + area.l,
            t: mon.rect.t + area.t,
            r: mon.rect.l + area.r,
            b: mon.rect.t + area.b,
        };
        if let Some(img) = frame::bitblt(screen_rect).and_then(|f| f.crop(screen_rect)) {
            if img.width == w && img.height == h && img.pixels.len() == buf.len() {
                buf.copy_from_slice(&img.pixels);
                if !thumb_written {
                    if let Some(tp) = cfg.thumb_path.as_deref() {
                        let small = frame::downscale(&img, 384, 240);
                        let _ = write_png_wic(tp, small.width, small.height, &small.pixels);
                    }
                }
                if mp4.write(&buf, w as usize, h as usize, 0).is_ok() {
                    last_t = Some(0);
                }
            }
        }
    }

    let _ = session.Close();
    let _ = pool.Close();
    if let Some(a) = &audio {
        let _ = a.client.Stop();
    }
    drop(audio);
    let finalized = mp4.finish(end_t);
    drop(mp4);
    let _ = MFShutdown();
    drop((staging, ctx, d3d, item, pool, session));

    if !save {
        let _ = std::fs::remove_file(&cfg.out_path);
        if let Some(tp) = cfg.thumb_path.as_deref() {
            let _ = std::fs::remove_file(tp);
        }
        return Ok(None);
    }

    finalized?;
    if last_t.is_none() {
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

struct Mp4 {
    writer: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    interval: i64,
    nv12: Vec<u8>,
    last_t: Option<i64>,
}

fn mf<T>(r: windows::core::Result<T>) -> Result<T, String> {
    r.map_err(|e| format!("Media Foundation encoder error ({})", e.message()))
}

impl Mp4 {
    unsafe fn new(
        path: &Path,
        w: u32,
        h: u32,
        fps: u32,
        audio: Option<(u32, u16)>,
    ) -> Result<Self, String> {
        mf(MFStartup(MF_VERSION, MFSTARTUP_FULL))?;
        let mut attrs = None;
        mf(MFCreateAttributes(&mut attrs, 2))?;
        let attrs = attrs.ok_or_else(|| "MF attributes missing".to_string())?;
        mf(attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1))?;
        mf(attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1))?;
        let wp = HSTRING::from(path.as_os_str());
        let writer = mf(MFCreateSinkWriterFromURL(PCWSTR(wp.as_ptr()), None, &attrs))?;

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
            interval: 10_000_000 / fps as i64,
            nv12: vec![0; (w as usize * h as usize * 3) / 2],
            last_t: None,
        })
    }

    fn write(&mut self, bgra: &[u8], w: usize, h: usize, t: i64) -> Result<(), String> {
        bgra_to_nv12(bgra, w, h, &mut self.nv12);
        unsafe { self.write_nv12_sample(t) }?;
        self.last_t = Some(t);
        Ok(())
    }

    unsafe fn write_nv12_sample(&self, t: i64) -> Result<(), String> {
        let buf = mf(MFCreateMemoryBuffer(self.nv12.len() as u32))?;
        let mut p = std::ptr::null_mut();
        mf(buf.Lock(&mut p, None, None))?;
        std::ptr::copy_nonoverlapping(self.nv12.as_ptr(), p, self.nv12.len());
        let _ = buf.Unlock();
        mf(buf.SetCurrentLength(self.nv12.len() as u32))?;
        let sample = mf(MFCreateSample())?;
        mf(sample.AddBuffer(&buf))?;
        mf(sample.SetSampleTime(t))?;
        mf(sample.SetSampleDuration(self.interval))?;
        mf(self.writer.WriteSample(self.video, &sample))
    }

    unsafe fn write_audio(&self, pcm: &[i16], t: i64, dur: i64) {
        let Some(stream) = self.audio else { return };
        let bytes = std::slice::from_raw_parts(pcm.as_ptr().cast::<u8>(), pcm.len() * 2);
        let Ok(buf) = MFCreateMemoryBuffer(bytes.len() as u32) else {
            return;
        };
        let mut p = std::ptr::null_mut();
        if buf.Lock(&mut p, None, None).is_err() {
            return;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = buf.Unlock();
        let _ = buf.SetCurrentLength(bytes.len() as u32);
        if let Ok(sample) = MFCreateSample() {
            let _ = sample.AddBuffer(&buf);
            let _ = sample.SetSampleTime(t);
            let _ = sample.SetSampleDuration(dur);
            let _ = self.writer.WriteSample(stream, &sample);
        }
    }

    fn finish(&mut self, end: i64) -> Result<(), String> {
        unsafe {
            // Hold the last frame until `end` so a still screen produces a valid clip duration.
            if let Some(last) = self.last_t {
                if end - last > self.interval {
                    let _ = self.write_nv12_sample((end - self.interval).max(last + self.interval));
                }
            }
            mf(self.writer.Finalize())
        }
    }
}

/// Pure-Rust BT.709 limited-range BGRA -> NV12 converter (`w` and `h` must be even).
pub fn bgra_to_nv12(src: &[u8], w: usize, h: usize, dst: &mut [u8]) {
    let (yp, uv) = dst.split_at_mut(w * h);
    let row = w * 4;
    for ((pair, ys), uvr) in src
        .chunks_exact(row * 2)
        .zip(yp.chunks_exact_mut(w * 2))
        .zip(uv.chunks_exact_mut(w))
    {
        let (top, bot) = pair.split_at(row);
        let (y0, y1) = ys.split_at_mut(w);
        let mut x = 0;
        while x < w {
            let t = &top[x * 4..x * 4 + 8];
            let b = &bot[x * 4..x * 4 + 8];
            y0[x] =
                (((47 * t[2] as u32 + 157 * t[1] as u32 + 16 * t[0] as u32 + 128) >> 8) + 16) as u8;
            y0[x + 1] =
                (((47 * t[6] as u32 + 157 * t[5] as u32 + 16 * t[4] as u32 + 128) >> 8) + 16) as u8;
            y1[x] =
                (((47 * b[2] as u32 + 157 * b[1] as u32 + 16 * b[0] as u32 + 128) >> 8) + 16) as u8;
            y1[x + 1] =
                (((47 * b[6] as u32 + 157 * b[5] as u32 + 16 * b[4] as u32 + 128) >> 8) + 16) as u8;

            let sb = (t[0] as i32 + t[4] as i32 + b[0] as i32 + b[4] as i32) / 4;
            let sg = (t[1] as i32 + t[5] as i32 + b[1] as i32 + b[5] as i32) / 4;
            let sr = (t[2] as i32 + t[6] as i32 + b[2] as i32 + b[6] as i32) / 4;
            uvr[x] = (((-26 * sr - 87 * sg + 112 * sb + 128) >> 8) + 128).clamp(0, 255) as u8;
            uvr[x + 1] = (((112 * sr - 102 * sg - 10 * sb + 128) >> 8) + 128).clamp(0, 255) as u8;
            x += 2;
        }
    }
}

// ---------------------------------------------------------------------------
// Optional WASAPI loopback capture for system sound

struct Loopback {
    client: IAudioClient,
    cap: IAudioCaptureClient,
    rate: u32,
    ch_in: u16,
    ch_out: u16,
    float: bool,
    written: u64,
    pcm: Vec<i16>,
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
        if !(float && bits == 32) && bits != 16 {
            return Err(format!("Unsupported loopback format ({bits}-bit)"));
        }
        if rate != 44_100 && rate != 48_000 {
            return Err(format!("Unsupported loopback sample rate ({rate} Hz)"));
        }
        let cap: IAudioCaptureClient = client.GetService().map_err(err)?;
        Ok(Self {
            client,
            cap,
            rate,
            ch_in,
            ch_out: ch_in.min(2),
            float,
            written: 0,
            pcm: Vec::new(),
        })
    }

    unsafe fn pump(&mut self, mp4: &Mp4, now_t: i64) {
        loop {
            let Ok(next) = self.cap.GetNextPacketSize() else {
                return;
            };
            if next == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            if self
                .cap
                .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                .is_err()
            {
                return;
            }
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            self.pcm.clear();
            for f in 0..frames as usize {
                for c in 0..self.ch_out as usize {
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
            self.emit_frames(mp4, frames);
            let _ = self.cap.ReleaseBuffer(frames);
        }
        let expected = (now_t.max(0) as u64 * self.rate as u64) / 10_000_000;
        let slack = self.rate as u64 / 10;
        if expected > self.written + slack {
            let frames = (expected - self.written - self.rate as u64 / 50) as u32;
            self.pcm.clear();
            self.pcm.resize(frames as usize * self.ch_out as usize, 0);
            self.emit_frames(mp4, frames);
        }
    }

    unsafe fn emit_frames(&mut self, mp4: &Mp4, frames: u32) {
        let t = (self.written as i64 * 10_000_000) / self.rate as i64;
        let dur = (frames as i64 * 10_000_000) / self.rate as i64;
        mp4.write_audio(&self.pcm, t, dur);
        self.written += frames as u64;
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
