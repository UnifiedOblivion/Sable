//! The voice in its lane, five ways, in each style's own hand.
//!
//! Sable keeps the lights the renderer draws. Dither prints the same five on
//! a grid that never moves: only which cells are lit changes. Focus draws
//! them as contour lines in one ink. A lane runs from x = 0 to its width
//! about y = 0.
use super::*;
use render::avatar::{Voice, RING_LIFE};

/// Cells of a printed lane from top to bottom. The middle one is the axis.
const ROWS: usize = 9;
const CELL: f32 = 3.;
/// How far a drawn line leaves the axis, and the pieces it is made of.
const TALL: f32 = 12.;
const FOLDS: usize = 56;

fn sample(values: &[f32; 28], u: f32) -> f32 {
    let p = u.clamp(0., 1.) * 27.;
    let i = (p as usize).min(26);
    values[i] + (values[i + 1] - values[i]) * (p - i as f32)
}
/// How much voice there is at `u` along the lane: gathered at both ends and
/// never quite nothing.
fn swell(v: &Voice, u: f32) -> f32 {
    let ends = (std::f32::consts::PI * u).sin().max(0.).powf(0.7);
    ends * (0.07 + 0.93 * (sample(v.bands, u) * 0.86 + 0.24 * v.level).clamp(0., 1.))
}
/// The light of the rings on their way out from the crest, at `u` and `y`,
/// with the lane `long` times as wide as it is tall.
fn rings(v: &Voice, u: f32, y: f32, long: f32) -> f32 {
    let from = ((u - v.crest) * long).hypot(y * 0.8);
    v.rings
        .iter()
        .filter(|(age, strength)| *age < RING_LIFE && *strength > 0.)
        .map(|(age, strength)| {
            let gone = age / RING_LIFE;
            let near = 1. - (from - gone * long * 0.6).abs() / 0.9;
            near.max(0.) * strength * (1. - gone)
        })
        .fold(0., f32::max)
}

impl Island {
    pub(super) fn visualizer(&self, c: &Canvas, p: Palette, v: &Voice) {
        match p.style {
            InterfaceStyle::Sable => c.visualizer(self.voice, v),
            InterfaceStyle::Dither => self.printed(c, v),
            InterfaceStyle::Focus => self.contours(c, v),
        }
    }
    /// The lane as cells. Those that wait are faint, and the ones the voice
    /// reaches are lit, brightest where it is loudest.
    fn printed(&self, c: &Canvas, v: &Voice) {
        let cell = c.grid(CELL);
        let cols = (v.width / cell) as usize;
        let top = c.snap(-cell * ROWS as f32 / 2.);
        let middle = (ROWS / 2) as f32;
        let hot = c.hot(v.hue, 0.86);
        let long = v.width / (cell * ROWS as f32);
        c.print(0., top, (cols, ROWS), CELL, 1., |i, j| {
            let u = (i as f32 + 0.5) / cols as f32;
            let row = j as f32 - middle;
            let y = row / (middle + 0.5);
            let own = swell(v, u);
            // A line one cell thick, soft by half a cell either way.
            let line = |at: f32| (1.35 - (y - at).abs() * (middle + 0.5)).clamp(0., 1.);
            let light = match self.voice {
                VoiceVisual::Aurora => {
                    let one = own * (u * 7.4 + v.t * 2.3).sin();
                    let two = own * 0.86 * (u * 5.1 - v.t * 1.7 + 2.1).sin();
                    let (low, high) = (one.min(two), one.max(two));
                    let between = if (low..high).contains(&y) { 0.3 } else { 0. };
                    line(one).max(line(two) * 0.72).max(between)
                }
                VoiceVisual::Halftone => ((own * 1.25 - y.abs()) * 2.4).clamp(0., 1.),
                VoiceVisual::StudioBars => {
                    if i % 4 == 3 {
                        return render::Tone::NONE;
                    }
                    let u = ((i / 4) as f32 * 4. + 1.5) / cols as f32;
                    let (tall, peak) = (swell(v, u), sample(v.peaks, u).min(1.));
                    if row.abs() <= tall * (middle + 0.5) {
                        0.55 + 0.45 * y.abs()
                    } else if (row.abs() - (peak * middle).round()).abs() < 0.5 && peak > 0.12 {
                        0.42
                    } else {
                        0.
                    }
                }
                VoiceVisual::Horizon => {
                    let near = 1. - ((u - v.crest).abs() * 1.7).min(1.);
                    let tall = 0.12 + own * (0.35 + 0.65 * near);
                    ((1. - y.abs() / tall.max(0.12)) * (0.45 + 0.55 * near)).clamp(0., 1.)
                }
                VoiceVisual::Ripple => rings(v, u, y, long).max(line(0.) * own.min(0.5)),
            };
            // The cells on the axis wait to be lit, so silence has a place.
            let waits = if j == ROWS / 2 { 0.2 } else { 0. };
            let light = light.max(waits);
            render::Tone::new(light, mix(v.hue, hot, light * light))
        })
    }
    /// The lane as lines, in the ink the words are set in.
    fn contours(&self, c: &Canvas, v: &Voice) {
        let line = |a: f32, f: &dyn Fn(f32) -> f32| {
            let path: [Path; FOLDS] = std::array::from_fn(|i| {
                let u = (i + 1) as f32 / FOLDS as f32;
                Line(u * v.width, (f(u) * TALL).clamp(-TALL, TALL))
            });
            c.stroke(0., f(0.) * TALL, &path, WHITE, a, 1.25)
        };
        match self.voice {
            VoiceVisual::Aurora => {
                for (n, a) in [(2., 0.26), (1., 0.5), (0., 0.95)] {
                    line(a, &|u| {
                        let reach = 1. - 0.24 * n;
                        swell(v, u) * reach * (u * 8.6 - v.t * 2.1 + n * 0.62).sin()
                    })
                }
            }
            VoiceVisual::Halftone => {
                // The outline of the voice, and the same drawn in by half.
                for (share, a) in [(1., 0.92), (0.5, 0.4)] {
                    line(a, &|u| swell(v, u) * share);
                    line(a, &|u| -swell(v, u) * share)
                }
            }
            VoiceVisual::StudioBars => {
                let count = (v.width / 5.) as usize;
                for i in 0..count {
                    let u = (i as f32 + 0.5) / count as f32;
                    let h = (swell(v, u) * 2. * TALL).max(1.5);
                    let x = c.snap(u * v.width);
                    c.fill(x, -h / 2., 1.5, h, 0.75, WHITE, 0.9)
                }
            }
            VoiceVisual::Horizon => {
                c.fill(0., c.snap(0.), v.width, c.px, 0., WHITE, 0.22);
                line(0.95, &|u| {
                    let near = 1. - ((u - v.crest).abs() * 1.5).min(1.);
                    -swell(v, u) * near * near
                })
            }
            VoiceVisual::Ripple => {
                c.fill(0., c.snap(0.), v.width, c.px, 0., WHITE, 0.22);
                let from = v.crest * v.width;
                c.dot(from, 0., 2. + 2. * v.level.min(1.), WHITE, 0.95);
                for (age, strength) in v.rings.iter().filter(|r| r.0 < RING_LIFE && r.1 > 0.) {
                    let gone = age / RING_LIFE;
                    let (far, a) = (gone * v.width * 0.5, strength * (1. - gone));
                    let h = TALL * 1.7 * (0.35 + 0.65 * a);
                    for x in [from - far, from + far] {
                        if (0. ..v.width).contains(&x) {
                            c.fill(c.snap(x), -h / 2., 1.5, h, 0.75, WHITE, 0.95 * a)
                        }
                    }
                }
            }
        }
    }
}

/// Every visualizer moves with the voice in every style, and stays in its
/// lane.
#[test]
fn each_style_draws_each_visualizer_in_its_lane() {
    let (r, _) = headless(16, 16).unwrap();
    for style in InterfaceStyle::ALL {
        let prefs = Preferences {
            interface_style: *style,
            ..Default::default()
        };
        let p = Palette::for_preferences(Look::default(), true, &prefs, VIOLET);
        for &voice in VoiceVisual::ALL {
            let i = Island {
                voice,
                dither: prefs.dither(),
                ..Default::default()
            };
            let draw = |loud: f32| {
                let bands = [loud; 28];
                let rings = [(0.3, loud), (0.7, loud)];
                let voice = Voice {
                    t: 1.3,
                    level: loud,
                    hue: VIOLET,
                    width: 200.,
                    bands: &bands,
                    peaks: &bands,
                    crest: 0.5,
                    rings: &rings,
                };
                r.snapshot(240., 60., 1., |c| {
                    c.local(20., 30., 1., || i.visualizer(c, night(p), &voice))
                })
                .unwrap()
                .pixels
            };
            let (still, loud) = (draw(0.), draw(1.));
            let (a, b) = (still.as_chunks::<4>().0, loud.as_chunks::<4>().0);
            let moved = a.iter().zip(b).filter(|(a, b)| a != b).count();
            assert!(moved > 200, "{style:?} {voice:?} {moved}");
            let at = |x: usize, y: usize| loud[(y * 240 + x) * 4 + 3];
            assert!(
                (0..240).all(|x| at(x, 4) == 0 && at(x, 55) == 0),
                "{style:?} {voice:?}"
            );
            assert!(
                (0..60).all(|y| at(6, y) == 0 && at(233, y) == 0),
                "{style:?} {voice:?}"
            );
        }
    }
}
#[cfg(test)]
use crate::body::night;
