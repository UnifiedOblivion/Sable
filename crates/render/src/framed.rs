//! Pictures with round corners and a hairline at their edge.
//!
//! A page of them moves with the wheel, and to cut and to line each one in
//! every frame costs more than all the rest of the page. So the corners and
//! the line are put into the picture once, on its way to the device, and
//! after that it is copied as it is.
use super::*;
use std::sync::Arc;

/// How a picture was cut and lined before it was kept: the bits of its
/// radius in pixels, the colour of its line and the bits of its strength.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Frame {
    radius: u32,
    ink: u32,
    strength: u32,
}

/// The picture with round corners of `r` pixels and a line of one pixel
/// inside its edge. It must cover its box.
fn framed(img: &Image, r: f32, ink: u32, strength: f32) -> Option<Image> {
    let (w, h) = (img.width as usize, img.height as usize);
    if img.pixels.len() != w * h * 4 || w == 0 || h == 0 {
        return None;
    }
    let mut pixels = img.pixels.clone();
    let ink = [ink & 255, ink >> 8 & 255, ink >> 16 & 255, 255].map(|v| v as f32);
    let mut put = |x: usize, y: usize, line: f32, cover: f32| {
        let at = (y * w + x) * 4;
        for (v, ink) in pixels[at..at + 4].iter_mut().zip(ink) {
            let old = *v as f32;
            *v = ((old + (ink - old) * line * strength) * cover).round() as u8
        }
    };
    let r = r.min(w.min(h) as f32 / 2.).max(0.);
    let corner = r.ceil() as usize;
    for x in corner..w - corner {
        put(x, 0, 1., 1.);
        if h > 1 {
            put(x, h - 1, 1., 1.)
        }
    }
    for y in corner..h - corner {
        // The first and the last line have these already where nothing is cut.
        if corner == 0 && (y == 0 || y == h - 1) {
            continue;
        }
        put(0, y, 1., 1.);
        if w > 1 {
            put(w - 1, y, 1., 1.)
        }
    }
    for y in 0..corner.min(h / 2 + h % 2) {
        for x in 0..corner.min(w / 2 + w % 2) {
            let (dx, dy) = (r - x as f32 - 0.5, r - y as f32 - 0.5);
            let far = dx.max(0.).hypot(dy.max(0.));
            let inside = |r: f32| (r - far + 0.5).clamp(0., 1.);
            let cover = inside(r);
            let line = cover - inside(r - 1.);
            for (x, y) in corners((x, y), (w, h)) {
                put(x, y, line, cover)
            }
        }
    }
    Some(Image { pixels, ..*img })
}
/// Where a pixel of the first corner lies in all of them, each named once.
fn corners((x, y): (usize, usize), (w, h): (usize, usize)) -> impl Iterator<Item = (usize, usize)> {
    let (u, v) = (w - 1 - x, h - 1 - y);
    let across = [Some(x), (u != x).then_some(u)].into_iter().flatten();
    across.flat_map(move |x| {
        let down = [Some(y), (v != y).then_some(v)];
        down.into_iter().flatten().map(move |y| (x, y))
    })
}

impl Canvas<'_> {
    /// A picture that covers its box, with round corners and a line of one
    /// pixel inside its edge.
    pub fn framed_image_arc(
        &self,
        img: &Arc<Image>,
        (x, y, w, h): (f32, f32, f32, f32),
        r: f32,
        ink: u32,
        strength: f32,
    ) {
        let px = self.px;
        let whole = |v: f32| (v / px - (v / px).round()).abs() < 0.02;
        let same = |v: f32, n: u32| (v / px - n as f32).abs() < 0.02;
        if same(w, img.width) && same(h, img.height) && whole(x) && whole(y) {
            let frame = Frame {
                radius: (r / px).to_bits(),
                ink,
                strength: strength.to_bits(),
            };
            let made = self.kept_bitmap(img, frame, |c| {
                let img = framed(img, r / px, ink, strength);
                c.bitmap(&img.ok_or(windows::Win32::Foundation::E_INVALIDARG)?)
            });
            if let Ok(bitmap) = made {
                // Pixel for pixel, so there is nothing to look between.
                unsafe {
                    self.rt.DrawBitmap(
                        &bitmap,
                        Some(&rect(x, y, w, h)),
                        self.brush.GetOpacity(),
                        D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                        None,
                    )
                }
            }
            return;
        }
        // On its way to another size it is drawn as it comes.
        if r > 0. {
            self.rounded_image_arc(img, x, y, w, h, r, false)
        } else {
            self.image_arc(img, x, y, w, h)
        }
        let (w, h) = (w - px, h - px);
        self.ring(x + px / 2., y + px / 2., w, h, r, ink, strength, px)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(w: u32, h: u32) -> Image {
        Image {
            width: w,
            height: h,
            pixels: [40, 80, 120, 255].repeat((w * h) as usize),
        }
    }
    fn at(img: &Image, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * img.width + x) * 4) as usize;
        img.pixels[at..at + 4].try_into().unwrap()
    }
    #[test]
    fn the_line_runs_along_the_edge_once_and_leaves_the_rest() {
        let img = framed(&plain(12, 9), 0., 0xffffff, 0.5).unwrap();
        for y in 0..9 {
            for x in 0..12 {
                let edge = x == 0 || y == 0 || x == 11 || y == 8;
                let want = if edge {
                    [148, 168, 188, 255]
                } else {
                    [40, 80, 120, 255]
                };
                assert_eq!(at(&img, x, y), want, "{x} {y}")
            }
        }
    }
    #[test]
    fn corners_are_cut_alike_and_stay_within_their_cover() {
        let img = framed(&plain(40, 30), 6., 0, 0.14).unwrap();
        assert_eq!(at(&img, 0, 0), [0; 4]);
        assert_eq!(at(&img, 20, 15), [40, 80, 120, 255]);
        assert_eq!(at(&img, 20, 0)[3], 255);
        for y in 0..15 {
            for x in 0..20 {
                let one = at(&img, x, y);
                assert_eq!(one, at(&img, 39 - x, y));
                assert_eq!(one, at(&img, x, 29 - y));
                assert_eq!(one, at(&img, 39 - x, 29 - y));
                // Colours are kept multiplied by what they cover.
                assert!(one[..3].iter().all(|v| *v <= one[3]), "{x} {y} {one:?}")
            }
        }
    }
    #[test]
    fn a_picture_of_any_size_can_be_framed() {
        for (w, h) in [(1, 1), (1, 9), (2, 1), (3, 3), (5, 40), (13, 12)] {
            for r in [0., 0.4, 2., 6., 90.] {
                let img = framed(&plain(w, h), r, 0xffffff, 0.14).unwrap();
                assert_eq!(img.pixels.len(), (w * h * 4) as usize)
            }
        }
        let broken = Image {
            width: 4,
            height: 4,
            pixels: vec![0; 7],
        };
        assert!(framed(&broken, 2., 0, 0.1).is_none())
    }
}
