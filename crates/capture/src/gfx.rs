//! What the capture tools are drawn with. The shell's own renderer does the
//! drawing, so a tool here is the same glass, page or sheet as everywhere
//! else. What a `Gfx` adds to it lives as long as the overlay that made it,
//! so nothing of a capture is resident between captures.

use super::frame::Rect;
use platform_win::contrast::ContrastTheme;
use render::{InterfaceStyle, Look, Manner, Palette, Preferences, Renderer, Resources, World};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_numerics::Matrix3x2;

/// How the shell is dressed: the sheet its tools stand on, how their marks
/// move, and the colour of what is live.
#[derive(Clone, Copy, Debug)]
pub struct Dress {
    pub skin: Palette,
    pub how: Manner,
    pub hue: u32,
}
impl Default for Dress {
    fn default() -> Self {
        let prefs = Preferences {
            interface_style: InterfaceStyle::Sable,
            ..Default::default()
        };
        let hue = prefs.accent.ramp().live;
        let skin = Palette::for_preferences(Look::default(), false, &prefs, hue);
        Self {
            skin,
            how: Manner::new(&skin, &prefs, false),
            hue,
        }
    }
}
impl Dress {
    pub(crate) fn world(&self) -> World {
        self.how.world
    }
}

thread_local! {
    static THEME: Cell<Option<ContrastTheme>> = const { Cell::new(None) };
    static WORN: Cell<Option<Dress>> = const { Cell::new(None) };
    /// Draws the stills. A running shell hands its own renderer over.
    static ALONE: OnceCell<Rc<Renderer>> = const { OnceCell::new() };
}
/// Draw in the colours of a Windows contrast theme from here on, or in the
/// shell's own again. For the thread that draws.
pub fn set_theme(theme: Option<ContrastTheme>) {
    THEME.set(theme)
}
pub fn theme() -> Option<ContrastTheme> {
    THEME.get()
}
/// Set by the shell whenever its look changes: what the next overlay and
/// recording frame are drawn in, and every pin from now on.
pub fn wear(dress: Dress) {
    let looks = |d: Dress| (d.how.world, d.skin.contrast);
    let changed = WORN.replace(Some(dress)).map(looks) != Some(looks(dress));
    if changed {
        super::pin::restyle()
    }
}
pub fn worn() -> Dress {
    WORN.get().unwrap_or_default()
}
#[cfg(test)]
pub(crate) fn unwear() {
    WORN.set(None)
}

/// A stretch of the desktop as glass shows it, and where it is.
pub(crate) struct Frost {
    pub of: Rect,
    pub from: Rect,
    pub bitmap: ID2D1Bitmap,
}
pub struct Gfx {
    pub d2d: ID2D1Factory1,
    pub(crate) r: Rc<Renderer>,
    pub(crate) res: RefCell<Resources>,
    pub(crate) frost: RefCell<Vec<Frost>>,
}
impl Gfx {
    pub fn new(r: Rc<Renderer>) -> Result<Gfx> {
        Ok(Gfx {
            d2d: r.factory()?,
            r,
            res: Default::default(),
            frost: Default::default(),
        })
    }
    /// With a renderer of its own, for a picture made without a shell.
    pub fn alone() -> Result<Gfx> {
        let r = ALONE.with(|kept| {
            if let Some(r) = kept.get() {
                return Ok(r.clone());
            }
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            Renderer::new().map(|r| kept.get_or_init(|| Rc::new(r)).clone())
        })?;
        r.set_theme(theme());
        Gfx::new(r)
    }

    /// A CPU render target for a memory DC: what draws a still.
    pub fn software(&self) -> Result<ID2D1DCRenderTarget> {
        unsafe {
            self.d2d
                .CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                })
        }
    }
}

pub fn rectf(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}
pub fn identity() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: 0.0,
    }
}

/// `src` of a picture, blurred, at a quarter of its size. Halving four times
/// and doubling twice is a wide soft blur for a few small copies, and it
/// needs no effect graph, so it is the same on the GPU and on the CPU.
pub(crate) fn blurred(
    rt: &ID2D1RenderTarget,
    picture: &ID2D1Bitmap,
    src: D2D_RECT_F,
) -> Option<ID2D1Bitmap> {
    let (w, h) = (src.right - src.left, src.bottom - src.top);
    let mut last: Option<ID2D1Bitmap> = None;
    for part in [2.0, 4.0, 8.0, 16.0, 8.0, 4.0] {
        let size = D2D_SIZE_U {
            width: ((w / part).ceil() as u32).max(1),
            height: ((h / part).ceil() as u32).max(1),
        };
        let (sw, sh) = (size.width as f32, size.height as f32);
        let whole = D2D_SIZE_F {
            width: sw,
            height: sh,
        };
        let own = last.is_none().then_some(src);
        unsafe {
            let small = rt
                .CreateCompatibleRenderTarget(
                    Some(&whole),
                    Some(&size),
                    None,
                    D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
                )
                .ok()?;
            small.BeginDraw();
            small.DrawBitmap(
                last.as_ref().unwrap_or(picture),
                Some(&rectf(0.0, 0.0, sw, sh)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                own.as_ref().map(|r| r as *const _),
            );
            small.EndDraw(None, None).ok()?;
            last = small.GetBitmap().ok()
        }
    }
    last
}
