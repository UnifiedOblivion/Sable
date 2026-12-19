//! One-shot screen reference. Points are physical desktop pixels, including
//! negative coordinates. The trail exists only in the capture overlay.
use super::{Image, Rect};
pub(super) type Point = (i32, i32);

#[derive(Default)]
pub(super) struct Trace {
    pub points: Vec<Point>,
    pub closed: bool,
}

fn distance(a: Point, b: Point) -> f32 {
    ((a.0 - b.0) as f32).hypot((a.1 - b.1) as f32)
}

impl Trace {
    /// How far the pointer has gone along the path that is kept, in pixels.
    pub fn travel(&self) -> f32 {
        self.points.windows(2).map(|w| distance(w[0], w[1])).sum()
    }

    /// Find a loop at the *end* of the path. The user can travel to the
    /// subject first without including the approach in the screenshot.
    pub fn push(&mut self, p: Point, scale: f32) -> Option<Rect> {
        if self.closed || self.points.last() == Some(&p) {
            return None;
        }
        if self.points.len() >= 768 {
            // Decimate older points without losing the beginning of a slow loop.
            for i in 0..256 {
                self.points[i] = self.points[i * 2];
            }
            self.points.drain(256..512);
        }
        self.points.push(p);
        let (mut l, mut t, mut r, mut b) = (p.0, p.1, p.0, p.1);
        let mut length = 0.;
        let mut area = 0i64;
        let mut best = None;
        for i in (0..self.points.len() - 1).rev() {
            let a = self.points[i];
            let z = self.points[i + 1];
            l = l.min(a.0);
            t = t.min(a.1);
            r = r.max(a.0);
            b = b.max(a.1);
            length += distance(a, z);
            area += i64::from(a.0 - p.0) * i64::from(z.1 - p.1)
                - i64::from(a.1 - p.1) * i64::from(z.0 - p.0);
            let (w, h) = ((r - l) as f32, (b - t) as f32);
            if self.points.len() - i < 9 || w.min(h) < 22. * scale || length < 105. * scale {
                continue;
            }
            let gap = distance(p, a);
            if gap <= (w.min(h) * 0.14).clamp(9. * scale, 36. * scale)
                && (area.abs() as f32) > 0.84 * w * h
                && length <= 2.6 * (w + h)
            {
                best = Some((i, Rect { l, t, r, b }));
                break;
            }
        }
        let (at, rect) = best?;
        self.points.drain(..at);
        self.closed = true;
        Some(rect)
    }

    /// Remove all pixels outside the exact polygon *before* scaling, OCR,
    /// encoding or copying. The same even-odd rule is used by the D2D veil.
    pub fn mask(&self, image: &mut Image, rect: Rect) -> bool {
        if !self.closed {
            return true;
        }
        let (w, h) = (image.width as usize, image.height as usize);
        if self.points.len() < 3
            || w != rect.w() as usize
            || h != rect.h() as usize
            || w == 0
            || h == 0
            || image.pixels.len() != w * h * 4
        {
            return false;
        }
        let mut cuts = Vec::new();
        let mut any = false;
        for (row, pixels) in image.pixels.chunks_exact_mut(w * 4).enumerate() {
            let y = (rect.t + row as i32) as f64 + 0.5;
            cuts.clear();
            let mut a = self.points[self.points.len() - 1];
            for &b in &self.points {
                if (a.1 as f64 > y) != (b.1 as f64 > y) {
                    let at = (a.0 - rect.l) as f64
                        + (y - a.1 as f64) * (b.0 - a.0) as f64 / (b.1 - a.1) as f64;
                    cuts.push(((at - 0.5).ceil() as usize).min(w));
                }
                a = b;
            }
            cuts.sort_unstable();
            let (pairs, remainder) = cuts.as_chunks::<2>();
            if !remainder.is_empty() {
                return false;
            }
            let mut end = 0;
            for pair in pairs {
                pixels[end * 4..pair[0] * 4].fill(255);
                end = pair[1];
                any |= end > pair[0];
            }
            pixels[end * 4..].fill(255);
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn approach_and_corners_are_never_in_the_crop() {
        for sign in [-1., 1.] {
            let mut trail = Trace::default();
            for x in (-180..-79).rev() {
                trail.push((x, 150), 1.);
            }
            let r = (0..=80)
                .find_map(|i| {
                    let a = i as f32 * std::f32::consts::TAU * sign / 80.;
                    trail.push(
                        (-240 + (60. * a.cos()) as i32, 150 + (42. * a.sin()) as i32),
                        1.,
                    )
                })
                .unwrap();
            assert!(r.r <= -180 && r.l >= -301, "{r:?}");
            let mut img = Image {
                width: r.w() as u32,
                height: r.h() as u32,
                pixels: vec![37; (r.w() * r.h() * 4) as usize],
            };
            assert!(trail.mask(&mut img, r));
            assert_eq!(&img.pixels[..4], &[255; 4]);
            assert_eq!(&img.pixels[img.pixels.len() - 4..], &[255; 4]);
            assert_eq!(
                img.pixels[((150 - r.t) * r.w() - 240 - r.l) as usize * 4],
                37
            );
            img.width -= 1;
            assert!(!trail.mask(&mut img, r));
        }
    }
    #[test]
    fn pointer_jitter_and_retracing_a_line_do_not_select() {
        let mut trail = Trace::default();
        for i in 0..3000 {
            let n = (i % 640 - 320_i32).abs();
            assert!(trail.push((n, n + i % 6), 1.5).is_none());
        }
        assert!(trail.points.len() <= 768);
    }
}
