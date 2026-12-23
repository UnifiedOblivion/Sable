//! A patch of pixels set by hand and drawn as one bitmap.
//!
//! A gauge or a figure of points is a few hundred small marks, each with a
//! light of its own. As shapes they would cost a call each, and an arc a new
//! geometry for every value. Set here they cost their area once, allocate
//! nothing when warm, and stand on the pixels of the display at any scale.
use super::halftone::{shade, Nib, Press, Seat, Stamps};
use super::*;

/// The colours a primitive is drawn in on one sheet. They are given to the
/// board as they are: it does not swap ink on a pale sheet, so this does.
#[derive(Clone, Copy)]
pub(crate) struct Inks {
    /// Words and values.
    pub ink: u32,
    pub hue: u32,
    /// The hue where its light is strongest: near white on a dark sheet, and
    /// deeper on a pale one, where white would be the absence of a mark.
    pub hot: u32,
    /// How strong a mark that waits is.
    pub wait: f32,
    /// Whether light may spread past the mark that makes it.
    pub glow: bool,
}
impl Inks {
    pub fn of(p: Palette, hue: u32) -> Self {
        Self {
            ink: p.ink(),
            hue,
            hot: if p.light {
                mix(hue, 0, 0.4)
            } else {
                mix(hue, 0xffffff, 0.84)
            },
            wait: match (p.contrast, p.light) {
                (true, _) => 0.42,
                (_, true) => 0.16,
                _ => 0.13,
            },
            glow: !p.contrast,
        }
    }
}
/// A share between nought and one. What is not a number is nought.
pub(crate) fn unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0., 1.)
    } else {
        0.
    }
}
/// The same share, slow at both ends.
pub(crate) fn soft(v: f32) -> f32 {
    let v = unit(v);
    v * v * (3. - 2. * v)
}
/// A number between nought and one that is always the same for `n`.
pub(crate) fn chance(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9e37_79b1) ^ 0x5bd1_e995;
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 65536.
}

/// The pixels of a patch, premultiplied, with a ruler from the canvas's
/// units. Every place and length handed to it is in device pixels.
pub(crate) struct Board<'a> {
    pixels: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    /// Device pixels in one unit of the canvas.
    pub k: f32,
    /// Where the canvas's own nought lies on the patch.
    origin: (f32, f32),
    /// The print in use, cut to this patch's grid. See `printed`.
    marks: Option<(&'a Stamps, Nib)>,
    /// The contrast theme it is set in, whose colours stand in for its own.
    theme: Option<ContrastTheme>,
}
impl Board<'_> {
    /// A place on the canvas as a place on the patch.
    pub fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.k + self.origin.0, y * self.k + self.origin.1)
    }
    /// A length on the canvas in whole pixels, and at least one.
    pub fn px(&self, length: f32) -> i32 {
        ((length * self.k).round() as i32).max(1)
    }
    /// The columns and rows of the print's grid that the patch has room for.
    pub fn cells(&self) -> (usize, usize) {
        let pitch = self.pitch();
        (self.w / pitch, self.h / pitch)
    }
    pub fn pitch(&self) -> usize {
        self.marks.map_or(1, |(stamps, _)| stamps.pitch())
    }
    /// The middle of a cell of the print's grid.
    pub fn middle(&self, i: usize, j: usize) -> (f32, f32) {
        let pitch = self.pitch() as f32;
        ((i as f32 + 0.5) * pitch, (j as f32 + 0.5) * pitch)
    }
    /// Print one cell of the grid with the mark in use.
    pub fn mark(&mut self, i: usize, j: usize, light: f32, color: u32, a: f32) {
        let Some((stamps, nib)) = self.marks else {
            return;
        };
        if light <= 0. || a <= 0. {
            return;
        }
        let pitch = stamps.pitch();
        let cover = stamps.stamp(i, j, Stamps::level(light));
        let a = a * Stamps::strength(nib, light);
        for (n, &v) in cover.iter().enumerate() {
            if v != 0 {
                let (x, y) = (i * pitch + n % pitch, j * pitch + n / pitch);
                self.over(x as i32, y as i32, color, a * v as f32 / 255.)
            }
        }
    }
    /// Light thrown along a line: full at its middle, long one way and
    /// narrow the other. `along` is the direction, one long.
    pub fn flare(
        &mut self,
        (x, y): (f32, f32),
        along: (f32, f32),
        (long, wide): (f32, f32),
        color: u32,
        a: f32,
    ) {
        let (left, top, right, foot) = self.about(x, y, long, long);
        for j in top..foot {
            for i in left..right {
                let light = streak((i as f32 + 0.5 - x, j as f32 + 0.5 - y), along, long, wide);
                self.over(i, j, color, a * light)
            }
        }
    }
    /// Lay a colour over one pixel.
    pub fn over(&mut self, i: i32, j: i32, color: u32, a: f32) {
        if i < 0 || j < 0 || i as usize >= self.w || j as usize >= self.h {
            return;
        }
        // Nothing at all, and what is not a number, leave the pixel be.
        let share = ((a * 256.) as u32).min(256);
        if share == 0 {
            return;
        }
        let color = self.theme.map_or(color, |t| t.stand_in(color));
        let under = &mut self.pixels[j as usize * self.w + i as usize];
        *under = shade(color | 0xff00_0000, share) + shade(*under, 256 - share)
    }
    /// A block of whole pixels.
    pub fn block(&mut self, i: i32, j: i32, w: i32, h: i32, color: u32, a: f32) {
        for y in j.max(0)..(j + h).min(self.h as i32) {
            for x in i.max(0)..(i + w).min(self.w as i32) {
                self.over(x, y, color, a)
            }
        }
    }
    /// The same block hollow, its wall one pixel: a cell that waits.
    pub fn hollow(&mut self, i: i32, j: i32, w: i32, h: i32, color: u32, a: f32) {
        for y in j..j + h {
            for x in i..i + w {
                if x == i || y == j || x == i + w - 1 || y == j + h - 1 {
                    self.over(x, y, color, a)
                }
            }
        }
    }
    /// The pixels about a place, as far as `reach` from it.
    fn about(&self, x: f32, y: f32, rx: f32, ry: f32) -> (i32, i32, i32, i32) {
        (
            ((x - rx).floor() as i32).max(0),
            ((y - ry).floor() as i32).max(0),
            ((x + rx).ceil() as i32).min(self.w as i32),
            ((y + ry).ceil() as i32).min(self.h as i32),
        )
    }
    /// A round point with a soft pixel at its edge.
    pub fn dot(&mut self, x: f32, y: f32, r: f32, color: u32, a: f32) {
        let (left, top, right, foot) = self.about(x, y, r + 0.5, r + 0.5);
        for j in top..foot {
            for i in left..right {
                let away = (i as f32 + 0.5 - x).hypot(j as f32 + 0.5 - y);
                self.over(i, j, color, a * (r + 0.5 - away).clamp(0., 1.).min(2. * r))
            }
        }
    }
    /// A soft pool of light, full in the middle and gone at its rim.
    pub fn glow(&mut self, x: f32, y: f32, rx: f32, ry: f32, color: u32, a: f32) {
        if rx <= 0. || ry <= 0. {
            return;
        }
        let (left, top, right, foot) = self.about(x, y, rx, ry);
        for j in top..foot {
            let v = (j as f32 + 0.5 - y) / ry;
            for i in left..right {
                let u = (i as f32 + 0.5 - x) / rx;
                let fall = (1. - u * u - v * v).max(0.);
                self.over(i, j, color, a * fall * fall)
            }
        }
    }
    /// A straight stroke with round ends.
    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: u32, a: f32) {
        let half = width / 2.;
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = (dx * dx + dy * dy).max(1e-6);
        let middle = ((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
        let (left, top, right, foot) = self.about(
            middle.0,
            middle.1,
            dx.abs() / 2. + half + 1.,
            dy.abs() / 2. + half + 1.,
        );
        for j in top..foot {
            for i in left..right {
                let (u, v) = (i as f32 + 0.5 - from.0, j as f32 + 0.5 - from.1);
                let t = ((u * dx + v * dy) / long).clamp(0., 1.);
                let away = (u - t * dx).hypot(v - t * dy);
                self.over(i, j, color, a * (half + 0.5 - away).clamp(0., 1.))
            }
        }
    }
    /// Every pixel of a band round a middle, with its share of the way round
    /// from the top, clockwise, and how much of it the band covers. `paint`
    /// answers with a colour and a strength.
    pub fn band(
        &mut self,
        (x, y): (f32, f32),
        r: f32,
        width: f32,
        mut paint: impl FnMut(f32, f32) -> (u32, f32),
    ) {
        let (outer, inner) = (r + width / 2. + 0.5, (r - width / 2. - 0.5).max(0.));
        let (left, top, right, foot) = self.about(x, y, outer, outer);
        for j in top..foot {
            let v = j as f32 + 0.5 - y;
            for i in left..right {
                let u = i as f32 + 0.5 - x;
                let square = u * u + v * v;
                if square >= outer * outer || square <= inner * inner {
                    continue;
                }
                let away = square.sqrt();
                let cover = (width / 2. + 0.5 - (away - r).abs()).clamp(0., 1.);
                let turn = u.atan2(-v) / std::f32::consts::TAU;
                let (color, a) = paint(turn.rem_euclid(1.), away - r);
                self.over(i, j, color, a * cover)
            }
        }
    }
}
/// How much light a streak has at a place measured from its middle.
pub(crate) fn streak((u, v): (f32, f32), along: (f32, f32), long: f32, wide: f32) -> f32 {
    let (t, n) = (u * along.0 + v * along.1, v * along.0 - u * along.1);
    let fall = (1. - (t / long).powi(2) - (n / wide).powi(2)).max(0.);
    fall * fall
}
impl Canvas<'_> {
    /// Set the pixels of a box by hand. The box is widened to whole pixels
    /// where it lands, so a surface that is growing in draws it at the size
    /// it has now and never stretches it.
    pub(crate) fn board(
        &self,
        area: (f32, f32, f32, f32),
        alpha: f32,
        draw: impl FnOnce(&mut Board),
    ) {
        self.boarded(area, alpha, None, draw)
    }
    /// The same with the print in use cut to cells of `pitch`, for `mark`.
    pub(crate) fn printed(
        &self,
        area: (f32, f32, f32, f32),
        alpha: f32,
        nib: Nib,
        pitch: f32,
        draw: impl FnOnce(&mut Board),
    ) {
        self.boarded(area, alpha, Some((nib, pitch)), draw)
    }
    fn boarded(
        &self,
        (x, y, w, h): (f32, f32, f32, f32),
        alpha: f32,
        print: Option<(Nib, f32)>,
        draw: impl FnOnce(&mut Board),
    ) {
        let m = self.matrix();
        let turned = m.M12.abs() + m.M21.abs() > 1e-4;
        let (k, dx, dy) = if turned {
            (1. / self.px, 0., 0.)
        } else {
            (m.M11.abs() / self.px, m.M31 / self.px, m.M32 / self.px)
        };
        let (left, top) = ((x * k + dx).floor(), (y * k + dy).floor());
        let size = (
            ((x + w) * k + dx).ceil() - left,
            ((y + h) * k + dy).ceil() - top,
        );
        // Past this it is not a gauge but a mistake in a layout.
        if !(1. ..=4096.).contains(&size.0) || !(1. ..=4096.).contains(&size.1) || alpha <= 0. {
            return;
        }
        let (w, h) = (size.0 as usize, size.1 as usize);
        let mut press = self.r.press.borrow_mut();
        let cut = print.map(|(nib, pitch)| {
            let pitch = ((pitch * k).round() as usize).clamp(2, 64);
            (press.stamps(self.r, nib, pitch), nib)
        });
        let Press { stamps, board, .. } = &mut *press;
        board.clear();
        board.resize(w * h, 0);
        draw(&mut Board {
            pixels: board,
            w,
            h,
            k,
            origin: (dx - left, dy - top),
            marks: cut.map(|(at, nib)| (&stamps[at], nib)),
            theme: self.theme(),
        });
        let seat = Seat {
            x: left,
            y: top,
            pitch: 1,
            turned,
        };
        self.lay(&seat, (w, h), bytes(board), alpha)
    }
    /// Light with no fine detail in it, worked out in `cols` by `rows` places
    /// and drawn smoothly over the box. A tone's light is its opacity.
    pub(crate) fn wash_of(
        &self,
        (cols, rows): (usize, usize),
        (x, y, w, h): (f32, f32, f32, f32),
        mut tone: impl FnMut(usize, usize) -> Tone,
    ) {
        if cols == 0 || rows == 0 {
            return;
        }
        // One more each way, left clear, so the far edges blend with nothing.
        let size = (cols + 1, rows + 1);
        let mut press = self.r.press.borrow_mut();
        let board = &mut press.board;
        board.clear();
        board.resize(size.0 * size.1, 0);
        for (j, line) in board.chunks_exact_mut(size.0).take(rows).enumerate() {
            for (i, pixel) in line[..cols].iter_mut().enumerate() {
                let Tone { light, color } = tone(i, j);
                *pixel = shade(color | 0xff00_0000, ((light * 256.) as u32).min(256))
            }
        }
        if let Some(plate) = self.pressed(size, bytes(board)) {
            unsafe {
                self.rt.DrawBitmap(
                    &plate,
                    Some(&rect(x, y, w, h)),
                    self.brush.GetOpacity(),
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    Some(&rect(0., 0., cols as f32, rows as f32)),
                )
            }
        }
    }
}
/// The pixels of a board as the target keeps them: blue, green, red, alpha.
fn bytes(board: &[u32]) -> &[u8] {
    // Any four bytes are a pixel, and a byte needs no alignment.
    unsafe { std::slice::from_raw_parts(board.as_ptr().cast(), board.len() * 4) }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What is set on the board is what comes out, one to one, wherever the
    /// canvas has been moved to and whatever its scale.
    #[test]
    fn a_board_lands_on_its_own_pixels() {
        let (r, _) = headless(8, 8).unwrap();
        for scale in [1., 1.25, 1.5, 2.] {
            let image = r
                .snapshot(40., 30., scale, |c| {
                    c.local(5.3, 4.1, 1., || {
                        c.board((2., 2., 20., 12.), 1., |b| {
                            let (i, j) = b.at(6., 6.);
                            b.block(i as i32, j as i32, 3, 3, 0x40c080, 1.);
                            b.hollow(i as i32 + 5, j as i32, 4, 4, 0xffffff, 1.)
                        })
                    })
                })
                .unwrap();
            let lit = |v: [u8; 4]| {
                let pixels = image.pixels.as_chunks::<4>().0;
                pixels.iter().filter(|p| **p == v).count()
            };
            assert_eq!(lit([0x80, 0xc0, 0x40, 255]), 9, "{scale}");
            assert_eq!(lit([255; 4]), 12, "{scale}");
            assert_eq!(lit([0; 4]) + 21, image.pixels.len() / 4, "{scale}")
        }
    }
    #[test]
    fn a_band_starts_at_the_top_and_runs_clockwise() {
        let (r, _) = headless(8, 8).unwrap();
        let image = r
            .snapshot(40., 40., 1., |c| {
                c.board((0., 0., 40., 40.), 1., |b| {
                    b.band((20., 20.), 14., 4., |turn, _| {
                        (0xffffff, f32::from(u8::from(turn < 0.25)))
                    })
                })
            })
            .unwrap();
        let at = |x: usize, y: usize| image.pixels[(y * 40 + x) * 4 + 3];
        assert_eq!(
            (at(30, 10), at(9, 10), at(30, 30), at(9, 30)),
            (255, 0, 0, 0)
        );
    }
}
