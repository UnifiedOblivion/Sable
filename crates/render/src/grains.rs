//! A ring of slices made of grains. When the shares change nothing is
//! replaced: every grain walks from its place in the old ring to its place
//! in the new one, and the gaps open where the slices now meet.
use super::board::{chance, soft, unit, Board, Inks};
use super::*;
use std::f32::consts::TAU;

/// The most slices a ring is divided into. More are too thin to choose.
pub const SLICES: usize = 12;

/// A ring of shares about (x, y): time by app, storage by kind.
#[derive(Clone, Copy, Debug)]
pub struct GrainRing<'a> {
    pub x: f32,
    pub y: f32,
    pub outer: f32,
    pub inner: f32,
    /// The slices clockwise from the top. They need not add up to one.
    pub shares: &'a [f32],
    /// The shares it is leaving, and how far it has come, nought to one.
    /// Run it over about 0.7 s.
    pub from: Option<(&'a [f32], f32)>,
    /// The slice under the pointer or chosen. The others stand back.
    pub lit: Option<usize>,
}
/// Where each slice starts and ends, as shares of the way round.
struct Cuts([(f32, f32); SLICES], usize);
impl Cuts {
    fn of(shares: &[f32]) -> Self {
        let shares = &shares[..shares.len().min(SLICES)];
        let share = |v: &f32| if v.is_finite() { v.max(0.) } else { 0. };
        let whole = shares.iter().map(share).sum::<f32>();
        let mut cuts = [(0., 0.); SLICES];
        let mut run = 0.;
        for (cut, v) in cuts.iter_mut().zip(shares) {
            let from = run;
            run += share(v) / whole.max(1e-6);
            *cut = (from, run)
        }
        Self(cuts, if whole > 0. { shares.len() } else { 0 })
    }
    /// The slice a share of the way round belongs to, and the place in it
    /// once the gaps at both ends are taken off.
    fn seat(&self, at: f32, gap: f32) -> (usize, f32) {
        let cuts = &self.0[..self.1];
        let k = cuts
            .iter()
            .position(|c| at < c.1)
            .unwrap_or(self.1.max(1) - 1);
        let (from, to) = self.0[k];
        let gap = gap.min((to - from) * 0.3) * f32::from(u8::from(self.1 > 1));
        let share = (at - from) / (to - from).max(1e-6);
        (k, from + gap / 2. + share * (to - from - gap))
    }
    /// The slice at a share of the way round, or none in a gap.
    fn slice(&self, at: f32, gap: f32) -> Option<usize> {
        let k = self.0[..self.1].iter().position(|c| at < c.1)?;
        let (from, to) = self.0[k];
        let gap = gap.min((to - from) * 0.3) * f32::from(u8::from(self.1 > 1)) / 2.;
        (at >= from + gap && at < to - gap).then_some(k)
    }
}
impl GrainRing<'_> {
    /// The slice at a place on the canvas, for a pointer.
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (u, v) = (x - self.x, y - self.y);
        let away = u.hypot(v);
        if away < self.inner || away > self.outer {
            return None;
        }
        Cuts::of(self.shares).slice((u.atan2(-v) / TAU).rem_euclid(1.), 0.)
    }
}
/// The colour of slice `k`: the hue for the first or the one chosen, and
/// steps of ink for the rest, so a slice is told by its light and its gap.
fn shade_of(k: usize, count: usize, lit: Option<usize>, hue: u32, ink: Inks) -> (u32, f32) {
    let step = k as f32 / count.max(2) as f32;
    match lit {
        Some(one) if one == k => (hue, 1.),
        Some(_) => (ink.ink, 0.34 - 0.14 * step),
        None if k == 0 => (hue, 1.),
        None => (ink.ink, 0.86 - 0.5 * step),
    }
}
impl Canvas<'_> {
    /// Shares of a whole as a ring of grains. In Focus the slices are plain
    /// arcs whose ends slide to their new places.
    pub fn grain_ring(&self, g: GrainRing, hue: u32, p: Palette) {
        let thick = g.outer - g.inner;
        if !(g.inner >= 0. && thick > 1.) || g.shares.is_empty() {
            return;
        }
        let ink = Inks::of(p, hue);
        let (now, was) = (
            Cuts::of(g.shares),
            g.from.map(|(from, t)| (Cuts::of(from), unit(t))),
        );
        let was = was.filter(|(cuts, t)| *t < 1. && cuts.1 > 0);
        let far = g.outer + 2.;
        self.board((g.x - far, g.y - far, far * 2., far * 2.), 1., |b| {
            let at = b.at(g.x, g.y);
            let (outer, inner) = (g.outer * b.k, g.inner * b.k);
            let gap = if p.focus { 2.4 } else { 4. } * b.k / (TAU * (outer + inner) / 2.);
            if p.style == InterfaceStyle::Focus {
                return arcs(b, at, (outer, inner), gap, (&now, was), g.lit, ink);
            }
            let dither = p.style == InterfaceStyle::Dither;
            // One grain to so many pixels of the ring. A ring of nothing is
            // still a ring, in the fewest grains that show it.
            let room = TAU * (outer + inner) / 2. * (outer - inner);
            let grain = if dither { 3.4 } else { 3. } * b.k.max(1.).powf(1.5);
            let count = ((room / grain) as usize).clamp(60, 6000);
            for n in 0..count {
                let own = [0, 1, 2].map(|m| chance(n as u32 * 3 + m));
                // The way round in order, so neighbours stay neighbours. The
                // golden step across keeps them evenly apart, where chance
                // alone would leave holes and clumps. A little of it stays,
                // and there are more toward the outer edge.
                let round = (n as f32 + own[0] * 0.8) / count as f32;
                let step = (n as f32 * 0.618_034 + own[1] * 0.06).fract();
                let across = 1. - step.powf(1.22);
                let (k, seat) = now.seat(round, gap);
                let (mut turn, mut away) = (seat, inner + across * (outer - inner));
                let (mut color, mut a) = shade_of(k, now.1, g.lit, hue, ink);
                if now.1 == 0 {
                    (color, a) = (ink.ink, ink.wait * 2.)
                }
                if let Some((was, t)) = &was {
                    // Each sets out in its own time and bows inward as it
                    // walks, further the further it has to go.
                    let t = soft(t * 1.5 - own[2] * 0.5);
                    let (old, seat) = was.seat(round, gap);
                    let (from, dim) = shade_of(old, was.1, g.lit, hue, ink);
                    let far = (turn - seat).abs().min(0.25);
                    let bow = (t * std::f32::consts::PI).sin();
                    turn = seat + (turn - seat) * t + bow * (own[0] - 0.3) * 0.03;
                    away -= bow * (outer - inner) * (0.12 + far * 1.6) * own[2];
                    color = mix(from, color, t);
                    a = dim + (a - dim) * t
                }
                let (sin, cos) = (turn * TAU).sin_cos();
                let (u, v) = (at.0 + away * sin, at.1 - away * cos);
                // Nearer the rim the grains catch more of the lamp.
                let edge = if across > 0.94 { 1.25 } else { 1. };
                let lamp = 0.85 + 0.15 * (cos - sin) * 0.7;
                let rim = (0.42 + 0.58 * across.powi(3)) * lamp * edge;
                let light = a * rim * (0.62 + 0.38 * own[2]);
                if dither {
                    let side = b.px(1.);
                    b.block(u as i32, v as i32, side, side, color, light.max(0.12))
                } else {
                    let hot = mix(color, ink.hot, (own[2] - 0.7).max(0.) * 1.4 * rim);
                    b.dot(u, v, (0.5 + 0.28 * own[2]) * b.k.max(1.), hot, light)
                }
            }
        })
    }
}
/// The ring in Focus: flat slices, each a step of ink.
fn arcs(
    b: &mut Board,
    at: (f32, f32),
    (outer, inner): (f32, f32),
    gap: f32,
    (now, was): (&Cuts, Option<(Cuts, f32)>),
    lit: Option<usize>,
    ink: Inks,
) {
    // The cuts slide from the old shares to the new.
    let mut cuts = Cuts(now.0, now.1);
    if let Some((was, t)) = was {
        let t = soft(t);
        cuts.1 = now.1.max(was.1);
        for (k, cut) in cuts.0.iter_mut().enumerate() {
            let end = |c: &Cuts| if k < c.1 { c.0[k] } else { (1., 1.) };
            let (a, b) = (end(&was), end(now));
            *cut = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        }
    }
    let count = cuts.1;
    b.band(at, (outer + inner) / 2., outer - inner, |turn, _| {
        if count == 0 {
            return (ink.ink, ink.wait);
        }
        match cuts.slice(turn, gap) {
            Some(k) => {
                let (_, a) = shade_of(k, count, lit, ink.ink, ink);
                (ink.ink, a * 0.86)
            }
            None => (ink.ink, 0.),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shares_are_cut_in_order_and_found_again() {
        let ring = GrainRing {
            x: 50.,
            y: 50.,
            outer: 40.,
            inner: 20.,
            shares: &[2., 1., 1.],
            from: None,
            lit: None,
        };
        // Half on the right, then a quarter each.
        assert_eq!(ring.hit(80., 50.), Some(0));
        assert_eq!(ring.hit(30., 70.), Some(1));
        assert_eq!(ring.hit(30., 30.), Some(2));
        assert_eq!(ring.hit(50., 50.), None);
        assert_eq!(ring.hit(95., 50.), None);
        let cuts = Cuts::of(&[f32::NAN, 1., -3., 1.]);
        assert_eq!(cuts.slice(0.25, 0.), Some(1));
        assert_eq!(cuts.slice(0.75, 0.), Some(3));
        assert_eq!(Cuts::of(&[0., 0.]).1, 0);
        // A grain never lands in the gap beside its slice.
        let cuts = Cuts::of(&[3., 2., 1.]);
        for n in 0..100 {
            let (k, at) = cuts.seat(n as f32 / 100., 0.02);
            assert_eq!(cuts.slice(at, 0.0199), Some(k), "{n}")
        }
    }
}
