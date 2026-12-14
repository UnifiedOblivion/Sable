use super::*;
use windows::{
    core::Interface,
    Win32::{
        Foundation::*,
        Graphics::{Direct3D::*, Direct3D11::*, DirectComposition::*, Dxgi::*},
    },
};
pub struct Gpu {
    device: ID3D11Device,
    factory: IDXGIFactory2,
    pub warp: bool,
}
pub struct Surface {
    comp: IDCompositionDevice,
    rt: ID2D1RenderTarget,
    swap: IDXGISwapChain1,
    _target: IDCompositionTarget,
    _root: IDCompositionVisual,
    resources: std::cell::RefCell<Resources>,
}
impl Gpu {
    pub fn new() -> Result<Self> {
        Self::create(false).or_else(|_| Self::create(true))
    }
    fn create(warp: bool) -> Result<Self> {
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                None,
                if warp {
                    D3D_DRIVER_TYPE_WARP
                } else {
                    D3D_DRIVER_TYPE_HARDWARE
                },
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device = device.unwrap();
            let dx: IDXGIDevice = device.cast()?;
            let factory = dx.GetAdapter()?.GetParent()?;
            Ok(Self {
                device,
                factory,
                warp,
            })
        }
    }
    pub fn retire_surfaces(&self) {
        unsafe {
            if let Ok(ctx) = self.device.GetImmediateContext() {
                ctx.ClearState();
                ctx.Flush()
            }
            if let Ok(dx) = self.device.cast::<IDXGIDevice3>() {
                dx.Trim()
            }
        }
    }
    pub fn attach(&self, r: &Renderer, hwnd: HWND, b: RECT, scale: f32) -> Result<Surface> {
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: (b.right - b.left) as u32,
                Height: (b.bottom - b.top) as u32,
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
                .CreateSwapChainForComposition(&self.device, &desc, None)?;
            let surf: IDXGISurface = swap.GetBuffer(0)?;
            let rt = r
                .factory
                .CreateDxgiSurfaceRenderTarget(&surf, &props(scale))?;
            let dx: IDXGIDevice = self.device.cast()?;
            let comp: IDCompositionDevice = DCompositionCreateDevice(&dx)?;
            let target = comp.CreateTargetForHwnd(hwnd, true)?;
            let root = comp.CreateVisual()?;
            root.SetContent(&swap)?;
            target.SetRoot(&root)?;
            Ok(Surface {
                comp,
                rt,
                swap,
                _target: target,
                _root: root,
                resources: Default::default(),
            })
        }
    }
    pub fn frame(
        &self,
        r: &Renderer,
        s: &Surface,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        unsafe {
            r.paint(&s.rt, scale, &s.resources, true, draw)?;
            s.swap.Present(0, DXGI_PRESENT(0)).ok()?;
            s.comp.Commit()
        }
    }
}
