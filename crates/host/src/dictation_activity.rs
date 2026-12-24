//! A count for each local calendar day, independent of the Shelf's retention.
//! No transcript, recording, app identifier or per-session timestamp is stored.
use platform_win::storage;
use serde_json::{json, Value};
use std::{collections::BTreeMap, io, path::PathBuf};
use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::{SystemInformation::GetLocalTime, Time::SystemTimeToFileTime},
};

type Days = BTreeMap<String, u64>;

#[derive(Default)]
pub struct Activity {
    days: Days,
    path: Option<PathBuf>,
    unsaved: bool,
    /// What is in the file is no count. It is left as it is.
    damaged: bool,
}

fn date(t: SYSTEMTIME) -> String {
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

fn valid_day(key: &str) -> bool {
    let mut parts = key.split('-').filter_map(|n| n.parse::<u16>().ok());
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let t = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day,
        ..Default::default()
    };
    key == date(t) && unsafe { SystemTimeToFileTime(&t, &mut FILETIME::default()) }.is_ok()
}

impl Activity {
    #[cfg(test)]
    fn open(path: PathBuf) -> Self {
        let mut activity = Self::default();
        activity.reopen(path);
        activity
    }
    /// Whether the file is still to be read.
    pub fn unread(&self) -> bool {
        self.path.is_none() && !self.damaged
    }
    /// Read a file that is still to be read. What was counted meanwhile is
    /// added to it.
    pub fn reopen(&mut self, path: PathBuf) {
        let days = match storage::read_once(&path) {
            Ok(bytes) => match serde_json::from_slice::<Days>(&bytes) {
                Ok(days) if days.iter().all(|(day, count)| *count > 0 && valid_day(day)) => days,
                // Keep an unreadable file intact. Never reset someone's totals
                // because of a partial read or an unsupported format.
                _ => {
                    self.damaged = true;
                    return;
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Days::new(),
            Err(_) => return,
        };
        self.path = Some(path);
        let meanwhile = std::mem::replace(&mut self.days, days);
        for (day, words) in &meanwhile {
            let count = self.days.entry(day.clone()).or_default();
            *count = count.saturating_add(*words)
        }
        if !meanwhile.is_empty() {
            self.save()
        }
    }

    pub fn record(&mut self, words: u64) {
        self.add(unsafe { GetLocalTime() }, words)
    }

    fn add(&mut self, when: SYSTEMTIME, words: u64) {
        if words == 0 {
            return;
        }
        let count = self.days.entry(date(when)).or_default();
        *count = count.saturating_add(words);
        self.save()
    }
    /// Save the full set only once per completed take. A transient failure
    /// leaves counts visible and the next save retries all of them.
    fn save(&mut self) {
        if let Some(path) = &self.path {
            self.unsaved = storage::save(path, &serde_json::to_vec(&self.days).unwrap()).is_err();
        }
    }

    pub fn snapshot(&self) -> Value {
        json!({"today":date(unsafe{GetLocalTime()}),"days":self.days,
               "sessionOnly":self.path.is_none(),"unsaved":self.unsaved})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn file(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "sable-activity-{label}-{}-{}.json",
            std::process::id(),
            artifacts::now_ms()
        ));
        assert!(platform_win::files::allowed(&path) && !path.exists());
        path
    }
    fn day(year: u16, month: u16, day: u16) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDay: day,
            ..Default::default()
        }
    }
    #[test]
    fn counts_accumulate_across_midnight_and_restart_without_transcripts() {
        let path = file("counts");
        let mut a = Activity::open(path.clone());
        a.add(day(2026, 12, 30), 0);
        assert!(!path.exists());
        a.add(day(2026, 12, 31), 11);
        a.add(day(2026, 12, 31), 4);
        a.add(day(2027, 1, 1), 6);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"{"2026-12-31":15,"2027-01-01":6}"#
        );
        let mut reloaded = Activity::open(path.clone());
        reloaded.add(day(2027, 1, 1), 3);
        assert_eq!(
            reloaded.snapshot()["days"],
            json!({"2026-12-31":15,"2027-01-01":9})
        );
        assert!(!reloaded.unsaved);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn unreadable_history_is_not_overwritten() {
        let path = file("bad");
        assert!(valid_day("2028-02-29"));
        for bad in ["{", r#"{"2026-02-29":10}"#, r#"{"unrecognized":2}"#] {
            fs::write(&path, bad).unwrap();
            let mut a = Activity::open(path.clone());
            a.add(day(2027, 1, 1), 4);
            assert_eq!(a.snapshot()["sessionOnly"], true);
            assert_eq!(fs::read_to_string(&path).unwrap(), bad);
        }
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_saves_retry_with_the_entire_count() {
        let path = file("retry");
        let mut a = Activity::open(path.clone());
        fs::create_dir(&path).unwrap();
        a.add(day(2026, 12, 15), 4);
        assert!(a.unsaved);
        fs::remove_dir(&path).unwrap();
        a.add(day(2026, 12, 15), 3);
        assert!(!a.unsaved);
        assert_eq!(Activity::open(path.clone()).days["2026-12-15"], 7);
        fs::remove_file(path).unwrap();
    }
}
