//! Local notes and one-shot reminders. Only the next deadline wakes the host.
use super::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Entry {
    pub id: u64,
    pub body: String,
    pub due: u64,
    pub alarm: bool,
    /// Duration of a countdown, distinct from an alarm at a wall-clock time.
    #[serde(default)]
    pub timer_ms: u64,
    pub done: bool,
}
#[derive(Default)]
pub struct Notebook {
    path: Option<PathBuf>,
    pub entries: Vec<Entry>,
    next_deadline: Option<u64>,
    next_timer: Option<usize>,
    timer_mark: u64,
    /// Lets an open Side Notch refresh after edits without polling the file.
    pub revision: u64,
    /// A timer reached zero on the last tick, and its sound is still owed.
    pub rang: bool,
    /// The file is there and has not been read. Nothing is written until it
    /// is: see `App::open_stores`.
    pub held: bool,
    /// Where a damaged file was put, and the user has not been told.
    pub aside: Option<PathBuf>,
}
impl Notebook {
    pub fn open(live: bool) -> Self {
        let Some(path) = live
            .then(storage::data_dir)
            .flatten()
            .map(|dir| dir.join("notebook.json"))
        else {
            return Self::default();
        };
        let held = Self {
            held: true,
            ..Self::default()
        };
        let mut aside = None;
        let entries = match storage::read_once(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                Err(_) => match storage::set_aside(&path, Duration::ZERO) {
                    Ok(to) => {
                        aside = Some(to);
                        vec![]
                    }
                    Err(_) => return held,
                },
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(_) => return held,
        };
        Self {
            next_deadline: Self::deadline(&entries),
            next_timer: Self::earliest_timer(&entries),
            timer_mark: Self::compute_timer_mark(&entries),
            revision: 0,
            path: Some(path),
            entries,
            rang: false,
            held: false,
            aside,
        }
    }
    /// Look again at a file that was held.
    pub fn reopen(&mut self) {
        if !self.held {
            return;
        }
        let revision = self.revision.wrapping_add(1);
        let next = Self::open(true);
        if !next.held {
            *self = Self { revision, ..next }
        }
    }
    fn compute_timer_mark(entries: &[Entry]) -> u64 {
        entries
            .iter()
            .filter(|n| !n.done && n.timer_ms > 0)
            .fold(0, |mark, n| {
                mark.wrapping_mul(31).wrapping_add(n.id ^ n.due)
            })
    }
    pub fn timer_mark(&self) -> u64 {
        self.timer_mark
    }
    fn earliest_timer(entries: &[Entry]) -> Option<usize> {
        entries
            .iter()
            .enumerate()
            .filter(|(_, n)| n.timer_ms > 0 && !n.done && n.due > 0)
            .min_by_key(|(_, n)| (n.due, n.id))
            .map(|(i, _)| i)
    }
    pub fn timer(&self) -> Option<&Entry> {
        self.entries
            .get(self.next_timer?)
            .filter(|n| !n.done && n.timer_ms > 0)
    }

    pub fn start_timer(&mut self, body: String, duration: u64) -> bool {
        if !(1_000..=86_400_000).contains(&duration) {
            return false;
        }
        let label = if body.trim().is_empty() {
            "Timer".to_owned()
        } else {
            body
        };
        self.store_entry(
            0,
            label,
            artifacts::now_ms() + duration,
            true,
            false,
            duration,
        )
    }

    pub fn stop_timer(&mut self, id: u64) -> bool {
        if !self
            .entries
            .iter()
            .any(|n| n.id == id && n.timer_ms > 0 && !n.done && n.due > artifacts::now_ms())
        {
            return false;
        }
        self.edit(id, String::new(), 0, false, true)
    }
    /// Run a timer that is `left` from its end out of `total`, as a paused
    /// one goes on. Returns its id and when it ends.
    pub fn run_timer(&mut self, body: String, total: u64, left: u64) -> Option<(u64, u64)> {
        let known = 1_000..=86_400_000;
        if !known.contains(&total) || !(1..=total).contains(&left) {
            return None;
        }
        let due = artifacts::now_ms() + left;
        // A new entry goes first.
        self.store_entry(0, body, due, true, false, total)
            .then(|| (self.entries[0].id, due))
    }
    /// Give a running timer longer to go. Returns when it ends now.
    pub fn extend_timer(&mut self, id: u64, more: u64) -> Option<u64> {
        let mut next = self.entries.clone();
        let entry = next
            .iter_mut()
            .find(|n| n.id == id && n.timer_ms > 0 && !n.done)?;
        entry.due += more;
        entry.timer_ms += more;
        let due = entry.due;
        self.commit(next).then_some(due)
    }
    /// Take away an entry that is over.
    pub fn forget(&mut self, id: u64) {
        let mut next = self.entries.clone();
        next.retain(|n| n.id != id);
        if next.len() != self.entries.len() {
            self.commit(next);
        }
    }
    /// A notebook in a file of the test's own.
    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        let entries = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut book = Self {
            path: Some(path),
            ..Self::default()
        };
        assert!(book.commit(entries));
        book
    }
    fn deadline(entries: &[Entry]) -> Option<u64> {
        entries
            .iter()
            .filter(|e| !e.done && e.due > 0)
            .map(|e| e.due)
            .min()
    }
    fn commit(&mut self, entries: Vec<Entry>) -> bool {
        let Some(path) = &self.path else { return false };
        if storage::save(path, &serde_json::to_vec(&entries).unwrap()).is_err() {
            return false;
        }
        self.next_deadline = Self::deadline(&entries);
        self.next_timer = Self::earliest_timer(&entries);
        self.timer_mark = Self::compute_timer_mark(&entries);
        self.revision = self.revision.wrapping_add(1);
        self.entries = entries;
        true
    }
    pub fn edit(&mut self, id: u64, body: String, due: u64, alarm: bool, remove: bool) -> bool {
        self.store_entry(id, body, due, alarm, remove, 0)
    }
    fn store_entry(
        &mut self,
        id: u64,
        body: String,
        due: u64,
        alarm: bool,
        remove: bool,
        timer_ms: u64,
    ) -> bool {
        let now = artifacts::now_ms();
        let mut next = self.entries.clone();
        if id != 0 {
            let Some(i) = next.iter().position(|n| n.id == id) else {
                return false;
            };
            next.remove(i);
        }
        if !remove {
            let body = body.trim();
            if body.is_empty()
                || body.chars().count() > 8000
                || next.len() >= 500
                || (due != 0 && due <= now)
                || (alarm && due == 0)
            {
                return false;
            }
            let id = if id == 0 {
                now.max(
                    next.iter()
                        .map(|n| n.id)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1),
                )
            } else {
                id
            };
            next.insert(
                0,
                Entry {
                    id,
                    body: body.to_owned(),
                    due,
                    alarm,
                    done: false,
                    timer_ms,
                },
            );
        }
        self.commit(next)
    }
    pub fn tick(&mut self, tray: &mut native::Tray, dirty: &mut bool) -> f64 {
        let Some(next) = self.next_deadline else {
            return f64::INFINITY;
        };
        let now = artifacts::now_ms();
        if now < next {
            return (next - now) as f64 / 1000.;
        }
        let mut wait = f64::INFINITY;
        let mut changed = false;
        for n in &mut self.entries {
            if n.done || n.due == 0 {
                continue;
            }
            if n.due > now {
                wait = wait.min((n.due - now) as f64 / 1000.);
                continue;
            }
            n.done = true;
            changed = true;
            self.rang |= n.timer_ms > 0;
            tray.reminder(
                if n.timer_ms > 0 {
                    "Timer finished"
                } else if n.alarm {
                    "Sable alarm"
                } else {
                    "Sable reminder"
                },
                &n.body,
            );
            // A finished timer has one sound, which the caller chooses.
            if n.alarm && n.timer_ms == 0 {
                unsafe {
                    let _ =
                        windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONEXCLAMATION);
                }
            }
        }
        if changed {
            *dirty = true;
            self.next_deadline = Self::deadline(&self.entries);
            self.next_timer = Self::earliest_timer(&self.entries);
            self.timer_mark = Self::compute_timer_mark(&self.entries);
            self.commit(self.entries.clone());
        }
        wait
    }
}
fn countdown(n: &Entry, now: u64) -> (island::Countdown, f64) {
    let ms = n.due.saturating_sub(now).min(n.timer_ms);
    (
        island::Countdown {
            id: n.id,
            seconds: ms.div_ceil(1000) as u32,
            total: n.timer_ms.div_ceil(1000) as u32,
        },
        ((ms.saturating_sub(1) % 1000) + 1) as f64 / 1000.,
    )
}
impl App {
    /// Sleep until the next change of displayed second. No frame timer runs
    /// just for the dial. The absolute deadline also survives suspend/restart.
    pub fn sync_countdown(&mut self) -> f64 {
        let active = self
            .notebook
            .timer()
            .filter(|_| self.bar.prefs.notch_timer)
            .map(|n| countdown(n, artifacts::now_ms()));
        let mut wake = f64::INFINITY;
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                let timer = active.map(|v| v.0);
                if island.readout.countdown != timer {
                    island.readout.countdown = timer;
                    surface.dirty = true;
                }
                if screen.connected
                    && screen.notch_wanted
                    && !screen.fullscreen
                    && island.state == State::Rest
                {
                    if let Some((_, seconds)) = active {
                        wake = seconds;
                    }
                }
            }
        }
        wake
    }
}
#[test]
fn countdown_uses_next_second_boundary_after_sleep() {
    let timer = Entry {
        due: 61000,
        timer_ms: 60000,
        ..Default::default()
    };
    assert_eq!(countdown(&timer, 1000).0.seconds, 60);
    assert_eq!(countdown(&timer, 1000).1, 1.);
    assert_eq!(countdown(&timer, 30350).0.seconds, 31);
    assert_eq!(countdown(&timer, 30350).1, 0.65);
    assert_eq!(countdown(&timer, 60999).0.seconds, 1);
    assert_eq!(countdown(&timer, 61001).0.seconds, 0);
}
/// Parse a spoken duration without mistaking clock times, fractions or
/// instructions following a duration for a second timer.
pub fn duration(spec: &str) -> Option<u64> {
    let normalized = spec.trim().trim_end_matches('.').to_ascii_lowercase();
    let value = normalized
        .strip_prefix("for ")
        .or_else(|| normalized.strip_prefix("in "))
        .unwrap_or(&normalized);
    if value.starts_with('-') || value.contains("--") {
        return None;
    }
    let cleaned = value.replace([',', '-'], " ");
    let mut words = cleaned.split_whitespace().peekable();
    let mut total = 0u64;
    let mut last = 86_400_000;
    while let Some(mut n) = words.next() {
        if n == "and" && total > 0 {
            n = words.next()?
        }
        let split = n.bytes().take_while(u8::is_ascii_digit).count();
        let (num, suffix) = if split > 0 {
            n.split_at(split)
        } else {
            (n, "")
        };
        let count = match num {
            "a" | "an" | "one" => 1,
            "two" => 2,
            "three" => 3,
            "four" => 4,
            "five" => 5,
            "six" => 6,
            "seven" => 7,
            "eight" => 8,
            "nine" => 9,
            "ten" => 10,
            "eleven" => 11,
            "twelve" => 12,
            "thirteen" => 13,
            "fourteen" => 14,
            "fifteen" => 15,
            "sixteen" => 16,
            "seventeen" => 17,
            "eighteen" => 18,
            "nineteen" => 19,
            "twenty" | "thirty" | "forty" | "fifty" => {
                let tens = match num {
                    "twenty" => 20,
                    "thirty" => 30,
                    "forty" => 40,
                    _ => 50,
                };
                let units = [
                    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
                ];
                let unit = words.peek().and_then(|n| units.iter().position(|u| u == n));
                if let Some(i) = unit {
                    words.next();
                    tens + i as u64 + 1
                } else {
                    tens
                }
            }
            _ if split > 0 => num.parse::<u64>().ok()?,
            _ => return None,
        };
        let unit = if suffix.is_empty() {
            words.next()?
        } else {
            suffix
        };
        let multiplier = match unit {
            "h" | "hr" | "hrs" | "hour" | "hours" => 3_600_000,
            "m" | "min" | "mins" | "minute" | "minutes" => 60_000,
            "s" | "sec" | "secs" | "second" | "seconds" => 1_000,
            _ => return None,
        };
        if multiplier >= last || count == 0 {
            return None;
        }
        last = multiplier;
        total = total.checked_add(count.checked_mul(multiplier)?)?;
    }
    (1_000..=86_400_000).contains(&total).then_some(total)
}
pub fn due(spec: &str) -> Option<u64> {
    let trimmed = spec.trim().trim_end_matches('.').to_ascii_lowercase();
    let now = artifacts::now_ms();
    if !trimmed.starts_with("at ") {
        if let Some(delta) = duration(&trimmed) {
            return Some(now + delta);
        }
        let rel = trimmed
            .strip_prefix("for ")
            .or_else(|| trimmed.strip_prefix("in "))
            .unwrap_or(&trimmed)
            .trim();
        if let Some((n, unit)) = rel.split_once(' ') {
            let unit_ms = match unit.trim_end_matches('s') {
                "second" => 1000,
                "minute" => 60000,
                "hour" => 3600000,
                "day" => 86400000,
                _ => 0,
            };
            if unit_ms > 0 {
                let count = match n {
                    "one" | "a" | "an" => 1,
                    "two" => 2,
                    "three" => 3,
                    "four" => 4,
                    "five" => 5,
                    "six" => 6,
                    "seven" => 7,
                    "eight" => 8,
                    "nine" => 9,
                    "ten" => 10,
                    "fifteen" => 15,
                    "twenty" => 20,
                    "thirty" => 30,
                    _ => n.parse::<u64>().ok()?,
                };
                let delta = count.checked_mul(unit_ms)?;
                return (1..=31_536_000_000).contains(&delta).then(|| now + delta);
            }
        }
    }
    let clean = trimmed.replace("a.m", "am").replace("p.m", "pm");
    let value = clean
        .strip_prefix("at ")
        .or_else(|| clean.strip_prefix("for "))
        .unwrap_or(&clean)
        .trim();
    use windows::Win32::System::{SystemInformation::GetLocalTime, Time::*};
    let suffix = value.ends_with("am") || value.ends_with("pm");
    let clock = if suffix {
        value[..value.len() - 2].trim()
    } else {
        value
    };
    if !suffix && !clock.contains(':') {
        return None;
    }
    let (h, m) = clock.split_once(':').unwrap_or((clock, "00"));
    let mut hour = h.parse::<u16>().ok()?;
    let minute = m.parse::<u16>().ok()?;
    if suffix {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if value.ends_with("pm") { 12 } else { 0 };
    }
    if hour >= 24 || minute >= 60 {
        return None;
    }
    unsafe {
        let mut local = GetLocalTime();
        let tomorrow = (hour, minute) <= (local.wHour, local.wMinute);
        local.wHour = hour;
        local.wMinute = minute;
        local.wSecond = 0;
        local.wMilliseconds = 0;
        let mut ft = FILETIME::default();
        if tomorrow {
            SystemTimeToFileTime(&local, &mut ft).ok()?;
            let stamp =
                ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) + 864_000_000_000;
            ft.dwLowDateTime = stamp as u32;
            ft.dwHighDateTime = (stamp >> 32) as u32;
            FileTimeToSystemTime(&ft, &mut local).ok()?;
        }
        let mut utc = SYSTEMTIME::default();
        TzSpecificLocalTimeToSystemTime(None, &local, &mut utc).ok()?;
        let mut back = SYSTEMTIME::default();
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut back).ok()?;
        if (back.wHour, back.wMinute) != (hour, minute) {
            return None;
        }
        SystemTimeToFileTime(&utc, &mut ft).ok()?;
        let ms = (((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) / 10_000)
            .checked_sub(11_644_473_600_000)?;
        (ms > now).then_some(ms)
    }
}
#[test]
fn notebook_round_trip_edit_rearm_and_remove() {
    let path = std::env::temp_dir().join(format!(
        "sable-note-{}-{}.json",
        std::process::id(),
        artifacts::now_ms()
    ));
    assert!(!path.exists() && files::allowed(&path));
    let mut n = Notebook {
        path: Some(path.clone()),
        ..Default::default()
    };
    assert!(!n.edit(0, "empty alarm".into(), 0, true, false));
    assert!(!n.edit(0, "past".into(), 10, false, false));
    assert!(n.edit(0, "draft".into(), 0, false, false));
    let id = n.entries[0].id;
    let when = due("in ten minutes").unwrap();
    assert!(n.edit(id, "revised".into(), when, false, false));
    assert_eq!(n.next_deadline, Some(when));
    let stored: Vec<Entry> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored[0].body, "revised");
    assert_eq!(stored[0].id, id);
    assert!(n.edit(id, String::new(), 0, false, true));
    assert!(n.next_deadline.is_none() && n.entries.is_empty());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn timer_phrases_are_bounded_and_unambiguous() {
    for (phrase, ms) in [
        ("for 1 hour and 5 minutes", 3900000),
        ("twenty-five minutes", 1500000),
        ("90s", 90000),
        ("1 minute 10 seconds", 70000),
        ("24h", 86400000),
    ] {
        assert_eq!(duration(phrase), Some(ms), "{phrase}");
    }
    for phrase in [
        "",
        "at 4 pm",
        "0 seconds",
        "25 hours",
        "99999999999999999 hours",
        "1.5 hours",
        "-5 minutes",
        "5 minutes and open notes",
    ] {
        assert_eq!(duration(phrase), None, "{phrase}")
    }
}
#[test]
fn resting_notch_switches_to_timer_and_back() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    let _com = Com;
    let mut app = App::new(false).unwrap();
    let path = std::env::temp_dir().join(format!(
        "sable-readout-{}-{}.json",
        std::process::id(),
        artifacts::now_ms()
    ));
    assert!(!path.exists() && files::allowed(&path));
    app.notebook.path = Some(path.clone());
    app.bar.prefs.notch_clock = true;
    app.bar.prefs.notch_weather = NotchWeather::Temperature;
    app.bar.prefs.weather_parts();
    app.bar.prefs.show_weather = false;
    app.bar.prefs.clock_format = ClockFormat::Hour24;
    app.bar.prefs.temperature_unit = TemperatureUnit::Celsius;
    app.apply_preferences();
    let before = app.island().readout.clone();
    assert_eq!(before.time, "20:39");
    assert_eq!(
        (before.sky, before.temp.as_str()),
        (Some(WeatherSky::PartlyCloudy), "22°C")
    );
    app.island_mut().state = State::Rest;
    assert!(app
        .notebook
        .start_timer("Break".into(), duration("five minutes").unwrap()));
    let first = app.notebook.timer().unwrap().id;
    assert!(app.sync_countdown() <= 1.);
    app.island_mut().update(1., true);
    // The gauge of the timer stops it. The rest of the line opens the Notch.
    let stop = island::Control::StopTimer(first);
    let stops = |x: &i32| app.island().control(*x as f32, 16.) == Some(stop);
    assert!((0..500).filter(stops).count() >= 24);
    assert!(!stops(&250));
    app.bar.prefs.notch_timer = false;
    app.sync_countdown();
    assert!(app.island().readout.countdown.is_none() && app.notebook.timer().is_some());
    app.bar.prefs.notch_timer = true;
    app.sync_countdown();
    app.island_click(stop).unwrap();
    assert!(app.notebook.timer().is_none());
    assert!(app.island().readout == before);
    let s = app.dock_at;
    app.hover_item(s, Some(dock::instrument_id(WidgetKind::Clock)))
        .unwrap();
    assert!(app.items.detail_at.is_some() && app.card.is_none());
    app.hover_item(s, None).unwrap();
    app.show_due_detail(f64::INFINITY).unwrap();
    assert!(app.card.is_none());
    app.bar.prefs.dock_widget_hover = DockWidgetHover::Highlight;
    app.hover_item(s, Some(dock::instrument_id(WidgetKind::Clock)))
        .unwrap();
    assert!(app.items.detail_at.is_none());
    std::fs::remove_file(path).unwrap()
}
#[test]
fn timers_survive_restart_and_only_the_chosen_timer_stops() {
    let path = std::env::temp_dir().join(format!(
        "sable-countdown-{}-{}.json",
        std::process::id(),
        artifacts::now_ms()
    ));
    assert!(!path.exists() && files::allowed(&path));
    let mut book = Notebook {
        path: Some(path.clone()),
        ..Default::default()
    };
    assert!(!book.start_timer("".into(), 0));
    assert!(book.edit(0, "alarm".into(), artifacts::now_ms() + 10000, true, false));
    let alarm = book.entries[0].id;
    assert!(book.start_timer("slow".into(), 100000));
    assert!(book.start_timer("fast".into(), 50000));
    assert_eq!(book.timer().unwrap().body, "fast");
    let stored: Vec<Entry> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(Notebook::earliest_timer(&stored), Some(0));
    let id = book.timer().unwrap().id;
    assert!(!book.stop_timer(alarm));
    assert!(book.stop_timer(id));
    assert!(!book.stop_timer(id));
    assert_eq!(book.timer().unwrap().body, "slow");
    assert_eq!(book.entries.len(), 2);
    std::fs::remove_file(path).unwrap()
}
#[test]
fn deadlines_are_unambiguous() {
    assert!(due("at 9:15 PM").is_some());
    assert!(due("at 9:15 p.m.").is_some());
    assert!(due("for 7:30 PM").is_some());
    assert!(due("for 8:30 a.m.").is_some());
    assert!(due("in ten minutes").unwrap() > artifacts::now_ms() + 599000);
    assert!(due("in twenty-five minutes").unwrap() > artifacts::now_ms() + 1_499_000);
    assert!(due("in 1 hour and 15 minutes").unwrap() > artifacts::now_ms() + 4_499_000);
    assert!(due("in 2 days").unwrap() > artifacts::now_ms() + 172_799_000);
    for bad in [
        "at 9",
        "at 25:00",
        "in 0 minutes",
        "in 1.5 hours",
        "in 999999999999999999 hours",
        "at 11:72 AM",
    ] {
        assert!(due(bad).is_none(), "{bad}")
    }
}
