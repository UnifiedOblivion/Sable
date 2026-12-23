//! Where widgets stand on the desktop, as plain arithmetic. Everything is in
//! the display's own units from the left upper corner of its work area, so a
//! change of scale, resolution or work area only changes the room.
use super::*;

/// What a widget keeps from the edge of the work area, the rhythm it moves
/// in, and how near it has to come to something to be drawn to it.
pub const INSET: f32 = 12.;
const STEP: f32 = 4.;
const NEAR: f32 = 8.;

/// A line shown while a widget is dragged: what it is in line with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub upright: bool,
    /// Its place across, and where it starts and ends along itself.
    pub at: f32,
    pub from: f32,
    pub to: f32,
}
/// The room a widget has to move in, along one side.
fn free(room: f32, size: f32) -> f32 {
    (room - size - 2. * INSET).max(0.)
}
/// Where a widget with this share of the free room stands.
pub fn seat(share: (f32, f32), size: (f32, f32), room: (f32, f32)) -> (f32, f32) {
    let along =
        |share: f32, size: f32, room: f32| (INSET + share.clamp(0., 1.) * free(room, size)).round();
    (
        along(share.0, size.0, room.0),
        along(share.1, size.1, room.1),
    )
}
/// The share of the free room a place is at. Kept in the settings, so a
/// widget in a corner stays in it on a display of another size.
pub fn share(at: (f32, f32), size: (f32, f32), room: (f32, f32)) -> (f32, f32) {
    let along = |at: f32, size: f32, room: f32| match free(room, size) {
        free if free > 0. => ((at - INSET) / free).clamp(0., 1.),
        _ => 0.,
    };
    (along(at.0, size.0, room.0), along(at.1, size.1, room.1))
}
fn clear(a: Box4, b: Box4) -> bool {
    a.0 + a.2 + GAP <= b.0 + 0.5
        || b.0 + b.2 + GAP <= a.0 + 0.5
        || a.1 + a.3 + GAP <= b.1 + 0.5
        || b.1 + b.3 + GAP <= a.1 + 0.5
}
fn meets(a: Box4, b: Box4) -> bool {
    a.0 < b.0 + b.2 - 0.5 && b.0 < a.0 + a.2 - 0.5 && a.1 < b.1 + b.3 - 0.5 && b.1 < a.1 + a.3 - 0.5
}
/// One side of a snap: where the near edge would go, and the line it is on.
type Pull = (f32, f32);
/// The places along one side that draw a widget of `size` to them. `(at,
/// size)` of each other widget, and whether the two stand beside each other
/// so that a gap between them means something.
fn pulls(size: f32, room: f32, others: impl Iterator<Item = (f32, f32, bool)>) -> Vec<Pull> {
    let far = room - INSET;
    let mut out = vec![
        (INSET, INSET),
        (far - size, far),
        ((room - size) / 2., room / 2.),
    ];
    for (at, wide, beside) in others {
        let end = at + wide;
        out.push((at, at));
        out.push((end - size, end));
        if beside {
            out.push((end + GAP, end + GAP / 2.));
            out.push((at - GAP - size, at - GAP / 2.))
        }
    }
    out
}
fn pull(at: f32, pulls: &[Pull]) -> Option<Pull> {
    pulls
        .iter()
        .copied()
        .filter(|(to, _)| (to - at).abs() <= NEAR)
        .min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
}
/// Where a widget held at `moving` comes to rest, and what it is in line
/// with. Away from everything it moves in steps of four.
pub fn snap(moving: Box4, others: &[Box4], room: (f32, f32)) -> ((f32, f32), Vec<Guide>) {
    let (x, y, w, h) = moving;
    let step = |v: f32| INSET + ((v - INSET) / STEP).round() * STEP;
    let hold = |v: f32, size: f32, room: f32| v.clamp(INSET, INSET + free(room, size));
    // Only what stands in the same row or column can be a neighbour.
    let row = |o: &Box4| y < o.1 + o.3 + GAP * 2. && o.1 < y + h + GAP * 2.;
    let col = |o: &Box4| x < o.0 + o.2 + GAP * 2. && o.0 < x + w + GAP * 2.;
    let across = pull(
        x,
        &pulls(w, room.0, others.iter().map(|o| (o.0, o.2, row(o)))),
    );
    let down = pull(
        y,
        &pulls(h, room.1, others.iter().map(|o| (o.1, o.3, col(o)))),
    );
    let at = (
        hold(across.map_or_else(|| step(x), |p| p.0), w, room.0),
        hold(down.map_or_else(|| step(y), |p| p.0), h, room.1),
    );
    let mut guides = vec![];
    let reach = |upright: bool, line: f32| {
        // From the widget to the furthest one on the same line.
        let (mut from, mut to) = if upright {
            (at.1, at.1 + h)
        } else {
            (at.0, at.0 + w)
        };
        for o in others {
            let (near, size, start, long) = if upright {
                (o.0, o.2, o.1, o.3)
            } else {
                (o.1, o.3, o.0, o.2)
            };
            let on = |v: f32| (v - line).abs() <= GAP / 2. + 0.5;
            if on(near) || on(near + size) {
                from = from.min(start);
                to = to.max(start + long)
            }
        }
        (from, to)
    };
    for (upright, found) in [(true, across), (false, down)] {
        if let Some((_, line)) = found {
            let (from, to) = reach(upright, line);
            guides.push(Guide {
                upright,
                at: line,
                from,
                to,
            })
        }
    }
    (at, guides)
}
/// The free place nearest to `want` for a widget of `size`, or none where
/// the display is full.
pub fn nearest(
    want: (f32, f32),
    size: (f32, f32),
    others: &[Box4],
    room: (f32, f32),
) -> Option<(f32, f32)> {
    let far = (INSET + free(room.0, size.0), INSET + free(room.1, size.1));
    let lines = |want: f32, size: f32, far: f32, side: fn(&Box4) -> (f32, f32)| {
        let mut list = vec![want.clamp(INSET, far), INSET, far];
        for o in others {
            let (at, wide) = side(o);
            list.extend([at, at + wide - size, at + wide + GAP, at - GAP - size])
        }
        list.retain(|v| (INSET - 0.5..=far + 0.5).contains(v));
        list
    };
    let xs = lines(want.0, size.0, far.0, |o| (o.0, o.2));
    let ys = lines(want.1, size.1, far.1, |o| (o.1, o.3));
    let away = |p: &(f32, f32)| (p.0 - want.0).powi(2) + (p.1 - want.1).powi(2);
    xs.iter()
        .flat_map(|x| ys.iter().map(move |y| (*x, *y)))
        .filter(|(x, y)| {
            let one = (*x, *y, size.0, size.1);
            others.iter().all(|o| clear(one, *o))
        })
        .min_by(|a, b| away(a).total_cmp(&away(b)))
}
/// Part widgets that lie on each other, as they may after the display has
/// become smaller. The first keep their places. On a display with no room
/// left the last ones stay where they are.
pub fn part(boxes: &mut [Box4], room: (f32, f32)) {
    for i in 1..boxes.len() {
        let (before, rest) = boxes.split_at_mut(i);
        let one = &mut rest[0];
        if before.iter().any(|b| meets(*b, *one)) {
            if let Some((x, y)) = nearest((one.0, one.1), (one.2, one.3), before, room) {
                (one.0, one.1) = (x, y)
            }
        }
    }
}
/// The size whose corner is nearest to where the corner is held.
pub fn sized(w: f32, h: f32) -> WidgetSize {
    let away = |size: &WidgetSize| {
        let (sw, sh) = extent(*size);
        (sw - w).powi(2) + (sh - h).powi(2)
    };
    WidgetSize::ALL
        .iter()
        .copied()
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .unwrap_or_default()
}
/// The display a widget stands on, by its place in `keys`. One that was
/// never given a display stands on the first. One whose display is gone
/// waits for it.
pub fn display(key: &MonitorKey, keys: &[MonitorKey]) -> Option<usize> {
    if *key == MonitorKey::default() {
        return (!keys.is_empty()).then_some(0);
    }
    key.resolve(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOM: (f32, f32) = (2560., 1392.);
    const S: (f32, f32) = (SIDE, SIDE);

    #[test]
    fn a_place_is_kept_as_a_share_of_the_room() {
        for at in [(12., 12.), (2384., 1216.), (640., 300.), (1301., 77.)] {
            let kept = share(at, S, ROOM);
            assert_eq!(seat(kept, S, ROOM), at)
        }
        // In the right lower corner of one display, so in that of another.
        let corner = share((2384., 1216.), S, ROOM);
        assert_eq!(corner, (1., 1.));
        assert_eq!(seat(corner, S, (1280., 680.)), (1104., 504.));
        // Larger than the display it still begins on it.
        assert_eq!(seat((1., 1.), (LONG, LONG), (300., 200.)), (12., 12.));
        assert_eq!(share((90., 90.), (LONG, LONG), (300., 200.)), (0., 0.))
    }
    #[test]
    fn a_widget_stays_on_screen_whatever_becomes_of_it() {
        // Every share, size, resolution, scale and work area.
        for (w, h) in [(2560., 1440.), (1920., 1040.), (1280., 680.), (1707., 912.)] {
            for size in WidgetSize::ALL {
                let size = extent(*size);
                for i in 0..=10 {
                    let (x, y) = seat((i as f32 / 10., 1. - i as f32 / 10.), size, (w, h));
                    assert!(x >= INSET && y >= INSET);
                    assert!(x + size.0 <= w - INSET + 0.5 && y + size.1 <= h - INSET + 0.5)
                }
            }
        }
    }
    #[test]
    fn edges_neighbours_and_the_rhythm_draw_a_widget_in() {
        let at = |x, y, others: &[Box4]| snap((x, y, SIDE, SIDE), others, ROOM);
        // Near the edge it stands an inset from it, with a line there.
        let (place, guides) = at(17., 600., &[]);
        assert_eq!(place, (12., 600.));
        assert_eq!(
            (guides.len(), guides[0].upright, guides[0].at),
            (1, true, 12.)
        );
        assert_eq!(at(2390., 5., &[]).0, (2384., 12.));
        // Past the edge it is brought back.
        assert_eq!(at(-400., 9000., &[]).0, (12., 1216.));
        // In the open it moves by fours and shows nothing.
        let (place, guides) = at(501., 402., &[]);
        assert_eq!((place, guides.len()), ((500., 404.), 0));
        // Beside another it stands a gap away and in line with it.
        let other = [(400., 300., SIDE, SIDE)];
        let (place, guides) = at(570., 296., &other);
        assert_eq!(place, (400. + SIDE + GAP, 300.));
        assert_eq!(guides.len(), 2);
        let level = guides.iter().find(|g| !g.upright).unwrap();
        assert_eq!((level.at, level.from, level.to), (300., 400., 740.));
        // Two small ones are as wide as a medium one, to the pixel.
        assert_eq!(place.0 + SIDE - 400., LONG);
        // Far down the display only its edge counts, not the gap beside it.
        assert_eq!(at(579., 1000., &other).0 .0, 580.);
        assert_eq!(at(403., 1000., &other).0 .0, 400.)
    }
    #[test]
    fn a_new_widget_finds_the_nearest_free_place() {
        let mut stand: Vec<Box4> = vec![];
        let corner = (ROOM.0 - INSET - SIDE, INSET);
        for _ in 0..16 {
            let (x, y) = nearest(corner, S, &stand, ROOM).unwrap();
            let one = (x, y, SIDE, SIDE);
            assert!(stand.iter().all(|o| clear(one, *o)));
            stand.push(one)
        }
        assert_eq!((stand[0].0, stand[0].1), corner);
        // A display with no room has no place.
        let full = [(12., 12., 376., 276.)];
        assert_eq!(nearest((12., 12.), S, &full, (400., 300.)), None)
    }
    #[test]
    fn widgets_part_when_the_display_shrinks() {
        let size = [S, (LONG, SIDE), (LONG, LONG), S];
        let shares = [(1., 0.), (1., 0.16), (1., 0.36), (0.9, 0.)];
        let stand = |room| -> Vec<Box4> {
            let mut all: Vec<_> = size
                .iter()
                .zip(shares)
                .map(|(size, share)| {
                    let (x, y) = seat(share, *size, room);
                    (x, y, size.0, size.1)
                })
                .collect();
            part(&mut all, room);
            all
        };
        for room in [ROOM, (1280., 720.), (1024., 720.), (1920., 1032.)] {
            let all = stand(room);
            for (i, a) in all.iter().enumerate() {
                assert!(a.0 >= INSET - 0.5 && a.0 + a.2 <= room.0 - INSET + 0.5);
                assert!(a.1 >= INSET - 0.5 && a.1 + a.3 <= room.1 - INSET + 0.5);
                for b in &all[i + 1..] {
                    assert!(!meets(*a, *b), "{room:?}: {a:?} on {b:?}")
                }
            }
        }
        // Where nothing meets, nobody moves.
        let mut two = [(12., 12., SIDE, SIDE), (400., 12., SIDE, SIDE)];
        let before = two;
        part(&mut two, ROOM);
        assert_eq!(two, before)
    }
    #[test]
    fn the_corner_chooses_the_nearest_size() {
        use WidgetSize::*;
        for (w, h, size) in [
            (150., 180., Small),
            (240., 160., Small),
            (270., 160., Medium),
            (350., 230., Medium),
            (330., 270., Large),
            (900., 900., Large),
            (-20., 0., Small),
        ] {
            assert_eq!(sized(w, h), size, "{w}x{h}")
        }
    }
    #[test]
    fn a_widget_waits_for_its_display() {
        let key = |path: &str, name: &str| MonitorKey {
            path: path.into(),
            name: name.into(),
            ..Default::default()
        };
        let (a, b) = (key("a", "Left"), key("b", "Right"));
        assert_eq!(display(&b, &[a.clone(), b.clone()]), Some(1));
        assert_eq!(display(&b, std::slice::from_ref(&a)), None);
        // On another connector it is known by its name.
        assert_eq!(display(&key("c", "Right"), &[a.clone(), b]), Some(1));
        // One that never had a display stands on the first.
        assert_eq!(display(&MonitorKey::default(), &[a]), Some(0));
        assert_eq!(display(&MonitorKey::default(), &[]), None)
    }
}
