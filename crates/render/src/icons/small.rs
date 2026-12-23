//! What the optical marks become at the size of a line of text.
//!
//! A bevel, a facet or a second rim is less than a pixel wide there, and
//! together they turn to mud. These drawings keep the shape and the colour
//! of each mark and let go of the rest. They are built from the parts of the
//! glyph family, and stand on whole pixels as it does.
use super::family::{self, Part, Part::*};
use super::fit::Fit;
use super::*;
use crate::Path::*;

/// Marks narrower than this many pixels are drawn from here.
const SMALL: f32 = 25.5;
/// Parts of one colour. The second is for a pale sheet.
type Layer = (&'static [Part], u32, u32);

const DIAMOND: Part = Solid(&[(12., 0.8), (23.2, 12.), (12., 23.2), (0.8, 12.)], 3.);
const HEXAGON: Part = Solid(
    &[
        (12., 1.),
        (21.6, 6.5),
        (21.6, 17.5),
        (12., 23.),
        (2.4, 17.5),
        (2.4, 6.5),
    ],
    3.,
);
const OCTAGON: Part = Solid(
    &[
        (7.4, 1.4),
        (16.6, 1.4),
        (22.6, 7.4),
        (22.6, 16.6),
        (16.6, 22.6),
        (7.4, 22.6),
        (1.4, 16.6),
        (1.4, 7.4),
    ],
    2.,
);
const WAITING: &[Layer] = &[
    (&[DIAMOND], 0xffb23e, 0xf0a020),
    (
        &[Run(&[(12., 6.6), (12., 12.6)], 0.), Dot(12., 16.8, 1.3)],
        0x2b1700,
        0x2b1700,
    ),
];
const COMPLETED: &[Layer] = &[
    (&[HEXAGON], 0x3ddba0, 0x10925f),
    (
        &[Run(&[(7.2, 12.4), (10.7, 15.9), (17., 8.8)], 0.4)],
        0x00291b,
        0xffffff,
    ),
];
const ERROR: &[Layer] = &[
    (&[OCTAGON], 0xff6b7c, 0xd4304a),
    (&[Run(&[(7.4, 12.), (16.6, 12.)], 0.)], 0x35000a, 0xffffff),
];

const SUN: (u32, u32) = (0xffbe45, 0xe58900);
const MOON: (u32, u32) = (0xd9deff, 0x6a6fc4);
const VAPOUR: (u32, u32) = (0xe9f0ff, 0x7f95bd);
const BEHIND: (u32, u32) = (0x8ea3cb, 0xa9b9d6);
const WATER: (u32, u32) = (0x5cb8ff, 0x1d76d2);
const CLEAR_DAY: &[Layer] = &[
    (&[Dot(12., 12., 5.2)], SUN.0, SUN.1),
    (
        &[
            Run(&[(12., 1.8), (12., 3.4)], 0.),
            Run(&[(12., 20.6), (12., 22.2)], 0.),
            Run(&[(1.8, 12.), (3.4, 12.)], 0.),
            Run(&[(20.6, 12.), (22.2, 12.)], 0.),
            Run(&[(4.8, 4.8), (5.8, 5.8)], 0.),
            Run(&[(18.2, 18.2), (19.2, 19.2)], 0.),
            Run(&[(4.8, 19.2), (5.8, 18.2)], 0.),
            Run(&[(18.2, 5.8), (19.2, 4.8)], 0.),
        ],
        SUN.0,
        SUN.1,
    ),
];
const CLEAR_NIGHT: &[Layer] = &[
    (
        &[Full(
            10.4,
            2.6,
            &[
                Curve(6., 3.4, 2.6, 7.2, 2.6, 12.),
                Curve(2.6, 17.2, 6.8, 21.4, 12., 21.4),
                Curve(16.6, 21.4, 20.4, 18.1, 21.2, 13.8),
                Curve(15.4, 16.8, 7.4, 9.2, 10.4, 2.6),
            ],
        )],
        MOON.0,
        MOON.1,
    ),
    (&[Star(18.2, 6., 4.2)], MOON.0, MOON.1),
];
/// A cloud that fills the lower part of its box, and one that leaves room
/// below it.
const CLOUD: Part = Full(
    6.2,
    21.,
    &[
        Line(17.8, 21.),
        Curve(20.3, 21., 22.2, 19.1, 22.2, 16.7),
        Curve(22.2, 14.4, 20.5, 12.6, 18.2, 12.4),
        Curve(17.5, 9.4, 15.1, 7.4, 12.2, 7.4),
        Curve(8.9, 7.4, 6.2, 9.7, 5.7, 12.8),
        Curve(3.4, 13.1, 1.8, 14.8, 1.8, 17.),
        Curve(1.8, 19.3, 3.7, 21., 6.2, 21.),
    ],
);
const HIGH: Part = Full(
    6.2,
    15.6,
    &[
        Line(17.8, 15.6),
        Curve(20.3, 15.6, 22.2, 13.8, 22.2, 11.5),
        Curve(22.2, 9.2, 20.5, 7.4, 18.2, 7.2),
        Curve(17.5, 4.2, 15.1, 2.2, 12.2, 2.2),
        Curve(8.9, 2.2, 6.2, 4.5, 5.7, 7.6),
        Curve(3.4, 7.9, 1.8, 9.6, 1.8, 11.7),
        Curve(1.8, 13.9, 3.7, 15.6, 6.2, 15.6),
    ],
);
const PARTLY_CLOUDY: &[Layer] = &[
    (
        &[
            Dot(15.4, 8., 4.6),
            Run(&[(15.4, 0.9), (15.4, 1.5)], 0.),
            Run(&[(22.4, 8.), (23., 8.)], 0.),
            Run(&[(20.2, 3.2), (20.6, 2.8)], 0.),
            Run(&[(10.6, 3.2), (10.2, 2.8)], 0.),
        ],
        SUN.0,
        SUN.1,
    ),
    (&[CLOUD], VAPOUR.0, VAPOUR.1),
];
const PARTLY_CLOUDY_NIGHT: &[Layer] = &[
    (
        &[Full(
            14.4,
            1.4,
            &[
                Curve(11.2, 2., 8.8, 4.8, 8.8, 8.2),
                Curve(8.8, 12., 11.9, 15.1, 15.7, 15.1),
                Curve(19.1, 15.1, 21.9, 12.7, 22.5, 9.5),
                Curve(18.2, 11.6, 12.4, 6.2, 14.4, 1.4),
            ],
        )],
        // Deeper than it is alone, to part it from the cloud.
        0xa396ff,
        0x5a55c0,
    ),
    (&[CLOUD], VAPOUR.0, VAPOUR.1),
];
const CLOUDY: &[Layer] = &[
    (
        &[Dot(15.6, 8., 5.2), Dot(20.2, 11., 3.2)],
        BEHIND.0,
        BEHIND.1,
    ),
    (&[CLOUD], VAPOUR.0, VAPOUR.1),
];
const RAIN: &[Layer] = &[
    (
        &[
            Run(&[(7.4, 18.6), (6.4, 21.8)], 0.),
            Run(&[(12.6, 18.6), (11.6, 21.8)], 0.),
            Run(&[(17.8, 18.6), (16.8, 21.8)], 0.),
        ],
        WATER.0,
        WATER.1,
    ),
    (&[HIGH], VAPOUR.0, VAPOUR.1),
];
const STORM: &[Layer] = &[
    (&[HIGH], VAPOUR.0, VAPOUR.1),
    (
        &[Solid(
            &[
                (13.8, 9.8),
                (8., 17.2),
                (11.4, 17.2),
                (10.2, 23.4),
                (16.4, 15.2),
                (12.8, 15.2),
            ],
            0.3,
        )],
        SUN.0,
        0xd97a00,
    ),
];
const SNOW: &[Layer] = &[
    (
        &[
            Dot(6.8, 19.2, 1.5),
            Dot(12., 21.6, 1.5),
            Dot(17.2, 19.2, 1.5),
        ],
        0xaedcff,
        0x4b8fd6,
    ),
    (&[HIGH], VAPOUR.0, VAPOUR.1),
];
const FOG: &[Layer] = &[
    (
        &[
            Run(&[(3.6, 18.8), (17.6, 18.8)], 0.),
            Run(&[(7.6, 22.4), (20.4, 22.4)], 0.),
        ],
        BEHIND.0,
        BEHIND.1,
    ),
    (&[HIGH], VAPOUR.0, VAPOUR.1),
];

impl Canvas<'_> {
    pub(super) fn is_small(&self, size: f32) -> bool {
        size / self.px < SMALL
    }
    /// Draw layers of parts, fitted together. `each` may move or fade one of
    /// them, in pixels from the corner of the box. `id` names the drawing.
    fn layered(
        &self,
        id: u32,
        (x, y, size): (f32, f32, f32),
        layers: &[Layer],
        each: impl Fn(usize, &dyn Fn()),
    ) {
        let paper = self.is_pale();
        let whole = (size / self.px).round();
        let at = self.set_down(x, y);
        let fit = match at {
            Some(_) => Fit::new(layers.iter().flat_map(|l| l.0), whole),
            None => Fit::free(whole),
        };
        let (x, y) = at.unwrap_or((x, y));
        let key = 0x5000_0000 | u32::from(fit.is_free()) << 20 | id << 12 | (whole as u32) << 5;
        self.inked(false, || {
            self.local(x, y, size / whole, || {
                let mut n = 0;
                for (i, (parts, night, day)) in layers.iter().enumerate() {
                    each(i, &|| {
                        self.local(fit.shift.0, fit.shift.1, 1., || {
                            for (j, part) in parts.iter().enumerate() {
                                let ink = if paper { *day } else { *night };
                                self.glyph_part(part, &fit, key + n + j as u32, ink)
                            }
                        })
                    });
                    n += parts.len() as u32
                }
            })
        })
    }
    /// A status sign. Each state has a shape of its own, so the colour is
    /// never all that tells them apart.
    pub(super) fn small_emblem(
        &self,
        state: AgentStatus,
        (x, y, size): (f32, f32, f32),
        time: Option<f32>,
        quiet: bool,
    ) {
        let middle = (x + size / 2., y + size / 2.);
        let halo = |n: u32, a: f32| {
            if a > 0. {
                self.glow(middle.0, middle.1, size * 0.9, size * 0.9, n, a)
            }
        };
        let still = |_: usize, draw: &dyn Fn()| draw();
        match state {
            AgentStatus::Working => self.turning((x, y, size), time.unwrap_or_default()),
            AgentStatus::Waiting => {
                if !quiet {
                    halo(
                        WAITING[0].1,
                        0.2 + time.map_or(0., |t| 0.1 * (t * std::f32::consts::TAU / 3.6).sin()),
                    )
                }
                self.layered(1, (x, y, size), WAITING, still)
            }
            AgentStatus::Completed => {
                let flash = time.map_or(0., |t| 0.5 * (1. - t / 0.78));
                halo(COMPLETED[0].1, flash);
                self.layered(2, (x, y, size), COMPLETED, still)
            }
            AgentStatus::Error => self.layered(3, (x, y, size), ERROR, still),
        }
    }
    /// A ring with a bright stretch on its way round.
    fn turning(&self, (x, y, size): (f32, f32, f32), time: f32) {
        let palette = self.r.finish.get();
        let (track, head) = if self.is_pale() {
            (palette[1], palette[3])
        } else {
            (palette[3], palette[1])
        };
        let (x, y) = self.set_down(x, y).unwrap_or((x, y));
        let whole = (size / self.px).round();
        let line = (whole * 0.11).round().max(1.5);
        let (c, r) = (whole / 2., whole / 2. - 1. - line / 2.);
        self.inked(false, || {
            self.local(x, y, size / whole, || {
                self.circle(c, c, r, r, track, 0.8, line);
                let arc = self.cached(0x5010_0000 | whole as u32, || {
                    let mut path = [Line(0., 0.); 4];
                    let mut len = 0;
                    let start = family::arc((c, c, r), 0., 130., |step| {
                        path[len] = step;
                        len += 1
                    });
                    self.outline(start.0, start.1, &path[..len], false)
                });
                self.rotated(time * 360. / 2.9, c, c, || {
                    if let Some(arc) = arc {
                        self.solid(&arc, head, 1., line + 0.5)
                    }
                })
            })
        })
    }
    /// The sky in flat colour. `amp` and `t` move it as they move the large
    /// one: rays turn, drops fall and clouds drift.
    pub(super) fn small_sky(&self, sky: WeatherSky, at: (f32, f32, f32), amp: f32, t: f32) {
        use WeatherSky::*;
        let whole = at.2 / self.px;
        let (amp, c) = (amp.clamp(0., 1.), whole / 2.);
        let drift = (t * 3.).sin() * amp;
        let moved = |x: f32, y: f32, draw: &dyn Fn()| {
            if x == 0. && y == 0. {
                draw()
            } else {
                self.local(x * whole, y * whole, 1., draw)
            }
        };
        let turned = |degrees: f32, draw: &dyn Fn()| {
            if degrees == 0. {
                draw()
            } else {
                self.rotated(degrees, c, c, draw)
            }
        };
        let id = 0x20 + sky as u32;
        match sky {
            ClearDay => self.layered(id, at, CLEAR_DAY, |i, draw| {
                turned(if i == 1 { amp * 15. + drift * 6. } else { 0. }, draw)
            }),
            ClearNight => self.layered(id, at, CLEAR_NIGHT, |i, draw| {
                turned(if i == 0 { -7. * amp } else { 0. }, draw)
            }),
            PartlyCloudy | PartlyCloudyNight | Cloudy => {
                let layers = match sky {
                    PartlyCloudy => PARTLY_CLOUDY,
                    PartlyCloudyNight => PARTLY_CLOUDY_NIGHT,
                    _ => CLOUDY,
                };
                self.layered(id, at, layers, |i, draw| {
                    moved(if i == 1 { drift * 0.03 } else { 0. }, 0., draw)
                })
            }
            Rain | Snow => {
                let layers = if sky == Rain { RAIN } else { SNOW };
                self.layered(id, at, layers, |i, draw| {
                    let fall = if i == 0 {
                        amp * 0.05 * (5. * t).sin()
                    } else {
                        0.
                    };
                    moved(0., fall, draw)
                })
            }
            Storm => self.layered(id, at, STORM, |i, draw| {
                let lit = if i == 1 {
                    1. - 0.4 * amp * (0.5 + 0.5 * (t * 9.).sin())
                } else {
                    1.
                };
                self.fade(lit, draw)
            }),
            Fog => self.layered(id, at, FOG, |i, draw| {
                moved(if i == 0 { drift * 0.06 } else { 0. }, 0., draw)
            }),
        }
    }
    /// The glyph that says the same as an optical mark, in Sable's accent.
    pub(super) fn small_mark(&self, mark: Mark, (x, y, size): (f32, f32, f32)) {
        let accent = self.r.finish.get()[0];
        let ink = |hue: u32| {
            if self.is_pale() {
                mix(hue, INK, 0.36)
            } else {
                mix(hue, WHITE, 0.42)
            }
        };
        let (glyph, hue, light) = match mark {
            Mark::FocusEye => (Glyph::Eye, accent, 1.),
            Mark::Guard => (Glyph::Shield, accent, 1.),
            Mark::OnDevice => (Glyph::Chip, accent, 1.),
            Mark::Cloud => (Glyph::Cloud, accent, 1.),
            Mark::Quill => (Glyph::Pencil, accent, 1.),
            Mark::Web(_) => (Glyph::Network, accent, 1.),
            Mark::Clip(amp) => (Glyph::Film, mix(accent, WHITE, amp * 0.5), 1.),
            Mark::Dictation(bands) => {
                let shown = bands.iter().sum::<f32>() / 5.;
                (Glyph::Wave, accent, 0.7 + 0.3 * shown.min(1.))
            }
            Mark::Ask(q) => (Glyph::Sparkles, accent, 0.72 + 0.28 * q),
            Mark::Reply(q) => {
                let pulse = (q * std::f32::consts::PI).sin();
                (Glyph::Reply, accent, 0.78 + 0.22 * pulse)
            }
            Mark::Recording { elapsed, live } => {
                let breath = if live { (elapsed * 3.1).cos() } else { 1. };
                (Glyph::Record, 0xff4d5e, 0.8 + 0.2 * breath)
            }
            Mark::Ears(time) => {
                let ink = ink(accent);
                let pose = (
                    if time.is_some() { 1. } else { 0. },
                    time.unwrap_or_default(),
                );
                return self.inked(false, || {
                    self.held(Glyph::Wave, pose, (x, y, size), ink, (false, true), 0.)
                });
            }
        };
        let ink = ink(hue);
        self.inked(false, || {
            self.fade(light, || self.glyph(glyph, x, y, size, ink))
        })
    }
}
