//! The focus timer: one session at a time, and what has been logged.
//!
//! A running session is a timer in the notebook, so the Notch and the Side
//! Notch count it down as they count any other. What is kept here is what a
//! notebook timer has no room for: that it is paused, how long it was set
//! for, and when it ran. Time is counted by how far the timer came and never
//! by the clock on the wall, so moving the clock adds nothing.
//!
//! The log holds the minutes and the number of sessions of each local day,
//! and nothing else: no names, no times.
use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::PathBuf};

pub const MINUTE: u64 = 60_000;
/// The lengths a session can be started with at a touch.
pub const LENGTHS: [u16; 4] = [15, 25, 45, 60];
pub const MOST: u16 = 240;
/// What `Add` adds.
pub const MORE: u64 = 5 * MINUTE;
/// How long the finished ring stands before the timer is ready again.
pub const REST: f64 = 6.;

/// What one local day holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Day {
    pub minutes: u32,
    pub sessions: u32,
}
type Days = BTreeMap<String, Day>;

/// Minutes and sessions by local day, in a small file of its own.
#[derive(Default)]
pub struct Log {
    days: BTreeMap<i64, Day>,
    path: Option<PathBuf>,
    /// What was found there cannot be read. It is put aside, whole, before
    /// the first write.
    damaged: bool,
    unsaved: bool,
}
impl Log {
    pub fn open(path: PathBuf) -> Self {
        let mut log = Self::default();
        match platform_win::storage::read_once(&path) {
            Ok(bytes) => match serde_json::from_slice::<Days>(&bytes) {
                Ok(days) => {
                    let known: Option<_> = days
                        .into_iter()
                        .map(|(key, day)| when::from_key(&key).map(|n| (n, day)))
                        .collect();
                    match known {
                        Some(days) => log.days = days,
                        None => log.damaged = true,
                    }
                }
                Err(_) => log.damaged = true,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            // It is there and cannot be opened now. Leave it be.
            Err(_) => return log,
        }
        log.path = Some(path);
        log
    }
    pub fn day(&self, day: i64) -> Day {
        self.days.get(&day).copied().unwrap_or_default()
    }
    /// The seven days from `start`.
    pub fn week(&self, start: i64) -> [Day; 7] {
        std::array::from_fn(|n| self.day(start + n as i64))
    }
    fn add(&mut self, day: i64, minutes: u32, sessions: u32) {
        let entry = self.days.entry(day).or_default();
        entry.minutes = entry.minutes.saturating_add(minutes);
        entry.sessions = entry.sessions.saturating_add(sessions);
    }
    fn save(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        if self.damaged {
            if platform_win::storage::set_aside(path, std::time::Duration::ZERO).is_err() {
                self.unsaved = true;
                return;
            }
            self.damaged = false
        }
        let days: Days = self
            .days
            .iter()
            .map(|(day, v)| (when::key(*day), *v))
            .collect();
        // A save that fails leaves the count here, and the next one writes
        // all of it.
        self.unsaved = serde_json::to_vec(&days)
            .map_err(io::Error::other)
            .is_ok_and(|bytes| platform_win::storage::save(path, &bytes).is_err())
    }
}

/// A stretch the session ran for: when it ended, and how long it was.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Run {
    end: u64,
    ms: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Session {
    name: String,
    /// Its timer in the notebook. Nought while it is paused.
    id: u64,
    /// When that timer ends.
    due: u64,
    total: u64,
    /// What was left when it last set out, or was paused.
    left: u64,
    runs: Vec<Run>,
}
impl Session {
    /// What is left now. A clock moved back never gives time back.
    fn left(&self, now: u64) -> u64 {
        if self.id == 0 {
            self.left
        } else {
            self.due.saturating_sub(now).min(self.left)
        }
    }
    fn spent(&self, now: u64) -> u64 {
        self.runs.iter().map(|r| r.ms).sum::<u64>() + self.left - self.left(now)
    }
    /// Close the stretch in hand.
    fn stop(&mut self, now: u64) {
        let left = self.left(now);
        if self.id != 0 {
            let end = now.min(self.due);
            let ms = self.left - left;
            if ms > 0 {
                self.runs.push(Run { end, ms })
            }
        }
        (self.left, self.id, self.due) = (left, 0, 0)
    }
    /// The time it ran by local day. A stretch over midnight counts for
    /// both days, each its own part.
    fn by_day(&self) -> BTreeMap<i64, u64> {
        let mut days = BTreeMap::new();
        for run in &self.runs {
            let (mut end, mut ms) = (run.end, run.ms);
            while ms > 0 {
                let Some((start, t)) = when::midnight(end).zip(when::local(end)) else {
                    break;
                };
                // The very first moment of a day belongs to the one before.
                if end == start {
                    end -= 1;
                    continue;
                }
                let part = ms.min(end - start);
                *days.entry(when::day_of(&t)).or_default() += part;
                ms -= part;
                end = start
            }
        }
        days
    }
}
/// What is written down between two starts of the shell.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    minutes: u16,
    session: Option<Session>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Running,
    Paused,
    /// It has just been finished and logged.
    Done,
}
/// What a face shows of the session.
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub stage: Stage,
    pub name: String,
    pub total: u64,
    pub left: u64,
}

pub struct Focus {
    /// The length the next session starts with, in minutes.
    pub minutes: u16,
    /// What it will be called. Empty is a session with no name.
    pub name: String,
    session: Option<Session>,
    path: Option<PathBuf>,
    pub log: Log,
    /// When a session was finished, how long it was, and what it was called.
    done: Option<(u64, u64, String)>,
    /// Changes with everything a face shows but the time left.
    pub revision: u64,
}
impl Default for Focus {
    fn default() -> Self {
        Self {
            minutes: 25,
            name: String::new(),
            session: None,
            path: None,
            log: Log::default(),
            done: None,
            revision: 0,
        }
    }
}
impl Focus {
    /// The one of a test's own folder.
    #[cfg(test)]
    pub fn open(dir: &std::path::Path) -> Self {
        let mut focus = Self::default();
        focus.reopen(dir, &mut notebook::Notebook::default(), 0);
        focus
    }
    /// Whether one of its files is still to be read.
    pub fn unread(&self) -> bool {
        self.path.is_none() || self.log.path.is_none()
    }
    /// Read the log and the session in hand from the shell's own folder, as
    /// far as they are still to be read. What was begun or logged meanwhile
    /// goes on from here.
    pub fn reopen(&mut self, dir: &std::path::Path, book: &mut notebook::Notebook, now: u64) {
        if self.log.path.is_none() {
            let meanwhile =
                std::mem::replace(&mut self.log, Log::open(dir.join("focus.json"))).days;
            for (day, v) in &meanwhile {
                self.log.add(*day, v.minutes, v.sessions)
            }
            if !meanwhile.is_empty() {
                self.log.save()
            }
        }
        if self.path.is_some() {
            return;
        }
        let path = dir.join("focus-session.json");
        let saved: Saved = match platform_win::storage::read_once(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Saved::default(),
            // Written over now, the session in it would be lost.
            Err(_) => return,
        };
        self.path = Some(path);
        self.revision += 1;
        if saved.minutes != 0 {
            self.minutes = saved.minutes.min(MOST)
        }
        // A session longer than a day, or of no length, was never one.
        let before = saved
            .session
            .filter(|s| s.total >= MINUTE && s.total <= when::DAY_MS && s.left <= s.total);
        let Some(begun) = self.session.take() else {
            self.session = before;
            return;
        };
        // There is one session at a time. The one from before is logged as
        // far as it ran, and the one begun meanwhile goes on.
        self.session = before;
        let (timer, done) = (self.timer(), self.done.take());
        self.finish(book, now);
        if let Some(id) = timer {
            book.forget(id)
        }
        (self.session, self.done) = (Some(begun), done);
        self.changed()
    }
    fn changed(&mut self) {
        self.revision += 1;
        if let Some(path) = &self.path {
            let saved = Saved {
                minutes: self.minutes,
                session: self.session.clone(),
            };
            // Lost, it costs a restart its session and nothing already logged.
            if let Ok(bytes) = serde_json::to_vec(&saved) {
                let _ = platform_win::storage::save(path, &bytes);
            }
        }
    }
    pub fn stage(&self) -> Stage {
        match &self.session {
            Some(s) if s.id == 0 => Stage::Paused,
            Some(_) => Stage::Running,
            None if self.done.is_some() => Stage::Done,
            None => Stage::Idle,
        }
    }
    pub fn now(&self, now: u64) -> Now {
        let stage = self.stage();
        match (&self.session, &self.done) {
            (Some(s), _) => Now {
                stage,
                name: s.name.clone(),
                total: s.total,
                left: s.left(now),
            },
            (None, Some((_, ms, name))) => Now {
                stage,
                name: name.clone(),
                total: *ms,
                left: 0,
            },
            _ => {
                let total = u64::from(self.minutes) * MINUTE;
                Now {
                    stage,
                    name: self.name.clone(),
                    total,
                    left: total,
                }
            }
        }
    }
    /// The notebook timer that is the session, for whoever shows both.
    pub fn timer(&self) -> Option<u64> {
        self.session.as_ref().map(|s| s.id).filter(|id| *id != 0)
    }
    pub fn choose(&mut self, minutes: u16) {
        self.minutes = minutes.clamp(1, MOST);
        self.done = None;
        self.changed()
    }
    pub fn call(&mut self, name: &str) {
        let name: String = name.trim().chars().take(80).collect();
        if let Some(s) = &mut self.session {
            s.name = name
        } else {
            self.name = name
        }
        self.changed()
    }
    fn label(name: &str) -> String {
        if name.is_empty() {
            "Focus".into()
        } else {
            name.into()
        }
    }
    /// Start a session of the chosen length and name.
    pub fn start(&mut self, book: &mut notebook::Notebook) -> bool {
        if self.session.is_some() {
            return false;
        }
        let total = u64::from(self.minutes) * MINUTE;
        let Some((id, due)) = book.run_timer(Self::label(&self.name), total, total) else {
            return false;
        };
        self.done = None;
        self.session = Some(Session {
            name: std::mem::take(&mut self.name),
            id,
            due,
            total,
            left: total,
            runs: vec![],
        });
        self.changed();
        true
    }
    pub fn pause(&mut self, book: &mut notebook::Notebook, now: u64) -> bool {
        let Some(s) = self.session.as_mut().filter(|s| s.id != 0) else {
            return false;
        };
        let id = s.id;
        if s.left(now) == 0 || !book.stop_timer(id) {
            return false;
        }
        s.stop(now);
        self.changed();
        true
    }
    pub fn resume(&mut self, book: &mut notebook::Notebook) -> bool {
        let Some(s) = self.session.as_mut().filter(|s| s.id == 0) else {
            return false;
        };
        let Some((id, due)) = book.run_timer(Self::label(&s.name), s.total, s.left) else {
            return false;
        };
        (s.id, s.due) = (id, due);
        self.changed();
        true
    }
    /// Five minutes more, running or paused.
    pub fn add(&mut self, book: &mut notebook::Notebook) -> bool {
        let Some(s) = self
            .session
            .as_mut()
            .filter(|s| s.total + MORE <= when::DAY_MS)
        else {
            return false;
        };
        if s.id != 0 {
            let Some(due) = book.extend_timer(s.id, MORE) else {
                return false;
            };
            s.due = due
        }
        s.left += MORE;
        s.total += MORE;
        self.changed();
        true
    }
    /// End it now and log the time it ran.
    pub fn finish(&mut self, book: &mut notebook::Notebook, now: u64) -> bool {
        if self.session.is_none() {
            return false;
        }
        if let Some(id) = self.timer() {
            book.stop_timer(id);
        }
        self.close(now);
        true
    }
    /// End it and log nothing.
    pub fn discard(&mut self, book: &mut notebook::Notebook) -> bool {
        if let Some(id) = self.timer() {
            book.stop_timer(id);
        }
        let had = self.session.take().is_some();
        self.done = None;
        self.changed();
        had
    }
    /// Log the session and hold it up as done.
    fn close(&mut self, now: u64) {
        let Some(mut s) = self.session.take() else {
            return;
        };
        let last = s.due;
        s.stop(now);
        let spent = s.spent(now);
        // Half a minute is where a session begins to count.
        if spent >= MINUTE / 2 {
            let end = s.runs.last().map_or(now, |r| r.end);
            let mut days = s.by_day();
            // The whole session is a whole number of minutes, and the days
            // share it so that they add up to that.
            let mut whole = ((spent + MINUTE / 2) / MINUTE) as u32;
            let final_day = days.keys().last().copied();
            let first = days.pop_last();
            for (day, ms) in days {
                let minutes = (((ms + MINUTE / 2) / MINUTE) as u32).min(whole);
                whole -= minutes;
                if minutes > 0 {
                    self.log.add(day, minutes, 0)
                }
            }
            if let (Some((day, _)), true) = (first, final_day.is_some()) {
                self.log.add(day, whole, 1)
            }
            self.log.save();
            // One that ended while the shell was away is logged and not
            // played.
            if now.saturating_sub(if last == 0 { end } else { last.min(now) }) < 60_000 {
                self.done = Some((now, spent, s.name))
            }
        }
        self.changed()
    }
    /// Look whether the session has ended by itself, or was stopped from
    /// the Notch. Returns seconds until this has to be asked again.
    pub fn tick(&mut self, book: &mut notebook::Notebook, now: u64) -> f64 {
        if let Some((id, due)) = self.timer().zip(self.session.as_ref().map(|s| s.due)) {
            // Its timer has not been read yet. It was not stopped.
            if book.held {
                return 1.;
            }
            if book.entries.iter().any(|e| e.id == id && !e.done) {
                if now >= due {
                    // The notebook rings first, and says it is over.
                    return 0.05;
                }
            } else {
                self.close(now);
                // It is in the log now, and needs no line among the notes.
                book.forget(id)
            }
        }
        match &self.done {
            Some((at, ..)) => {
                let age = now.saturating_sub(*at) as f64 / 1000.;
                if age >= REST || now < *at {
                    self.done = None;
                    self.revision += 1;
                    f64::INFINITY
                } else {
                    REST - age
                }
            }
            None => self
                .session
                .as_ref()
                .filter(|s| s.id != 0)
                .map_or(f64::INFINITY, |s| s.left(now) as f64 / 1000.),
        }
    }
}

impl Focus {
    /// A week with some focus in it, and a session at this stage.
    pub fn sample(stage: Stage, now: u64) -> Self {
        let mut f = Self::default();
        let today = when::local(now).map_or(0, |t| when::day_of(&t));
        for (back, minutes, sessions) in [(0, 80, 3), (1, 45, 2), (2, 130, 5), (3, 25, 1)] {
            f.log.add(today - back, minutes, sessions)
        }
        let (total, left) = (25 * MINUTE, 9 * MINUTE + 32_000);
        let name = "Draft the launch plan".to_owned();
        match stage {
            Stage::Idle => {}
            Stage::Done => f.done = Some((now, total, name)),
            _ => {
                let running = stage == Stage::Running;
                f.session = Some(Session {
                    name,
                    id: u64::from(running),
                    due: if running { now + left } else { 0 },
                    total,
                    left,
                    runs: vec![],
                })
            }
        }
        f
    }
}
#[cfg(test)]
pub mod tests {
    use super::*;
    pub struct Dir(pub PathBuf);
    impl Dir {
        pub fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "sable-focus-{label}-{}-{}",
                std::process::id(),
                artifacts::now_ms()
            ));
            assert!(files::allowed(&dir) && !dir.exists());
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn today() -> i64 {
        when::day_of(&when::now())
    }
    /// A moment `minutes` before the last local midnight.
    fn before_midnight(minutes: u64) -> u64 {
        when::midnight(artifacts::now_ms()).unwrap() - minutes * MINUTE
    }
    fn session(total: u64, left: u64, due: u64) -> Session {
        Session {
            id: 7,
            due,
            total: total * MINUTE,
            left: left * MINUTE,
            ..Default::default()
        }
    }

    #[test]
    fn a_session_runs_pauses_grows_and_is_logged() {
        let dir = Dir::new("whole");
        let mut book = notebook::Notebook::at(dir.0.join("notebook.json"));
        let mut f = Focus::open(&dir.0);
        assert_eq!((f.stage(), f.minutes), (Stage::Idle, 25));
        f.choose(45);
        f.call("  Draft the plan ");
        assert!(f.start(&mut book) && !f.start(&mut book));
        // The Notch counts the very timer the notebook holds.
        let entry = book.timer().unwrap().clone();
        assert_eq!(
            (entry.body.as_str(), entry.timer_ms),
            ("Draft the plan", 45 * MINUTE)
        );
        assert_eq!(f.timer(), Some(entry.id));
        let start = entry.due - 45 * MINUTE;
        assert_eq!(f.now(start + 20 * MINUTE).left, 25 * MINUTE);
        // Paused, nothing counts down anywhere.
        assert!(f.pause(&mut book, start + 20 * MINUTE));
        assert!(book.timer().is_none() && f.stage() == Stage::Paused);
        assert_eq!(f.now(start + 900 * MINUTE).left, 25 * MINUTE);
        assert!(f.add(&mut book));
        assert_eq!(f.now(0).left, 30 * MINUTE);
        // Resumed, the ring goes on from where it was: the whole is kept.
        let before = artifacts::now_ms();
        assert!(f.resume(&mut book));
        let after = artifacts::now_ms();
        let entry = book.timer().unwrap().clone();
        assert_eq!(entry.timer_ms, 50 * MINUTE);
        assert!(f.add(&mut book));
        let entry = book.timer().unwrap().clone();
        assert_eq!(entry.timer_ms, 55 * MINUTE);
        // It ends 35 minutes after it set out again, however long the disk
        // took to write that down.
        let out = entry.due - 35 * MINUTE;
        assert!((before..=after).contains(&out), "{before} {out} {after}");
        // Ten minutes on it is finished: thirty in all.
        let now = entry.due - 25 * MINUTE;
        assert!(f.finish(&mut book, now));
        assert!(book.timer().is_none() && f.stage() == Stage::Done);
        let day = when::day_of(&when::local(now).unwrap());
        // Close to midnight they fall on two days.
        let days = || (day - 2..=day + 1).map(|d| f.log.day(d));
        assert_eq!(days().map(|d| d.minutes).sum::<u32>(), 30);
        assert_eq!(days().map(|d| d.sessions).sum::<u32>(), 1);
        // The ring stands a while and then the timer is ready again.
        assert!(f.tick(&mut book, now + 1000) <= REST);
        assert_eq!(f.tick(&mut book, now + 7000), f64::INFINITY);
        assert_eq!((f.stage(), f.name.as_str()), (Stage::Idle, ""));
        // The file holds minutes and sessions by day and nothing else.
        let text = std::fs::read_to_string(dir.0.join("focus.json")).unwrap();
        assert!(
            !text.contains("Draft") && text.contains("\"sessions\":1"),
            "{text}"
        )
    }
    #[test]
    fn a_session_over_midnight_counts_for_both_days() {
        let mut f = Focus {
            session: Some(session(45, 45, before_midnight(20) + 45 * MINUTE)),
            ..Default::default()
        };
        // It set out twenty minutes before midnight and ran its length.
        f.close(before_midnight(0) + 25 * MINUTE);
        assert_eq!(
            (f.log.day(today() - 1), f.log.day(today())),
            (
                Day {
                    minutes: 20,
                    sessions: 0
                },
                Day {
                    minutes: 25,
                    sessions: 1
                },
            )
        );
        // One that ends on the stroke of midnight is all yesterday's.
        let mut f = Focus {
            session: Some(session(30, 30, before_midnight(0))),
            ..Default::default()
        };
        f.close(before_midnight(0));
        assert_eq!(
            f.log.day(today() - 1),
            Day {
                minutes: 30,
                sessions: 1
            }
        );
        assert_eq!(f.log.day(today()), Day::default());
        // Parts that round the same way still add up to the whole.
        let mut f = Focus {
            session: Some(Session {
                total: 2 * MINUTE,
                left: MINUTE,
                runs: vec![
                    Run {
                        end: before_midnight(0),
                        ms: 30_000,
                    },
                    Run {
                        end: before_midnight(0) + 30_000,
                        ms: 30_000,
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        f.close(before_midnight(0) + 40_000);
        let sum = f.log.day(today() - 1).minutes + f.log.day(today()).minutes;
        assert_eq!(sum, 1)
    }
    #[test]
    fn moving_the_clock_adds_no_time() {
        let now = artifacts::now_ms();
        let s = session(30, 30, now + 30 * MINUTE);
        assert_eq!(s.left(now + 10 * MINUTE), 20 * MINUTE);
        // Set back an hour: nothing has been done yet and nothing is owed.
        assert_eq!(
            (s.left(now - 60 * MINUTE), s.spent(now - 60 * MINUTE)),
            (30 * MINUTE, 0)
        );
        // Set forward a week: the timer ends, and it is thirty minutes long.
        let mut f = Focus {
            session: Some(s),
            ..Default::default()
        };
        let mut book = notebook::Notebook::default();
        f.tick(&mut book, now + 7 * when::DAY_MS);
        let total: u32 = (today() - 1..=today() + 1)
            .map(|d| f.log.day(d).minutes)
            .sum();
        assert_eq!(total, 30);
        // It ended long before anyone looked, so nothing is played.
        assert_eq!(f.stage(), Stage::Idle)
    }
    #[test]
    fn a_session_survives_a_restart_and_a_sleep() {
        let dir = Dir::new("restart");
        let path = dir.0.join("notebook.json");
        let mut book = notebook::Notebook::at(path.clone());
        let mut f = Focus::open(&dir.0);
        f.choose(25);
        f.call("Reading");
        assert!(f.start(&mut book));
        let due = book.timer().unwrap().due;
        drop((f, book));
        let mut book = notebook::Notebook::at(path.clone());
        let mut f = Focus::open(&dir.0);
        assert_eq!(f.stage(), Stage::Running);
        let now = f.now(due - 5 * MINUTE);
        assert_eq!((now.name.as_str(), now.left), ("Reading", 5 * MINUTE));
        // While the notes cannot be read its timer is not there. That is no
        // reason to end it.
        let entries = std::mem::take(&mut book.entries);
        book.held = true;
        assert_eq!(f.tick(&mut book, due - 5 * MINUTE), 1.);
        assert_eq!(f.stage(), Stage::Running);
        (book.entries, book.held) = (entries, false);
        // Asleep past the end: the notebook rings, and it ended when it was
        // due and not when the PC woke.
        assert_eq!(f.tick(&mut book, due + 200 * MINUTE), 0.05);
        book.entries[0].done = true;
        f.tick(&mut book, due + 200 * MINUTE);
        assert!(book.entries.is_empty() && f.stage() == Stage::Idle);
        let day = when::day_of(&when::local(due).unwrap());
        let f = Focus::open(&dir.0);
        assert_eq!(f.log.day(day).sessions, 1);
        assert_eq!(f.minutes, 25);
        assert!(!std::fs::read_to_string(dir.0.join("focus-session.json"))
            .unwrap()
            .contains("Reading"))
    }
    #[test]
    fn stopping_it_from_the_notch_logs_it_and_discarding_does_not() {
        let dir = Dir::new("stop");
        let mut book = notebook::Notebook::at(dir.0.join("notebook.json"));
        let mut f = Focus::open(&dir.0);
        assert!(f.start(&mut book));
        let id = f.timer().unwrap();
        let start = book.timer().unwrap().due - 25 * MINUTE;
        assert!(book.stop_timer(id));
        f.tick(&mut book, start + 12 * MINUTE);
        let day = when::day_of(&when::local(start).unwrap());
        let sum = |f: &Focus| (day..=day + 1).map(|d| f.log.day(d).minutes).sum::<u32>();
        assert_eq!((sum(&f), f.stage()), (12, Stage::Done));
        assert!(f.start(&mut book) && f.discard(&mut book));
        assert!(book.timer().is_none() && f.stage() == Stage::Idle);
        assert_eq!(sum(&f), 12);
        // A touch and a change of mind is not a session.
        assert!(f.start(&mut book));
        let start = book.timer().unwrap().due - 25 * MINUTE;
        f.finish(&mut book, start + 4000);
        assert_eq!((sum(&f), f.stage()), (12, Stage::Idle))
    }
    #[test]
    fn a_damaged_log_is_put_aside_and_never_lost() {
        let dir = Dir::new("damage");
        let path = dir.0.join("focus.json");
        for (n, bad) in [
            "{",
            r#"{"2026-02-30":{"minutes":4,"sessions":1}}"#,
            r#"{"2026-02-03":9}"#,
        ]
        .into_iter()
        .enumerate()
        {
            let aside = dir.0.join("focus.damaged.json");
            let _ = std::fs::remove_file(&aside);
            std::fs::write(&path, bad).unwrap();
            let mut log = Log::open(path.clone());
            assert!(log.damaged && log.days.is_empty(), "{n}");
            // Opening it changes nothing on the disk.
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
            log.add(when::number(2026, 12, 21), 40, 1);
            log.save();
            assert!(!log.unsaved);
            assert_eq!(std::fs::read_to_string(&aside).unwrap(), bad);
            assert_eq!(
                Log::open(path.clone())
                    .day(when::number(2026, 12, 21))
                    .minutes,
                40
            );
        }
        // With one put aside already, the next one gets a name of its own, and
        // the minutes since are kept.
        std::fs::write(&path, "[]").unwrap();
        let mut log = Log::open(path.clone());
        log.add(1, 1, 1);
        log.save();
        let next = dir.0.join("focus.damaged-2.json");
        assert!(!log.unsaved && std::fs::read_to_string(next).unwrap() == "[]");
        assert_eq!(Log::open(path.clone()).day(1).minutes, 1);
        // A damaged session starts afresh and leaves the log alone.
        std::fs::write(dir.0.join("focus-session.json"), "\0\0").unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(Focus::open(&dir.0).stage(), Stage::Idle)
    }
    #[test]
    fn a_failed_save_is_made_up_by_the_next() {
        let dir = Dir::new("retry");
        let path = dir.0.join("focus.json");
        let mut log = Log::open(path.clone());
        std::fs::create_dir(&path).unwrap();
        log.add(9, 10, 1);
        log.save();
        assert!(log.unsaved);
        std::fs::remove_dir(&path).unwrap();
        log.add(9, 5, 1);
        log.save();
        assert_eq!(
            Log::open(path).day(9),
            Day {
                minutes: 15,
                sessions: 2
            }
        );
        let week = log.week(8);
        assert_eq!(
            (week[0].minutes, week[1].minutes, week[2].minutes),
            (0, 15, 0)
        )
    }
}
