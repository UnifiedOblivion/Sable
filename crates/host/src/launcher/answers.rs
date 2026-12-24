//! What was asked, answered. The answer stands large on a card of its own,
//! with a drawing that says the same: a ring for a share, a rule for two
//! units, a dial for a time, a month for a day and a swatch for a colour.
//! Enter copies it, and three rows under the card do the rest.
use super::streamlined::ACTIONS;
use super::*;
use search::date::{Dated, Day};
use search::Measure;

/// What an answer is about, for the drawing beside it.
#[derive(Default)]
pub(super) enum Figure {
    #[default]
    Sum,
    /// A share of a whole, nought to one.
    Share(f32),
    Units(Measure),
    Time(crate::time_query::Conversion),
    Days(Dated),
    Colour(u32),
    Identifier,
}
/// The card, and the rows of actions under it.
const CARD: (f32, f32) = (72., 192.);
const ROWS: f32 = 276.;
const ROW: f32 = 44.;
/// The card's own margin, and the middle of the column its drawing is in,
/// from the right.
const PAD: f32 = 36.;
const ART: f32 = 110.;
/// A day in a month, and from one to the next.
const CELL: f32 = 12.;
const PITCH: f32 = 18.;
/// The word beside Enter, at the card's lower right.
const CHIP: (f32, f32) = (78., 34.);

/// What a colour can be copied as, in the order of its rows.
const COPIES: [(Action, &str); 3] = [
    (Action::Hex, "Ctrl C"),
    (Action::Rgb, "Enter"),
    (Action::Hsl, "Ctrl Shift C"),
];
fn today() -> Option<Day> {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Day::new(t.wYear.into(), t.wMonth.into(), t.wDay.into())
}
/// A sum as it is written by hand.
fn written(query: &str) -> String {
    query.trim().replace('*', "×").replace('/', "÷")
}
impl Launcher {
    /// Work out what was typed, if it asks something.
    pub(super) fn work_out(&mut self) {
        self.figure = Figure::Sum;
        self.answer = None;
        if self.pinning.is_some() || self.category != SearchCategory::All {
            return;
        }
        let query = self.query.trim();
        if query.eq_ignore_ascii_case("uuid") {
            self.answer = search::uuid_answer();
            self.figure = Figure::Identifier;
            return;
        }
        self.answer = search::evaluate(query);
        if let Some(answer) = &self.answer {
            self.figure = if let Some(rgb) = answer.rgb {
                Figure::Colour(rgb)
            } else if let Some(m) = search::measure(query) {
                Figure::Units(m)
            } else {
                search::share(query).map_or(Figure::Sum, Figure::Share)
            };
            return;
        }
        let half_day = self.prefs.clock_format == ClockFormat::Hour12;
        if let Some(t) = crate::time_query::convert(query, half_day) {
            self.answer = Some(Answer {
                text: t.1.clock.as_str().try_into().expect("short clock"),
                rgb: None,
            });
            self.figure = Figure::Time(t)
        } else if let Some(d) = today().and_then(|day| search::date::date(query, day)) {
            self.answer = d.answer();
            self.figure = Figure::Days(d)
        }
    }
    /// The answer has the whole panel, and nothing stands beside it. The
    /// Classic layout keeps its list of a few values for the rest.
    pub(super) fn full_answer(&self) -> bool {
        let drawn = matches!(self.figure, Figure::Time(_) | Figure::Days(_));
        self.answer.is_some() && (self.streamlined() || drawn)
    }
    pub(super) fn result_hit(&self, x: f32, y: f32) -> Option<Hit> {
        if !(12. ..self.width() - 12.).contains(&x) {
            return None;
        }
        if (CARD.0..CARD.0 + CARD.1).contains(&y) {
            return Some(Hit::Answer);
        }
        if (ROWS..ROWS + 3. * ROW).contains(&y) {
            let at = ((y - ROWS) / ROW) as usize;
            return Some(Hit::Button(match self.figure {
                Figure::Colour(_) => COPIES[at].0,
                _ => ACTIONS[at].0,
            }));
        }
        None
    }
    /// The card and its rows.
    pub(super) fn result(&self, c: &Canvas, a: &Answer, p: Palette) {
        let (w, muted) = (self.width(), p.secondary_ink());
        self.answer_card(c, p);
        match &self.figure {
            Figure::Sum => self.sum(c, a, None, p),
            Figure::Share(share) => self.sum(c, a, Some(*share), p),
            Figure::Units(m) => self.units(c, a, m, p),
            Figure::Time(t) => self.zones(c, t, p),
            Figure::Days(d) => self.days(c, a, d, p),
            Figure::Colour(rgb) => self.swatch(c, a, *rgb, p),
            Figure::Identifier => self.identifier(c, a, p),
        }
        self.copy_chip(c, p);
        for at in 0..3 {
            let mid = ROWS + ROW * (at as f32 + 0.5);
            let (act, icon, keys) = match self.figure {
                Figure::Colour(_) => (COPIES[at].0, Glyph::Copy, COPIES[at].1),
                _ => (ACTIONS[at].0, ACTIONS[at].1, ACTIONS[at].3),
            };
            let hit = Hit::Button(act);
            let held = f32::from(self.pressed == Some(hit)) * 0.8;
            let r = self.plate_radius(c, p);
            let hot = self.hover.amount(hit) + held;
            c.wash(12., mid - 20., w - 24., 40., r, hot);
            c.glyph(icon, 38., mid - 10., 20., muted);
            let caps = keycaps(c, w - 26., mid - 10., keys);
            if let Figure::Colour(rgb) = self.figure {
                let name = ["HEX", "RGB", "HSL"][at];
                c.text(name, 86., mid, 60., 12.5, 1, muted);
                let value = &colors(rgb)[at];
                c.text(value, 146., mid, caps - 158., 14.5, 1 | TABULAR, WHITE);
            } else {
                c.text(ACTIONS[at].2, 86., mid, caps - 98., 14.5, 1, WHITE);
            }
        }
    }
    /// The plate the answer stands on, lit from below by the accent, or by
    /// the colour that was asked for.
    fn answer_card(&self, c: &Canvas, p: Palette) {
        let (w, (y, h)) = (self.width() - 24., CARD);
        let r = self.card_radius(c, p);
        let hue = match self.figure {
            Figure::Colour(rgb) => rgb,
            _ => self.hue,
        };
        c.fill(12., y, w, h, r, WHITE, if p.focus { 0.06 } else { 0.045 });
        if !p.contrast && p.style == InterfaceStyle::Sable {
            let light = [
                (0., hue, 0.4),
                (0.34, hue, 0.19),
                (0.7, hue, 0.05),
                (1., hue, 0.),
            ];
            let (at, reach) = ((w * 0.26, y + h * 1.16), (w * 0.62, h * 1.08));
            c.radial(12., y, w, h, r, at, reach, &light, 1.);
            let rim = [(0., WHITE, 0.2), (0.4, WHITE, 0.05), (1., WHITE, 0.1)];
            let half = c.px / 2.;
            let (iw, ih) = (w - c.px, h - c.px);
            c.ring_linear(12. + half, y + half, iw, ih, r - half, &rim, 1., c.px)
        } else if !p.focus || p.contrast {
            let line = if p.contrast { 0.5 } else { 0.11 };
            c.ring(12., y, w, h, r, WHITE, line, c.px)
        }
        // In Dither the same light is a run of points along the card's foot,
        // below the last line of text.
        if p.dither > 0. && !p.contrast {
            c.dither_fade(26., y + h - 20., w - 28., 14., hue, p.dither * 0.8)
        }
        c.wash(12., y, w, h, r, self.hover.amount(Hit::Answer))
    }
    fn card_radius(&self, c: &Canvas, p: Palette) -> f32 {
        if p.focus {
            c.pill(33.)
        } else {
            concentric(24., 12.)
        }
    }
    fn copy_chip(&self, c: &Canvas, p: Palette) {
        let (w, h) = CHIP;
        let (x, y) = (self.width() - 26. - w, CARD.0 + CARD.1 - 14. - h);
        c.lozenge(
            Lozenge {
                x,
                y,
                w,
                h,
                r: c.pill(h).min(10.),
                press: f32::from(self.pressed == Some(Hit::Answer)),
                pull: (0., 0.),
            },
            self.hue,
            p,
        );
        let mid = y + h / 2.;
        c.text("Copy", x + 14., mid - 0.5, 40., 13., 1, WHITE);
        c.glyph(Glyph::Return, x + w - 28., mid - 8., 16., p.secondary_ink())
    }
    /// What was asked, over the answer.
    fn asked(&self, c: &Canvas, text: &str, room: f32, p: Palette) {
        c.text(text, PAD, CARD.0 + 30., room, 14., 0, p.secondary_ink())
    }
    /// An answer in figures, as large as fits, and how wide that came out. In
    /// Dither they are lit points.
    fn figures(&self, c: &Canvas, text: &str, y: f32, room: f32, p: Palette) -> f32 {
        let lit = p.style == InterfaceStyle::Dither && !p.contrast;
        let known = |t: char| t.is_ascii_digit() || matches!(t, '.' | '-' | '%' | ' ');
        if lit && text.chars().all(known) {
            for height in [49., 42., 35., 28.] {
                let wide = c.matrix_width(text, height);
                if c.points_fit(height) && wide <= room {
                    let top = c.snap(y - c.matrix_height(height) / 2.);
                    c.matrix_text(text, PAD, top, height, WHITE, None);
                    return wide;
                }
            }
        }
        let sizes = [60., 50., 40., 32., 25., 20.];
        let weight = 1 | TABULAR;
        let size = fitting(c, text, room, &sizes, weight);
        c.text(text, PAD, y - size * 0.06, room, size, weight, WHITE);
        c.measure(text, size, weight).min(room)
    }
    fn sum(&self, c: &Canvas, a: &Answer, share: Option<f32>, p: Palette) {
        let w = self.width();
        let room = w - 2. * PAD - if share.is_some() { 150. } else { 0. };
        self.asked(c, &written(&self.query), room, p);
        // A long answer keeps clear of the word beside Enter.
        self.figures(c, &a.text, CARD.0 + 100., room, p);
        let Some(share) = share else { return };
        let (x, y) = (w - ART, CARD.0 + 72.);
        let ring = RingGauge {
            x,
            y,
            r: 42.,
            width: 9.,
            value: share,
            done: 0.,
        };
        c.ring_gauge(ring, None, self.hue, p);
        let text = format!("{}%", (share * 1000.).round() / 10.);
        let weight = 1 | TABULAR;
        c.text_center(&text, x - 34., y, 68., 15., weight, WHITE)
    }
    fn identifier(&self, c: &Canvas, a: &Answer, p: Palette) {
        self.asked(c, "New identifier", 300., p);
        let room = self.width() - 2. * PAD;
        let size = fitting(c, &a.text, room, &[27., 24., 21., 18.], 2);
        c.text(&a.text, PAD, CARD.0 + 96., room, size, 2, WHITE)
    }
    /// The two sides of a conversion, and one rule marked in both units.
    fn units(&self, c: &Canvas, a: &Answer, m: &Measure, p: Palette) {
        let (w, muted) = (self.width(), p.secondary_ink());
        let given = format!("{} {}", m.given(), m.units.0);
        self.asked(c, &given, w - 2. * PAD, p);
        let number = a.text.strip_suffix(m.units.1).unwrap_or(&a.text).trim();
        let wide = self.figures(c, number, CARD.0 + 80., w - 2. * PAD - 80., p);
        // The unit stands beside the figures, on their line.
        c.text(
            m.units.1,
            PAD + wide + 12.,
            CARD.0 + 88.,
            70.,
            24.,
            0,
            muted,
        );
        self.rule(c, m, (PAD, CARD.0 + 142., w - 2. * PAD - CHIP.0 - 24.), p)
    }
    /// A rule with one unit over its line and the other under it, and a mark
    /// where the two readings meet.
    fn rule(&self, c: &Canvas, m: &Measure, (x, y, w): (f32, f32, f32), p: Palette) {
        let muted = p.secondary_ink();
        let y = c.snap(y);
        // Nought is on the rule, and the reading two thirds of the way.
        let far = if m.from == 0. { 10. } else { m.from * 1.5 };
        let (low, high) = (far.min(0.), far.max(0.));
        let place = |v: f64| x + ((v - low) / (high - low)) as f32 * w;
        c.fill(x, y, w, c.px, 0., WHITE, 0.3);
        for (unit, up) in [(m.units.0, true), (m.units.1, false)] {
            // The same stretch, in the unit of this side.
            let there = |v: f64| if up { v } else { v * m.scale + m.offset };
            let back = |v: f64| if up { v } else { (v - m.offset) / m.scale };
            let (a, b) = (there(low), there(high));
            let step = stride(b - a);
            let first = (a / step).ceil() as i64;
            let last = (b / step).floor() as i64;
            for n in first..=last.min(first + 60) {
                let v = n as f64 * step;
                let at = c.snap(place(back(v)));
                let main = n % 5 == 0;
                let long = if main { 9. } else { 5. };
                let top = if up { y - long } else { y + c.px };
                let ink = if main { 0.62 } else { 0.3 };
                c.fill(at, top, c.px, long, 0., WHITE, ink);
                if main && at < x + w - 34. {
                    let label = format!("{}", (v * 1000.).round() / 1000.);
                    let line = if up { y - 17. } else { y + 18. };
                    c.text(&label, at + 4., line, 60., 11., TABULAR, muted)
                }
            }
            let line = if up { y - 17. } else { y + 18. };
            c.text_right(unit, x + w - 30., line, 30., 11., 1, muted)
        }
        let at = c.snap(place(m.from));
        let lit = c.snap(2.).max(c.px);
        let ink = if p.contrast { WHITE } else { self.hue };
        if p.style == InterfaceStyle::Sable && !p.contrast {
            c.glow(at, y, 16., 22., self.hue, 0.5)
        }
        c.fill(at - lit / 2., y - 13., lit, 27., lit / 2., ink, 1.)
    }
    /// The time that was given, then the time it is there, each with its
    /// city, its date and a dial. The answer is the larger of the two.
    fn zones(&self, c: &Canvas, t: &crate::time_query::Conversion, p: Palette) {
        let (w, muted) = (self.width(), p.secondary_ink());
        let split = w * 0.42;
        for (at, x, room, r, size, ink) in [
            (&t.0, PAD, split - PAD - 34., 30., 26., LIGHT),
            (&t.1, split + 20., w - split - 46., 56., 44., WHITE),
        ] {
            let y = CARD.0 + 84.;
            let dial = Dial {
                x: x + r,
                y,
                r,
                time: at.time,
                seconds: false,
            };
            c.dial(dial, self.hue, p);
            let (x, room) = (x + 2. * r + 18., room - 2. * r - 18.);
            c.text(at.city, x, y - size * 0.86, room, 13.5, 1, muted);
            let weight = 1 | TABULAR;
            let size = fitting(c, &at.clock, room, &[size, size * 0.8, size * 0.64], weight);
            c.text(&at.clock, x, y, room, size, weight, ink);
            // The sun or the moon says which half of the day it is there.
            let day = (6. * 3600. ..18. * 3600.).contains(&at.time);
            let sky = if day { Glyph::Sun } else { Glyph::Moon };
            let low = y + size * 0.62 + 10.;
            c.glyph(sky, x, low - 7., 14., muted);
            c.text(&at.date, x + 20., low, room - 20., 12.5, 0, muted)
        }
        let (x, y) = (split - 6., CARD.0 + 84.);
        c.glyph(Glyph::Right, x - 9., y - 9., 18., muted)
    }
    /// A number of days or a day, and the month it is in.
    fn days(&self, c: &Canvas, a: &Answer, d: &Dated, p: Palette) {
        let (w, muted) = (self.width(), p.secondary_ink());
        let room = w - 2. * PAD - 190.;
        let asked = self.query.trim();
        let mut first = asked.chars();
        let start = first.next().map(|c| c.to_uppercase().to_string());
        let asked = start.unwrap_or_default() + first.as_str();
        self.asked(c, &asked, room, p);
        let full = format!("{} {} {}", d.day.day, d.day.month_name(), d.day.year);
        if d.counted {
            let number = d.away.abs().to_string();
            let wide = self.figures(c, &number, CARD.0 + 88., room - 70., p);
            let line = format!("{}, {full}", d.day.weekday_name());
            c.text(&line, PAD, CARD.0 + 146., room, 14., 0, muted);
            // The word stands beside the figures, on their line.
            let word = &a.text[number.len()..];
            let x = PAD + wide + 12.;
            c.text(word.trim(), x, CARD.0 + 96., 70., 20., 0, muted)
        } else {
            let name = d.day.weekday_name();
            c.text(name, PAD, CARD.0 + 84., room, 38., 1, WHITE);
            c.text(&full, PAD, CARD.0 + 122., room, 17., 0, WHITE);
            let away = match d.away {
                0 => "Today".into(),
                1 => "Tomorrow".into(),
                -1 => "Yesterday".into(),
                n if n > 0 => format!("In {n} days"),
                n => format!("{} days ago", -n),
            };
            c.text(&away, PAD, CARD.0 + 152., room, 14., 0, muted)
        }
        self.month(c, d, (w - 26. - 6. * PITCH - CELL, CARD.0 + 20.), p)
    }
    /// A month as cells, a week to a row: hollow for a day to come, faint for
    /// one that has gone, lit for the day itself and ringed for today.
    fn month(&self, c: &Canvas, d: &Dated, (x, y): (f32, f32), p: Palette) {
        let Some(first) = Day::new(d.day.year, d.day.month, 1) else {
            return;
        };
        let lead = first.weekday() as u32;
        let r = match p.style {
            InterfaceStyle::Dither => 0.,
            InterfaceStyle::Sable => 4.5,
            InterfaceStyle::Focus => 3.,
        };
        let name = first.month_name();
        c.text(name, x, y + 5., 120., 12.5, 1, p.secondary_ink());
        let half = c.px / 2.;
        for day in 1..=first.month_length() {
            let at = lead + day - 1;
            let left = c.snap(x + (at % 7) as f32 * PITCH);
            let top = c.snap(y + 20. + (at / 7) as f32 * PITCH);
            let this = Day { day, ..first };
            if this == d.day {
                let ink = if p.contrast { WHITE } else { self.hue };
                if p.style == InterfaceStyle::Sable && !p.contrast {
                    let (x, y) = (left + CELL / 2., top + CELL / 2.);
                    c.glow(x, y, 16., 16., self.hue, 0.55)
                }
                c.fill(left, top, CELL, CELL, r, ink, 1.)
            } else {
                let gone = this < d.today;
                if !gone && p.style != InterfaceStyle::Dither {
                    c.fill(left, top, CELL, CELL, r, WHITE, 0.1)
                }
                let line = if gone { 0.12 } else { 0.32 };
                let side = CELL - c.px;
                c.ring(left + half, top + half, side, side, r, WHITE, line, c.px)
            }
            if this == d.today {
                let side = CELL + 4. - c.px;
                let r = if r > 0. { r + 2. } else { 0. };
                let (x, y) = (left - 2. + half, top - 2. + half);
                c.ring(x, y, side, side, r, WHITE, 0.85, c.px)
            }
        }
    }
    /// A colour: the colour itself, its tints, and how it reads.
    fn swatch(&self, c: &Canvas, a: &Answer, rgb: u32, p: Palette) {
        let (w, muted) = (self.width(), p.secondary_ink());
        let (x, y, sw, sh) = (22., CARD.0 + 10., 196., CARD.1 - 20.);
        let r = concentric(self.card_radius(c, p), 10.).max(4.);
        let own = c.own_colours();
        c.fill(x, y, sw, sh, r, rgb, 1.);
        if p.style == InterfaceStyle::Sable && !p.contrast {
            c.sheen(x, y, sw, sh, r)
        }
        c.ring(x, y, sw, sh, r, WHITE, 0.16, c.px);
        drop(own);
        let left = x + sw + 28.;
        let room = w - left - PAD;
        c.text(&hue_name(rgb), left, CARD.0 + 30., room, 14., 0, muted);
        // What stands large is what Enter copies.
        let shown = a.text.as_str();
        let size = fitting(c, shown, room, &[40., 32., 26., 21.], 1 | TABULAR);
        c.text(shown, left, CARD.0 + 76., room, size, 1 | TABULAR, WHITE);
        // From almost white to almost black, with the colour in the middle.
        let own = c.own_colours();
        let (step, top) = (22., CARD.0 + 112.);
        for i in 0..9 {
            let t = (i as f32 - 4.) / 5.;
            let tint = if t < 0. {
                mix(rgb, 0xffffff, -t)
            } else {
                mix(rgb, 0, t)
            };
            let at = left + i as f32 * step;
            let r = if p.style == InterfaceStyle::Dither {
                0.
            } else {
                5.
            };
            c.fill(at, top, step - 4., 18., r, tint, 1.);
            c.ring(at, top, step - 4., 18., r, WHITE, 0.14, c.px)
        }
        drop(own);
        let mark = left + 4. * step + (step - 4.) / 2.;
        c.fill(mark - 5., top + 23., 10., 2., 1., WHITE, 0.8);
        let on = |ink: u32| platform_win::accent::contrast(rgb, ink);
        let text = format!(
            "White text {:.1}:1   ·   Black text {:.1}:1",
            on(0xffffff),
            on(0)
        );
        let room = room - CHIP.0 - 8.;
        c.text(&text, left, CARD.0 + CARD.1 - 30., room, 12.5, 0, muted)
    }
}
/// What a person would call a colour.
fn hue_name(rgb: u32) -> String {
    let [r, g, b] = [rgb >> 16 & 255, rgb >> 8 & 255, rgb & 255].map(|v| v as f32 / 255.);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let (light, spread) = ((high + low) / 2., high - low);
    if light > 0.97 {
        return "White".into();
    }
    if light < 0.035 {
        return "Black".into();
    }
    let turn = if spread == 0. {
        0.
    } else if high == r {
        ((g - b) / spread).rem_euclid(6.)
    } else if high == g {
        (b - r) / spread + 2.
    } else {
        (r - g) / spread + 4.
    } * 60.;
    let name = if spread < 0.07 {
        "Gray"
    } else {
        const ROUND: [(f32, &str); 13] = [
            (14., "Red"),
            (40., "Orange"),
            (52., "Amber"),
            (68., "Yellow"),
            (95., "Lime"),
            (155., "Green"),
            (178., "Teal"),
            (200., "Cyan"),
            (232., "Blue"),
            (250., "Indigo"),
            (275., "Violet"),
            (300., "Purple"),
            (345., "Pink"),
        ];
        ROUND
            .iter()
            .find(|(end, _)| turn < *end)
            .map_or("Red", |n| n.1)
    };
    let tone = match light {
        l if l > 0.8 => "Pale ",
        l if l > 0.7 => "Light ",
        l if l < 0.3 => "Dark ",
        _ => "",
    };
    let text = format!("{tone}{}", name.to_lowercase());
    text[..1].to_uppercase() + &text[1..]
}
/// The largest of `sizes` that sets `text` within `room`, else the last.
fn fitting(c: &Canvas, text: &str, room: f32, sizes: &[f32], weight: u8) -> f32 {
    sizes
        .iter()
        .copied()
        .find(|&s| c.measure(text, s, weight) <= room)
        .unwrap_or(sizes[sizes.len() - 1])
}
/// A round step that marks a stretch in about thirty.
fn stride(length: f64) -> f64 {
    let rough = (length.abs() / 30.).max(1e-9);
    let ten = 10_f64.powf(rough.log10().floor());
    [1., 2., 5., 10.]
        .into_iter()
        .map(|k| k * ten)
        .find(|s| *s >= rough)
        .unwrap_or(ten * 10.)
}

#[test]
fn a_question_gets_the_drawing_it_asks_for() {
    let mut b = Launcher::new(false);
    let mut kind = |q: &str| {
        b.set(q);
        assert_eq!(b.full_answer(), b.answer.is_some(), "{q}");
        match &b.figure {
            Figure::Sum if b.answer.is_none() => "none",
            Figure::Sum => "sum",
            Figure::Share(_) => "share",
            Figure::Units(_) => "units",
            Figure::Time(_) => "time",
            Figure::Days(_) => "days",
            Figure::Colour(_) => "colour",
            Figure::Identifier => "identifier",
        }
    };
    for (q, want) in [
        ("12*12", "sum"),
        ("18% of 249", "share"),
        ("12 km to mi", "units"),
        ("9:30 am new york to tokyo", "time"),
        ("days until 25 dec", "days"),
        ("in 3 weeks", "days"),
        ("#8b5cf6", "colour"),
        ("uuid", "identifier"),
        ("display", "none"),
        ("", "none"),
    ] {
        assert_eq!(kind(q), want, "{q}")
    }
    // A colour's rows copy the three ways it is written.
    b.set("#8b5cf6");
    for (at, (act, _)) in COPIES.iter().enumerate() {
        let y = ROWS + ROW * (at as f32 + 0.5);
        assert_eq!(b.hit(200., y), Some(Hit::Button(*act)))
    }
    for (length, step) in [(30., 1.), (18., 1.), (100., 5.), (0.9, 0.05)] {
        assert!((stride(length) - step).abs() < 1e-9, "{length}")
    }
    for (rgb, name) in [
        (0x8b5cf6, "Violet"),
        (0xffffff, "White"),
        (0x808080, "Gray"),
        (0x5b1010, "Dark red"),
        (0xfde2e2, "Pale red"),
        (0x3cb371, "Green"),
        (0x050505, "Black"),
    ] {
        assert_eq!(hue_name(rgb), name)
    }
}
