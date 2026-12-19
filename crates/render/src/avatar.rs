//! Sable's Marten and the Celestial Meridian Globe share a 32-unit turn.
mod marten;
use super::{Path::*, *};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Idle,
    #[default]
    Listening,
    Thinking,
    Speaking,
    Searching,
}
const KAPPA: f32 = 0.552_284_8;
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Opacity of the companion and of the globe through the edge-on turn.
/// The companion is gone just after the midpoint, where the globe is
/// already half lit, so the pair never leaves a hole.
fn turn_alpha(f: f32) -> (f32, f32) {
    (
        (1. - 0.28 * smooth(0.16, 0.42, f)) * (1. - smooth(0.42, 0.52, f)),
        smooth(0.44, 0.6, f),
    )
}
/// Blend the same active layers as the notch labels, drawing the face just once.
/// Searching uses a neutral face until the globe takes over.
#[derive(Clone, Copy, Default)]
pub struct Expression {
    listening: f32,
    thinking: f32,
    speaking: f32,
}
impl Expression {
    pub fn add(&mut self, mood: Mood, weight: f32) {
        match mood {
            Mood::Listening => self.listening += weight,
            Mood::Thinking => self.thinking += weight,
            Mood::Speaking => self.speaking += weight,
            Mood::Idle | Mood::Searching => {}
        }
    }
}
impl From<Mood> for Expression {
    fn from(mood: Mood) -> Self {
        let mut e = Self::default();
        e.add(mood, 1.);
        e
    }
}
fn pose(e: Expression, t: f32, level: f32) -> (f32, f32) {
    let breath = (t * TAU / 3.2).sin();
    let talk = e.speaking * level.clamp(0., 1.);
    (
        0.982 + 0.018 * breath + 0.033 * talk,
        -0.48 * breath - 0.32 * e.listening - 0.44 * talk,
    )
}
/// A point on the tilted orbit. The lower half passes in front of the sphere.
fn orbit(a: f32) -> (f32, f32) {
    let (x, y) = (14.4 * a.cos(), 4.4 * a.sin());
    (16. + x * 0.9397 + y * 0.342, 16. - x * 0.342 + y * 0.9397)
}
/// Half an ellipse from `(x, top)` to `(x, bottom)`, bulging by `rx`.
fn meridian(x: f32, top: f32, bottom: f32, rx: f32) -> [Path; 2] {
    let mid = (top + bottom) * 0.5;
    let ry = (bottom - top) * 0.5;
    [
        Curve(x + rx * KAPPA, top, x + rx, mid - ry * KAPPA, x + rx, mid),
        Curve(x + rx, mid + ry * KAPPA, x + rx * KAPPA, bottom, x, bottom),
    ]
}
/// Half an ellipse from `(cx - rx, y)` to `(cx + rx, y)`, bulging by `ry`.
fn parallel(cx: f32, y: f32, rx: f32, ry: f32) -> [Path; 2] {
    [
        Curve(cx - rx, y + ry * KAPPA, cx - rx * KAPPA, y + ry, cx, y + ry),
        Curve(cx + rx * KAPPA, y + ry, cx + rx, y + ry * KAPPA, cx + rx, y),
    ]
}
struct Tones {
    shade: u32,
    mid: u32,
    pale: u32,
}
fn tones(hue: u32) -> Tones {
    Tones {
        shade: mix(hue, 0x1a1040, 0.36),
        mid: hue,
        pale: mix(hue, 0xffffff, 0.56),
    }
}
impl Canvas<'_> {
    /// `turn` is the linear time of the companion to globe change, 0 to 1.
    pub fn avatar(
        &self,
        x: f32,
        y: f32,
        size: f32,
        mood: impl Into<Expression>,
        t: f32,
        level: f32,
        turn: f32,
        hue: u32,
    ) {
        let m = mood.into();
        let f = turn.clamp(0., 1.);
        let level = level.clamp(0., 1.);
        let (s, lift) = pose(m, t, level);
        // Ink inversion belongs to the controls, never to the dark coat or ivory throat.
        let pale = self.is_pale();
        let _ink = self.pale_scope(false);
        self.local(x, y, size / 32., || {
            let glow = 0.16 + 0.06 * f + 0.1 * m.speaking * level;
            self.glow(16., 16., 15.4, 15.4, hue, glow);
            // The halo crests as the two marks pass edge-on.
            let pulse = (PI * f).sin().max(0.);
            if pulse > 0. {
                let r = 11.2 + 4.2 * f;
                self.glow(16., 16., r + 3., r + 3., hue, 0.42 * pulse);
                self.circle(
                    16.,
                    16.,
                    r,
                    r,
                    mix(hue, 0xffffff, 0.72),
                    0.78 * pulse * pulse,
                    0.7,
                );
            }
            // Companion out: gather, turn edge-on and fade before the midpoint.
            let (marten, globe) = turn_alpha(f);
            if marten > 0. {
                let gather = (PI * (f / 0.16).min(1.)).sin() * 0.04;
                let sx = (1. + gather) * (1. - 0.95 * smooth(0.16, 0.52, f));
                self.fade(marten, || {
                    self.rotated(-4.5 * smooth(0.1, 0.52, f), 16., 16., || {
                        self.stretch(16., 16. + lift, sx * s, s * (1. - gather * 1.5), || {
                            self.local(0., lift, 32. / 200., || {
                                self.marten(m, t, level, hue, pale, size, pulse)
                            })
                        })
                    })
                });
            }
            // Globe in: unfold from the same edge, a touch past round, then settle.
            if globe > 0. {
                let sx = 0.05 + 0.97 * smooth(0.44, 0.84, f) - 0.02 * smooth(0.84, 1., f);
                self.fade(globe, || {
                    self.rotated(4.5 * (1. - smooth(0.44, 0.9, f)), 16., 16., || {
                        self.stretch(16., 16., sx, 0.9 + 0.1 * smooth(0.44, 0.84, f), || {
                            self.globe(t, hue)
                        })
                    })
                });
            }
        })
    }
    fn globe(&self, t: f32, hue: u32) {
        let tone = tones(hue);
        let cream = 0xfff8ec;
        let spark = TAU * t / 2.8;
        let trail = |front: bool| {
            for j in (1..=7).rev() {
                let a = spark - j as f32 * 0.085;
                if (a.sin() > 0.) == front {
                    let (x, y) = orbit(a);
                    let r = 0.82 - j as f32 * 0.085;
                    self.disc(x, y, r, r, tone.pale, 0.62 - j as f32 * 0.078)
                }
            }
            if (spark.sin() > 0.) == front {
                let (x, y) = orbit(spark);
                // Nearest the eye at the bottom of the orbit, smallest at the limbs.
                let near = if front {
                    0.86 + 0.26 * spark.sin()
                } else {
                    0.84
                };
                let dim = if front { 1. } else { 0.42 };
                self.fade(dim, || {
                    self.glow(x, y, 3.6 * near, 3.6 * near, tone.pale, 0.72);
                    self.disc(x, y, 1.65 * near, 1.65 * near, tone.pale, 0.58);
                    self.disc(x, y, 1.05 * near, 1.05 * near, cream, 1.);
                    self.disc(x, y, 0.5 * near, 0.5 * near, 0xffffff, 1.)
                })
            }
        };
        // The far half of the orbit and anything travelling it, behind the glass.
        self.rotated(-20., 16., 16., || {
            if let Some(s) = self.cached(0x100, || {
                self.outline(1.6, 16., &parallel(16., 16., 14.4, -4.4), false)
            }) {
                self.solid(&s, 0xffffff, 0.24, 0.7)
            }
        });
        trail(false);
        // Obsidian glass: body, then the accent pooled low on the far side.
        self.disc_radial(
            16.,
            16.,
            10.4,
            10.4,
            (12.67, 11.42),
            (16.2, 16.2),
            &[
                (0., 0x444456, 1.),
                (0.38, 0x22222f, 1.),
                (0.76, 0x0e0e15, 1.),
                (1., 0x060609, 1.),
            ],
            1.,
        );
        self.disc_radial(
            16.,
            16.,
            10.4,
            10.4,
            (19.74, 21.82),
            (12.9, 12.9),
            &[
                (0., tone.mid, 0.54),
                (0.56, tone.shade, 0.18),
                (1., tone.shade, 0.),
            ],
            1.,
        );
        // Three parallels, seen from a little above the equator.
        for (idx, (y, rx, ry, a, w)) in [
            (16., 10.4, 2.1, 0.44, 0.72),
            (10.03, 8.52, 1.7, 0.28, 0.6),
            (21.97, 8.52, 1.7, 0.28, 0.6),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(s) = self.cached(0x101 + idx as u32, || {
                self.outline(16. - rx, y, &parallel(16., y, rx, ry), false)
            }) {
                self.solid(&s, WHITE, a, w)
            }
        }
        // Three great circles a third of a half-turn apart. Each front half
        // enters at the left limb, opens across the face and leaves at the
        // right, lit by the cosine of its longitude. Its far half shows faintly.
        for i in 0..3 {
            let lon = (t * 0.92 + i as f32 * PI / 3.).rem_euclid(PI) - PI / 2.;
            let (s, lum) = (lon.sin(), lon.cos());
            self.stroke(
                16.,
                5.6,
                &meridian(16., 5.6, 26.4, -10.4 * s),
                tone.pale,
                0.1 * lum,
                0.6,
            );
            if let Some(front) = self.outline(16., 5.6, &meridian(16., 5.6, 26.4, 10.4 * s), false)
            {
                self.lit(
                    &front,
                    (16., 5.6),
                    (16., 26.4),
                    &[
                        (0., 0xffffff, 1.),
                        (0.52, WHITE, 0.92),
                        (1., tone.pale, 0.76),
                    ],
                    lum.powf(0.8),
                    0.9,
                )
            }
        }
        // Fresnel edge, the soft specular and the crisp catch on the shoulder.
        self.disc_radial(
            16.,
            16.,
            10.4,
            10.4,
            (16., 16.),
            (10.4, 10.4),
            &[
                (0., 0xffffff, 0.),
                (0.68, 0xffffff, 0.),
                (0.9, mix(hue, 0xffffff, 0.36), 0.28),
                (1., tone.pale, 0.48),
            ],
            1.,
        );
        self.rotated(-32., 12.3, 11.1, || {
            self.disc_radial(
                12.3,
                11.1,
                4.7,
                2.6,
                (12.3, 11.1),
                (4.7, 2.6),
                &[
                    (0., 0xffffff, 0.72),
                    (0.55, 0xffffff, 0.2),
                    (1., 0xffffff, 0.),
                ],
                1.,
            )
        });
        if let Some(s) = self.cached(0x104, || {
            self.outline(
                6.73,
                13.52,
                &[Curve(7.46, 10.78, 9.37, 8.5, 11.94, 7.3)],
                false,
            )
        }) {
            self.lit(
                &s,
                (6.7, 13.5),
                (12., 7.3),
                &[
                    (0., 0xffffff, 0.),
                    (0.55, 0xfffaf0, 0.95),
                    (1., 0xffffff, 0.),
                ],
                1.,
                0.68,
            );
        }
        self.circle_linear(
            16.,
            16.,
            10.4,
            10.4,
            (8.7, 7.3),
            (23.3, 25.4),
            &[
                (0., 0xffffff, 0.95),
                (0.42, tone.pale, 0.6),
                (0.78, mix(hue, 0xffffff, 0.36), 0.34),
                (1., 0xffffff, 0.52),
            ],
            0.85,
        );
        // The near half of the orbit crosses in front, then the spark again.
        self.rotated(-20., 16., 16., || {
            if let Some(s) = self.cached(0x105, || {
                self.outline(1.6, 16., &parallel(16., 16., 14.4, 4.4), false)
            }) {
                self.lit(
                    &s,
                    (1.6, 16.),
                    (30.4, 16.),
                    &[
                        (0., mix(hue, 0xffffff, 0.36), 0.36),
                        (0.34, tone.pale, 0.86),
                        (0.56, cream, 1.),
                        (1., mix(hue, 0xffffff, 0.36), 0.34),
                    ],
                    1.,
                    1.05,
                )
            }
        });
        trail(true)
    }
    /// The hairline under the visualizer while thinking or searching.
    pub fn horizon(&self, t: f32, mood: Mood, hue: u32) {
        let pale = mix(hue, 0xffffff, 0.56);
        self.linear(
            0.,
            -self.px * 0.5,
            194.,
            self.px,
            0.,
            true,
            &[
                (0., PEARL, 0.),
                (0.12, PEARL, 0.27),
                (0.88, PEARL, 0.27),
                (1., PEARL, 0.),
            ],
        );
        if mood == Mood::Thinking {
            // A serene comet in the accent: it rises at the lane's left end,
            // crosses to the right and dissolves there. The caller clips it
            // to the lane, so its tail never reaches the avatar.
            let q = (t * 0.36).fract();
            let x = 4. + 196. * q;
            let a = smooth(0., 0.14, q) * (1. - smooth(0.84, 1., q));
            self.fade(a, || {
                self.glow(x, 0., 30., 6., hue, 0.46);
                self.linear(
                    x - 40.,
                    -0.6,
                    40.,
                    1.2,
                    0.6,
                    true,
                    &[(0., hue, 0.), (0.7, pale, 0.5), (1., pale, 0.95)],
                );
                self.glow(x, 0., 5., 5., pale, 0.7);
                self.disc(x, 0., 1.25, 1.25, mix(hue, 0xffffff, 0.8), 1.)
            })
        } else if mood == Mood::Searching {
            // A scan along a ruled horizon. The node echoes the globe and
            // sends out a radar ring on each pass.
            for i in 1..8 {
                let x = self.snap(194. * i as f32 / 8.);
                self.fill(x, -2., self.px, 4., 0., WHITE, 0.17)
            }
            let x = 97. - 91. * (t * 3.66).cos();
            self.glow(x, 0., 30., 7., hue, 0.58);
            for i in 0..2 {
                let q = (t * 0.9 + i as f32 * 0.5).fract();
                let r = 3.2 + 7.6 * q;
                self.circle(x, 0., r, r, pale, (1. - q).powi(2) * 0.66, self.px.max(0.6))
            }
            self.disc(x, 0., 3.2, 3.2, 0x0c0c12, 1.);
            self.circle(x, 0., 3.2, 3.2, PEARL, 0.92, 0.7);
            self.circle(
                x,
                0.,
                3.2 * (t * 2.2).sin().abs().max(0.12),
                3.2,
                pale,
                0.8,
                0.6,
            );
            self.disc(x, 0., 0.9, 0.9, 0xffffff, 1.)
        }
    }
    pub fn visualizer(
        &self,
        style: VoiceVisual,
        t: f32,
        level: f32,
        hue: u32,
        bands: &[f32; 28],
        peaks: &[f32; 28],
    ) {
        let sample = |values: &[f32; 28], u: f32| {
            let p = u.clamp(0., 1.) * 27.;
            let i = (p as usize).min(26);
            values[i] + (values[i + 1] - values[i]) * (p - i as f32)
        };
        let envelope = |u: f32| 0.035 + 0.99 * sample(bands, u) + 0.18 * level;
        let energy = 0.18 + 0.82 * level.clamp(0., 1.);
        let pale = mix(hue, 0xffffff, 0.56);
        // Ambient bleed along the ribbon's axis.
        self.glow(97., 0., 104., 17., hue, 0.1 * energy);
        self.glow(97., 0., 56., 6., pale, 0.07 * energy);
        match style {
            VoiceVisual::Aurora => {
                // Deep veil, then the inner fold. Each closed edge pair is
                // interpolated with cubic Hermite tangents.
                let deep = mix(hue, 0x0b0b16, 0.42);
                for (phase, freq, amp, under, stops) in [
                    (
                        0.2,
                        2.1,
                        1.1,
                        0.86,
                        [(0., hue, 0.58), (0.5, deep, 0.5), (1., deep, 0.04)],
                    ),
                    (
                        1.85,
                        3.1,
                        0.8,
                        0.58,
                        [(0., WHITE, 0.82), (0.46, hue, 0.66), (1., hue, 0.06)],
                    ),
                ] {
                    let edge = |u: f32, k: f32| {
                        let a = u * PI * freq;
                        let window = (PI * u).sin().max(0.).powf(1.45) * envelope(u);
                        let carrier = 0.62
                            + 0.42 * (a + t * 2.5 + phase).sin()
                            + 0.24 * (a * 1.65 - t * 1.9 + phase * 1.35).sin();
                        window
                            * (k * carrier.max(0.4) * 15.5 * amp
                                + 3. * (a * 0.85 + t * 2. + phase).sin())
                    };
                    let path = [
                        silk(|u| edge(u, -1.), false),
                        silk(|u| edge(u, under), true),
                    ];
                    self.path_gradient(
                        0.,
                        0.,
                        path.as_flattened(),
                        (0., -15.),
                        (0., 15.),
                        &stops,
                        0.,
                    );
                }
                let crest = |phase: f32, freq: f32, offset: f32| {
                    silk(
                        |u| {
                            envelope(u)
                                * (PI * u).sin().max(0.).powf(1.35)
                                * (10.4 * (u * PI * freq + t * 3. + phase).sin()
                                    + offset
                                    + 3.8 * (u * PI * 6. - t * 2.).sin())
                        },
                        false,
                    )
                };
                // Accent echo, the luminous crest, then a pearl glint that
                // glides along the crest instead of sitting on its whole length.
                self.path_gradient(
                    0.,
                    0.,
                    &crest(1.45, 2.55, 0.),
                    (0., 0.),
                    (194., 0.),
                    &[
                        (0., pale, 0.),
                        (0.2, pale, 0.62),
                        (0.8, pale, 0.62),
                        (1., pale, 0.),
                    ],
                    0.9,
                );
                let main = crest(0., 3.25, 0.);
                self.path_gradient(
                    0.,
                    0.,
                    &main,
                    (0., 0.),
                    (194., 0.),
                    &[
                        (0., hue, 0.04),
                        (0.22, hue, 1.),
                        (0.5, WHITE, 1.),
                        (0.78, hue, 1.),
                        (1., hue, 0.04),
                    ],
                    1.7,
                );
                let gx = 97. + 46. * (t * 0.9).sin();
                self.path_gradient(
                    0.,
                    -0.5,
                    &crest(0., 3.25, -0.5),
                    (gx - 44., 0.),
                    (gx + 44., 0.),
                    &[(0., 0xffffff, 0.), (0.5, 0xffffff, 1.), (1., 0xffffff, 0.)],
                    0.85,
                )
            }
            VoiceVisual::Halftone => {
                // A three unit matrix on whole coordinates. Each column steps
                // in whole rows, so no dot is ever cut.
                // At most five interior dots per column can share one tier.
                let mut tiers = [[(0., 0.); 65 * 5]; 5];
                let mut counts = [0; 5];
                for i in 0..65 {
                    let x = 1. + 3. * i as f32;
                    let v = sample(bands, i as f32 / 64.) * 4.4;
                    let rows = (v.round() as i32).clamp(0, 4);
                    if rows == 0 {
                        tiers[0][counts[0]] = (x, 0.);
                        counts[0] += 1;
                        continue;
                    }
                    let bright = v - (rows as f32 - 0.5) >= 0.5;
                    for row in -rows..=rows {
                        let tier = match rows - row.abs() {
                            0 if bright => 4,
                            0 => 3,
                            1 => 2,
                            _ => 1,
                        };
                        tiers[tier][counts[tier]] = (x, 3. * row as f32);
                        counts[tier] += 1;
                    }
                }
                for ((points, count), (r, n, a)) in tiers.iter().zip(counts).zip([
                    (0.8, 0x6c6c76, 0.6),
                    (0.9, 0x8d8d98, 0.62),
                    (1., LIGHT, 0.9),
                    (1.1, PEARL, 0.82),
                    (1.15, 0xffffff, 1.),
                ]) {
                    self.dots(&points[..count], r, n, a)
                }
            }
            VoiceVisual::StudioBars => {
                // Hairline bars on whole device pixels, with one shared gradient.
                let w = ((1.5 / self.px).floor().max(1.)) * self.px;
                let mut bars = [(0., 0., 0., 0.); 65];
                let mut tips = [(0., 0., 0., 0.); 130];
                let mut count = 0;
                for (i, bar) in bars.iter_mut().enumerate() {
                    let u = i as f32 / 64.;
                    let x = self.snap(1. + 3. * i as f32 - w * 0.5);
                    let h = 1. + sample(bands, u) * 14.;
                    *bar = (x, -h, w, 2. * h);
                    let hold = 2.5 + sample(peaks, u) * 14.5;
                    if hold > h + 1.6 {
                        tips[count] = (x, self.snap(-hold), w, self.px.max(1.));
                        tips[count + 1] =
                            (x, self.snap(hold) - self.px.max(1.), w, self.px.max(1.));
                        count += 2;
                    }
                }
                self.bars(
                    &bars,
                    w * 0.5,
                    (0., -16.),
                    (0., 16.),
                    &[
                        (0., pale, 0.34),
                        (0.3, WHITE, 0.95),
                        (0.5, 0xffffff, 1.),
                        (0.7, WHITE, 0.95),
                        (1., pale, 0.34),
                    ],
                    1.,
                );
                self.bars(
                    &tips[..count],
                    0.,
                    (0., 0.),
                    (194., 0.),
                    &[(0., pale, 0.2), (0.5, pale, 0.95), (1., pale, 0.2)],
                    1.,
                )
            }
        }
    }
    /// The globe alone, for the web search row.
    pub fn meridian_globe(&self, x: f32, y: f32, size: f32, t: f32, hue: u32) {
        let _ink = self.pale_scope(false);
        self.local(x, y, size / 32., || {
            self.glow(16., 16.5, 17., 17., hue, 0.22);
            self.globe(t, hue)
        })
    }
}
const N: usize = 28;
fn silk(f: impl Fn(f32) -> f32, reverse: bool) -> [Path; N] {
    let samples: [f32; N + 1] =
        std::array::from_fn(|i| f((if reverse { N - i } else { i }) as f32 / N as f32));
    let step = if reverse { -194. } else { 194. } / N as f32;
    let slope = |i: usize| (samples[(i + 1).min(N)] - samples[i.saturating_sub(1)]) / 6.;
    std::array::from_fn(|i| {
        let x = if reverse { 194. } else { 0. } + step * i as f32;
        Curve(
            x + step / 3.,
            samples[i] + slope(i),
            x + step * 2. / 3.,
            samples[i + 1] - slope(i + 1),
            x + step,
            samples[i + 1],
        )
    })
}
#[test]
fn bounds() {
    for m in [
        Mood::Idle,
        Mood::Thinking,
        Mood::Speaking,
        Mood::Searching,
        Mood::Listening,
    ] {
        for i in 0..360 {
            let t = i as f32 * PI / 180.;
            let (s, y) = pose(m.into(), t, t.sin());
            let (a, b) = orbit(t);
            for x in [a, b, 2.6, 30.2] {
                assert!((0. ..=32.).contains(&(16. + (x - 16.) * s + y)))
            }
        }
    }
}
#[test]
fn turn_never_blanks_both() {
    // Around the edge-on midpoint one of the two marks always keeps some ink.
    for i in 0..=100 {
        let f = i as f32 / 100.;
        let (marten, globe) = turn_alpha(f);
        assert!(marten.max(globe) > 0.15, "{f}")
    }
    assert_eq!(turn_alpha(0.), (1., 0.));
    assert_eq!(turn_alpha(1.), (0., 1.));
    assert_eq!(meridian(16., 5.6, 26.4, 0.).len(), 2);
    let (x, y) = orbit(PI / 2.);
    assert!(y > 16. && (x - 17.5).abs() < 0.1)
}

#[test]
fn marten_ink_at_notch_and_preview_sizes() {
    use platform_win::accent::Accent;
    let (r, _) = headless(52, 52).unwrap();
    for &material in Material::ALL {
        let p = Palette::of(
            Look {
                material,
                ..Default::default()
            },
            true,
        );
        for size in [32, 52] {
            for angle in (0..360).step_by(30) {
                let hue = Accent {
                    hue: angle as f32,
                    ..Default::default()
                }
                .ramp()
                .live;
                let w = size as f32;
                let image = r
                    .snapshot(w, w, 1., |c| {
                        c.fill(0., 0., w, w, 0., p.base, 1.);
                        c.inked(p.light, || {
                            c.avatar(0., 0., w, Mood::Idle, 0., 0., 0., hue);
                            assert_eq!(c.is_pale(), p.light);
                        });
                    })
                    .unwrap();
                // Sample the centre of each feature on the 200-unit plate.
                let brightness = |x: usize, y: usize| {
                    let offset = ((y * size / 200) * size + x * size / 200) * 4;
                    image.pixels[offset..offset + 3]
                        .iter()
                        .map(|&x| x as u32)
                        .sum::<u32>()
                        / 3
                };
                let mask = brightness(72, 85);
                let eye = brightness(48, 84).min(brightness(98, 84));
                let bib = brightness(70, 141);
                let brush = brightness(161, 102);
                assert!(mask < 64 && eye > mask+110 && bib > mask+105 && brush > mask+38,
                    "{material:?} {size}px {angle}°: mask {mask}, eyes {eye}, bib {bib}, brush {brush}");
            }
        }
    }
}
