//! What the open jobs still need: their names and files count as taken [B34],
//! also those of a job that waits for its drive and holds nobody up.
//!
//! Jobs that run wait for each other by their paths (`work.rs`). This is for
//! the one that is not running, so that nobody takes its files away from it
//! without hearing that a job needs them.
use crate::{job::*, names::*, sys::VolumeId};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

type Key = Vec<u16>;

/// A path as it is compared: every way of writing it that means the same.
pub fn key(path: &Path) -> Key {
    let path = verbatim(path).unwrap_or(path.to_owned());
    let mut key = fold(&wide(path.as_os_str()));
    // Only that of a drive ends with one.
    if key.last() == Some(&u16::from(b'\\')) {
        key.pop();
    }
    key
}
/// The folders this path is in, up to its drive.
pub fn above(path: &[u16]) -> impl Iterator<Item = &[u16]> {
    let cuts = path.iter().enumerate();
    cuts.filter(|(_, u)| **u == u16::from(b'\\'))
        .map(|(n, _)| &path[..n])
}
/// A name in a folder of which this is the path.
pub fn below(folder: &[u16], name: &Name) -> Key {
    [folder, &[u16::from(b'\\')], &name.fold()].concat()
}

/// The paths of open jobs that get in the way of one plan, and whose they are.
#[derive(Default)]
struct Taken {
    /// These alone, as a folder whose files are named one by one.
    alone: HashMap<Key, u128>,
    /// These, and everything inside of them.
    whole: HashMap<Key, u128>,
    /// The folders that all of them are in.
    over: HashMap<Key, u128>,
}
impl Taken {
    fn put(&mut self, path: Key, whole: bool, number: u128) {
        for folder in above(&path) {
            if !self.over.contains_key(folder) {
                self.over.insert(folder.to_vec(), number);
            }
        }
        (if whole {
            &mut self.whole
        } else {
            &mut self.alone
        })
        .insert(path, number);
    }
    /// The job that needs this path, or something in it when that goes along.
    fn by(&self, path: &[u16], goes: bool) -> Option<u128> {
        let itself = self.alone.get(path).or_else(|| self.whole.get(path));
        let inside = || self.over.get(path).filter(|_| goes);
        let around = || above(path).find_map(|p| self.whole.get(p));
        itself.or_else(inside).or_else(around).copied()
    }
}

/// What a plan is about: each item with a path it takes away or gives a name,
/// and whether everything inside goes along.
fn wants(plan: &Plan) -> Vec<(usize, Key, bool)> {
    let folders: Vec<Key> = plan.folders.iter().map(|f| key(&f.place)).collect();
    let path = |at: &At| below(&folders[at.folder as usize], &at.name);
    let mut out = vec![];
    for (n, item) in plan.items.iter().enumerate() {
        let goes = !matches!(item.act, Act::Copy | Act::Folder);
        if let Some(from) = item.from.as_ref().filter(|_| goes) {
            out.push((n, path(from), item.act != Act::Empty))
        }
        out.extend(item.to.as_ref().map(|to| (n, path(to), false)))
    }
    out
}

/// The items of a plan that an open job stands against, each with the number
/// of that job.
pub fn needed<'a>(plan: &Plan, open: impl Iterator<Item = &'a Job>) -> Vec<(usize, u128)> {
    let mut open = open.peekable();
    // Nearly always. Then nothing is counted.
    if open.peek().is_none() {
        return vec![];
    }
    let wants = wants(plan);
    let itself: HashSet<&[u16]> = wants.iter().map(|w| &w.1[..]).collect();
    let around: HashSet<&[u16]> = wants.iter().flat_map(|w| above(&w.1)).collect();
    let mut taken = Taken::default();
    // What lies in the bin is known by its ID: it may be there before its place
    // is on record.
    let mut in_bin: HashMap<(VolumeId, u128), u128> = HashMap::new();
    for job in open {
        // A job may have a million files. Only folders that have to do with
        // this plan are looked into.
        let folders = job.plan.folders.iter().map(|f| {
            let folder = key(&f.place);
            let near = around.contains(&folder[..])
                || itself.contains(&folder[..])
                || above(&folder).any(|p| itself.contains(p));
            near.then_some(folder)
        });
        let folders: Vec<Option<Key>> = folders.collect();
        let mut take = |at: &At, name: &Name, whole: bool| {
            if let Some(folder) = &folders[at.folder as usize] {
                taken.put(below(folder, name), whole, job.plan.number)
            }
        };
        // What the user has ended needs nothing of theirs any more. Then, and
        // when it is settled, only what lies under a name of ours counts.
        let needs = job.settled.is_none() && !job.cancelled;
        for (n, (item, s)) in job.plan.items.iter().zip(&job.state).enumerate() {
            let one_by_one = matches!(item.act, Act::Folder | Act::Empty);
            // What is to come out of the bin, and an old file that has to when
            // the new one does not arrive. Also once the user has said stop.
            let back = item.back.as_ref().map(|b| b.stamp);
            let back = back.filter(|_| item.act != Act::Restore || s.placed.is_none());
            let old = item.old.map(|o| o.stamp);
            let old = old.filter(|_| (s.to_bin || s.bin.is_some()) && s.placed.is_none());
            for stamp in back.into_iter().chain(old) {
                if stamp.id != 0 && job.settled.is_none() {
                    in_bin.insert((stamp.volume, stamp.id), job.plan.number);
                }
            }
            if let Some(from) = &item.from {
                if needs {
                    take(from, &from.name, !one_by_one)
                }
                if s.parking && s.placed.is_none() {
                    take(from, &parked(job.id, n), true)
                }
            }
            if let Some(to) = &item.to {
                if needs {
                    take(to, &to.name, !one_by_one)
                }
                if s.stray || (s.safe.is_some() && s.placed.is_none()) {
                    take(to, &temporary(job.id, n), true)
                }
                if s.aside && !job.cleared {
                    take(to, &aside(job.id), true)
                }
            }
        }
    }
    let mut out: Vec<_> = wants
        .iter()
        .filter_map(|(n, path, goes)| Some((*n, taken.by(path, *goes)?)))
        .collect();
    let by_id = |(n, item): (usize, &Item)| {
        let goes = item.was.filter(|_| item.act != Act::Copy);
        let what = goes.or(item.back.as_ref().map(|b| b.stamp))?;
        Some((n, *in_bin.get(&(what.volume, what.id))?))
    };
    out.extend(plan.items.iter().enumerate().filter_map(by_id));
    out.sort_by_key(|n| n.0);
    out.dedup_by_key(|n| n.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{Binned, Stamp};

    fn at(folder: u32, name: &str) -> Option<At> {
        Some(At {
            folder,
            name: Name::text(name).unwrap(),
        })
    }
    fn plan(number: u128, items: Vec<Item>) -> Plan {
        let place = |p: &str| Place {
            place: format!(r"\\?\{p}").into(),
            shown: p.into(),
            volume: VolumeId::default(),
        };
        Plan {
            number,
            kind: Kind::Copy,
            about: About::default(),
            time: 0,
            folders: [r"C:\a", r"C:\a\d", r"E:\b", r"E:\b\d", r"C:\"]
                .map(place)
                .into(),
            items,
            of: None,
            not: vec![],
        }
    }
    fn item(act: Act, from: Option<At>, to: Option<At>) -> Item {
        Item {
            from,
            to,
            ..Item::new(act)
        }
    }
    /// A job that copies `a\1` and the folder `a\d` with one file, and moves
    /// the folder `a\whole` to another name.
    fn job() -> Job {
        let items = vec![
            item(Act::Copy, at(0, "1"), at(2, "1")),
            item(Act::Folder, at(0, "d"), at(2, "d")),
            item(Act::Copy, at(1, "2"), at(3, "2")),
            item(Act::Rename, at(0, "whole"), at(0, "other")),
        ];
        Job::new(5, plan(77, items))
    }
    fn stands_against(it: Item, job: &Job) -> bool {
        let out = needed(&plan(1, vec![it]), [job].into_iter());
        assert!(out.iter().all(|n| *n == (0, 77)));
        !out.is_empty()
    }
    #[test]
    fn whoever_takes_something_away_hears_of_it() {
        let job = job();
        let gone = |folder, name| stands_against(item(Act::Recycle, at(folder, name), None), &job);
        assert!(gone(0, "1") && gone(1, "2") && gone(0, "WHOLE") && gone(2, "1"));
        assert!(gone(0, "d") && gone(4, "a"), "something of it is in there");
        assert!(!gone(0, "2") && !gone(0, "10") && !gone(1, "new"));
        // Its own names, where something lies under them.
        assert!(!gone(2, &temporary(5, 0).to_string()));
        let mut job = job.clone();
        job.state[0].safe = Some(Default::default());
        let temp = item(Act::Recycle, at(2, &temporary(5, 0).to_string()), None);
        assert!(stands_against(temp, &job));
    }
    #[test]
    fn whoever_wants_a_name_of_it_hears_of_it() {
        let job = job();
        let new =
            |folder, name| stands_against(item(Act::Copy, at(4, "x"), at(folder, name)), &job);
        assert!(new(2, "1") && new(3, "2") && new(0, "other") && new(2, "D"));
        assert!(!new(2, "2") && !new(3, "1") && !new(1, "new"));
        // To read what it only reads, or even moves, takes nothing from it.
        let reads = item(Act::Copy, at(0, "1"), at(4, "y"));
        assert!(!stands_against(reads, &job));
    }
    /// An old file is in the bin as soon as it may be there, and until the new
    /// one has its place. Also when the user has said stop.
    #[test]
    fn an_old_file_in_the_bin_is_needed_until_the_new_one_is_there() {
        let stamp = |id| Stamp {
            id,
            ..Default::default()
        };
        let old = |goes| Old {
            stamp: stamp(9),
            goes,
        };
        let new = Item {
            old: Some(old(Goes::Bin)),
            ..item(Act::Copy, at(0, "1"), at(2, "1"))
        };
        let mut job = Job::new(5, plan(77, vec![new]));
        let gone = |job: &Job, id| {
            let one = item(Act::Delete, at(4, "$R1"), None);
            let was = Some(stamp(id));
            stands_against(Item { was, ..one }, job)
        };
        assert!(!gone(&job, 9));
        job.state[0].to_bin = true;
        job.cancelled = true;
        assert!(gone(&job, 9) && !gone(&job, 8));
        job.state[0].placed = Some(Default::default());
        assert!(!gone(&job, 9));
        // And what a job is to bring back, until it has.
        let place = r"C:\$Recycle.Bin\S\$R1".into();
        let back = Some(Binned {
            stamp: stamp(9),
            place,
        });
        let it = item(Act::Restore, None, at(2, "1"));
        let mut job = Job::new(6, plan(77, vec![Item { back, ..it }]));
        assert!(gone(&job, 9));
        job.state[0].placed = Some(stamp(9));
        assert!(!gone(&job, 9));
        job.state[0].placed = None;
        job.settled = Some(vec![]);
        assert!(!gone(&job, 9));
    }
    #[test]
    fn what_was_ended_only_keeps_what_has_a_name_of_ours() {
        let mut job = job();
        job.cancelled = true;
        let gone = |job: &Job, folder, name: &str| {
            stands_against(item(Act::Recycle, at(folder, name), None), job)
        };
        assert!(!gone(&job, 0, "1") && !gone(&job, 2, "1"));
        job.state[0].aside = true;
        assert!(!gone(&job, 0, "1") && gone(&job, 2, &aside(5).to_string()));
        job.cleared = true;
        assert!(!gone(&job, 2, &aside(5).to_string()));
    }
}
