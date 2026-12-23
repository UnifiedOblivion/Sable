//! Results on their way to their places after the list has changed. A row
//! that stays glides to where it now stands, a new one fades in where it
//! lands once the way is clear, and one that left fades out where nothing
//! has taken its place. The list never blinks, and the best match can be
//! read from the first frame.
use super::places::{Form, Place};
use super::*;

/// The furthest a row glides. One that moves more than this fades in at its
/// new place, because crossing the list would draw the eye from the query.
const REACH: f32 = 96.;
/// How much of a new row shows from its first frame. Typing stays instant to
/// read, and the last of its light arrives behind it.
const START: f32 = 0.35;
/// The same for the best match, which is what is being waited for.
const LEAD: f32 = 0.72;
/// Seconds a new row waits where another is still passing over it.
const WAIT: f32 = 0.045;

#[derive(Default)]
pub(super) struct Settle {
    /// The results as last seen, to notice when they change.
    ids: Vec<u32>,
    /// Where each visible row stood on the last frame.
    stood: Vec<(u32, Place)>,
    rows: Vec<Seat>,
    gone: Vec<Gone>,
}
/// A row by its place in the list. The home list may hold one app twice, as
/// a suggestion and in its own section, so an id does not name a row.
struct Seat {
    at: usize,
    offset: Spring,
    shown: Spring,
    /// How much of it shows from the start.
    from: f32,
    wait: f32,
}
/// A row that is no longer in the list, until it has faded.
struct Gone {
    id: u32,
    place: Place,
    shown: Spring,
}
impl Settle {
    /// How far row `at` still has to go, and how much of it shows.
    pub(super) fn seat(&self, at: usize) -> (f32, f32) {
        self.rows.iter().find(|s| s.at == at).map_or((0., 1.), |s| {
            (s.offset.x, s.from + (1. - s.from) * s.shown.x)
        })
    }
    /// The rows that are leaving: what each was, where it stood and how much
    /// of it is left.
    pub(super) fn leaving(&self) -> impl Iterator<Item = (u32, Place, f32)> + '_ {
        self.gone.iter().map(|g| (g.id, g.place, g.shown.x))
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
            moving |= seat.offset.step(0., 52., dt, instant);
            if seat.wait > 0. && !instant {
                seat.wait -= dt;
                moving = true
            } else {
                moving |= seat.shown.fade(true, 0.1, 0.1, dt, instant)
            }
        }
        s.gone
            .retain_mut(|g| g.shown.fade(false, 0.09, 0.09, dt, instant) && g.shown.x > 0.);
        moving |= !s.gone.is_empty();
        if !moving {
            s.rows.clear()
        }
        s.stood.clear();
        for p in self.visible() {
            let y = p.y + s.seat(p.i).0;
            s.stood.push((self.search.hits[p.i].id, Place { y, ..p }))
        }
        self.settle = s;
        moving
    }
    fn arrive(&self, s: &mut Settle) {
        let kept = |id: u32, p: &Place| {
            s.stood
                .iter()
                .filter(|(was, at)| *was == id && at.form == p.form && at.x == p.x)
                .map(|(_, at)| at.y - p.y)
                .filter(|d| d.abs() < REACH)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        };
        let glides = |p: &Place| kept(self.search.hits[p.i].id, p).is_some_and(|d| d != 0.);
        let passing = self.visible().any(|p| glides(&p));
        let mut rows = Vec::new();
        for p in self.visible() {
            let near = kept(self.search.hits[p.i].id, &p);
            if near == Some(0.) {
                continue;
            }
            // Under one that glides, a new row waits until it has gone by.
            let late = near.is_none() && passing && p.form == Form::Row;
            rows.push(Seat {
                at: p.i,
                offset: Spring::new(near.unwrap_or(0.)),
                shown: Spring::new(f32::from(near.is_some())),
                from: match p.form {
                    Form::Lead => LEAD,
                    _ if late => 0.,
                    _ => START,
                },
                wait: if late { WAIT } else { 0. },
            })
        }
        // A file's number is given to another by the next query, so only
        // what is in the catalog can be drawn once it has left.
        let known = self.search.catalog.load().rows.len();
        let free = |at: &Place| {
            self.visible()
                .all(|p| p.y >= at.y + at.h || p.y + p.h <= at.y)
        };
        s.gone = s
            .stood
            .iter()
            .filter(|(id, at)| {
                (*id as usize) < known
                    && at.form == Form::Row
                    && !self.search.hits.iter().any(|h| h.id == *id)
                    && free(at)
            })
            .map(|&(id, place)| Gone {
                id,
                place,
                shown: Spring::new(1.),
            })
            .collect();
        s.rows = rows
    }
}

#[test]
fn rows_glide_when_kept_fade_when_new_and_come_to_rest() {
    let mut b = Launcher::new(false);
    b.set("display");
    b.update(1., true);
    assert!(b.search.hits.len() > 2);
    assert_eq!(b.settle.seat(1), (0., 1.));
    // A row that leaves lets the ones under it glide up from their places.
    let was = b.rows()[2].1;
    b.search.hits.remove(1);
    assert!(b.update(0.001, false));
    let now = b.rows()[1].1;
    let (offset, shown) = b.settle.seat(1);
    assert!(offset > 0. && offset <= was - now + 0.01);
    assert_eq!(shown, 1.);
    let mut frames = 0;
    while b.update(1. / 60., false) {
        frames += 1;
        assert!(frames < 60)
    }
    // Nothing is kept once every row has come to rest.
    assert!(b.settle.rows.is_empty() && b.settle.gone.is_empty());
    // One that joins at the end fades in where it lands, readable at once.
    let hit = b.search.hits.pop().unwrap();
    b.update(1., true);
    b.search.hits.push(hit);
    b.update(0.001, false);
    let last = b.search.hits.len() - 1;
    let (offset, shown) = b.settle.seat(last);
    assert_eq!(offset, 0.);
    assert!((START..1.).contains(&shown));
    // The last of them leaves nothing to take its place, so it fades there.
    b.update(1., true);
    b.search.hits.pop();
    b.update(0.03, false);
    let left: Vec<_> = b.settle.leaving().collect();
    assert_eq!((left.len(), left[0].0), (1, hit.id));
    assert!(left[0].2 > 0. && left[0].2 < 1.);
    // The best match is there to be read on the frame that answers a key.
    b.set("network");
    b.update(0.001, false);
    assert!(b.settle.seat(0).1 >= LEAD);
    while b.update(1. / 60., false) {}
    assert!(b.settle.rows.is_empty() && b.settle.gone.is_empty());
}
