//! Light printed along a shelf: one continuous halftone, bright where the
//! caller says something is, and thinning upwards everywhere.
//!
//! The grid is fixed to the canvas and never moves. Tone changes which marks
//! are there and how large they are, in sixteen steps, so a light that grows
//! arrives a mark at a time. The strip is printed into one small bitmap, and
//! only when a mark has changed.
use super::halftone::{Nib, Stamps};
use super::*;

const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const LEVELS: usize = 16;

/// What the light is at one place along the strip.
#[derive(Clone, Copy, Default)]
pub struct Shine {
    /// Nought to one: how high the light stands and how large its marks are.
    pub level: f32,
    /// The share of the second colour in it.
    pub accent: f32,
}
/// Where a light is printed, in the canvas's units: its two ends, the line
/// it stands on, and how high the brightest part may reach.
#[derive(Clone, Copy)]
pub struct Strip {
    pub left: f32,
    pub right: f32,
    pub foot: f32,
    pub height: f32,
}
#[derive(Default)]
pub(crate) struct Print {
    /// Coverage of one cell for each place in the print's tile and each
    /// level, `cell` pixels square.
    marks: Vec<u8>,
    cut: Option<(usize, DitherPattern)>,
    /// A column's level and colour step, as last printed.
    columns: Vec<(u8, u8)>,
    printed: Option<(usize, usize, u32, u32)>,
    pixels: Vec<u8>,
    bitmap: Option<(ID2D1Bitmap, u32, u32)>,
}
/// How much of a pixel a mark covers. `u` and `v` run over the cell from its
/// middle, in pixels.
fn cover(pattern: DitherPattern, odd: bool, (u, v): (f32, f32), cell: f32, tone: f32) -> f32 {
    match pattern {
        DitherPattern::Dots => cell * (0.15 + 0.29 * tone.sqrt()) + 0.5 - u.hypot(v),
        // One size of square. The threshold alone carries the tone.
        DitherPattern::Bayer => (cell * 0.5).round() * 0.5 + 0.5 - u.abs().max(v.abs()),
        DitherPattern::Lines => cell * (0.07 + 0.25 * tone) + 0.5 - v.abs(),
        DitherPattern::Weave => {
            let across = if odd { u + v } else { u - v } * std::f32::consts::FRAC_1_SQRT_2;
            cell * (0.06 + 0.2 * tone) + 0.5 - across.abs()
        }
        // Cut with the marks of every other field. See `stamped`.
        DitherPattern::Glyphs | DitherPattern::Cells => 0.,
    }
    .clamp(0., 1.)
}
/// The prints whose marks are drawn pixel by pixel and not by a formula.
fn stamped(pattern: DitherPattern) -> Option<Nib> {
    matches!(pattern, DitherPattern::Glyphs | DitherPattern::Cells).then(|| pattern.into())
}
impl Print {
    fn cut(&mut self, r: &Renderer, cell: usize, pattern: DitherPattern) {
        if self.cut == Some((cell, pattern)) {
            return;
        }
        self.cut = Some((cell, pattern));
        self.printed = None;
        self.marks.clear();
        // A small mark is also a faint one.
        let strength = |tone: f32| 0.26 + 0.74 * tone;
        if let Some(nib) = stamped(pattern) {
            let stamps = Stamps::cut(r, nib, cell);
            for place in 0..Stamps::variants(nib) {
                for level in 0..LEVELS {
                    let tone = strength(level as f32 / (LEVELS - 1) as f32);
                    let mark = stamps.stamp(place & 3, place >> 2, level + 1);
                    self.marks
                        .extend(mark.iter().map(|v| (*v as f32 * tone) as u8))
                }
            }
            return;
        }
        let half = (cell - 1) as f32 * 0.5;
        for odd in [false, true] {
            for level in 0..LEVELS {
                let tone = level as f32 / (LEVELS - 1) as f32;
                for i in 0..cell * cell {
                    let at = ((i % cell) as f32 - half, (i / cell) as f32 - half);
                    let cover = cover(pattern, odd, at, cell as f32, tone);
                    self.marks.push((cover * strength(tone) * 255.) as u8)
                }
            }
        }
    }
    /// Which set of marks the cell in this column and row is printed from.
    fn place(pattern: DitherPattern, col: usize, row: usize) -> usize {
        match stamped(pattern) {
            Some(nib) => Stamps::variant(nib, col, row),
            None => (col + row) & 1,
        }
    }
    /// The level of the mark `row` rows up in a column, or none.
    fn mark(level: u8, col: usize, row: usize, rows: usize, pattern: DitherPattern) -> usize {
        let rise = 1. - row as f32 / rows as f32;
        // The foot holds its tone. Each row above needs a brighter column.
        let tone = level as f32 / 255. * rise.powf(0.8) - (1. - rise) * 0.12;
        let step = (tone * LEVELS as f32) as i32;
        let gate = BAYER[(row & 3) << 2 | (col & 3)] as i32;
        let shows = match pattern {
            DitherPattern::Bayer => step * 5 / 4 > gate,
            // A continuous mark only drops out where it is all but gone.
            _ => step * 3 > gate,
        };
        if shows {
            (step as usize).min(LEVELS - 1)
        } else {
            0
        }
    }
}
impl Canvas<'_> {
    /// Print a light along a strip. `tone` is asked for the light at each
    /// column of the grid. `ink` is its colour at rest and `accent` the
    /// colour it takes on, both as given: a pale sheet passes its own.
    pub fn shelf_light(
        &self,
        strip: Strip,
        pattern: DitherPattern,
        (ink, accent): (u32, u32),
        strength: f32,
        tone: impl Fn(f32) -> Shine,
    ) {
        let opacity = (strength * unsafe { self.brush.GetOpacity() }).min(1.);
        // Three and a half units is four pixels at 100% and seven at 200%.
        let cell = ((3.5 / self.px).round() as usize).max(3);
        let pitch = cell as f32 * self.px;
        let rows = ((strip.height / pitch) as usize).clamp(1, 8);
        let first = (strip.left / pitch).ceil().max(0.) as usize;
        let last = (strip.right / pitch).floor().max(0.) as usize;
        if opacity <= 0. || last <= first {
            return;
        }
        let cols = last - first;
        let mut res = self.res.borrow_mut();
        let print = &mut res.print;
        print.cut(self.r, cell, pattern);
        let key = (first, rows, ink, accent);
        let mut same = print.printed == Some(key) && print.columns.len() == cols;
        print.columns.resize(cols, (0, 0));
        for (i, column) in print.columns.iter_mut().enumerate() {
            let tone = tone(((first + i) as f32 + 0.5) * pitch);
            let step = |v: f32, n: f32| ((v.clamp(0., 1.) * n).round() * (255. / n)) as u8;
            let next = (step(tone.level, 48.), step(tone.accent, 12.));
            same &= *column == next;
            *column = next
        }
        let (w, h) = ((cols * cell) as u32, (rows * cell) as u32);
        if !same {
            print.printed = Some(key);
            print.press(cols, rows, cell, first, pattern, (ink, accent));
            let room = print
                .bitmap
                .as_ref()
                .is_some_and(|(_, bw, bh)| *bw >= w && *bh == h);
            unsafe {
                if !room {
                    // Room to grow: a magnified row is wider every frame.
                    let wide = w.div_ceil(256) * 256;
                    let made = self.rt.CreateBitmap(
                        D2D_SIZE_U {
                            width: wide,
                            height: h,
                        },
                        None,
                        0,
                        &D2D1_BITMAP_PROPERTIES {
                            pixelFormat: props(1.).pixelFormat,
                            dpiX: 96.,
                            dpiY: 96.,
                        },
                    );
                    let Ok(made) = made else { return };
                    print.bitmap = Some((made, wide, h))
                }
                let Some((bitmap, ..)) = &print.bitmap else {
                    return;
                };
                let area = D2D_RECT_U {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                if bitmap
                    .CopyFromMemory(Some(&area), print.pixels.as_ptr().cast(), w * 4)
                    .is_err()
                {
                    print.printed = None;
                    return;
                }
            }
        }
        let Some((bitmap, ..)) = &print.bitmap else {
            return;
        };
        let foot = self.snap(strip.foot);
        unsafe {
            self.rt.DrawBitmap(
                bitmap,
                Some(&rect(
                    first as f32 * pitch,
                    foot - rows as f32 * pitch,
                    cols as f32 * pitch,
                    rows as f32 * pitch,
                )),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&rect(0., 0., w as f32, h as f32)),
            )
        }
    }
}
impl Print {
    /// Set every mark of the strip into its pixels.
    fn press(
        &mut self,
        cols: usize,
        rows: usize,
        cell: usize,
        first: usize,
        pattern: DitherPattern,
        (ink, accent): (u32, u32),
    ) {
        let width = cols * cell;
        self.pixels.clear();
        self.pixels.resize(width * rows * cell * 4, 0);
        for (i, &(level, share)) in self.columns.iter().enumerate() {
            let colour = mix(ink, accent, share as f32 / 255.);
            let [r, g, b] = [16, 8, 0].map(|s| colour >> s & 255);
            for row in 0..rows {
                // The grid is the canvas's, so a mark keeps its threshold
                // when the strip's end moves past it.
                let mark = Self::mark(level, first + i, row, rows, pattern);
                if mark == 0 {
                    continue;
                }
                let place = Self::place(pattern, first + i, row);
                let from = (place * LEVELS + mark) * cell * cell;
                let top = (rows - 1 - row) * cell;
                for y in 0..cell {
                    for x in 0..cell {
                        let a = self.marks[from + y * cell + x] as u32;
                        if a == 0 {
                            continue;
                        }
                        let at = ((top + y) * width + i * cell + x) * 4;
                        let tint = |c: u32| ((c * a + 127) / 255) as u8;
                        self.pixels[at..at + 4].copy_from_slice(&[
                            tint(b),
                            tint(g),
                            tint(r),
                            a as u8,
                        ])
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const STRIP: Strip = Strip {
        left: 10.,
        right: 210.,
        foot: 30.,
        height: 15.,
    };
    fn print(pattern: DitherPattern, scale: f32, right: f32, peak: f32) -> Image {
        let (r, _) = headless(8, 8).unwrap();
        r.snapshot(240., 40., scale, |c| {
            c.shelf_light(
                Strip { right, ..STRIP },
                pattern,
                (0xffffff, VIOLET),
                1.,
                |x| Shine {
                    level: 0.2 + peak * (1. - ((x - 100.) / 40.).powi(2)).max(0.),
                    accent: 0.,
                },
            )
        })
        .unwrap()
    }
    fn lit(image: &Image, from: usize, to: usize) -> u64 {
        image
            .pixels
            .chunks_exact(image.width as usize * 4)
            .flat_map(|row| row[from * 4..to * 4].iter().skip(3).step_by(4))
            .map(|a| u64::from(*a))
            .sum()
    }
    /// Every pattern prints a light that is brightest where it is asked to
    /// be, reaches the whole strip, and is not the same as another's.
    #[test]
    fn every_pattern_carries_the_tone() {
        for scale in [1., 1.25, 2.] {
            let mut seen: Vec<Image> = vec![];
            for &pattern in DitherPattern::ALL {
                let image = print(pattern, scale, 210., 0.7);
                let at = |x: f32| (x * scale) as usize;
                let (peak, edge) = (
                    lit(&image, at(80.), at(120.)),
                    lit(&image, at(160.), at(200.)),
                );
                assert!(edge > 0 && peak > edge * 3, "{pattern:?} {peak} {edge}");
                assert!(seen.iter().all(|other| other.pixels != image.pixels));
                seen.push(image)
            }
        }
    }
    /// The grid stays where it is while the strip grows, and a brighter
    /// light only ever adds to the marks already there.
    #[test]
    fn marks_never_move() {
        for &pattern in DitherPattern::ALL {
            let short = print(pattern, 1., 180., 0.4);
            let long = print(pattern, 1., 210., 0.4);
            let bright = print(pattern, 1., 180., 0.8);
            let width = short.width as usize;
            let marks = |image: &Image| image.pixels.as_chunks::<4>().0.to_vec();
            let (short, long, bright) = (marks(&short), marks(&long), marks(&bright));
            for (i, ((a, b), c)) in short.iter().zip(&long).zip(&bright).enumerate() {
                if i % width < 170 {
                    assert_eq!(a, b, "{pattern:?} {i}")
                }
                assert!(c[3] >= a[3], "{pattern:?} {i}")
            }
        }
    }
}
