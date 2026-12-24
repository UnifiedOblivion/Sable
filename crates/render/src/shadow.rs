//! The shadow a surface casts, in three parts: a tight one where the sheet
//! nearly touches what it stands on, a broad soft one below it, and one
//! between the two that gives the sheet its height.
//!
//! All are blurred once into a small tile, which is then stretched round a
//! box of any size. A wide panel costs the same few blits as a tooltip, and
//! the falloff is a real one instead of a stack of rounded fills.
use super::*;

/// Tiles kept on one surface. A sheet at rest needs one or two. A morph
/// passes through a run of radii and turns the table over.
const KEPT: usize = 10;

/// How a shadow of depth `d` is spread, in the units `d` is in: the blur of
/// each part, how far it falls, and its strength.
struct Parts {
    ambient: (f32, f32, f32),
    height: (f32, f32, f32),
    contact: (f32, f32, f32),
    /// What it is cast in. A pale sheet scatters its light, so its shadow is
    /// never quite black.
    ink: u32,
}
impl Parts {
    fn of(d: f32, pale: bool) -> Self {
        let (ambient, height, contact) = if pale {
            (0.2, 0.09, 0.14)
        } else {
            (0.4, 0.2, 0.24)
        };
        Self {
            ambient: (d * 0.4, d * 0.3, ambient),
            height: (d * 0.2, d * 0.16, height),
            contact: ((d * 0.07).clamp(0.6, 2.4), (d * 0.06).min(1.5), contact),
            ink: if pale { 0x101a3c } else { 0 },
        }
    }
    /// How far the shadow reaches past the box.
    fn reach(&self) -> f32 {
        self.ambient.0 * 2.6 + self.ambient.1
    }
}
pub(crate) struct Tile {
    /// Its radius, its depth, and whether a pale sheet casts it.
    key: (u32, u32, bool),
    bitmap: ID2D1Bitmap,
    /// Pixels from the tile's edge to the box, and on to its middle.
    margin: u32,
    half: u32,
}

/// Blur a square of `n` by `n` coverages with three box passes each way.
/// The far edges continue as they are: the inside of the box and its sides.
fn soften(cells: &mut [f32], line: &mut [f32], n: usize, sigma: f32) {
    // Three boxes of this width have the variance of the Gaussian.
    let r = (((4. * sigma * sigma + 1.).sqrt() - 1.) * 0.5).round() as isize;
    if r < 1 {
        return;
    }
    let share = 1. / (2 * r + 1) as f32;
    for _ in 0..3 {
        for step in [1, n] {
            for row in 0..n {
                let start = row * if step == 1 { n } else { 1 };
                let at = |i: isize| start + i.clamp(0, n as isize - 1) as usize * step;
                let mut sum: f32 = (-r..=r).map(|i| cells[at(i)]).sum();
                for (i, out) in line.iter_mut().enumerate() {
                    *out = sum * share;
                    let i = i as isize;
                    sum += cells[at(i + r + 1)] - cells[at(i - r)]
                }
                for (i, v) in line.iter().enumerate() {
                    cells[start + i * step] = *v
                }
            }
        }
    }
}
/// The upper left quarter of a rounded box, blurred. The box starts `margin`
/// in from both edges.
fn quarter(n: usize, margin: f32, r: f32, sigma: f32) -> Vec<f32> {
    let mut cells: Vec<f32> = (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f32 + 0.5 - margin, (i / n) as f32 + 0.5 - margin);
            let (dx, dy) = ((r - x).max(0.), (r - y).max(0.));
            // Distance inside the outline, a pixel wide at its edge.
            let inside = if dx > 0. && dy > 0. {
                r - dx.hypot(dy)
            } else {
                x.min(y)
            };
            (inside + 0.5).clamp(0., 1.)
        })
        .collect();
    soften(&mut cells, &mut vec![0.; n], n, sigma);
    cells
}
/// The pixels of the whole tile, `2 * half` square.
fn weigh(half: usize, margin: usize, r: f32, parts: &Parts) -> Vec<u8> {
    let layers = [parts.ambient, parts.height, parts.contact]
        .map(|(sigma, fall, strength)| (quarter(half, margin as f32, r, sigma), fall, strength));
    let size = 2 * half;
    let mut seed = 0x2545_f491u32;
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let across = x.min(size - 1 - x);
            let mut light = 1.;
            for (cells, fall, strength) in &layers {
                // A shadow falls straight down: the same row, higher up.
                let at = y as f32 - fall;
                let row = at.floor();
                let cover = |row: f32| {
                    let row = row.max(0.) as usize;
                    cells[row.min((size - 1).saturating_sub(row)) * half + across]
                };
                let (a, b) = (cover(row), cover(row + 1.));
                light *= 1. - strength * (a + (b - a) * (at - row))
            }
            // Less than a level of noise breaks up the steps an 8-bit
            // falloff leaves on a flat desktop.
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let grain = (seed & 0xffff) as f32 / 65535.;
            let alpha = (1. - light) * 255.;
            let level = if alpha < 0.02 {
                0
            } else {
                (alpha + grain) as u8
            };
            let ink = |s: u32| ((parts.ink >> s & 255) * level as u32 / 255) as u8;
            out.extend([ink(0), ink(8), ink(16), level])
        }
    }
    out
}
impl Canvas<'_> {
    fn shadow_tile(&self, r: f32, d: f32, pale: bool) -> Option<(ID2D1Bitmap, u32, u32)> {
        // Half a pixel of depth is below what a blur shows. Of a corner's
        // radius it hides more, the deeper it is: a corner two pixels
        // rounder is a third of a pixel further in. A sheet that changes
        // shape passes a few of these and not one for every frame.
        let step = |v: f32| (v / self.px * 2.).round().max(0.) as u32;
        let grid = (step(d) / 9).max(1);
        let key = ((step(r) + grid / 2) / grid * grid, step(d).max(2), pale);
        let mut res = self.res.borrow_mut();
        if let Some(at) = res.shadows.iter().position(|t| t.key == key) {
            let tile = &res.shadows[at];
            return Some((tile.bitmap.clone(), tile.margin, tile.half));
        }
        let (r, d) = (key.0 as f32 * 0.5, key.1 as f32 * 0.5);
        let parts = Parts::of(d, pale);
        let margin = parts.reach().ceil() as u32 + 2;
        // Past the corner the sides are straight for as long as the blur
        // still feels the corner.
        let half = margin + (r + parts.ambient.0 * 2.6).ceil() as u32 + 2;
        let pixels = weigh(half as usize, margin as usize, r, &parts);
        let bitmap = unsafe {
            self.rt.CreateBitmap(
                D2D_SIZE_U {
                    width: half * 2,
                    height: half * 2,
                },
                Some(pixels.as_ptr().cast()),
                half * 8,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: props(1.).pixelFormat,
                    dpiX: 96.,
                    dpiY: 96.,
                },
            )
        }
        .ok()?;
        if res.shadows.len() >= KEPT {
            res.shadows.remove(0);
        }
        res.shadows.push(Tile {
            key,
            bitmap: bitmap.clone(),
            margin,
            half,
        });
        Some((bitmap, margin, half))
    }
    /// The shadow of a rounded box. `d` is how high the box stands: the soft
    /// part reaches about that far past it, and a third further below.
    pub fn shadow(&self, x: f32, y: f32, w: f32, h: f32, r: f32, d: f32) {
        self.fall((x, y, w, h), r, d, false)
    }
    /// The same for a sheet that is dark or `pale`.
    pub(crate) fn fall(&self, (x, y, w, h): (f32, f32, f32, f32), r: f32, d: f32, pale: bool) {
        let opacity = unsafe { self.brush.GetOpacity() };
        if opacity <= 0. || w <= 0. || h <= 0. || d <= 0. || self.theme().is_some() {
            return;
        }
        let r = r.min(w * 0.5).min(h * 0.5).max(0.);
        let Some((tile, margin, half)) = self.shadow_tile(r, d, pale) else {
            return;
        };
        let reach = margin as f32 * self.px;
        let size = 2. * half as f32;
        // The tile's corner, or as much of it as half the box has room for.
        let run = |length: f32| (half as f32 * self.px).min(reach + length * 0.5);
        let (cw, ch) = (run(w), run(h));
        let columns = [
            (x - reach, cw, 0., cw / self.px),
            // One column stretched. It lies past the corner, where every
            // column is the same.
            (
                x - reach + cw,
                w + 2. * (reach - cw),
                cw / self.px - 0.5,
                1.,
            ),
            (x + w + reach - cw, cw, size - cw / self.px, cw / self.px),
        ];
        let rows = [
            (y - reach, ch, 0., ch / self.px),
            (
                y - reach + ch,
                h + 2. * (reach - ch),
                ch / self.px - 0.5,
                1.,
            ),
            (y + h + reach - ch, ch, size - ch / self.px, ch / self.px),
        ];
        for &(top, tall, v, vh) in &rows {
            for &(left, wide, u, uw) in &columns {
                if tall <= 0.01 || wide <= 0.01 {
                    continue;
                }
                unsafe {
                    self.rt.DrawBitmap(
                        &tile,
                        Some(&rect(left, top, wide, tall)),
                        opacity,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        Some(&rect(u, v, uw, vh)),
                    )
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cast(w: f32, h: f32, d: f32) -> (Image, usize) {
        let (r, _) = headless(8, 8).unwrap();
        let image = r
            .snapshot(w + 120., h + 120., 1., |c| c.shadow(60., 60., w, h, 14., d))
            .unwrap();
        let width = image.width as usize;
        (image, width)
    }
    /// The falloff runs one way, with no step a middle grey would show, on
    /// every side and at any size.
    #[test]
    fn a_shadow_falls_without_steps() {
        for (w, h) in [(300., 180.), (420., 60.), (44., 28.)] {
            let (image, width) = cast(w, h, 18.);
            let at = |x: usize, y: usize| image.pixels[(y * width + x) * 4 + 3] as i32;
            let (mx, my) = (60 + w as usize / 2, 60 + h as usize / 2);
            let below: Vec<_> = (60 + h as usize + 4..width.min(image.height as usize) - 1)
                .map(|y| at(mx, y))
                .collect();
            let left: Vec<_> = (0..56).rev().map(|x| at(x, my)).collect();
            for line in [below, left] {
                for pair in line.windows(2) {
                    // One level of grain, and never more than a few of slope.
                    assert!(pair[1] <= pair[0] + 1, "{w} {line:?}");
                    assert!(pair[0] - pair[1] <= 9, "{w} {line:?}");
                }
                assert_eq!(*line.last().unwrap(), 0, "{w}")
            }
            // Deeper below than above, and the same on both sides.
            assert!(at(mx, 60 + h as usize + 8) > at(mx, 52) + 8);
            assert!((at(52, my) - at(width - 53, my)).abs() <= 1)
        }
    }
    #[test]
    fn a_shadow_joins_its_slices() {
        let (image, width) = cast(300., 180., 18.);
        let row = 60 + 180 + 6;
        let line: Vec<_> = (120..300)
            .map(|x| image.pixels[(row * width + x) * 4 + 3] as i32)
            .collect();
        let (low, high) = (line.iter().min().unwrap(), line.iter().max().unwrap());
        assert!(high - low <= 2, "{line:?}")
    }
}
