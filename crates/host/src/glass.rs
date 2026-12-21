//! The live blur behind a glass surface. Each surface that wears a glass
//! material gets one click-through window directly under it. The window
//! holds a single compositor visual painted with the host backdrop, which is
//! the desktop behind the window as the compositor sees it, and clipped to
//! the surface's exact outline. Windows does the sampling and the blur in
//! the compositor: this process captures nothing and draws no frames.
//!
//! Nothing here exists until a glass material is chosen, and all of it is
//! released when the last one is given up.
//!
//! The backdrop passes through two compositor effects on its way to a
//! plate: a saturation, which gives the glass its vibrancy, and a blur
//! added to the compositor's own, which is the frost. Both are properties
//! of the plate's brush, so a slider moves them without rebuilding
//! anything. Where the compositor refuses the effects, a plate shows the
//! plain backdrop, as it always did.
use super::*;
use windows::{
    core::{h, implement, w, Interface, Ref, GUID, HSTRING, PCWSTR},
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::{
        Effects::{
            IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
            IGraphicsEffect_Impl,
        },
        IGeometrySource2D, IGeometrySource2D_Impl,
    },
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

/// CLSID_D2D1GaussianBlur and CLSID_D2D1Saturation.
const GAUSSIAN_BLUR: GUID = GUID::from_u128(0x1feb6d69_2fe6_4ac9_8c58_1d7f93e7a6a5);
const SATURATION: GUID = GUID::from_u128(0x5cb2d9cf_327d_459f_a0ce_40c0b2086bf7);
#[derive(Clone, Copy)]
enum Setting {
    Float(f32),
    Enum(u32),
    Bool(bool),
    Matrix([f32; 6]),
}
/// What a plate does to the desktop behind it: its saturation, the blur
/// added to the compositor's own, and the tone each colour channel takes,
/// `amplitude * v.powf(exponent) + offset`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Backdrop {
    pub saturation: f32,
    pub blur: f32,
    pub tone: [f32; 3],
}
impl Default for Backdrop {
    /// The desktop as the compositor gives it.
    fn default() -> Self {
        Self {
            saturation: 1.,
            blur: 0.,
            tone: [1., 1., 0.],
        }
    }
}
impl Backdrop {
    fn plain(self) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.005;
        near(self.saturation, 1.)
            && self.blur < 0.05
            && near(self.tone[0], 1.)
            && near(self.tone[1], 1.)
            && near(self.tone[2], 0.)
    }
}
/// The tone's three numbers as the compositor names them, a channel at a time.
const TONE: [[&windows::core::HSTRING; 3]; 3] = [
    [
        h!("Tone.RedAmplitude"),
        h!("Tone.RedExponent"),
        h!("Tone.RedOffset"),
    ],
    [
        h!("Tone.GreenAmplitude"),
        h!("Tone.GreenExponent"),
        h!("Tone.GreenOffset"),
    ],
    [
        h!("Tone.BlueAmplitude"),
        h!("Tone.BlueExponent"),
        h!("Tone.BlueOffset"),
    ],
];
/// One Direct2D effect as the compositor reads it: which effect, the
/// starting value of each of its properties in the effect's own order, the
/// names the compositor may ask for them by, and the picture it works on.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    name: &'static str,
    settings: &'static [(&'static str, Setting)],
    source: IGraphicsEffectSource,
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.into())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        let name = unsafe { name.to_string() }.map_err(|_| windows::core::Error::from(E_FAIL))?;
        let at = self
            .settings
            .iter()
            .position(|(known, _)| *known == name)
            .ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
        unsafe {
            *index = at as u32;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT
        }
        Ok(())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.settings.len() as u32)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        let (_, setting) = self
            .settings
            .get(index as usize)
            .ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
        match *setting {
            Setting::Float(v) => PropertyValue::CreateSingle(v),
            Setting::Enum(v) => PropertyValue::CreateUInt32(v),
            Setting::Bool(v) => PropertyValue::CreateBoolean(v),
            Setting::Matrix(v) => PropertyValue::CreateSingleArray(&v),
        }?
        .cast()
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_INVALIDARG.into())
        }
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}
/// A maker of brushes that show the host backdrop with its saturation, an
/// added blur and, when `toned`, its tone under the caller's hand. Windows
/// compiles the chain once.
fn vivid(compositor: &Compositor, toned: bool) -> Result<CompositionEffectFactory> {
    let backdrop: IGraphicsEffectSource =
        CompositionEffectSourceParameter::Create(h!("backdrop"))?.cast()?;
    let blur: IGraphicsEffectSource = Effect {
        id: GAUSSIAN_BLUR,
        name: "Blur",
        // No added blur to begin with, balanced quality, and a hard border
        // so the edge of the plate does not fade to clear.
        settings: &[
            ("BlurAmount", Setting::Float(0.)),
            ("Optimization", Setting::Enum(1)),
            ("BorderMode", Setting::Enum(1)),
        ],
        source: backdrop,
    }
    .into();
    let saturate = Effect {
        id: SATURATION,
        name: "Saturation",
        settings: &[("Saturation", Setting::Float(1.))],
        source: blur,
    };
    let mut animated = vec![
        HSTRING::from("Saturation.Saturation"),
        HSTRING::from("Blur.BlurAmount"),
    ];
    let last: IGraphicsEffect = if toned {
        animated.extend(TONE.iter().flatten().map(|name| (*name).clone()));
        // The tone works on colour alone and leaves the plate's alpha be.
        Effect {
            id: CLSID_D2D1GammaTransfer,
            name: "Tone",
            settings: &[
                ("RedAmplitude", Setting::Float(1.)),
                ("RedExponent", Setting::Float(1.)),
                ("RedOffset", Setting::Float(0.)),
                ("RedDisable", Setting::Bool(false)),
                ("GreenAmplitude", Setting::Float(1.)),
                ("GreenExponent", Setting::Float(1.)),
                ("GreenOffset", Setting::Float(0.)),
                ("GreenDisable", Setting::Bool(false)),
                ("BlueAmplitude", Setting::Float(1.)),
                ("BlueExponent", Setting::Float(1.)),
                ("BlueOffset", Setting::Float(0.)),
                ("BlueDisable", Setting::Bool(false)),
                ("AlphaAmplitude", Setting::Float(1.)),
                ("AlphaExponent", Setting::Float(1.)),
                ("AlphaOffset", Setting::Float(0.)),
                ("AlphaDisable", Setting::Bool(true)),
                ("ClampOutput", Setting::Bool(true)),
            ],
            source: IGraphicsEffectSource::from(saturate),
        }
        .into()
    } else {
        saturate.into()
    };
    let animated = windows_collections::IIterable::<HSTRING>::from(animated);
    compositor.CreateEffectFactoryWithProperties(&last, &animated)
}

struct Plate {
    // Declared in the order they must go: visuals, then target, then window.
    geometry: CompositionPathGeometry,
    clip: CompositionGeometricClip,
    /// The plate's own tuned backdrop. Absent while it shows the plain one.
    effect: Option<CompositionEffectBrush>,
    /// What `effect` was last given.
    tuned: Backdrop,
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
    /// Makes each plate's tuned backdrop, and whether that includes its
    /// tone. Absent where the compositor refuses the effects: every plate
    /// then shows the plain backdrop.
    vivid: Option<(CompositionEffectFactory, bool)>,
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
            // With the tone where Windows takes it, and without it where it
            // takes only the saturation and the blur.
            vivid: vivid(&compositor, true)
                .map(|factory| (factory, true))
                .or_else(|_| vivid(&compositor, false).map(|factory| (factory, false)))
                .ok(),
            compositor,
            _queue: queue,
        })
    }
    /// Whether vibrancy and frost reach the compositor, or glass is the
    /// plain backdrop under its tint.
    pub fn tunable(&self) -> bool {
        self.vivid.is_some()
    }
    /// Whether the compositor limits the brightness of what shows through.
    /// Where it does not, the tint has to carry the ink alone.
    pub fn toned(&self) -> bool {
        matches!(self.vivid, Some((_, true)))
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
            // No system frame, border outline, shadow, or rounded corner of its own.
            frameless(win.0);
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
                effect: None,
                tuned: Backdrop::default(),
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
    /// Give a plate its saturation, added blur and tone. A plate asking for
    /// the backdrop as it is goes back to the shared plain brush.
    fn tune(&mut self, at: usize, backdrop: Backdrop) -> Result<()> {
        let p = &mut self.plates[at].1;
        let toned = matches!(self.vivid, Some((_, true)));
        let wanted = Backdrop {
            saturation: backdrop.saturation.clamp(0., 2.),
            blur: backdrop.blur.clamp(0., 40.),
            tone: if toned {
                [
                    backdrop.tone[0].clamp(0., 1.),
                    backdrop.tone[1].clamp(0.2, 1.),
                    backdrop.tone[2].clamp(0., 1.),
                ]
            } else {
                Backdrop::default().tone
            },
        };
        if p.tuned == wanted {
            return Ok(());
        }
        match &self.vivid {
            Some((factory, _)) if !wanted.plain() => {
                if p.effect.is_none() {
                    let brush = factory.CreateBrush()?;
                    brush.SetSourceParameter(h!("backdrop"), &self.brush)?;
                    p.visual.SetBrush(&brush)?;
                    p.effect = Some(brush)
                }
                let properties = p.effect.as_ref().unwrap().Properties()?;
                properties.InsertScalar(h!("Saturation.Saturation"), wanted.saturation)?;
                properties.InsertScalar(h!("Blur.BlurAmount"), wanted.blur)?;
                if toned {
                    for channel in TONE {
                        for (name, value) in channel.into_iter().zip(wanted.tone) {
                            properties.InsertScalar(name, value)?
                        }
                    }
                }
            }
            _ => {
                if p.effect.take().is_some() {
                    p.visual.SetBrush(&self.brush)?
                }
            }
        }
        p.tuned = wanted;
        Ok(())
    }
    /// Put glass behind a surface, shaped to `outline` in the surface's own
    /// units, or take it away with `None`. `chrome` is the surface's window,
    /// `bounds` its place on screen and `scale` its pixels per unit.
    /// `backdrop` is what the compositor does to what shows through.
    pub fn set(
        &mut self,
        renderer: &Renderer,
        (chrome, bounds, scale): (HWND, RECT, f32),
        outline: Option<&Outline>,
        opacity: f32,
        backdrop: Backdrop,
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
        if self.tune(at, backdrop).is_err() {
            // The effects were lost, not the glass: keep the plates and
            // show the plain backdrop on all of them from here on.
            self.vivid = None;
            for (_, plate) in &mut self.plates {
                plate.effect = None;
                plate.tuned = Backdrop::default();
                plate.visual.SetBrush(&self.brush)?
            }
        }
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Prototype"]
    fn proto_transform() {
        let _queue = queue().unwrap();
        let compositor = Compositor::new().unwrap();
        for animated in [None, Some("Rim.TransformMatrix")] {
            for blurred in [false, true] {
                let backdrop: IGraphicsEffectSource =
                    CompositionEffectSourceParameter::Create(h!("backdrop"))
                        .unwrap()
                        .cast()
                        .unwrap();
                let rim = Effect {
                    id: CLSID_D2D12DAffineTransform,
                    name: "Rim",
                    settings: &[
                        ("InterpolationMode", Setting::Enum(1)),
                        ("BorderMode", Setting::Enum(1)),
                        (
                            "TransformMatrix",
                            Setting::Matrix([1.2, 0., 0., 1.4, -10., -12.]),
                        ),
                        ("Sharpness", Setting::Float(0.)),
                    ],
                    source: backdrop,
                };
                let last: IGraphicsEffect = if blurred {
                    Effect {
                        id: GAUSSIAN_BLUR,
                        name: "Blur",
                        settings: &[
                            ("BlurAmount", Setting::Float(3.)),
                            ("Optimization", Setting::Enum(1)),
                            ("BorderMode", Setting::Enum(1)),
                        ],
                        source: IGraphicsEffectSource::from(rim),
                    }
                    .into()
                } else {
                    rim.into()
                };
                let names: Vec<HSTRING> = animated.iter().map(|n| HSTRING::from(*n)).collect();
                let names = windows_collections::IIterable::<HSTRING>::from(names);
                match compositor.CreateEffectFactoryWithProperties(&last, &names) {
                    Err(e) => println!("animated {animated:?} blurred {blurred}: factory {e:?}"),
                    Ok(f) => {
                        println!(
                            "animated {animated:?} blurred {blurred}: load {:?} ext {:?}",
                            f.LoadStatus(),
                            f.ExtendedError()
                        );
                        let brush = f.CreateBrush().unwrap();
                        let host = compositor.CreateHostBackdropBrush().unwrap();
                        println!("source {:?}", brush.SetSourceParameter(h!("backdrop"), &host));
                        if animated.is_some() {
                            println!(
                                "insert {:?}",
                                brush.Properties().unwrap().InsertMatrix3x2(
                                    h!("Rim.TransformMatrix"),
                                    windows_numerics::Matrix3x2::identity()
                                )
                            );
                        }
                        let visual = compositor.CreateSpriteVisual().unwrap();
                        println!("visual {:?}", visual.SetBrush(&brush));
                    }
                }
            }
        }
    }
    /// Windows accepts the effect graph, makes a brush from it over the
    /// host backdrop and takes both tuned properties by the names used.
    #[test]
    #[ignore = "Requires the Windows compositor"]
    fn compositor_accepts_the_tuned_backdrop() {
        let _queue = queue().unwrap();
        let compositor = Compositor::new().unwrap();
        // With the tone, and as it was before the tone.
        for toned in [true, false] {
            let factory = vivid(&compositor, toned).unwrap();
            let status = factory.LoadStatus().unwrap();
            assert!(
                status == CompositionEffectFactoryLoadStatus::Success
                    || status == CompositionEffectFactoryLoadStatus::Pending,
                "{toned} {status:?} {:?}",
                factory.ExtendedError()
            );
            let brush = factory.CreateBrush().unwrap();
            let backdrop = compositor.CreateHostBackdropBrush().unwrap();
            brush.SetSourceParameter(h!("backdrop"), &backdrop).unwrap();
            let properties = brush.Properties().unwrap();
            let tone = TONE
                .iter()
                .flatten()
                .zip([0.54, 0.75, 0.].into_iter().cycle())
                .filter(|_| toned)
                .map(|(name, value)| (*name, value));
            for (name, value) in [
                (h!("Saturation.Saturation"), 2.),
                (h!("Blur.BlurAmount"), 26.),
            ]
            .into_iter()
            .chain(tone)
            {
                properties.InsertScalar(name, value).unwrap();
                let mut read = 0.;
                let found = properties.TryGetScalar(name, &mut read).unwrap();
                assert_eq!((found, read), (CompositionGetValueStatus::Succeeded, value))
            }
            let visual = compositor.CreateSpriteVisual().unwrap();
            visual.SetBrush(&brush).unwrap()
        }
    }
}
