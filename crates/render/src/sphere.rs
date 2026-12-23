//! A sphere of points for the voice views: the `Sphere` companion.
//!
//! The points lie in a sunflower spiral, so they are evenly spaced however
//! many there are, and how many there are follows the size. Patches of them
//! are dark, and what the sphere is doing is told by how the dark moves. The
//! two endings leave the sphere: its points travel to a check or a cross.
use super::board::{chance, soft, unit, Board, Inks};
use super::*;
use std::f32::consts::TAU;

/// What the sphere is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SphereState {
    /// Dark patches drift slowly.
    #[default]
    Rest,
    /// Lights from the middle out and swells with `level`.
    Listening,
    /// Arms of light wind round the pole.
    Thinking,
    /// A line of light sweeps from side to side.
    Searching,
    /// Rings leave the middle, as strong as `level`.
    Speaking,
    /// The points form a check.
    Done,
    /// The points form a cross.
    Failed,
}
impl SphereState {
    pub const ALL: [Self; 7] = [
        Self::Rest,
        Self::Listening,
        Self::Thinking,
        Self::Searching,
        Self::Speaking,
        Self::Done,
        Self::Failed,
    ];
}
/// The sphere at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sphere {
    pub state: SphereState,
    /// The state it is leaving and how far it has come, nought to one. The
    /// points change over one by one. Run it over about 0.45 s.
    pub from: Option<(SphereState, f32)>,
    /// How loud the voice is, for Listening and Speaking.
    pub level: f32,
}

/// The turn from one point of the spiral to the next.
const GOLDEN: f32 = 2.399_963_2;
/// Where the middle of the spiral points: toward the eye, and a little up
/// and to the left, where the lamp is.
const POLE: [f32; 3] = [-0.26, -0.34, 0.904];
/// The still that stands for any motion.
const STILL_AT: f32 = 1.7;

/// Where a point of the spiral is on a sphere one wide, `spin` round.
fn place(i: usize, count: usize, spin: f32) -> [f32; 3] {
    let up = 1. - 2. * (i as f32 + 0.5) / count as f32;
    let out = (1. - up * up).max(0.).sqrt();
    let (sin, cos) = (i as f32 * GOLDEN + spin).sin_cos();
    // Two directions across the pole, worked out once by hand.
    let [px, py, pz] = POLE;
    let flat = (px * px + pz * pz).sqrt();
    let across = [pz / flat, 0., -px / flat];
    let down = [-px * py / flat, flat, -py * pz / flat];
    [0, 1, 2].map(|n| POLE[n] * up + out * (across[n] * cos + down[n] * sin))
}
/// How a state lights a point, and how far it pushes it out.
fn light(
    state: SphereState,
    i: usize,
    at: [f32; 3],
    count: usize,
    t: f32,
    level: f32,
) -> (f32, f32) {
    let [x, y, z] = at;
    let patch = |t: f32| {
        let a = (x * 4.1 + t * 0.62 + 1.5 * (y * 2.9 - t * 0.41).sin()).sin();
        let b = (y * 4.4 - t * 0.5 + 1.7 * (x * 2.3 + z * 1.6 + t * 0.33).sin()).sin();
        soft((a + b + 0.45) * 1.6)
    };
    let q = x.hypot(y);
    match state {
        SphereState::Rest => (0.1 + 0.8 * patch(t), 0.),
        SphereState::Listening => {
            let lobes = 0.5 + 0.5 * (y.atan2(x) * 3. + t * 5.).sin();
            let cap = soft((0.16 + level * 1.02 - q) * 3.2);
            (
                cap.max(0.16 * patch(t)),
                level * q * q * (0.05 + 0.11 * lobes),
            )
        }
        SphereState::Thinking => {
            // The arms follow the spiral the points already make.
            let along = (i as f32 / count as f32).sqrt();
            let turn = i as f32 * GOLDEN;
            let arm = 0.5 + 0.5 * (turn * 3. - along * 11. + t * 4.2).cos();
            (0.06 + 0.94 * soft(arm * 1.5 - 0.35), 0.)
        }
        SphereState::Searching => {
            // A meridian: straight in the middle and round at the sides.
            let sweep = (t * 1.9).sin();
            let line = sweep * (1. - y * y).max(0.).sqrt();
            let going = (t * 1.9).cos().signum();
            let behind = (line - x) * going;
            let light = if behind < 0. {
                (1. + behind * 7.).max(0.)
            } else {
                (1. - behind * 1.25).max(0.).powi(2)
            };
            (0.07 + 0.93 * light, 0.05 * light * light)
        }
        SphereState::Speaking => {
            let wave = 0.5 + 0.5 * ((q * 1.45 - t * 1.15) * TAU).cos();
            let loud = 0.62 + 0.38 * level;
            let fall = 1. - 0.3 * q;
            (
                0.08 + 0.92 * soft(wave * 1.5 - 0.3) * loud * fall,
                0.09 * level * wave * q,
            )
        }
        // What is left of the sphere stands back behind the sign.
        SphereState::Done | SphereState::Failed => (0.07, 0.),
    }
}
/// A sign as a line through points of a box from -1 to 1. A point of it is
/// asked for by its share of the whole length.
fn sign(state: SphereState, share: f32) -> Option<(f32, f32)> {
    let strokes: [((f32, f32), (f32, f32)); 2] = match state {
        SphereState::Done => [
            ((-0.6, 0.04), (-0.16, 0.46)),
            ((-0.16, 0.46), (0.62, -0.44)),
        ],
        SphereState::Failed => [
            ((-0.46, -0.46), (0.46, 0.46)),
            ((0.46, -0.46), (-0.46, 0.46)),
        ],
        _ => return None,
    };
    let long = strokes.map(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1));
    let run = share * (long[0] + long[1]);
    let ((a, b), t) = if run <= long[0] {
        (strokes[0], run / long[0])
    } else {
        (strokes[1], (run - long[0]) / long[1])
    };
    Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
}
fn tint(state: SphereState, ink: Inks, p: Palette) -> u32 {
    let color = match state {
        SphereState::Done if !p.focus => 0x40dc9c,
        SphereState::Failed => 0xff5962,
        _ if p.style == InterfaceStyle::Sable => ink.hue,
        _ => return ink.ink,
    };
    if p.light && color != ink.hue {
        mix(color, 0, 0.42)
    } else {
        color
    }
}

impl Canvas<'_> {
    /// The sphere in a square `size` wide with its corner at (x, y): company
    /// for a voice view, or the sign beside a word. It reads from 18 px to
    /// 160 px. Pass seconds of the caller's own time, or none for a still.
    pub fn sphere(
        &self,
        (x, y): (f32, f32),
        size: f32,
        s: Sphere,
        phase: Option<f32>,
        hue: u32,
        p: Palette,
    ) {
        if size < 6. {
            return;
        }
        let ink = Inks::of(p, hue);
        let (t, level) = match phase {
            Some(t) => (t, unit(s.level)),
            None => (STILL_AT, 0.62),
        };
        self.board((x, y, size, size), 1., |b| {
            let middle = b.at(x + size / 2., y + size / 2.);
            let r = size * b.k * 0.43;
            if p.style != InterfaceStyle::Dither {
                ball(b, middle, r, ink, p)
            }
            points(b, middle, r, s, (t, level), ink, p)
        })
    }
}
/// What the points lie on: a bead of glass in Sable, one line in Focus.
fn ball(b: &mut Board, at: (f32, f32), r: f32, ink: Inks, p: Palette) {
    let edge = r * 1.09;
    if p.focus {
        return b.band(at, edge, b.k.max(1.), |_, _| (ink.ink, 0.3));
    }
    if ink.glow {
        b.glow(at.0, at.1, edge, edge, ink.hue, 0.12);
        b.glow(
            at.0 - r * 0.34,
            at.1 - r * 0.4,
            r * 0.8,
            r * 0.7,
            ink.hot,
            0.1,
        )
    }
    b.band(at, edge, b.k.max(1.), |turn, _| {
        // The lamp is at an eighth before the top, and leaves opposite.
        let lamp = ((turn + 0.125) * TAU).cos();
        let back = (-lamp).max(0.).powi(3) * 0.5;
        (ink.hot, 0.08 + 0.5 * lamp.max(0.).powi(2) + 0.4 * back)
    })
}
fn points(
    b: &mut Board,
    at: (f32, f32),
    r: f32,
    s: Sphere,
    (t, level): (f32, f32),
    ink: Inks,
    p: Palette,
) {
    let dither = p.style == InterfaceStyle::Dither;
    // Points far enough apart to be seen apart, at every size.
    let gap = (2.3 + r * 0.062) * if p.focus { 1.16 } else { 1. };
    let count = ((2. * TAU * r * r / (gap * gap)) as usize).clamp(48, 1500);
    let seen = count * 7 / 10;
    let leaving = s.from.filter(|(was, t)| *t < 1. && *was != s.state);
    // In Dither the grid holds still and only the light moves. The others
    // turn, faster while it thinks.
    let spin = match s.state {
        _ if dither => 0.,
        SphereState::Thinking => t * 0.32,
        _ => t * 0.07,
    };
    // As many points as a sign needs to look drawn. They come from about the
    // pole, which is never turned away.
    let near = count * 28 / 100;
    let signs = ((r * 1.9 / (gap * 0.74)) as usize).clamp(9, 40).min(near);
    let (now, was) = (
        tint(s.state, ink, p),
        leaving.map(|(state, _)| tint(state, ink, p)),
    );
    for i in 0..seen {
        let place = place(i, count, spin);
        if place[2] <= 0.04 {
            continue;
        }
        // One point in so many is called to the sign.
        let call = i * signs / near;
        let called = i < near && (i == 0 || call != (i - 1) * signs / near);
        // A sign is lit in its own colour and not in the accent.
        let ends = |state| called && sign(state, 0.).is_some();
        let pose = |state| {
            let (light, push) = light(state, i, place, count, t, level);
            let out = r * (1. + push);
            let share = (call as f32 + 0.5) / signs as f32;
            match sign(state, share).filter(|_| called) {
                Some((u, v)) => ([u * r, v * r, 1.], 1.),
                None => ([place[0] * out, place[1] * out, place[2]], light),
            }
        };
        let (mut spot, mut light) = pose(s.state);
        let mut color = now;
        if let (Some((state, t)), Some(was)) = (leaving, was) {
            let (old, dim) = pose(state);
            let t = soft(t * 1.5 - 0.5 * chance(i as u32));
            spot = [0, 1, 2].map(|n| old[n] + (spot[n] - old[n]) * t);
            light = dim + (light - dim) * t;
            color = mix(was, now, t)
        }
        let deep = 0.5 + 0.5 * spot[2];
        let (u, v) = (at.0 + spot[0], at.1 + spot[1]);
        if dither {
            // Whole pixels: a lit point is a block, and one that waits is a
            // hollow cell, or a single pixel where that has no room.
            let most = (gap * 0.62).round().max(2.) * (0.62 + 0.38 * deep);
            let hollow = most >= 2.6 && light < 0.36;
            let share = if hollow { 0.8 } else { 0.3 + 0.7 * light };
            let side = (share * most).round().max(1.) as i32;
            let corner = |v: f32| (v - side as f32 / 2.).round() as i32;
            let strength = (0.24 + 0.76 * light) * (0.4 + 0.6 * deep);
            if hollow {
                b.hollow(corner(u), corner(v), side, side, color, strength * 0.8);
                continue;
            }
            let peak = if ends(s.state) { 0. } else { 0.5 };
            let color = mix(color, ink.hue, soft(light * 3. - 2.) * peak);
            b.block(corner(u), corner(v), side, side, color, strength);
            continue;
        }
        let round = gap * 0.27 * (0.62 + 0.38 * deep) * (0.72 + 0.5 * light);
        if ink.glow && !p.focus && light > 0.6 && gap > 3. {
            let halo = round * 2.6;
            b.glow(u, v, halo, halo, color, 0.4 * (light - 0.6) * deep)
        }
        let (color, strength) = if p.focus {
            (color, (0.16 + 0.74 * light) * (0.35 + 0.65 * deep))
        } else {
            let peak = match (ends(s.state), p.light) {
                (false, _) => ink.hot,
                (_, true) => mix(color, 0, 0.3),
                (_, false) => mix(color, 0xffffff, 0.5),
            };
            let hot = mix(color, peak, soft(light * 1.6 - 0.7) * 0.75);
            (hot, (0.2 + 0.8 * light) * (0.35 + 0.65 * deep))
        };
        b.dot(u, v, round.max(0.55), color, strength)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_spiral_is_even_and_on_the_sphere() {
        for count in [60, 400, 1500] {
            let all: Vec<_> = (0..count).map(|i| place(i, count, 0.4)).collect();
            for [x, y, z] in &all {
                assert!(((x * x + y * y + z * z).sqrt() - 1.).abs() < 1e-3)
            }
            // The nearest neighbour is about as far from every point.
            let gap = (2. * TAU / count as f32).sqrt();
            for a in all.iter().step_by(count / 30) {
                let near = all
                    .iter()
                    .filter(|b| *b != a)
                    .map(|b| (0..3).map(|n| (a[n] - b[n]).powi(2)).sum::<f32>().sqrt())
                    .fold(f32::MAX, f32::min);
                assert!((0.5..1.1).contains(&(near / gap)), "{count} {}", near / gap)
            }
        }
    }
    /// Every state is a picture of its own in every style, at the smallest
    /// size and at the largest, and moves when it is given time.
    #[test]
    fn states_are_told_apart_at_every_size() {
        let (r, _) = headless(8, 8).unwrap();
        for style in [
            InterfaceStyle::Sable,
            InterfaceStyle::Dither,
            InterfaceStyle::Focus,
        ] {
            let p = Palette {
                style,
                focus: style == InterfaceStyle::Focus,
                ..Palette::solid(0, 0)
            };
            for size in [18., 40., 160.] {
                let draw = |state, phase| {
                    let sphere = Sphere {
                        state,
                        level: 0.6,
                        ..Default::default()
                    };
                    r.snapshot(size, size, 1., |c| {
                        c.sphere((0., 0.), size, sphere, phase, VIOLET, p)
                    })
                    .unwrap()
                    .pixels
                };
                let stills = SphereState::ALL.map(|state| draw(state, None));
                for (n, still) in stills.iter().enumerate() {
                    let state = SphereState::ALL[n];
                    let lit = still.iter().skip(3).step_by(4).filter(|a| **a > 90).count();
                    assert!(lit > 12, "{style:?} {size} {state:?} {lit}");
                    for other in &stills[n + 1..] {
                        let far = still
                            .iter()
                            .zip(other)
                            .filter(|(a, b)| a.abs_diff(**b) > 60);
                        assert!(far.count() > 40, "{style:?} {size} {state:?}")
                    }
                    if !matches!(state, SphereState::Done | SphereState::Failed) {
                        assert_ne!(draw(state, Some(0.)), draw(state, Some(0.9)))
                    }
                }
            }
        }
    }
    #[test]
    fn a_change_of_state_starts_and_ends_whole() {
        let (r, _) = headless(8, 8).unwrap();
        let p = Palette::solid(0, 0);
        let draw = |state, from| {
            let sphere = Sphere {
                state,
                from,
                level: 0.5,
            };
            r.snapshot(64., 64., 1., |c| {
                c.sphere((0., 0.), 64., sphere, Some(2.), VIOLET, p)
            })
            .unwrap()
            .pixels
        };
        use SphereState::*;
        let done = draw(Done, None);
        assert_eq!(draw(Done, Some((Searching, 1.))), done);
        let half = draw(Done, Some((Searching, 0.5)));
        assert!(half != done && half != draw(Searching, None))
    }
}
