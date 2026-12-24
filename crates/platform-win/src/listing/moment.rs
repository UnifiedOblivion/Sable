//! When a file was written, on the clock of this PC. Windows is asked once
//! for each quarter of a day, and the rest is arithmetic, so a page of rows
//! costs nothing to redraw.
use super::*;
use std::cell::RefCell;
use windows::Win32::System::{SystemInformation::GetSystemTimeAsFileTime, Time::*};

/// A moment as people write it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    /// Days since 1601, to count between two of them.
    pub days: i64,
}
const SECOND: i64 = 10_000_000;
const DAY: i64 = 86_400 * SECOND;
/// Summer time begins and ends on a quarter of an hour in every zone.
const PART: i64 = DAY / 96;

/// How far the clock on the wall is ahead, at a moment.
fn ahead(time: i64) -> i64 {
    thread_local! {
        static KEPT: RefCell<[(i64, i64); 64]> = const { RefCell::new([(i64::MIN, 0); 64]) };
    }
    let part = time.div_euclid(PART);
    KEPT.with_borrow_mut(|kept| {
        let slot = &mut kept[part.rem_euclid(64) as usize];
        if slot.0 != part {
            let whole = part * PART;
            let utc = FILETIME {
                dwLowDateTime: whole as u32,
                dwHighDateTime: (whole >> 32) as u32,
            };
            let (mut a, mut b, mut local) = Default::default();
            let found = unsafe {
                FileTimeToSystemTime(&utc, &mut a)
                    .and_then(|_| SystemTimeToTzSpecificLocalTime(None, &a, &mut b))
                    .and_then(|_| SystemTimeToFileTime(&b, &mut local))
            };
            let local = (local.dwHighDateTime as i64) << 32 | local.dwLowDateTime as i64;
            *slot = (part, if found.is_ok() { local - whole } else { 0 })
        }
        slot.1
    })
}
impl Moment {
    /// From Windows' own count: 100 ns since 1601.
    pub fn of(time: i64) -> Self {
        let local = time.max(0) + ahead(time.max(0));
        let days = local.div_euclid(DAY);
        let rest = local.rem_euclid(DAY) / (60 * SECOND);
        // Days since the first of March of the year 0, whose leap day is its
        // last, make every month begin at the same place in every year.
        let z = days + 584_694;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Self {
            year: (yoe + era * 400 + i64::from(month <= 2)) as i32,
            month: month as u8,
            day: (doy - (153 * mp + 2) / 5 + 1) as u8,
            hour: (rest / 60) as u8,
            minute: (rest % 60) as u8,
            days,
        }
    }
    pub fn now() -> Self {
        Self::of(now_ticks())
    }
}
/// The present moment as Windows counts it.
pub fn now_ticks() -> i64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64
}

#[test]
fn a_moment_is_what_windows_says_it_is() {
    // Across two centuries, by steps that meet every month and hour.
    for i in 0..4000i64 {
        let time = 116_444_736_000_000_000 - 40 * 365 * DAY + i * (18 * DAY + 77 * 60 * SECOND);
        let utc = FILETIME {
            dwLowDateTime: time as u32,
            dwHighDateTime: (time >> 32) as u32,
        };
        let (mut a, mut b) = Default::default();
        unsafe {
            FileTimeToSystemTime(&utc, &mut a).unwrap();
            SystemTimeToTzSpecificLocalTime(None, &a, &mut b).unwrap()
        }
        let m = Moment::of(time);
        assert_eq!(
            (m.year, m.month, m.day, m.hour, m.minute),
            (
                b.wYear as i32,
                b.wMonth as u8,
                b.wDay as u8,
                b.wHour as u8,
                b.wMinute as u8
            )
        )
    }
    assert!(Moment::now() > Moment::of(now_ticks() - DAY))
}
