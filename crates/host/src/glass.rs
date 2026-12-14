//! The live blur behind a glass surface. Each surface that wears a glass
//! material gets one click-through window directly under it. The window
//! holds a single compositor visual painted with the host backdrop, which is
//! the desktop behind the window as the compositor sees it, and clipped to
//! the surface's exact outline. Windows does the sampling and the blur in
//! the compositor: this process captures nothing and draws no frames.
//!
//! Nothing here exists until a glass material is chosen, and all of it is
//! released when the last one is given up.
use super::*;
use windows::{
    core::{implement, w, Interface, Ref},
    Graphics::{IGeometrySource2D, IGeometrySource2D_Impl},
    System::DispatcherQueueController,
    Win32::{
        Graphics::{Direct2D::*, Dwm::*},
        System::{
            LibraryLoader::GetModuleHandleW,
            WinRT::{Composition::ICompositorDesktopInterop, Graphics::Direct2D::*, *},
        },
    },
    UI::Composition::{Desktop::DesktopWindowTarget, *},
};
use windows_numerics::Vector2;

/// DWMWA_USE_HOSTBACKDROPBRUSH. Lets a window's visuals use the host backdrop.
const USE_HOST_BACKDROP: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(17);
const CLASS: windows::core::PCWSTR = w!("Sable.Glass");

/// Hands a Direct2D outline to the compositor.
#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);
impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

struct Plate {
    // Declared in the order they must go: visuals, then target, then window.
    geometry: CompositionPathGeometry,
    clip: CompositionGeometricClip,
    visual: SpriteVisual,
    _target: DesktopWindowTarget,
    win: Window,
    outline: Option<Outline>,
    bounds: RECT,
    scale: f32,
    opacity: f32,
    shown: bool,
}
pub struct Glass {
    /// One plate for each glass surface, by the surface's window. Every
    /// display's Dock and Notch has a window of its own, and all of them
    /// share this one compositor and this one brush.
    plates: Vec<(isize, Plate)>,
    brush: CompositionBackdropBrush,
    compositor: Compositor,
    _queue: DispatcherQueueController,
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Never a target for the pointer, whatever the window styles say.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
thread_local! {
    /// The dispatcher queue a compositor needs. A thread may have only one,
    /// so it is made once and kept: it holds a few kilobytes and no visuals.
    static QUEUE: std::cell::RefCell<Option<DispatcherQueueController>> =
        const { std::cell::RefCell::new(None) };
}
fn queue() -> Result<DispatcherQueueController> {
    QUEUE.with_borrow_mut(|slot| {
        if let Some(q) = slot {
            return Ok(q.clone());
        }
        let q = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?
        };
        *slot = Some(q.clone());
        Ok(q)
    })
}
impl Glass {
    pub fn new() -> Result<Self> {
        unsafe {
            let h = HINSTANCE(GetModuleHandleW(None)?.0);
            // Registering twice is harmless: the second call fails and the
            // first class is used.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: h,
                lpszClassName: CLASS,
                ..Default::default()
            });
        }
        let queue = queue()?;
        let compositor = Compositor::new()?;
        Ok(Self {
            plates: Vec::new(),
            brush: compositor.CreateHostBackdropBrush()?,
            compositor,
            _queue: queue,
        })
    }
    fn plate(&self) -> Result<Plate> {
        unsafe {
            let win = Window(CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST,
                CLASS,
                w!("Sable Glass"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                None,
            )?);
            // A layered window shows nothing until it is given an opacity.
            SetLayeredWindowAttributes(win.0, COLORREF(0), 255, LWA_ALPHA)?;
            let on = 1i32;
            DwmSetWindowAttribute(win.0, USE_HOST_BACKDROP, (&raw const on).cast(), 4)?;
            // No system frame, shadow or rounded corner of its own.
            let none = DWMWCP_DONOTROUND.0;
            let _ = DwmSetWindowAttribute(
                win.0,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const none).cast(),
                4,
            );
            let target = self
                .compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(win.0, false)?;
            let visual = self.compositor.CreateSpriteVisual()?;
            visual.SetBrush(&self.brush)?;
            let geometry = self.compositor.CreatePathGeometry()?;
            let clip = self.compositor.CreateGeometricClipWithGeometry(&geometry)?;
            visual.SetClip(&clip)?;
            target.SetRoot(&visual)?;
            Ok(Plate {
                geometry,
                clip,
                visual,
                _target: target,
                win,
                outline: None,
                bounds: RECT::default(),
                scale: 0.,
                opacity: -1.,
                shown: false,
            })
        }
    }
    /// How many surfaces have glass behind them now.
    pub fn count(&self) -> usize {
        self.plates.len()
    }
    /// Take the glass from behind a surface, if it has any.
    pub fn remove(&mut self, chrome: HWND) {
        self.plates.retain(|(win, _)| *win != chrome.0 as isize)
    }
    /// Put glass behind a surface, shaped to `outline` in the surface's own
    /// units, or take it away with `None`. `chrome` is the surface's window,
    /// `bounds` its place on screen and `scale` its pixels per unit.
    pub fn set(
        &mut self,
        renderer: &Renderer,
        (chrome, bounds, scale): (HWND, RECT, f32),
        outline: Option<&Outline>,
        opacity: f32,
    ) -> Result<()> {
        let Some(outline) = outline else {
            self.remove(chrome);
            return Ok(());
        };
        let key = chrome.0 as isize;
        let at = match self.plates.iter().position(|(win, _)| *win == key) {
            Some(at) => at,
            None => {
                let plate = self.plate()?;
                self.plates.push((key, plate));
                self.plates.len() - 1
            }
        };
        let p = &mut self.plates[at].1;
        unsafe {
            if p.outline.as_ref() != Some(outline) {
                let geometry = renderer
                    .geometry(outline, true)
                    .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
                let source: IGeometrySource2D = Source(geometry).into();
                p.geometry.SetPath(&CompositionPath::Create(&source)?)?;
                p.outline = Some(outline.clone())
            }
            if p.scale != scale {
                p.clip.SetScale(Vector2 { X: scale, Y: scale })?;
                p.scale = scale
            }
            let opacity = opacity.clamp(0., 1.);
            if p.opacity != opacity {
                p.visual.SetOpacity(opacity)?;
                p.opacity = opacity
            }
            let moved = p.bounds != bounds;
            if moved {
                p.visual.SetSize(Vector2 {
                    X: (bounds.right - bounds.left) as f32,
                    Y: (bounds.bottom - bounds.top) as f32,
                })?;
                p.bounds = bounds
            }
            let show = opacity > 0. && IsWindowVisible(chrome).as_bool();
            if moved || show != p.shown {
                // Directly under its surface in the window order.
                SetWindowPos(
                    p.win.0,
                    Some(chrome),
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    SWP_NOACTIVATE | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
                )?;
                p.shown = show
            }
        }
        Ok(())
    }
}
