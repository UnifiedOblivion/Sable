//! The cards hung above a Dock instrument: the weather, the month, and the
//! drives with the network. A card never takes the focus or a click. The
//! weather and the month answer the pointer, so it may rest on them.
use super::menu::{CHROME, SKIN, WIDTH};
use platform_win::accent::contrast;
use render::*;
use windows::Win32::Foundation::SYSTEMTIME;

/// Tint of a drive that is nearly full.
const ROSE: u32 = 0xe87c86;
/// The margin a card's text keeps from its edge.
pub const EDGE: f32 = 19.;

/// One line of a card: a name, what it reads, and a bar where the reading
/// is a share of something.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub label: String,
    pub value: String,
    pub bar: Option<f32>,
}

/// A hairline across a card, fading at both ends.
fn rule(c: &Canvas, y: f32) {
    c.linear(
        16.,
        c.snap(y),
        WIDTH - 32.,
        c.px,
        0.,
        true,
        &[(0., WHITE, 0.04), (0.5, WHITE, 0.17), (1., WHITE, 0.04)],
    )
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
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            was: String::new(),
            turn: Spring::new(1.),
        }
    }
    /// Show another reading. One that is asked for before the last has half
    /// arrived takes its place in the same change.
    pub fn set(&mut self, text: &str) {
        if self.text == text {
            return;
        }
        if self.turn.x >= 0.5 {
            std::mem::swap(&mut self.was, &mut self.text);
            self.turn = Spring::default()
        }
        self.text.clear();
        self.text.push_str(text)
    }
    pub fn update(&mut self, dt: f32, still: bool) -> bool {
        self.turn.fade(true, TURN, TURN, dt, still)
    }
    /// Lit points `height` tall from (x, y). Returns their right edge.
    pub fn points(&self, c: &Canvas, x: f32, y: f32, height: f32, spark: u32) -> f32 {
        // The points keep their own time, so they take it before easing.
        let t = if self.turn.x < 1. { self.turn.v } else { 1. };
        c.matrix_text(
            &self.text,
            x,
            y,
            height,
            WHITE,
            (t < 1. && !self.was.is_empty()).then_some(Scatter {
                from: &self.was,
                t,
                spark,
            }),
        );
        let (now, was) = (
            c.matrix_width(&self.text, height),
            c.matrix_width(&self.was, height),
        );
        x + if t < 1. && !self.was.is_empty() {
            was + (now - was) * self.turn.x
        } else {
            now
        }
    }
    /// The interface face, centred on `y` like every other label.
    pub fn text(&self, c: &Canvas, x: f32, y: f32, w: f32, size: f32) {
        let t = self.turn.x;
        if t < 1. && !self.was.is_empty() {
            c.fade(1. - (t * 2.).min(1.), || {
                c.text(&self.was, x, y - 5. * t, w, size, 1, WHITE)
            })
        }
        c.fade((t * 2. - 1.).max(0.), || {
            c.text(&self.text, x, y + 5. * (1. - t), w, size, 1, WHITE)
        })
    }
    fn carry(&mut self, old: &Self) {
        let text = std::mem::take(&mut self.text);
        *self = old.clone();
        self.set(&text)
    }
}

/// Seven even columns. Unoccupied dates stay blank, so a neighbouring
/// month never competes with today. Labels are shaped once per hover.
struct Month {
    offset: usize,
    today: usize,
    start: usize,
    /// The digits of the clock, and AM or PM after them.
    time: Reading,
    half: String,
    year: String,
    days: Vec<String>,
    /// `2026 · Week 51` for each row, shown while the pointer is on it.
    weeks: Vec<String>,
    rows: Hover<usize>,
    /// The clock is set in points.
    matrix: bool,
}
/// Where the first row of dates stands, and the height of each.
const FIRST: f32 = 101.;
const ROW: f32 = 26.;
fn leap(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}
fn month_days(year: u16, month: usize) -> usize {
    match month {
        2 => 28 + usize::from(leap(year)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// The ISO week of the week whose Thursday is day `thursday` of the year,
/// counted from one. Nought and below reach into the year before.
fn week_of(year: u16, thursday: i32) -> i32 {
    let length = |year: u16| 365 + i32::from(leap(year));
    let day = if thursday < 1 {
        thursday + length(year.saturating_sub(1))
    } else if thursday > length(year) {
        thursday - length(year)
    } else {
        thursday
    };
    (day - 1) / 7 + 1
}
impl Month {
    fn new(date: SYSTEMTIME, time: &str, units: MeasurementSystem) -> Self {
        let year = date.wYear;
        let month = date.wMonth.clamp(1, 12) as usize;
        let count = month_days(year, month);
        let today = (date.wDay as usize).clamp(1, count);
        let start = usize::from(units == MeasurementSystem::Metric);
        let offset = (date.wDayOfWeek as usize + 42 - (today - 1) - start) % 7;
        let before: usize = (1..month).map(|m| month_days(year, m)).sum();
        let rows = (count + offset).div_ceil(7);
        // Thursday is column four of a week that starts on Sunday.
        let thursday = |row: usize| (before + row * 7 + 5 - start) as i32 - offset as i32;
        let (digits, half) = time.split_once(' ').unwrap_or((time, ""));
        Self {
            offset,
            today,
            start,
            time: Reading::new(digits),
            half: half.into(),
            year: format!("{year}"),
            days: (1..=count).map(|d| d.to_string()).collect(),
            weeks: (0..rows)
                .map(|row| format!("{year}  ·  Week {}", week_of(year, thursday(row))))
                .collect(),
            rows: Hover::default(),
            matrix: false,
        }
    }
    fn rows(&self) -> usize {
        self.weeks.len()
    }
    /// The row of dates at height `y`, if there is one.
    fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        let row = (y - FIRST + ROW / 2.) / ROW;
        ((10. ..WIDTH - 10.).contains(&x) && (0. ..self.rows() as f32).contains(&row))
            .then_some(row as usize)
    }
    fn draw(&self, c: &Canvas, month: &str, skin: Palette, hue: u32) {
        let ink = skin.secondary_ink();
        c.text(month, EDGE, 24., 141., 17., 1, WHITE);
        let line = self
            .rows
            .target
            .and_then(|row| self.weeks.get(row))
            .unwrap_or(&self.year);
        c.text(line, EDGE + 1., 44., 130., 11.5, 1, ink);
        self.clock(c, ink, hue);
        c.fill(18., c.snap(60.), WIDTH - 36., c.px, 0., WHITE, 0.12);
        let width = (WIDTH - 2. * EDGE) / 7.;
        let x = |d: usize| EDGE + width * (d % 7) as f32;
        for row in 0..self.rows() {
            let lit = self.rows.amount(row);
            if lit > 0. {
                let y = FIRST + row as f32 * ROW - ROW / 2. + 1.;
                let r = c.pill(ROW - 2.).min(9.);
                c.fill(12., y, WIDTH - 24., ROW - 2., r, WHITE, 0.075 * lit);
                if !skin.focus {
                    c.ring(12., y, WIDTH - 24., ROW - 2., r, WHITE, 0.07 * lit, c.px)
                }
            }
        }
        for col in 0..7 {
            let day = (self.start + col) % 7;
            let title = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"][day];
            // The heading of today's column is the accent's second place.
            let here = (self.today - 1 + self.offset) % 7 == col;
            c.text_center(
                title,
                x(col),
                77.,
                width,
                10.5,
                1,
                if here { WHITE } else { ink },
            );
        }
        for (i, label) in self.days.iter().enumerate() {
            let d = i + self.offset;
            let y = FIRST + (d / 7) as f32 * ROW;
            let x = x(d);
            let weekend = matches!((d + self.start) % 7, 0 | 6);
            if i + 1 == self.today {
                self.mark(c, x + width / 2., y, skin, hue);
                let text = if contrast(0x101014, hue) >= contrast(0xffffff, hue) {
                    0x101014
                } else {
                    0xffffff
                };
                c.inked(false, || c.text_center(label, x, y, width, 12., 1, text));
            } else {
                let ink = if weekend { ink } else { WHITE };
                // Weekends step back in tone, on glass by strength: its
                // second ink is nearly as bright as its first.
                c.fade(if weekend && skin.glass { 0.72 } else { 1. }, || {
                    c.text_center(label, x, y, width, 12., 1, ink)
                });
            }
        }
    }
    /// Today, in the accent: a disc that glows on glass, a firm square of
    /// the grid in Dither, and a plain disc in Focus.
    fn mark(&self, c: &Canvas, x: f32, y: f32, skin: Palette, hue: u32) {
        c.inked(false, || {
            if skin.dither > 0. {
                let s = 23.;
                let (x, y) = (c.snap(x - s / 2.), c.snap(y - s / 2.));
                c.fill(x, y, s, s, 6., hue, 1.);
                return;
            }
            if !skin.focus && !skin.contrast {
                c.glow(x, y, 21., 21., hue, if skin.light { 0.2 } else { 0.32 });
            }
            c.disc(x, y, 11.8, 11.8, hue, 1.);
            if !skin.focus && !skin.contrast {
                c.circle_linear(
                    x,
                    y,
                    11.3,
                    11.3,
                    (x - 4., y - 12.),
                    (x + 4., y + 12.),
                    &[
                        (0., 0xffffff, 0.6),
                        (0.5, 0xffffff, 0.06),
                        (1., 0xffffff, 0.16),
                    ],
                    1.,
                )
            }
        })
    }
    fn clock(&self, c: &Canvas, ink: u32, hue: u32) {
        let right = WIDTH - EDGE;
        let half = if self.half.is_empty() {
            0.
        } else {
            c.measure(&self.half, 11., 1) + 6.
        };
        if self.matrix {
            let tall = 21.;
            let width = c.matrix_width(&self.time.text, tall);
            let top = c.snap(34. - c.matrix_height(tall) / 2.);
            let from = c.snap(right - half - width);
            self.time.points(c, from, top, tall, hue);
        } else {
            let width = c.measure(&self.time.text, 22., 1);
            self.time
                .text(c, right - half - width, 33., width + 8., 22.);
        }
        if half > 0. {
            c.text_right(&self.half, right - 40., 38., 40., 11., 1, ink)
        }
    }
}

/// A card hung above a Dock instrument.
pub struct Card {
    pub weather: Option<crate::weather::Face>,
    calendar: Option<Month>,
    pub title: String,
    pub lines: Vec<Line>,
    pub x: f32,
    pub y: f32,
    pub reveal: Spring,
    /// The display and the tile it hangs above.
    pub at: (usize, usize),
}
/// The heights of a line and of a drive with its bar.
const LINE: f32 = 30.;
const DRIVE: f32 = 44.;
const HEADER: f32 = 40.;
impl Card {
    pub fn new(title: &str, lines: Vec<Line>, at: (usize, usize)) -> Self {
        Self {
            title: title.into(),
            weather: None,
            calendar: None,
            lines,
            x: 0.,
            y: 0.,
            reveal: Spring::default(),
            at,
        }
    }
    pub fn calendar(date: SYSTEMTIME, time: &str, units: MeasurementSystem, at: usize) -> Self {
        let name = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ][date.wMonth.clamp(1, 12) as usize - 1];
        let mut card = Self::new(name, vec![], (at, CHROME));
        card.calendar = Some(Month::new(date, time, units));
        card
    }
    /// Set the clock of a month in points.
    pub fn in_points(mut self, on: bool) -> Self {
        if let Some(month) = &mut self.calendar {
            month.matrix = on
        }
        self
    }
    /// Take over from the card this one replaces, so fresh numbers arrive
    /// in place and nothing the pointer rests on is let go.
    pub fn carry(&mut self, old: &Self) {
        self.reveal = old.reveal;
        if let (Some(new), Some(old)) = (&mut self.calendar, &old.calendar) {
            new.time.carry(&old.time);
            new.rows.target = old.rows.target.filter(|row| *row < new.rows())
        }
        if let (Some(new), Some(old)) = (&mut self.weather, &old.weather) {
            new.carry(old)
        }
    }
    /// Whether the pointer may move onto the card and stay there.
    pub fn reachable(&self) -> bool {
        self.weather.is_some() || self.calendar.is_some()
    }
    /// The pointer is at (x, y) of the window, or has left the card. True
    /// when that changes what is drawn.
    pub fn point(&mut self, at: Option<(f32, f32)>) -> bool {
        let at = at.map(|(x, y)| (x - self.x, y - self.y));
        if let Some(face) = &mut self.weather {
            return face.point(at);
        }
        let Some(month) = &mut self.calendar else {
            return false;
        };
        let row = at.and_then(|(x, y)| month.row_at(x, y));
        std::mem::replace(&mut month.rows.target, row) != row
    }
    /// Move everything on the card that is on its way somewhere.
    pub fn update(&mut self, on: bool, dt: f32, still: bool) -> bool {
        let mut moving = self.reveal.fade(on, 0.13, 0.10, dt, still);
        if let Some(month) = &mut self.calendar {
            moving |= month.time.update(dt, still) | month.rows.update(dt, still)
        }
        if let Some(face) = &mut self.weather {
            moving |= face.update(dt, still)
        }
        moving
    }
    fn row(line: &Line) -> f32 {
        if line.bar.is_some() {
            DRIVE
        } else {
            LINE
        }
    }
    /// What the card says and where each line stands in its window, for a
    /// screen reader. A drawn face is read as a whole.
    pub fn words(&self) -> Vec<(String, (f32, f32, f32, f32))> {
        let whole = (self.x, self.y, WIDTH, self.height());
        if let Some(m) = &self.calendar {
            let today = format!("{} {} {}", m.today, self.title, m.year);
            let time = format!("{} {}", m.time.text, m.half);
            return vec![(today, whole), (time.trim_end().into(), whole)];
        }
        let mut words = vec![(self.title.clone(), (self.x, self.y, WIDTH, HEADER))];
        let mut top = self.y + HEADER;
        for line in &self.lines {
            let place = if self.weather.is_some() {
                whole
            } else {
                (self.x, top, WIDTH, Self::row(line))
            };
            words.push((format!("{}, {}", line.label, line.value), place));
            top += Self::row(line)
        }
        if let Some(face) = &self.weather {
            words.extend(face.words().map(|w| (w, whole)))
        }
        words
    }
    pub fn height(&self) -> f32 {
        if let Some(m) = &self.calendar {
            return 100. + m.rows() as f32 * ROW;
        }
        if let Some(face) = &self.weather {
            return face.height();
        }
        HEADER + self.lines.iter().map(Self::row).sum::<f32>() + 8.
    }
    pub fn outline(&self) -> Outline {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        Outline::Round {
            x: self.x + WIDTH * (1. - s) * 0.5,
            y: self.y + 8. * (1. - t),
            w: WIDTH * s,
            h: self.height() * s,
            r: 18. * s,
        }
    }
    pub fn draw(&self, c: &Canvas, hue: u32) {
        self.draw_base(c, hue);
        self.draw_scene(c)
    }
    /// The box of the scene, which alone moves while the card is at rest.
    pub fn scene_box(&self) -> Option<(f32, f32, f32, f32)> {
        let (x, y, w, h) = self.weather.as_ref()?.scene_box()?;
        Some((self.x + x, self.y + y, w, h))
    }
    fn placed(&self, c: &Canvas, draw: impl FnOnce()) {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        c.local(
            self.x + WIDTH * (1. - s) * 0.5,
            self.y + 8. * (1. - t),
            s,
            || {
                c.opacity(t);
                draw();
                c.opacity(1.)
            },
        )
    }
    pub fn draw_scene(&self, c: &Canvas) {
        if let Some(face) = self.weather.as_ref().filter(|f| f.scene_box().is_some()) {
            self.placed(c, || face.draw_scene(c))
        }
    }
    /// Everything but the scene.
    pub fn draw_base(&self, c: &Canvas, hue: u32) {
        let skin = SKIN.get().reading_surface();
        self.placed(c, || {
            let h = self.height();
            c.panel(0., 0., WIDTH, h, 18., skin);
            let _ink = c.pale_scope(skin.light);
            c.radial(
                0.,
                0.,
                WIDTH,
                h,
                18.,
                (WIDTH / 2., 0.),
                (WIDTH * 0.7, 120.),
                &[(0., WHITE, 0.05), (1., WHITE, 0.)],
                if skin.focus { 0.25 } else { 1. },
            );
            if let Some(month) = &self.calendar {
                month.draw(c, &self.title, skin, hue)
            } else if let Some(face) = &self.weather {
                face.draw(c, self, skin)
            } else {
                self.draw_lines(c, skin, hue)
            }
        })
    }
    fn draw_lines(&self, c: &Canvas, skin: Palette, hue: u32) {
        let ink = skin.secondary_ink();
        c.text(&self.title, EDGE, 21., 260., 12., 1, ink);
        rule(c, HEADER - 4.);
        let mut y = HEADER;
        for (i, line) in self.lines.iter().enumerate() {
            let Some(used) = line.bar else {
                c.text(&line.label, EDGE, y + 15., 150., 13., 1, WHITE);
                c.text_right(&line.value, WIDTH - 189., y + 15., 170., 12.5, 1, ink);
                y += LINE;
                if self.lines.get(i + 1).is_some_and(|l| l.bar.is_some()) {
                    rule(c, y - 1.)
                }
                continue;
            };
            let used = used.clamp(0., 1.);
            let lit = if used > 0.9 { ROSE } else { hue };
            // What is left is what the card is asked for. The size of the
            // drive and the share in use stand behind it.
            let (free, of) = line
                .value
                .split_once(" of ")
                .map_or((line.value.as_str(), ""), |(a, b)| (a, b));
            c.text(&line.label, EDGE, y + 14., 40., 13., 1, WHITE);
            let name = EDGE + c.measure(&line.label, 13., 1) + 7.;
            let share = Percent::new(used);
            c.text(&share, name, y + 14.5, 44., 11.5, 1, ink);
            let right = WIDTH - EDGE;
            let mut left = right;
            if !of.is_empty() {
                let w = c.measure(of, 11.5, 1) + c.measure("of ", 11.5, 1);
                c.text_right(of, right - 80., y + 14.5, 80., 11.5, 1, ink);
                c.text("of ", right - w, y + 14.5, 30., 11.5, 1, ink);
                left -= w + 6.
            }
            c.text_right(free, left - 120., y + 14., 120., 13., 1, WHITE);
            self.gauge(c, y + 26., used, lit, skin);
            y += DRIVE
        }
    }
    /// A share as a row of marks. They come on from the left as the card
    /// arrives, and grow brighter toward the reading, so its end is what
    /// the eye finds. In Dither the marks are the points of its print.
    fn gauge(&self, c: &Canvas, y: f32, used: f32, lit: u32, skin: Palette) {
        let width = WIDTH - 2. * EDGE;
        let run = used * (0.4 + 0.6 * self.reveal.x);
        if skin.dither > 0. {
            let pitch = c.grid(3.4);
            let cols = (width / pitch) as usize;
            let left = EDGE + (width - cols as f32 * pitch) / 2.;
            let rest = if c.is_pale() { 0x30323c } else { 0x9a9ca8 };
            let head = run * cols as f32;
            return c.print(left, y, (cols, 3), pitch, 1., |i, _| {
                let on = (head - i as f32).clamp(0., 1.);
                let near = (i as f32 / head.max(1.)).min(1.);
                Tone::new(
                    (on * (0.42 + 0.58 * near * near)).max(0.1),
                    if on > 0.3 { lit } else { rest },
                )
            });
        }
        const MARKS: usize = 46;
        let pitch = width / MARKS as f32;
        let head = run * MARKS as f32;
        for i in 0..MARKS {
            let x = c.snap(EDGE + i as f32 * pitch);
            let w = (c.snap(pitch) - c.snap(2.)).max(c.px);
            let on = (head - i as f32).clamp(0., 1.);
            let near = (i as f32 / head.max(1.)).min(1.);
            c.fill(x, y, w, 9., 1.2, WHITE, 0.13 * (1. - on));
            if on > 0. {
                let light = if skin.focus {
                    0.86
                } else {
                    0.5 + 0.5 * near * near
                };
                c.fill(x, y, w, 9., 1.2, lit, on * light)
            }
        }
    }
}
/// A whole percentage without a String for each frame.
struct Percent([u8; 4], usize);
impl Percent {
    fn new(share: f32) -> Self {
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

#[cfg(test)]
mod tests {
    use super::*;
    fn day(year: u16, month: u16, day: u16, weekday: u16) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDay: day,
            wDayOfWeek: weekday,
            ..Default::default()
        }
    }
    #[test]
    fn calendars_follow_regional_weeks_and_leap_days() {
        let date = day(2024, 2, 29, 4);
        for (units, offset) in [(MeasurementSystem::Us, 4), (MeasurementSystem::Metric, 3)] {
            let month = Card::calendar(date, "12:11", units, 0).calendar.unwrap();
            assert_eq!(
                (month.offset, month.days.len(), month.rows()),
                (offset, 29, 5)
            );
        }
        let long = day(2026, 8, 1, 6);
        assert_eq!(
            Card::calendar(long, "11:00 PM", MeasurementSystem::Us, 0)
                .calendar
                .unwrap()
                .rows(),
            6
        );
    }
    #[test]
    fn weeks_are_numbered_across_the_turn_of_the_year() {
        let weeks = |date, units| Month::new(date, "9:00", units).weeks;
        for units in [MeasurementSystem::Us, MeasurementSystem::Metric] {
            let december = weeks(day(2026, 12, 21, 1), units);
            assert_eq!(december.first().unwrap(), "2026  ·  Week 49");
            assert_eq!(december.last().unwrap(), "2026  ·  Week 53");
            // The first days of 2027 belong to the last week of 2026.
            assert_eq!(weeks(day(2027, 1, 4, 1), units)[0], "2027  ·  Week 53")
        }
        assert_eq!(
            weeks(day(2024, 12, 30, 1), MeasurementSystem::Metric).last(),
            Some(&"2024  ·  Week 1".to_owned())
        )
    }
    #[test]
    fn the_pointer_finds_a_week_and_leaves_it() {
        let mut card = Card::calendar(day(2026, 12, 21, 1), "8:39 PM", MeasurementSystem::Us, 0);
        card.x = 20.;
        card.y = 20.;
        assert!(card.reachable());
        // The month's first row is centred on the height it is drawn at.
        assert!(card.point(Some((100., 20. + FIRST))));
        assert_eq!(card.calendar.as_ref().unwrap().rows.target, Some(0));
        assert!(!card.point(Some((140., 20. + FIRST + 5.))));
        assert!(card.point(Some((140., 20. + FIRST + 4. * ROW))));
        assert_eq!(card.calendar.as_ref().unwrap().rows.target, Some(4));
        assert!(card.point(Some((140., 40.))) && !card.point(None));
        let month = card.calendar.as_ref().unwrap();
        assert_eq!(
            (month.time.text.as_str(), month.half.as_str()),
            ("8:39", "PM")
        );
        // The next minute arrives in the card that is already there.
        card.reveal = Spring::new(1.);
        let mut next = Card::calendar(day(2026, 12, 21, 1), "8:40 PM", MeasurementSystem::Us, 0);
        next.carry(&card);
        assert!(next.reveal.x == 1. && next.update(true, 0.01, false));
        assert!(!next.update(true, 0., true));
    }
    #[test]
    fn a_reading_changes_once_and_settles() {
        let mut r = Reading::new("72°");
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
    fn drives_and_lines_have_their_own_heights() {
        let line = |bar| Line {
            label: "C:".into(),
            value: "120 GB free of 480 GB".into(),
            bar,
        };
        let card = Card::new("Storage", vec![line(None), line(Some(0.5))], (0, 4));
        assert_eq!(card.height(), HEADER + LINE + DRIVE + 8.);
        assert!(!card.reachable());
        for (share, text) in [(0., "0%"), (0.07, "7%"), (0.86, "86%"), (1., "100%")] {
            assert_eq!(&*Percent::new(share), text)
        }
    }
}
