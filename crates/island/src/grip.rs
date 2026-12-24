//! The line round a window that Ask has its hands in, as it runs along the
//! rim of the Notch: closed while Sable has the keys, open at the corners
//! once they are the person's, and open in amber while it asks. The same
//! forms as on the screen, just outside the body as there, so both are read
//! as one sign.
use super::*;

/// Of what asks for the person. The same in dark and light, as all that lies
/// on other people's apps.
pub const ASKS: u32 = 0xffbf45;
/// The lamp every glass in Sable is lit by.
pub const LAMP: u32 = 0xf1f0ff;
/// What is left on each side of a corner of a line that has been let go.
const STAY: f32 = 28.;
/// From one cell of a printed line to the next.
const PITCH: f32 = 5.;

/// Who has the pointer and the keys while Ask works in another app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grip {
    /// Ask has not touched them.
    #[default]
    Free,
    /// Sable, in one window.
    Closed,
    /// The person again.
    Open,
    /// The person, and there is something for them to say.
    Asks,
}
impl Grip {
    fn open(self) -> bool {
        matches!(self, Self::Open | Self::Asks)
    }
}
#[derive(Default)]
pub(super) struct Held {
    pub grip: Grip,
    /// The last form that was shown: it goes as it was.
    was: Grip,
    /// How much of the line is there, and how far it has opened.
    on: Spring,
    gap: Spring,
}
impl Held {
    /// Whether any of it can be seen.
    pub fn there(&self) -> bool {
        self.on.x > 0.002
    }
    /// Move on by `dt`. Returns whether it is still on its way.
    pub fn update(&mut self, dt: f32, instant: bool) -> bool {
        let up = self.grip != Grip::Free;
        if up {
            if !self.there() {
                self.gap = Spring::new(if self.grip.open() { 1. } else { 0. })
            }
            self.was = self.grip
        }
        let moving = self.on.fade(up, 0.22, 0.18, dt, instant);
        self.gap.fade(self.was.open(), 0.24, 0.24, dt, instant) | moving
    }
}

impl Island {
    /// How thick the line and its edges are, in whole pixels.
    fn grip_size(&self, c: &Canvas, p: Palette) -> (f32, f32) {
        let whole = |n: f32| (n / c.px).round().max(1.) * c.px;
        let core = match () {
            _ if p.contrast || c.theme().is_some() => 4.,
            _ if p.style == InterfaceStyle::Focus => 2.,
            _ => 3.,
        };
        // As round a window: a pixel, and two from 200 % on.
        let edge = if c.px <= 0.5 { 2. } else { 1. };
        (whole(core), edge * c.px)
    }
    pub(super) fn draw_grip(&self, c: &Canvas, path: &[Path; 9], p: Palette) {
        let held = &self.steps.held;
        if !held.there() {
            return;
        }
        // It lies on the desktop, whatever the sheet beside it is.
        let _own = c.pale_scope(false);
        let rim = Track::new(path, self.float.x > 0.5);
        let (long, mid) = (rim.long, rim.long / 2.);
        let (on, gap) = (held.on.x.clamp(0., 1.), held.gap.x.clamp(0., 1.));
        // A closed line runs up from the middle of the foot and home again.
        // One that is open is there, and goes, as it is.
        let runs = gap <= 0. && !self.calm;
        let (part, alpha) = if runs { (on, 1.) } else { (1., on) };
        let mix = |a: f32, b: f32| a + (b - a) * gap;
        let half = (
            mix(mid - mid * part, (rim.corner - STAY).max(0.)),
            mix(mid, (rim.corner + STAY).min(mid)),
        );
        let halves = [half, (long - half.1, long - half.0)];
        let whole = [(half.0, long - half.0)];
        let parts: &[(f32, f32)] = if gap > 0. { &halves } else { &whole };
        let hue = match held.was {
            Grip::Asks => (ASKS, ASKS),
            _ => self.thread,
        };
        for part in parts {
            if part.1 - part.0 > 0.5 {
                self.draw_thread(c, p, &rim, *part, hue, alpha)
            }
        }
    }
    /// One piece of the line, in what the style is made of.
    fn draw_thread(
        &self,
        c: &Canvas,
        p: Palette,
        rim: &Track,
        (from, to): (f32, f32),
        (core, pale): (u32, u32),
        alpha: f32,
    ) {
        let (wide, edge) = self.grip_size(c, p);
        let off = edge + wide / 2.;
        let trace = |a: f32, b: f32, shift: f32, ink: u32, alpha: f32, width: f32| {
            let mut path = [Line(0., 0.); POINTS];
            let (a, b) = (a.max(0.), b.min(rim.long));
            let start = rim.at(a, off);
            let mut n = 0;
            for s in rim.between(a, b).chain([b]) {
                let at = rim.at(s, off);
                path[n] = Line(at.0 + shift, at.1 + shift);
                n += 1
            }
            let at = (start.0 + shift, start.1 + shift);
            c.stroke(at.0, at.1, &path[..n], ink, alpha, width)
        };
        // The edge goes round its ends as well.
        // In a contrast theme it is what the highlight stands out from. Ink
        // would become the theme's text, and be as dark as the core beside it.
        let ink = c.theme().map_or(INK, |t| t.window);
        let edges = |a: f32, b: f32| trace(a - edge, b + edge, 0., ink, alpha, wide + 2. * edge);
        let plain = p.contrast || c.theme().is_some();
        match p.style {
            InterfaceStyle::Dither if !plain => {
                // Counted from the middle, so both sides are alike, and it
                // begins and ends with a whole cell.
                let mid = rim.long / 2.;
                let first = ((from - mid + wide / 2.) / PITCH).ceil() as i32;
                let mut last = ((to - mid - wide / 2.) / PITCH).floor() as i32;
                // Where it comes all the way round, the two that meet at the
                // top do not run into one.
                let meets = rim.long - (last - first) as f32 * PITCH - wide;
                if self.float.x > 0.5 && meets < 0.5 * wide {
                    last -= 1
                }
                let place = |i: i32| mid + i as f32 * PITCH;
                if last >= first {
                    edges(place(first), place(last))
                }
                for i in first..=last {
                    let at = rim.at(place(i), off);
                    let (x, y) = (c.snap(at.0 - wide / 2.), c.snap(at.1 - wide / 2.));
                    c.fill(x, y, wide, wide, 0., core, alpha)
                }
            }
            InterfaceStyle::Sable if !plain => {
                edges(from, to);
                trace(from, to, 0., core, alpha, wide);
                // The lamp stands at the upper left: that side of the thread
                // is lit, wherever it runs.
                let thin = (wide - c.px) / 2.;
                if core != ASKS {
                    trace(from, to, -thin / 2., pale, alpha * 0.6, wide - thin);
                    trace(from, to, -thin, LAMP, alpha, c.px)
                }
            }
            _ => {
                edges(from, to);
                trace(from, to, 0., core, alpha, wide)
            }
        }
    }
}

/// Points a corner is measured at, and half of the foot, which is all but
/// straight. The light on the rim is soft and does with fewer. A line shows
/// where it is pieced.
const TURN: usize = 20;
const FOOT: usize = 6;
const POINTS: usize = 4 * TURN + 2 * FOOT + 5;
/// The rim of the Notch from its right shoulder down and round to its left.
/// Where it floats, from the middle of its top all the way round.
struct Track {
    points: [(f32, f32); POINTS],
    along: [f32; POINTS],
    count: usize,
    long: f32,
    /// How far along the first lower corner is, in the middle of its turn.
    corner: f32,
}
impl Track {
    fn new(path: &[Path; 9], floats: bool) -> Self {
        let end = |p: &Path| match *p {
            Move(x, y) | Line(x, y) | Curve(.., x, y) => (x, y),
        };
        let mut track = Self {
            points: [(0., 0.); POINTS],
            along: [0.; POINTS],
            count: 0,
            long: 0.,
            corner: 0.,
        };
        let (right, left) = (end(&path[0]), end(&path[8]));
        let top = ((left.0 + right.0) / 2., right.1);
        if floats {
            track.push(top)
        }
        track.push(right);
        let mut from = right;
        for (i, part) in path[1..].iter().enumerate() {
            match *part {
                Move(x, y) | Line(x, y) => track.push((x, y)),
                Curve(a, b, c, d, x, y) => {
                    let steps = if matches!(i, 3 | 4) { FOOT } else { TURN };
                    for k in 1..=steps {
                        let t = k as f32 / steps as f32;
                        let s = 1. - t;
                        let mix = |p, q, r, z| {
                            s * s * s * p + 3. * s * s * t * q + 3. * s * t * t * r + t * t * t * z
                        };
                        track.push((mix(from.0, a, c, x), mix(from.1, b, d, y)));
                        if i == 2 && k == steps / 2 {
                            track.corner = track.long
                        }
                    }
                }
            }
            from = end(part)
        }
        if floats {
            track.push(top)
        }
        track
    }
    fn push(&mut self, to: (f32, f32)) {
        let n = self.count;
        if n > 0 {
            let from = self.points[n - 1];
            let far = (to.0 - from.0).hypot(to.1 - from.1);
            // Two parts that meet have one point there.
            if far < 0.01 {
                return;
            }
            self.long += far
        }
        (self.points[n], self.along[n]) = (to, self.long);
        self.count += 1
    }
    /// How far along the points are that lie between two places.
    fn between(&self, a: f32, b: f32) -> impl Iterator<Item = f32> + '_ {
        let all = self.along[..self.count].iter().copied();
        all.filter(move |s| *s > a && *s < b)
    }
    /// The point `s` along the rim, `off` outside the Notch.
    fn at(&self, s: f32, off: f32) -> (f32, f32) {
        let along = &self.along[..self.count];
        let i = along.partition_point(|v| *v < s).clamp(1, self.count - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let span = along[i] - along[i - 1];
        let (dx, dy) = ((b.0 - a.0) / span, (b.1 - a.1) / span);
        let t = s.clamp(0., self.long) - along[i - 1];
        (a.0 + dx * t + dy * off, a.1 + dy * t - dx * off)
    }
}

#[test]
fn the_line_on_the_rim_comes_goes_and_leaves_nothing_running() {
    let mut i = Island::default();
    let still = |i: &mut Island| {
        let mut frames = 0;
        while i.update(1. / 60., false) {
            frames += 1;
            assert!(frames < 240)
        }
        frames
    };
    i.steps.step(steps::Step {
        says: "Writing".into(),
        ..Default::default()
    });
    // The light in the words of a step never ends.
    i.micro = false;
    still(&mut i);
    assert!(!i.steps.held.there());
    for (grip, gap) in [(Grip::Closed, 0.), (Grip::Open, 1.), (Grip::Asks, 1.)] {
        i.steps.hold(grip);
        assert!(still(&mut i) > 3 || grip == Grip::Asks);
        assert_eq!((i.steps.held.on.x, i.steps.held.gap.x), (1., gap));
    }
    // With the words it goes, in the form it had, and nothing is kept.
    i.steps.clear();
    assert!(i.steps.held.there());
    still(&mut i);
    assert!(!i.steps.held.there() && i.steps.held.was == Grip::Free);
    // Reduced motion seats it at once.
    i.steps.step(steps::Step::default());
    i.steps.hold(Grip::Closed);
    i.update(0.001, true);
    assert_eq!(i.steps.held.on.x, 1.);
}
/// What is let go keeps the corners and has no foot: nobody takes one form
/// for the other, whatever the Notch's size.
#[test]
fn an_open_line_has_a_gap_as_wide_as_its_foot() {
    let mut i = Island::default();
    for float in [0., 1.] {
        i.float = Spring::new(float);
        for (w, h) in [(150., 32.), (220., 32.), (420., 160.)] {
            let (bend, _, path) = i.figure(w, h);
            let rim = Track::new(&path, float > 0.);
            assert!(rim.count <= POINTS);
            let at = rim.at(rim.corner, 0.);
            let near = (at.0 - (MIDDLE + w / 2.)).hypot(at.1 - h - float * GAP);
            assert!(near < 0.5 * bend, "{at:?} at {w} {h}");
            let gap = rim.long - 2. * (rim.corner + STAY);
            assert!(gap > 40., "{gap} at {w} {h}");
            // Both halves are alike, and all of it is outside the body.
            for n in 1..60 {
                let s = rim.long * n as f32 / 60.;
                let (a, b) = (rim.at(s, 3.), rim.at(rim.long - s, 3.));
                assert!((a.0 + b.0 - 2. * MIDDLE).abs() < 0.1 && (a.1 - b.1).abs() < 0.1);
                let on = rim.at(s, 0.);
                assert!(((a.0 - on.0).hypot(a.1 - on.1) - 3.).abs() < 0.01);
                let side = (a.0 - MIDDLE).abs() >= (on.0 - MIDDLE).abs() - 0.01;
                assert!(side || a.1 < 4. * GAP, "{on:?} went in to {a:?}")
            }
            // Where it floats, closed is closed.
            let ends = (rim.at(0., 3.), rim.at(rim.long, 3.));
            let apart = (ends.0 .0 - ends.1 .0).abs();
            assert_eq!(apart < 0.1, float > 0., "{apart}")
        }
    }
}
/// On any app one of its two colours stands out from what is under it, in a
/// contrast theme as well: dark or pale, the core never has its like beside
/// it.
#[test]
fn the_edge_stands_out_from_the_core_in_every_theme() {
    use render::accent::contrast;
    let theme = |window, text, highlight, chosen| ContrastTheme {
        window,
        text,
        highlight,
        chosen,
    };
    let (r, _) = headless(16, 16).unwrap();
    for t in [
        None,
        Some(theme(0, 0xffffff, 0x1aebff, 0)),
        Some(theme(0xffffff, 0, 0x37006e, 0xffffff)),
    ] {
        r.set_theme(t);
        let mut i = Island::default();
        i.steps.step(steps::Step::default());
        i.steps.hold(Grip::Closed);
        i.update(1., true);
        let p = Palette::solid(0, 0);
        let p = t.map_or(p, |t| p.themed(t));
        let image = r.snapshot(500., 80., 1., |c| i.draw(c, p)).unwrap();
        // Down through the middle of the foot, from the last row that is
        // drawn at all: the outer edge, and then the core.
        let at = |y: u32| {
            let n = ((y * image.width + MIDDLE as u32 + 9) * 4) as usize;
            let [b, g, r, a] = image.pixels[n..n + 4] else {
                unreachable!()
            };
            (u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b), a)
        };
        let last = (0..80).rev().find(|y| at(*y).1 == 255).unwrap();
        let (edge, core) = (at(last).0, at(last - 2).0);
        assert!(contrast(edge, core) >= 9., "{edge:06x} {core:06x} {t:?}")
    }
}
