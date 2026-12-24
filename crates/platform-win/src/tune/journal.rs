//! The last changes, on disk before they are made. What was there is saved
//! first, so a crash in the middle of a change loses nothing.
//!
//! The file is read when somebody asks and held by nobody in between.
use crate::storage;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FILE: &str = "windows-changes.json";
const KEPT: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// Under way. Found at a start, it was cut off.
    Doing,
    Done,
    Undone,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub id: u64,
    pub setting: String,
    /// Which door of the row. The way back is the way it came.
    pub door: usize,
    pub was: String,
    pub to: String,
    /// Seconds since 1970.
    pub at: u64,
    pub stage: Stage,
    /// Goes back by itself then, unless it is kept.
    pub until: Option<u64>,
    /// What Sable left there where it got neither to `to` nor to `was`.
    #[serde(default)]
    pub left: Option<String>,
}

pub struct Journal(PathBuf);
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs())
}
impl Journal {
    pub fn here() -> Option<Self> {
        // A test has a journal of its own, or none.
        #[cfg(test)]
        return tests::PLACE.with_borrow(|p| p.clone()).map(Self);
        #[cfg(not(test))]
        storage::data_dir().map(|dir| Self(dir.join(FILE)))
    }
    #[cfg(test)]
    pub fn at(dir: &std::path::Path) -> Self {
        Self(dir.join(FILE))
    }
    pub fn all(&self) -> Vec<Change> {
        // A file that cannot be read is an empty one: there is nothing to
        // undo, and the next change starts it again.
        storage::read(&self.0)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    fn save(&self, mut all: Vec<Change>) -> std::io::Result<()> {
        // What is under way is never pushed out by what is over.
        while all.len() > KEPT {
            let old = all.iter().position(|c| !c.waits()).unwrap_or(0);
            all.remove(old);
        }
        storage::save(&self.0, &serde_json::to_vec(&all)?)
    }
    /// Write down what is there before it is changed.
    pub fn begin(&self, setting: &str, door: usize, was: &str, to: &str) -> std::io::Result<u64> {
        let mut all = self.all();
        let id = all.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        all.push(Change {
            id,
            setting: setting.into(),
            door,
            was: was.into(),
            to: to.into(),
            at: now(),
            stage: Stage::Doing,
            until: None,
            left: None,
        });
        self.save(all)?;
        Ok(id)
    }
    fn edit(&self, id: u64, f: impl FnOnce(&mut Change)) {
        let mut all = self.all();
        if let Some(c) = all.iter_mut().find(|c| c.id == id) {
            f(c);
            // Not written means still "under way", and the next start looks
            // at it again.
            let _ = self.save(all);
        }
    }
    pub fn done(&self, id: u64, returns: Option<Duration>) {
        self.edit(id, |c| {
            c.stage = Stage::Done;
            c.until = returns.map(|t| now() + t.as_secs());
        })
    }
    pub fn left(&self, id: u64, state: Option<String>) {
        self.edit(id, |c| c.left = state)
    }
    pub fn kept(&self, id: u64) {
        self.edit(id, |c| c.until = None)
    }
    pub fn undone(&self, id: u64) {
        self.edit(id, |c| {
            c.stage = Stage::Undone;
            c.until = None;
        })
    }
    /// It never happened.
    pub fn drop(&self, id: u64) {
        let mut all = self.all();
        all.retain(|c| c.id != id);
        let _ = self.save(all);
    }
    /// The change with this number, or the last one, while it can be undone.
    pub fn find(&self, id: Option<u64>) -> Option<Change> {
        self.all()
            .into_iter()
            .rev()
            .find(|c| c.stage == Stage::Done && id.is_none_or(|id| c.id == id))
    }
    /// What a crash left open.
    pub fn open(&self) -> Vec<Change> {
        // Opened at every start: without a file there is nothing to parse.
        if !self.0.exists() {
            return vec![];
        }
        self.all().into_iter().filter(Change::waits).collect()
    }
}
impl Change {
    fn waits(&self) -> bool {
        self.stage == Stage::Doing || self.until.is_some()
    }
}
/// The last changes, the newest first, for the list in Settings.
pub fn last() -> Vec<Change> {
    let mut all = Journal::here().map(|j| j.all()).unwrap_or_default();
    all.reverse();
    all
}

#[cfg(test)]
pub mod tests {
    use super::*;
    thread_local! {
        pub static PLACE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    }
    /// A journal of this test's own, gone with it.
    pub struct Own(pub PathBuf);
    impl Own {
        pub fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sable-tune-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            PLACE.set(Some(dir.join(FILE)));
            Self(dir)
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            PLACE.set(None);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn the_last_twenty_are_kept_and_what_is_under_way_stays() {
        let own = Own::new("twenty");
        let j = Journal::at(&own.0);
        let first = j.begin("a", 0, "1", "0").unwrap();
        for _ in 0..30 {
            let id = j.begin("b", 0, "1", "0").unwrap();
            j.done(id, None);
        }
        let all = j.all();
        assert_eq!(all.len(), KEPT);
        // Cut off thirty changes ago, and still known.
        assert_eq!(j.open().iter().map(|c| c.id).collect::<Vec<_>>(), [first]);
        assert_eq!(j.find(None).unwrap().id, 31);
        j.undone(31);
        assert_eq!(j.find(None).unwrap().id, 30);
        assert!(j.find(Some(31)).is_none(), "undone twice");
        j.drop(first);
        assert!(j.open().is_empty());
    }
    #[test]
    fn a_broken_file_is_an_empty_one() {
        let own = Own::new("broken");
        let j = Journal::at(&own.0);
        std::fs::write(own.0.join(FILE), b"{ not json").unwrap();
        assert!(j.all().is_empty() && j.find(None).is_none());
        assert_eq!(j.begin("a", 0, "-", "1").unwrap(), 1);
        assert_eq!(j.all()[0].was, "-");
    }
}
