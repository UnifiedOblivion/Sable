//! Direct2D and DirectWrite for the capture overlay: two factories, a few
//! text formats and the shell's colours. One `Gfx` lives exactly as long as
//! the overlay that made it, so nothing of it is resident between captures.

use platform_win::contrast::ContrastTheme;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::core::{w, Result, BOOL};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::{Matrix3x2, Vector2};

/// Obsidian Press: the neutral ladder, pearl for controls, and violet only
/// for what is live (the window being targeted, the region being drawn).
pub const INK: u32 = 0x09090b;
pub const MENU: u32 = 0x101010;
pub const RAISED: u32 = 0x25252a;
pub const TEXT: u32 = 0xf4f4f6;
pub const DIM: u32 = 0xa6a6ae;
pub const PEARL: u32 = 0xf0f0f3;
pub const VIOLET: u32 = 0x8b7af0;
pub const VIOLET_2: u32 = 0xb4a7ff;
pub const VIOLET_PALE: u32 = 0xddd6ff;

struct CachedLayout {
    text: String,
    size: u32,
    weight: i32,
    mono: bool,
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
}

pub struct Gfx {
    pub d2d: ID2D1Factory1,
    dw: IDWriteFactory,
    geist: bool,
    /// Square points as wide as the line they stand on, for Dither.
    pub points: ID2D1StrokeStyle1,
    formats: RefCell<HashMap<(u32, i32, bool), IDWriteTextFormat>>,
    layouts: RefCell<HashMap<u64, CachedLayout>>,
}
impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // Geist when the machine has it, as the rest of the shell does.
            let mut fonts = None;
            let mut found = BOOL(0);
            if dw.GetSystemFontCollection(&mut fonts, false).is_ok() {
                if let Some(f) = fonts {
                    let _ = f.FindFamilyName(w!("Geist"), &mut 0, &mut found);
                }
            }
            let points = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    miterLimit: 1.0,
                    ..Default::default()
                },
                Some(&[1.0, 1.0]),
            )?;
            Ok(Gfx {
                points,
                d2d,
                dw,
                geist: found.as_bool(),
                formats: Default::default(),
                layouts: Default::default(),
            })
        }
    }

    /// A one-line text format; `size` is in pixels.
    pub fn text(&self, size: f32, weight: i32) -> Option<IDWriteTextFormat> {
        self.format(size, weight, false)
    }
    /// `mono` is the shell's figure face, for sizes and other numbers that
    /// should not shift as they change.
    fn format(&self, size: f32, weight: i32, mono: bool) -> Option<IDWriteTextFormat> {
        let key = (size.to_bits(), weight, mono);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        unsafe {
            let family = if mono {
                w!("Cascadia Mono")
            } else if self.geist {
                w!("Geist")
            } else {
                w!("Segoe UI Variable Text")
            };
            let f = self
                .dw
                .CreateTextFormat(
                    family,
                    None,
                    DWRITE_FONT_WEIGHT(weight),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )
                .ok()?;
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            self.formats.borrow_mut().insert(key, f.clone());
            Some(f)
        }
    }

    /// Lays out one line; the layout with its width and height in pixels.
    pub fn layout(&self, s: &str, size: f32, weight: i32) -> Option<(IDWriteTextLayout, f32, f32)> {
        self.laid(s, size, weight, false)
    }
    /// The same in the figure face.
    pub fn layout_mono(
        &self,
        s: &str,
        size: f32,
        weight: i32,
    ) -> Option<(IDWriteTextLayout, f32, f32)> {
        self.laid(s, size, weight, true)
    }
    fn laid(
        &self,
        s: &str,
        size: f32,
        weight: i32,
        mono: bool,
    ) -> Option<(IDWriteTextLayout, f32, f32)> {
        let size_bits = size.to_bits();
        let mut key = [size_bits, weight as u32, mono as u32]
            .into_iter()
            .fold(0xcbf29ce484222325u64, |acc, v| {
                (acc ^ v as u64).wrapping_mul(0x100000001b3)
            });
        for b in s.bytes() {
            key = (key ^ b as u64).wrapping_mul(0x100000001b3);
        }
        if let Some(hit) = self.layouts.borrow().get(&key) {
            if hit.size == size_bits && hit.weight == weight && hit.mono == mono && hit.text == s {
                return Some((hit.layout.clone(), hit.w, hit.h));
            }
        }
        let fmt = self.format(size, weight, mono)?;
        let (l, w, h) = unsafe {
            let mut stack = [0u16; 128];
            let mut len = 0;
            let mut heap = Vec::new();
            for u in s.encode_utf16() {
                if !heap.is_empty() {
                    heap.push(u);
                } else if len == stack.len() {
                    heap.reserve(s.len());
                    heap.extend_from_slice(&stack);
                    heap.push(u);
                } else {
                    stack[len] = u;
                    len += 1;
                }
            }
            let wide = if heap.is_empty() {
                &stack[..len]
            } else {
                &heap
            };
            let l = self.dw.CreateTextLayout(wide, &fmt, 4096.0, 512.0).ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m).ok()?;
            (l, m.width, m.height)
        };
        let mut cache = self.layouts.borrow_mut();
        if cache.len() >= 128 {
            cache.clear();
        }
        cache.insert(
            key,
            CachedLayout {
                text: s.to_owned(),
                size: size_bits,
                weight,
                mono,
                layout: l.clone(),
                w,
                h,
            },
        );
        Some((l, w, h))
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

thread_local! {
    static THEME: Cell<Option<ContrastTheme>> = const { Cell::new(None) };
}
/// Draw in the colours of a Windows contrast theme from here on, or in the
/// overlay's own again. For the thread that draws.
pub fn set_theme(theme: Option<ContrastTheme>) {
    THEME.set(theme)
}
pub fn theme() -> Option<ContrastTheme> {
    THEME.get()
}
/// A colour as it is drawn. Every one passes through here.
pub fn hex(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let rgb = THEME.get().map_or(rgb, |t| t.on_dark(rgb));
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a,
    }
}
/// `a` moved toward `b` by `t`, channel by channel.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let (x, y) = ((a >> shift & 0xff) as f32, (b >> shift & 0xff) as f32);
        out | ((x + (y - x) * t).round() as u32) << shift
    })
}
/// A brush that runs from one point to another through `stops`, each a
/// place from 0 to 1, a colour and its alpha.
pub fn gradient(
    rt: &ID2D1RenderTarget,
    from: Vector2,
    to: Vector2,
    stops: &[(f32, u32, f32)],
) -> Option<ID2D1LinearGradientBrush> {
    let mut run = [D2D1_GRADIENT_STOP::default(); 8];
    for (slot, (position, rgb, a)) in run.iter_mut().zip(stops) {
        *slot = D2D1_GRADIENT_STOP {
            position: *position,
            color: hex(*rgb, *a),
        }
    }
    unsafe {
        let stops = rt
            .CreateGradientStopCollection(
                &run[..stops.len().min(8)],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
            .ok()?;
        rt.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: from,
                endPoint: to,
            },
            None,
            &stops,
        )
        .ok()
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
pub fn rrect(l: f32, t: f32, r: f32, b: f32, rad: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rectf(l, t, r, b),
        radiusX: rad,
        radiusY: rad,
    }
}
pub fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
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

/// A soft drop shadow under a rounded rectangle, as stacked translucent
/// rounded rectangles: cheaper than a blur effect and close at these sizes.
pub fn soft_shadow(
    rt: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    r: D2D_RECT_F,
    radius: f32,
    spread: f32,
    dy: f32,
    alpha: f32,
) {
    // A contrast theme has no shade. Its edges are drawn in full instead.
    let steps = if theme().is_some() { 0 } else { 10 };
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let grow = spread * (1.0 - t);
        let a = alpha * (t * t) / steps as f32 * 2.2;
        unsafe {
            b.SetColor(&hex(0, a));
            rt.FillRoundedRectangle(
                &rrect(
                    r.left - grow,
                    r.top - grow + dy,
                    r.right + grow,
                    r.bottom + grow + dy,
                    radius + grow,
                ),
                b,
            );
        }
    }
}
