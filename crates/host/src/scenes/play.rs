//! What happens in the pictures that move: where a hand takes the pointer,
//! and what it does on the way. Every style goes through the same play.
use super::*;
use cast::{Desktop, FRAME};

type Place = (f32, f32);
/// One way of the pointer: when it leaves, when it is there, and where.
struct Way {
    from: f32,
    to: f32,
    place: Place,
    /// How far it bends off the straight line, as a share of its length.
    bend: f32,
}
type Act = Box<dyn Fn(&mut Desktop)>;
/// One with no pointer in it is the default: the keyboard or the clock does
/// it all.
#[derive(Default)]
pub struct Play {
    start: Option<Place>,
    ways: Vec<Way>,
    acts: Vec<(f32, Act)>,
}
impl Play {
    /// The pointer rests here at first.
    pub fn from(start: Place) -> Self {
        Self {
            start: Some(start),
            ..Default::default()
        }
    }
    /// Take the pointer to a place between these two moments.
    pub fn go(mut self, (from, to): (f32, f32), place: Place) -> Self {
        self.ways.push(Way {
            from,
            to,
            place,
            bend: 0.06,
        });
        self
    }
    /// The same along a straight line, as over a row of icons.
    pub fn slide(mut self, when: (f32, f32), place: Place) -> Self {
        self = self.go(when, place);
        if let Some(way) = self.ways.last_mut() {
            way.bend = 0.
        }
        self
    }
    pub fn act(mut self, at: f32, act: impl Fn(&mut Desktop) + 'static) -> Self {
        self.acts.push((at, Box::new(act)));
        self
    }
    /// This, and what happens in another meanwhile.
    pub fn and(mut self, other: Self) -> Self {
        self.acts.extend(other.acts);
        self
    }
    /// Where the pointer is. A hand sets off quickly and arrives slowly, and
    /// its way is a little round.
    pub fn at(&self, t: f32) -> Option<Place> {
        let mut at = self.start?;
        for way in self.ways.iter().take_while(|w| w.from < t) {
            let share = ((t - way.from) / (way.to - way.from)).min(1.).powf(0.82);
            let s = share.powi(3) * (10. - 15. * share + 6. * share * share);
            let (dx, dy) = (way.place.0 - at.0, way.place.1 - at.1);
            let off = way.bend * 4. * s * (1. - s);
            at = (at.0 + dx * s - dy * off, at.1 + dy * s + dx * off)
        }
        Some(at)
    }
    /// Take a desktop through the frame `n` of it.
    pub fn frame(&self, d: &mut Desktop, n: usize) {
        let t = n as f32 * FRAME;
        for (at, act) in &self.acts {
            if (at / FRAME).round() as usize == n {
                act(d)
            }
        }
        d.point(self.at(t));
        d.live()
    }
}
