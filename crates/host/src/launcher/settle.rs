//! Results on their way to their places after the list has changed. Rows
//! close up over ones that left by gliding, and a new row fades in where it
//! lands, so files that stream in never make the list blink.
use super::*;

/// The furthest a row glides. One that moves more than this fades in at its
/// new place, because crossing the list would draw the eye from the query.
const REACH: f32 = 96.;
/// How much of a new row shows from its first frame. Typing stays instant to
/// read, and the last of its light arrives behind it.
const START: f32 = 0.35;

#[derive(Default)]
pub(super) struct Settle {
    /// The results as last seen, to notice when they change.
    ids: Vec<u32>,
    /// Where each visible row stood on the last frame.
    stood: Vec<(u32, f32)>,
    rows: Vec<Seat>,
}
/// A row by its place in the list. The home list may hold one app twice, as
/// a suggestion and in its own section, so an id does not name a row.
struct Seat {
    at: usize,
    offset: Spring,
    shown: Spring,
}
impl Settle {
    /// How far row `at` still has to go, and how much of it shows.
    pub(super) fn seat(&self, at: usize) -> (f32, f32) {
        self.rows
            .iter()
            .find(|s| s.at == at)
            .map_or((0., 1.), |s| (s.offset.x, START + (1. - START) * s.shown.x))
    }
}
impl Launcher {
    /// Follow the list for one frame. True while a row is still on its way.
    /// `instant` seats every row at once.
    pub(super) fn settle(&mut self, dt: f32, instant: bool) -> bool {
        let mut s = std::mem::take(&mut self.settle);
        let same = s.ids.len() == self.search.hits.len()
            && s.ids.iter().zip(&self.search.hits).all(|(a, h)| *a == h.id);
        if !same {
            s.ids.clear();
            s.ids.extend(self.search.hits.iter().map(|h| h.id));
            s.rows.clear();
            // The first list of a session has nothing to arrive from.
            if !instant && !s.stood.is_empty() {
                self.arrive(&mut s)
            }
        }
        let mut moving = false;
        for seat in &mut s.rows {
            moving |= seat.offset.step(0., 52., dt, instant)
                | seat.shown.fade(true, 0.1, 0.1, dt, instant)
        }
        if !moving {
            s.rows.clear()
        }
        s.stood.clear();
        for (i, y, _) in self.visible_rows() {
            s.stood.push((self.search.hits[i].id, y + s.seat(i).0))
        }
        self.settle = s;
        moving
    }
    fn arrive(&self, s: &mut Settle) {
        let known = |i: usize| {
            let id = self.search.hits[i].id;
            s.stood.iter().any(|r| r.0 == id)
        };
        // Where rows join, the ones they push down make room at once. A row
        // still gliding would cross the name that is fading in beneath it.
        let joined = self.visible_rows().any(|(i, ..)| !known(i));
        for (i, y, _) in self.visible_rows() {
            if joined && known(i) {
                continue;
            }
            let id = self.search.hits[i].id;
            let near = s
                .stood
                .iter()
                .filter(|r| r.0 == id)
                .map(|r| r.1 - y)
                .filter(|d| d.abs() < REACH)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()));
            if near == Some(0.) {
                continue;
            }
            s.rows.push(Seat {
                at: i,
                offset: Spring::new(near.unwrap_or(0.)),
                shown: Spring::new(f32::from(near.is_some())),
            })
        }
    }
}

#[test]
fn rows_glide_when_kept_fade_when_new_and_come_to_rest() {
    let mut b = Launcher::new(false);
    b.set("display");
    b.update(1., true);
    assert!(b.search.hits.len() > 1);
    assert_eq!(b.settle.seat(0), (0., 1.));
    // A row that leaves lets the ones under it glide up from their places.
    let was = b.rows()[1].1;
    b.search.hits.remove(0);
    assert!(b.update(0.001, false));
    let now = b.rows()[0].1;
    let (offset, shown) = b.settle.seat(0);
    assert!(offset > 0. && offset <= was - now + 0.01);
    assert_eq!(shown, 1.);
    // One that joins fades in where it lands, and is readable at once.
    let mut frames = 0;
    while b.update(1. / 60., false) {
        frames += 1;
        assert!(frames < 60)
    }
    let hit = b.search.hits[0];
    b.search.hits.clear();
    b.update(1., true);
    b.settle.stood.push((u32::MAX, 92.));
    b.search.hits.push(hit);
    b.update(0.001, false);
    let (offset, shown) = b.settle.seat(0);
    assert_eq!(offset, 0.);
    assert!((START..1.).contains(&shown));
    // Nothing is kept once every row has come to rest.
    while b.update(1. / 60., false) {}
    assert!(b.settle.rows.is_empty());
}
