//! One thing giving way to another: a state of the Notch, a tab, or what the
//! voice is doing. Only the way there is kept. Turned back before the end, a
//! change runs backwards from where it is, so nothing on screen jumps.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn<T> {
    from: T,
    to: T,
    /// How far `to` has taken over from `from`, evenly in time.
    t: f32,
    /// It is on its way back to `from`.
    back: bool,
}
impl<T: Copy + PartialEq> Turn<T> {
    pub fn new(at: T) -> Self {
        Self {
            from: at,
            to: at,
            t: 1.,
            back: false,
        }
    }
    /// Where it is going, or where it is.
    pub fn aim(&self) -> T {
        if self.back {
            self.from
        } else {
            self.to
        }
    }
    pub fn settled(&self) -> bool {
        self.from == self.to
    }
    /// What leaves, what arrives, and how far that has come from 0 to 1.
    pub fn views(&self) -> (T, T, f32) {
        (self.from, self.to, self.t)
    }
    /// How much of `view` there is. The shares of all views come to one.
    pub fn share(&self, view: T) -> f32 {
        if self.settled() {
            return f32::from(u8::from(self.to == view));
        }
        let come = self.t * self.t * (3. - 2. * self.t);
        if view == self.to {
            come
        } else if view == self.from {
            1. - come
        } else {
            0.
        }
    }
    /// Head for `next` and move on by `part` of the whole way. Returns
    /// whether it is still on its way.
    pub fn step(&mut self, next: T, part: f32, instant: bool) -> bool {
        if instant {
            *self = Self::new(next);
            return false;
        }
        if next != self.aim() {
            if next == self.from || next == self.to {
                self.back = !self.back
            } else {
                // A third view. The one that is there to be seen leaves for
                // it, from as far as it has already gone.
                let (from, t) = if self.t < 0.5 {
                    (self.from, self.t)
                } else {
                    (self.to, 1. - self.t)
                };
                *self = Self {
                    from,
                    to: next,
                    t,
                    back: false,
                }
            }
        }
        if self.settled() {
            return false;
        }
        self.t = (self.t + if self.back { -part } else { part }).clamp(0., 1.);
        if self.t == if self.back { 0. } else { 1. } {
            *self = Self::new(self.aim())
        }
        !self.settled()
    }
}

#[test]
fn a_change_turns_back_from_where_it_is() {
    let mut turn = Turn::new(0);
    assert!(turn.settled() && !turn.step(0, 0.1, false));
    for _ in 0..3 {
        assert!(turn.step(1, 0.1, false));
    }
    let there = turn.share(1);
    assert!(there > 0.2 && (turn.share(0) + there - 1.).abs() < 1e-6);
    // Back again: the same change, one step less far.
    assert!(turn.step(0, 0.1, false));
    assert_eq!(turn.aim(), 0);
    assert!(turn.share(1) < there && turn.share(1) > 0.);
    while turn.step(0, 0.1, false) {}
    assert_eq!((turn.settled(), turn.share(0)), (true, 1.));
}
#[test]
fn a_third_view_takes_over_from_the_one_in_sight() {
    for (steps, seen) in [(3, 0), (7, 1)] {
        let mut turn = Turn::new(0);
        for _ in 0..steps {
            turn.step(1, 0.1, false);
        }
        let before = turn.share(seen);
        turn.step(2, 0., false);
        assert!((turn.share(seen) - before).abs() < 1e-5, "{steps}");
        assert_eq!(turn.aim(), 2);
        while turn.step(2, 0.1, false) {}
        assert_eq!(turn.share(2), 1.)
    }
}
