//! Questions about days: how long until one, or which one it is some time
//! from now. The caller says what day it is today, so nothing here asks the
//! clock.
use crate::Answer;
use arrayvec::ArrayString;
use std::fmt::Write;

const MONTHS: [&str; 12] = [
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
];
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// A day of the calendar in use today. The order of the fields is time's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}
impl Day {
    /// None for a day there is not, such as the 30th of February.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        let real = (1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=length(year, month)).contains(&day);
        real.then_some(Self { year, month, day })
    }
    /// Days since the first of March of the year nought.
    fn number(self) -> i64 {
        let early = self.month <= 2;
        let year = i64::from(self.year) - i64::from(early);
        let month = i64::from(self.month) + if early { 9 } else { -3 };
        year * 365 + year.div_euclid(4) - year.div_euclid(100)
            + year.div_euclid(400)
            + (153 * month + 2) / 5
            + i64::from(self.day)
            - 1
    }
    pub fn plus(self, days: i64) -> Option<Self> {
        let n = self.number().checked_add(days)?;
        // The year it falls in, from the mean length of one.
        let mut year = (n * 400).div_euclid(146_097);
        let start = |y: i64| y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
        if n < start(year) {
            year -= 1
        } else if n >= start(year + 1) {
            year += 1
        }
        let rest = n - start(year);
        let month = (5 * rest + 2) / 153;
        let day = rest - (153 * month + 2) / 5 + 1;
        let (month, late) = if month < 10 {
            (month + 3, 0)
        } else {
            (month - 9, 1)
        };
        Self::new(i32::try_from(year + late).ok()?, month as u32, day as u32)
    }
    /// The same day some months on, or the last of a shorter month.
    fn plus_months(self, months: i64) -> Option<Self> {
        let n = i64::from(self.year) * 12 + i64::from(self.month) - 1 + months;
        let (year, month) = (
            i32::try_from(n.div_euclid(12)).ok()?,
            n.rem_euclid(12) as u32 + 1,
        );
        let day = (1..=9999)
            .contains(&year)
            .then(|| self.day.min(length(year, month)))?;
        Self::new(year, month, day)
    }
    /// Nought for Monday to six for Sunday.
    pub fn weekday(self) -> usize {
        (self.number() + 2).rem_euclid(7) as usize
    }
    pub fn weekday_name(self) -> &'static str {
        DAYS[self.weekday()]
    }
    pub fn month_name(self) -> &'static str {
        MONTHS[self.month as usize - 1]
    }
    /// How many days its month has.
    pub fn month_length(self) -> u32 {
        length(self.year, self.month)
    }
}
fn length(year: i32, month: u32) -> u32 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// What was asked about a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dated {
    pub today: Day,
    pub day: Day,
    /// Days from today, less than nought for one that has passed.
    pub away: i64,
    /// The number of days was asked for. Otherwise the day itself was.
    pub counted: bool,
}
impl Dated {
    /// The answer as it is copied.
    pub fn answer(&self) -> Option<Answer> {
        let mut text = ArrayString::new();
        if self.counted {
            let n = self.away.abs();
            write!(text, "{n} {}", if n == 1 { "day" } else { "days" }).ok()?
        } else {
            let d = self.day;
            write!(
                text,
                "{} {} {} {}",
                d.weekday_name(),
                d.day,
                d.month_name(),
                d.year
            )
            .ok()?
        }
        Some(Answer { text, rgb: None })
    }
}
/// The start of a name of at least three letters.
fn named(word: &str, names: &[&str]) -> Option<usize> {
    let start = |n: &&str| {
        n.get(..word.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(word))
    };
    (word.len() >= 3).then(|| names.iter().position(|n| start(&n)))?
}
/// “25 dec”, “dec 25 2027”, “friday” or “christmas”: the next one there is,
/// or the last one with `past`. A year that is given is kept.
fn day(text: &str, today: Day, past: bool) -> Option<Day> {
    let text = text.trim();
    match text {
        "today" => return Some(today),
        "tomorrow" => return today.plus(1),
        "yesterday" => return today.plus(-1),
        "christmas" => return day("25 december", today, past),
        "new year" | "new year's day" => return day("1 january", today, past),
        _ => (),
    }
    if let Some(at) = named(text, &DAYS) {
        let ahead = (at as i64 - today.weekday() as i64).rem_euclid(7);
        let ahead = if past { ahead - 7 } else { ahead };
        return today.plus(if ahead == 0 { 7 } else { ahead });
    }
    let (mut month, mut date, mut year) = (None, None, None);
    for word in text.split([' ', ',']).filter(|w| !w.is_empty()) {
        let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let tail = &word[digits.len()..];
        if let Some(m) = named(word, &MONTHS).filter(|_| month.is_none()) {
            month = Some(m as u32 + 1)
        } else if digits.len() == 4 && tail.is_empty() && year.is_none() {
            year = Some(digits.parse().ok()?)
        } else if matches!(tail, "" | "st" | "nd" | "rd" | "th") && date.is_none() {
            date = Some(digits.parse().ok()?)
        } else {
            return None;
        }
    }
    let (month, date) = (month?, date?);
    if let Some(year) = year {
        return Day::new(year, month, date);
    }
    // A leap day waits for its year.
    (0..9)
        .map(|n| today.year + if past { -n } else { n })
        .filter_map(|year| Day::new(year, month, date))
        .find(|d| if past { *d <= today } else { *d >= today })
}
/// “3 weeks” from a day.
fn span(text: &str, from: Day, back: bool) -> Option<Day> {
    let (count, unit) = text.trim().split_once(' ')?;
    let count: i64 = match count {
        "a" | "an" | "one" => 1,
        n if n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit()) => n.parse().ok()?,
        _ => return None,
    };
    let n = if back { -count } else { count };
    match unit.trim() {
        "day" | "days" => from.plus(n),
        "week" | "weeks" => from.plus(n * 7),
        "month" | "months" => from.plus_months(n),
        "year" | "years" => from.plus_months(n * 12),
        _ => None,
    }
}
/// Read a question about days. It has to be one: a day's name alone may be
/// the name of a file.
pub fn date(input: &str, today: Day) -> Option<Dated> {
    if input.len() > 64 {
        return None;
    }
    let text = input.trim().to_ascii_lowercase();
    let after = |starts: &[&str]| starts.iter().find_map(|s| text.strip_prefix(s));
    let counted = after(&["days until ", "days till ", "days to ", "how long until "])
        .and_then(|rest| day(rest, today, false))
        .or_else(|| after(&["days since "]).and_then(|rest| day(rest, today, true)));
    let asked = || {
        if let Some(rest) = after(&["in "]) {
            return span(rest, today, false);
        }
        if let Some(rest) = after(&["next "]) {
            return named(rest, &DAYS).and_then(|_| day(rest, today, false));
        }
        for (end, back) in [(" from now", false), (" from today", false), (" ago", true)] {
            if let Some(rest) = text.strip_suffix(end) {
                return span(rest, today, back);
            }
        }
        let (from, rest, back) = text
            .split_once(" + ")
            .map(|(a, b)| (a, b, false))
            .or_else(|| text.split_once(" - ").map(|(a, b)| (a, b, true)))?;
        span(rest, day(from, today, false)?, back)
    };
    let (found, counted) = match counted {
        Some(day) => (day, true),
        None => (asked()?, false),
    };
    Some(Dated {
        today,
        day: found,
        away: found.number() - today.number(),
        counted,
    })
}

#[test]
fn days_are_counted_across_months_years_and_leap_days() {
    let day = |y, m, d| Day::new(y, m, d).unwrap();
    // A Wednesday.
    let today = day(2026, 12, 23);
    assert_eq!(today.weekday_name(), "Wednesday");
    for (q, text, found) in [
        ("days until 25 dec", "2 days", day(2026, 12, 25)),
        ("Days until christmas", "2 days", day(2026, 12, 25)),
        ("days until march 1st", "68 days", day(2027, 3, 1)),
        ("days until 1 jan 2030", "1105 days", day(2030, 1, 1)),
        ("days till tomorrow", "1 day", day(2026, 12, 24)),
        ("days since 20 december", "3 days", day(2026, 12, 20)),
        ("days since 24 dec", "364 days", day(2025, 12, 24)),
        ("in 3 weeks", "Wednesday 13 January 2027", day(2027, 1, 13)),
        (
            "45 days from now",
            "Saturday 6 February 2027",
            day(2027, 2, 6),
        ),
        ("2 months ago", "Friday 23 October 2026", day(2026, 10, 23)),
        ("today + 9 days", "Friday 1 January 2027", day(2027, 1, 1)),
        ("next friday", "Friday 25 December 2026", day(2026, 12, 25)),
        ("next wed", "Wednesday 30 December 2026", day(2026, 12, 30)),
    ] {
        let found_day = date(q, today).unwrap_or_else(|| panic!("{q}"));
        assert_eq!(found_day.day, found, "{q}");
        assert_eq!(found_day.answer().unwrap().text.as_str(), text, "{q}")
    }
    // The last of a month stays the last of a shorter one.
    let end = date("in 1 month", day(2027, 1, 31)).unwrap();
    assert_eq!(end.day, day(2027, 2, 28));
    let leap = date("days until 29 feb", day(2026, 3, 1)).unwrap();
    assert_eq!(leap.day, day(2028, 2, 29));
    // There and back through four centuries, on every day of each year in
    // turn, and on both sides of every one of them.
    let start = day(1900, 1, 1);
    for n in (1..146_097).step_by(23) {
        let [before, at] = [n - 1, n].map(|n| start.plus(n).unwrap());
        assert!(before < at && before.number() + 1 == at.number());
        assert_eq!(at.number() - start.number(), n)
    }
    for q in [
        "friday",
        "25 dec",
        "today",
        "in",
        "in 3 parts",
        "days until",
        "days until 31 feb 2027",
        "days until dawn",
        "in 9999999 days",
        "next level",
        "3 - 2",
        "a - b",
        "days until 25 dec é",
    ] {
        assert!(date(q, today).is_none(), "{q}")
    }
}
