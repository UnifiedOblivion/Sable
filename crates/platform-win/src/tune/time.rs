//! The time zone, the clock and the week.
use super::registry as reg;
use super::*;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Globalization::*,
        Security::*,
        System::{
            Threading::{GetCurrentProcess, OpenProcessToken},
            Time::*,
        },
    },
};

fn text(units: &[u16]) -> String {
    let end = units.iter().position(|c| *c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}
/// The name of a zone in the registry is its name in every language.
pub struct Zone;
const ZONES: &str = r"L\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\";
fn all_zones() -> impl Iterator<Item = DYNAMIC_TIME_ZONE_INFORMATION> {
    (0..).map_while(|i| {
        let mut zone = Default::default();
        (unsafe { EnumDynamicTimeZoneInformation(i, &mut zone) } == 0).then_some(zone)
    })
}
fn shown(key: &str) -> String {
    reg::text(&format!(r"{ZONES}{key}\Display")).unwrap_or(key.into())
}
/// Places that Windows' own list does not name, by the zone they are in.
const PLACES: [(&str, &str); 10] = [
    ("new york|boston|miami|toronto", "Eastern Standard Time"),
    ("los angeles|san francisco|seattle", "Pacific Standard Time"),
    ("chicago|dallas|houston", "Central Standard Time"),
    ("denver", "Mountain Standard Time"),
    ("frankfurt|munich|zurich|oslo", "W. Europe Standard Time"),
    ("barcelona|milan", "Romance Standard Time"),
    ("shanghai", "China Standard Time"),
    ("delhi|bangalore", "India Standard Time"),
    ("dubai", "Arabian Standard Time"),
    ("utc|gmt zero", "UTC"),
];
impl Door for Zone {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let mut zone = Default::default();
        unsafe { GetDynamicTimeZoneInformation(&mut zone) };
        let name = text(&zone.TimeZoneKeyName);
        (!name.is_empty()).then_some(name).ok_or(Fault::Page)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let zone = all_zones()
            .find(|z| text(&z.TimeZoneKeyName) == state)
            .ok_or(Fault::Page)?;
        // Every user has this right, and it is asleep until it is asked for.
        unsafe {
            let mut token = HANDLE::default();
            let how = TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY;
            OpenProcessToken(GetCurrentProcess(), how, &mut token)?;
            let token = crate::Process(token);
            let mut right = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                ..Default::default()
            };
            right.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let luid = &mut right.Privileges[0].Luid;
            LookupPrivilegeValueW(None, w!("SeTimeZonePrivilege"), luid)?;
            AdjustTokenPrivileges(token.0, false, Some(&right), 0, None, None)?;
            SetDynamicTimeZoneInformation(&zone)?;
        }
        reg::tell('l');
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        let Value::Name(said) = want else {
            return Err(Fault::Page);
        };
        let said = said.to_lowercase();
        let known = PLACES
            .iter()
            .find(|(names, _)| names.split('|').any(|n| n == said));
        if let Some((_, zone)) = known {
            return Ok((*zone).into());
        }
        let keys: Vec<_> = all_zones().map(|z| text(&z.TimeZoneKeyName)).collect();
        // By the cities behind the hours: "(UTC+01:00) Amsterdam, Berlin".
        let city = |key: &&String| {
            let shown = shown(key).to_lowercase();
            let cities = shown.split_once(')').map_or(shown.as_str(), |(_, c)| c);
            cities.split(',').any(|c| c.trim() == said)
        };
        let whole: Vec<_> = keys.iter().filter(city).cloned().collect();
        let found = if whole.is_empty() { &keys } else { &whole };
        apps::one_of(found.iter().map(|k| shown(k)).collect(), &said)
            .or_else(|e| match e {
                Fault::NotHere(_) => apps::one_of(keys.clone(), &said),
                e => Err(e),
            })
            .and_then(|name| {
                keys.into_iter()
                    .find(|k| *k == name || shown(k) == name)
                    .ok_or(Fault::Page)
            })
            .map_err(|e| match e {
                Fault::NotHere(_) => Fault::Wrong("a city or a zone of Windows' list".into()),
                e => e,
            })
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::Name(shown(state)))
    }
}

fn locale(what: u32) -> Res<String> {
    let mut out = [0u16; 80];
    // The person's own, with their changes.
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut out)) };
    (n > 0).then(|| text(&out)).ok_or(Fault::Page)
}
fn set_locale(what: u32, to: &str) -> Res<()> {
    may()?;
    const MINE: u32 = 0x400;
    unsafe { SetLocaleInfoW(MINE, what, &HSTRING::from(to))? };
    Ok(())
}
/// Twelve or twenty-four hours: how the time is written, short and long.
pub struct Clock;
impl Door for Clock {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(format!(
            "{}\n{}",
            locale(LOCALE_SSHORTTIME)?,
            locale(LOCALE_STIMEFORMAT)?
        ))
    }
    fn write(&self, state: &str) -> Res<()> {
        let (short, long) = state.split_once('\n').ok_or(Fault::Page)?;
        set_locale(LOCALE_SSHORTTIME, short)?;
        set_locale(LOCALE_STIMEFORMAT, long)?;
        reg::tell('l');
        Ok(())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        if self.means(now).as_ref() == Some(want) {
            return Ok(now.into());
        }
        // What stands between the numbers stays what it was.
        let between = now.chars().find(|c| *c == '.').unwrap_or(':');
        let to = match want {
            Value::Pick(0) => "HH:mm\nHH:mm:ss",
            Value::Pick(_) => "h:mm tt\nh:mm:ss tt",
            _ => return Err(Fault::Page),
        };
        Ok(to.replace(':', &between.to_string()))
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::Pick(u8::from(!state.contains('H'))))
    }
}
pub struct FirstDay;
impl Door for FirstDay {
    /// Zero is Monday, as in the table.
    fn read(&self, _: Option<&Value>) -> Res<String> {
        locale(LOCALE_IFIRSTDAYOFWEEK)
    }
    fn write(&self, state: &str) -> Res<()> {
        set_locale(LOCALE_IFIRSTDAYOFWEEK, state)?;
        reg::tell('l');
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match want {
            Value::Pick(n) if *n < 7 => Ok(n.to_string()),
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::Pick(state.parse().ok().filter(|n| *n < 7)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_city_is_a_zone_of_this_windows() {
        let zone = |said: &str| Zone.aim(&Value::Name(said.into()), "");
        assert_eq!(zone("New York").unwrap(), "Eastern Standard Time");
        assert_eq!(zone("Tokyo Standard Time").unwrap(), "Tokyo Standard Time");
        assert_eq!(zone("utc").unwrap(), "UTC");
        assert!(zone("nowhere at all").is_err());
        // Every place this file adds is a zone there is.
        let all: Vec<_> = all_zones().map(|z| text(&z.TimeZoneKeyName)).collect();
        assert!(all.len() > 100, "{}", all.len());
        for (names, key) in PLACES {
            assert!(all.iter().any(|z| z == key), "{names}: {key}");
        }
        // Windows names these in the language it runs in.
        if locale(LOCALE_SENGLISHLANGUAGENAME).as_deref() == Ok("English") {
            assert_eq!(zone("Berlin").unwrap(), "W. Europe Standard Time");
            assert_eq!(zone("tokyo").unwrap(), "Tokyo Standard Time");
        }
    }
    #[test]
    fn a_clock_changes_its_hours_and_not_its_dots() {
        let to = |n, now| Clock.aim(&Value::Pick(n), now).unwrap();
        assert_eq!(to(0, "h:mm tt\nh:mm:ss tt"), "HH:mm\nHH:mm:ss");
        assert_eq!(to(1, "HH.mm\nHH.mm.ss"), "h.mm tt\nh.mm.ss tt");
        // A form of the person's own that is right already stays.
        assert_eq!(to(0, "H:mm\nH:mm:ss"), "H:mm\nH:mm:ss");
        assert_eq!(Clock.means("h:mm tt\nh:mm:ss tt"), Some(Value::Pick(1)));
        assert_eq!(FirstDay.aim(&Value::Pick(6), "0").unwrap(), "6");
        assert_eq!(FirstDay.means("9"), None);
    }
}
