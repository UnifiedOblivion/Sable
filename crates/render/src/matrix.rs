//! Figures made of points: a 5 × 7 face for clocks, temperatures and timers.
//!
//! Every digit is five points wide, so a reading keeps its width as it
//! counts. When a reading changes, the points that leave step away over the
//! grid and the ones that arrive step in. No point is ever between cells.
//!
//! A point has to be two pixels across to hold its own beside a word. Where
//! it would be less, everything here sets the interface face instead, in
//! figures of one width, and measures by it. No caller has to ask.
use super::halftone::{threshold, Nib};
use super::*;

/// Points in the height of a figure.
const TALL: usize = 7;
/// The smallest cell, in pixels, whose point is two pixels across. The third
/// is the space to the next.
const CELL: f32 = 3.;
/// The height of a digit of the interface face, as a share of its size.
const DIGIT: f32 = 0.71;
/// Cells a point may wander past the figures while they change.
const ROOM: usize = 2;
/// The most cells a changing reading is set in: about twelve figures.
const WIDE: usize = 80;

/// A figure as rows of points, five bits each, and its width.
fn figure(c: char) -> ([u8; TALL], usize) {
    let (rows, width) = match c {
        '0' => ([0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e], 5),
        // A flag and a foot, so it fills its width as the others do.
        '1' => ([0x04, 0x0c, 0x14, 0x04, 0x04, 0x04, 0x1f], 5),
        '2' => ([0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f], 5),
        '3' => ([0x0e, 0x11, 0x01, 0x0e, 0x01, 0x11, 0x0e], 5),
        // The stem stands at the edge. One column in, it reads as a flag.
        '4' => ([0x03, 0x05, 0x09, 0x11, 0x1f, 0x01, 0x01], 5),
        '5' => ([0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e], 5),
        '6' => ([0x0e, 0x11, 0x10, 0x1e, 0x11, 0x11, 0x0e], 5),
        // One slope and then a stem, down the middle.
        '7' => ([0x1f, 0x01, 0x01, 0x02, 0x04, 0x04, 0x04], 5),
        '8' => ([0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e], 5),
        '9' => ([0x0e, 0x11, 0x11, 0x0f, 0x01, 0x11, 0x0e], 5),
        'A' => ([0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11], 5),
        'C' => ([0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e], 5),
        'F' => ([0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10], 5),
        'M' => ([0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11], 5),
        'P' => ([0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10], 5),
        // The units of a length of time, on the line the figures stand on.
        'h' => ([0x08, 0x08, 0x08, 0x0e, 0x09, 0x09, 0x09], 4),
        'm' => ([0, 0, 0, 0x1e, 0x15, 0x15, 0x15], 5),
        's' => ([0, 0, 0, 0x07, 0x0c, 0x03, 0x0e], 4),
        'd' => ([0x01, 0x01, 0x01, 0x07, 0x09, 0x09, 0x07], 4),
        '%' => ([0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03], 5),
        '-' | '−' => ([0, 0, 0, 0x07, 0, 0, 0], 3),
        '+' => ([0, 0, 0x02, 0x07, 0x02, 0, 0], 3),
        // An odd run each way, so there is a middle for the ring to be round.
        '°' => ([0x02, 0x05, 0x02, 0, 0, 0, 0], 3),
        '/' => ([0x01, 0x01, 0x02, 0x02, 0x02, 0x04, 0x04], 3),
        ':' => ([0, 0, 0x01, 0, 0x01, 0, 0], 1),
        '.' | ',' => ([0, 0, 0, 0, 0, 0, 0x01], 1),
        ' ' => ([0; TALL], 2),
        // A dash of points, so an unknown sign is seen and not lost.
        _ => ([0, 0, 0, 0x0e, 0, 0, 0], 5),
    };
    (rows, width)
}
fn columns(text: &str) -> usize {
    text.chars()
        .map(|c| figure(c).1 + 1)
        .sum::<usize>()
        .saturating_sub(1)
}
/// Call `at` with the cell of every point of `text`.
fn points(text: &str, mut at: impl FnMut(usize, usize)) {
    let mut left = 0;
    for c in text.chars() {
        let (rows, width) = figure(c);
        for (j, row) in rows.into_iter().enumerate() {
            for i in 0..width {
                if row >> (width - 1 - i) & 1 == 1 {
                    at(left + i, j)
                }
            }
        }
        left += width + 1
    }
}
/// A reading on its way from another: what it was, how far it has come, and
/// the colour a point takes while it travels.
#[derive(Clone, Copy, Debug)]
pub struct Scatter<'a> {
    pub from: &'a str,
    /// Nought is the old reading, one the new.
    pub t: f32,
    pub spark: u32,
}
/// Where a point goes when it leaves its cell, and how early.
fn path(i: usize, j: usize, seed: u32) -> (f32, f32, f32) {
    let mut h = (i as u32).wrapping_mul(0x9e37_79b1) ^ (j as u32).wrapping_mul(0x85eb_ca77) ^ seed;
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 13;
    let turn = (h & 0xffff) as f32 / 65536. * std::f32::consts::TAU;
    // The grid's own threshold order says which point goes first.
    (turn.cos(), turn.sin(), threshold(i, j))
}

impl Canvas<'_> {
    /// The pitch of figures `height` tall: whole device pixels.
    fn figure_pitch(&self, height: f32) -> f32 {
        self.grid(height / TALL as f32)
    }
    /// Whether figures `height` tall are set in lit points here: each point is
    /// then at least two pixels across. Below that `matrix_text` sets the
    /// interface face. Ask only where the layout beside it should differ.
    pub fn points_fit(&self, height: f32) -> bool {
        (height / TALL as f32 / self.px).round() >= CELL
    }
    /// How wide `matrix_text` sets `text`. Digits are all one width.
    pub fn matrix_width(&self, text: &str, height: f32) -> f32 {
        if !self.points_fit(height) {
            return self.measure(text, height / DIGIT, 1 | TABULAR);
        }
        columns(text) as f32 * self.figure_pitch(height)
    }
    /// How tall figures asked for at `height` come out on the pixel grid.
    pub fn matrix_height(&self, height: f32) -> f32 {
        if !self.points_fit(height) {
            return height;
        }
        TALL as f32 * self.figure_pitch(height)
    }
    /// The interface face in the place of points too small to read.
    fn plain_figures(&self, text: &str, x: f32, y: f32, height: f32, color: u32) {
        let size = height / DIGIT;
        let width = self.measure(text, size, 1 | TABULAR) + 2.;
        self.text(text, x, y + height / 2., width, size, 1 | TABULAR, color)
    }
    /// Set `text` as lit points with its left upper corner at (x, y): digits,
    /// colon, degree, minus, percent, and the letters of a clock or a unit.
    /// With `from`, the reading is part of the way there from another. Where
    /// a point would be thinner than two pixels the interface face stands in.
    pub fn matrix_text(
        &self,
        text: &str,
        x: f32,
        y: f32,
        height: f32,
        color: u32,
        from: Option<Scatter>,
    ) {
        let from = from.filter(|s| s.t < 1. && s.from != text);
        if !self.points_fit(height) {
            // The old reading is gone before the new one is there.
            let t = from.map_or(1., |s| s.t.clamp(0., 1.));
            if let Some(s) = from {
                self.fade(1. - t * 2.2, || {
                    self.plain_figures(s.from, x, y, height, color)
                })
            }
            return self.fade(t * 2.2 - 1.2, || {
                self.plain_figures(text, x, y, height, color)
            });
        }
        let pitch = self.figure_pitch(height);
        let cols = columns(text).max(from.map_or(0, |s| columns(s.from)));
        if cols == 0 {
            return;
        }
        match from {
            Some(s) if cols + 2 * ROOM <= WIDE => self.scattered(text, x, y, pitch, color, s),
            Some(s) if s.t < 0.5 => self.figures(s.from, x, y, pitch, color),
            _ => self.figures(text, x, y, pitch, color),
        }
    }
    fn figures(&self, text: &str, x: f32, y: f32, pitch: f32, color: u32) {
        let cols = columns(text);
        let mut shape = [3u32; 5];
        // The reading itself is the key: four words hold its hash and size.
        for (k, b) in text.bytes().enumerate() {
            let word = &mut shape[1 + k % 4];
            *word = (*word ^ b as u32).wrapping_mul(0x0100_0193).rotate_left(5)
        }
        self.print_mask(
            Nib::figure(self.r.pattern()),
            (x + cols as f32 * pitch / 2., y + TALL as f32 * pitch / 2.),
            (cols, TALL),
            pitch,
            (color, 1.),
            &shape,
            |i, j| f32::from(u8::from(lit(text, i, j))),
        )
    }
    fn scattered(&self, text: &str, x: f32, y: f32, pitch: f32, color: u32, s: Scatter) {
        const HIGH: usize = TALL + 2 * ROOM;
        let t = s.t.clamp(0., 1.);
        let (ink, spark) = (self.tone(color), self.tone(s.spark));
        let cols = columns(text).max(columns(s.from)) + 2 * ROOM;
        let mut cells = [[Tone::NONE; WIDE]; HIGH];
        let mut put = |i: f32, j: f32, tone: Tone| {
            let (i, j) = (i.round() + ROOM as f32, j.round() + ROOM as f32);
            if i >= 0. && j >= 0. && (i as usize) < cols && (j as usize) < HIGH {
                let cell = &mut cells[j as usize][i as usize];
                *cell = tone.over(*cell)
            }
        };
        // How far a point has gone, `late` being its place in the order.
        let stage =
            |start: f32, late: f32, length: f32| ((t - start - late * 0.3) / length).clamp(0., 1.);
        points(s.from, |i, j| {
            let (dx, dy, late) = path(i, j, 7);
            let gone = stage(0., late, 0.4);
            if lit(text, i, j) {
                return;
            }
            let far = gone * gone * 3.4;
            put(
                i as f32 + dx * far,
                j as f32 + dy * far,
                Tone::new(1. - gone, mix(ink, spark, (gone * 5.).min(1.))),
            )
        });
        points(text, |i, j| {
            if lit(s.from, i, j) {
                // It stays where it is, and flickers as the others pass.
                let (.., late) = path(i, j, 7);
                let pass = 1. - (stage(0.12, late, 0.45) * 2. - 1.).abs();
                return put(
                    i as f32,
                    j as f32,
                    Tone::new(1. - 0.3 * pass, mix(ink, spark, pass * 0.8)),
                );
            }
            let (dx, dy, late) = path(i, j, 29);
            let come = stage(0.28, late, 0.42);
            let far = (1. - come) * (1. - come) * 3.4;
            put(
                i as f32 + dx * far,
                j as f32 + dy * far,
                Tone::new(come, mix(spark, ink, (come * 5. - 4.).max(0.))),
            )
        });
        self.print_with(
            Nib::figure(self.r.pattern()),
            x - ROOM as f32 * pitch,
            y - ROOM as f32 * pitch,
            (cols, HIGH),
            pitch,
            1.,
            |i, j| cells[j][i],
        )
    }
}
fn lit(text: &str, i: usize, j: usize) -> bool {
    let mut left = 0;
    for c in text.chars() {
        let (rows, width) = figure(c);
        if i < left {
            return false;
        }
        if i < left + width {
            return rows[j] >> (width - 1 - (i - left)) & 1 == 1;
        }
        left += width + 1
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    fn image(draw: impl FnOnce(&Canvas)) -> Vec<u8> {
        let (r, _) = headless(16, 16).unwrap();
        r.snapshot(220., 60., 1.5, draw).unwrap().pixels
    }
    #[test]
    fn figures_are_distinct_and_digits_share_a_width() {
        let signs = "0123456789ACFMPhmsd%-+°/:.";
        for (n, a) in signs.chars().enumerate() {
            assert!(figure(a).0.iter().any(|r| *r != 0), "{a}");
            assert!(signs
                .chars()
                .skip(n + 1)
                .all(|b| figure(a).0 != figure(b).0));
            // No row uses a point outside the figure.
            assert!(figure(a).0.iter().all(|r| r >> figure(a).1 == 0), "{a}")
        }
        assert!(('0'..='9').all(|d| columns(&d.to_string()) == 5));
        assert_eq!(columns("11:11"), columns("08:39"));
        assert_eq!(columns(""), 0);
        let mut seen = 0;
        points("20°", |i, j| {
            assert!(lit("20°", i, j));
            seen += 1
        });
        assert_eq!(
            seen,
            (0..16)
                .flat_map(|i| (0..7).map(move |j| (i, j)))
                .filter(|(i, j)| lit("20°", *i, *j))
                .count()
        );
    }
    /// The figures are set in one weight, and the signs between them stand
    /// about a middle point.
    #[test]
    fn figures_are_even_and_signs_are_centred() {
        let ink = |c| figure(c).0.iter().map(|r| r.count_ones()).sum::<u32>();
        for digit in '0'..='9' {
            let (rows, width) = figure(digit);
            assert!((11..=18).contains(&ink(digit)), "{digit} {}", ink(digit));
            // Every digit reaches both sides of its cell.
            let across = rows.iter().fold(0, |all, row| all | row);
            assert_eq!(across, 0x1f, "{digit} {width}");
            assert!(rows[0] != 0 && rows[6] != 0, "{digit}");
        }
        let mirrored =
            |row: u8, width: usize| (0..width).all(|i| row >> i & 1 == row >> (width - 1 - i) & 1);
        let colon = figure(':').0;
        assert!((0..TALL).all(|j| colon[j] == colon[TALL - 1 - j]));
        let (ring, width) = figure('°');
        assert!(ring[..3].iter().all(|row| mirrored(*row, width)));
        assert!(width == 3 && ring[0] == ring[2] && ring[1] & 2 == 0);
    }
    /// The lit figures are for points of two pixels and up. Below that the
    /// face is set in figures of one width, and is as heavy as a word.
    #[test]
    fn thin_points_give_way_to_the_interface_face() {
        let (r, _) = headless(8, 8).unwrap();
        for (scale, height, points) in [
            (1., 10., false),
            (1.25, 10., false),
            (1., 17., false),
            (1., 21., true),
            (2., 10., true),
            (2.5, 10., true),
        ] {
            let image = r
                .snapshot(120., 40., scale, |c| {
                    assert_eq!(c.points_fit(height), points, "{scale} {height}");
                    c.matrix_text("9:04", 4., 4., height, WHITE, None);
                    assert_eq!(
                        c.matrix_width("11:11", height),
                        c.matrix_width("08:39", height)
                    );
                    let tall = c.matrix_height(height);
                    assert!((tall - height).abs() < 3.6, "{tall}")
                })
                .unwrap();
            // The heaviest row of a digit is never a lone thin pixel.
            let bright = image.pixels.iter().skip(3).step_by(4).filter(|a| **a > 200);
            assert!(bright.count() as f32 > 60. * scale, "{scale} {height}")
        }
    }
    /// A change starts as the old reading, ends as the new one, and is
    /// neither on the way.
    #[test]
    fn a_reading_scatters_and_forms_again() {
        let set = |text: &'static str, from: Option<(&'static str, f32)>| {
            image(|c| {
                let from = from.map(|(from, t)| Scatter {
                    from,
                    t,
                    spark: 0xffa030,
                });
                c.matrix_text(text, 20., 12., 32., WHITE, from)
            })
        };
        let (old, new) = (set("19°", None), set("24°", None));
        assert!(old != new);
        assert!(set("24°", Some(("19°", 1.))) == new);
        assert!(set("24°", Some(("24°", 0.4))) == new);
        let half = set("24°", Some(("19°", 0.5)));
        assert!(half != old && half != new);
        // Something is always there: a reading never blinks out.
        for step in 0..=20 {
            let frame = set("24°", Some(("19°", step as f32 / 20.)));
            assert!(frame.iter().filter(|v| **v > 120).count() > 160, "{step}")
        }
    }
}
