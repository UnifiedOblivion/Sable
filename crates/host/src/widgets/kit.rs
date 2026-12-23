//! What every widget is laid out and drawn with: one margin, one set of type
//! sizes, one button. A face places things and never measures a colour.
use super::*;

/// A box: left, top, width and height.
pub type Box4 = (f32, f32, f32, f32);
/// The margin everything in a widget keeps from its edge.
pub const M: f32 = 16.;
/// Type sizes: a caption, a label, a line to read and a heading.
pub const TINY: f32 = 11.;
pub const LABEL: f32 = 12.;
pub const BODY: f32 = 13.;
pub const HEAD: f32 = 15.;
/// The heights figures come in. Each is a whole number of points tall.
const FIGURES: [f32; 10] = [14., 21., 28., 35., 42., 49., 63., 70., 77., 91.];
/// The height of a digit of the interface face, as a share of its size.
const DIGIT: f32 = 0.71;
/// Tint of something nearly full or wrong.
pub const ROSE: u32 = 0xe87c86;
pub const AMBER: u32 = 0xe9b45c;

/// A place in a widget that answers a click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub action: Action,
    pub at: Box4,
}
pub fn inside((x, y, w, h): Box4, px: f32, py: f32) -> bool {
    (x..x + w).contains(&px) && (y..y + h).contains(&py)
}

/// How a widget is laid out: its size, face and box, and the choices that
/// change where things go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub size: WidgetSize,
    pub face: usize,
    pub w: f32,
    pub h: f32,
    /// The radius of the sheet it lies on.
    pub r: f32,
    /// Large figures are lit points.
    pub matrix: bool,
}
impl Plan {
    pub fn small(&self) -> bool {
        self.size == WidgetSize::Small
    }
    pub fn medium(&self) -> bool {
        self.size == WidgetSize::Medium
    }
    pub fn large(&self) -> bool {
        self.size == WidgetSize::Large
    }
    /// The right edge of what is in it, the foot, and the room across.
    pub fn right(&self) -> f32 {
        self.w - M
    }
    pub fn foot(&self) -> f32 {
        self.h - M
    }
    pub fn room(&self) -> f32 {
        self.w - 2. * M
    }
}

/// Everything a face draws with for one frame.
#[derive(Clone, Copy)]
pub struct View<'a, 'b> {
    pub c: &'a Canvas<'b>,
    pub at: Plan,
    pub p: Palette,
    pub hue: u32,
    /// Seconds of the widget's own time, or none while it is still.
    pub phase: Option<f32>,
    pub over: &'a Hover<Action>,
    pub pressed: Option<Action>,
    pub spots: &'a [Spot],
    /// Where every word went, for the tests of the layout.
    #[cfg(test)]
    pub log: Option<&'a std::cell::RefCell<Vec<(Box4, String)>>>,
}
impl View<'_, '_> {
    pub fn quiet(&self) -> u32 {
        self.p.secondary_ink()
    }
    pub fn dither(&self) -> bool {
        self.p.style == InterfaceStyle::Dither
    }
    pub fn sable(&self) -> bool {
        self.p.style == InterfaceStyle::Sable
    }
    /// A point of a print that waits to be lit.
    pub fn waiting(&self) -> Tone {
        let pale = self.c.is_pale();
        Tone::new(
            if self.p.contrast { 0.3 } else { 0.12 },
            if pale { 0x30323c } else { 0x9a9ca8 },
        )
    }
    #[cfg(test)]
    pub fn note(&self, t: &str, at: Box4) {
        if let Some(log) = self.log {
            if !t.is_empty() && at.2 > 0. {
                log.borrow_mut().push((at, t.to_owned()))
            }
        }
    }
    /// A line of text about the height `y`, no wider than `w`.
    pub fn text(&self, t: &str, x: f32, y: f32, w: f32, (size, weight): (f32, u8), ink: u32) {
        if w < 4. {
            return;
        }
        self.c.text(t, x, y, w, size, weight, ink);
        #[cfg(test)]
        self.note(
            t,
            (
                x,
                y - size * 0.5,
                self.c.measure(t, size, weight).min(w),
                size,
            ),
        )
    }
    pub fn right(&self, t: &str, right: f32, y: f32, w: f32, (size, weight): (f32, u8), ink: u32) {
        if w < 4. {
            return;
        }
        self.c.text_right(t, right - w, y, w, size, weight, ink);
        #[cfg(test)]
        {
            let wide = self.c.measure(t, size, weight).min(w);
            self.note(t, (right - wide, y - size * 0.5, wide, size))
        }
    }
    pub fn centre(&self, t: &str, x: f32, y: f32, w: f32, (size, weight): (f32, u8), ink: u32) {
        self.c.text_center(t, x, y, w, size, weight, ink);
        #[cfg(test)]
        {
            let wide = self.c.measure(t, size, weight).min(w);
            self.note(t, (x + (w - wide) / 2., y - size * 0.5, wide, size))
        }
    }
    /// A paragraph of up to `lines` lines. The first is centred on `y`.
    pub fn lines(&self, t: &str, x: f32, y: f32, w: f32, size: f32, lines: u8) {
        // The layout stands a line's own leading above its middle.
        self.c.excerpt(t, x, y, w, size, lines, WHITE);
        #[cfg(test)]
        {
            let run = (self.c.measure(t, size, 0) / w).ceil().min(lines as f32);
            let one = size * 1.36;
            self.note(t, (x, y - size * 0.5, w, size + one * (run - 1.)))
        }
    }
    pub fn wide(&self, t: &str, (size, weight): (f32, u8)) -> f32 {
        self.c.measure(t, size, weight)
    }
    /// A name on the left and what it reads on the right of one line. The
    /// reading is whole and the name gives way.
    pub fn pair(&self, name: &str, reads: &str, y: f32) {
        let right = self.at.right();
        let wide = self
            .wide(reads, (LABEL, 1 | TABULAR))
            .min(self.at.room() * 0.6);
        self.right(
            reads,
            right,
            y,
            wide + 1.,
            (LABEL, 1 | TABULAR),
            self.quiet(),
        );
        self.text(name, M, y, right - M - wide - 12., (BODY, 1), WHITE);
    }
    /// How wide figures `height` tall are.
    pub fn figure_width(&self, t: &str, height: f32) -> f32 {
        if self.at.matrix {
            self.c.matrix_width(t, height)
        } else {
            self.c.measure(t, height / DIGIT, 1 | TABULAR)
        }
    }
    /// The tallest figures, up to `most`, in which `t` is no wider than `w`.
    pub fn fit(&self, t: &str, w: f32, most: f32) -> f32 {
        FIGURES
            .into_iter()
            .rev()
            .filter(|h| *h <= most)
            .find(|h| self.figure_width(t, *h) <= w)
            .unwrap_or(FIGURES[0])
    }
    /// Figures with their top at `top`: lit points where the look asks for
    /// them, else the interface face at the same height. Returns their right
    /// edge.
    pub fn figure(&self, t: &str, x: f32, top: f32, height: f32) -> f32 {
        let wide = self.figure_width(t, height);
        self.set_figure(t, x, top, height);
        #[cfg(test)]
        self.note(t, (x, top, wide, height));
        x + wide
    }
    fn set_figure(&self, t: &str, x: f32, top: f32, height: f32) {
        let c = self.c;
        if self.at.matrix {
            return c.matrix_text(t, c.snap(x), c.snap(top), height, WHITE, None);
        }
        let size = height / DIGIT;
        let wide = c.measure(t, size, 1 | TABULAR) + 2.;
        c.text(t, x, top + height / 2., wide, size, 1 | TABULAR, WHITE)
    }
    /// The radius of anything `inset` from the edge of the sheet.
    pub fn inner(&self, inset: f32) -> f32 {
        concentric(self.at.r, inset)
    }
    /// A share of something in the style of the sheet, along a line.
    pub fn bar(&self, (x, y, w, h): Box4, share: f32, hue: u32) {
        let (c, p) = (self.c, self.p);
        let share = share.clamp(0., 1.);
        if self.dither() {
            let pitch = c.grid(3.4);
            let cols = (w / pitch) as usize;
            let rows = ((h / pitch).round() as usize).max(1);
            let left = x + (w - cols as f32 * pitch) / 2.;
            let top = y + (h - rows as f32 * pitch) / 2.;
            let rest = if c.is_pale() { 0x30323c } else { 0x9a9ca8 };
            let head = share * cols as f32;
            return c.print(left, top, (cols, rows), pitch, 1., |i, _| {
                let on = (head - i as f32).clamp(0., 1.);
                let near = (i as f32 / head.max(1.)).min(1.);
                Tone::new(
                    (on * (0.42 + 0.58 * near * near)).max(0.1),
                    if on > 0.3 { hue } else { rest },
                )
            });
        }
        // Marks that grow brighter toward the reading, so its end is what
        // the eye finds.
        let marks = (w / 6.).round().max(1.) as usize;
        let pitch = w / marks as f32;
        let head = share * marks as f32;
        for i in 0..marks {
            let x = c.snap(x + i as f32 * pitch);
            let wide = (c.snap(pitch) - c.snap(2.)).max(c.px);
            let on = (head - i as f32).clamp(0., 1.);
            let near = (i as f32 / head.max(1.)).min(1.);
            c.fill(x, y, wide, h, 1.2, WHITE, 0.13 * (1. - on));
            if on > 0. {
                let light = if p.focus {
                    0.86
                } else {
                    0.5 + 0.5 * near * near
                };
                c.fill(x, y, wide, h, 1.2, hue, on * light)
            }
        }
    }
    /// A hairline between two parts of a widget.
    pub fn rule(&self, y: f32) {
        let c = self.c;
        c.fill(M, c.snap(y), self.at.room(), c.px, 0., WHITE, 0.12)
    }
    /// A flat plate set into the sheet, for a row or a group.
    pub fn plate(&self, (x, y, w, h): Box4, r: f32) {
        let c = self.c;
        c.fill(x, y, w, h, r, WHITE, 0.055);
        if self.p.contrast {
            c.ring(x, y, w, h, r, WHITE, 0.6, 1.)
        } else if !self.p.focus {
            c.ring(x, y, w, h, r, WHITE, 0.05, c.px)
        }
    }
    /// Light under the pointer on something that answers it.
    pub fn lit(&self, action: Action, (x, y, w, h): Box4, r: f32) {
        let t = self.over.amount(action);
        if t > 0. {
            let press = if self.pressed == Some(action) {
                1.5
            } else {
                1.
            };
            self.c.fill(x, y, w, h, r, WHITE, 0.075 * t * press);
            if !self.p.focus {
                self.c.ring(x, y, w, h, r, WHITE, 0.07 * t, self.c.px)
            }
        }
    }
    pub fn spot(&self, action: Action) -> Option<Box4> {
        self.spots.iter().find(|s| s.action == action).map(|s| s.at)
    }
    /// A round button. The first one of a widget is filled and the rest are
    /// quiet. It gives a little while it is held.
    pub fn round(&self, action: Action, glyph: Glyph, first: bool) {
        let Some((x, y, w, h)) = self.spot(action) else {
            return;
        };
        let (c, t) = (self.c, self.over.amount(action));
        let held = if self.pressed == Some(action) { 1. } else { 0. };
        let s = w.min(h) * (1. - 0.06 * held);
        let (x, y) = (x + (w - s) / 2., y + (h - s) / 2.);
        let r = c.pill(s);
        let mark = (s * 0.5).min(18.);
        let at = (x + (s - mark) / 2., y + (s - mark) / 2.);
        if first {
            c.fill(x, y, s, s, r, WHITE, 0.92 + 0.08 * t);
            c.glyph(glyph, at.0, at.1, mark, INK)
        } else {
            c.fill(x, y, s, s, r, WHITE, 0.07 + 0.06 * t + 0.04 * held);
            if self.p.contrast {
                c.ring(x, y, s, s, r, WHITE, 0.6, 1.)
            }
            c.glyph(glyph, at.0, at.1, mark, WHITE)
        }
    }
    /// A button with a word. `on` marks the one chosen of a few.
    pub fn chip(&self, action: Action, label: &str, glyph: Option<Glyph>, on: bool) {
        let Some((x, y, w, h)) = self.spot(action) else {
            return;
        };
        let (c, t) = (self.c, self.over.amount(action));
        let held = if self.pressed == Some(action) { 1. } else { 0. };
        let r = c.pill(h);
        if on {
            c.lozenge(
                Lozenge {
                    x,
                    y,
                    w,
                    h,
                    r,
                    press: held,
                    pull: (0., 0.),
                },
                self.hue,
                self.p,
            )
        } else {
            c.fill(x, y, w, h, r, WHITE, 0.055 + 0.055 * t + 0.04 * held);
            if self.p.contrast {
                c.ring(x, y, w, h, r, WHITE, 0.6, 1.)
            }
        }
        let type_ = (LABEL, 1 | TABULAR);
        let mark = if glyph.is_some() { 20. } else { 0. };
        let wide = self.wide(label, type_).min(w - mark - 12.);
        let left = x + (w - wide - mark) / 2.;
        if let Some(glyph) = glyph {
            c.glyph(glyph, left - 1., y + h / 2. - 8., 16., WHITE)
        }
        self.text(label, left + mark, y + h / 2., wide + 1., type_, WHITE)
    }
    /// The one thing to do here, with its mark and its word: `Start`.
    pub fn go(&self, action: Action, label: &str, glyph: Glyph) {
        let Some((x, y, w, h)) = self.spot(action) else {
            return;
        };
        let (c, t) = (self.c, self.over.amount(action));
        let held = if self.pressed == Some(action) { 1. } else { 0. };
        c.fill(x, y + held, w, h - held, c.pill(h), WHITE, 0.92 + 0.08 * t);
        let wide = self.wide(label, (BODY, 1));
        let left = x + (w - wide - 20.) / 2.;
        c.glyph(glyph, left - 1., y + h / 2. - 7., 14., INK);
        self.text(label, left + 18., y + h / 2., wide + 1., (BODY, 1), INK)
    }
    /// A widget with nothing to show: its mark, what is so, and what brings
    /// it back. Never an empty box.
    pub fn empty(&self, glyph: Glyph, says: &str, more: &str) {
        let (c, at) = (self.c, self.at);
        if at.small() {
            c.glyph(glyph, M, M, 24., self.quiet());
            return self.lines(says, M, at.foot() - 34., at.room(), BODY, 2);
        }
        let middle = at.h / 2.;
        if self.dither() && !self.p.contrast {
            // The grid is there, waiting.
            let pitch = c.grid(8.);
            let size = ((at.room() / pitch) as usize, 3);
            let left = M + (at.room() - size.0 as f32 * pitch) / 2.;
            let rest = self.waiting();
            c.print(left, middle + 38., size, pitch, 1., |_, _| {
                Tone::new(rest.light * 0.7, rest.color)
            })
        }
        c.glyph(glyph, at.w / 2. - 12., middle - 44., 24., self.quiet());
        self.centre(says, M, middle, at.room(), (BODY, 1), WHITE);
        self.centre(more, M, middle + 20., at.room(), (LABEL, 0), self.quiet())
    }
}

/// A large reading that changes in place. In points it scatters and forms
/// again; in the interface face the old one leaves as the new one arrives.
#[derive(Clone, Default)]
pub struct Reading {
    pub text: String,
    was: String,
    turn: Spring,
}
/// Seconds a changed reading takes to settle.
const TURN: f32 = 0.5;
impl Reading {
    /// Show another reading. One that is asked for before the last has half
    /// arrived takes its place in the same change.
    pub fn set(&mut self, text: &str) {
        if self.text == text {
            return;
        }
        if self.text.is_empty() {
            self.turn = Spring::new(1.)
        } else if self.turn.x >= 0.5 {
            std::mem::swap(&mut self.was, &mut self.text);
            self.turn = Spring::default()
        }
        self.text.clear();
        self.text.push_str(text)
    }
    /// Show it at once, for a count that changes too often to play.
    pub fn put(&mut self, text: &str) {
        self.text.clear();
        self.text.push_str(text);
        self.turn = Spring::new(1.)
    }
    pub fn update(&mut self, dt: f32, still: bool) -> bool {
        self.turn.fade(true, TURN, TURN, dt, still)
    }
    /// What it is leaving and how far it has come, for digits that turn.
    pub fn change(&self) -> Option<(&str, f32)> {
        (self.turn.x < 1. && !self.was.is_empty()).then_some((self.was.as_str(), self.turn.v))
    }
    /// Draw it with its top at `top`. Returns the right edge, which glides
    /// from the old reading's to the new one's.
    pub fn draw(&self, v: &View, x: f32, top: f32, height: f32) -> f32 {
        let now = v.figure_width(&self.text, height);
        let t = self.turn.x;
        if t >= 1. || self.was.is_empty() {
            return v.figure(&self.text, x, top, height);
        }
        let was = v.figure_width(&self.was, height);
        if v.at.matrix && v.c.points_fit(height) {
            // The points keep their own time, so they take it before easing.
            let from = Scatter {
                from: &self.was,
                t: self.turn.v,
                spark: v.hue,
            };
            let (x, top) = (v.c.snap(x), v.c.snap(top));
            v.c.matrix_text(&self.text, x, top, height, WHITE, Some(from))
        } else {
            v.c.fade(1. - (t * 2.).min(1.), || {
                v.set_figure(&self.was, x, top - 5. * t, height)
            });
            v.c.fade((t * 2. - 1.).max(0.), || {
                v.set_figure(&self.text, x, top + 5. * (1. - t), height)
            })
        }
        x + was + (now - was) * t
    }
}

/// A whole percentage without a String for each frame.
pub struct Percent([u8; 4], usize);
impl Percent {
    pub fn new(share: f32) -> Self {
        let n = (share.clamp(0., 1.) * 100.).round() as u8;
        let mut text = *b"100%";
        text[0] = b'0' + n / 100;
        text[1] = b'0' + n / 10 % 10;
        text[2] = b'0' + n % 10;
        let from = match n {
            100 => 0,
            10.. => 1,
            _ => 2,
        };
        Self(text, from)
    }
}
impl std::ops::Deref for Percent {
    type Target = str;
    fn deref(&self) -> &str {
        std::str::from_utf8(&self.0[self.1..]).unwrap_or("")
    }
}

/// A count up to 999 without a String for each frame, with a sign before it
/// where it is what is left over: `12`, `+3`.
pub struct Count([u8; 4], usize);
impl Count {
    pub fn new(n: usize) -> Self {
        let n = n.min(999);
        let digit = |d: usize| b'0' + (n / d % 10) as u8;
        let from = match n {
            0..10 => 3,
            10..100 => 2,
            _ => 1,
        };
        Self([b'+', digit(100), digit(10), digit(1)], from)
    }
    pub fn more(n: usize) -> Self {
        let Self(mut text, from) = Self::new(n);
        text[from - 1] = b'+';
        Self(text, from - 1)
    }
}
impl std::ops::Deref for Count {
    type Target = str;
    fn deref(&self) -> &str {
        std::str::from_utf8(&self.0[self.1..]).unwrap_or("")
    }
}

/// A line through a row of readings that never swings past one of them. Kept
/// as the slope at each, so every style can draw the same curve.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Curve {
    /// Shares of the box's height, nought at its foot.
    pub values: Vec<f32>,
    slopes: Vec<f32>,
}
impl Curve {
    pub fn new(values: Vec<f32>) -> Self {
        let n = values.len();
        let step = |i: usize| values[i + 1] - values[i];
        let slopes = (0..n)
            .map(|i| {
                if n < 2 {
                    0.
                } else if i == 0 {
                    step(0)
                } else if i == n - 1 {
                    step(n - 2)
                } else {
                    // Level at a peak, and between its neighbours elsewhere.
                    let (a, b) = (step(i - 1), step(i));
                    if a * b <= 0. {
                        0.
                    } else {
                        2. * a * b / (a + b)
                    }
                }
            })
            .collect();
        Self { values, slopes }
    }
    /// The height at `along`, nought to one across the box.
    pub fn at(&self, along: f32) -> f32 {
        let n = self.values.len();
        if n < 2 {
            return self.values.first().copied().unwrap_or(0.);
        }
        let along = along.clamp(0., 1.) * (n - 1) as f32;
        let i = (along as usize).min(n - 2);
        let t = along - i as f32;
        let (a, b) = (self.values[i], self.values[i + 1]);
        let (p, q) = (self.slopes[i], self.slopes[i + 1]);
        let (t2, t3) = (t * t, t * t * t);
        a * (2. * t3 - 3. * t2 + 1.)
            + p * (t3 - 2. * t2 + t)
            + b * (3. * t2 - 2. * t3)
            + q * (t3 - t2)
    }
    /// The curve in the box as a path from its first reading.
    pub fn path(&self, (x, y, w, h): Box4) -> ((f32, f32), Vec<render::Path>) {
        let n = self.values.len();
        let step = w / (n.max(2) - 1) as f32;
        let place = |i: usize, v: f32| (x + i as f32 * step, y + h * (1. - v));
        let from = place(0, self.values.first().copied().unwrap_or(0.));
        let path = (1..n)
            .map(|i| {
                let (a, b) = (
                    place(i - 1, self.values[i - 1] + self.slopes[i - 1] / 3.),
                    place(i, self.values[i] - self.slopes[i] / 3.),
                );
                let end = place(i, self.values[i]);
                render::Path::Curve(a.0 + step / 3., a.1, b.0 - step / 3., b.1, end.0, end.1)
            })
            .collect();
        (from, path)
    }
}

/// Shapes made once for one box and drawn until the data or the box changes.
#[derive(Default)]
pub struct Kept(std::cell::RefCell<Option<(Box4, Vec<Shape>)>>);
impl Kept {
    pub fn clear(&self) {
        *self.0.borrow_mut() = None
    }
    pub fn with(&self, at: Box4, build: impl FnOnce() -> Vec<Shape>, draw: impl FnOnce(&[Shape])) {
        let mut kept = self.0.borrow_mut();
        if kept.as_ref().is_none_or(|(old, _)| *old != at) {
            *kept = Some((at, build()))
        }
        if let Some((_, shapes)) = kept.as_ref() {
            draw(shapes)
        }
    }
}

/// The first line of a note, without the marks people start one with.
pub fn first_line(body: &str) -> &str {
    body.lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', ' ']))
        .find(|l| !l.is_empty())
        .unwrap_or("")
}
/// A length of time as people say it: `45m`, `1h 5m`.
pub fn length(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}
/// The same hue, lit: a dark picture has a dark accent, and white mixed into
/// that would only make it grey.
fn lifted(color: u32) -> u32 {
    let part = |shift: u32| (color >> shift & 255) as f32;
    let most = part(16).max(part(8)).max(part(0)).max(1.);
    let by = (216. / most).clamp(1., 3.);
    let part = |shift: u32| ((part(shift) * by).round() as u32) << shift;
    part(16) | part(8) | part(0)
}
/// The accent of a picture, brought to where a mark in it reads on the
/// sheet: 3:1 against the darkest or the palest the sheet can be.
pub fn readable(color: u32, p: Palette) -> u32 {
    let (ground, toward) = if p.light {
        (0xe4e6ee, 0x000000)
    } else {
        (0x1c1c20, 0xffffff)
    };
    let color = if p.light { color } else { lifted(color) };
    (0..=10)
        .map(|n| mix(color, toward, n as f32 * 0.08))
        .find(|c| accent::contrast(*c, ground) >= 3.2)
        .unwrap_or(toward)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_curve_passes_its_readings_and_never_swings_past_them() {
        let values = vec![0.2, 0.9, 0.9, 0.1, 0.4];
        let curve = Curve::new(values.clone());
        for (i, v) in values.iter().enumerate() {
            assert!((curve.at(i as f32 / 4.) - v).abs() < 1e-5)
        }
        for n in 0..=100 {
            assert!((0.099..=0.901).contains(&curve.at(n as f32 / 100.)), "{n}")
        }
        assert_eq!(Curve::new(vec![]).at(0.5), 0.);
        assert_eq!(Curve::new(vec![0.4]).at(0.9), 0.4);
        assert_eq!(curve.path((0., 0., 40., 10.)).1.len(), 4)
    }
    #[test]
    fn a_reading_changes_once_and_settles() {
        // The first reading of all simply stands there.
        let mut r = Reading::default();
        r.set("72°");
        assert!(!r.update(0.01, false));
        r.set("72°");
        assert!(!r.update(0.01, false));
        r.set("68°");
        assert!(r.update(0.1, false));
        // A third reading takes over the change under way.
        r.set("55°");
        assert_eq!((r.was.as_str(), r.text.as_str()), ("72°", "55°"));
        assert!(!r.update(TURN, false));
        r.set("60°");
        assert_eq!(r.was, "55°");
        assert!(!r.update(0., true));
    }
    #[test]
    fn shares_lengths_and_first_lines() {
        for (share, text) in [(0., "0%"), (0.07, "7%"), (0.86, "86%"), (1., "100%")] {
            assert_eq!(&*Percent::new(share), text)
        }
        for (m, text) in [(0, "0m"), (45, "45m"), (60, "1h"), (274, "4h 34m")] {
            assert_eq!(length(m), text)
        }
        assert_eq!(first_line("\n  ## Plan\nmore"), "Plan");
        assert_eq!(first_line(" - \n"), "");
    }
    #[test]
    fn a_pictures_colour_reads_on_either_sheet() {
        for color in [0x000000, 0xffffff, 0x203a90, 0xf6e84a, 0x808080] {
            for light in [false, true] {
                let p = Palette {
                    light,
                    ..Palette::solid(0, 0)
                };
                let ground = if light { 0xe4e6ee } else { 0x1c1c20 };
                assert!(
                    accent::contrast(readable(color, p), ground) >= 3.,
                    "{color:x}"
                )
            }
        }
    }
}
