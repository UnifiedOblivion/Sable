//! What the open jobs still need: their names and files count as taken [B34],
//! also those of a job that waits for its drive and holds nobody up.
//!
//! Jobs that run wait for each other by their paths (`work.rs`). This is for
//! the one that is not running, so that nobody takes its files away from it
//! without hearing that a job needs them, and for what lies in the bin, which
//! no request names.
use crate::{
    job::*,
    names::*,
    sys::{Stamp, VolumeId},
};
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

/// Files and folders of open jobs that lie in a bin, and whose they are. By
/// their ID: one may be there before its place is on record.
#[derive(Default)]
struct Things {
    by_id: HashMap<(VolumeId, u128), u128>,
    /// Where IDs do not last. In a bin, what has the size and the time of one
    /// of these counts as that one.
    like: Vec<(Stamp, u128)>,
}
impl Things {
    fn put(&mut self, it: Stamp, number: u128) {
        if it.id != 0 {
            self.by_id.insert((it.volume, it.id), number);
        } else {
            self.like.push((it, number))
        }
    }
    fn of(&self, it: &Stamp, binned: bool) -> Option<u128> {
        if it.id != 0 {
            return self.by_id.get(&(it.volume, it.id)).copied();
        }
        let mut like = self.like.iter().filter(|_| binned);
        like.find(|l| l.0.unchanged(it)).map(|l| l.1)
    }
}
/// Whether this is the path of something in a bin, however deep.
fn in_a_bin(path: &[u16]) -> bool {
    let bin = fold(&wide("$Recycle.Bin".as_ref()));
    path.split(|u| *u == u16::from(b'\\')).any(|p| *p == bin)
}

/// One thing that an open job still needs, or does away with.
enum Need<'a> {
    /// What has this name, and with `true` all that is in it.
    Named(&'a At, bool),
    /// All that has this name of ours, in the folder of that one.
    Ours(&'a At, Name),
    /// This lies in a bin, or may lie there. With its place when that is on
    /// record.
    Binned(Stamp, Option<&'a Path>),
    /// It goes for good, so nobody can have it back.
    Goes(Stamp),
}
/// What one item of a job that is not closed still needs. This is the whole
/// table, and nothing else decides it:
///
/// | Item | While | It needs |
/// |---|---|---|
/// | any | the job is not settled | `from` and `to`, by their names |
/// | the same, ended by the user | its old file has made way, or it is parked: it only goes on | `to`, and for a rename `from` |
/// | a new file | it is written, or was left behind, and has no name yet | its temporary name |
/// | a rename | it is parked | its parked name |
/// | with an old file that goes aside | until nothing is left of the job | the folder of ours |
/// | with an old file that goes to the bin | from the record that it goes until the new one has the name | the old file, in the bin |
/// | a move into a protected folder | from the record that its source goes until the job is settled: nobody could flush the target | the source, in the bin |
/// | to the bin | from the record that it goes until it is on record where it lies | itself, in the bin: a repair looks for it there |
/// | an Undo with an old file | the job is not settled | the old file, in the bin |
/// | out of the bin | until it has its name | itself, in the bin |
/// | for good | the job is not settled | nothing. It counts against all who want the same thing back |
///
/// What lies in the bin is needed also when the user has ended the job: it has
/// to come back then. What has made its way needs nothing there any more, and
/// Undo of it hears that the bin was emptied.
fn needs<'a>(job: &'a Job, n: usize, tell: &mut impl FnMut(Need<'a>)) {
    let (item, s) = (&job.plan.items[n], &job.state[n]);
    let (open, placed) = (job.settled.is_none(), s.placed.is_some());
    // Its own old file, for those that have one. For the others that is the
    // item itself.
    let gone = s.to_bin || s.bin.is_some();
    let on_its_way = !placed && (s.parking || s.aside || (item.old.is_some() && gone));
    let whole = !matches!(item.act, Act::Folder | Act::Empty);
    let named = open && (!job.cancelled || on_its_way);
    if let Some(from) = &item.from {
        if named && (!job.cancelled || item.act == Act::Rename) {
            tell(Need::Named(from, whole))
        }
        if s.parking && !placed {
            tell(Need::Ours(from, parked(job.id, n)))
        }
    }
    if let Some(to) = &item.to {
        if named {
            tell(Need::Named(to, whole))
        }
        // A folder is in its place once it is on record as made.
        if s.stray || (s.safe.is_some() && !placed && s.made.is_none()) {
            tell(Need::Ours(to, temporary(job.id, n)))
        }
        if s.aside && !job.cleared {
            tell(Need::Ours(to, aside(job.id)))
        }
    }
    if !open {
        return;
    }
    let bin = s.bin.as_ref().map(|b| &*b.place);
    if let Some(old) = item.old.filter(|_| gone && !placed) {
        tell(Need::Binned(old.stamp, bin))
    }
    if let Some(back) = &item.back {
        if item.act != Act::Restore || !placed {
            tell(Need::Binned(back.stamp, Some(&back.place)))
        }
    }
    let Some(was) = item.was else { return };
    match item.act {
        Act::Carry if item.writer == Writer::Asking && s.removing => {
            let place = s.source.as_ref().map(|b| &*b.place);
            tell(Need::Binned(was, place))
        }
        Act::Recycle | Act::Unmake if s.to_bin && s.bin.is_none() => tell(Need::Binned(was, None)),
        Act::Delete | Act::Empty => tell(Need::Goes(was)),
        _ => {}
    }
}

/// What a plan is about: each item with a path it takes away or gives a name,
/// or that it wants back out of the bin, and whether everything inside goes
/// along.
fn wants(plan: &Plan) -> Vec<(usize, Key, bool)> {
    let folders: Vec<Key> = plan.folders.iter().map(|f| key(&f.place)).collect();
    let path = |at: &At| below(&folders[at.folder as usize], &at.name);
    let mut out = vec![];
    for (n, item) in plan.items.iter().enumerate() {
        let goes = !matches!(item.act, Act::Copy | Act::Folder);
        if let Some(from) = item.from.as_ref().filter(|_| goes) {
            out.push((n, path(from), item.act != Act::Empty))
        }
        out.extend(item.to.as_ref().map(|to| (n, path(to), false)));
        out.extend(item.back.as_ref().map(|b| (n, key(&b.place), true)))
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
    let near = |path: &[u16]| {
        around.contains(path) || itself.contains(path) || above(path).any(|p| itself.contains(p))
    };
    let folders = plan.folders.iter();
    let bins: Vec<bool> = folders.map(|f| in_a_bin(&key(&f.place))).collect();
    let binned = |i: &Item| i.from.as_ref().is_some_and(|f| bins[f.folder as usize]);
    let about_bins = plan.items.iter().any(|i| i.back.is_some() || binned(i));
    let mut taken = Taken::default();
    let (mut kept, mut going) = (Things::default(), Things::default());
    for job in open {
        let number = job.plan.number;
        // A job may have a million files. Only folders that have to do with
        // this plan are looked into.
        let folders = job.plan.folders.iter().map(|f| key(&f.place));
        let folders: Vec<Option<Key>> = folders.map(|f| near(&f).then_some(f)).collect();
        for n in 0..job.plan.items.len() {
            needs(job, n, &mut |need| match need {
                Need::Named(at, whole) => {
                    if let Some(folder) = &folders[at.folder as usize] {
                        taken.put(below(folder, &at.name), whole, number)
                    }
                }
                Need::Ours(at, name) => {
                    if let Some(folder) = &folders[at.folder as usize] {
                        taken.put(below(folder, &name), true, number)
                    }
                }
                Need::Binned(stamp, place) => {
                    kept.put(stamp, number);
                    // Something inside of it has another ID.
                    let place = place.filter(|_| about_bins).map(key);
                    if let Some(place) = place.filter(|p| near(p)) {
                        taken.put(place, true, number)
                    }
                }
                Need::Goes(stamp) => going.put(stamp, number),
            })
        }
    }
    let mut out: Vec<_> = wants
        .iter()
        .filter_map(|(n, path, goes)| Some((*n, taken.by(path, *goes)?)))
        .collect();
    let by_id = |(n, item): (usize, &Item)| {
        let was = item.was.filter(|_| item.act != Act::Copy);
        let was = was.and_then(|was| kept.of(&was, binned(item)));
        let back = item.back.as_ref().map(|b| &b.stamp);
        let back = || back.and_then(|b| kept.of(b, true).or_else(|| going.of(b, true)));
        Some((n, was.or_else(back)?))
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
            folders: [
                r"C:\a",
                r"C:\a\d",
                r"E:\b",
                r"E:\b\d",
                r"C:\",
                r"C:\$Recycle.Bin\S",
                r"C:\$Recycle.Bin\S\$R1",
            ]
            .map(place)
            .into(),
            items,
            of: None,
            not: vec![],
            not_folders: vec![],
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
    /// A file with this ID, or with this size on a drive where IDs do not last.
    fn stamp(n: u128, lasting: bool) -> Stamp {
        Stamp {
            id: if lasting { n } else { 0 },
            size: n as u64,
            ..Default::default()
        }
    }
    fn binned(stamp: Stamp) -> Binned {
        Binned {
            stamp,
            place: r"\\?\C:\$Recycle.Bin\S\$R1".into(),
        }
    }
    /// The rows of the table that are about the bins, one record after the
    /// other, and whether the file is needed there from that one on.
    #[test]
    fn what_a_job_needs_in_the_bin() {
        type Steps = Vec<(fn(&mut State), bool)>;
        for lasting in [true, false] {
            let nine = stamp(9, lasting);
            let was = |act| Item {
                was: Some(nine),
                ..item(act, at(0, "1"), at(2, "1"))
            };
            let back = |act| Item {
                back: Some(binned(nine)),
                ..item(act, at(0, "1"), at(2, "1"))
            };
            let old = Item {
                old: Some(Old {
                    stamp: nine,
                    goes: Goes::Bin,
                }),
                ..item(Act::Copy, at(0, "1"), at(2, "1"))
            };
            let asking = Item {
                writer: Writer::Asking,
                ..was(Act::Carry)
            };
            let begun: (fn(&mut State), bool) = (|_| (), false);
            let to_bin: (fn(&mut State), bool) = (|s| s.to_bin = true, true);
            let lies: fn(&mut State) = |s| s.bin = Some(binned(stamp(9, true)));
            let placed: fn(&mut State) = |s| s.placed = Some(Default::default());
            let removing: fn(&mut State) = |s| s.removing = true;
            let source: fn(&mut State) = |s| s.source = Some(binned(stamp(9, true)));
            let rows: Vec<(Item, Steps)> = vec![
                (old, vec![begun, to_bin, (lies, true), (placed, false)]),
                (
                    asking,
                    vec![begun, (placed, false), (removing, true), (source, true)],
                ),
                // Ours goes through the handle it was read by.
                (was(Act::Carry), vec![begun, (removing, false)]),
                (was(Act::Recycle), vec![begun, to_bin, (lies, false)]),
                (was(Act::Unmake), vec![begun, to_bin, (lies, false)]),
                (back(Act::Unmake), vec![(|_| (), true), (placed, true)]),
                (back(Act::Rename), vec![(|_| (), true), (placed, true)]),
                (back(Act::Restore), vec![(|_| (), true), (placed, false)]),
            ];
            let gone = |job: &Job, id| {
                let one = item(Act::Delete, at(5, "$R2"), None);
                let was = Some(stamp(id, lasting));
                stands_against(Item { was, ..one }, job)
            };
            for (it, steps) in rows {
                let what = format!("{:?} by {:?}, {lasting}", it.act, it.writer);
                let mut job = Job::new(5, plan(77, vec![it]));
                for (n, (step, needed)) in steps.into_iter().enumerate() {
                    step(&mut job.state[0]);
                    for cancelled in [false, true] {
                        job.cancelled = cancelled;
                        assert_eq!(gone(&job, 9), needed, "{what}, step {n}, {cancelled}");
                        assert!(!gone(&job, 8), "{what}, step {n}: another file");
                    }
                }
                job.settled = Some(vec![]);
                assert!(!gone(&job, 9), "{what}: over");
            }
        }
    }
    /// What is about to go for good is nobody's to bring back.
    #[test]
    fn what_a_job_deletes_cannot_come_back() {
        for lasting in [true, false] {
            for act in [Act::Delete, Act::Empty] {
                let gone = Item {
                    was: Some(stamp(9, lasting)),
                    ..item(act, at(5, "$R7"), None)
                };
                let mut job = Job::new(5, plan(77, vec![gone]));
                let back = |job: &Job, id, act| {
                    let back = Some(binned(stamp(id, lasting)));
                    let was = Some(stamp(1, lasting));
                    let one = item(act, at(1, "x"), at(3, "x"));
                    stands_against(Item { back, was, ..one }, job)
                };
                for act in [Act::Restore, Act::Unmake, Act::Rename] {
                    assert!(back(&job, 9, act) && !back(&job, 8, act), "{act:?}")
                }
                job.settled = Some(vec![]);
                assert!(!back(&job, 9, Act::Restore));
            }
        }
    }
    /// By its place as well: what is inside of it has an ID of its own.
    #[test]
    fn nothing_goes_out_of_what_is_to_come_back() {
        let back = Some(binned(stamp(9, true)));
        let whole = item(Act::Restore, None, at(2, "1"));
        let job = Job::new(5, plan(77, vec![Item { back, ..whole }]));
        let inside = |folder| {
            let was = Some(stamp(4, true));
            let one = item(Act::Delete, at(folder, "in"), None);
            stands_against(Item { was, ..one }, &job)
        };
        assert!(inside(6) && !inside(5));
        // And the other way round.
        let was = Some(stamp(4, true));
        let one = item(Act::Delete, at(6, "in"), None);
        let job = Job::new(5, plan(77, vec![Item { was, ..one }]));
        let back = Some(binned(stamp(9, true)));
        let whole = item(Act::Restore, None, at(2, "1"));
        assert!(stands_against(Item { back, ..whole }, &job))
    }
    /// The user has ended a job, and one of its files has made way for a new
    /// one. That one goes on, so its names are not free yet.
    #[test]
    fn what_only_goes_on_keeps_its_names() {
        let old = |act| Item {
            old: Some(Old {
                stamp: stamp(9, true),
                goes: Goes::Bin,
            }),
            ..item(act, at(0, "1"), at(2, "1"))
        };
        for act in [Act::Copy, Act::Rename] {
            let mut job = Job::new(5, plan(77, vec![old(act)]));
            job.cancelled = true;
            let gone =
                |job: &Job, folder| stands_against(item(Act::Recycle, at(folder, "1"), None), job);
            assert!(!gone(&job, 0) && !gone(&job, 2));
            job.state[0].to_bin = true;
            assert!(gone(&job, 2) && gone(&job, 0) == (act == Act::Rename));
            job.state[0].placed = Some(Default::default());
            assert!(!gone(&job, 0) && !gone(&job, 2))
        }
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
