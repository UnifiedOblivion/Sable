//! Small drawings that are made once and put down many times: the icons of a
//! list. Each is made on the processor for its exact size, and lies on whole
//! pixels. So a page of them costs no more than a page of letters, and looks
//! the same to the last pixel whichever device puts it there.
use super::*;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct Stamps {
    all: HashMap<u64, Arc<Image>>,
    bytes: usize,
}
/// More than this is never in sight together. A window that is being sized
/// asks for a new one of its larger marks with every picture.
const KEPT: usize = 4 << 20;

fn hash(parts: &[u64]) -> u64 {
    parts.iter().fold(0xcbf29ce484222325, |h, p| {
        (h ^ p).wrapping_mul(0x100000001b3).rotate_left(23)
    })
}
impl Canvas<'_> {
    /// Put down what `draw` draws in a box `size` big with its corner at the
    /// origin. `key` must say everything `draw` goes by. The scale, the
    /// sheet's ink and a contrast theme are looked after here.
    pub fn stamp(&self, key: u64, at: (f32, f32), size: (f32, f32), draw: impl FnOnce(&Canvas)) {
        let key = hash(&[
            key,
            self.px.to_bits() as u64,
            (size.0.to_bits() as u64) << 32 | size.1.to_bits() as u64,
            u64::from(self.is_pale()),
            self.theme_key(),
        ]);
        let kept = self.r.stamps.borrow().all.get(&key).cloned();
        let image = kept.or_else(|| {
            let pale = self.is_pale();
            let image = self
                .r
                .snapshot(size.0, size.1, 1. / self.px, |c| {
                    let _ink = c.pale_scope(pale);
                    draw(c)
                })
                .ok()?;
            let image = Arc::new(image);
            let stamps = &mut *self.r.stamps.borrow_mut();
            if stamps.bytes > KEPT {
                *stamps = Default::default()
            }
            stamps.bytes += image.pixels.len();
            stamps.all.insert(key, image.clone());
            Some(image)
        });
        if let Some(image) = image {
            self.put(&image, at)
        }
    }
    /// Draw a picture pixel for pixel, with its corner on a whole one.
    pub fn put(&self, image: &Arc<Image>, (x, y): (f32, f32)) {
        let Ok(bitmap) = self.cached_bitmap(image) else {
            return;
        };
        let to = rect(
            self.snap(x),
            self.snap(y),
            image.width as f32 * self.px,
            image.height as f32 * self.px,
        );
        unsafe {
            self.rt.DrawBitmap(
                &bitmap,
                Some(&to),
                self.faded(),
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
            )
        }
    }
    /// A glyph of the family as a stamp.
    pub fn glyph_stamp(&self, g: Glyph, x: f32, y: f32, size: f32, n: u32) {
        let key = 1 << 60 | (g as u64) << 32 | n as u64;
        // Its strokes may reach a little past its box.
        self.stamp(key, (x - 1., y - 1.), (size + 2., size + 2.), |c| {
            c.glyph(g, 1., 1., size, n)
        })
    }
}

#[test]
fn a_stamp_is_made_once_and_lies_on_whole_pixels() {
    let (r, _) = headless(8, 8).unwrap();
    let made = std::cell::Cell::new(0);
    let of = |x: f32| {
        r.snapshot(40., 40., 1.5, |c| {
            for _ in 0..3 {
                c.stamp(7, (x, 8.), (16., 16.), |c| {
                    made.set(made.get() + 1);
                    c.dot(8., 8., 6., VIOLET, 1.)
                })
            }
        })
        .unwrap()
    };
    let there = of(8.);
    // A third of a pixel further changes nothing.
    assert_eq!(there.pixels, of(8.2).pixels);
    assert_eq!(made.get(), 1);
    assert!(there.pixels.iter().any(|p| *p > 0))
}
