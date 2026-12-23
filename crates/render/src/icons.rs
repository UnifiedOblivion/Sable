use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
}
impl Canvas<'_> {
    /// Draw one mark of the family in `n`. Outlines are built once and kept
    /// with the renderer, so a warmed glyph allocates nothing.
    pub fn glyph(&self, g: Glyph, x: f32, y: f32, size: f32, n: u32) {
        use family::Part::*;
        // 1.5 px at 20 px. Small marks gain a little weight and large ones
        // lose a little, so the set keeps one colour across its sizes.
        let stroke = (1.8 * (size.max(1.) / 20.).powf(-0.15)).clamp(1.4, 2.1);
        let (frame, own) = family::parts(g);
        let kept = |i: usize, build: &dyn Fn() -> ((f32, f32), Vec<Path>), closed: bool| {
            self.cached(0x1000 + (g as u32) * 32 + i as u32, || {
                let ((x, y), path) = build();
                self.outline(x, y, &path, closed)
            })
        };
        self.local(x, y, size / 24., || {
            for (i, part) in frame.iter().chain(own).enumerate() {
                let (shape, tone, solid) = match *part {
                    Pane(x, y, w, h, r) => {
                        self.fill(x, y, w, h, r, n, TONE);
                        self.ring(x, y, w, h, r, n, 1., stroke);
                        continue;
                    }
                    Oval(x, y, rx, ry, tone) => {
                        if tone {
                            self.disc(x, y, rx, ry, n, TONE)
                        }
                        self.circle(x, y, rx, ry, n, 1., stroke);
                        continue;
                    }
                    Dot(x, y, r) => {
                        self.disc(x, y, r, r, n, 1.);
                        continue;
                    }
                    Block(x, y, w, h, r) => {
                        self.fill(x, y, w, h, r, n, 1.);
                        continue;
                    }
                    Body(points, r) => (
                        kept(i, &|| family::soft(points, r, true), true),
                        true,
                        false,
                    ),
                    Run(points, r) => (
                        kept(i, &|| family::soft(points, r, false), false),
                        false,
                        false,
                    ),
                    Arc(x, y, r, a, b) => {
                        (kept(i, &|| family::arc(x, y, r, a, b), false), false, false)
                    }
                    Drawn(x, y, path, closed) => {
                        (kept(i, &|| ((x, y), path.to_vec()), closed), closed, false)
                    }
                    Solid(points, r) => (
                        kept(i, &|| family::soft(points, r, true), true),
                        false,
                        true,
                    ),
                    Star(x, y, r) => (kept(i, &|| family::star(x, y, r), true), false, true),
                };
                let Some(shape) = shape else { continue };
                if tone {
                    self.solid(&shape, n, TONE, 0.)
                }
                self.solid(&shape, n, 1., if solid { 0. } else { stroke })
            }
        })
    }
}
/// The breath of tone inside a mark's main body.
const TONE: f32 = 0.15;
/// How light a colour reads, 0 to 1, close enough to choose an ink on it.
fn luminance(n: u32) -> f32 {
    let part = |shift: u32| ((n >> shift & 0xff) as f32 / 255.).powf(2.2);
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

mod family;
mod plates;
use plates::*;
use std::ops::Range;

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
// Finishes the suite tiles are painted with directly. Their stops never
// move, so each makes one brush that every pose and size shares.
const TILE_BODY: Stops = &[(0., 0x3a3a49, 1.), (0.46, 0x1c1b28, 1.), (1., 0x0c0c13, 1.)];
const TILE_LIGHT: Stops = &[
    (0., 0xffffff, 0.6),
    (0.55, 0xffffff, 0.2),
    (1., 0xffffff, 0.07),
];
const TILE_BOUNCE: Stops = &[(0., 0xd7cdff, 0.46), (1., 0xd7cdff, 0.)];
#[rustfmt::skip]
const WAVE: Stops = &[(0., 0xaaeeff, 1.), (0.24, 0xffffff, 1.), (0.5, 0xd7cdff, 1.), (0.78, 0x997bff, 1.), (1., 0x5334b8, 1.)];
const GLASS: Stops = &[(0., 0x4c4967, 1.), (0.5, 0x1d1b2e, 1.), (1., 0x0c0b15, 1.)];
const CAUSTIC: Stops = &[
    (0., 0x997bff, 0.62),
    (0.55, 0x997bff, 0.2),
    (1., 0x997bff, 0.),
];
#[rustfmt::skip]
const LOUPE: Stops = &[(0., 0xfffff8, 1.), (0.36, 0xfffaff, 1.), (0.7, 0xd7cdff, 1.), (1., 0x997bff, 1.)];
const BORE: Stops = &[
    (0., 0x05050a, 0.8),
    (0.5, 0x05050a, 0.3),
    (1., 0xd7cdff, 0.85),
];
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
    /// Sable's small tool icons. App artwork and provider marks retain their
    /// own silhouettes. The symbol stays the same when the finish changes.
    pub fn widget_icon(&self, glyph: Glyph, x: f32, y: f32, size: f32, p: Palette, lit: bool) {
        use Glyph::*;
        let accent = p.widget_accent;
        let ink = if p.contrast || !lit || p.light {
            WHITE
        } else {
            accent
        };
        let outline = p.widget_icons == FocusIcons::Outline;
        if outline || size < 16. {
            if lit {
                self.fill(x, y, size, size, self.pill(size), ink, 0.15);
                self.ring(x, y, size, size, self.pill(size), ink, 0.8, self.px);
            }
            let w = if size < 16. { size } else { size * 0.81 };
            return self.glyph(glyph, x + (size - w) / 2., y + (size - w) / 2., w, ink);
        }
        // One hue for each kind of thing: connections blue, sound teal, light
        // and time amber, the screen indigo, files sky. The rest are Sable's
        // own and wear the accent.
        let dye = match glyph {
            Wifi | Bluetooth | Network | Ethernet | Airplane | External => 0x3d9bff,
            Volume | VolumeLow | Mute | Headphones | Mic | Wave | Agents | TextScan | Shield => {
                0x2fc9b5
            }
            Sun | Night | Clock | Timer | Alarm | Memo => 0xffb23e,
            Moon | Display | DisplayOff | BellOff | Window | Keyboard | Sliders => 0x7d86ff,
            Folder | FolderOpen | File | Image | Drive | Copy | Shelf | Tray | Search => 0x58b4ff,
            _ => accent,
        };
        let hue = if p.widget_icons == FocusIcons::Accent || lit {
            accent
        } else {
            mix(dye, accent, 0.06)
        };
        let r = self.pill(size).min(size * 0.34);
        let unit = (size / 32.).max(self.px * 0.8);
        if p.contrast {
            if lit {
                self.fill(x, y, size, size, r, WHITE, 1.);
                self.glyph(glyph, x + size * 0.16, y + size * 0.16, size * 0.68, INK);
                return;
            }
            // A magnified tile stands over the desktop, where a mark with
            // nothing behind it is lost.
            self.fill(x, y, size, size, r, INK, 1.);
            self.ring(
                x + unit,
                y + unit,
                size - 2. * unit,
                size - 2. * unit,
                r,
                WHITE,
                1.,
                unit * 1.6,
            );
            self.glyph(glyph, x + size * 0.16, y + size * 0.16, size * 0.68, WHITE);
            return;
        }
        if p.focus {
            self.fill(x, y, size, size, r, hue, if lit { 0.34 } else { 0.14 });
            self.ring(
                x,
                y,
                size,
                size,
                r,
                hue,
                if lit { 0.95 } else { 0.32 },
                unit,
            );
            let tone = if p.light {
                mix(hue, INK, 0.48)
            } else {
                mix(hue, WHITE, 0.36)
            };
            self.inked(false, || {
                self.glyph(glyph, x + size * 0.15, y + size * 0.15, size * 0.7, tone)
            });
            return;
        }
        // The opaque inlay owns its light even on pale glass. Keep the
        // reflected edge narrow so the centre reads at 18 logical pixels.
        self.inked(false, || {
            let w = size * 0.66;
            let l = x + (size - w) / 2.;
            let t = y + (size - w) / 2.;
            self.fill(x, y + unit * 0.85, size, size, r, 0x05060c, 0.4);
            if lit {
                // On: the whole tile is the light, and the mark is cut in
                // whichever ink reads against it.
                self.linear(
                    x,
                    y,
                    size,
                    size,
                    r,
                    false,
                    &[(0., mix(hue, WHITE, 0.14), 1.), (1., hue, 1.)],
                );
                self.ring(x, y, size, size, r, WHITE, 0.4, unit);
                let bright = luminance(hue) > 0.3;
                return self.glyph(glyph, l, t, w, if bright { INK } else { WHITE });
            }
            // Off: neutral graphite, so a hue never has to be darkened to mud.
            // Colour lives in the mark and in a low pool of its own light.
            self.linear(
                x,
                y,
                size,
                size,
                r,
                false,
                &[(0., 0x2e2e37, 1.), (0.5, 0x1d1d24, 1.), (1., 0x131318, 1.)],
            );
            self.radial(
                x,
                y,
                size,
                size,
                r,
                (x + size * 0.5, y + size * 1.1),
                (size * 0.85, size * 0.8),
                &[(0., hue, 0.34), (0.6, hue, 0.1), (1., hue, 0.)],
                1.,
            );
            self.ring(x, y, size, size, r, mix(hue, WHITE, 0.55), 0.2, unit);
            self.linear(
                x + r * 0.85,
                y,
                size - 1.7 * r,
                unit,
                0.,
                true,
                &[(0., WHITE, 0.), (0.4, WHITE, 0.5), (1., WHITE, 0.)],
            );
            self.glyph(glyph, l, t, w, mix(hue, WHITE, 0.42));
        });
    }
    pub fn brand(&self, brand: Brand, x: f32, y: f32, size: f32) {
        let _scope = self.own_colours();
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            self.cut(BRAND_FRAME);
            self.cut(match brand {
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
            })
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
        let _scope = self.own_colours();
        self.prepare_optics();
        let micro = size <= 20.;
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
                self.cut(if micro { WAITING_MICRO } else { WAITING_SIGN })
            }
            AgentStatus::Completed => {
                if let Some(t) = time.filter(|t| *t < 0.78) {
                    self.fade(0.5 * (1. - t / 0.78), || self.cut(DONE_FLASH))
                }
                self.cut(COMPLETED_RIM);
                self.cut(if micro {
                    COMPLETED_MICRO
                } else {
                    COMPLETED_SIGN
                })
            }
            AgentStatus::Error => {
                self.cut(ERROR_RIM);
                self.cut(if micro { ERROR_MICRO } else { ERROR_SIGN })
            }
        })
    }
    pub fn mark(&self, mark: Mark, x: f32, y: f32, size: f32) {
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
    pub fn suite(&self, i: usize, x: f32, y: f32, w: f32) {
        self.suite_pose(i, x, y, w, 0., 0., 1.)
    }
    /// The tile under every suite glyph: one obsidian body lit from the
    /// upper left. Its edge catches that light and, opposite it, a little
    /// of the accent, so no bright ring runs all the way round.
    fn housing(&self) {
        let Cut(shape, _) = &self.r.optics[HOUSING_PLATE.start];
        let mut mapped = [(0., 0, 0.); 7];
        self.lit_radial(shape, (34., 2.), (98., 106.), TILE_BODY, 1.);
        self.cut(HOUSING_PLATE.end - 1..HOUSING_PLATE.end);
        self.lit_radial_edge(shape, (36., 0.), (110., 60.), TILE_LIGHT, 1., 1.5);
        self.lit_radial_edge(
            shape,
            (78., 100.),
            (50., 32.),
            self.optic_stops(TILE_BOUNCE, &mut mapped),
            1.,
            1.5,
        )
    }
    pub fn suite_pose(&self, i: usize, x: f32, y: f32, w: f32, amp: f32, t: f32, level: f32) {
        let _scope = self.own_colours();
        self.prepare_optics();
        self.local(x, y, w / 100., || {
            self.housing();
            // Each tool keeps one silhouette of its own: bars, a frame, a
            // ring on a handle, a toothed wheel. Only Dictate is all accent.
            self.local(8., 8., 0.84, || match i {
                0 => {
                    // Five bars cut from one sheet of light. Each is drawn at
                    // its own height, so its caps stay round.
                    let mut bars = [(0., 0., 0., 0.); 5];
                    for (m, bar) in bars.iter_mut().enumerate() {
                        let m = m as f32;
                        let h = 58.
                            * (0.38
                                + (0.87 - 0.4 * (m - 2.).abs()) * (0.82 + 0.18 * amp)
                                + amp * 0.36 * (t * 8.1 - m * 1.2).sin())
                            .clamp(0.24, 1.55);
                        *bar = (13. + m * 16., 50. - h / 2., 10., h)
                    }
                    let mut mapped = [(0., 0, 0.); 7];
                    self.bars(
                        &bars,
                        5.,
                        (40., 8.),
                        (60., 110.),
                        self.optic_stops(WAVE, &mut mapped),
                        1.,
                    );
                    for (left, top, ..) in bars {
                        self.local(left + 5., top + 24.2, 1., || {
                            self.cut(RIBBON_PLATE.end - 1..RIBBON_PLATE.end)
                        })
                    }
                }
                1 => {
                    for j in 0..4 {
                        self.rotated(90. * j as f32, 50., 50., || {
                            self.local(amp * 5.7, amp * 5.7, 1., || {
                                self.cut(ARM_PLATE.start..ARM_PLATE.start + 1)
                            })
                        })
                    }
                    // A shutter button in the frame. The lens belongs to Search.
                    self.stretch(50., 50., 1.28, 1.28, || {
                        self.cut(FOCUS_PLATE.end - 1..FOCUS_PLATE.end)
                    });
                    // The glint keeps its travel, at the size of the button.
                    self.fade(0.3 + amp * 0.72, || {
                        self.local(9. * amp, -1.3 * amp, 1., || {
                            self.stretch(44., 42., 0.62, 0.62, || self.cut(GLINT_PLATE))
                        })
                    })
                }
                2 => self.rotated(-12. * amp, 47., 47., || {
                    let mut mapped = [(0., 0, 0.); 7];
                    self.cut(LENS_PLATE.start..LENS_PLATE.start + 2);
                    // Clear glass in one bold ring, so the loupe reads by its
                    // outline. The accent pools where the glass focuses it.
                    self.disc_radial(42., 42., 30., 30., (33., 29.), (46., 46.), GLASS, 1.);
                    self.disc_radial(
                        42.,
                        42.,
                        27.,
                        27.,
                        (55., 57.),
                        (27., 24.),
                        self.optic_stops(CAUSTIC, &mut mapped),
                        1.,
                    );
                    self.circle_linear(
                        42.,
                        42.,
                        30.,
                        30.,
                        (22., 14.),
                        (60., 72.),
                        self.optic_stops(LOUPE, &mut mapped),
                        8.5,
                    );
                    self.cut(LENS_PLATE.end - 1..LENS_PLATE.end);
                    self.local(12. * amp, -10. * amp, 1., || self.cut(REFLECTION_PLATE))
                }),
                3 => self.rotated(45. * amp, 50., 50., || {
                    for j in 0..8 {
                        self.rotated(45. * j as f32, 50., 50., || self.cut(TOOTH_PLATE))
                    }
                    self.cut(GEAR_PLATE.start..GEAR_PLATE.start + 1);
                    // One bore through plain metal: shaded under its upper
                    // lip, lit along the lower one.
                    let mut mapped = [(0., 0, 0.); 7];
                    self.disc(50., 50., 15., 15., 0x0d0c16, 1.);
                    self.circle_linear(
                        50.,
                        50.,
                        15.,
                        15.,
                        (50., 35.),
                        (50., 65.),
                        self.optic_stops(BORE, &mut mapped),
                        2.2,
                    )
                }),
                4 => {
                    self.cut(DRIVE_PLATE);
                    self.fade(0.6 + amp * (0.1 + 0.32 * (t * 7.).sin()), || {
                        self.cut(LED_PLATE)
                    });
                    for (m, n) in SIGNAL_PLATE.enumerate() {
                        self.fade(0.83 + amp * 0.17 * (t * 9. - m as f32 * 1.4).sin(), || {
                            self.cut(n..n + 1)
                        })
                    }
                    self.cut(SLOT_PLATE)
                }
                5 => {
                    self.cut(SPEAKER_PLATE);
                    if level <= 0. {
                        self.line(65., 38., 86., 62., 6., 0xff9eac, 1.);
                        self.line(86., 38., 65., 62., 6., 0xff9eac, 1.);
                    } else {
                        for (m, n) in SOUND_PLATE.enumerate() {
                            let m = m as f32;
                            let shift =
                                (m + 1.) * (amp * (1.5 + 1.5 * (t * 5.).sin()) - 3. * (1. - level));
                            self.fade(
                                if m == 1. && level < 0.4 {
                                    0.24
                                } else {
                                    0.9 + amp * 0.1 * (t * 5. - m).sin()
                                },
                                || self.local(shift, 0., 1., || self.cut(n..n + 1)),
                            )
                        }
                    }
                }
                6 => {
                    self.cut(ALBUM_PLATE);
                    for j in 0..5 {
                        let m = j as f32;
                        let n = EQUALIZER_PLATE.start + j % 2;
                        self.filament(
                            27. + m * 11.5,
                            53.,
                            0.7 + 0.27 * (m * 2.1).sin() + amp * 0.24 * (9. * t - m * 1.7).sin(),
                            n..n + 1,
                        )
                    }
                }
                _ => self.mark(Mark::Clip(amp), 7., 7., 86.),
            })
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
