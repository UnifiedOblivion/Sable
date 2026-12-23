//! Two faces for the time: a dial with hands, and digits that turn over.
use super::board::{soft, unit, Inks};
use super::*;
use std::f32::consts::TAU;

/// The size of the face and the height of the points of a digit that turns
/// over, as shares of its height.
const FACE: f32 = 0.72;
const POINTS: f32 = 0.86;

/// A round clock face about (x, y).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dial {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    /// Seconds since midnight. A whole number ticks and a part of one sweeps.
    pub time: f32,
    /// Whether it has a second hand. Without one it changes once a minute.
    pub seconds: bool,
}
impl Dial {
    /// The turn of the hour, the minute and the second hand, as shares of
    /// the way round.
    fn hands(&self) -> [f32; 3] {
        let t = if self.time.is_finite() { self.time } else { 0. };
        // Without a second hand the minute hand stands on its minute.
        let t = if self.seconds {
            t
        } else {
            (t / 60.).floor() * 60.
        };
        [43200., 3600., 60.].map(|whole| (t / whole).rem_euclid(1.))
    }
}
fn toward(turn: f32, far: f32) -> (f32, f32) {
    let (sin, cos) = (turn * TAU).sin_cos();
    (sin * far, -cos * far)
}
impl Canvas<'_> {
    /// A clock with hands, from 28 px across. Sable lights the ticks near
    /// the lamp and casts the hands' shadow, Dither lights a point for every
    /// minute gone, and Focus keeps four ticks and two lines.
    pub fn dial(&self, d: Dial, hue: u32, p: Palette) {
        if !(d.r > 6. && d.r.is_finite()) {
            return;
        }
        let ink = Inks::of(p, hue);
        let [hour, minute, second] = d.hands();
        let far = d.r + 2.;
        self.board((d.x - far, d.y - far, far * 2., far * 2.), 1., |b| {
            let (at, r) = (b.at(d.x, d.y), d.r * b.k);
            let small = d.r < 24.;
            let from = |(u, v): (f32, f32)| (at.0 + u, at.1 + v);
            match p.style {
                InterfaceStyle::Dither => {
                    let side = b.px(if small { 1. } else { 2. });
                    // Sixty points round the rim, or twelve where it is small.
                    let count = if d.r < 30. { 12 } else { 60 };
                    let gone = minute * count as f32;
                    for i in 0..count {
                        let (u, v) = from(toward(i as f32 / count as f32, r - side as f32));
                        let (u, v) = (u - side as f32 / 2., v - side as f32 / 2.);
                        let lit = i as f32 <= gone;
                        let fifth = i % (count / 12) == 0;
                        let color = if lit { hue } else { ink.ink };
                        let wait = ink.wait * if fifth { 3.4 } else { 1.6 };
                        let a = if lit { 1. } else { wait };
                        b.block(u.round() as i32, v.round() as i32, side, side, color, a)
                    }
                    // A hand is a run of points, the last one the brightest.
                    let mut hand = |turn: f32, long: f32, color: u32| {
                        let step = side as f32 + b.k.round().max(1.);
                        let count = (r * long / step) as usize;
                        for n in 1..=count {
                            let (u, v) = from(toward(turn, n as f32 * step));
                            let (u, v) = (u - side as f32 / 2., v - side as f32 / 2.);
                            let a = 0.6 + 0.4 * n as f32 / count as f32;
                            b.block(u.round() as i32, v.round() as i32, side, side, color, a)
                        }
                    };
                    hand(hour, 0.46, ink.ink);
                    hand(minute, 0.74, ink.ink);
                    if d.seconds {
                        hand(second, 0.8, hue)
                    }
                    let (u, v) = from((-side as f32 / 2., -side as f32 / 2.));
                    b.block(u.round() as i32, v.round() as i32, side, side, ink.hot, 1.)
                }
                style => {
                    let sable = style == InterfaceStyle::Sable;
                    let thin = b.k.max(1.);
                    if sable && ink.glow {
                        // A shallow bowl: the lamp on its near wall.
                        b.band(at, r / 2., r, |turn, off| {
                            let lamp = 0.5 + 0.5 * ((turn + 0.125) * TAU).cos();
                            let out = off / r + 0.5;
                            (ink.ink, 0.02 + 0.11 * out * out * out * lamp)
                        })
                    }
                    if !sable {
                        b.band(at, r - thin, thin, |_, _| (ink.ink, 0.3))
                    }
                    let ticks = match (sable, small) {
                        (true, false) => 60,
                        (true, true) => 12,
                        _ => 4,
                    };
                    for i in 0..ticks {
                        let turn = i as f32 / ticks as f32;
                        let hourly = i % (ticks / 12).max(1) == 0;
                        let long = if hourly { 0.13 } else { 0.055 } * r;
                        let edge = r - if sable { thin } else { 3. * thin };
                        let lamp = 0.5 + 0.5 * ((turn + 0.125) * TAU).cos();
                        let a = match (sable, hourly) {
                            (false, _) => 0.6,
                            (true, true) => 0.42 + 0.5 * lamp,
                            (true, false) => 0.12 + 0.24 * lamp,
                        };
                        let width = if hourly && sable { 1.5 } else { 1. } * thin;
                        let ends = (from(toward(turn, edge)), from(toward(turn, edge - long)));
                        b.line(ends.0, ends.1, width, ink.ink, a)
                    }
                    let (thick, fine) = if sable {
                        ((r * 0.075).max(2. * thin), (r * 0.055).max(1.6 * thin))
                    } else {
                        (1.8 * thin, 1.4 * thin)
                    };
                    let hands = [(hour, 0.5, thick), (minute, 0.76, fine)];
                    if sable && ink.glow {
                        // The hands stand clear of the face.
                        for (turn, long, width) in hands {
                            let (u, v) = from(toward(turn, r * long));
                            let drop = 1.3 * thin;
                            b.line((at.0, at.1 + drop), (u, v + drop), width, 0, 0.3)
                        }
                    }
                    for (turn, long, width) in hands {
                        b.line(at, from(toward(turn, r * long)), width, ink.ink, 0.96)
                    }
                    if d.seconds {
                        let color = if sable { hue } else { ink.ink };
                        let ends = (
                            from(toward(second + 0.5, r * 0.16)),
                            from(toward(second, r * 0.84)),
                        );
                        b.line(ends.0, ends.1, thin, color, if sable { 1. } else { 0.6 })
                    }
                    let hub = (r * 0.07).max(1.6 * thin);
                    b.dot(at.0, at.1, hub, if sable { hue } else { ink.ink }, 1.);
                    if sable && !small {
                        b.dot(at.0, at.1, hub * 0.42, ink.hot, 1.)
                    }
                }
            }
        })
    }

    /// The width of a digit, of a sign and of the space between two, in the
    /// style of the sheet. Only Sable has cards to make room for.
    fn flip_widths(&self, height: f32, p: Palette) -> (f32, f32, f32) {
        let gap = self.snap((height * 0.06).max(2.));
        match p.style {
            InterfaceStyle::Sable => (self.snap(height * 0.7), self.snap(height * 0.26), gap),
            InterfaceStyle::Dither => {
                let one = |t| self.matrix_width(t, height * POINTS);
                (
                    self.snap(one("0")),
                    self.snap(one(":")),
                    self.snap(one("0") / 5.),
                )
            }
            InterfaceStyle::Focus => {
                let one = |t| self.measure(t, height * FACE, 1 | TABULAR);
                (self.snap(one("0")), self.snap(one(":")), self.snap(1.))
            }
        }
    }
    /// How wide `flip` sets `text` at this height.
    pub fn flip_width(&self, text: &str, height: f32, p: Palette) -> f32 {
        let (digit, sign, gap) = self.flip_widths(height, p);
        let one = |c: char| if c.is_ascii_digit() { digit } else { sign };
        let sum: f32 = text.chars().map(|c| one(c) + gap).sum();
        (sum - gap).max(0.)
    }
    /// Digits that turn over, for a countdown or a large clock. A digit is a
    /// card in two leaves. With `from`, the cards whose digit differs are
    /// part of the way there: run `t` over about 0.5 s. In Dither the points
    /// change behind a line that falls, and in Focus the digit slides.
    /// Signs between the digits have no card.
    pub fn flip(
        &self,
        text: &str,
        from: Option<(&str, f32)>,
        (x, y): (f32, f32),
        height: f32,
        hue: u32,
        p: Palette,
    ) {
        let (card, mark, gap) = self.flip_widths(height, p);
        let from = from.filter(|(old, t)| *t < 1. && old.len() == text.len());
        let mut left = self.snap(x);
        let top = self.snap(y);
        for (at, sign) in text.char_indices() {
            let digit = sign.is_ascii_digit();
            let wide = if digit { card } else { mark };
            let now = &text[at..at + sign.len_utf8()];
            // The same bytes of the old reading, where they are a digit too.
            let was = from.and_then(|(old, t)| Some((old.get(at..at + sign.len_utf8())?, t)));
            let was = was.filter(|(old, _)| *old != now);
            let area = (left, top, wide, height);
            match p.style {
                InterfaceStyle::Sable => self.leaves(now, was, area, digit, p),
                InterfaceStyle::Dither => self.fallen(now, was, area, hue, p),
                InterfaceStyle::Focus => self.slid(now, was, area, p),
            }
            left += wide + gap
        }
    }
    /// One digit in the middle of its card.
    fn digit(&self, t: &str, (x, y, w, h): (f32, f32, f32, f32), ink: u32) {
        self.text_center(t, x - w, y + h * 0.5, w * 3., h * FACE, 1 | TABULAR, ink)
    }
    /// A card in two leaves. The upper one falls over the middle.
    fn leaves(
        &self,
        now: &str,
        was: Option<(&str, f32)>,
        area: (f32, f32, f32, f32),
        card: bool,
        p: Palette,
    ) {
        let (x, y, w, h) = area;
        // The card is drawn as it is on this sheet, and flips no colour.
        let _own = self.pale_scope(false);
        let ink = p.ink();
        if !card {
            return self.fade(0.6, || self.digit(now, area, ink));
        }
        let (half, r) = (self.snap(h / 2.), (h * 0.12).max(3.));
        let (high, low) = if p.light {
            ((0xffffff, 0.86), (0xf0f0f6, 0.86))
        } else {
            ((0xffffff, 0.115), (0xffffff, 0.075))
        };
        let leaf = |upper: bool, t: &str| {
            let (top, tall) = if upper {
                (y, half)
            } else {
                (y + half, h - half)
            };
            self.clip(x, top, w, tall, || {
                let (color, a) = if upper { high } else { low };
                self.fill(x, y, w, h, r, color, a);
                self.digit(t, area, ink)
            })
        };
        let (t, old) = was.map_or((1., now), |(old, t)| (unit(t), old));
        leaf(true, now);
        leaf(false, if t < 1. { old } else { now });
        if t < 1. {
            // Down to the middle as the old upper half, and on from it as
            // the new lower one. It gathers speed and lands softly.
            let fall = soft(t);
            let upper = fall < 0.5;
            let tall = (fall * 2. - 1.).abs().max(0.02);
            self.stretch(x + w / 2., y + half, 1., tall, || {
                let (top, high) = if upper {
                    (y, half)
                } else {
                    (y + half, h - half)
                };
                self.clip(x, top, w, high, || {
                    // The leaf hides what it passes over.
                    let back = if p.light { 0xf4f4f8 } else { 0x1b1b20 };
                    self.fill(x, y, w, h, r, back, 1.);
                    self.digit(if upper { old } else { now }, area, ink);
                    let shade = if p.light { 0.12 } else { 0.34 };
                    self.fill(x, y, w, h, r, 0, shade * (1. - tall))
                })
            })
        }
        let line = if p.light { (0x8a8a96, 0.5) } else { (0, 0.62) };
        self.fill(x, y + half - self.px / 2., w, self.px, 0., line.0, line.1);
        if !p.contrast {
            let stops = [
                (0., 0xffffff, 0.3),
                (0.4, 0xffffff, 0.06),
                (1., 0xffffff, 0.1),
            ];
            self.ring_linear(x, y, w, h, r, &stops, 1., self.px)
        }
    }
    /// Points that change behind a falling line, or the face where a point
    /// is too small.
    fn fallen(
        &self,
        now: &str,
        was: Option<(&str, f32)>,
        (x, y, w, h): (f32, f32, f32, f32),
        hue: u32,
        p: Palette,
    ) {
        let _own = self.pale_scope(p.light);
        let tall = h * POINTS;
        let (width, high) = (self.matrix_width(now, tall), self.matrix_height(tall));
        let left = self.snap(x + (w - width) / 2.);
        let top = self.snap(y + (h - high) / 2.);
        let set = |t: &str| self.matrix_text(t, left, top, tall, WHITE, None);
        let Some((old, t)) = was else {
            return set(now);
        };
        let line = self.snap(top + high * soft(t));
        self.clip(x - w, y, w * 3., line - y, || set(now));
        self.clip(x - w, line, w * 3., y + h - line, || set(old));
        if !p.contrast {
            self.fill(
                left,
                line,
                width,
                self.px,
                0.,
                hue,
                1. - (t * 2. - 1.).abs().powi(4),
            )
        }
    }
    /// A digit that leaves upward while the next comes from below.
    fn slid(&self, now: &str, was: Option<(&str, f32)>, area: (f32, f32, f32, f32), p: Palette) {
        let (x, y, w, h) = area;
        let _own = self.pale_scope(false);
        let Some((old, t)) = was else {
            return self.digit(now, area, p.ink());
        };
        let (t, far) = (soft(t), h * 0.18);
        self.fade(1. - t * 2.2, || {
            self.digit(old, (x, y - far * t, w, h), p.ink())
        });
        self.fade(t * 2.2 - 1.2, || {
            self.digit(now, (x, y + far * (1. - t), w, h), p.ink())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hands_point_at_the_time() {
        let dial = |time, seconds| {
            Dial {
                time,
                seconds,
                ..Default::default()
            }
            .hands()
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
        assert!(near(dial(3. * 3600., true), [0.25, 0., 0.]));
        assert!(near(dial(15. * 3600. + 1800., true), [3.5 / 12., 0.5, 0.]));
        assert!(near(dial(45., true), [45. / 43200., 45. / 3600., 0.75]));
        // Nothing moves between two minutes without a second hand.
        assert_eq!(dial(3601., false), dial(3659., false));
    }
    /// A turn starts as the old digit and ends as the new one, and only the
    /// digits that differ move.
    #[test]
    fn digits_turn_over() {
        let (r, _) = headless(8, 8).unwrap();
        for style in [
            InterfaceStyle::Sable,
            InterfaceStyle::Dither,
            InterfaceStyle::Focus,
        ] {
            let p = Palette {
                style,
                ..Palette::solid(0, 0)
            };
            let draw = |text: &str, from: Option<(&str, f32)>| {
                r.snapshot(120., 48., 2., |c| {
                    c.flip(text, from, (4., 4.), 40., VIOLET, p)
                })
                .unwrap()
                .pixels
            };
            let (old, new) = (draw("12", None), draw("13", None));
            assert_ne!(old, new);
            assert_eq!(draw("13", Some(("12", 1.))), new, "{style:?}");
            let half = draw("13", Some(("12", 0.4)));
            assert!(half != old && half != new, "{style:?}");
            // The first digit is the same in all three.
            let wide = std::cell::Cell::new(0);
            r.snapshot(8., 8., 2., |c| {
                wide.set(((4. + c.flip_width("1", 40., p)) * 2.) as usize)
            })
            .unwrap();
            let first = |image: &[u8]| -> Vec<u8> {
                let rows = image.as_chunks::<{ 240 * 4 }>().0.iter();
                rows.flat_map(|row| row[..wide.get() * 4].to_vec())
                    .collect()
            };
            assert!(first(&half) == first(&new), "{style:?}")
        }
    }
}
