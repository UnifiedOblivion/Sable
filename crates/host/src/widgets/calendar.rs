//! The calendar: the month, the week with what is due in it, and what is due
//! next. Everything due comes from the notebook: reminders, alarms and
//! timers. Unoccupied dates stay blank, so a neighbouring month never
//! competes with today.
use super::*;
use platform_win::accent::contrast;

const WEEK: usize = 1;
const AGENDA: usize = 2;

/// Something that is due: its day, when that is in words, and what it is.
#[derive(Clone, Debug, PartialEq)]
struct Due {
    day: i64,
    when: String,
    body: String,
    id: u64,
}
#[derive(Clone, Default, PartialEq)]
struct Facts {
    today: i64,
    /// The first day of the month, and how many it has.
    first: i64,
    count: usize,
    /// The column of the first, and the weekday the week starts on.
    offset: usize,
    start: usize,
    month: String,
    year: String,
    half: String,
    /// `2026  ·  Week 51` for each row, shown while the pointer is on it.
    weeks: Vec<String>,
    due: Vec<Due>,
    /// How many things are due on each day of this week.
    busy: [usize; 7],
}
impl Facts {
    fn rows(&self) -> usize {
        self.weeks.len()
    }
}
/// The numbers of the days, once and for all.
const NUMBERS: [&str; 32] = [
    "", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
];
/// Where the first row of dates stands in a large month, and the least
/// height of a row.
const FIRST: f32 = 101.;
const ROW: f32 = 26.;
/// The height of the line under the month.
const NEXT: f32 = 40.;
/// The height of a row of the week and of a line of the agenda.
const LINE: f32 = 36.;

#[derive(Default)]
pub struct Calendar {
    facts: Facts,
    time: Reading,
    /// The week the pointer is on.
    on: Option<usize>,
}
impl Calendar {
    fn row(&self, at: &Plan) -> f32 {
        let foot = if self.foot(at) { NEXT } else { 0. };
        let room = at.h - FIRST - 12. - foot + ROW / 2.;
        (room / self.facts.rows() as f32).floor().clamp(ROW, 38.)
    }
    /// Whether the large month has room for what is next under its days. A
    /// card above the Dock is as tall as the month and no taller.
    fn foot(&self, at: &Plan) -> bool {
        at.h - self.natural(at) >= NEXT
    }
    fn weekday(&self, col: usize) -> usize {
        (self.facts.start + col) % 7
    }
    /// The dates in columns `step.0` wide and rows `step.1` tall, the first
    /// centred on `y`.
    fn dates(&self, v: &View, (x, y): (f32, f32), step: (f32, f32), size: f32) {
        let (c, p, f) = (v.c, v.p, &self.facts);
        let quiet = v.quiet();
        for n in 0..f.count {
            let d = n + f.offset;
            let (cx, cy) = (x + step.0 * (d % 7) as f32, y + step.1 * (d / 7) as f32);
            let label = NUMBERS[n + 1];
            let type_ = (size, 1 | TABULAR);
            if f.first + n as i64 == f.today {
                self.mark(v, cx + step.0 / 2., cy, step.1.min(26.) / 2. - 1.2);
                let ink = on_accent(v.hue);
                c.inked(false, || v.centre(label, cx, cy, step.0, type_, ink));
                continue;
            }
            let weekend = matches!(self.weekday(d % 7), 0 | 6);
            // Weekends step back in tone, on glass by strength: its second
            // ink is nearly as bright as its first.
            c.fade(
                if weekend && p.glass && !p.contrast {
                    0.72
                } else {
                    1.
                },
                || {
                    v.centre(
                        label,
                        cx,
                        cy,
                        step.0,
                        type_,
                        if weekend { quiet } else { WHITE },
                    )
                },
            );
        }
    }
    fn weekdays(&self, v: &View, (x, y): (f32, f32), step: f32, letters: bool) {
        let today = when::weekday(self.facts.today);
        for col in 0..7 {
            let day = self.weekday(col);
            let name = &when::DAYS[day][..if letters { 1 } else { 2 }];
            // The heading of today's column is the accent's second place.
            let ink = if day == today { WHITE } else { v.quiet() };
            v.centre(name, x + step * col as f32, y, step, (TINY, 1), ink)
        }
    }
    /// Today, in the accent: a disc that glows on glass, a firm square of
    /// the grid in Dither, and a plain disc in Focus.
    fn mark(&self, v: &View, x: f32, y: f32, r: f32) {
        let (c, p, hue) = (v.c, v.p, v.hue);
        c.inked(false, || {
            if v.dither() {
                let s = (r * 2.).round();
                let (x, y) = (c.snap(x - s / 2.), c.snap(y - s / 2.));
                return c.fill(x, y, s, s, 6_f32.min(s / 3.), hue, 1.);
            }
            let plain = p.focus || p.contrast;
            if !plain {
                c.glow(
                    x,
                    y,
                    r * 1.8,
                    r * 1.8,
                    hue,
                    if p.light { 0.2 } else { 0.32 },
                );
            }
            c.disc(x, y, r, r, hue, 1.);
            if !plain {
                c.circle_linear(
                    x,
                    y,
                    r - 0.5,
                    r - 0.5,
                    (x - 4., y - r),
                    (x + 4., y + r),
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
    fn day_number(&self) -> &'static str {
        NUMBERS[(self.facts.today - self.facts.first + 1).clamp(0, 31) as usize]
    }
    /// The date alone, large, for the small month and the left of the medium.
    fn today(&self, v: &View, w: f32) {
        let f = &self.facts;
        let day = when::DAYS[when::weekday(f.today)];
        v.text(day, M, M + 6., w, (BODY, 1), WHITE);
        let top = ((v.at.h - 63.) / 2.).round();
        v.figure(self.day_number(), M, top, 63.);
        let y = v.at.foot() - 6.;
        v.text(&f.month, M, y, w, (LABEL, 1), v.quiet())
    }
    fn month(&self, v: &View) {
        let (at, f) = (v.at, &self.facts);
        match at.size {
            WidgetSize::Small => {
                self.today(v, at.room());
                let week = f.weeks[self.this_week()]
                    .split_once("·")
                    .map_or("", |w| w.1);
                let x = M + v.wide(&f.month, (LABEL, 1)) + 8.;
                let y = at.foot() - 6.;
                v.right(
                    week.trim(),
                    at.right(),
                    y,
                    at.right() - x,
                    (LABEL, 1),
                    v.quiet(),
                )
            }
            WidgetSize::Medium => {
                self.today(v, 120.);
                let (x, w) = (148., at.w - 148. - 12.);
                let step = (w / 7., 19.);
                self.weekdays(v, (x, 24.), step.0, true);
                let y = if f.rows() > 5 { 43. } else { 46. };
                self.dates(v, (x, y), step, TINY)
            }
            WidgetSize::Large => self.whole_month(v),
        }
    }
    /// The row today is in.
    fn this_week(&self) -> usize {
        let day = (self.facts.today - self.facts.first).max(0) as usize;
        ((day + self.facts.offset) / 7).min(self.facts.rows().saturating_sub(1))
    }
    fn whole_month(&self, v: &View) {
        let (c, at, f) = (v.c, v.at, &self.facts);
        v.text(&f.month, M, 24., 141., (17., 1), WHITE);
        let line = self.on.and_then(|row| f.weeks.get(row)).unwrap_or(&f.year);
        v.text(line, M, 44., 130., (LABEL, 1), v.quiet());
        self.clock(v);
        v.rule(60.);
        let row = self.row(&at);
        for i in 0..f.rows() {
            let action = Action::Week(i as u8);
            if let Some((x, y, w, h)) = v.spot(action) {
                let tall = h.min(28.) - 2.;
                let y = y + (h - tall) / 2.;
                v.lit(action, (x + 2., y, w - 4., tall), c.pill(tall).min(9.))
            }
        }
        let step = at.room() / 7.;
        self.weekdays(v, (M, 78.), step, false);
        self.dates(v, (M, FIRST + (row - ROW) / 2.), (step, row), LABEL);
        if self.foot(&at) {
            v.rule(at.h - NEXT - 2.);
            self.next(v, at.foot() - 6.)
        }
    }
    /// The next thing due as a line, or that there is none.
    fn next(&self, v: &View, y: f32) {
        match self.facts.due.first() {
            Some(due) => v.pair(&due.body, &due.when, y),
            None => v.text("Nothing due", M, y, v.at.room(), (LABEL, 1), v.quiet()),
        }
    }
    fn clock(&self, v: &View) {
        let right = v.at.right();
        let half = if self.facts.half.is_empty() {
            0.
        } else {
            v.wide(&self.facts.half, (TINY, 1)) + 6.
        };
        let height = if v.at.matrix { 21. } else { 16. };
        let wide = v.figure_width(&self.time.text, height);
        let top = (34. - height / 2.).round();
        self.time.draw(v, right - half - wide, top, height);
        v.right(
            &self.facts.half,
            right,
            top + height - 5.,
            half,
            (TINY, 1),
            v.quiet(),
        )
    }

    // ---- The week ----

    fn week_of(&self, col: usize) -> i64 {
        self.facts.today - (when::weekday(self.facts.today) + 7 - self.facts.start) as i64 % 7
            + col as i64
    }
    fn week(&self, v: &View) {
        let (c, at, f) = (v.c, v.at, &self.facts);
        let week = f.weeks[self.this_week()]
            .split_once("·")
            .map_or("", |w| w.1.trim());
        if at.large() {
            v.text(&f.month, M, 24., 160., (17., 1), WHITE);
            v.right(week, at.right(), 24., 100., (LABEL, 1), v.quiet());
            let step = ((at.h - 48. - 8.) / 7.).floor();
            for col in 0..7 {
                let day = self.week_of(col);
                let y = 48. + step * col as f32;
                let mid = y + step / 2.;
                let today = day == f.today;
                if today {
                    v.plate((8., y + 1., at.w - 16., step - 2.), v.inner(8.).min(12.))
                }
                let name = &when::DAYS[when::weekday(day)][..3];
                let ink = if today { WHITE } else { v.quiet() };
                v.text(name, M, mid, 32., (LABEL, 1), ink);
                self.date(v, (52., mid), day, today);
                let mut due = f.due.iter().filter(|d| d.day == day);
                let Some(first) = due.next() else {
                    continue;
                };
                let more = due.count();
                let clock = first.when.rsplit(", ").next().unwrap_or("");
                let mut right = at.right();
                if more > 0 {
                    v.right(&Count::more(more), right, mid, 24., (TINY, 1), v.quiet());
                    right -= 28.
                }
                let wide = v.wide(clock, (LABEL, 1 | TABULAR)) + 1.;
                v.right(clock, right, mid, wide, (LABEL, 1 | TABULAR), v.quiet());
                v.text(&first.body, 96., mid, right - wide - 104., (BODY, 1), WHITE)
            }
            return;
        }
        v.text(&f.month, M, M + 6., at.room() - 60., (BODY, 1), WHITE);
        v.right(week, at.right(), M + 6., 58., (LABEL, 1), v.quiet());
        let step = at.room() / 7.;
        if at.small() {
            // A bar for each day, as tall as it is busy, with today lit.
            let most = f.busy.iter().copied().max().unwrap_or(0).max(3) as f32;
            for col in 0..7 {
                let x = c.snap(M + step * col as f32 + (step - 10.) / 2.);
                let today = self.week_of(col) == f.today;
                let share = f.busy[col] as f32 / most;
                let tall = (6. + 50. * share).round();
                let (ink, a) = if today { (v.hue, 1.) } else { (WHITE, 0.24) };
                c.fill(x, 104. - tall, 10., tall, 3., ink, a)
            }
            self.weekdays(v, (M, 118.), step, true);
            let due: usize = f.busy.iter().sum();
            let says = match due {
                0 => "Nothing due",
                1 => "1 thing due",
                n => {
                    let n = NUMBERS[n.min(31)];
                    let x = M + v.wide(n, (LABEL, 1)) + 4.;
                    v.text(n, M, at.foot() - 6., 20., (LABEL, 1), v.quiet());
                    return v.text("things due", x, at.foot() - 6., 90., (LABEL, 1), v.quiet());
                }
            };
            return v.text(says, M, at.foot() - 6., at.room(), (LABEL, 1), v.quiet());
        }
        self.weekdays(v, (M, 50.), step, false);
        for col in 0..7 {
            let day = self.week_of(col);
            let x = M + step * col as f32;
            self.date(v, (x + step / 2. - 14., 76.), day, day == f.today);
            // A mark for each thing due, up to three.
            let marks = f.busy[col].min(3);
            for k in 0..marks {
                let x = x + step / 2. + (k as f32 - (marks - 1) as f32 / 2.) * 7.;
                if v.dither() {
                    c.fill(c.snap(x - 2.), c.snap(98.), 4., 4., 0., v.hue, 1.)
                } else {
                    c.disc(x, 100., 2., 2., v.hue, 1.)
                }
            }
        }
        v.rule(114.);
        self.next(v, at.foot() - 8.)
    }
    /// A date 28 wide from `x`, marked where it is today's.
    fn date(&self, v: &View, (x, y): (f32, f32), day: i64, today: bool) {
        let number = NUMBERS[when::date(day).2 as usize];
        let type_ = (BODY, 1 | TABULAR);
        if today {
            self.mark(v, x + 14., y, 12.);
            let ink = on_accent(v.hue);
            v.c.inked(false, || v.centre(number, x, y, 28., type_, ink))
        } else {
            v.centre(number, x, y, 28., type_, WHITE)
        }
    }

    // ---- The agenda ----

    /// How many things the box has room for.
    fn lines(&self, at: &Plan) -> usize {
        match at.size {
            WidgetSize::Small => 1,
            WidgetSize::Medium => 3,
            WidgetSize::Large => ((at.h - 52. - 12.) / LINE) as usize,
        }
    }
    fn agenda(&self, v: &View) {
        let (at, f) = (v.at, &self.facts);
        let Some(first) = f.due.first() else {
            return v.empty(
                Glyph::Alarm,
                "Nothing due",
                "Reminders and timers you set show here",
            );
        };
        if at.small() {
            v.text(&first.when, M, M + 6., at.room(), (LABEL, 1), v.quiet());
            v.lines(&first.body, M, 52., at.room(), HEAD, 3);
            let more = f.due.len() - 1;
            if more > 0 {
                let more = Count::more(more);
                let y = at.foot() - 6.;
                v.text(&more, M, y, 40., (LABEL, 1), v.quiet());
                let x = M + v.wide(&more, (LABEL, 1)) + 4.;
                v.text("more", x, y, 60., (LABEL, 1), v.quiet())
            }
            return;
        }
        let (top, step) = if at.large() {
            v.text("Due", M, 24., 100., (17., 1), WHITE);
            (44., LINE)
        } else {
            (14., 46.)
        };
        for (i, due) in f.due.iter().take(self.lines(&at)).enumerate() {
            let y = top + step * i as f32;
            let action = Action::Note(due.id);
            v.lit(action, (8., y, at.w - 16., step), v.inner(8.).min(12.));
            let mid = y + step / 2.;
            // The nearest thing carries the accent.
            let (ink, a) = if i == 0 { (v.hue, 1.) } else { (WHITE, 0.28) };
            let bar = step - 18.;
            v.c.fill(M, v.c.snap(mid - bar / 2.), 3., bar, 1.5, ink, a);
            let wide = v.wide(&due.when, (LABEL, 1 | TABULAR)).min(130.) + 1.;
            v.right(
                &due.when,
                at.right(),
                mid,
                wide,
                (LABEL, 1 | TABULAR),
                v.quiet(),
            );
            v.text(
                &due.body,
                M + 12.,
                mid,
                at.room() - wide - 24.,
                (BODY, 1),
                WHITE,
            )
        }
    }
}
/// The ink that reads on the accent.
pub fn on_accent(hue: u32) -> u32 {
    if contrast(0x101014, hue) >= contrast(0xffffff, hue) {
        0x101014
    } else {
        0xffffff
    }
}
impl Part for Calendar {
    fn feed(&mut self, s: &Sources, _: &Plan) -> bool {
        let today = s.today();
        let units = s.prefs.measurement_system;
        let (year, month, day) = when::date(today);
        let first = today - day + 1;
        let count = (when::number(year + month / 12, month % 12 + 1, 1) - first) as usize;
        let start = usize::from(units == MeasurementSystem::Metric);
        let offset = (when::weekday(first) + 7 - start) % 7;
        let (digits, half) = when::clock(&s.now, s.prefs.clock_format);
        let due: Vec<_> = s
            .ahead()
            .into_iter()
            .map(|e| {
                let (day, when) = when::due_text(e.due, today, s.prefs);
                Due {
                    day,
                    when,
                    body: first_line(&e.body).to_owned(),
                    id: e.id,
                }
            })
            .collect();
        let sunday = when::week_start(today, units);
        let facts = Facts {
            today,
            first,
            count,
            offset,
            start,
            month: when::MONTHS[(month - 1) as usize].into(),
            year: year.to_string(),
            half,
            weeks: (0..(count + offset).div_ceil(7))
                .map(|row| {
                    let thursday = first - offset as i64 + row as i64 * 7 + 4 - start as i64;
                    format!("{year}  ·  Week {}", when::week(thursday))
                })
                .collect(),
            busy: std::array::from_fn(|n| {
                due.iter().filter(|d| d.day == sunday + n as i64).count()
            }),
            due,
        };
        self.on = self.on.filter(|row| *row < facts.rows());
        let changed = facts != self.facts || self.time.text != digits;
        self.time.set(&digits);
        self.facts = facts;
        changed
    }
    fn due(&self, s: &Sources, at: &Plan) -> f64 {
        // Only the large month has a clock. The others change with the day,
        // and with what is due, which is dropped when its time has come.
        let seconds = f64::from(s.now.wHour) * 3600.
            + f64::from(s.now.wMinute) * 60.
            + f64::from(s.now.wSecond);
        let next = s
            .ahead()
            .first()
            .map_or(f64::INFINITY, |e| (e.due - s.ms) as f64 / 1000. + 0.05);
        let clock = if at.face == 0 && at.large() {
            s.minute()
        } else {
            86_400. - seconds
        };
        clock.min(next)
    }
    fn step(&mut self, dt: f32, motion: Motion) -> bool {
        self.time.update(dt, motion == Motion::Reduced)
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        match (at.face, at.size) {
            (0, WidgetSize::Large) => {
                let row = self.row(at);
                for i in 0..self.facts.rows() {
                    out.push(Spot {
                        action: Action::Week(i as u8),
                        at: (10., FIRST - ROW / 2. + row * i as f32, at.w - 20., row),
                    })
                }
            }
            (AGENDA, WidgetSize::Medium | WidgetSize::Large) => {
                let (top, step) = if at.large() { (44., LINE) } else { (14., 46.) };
                for (i, due) in self.facts.due.iter().take(self.lines(at)).enumerate() {
                    out.push(Spot {
                        action: Action::Note(due.id),
                        at: (8., top + step * i as f32, at.w - 16., step),
                    })
                }
            }
            _ => {}
        }
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn called(&self, action: Action) -> Option<String> {
        let Action::Note(id) = action else {
            return None;
        };
        let due = self.facts.due.iter().find(|d| d.id == id)?;
        Some(format!("{}, {}", due.body, due.when))
    }
    fn point(&mut self, on: Option<Action>, _: bool) -> bool {
        let on = match on {
            Some(Action::Week(row)) => Some(row.into()),
            _ => None,
        };
        std::mem::replace(&mut self.on, on) != on
    }
    fn draw(&self, v: &View) {
        match v.at.face {
            WEEK => self.week(v),
            AGENDA => self.agenda(v),
            _ => self.month(v),
        }
    }
    fn natural(&self, at: &Plan) -> f32 {
        match at.face {
            WEEK => 48. + 7. * 36. + 8.,
            AGENDA if self.facts.due.is_empty() => 164.,
            AGENDA => 52. + self.facts.due.len().min(7) as f32 * LINE,
            _ => 100. + self.facts.rows() as f32 * ROW,
        }
    }
    fn glance(&self) -> Glance {
        let f = &self.facts;
        Glance {
            label: when::DAYS[when::weekday(f.today)].into(),
            figure: format!("{} {}", &f.month[..3], self.day_number()),
            words: f.due.first().map_or_else(
                || "Nothing due".into(),
                |due| format!("{}  {}", due.when, due.body),
            ),
            picture: Picture::Bars(
                f.busy.map(|n| 0.2 + 0.8 * (n as f32 / 4.).min(1.)).into(),
                (f.today - self.week_of(0)) as usize,
            ),
            action: Action::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::tests;
    fn month(set: &tests::Set) -> Calendar {
        let mut c = Calendar::default();
        let at = tests::plan(WidgetSize::Large, 0);
        c.feed(&set.sources(), &at);
        c
    }
    #[test]
    fn calendars_follow_regional_weeks_and_leap_days() {
        let mut set = tests::Set::new(InterfaceStyle::Sable);
        set.day(2024, 2, 29);
        for (units, offset) in [(MeasurementSystem::Us, 4), (MeasurementSystem::Metric, 3)] {
            set.prefs.measurement_system = units;
            let f = month(&set).facts;
            assert_eq!((f.offset, f.count, f.rows()), (offset, 29, 5))
        }
        set.prefs.measurement_system = MeasurementSystem::Us;
        set.day(2026, 8, 1);
        assert_eq!(month(&set).facts.rows(), 6);
        set.day(2026, 12, 31);
        assert_eq!(month(&set).facts.count, 31)
    }
    #[test]
    fn weeks_are_numbered_across_the_turn_of_the_year() {
        let mut set = tests::Set::new(InterfaceStyle::Sable);
        for units in [MeasurementSystem::Us, MeasurementSystem::Metric] {
            set.prefs.measurement_system = units;
            set.day(2026, 12, 21);
            let december = month(&set).facts.weeks;
            assert_eq!(december.first().unwrap(), "2026  ·  Week 49");
            assert_eq!(december.last().unwrap(), "2026  ·  Week 53");
            // The first days of 2027 belong to the last week of 2026.
            set.day(2027, 1, 4);
            assert_eq!(month(&set).facts.weeks[0], "2027  ·  Week 53")
        }
        set.day(2024, 12, 30);
        assert_eq!(month(&set).facts.weeks.last().unwrap(), "2024  ·  Week 1")
    }
    #[test]
    fn the_pointer_finds_a_week_and_leaves_it() {
        let set = tests::Set::new(InterfaceStyle::Sable);
        let s = set.sources();
        for w in [304., LONG] {
            let mut card = Widget::card(WidgetKind::Calendar, w, &s);
            // The first row is centred on the height it is drawn at.
            assert!(card.point(Some((100., FIRST))));
            assert_eq!(card.over.target, Some(Action::Week(0)));
            assert!(!card.point(Some((140., FIRST + 5.))));
            assert!(card.point(Some((140., FIRST + 4. * ROW))));
            assert_eq!(card.over.target, Some(Action::Week(4)));
            assert!(card.point(Some((140., 40.))) && card.point(None));
            // Pointing at a week is all there is to it.
            assert!(!card.press(140., FIRST) || card.release(140., FIRST).is_none())
        }
    }
}
