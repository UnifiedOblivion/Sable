//! The live blur behind a glass surface. Each surface that wears a glass
//! material gets one click-through window directly under it. The window
//! holds a compositor visual painted with the host backdrop, which is the
//! desktop behind the window as the compositor sees it, and clipped to the
//! surface's exact outline. A sheet with a lens has two more, clipped to
//! the wall just inside that outline. Windows does the sampling and the blur
//! in the compositor: this process captures nothing and draws no frames.
//!
//! Nothing here exists until a glass material is chosen, and all of it is
//! released when the last one is given up.
//!
//! The backdrop passes through compositor effects on its way to a plate: a
//! blur added to the compositor's own, which is the frost, a saturation,
//! which gives the glass its vibrancy, and then what keeps the ink on it
//! readable. A dark glass is dimmed where the desktop under it is bright and
//! nowhere else: the graph weighs the light of every place and takes away
//! what is too much there. A pale one is lifted where it is dark. All of it
//! follows a window or a wallpaper in the frame that shows it, and costs
//! this process nothing. The numbers are properties of the plate's brush, so
//! a slider moves them without rebuilding anything. Where the compositor
//! refuses the effects, a plate shows the plain backdrop, as it always did.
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
    #[cfg(test)]
    Matrix([f32; 6]),
}
/// What a plate does to the desktop behind it: its saturation, the blur
/// added to the compositor's own, how it is dimmed where it is bright, as
/// `Material::dim` has it, and the tone each colour channel takes after
/// that, `amplitude * v.powf(exponent) + offset`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Backdrop {
    pub saturation: f32,
    pub blur: f32,
    pub dim: [f32; 2],
    pub tone: [f32; 3],
    /// How deep the sheet's edge is, nought to one. Nought has no wall.
    pub lens: f32,
}
/// The rings of a sheet's wall, the widest first: how far each comes in from
/// the rim, as a share of the wall's depth, and how much of the wall it lays
/// over the ones before it. Together they rise a quarter at a time from the
/// flat face to nine tenths of the wall at the rim, in steps too narrow to see.
pub const WALL: [(f32, f32); 4] = [(1.7, 0.18), (1.25, 0.3), (0.85, 0.45), (0.45, 0.68)];
impl Default for Backdrop {
    /// The desktop as the compositor gives it.
    fn default() -> Self {
        Self {
            saturation: 1.,
            blur: 0.,
            dim: [1., 0.],
            tone: [1., 1., 0.],
            lens: 0.,
        }
    }
}
impl Backdrop {
    /// What the wall of the sheet does to the same desktop, laid on in the
    /// rings of `WALL`. A thick edge gathers light and colour toward its rim,
    /// and has no frost. Windows will not move or bend a backdrop, so the
    /// wall shows the right colours in their own places. No text sits on it,
    /// so more of a bright desktop may shine there.
    pub fn wall(self) -> Option<Self> {
        (self.lens > 0.).then(|| {
            let [cap, fall] = self.dim;
            let [amplitude, exponent, offset] = self.tone;
            let light = 1. + 1.7 * self.lens;
            Self {
                saturation: (self.saturation * (1. + 0.9 * self.lens)).min(2.),
                blur: 0.,
                dim: [(cap * light).min(1.), fall],
                tone: [
                    (amplitude * light).min(1. - offset),
                    exponent * (1. - 0.5 * self.lens),
                    offset,
                ],
                lens: 0.,
            }
        })
    }
    /// The same with its colour kept. A tone that dims the desktop so ink
    /// reads takes the life out of its colours as well, so those are carried
    /// further from grey by as much. A grey desktop stays grey.
    pub fn rich(self) -> Self {
        let dimmed = (1. - self.tone[0] - self.tone[2]).clamp(0., 1.);
        Self {
            saturation: self.saturation * (1. + 1.4 * dimmed),
            ..self
        }
    }
    fn plain(self) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.005;
        near(self.saturation, 1.)
            && self.blur < 0.05
            && near(self.dim[0], 1.)
            && near(self.dim[1], 0.)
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
/// The added blur and the saturation, of the picture that is seen and of the
/// one that is weighed.
const PICTURE: [[&windows::core::HSTRING; 2]; 2] = [
    [h!("Blur.BlurAmount"), h!("WeighedBlur.BlurAmount")],
    [
        h!("Saturation.Saturation"),
        h!("WeighedSaturation.Saturation"),
    ],
];
/// The dimming's two numbers, a channel at a time. The light it weighs is a
/// grey, so all three are given the same.
const DIM: [[&windows::core::HSTRING; 2]; 3] = [
    [h!("Dim.RedAmplitude"), h!("Dim.RedExponent")],
    [h!("Dim.GreenAmplitude"), h!("Dim.GreenExponent")],
    [h!("Dim.BlueAmplitude"), h!("Dim.BlueExponent")],
];
/// A gamma transfer's properties with every colour channel at `$exponent`
/// and the plate's alpha left alone.
macro_rules! transfer {
    ($exponent:expr) => {
        &[
            ("RedAmplitude", Setting::Float(1.)),
            ("RedExponent", Setting::Float($exponent)),
            ("RedOffset", Setting::Float(0.)),
            ("RedDisable", Setting::Bool(false)),
            ("GreenAmplitude", Setting::Float(1.)),
            ("GreenExponent", Setting::Float($exponent)),
            ("GreenOffset", Setting::Float(0.)),
            ("GreenDisable", Setting::Bool(false)),
            ("BlueAmplitude", Setting::Float(1.)),
            ("BlueExponent", Setting::Float($exponent)),
            ("BlueOffset", Setting::Float(0.)),
            ("BlueDisable", Setting::Bool(false)),
            ("AlphaAmplitude", Setting::Float(1.)),
            ("AlphaExponent", Setting::Float(1.)),
            ("AlphaOffset", Setting::Float(0.)),
            ("AlphaDisable", Setting::Bool(true)),
            ("ClampOutput", Setting::Bool(true)),
        ]
    };
}
/// One Direct2D effect as the compositor reads it: which effect, the
/// starting value of each of its properties in the effect's own order, the
/// names the compositor may ask for them by, and the picture it works on,
/// or the two it puts together.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    name: &'static str,
    settings: &'static [(&'static str, Setting)],
    source: IGraphicsEffectSource,
    with: Option<IGraphicsEffectSource>,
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
            #[cfg(test)]
            Setting::Matrix(v) => PropertyValue::CreateSingleArray(&v),
        }?
        .cast()
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        match (index, &self.with) {
            (0, _) => Ok(self.source.clone()),
            (1, Some(with)) => Ok(with.clone()),
            _ => Err(E_INVALIDARG.into()),
        }
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1 + u32::from(self.with.is_some()))
    }
}
/// The makers of a plate's brushes, and whether they dim and tone. Windows
/// compiles each graph once.
struct Vivid {
    face: CompositionEffectFactory,
    /// The same without the added blur, which a wall never has.
    wall: CompositionEffectFactory,
    toned: bool,
}
impl Vivid {
    fn new(compositor: &Compositor, toned: bool) -> Result<Self> {
        Ok(Self {
            face: vivid(compositor, toned, true)?,
            wall: vivid(compositor, toned, false)?,
            toned,
        })
    }
}
/// A maker of brushes that show the host backdrop with its saturation, an
/// added blur when `frosted` and, when `toned`, its dimming and its tone
/// under the caller's hand.
///
/// The dimming is `accent::dimmed` in four steps: the picture in linear
/// light, the luminance of that, what a place of that luminance may keep, and
/// the product of that and the picture. The graph has to be a tree, so the
/// picture that is weighed is made a second time.
fn vivid(compositor: &Compositor, toned: bool, frosted: bool) -> Result<CompositionEffectFactory> {
    let picture = |source: &HSTRING, names: [&'static str; 2]| -> Result<IGraphicsEffect> {
        let mut source: IGraphicsEffectSource =
            CompositionEffectSourceParameter::Create(source)?.cast()?;
        if frosted {
            source = Effect {
                id: GAUSSIAN_BLUR,
                name: names[0],
                // No added blur to begin with, balanced quality, and a hard
                // border so the edge of the plate does not fade to clear.
                settings: &[
                    ("BlurAmount", Setting::Float(0.)),
                    ("Optimization", Setting::Enum(1)),
                    ("BorderMode", Setting::Enum(1)),
                ],
                source,
                with: None,
            }
            .into()
        }
        Ok(Effect {
            id: SATURATION,
            name: names[1],
            settings: &[("Saturation", Setting::Float(1.))],
            source,
            with: None,
        }
        .into())
    };
    let seen = picture(h!("backdrop"), ["Blur", "Saturation"])?;
    let pictures = &PICTURE[usize::from(!frosted)..];
    let mut animated: Vec<HSTRING> = pictures.iter().map(|names| names[0].clone()).collect();
    let last = if toned {
        let names = DIM.iter().flatten().chain(TONE.iter().flatten());
        animated.extend(pictures.iter().map(|names| names[1].clone()));
        animated.extend(names.map(|name| (*name).clone()));
        let linear = Effect {
            id: CLSID_D2D1GammaTransfer,
            name: "Linear",
            settings: transfer!(2.2),
            source: picture(h!("weighed"), ["WeighedBlur", "WeighedSaturation"])?.cast()?,
            with: None,
        };
        let light = Effect {
            id: SATURATION,
            name: "Light",
            settings: &[("Saturation", Setting::Float(0.))],
            source: linear.into(),
            with: None,
        };
        let dim = Effect {
            id: CLSID_D2D1GammaTransfer,
            name: "Dim",
            settings: transfer!(0.),
            source: light.into(),
            with: None,
        };
        let dimmed = Effect {
            id: CLSID_D2D1Blend,
            name: "Dimmed",
            // D2D1_BLEND_MODE_MULTIPLY.
            settings: &[("Mode", Setting::Enum(0))],
            source: seen.cast()?,
            with: Some(dim.into()),
        };
        Effect {
            id: CLSID_D2D1GammaTransfer,
            name: "Tone",
            settings: transfer!(1.),
            source: dimmed.into(),
            with: None,
        }
        .into()
    } else {
        seen
    };
    let animated = windows_collections::IIterable::<HSTRING>::from(animated);
    compositor.CreateEffectFactoryWithProperties(&last, &animated)
}

/// One visual painted with the backdrop and clipped to an outline.
struct Pane {
    geometry: CompositionPathGeometry,
    clip: CompositionGeometricClip,
    /// The pane's own tuned backdrop. Absent while it shows the plain one.
    effect: Option<CompositionEffectBrush>,
    /// What `effect` was last given.
    tuned: Backdrop,
    visual: SpriteVisual,
}
impl Pane {
    fn new(compositor: &Compositor, brush: &CompositionBrush) -> Result<Self> {
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetBrush(brush)?;
        let geometry = compositor.CreatePathGeometry()?;
        let clip = compositor.CreateGeometricClipWithGeometry(&geometry)?;
        visual.SetClip(&clip)?;
        Ok(Self {
            geometry,
            clip,
            effect: None,
            tuned: Backdrop::default(),
            visual,
        })
    }
    fn cut(&self, geometry: ID2D1Geometry) -> Result<()> {
        let source: IGeometrySource2D = Source(geometry).into();
        self.geometry.SetPath(&CompositionPath::Create(&source)?)
    }
    /// Give the pane its saturation, added blur, dimming and tone. A pane
    /// asking for the backdrop as it is goes back to the shared plain brush.
    fn tune(
        &mut self,
        vivid: &Option<Vivid>,
        plain: &CompositionBrush,
        backdrop: Backdrop,
        wall: bool,
    ) -> Result<()> {
        let toned = vivid.as_ref().is_some_and(|v| v.toned);
        let backdrop = if toned { backdrop.rich() } else { backdrop };
        let wanted = Backdrop {
            saturation: backdrop.saturation.clamp(0., 2.),
            blur: backdrop.blur.clamp(0., 40.),
            dim: if toned {
                [backdrop.dim[0].clamp(0., 1.), backdrop.dim[1].clamp(0., 1.)]
            } else {
                Backdrop::default().dim
            },
            tone: if toned {
                [
                    backdrop.tone[0].clamp(0., 1.),
                    backdrop.tone[1].clamp(0.2, 2.),
                    backdrop.tone[2].clamp(0., 1.),
                ]
            } else {
                Backdrop::default().tone
            },
            lens: 0.,
        };
        if self.tuned == wanted {
            return Ok(());
        }
        match vivid {
            Some(vivid) if !wanted.plain() => {
                if self.effect.is_none() {
                    let maker = if wall { &vivid.wall } else { &vivid.face };
                    let brush = maker.CreateBrush()?;
                    brush.SetSourceParameter(h!("backdrop"), plain)?;
                    if toned {
                        brush.SetSourceParameter(h!("weighed"), plain)?
                    }
                    self.visual.SetBrush(&brush)?;
                    self.effect = Some(brush)
                }
                let properties = self.effect.as_ref().unwrap().Properties()?;
                let pictures = 1 + usize::from(toned);
                let picture = PICTURE.iter().zip([wanted.blur, wanted.saturation]);
                for (names, value) in picture.skip(usize::from(wall)) {
                    for name in &names[..pictures] {
                        properties.InsertScalar(name, value)?
                    }
                }
                if toned {
                    // What a place keeps falls as its light rises.
                    let dim = [wanted.dim[0], -wanted.dim[1]];
                    for (dimmed, toned) in DIM.into_iter().zip(TONE) {
                        for (name, value) in dimmed.into_iter().zip(dim) {
                            properties.InsertScalar(name, value)?
                        }
                        for (name, value) in toned.into_iter().zip(wanted.tone) {
                            properties.InsertScalar(name, value)?
                        }
                    }
                }
            }
            _ => {
                if self.effect.take().is_some() {
                    self.visual.SetBrush(plain)?
                }
            }
        }
        self.tuned = wanted;
        Ok(())
    }
}

struct Plate {
    // Declared in the order they must go: visuals, then target, then window.
    /// The edge of a thick sheet, over the face and inside its outline: the
    /// rings of `WALL`. Absent without a lens, and where Windows refuses it.
    wall: Option<[Pane; WALL.len()]>,
    face: Pane,
    /// The glass of a label that stands over the sheet in the same window,
    /// and what it was last cut to. Made with the first label.
    label: Option<(Pane, Option<(Outline, f32)>)>,
    root: ContainerVisual,
    _target: DesktopWindowTarget,
    win: Window,
    /// The outline every pane was last cut to, and the lens the wall was.
    outline: Option<(Outline, f32)>,
    bounds: RECT,
    scale: f32,
    opacity: f32,
    shown: bool,
}
impl Plate {
    /// Add, tune or take away the wall. Its shape is cut with the face's.
    fn line(
        &mut self,
        compositor: &Compositor,
        vivid: &Option<Vivid>,
        plain: &CompositionBrush,
        wall: Option<Backdrop>,
    ) -> Result<()> {
        let children = self.face.visual.Children()?;
        let Some(backdrop) = wall else {
            for pane in self.wall.take().into_iter().flatten() {
                children.Remove(&pane.visual)?
            }
            return Ok(());
        };
        if self.wall.is_none() {
            let ring = || Pane::new(compositor, plain);
            let wall = [ring()?, ring()?, ring()?, ring()?];
            for (pane, (_, share)) in wall.iter().zip(WALL) {
                pane.visual
                    .SetRelativeSizeAdjustment(Vector2 { X: 1., Y: 1. })?;
                pane.visual.SetOpacity(share)?;
                children.InsertAtTop(&pane.visual)?
            }
            self.wall = Some(wall);
            // Cut and scaled with the next outline, which is this one.
            self.outline = None;
            self.scale = 0.
        }
        for pane in self.wall.iter_mut().flatten() {
            pane.tune(vivid, plain, backdrop, true)?
        }
        Ok(())
    }
}
pub struct Glass {
    /// One plate for each glass surface, by the surface's window. Every
    /// display's Dock and Notch has a window of its own, and all of them
    /// share this one compositor and this one brush.
    plates: Vec<(isize, Plate)>,
    brush: CompositionBrush,
    /// Makes each plate's tuned backdrop. Absent where the compositor
    /// refuses the effects: every plate then shows the plain backdrop.
    vivid: Option<Vivid>,
    /// Whether Windows has taken every wall it was given.
    walls: bool,
    compositor: Compositor,
    _queue: DispatcherQueueController,
}
/// Glass that fills a window Windows moves and sizes, under what is drawn
/// there. A plate beside it would trail behind.
pub struct Inside {
    pane: Pane,
    _target: DesktopWindowTarget,
}
impl Glass {
    pub fn inside(&self, hwnd: HWND) -> Result<Inside> {
        let on = 1i32;
        unsafe {
            DwmSetWindowAttribute(hwnd, USE_HOST_BACKDROP, (&raw const on).cast(), 4)?;
            let target = self
                .compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, false)?;
            let pane = Pane::new(&self.compositor, &self.brush)?;
            pane.visual.SetClip(None::<&CompositionClip>)?;
            pane.visual
                .SetRelativeSizeAdjustment(Vector2 { X: 1., Y: 1. })?;
            target.SetRoot(&pane.visual)?;
            Ok(Inside {
                pane,
                _target: target,
            })
        }
    }
    /// Give it the look of a material.
    pub fn fill(&self, inside: &mut Inside, backdrop: Backdrop) -> Result<()> {
        inside.pane.tune(&self.vivid, &self.brush, backdrop, false)
    }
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
            brush: compositor.CreateHostBackdropBrush()?.cast()?,
            // With the tone where Windows takes it, and without it where it
            // takes only the saturation and the blur.
            vivid: Vivid::new(&compositor, true)
                .or_else(|_| Vivid::new(&compositor, false))
                .ok(),
            walls: true,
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
        self.vivid.as_ref().is_some_and(|v| v.toned)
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
            let face = Pane::new(&self.compositor, &self.brush)?;
            let root = self.compositor.CreateContainerVisual()?;
            root.Children()?.InsertAtTop(&face.visual)?;
            target.SetRoot(&root)?;
            Ok(Plate {
                wall: None,
                face,
                label: None,
                root,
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
    /// Move a surface's glass back to right under it, after the surface has
    /// taken another place in the window order.
    pub fn reseat(&self, chrome: HWND) {
        let key = chrome.0 as isize;
        for (_, plate) in self.plates.iter().filter(|(win, _)| *win == key) {
            unsafe {
                let _ = SetWindowPos(
                    plate.win.0,
                    Some(chrome),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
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
        let tuned = self.plates[at]
            .1
            .face
            .tune(&self.vivid, &self.brush, backdrop, false);
        if tuned.is_err() {
            // The effects were lost, not the glass: keep the plates and
            // show the plain backdrop on all of them from here on.
            self.vivid = None;
            for (_, plate) in &mut self.plates {
                plate.face.effect = None;
                plate.face.tuned = Backdrop::default();
                plate.face.visual.SetBrush(&self.brush)?
            }
        }
        let p = &mut self.plates[at].1;
        // Without the effects a wall would show the same backdrop as the
        // face. One that Windows refuses leaves the face as it always was.
        let wall = backdrop
            .wall()
            .filter(|_| self.vivid.is_some() && self.walls);
        if p.line(&self.compositor, &self.vivid, &self.brush, wall)
            .is_err()
        {
            self.walls = false;
            let _ = p.line(&self.compositor, &self.vivid, &self.brush, None);
        }
        unsafe {
            if p.outline
                .as_ref()
                .is_none_or(|(o, lens)| o != outline || *lens != backdrop.lens)
            {
                let geometry = renderer
                    .geometry(outline, true)
                    .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
                p.face.cut(geometry)?;
                for (pane, (reach, _)) in p.wall.iter().flatten().zip(WALL) {
                    // A sheet too small for a ring shows none.
                    let cut = renderer.wall(outline, backdrop.lens, reach);
                    pane.visual.SetIsVisible(cut.is_some())?;
                    if let Some(cut) = cut {
                        pane.cut(cut)?
                    }
                }
                p.outline = Some((outline.clone(), backdrop.lens))
            }
            if p.scale != scale {
                for pane in std::iter::once(&p.face).chain(p.wall.iter().flatten()) {
                    pane.clip.SetScale(Vector2 { X: scale, Y: scale })?
                }
                p.scale = scale
            }
            let opacity = opacity.clamp(0., 1.);
            if p.opacity != opacity {
                p.face.visual.SetOpacity(opacity)?;
                p.opacity = opacity
            }
            let moved = p.bounds != bounds;
            if moved {
                let size = Vector2 {
                    X: (bounds.right - bounds.left) as f32,
                    Y: (bounds.bottom - bounds.top) as f32,
                };
                p.root.SetSize(size)?;
                p.face.visual.SetSize(size)?;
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
    /// Put the same glass behind a label that stands over a surface in the
    /// surface's own window, or take it away with `None`. The surface has its
    /// glass already: without it this does nothing.
    pub fn label(
        &mut self,
        renderer: &Renderer,
        (chrome, scale): (HWND, f32),
        outline: Option<(Outline, f32)>,
        backdrop: Backdrop,
    ) -> Result<()> {
        let key = chrome.0 as isize;
        let Some((_, p)) = self.plates.iter_mut().find(|(win, _)| *win == key) else {
            return Ok(());
        };
        let Some((outline, opacity)) = outline else {
            // Kept for the next one, which is a moment away.
            if let Some((pane, cut)) = &mut p.label {
                if cut.take().is_some() {
                    pane.visual.SetIsVisible(false)?
                }
            }
            return Ok(());
        };
        if p.label.is_none() {
            let pane = Pane::new(&self.compositor, &self.brush)?;
            pane.visual
                .SetRelativeSizeAdjustment(Vector2 { X: 1., Y: 1. })?;
            p.root.Children()?.InsertAtTop(&pane.visual)?;
            p.label = Some((pane, None))
        }
        let (pane, cut) = p.label.as_mut().unwrap();
        pane.tune(&self.vivid, &self.brush, backdrop, false)?;
        if cut
            .as_ref()
            .is_none_or(|(o, s)| *o != outline || *s != scale)
        {
            let geometry = renderer
                .geometry(&outline, true)
                .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            pane.cut(geometry)?;
            pane.clip.SetScale(Vector2 { X: scale, Y: scale })?;
            if cut.is_none() {
                pane.visual.SetIsVisible(true)?
            }
            *cut = Some((outline, scale))
        }
        pane.visual.SetOpacity(opacity.clamp(0., 1.))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Why the rim is painted and not bent. Windows loads a transform, and
    /// then refuses any backdrop as its source: "Backdrop brushes cannot be
    /// transformed." Should this ever fail, real refraction has become
    /// possible: a ring of the outline for each step, sampled from nearer
    /// the middle the closer it lies to the rim.
    #[test]
    #[ignore = "Requires the Windows compositor"]
    fn compositor_will_not_bend_a_backdrop() {
        let _queue = queue().unwrap();
        let compositor = Compositor::new().unwrap();
        let backdrop: IGraphicsEffectSource =
            CompositionEffectSourceParameter::Create(h!("backdrop"))
                .unwrap()
                .cast()
                .unwrap();
        let bent: IGraphicsEffect = Effect {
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
            with: None,
        }
        .into();
        let factory = compositor.CreateEffectFactory(&bent).unwrap();
        assert_eq!(factory.ExtendedError().unwrap().0, 0);
        let brush = factory.CreateBrush().unwrap();
        for source in [
            compositor.CreateHostBackdropBrush().unwrap(),
            compositor.CreateBackdropBrush().unwrap(),
        ] {
            let refused = brush.SetSourceParameter(h!("backdrop"), &source);
            assert_eq!(refused.unwrap_err().code(), E_INVALIDARG)
        }
    }
    /// A window that is never shown. The plate of one stays hidden too.
    fn unseen() -> Window {
        unsafe {
            Window(
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("STATIC"),
                    w!(""),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap(),
            )
        }
    }
    /// The wall gathers light in richer colour over a pale sheet's own floor,
    /// and rises toward the rim in even steps.
    #[test]
    fn a_wall_gathers_light_toward_the_rim() {
        let face = Backdrop {
            saturation: 1.2,
            blur: 8.,
            dim: [0.44, 0.38],
            tone: [0.6, 0.9, 0.2],
            lens: 0.52,
        };
        let wall = face.wall().unwrap();
        let seen = |b: Backdrop| b.tone[0] * 0.6f32.powf(b.tone[1]) + b.tone[2];
        assert!(seen(face) < seen(wall) && face.dim[0] < wall.dim[0]);
        assert!(wall.saturation > face.saturation);
        assert_eq!((wall.blur, wall.tone[2]), (0., 0.2));
        assert!(wall.tone[0] + wall.tone[2] <= 1.);
        let (mut there, mut last) = (0., f32::MAX);
        for (reach, share) in WALL {
            let step = share * (1. - there);
            assert!(
                reach < last && (0.17..0.27).contains(&step),
                "{reach} {step}"
            );
            (there, last) = (there + step, reach)
        }
        assert_eq!(Backdrop { lens: 0., ..face }.wall(), None)
    }
    /// A lens adds the wall's visuals over the face, no lens takes them away,
    /// and a Dock that changes width every frame can afford to cut them all.
    #[test]
    #[ignore = "Requires the Windows compositor"]
    fn a_lens_adds_a_wall_and_nothing_else() {
        let (renderer, _) = headless(8, 8).unwrap();
        let mut glass = Glass::new().unwrap();
        let chrome = unseen();
        let bounds = RECT {
            left: 0,
            top: 0,
            right: 1180,
            bottom: 240,
        };
        let mut put = |lens: f32, step: usize| {
            let outline = Outline::Round {
                x: 100. - step as f32 * 0.25,
                y: 150.,
                w: 900. + step as f32 * 0.5,
                h: 66.,
                r: 16.,
            };
            let backdrop = Backdrop {
                saturation: 1.3,
                blur: 6.,
                dim: [0.44, 0.38],
                tone: [0.6, 0.9, 0.],
                lens,
            };
            glass
                .set(
                    &renderer,
                    (chrome.0, bounds, 1.),
                    Some(&outline),
                    1.,
                    backdrop,
                )
                .unwrap();
            assert!(glass.walls && glass.count() == 1);
            let plate = &glass.plates[0].1;
            let visuals = plate.face.visual.Children().unwrap().Count().unwrap();
            assert_eq!(
                (visuals, plate.wall.is_some()),
                (WALL.len() as i32 * i32::from(lens > 0.), lens > 0.)
            );
            assert!(!plate.shown)
        };
        for lens in [0., 0.6, 1., 0.] {
            put(lens, 0)
        }
        for lens in [0., 0.6] {
            let start = std::time::Instant::now();
            for step in 1..=400 {
                put(lens, step)
            }
            println!(
                "lens {lens}: {:.1} us to cut a plate",
                start.elapsed().as_secs_f64() * 1e6 / 400.
            )
        }
    }
    /// The middle pixel of each visual in a row, `CELL` pixels square, as the
    /// compositor itself draws it. Nothing is shown on any display.
    fn drawn(root: &ContainerVisual, count: usize) -> Vec<u32> {
        use windows::{
            Foundation::TypedEventHandler,
            Graphics::{
                Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem},
                DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
            },
            Win32::{
                Graphics::{Direct3D::*, Direct3D11::*, Dxgi::IDXGIDevice},
                System::WinRT::Direct3D11::{
                    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
                },
            },
        };
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .unwrap();
            let (device, context) = (device.unwrap(), context.unwrap());
            let shared: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>().unwrap())
                    .unwrap()
                    .cast()
                    .unwrap();
            let item = GraphicsCaptureItem::CreateFromVisual(root).unwrap();
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &shared,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                1,
                item.Size().unwrap(),
            )
            .unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            pool.FrameArrived(&TypedEventHandler::new(
                move |p: Ref<Direct3D11CaptureFramePool>, _| {
                    if let Some(frame) = p.as_ref().and_then(|p| p.TryGetNextFrame().ok()) {
                        let _ = tx.send(frame);
                    }
                    Ok(())
                },
            ))
            .unwrap();
            let session = pool.CreateCaptureSession(&item).unwrap();
            session.StartCapture().unwrap();
            // The compositor commits when this thread's queue is served.
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let frame = loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                if let Ok(frame) = rx.recv_timeout(std::time::Duration::from_millis(5)) {
                    break frame;
                }
                assert!(std::time::Instant::now() < end, "no frame came")
            };
            let texture: ID3D11Texture2D = frame
                .Surface()
                .unwrap()
                .cast::<IDirect3DDxgiInterfaceAccess>()
                .unwrap()
                .GetInterface()
                .unwrap();
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            (desc.Usage, desc.BindFlags, desc.MiscFlags) = (D3D11_USAGE_STAGING, 0, 0);
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut copy = None;
            device
                .CreateTexture2D(&desc, None, Some(&mut copy))
                .unwrap();
            let copy = copy.unwrap();
            context.CopyResource(&copy, &texture);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .unwrap();
            let row = map
                .pData
                .cast::<u8>()
                .add(map.RowPitch as usize * (CELL / 2));
            let read = |i: usize| {
                let at = row.add((i * CELL + CELL / 2) * 4).cast::<u32>();
                at.read_unaligned() & 0xffffff
            };
            let pixels = (0..count).map(read).collect();
            context.Unmap(&copy, 0);
            pixels
        }
    }
    const CELL: usize = 16;
    /// What Windows makes of a desktop colour under each glass is what the
    /// palette reckons with, and with it the promise that ink reads. The
    /// stills and the tests of contrast rest on this one.
    #[test]
    #[ignore = "Requires the Windows compositor"]
    fn compositor_dims_as_the_palette_says() {
        let _queue = queue().unwrap();
        let compositor = Compositor::new().unwrap();
        let factory = Some(Vivid::new(&compositor, true).unwrap());
        let desks = [
            0x000000, 0x202020, 0x505050, 0x808080, 0xb0b0b0, 0xffffff, 0x1040ff, 0xff8020,
            0x20c060, 0xffe040, 0x2f8f9f,
        ];
        let glasses = [
            Material::LiquidGlass,
            Material::DarkLiquidGlass,
            Material::LightLiquidGlass,
        ];
        let root = compositor.CreateContainerVisual().unwrap();
        let mut expected = vec![];
        let mut panes = vec![];
        for material in glasses {
            let look = Look {
                material,
                ..Default::default()
            };
            let p = Palette::of(look, true);
            for desk in desks {
                let [r, g, b] = [16, 8, 0].map(|s| (desk >> s & 255) as u8);
                let colour = windows::UI::Color {
                    A: 255,
                    R: r,
                    G: g,
                    B: b,
                };
                // A pane over a colour of our own in the desktop's place.
                let plain = compositor.CreateColorBrushWithColor(colour).unwrap();
                let plain = plain.cast().unwrap();
                let mut pane = Pane::new(&compositor, &plain).unwrap();
                pane.tune(
                    &factory,
                    &plain,
                    Backdrop {
                        dim: p.dim,
                        tone: p.tone,
                        ..Default::default()
                    },
                    // Both graphs are read back, a glass at a time in turn.
                    expected.len() % 2 == 1,
                )
                .unwrap();
                let visual = &pane.visual;
                visual.SetClip(None).unwrap();
                visual
                    .SetSize(Vector2 {
                        X: CELL as f32,
                        Y: CELL as f32,
                    })
                    .unwrap();
                visual
                    .SetOffset(windows_numerics::Vector3 {
                        X: (expected.len() * CELL) as f32,
                        Y: 0.,
                        Z: 0.,
                    })
                    .unwrap();
                root.Children().unwrap().InsertAtTop(visual).unwrap();
                expected.push((material, desk, p.seen(desk)));
                panes.push(pane)
            }
        }
        root.SetSize(Vector2 {
            X: (expected.len() * CELL) as f32,
            Y: CELL as f32,
        })
        .unwrap();
        let got = drawn(&root, expected.len());
        for ((material, desk, want), got) in expected.into_iter().zip(got) {
            let off = [16, 8, 0]
                .map(|s| (want >> s & 255).abs_diff(got >> s & 255))
                .into_iter()
                .max();
            println!("{material:?} {desk:06x}: {got:06x}, reckoned {want:06x}");
            assert!(
                off <= Some(3),
                "{material:?} {desk:06x}: {got:06x} {want:06x}"
            )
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
            let factory = vivid(&compositor, toned, true).unwrap();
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
            if toned {
                brush.SetSourceParameter(h!("weighed"), &backdrop).unwrap()
            }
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
