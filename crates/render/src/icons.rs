use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    Gear,
    Wifi,
    Bluetooth,
    Sun,
    Moon,
    Night,
    BellOff,
    Airplane,
    Volume,
    Headphones,
    Ethernet,
    Mic,
    Display,
    DisplayOff,
    Keyboard,
    Network,
    Shield,
    Battery,
    Sliders,
    Grid,
    Folder,
    File,
    Image,
    Code,
    Terminal,
    Search,
    Lasso,
    Sparkles,
    Play,
    Pause,
    Prev,
    Next,
    Copy,
    External,
    FolderOpen,
    Pin,
    Check,
    Close,
    Right,
    More,
    Command,
    Clock,
    Return,
    Hub,
    Camera,
    Wave,
    Mark,
    Left,
    Plus,
    Trash,
    Mute,
    VolumeLow,
    Drive,
    Spacer,
    Divider,
    Stop,
    Pencil,
    Video,
    Film,
    Power,
    Lock,
    Restart,
    SignOut,
    Agents,
    Tray,
    Memo,
    Reply,
    Memory,
    Alarm,
    Timer,
    TextScan,
    Warning,
    Window,
    Shelf,
    Identifier,
    Cloud,
    CloudOff,
    Degrees,
    // What a widget shows, and what can be done with one.
    Weather,
    Calendar,
    Music,
    Vitals,
    SizeSmall,
    SizeMedium,
    SizeLarge,
    Minus,
    Resize,
    Unlock,
    Eye,
    Hide,
    Grip,
    // Prints, view changes, companions and reading.
    Characters,
    Cells,
    ViewChange,
    Marten,
    Sphere,
    Sign,
    TextSize,
    Reader,
    // The other ends of marks that move.
    Bell,
    Download,
    MicOff,
    Up,
    Down,
    // What a small optical mark is drawn as, where no other glyph says it.
    Record,
    Chip,
    // The places of Files.
    House,
    Eject,
    // What is done with files.
    Cut,
    Paste,
    Share,
}
impl Glyph {
    /// The mark of a kind of widget, the same on every surface.
    pub fn of_widget(kind: WidgetKind) -> Self {
        match kind {
            WidgetKind::Clock => Self::Clock,
            WidgetKind::Weather => Self::Weather,
            WidgetKind::Calendar => Self::Calendar,
            WidgetKind::Timer => Self::Timer,
            WidgetKind::Media => Self::Music,
            WidgetKind::System => Self::Vitals,
            WidgetKind::Battery => Self::Battery,
            WidgetKind::Storage => Self::Drive,
            WidgetKind::Agents => Self::Agents,
            WidgetKind::Notes => Self::Memo,
        }
    }
    pub fn of_size(size: WidgetSize) -> Self {
        match size {
            WidgetSize::Small => Self::SizeSmall,
            WidgetSize::Medium => Self::SizeMedium,
            WidgetSize::Large => Self::SizeLarge,
        }
    }
    pub fn of_companion(who: Companion) -> Self {
        match who {
            Companion::Marten => Self::Marten,
            Companion::Sphere => Self::Sphere,
            Companion::Sign => Self::Sign,
        }
    }
    /// Every mark of the family, in the order above.
    #[rustfmt::skip]
    pub const ALL: &'static [Self] = &[
        Self::Gear, Self::Wifi, Self::Bluetooth, Self::Sun, Self::Moon, Self::Night,
        Self::BellOff, Self::Airplane, Self::Volume, Self::Headphones, Self::Ethernet,
        Self::Mic, Self::Display, Self::DisplayOff, Self::Keyboard, Self::Network,
        Self::Shield, Self::Battery, Self::Sliders, Self::Grid, Self::Folder, Self::File,
        Self::Image, Self::Code, Self::Terminal, Self::Search, Self::Lasso, Self::Sparkles,
        Self::Play, Self::Pause, Self::Prev, Self::Next, Self::Copy, Self::External,
        Self::FolderOpen, Self::Pin, Self::Check, Self::Close, Self::Right, Self::More,
        Self::Command, Self::Clock, Self::Return, Self::Hub, Self::Camera, Self::Wave,
        Self::Mark, Self::Left, Self::Plus, Self::Trash, Self::Mute, Self::VolumeLow,
        Self::Drive, Self::Spacer, Self::Divider, Self::Stop, Self::Pencil, Self::Video,
        Self::Film, Self::Power, Self::Lock, Self::Restart, Self::SignOut, Self::Agents,
        Self::Tray, Self::Memo, Self::Reply, Self::Memory, Self::Alarm, Self::Timer,
        Self::TextScan, Self::Warning, Self::Window, Self::Shelf, Self::Identifier,
        Self::Cloud, Self::CloudOff, Self::Degrees, Self::Weather, Self::Calendar,
        Self::Music, Self::Vitals, Self::SizeSmall, Self::SizeMedium, Self::SizeLarge,
        Self::Minus, Self::Resize, Self::Unlock, Self::Eye, Self::Hide, Self::Grip,
        Self::Characters, Self::Cells, Self::ViewChange, Self::Marten, Self::Sphere,
        Self::Sign, Self::TextSize, Self::Reader, Self::Bell, Self::Download, Self::MicOff,
        Self::Up, Self::Down, Self::Record, Self::Chip, Self::House, Self::Eject,
        Self::Cut, Self::Paste, Self::Share,
    ];
}
impl Canvas<'_> {
    /// Draw one mark of the family in `n`. It is set on whole pixels, or
    /// drawn as it stands where the canvas is turned or grown. Outlines are
    /// built once and kept with the renderer, so a warmed glyph allocates
    /// nothing.
    pub fn glyph(&self, g: Glyph, x: f32, y: f32, size: f32, n: u32) {
        self.glyph_seated(g, x, y, size, n, false)
    }
    /// `free` draws it as it stands on a canvas that is only moved too, for
    /// a mark that is growing with what holds it.
    fn glyph_seated(&self, g: Glyph, x: f32, y: f32, size: f32, n: u32, free: bool) {
        let seat = self.glyph_seat(g, x, y, size, free);
        let (frame, own) = family::parts(g, seat.size);
        self.local(seat.at.0, seat.at.1, seat.scale, || {
            for (i, part) in frame.iter().chain(own).enumerate() {
                self.glyph_part(part, &seat.fit, seat.key + i as u32, n)
            }
        })
    }
    /// Where a mark lands and how it is fitted there.
    fn glyph_seat(&self, g: Glyph, x: f32, y: f32, size: f32, free: bool) -> GlyphSeat {
        let mut m = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut m) }
        let pixels = size / self.px;
        let whole = pixels.round();
        let still = m.M11 == 1. && m.M22 == 1. && m.M12 == 0. && m.M21 == 0.;
        if free || !still || !(8. ..=96.).contains(&whole) {
            let small = u32::from(family::is_small(g, size));
            let mut fit = fit::Fit::free(fit::GRID);
            fit.stroke = fit::weight(size);
            return GlyphSeat {
                at: (x, y),
                scale: size / fit::GRID,
                size,
                fit,
                key: 0x2000_0000 | small << 12 | (g as u32) << 5,
            };
        }
        let fit = fitted(g, whole);
        // The middle of the mark keeps the place it was asked for in.
        let set = |v: f32, moved: f32, shift: f32| {
            (((v + moved) / self.px + (pixels - whole) / 2.).round() + shift) * self.px - moved
        };
        GlyphSeat {
            at: (set(x, m.M31, fit.shift.0), set(y, m.M32, fit.shift.1)),
            scale: self.px,
            size: whole,
            fit,
            key: 0x4000_0000 | (g as u32) << 12 | (whole as u32) << 5,
        }
    }
    fn glyph_part(&self, part: &family::Part, fit: &fit::Fit, key: u32, n: u32) {
        use family::Part::*;
        /// Hands over the steps of a path and says where it starts.
        type Trace<'a> = &'a dyn Fn(&mut dyn FnMut(Path)) -> (f32, f32);
        let (k, stroke) = (fit.k, fit.stroke);
        let sides = |x: f32, y: f32, w: f32, h: f32| {
            let ((l, t), (r, b)) = (fit.at((x, y)), fit.at((x + w, y + h)));
            (l, t, r - l, b - t)
        };
        let kept = |build: Trace, closed: bool| {
            self.cached(key, || {
                // On the stack, so not even the first draw takes memory.
                let mut path = [Path::Line(0., 0.); 72];
                let mut len = 0;
                let (x, y) = build(&mut |step| {
                    path[len] = step;
                    len += 1
                });
                self.outline(x, y, &path[..len], closed)
            })
        };
        let figure = |points: &[(f32, f32)], r: f32, closed: bool| {
            kept(
                &|path| {
                    let mut set = [(0., 0.); 32];
                    for (to, p) in set.iter_mut().zip(points) {
                        *to = fit.at(*p)
                    }
                    family::soften(&set[..points.len()], r * k, closed, path)
                },
                closed,
            )
        };
        let (shape, tone, solid) = match *part {
            Pane(x, y, w, h, r) => {
                let (x, y, w, h) = sides(x, y, w, h);
                self.fill(x, y, w, h, r * k, n, TONE);
                return self.ring(x, y, w, h, r * k, n, 1., stroke);
            }
            Oval(x, y, rx, ry, tone) => {
                let (l, t, w, h) = sides(x - rx, y - ry, 2. * rx, 2. * ry);
                let (x, y, rx, ry) = (l + w / 2., t + h / 2., w / 2., h / 2.);
                if tone {
                    self.disc(x, y, rx, ry, n, TONE)
                }
                return self.circle(x, y, rx, ry, n, 1., stroke);
            }
            Dot(x, y, r) => {
                let (x, y, r) = fit.dot(x, y, r);
                if r < 1.25 && !fit.is_free() {
                    return self.fill(x - r, y - r, 2. * r, 2. * r, 0., n, 1.);
                }
                return self.disc(x, y, r, r, n, 1.);
            }
            Block(x, y, w, h, r) => {
                let (x, y, w, h) = sides(x, y, w, h);
                return self.fill(x, y, w, h, (r * k).min(w / 2.).min(h / 2.), n, 1.);
            }
            Comb(x, y, pitch, wide, tall) => {
                return fit.comb((x, y), pitch, wide, tall, |(x, y, w, h)| {
                    self.fill(x, y, w, h, (1.7 * k).min(w / 2.), n, 1.)
                })
            }
            Points(x, y, across, down, r, cols, rows) => {
                return fit.points((x, y), (across, down), r, cols, rows, |x, y, d| {
                    // Two pixels are square, and round corners grey them.
                    let r = if d < 2.5 && !fit.is_free() {
                        0.
                    } else {
                        d / 2.
                    };
                    self.fill(x, y, d, d, r, n, 1.)
                });
            }
            Mesh(x, y, pitch, side, rows) => {
                return fit.mesh((x, y), pitch, side, rows, |x, y, d, filled| {
                    let r = d * 0.22;
                    if filled {
                        return self.fill(x, y, d, d, r, n, 1.);
                    }
                    let line = stroke.min(d / 3.).max(self.px.min(1.));
                    let line = if fit.is_free() { line } else { line.round() };
                    self.ring(
                        x + line / 2.,
                        y + line / 2.,
                        d - line,
                        d - line,
                        r,
                        n,
                        1.,
                        line,
                    )
                });
            }
            Body(points, r) => (figure(points, r, true), true, false),
            Run(points, r) => (figure(points, r, false), false, false),
            Solid(points, r) => (figure(points, r, true), false, true),
            Arc(x, y, r, from, to) => (
                kept(
                    &|path| {
                        let circle = fit.arc((x, y, r), from, to);
                        family::arc(circle, from, to, path)
                    },
                    false,
                ),
                false,
                false,
            ),
            Drawn(x, y, steps, closed) => (
                kept(
                    &|path| {
                        steps.iter().for_each(|s| path(fit.path(*s)));
                        fit.at((x, y))
                    },
                    closed,
                ),
                closed,
                false,
            ),
            Full(x, y, steps) => (
                kept(
                    &|path| {
                        steps.iter().for_each(|s| path(fit.path(*s)));
                        fit.at((x, y))
                    },
                    true,
                ),
                false,
                true,
            ),
            Star(x, y, r) => (
                kept(
                    &|path| {
                        let (x, y, r) = fit.star(x, y, r);
                        let (start, steps) = family::star(x, y, r);
                        steps.into_iter().for_each(path);
                        start
                    },
                    true,
                ),
                false,
                true,
            ),
        };
        let Some(shape) = shape else { return };
        if tone {
            self.solid(&shape, n, TONE, 0.)
        }
        self.solid(&shape, n, 1., if solid { 0. } else { stroke })
    }
}
struct GlyphSeat {
    at: (f32, f32),
    /// Canvas units to one unit of the fit.
    scale: f32,
    /// The size the drawing is chosen by.
    size: f32,
    fit: fit::Fit,
    /// Where its outlines are kept. Each part takes the next one.
    key: u32,
}
/// A mark fitted to a whole number of pixels, worked out once for each.
fn fitted(g: Glyph, size: f32) -> fit::Fit {
    thread_local! {
        // Room for more than a desktop shows, so a new one takes no memory.
        static FITS: RefCell<HashMap<(Glyph, u8), fit::Fit>> =
            RefCell::new(HashMap::with_capacity(400));
    }
    FITS.with_borrow_mut(|fits| {
        *fits.entry((g, size as u8)).or_insert_with(|| {
            let (frame, own) = family::parts(family::basis(g), size);
            fit::Fit::new(frame.iter().chain(own), size)
        })
    })
}
/// The breath of tone inside a mark's main body.
const TONE: f32 = 0.15;
/// How light a colour reads, 0 to 1, close enough to choose an ink on it.
fn luminance(n: u32) -> f32 {
    let part = |shift: u32| ((n >> shift & 0xff) as f32 / 255.).powf(2.2);
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

mod family;
mod fit;
mod moving;
mod plates;
#[cfg(test)]
mod settings;
#[cfg(test)]
pub(crate) mod sheets;
mod small;
mod tiles;
pub use moving::{Manner, Moving, World};
use plates::*;
use std::ops::Range;
pub(crate) use tiles::ToolFinish;

type Stops = &'static [(f32, u32, f32)];
#[derive(Clone, Copy)]
enum Paint {
    Clear,
    Solid(u32),
    FacetEdge,
    Linear(f32, f32, Stops),
    Radial(f32, f32, f32, Stops),
}
enum Geometry {
    Figure(f32, f32, &'static [Path], bool),
    Rect(f32, f32, f32, f32, f32),
    Ellipse(f32, f32, f32, f32),
}
struct Plate(Geometry, Paint, Paint, f32, f32);
pub(super) const VIOLET_FINISH: [u32; 5] = [0x997bff, 0xd7cdff, 0xaaeeff, 0x5334b8, 0xffc8db];
impl Renderer {
    pub fn set_icon_accent(&self, accent: Accent) {
        let ramp = accent.ramp();
        let finish = match ramp.live {
            0x649ee8 => [0x649ee8, 0xcaf2ff, 0xe4ffff, 0x254992, 0xa2b1ff],
            0xe19a51 => [0xe19a51, 0xffe5b2, 0xfffded, 0x964521, 0xec8870],
            0x7862e3 => [0x7862e3, 0xded8ff, 0xb8faff, 0x373286, 0xfdb2cf],
            0xed85b5 => [0xed85b5, 0xffd6e6, 0xadf3ff, 0x903773, 0xd099ff],
            _ if accent == Accent::default() || ramp.live == 0x997bff => VIOLET_FINISH,
            _ => [ramp.live, ramp.pale, 0xaaeeff, ramp.deep, 0xffc8db],
        };
        self.finish.set(finish)
    }
}

pub(super) struct Cut(Shape, D2D_RECT_F);

pub(super) fn prewarm(renderer: &Renderer) -> Result<Vec<Cut>> {
    PLATES
        .iter()
        .map(|p| {
            let geometry = match p.0 {
                Geometry::Figure(x, y, path, closed) => renderer.figure(x, y, path, closed),
                Geometry::Rect(x, y, w, h, r) => {
                    renderer.geometry(&Outline::Round { x, y, w, h, r }, true)
                }
                Geometry::Ellipse(x, y, rx, ry) => unsafe {
                    Some(
                        renderer
                            .factory
                            .CreateEllipseGeometry(&D2D1_ELLIPSE {
                                point: pt(x, y),
                                radiusX: rx,
                                radiusY: ry,
                            })?
                            .cast()?,
                    )
                },
            }
            .ok_or_else(windows::core::Error::from_thread)?;
            let bounds = unsafe { geometry.GetBounds(None)? };
            Ok(Cut(Shape(geometry), bounds))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brand {
    GitHub,
    Gmail,
    Context7,
    Slack,
    Discord,
    Linear,
    Notion,
    Calendar,
    CustomMcp,
    Claude,
    Codex,
    OpenCode,
    Kiro,
    Cursor,
    T3Code,
    Orca,
}
impl From<AgentHarness> for Brand {
    fn from(h: AgentHarness) -> Self {
        match h {
            AgentHarness::Claude => Self::Claude,
            AgentHarness::Codex => Self::Codex,
            AgentHarness::OpenCode => Self::OpenCode,
            AgentHarness::Kiro => Self::Kiro,
            AgentHarness::Cursor => Self::Cursor,
        }
    }
}
impl From<Option<platform_win::preferences::ConnectorPreset>> for Brand {
    fn from(p: Option<platform_win::preferences::ConnectorPreset>) -> Self {
        use platform_win::preferences::ConnectorPreset::*;
        match p {
            Some(GitHub) => Self::GitHub,
            Some(Gmail) => Self::Gmail,
            Some(Context7) => Self::Context7,
            Some(Slack) => Self::Slack,
            Some(Discord) => Self::Discord,
            Some(Linear) => Self::Linear,
            Some(Notion) => Self::Notion,
            Some(Calendar) => Self::Calendar,
            None => Self::CustomMcp,
        }
    }
}
#[derive(Clone, Copy)]
pub enum Mark {
    FocusEye,
    Guard,
    OnDevice,
    Cloud,
    Quill,
    Dictation([f32; 5]),
    Ask(f32),
    Web(f32),
    Reply(f32),
    Recording { elapsed: f32, live: bool },
    Clip(f32),
    Ears(Option<f32>),
}
pub const REST_BANDS: [f32; 5] = [0.37, 0.76, 1.12, 0.64, 0.41];

/// The play target and its drawing share the same 9 px mono character advance.
pub fn clip_width(time: &str) -> f32 {
    (time.len() as f32 * 5.4 + 20.).max(44.)
}

impl Canvas<'_> {
    // Target-bound brushes are shared across all poses. Positions and opacity
    // move, while gradient stops and geometry stay fixed.
    fn optic_color(&self, n: u32) -> u32 {
        let palette = self.r.finish.get();
        match n {
            0x997bff => palette[0],
            0xd7cdff => palette[1],
            0xaaeeff => palette[2],
            0x5334b8 => palette[3],
            0xffc8db => palette[4],
            _ => n,
        }
    }
    fn optic_stops<'a>(
        &self,
        stops: Stops,
        mapped: &'a mut [(f32, u32, f32); 7],
    ) -> &'a [(f32, u32, f32)] {
        if self.r.finish.get() == VIOLET_FINISH {
            return stops;
        }
        for (s, &(t, n, a)) in mapped.iter_mut().zip(stops) {
            *s = (t, self.optic_color(n), a)
        }
        &mapped[..stops.len()]
    }
    fn prepare_optics(&self) {
        let finish = Some(self.r.finish.get());
        if self.res.borrow().optics_ready == finish {
            return;
        }
        let mut mapped = [(0., 0, 0.); 7];
        for p in PLATES {
            for paint in [p.1, p.2] {
                match paint {
                    Paint::Linear(_, _, stops) => {
                        self.linear_brush(
                            (0., 0.),
                            (1., 1.),
                            self.optic_stops(stops, &mut mapped),
                            1.,
                        );
                    }
                    Paint::Radial(_, _, _, stops) => {
                        self.radial_brush(
                            (0., 0.),
                            (1., 1.),
                            self.optic_stops(stops, &mut mapped),
                            1.,
                        );
                    }
                    _ => {}
                }
            }
        }
        self.res.borrow_mut().optics_ready = finish;
    }
    fn cut(&self, range: Range<usize>) {
        let mut mapped = [(0., 0, 0.); 7];
        for i in range {
            let Cut(shape, b) = &self.r.optics[i];
            let Plate(_, fill, edge, width, a) = PLATES[i];
            let (w, h) = ((b.right - b.left).max(0.01), (b.bottom - b.top).max(0.01));
            for (paint, stroke) in [(fill, 0.), (edge, width)] {
                match paint {
                    Paint::Clear => (),
                    Paint::FacetEdge => self.solid(shape, 0xfcf8ff, 0.4, stroke),
                    Paint::Solid(n) => self.solid(shape, self.optic_color(n), a, stroke),
                    Paint::Linear(x, y, s) => self.lit(
                        shape,
                        (b.left, b.top),
                        (b.left + x * w, b.top + y * h),
                        self.optic_stops(s, &mut mapped),
                        a,
                        stroke,
                    ),
                    Paint::Radial(x, y, r, s) => self.lit_radial(
                        shape,
                        (b.left + x * w, b.top + y * h),
                        (r * w, r * h),
                        self.optic_stops(s, &mut mapped),
                        a,
                    ),
                }
            }
        }
    }
    fn filament(&self, x: f32, y: f32, sy: f32, range: Range<usize>) {
        self.local(x, y, 1., || {
            self.stretch(0., 0., 1., sy.max(0.12), || self.cut(range))
        })
    }
    /// A provider's own mark on a neutral tile of the tool family. A small
    /// tile gives more of itself to the mark.
    pub fn brand(&self, brand: Brand, x: f32, y: f32, size: f32) {
        let _scope = self.own_colours();
        self.prepare_optics();
        let (x, y) = self.brand_tile(x, y, size);
        let share = (1.42 - size / self.px * 0.0106).clamp(1.06, 1.25);
        let inset = 50. * (1. - share);
        self.local(x, y, size / 100., || {
            let logo = match brand {
                Brand::Claude => LOGO_CLAUDE,
                Brand::Codex => LOGO_CODEX,
                Brand::OpenCode => LOGO_OPENCODE,
                Brand::Kiro => LOGO_KIRO,
                Brand::Cursor => LOGO_CURSOR,
                Brand::T3Code => LOGO_T3CODE,
                Brand::Orca => LOGO_ORCA,
                Brand::GitHub => LOGO_GITHUB,
                Brand::Gmail => LOGO_GMAIL,
                Brand::Context7 => LOGO_CONTEXT7,
                Brand::Slack => LOGO_SLACK,
                Brand::Discord => LOGO_DISCORD,
                Brand::Linear => LOGO_LINEAR,
                Brand::Notion => LOGO_NOTION,
                Brand::Calendar => LOGO_CALENDAR,
                Brand::CustomMcp => LOGO_CUSTOMMCP,
            };
            self.local(inset, inset, share, || self.cut(logo))
        })
    }
    /// Time is absent at rest or with reduced motion. Quiet suppresses the beacon aura.
    pub fn emblem(
        &self,
        state: AgentStatus,
        x: f32,
        y: f32,
        size: f32,
        time: Option<f32>,
        quiet: bool,
    ) {
        if self.is_small(size) {
            return self.small_emblem(state, (x, y, size), time, quiet);
        }
        let _scope = self.own_colours();
        self.prepare_optics();
        self.local(x, y, size / 100., || match state {
            AgentStatus::Working => {
                self.cut(ORBIT_SOCKET);
                self.rotated(time.unwrap_or_default() * 360. / 2.9, 50., 50., || {
                    self.cut(ORBIT_VANE);
                    self.rotated(180., 50., 50., || self.cut(ORBIT_VANE));
                    self.cut(ORBIT_SPARK)
                });
            }
            AgentStatus::Waiting => {
                if !quiet {
                    self.fade(
                        0.22 + time.map_or(0., |t| 0.11 * (t * std::f32::consts::TAU / 3.6).sin()),
                        || self.cut(WAIT_HEAT),
                    )
                }
                self.cut(WAITING_RIM);
                self.cut(WAITING_SIGN)
            }
            AgentStatus::Completed => {
                if let Some(t) = time.filter(|t| *t < 0.78) {
                    self.fade(0.5 * (1. - t / 0.78), || self.cut(DONE_FLASH))
                }
                self.cut(COMPLETED_RIM);
                self.cut(COMPLETED_SIGN)
            }
            AgentStatus::Error => {
                self.cut(ERROR_RIM);
                self.cut(ERROR_SIGN)
            }
        })
    }
    pub fn mark(&self, mark: Mark, x: f32, y: f32, size: f32) {
        if self.is_small(size) {
            return self.small_mark(mark, (x, y, size));
        }
        let light = self.is_pale();
        let _scope = self.own_colours();
        self.prepare_optics();
        self.local(x, y, size / 100., || match mark {
            Mark::FocusEye => self.cut(FOCUS_EYE),
            Mark::Guard => self.cut(GUARD),
            Mark::OnDevice => self.cut(ON_DEVICE),
            Mark::Quill => self.cut(QUILL),
            Mark::Cloud => self.local(0., 15., 1., || {
                self.solid(&self.r.optics[CLOUD.start].0, 0x252040, 1., 9.);
                self.cut(CLOUD)
            }),
            Mark::Dictation(bands) => {
                self.cut(CAPSULE_PLATE);
                for (i, h) in bands.into_iter().enumerate() {
                    self.filament(22. + 14. * i as f32, 50., h, FILAMENT_PLATE)
                }
                self.cut(CAPSULE_LIP_PLATE)
            }
            Mark::Ask(q) => {
                self.cut(PRISM_GLOW_PLATE);
                for sign in [1., -1.] {
                    self.stretch(50., 50., sign, 1., || {
                        self.local(5. - 8. * q, 0., 1., || {
                            if light {
                                for i in PETALS_PLATE {
                                    self.solid(&self.r.optics[i].0, 0x5334b8, 1., 4.);
                                }
                            }
                            self.fade(0.65 + 0.33 * q, || self.cut(PETALS_PLATE))
                        })
                    })
                }
                self.cut(PRISM_PLATE);
                self.fade(0.44 + 0.5 * q, || {
                    self.local(0., 6. * q, 1., || self.cut(GLEAM_PLATE))
                })
            }
            Mark::Web(angle) => {
                self.cut(ORBIT_PLATE);
                self.rotated(-26., 50., 50., || self.cut(ORBIT_BACK_PLATE));
                self.cut(SPHERE_PLATE);
                self.rotated(19., 50., 50., || self.cut(MERIDIANS_PLATE));
                self.rotated(angle, 50., 50., || self.cut(RADAR_PLATE));
                self.rotated(-26., 50., 50., || self.cut(ORBIT_FRONT_PLATE));
                self.cut(POLAR_GLINT_PLATE)
            }
            Mark::Reply(q) => {
                let pulse = (q * std::f32::consts::PI).sin();
                self.fade(0.41 + 0.54 * pulse, || self.cut(HALO_PLATE));
                self.cut(JEWEL_PLATE);
                self.fade(0.12 + 0.6 * pulse, || {
                    self.local(-14. + 23. * q, 0., 1., || self.cut(CAUSTIC_PLATE))
                });
                self.cut(CROWN_PLATE)
            }
            Mark::Recording { elapsed, live } => {
                let lock = if live {
                    (1. - elapsed * 2.8).max(0.)
                } else {
                    0.
                };
                let breath = if live {
                    (elapsed * std::f32::consts::PI).sin()
                } else {
                    0.
                };
                self.cut(BARREL_PLATE);
                for i in 0..60 {
                    self.rotated(i as f32 * 6., 50., 50., || {
                        self.cut(if i % 5 == 0 {
                            MINUTE_PLATE
                        } else {
                            SECOND_PLATE
                        })
                    })
                }
                self.cut(SHUTTER_PLATE);
                for i in 0..6 {
                    self.rotated(i as f32 * 60., 50., 50., || {
                        self.rotated(-5. * lock + 1.55 * breath, 50., 13.6, || {
                            self.cut(BLADE_PLATE)
                        })
                    })
                }
                self.cut(BEVEL_PLATE);
                self.fade(0.89 + 0.1 * breath, || self.cut(TALLY_PLATE));
                self.rotated(
                    if live { (elapsed % 60.) * 6. } else { 84. },
                    50.,
                    50.,
                    || self.cut(SWEEP_PLATE),
                );
                self.cut(ARC_PLATE)
            }
            Mark::Clip(amp) => {
                self.cut(FRAME_PLATE);
                self.cut(BRACKET_PLATE);
                self.rotated(180., 50., 50., || self.cut(BRACKET_PLATE));
                self.fade(0.42 + 0.56 * amp, || self.cut(BLOOM_PLATE));
                self.local(25., 23., 0.54, || self.cut(PLAY_PLATE));
                self.cut(FILM_LIP_PLATE)
            }
            Mark::Ears(time) => {
                for (i, rest) in REST_BANDS.into_iter().enumerate() {
                    let m = i as f32;
                    let h = time.map_or(rest, |t| {
                        0.78 + 0.36 * (m * 1.4 + t * 6.4).sin() + 0.28 * (t * 8. + m * 0.8).sin()
                    });
                    if light {
                        self.fill(
                            9. + m * 17.,
                            50. - 27. * h - 1.,
                            12.,
                            54. * h + 2.,
                            6.,
                            0x5334b8,
                            1.,
                        )
                    }
                    self.filament(15. + 17. * m, 50., h, BAND_PLATE)
                }
            }
        })
    }
    /// Right-aligned, variable-width tabular timecode, with one glint per hover.
    pub fn clip_mark(&self, right: f32, y: f32, time: &str, scale: f32, sheen: f32) {
        let _scope = self.own_colours();
        self.prepare_optics();
        let width = clip_width(time);
        self.local(right - width * scale, y, scale, || {
            self.stretch(0., 0., width / 44., 1., || self.cut(BADGE_PLATE));
            self.local(3.3, 2.5, 0.09, || {
                self.cut(RUBY_PLATE);
                self.cut(PLAY_PLATE.end - 1..PLAY_PLATE.end)
            });
            self.text(time, 15., 7., width - 16., 9., 2, 0xfff8ff);
            if sheen > 0. && sheen < 1. {
                self.fade((sheen * std::f32::consts::PI).sin(), || {
                    self.local((width - 20.) * sheen, 0., 1., || self.cut(SHEEN_PLATE))
                })
            }
        })
    }
    pub fn taskbar_sync(&self, x: f32, y: f32, size: f32) {
        let _scope = self.own_colours();
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            self.cut(SYNC_ARC);
            self.rotated(180., 50., 50., || self.cut(SYNC_ARC));
            self.cut(SYNC_ROW)
        })
    }
    pub fn timepiece(&self, x: f32, y: f32, size: f32, move_left: Option<bool>) {
        let _scope = self.own_colours();
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            if let Some(left) = move_left {
                self.local(if left { 25. } else { 0. }, 12.5, 0.75, || self.cut(DIAL));
                self.local(if left { -36. } else { 36. }, 0., 1., || {
                    self.rotated(if left { 0. } else { 180. }, 50., 50., || self.cut(SIDE))
                })
            } else {
                self.cut(DIAL)
            }
        })
    }
    pub fn weather(&self, sky: WeatherSky, x: f32, y: f32, size: f32, amp: f32, t: f32) {
        self.weather_mark(sky, x, y, size, amp, t, 0.)
    }
    /// The same optics at instrument and card sizes. Keep the weather
    /// colours fixed. The metal rim and reflected sky pick up the accent.
    pub fn weather_mark(
        &self,
        sky: WeatherSky,
        x: f32,
        y: f32,
        size: f32,
        amp: f32,
        t: f32,
        dither: f32,
    ) {
        use WeatherSky::*;
        if self.is_small(size) {
            return self.small_sky(sky, (x, y, size), amp, t);
        }
        let paper = self.is_pale();
        let _scope = self.own_colours();
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            let amp = amp.clamp(0., 1.);
            let drift = (t * 3.).sin() * amp;
            let edge = |part: Range<usize>, color, width| {
                if paper {
                    self.solid(&self.r.optics[part.start].0, color, 0.68, width);
                }
            };
            // Stagger the points inside the shaded half of the plate. The
            // clear strip above them keeps the highlight legible at 17 px.
            let grain = |cx: f32, bottom: f32, rows: &[i32], ink| {
                if dither > 0. {
                    for (row, &count) in rows.iter().enumerate() {
                        let y = bottom - row as f32 * 7.;
                        for col in 0..count {
                            let x = cx + (2 * col + 1 - count) as f32 * 3.75;
                            self.dot(x, y, 2.65 - row as f32 * 0.45, ink, dither * 0.86);
                        }
                    }
                }
            };
            let sun = || {
                self.glow(
                    50.,
                    50.,
                    49.,
                    49.,
                    0xff9f26,
                    if paper { 0.13 } else { 0.36 },
                );
                for i in 0..12 {
                    self.rotated(30. * i as f32 + amp * 15. + drift * 4., 50., 50., || {
                        let ray = || {
                            edge(RAY, 0xae5009, 3.8);
                            self.cut(RAY);
                        };
                        if i % 2 == 0 {
                            ray()
                        } else {
                            self.stretch(50., 19., 0.83, 0.62, ray)
                        }
                    });
                }
                edge(SUN, 0xb64b06, 6.);
                self.cut(SUN);
                self.circle(50., 50., 23., 23., 0xfff4bd, 0.7, 1.2);
                grain(50., 67., &[4, 5, 6, 5], 0x913600);
            };
            let moon = || {
                self.rotated(-7. * amp, 50., 50., || {
                    edge(CRESCENT, 0x393277, 6.);
                    self.cut(CRESCENT);
                    grain(44., 80., &[3, 4, 5, 4], 0x202456);
                });
                let star = || {
                    edge(STAR, 0x48448b, 5.);
                    self.cut(STAR);
                };
                self.local(69., 25., 1. + drift * 0.13, star);
                self.local(85., 42., 0.52, star);
            };
            match sky {
                ClearDay => sun(),
                ClearNight => moon(),
                _ => {
                    let (a, b, k) = match sky {
                        PartlyCloudy => {
                            self.local(33., 2., 0.64, sun);
                            (1., 33., 0.89)
                        }
                        PartlyCloudyNight => {
                            self.local(30., -1., 0.69, moon);
                            (1., 33., 0.89)
                        }
                        Cloudy => {
                            self.local(27., 8., 0.71, || self.cut(CLOUD));
                            (0., 26., 0.92)
                        }
                        _ => (3., -1., 0.94),
                    };
                    self.local(a + drift * 2., b, k, || {
                        self.solid(
                            &self.r.optics[CLOUD.start].0,
                            0x243151,
                            if paper { 0.7 } else { 0.46 },
                            5.8,
                        );
                        self.cut(CLOUD);
                        grain(50., 55., &[9, 10, 9, 6], 0x1c3064);
                    });
                    match sky {
                        Rain => {
                            for (i, x) in [27., 50., 73.].into_iter().enumerate() {
                                self.local(
                                    x,
                                    79. + (i % 2) as f32 * 6.
                                        + amp * 2. * (5. * t + i as f32).sin(),
                                    1.,
                                    || {
                                        edge(DROP, 0x144d93, 5.5);
                                        self.cut(DROP);
                                    },
                                );
                            }
                        }
                        Storm => self.local(0., drift * 2., 1., || {
                            self.solid(&self.r.optics[BOLT.start].0, 0x713512, 0.76, 5.5);
                            self.cut(BOLT);
                        }),
                        Snow => {
                            // Three flakes at three distances. Each sinks and
                            // turns by its own size.
                            for (x, y, near) in [(26., 75., 0.84), (53., 85., 1.), (78., 74., 0.7)]
                            {
                                self.local(x, y + drift * 3. * near, near, || {
                                    if paper {
                                        for i in 0..3 {
                                            self.rotated(i as f32 * 60. + amp * 25., 0., 0., || {
                                                edge(CRYSTAL, 0x31568f, 3.5);
                                            })
                                        }
                                    }
                                    for i in 0..3 {
                                        self.rotated(i as f32 * 60. + amp * 25., 0., 0., || {
                                            self.cut(CRYSTAL)
                                        })
                                    }
                                })
                            }
                        }
                        Fog => {
                            let mist = || {
                                edge(MIST, 0x364665, 4.5);
                                self.cut(MIST);
                            };
                            // Sheets that thin as they fall away below.
                            self.local(7. + drift * 6., 67., 1., mist);
                            self.fade(0.86, || self.local(27. - drift * 6., 80., 0.86, mist));
                            self.fade(0.66, || self.local(17. + drift * 4., 92., 0.6, mist));
                        }
                        _ => {}
                    }
                }
            }
        })
    }
}
#[test]
fn suite_tiles_differ_and_carry_no_bright_ring() {
    let (r, _) = headless(64, 64).unwrap();
    let paint = |i: usize, amp: f32| {
        r.snapshot(64., 64., 1., |c| c.suite_pose(i, 0., 0., 64., amp, 0., 1.))
            .unwrap()
            .pixels
    };
    let rest: Vec<_> = (0..4).map(|i| paint(i, 0.)).collect();
    for (i, tile) in rest.iter().enumerate() {
        // A pose repeats exactly, hover still moves the glyph, and no two
        // tools share a picture.
        assert!(*tile == paint(i, 0.) && *tile != paint(i, 1.), "{i}");
        assert!(rest[i + 1..].iter().all(|other| other != tile), "{i}");
        // The edge is lit where the light falls, along the top. Half way
        // down either side it stays dark, where a ring would be bright.
        let light =
            |x: usize, y: usize| tile[(y * 64 + x) * 4..][..3].iter().copied().max().unwrap();
        let top = (0..3).map(|y| light(22, y)).max().unwrap();
        let right = (61..64).map(|x| light(x, 30)).max().unwrap();
        let left = (0..3).map(|x| light(x, 46)).max().unwrap();
        assert!(
            top > 80 && right < 56 && left < 56,
            "{i}: {top} {right} {left}"
        )
    }
    // Every tile follows the accent, the parts painted here included.
    r.set_icon_accent(Accent::from_rgb(0xed85b5));
    for (i, tile) in rest.iter().enumerate() {
        assert!(*tile != paint(i, 0.), "{i}")
    }
}
