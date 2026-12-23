//! Where a light ends. A gradient that has run out leaves the picture as it
//! is, yet every pixel of the shape it is painted on is shaded for it. So a
//! light is painted as far as it reaches and no further. A pixel past that
//! would have had nothing added to it.
use super::*;

/// Pixels a clip has to spare before it is worth setting.
const WORTH: f32 = 4096.;
/// Far past any surface.
const FAR: f32 = 1e5;

fn over(stop: Option<&(f32, u32, f32)>) -> bool {
    stop.is_some_and(|s| s.2 <= 0.)
}
/// The box a radial light reaches. None for one that never ends.
pub(crate) fn pool(
    (x, y): (f32, f32),
    (rx, ry): (f32, f32),
    stops: &[(f32, u32, f32)],
) -> Option<D2D_RECT_F> {
    over(stops.last()).then(|| rect(x - rx, y - ry, 2. * rx, 2. * ry))
}
/// The same for a light that falls straight down from `from` to `to`.
pub(crate) fn fall(
    from: (f32, f32),
    to: (f32, f32),
    stops: &[(f32, u32, f32)],
) -> Option<D2D_RECT_F> {
    if from.0 != to.0 || to.1 <= from.1 {
        return None;
    }
    let top = if over(stops.first()) { from.1 } else { -FAR };
    let foot = if over(stops.last()) { to.1 } else { FAR };
    (top > -FAR || foot < FAR).then(|| rect(-FAR, top, 2. * FAR, foot - top))
}

impl Canvas<'_> {
    /// Paint a light that ends at `lit` on something as large as `on`.
    pub(crate) fn within(&self, lit: Option<D2D_RECT_F>, on: D2D_RECT_F, paint: impl FnOnce()) {
        let Some(lit) = lit else {
            return paint();
        };
        // Two pixels more, for edges that lie between pixels.
        let e = 2. * self.px;
        let (left, top) = (lit.left - e, lit.top - e);
        let (right, foot) = (lit.right + e, lit.bottom + e);
        let area = |w: f32, h: f32| w.max(0.) * h.max(0.) / (self.px * self.px);
        let whole = area(on.right - on.left, on.bottom - on.top);
        let seen = area(
            right.min(on.right) - left.max(on.left),
            foot.min(on.bottom) - top.max(on.top),
        );
        // Written so a size that is not a number is painted as it is.
        if whole - seen >= WORTH {
            self.clip(left, top, right - left, foot - top, paint)
        } else {
            paint()
        }
    }
    /// The same on a shape, or on its outline.
    pub(crate) fn within_shape(&self, lit: Option<D2D_RECT_F>, s: &Shape, paint: impl FnOnce()) {
        let bounds = lit.and_then(|_| unsafe { s.0.GetBounds(None) }.ok());
        self.within(
            lit.filter(|_| bounds.is_some()),
            bounds.unwrap_or_default(),
            paint,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lights of every kind over a picture, held against the same painted in
    /// full, to the last bit.
    #[test]
    fn a_light_that_has_ended_adds_nothing() {
        let (r, bounds) = headless(640, 360).unwrap();
        let ends = [
            (0., 0xffffff, 0.9),
            (0.4, 0x40c0ff, 0.4),
            (1., 0xffffff, 0.),
        ];
        let begins = [(0., 0, 0.), (0.7, 0x102030, 0.3), (1., 0x204060, 0.8)];
        let mut painted = [None, None];
        for (scale, at, reach) in [
            (1., (60.3, 20.7), (90.2, 41.9)),
            (1.25, (300.6, 100.4), (33.3, 90.)),
            (1.5, (10., 180.5), (250.7, 20.1)),
            (2., (150., 80.), (12.5, 12.5)),
        ] {
            for (n, cache) in painted.iter_mut().enumerate() {
                r.frame(cache, bounds, scale, |c| {
                    let far = |lit: Option<D2D_RECT_F>| lit.filter(|_| n == 1);
                    let (w, h) = (620. / scale, 340. / scale);
                    c.linear(
                        5.,
                        5.,
                        w,
                        h,
                        0.,
                        true,
                        &[(0., 0x806040, 0.7), (1., 0x203050, 0.9)],
                    );
                    let s = c.round(6.5, 6.5, w - 3., h - 3., 17.).unwrap();
                    let round = c.radial_brush(at, reach, &ends, 0.8).unwrap();
                    let down = (at, (at.0, at.1 + reach.1));
                    let first = c.linear_brush(down.0, down.1, &ends, 0.6).unwrap();
                    let last = c.linear_brush(down.0, down.1, &begins, 0.6).unwrap();
                    for (lit, brush) in [
                        (pool(at, reach, &ends), round),
                        (fall(down.0, down.1, &ends), first),
                        (fall(down.0, down.1, &begins), last),
                    ] {
                        assert!(lit.is_some());
                        for stroke in [0., 1.3, 3.] {
                            c.within_shape(far(lit), &s, || c.paint_shape(&s, &brush, stroke))
                        }
                    }
                })
                .unwrap()
            }
            let [whole, held] = painted.each_ref().map(|c| c.as_ref().unwrap().pixels());
            assert!(whole == held, "at {scale}")
        }
        // One that never ends is painted everywhere.
        assert!(pool((0., 0.), (9., 9.), &begins).is_none());
        assert!(fall((0., 0.), (0., 9.), &[(0., 0, 1.), (1., 0, 0.4)]).is_none());
        assert!(fall((0., 0.), (5., 9.), &ends).is_none())
    }
}
