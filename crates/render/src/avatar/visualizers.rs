//! The voice in the Notch's lane, five ways, and the lane while Sable works.
//!
//! A lane runs from x = 0 to its width about y = 0 and never reaches further
//! than `HALF` from its axis. Its width follows the Notch, so nothing here is
//! stretched: a wider lane holds more dots, bars or folds, not larger ones.
//! Every gradient keeps fixed stops and only its brush moves, which keeps the
//! animation from building a new one per frame.
use super::*;

/// How far a lane reaches above and below its axis.
const HALF: f32 = 16.;
/// Curves in one line across the lane.
const FOLDS: usize = 24;
/// The most columns and rows a field of dots can have.
const COLS: usize = 112;
const ROWS: usize = 9;
/// Seconds a ring takes to leave the lane and fade.
pub const RING_LIFE: f32 = 1.25;

/// What the lane draws from: the meter, and what the Notch keeps between
/// frames about how the voice has moved.
pub struct Voice<'a> {
    pub t: f32,
    /// Loudness, from 0 to 1.
    pub level: f32,
    pub hue: u32,
    pub width: f32,
    pub bands: &'a [f32; 28],
    pub peaks: &'a [f32; 28],
    /// Where along the lane the voice is centred, from 0 to 1.
    pub crest: f32,
    /// The rings on their way out: age in seconds and strength.
    pub rings: &'a [(f32, f32)],
}
fn sample(values: &[f32; 28], u: f32) -> f32 {
    let p = u.clamp(0., 1.) * 27.;
    let i = (p as usize).min(26);
    values[i] + (values[i + 1] - values[i]) * (p - i as f32)
}
/// A colour turned about the grey axis, which keeps its weight. The two ends
/// of a split light are the accent turned a little either way.
pub fn turn(n: u32, degrees: f32) -> u32 {
    let ch = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map(|v| v as f32);
    let (s, c) = degrees.to_radians().sin_cos();
    let (a, b) = ((1. - c) / 3., s / 3f32.sqrt());
    let at = |i: usize| {
        (ch[i] * (c + a) + ch[(i + 1) % 3] * (a - b) + ch[(i + 2) % 3] * (a + b)).clamp(0., 255.)
            as u32
    };
    at(0) << 16 | at(1) << 8 | at(2)
}
/// A smooth line across the lane through `f`, which takes 0 to 1.
fn across(width: f32, f: impl Fn(f32) -> f32, reverse: bool) -> [Path; FOLDS] {
    let at: [f32; FOLDS + 1] = std::array::from_fn(|i| {
        f((if reverse { FOLDS - i } else { i }) as f32 / FOLDS as f32).clamp(-HALF, HALF)
    });
    let step = if reverse { -width } else { width } / FOLDS as f32;
    let slope = |i: usize| (at[(i + 1).min(FOLDS)] - at[i.saturating_sub(1)]) / 6.;
    std::array::from_fn(|i| {
        let x = if reverse { width } else { 0. } + step * i as f32;
        Curve(
            x + step / 3.,
            at[i] + slope(i),
            x + step * 2. / 3.,
            at[i + 1] - slope(i + 1),
            x + step,
            at[i + 1],
        )
    })
}

impl Canvas<'_> {
    pub fn visualizer(&self, style: VoiceVisual, v: &Voice) {
        match style {
            VoiceVisual::Aurora => self.silk(v),
            VoiceVisual::Halftone => self.tone_field(v),
            VoiceVisual::StudioBars => self.meter_bars(v),
            VoiceVisual::Horizon => self.sunrise(v),
            VoiceVisual::Ripple => self.ripple(v),
        }
    }
    /// The bright end of a light: near white on a dark sheet, a deep step of
    /// the accent on a pale one, where white would vanish.
    pub fn hot(&self, hue: u32, t: f32) -> u32 {
        if self.is_pale() {
            mix(hue, 0x1c1046, t * 0.55)
        } else {
            mix(hue, 0xffffff, t)
        }
    }

    /// Aurora Silk: two sheets of cloth that twist as they cross the lane.
    /// Threads run between the edges of each, so the eye reads folds, and the
    /// light comes from above as it does on the rest of the Notch.
    fn silk(&self, v: &Voice) {
        let (w, t) = (v.width, v.t);
        let (pale, hot) = (self.hot(v.hue, 0.5), self.hot(v.hue, 0.92));
        let deep = mix(
            v.hue,
            if self.is_pale() { 0xffffff } else { 0x05050c },
            0.45,
        );
        self.glow(
            w * 0.5,
            0.,
            w * 0.52,
            15.,
            v.hue,
            0.07 + 0.12 * v.level.clamp(0., 1.),
        );
        // How tall the cloth stands here. It never lies quite flat, and it
        // is gathered at both ends of the lane.
        let swell = |u: f32| {
            let ends = (PI * u).sin().max(0.).powf(0.85);
            ends * (1.6 + 13.8 * (sample(v.bands, u) * 0.86 + 0.24 * v.level).clamp(0., 1.))
        };
        let stops = [
            [
                (0., deep, 0.),
                (0.18, deep, 0.62),
                (0.52, turn(v.hue, 24.), 0.5),
                (0.84, deep, 0.62),
                (1., deep, 0.),
            ],
            [
                (0., turn(v.hue, -26.), 0.),
                (0.2, turn(v.hue, -26.), 0.78),
                (0.5, v.hue, 0.9),
                (0.8, turn(v.hue, 26.), 0.78),
                (1., turn(v.hue, 26.), 0.),
            ],
        ];
        for (n, stops) in stops.iter().enumerate() {
            let front = n == 1;
            let (turns, speed, phase, size) = if front {
                (2.9, 2.1, 0., 1.)
            } else {
                (2.1, -1.5, 2.2, 0.86)
            };
            // A thread `s` of the way across the cloth, from edge to edge.
            let thread = |s: f32| {
                move |u: f32| {
                    let a = u * PI * turns + t * speed + phase;
                    let twist = 1.15 + 0.5 * (u * 3.7 - t * 0.7 + phase).sin();
                    size * swell(u)
                        * (0.78 * (a + s * twist).sin()
                            + 0.22 * (a * 1.7 - t * 1.3 + s * 2.4).sin())
                }
            };
            let cloth = [across(w, thread(0.), false), across(w, thread(1.), true)];
            let cloth = cloth.as_flattened();
            self.path_gradient(0., 0., cloth, (0., 0.), (w, 0.), stops, 0.);
            self.path_gradient(
                0.,
                0.,
                cloth,
                (0., -13.),
                (0., 13.),
                &if self.is_pale() {
                    [
                        (0., 0xffffff, 0.5),
                        (0.45, 0xffffff, 0.08),
                        (1., v.hue, 0.24),
                    ]
                } else {
                    [(0., 0xffffff, 0.46), (0.45, 0xffffff, 0.03), (1., 0, 0.34)]
                },
                0.,
            );
            let sheen = |a: f32, ink: u32| {
                [
                    (0., ink, 0.),
                    (0.22, ink, a * 0.7),
                    (0.5, ink, a),
                    (0.78, ink, a * 0.7),
                    (1., ink, 0.),
                ]
            };
            if front {
                for s in [0.2, 0.4, 0.6, 0.8] {
                    self.path_gradient(
                        0.,
                        0.,
                        &across(w, thread(s), false),
                        (0., 0.),
                        (w, 0.),
                        &sheen(0.26, pale),
                        0.6,
                    );
                }
                self.path_gradient(
                    0.,
                    0.,
                    &across(w, thread(1.), false),
                    (0., 0.),
                    (w, 0.),
                    &sheen(0.6, pale),
                    0.8,
                );
                // The near edge catches the light, and a glint slides along it.
                let edge = across(w, thread(0.), false);
                self.path_gradient(0., 0., &edge, (0., 0.), (w, 0.), &sheen(0.95, pale), 1.3);
                let x = w * (0.5 + 0.27 * (t * 0.8).sin());
                self.path_gradient(
                    0.,
                    0.,
                    &edge,
                    (x - w * 0.24, 0.),
                    (x + w * 0.24, 0.),
                    &[(0., hot, 0.), (0.5, hot, 1.), (1., hot, 0.)],
                    1.5,
                );
            } else {
                self.path_gradient(
                    0.,
                    0.,
                    &across(w, thread(0.), false),
                    (0., 0.),
                    (w, 0.),
                    &sheen(0.42, pale),
                    0.7,
                );
            }
        }
    }

    /// A field of round dots on a grid that never moves. `light` gives the
    /// tone at a point, from 0 to 1, and a dot carries it by its size first
    /// and its brightness second, as a printed halftone does.
    fn dots_by_tone(&self, v: &Voice, light: impl Fn(f32, f32) -> f32) {
        const PITCH: f32 = 3.5;
        const TIERS: usize = 7;
        let cols = ((v.width / PITCH) as usize).clamp(1, COLS);
        let left = (v.width - (cols - 1) as f32 * PITCH) * 0.5;
        let mut tier = [[0u8; COLS]; ROWS];
        for (row, tiers) in tier.iter_mut().enumerate() {
            let y = (row as f32 - (ROWS / 2) as f32) * PITCH;
            for (col, tier) in tiers[..cols].iter_mut().enumerate() {
                let tone = light(left + col as f32 * PITCH, y).clamp(0., 1.);
                *tier = (tone * TIERS as f32).round() as u8;
            }
        }
        let mut points = [(0., 0.); COLS * ROWS];
        for level in 0..=TIERS {
            let mut count = 0;
            for (row, tiers) in tier.iter().enumerate() {
                let axis = row == ROWS / 2;
                // Paper without tone shows only its axis, so a quiet lane is
                // one fine line of points and not a grey block.
                if level == 0 && !axis {
                    continue;
                }
                for (col, _) in tiers[..cols]
                    .iter()
                    .enumerate()
                    .filter(|t| *t.1 as usize == level)
                {
                    points[count] = (
                        left + col as f32 * PITCH,
                        (row as f32 - (ROWS / 2) as f32) * PITCH,
                    );
                    count += 1;
                }
            }
            let p = level as f32 / TIERS as f32;
            let (ink, alpha) = if level == 0 {
                (DIM, 0.5)
            } else {
                (self.hot(v.hue, p.powi(2) * 0.95), 0.34 + 0.66 * p)
            };
            self.dots(&points[..count], PITCH * (0.17 + 0.3 * p), ink, alpha);
        }
    }

    /// Halftone Matrix: the voice as a printed tone. Loud bands stand taller
    /// and brighter, every column thins toward its ends, and the upper side
    /// is lit.
    fn tone_field(&self, v: &Voice) {
        self.glow(
            v.width * 0.5,
            0.,
            v.width * 0.5,
            16.,
            v.hue,
            0.1 * v.level.clamp(0., 1.),
        );
        self.dots_by_tone(v, |x, y| {
            let band = sample(v.bands, x / v.width);
            let reach = 1.2 + 15.6 * band;
            let d = y.abs() / reach;
            let lit = 1. - 0.14 * (y / HALF);
            (1. - d * d).max(0.) * (0.3 + 0.82 * band) * lit
        })
    }

    /// Ripple: each syllable sends a ring out from the centre. The rings
    /// cross a fixed grid, so they are drawn by the dots they pass.
    fn ripple(&self, v: &Voice) {
        let (mid, level) = (v.width * 0.5, v.level.clamp(0., 1.));
        self.glow(mid, 0., 30. + 34. * level, 16., v.hue, 0.12 + 0.24 * level);
        let reach = mid + 14.;
        self.dots_by_tone(v, |x, y| {
            // Seen from a low angle, so a whole ring fits in a flat lane.
            let r = (x - mid).hypot(y * 2.3);
            let core = (-(r / (6. + 13. * level)).powi(2)).exp() * (0.5 + 0.55 * level);
            // Still water: a line that thins toward both ends.
            let calm = 0.34 * (-y * y).exp() * (1. - (r / (mid + 6.)).powi(2)).max(0.);
            let rings: f32 = v
                .rings
                .iter()
                .filter(|(age, power)| *age < RING_LIFE && *power > 0.)
                .map(|&(age, power)| {
                    let q = age / RING_LIFE;
                    // It sets off fast and slows as it spreads.
                    let at = reach * (1. - (1. - q).powf(1.7));
                    let band = 4.6 + 6. * q;
                    (-((r - at) / band).powi(2)).exp() * power * (1. - q).powf(0.8)
                })
                .sum();
            core.max(calm) + rings
        })
    }

    /// Studio Bars: a mastering meter. Each band has its track, a bar that
    /// runs from the accent to white as it loads, and a peak that hangs for
    /// a moment before it falls.
    fn meter_bars(&self, v: &Voice) {
        const PITCH: f32 = 4.;
        let w = ((2. / self.px).round().max(1.)) * self.px;
        let count = ((v.width / PITCH) as usize).clamp(1, COLS);
        let left = (v.width - (count - 1) as f32 * PITCH - w) * 0.5;
        let (mut bars, mut tracks) = ([(0., 0., 0., 0.); COLS], [(0., 0., 0., 0.); COLS]);
        let mut tips = [(0., 0., 0., 0.); COLS * 2];
        let mut held = 0;
        for i in 0..count {
            let u = (i as f32 + 0.5) / count as f32;
            let x = self.snap(left + PITCH * i as f32);
            // The outer bars are shorter, so the meter ends in a taper.
            let taper = (u.min(1. - u) * 9.).min(1.).powf(0.6);
            let h = 1.2 + sample(v.bands, u) * 13.4 * taper;
            tracks[i] = (x, -14.6 * taper, w, 29.2 * taper);
            bars[i] = (x, -h, w, 2. * h);
            let peak = 1.2 + sample(v.peaks, u) * 13.8 * taper;
            if peak > h + 1.5 {
                let cap = (1.2f32).max(self.px);
                tips[held] = (x, self.snap(-peak) - cap * 0.5, w, cap);
                tips[held + 1] = (x, self.snap(peak) - cap * 0.5, w, cap);
                held += 2;
            }
        }
        let axis = ((0., -HALF), (0., HALF));
        self.bars(
            &tracks[..count],
            w * 0.5,
            axis.0,
            axis.1,
            &[(0., WHITE, 0.02), (0.5, WHITE, 0.1), (1., WHITE, 0.02)],
            1.,
        );
        let (low, high) = (v.hue, self.hot(v.hue, 0.96));
        let mid = self.hot(v.hue, 0.42);
        self.bars(
            &bars[..count],
            w * 0.5,
            axis.0,
            axis.1,
            &[
                (0., high, 1.),
                (0.2, mid, 1.),
                (0.42, low, 0.96),
                (0.58, low, 0.96),
                (0.8, mid, 1.),
                (1., high, 1.),
            ],
            1.,
        );
        self.bars(
            &tips[..held],
            0.5,
            (0., 0.),
            (v.width, 0.),
            &[(0., high, 0.35), (0.5, high, 0.95), (1., high, 0.35)],
            1.,
        )
    }

    /// Horizon: first light over a curve. The crest leans to where the voice
    /// sits, and a louder voice lifts the arc and heats it.
    fn sunrise(&self, v: &Voice) {
        let (w, heat) = (v.width, v.level.clamp(0., 1.));
        let x = w * v.crest.clamp(0.12, 0.88);
        let arc = |u: f32| {
            let bow = 1. - (2. * u - 1.).powi(2);
            let hill = (-((u - x / w) / 0.24).powi(2)).exp();
            8.5 - (9. + 4. * heat) * bow - 4. * heat * hill
        };
        let y = arc(x / w);
        let (cool, warm) = (turn(v.hue, 38.), turn(v.hue, -46.));
        let core = self.hot(v.hue, 0.97);
        // What the light falls on: everything under the arc, never above it.
        let line = across(w, arc, false);
        let mut ground = [Line(0., 0.); FOLDS + 2];
        ground[..FOLDS].copy_from_slice(&line);
        ground[FOLDS] = Line(w, HALF + 1.);
        ground[FOLDS + 1] = Line(0., HALF + 1.);
        let start = arc(0.);
        for (dx, ink, reach, a) in [
            (0., v.hue, 0.44, 0.34),
            (-0.17, warm, 0.27, 0.3),
            (0.17, cool, 0.27, 0.3),
        ] {
            self.path_radial(
                0.,
                start,
                &ground,
                (x + w * dx, y),
                (w * (reach + 0.12 * heat), 17. + 9. * heat),
                &[(0., ink, 1.), (0.45, ink, 0.42), (1., ink, 0.)],
                a * (0.55 + 0.75 * heat),
            );
        }
        self.glow(
            x,
            y,
            26. + 34. * heat,
            7. + 5. * heat,
            v.hue,
            0.2 + 0.3 * heat,
        );
        // Marks along the ground. Those near the light are lit by it.
        for i in 1..16 {
            let u = i as f32 / 16.;
            let at = self.snap(w * u);
            let near = (-((at - x) / (w * 0.16)).powi(2)).exp();
            let ends = (u.min(1. - u) * 6.).min(1.);
            let tall = if i % 4 == 0 { 3.6 } else { 2.2 };
            self.fill(
                at,
                arc(u) + 3.6,
                self.px,
                tall,
                0.,
                mix(DIM, core, near),
                ends * (0.26 + 0.5 * near),
            );
        }
        let from = (x - w * 0.62, 0.);
        let to = (x + w * 0.62, 0.);
        for (width, a) in [(5., 0.16 + 0.16 * heat), (2.6, 0.36)] {
            self.fade(a, || {
                self.path_gradient(
                    0.,
                    start,
                    &line,
                    from,
                    to,
                    &[
                        (0., warm, 0.),
                        (0.32, warm, 1.),
                        (0.68, cool, 1.),
                        (1., cool, 0.),
                    ],
                    width,
                )
            });
        }
        self.path_gradient(
            0.,
            start,
            &line,
            from,
            to,
            &[
                (0., warm, 0.),
                (0.26, warm, 0.8),
                (0.44, core, 1.),
                (0.56, core, 1.),
                (0.74, cool, 0.8),
                (1., cool, 0.),
            ],
            1.15,
        );
        // The light itself, as wide as it is loud.
        self.glow(x, y, 15. + 13. * heat, 4. + 2.6 * heat, core, 0.85);
        self.disc(x, y, 3.6 + 3.4 * heat, 1.3 + 0.8 * heat, core, 1.)
    }

    /// The hairline the lane keeps while Sable thinks or searches.
    pub fn horizon(&self, t: f32, mood: Mood, hue: u32, width: f32) {
        let pale = self.hot(hue, 0.56);
        self.linear(
            0.,
            -self.px * 0.5,
            width,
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
            let x = 4. + width * q;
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
                self.disc(x, 0., 1.25, 1.25, self.hot(hue, 0.8), 1.)
            })
        } else if mood == Mood::Searching {
            // A scan along a ruled horizon. The node echoes the globe and
            // sends out a radar ring on each pass.
            let marks = ((width / 24.) as usize).max(2);
            for i in 1..marks {
                let x = self.snap(width * i as f32 / marks as f32);
                self.fill(x, -2., self.px, 4., 0., WHITE, 0.17)
            }
            let x = width * 0.5 - (width * 0.5 - 6.) * (t * 2.6).cos();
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
            self.disc(x, 0., 0.9, 0.9, self.hot(hue, 1.), 1.)
        }
    }
}

#[test]
fn a_turned_accent_keeps_its_weight_and_grey_stays_grey() {
    let sum = |n: u32| (n >> 16 & 255) + (n >> 8 & 255) + (n & 255);
    for degrees in [-46., -26., 24., 38.] {
        let near = sum(turn(VIOLET, degrees)).abs_diff(sum(VIOLET));
        assert!(near < 24, "{degrees}: {near}");
        assert!(sum(turn(0x808080, degrees)).abs_diff(0x180) <= 3);
    }
    assert_eq!(turn(VIOLET, 0.), VIOLET);
}

/// Silence keeps a mark in the lane, speech fills it, and neither leaves it,
/// whatever the width.
#[test]
fn every_visualizer_stays_in_its_lane_and_answers_the_voice() {
    let (r, _) = headless(16, 16).unwrap();
    for style in VoiceVisual::ALL {
        for width in [147., 247., 344.] {
            let ink = |bands: [f32; 28], level: f32, rings: &[(f32, f32)]| {
                let image = r
                    .snapshot(400., 60., 1., |c| {
                        c.local(20., 30., 1., || {
                            c.visualizer(
                                *style,
                                &Voice {
                                    t: 1.3,
                                    level,
                                    hue: VIOLET,
                                    width,
                                    bands: &bands,
                                    peaks: &bands,
                                    crest: 0.5,
                                    rings,
                                },
                            )
                        })
                    })
                    .unwrap();
                let bright = |p: &[u8]| p[3] > 90;
                let (mut lit, mut strays) = (0, 0);
                for (n, p) in image.pixels.as_chunks::<4>().0.iter().enumerate() {
                    let (x, y) = ((n % 400) as f32 - 20., (n / 400) as f32 - 30.);
                    if bright(p) {
                        lit += 1;
                        let inside = (-3.0..=width + 3.).contains(&x) && y.abs() <= HALF + 2.;
                        strays += usize::from(!inside);
                    }
                }
                (lit, strays)
            };
            let quiet = ink([0.; 28], 0., &[]);
            let loud = ink([0.85; 28], 0.8, &[(0.3, 1.), (0.7, 0.8)]);
            assert!(quiet.0 > 20, "{style:?} {width} is blank in silence");
            assert!(
                loud.0 > quiet.0 * 5 / 4,
                "{style:?} {width}: {quiet:?} {loud:?}"
            );
            assert_eq!((quiet.1, loud.1), (0, 0), "{style:?} {width} left its lane");
        }
    }
}
