//! The mark around the element the keyboard is on.
//!
//! It is two lines, one light and one dark, side by side. Whatever is behind
//! a glass surface, one of them stands out from it. Each interface style
//! draws the bright one in its own hand.
use super::*;

/// A box to ring, in the units of the surface it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Ring {
    /// How far the ring stands off what it goes around.
    const OFF: f32 = 3.;
    /// The line itself, off the element, and inside the surface where the
    /// element reaches its edge: a row as wide as its panel is ringed within.
    fn line(self, within: Option<Self>) -> Self {
        let (mut l, mut t) = (self.x - Self::OFF, self.y - Self::OFF);
        let (mut r, mut b) = (self.x + self.w + Self::OFF, self.y + self.h + Self::OFF);
        if let Some(s) = within {
            // Room for the line and its shade.
            let edge = Self::OFF + 1.;
            (l, t) = (l.max(s.x + edge), t.max(s.y + edge));
            (r, b) = (r.min(s.x + s.w - edge), b.min(s.y + s.h - edge))
        }
        Self {
            x: l,
            y: t,
            w: (r - l).max(8.),
            h: (b - t).max(8.),
        }
    }
}
/// The box the Notch fills in its window.
pub fn notch_shape(n: &Island) -> Ring {
    let (w, h) = n.surface_size();
    Ring {
        x: 250. - w / 2.,
        y: island::GAP * n.float.x,
        w,
        h,
    }
}
/// Draw the ring over a surface that has just been drawn. `within` is the
/// surface's own shape, for one whose elements reach its edge.
pub fn draw_ring(c: &Canvas, skin: Palette, hue: u32, ring: Ring, within: Option<Ring>) {
    let Ring { x, y, w, h } = ring.line(within);
    // On half pixels, so a line of two is two whole ones.
    let (x, y) = (c.snap(x), c.snap(y));
    let (w, h) = (c.snap(w), c.snap(h));
    let r = c.pill(h).min(h * 0.28).clamp(0., 15.);
    let (bright, shade) = if skin.light {
        (0x17171c, 0xffffff)
    } else {
        (0xffffff, 0x050507)
    };
    c.inked(false, || {
        if skin.contrast {
            // A contrast theme marks what is chosen with its highlight.
            let line = c.theme().map_or(bright, |t| t.highlight);
            c.ring(x, y, w, h, r, shade, 1., 6.);
            return c.ring(x, y, w, h, r, line, 1., 3.);
        }
        if skin.focus {
            c.ring(x, y, w, h, r, shade, 0.9, 4.);
            return c.ring(x, y, w, h, r, bright, 0.95, 2.);
        }
        if skin.dither > 0. {
            c.ring(x, y, w, h, r.min(4.), shade, 0.9, 4.);
            c.ring(x, y, w, h, r.min(4.), hue, 0.55, 2.);
            return printed(c, (x, y, w, h), bright);
        }
        // The accent lights the ring from both sides. The line keeps enough
        // of the bright end to read on any material.
        c.ring(x, y, w, h, r, hue, 0.22, 9.);
        c.ring(x, y, w, h, r, shade, 0.9, 4.5);
        c.ring(x, y, w, h, r, mix(hue, bright, 0.45), 1., 2.)
    })
}
/// The Dither style's ring: marks of two pixels, one step in two, along each
/// side.
fn printed(c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), ink: u32) {
    const MARK: f32 = 2.;
    const STEP: f32 = 4.;
    // The steps are fitted to the side, so both corners end on a mark.
    let fit = |length: f32| {
        let n = (length / STEP).round().max(1.);
        (n as usize, length / n)
    };
    let mark = |x: f32, y: f32| c.fill(x - MARK / 2., y - MARK / 2., MARK, MARK, 0., ink, 1.);
    let (across, dx) = fit(w);
    for i in 0..=across {
        let at = c.snap(x + dx * i as f32);
        mark(at, y);
        mark(at, y + h)
    }
    let (down, dy) = fit(h);
    for i in 1..down {
        let at = c.snap(y + dy * i as f32);
        mark(x, at);
        mark(x + w, at)
    }
}
