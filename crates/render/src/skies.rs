//! The nine skies as printed scenes.
//!
//! Each is a small lit world sampled once a cell: a cloud is a heap of
//! spheres under one light, a moon a sphere lit from the side, rain and snow
//! points that fall by whole cells. The shell supplies the clock. Without
//! one a scene is a finished still, never a paused transition.
use super::halftone::{threshold, Tone};
use super::*;

const NIGHT: u32 = 0x5a6488;
const SUN: [u32; 4] = [0x8a3c04, 0xf08a16, 0xffc23e, 0xfff3b4];
const MOON: [u32; 4] = [0x39406a, 0x8f9ac8, 0xd6dcf2, 0xfffdf2];
const CLOUD: [u32; 4] = [0x3c4a6e, 0x7685a8, 0xbcc6da, 0xffffff];
const STORM: [u32; 4] = [0x303a5a, 0x56628a, 0x909cbc, 0xdfe6f4];
const RAIN: u32 = 0x5ea8ff;
const BOLT: u32 = 0xffe25a;
const SNOW: u32 = 0xe4f0ff;
const MIST: [u32; 4] = [0x46526c, 0x7f8ca8, 0xb4bfd2, 0xe9eef7];

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn ramp(steps: [u32; 4], t: f32) -> u32 {
    let t = t.clamp(0., 1.) * 3.;
    let i = (t as usize).min(2);
    mix(steps[i], steps[i + 1], t - i as f32)
}
/// A fixed number for a cell, nought to one.
fn chance(i: usize, j: usize, seed: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9e37_79b1) ^ (j as u32).wrapping_mul(0x85eb_ca77);
    h = (h ^ seed.wrapping_mul(0xc2b2_ae3d) ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

/// A heap of spheres cut off flat at its foot.
struct Heap {
    puffs: [(f32, f32, f32); 6],
    x: f32,
    y: f32,
    scale: f32,
    /// Toward the light.
    light: [f32; 3],
    steps: [u32; 4],
    /// The most it is lit.
    peak: f32,
}
/// The foot of a cloud, in its own units.
const FOOT: f32 = 0.36;
impl Heap {
    fn new(
        (x, y, scale): (f32, f32, f32),
        light: [f32; 3],
        steps: [u32; 4],
        peak: f32,
        t: f32,
    ) -> Self {
        let mut puffs = [
            // The two ends are widest above the foot, so each turns under.
            (-0.96, 0.04, 0.38),
            (-0.50, -0.22, 0.44),
            (0.14, -0.34, 0.58),
            (0.70, -0.08, 0.42),
            (1.04, 0.07, 0.34),
            (0.0, 0.3, 0.7),
        ];
        // It boils a little: the outline takes and gives up single cells.
        for (k, puff) in puffs.iter_mut().enumerate() {
            let turn = t * (0.42 + 0.09 * k as f32) + k as f32 * 1.9;
            puff.0 += 0.022 * turn.sin();
            puff.2 *= 1. + 0.03 * (turn * 1.3).cos()
        }
        let size = light.iter().map(|v| v * v).sum::<f32>().sqrt();
        Self {
            puffs,
            x,
            y,
            scale,
            light: light.map(|v| v / size),
            steps,
            peak,
        }
    }
    /// The print of this cloud at (u, v), and how solid it is there.
    fn at(&self, u: f32, v: f32) -> Option<Tone> {
        let (x, y) = ((u - self.x) / self.scale, (v - self.y) / self.scale);
        if y > FOOT || y < -0.94 || x.abs() > 1.4 {
            return None;
        }
        let (mut lit, mut sum, mut top) = (0., 0., 0f32);
        for &(cx, cy, r) in &self.puffs {
            let (dx, dy) = ((x - cx) / r, (y - cy) / r);
            let d = dx * dx + dy * dy;
            if d < 1. {
                let z = (1. - d).sqrt();
                let facing = dx * self.light[0] + dy * self.light[1] + z * self.light[2];
                // The puff that stands out furthest is the one seen.
                let near = (z * r).powi(3) + 1e-6;
                lit += (0.5 + 0.5 * facing).powf(1.7) * near;
                sum += near;
                top = top.max(z * r)
            }
        }
        if sum == 0. {
            return None;
        }
        // The crown takes the light and the belly keeps its own shade. The
        // light wraps, so a puff turns away softly and never goes black.
        let down = smooth(-0.46, FOOT, y);
        let light = (0.08 + 1.04 * lit / sum) * (1. - 0.68 * down);
        // The last cells before the edge are thinner than the body.
        let edge = smooth(0., 0.1, top) * 0.3 + 0.7;
        let light = (light * edge).clamp(0.22, 1.);
        Some(Tone::new(
            light * self.peak,
            ramp(self.steps, (light - 0.1) * 1.18),
        ))
    }
}

/// A star's hot face: a core toward the light, cells that boil across it,
/// a limb that falls away, and a thin corona.
fn sun(u: f32, v: f32, (x, y, r): (f32, f32, f32), t: f32) -> Tone {
    let (dx, dy) = ((u - x) / r, (v - y) / r);
    let d = dx.hypot(dy);
    if d > 1.5 {
        return Tone::NONE;
    }
    if d < 1. {
        let limb = (1. - d * d).sqrt();
        let core = (-((dx - 0.2).powi(2) + (dy + 0.24).powi(2)) / 0.16).exp();
        let boil = (dx * 7.1 + t * 0.7 + (dy * 4.3 - t * 0.4).sin() * 1.7).sin()
            * (dy * 6.3 - t * 0.5 + (dx * 3.7 + t * 0.3).cos() * 1.4).cos();
        let light = 0.24 + 0.46 * limb + 0.5 * core + 0.1 * boil * limb;
        return Tone::new(light.min(1.), ramp(SUN, light * 1.02 - 0.06));
    }
    // Rays stand still and breathe, longer and shorter by turns.
    let turn = dy.atan2(dx);
    let ray = 0.5 + 0.5 * (turn * 12.).cos();
    let reach = 1.12 + 0.3 * ray * (0.82 + 0.18 * (t * 1.1 + (turn * 6.).round()).sin());
    let light = 0.3 * smooth(reach, 1., d);
    Tone::new(light, ramp(SUN, 0.22))
}

/// A sphere lit from the left, so its crescent has a true terminator. The
/// rest of the disc is there in earthshine.
fn moon(u: f32, v: f32, (x, y, r): (f32, f32, f32)) -> Tone {
    let (dx, dy) = ((u - x) / r, (v - y) / r);
    let d = dx.hypot(dy);
    if d >= 1. {
        let halo = 0.16 * smooth(1.34, 1., d);
        return Tone::new(halo, MOON[0]);
    }
    let z = (1. - d * d).sqrt();
    let facing = -0.94 * dx - 0.2 * dy - 0.2 * z;
    let seas = 0.5 + 0.5 * (dx * 9. + (dy * 7.).sin() * 1.6).sin() * (dy * 8. - dx * 3.).cos();
    let lit = smooth(0., 0.46, facing) * (1. - 0.26 * seas);
    if lit < 0.08 {
        return Tone::new(0.1 + 0.07 * (1. - z), MOON[0]);
    }
    let light = 0.16 + 0.84 * lit;
    Tone::new(light, ramp(MOON, light))
}
/// A few stars, each in one cell for good. Some of them twinkle.
fn stars(i: usize, j: usize, few: f32, t: f32) -> Tone {
    let here = chance(i, j, 5);
    if here > few {
        return Tone::NONE;
    }
    let kind = here / few;
    let twinkle = 0.78 + 0.22 * (t * (0.8 + 1.6 * kind) + kind * 40.).sin();
    Tone::new(
        (0.2 + 0.62 * kind * kind) * twinkle,
        mix(NIGHT, 0xffffff, 0.3 + 0.7 * kind),
    )
}

/// Streaks falling down leaning columns: a bright head and two cells of
/// tail. `t` moves each a whole cell at a time.
fn rain(i: usize, j: usize, rows: usize, share: f32, speed: f32, t: f32) -> Tone {
    // A column leans a cell to the left for every three it falls.
    let lane = i + j / 3;
    let kind = chance(lane, 0, 11);
    if kind > share {
        return Tone::NONE;
    }
    let kind = kind / share;
    let run = rows + 9;
    let fall = t * speed * (0.8 + 0.5 * kind) + chance(lane, 1, 11);
    // Two drops share a lane, half a run apart.
    let at = |k: f32| ((fall + k).rem_euclid(1.) * run as f32) as i32 - j as i32;
    let tail = |d: i32| -> f32 {
        match d {
            0 => 0.86,
            1 => 0.62,
            2 => 0.36,
            3 if kind > 0.5 => 0.18,
            _ => 0.,
        }
    };
    let light = tail(at(0.)).max(tail(at(0.5)));
    Tone::new(light * (0.62 + 0.38 * kind), RAIN)
}

/// Lightning: when it strikes, along which path, and how bright.
struct Strike {
    path: [(f32, f32); 6],
    arms: [[(f32, f32); 2]; 3],
    /// The light of the bolt itself, and what it throws on the cloud.
    bolt: f32,
    flash: f32,
}
const CYCLE: f32 = 3.6;
impl Strike {
    fn new(t: Option<f32>) -> Self {
        let turn = t.map_or(0., |t| (t / CYCLE).floor());
        let phase = t.map_or(0., |t| (t / CYCLE).rem_euclid(1.));
        // A strike is two flickers and an ember. The still is the strike.
        let (bolt, flash) = match t {
            None => (1., 0.5),
            Some(_) => {
                let flick = |at: f32, long: f32| {
                    let d = phase - at;
                    if d < 0. {
                        0.
                    } else {
                        (-d / long).exp()
                    }
                };
                let hit = flick(0.02, 0.035).max(flick(0.1, 0.09));
                (0.3 + 0.7 * hit, hit)
            }
        };
        let shift = |k: usize| (chance(turn as usize % 97, k, 23) - 0.5) * 0.16;
        let path = [
            (0.06, 0.02),
            (-0.1 + shift(1), 0.22),
            (0.05 + shift(2), 0.32),
            (-0.13 + shift(3), 0.54),
            (0.0 + shift(4), 0.66),
            (-0.14 + shift(5), 0.98),
        ];
        let arms = [
            [path[1], (path[1].0 - 0.3, path[1].1 + 0.2)],
            [path[2], (path[2].0 + 0.3, path[2].1 + 0.24)],
            [path[4], (path[4].0 + 0.2, path[4].1 + 0.22)],
        ];
        Self {
            path,
            arms,
            bolt,
            flash,
        }
    }
    fn at(&self, u: f32, v: f32, cell: f32) -> Tone {
        let near = |a: (f32, f32), b: (f32, f32)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let along = ((u - a.0) * dx + (v - a.1) * dy) / (dx * dx + dy * dy).max(1e-4);
            let along = along.clamp(0., 1.);
            (u - a.0 - dx * along).hypot(v - a.1 - dy * along) / cell
        };
        let trunk = self
            .path
            .windows(2)
            .map(|w| near(w[0], w[1]))
            .fold(f32::MAX, f32::min);
        let arm = self
            .arms
            .iter()
            .map(|w| near(w[0], w[1]))
            .fold(f32::MAX, f32::min);
        let light = (smooth(1.15, 0.3, trunk)).max(0.58 * smooth(0.8, 0.2, arm)) * self.bolt;
        Tone::new(light, mix(BOLT, 0xffffff, (light - 0.62).max(0.) * 1.6))
    }
}

/// Flakes that sway as they sink. Each is a point, and a few are a cross.
fn snow(i: usize, j: usize, rows: usize, t: f32) -> Tone {
    let mut best = Tone::NONE;
    // A flake may have swayed in from a column to either side.
    for lane in i.saturating_sub(2)..=i + 2 {
        let kind = chance(lane, 0, 31);
        if kind > 0.36 {
            continue;
        }
        let kind = kind / 0.36;
        let fall = t * (0.07 + 0.06 * kind) + chance(lane, 1, 31);
        for half in [0., 0.5] {
            let run = (fall + half).rem_euclid(1.) * (rows as f32 + 4.) - 2.;
            let sway = ((run * 0.5 + kind * 20.).sin() * 1.3).round();
            let (dx, dy) = (
                (lane as f32 + sway - i as f32).abs(),
                (run.floor() - j as f32).abs(),
            );
            let light = if dx + dy == 0. {
                0.45 + 0.5 * kind
            } else if dx + dy == 1. && kind > 0.72 {
                0.3
            } else {
                0.
            };
            best = Tone::new(light, SNOW).over(best)
        }
    }
    best
}

/// The moment every still is taken at, where each scene looks full. A clock
/// that starts here moves on from the still with no jump.
pub const STILL: f32 = 2.4;
/// One moment of one sky, ready to be asked for its cells.
struct Scene {
    sky: WeatherSky,
    t: f32,
    strike: Option<Strike>,
    front: Option<Heap>,
    back: Option<Heap>,
    cols: usize,
    rows: usize,
}
impl Scene {
    fn new(sky: WeatherSky, (cols, rows): (usize, usize), time: Option<f32>) -> Self {
        use WeatherSky::*;
        let t = time.unwrap_or(STILL);
        let drift = 0.05 * (t * 0.31).sin();
        let above = [-0.3, -0.84, 0.54];
        let strike = (sky == Storm).then(|| Strike::new(time));
        let (front, back) = match sky {
            PartlyCloudy | PartlyCloudyNight => {
                let light = if sky == PartlyCloudy {
                    [0.42, -0.78, 0.56]
                } else {
                    [0.5, -0.66, 0.42]
                };
                let (steps, peak) = if sky == PartlyCloudy {
                    (CLOUD, 1.)
                } else {
                    (STORM, 0.9)
                };
                (
                    Some(Heap::new((-0.2 + drift, 0.36, 0.92), light, steps, peak, t)),
                    None,
                )
            }
            Cloudy => (
                Some(Heap::new((-0.36 + drift, 0.36, 0.94), above, CLOUD, 1., t)),
                Some(Heap::new(
                    (0.72 - drift * 1.6, -0.04, 0.8),
                    above,
                    STORM,
                    0.7,
                    t + 9.,
                )),
            ),
            Rain | Snow => (
                Some(Heap::new((drift, -0.14, 0.78), above, CLOUD, 0.96, t)),
                None,
            ),
            Storm => (
                Some(Heap::new((drift, -0.1, 0.82), above, STORM, 0.86, t)),
                None,
            ),
            ClearDay | ClearNight | Fog => (None, None),
        };
        Self {
            sky,
            t,
            strike,
            front,
            back,
            cols,
            rows,
        }
    }
    fn at(&self, i: usize, j: usize) -> Tone {
        use WeatherSky::*;
        let half = self.rows as f32 / 2.;
        let u = (i as f32 + 0.5 - self.cols as f32 / 2.) / half;
        let v = (j as f32 + 0.5) / half - 1.;
        let t = self.t;
        let front = self.front.as_ref().and_then(|heap| heap.at(u, v));
        // Rain and snow fall from inside the cloud's foot, under its width.
        let below = |reach: f32| {
            let wide = smooth(1.7, 1.0, u.abs() / reach);
            if v > -0.02 && chance(i + j / 3, 7, 41) < wide {
                1.
            } else {
                0.
            }
        };
        match self.sky {
            ClearDay => sun(u, v, (0., 0., 0.7), t),
            ClearNight => match moon(u, v, (0., -0.02, 0.66)) {
                lit if lit.light > 0. => lit,
                _ => stars(i, j, 0.026, t),
            },
            PartlyCloudy => front.unwrap_or_else(|| sun(u, v, (0.5, -0.24, 0.56), t)),
            PartlyCloudyNight => front.unwrap_or_else(|| match moon(u, v, (0.52, -0.3, 0.56)) {
                lit if lit.light > 0. => lit,
                _ => stars(i, j, 0.02, t),
            }),
            Cloudy => front
                .or_else(|| self.back.as_ref().and_then(|heap| heap.at(u, v)))
                .unwrap_or(Tone::NONE),
            Rain => {
                let drop = rain(i, j, self.rows, 0.42, 0.62, t);
                let drop = Tone::new(drop.light * below(1.), drop.color);
                front
                    .filter(|_| v < 0.02 || drop.light < 0.5)
                    .unwrap_or(drop)
            }
            Storm => {
                let strike = self.strike.as_ref().unwrap();
                let bolt = strike.at(u, v, 1. / half);
                if bolt.light > 0.12 && v > -0.02 {
                    return bolt;
                }
                if let Some(cloud) = front {
                    // The strike lights the cloud from inside its foot.
                    let near = (-(u * u * 1.6 + (v + 0.02).powi(2) * 5.)).exp() * strike.flash;
                    return Tone::new(
                        (cloud.light + 0.6 * near).min(1.),
                        mix(cloud.color, 0xfff2b8, near),
                    );
                }
                let drop = rain(i, j, self.rows, 0.5, 0.86, t);
                Tone::new(drop.light * below(1.08), drop.color)
            }
            Snow => {
                // A bank at the foot, a cell or two deep.
                let bank = 0.83 - 0.05 * (u * 1.7 + 0.6).sin() - 0.03 * (u * 4.1).cos();
                let wide = smooth(2.3, 0.9, u.abs());
                if v > bank && wide > 0. {
                    let light = (0.78 - 1.9 * (v - bank)).max(0.3) * wide;
                    return Tone::new(light, mix(CLOUD[1], SNOW, light + 0.2));
                }
                let flake = snow(i, j, self.rows, t);
                front.unwrap_or(Tone::new(flake.light * below(1.12), flake.color))
            }
            Fog => {
                // A pale sun stands behind sheets of mist that slide past
                // each other. Each sheet is dense along its middle.
                let d = u.hypot(v + 0.3) / 0.46;
                let disc = if d < 1. {
                    0.34 + 0.3 * (1. - d * d).sqrt()
                } else {
                    0.
                };
                let mut mist = 0f32;
                for (k, (y, thick, speed)) in [
                    (-0.44, 0.09, 0.42),
                    (-0.12, 0.11, -0.34),
                    (0.2, 0.12, 0.5),
                    (0.52, 0.13, -0.4),
                    (0.84, 0.11, 0.46),
                ]
                .into_iter()
                .enumerate()
                {
                    let seat = y + 0.035 * (u * 1.3 + k as f32 * 2. + t * speed).sin();
                    let across = (v - seat) / thick;
                    let bank = 0.62
                        + 0.3 * (u * 1.5 + t * speed * 1.6 + k as f32 * 1.7).sin()
                        + 0.16 * (u * 3.9 - t * speed * 1.3 + k as f32).sin();
                    let ends = smooth(2.5, 0.9, (u + 0.42 * (k as f32 * 2.4).sin()).abs());
                    mist = mist.max((-across * across).exp() * bank.max(0.) * ends)
                }
                let light = if mist > 0.14 { mist * 0.92 } else { 0. };
                if disc > light {
                    Tone::new(disc, mix(MIST[2], SUN[3], 0.35))
                } else {
                    Tone::new(light, ramp(MIST, light * 1.15))
                }
            }
        }
    }
}

impl Canvas<'_> {
    /// Print a sky in the box: a scene that moves with `time`, or its still.
    /// With `from`, it is that far along from another sky, cell by cell in
    /// the order the print comes on in.
    pub fn weather_scene(
        &self,
        sky: WeatherSky,
        (x, y, w, h): (f32, f32, f32, f32),
        time: Option<f32>,
        from: Option<(WeatherSky, f32)>,
    ) {
        let pitch = self.grid(SCENE_PITCH.max(h / 40.));
        let size = ((w / pitch) as usize, (h / pitch) as usize);
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let left = x + (w - size.0 as f32 * pitch) / 2.;
        let top = y + (h - size.1 as f32 * pitch) / 2.;
        let scene = Scene::new(sky, size, time);
        let old = from
            .filter(|(old, t)| *t < 1. && *old != sky)
            .map(|(old, t)| (Scene::new(old, size, time), t.max(0.)));
        self.print(left, top, size, pitch, 1., |i, j| match &old {
            None => scene.at(i, j),
            Some((old, t)) => {
                // A cell shrinks to nothing as the old sky, and comes back
                // as the new one.
                let turn = ((t * 1.5 - threshold(i, j) * 0.5) * 2.).clamp(0., 2.);
                let (tone, share) = if turn < 1. {
                    (old.at(i, j), 1. - turn)
                } else {
                    (scene.at(i, j), turn - 1.)
                };
                Tone::new(tone.light * share, tone.color)
            }
        })
    }

    /// A sky as a handful of points, for a row of hours. `lit` brings it
    /// from a quiet mark to full colour.
    pub fn sky_points(&self, sky: WeatherSky, x: f32, y: f32, lit: f32) {
        let rows = small(sky);
        let pale = self.is_pale();
        self.print(x, y, (SMALL.0, SMALL.1), SMALL_PITCH, 1., |i, j| {
            let (light, color) = match rows[j].as_bytes()[i] {
                b'Y' => (1., SUN[2]),
                b'y' => (0.62, SUN[1]),
                b'M' => (0.94, MOON[2]),
                b'm' => (0.5, MOON[1]),
                b'C' => (0.98, CLOUD[3]),
                b'c' => (0.72, CLOUD[2]),
                b'd' => (0.46, CLOUD[1]),
                b'b' => (0.8, RAIN),
                b'z' => (1., BOLT),
                b's' => (0.7, SNOW),
                b'f' => (0.6, MIST[2]),
                _ => return Tone::NONE,
            };
            // On a pale sheet the same marks are printed in a deeper ink.
            let color = if pale {
                mix(color, 0x16203c, 0.52)
            } else {
                color
            };
            Tone::new(light * (0.74 + 0.26 * lit), color)
        })
    }
    /// The size `sky_points` draws at.
    pub fn sky_points_size(&self) -> (f32, f32) {
        let pitch = self.grid(SMALL_PITCH);
        (SMALL.0 as f32 * pitch, SMALL.1 as f32 * pitch)
    }
}
/// The cells of a scene, in logical pixels.
const SCENE_PITCH: f32 = 3.2;
const SMALL: (usize, usize) = (9, 7);
const SMALL_PITCH: f32 = 3.;
#[rustfmt::skip]
fn small(sky: WeatherSky) -> [&'static str; 7] {
    use WeatherSky::*;
    match sky {
        ClearDay => [
            "....y....",
            ".y.....y.",
            "...YYY...",
            "y..YYY..y",
            "...YYY...",
            ".y.....y.",
            "....y....",
        ],
        ClearNight => [
            "...MMm...",
            "..MMm....",
            ".MMm...m.",
            ".MMm.....",
            ".MMMm....",
            "..MMMMMm.",
            "...mMMm..",
        ],
        PartlyCloudy => [
            "....yYYy.",
            "....YYYYy",
            "..CCCYYYy",
            ".CCCCCYy.",
            "CCCCCCCC.",
            "cccccccc.",
            ".dddddd..",
        ],
        PartlyCloudyNight => [
            ".....MM..",
            "....MM..m",
            ".cc.MM...",
            "cccc.MMMm",
            "ccccccmM.",
            "cccccccc.",
            ".dddddd..",
        ],
        Cloudy => [
            ".........",
            "...CCC...",
            ".CCCCCC..",
            "CCCCCCCCC",
            "ccccccccc",
            ".ddddddd.",
            ".........",
        ],
        Rain => [
            "...CCC...",
            ".CCCCCCC.",
            "ccccccccc",
            ".ddddddd.",
            "..b..b..b",
            ".b..b..b.",
            ".b..b..b.",
        ],
        Storm => [
            "...ccc...",
            ".ccccccc.",
            "ddddddddd",
            ".ddddddd.",
            "....zz...",
            "...zzz...",
            "...z.....",
        ],
        Snow => [
            "...CCC...",
            ".CCCCCCC.",
            "ccccccccc",
            ".........",
            ".s..s..s.",
            "...s..s..",
            ".s..s..s.",
        ],
        Fog => [
            ".........",
            "..fffff..",
            ".........",
            "ffffffff.",
            ".........",
            ".ffffffff",
            ".........",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cells(sky: WeatherSky, time: Option<f32>) -> Vec<Tone> {
        let size = (74, 26);
        let scene = Scene::new(sky, size, time);
        (0..size.0 * size.1)
            .map(|n| scene.at(n % size.0, n / size.0))
            .collect()
    }
    /// Each still says its weather by itself, and each scene moves.
    #[test]
    fn every_sky_has_a_full_still_and_its_own_motion() {
        let stills: Vec<_> = WeatherSky::ALL.iter().map(|s| cells(*s, None)).collect();
        for (i, (sky, still)) in WeatherSky::ALL.iter().zip(&stills).enumerate() {
            let lit = still.iter().filter(|t| t.light > 0.3).count();
            // A crescent is the least of them. None fills its well.
            assert!((70..1300).contains(&lit), "{sky:?}: {lit}");
            assert!(still.iter().any(|t| t.light > 0.75), "{sky:?}");
            assert!(still.iter().all(|t| t.light.is_finite()), "{sky:?}");
            assert!(stills[i + 1..].iter().all(|other| other != still));
            let start = cells(*sky, Some(0.));
            assert!((1..12).any(|k| cells(*sky, Some(k as f32 * 0.2)) != start));
            // No moment of it is empty, the wait between strikes included.
            for k in 0..30 {
                let now = cells(*sky, Some(k as f32 * 0.37));
                assert!(now.iter().filter(|t| t.light > 0.2).count() > 70, "{sky:?}")
            }
        }
    }
    #[test]
    fn a_cloud_is_bright_above_and_shaded_below() {
        let heap = Heap::new((0., 0., 1.), [-0.42, -0.82, 0.52], CLOUD, 1., 0.);
        let row = |v: f32| {
            let lit: Vec<_> = (-10..=10)
                .filter_map(|k| heap.at(k as f32 * 0.05, v))
                .map(|t| t.light)
                .collect();
            lit.iter().sum::<f32>() / lit.len() as f32
        };
        assert!(row(-0.4) > row(0.) && row(0.) > row(0.3) * 1.4);
        assert!(heap.at(0., FOOT + 0.01).is_none())
    }
    #[test]
    fn a_strike_flashes_and_leaves_an_ember() {
        let bolt = |t| Strike::new(Some(t)).bolt;
        assert!(bolt(0.1) > 0.8 && bolt(CYCLE * 0.8) < 0.4);
        assert!(bolt(CYCLE * 0.8) > 0.25);
        assert_eq!(Strike::new(None).bolt, 1.);
        // The next one takes another path.
        assert!(Strike::new(Some(0.1)).path != Strike::new(Some(CYCLE + 0.1)).path)
    }
    #[test]
    fn small_skies_are_whole_and_distinct() {
        for (i, sky) in WeatherSky::ALL.iter().enumerate() {
            assert!(small(*sky).iter().all(|r| r.len() == SMALL.0));
            assert!(WeatherSky::ALL[i + 1..]
                .iter()
                .all(|o| small(*o) != small(*sky)))
        }
    }
}
