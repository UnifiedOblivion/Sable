//! Days and hours for the widgets. A day is counted from the first of 1970,
//! so a week or a month is plain arithmetic, and only the turn from a moment
//! to a local day asks Windows.
use super::*;
use windows::Win32::System::{
    SystemInformation::GetLocalTime,
    Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx,
        TzSpecificLocalTimeToSystemTimeEx,
    },
};

/// 1970 as Windows counts, in milliseconds.
const EPOCH: u64 = 11_644_473_600_000;
pub const DAY_MS: u64 = 86_400_000;

pub fn now() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}
fn stamp(t: &SYSTEMTIME) -> Option<u64> {
    let mut ft = FILETIME::default();
    unsafe { SystemTimeToFileTime(t, &mut ft).ok()? }
    ((u64::from(ft.dwHighDateTime) << 32 | u64::from(ft.dwLowDateTime)) / 10_000).checked_sub(EPOCH)
}
/// A moment as the local clock and calendar had it.
pub fn local(ms: u64) -> Option<SYSTEMTIME> {
    let ticks = ms.checked_add(EPOCH)?.checked_mul(10_000)?;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut out).ok()?;
    }
    Some(out)
}
/// The moment the local day of `ms` began. A day that lost or gained an hour
/// is as long as it was.
pub fn midnight(ms: u64) -> Option<u64> {
    let mut day = local(ms)?;
    (day.wHour, day.wMinute, day.wSecond, day.wMilliseconds) = (0, 0, 0, 0);
    moment(&day).filter(|at| *at <= ms)
}
/// The moment the local clock and calendar read this.
pub fn moment(local: &SYSTEMTIME) -> Option<u64> {
    let mut utc = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTimeEx(None, local, &mut utc).ok()? }
    stamp(&utc)
}
/// The number of a day.
pub fn number(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
pub fn day_of(t: &SYSTEMTIME) -> i64 {
    number(
        i64::from(t.wYear),
        i64::from(t.wMonth.clamp(1, 12)),
        i64::from(t.wDay.max(1)),
    )
}
/// The year, the month and the day of a number.
pub fn date(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(month <= 2),
        month,
        doy - (153 * mp + 2) / 5 + 1,
    )
}
/// Nought is a Sunday.
pub fn weekday(day: i64) -> usize {
    (day + 4).rem_euclid(7) as usize
}
/// The first day of the week `day` is in.
pub fn week_start(day: i64, units: MeasurementSystem) -> i64 {
    let start = usize::from(units == MeasurementSystem::Metric);
    day - (weekday(day) + 7 - start) as i64 % 7
}
/// The ISO week `day` is in, counted from one.
pub fn week(day: i64) -> i64 {
    // The week belongs to the year its Thursday is in.
    let thursday = week_start(day, MeasurementSystem::Metric) + 3;
    (thursday - number(date(thursday).0, 1, 1)) / 7 + 1
}
pub fn key(day: i64) -> String {
    let (y, m, d) = date(day);
    format!("{y:04}-{m:02}-{d:02}")
}
pub fn from_key(key: &str) -> Option<i64> {
    let mut parts = key.split('-').map(|n| n.parse::<i64>().ok());
    let day = number(parts.next()??, parts.next()??, parts.next()??);
    // The thirtieth of February would come back as another day.
    (self::key(day) == key).then_some(day)
}
pub const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
pub const MONTHS: [&str; 12] = [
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
/// `December 21`, or `21 December`.
pub fn day_text(day: i64, units: MeasurementSystem) -> String {
    let (_, m, d) = date(day);
    let month = MONTHS[(m - 1) as usize];
    match units {
        MeasurementSystem::Us => format!("{month} {d}"),
        MeasurementSystem::Metric => format!("{d} {month}"),
    }
}
/// The clock without the half of the day, and the half: `8:39` and `PM`.
pub fn clock(t: &SYSTEMTIME, format: ClockFormat) -> (String, String) {
    let text = native::clock_text(t.wHour, t.wMinute, format);
    match text.split_once(' ') {
        Some((digits, half)) => (digits.to_owned(), half.to_owned()),
        None => (text, String::new()),
    }
}
/// When something is due, as seen from the day `today`: `4:30 PM`, `Tomorrow,
/// 9:00 AM`, `Friday`, or the date.
pub fn due_text(ms: u64, today: i64, p: &Preferences) -> (i64, String) {
    let Some(t) = local(ms) else {
        return (today, String::new());
    };
    let day = day_of(&t);
    let time = native::clock_text(t.wHour, t.wMinute, p.clock_format);
    let text = match day - today {
        0 => time,
        1 => format!("Tomorrow, {time}"),
        2..=6 => format!("{}, {time}", &DAYS[weekday(day)][..3]),
        _ => {
            let (_, m, d) = date(day);
            let month = &MONTHS[(m - 1) as usize][..3];
            match p.measurement_system {
                MeasurementSystem::Us => format!("{month} {d}, {time}"),
                MeasurementSystem::Metric => format!("{d} {month}, {time}"),
            }
        }
    };
    (day, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_are_counted_across_months_years_and_leaps() {
        assert_eq!(number(1970, 1, 1), 0);
        assert_eq!(weekday(0), 4);
        for (y, m, d) in [(2024, 2, 29), (2026, 12, 21), (2027, 1, 1), (2000, 3, 1)] {
            assert_eq!(date(number(y, m, d)), (y, m, d))
        }
        assert_eq!(number(2027, 1, 1) - number(2026, 12, 31), 1);
        let monday = number(2026, 12, 21);
        assert_eq!(weekday(monday), 1);
        assert_eq!(week_start(monday, MeasurementSystem::Metric), monday);
        assert_eq!(week_start(monday, MeasurementSystem::Us), monday - 1);
        assert_eq!(
            week_start(monday - 1, MeasurementSystem::Metric),
            monday - 7
        );
    }
    #[test]
    fn weeks_are_numbered_across_the_turn_of_the_year() {
        for ((y, m, d), week_) in [
            ((2026, 12, 21), 52),
            ((2026, 12, 31), 53),
            // The first days of 2027 belong to the last week of 2026.
            ((2027, 1, 3), 53),
            ((2027, 1, 4), 1),
            ((2024, 12, 30), 1),
        ] {
            assert_eq!(week(number(y, m, d)), week_, "{y}-{m}-{d}")
        }
    }
    #[test]
    fn keys_are_days_that_exist() {
        assert_eq!(key(number(2026, 3, 9)), "2026-03-09");
        assert_eq!(from_key("2028-02-29"), Some(number(2028, 2, 29)));
        for bad in [
            "2026-02-29",
            "2026-1-01",
            "",
            "Monday",
            "2026-12",
            "2026-12-01x",
        ] {
            assert_eq!(from_key(bad), None, "{bad}")
        }
    }
    #[test]
    fn a_moment_lies_in_its_own_local_day() {
        let now = artifacts::now_ms();
        let start = midnight(now).unwrap();
        assert!(start <= now && now - start < DAY_MS + 3_600_000);
        assert_eq!(day_of(&local(start).unwrap()), day_of(&local(now).unwrap()));
        assert_eq!(
            day_of(&local(start - 1).unwrap()) + 1,
            day_of(&local(now).unwrap())
        )
    }
}
