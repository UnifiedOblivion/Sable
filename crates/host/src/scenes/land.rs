//! The place every picture is taken in: a lake between mountains at the end
//! of a day. It is a height field with a camera in it, so that one place can
//! be shown three ways. Sable gets its light, Dither its light as points, and
//! Focus the lines that run across it.
//!
//! Nothing here comes from a file. The same size gives the same picture.
type V3 = [f32; 3];
/// Threads that draw it. Another program may be measuring on this PC.
const HANDS: usize = 6;
/// Where the horizon is, as a share of the height, and how wide the view is.
pub const HORIZON: f32 = 0.585;
const WIDE: f32 = 1.02;
/// The camera's height over the water, and as far as it can see.
const EYE: f32 = 0.62;
const FAR: f32 = 90.;
/// Where the sun stands: right of the middle and up from the horizon, both
/// as the camera sees them.
pub const SUN: (f32, f32) = (0.085, 0.118);
pub const DISC: f32 = 0.034;

/// What one point of the picture shows.
#[derive(Clone, Copy, Default)]
pub struct Spot {
    /// Its colour in Sable, ready to be shown.
    pub color: V3,
    /// How light it is where only light counts.
    pub light: f32,
    /// How far away it is, straight ahead. The lines of Focus follow it.
    pub depth: f32,
    /// Nought on land, one on the water, two in the sky.
    pub kind: f32,
}
pub struct Land {
    pub w: usize,
    pub h: usize,
    pub spots: Vec<Spot>,
}
impl Land {
    pub fn new(w: usize, h: usize) -> Self {
        let place = |x: usize, y: usize| {
            let across = (x as f32 + 0.5 - w as f32 / 2.) / h as f32;
            (across, HORIZON - (y as f32 + 0.5) / h as f32)
        };
        let mut once = vec![Spot::default(); w * h];
        in_rows(&mut once, w, |x, y, spot| {
            let (across, up) = place(x, y);
            *spot = glance(across, up)
        });
        // An edge is looked at four times more, so that no ridge has steps.
        let mut spots = once.clone();
        in_rows(&mut spots, w, |x, y, spot| {
            let near = |x: usize, y: usize| &once[y.min(h - 1) * w + x.min(w - 1)];
            let around = [
                near(x + 1, y),
                near(x.saturating_sub(1), y),
                near(x, y + 1),
                near(x, y.saturating_sub(1)),
            ];
            if around.iter().any(|s| spot.parts_from(s)) {
                let (across, up) = place(x, y);
                *spot = look(across, up, 1. / h as f32)
            }
        });
        Self { w, h, spots }
    }
    /// The land as `path` keeps it, or a new one that is kept there. It is
    /// the slowest thing in any picture, and every picture stands on it.
    pub fn kept(path: &std::path::Path, w: usize, h: usize) -> Self {
        const EACH: usize = 6 * 4;
        let bytes = std::fs::read(path).unwrap_or_default();
        if bytes.len() == w * h * EACH {
            let spots = bytes.as_chunks::<EACH>().0.iter().map(|b| {
                let v = |i: usize| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
                Spot {
                    color: [v(0), v(1), v(2)],
                    light: v(3),
                    depth: v(4),
                    kind: v(5),
                }
            });
            let spots = spots.collect();
            return Self { w, h, spots };
        }
        let land = Self::new(w, h);
        let parts = |s: &Spot| [s.color[0], s.color[1], s.color[2], s.light, s.depth, s.kind];
        let bytes = land.spots.iter().flat_map(parts);
        let bytes: Vec<u8> = bytes.flat_map(f32::to_le_bytes).collect();
        std::fs::write(path, bytes).unwrap();
        land
    }
    /// The point at a share of the width and the height.
    pub fn at(&self, u: f32, v: f32) -> Spot {
        let x = (u * self.w as f32 - 0.5).clamp(0., self.w as f32 - 1.001);
        let y = (v * self.h as f32 - 0.5).clamp(0., self.h as f32 - 1.001);
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let s = |i: usize, j: usize| &self.spots[j * self.w + i];
        let four = [s(i, j), s(i + 1, j), s(i, j + 1), s(i + 1, j + 1)];
        let mix = |f: &dyn Fn(&Spot) -> f32| {
            let [a, b, c, d] = four.map(f);
            let (top, foot) = (a + (b - a) * fx, c + (d - c) * fx);
            top + (foot - top) * fy
        };
        Spot {
            color: [0, 1, 2].map(|k| mix(&|s| s.color[k])),
            light: mix(&|s| s.light),
            depth: mix(&|s| s.depth),
            kind: mix(&|s| s.kind),
        }
    }
}
impl Spot {
    /// Whether an edge runs between two points that lie side by side.
    fn parts_from(&self, other: &Self) -> bool {
        self.kind != other.kind
            || (self.light - other.light).abs() > 0.035
            || (self.depth - other.depth).abs() > 0.03 * self.depth
    }
}
/// Do something with every point of a picture `w` wide, on a few threads.
/// Rows are dealt in turn, since the ones with mountains take longer.
pub fn in_rows<T: Send>(points: &mut [T], w: usize, each: impl Fn(usize, usize, &mut T) + Sync) {
    let mut rows: Vec<Vec<(usize, &mut [T])>> = (0..HANDS).map(|_| vec![]).collect();
    for (y, row) in points.chunks_mut(w).enumerate() {
        rows[y % HANDS].push((y, row))
    }
    let each = &each;
    std::thread::scope(|s| {
        for rows in rows {
            s.spawn(move || {
                for (y, row) in rows {
                    for (x, point) in row.iter_mut().enumerate() {
                        each(x, y, point)
                    }
                }
            });
        }
    })
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn times(a: V3, k: f32) -> V3 {
    a.map(|v| v * k)
}
fn blend(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: V3) -> V3 {
    times(a, 1. / dot(a, a).sqrt().max(1e-6))
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add((y as u32).wrapping_mul(0x85eb_ca77));
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    ((n ^ (n >> 15)) >> 8) as f32 / 16_777_216.
}
/// Smooth noise from nought to one.
fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * t * (t * (t * 6. - 15.) + 10.);
    let (u, v) = (ease(x - i), ease(y - j));
    let (i, j) = (i as i32, j as i32);
    let (a, b) = (hash(i, j), hash(i + 1, j));
    let (c, d) = (hash(i, j + 1), hash(i + 1, j + 1));
    let (top, foot) = (a + (b - a) * u, c + (d - c) * u);
    top + (foot - top) * v
}
/// Several of them, each finer and turned against the one before.
fn cloudy(mut x: f32, mut y: f32, layers: usize) -> f32 {
    let (mut sum, mut share, mut all) = (0., 0.5, 0.);
    for _ in 0..layers {
        sum += share * noise(x, y);
        all += share;
        share *= 0.5;
        (x, y) = (1.62 * x + 1.18 * y + 7.1, 1.62 * y - 1.18 * x + 3.7)
    }
    sum / all
}
/// The same folded into crests, and worn smooth where it is low.
fn crests(mut x: f32, mut y: f32, layers: usize) -> f32 {
    // What all the layers there could be come to. A few of them are then
    // never higher than all of them.
    const ALL: f32 = 0.926;
    let (mut sum, mut share, mut keep) = (0., 0.5, 1.);
    for _ in 0..layers {
        let fold = 1. - (2. * noise(x, y) - 1.).abs();
        let half = fold.sqrt();
        let fold = fold * half * half.sqrt();
        sum += share * fold * keep;
        keep = (fold * 1.5).clamp(0.12, 1.);
        share *= 0.46;
        (x, y) = (1.62 * x + 1.18 * y + 11.3, 1.62 * y - 1.18 * x + 5.9)
    }
    sum / ALL
}
/// The land's height over the water. The lake lies along the middle and
/// bends once. Its shores rise into mountains, and a range closes it off.
fn land(x: f32, z: f32, layers: usize) -> f32 {
    let bend = 0.9 * (z * 0.16 + 0.6).sin() + 0.02 * z;
    let half = 1.5 + 0.22 * z - 0.004 * z * z + 0.55 * (noise(z * 0.55, 3.) - 0.5) * (1. + 0.1 * z);
    let off = (x - bend).abs() - half.max(0.4);
    let shore = smooth(-0.4, 9., off);
    // The gap in the range is where the sun goes down.
    let gap = 1. - 0.62 * (-((x - 0.09 * z) / (0.11 * z + 0.5)).powi(2)).exp();
    let range = smooth(26., 44., z) * gap;
    let rise = (shore * 5.6 + range * 7.2).min(8.5);
    let form = crests(x * 0.135 + 4.2, z * 0.135 + 1.4, layers);
    let low = 0.16 * off.min(1.5) * (1. - range);
    low + rise * (0.16 + 0.84 * form) - 0.05
}
fn sun() -> V3 {
    unit([SUN.0 * WIDE, SUN.1 * WIDE, 1.])
}
/// The sky toward `d`, without the disc: amber where the sun goes down, rose
/// above that, and deep blue at the top.
fn sky(d: V3) -> V3 {
    let up = d[1].max(0.);
    let near = dot(d, sun()).max(0.);
    let mut c = blend([0.78, 0.27, 0.18], [0.27, 0.1, 0.27], smooth(0., 0.17, up));
    c = blend(c, [0.058, 0.045, 0.18], smooth(0.08, 0.36, up));
    c = blend(c, [0.01, 0.012, 0.052], smooth(0.26, 0.62, up));
    // Away from the sun the horizon is cooler.
    let side = smooth(0.985, 0.72, near) * (1. - smooth(0., 0.34, up));
    c = blend(c, [0.13, 0.07, 0.24], 0.8 * side);
    let glow = near.powf(9.) * 0.16 + near.powf(70.) * 0.42 + near.powf(900.) * 0.8;
    add(c, times([1., 0.5, 0.24], glow))
}
/// Long thin clouds that the sun lights from below.
fn clouds(d: V3, c: V3) -> V3 {
    if d[1] <= 0.012 {
        return c;
    }
    let k = 1. / (d[1] + 0.11);
    let (x, z) = (d[0] * k, d[2] * k);
    let veil = cloudy(x * 0.75 + 2.3, z * 2.3 + 0.8, 5);
    let much = smooth(0.52, 0.86, veil) * smooth(0.012, 0.1, d[1]) * smooth(0.95, 0.3, d[1]);
    let near = dot(d, sun()).max(0.);
    let lit = blend([0.17, 0.09, 0.26], [1.15, 0.43, 0.25], near.powf(8.));
    blend(c, lit, 0.62 * much)
}
/// How far the land is from `from` toward `d`, if it is in the way.
fn meet(from: V3, d: V3, layers: usize) -> Option<f32> {
    let mut t = 0.05;
    let mut last = t;
    for _ in 0..420 {
        let p = add(from, times(d, t));
        if p[1] > 9.5 && d[1] >= 0. || t > FAR {
            return None;
        }
        // Four layers are at most a third of a unit too low. That will do
        // until the ground is near.
        let mut over = p[1] - land(p[0], p[2], 4);
        if over < 0.5 {
            over = p[1] - land(p[0], p[2], layers)
        }
        if over < 0.0003 * t {
            // Between the last two steps it went under. Halve in on it.
            let (mut near, mut deep) = (last, t);
            for _ in 0..9 {
                let mid = (near + deep) / 2.;
                let p = add(from, times(d, mid));
                if p[1] < land(p[0], p[2], layers) {
                    deep = mid
                } else {
                    near = mid
                }
            }
            return Some(deep);
        }
        last = t;
        t += (0.24 * over).max(0.0022 * t)
    }
    None
}
/// The air between here and there: warm toward the sun, thick over the water.
fn haze(c: V3, d: V3, t: f32, y: f32) -> V3 {
    let near = dot(unit([d[0], 0., d[2]]), unit([sun()[0], 0., sun()[2]])).max(0.);
    let warm = blend([0.115, 0.075, 0.23], [0.86, 0.34, 0.21], near.powf(18.));
    let thick = 0.021 * (1. + 2.6 * (-y.max(0.) * 1.15).exp());
    blend(c, warm, 1. - (-t * thick).exp())
}
fn ground(p: V3, d: V3, t: f32) -> V3 {
    let e = 0.0016 * t + 0.004;
    let h = |x: f32, z: f32| land(x, z, 9);
    let n = unit([
        h(p[0] - e, p[2]) - h(p[0] + e, p[2]),
        2. * e,
        h(p[0], p[2] - e) - h(p[0], p[2] + e),
    ]);
    let s = sun();
    let mut open = 1f32;
    let mut far = 0.08;
    for _ in 0..22 {
        let q = add(p, times(s, far));
        let over = q[1] - land(q[0], q[2], 5);
        open = open.min(14. * over / far);
        far += (0.5 * over).clamp(0.05, 1.2)
    }
    let open = smooth(-0.25, 1., open);
    // Snow lies where it is high and not steep.
    let snow = smooth(0.42, 0.72, n[1] + 0.12 * noise(p[0] * 3., p[2] * 3.))
        * smooth(1.3, 3., p[1] + 1.2 * noise(p[0], p[2]));
    let stone = blend([0.055, 0.045, 0.085], [0.6, 0.56, 0.74], snow);
    let above = 0.5 + 0.5 * n[1];
    let lit = dot(n, s).max(0.) * open;
    let light = add(
        times([0.26, 0.22, 0.62], 0.5 * above),
        times([3.3, 1.5, 0.82], lit),
    );
    haze([0, 1, 2].map(|k| stone[k] * light[k]), d, t, p[1])
}
/// The sun itself, soft at its edge.
fn disc(d: V3) -> f32 {
    let off = [
        d[0] / d[2] / WIDE - SUN.0,
        d[1] / d[2] / WIDE - SUN.1,
    ];
    smooth(DISC + 0.0012, DISC - 0.0012, off[0].hypot(off[1]))
}
fn above(d: V3) -> V3 {
    let c = clouds(d, sky(d));
    blend(c, [3.1, 2.1, 1.35], disc(d))
}
/// The lake: the world upside down, broken by long low waves.
fn water(p: V3, d: V3, t: f32) -> V3 {
    // Waves finer than a pixel are left out, or they would sparkle.
    let fine = 1. / (1. + 0.05 * t * t);
    let wave = |x: f32, z: f32| {
        cloudy(x * 1.1 + 9., z * 3.4, 3) * 0.9 + 0.35 * fine * cloudy(x * 5., z * 15. + 4., 3)
    };
    let e = 0.02 + 0.004 * t;
    let calm = 0.0125 * (0.35 + 1.1 * noise(p[0] * 0.24 + 8., p[2] * 0.5));
    let n = unit([
        (wave(p[0] - e, p[2]) - wave(p[0] + e, p[2])) * calm / e,
        1.,
        (wave(p[0], p[2] - e) - wave(p[0], p[2] + e)) * calm / e,
    ]);
    let k = 2. * dot(d, n);
    let mut r = [d[0] - k * n[0], d[1] - k * n[1], d[2] - k * n[2]];
    r[1] = r[1].max(0.004);
    let r = unit(r);
    let start = [p[0], 0.002, p[2]];
    let seen = match meet(start, r, 6) {
        Some(far) => ground(add(start, times(r, far)), r, far),
        None => above(r),
    };
    let glance = 0.06 + 0.94 * (1. - (-d[1]).clamp(0., 1.)).powi(5);
    let deep = [0.012, 0.014, 0.05];
    haze(blend(deep, seen, glance), d, 0.6 * t, 0.)
}
/// Bright light rolls off instead of being cut.
fn shown(c: V3) -> V3 {
    c.map(|v| {
        let v = v.max(0.) * 0.92;
        let v = v * (2.51 * v + 0.03) / (v * (2.43 * v + 0.59) + 0.14);
        v.clamp(0., 1.).powf(1. / 2.2)
    })
}
fn look(across: f32, up: f32, px: f32) -> Spot {
    const HALF: f32 = 0.25;
    let mut all = Spot::default();
    for (i, j) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
        let s = glance(across + i * HALF * px, up + j * HALF * px);
        all.color = add(all.color, times(s.color, 0.25));
        all.light += 0.25 * s.light;
        all.depth += 0.25 * s.depth;
        all.kind += 0.25 * s.kind
    }
    all
}
fn glance(across: f32, up: f32) -> Spot {
    let d = unit([across * WIDE, up * WIDE, 1.]);
    let from = [0., EYE, 0.];
    let lake = if d[1] < 0. { -EYE / d[1] } else { f32::MAX };
    let hit = meet(from, d, 9).filter(|t| *t < lake);
    let (c, t, kind) = match hit {
        Some(t) => (ground(add(from, times(d, t)), d, t), t, 0.),
        None if lake < FAR => (water(add(from, times(d, lake)), d, lake), lake, 1.),
        None => (above(d), FAR, 2.),
    };
    let color = shown(c);
    Spot {
        color,
        light: 0.3 * color[0] + 0.55 * color[1] + 0.15 * color[2],
        depth: t * d[2],
        kind,
    }
}
/// A little noise that keeps a gradient from showing its steps.
pub fn grain(x: usize, y: usize) -> f32 {
    let a = hash(x as i32, y as i32);
    let b = hash(x as i32 + 4099, y as i32 + 8191);
    a - b
}
