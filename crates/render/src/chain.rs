//! The picture of a window that has a frame of its own: a flip swap chain in
//! DirectComposition, drawn on with the same [`Canvas`] as every surface.
//!
//! The first picture of a process is drawn by the processor (WARP), which
//! needs no driver and is there in a third of the time. While files are
//! scrolled for longer the graphics card takes over behind it: it draws for
//! a third of the work, and its driver takes more memory than all the rest.
//! DirectComposition is made without a device, so that change is one content
//! for another in one commit. It is made ready in steps, each shorter than a
//! refresh, so nothing that moves has to stop for it.
use super::*;
use windows::Win32::{
    Foundation::*,
    Graphics::{Direct3D::*, Direct3D11::*, DirectComposition::*, Dxgi::*},
};

const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};

/// A device to draw with. It may be made on one thread and used on another,
/// never on two at once.
pub struct Card {
    d3d: ID3D11Device,
    pub warp: bool,
}
unsafe impl Send for Card {}
impl Card {
    pub fn new(warp: bool) -> Result<Self> {
        let mut d3d = None;
        unsafe {
            D3D11CreateDevice(
                None,
                if warp {
                    D3D_DRIVER_TYPE_WARP
                } else {
                    D3D_DRIVER_TYPE_HARDWARE
                },
                HMODULE::default(),
                if warp {
                    // Its threads draw while the window goes on.
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT
                } else {
                    // A card has little to do here. Without threads of its
                    // own its driver takes some megabytes less.
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT
                        | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS
                },
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?
        };
        Ok(Self {
            d3d: d3d.ok_or(windows::core::Error::from(E_FAIL))?,
            warp,
        })
    }
}

/// A device with everything drawn on it. All windows of a thread share one.
pub struct Engine {
    d3d: ID3D11Device,
    now: ID3D11DeviceContext,
    dxgi: IDXGIFactory2,
    context: ID2D1DeviceContext,
    target: ID2D1RenderTarget,
    resources: RefCell<Resources>,
    pub warp: bool,
}
impl Engine {
    pub fn new(r: &Renderer, card: Card) -> Result<Self> {
        unsafe {
            let dx: IDXGIDevice1 = card.d3d.cast()?;
            let context = r
                .factory()?
                .CreateDevice(&dx)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Ok(Self {
                now: card.d3d.GetImmediateContext()?,
                dxgi: dx.GetAdapter()?.GetParent()?,
                target: context.cast()?,
                context,
                d3d: card.d3d,
                resources: RefCell::new(Resources {
                    more_bitmaps: 448,
                    ..Default::default()
                }),
                warp: card.warp,
            })
        }
    }
    /// Wait until what was drawn is on its page.
    fn finish(&self) {
        let desc = D3D11_QUERY_DESC {
            Query: D3D11_QUERY_EVENT,
            MiscFlags: 0,
        };
        let mut query = None;
        unsafe {
            if self.d3d.CreateQuery(&desc, Some(&mut query)).is_err() {
                return;
            }
            let Some(query) = query else { return };
            self.now.End(&query);
            let started = std::time::Instant::now();
            let mut done = BOOL(0);
            while self
                .now
                .GetData(&query, Some((&raw mut done).cast()), 4, 0)
                .is_ok()
                && !done.as_bool()
                && started.elapsed() < Duration::from_millis(50)
            {
                std::thread::yield_now()
            }
        }
    }
    /// The device is gone: a driver was changed, or the PC slept.
    pub fn lost(&self) -> bool {
        unsafe { self.d3d.GetDeviceRemovedReason() }.is_err()
    }
    /// Let go of what no picture needs now. Windows are still there.
    pub fn trim(&self) {
        self.resources.borrow_mut().trim();
        unsafe {
            self.context.SetTarget(None);
            self.now.ClearState();
            self.now.Flush();
            if let Ok(dx) = self.d3d.cast::<IDXGIDevice3>() {
                dx.Trim()
            }
        }
    }
}

/// What puts pictures into windows. One for a thread.
pub struct Composer(IDCompositionDevice);
impl Composer {
    pub fn new() -> Result<Self> {
        // Tied to no device, so the maker of a picture can change.
        unsafe { DCompositionCreateDevice(None::<&IDXGIDevice>).map(Self) }
    }
    fn commit(&self) -> Result<()> {
        unsafe { self.0.Commit() }
    }
}

struct Chain {
    swap: IDXGISwapChain2,
    page: Option<ID2D1Image>,
    /// The sheets of this window, while they stay the same. See `ground`.
    ground: ground::Ground,
    size: (u32, u32),
    /// Signalled when the next picture may be drawn.
    ready: HANDLE,
}
impl Drop for Chain {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.ready);
        }
    }
}
const FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
impl Chain {
    fn new(e: &Engine, size: (u32, u32)) -> Result<Self> {
        unsafe {
            let swap: IDXGISwapChain2 = e
                .dxgi
                .CreateSwapChainForComposition(
                    &e.d3d,
                    &DXGI_SWAP_CHAIN_DESC1 {
                        Width: size.0,
                        Height: size.1,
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
                        Flags: FLAGS.0 as u32,
                        ..Default::default()
                    },
                    None,
                )?
                .cast()?;
            swap.SetMaximumFrameLatency(1)?;
            Ok(Self {
                ready: swap.GetFrameLatencyWaitableObject(),
                swap,
                page: None,
                ground: Default::default(),
                size,
            })
        }
    }
    fn resize(&mut self, e: &Engine, size: (u32, u32)) -> Result<()> {
        if self.size == size {
            return Ok(());
        }
        self.forget();
        unsafe {
            e.context.SetTarget(None);
            self.swap
                .ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, FLAGS)?
        }
        self.size = size;
        Ok(())
    }
    /// Its pages are of another size or scale from now on.
    fn forget(&mut self) {
        self.page = None;
        self.ground = Default::default()
    }
    fn paint(
        &mut self,
        r: &Renderer,
        e: &Engine,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        unsafe {
            if self.page.is_none() {
                // The first of them is always the one to draw on.
                let surface: IDXGISurface = self.swap.GetBuffer(0)?;
                self.ground = ground::Ground::on_card(e.now.clone(), surface.cast()?);
                let page = e.context.CreateBitmapFromDxgiSurface(
                    &surface,
                    Some(&D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: FORMAT,
                        dpiX: 96. * scale,
                        dpiY: 96. * scale,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                        ..Default::default()
                    }),
                )?;
                self.page = Some(page.cast()?)
            }
            e.context.SetTarget(self.page.as_ref());
            e.context.SetDpi(96. * scale, 96. * scale);
            // What else a picture is drawn with is shared by all windows.
            let mut swap =
                || std::mem::swap(&mut e.resources.borrow_mut().ground, &mut self.ground);
            swap();
            let drawn = r.paint(&e.target, scale, &e.resources, true, draw);
            swap();
            e.context.SetTarget(None);
            drawn
        }
    }
    fn present(&self, wait: bool) -> Result<()> {
        unsafe { self.swap.Present(u32::from(wait), DXGI_PRESENT(0)).ok() }
    }
}

/// A window's pages on the device that is to take over, while those of the
/// other are still shown.
pub struct Next {
    chain: Chain,
    /// What is on the page is the window as it is.
    whole: bool,
}
impl Next {
    /// Draw on it where nobody sees it. The first time that a device draws
    /// something of a kind takes long, so that is not left for the moment of
    /// the change. `whole` says that this is the whole window.
    pub fn rehearse(
        &mut self,
        (r, e): (&Renderer, &Engine),
        s: &Screen,
        whole: bool,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        self.chain.resize(e, s.chain.size)?;
        self.whole = false;
        self.chain.paint(r, e, s.scale, draw)?;
        self.whole = whole;
        Ok(())
    }
    /// The window looks different by now.
    pub fn is_old(&mut self) {
        self.whole = false
    }
    pub fn is_whole(&self, s: &Screen) -> bool {
        self.whole && self.chain.size == s.chain.size
    }
}
/// Pages that were in sight a moment ago. They stay until the compositor
/// shows the others.
pub struct Gone {
    _chain: Chain,
}
/// The picture in one window.
pub struct Screen {
    chain: Chain,
    scale: f32,
    root: IDCompositionVisual,
    _target: IDCompositionTarget,
}
impl Screen {
    pub fn new(c: &Composer, e: &Engine, hwnd: HWND, size: (u32, u32), scale: f32) -> Result<Self> {
        unsafe {
            let target = c.0.CreateTargetForHwnd(hwnd, true)?;
            let root = c.0.CreateVisual()?;
            target.SetRoot(&root)?;
            Ok(Self {
                chain: Chain::new(e, size)?,
                scale,
                root,
                _target: target,
            })
        }
    }
    pub fn size(&self) -> (u32, u32) {
        self.chain.size
    }
    /// Go on with another device after this one was lost. The window is empty
    /// until it is drawn again.
    pub fn renew(
        &mut self,
        (e, c): (&Engine, &Composer),
        size: (u32, u32),
        scale: f32,
    ) -> Result<()> {
        // The pages of a card that is gone go first.
        self.chain.forget();
        self.chain = Chain::new(e, size)?;
        self.scale = scale;
        unsafe { self.root.SetContent(&self.chain.swap)? };
        c.commit()
    }
    /// Let go of the sheets that are kept between two pictures. They are
    /// drawn again in the next.
    pub fn trim(&mut self) {
        self.chain.ground.drop_picture()
    }
    /// Signalled when the next picture may be drawn.
    pub fn ready(&self) -> HANDLE {
        self.chain.ready
    }
    /// Draw the whole window and show it with the next refresh.
    pub fn frame(
        &mut self,
        (r, e, c): (&Renderer, &Engine, &Composer),
        size: (u32, u32),
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        if self.scale != scale {
            self.chain.forget();
            self.scale = scale
        }
        self.chain.resize(e, size)?;
        self.chain.paint(r, e, scale, draw)?;
        // With the next refresh, and never two in one. Whoever waits for
        // `ready` first is not held up here.
        self.chain.present(true)?;
        unsafe { self.root.SetContent(&self.chain.swap)? };
        c.commit()
    }
    /// Pages on another device for this window.
    pub fn next(&self, e: &Engine) -> Result<Next> {
        Ok(Next {
            chain: Chain::new(e, self.chain.size)?,
            whole: false,
        })
    }
    /// Give windows to another device, all with one refresh. Each has the
    /// whole window on its next page, which is finished before it takes the
    /// old one's place, so both show the same.
    pub fn change<'a>(
        all: impl IntoIterator<Item = (&'a mut Screen, Next)>,
        (e, c): (&Engine, &Composer),
    ) -> Result<Vec<Gone>> {
        let all: Vec<_> = all.into_iter().collect();
        for (_, next) in &all {
            next.chain.present(false)?
        }
        e.finish();
        let mut gone = vec![];
        for (s, next) in all {
            unsafe { s.root.SetContent(&next.chain.swap)? };
            gone.push(Gone {
                _chain: std::mem::replace(&mut s.chain, next.chain),
            })
        }
        c.commit()?;
        Ok(gone)
    }
    /// The picture as it was last shown, for tests and reviews.
    pub fn picture(&self, e: &Engine) -> Result<Image> {
        unsafe {
            // What was presented last is the one before the page to draw on.
            let from: ID3D11Texture2D = self.chain.swap.GetBuffer(1)?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            from.GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut copy = None;
            e.d3d.CreateTexture2D(&desc, None, Some(&mut copy))?;
            let copy = copy.ok_or(windows::core::Error::from(E_FAIL))?;
            e.now.CopyResource(&copy, &from);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            e.now.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let mut pixels = Vec::with_capacity((desc.Width * desc.Height * 4) as usize);
            for y in 0..desc.Height as usize {
                let row = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(row, desc.Width as usize * 4))
            }
            e.now.Unmap(&copy, 0);
            Ok(Image {
                width: desc.Width,
                height: desc.Height,
                pixels,
            })
        }
    }
}
