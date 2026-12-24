//! The GPU, borrowed only while a capture is open. One Direct3D 11 device
//! serves Windows.Graphics.Capture (which returns the desktop before the
//! display's colour transform, so Night light and colour profiles never tint
//! a screenshot), the overlay's swap chain and Direct2D. A resident device
//! costs tens of megabytes, so it is made when a capture starts and released
//! the moment the overlay closes: nothing keeps it warm.

use super::frame::{bounds, opaque, Monitor, Rect};
use super::Image;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::core::{Error, IUnknown_Vtbl, Interface, Result};
use windows::Foundation::{IClosable, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

/// Devices alive now, and the references the last one still had after its
/// release (zero when it was really destroyed).
static LIVE: AtomicU32 = AtomicU32::new(0);
static LEFT: AtomicU32 = AtomicU32::new(u32::MAX);
pub fn live() -> u32 {
    LIVE.load(Ordering::Relaxed)
}
pub fn last_release() -> Option<u32> {
    Some(LEFT.load(Ordering::Relaxed)).filter(|n| *n != u32::MAX)
}

pub struct Gpu {
    d3d: ID3D11Device,
    ctx: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    dc: Option<ID2D1DeviceContext>,
    factory: IDXGIFactory2,
    pub warp: bool,
}
impl Gpu {
    /// A device for capture alone, or with `d2d` for drawing as well.
    pub fn new(d2d: Option<&ID2D1Factory1>) -> Result<Gpu> {
        unsafe {
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let make = |kind| {
                let (mut d3d, mut ctx) = (None, None);
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    Some(&mut ctx),
                )
                .map(|_| (d3d, ctx))
            };
            // WARP keeps capture working on a machine without a usable GPU.
            let (pair, warp) = match make(D3D_DRIVER_TYPE_HARDWARE) {
                Ok(p) => (p, false),
                Err(_) => (make(D3D_DRIVER_TYPE_WARP)?, true),
            };
            let (Some(d3d), Some(ctx)) = pair else {
                return Err(Error::from_hresult(E_FAIL));
            };
            let dxgi: IDXGIDevice = d3d.cast()?;
            // One queued frame: the overlay follows the pointer closely.
            if let Ok(d1) = dxgi.cast::<IDXGIDevice1>() {
                let _ = d1.SetMaximumFrameLatency(1);
            }
            let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
            let dc = match d2d {
                Some(f) => Some(
                    f.CreateDevice(&dxgi)?
                        .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?,
                ),
                None => None,
            };
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            LIVE.fetch_add(1, Ordering::Relaxed);
            Ok(Gpu {
                d3d,
                ctx,
                winrt,
                dc,
                factory,
                warp,
            })
        }
    }

    /// Lets the device go, now. Everything made from it must already be
    /// dropped. Returns the references it still had: zero is a device that
    /// no longer exists.
    pub fn release(self) -> u32 {
        let Gpu {
            d3d,
            ctx,
            winrt,
            dc,
            factory,
            ..
        } = self;
        unsafe {
            if let Some(dc) = &dc {
                dc.SetTarget(None);
            }
            drop(dc);
            if let Ok(c) = winrt.cast::<IClosable>() {
                let _ = c.Close();
            }
            drop(winrt);
            drop(factory);
            // Deferred destruction otherwise keeps freed resources until
            // the next flush.
            ctx.ClearState();
            ctx.Flush();
            drop(ctx);
            let raw = d3d.into_raw();
            let vtbl = *(raw as *mut *const IUnknown_Vtbl);
            let left = ((*vtbl).Release)(raw);
            LIVE.fetch_sub(1, Ordering::Relaxed);
            LEFT.store(left, Ordering::Relaxed);
            left
        }
    }

    pub fn dc(&self) -> Option<&ID2D1DeviceContext> {
        self.dc.as_ref()
    }

    /// A flip-model swap chain over the whole window, bound as the drawing
    /// target.
    pub fn surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<IDXGISwapChain1> {
        let dc = self
            .dc
            .as_ref()
            .ok_or_else(|| Error::from_hresult(E_FAIL))?;
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_NONE,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let swap = self
                .factory
                .CreateSwapChainForHwnd(&self.d3d, hwnd, &desc, None, None)?;
            let _ = self
                .factory
                .MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            let back: IDXGISurface = swap.GetBuffer(0)?;
            let target = dc.CreateBitmapFromDxgiSurface(
                &back,
                Some(&props(
                    D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                )),
            )?;
            dc.SetTarget(&target);
            dc.SetDpi(96.0, 96.0);
            Ok(swap)
        }
    }

    /// A see-through picture for the desktop's compositor, with what moves
    /// it. It is the drawing target until the target is taken away.
    pub fn sheet(&self, w: u32, h: u32) -> Result<(IDXGISwapChain1, IDCompositionDevice)> {
        let dc = self
            .dc
            .as_ref()
            .ok_or_else(|| Error::from_hresult(E_FAIL))?;
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = self
                .factory
                .CreateSwapChainForComposition(&self.d3d, &desc, None)?;
            let back: IDXGISurface = swap.GetBuffer(0)?;
            let mut own = props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
            own.pixelFormat.alphaMode = D2D1_ALPHA_MODE_PREMULTIPLIED;
            dc.SetTarget(&dc.CreateBitmapFromDxgiSurface(&back, Some(&own))?);
            dc.SetDpi(96.0, 96.0);
            let mover = DCompositionCreateDevice(&self.d3d.cast::<IDXGIDevice>()?)?;
            Ok((swap, mover))
        }
    }

    /// The captured texture as a bitmap, drawn as it is with no copy.
    pub fn bitmap(&self, grab: &Grab) -> Result<ID2D1Bitmap> {
        let dc = self
            .dc
            .as_ref()
            .ok_or_else(|| Error::from_hresult(E_FAIL))?;
        unsafe {
            dc.CreateBitmapFromDxgiSurface(
                &grab.tex.cast::<IDXGISurface>()?,
                Some(&props(D2D1_BITMAP_OPTIONS_NONE)),
            )?
            .cast()
        }
    }

    /// CPU pixels uploaded as a bitmap: the BitBlt fallback's frame.
    pub fn upload(&self, w: u32, h: u32, pixels: &[u8]) -> Result<ID2D1Bitmap> {
        let dc = self
            .dc
            .as_ref()
            .ok_or_else(|| Error::from_hresult(E_FAIL))?;
        if pixels.len() < w as usize * h as usize * 4 {
            return Err(Error::from_hresult(E_FAIL));
        }
        unsafe {
            dc.CreateBitmap(
                D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                Some(pixels.as_ptr() as _),
                w * 4,
                &props(D2D1_BITMAP_OPTIONS_NONE),
            )?
            .cast()
        }
    }

    /// Captures every monitor in the list and composes them into one texture
    /// laid out like the desktop they make.
    pub fn grab(&self, mons: &[Monitor]) -> Result<Grab> {
        let rect = bounds(mons);
        if mons.is_empty() || !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err(Error::from_hresult(E_FAIL));
        }
        unsafe {
            let interop =
                windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let (tx, rx) = std::sync::mpsc::channel::<(usize, Direct3D11CaptureFrame)>();
            let mut running = Vec::new();
            let started = (|| -> Result<()> {
                for (i, m) in mons.iter().enumerate() {
                    let item: GraphicsCaptureItem =
                        interop.CreateForMonitor(HMONITOR(m.hmon as *mut _))?;
                    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                        &self.winrt,
                        DirectXPixelFormat::B8G8R8A8UIntNormalized,
                        1,
                        item.Size()?,
                    )?;
                    let tx = tx.clone();
                    pool.FrameArrived(&TypedEventHandler::new(
                        move |p: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
                            if let Some(p) = p.as_ref() {
                                if let Ok(f) = p.TryGetNextFrame() {
                                    let _ = tx.send((i, f));
                                }
                            }
                            Ok(())
                        },
                    ))?;
                    let session = pool.CreateCaptureSession(&item)?;
                    // No yellow frame around the screen, no pointer in it.
                    let _ = session.SetIsBorderRequired(false);
                    let _ = session.SetIsCursorCaptureEnabled(false);
                    running.push((pool, session));
                    running[i].1.StartCapture()?;
                }
                Ok(())
            })();
            drop(tx);
            let composed = started.and_then(|_| {
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: rect.w() as u32,
                    Height: rect.h() as u32,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                };
                let mut tex = None;
                self.d3d.CreateTexture2D(&desc, None, Some(&mut tex))?;
                let tex = tex.ok_or_else(|| Error::from_hresult(E_FAIL))?;
                let mut got = vec![false; mons.len()];
                let deadline = Instant::now() + Duration::from_millis(800);
                while got.iter().any(|g| !g) {
                    let left = deadline.saturating_duration_since(Instant::now());
                    let Ok((i, f)) = rx.recv_timeout(left) else {
                        break;
                    };
                    if !got[i] {
                        let src: ID3D11Texture2D = f
                            .Surface()?
                            .cast::<IDirect3DDxgiInterfaceAccess>()?
                            .GetInterface()?;
                        let mut sd = D3D11_TEXTURE2D_DESC::default();
                        src.GetDesc(&mut sd);
                        let m = &mons[i].rect;
                        let part = D3D11_BOX {
                            left: 0,
                            top: 0,
                            front: 0,
                            right: sd.Width.min(m.w() as u32),
                            bottom: sd.Height.min(m.h() as u32),
                            back: 1,
                        };
                        self.ctx.CopySubresourceRegion(
                            &tex,
                            0,
                            (m.l - rect.l) as u32,
                            (m.t - rect.t) as u32,
                            0,
                            &src,
                            0,
                            Some(&part),
                        );
                        got[i] = true;
                    }
                    let _ = f.Close();
                }
                if got.iter().any(|g| !g) {
                    return Err(Error::from_hresult(E_FAIL));
                }
                Ok(tex)
            });
            for (pool, session) in running {
                let _ = session.Close();
                let _ = pool.Close();
            }
            // Frames that arrived after the last one was taken.
            for (_, f) in rx.try_iter() {
                let _ = f.Close();
            }
            Ok(Grab {
                tex: composed?,
                rect,
            })
        }
    }

    /// Reads a screen-space rectangle of a grab back to the CPU. Only what
    /// was selected ever leaves the GPU.
    pub fn read(&self, grab: &Grab, r: Rect) -> Result<Image> {
        let r = r
            .intersect(&grab.rect)
            .ok_or_else(|| Error::from_hresult(E_FAIL))?;
        unsafe {
            let (w, h) = (r.w() as u32, r.h() as u32);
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
            let mut staging = None;
            self.d3d.CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging = staging.ok_or_else(|| Error::from_hresult(E_FAIL))?;
            let (x, y) = ((r.l - grab.rect.l) as u32, (r.t - grab.rect.t) as u32);
            let part = D3D11_BOX {
                left: x,
                top: y,
                front: 0,
                right: x + w,
                bottom: y + h,
                back: 1,
            };
            self.ctx
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, &grab.tex, 0, Some(&part));
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let row = w as usize * 4;
            let mut pixels = vec![0u8; row * h as usize];
            for (y, dst) in pixels.chunks_exact_mut(row).enumerate() {
                dst.copy_from_slice(std::slice::from_raw_parts(
                    (map.pData as *const u8).add(y * map.RowPitch as usize),
                    row,
                ));
            }
            self.ctx.Unmap(&staging, 0);
            opaque(&mut pixels);
            Ok(Image {
                width: w,
                height: h,
                pixels,
            })
        }
    }

    pub fn present(&self, swap: &IDXGISwapChain1) {
        unsafe {
            let _ = swap.Present(1, DXGI_PRESENT(0));
        }
    }
}

fn props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        colorContext: std::mem::ManuallyDrop::new(None),
    }
}

/// The frozen desktop as one GPU texture, and where it sits on screen.
pub struct Grab {
    tex: ID3D11Texture2D,
    pub rect: Rect,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::monitors;

    /// A grab spans every display at desktop coordinates, a read gives back
    /// exactly the rectangle asked for, and the device is gone afterwards.
    #[test]
    fn grab_spans_the_desktop_and_the_device_is_released() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let mons = monitors();
        let gpu = Gpu::new(None).expect("a Direct3D device, hardware or WARP");
        assert!(live() >= 1);
        match gpu.grab(&mons) {
            Ok(grab) => {
                assert_eq!(grab.rect, bounds(&mons));
                let (cx, cy) = mons[0].rect.center();
                let r = Rect {
                    l: cx - 20,
                    t: cy - 10,
                    r: cx + 20,
                    b: cy + 10,
                };
                let img = gpu.read(&grab, r).unwrap();
                assert_eq!((img.width, img.height), (40, 20));
                assert!(img.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
                assert!(gpu
                    .read(
                        &grab,
                        Rect {
                            l: grab.rect.r,
                            t: 0,
                            r: grab.rect.r + 5,
                            b: 5
                        }
                    )
                    .is_err());
                drop(grab)
            }
            // A session with no desktop to capture (a locked or remote
            // console) still has to release what it made.
            Err(e) => eprintln!("capture unavailable here: {e}"),
        }
        assert_eq!(gpu.release(), 0);
        assert_eq!(last_release(), Some(0));
    }
}
