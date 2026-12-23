//! App icons in a row. One fills its picture to the edge, the next leaves a
//! fifth of it empty, and a third is a circle. Drawn at one size they stand
//! at three. A fit is how to draw a picture so its ink, and not its file,
//! has the size and the place of its neighbours'.
use super::*;
use std::sync::{Arc, Weak};

/// How a picture is drawn into a tile one unit wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// The picture's own size.
    pub scale: f32,
    /// The middle of its ink, and the foot of it, in the picture's own units.
    pub middle: (f32, f32),
    pub foot: f32,
    /// How far the ink's foot stands above the tile's. A round shape stands
    /// a little under it, as a round letter does.
    pub rise: f32,
}
/// Alpha a pixel needs to count as ink. A soft shadow in the file does not.
const INK: u8 = 96;
/// The most a picture is enlarged. Past this its own pixels would show, and
/// a small mark that is meant to be small would shout.
const MOST: f32 = 1.34;

impl Fit {
    pub const WHOLE: Self = Self {
        scale: 1.,
        middle: (0.5, 0.5),
        foot: 1.,
        rise: 0.,
    };
    pub fn of(img: &Image) -> Self {
        let (w, h) = (img.width as usize, img.height as usize);
        if w == 0 || h == 0 || img.pixels.len() < w * h * 4 {
            return Self::WHOLE;
        }
        let (mut l, mut t, mut r, mut b, mut count) = (w, h, 0, 0, 0usize);
        for (y, row) in img.pixels.chunks_exact(w * 4).take(h).enumerate() {
            for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                if pixel[3] >= INK {
                    (l, r) = (l.min(x), r.max(x + 1));
                    (t, b) = (t.min(y), y + 1);
                    count += 1
                }
            }
        }
        if count == 0 {
            return Self::WHOLE;
        }
        let side = w.max(h) as f32;
        let (iw, ih) = ((r - l) as f32 / side, (b - t) as f32 / side);
        // How much of its own box the ink fills: all of it for a plate, 0.785
        // for a circle, less for a mark. What fills less looks smaller, so it
        // is drawn a little larger.
        let full = count as f32 / ((r - l) * (b - t)) as f32;
        let target = 1. + ((0.93 - full) * 0.27).clamp(0., 0.045);
        Self {
            scale: (target / iw.max(ih)).min(MOST),
            middle: ((l + r) as f32 * 0.5 / side, (t + b) as f32 * 0.5 / side),
            foot: b as f32 / side,
            rise: (1. - target) * 0.5,
        }
    }
}
thread_local! {
    /// The fits of the pictures seen on this thread. A weak hold keeps the
    /// address from being given to another picture while it is the key here.
    static FITS: std::cell::RefCell<Vec<(Weak<Image>, Fit)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
pub fn fit_of(img: &Arc<Image>) -> Fit {
    FITS.with_borrow_mut(|fits| {
        if let Some((_, fit)) = fits.iter().find(|(k, _)| k.as_ptr() == Arc::as_ptr(img)) {
            return *fit;
        }
        if fits.len() >= 96 {
            fits.retain(|(k, _)| k.strong_count() > 0)
        }
        let fit = Fit::of(img);
        fits.push((Arc::downgrade(img), fit));
        fit
    })
}
impl Canvas<'_> {
    /// An app's icon in a tile, by its fit. `stands` puts the foot of its ink
    /// on the foot of the tile, for a row on a shelf. Inside a plate it is
    /// centred.
    pub fn icon_fitted(&self, img: &Arc<Image>, x: f32, y: f32, w: f32, stands: bool) {
        let fit = fit_of(img);
        let side = w * fit.scale;
        let top = if stands {
            y + w * (1. - fit.rise) - side * fit.foot
        } else {
            y + w * 0.5 - side * fit.middle.1
        };
        self.image_arc(img, x + w * 0.5 - side * fit.middle.0, top, side, side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn picture(side: u32, ink: impl Fn(f32, f32) -> bool) -> Image {
        let at = |i: u32| (i as f32 + 0.5) / side as f32;
        Image {
            pixels: (0..side * side)
                .flat_map(|i| {
                    [if ink(at(i % side), at(i / side)) {
                        255
                    } else {
                        0
                    }; 4]
                })
                .collect(),
            width: side,
            height: side,
        }
    }
    /// Whatever room a file leaves round its ink, the ink comes out one size
    /// and on one line, and a circle a little larger than a plate.
    #[test]
    fn padding_makes_no_difference_to_the_row() {
        let plate = |pad: f32| picture(128, move |x, y| x.min(y) > pad && x.max(y) < 1. - pad);
        let circle = |r: f32| {
            picture(128, move |x, y| {
                (x - 0.5).powi(2) + (y - 0.5).powi(2) < r * r
            })
        };
        let ink = |img: &Image| {
            let fit = Fit::of(img);
            let (mut l, mut r) = (img.width, 0);
            for (i, p) in img.pixels.as_chunks::<4>().0.iter().enumerate() {
                if p[3] > 0 {
                    let x = i as u32 % img.width;
                    (l, r) = (l.min(x), r.max(x + 1))
                }
            }
            ((r - l) as f32 / img.width as f32 * fit.scale, 1. - fit.rise)
        };
        let (size, foot) = ink(&plate(0.));
        assert_eq!((size, foot), (1., 1.));
        for pad in [0.03, 0.08, 0.12] {
            let (other, line) = ink(&plate(pad));
            assert!(
                (other - size).abs() < 0.01 && line == foot,
                "{pad}: {other}"
            );
        }
        let (round, line) = ink(&circle(0.44));
        assert!(
            (1.03..1.05).contains(&round) && line > foot,
            "{round} {line}"
        );
        // A mark drawn small in its file grows, and stops before it is coarse.
        assert_eq!(Fit::of(&circle(0.2)).scale, MOST);
        assert_eq!(Fit::of(&picture(16, |_, _| false)), Fit::WHOLE);
    }
    /// A mark that sits high in its file still stands on the shelf.
    #[test]
    fn a_mark_drawn_high_stands_on_the_line() {
        let high = Fit::of(&picture(64, |x, y| (0.1..0.9).contains(&x) && y < 0.5));
        assert!((high.foot - 0.5).abs() < 0.01 && high.middle.1 < 0.26);
    }
}
