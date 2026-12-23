//! Tone printed as marks on a fixed grid.
//!
//! A field is a small grid of cells, each with a brightness and a colour.
//! The brightness sets the size of the cell's mark and its strength together,
//! so a shape has volume without a gradient anywhere. The grid is whole
//! device pixels and never moves: only the tone under it does.
//!
//! A field is stamped into a pixel buffer and drawn as one bitmap, so its
//! cost follows its area and not its number of marks. A field of one colour
//! is kept as a mask, and costs one brush fill from then on.
use super::*;
use std::cell::Cell;

/// What one cell of a field prints.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tone {
    /// Nought prints nothing, one is the largest mark at full strength.
    pub light: f32,
    pub color: u32,
}
impl Tone {
    pub const NONE: Self = Self {
        light: 0.,
        color: 0,
    };
    pub fn new(light: f32, color: u32) -> Self {
        Self { light, color }
    }
    /// The brighter of two marks: one cell holds one of them.
    pub fn over(self, under: Self) -> Self {
        if self.light >= under.light {
            self
        } else {
            under
        }
    }
}

/// Sizes of mark from the smallest to the largest.
const LEVELS: usize = 16;
/// A field below this prints nothing: a lone faint point reads as dirt.
const FLOOR: f32 = 0.035;
/// The order the points of an 8 × 8 tile come on in, evenly spread at every
/// count. Drawn from the bits of the two coordinates.
pub(crate) const fn bayer(x: usize, y: usize) -> u8 {
    let (x, y) = (x & 7, y & 7);
    let q = x ^ y;
    let mut v = 0;
    let mut bit = 0;
    while bit < 3 {
        v = v << 2 | (q >> bit & 1) << 1 | (y >> bit & 1);
        bit += 1
    }
    v as u8
}
/// The same order as a share, nought to one.
pub(crate) fn threshold(x: usize, y: usize) -> f32 {
    (bayer(x, y) as f32 + 0.5) / 64.
}

/// What a cell is marked with: one of the prints, or a whole square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nib {
    Dots,
    Bayer,
    Lines,
    Weave,
    /// A hollow square that waits, or a filled one that is lit.
    Cells,
    /// A typed character, heavier with the light.
    Glyphs,
    /// One solid square a cell, for figures in the ordered print. A figure
    /// is read, so its points are never broken up.
    Square,
    /// The same with its corners taken off, for figures in the others.
    Round,
}
impl From<DitherPattern> for Nib {
    fn from(pattern: DitherPattern) -> Self {
        match pattern {
            DitherPattern::Dots => Self::Dots,
            DitherPattern::Bayer => Self::Bayer,
            DitherPattern::Lines => Self::Lines,
            DitherPattern::Weave => Self::Weave,
            DitherPattern::Glyphs => Self::Glyphs,
            DitherPattern::Cells => Self::Cells,
        }
    }
}
impl Nib {
    /// The nib for figures under a print. Strokes do not make a digit.
    pub(crate) fn figure(pattern: DitherPattern) -> Self {
        match pattern {
            DitherPattern::Bayer | DitherPattern::Cells => Self::Square,
            _ => Self::Round,
        }
    }
    /// The nib for a line or a ring one or two cells wide. A cell there is
    /// all of the shape there is, so the soft and the broken marks stand
    /// aside for whole ones.
    pub(crate) fn firm(pattern: DitherPattern) -> Self {
        match pattern {
            DitherPattern::Dots => Self::Round,
            DitherPattern::Bayer => Self::Square,
            _ => pattern.into(),
        }
    }
}

/// The typed print, and the smallest cell a character can be read in. Below
/// it a cell holds a mark of the same weight, set on whole pixels.
const TYPED: [&str; 9] = [".", ":", "-", "=", "+", "*", "%", "#", "@"];
const READ: usize = 8;
impl Renderer {
    /// The characters of the typed print, each cut from the mono face to a
    /// cell of `pitch` pixels as coverage, the lightest first.
    fn typed(&self, pitch: usize) -> Option<Vec<Vec<u8>>> {
        let (p, room) = (pitch as f32, pitch * 3);
        let wide = room * TYPED.len();
        let sheet = self
            .snapshot(wide as f32, room as f32, 1., |c| {
                for (i, sign) in TYPED.iter().enumerate() {
                    let left = (i * room) as f32;
                    c.text_center(sign, left, p * 1.5, room as f32, p * 1.3, 2, 0xffffff)
                }
            })
            .ok()?;
        let ink = |x: usize, y: usize| sheet.pixels[(y * wide + x) * 4 + 3];
        // Where the ink of a character starts and ends, across and down.
        let bounds = |i: usize| {
            let (mut from, mut to) = ((room, room), (0, 0));
            for (x, y) in (0..room * room).map(|k| (k % room, k / room)) {
                if ink(i * room + x, y) > 70 {
                    from = (from.0.min(x), from.1.min(y));
                    to = (to.0.max(x + 1), to.1.max(y + 1))
                }
            }
            (to.0 > from.0).then_some((from, to))
        };
        // Each is centred across by itself. All share one line, so they sit
        // as they do in type, with the tallest in the middle of the cell.
        let tall = bounds(TYPED.len() - 2)?;
        let top = ((tall.0 .1 + tall.1 .1) as f32 / 2. - p / 2.)
            .round()
            .max(0.) as usize;
        let mut set = Vec::with_capacity(TYPED.len());
        for i in 0..TYPED.len() {
            let (from, to) = bounds(i)?;
            let left = ((from.0 + to.0) as f32 / 2. - p / 2.).round().max(0.) as usize;
            let cell = |k: usize| ink(i * room + left + k % pitch, top + k / pitch);
            let most = (0..pitch * pitch).map(cell).max()?.max(1) as f32;
            // A stroke thinner than a pixel is still drawn at full strength.
            let full = |v: u8| ((v as f32 / most).powf(0.8) * 255.).round() as u8;
            set.push(
                (0..pitch * pitch)
                    .map(|k| full(cell(k)))
                    .collect::<Vec<_>>(),
            )
        }
        let weight = |mark: &Vec<u8>| mark.iter().map(|v| *v as u32).sum::<u32>();
        set.sort_by_key(weight);
        Some(set)
    }
}
/// Five marks that stand in for the characters where a cell is too small to
/// read one in: a point, a dash, a cross, a hash and a block. `at` runs from
/// the middle of the cell.
fn stroke(kind: usize, reach: i32, (x, y): (i32, i32)) -> bool {
    let (u, v) = (x.abs(), y.abs());
    let half = (reach + 1) / 2;
    match kind {
        0 => u + v == 0,
        1 => v == 0 && u <= half,
        2 => u.min(v) == 0 && u.max(v) <= reach,
        3 if reach > 1 => u == 1 || v == 1,
        _ => reach < 2 || u + v < 2 * reach,
    }
}

/// Every mark of one print at one size, as coverage. A print that is not
/// the same in every cell keeps a set for each place in its tile.
pub(crate) struct Stamps {
    nib: Nib,
    pitch: usize,
    cover: Vec<u8>,
}
impl Stamps {
    pub(crate) fn variants(nib: Nib) -> usize {
        match nib {
            Nib::Dots | Nib::Lines | Nib::Square | Nib::Round | Nib::Glyphs => 1,
            Nib::Weave => 2,
            Nib::Bayer | Nib::Cells => 16,
        }
    }
    pub(crate) fn variant(nib: Nib, i: usize, j: usize) -> usize {
        match nib {
            Nib::Dots | Nib::Lines | Nib::Square | Nib::Round | Nib::Glyphs => 0,
            Nib::Weave => (i + j) & 1,
            Nib::Bayer | Nib::Cells => (i & 3) | (j & 3) << 2,
        }
    }
    /// Cut a print. The characters come from the renderer's own type.
    pub(crate) fn cut(r: &Renderer, nib: Nib, pitch: usize) -> Self {
        let typed = (nib == Nib::Glyphs && pitch >= READ)
            .then(|| r.typed(pitch))
            .flatten();
        let Some(typed) = typed else {
            return Self::new(nib, pitch);
        };
        let mut cover = vec![0; pitch * pitch];
        for level in 1..=LEVELS {
            cover.extend(&typed[(level - 1) * typed.len() / LEVELS])
        }
        Self { nib, pitch, cover }
    }
    fn new(nib: Nib, pitch: usize) -> Self {
        let mut cover = Vec::with_capacity((LEVELS + 1) * Self::variants(nib) * pitch * pitch);
        for variant in 0..Self::variants(nib) {
            for level in 0..=LEVELS {
                for y in 0..pitch {
                    for x in 0..pitch {
                        let ink = Self::ink(nib, variant, level, pitch, x, y);
                        cover.push((ink.clamp(0., 1.) * 255.).round() as u8)
                    }
                }
            }
        }
        Self { nib, pitch, cover }
    }
    /// How much of the pixel at (x, y) of a cell its mark covers.
    fn ink(nib: Nib, variant: usize, level: usize, pitch: usize, x: usize, y: usize) -> f32 {
        if level == 0 {
            return 0.;
        }
        let tone = level as f32 / LEVELS as f32;
        let p = pitch as f32;
        let (dx, dy) = (x as f32 + 0.5 - p / 2., y as f32 + 0.5 - p / 2.);
        match nib {
            Nib::Dots => {
                // A small cell of an even width has no pixel in its middle.
                // Standing on one beside it keeps the dot from smearing over
                // four.
                let off = if pitch < 8 && pitch.is_multiple_of(2) {
                    0.5
                } else {
                    0.
                };
                let r = p * (0.16 + 0.27 * tone);
                (r + 0.5 - (dx + off).hypot(dy + off)).min(2. * r)
            }
            Nib::Square | Nib::Round => {
                let side = ((p * (0.3 + 0.48 * tone)).round() as usize).clamp(1, pitch - 1);
                let from = (pitch - side) / 2;
                let inside = |v: usize| (from..from + side).contains(&v);
                if !inside(x) || !inside(y) {
                    return 0.;
                }
                // Two pixels are too few to round.
                if nib == Nib::Square || side < 3 {
                    return 1.;
                }
                let (half, at) = (side as f32 / 2., |v: usize| (v - from) as f32 + 0.5);
                half + 0.36 - (at(x) - half).hypot(at(y) - half)
            }
            Nib::Lines => {
                let half = p * (0.07 + 0.33 * tone);
                (half + 0.5 - dy.abs()).min(2. * half)
            }
            Nib::Weave => {
                // One stroke from corner to corner. Neighbours along the
                // diagonal carry it on, and the cells between cross it.
                let along = if variant == 0 { dx - dy } else { dx + dy };
                let half = p * (0.05 + 0.27 * tone);
                (half + 0.5 - along.abs() / std::f32::consts::SQRT_2).min(2. * half)
            }
            Nib::Bayer => {
                // A coarse cell is divided again, so an ordered grid is as
                // fine as the other prints look.
                let n = if pitch >= 6 { 2 } else { 1 };
                let sub = pitch / n;
                let (sx, sy) = ((x / sub).min(n - 1), (y / sub).min(n - 1));
                let place = threshold((variant & 3) * n + sx, (variant >> 2) * n + sy);
                let gap = (sub as f32 * 0.3).round().max(1.) as usize;
                let side = (sub - gap).max(1);
                let inside = x - sx * sub < side && y - sy * sub < side;
                f32::from(u8::from(inside && tone > place))
            }
            Nib::Cells => {
                let side = pitch - ((p * 0.24).round() as usize).clamp(1, pitch - 1);
                let from = (pitch - side) / 2;
                let (u, v) = (x.wrapping_sub(from), y.wrapping_sub(from));
                if u >= side || v >= side {
                    return 0.;
                }
                // Each place in the tile fills at its own light, so a tone
                // is read from how many are full.
                if tone > 0.14 + 0.78 * threshold(variant & 3, variant >> 2) {
                    return 1.;
                }
                let wall = (side as f32 / 9.).round().max(1.) as usize;
                let edge = u.min(v).min(side - 1 - u).min(side - 1 - v);
                // Two pixels have no room for a hollow. They wait fainter.
                match side {
                    0..=2 => 0.34 + 0.2 * tone,
                    _ if edge < wall => 0.5 + 0.3 * tone,
                    _ => 0.,
                }
            }
            Nib::Glyphs => {
                let kind = (level - 1) * 5 / LEVELS;
                // Two or three pixels hold a point, a dash or a block.
                if pitch < 4 {
                    let (wide, tall) = [(1, 1), (2, 1), (2, 1), (2, 2), (2, 2)][kind];
                    return f32::from(u8::from(x < wide.min(pitch - 1) && y < tall.min(pitch - 1)));
                }
                // An odd run of pixels has a middle one for the strokes to
                // cross in. The rest of the cell is the space between.
                let reach = (pitch as i32 - 2) / 2;
                let middle = (pitch as i32 - 1) / 2;
                let at = (x as i32 - middle, y as i32 - middle);
                let inside = at.0.abs().max(at.1.abs()) <= reach;
                f32::from(u8::from(inside && stroke(kind, reach, at)))
            }
        }
    }
    pub(crate) fn pitch(&self) -> usize {
        self.pitch
    }
    /// The size of mark a light is printed with, and how strong it is.
    pub(crate) fn level(light: f32) -> usize {
        ((light.min(1.) * LEVELS as f32).round() as usize).clamp(1, LEVELS)
    }
    pub(crate) fn strength(nib: Nib, light: f32) -> f32 {
        let base = body(nib);
        base + (1. - base) * light.min(1.)
    }
    pub(crate) fn stamp(&self, i: usize, j: usize, level: usize) -> &[u8] {
        let area = self.pitch * self.pitch;
        let at = (Self::variant(self.nib, i, j) * (LEVELS + 1) + level) * area;
        &self.cover[at..at + area]
    }
}

/// The least of its strength a mark of each print is drawn at. An ordered
/// grid already says how bright it is by how many of its points are lit.
fn body(nib: Nib) -> f32 {
    match nib {
        Nib::Dots | Nib::Square | Nib::Round => 0.3,
        Nib::Lines | Nib::Weave => 0.34,
        Nib::Glyphs => 0.4,
        Nib::Bayer | Nib::Cells => 0.52,
    }
}

/// A byte as a share of 256, so that full stays full.
fn whole(c: u8) -> u32 {
    c as u32 + (c as u32 >> 7)
}
/// A pixel at `share` of 256 of its strength. Two channels go in each
/// multiply, since a field sets every one of its pixels on the CPU.
pub(crate) fn shade(pixel: u32, share: u32) -> u32 {
    const PAIR: u32 = 0x00ff_00ff;
    let (low, high) = ((pixel & PAIR) * share, ((pixel >> 8) & PAIR) * share);
    ((low >> 8) & PAIR) | (high & !PAIR)
}

/// The stamps and the buffer a field is set in. Kept by the renderer, so a
/// warm frame allocates nothing.
#[derive(Default)]
pub(crate) struct Press {
    pub(crate) stamps: Vec<Stamps>,
    pixels: Vec<u8>,
    /// The pixels a gauge or a figure of points is set in. See `board`.
    pub(crate) board: Vec<u32>,
}
/// More sizes than a desktop of mixed displays shows at once.
const SIZES: usize = 24;
impl Press {
    pub(crate) fn stamps(&mut self, r: &Renderer, nib: Nib, pitch: usize) -> usize {
        if let Some(at) = self
            .stamps
            .iter()
            .position(|s| s.nib == nib && s.pitch == pitch)
        {
            return at;
        }
        if self.stamps.len() >= SIZES {
            self.stamps.clear()
        }
        self.stamps.push(Stamps::cut(r, nib, pitch));
        self.stamps.len() - 1
    }
    /// Set a field in the buffer: one byte a pixel for a mask, four for a
    /// field in colour. Returns whether anything was printed.
    fn set(
        &mut self,
        r: &Renderer,
        nib: Nib,
        (cols, rows, pitch): (usize, usize, usize),
        colour: bool,
        mut tone: impl FnMut(usize, usize) -> Tone,
    ) -> bool {
        let at = self.stamps(r, nib, pitch);
        let bytes = if colour { 4 } else { 1 };
        let stride = cols * pitch * bytes;
        self.pixels.clear();
        self.pixels.resize(stride * rows * pitch, 0);
        let (stamps, base) = (&self.stamps[at], body(nib));
        let mut any = false;
        for (j, band) in self.pixels.chunks_exact_mut(stride * pitch).enumerate() {
            for i in 0..cols {
                let Tone { light, color } = tone(i, j);
                if light.is_nan() || light < FLOOR {
                    continue;
                }
                let light = light.min(1.);
                // Between two sizes, neighbours take turns, so a slow fall
                // of light has no steps in it.
                let turn = (threshold(i, j) - 0.5) * 4. * light * (1. - light) * 1.7;
                let level = ((light * LEVELS as f32 + turn).round() as usize).clamp(1, LEVELS);
                let alpha = ((base + (1. - base) * light) * 256.) as u32;
                any = true;
                let ink = shade(color | 0xff00_0000, alpha);
                for (line, cover) in band
                    .chunks_exact_mut(stride)
                    .zip(stamps.stamp(i, j, level).chunks_exact(pitch))
                {
                    let line = &mut line[i * pitch * bytes..][..pitch * bytes];
                    if colour {
                        for (pixel, &c) in line.as_chunks_mut::<4>().0.iter_mut().zip(cover) {
                            // Most of a cell is bare, or covered whole.
                            if c != 0 {
                                *pixel = shade(ink, whole(c)).to_le_bytes()
                            }
                        }
                    } else {
                        for (pixel, &c) in line.iter_mut().zip(cover) {
                            *pixel = (((ink >> 24) * whole(c)) >> 8) as u8
                        }
                    }
                }
            }
        }
        any
    }
}
/// The bitmaps of one render target: masks by what they show, and one plate
/// for each size of field in colour, to the next `ROOM` pixels.
#[derive(Default)]
pub(crate) struct Prints {
    masks: HashMap<u64, Option<ID2D1Bitmap>>,
    plates: Vec<((usize, usize), ID2D1Bitmap)>,
}
const MASKS: usize = 96;
const PLATES: usize = 12;
const ROOM: usize = 32;
impl Prints {
    pub(crate) fn clear(&mut self) {
        *self = Self::default()
    }
}

/// Where a field lands: its left upper corner and cell in device pixels.
pub(crate) struct Seat {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) pitch: usize,
    /// Set where the canvas is turned, and the field has to turn with it.
    pub(crate) turned: bool,
}
pub(crate) fn hash(parts: &[u32]) -> u64 {
    parts.iter().fold(0xcbf29ce484222325, |h, v| {
        (h ^ *v as u64).wrapping_mul(0x100000001b3)
    })
}

impl Renderer {
    /// Choose the mark every dithered light is printed with from here on.
    pub fn set_pattern(&self, pattern: DitherPattern) {
        self.pattern.set(pattern)
    }
    pub fn pattern(&self) -> DitherPattern {
        self.pattern.get()
    }
}
/// Puts the print back when a stretch drawn in another one ends.
pub struct PatternScope<'a>(&'a Cell<DitherPattern>, DitherPattern);
impl Drop for PatternScope<'_> {
    fn drop(&mut self) {
        self.0.set(self.1)
    }
}
impl Canvas<'_> {
    /// Print in `pattern` until the guard drops. Used for a surface or a
    /// preview that shows a print other than the one in use.
    pub fn pattern_scope(&self, pattern: DitherPattern) -> PatternScope<'_> {
        PatternScope(&self.r.pattern, self.r.pattern.replace(pattern))
    }
    pub(crate) fn matrix(&self) -> Matrix3x2 {
        let mut m = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut m) }
        m
    }
    /// The nearest whole-pixel cell to `pitch`, as it is drawn here.
    fn cell(&self, pitch: f32, scale: f32) -> usize {
        ((pitch * scale / self.px).round() as usize).clamp(2, 64)
    }
    /// The width of the cells `print` draws at rest for an asked `pitch`.
    /// Lay a field out by this and it fills its box.
    pub fn grid(&self, pitch: f32) -> f32 {
        self.cell(pitch, 1.) as f32 * self.px
    }
    /// Stand a field about the middle of its box. A card that is growing in
    /// moves the field by whole pixels and leaves its cells alone.
    fn seat(&self, middle: (f32, f32), (cols, rows): (usize, usize), pitch: f32) -> Seat {
        let m = self.matrix();
        let turned = m.M12.abs() + m.M21.abs() > 1e-4;
        let (x, y, scale) = if turned {
            (middle.0, middle.1, 1.)
        } else {
            (
                middle.0 * m.M11 + m.M31,
                middle.1 * m.M22 + m.M32,
                m.M11.abs(),
            )
        };
        let pitch = self.cell(pitch, scale);
        Seat {
            x: (x / self.px - (cols * pitch) as f32 / 2.).round(),
            y: (y / self.px - (rows * pitch) as f32 / 2.).round(),
            pitch,
            turned,
        }
    }
    /// Draw at whole pixels of the target, past the current transform.
    fn seated(&self, seat: &Seat, size: (usize, usize), draw: impl FnOnce(&D2D_RECT_F)) {
        let box_ = rect(
            seat.x * self.px,
            seat.y * self.px,
            size.0 as f32 * self.px,
            size.1 as f32 * self.px,
        );
        if seat.turned {
            return draw(&box_);
        }
        let old = self.matrix();
        self.transform(0., 0., 1.);
        draw(&box_);
        unsafe { self.rt.SetTransform(&old) }
    }
    pub(crate) fn plate_of(
        &self,
        w: usize,
        h: usize,
        format: DXGI_FORMAT,
        dpi: f32,
    ) -> Option<ID2D1Bitmap> {
        unsafe {
            self.rt
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: w as u32,
                        height: h as u32,
                    },
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: dpi,
                        dpiY: dpi,
                    },
                )
                .ok()
        }
    }
    /// Print a field of `cols` by `rows` cells from (x, y), each about
    /// `pitch` wide. Asked again on every draw, so the tone may move.
    pub fn print(
        &self,
        x: f32,
        y: f32,
        size: (usize, usize),
        pitch: f32,
        alpha: f32,
        tone: impl FnMut(usize, usize) -> Tone,
    ) {
        self.print_with(self.r.pattern.get().into(), x, y, size, pitch, alpha, tone)
    }
    pub(crate) fn print_with(
        &self,
        nib: Nib,
        x: f32,
        y: f32,
        (cols, rows): (usize, usize),
        pitch: f32,
        alpha: f32,
        mut tone: impl FnMut(usize, usize) -> Tone,
    ) {
        if cols == 0 || rows == 0 || alpha <= 0. {
            return;
        }
        let theme = self.theme();
        let tone = |i, j| {
            let Tone { light, color } = tone(i, j);
            let color = theme.map_or(color, |t| t.stand_in(color));
            Tone { light, color }
        };
        let half = self.grid(pitch) / 2.;
        let middle = (x + half * cols as f32, y + half * rows as f32);
        let seat = self.seat(middle, (cols, rows), pitch);
        let (w, h) = (cols * seat.pitch, rows * seat.pitch);
        let mut press = self.r.press.borrow_mut();
        if press.set(self.r, nib, (cols, rows, seat.pitch), true, tone) {
            self.lay(&seat, (w, h), &press.pixels, alpha)
        }
    }
    /// Draw `size` pixels set on the CPU, one to one at their seat. The
    /// bitmaps they pass through are kept with room to grow, so a field that
    /// changes size does not make one every frame.
    pub(crate) fn lay(&self, seat: &Seat, (w, h): (usize, usize), pixels: &[u8], alpha: f32) {
        let alpha = (alpha * unsafe { self.brush.GetOpacity() }).min(1.);
        if alpha <= 0. {
            return;
        }
        let Some(plate) = self.pressed((w, h), pixels) else {
            return;
        };
        self.seated(seat, (w, h), |to| unsafe {
            self.rt.DrawBitmap(
                &plate,
                Some(to),
                alpha,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&rect(0., 0., w as f32, h as f32)),
            )
        })
    }
    /// A kept bitmap with these pixels in its left upper corner.
    pub(crate) fn pressed(&self, (w, h): (usize, usize), pixels: &[u8]) -> Option<ID2D1Bitmap> {
        if pixels.len() < w * h * 4 {
            return None;
        }
        let room = (w.div_ceil(ROOM) * ROOM, h.div_ceil(ROOM) * ROOM);
        let kept = {
            let plates = &self.res.borrow().prints.plates;
            let kept = plates.iter().find(|p| p.0 == room);
            kept.map(|p| p.1.clone())
        };
        let plate = kept.or_else(|| {
            let plate = self.plate_of(room.0, room.1, DXGI_FORMAT_B8G8R8A8_UNORM, 96.)?;
            let plates = &mut self.res.borrow_mut().prints.plates;
            if plates.len() >= PLATES {
                plates.remove(0);
            }
            plates.push((room, plate.clone()));
            Some(plate)
        })?;
        let area = D2D_RECT_U {
            left: 0,
            top: 0,
            right: w as u32,
            bottom: h as u32,
        };
        // The bitmap takes exactly the pixels checked for above.
        unsafe { plate.CopyFromMemory(Some(&area), pixels.as_ptr().cast(), w as u32 * 4) }.ok()?;
        Some(plate)
    }
    /// Print a field that keeps its shape, in one colour that may change.
    /// The numbers in `shape` must say everything `light` goes by.
    pub(crate) fn print_mask(
        &self,
        nib: Nib,
        middle: (f32, f32),
        (cols, rows): (usize, usize),
        pitch: f32,
        (color, alpha): (u32, f32),
        shape: &[u32],
        mut light: impl FnMut(usize, usize) -> f32,
    ) {
        if cols == 0 || rows == 0 || alpha <= 0. {
            return;
        }
        let seat = self.seat(middle, (cols, rows), pitch);
        let (w, h) = (cols * seat.pitch, rows * seat.pitch);
        let key = hash(&[
            hash(shape) as u32,
            cols as u32,
            rows as u32,
            seat.pitch as u32,
            nib as u32,
        ]);
        let kept = self.res.borrow().prints.masks.get(&key).cloned();
        let mask = kept.unwrap_or_else(|| {
            let mut press = self.r.press.borrow_mut();
            let printed = press.set(self.r, nib, (cols, rows, seat.pitch), false, |i, j| {
                Tone::new(light(i, j), 0)
            });
            let mask = printed
                .then(|| self.plate_of(w, h, DXGI_FORMAT_A8_UNORM, 96. / self.px))
                .flatten()
                .filter(|m| unsafe {
                    m.CopyFromMemory(None, press.pixels.as_ptr().cast(), w as u32)
                        .is_ok()
                });
            let masks = &mut self.res.borrow_mut().prints.masks;
            if masks.len() >= MASKS {
                masks.clear()
            }
            masks.insert(key, mask.clone());
            mask
        });
        let Some(mask) = mask else { return };
        self.seated(&seat, (w, h), |to| unsafe {
            // A mask is filled pixel for pixel, which Direct2D allows only
            // with edge smoothing off. The marks carry their own.
            let old = self.rt.GetAntialiasMode();
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            self.rt.FillOpacityMask(
                &mask,
                self.ink(color, alpha.min(1.)),
                D2D1_OPACITY_MASK_CONTENT_GRAPHICS,
                Some(to),
                None,
            );
            self.rt.SetAntialiasMode(old)
        })
    }

    /// Light dissolving into a surface. It is full along the foot of the box
    /// at its middle and thins upward and toward both ends, where its points
    /// drop out one by one in the order of an 8 × 8 tile.
    pub fn dither_fade(&self, x: f32, y: f32, w: f32, h: f32, color: u32, strength: f32) {
        if strength <= 0. || w < 6. || h < 3. || self.theme().is_some() {
            return;
        }
        let pitch = 3.;
        let cell = self.grid(pitch);
        let (cols, rows) = ((w / cell) as usize, ((h / cell) as usize).clamp(1, 6));
        self.print_mask(
            self.r.pattern.get().into(),
            (x + w / 2., y + h - rows as f32 * cell / 2.),
            (cols, rows),
            pitch,
            (color, strength),
            &[1],
            |i, j| {
                let across = (i as f32 + 0.5) / cols as f32 * 2. - 1.;
                let falloff = (1. - across * across).max(0.).powf(0.7);
                let rise = (j as f32 + 1.) / rows as f32;
                let light = rise * falloff;
                if light < 0.14 || light < threshold(i, j) * 0.86 {
                    0.
                } else {
                    light
                }
            },
        )
    }

    /// A low ridge of light for unused space: bright along its crest, and
    /// sinking into the surface below it. It has no motion of its own.
    pub fn halftone(&self, x: f32, y: f32, w: f32, h: f32, color: u32, strength: f32) {
        use std::f32::consts::TAU;
        if strength <= 0. || w < 3. || h < 3. || self.theme().is_some() {
            return;
        }
        let pitch = 4.5_f32.max(w / 86.).max(h / 10.).min(w.min(h));
        let cell = self.grid(pitch);
        let (cols, rows) = (
            ((w / cell) as usize).max(1),
            ((h / cell).round() as usize).max(1),
        );
        self.print_mask(
            self.r.pattern.get().into(),
            (x + w / 2., y + h - rows as f32 * cell / 2.),
            (cols, rows),
            pitch,
            (color, strength * 0.56),
            &[2],
            |i, j| {
                let t = (i as f32 + 0.5) / cols as f32;
                let crest = 0.52 + 0.2 * (t * TAU - 1.).sin() + 0.18 * (t * TAU * 2. + 1.).cos();
                let top = (crest * rows as f32).max(1.);
                let up = (rows - j) as f32 - 0.5;
                // The cell the crest passes through is lit by its share.
                let edge = (top - up + 0.5).clamp(0., 1.);
                let deep = (up / top).min(1.);
                let ends = (t.min(1. - t) * 7.).min(1.);
                edge * (0.1 + 0.9 * deep * deep) * ends
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(image: &Image, x: usize, y: usize) -> u32 {
        let at = (y * image.width as usize + x) * 4;
        image.pixels[at..at + 3].iter().map(|v| *v as u32).sum()
    }
    #[test]
    fn the_order_of_a_tile_holds_every_place_once() {
        let mut seen = [false; 64];
        for y in 0..8 {
            for x in 0..8 {
                assert!(!std::mem::replace(&mut seen[bayer(x, y) as usize], true))
            }
        }
        // The first points on are far apart.
        assert_eq!((bayer(0, 0), bayer(4, 4)), (0, 1));
    }
    /// More light is a larger mark, in every print and at every size.
    #[test]
    fn marks_grow_with_their_tone() {
        let (r, _) = headless(8, 8).unwrap();
        for pattern in [
            Nib::Dots,
            Nib::Bayer,
            Nib::Lines,
            Nib::Weave,
            Nib::Square,
            Nib::Round,
            Nib::Cells,
            Nib::Glyphs,
        ] {
            for pitch in 2..12 {
                let s = Stamps::cut(&r, pattern, pitch);
                let ink = |level| -> u32 {
                    (0..4)
                        .flat_map(|j| (0..4).map(move |i| (i, j)))
                        .map(|(i, j)| s.stamp(i, j, level).iter().map(|v| *v as u32).sum::<u32>())
                        .sum()
                };
                assert_eq!(ink(0), 0);
                assert!((1..=LEVELS).all(|l| ink(l) >= ink(l - 1)), "{pattern:?}");
                // Two pixels hold one size of square with its gap.
                if !matches!(pattern, Nib::Square | Nib::Round | Nib::Glyphs) || pitch > 3 {
                    assert!(ink(LEVELS) > ink(LEVELS / 4), "{pattern:?} {pitch}")
                }
            }
        }
    }
    /// A cell is empty in the middle while it waits and whole once it is
    /// lit, on whole pixels with nothing half covered at its edge.
    #[test]
    fn cells_wait_hollow_and_light_whole() {
        for pitch in [4, 5, 6, 8, 11] {
            let s = Stamps::new(Nib::Cells, pitch);
            for place in 0..16 {
                let at = |level| s.stamp(place & 3, place >> 2, level);
                let middle = pitch / 2 * pitch + pitch / 2 - usize::from(pitch == 4) * (pitch + 1);
                assert_eq!(at(1)[middle], 0, "{pitch}");
                assert_eq!(at(LEVELS)[middle], 255, "{pitch}");
                // One strength in a mark: its edge is a pixel, not a blur.
                for level in [1, LEVELS] {
                    let mut seen: Vec<u8> = at(level).iter().copied().filter(|v| *v > 0).collect();
                    seen.dedup();
                    assert_eq!(seen.len(), 1, "{pitch} {level}")
                }
            }
        }
    }
    /// From eight pixels a cell holds a character of the mono face, and each
    /// one stands clear of its neighbours.
    #[test]
    fn typed_marks_are_characters_from_eight_pixels() {
        let (r, _) = headless(8, 8).unwrap();
        for pitch in [8, 10, 14, 18] {
            let set = r.typed(pitch).unwrap();
            assert_eq!(set.len(), TYPED.len());
            for mark in &set {
                assert!(mark.contains(&255), "{pitch}");
                // No character fills its cell from side to side.
                let full = |x: usize| (0..pitch).any(|y| mark[y * pitch + x] > 120);
                assert!(!(full(0) && full(pitch - 1)), "{pitch}")
            }
            assert!(set.windows(2).all(|pair| pair[0] != pair[1]))
        }
        assert_eq!(
            Stamps::cut(&r, Nib::Glyphs, 7).cover,
            Stamps::new(Nib::Glyphs, 7).cover
        );
    }
    /// The grid stays on whole pixels wherever the field is asked for, so
    /// the same marks come out at a fraction of a pixel away.
    #[test]
    fn a_field_never_leaves_the_pixel_grid() {
        let (r, _) = headless(96, 48).unwrap();
        for scale in [1., 1.25, 1.5, 2.] {
            let draw = |x: f32| {
                r.snapshot(96., 48., scale, |c| {
                    c.print(x, 6., (12, 5), 4., 1., |i, _| {
                        Tone::new((i + 1) as f32 / 12., WHITE)
                    })
                })
                .unwrap()
            };
            assert_eq!(draw(8.).pixels, draw(8. + 0.2 / scale).pixels);
            let image = draw(8.);
            // Coverage repeats exactly from cell to cell down a column.
            let cell = (4. * scale).round() as usize;
            let left = (0..image.width as usize)
                .find(|x| (0..image.height as usize).any(|y| lit(&image, *x, y) > 0))
                .unwrap();
            let column = |row: usize| -> Vec<u32> {
                (0..cell)
                    .map(|k| {
                        lit(
                            &image,
                            left + 11 * cell,
                            (6. * scale).round() as usize + row * cell + k,
                        )
                    })
                    .collect()
            };
            assert!((1..5).all(|row| column(row) == column(0)), "{scale}")
        }
    }
    /// Two fields of one size in one frame share a bitmap. The first must
    /// still show what it was given.
    #[test]
    fn fields_of_one_size_do_not_overwrite_each_other() {
        let (r, _) = headless(64, 32).unwrap();
        let image = r
            .snapshot(64., 32., 1., |c| {
                c.print(0., 0., (8, 8), 4., 1., |_, _| Tone::new(1., 0xff0000));
                c.print(32., 0., (8, 8), 4., 1., |_, _| Tone::new(1., 0x0000ff));
            })
            .unwrap();
        let at = |x: usize| &image.pixels[(18 * 64 + x) * 4..][..3];
        assert!(at(18)[2] > 200 && at(18)[0] == 0, "{:?}", at(18));
        assert!(at(50)[0] > 200 && at(50)[2] == 0, "{:?}", at(50));
    }
    #[test]
    fn each_print_is_its_own_and_carries_the_shared_fields() {
        let (r, _) = headless(200, 60).unwrap();
        let draw = |pattern| {
            r.set_pattern(pattern);
            r.snapshot(200., 60., 1., |c| {
                c.dither_fade(4., 4., 190., 18., WHITE, 0.9);
                c.halftone(4., 28., 190., 24., WHITE, 0.9)
            })
            .unwrap()
            .pixels
        };
        let all: Vec<_> = DitherPattern::ALL.iter().map(|p| draw(*p)).collect();
        for (i, one) in all.iter().enumerate() {
            assert!(one.iter().any(|v| *v > 60), "{i}");
            assert!(all[i + 1..].iter().all(|other| other != one), "{i}")
        }
        // A scope hands the print back.
        r.set_pattern(DitherPattern::Dots);
        r.snapshot(8., 8., 1., |c| {
            {
                let _weave = c.pattern_scope(DitherPattern::Weave);
                assert_eq!(r.pattern(), DitherPattern::Weave)
            }
            assert_eq!(r.pattern(), DitherPattern::Dots)
        })
        .unwrap();
    }
    /// `cargo test -p render --release -- --ignored --nocapture field_cost`
    #[test]
    #[ignore]
    fn field_cost() {
        let (r, bounds) = headless(500, 266).unwrap();
        for pattern in DitherPattern::ALL.iter().copied() {
            r.set_pattern(pattern);
            let mut cache = None;
            let mut time = |draw: &dyn Fn(&Canvas)| {
                let mut best = f64::MAX;
                for _ in 0..60 {
                    let t = std::time::Instant::now();
                    r.frame(&mut cache, bounds, 1.5, |c| draw(c)).unwrap();
                    best = best.min(t.elapsed().as_secs_f64() * 1e3)
                }
                best
            };
            let empty = time(&|_| {});
            let field = time(&|c| {
                c.print(0., 0., (60, 32), 4., 1., |i, j| {
                    Tone::new((i + j) as f32 / 92., 0xffa030)
                })
            });
            let fade = time(&|c| c.dither_fade(0., 0., 280., 18., WHITE, 0.8));
            println!(
                "{pattern:?}: 60x32 field {:.3} ms, kept fade {:.3} ms",
                field - empty,
                fade - empty
            )
        }
    }
}
