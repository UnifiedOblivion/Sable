//! The light that travels the Notch's rim while Sable listens, thinks,
//! searches or speaks. It fades with the state and owns nothing at rest.
use super::*;
use render::avatar::turn;

/// Points the rim is measured at: eight along each curve or side.
const STEPS: usize = 8;
const POINTS: usize = STEPS * 8 + 1;
/// How often the light moves on under Balanced motion.
const BEAT: f32 = 1. / 15.;

pub struct Edge {
    pub mode: EdgeLight,
    /// 0 while the rim is dark, 1 once the light is up.
    pub on: Spring,
    mood: Mood,
    clock: f32,
    /// Seconds not yet given to the light under Balanced motion.
    owed: f32,
    /// Where the light is, from 0 at the left shoulder to 1 at the right.
    at: f32,
    /// 1 while two lights run outward from the middle, as an answer is read.
    pair: Spring,
    /// The voice, eased so the light breathes instead of flickering.
    swell: f32,
}
impl Default for Edge {
    fn default() -> Self {
        Self {
            mode: EdgeLight::default(),
            on: Spring::default(),
            mood: Mood::Listening,
            clock: 0.,
            owed: 0.,
            at: 0.5,
            pair: Spring::default(),
            swell: 0.,
        }
    }
}
impl Edge {
    /// Move on by `dt`. `lit` is what Sable is doing, if it lights the rim.
    /// Returns whether the light is still coming or going.
    pub(super) fn update(
        &mut self,
        lit: Option<Mood>,
        level: f32,
        dt: f32,
        reduced: bool,
        instant: bool,
        calm: bool,
    ) -> bool {
        let lit = lit.filter(|_| self.mode != EdgeLight::Off);
        if let Some(mood) = lit {
            self.mood = mood;
        }
        let moving = self.on.fade(lit.is_some(), 0.3, 0.36, dt, instant);
        if self.on.x == 0. {
            return moving;
        }
        self.owed += dt;
        if calm && !reduced && self.owed < BEAT {
            return moving;
        }
        let dt = std::mem::take(&mut self.owed);
        self.swell += (level.clamp(0., 1.) - self.swell) * (1. - (-dt * 11.).exp());
        let speaking = self.mood == Mood::Speaking;
        self.pair
            .step(if speaking { 1. } else { 0. }, 12., dt, instant);
        if reduced {
            // It holds the middle of the lower lip and does not travel.
            (self.at, self.clock, self.swell) = (0.5, 0.8, 0.5);
            return moving;
        }
        // Listening drifts, thinking crosses the whole rim, a search scans.
        let (pace, reach) = match self.mood {
            Mood::Listening => (0.8, 0.26),
            Mood::Thinking => (1.7, 0.5),
            Mood::Searching => (3., 0.44),
            _ => (1.5, 0.),
        };
        self.clock = (self.clock + dt * pace) % (TAU * 100.);
        let target = 0.5 + reach * self.clock.sin();
        self.at += (target - self.at) * (1. - (-dt * 7.).exp());
        moving
    }
}

/// The free rim of the Notch from its left shoulder to its right, measured
/// so a light moves along it at an even pace.
struct Rim {
    points: [(f32, f32); POINTS],
    along: [f32; POINTS],
}
impl Rim {
    /// `path` starts with the side at the screen edge, which carries no
    /// light, and runs clockwise from there.
    fn new(path: &[Path; 9]) -> Self {
        let mut points = [(0., 0.); POINTS];
        let end = |p: &Path| match *p {
            Move(x, y) | Line(x, y) | Curve(.., x, y) => (x, y),
        };
        let mut from = end(&path[0]);
        points[POINTS - 1] = from;
        for (i, part) in path[1..].iter().enumerate() {
            for k in 1..=STEPS {
                let t = k as f32 / STEPS as f32;
                let s = 1. - t;
                points[POINTS - 1 - (i * STEPS + k)] = match *part {
                    Move(x, y) | Line(x, y) => (from.0 * s + x * t, from.1 * s + y * t),
                    Curve(a, b, c, d, x, y) => {
                        let mix = |p, q, r, z| {
                            s * s * s * p + 3. * s * s * t * q + 3. * s * t * t * r + t * t * t * z
                        };
                        (mix(from.0, a, c, x), mix(from.1, b, d, y))
                    }
                };
            }
            from = end(part);
        }
        let mut along = [0.; POINTS];
        for i in 1..POINTS {
            let (a, b) = (points[i - 1], points[i]);
            along[i] = along[i - 1] + (b.0 - a.0).hypot(b.1 - a.1);
        }
        Self { points, along }
    }
    fn length(&self) -> f32 {
        self.along[POINTS - 1]
    }
    /// The point `s` along the rim, moved `inset` into the Notch.
    fn at(&self, s: f32, inset: f32) -> (f32, f32) {
        let s = s.clamp(0., self.length());
        let i = self.along.partition_point(|v| *v < s).clamp(1, POINTS - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let span = (self.along[i] - self.along[i - 1]).max(0.001);
        let t = (s - self.along[i - 1]) / span;
        let (dx, dy) = ((b.0 - a.0) / span, (b.1 - a.1) / span);
        (
            a.0 + (b.0 - a.0) * t + dy * inset,
            a.1 + (b.1 - a.1) * t - dx * inset,
        )
    }
}

impl Island {
    /// What lights the rim now. A recording and a review have a colour or a
    /// decision of their own to show, and stay plain.
    pub(super) fn edge_mood(&self) -> Option<Mood> {
        (self.state == State::Active
            && !self.recording
            && !self.reviewing
            && !matches!(self.mood, Mood::Idle))
        .then_some(self.mood)
    }
    /// The rim runs round a pale sheet where there is one under the head, and
    /// round black hardware where there is not.
    fn edge_hue(&self, c: &Canvas) -> u32 {
        if c.is_pale() {
            self.hue
        } else {
            self.lamp()
        }
    }
    /// The light on the rim, in the hand of the current style: a glint that
    /// splits into colour, a run of lit points, or one soft line.
    pub(super) fn draw_edge(&self, c: &Canvas, body: &Shape, path: &[Path; 9], p: Palette) {
        let edge = &self.edge;
        if edge.on.x <= 0.004 || p.contrast || edge.mode == EdgeLight::Off {
            return;
        }
        let vivid = edge.mode == EdgeLight::Vivid;
        let rim = Rim::new(path);
        let length = rim.length();
        // One light where the state puts it, and a pair that leaves the
        // middle together. Each takes over from the other.
        let out = (edge.clock * 0.42).fract();
        let pair = edge.pair.x.clamp(0., 1.);
        let wake = (std::f32::consts::PI * out).sin().max(0.).powf(0.7) * pair;
        for (at, share) in [
            (edge.at, 1. - pair),
            (0.5 - 0.46 * out, wake),
            (0.5 + 0.46 * out, wake),
        ] {
            // Nothing is lit where the rim runs into the screen edge.
            let ends = (at.min(1. - at) / 0.07).clamp(0., 1.);
            let a = edge.on.x * share * ends * (0.5 + 0.5 * edge.swell);
            if a <= 0.004 {
                continue;
            }
            let s = at * length;
            if p.focus {
                let reach = 74. + 70. * edge.swell;
                c.lit_radial_edge(
                    body,
                    rim.at(s, 0.),
                    (reach, reach),
                    &[
                        (0., self.edge_hue(c), 1.),
                        (0.35, self.edge_hue(c), 0.6),
                        (1., self.edge_hue(c), 0.),
                    ],
                    a * if vivid { 1.4 } else { 1.05 },
                    if vivid { 2.6 } else { 1.8 },
                );
            } else if self.dither > 0. {
                self.edge_points(c, &rim, s, a, vivid)
            } else {
                self.edge_glint(c, body, &rim, s, a, vivid)
            }
        }
    }
    fn edge_glint(&self, c: &Canvas, body: &Shape, rim: &Rim, s: f32, a: f32, vivid: bool) {
        let swell = self.edge.swell;
        let hue = self.edge_hue(c);
        let core = c.hot(hue, 0.94);
        let (warm, cool) = (turn(hue, -52.), turn(hue, 44.));
        let part = |ds: f32, reach: f32, ink: u32, alpha: f32, stroke: f32| {
            c.lit_radial_edge(
                body,
                rim.at(s + ds, 0.),
                (reach, reach),
                &[(0., ink, 1.), (0.4, ink, 0.5), (1., ink, 0.)],
                (alpha * a).min(1.),
                stroke,
            )
        };
        let split = 24. + 22. * swell;
        if vivid {
            part(0., 84. + 60. * swell, hue, 0.2, 9.);
        }
        part(
            0.,
            78. + 60. * swell,
            hue,
            if vivid { 0.85 } else { 0.55 },
            3.2,
        );
        part(
            -split,
            38. + 18. * swell,
            warm,
            if vivid { 1. } else { 0.75 },
            1.9,
        );
        part(
            split,
            38. + 18. * swell,
            cool,
            if vivid { 1. } else { 0.75 },
            1.9,
        );
        part(0., 20. + 20. * swell, core, 1.2, 1.5);
    }
    /// Points on an even beat along the rim. An ordered threshold decides
    /// which are lit, so the run breaks up at its ends as a print does.
    fn edge_points(&self, c: &Canvas, rim: &Rim, s: f32, a: f32, vivid: bool) {
        const BEAT: f32 = 4.;
        const ORDER: [f32; 4] = [0.125, 0.625, 0.375, 0.875];
        let reach = 30. + 46. * self.edge.swell;
        let mut tiers = [[(0., 0.); 160]; 3];
        let mut counts = [0; 3];
        for row in 0..if vivid { 2 } else { 1 } {
            let first = ((s - reach * 2.) / BEAT).ceil().max(1.) as usize;
            let last = ((s + reach * 2.).min(rim.length() - BEAT) / BEAT) as usize;
            for i in first..=last {
                let d = (i as f32 * BEAT - s) / reach;
                let light = (-d * d).exp() * if row == 0 { 1. } else { 0.62 };
                let tier = (light * 3. + ORDER[(i + 2 * row) % 4] - 0.25) as usize;
                if tier == 0 {
                    continue;
                }
                let tier = tier.min(3) - 1;
                if counts[tier] < 160 {
                    let at = rim.at(i as f32 * BEAT, 3.5 + 4. * row as f32);
                    tiers[tier][counts[tier]] = (c.snap(at.0), c.snap(at.1));
                    counts[tier] += 1;
                }
            }
        }
        let hue = self.edge_hue(c);
        for (n, (r, ink, alpha)) in [
            (0.75, hue, 0.62),
            (1.05, c.hot(hue, 0.3), 0.9),
            (1.3, c.hot(hue, 0.8), 1.),
        ]
        .into_iter()
        .enumerate()
        {
            c.dots(&tiers[n][..counts[n]], r, ink, (alpha * a * 1.5).min(1.))
        }
    }
}

/// The light comes with a state, goes with it, and leaves nothing running.
#[test]
fn the_rim_is_lit_only_while_sable_works() {
    let mut i = Island {
        state: State::Active,
        mood: Mood::Thinking,
        ..Default::default()
    };
    for _ in 0..60 {
        i.update(1. / 60., false);
    }
    assert_eq!(i.edge.on.x, 1.);
    i.state = State::Rest;
    let mut frames = 0;
    while i.update(1. / 60., false) {
        frames += 1;
        assert!(frames < 240);
    }
    assert_eq!(i.edge.on.x, 0.);
    // Off, a recording and a review never light it.
    i.state = State::Active;
    i.recording = true;
    i.update(1., true);
    assert_eq!(i.edge.on.x, 0.);
    i.recording = false;
    i.edge.mode = EdgeLight::Off;
    i.update(1., true);
    assert_eq!(i.edge.on.x, 0.);
    // Reduced motion seats it at once and holds it still.
    i.edge.mode = EdgeLight::Vivid;
    i.update(0.01, true);
    let at = (i.edge.at, i.edge.clock);
    i.update(0.4, true);
    assert_eq!((i.edge.on.x, i.edge.at, i.edge.clock), (1., at.0, at.1));
}
/// A light at an even pace crosses equal lengths of rim, and a point moved
/// inward lands inside the Notch.
#[test]
fn the_rim_is_measured_evenly_from_shoulder_to_shoulder() {
    let i = Island::default();
    let (_, _, path) = i.figure(372., 64.);
    let rim = Rim::new(&path);
    let (left, right) = (rim.at(0., 0.), rim.at(rim.length(), 0.));
    assert!(left.0 < 64. && right.0 > 436. && left.1 == 0. && right.1 == 0.);
    let middle = rim.at(rim.length() / 2., 5.);
    assert!((middle.0 - 250.).abs() < 0.5 && (middle.1 - 59.).abs() < 0.5);
    for n in 1..40 {
        let s = rim.length() / 40.;
        let (a, b) = (rim.at(s * n as f32, 0.), rim.at(s * (n + 1) as f32, 0.));
        let d = (b.0 - a.0).hypot(b.1 - a.1);
        assert!(d <= s + 0.01 && d > s * 0.8, "{n}: {d} {s}");
    }
}
