//! Local-time conversions use today's date in the source city and Windows' daylight rules.
use std::sync::OnceLock;
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{SystemInformation::GetSystemTime, Time::*},
};

type Zone = DYNAMIC_TIME_ZONE_INFORMATION;
#[derive(Debug)]
pub struct Reading {
    pub city: &'static str,
    pub clock: String,
    pub date: String,
    /// Seconds since midnight there, for a dial.
    pub time: f32,
}
#[derive(Debug)]
pub struct Conversion(pub Reading, pub Reading);

fn city(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "" | "here" | "local" | "my time" => ("Here", ""),
        "utc" | "gmt" => ("UTC", "UTC"),
        "london" | "uk" => ("London", "GMT Standard Time"),
        "dublin" => ("Dublin", "GMT Standard Time"),
        "paris" => ("Paris", "Romance Standard Time"),
        "madrid" => ("Madrid", "Romance Standard Time"),
        "berlin" => ("Berlin", "W. Europe Standard Time"),
        "rome" => ("Rome", "W. Europe Standard Time"),
        "amsterdam" => ("Amsterdam", "W. Europe Standard Time"),
        "athens" => ("Athens", "GTB Standard Time"),
        "moscow" => ("Moscow", "Russian Standard Time"),
        "nyc" | "new york" | "et" | "eastern" => ("New York", "Eastern Standard Time"),
        "boston" => ("Boston", "Eastern Standard Time"),
        "toronto" => ("Toronto", "Eastern Standard Time"),
        "chicago" | "ct" | "central" => ("Chicago", "Central Standard Time"),
        "denver" | "mt" | "mountain" => ("Denver", "Mountain Standard Time"),
        "phoenix" => ("Phoenix", "US Mountain Standard Time"),
        "la" | "los angeles" | "pt" | "pacific" => ("Los Angeles", "Pacific Standard Time"),
        "sf" | "san francisco" => ("San Francisco", "Pacific Standard Time"),
        "seattle" => ("Seattle", "Pacific Standard Time"),
        "vancouver" => ("Vancouver", "Pacific Standard Time"),
        "honolulu" | "hawaii" => ("Honolulu", "Hawaiian Standard Time"),
        "mexico city" => ("Mexico City", "Central Standard Time (Mexico)"),
        "sao paulo" | "são paulo" => ("São Paulo", "E. South America Standard Time"),
        "dubai" => ("Dubai", "Arabian Standard Time"),
        "delhi" | "new delhi" | "india" => ("Delhi", "India Standard Time"),
        "mumbai" => ("Mumbai", "India Standard Time"),
        "singapore" => ("Singapore", "Singapore Standard Time"),
        "bangkok" => ("Bangkok", "SE Asia Standard Time"),
        "beijing" => ("Beijing", "China Standard Time"),
        "shanghai" => ("Shanghai", "China Standard Time"),
        "hong kong" => ("Hong Kong", "China Standard Time"),
        "tokyo" | "japan" => ("Tokyo", "Tokyo Standard Time"),
        "seoul" => ("Seoul", "Korea Standard Time"),
        "sydney" => ("Sydney", "AUS Eastern Standard Time"),
        "melbourne" => ("Melbourne", "AUS Eastern Standard Time"),
        "auckland" => ("Auckland", "New Zealand Standard Time"),
        "cape town" => ("Cape Town", "South Africa Standard Time"),
        _ => return None,
    })
}
fn zone(id: &str) -> Option<Zone> {
    if id.is_empty() {
        let mut here = Zone::default();
        return (unsafe { GetDynamicTimeZoneInformation(&mut here) } != u32::MAX).then_some(here);
    }
    static ZONES: OnceLock<Vec<(String, Zone)>> = OnceLock::new();
    let zones = ZONES.get_or_init(|| {
        (0..512)
            .map_while(|i| {
                let mut z = Zone::default();
                if unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } != 0 {
                    return None;
                }
                let len = z
                    .TimeZoneKeyName
                    .iter()
                    .position(|&ch| ch == 0)
                    .unwrap_or(z.TimeZoneKeyName.len());
                Some((String::from_utf16_lossy(&z.TimeZoneKeyName[..len]), z))
            })
            .collect()
    });
    zones.iter().find(|(k, _)| k == id).map(|(_, z)| *z)
}
fn local(utc: &SYSTEMTIME, z: &Zone) -> Option<SYSTEMTIME> {
    let mut t = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(z), utc, &mut t) }.ok()?;
    Some(t)
}
fn minutes(t: &SYSTEMTIME) -> Option<i64> {
    let mut ft = FILETIME::default();
    unsafe { SystemTimeToFileTime(t, &mut ft) }.ok()?;
    Some((((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64) / 600_000_000)
}
fn reading(city: &'static str, t: SYSTEMTIME, utc: i64, ampm: bool) -> Option<Reading> {
    let offset = minutes(&t)? - utc;
    let h = t.wHour;
    let clock = if ampm {
        format!(
            "{}:{:02} {}",
            (h + 11) % 12 + 1,
            t.wMinute,
            if h < 12 { "AM" } else { "PM" }
        )
    } else {
        format!("{h:02}:{:02}", t.wMinute)
    };
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .get(t.wMonth as usize - 1)?;
    let date = format!(
        "{month} {}   ·   UTC{}{:02}:{:02}",
        t.wDay,
        if offset < 0 { "−" } else { "+" },
        offset.abs() / 60,
        offset.abs() % 60
    );
    let time = f32::from(t.wHour) * 3600. + f32::from(t.wMinute) * 60.;
    Some(Reading {
        city,
        clock,
        date,
        time,
    })
}
pub fn convert(query: &str, ampm: bool) -> Option<Conversion> {
    let q = query.trim();
    if q.len() > 90 || !q.as_bytes().first()?.is_ascii_digit() || !q.contains(' ') {
        return None;
    }
    at(q, ampm, unsafe { GetSystemTime() })
}
fn at(q: &str, ampm: bool, now: SYSTEMTIME) -> Option<Conversion> {
    let q = q.to_ascii_lowercase();
    let (from, to) = q.split_once(" in ").or_else(|| q.split_once(" to "))?;
    if to.trim().is_empty() {
        return None;
    }
    let n = from
        .find(|ch: char| !ch.is_ascii_digit() && ch != ':')
        .unwrap_or(from.len());
    let (hour, min) = from[..n].split_once(':').unwrap_or((&from[..n], "00"));
    if hour.len() > 2 || min.len() != 2 {
        return None;
    }
    let mut hour: u16 = hour.parse().ok()?;
    let min: u16 = min.parse().ok()?;
    let mut tail = from[n..].trim();
    if let Some(x) = tail
        .strip_prefix("am")
        .or_else(|| tail.strip_prefix("pm"))
        .filter(|x| x.is_empty() || x.starts_with(' '))
    {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if tail.starts_with("pm") { 12 } else { 0 };
        tail = x.trim();
    }
    if min >= 60 || hour >= 24 {
        return None;
    }
    let (a, source) = city(tail)?;
    let (b, dest) = city(to.trim())?;
    let z = zone(source)?;
    let wall = SYSTEMTIME {
        wHour: hour,
        wMinute: min,
        wSecond: 0,
        wMilliseconds: 0,
        ..local(&now, &z)?
    };
    let mut utc = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTimeEx(Some(&z), &wall, &mut utc) }.ok()?;
    // Reject skipped or repeated local times rather than guessing a meeting time.
    let stamp = minutes(&utc)?;
    let original = minutes(&wall)?;
    if minutes(&local(&utc, &z)?)? != original {
        return None;
    }
    let shift = (z.DaylightBias - z.StandardBias).abs() as i64;
    if shift > 0 {
        for candidate in [stamp - shift, stamp + shift] {
            let ft = candidate * 600_000_000;
            let mut other = SYSTEMTIME::default();
            unsafe {
                FileTimeToSystemTime(
                    &FILETIME {
                        dwLowDateTime: ft as u32,
                        dwHighDateTime: (ft >> 32) as u32,
                    },
                    &mut other,
                )
            }
            .ok()?;
            if minutes(&local(&other, &z)?)? == original {
                return None;
            }
        }
    }
    Some(Conversion(
        reading(a, wall, stamp, ampm)?,
        reading(b, local(&utc, &zone(dest)?)?, stamp, ampm)?,
    ))
}
#[test]
fn cities_respect_date_dst_and_fractional_offsets() {
    let date = |m, d| SYSTEMTIME {
        wYear: 2026,
        wMonth: m,
        wDay: d,
        wHour: 13,
        ..Default::default()
    };
    for (q, m, d, want) in [
        ("12pm new york in london", 12, 17, "5:00 PM"),
        ("12 pm nyc to london", 3, 17, "4:00 PM"),
        ("5:30 utc to delhi", 5, 9, "11:00 AM"),
        ("12am tokyo to utc", 1, 1, "3:00 PM"),
    ] {
        assert_eq!(at(q, true, date(m, d)).unwrap().1.clock, want);
    }
    assert!(at("12am tokyo to utc", false, date(1, 1))
        .unwrap()
        .1
        .date
        .starts_with("Dec 31"));
    assert_eq!(
        at("12pm here in london", true, date(12, 17))
            .unwrap()
            .0
            .clock,
        "12:00 PM"
    );
    for q in [
        "25:00 to tokyo",
        "3:61 in paris",
        "0pm in berlin",
        "12 kg to lb",
        "9am to nowhere",
    ] {
        assert!(at(q, false, date(3, 17)).is_none())
    }
    assert!(at("2:30 nyc to london", false, date(3, 8)).is_none());
    assert!(at("1:30 nyc to london", false, date(11, 1)).is_none());
}
