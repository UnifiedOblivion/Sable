//! T3 and T20: a job that is cut, or refused something, at any call.
use super::world::*;
use crate::{engine::Engine, job::*, lab::*, names::*, plan::*, run::*};
use std::{
    collections::{BTreeMap, BTreeSet},
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering::*},
        Mutex,
    },
};

/// Which job of a case is cut: the first one, the one that takes it back, or
/// the one that does it again.
pub const PARTS: [Kind; 3] = [Kind::Copy, Kind::Undo, Kind::Redo];

/// Every case and part, or those whose name has this in it: long runs are
/// split over several processes.
pub fn parts() -> Vec<(&'static Case, Kind)> {
    let only = std::env::var("SABLE_FILES_CASES").unwrap_or_default();
    let wanted = |c: &&Case| only.is_empty() || only.split(',').any(|o| c.name == o);
    let of = |c: &'static Case| {
        PARTS
            .into_iter()
            .filter(|p| *p == Kind::Copy || c.undo)
            .map(move |p| (c, p))
    };
    CASES.iter().filter(wanted).flat_map(of).collect()
}
/// How many calls the job makes that is cut.
pub fn calls(case: &Case, part: Kind) -> u64 {
    let set = set(case, part);
    // Gone before its room is, or the journal is still open there.
    let world = go(case, part, &set, (case.rules)(&set.room)).unwrap();
    world.lab.count()
}
/// A case at the point where the job that is cut comes next.
pub struct Set {
    pub room: Room,
    pub before: BTreeSet<String>,
    /// What there was at first.
    pub first: BTreeMap<String, String>,
    /// The job that is taken back or done again.
    pub id: JobId,
    /// Below here the power may have taken any byte. That is a protected
    /// folder: only Windows writes there, and nobody can flush it.
    pub torn: Option<&'static str>,
}
pub fn set(case: &Case, part: Kind) -> Set {
    let room = Room::new("stops");
    files(&room, case.files);
    let world = World::new(&room, (case.rules)(&room)).unwrap();
    let (first, before) = (seen(&room), everything(&room));
    let mut id = 0;
    if part != Kind::Copy {
        id = world.job(&(case.ask)(&room), case.answer).unwrap().id;
    }
    if part == Kind::Redo {
        world.turn(id, Kind::Undo).unwrap();
    }
    Set {
        room,
        before,
        first,
        id,
        torn: None,
    }
}
/// The job that is cut. What it answers does not matter: its process is gone.
pub fn go(case: &Case, part: Kind, set: &Set, rules: Rules) -> Option<World> {
    let world = World::new(&set.room, rules).ok()?;
    go_on(case, part, set, &world);
    Some(world)
}
pub fn go_on(case: &Case, part: Kind, set: &Set, world: &World) {
    if part == Kind::Copy {
        let _ = world.job(&(case.ask)(&set.room), case.answer);
    } else {
        let _ = world.turn(set.id, part);
    }
}
pub fn all_of<T: Send>(jobs: Vec<T>, f: impl Fn(T) + Sync) {
    let jobs = Mutex::new(jobs.into_iter());
    std::thread::scope(|s| {
        // Two, because these tests run beside each other.
        for _ in 0..2 {
            s.spawn(|| loop {
                let Some(j) = jobs.lock().unwrap().next() else {
                    return;
                };
                f(j)
            });
        }
    });
}
/// The same for tests that say how many of these went wrong, and not only that
/// one did. How many were done.
pub fn check_all<T: Send>(jobs: Vec<T>, f: impl Fn(T) -> Result<u64, String> + Sync) -> u64 {
    let (count, all) = (AtomicU64::new(0), jobs.len());
    let bad = Mutex::new(vec![]);
    all_of(jobs, |job| {
        let r = catch_unwind(AssertUnwindSafe(|| f(job)));
        match r.unwrap_or(Err("it panicked, see above".into())) {
            Ok(n) => {
                count.fetch_add(n, Relaxed);
            }
            Err(why) => bad.lock().unwrap().push(why),
        }
    });
    let mut bad = bad.into_inner().unwrap();
    if !bad.is_empty() {
        bad.sort_by_key(String::len);
        bad.iter_mut()
            .for_each(|b| *b = b.chars().take(1200).collect());
        let some = bad.iter().step_by(bad.len().div_ceil(5));
        let some: Vec<_> = some.map(String::as_str).collect();
        panic!("{} of {all} went wrong:\n{}", bad.len(), some.join("\n\n"))
    }
    count.into_inner()
}
/// In the moment a job was cut, before anybody repairs it: every content and
/// every stream is where it was or where it was going, or under a name of ours
/// that the journal knows of. "Somewhere" is not enough.
pub fn in_one_of_two_places(case: &Case, set: &Set) -> Result<(), String> {
    let now = tree(set.room.path());
    let world =
        World::new(&set.room, (case.rules)(&set.room)).map_err(|f| format!("no journal: {f:?}"))?;
    let mut ours = BTreeSet::new();
    for job in world.engine.jobs() {
        for (n, (item, s)) in job.plan.items.iter().zip(&job.state).enumerate() {
            let mut add = |at: &At, name: Name| {
                let folder = &job.plan.folders[at.folder as usize].shown;
                let path = folder.join(name.os());
                let path = path.strip_prefix(set.room.path()).unwrap();
                ours.insert(path.to_string_lossy().replace('\\', "/"));
            };
            if let (Some(to), true) = (&item.to, s.safe.is_some()) {
                add(to, temporary(job.id, n))
            }
            if let (Some(from), true) = (&item.from, s.parking) {
                add(from, parked(job.id, n))
            }
            if let (Some(to), true) = (&item.to, s.aside) {
                let name = job.old_name(n).unwrap();
                let folder = aside(job.id).to_string();
                add(to, name.clone());
                let at = &job.plan.folders[to.folder as usize].shown;
                let at = at.strip_prefix(set.room.path()).unwrap().join(folder);
                ours.insert(at.join(name.os()).to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let after: BTreeSet<&str> = case
        .after
        .iter()
        .map(|a| a.split('=').next().unwrap())
        .collect();
    let fits = |path: &str, content: &str| {
        let file = path.strip_suffix(":side").unwrap_or(path);
        set.first.get(path).is_some_and(|c| c == content)
            || after.contains(path)
            || path.contains("$Recycle.Bin")
            || ours.contains(file)
    };
    for content in &set.before {
        let places: Vec<_> = now.iter().filter(|(_, c)| *c == content).collect();
        if !places.iter().any(|(p, c)| fits(p, c)) && !case.gone.contains(&content.as_str()) {
            return Err(format!(
                "{content:?} is at {places:?}, and the journal knows of {ours:?}"
            ));
        }
    }
    Ok(())
}
/// After a new worker has looked after everything: nothing is lost, nothing
/// of ours is left, every job is settled, and what is said is so.
pub fn repaired(gone: &[&str], case: &Case, set: &Set) -> Result<(), String> {
    looked_after(gone, case, set, true)
}
/// `told` when nobody has changed anything since the last job said how it was.
pub fn looked_after(gone: &[&str], case: &Case, set: &Set, told: bool) -> Result<(), String> {
    let world =
        World::new(&set.room, (case.rules)(&set.room)).map_err(|f| format!("no journal: {f:?}"))?;
    let over = world.engine.open_jobs().is_empty();
    world
        .repair(case.answer)
        .map_err(|t| format!("repair: {t:?}"))?;
    let last = world.engine.jobs().pop();
    let said = |e| {
        format!(
            "{e}; the last job came to {:?}",
            last.as_ref().map(|j| &j.settled)
        )
    };
    let agreed = world.agreed.lock().unwrap();
    let gone: Vec<&str> = gone
        .iter()
        .copied()
        .chain(agreed.iter().map(String::as_str))
        .collect();
    let torn = |path: &str| set.torn.is_some_and(|t| path.starts_with(t));
    nothing_lost_but(&gone, &set.room, &set.before, torn).map_err(said)?;
    let ends = last.as_ref().and_then(|j| j.settled.clone());
    clean_but_for(&set.room, &ends.unwrap_or_default()).map_err(said)?;
    if !world.engine.open_jobs().is_empty() {
        return Err("a job is still open".into());
    }
    // A job that was over before the power took some of it has said that this
    // is not proven, and nobody looks at it again.
    let told = told && !(over && set.torn.is_some());
    match &last {
        Some(Job {
            id,
            settled: Some(ends),
            ..
        }) if told => told_the_truth(
            &world.engine,
            &Report {
                id: *id,
                not: vec![],
                ends: ends.clone(),
                asked: vec![],
            },
        ),
        _ => Ok(()),
    }
}
/// What a report says about each file is what the disk says.
fn told_the_truth(engine: &Engine, report: &Report) -> Result<(), String> {
    let Some(job) = engine.job(report.id) else {
        return Ok(());
    };
    let path = |at: &At| {
        job.plan.folders[at.folder as usize]
            .place
            .join(at.name.os())
    };
    let there = |at: &Option<At>| {
        at.as_ref()
            .is_some_and(|a| std::fs::symlink_metadata(path(a)).is_ok())
    };
    for (n, (item, end)) in job.plan.items.iter().zip(&report.ends).enumerate() {
        let say = |what: &str| Err(format!("item {n} {item:?} ended as {end:?}, and {what}"));
        let stays = end.notes.iter().any(|n| matches!(n, Note::Stays(_)));
        let given = job.plan.items.iter().any(|o| o.to == item.from);
        match (&end.end, item.act) {
            (End::Done, Act::Folder | Act::Copy | Act::Carry | Act::Rename | Act::Restore)
                if !there(&item.to) =>
            {
                return say("it is not there")
            }
            (
                End::Done,
                Act::Carry | Act::Rename | Act::Recycle | Act::Delete | Act::Empty | Act::Unmake,
            ) if there(&item.from) && !stays && !given && item.back.is_none() => {
                // A name that differs in case only is still there.
                if item
                    .to
                    .as_ref()
                    .is_none_or(|t| t.name.fold() != item.from.as_ref().unwrap().name.fold())
                {
                    return say("its source is there");
                }
            }
            (
                End::Failed(Trouble::Left | Trouble::Changed | Trouble::Busy(_))
                | End::Cancelled
                | End::Skipped,
                Act::Copy | Act::Carry | Act::Rename | Act::Recycle | Act::Delete,
            ) if !there(&item.from) => {
                return say("its source is gone");
            }
            (End::Failed(Trouble::Missing | Trouble::Lost), _) => {
                return say("nobody has taken anything away")
            }
            _ => {}
        }
    }
    old_files_are_there(engine, report)
}
/// A file that was to be replaced by one that never came is at its name, or
/// the report says where it is.
pub fn old_files_are_there(engine: &Engine, report: &Report) -> Result<(), String> {
    let Some(job) = engine.job(report.id) else {
        return Ok(());
    };
    for (n, (item, end)) in job.plan.items.iter().zip(&report.ends).enumerate() {
        let told =
            |n: &Note| matches!(n, Note::OldNamed(_) | Note::OldInBin(_) | Note::OldAside(_));
        let (Some(to), Some(_)) = (&item.to, item.old) else {
            continue;
        };
        // Its own name, and not the one the new file was to have later.
        let name = job.old_name(n).unwrap_or(to.name.clone());
        let at = job.plan.folders[to.folder as usize].shown.join(name.os());
        if end.end != End::Done
            && std::fs::symlink_metadata(at).is_err()
            && !end.notes.iter().any(told)
        {
            return Err(format!(
                "item {n} {item:?} ended as {end:?}, and its old file went"
            ));
        }
    }
    Ok(())
}
/// Once a job is on record, its interruption may not change what comes of it.
/// Only deletes do not go on, those of an Undo included: they are reported,
/// and turning the job round gives back what had gone.
pub fn came_to_its_end(case: &Case, set: &Set, part: Kind) -> Result<(), String> {
    if ["for good", "the bin is emptied"].contains(&case.name) {
        return Ok(());
    }
    let world =
        World::new(&set.room, (case.rules)(&set.room)).map_err(|f| format!("no journal: {f:?}"))?;
    let job = world
        .engine
        .jobs()
        .into_iter()
        .next_back()
        .filter(|j| part == Kind::Copy || j.plan.kind == part);
    let first = shown(&set.first);
    let after: Vec<String> = case.after.iter().map(|s| s.to_string()).collect();
    let (from, to) = if part == Kind::Undo {
        (after, first)
    } else {
        (first, after)
    };
    // Nothing on record: nothing has begun.
    let mut want = &from;
    if let Some(job) = &job {
        let ends = job.settled.as_ref().ok_or("it is not settled")?;
        let said = |end: End| ends.iter().any(|e| e.end == end);
        if said(End::Failed(Trouble::Unclear)) {
            // Files of one size and time that nothing tells apart. Nothing is
            // lost, and the user was told.
            let ids =
                World::new(&set.room, (case.rules)(&set.room)).is_ok_and(|w| w.lab.lasting_ids());
            return if ids {
                Err("unclear, where files have IDs".into())
            } else {
                Ok(())
            };
        }
        // What nobody could flush is not taken from its place after a cut.
        if protects(case)
            && ends.iter().any(|e| {
                e.notes.contains(&Note::Stays(Trouble::Left)) || e.end == End::Failed(Trouble::Left)
            })
        {
            return Ok(());
        }
        // A folder that still has something in it has only been looked at.
        let did = |(e, i): (&Ended, &Item)| {
            let stays = |n: &Note| matches!(n, Note::Stays(_));
            e.end == End::Done && !(i.act == Act::Empty && e.notes.iter().any(stays))
        };
        if !said(End::Failed(Trouble::Left)) {
            want = &to
        } else if ends.iter().zip(&job.plan.items).any(did) {
            let id = if part == Kind::Copy { job.id } else { set.id };
            let r = world
                .turn(
                    id,
                    if part == Kind::Undo {
                        Kind::Redo
                    } else {
                        Kind::Undo
                    },
                )
                .map_err(|w| format!("turned: {w:?}"))?;
            if !r.all_done() {
                return Err(format!("turned: {r:#?}"));
            }
        }
    }
    let now = shown(&seen(&set.room));
    if now != *want {
        let not_in = |a: &[String], b: &[String]| -> Vec<String> {
            a.iter().filter(|x| !b.contains(x)).cloned().collect()
        };
        return Err(format!(
            "missing {:?}, too much {:?}, after {}",
            not_in(want, &now),
            not_in(&now, want),
            job.map(|j| ends_of(&j)).unwrap_or_default()
        ));
    }
    Ok(())
}
/// What was said about each item, in one line.
pub fn ends_of(job: &Job) -> String {
    let ends = job.settled.iter().flatten().zip(&job.plan.items);
    let one = |(e, i): (&Ended, &Item)| {
        let what = i.from.as_ref().or(i.to.as_ref()).map(|a| &a.name);
        format!("{:?} {what:?} {:?} {:?}", i.act, e.end, e.notes)
    };
    ends.map(one).collect::<Vec<_>>().join("; ")
}

/// One in `every` of these. The long runs take them all.
pub fn some_of<T>(all: Vec<T>, every: usize) -> Vec<T> {
    all.into_iter().step_by(every).collect()
}
fn stops(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        let all = |n| [Stop::Before(n), Stop::Middle(n), Stop::After(n)];
        jobs.extend(
            (1..=calls(case, part))
                .flat_map(all)
                .map(|s| (case, part, s)),
        )
    }
    let jobs = some_of(jobs, every);
    let count = AtomicU64::new(0);
    all_of(jobs, |(case, part, stop)| {
        let set = set(case, part);
        go(
            case,
            part,
            &set,
            Rules {
                stop: Some(stop),
                ..(case.rules)(&set.room)
            },
        );
        let r = nothing_lost_yet(case.gone, &set.room, &set.before)
            .map_err(|e| format!("at the stop: {e}"));
        let r = r
            .and_then(|()| repaired(case.gone, case, &set))
            .and_then(|()| came_to_its_end(case, &set, part));
        if let Err(why) = r {
            panic!("{} ({part:?}), {stop:?}: {why}", case.name)
        }
        count.fetch_add(1, Relaxed);
    });
    count.into_inner()
}
/// T3: the process ends before, in the middle of, and after every call.
#[test]
#[ignore = "takes minutes"]
fn a_stop_at_every_call_of_every_kind() {
    println!("{} stops", stops(1));
}
#[test]
fn a_stop_at_some_calls_of_every_kind() {
    println!("{} stops", stops(17));
}

/// T3: stopped, and then the repair is stopped as well, at every call of it.
fn stops_in_repair(some: usize, every: u64) -> (u64, u64) {
    let (count, first) = (AtomicU64::new(0), AtomicU64::new(0));
    let mut jobs = vec![];
    for (case, part) in parts() {
        jobs.extend((1..=calls(case, part)).map(|n| (case, part, n)))
    }
    let jobs = some_of(jobs, some);
    let begin = AtomicUsize::new(std::process::id() as usize);
    all_of(jobs, |(case, part, n)| {
        first.fetch_add(1, Relaxed);
        let stop = Rules {
            stop: Some(if n % 2 == 0 {
                Stop::Middle(n)
            } else {
                Stop::After(n)
            }),
            ..Rules::default()
        };
        // Another part of the second stops each time, all of them in the end.
        let mut second = begin.fetch_add(1, Relaxed) as u64 % every + 1;
        loop {
            let set = set(case, part);
            go(
                case,
                part,
                &set,
                Rules {
                    stop: stop.stop,
                    ..(case.rules)(&set.room)
                },
            );
            let rules = Rules {
                stop: Some(if second.is_multiple_of(2) {
                    Stop::Before(second)
                } else {
                    Stop::Middle(second)
                }),
                ..(case.rules)(&set.room)
            };
            let stopped = match World::new(&set.room, rules) {
                Err(_) => true,
                Ok(world) => {
                    let _ = world.repair(case.answer);
                    world.lab.stopped()
                }
            };
            let r = nothing_lost_yet(case.gone, &set.room, &set.before)
                .map_err(|e| format!("at the second stop: {e}"));
            let r = r
                .and_then(|()| repaired(case.gone, case, &set))
                .and_then(|()| came_to_its_end(case, &set, part));
            if let Err(why) = r {
                panic!(
                    "{} ({part:?}), {:?}, then {second}: {why}",
                    case.name, stop.stop
                )
            }
            count.fetch_add(1, Relaxed);
            if !stopped {
                break;
            }
            second += every;
        }
    });
    (first.into_inner(), count.into_inner())
}
#[test]
fn a_stop_in_the_repair_of_some_stops() {
    let (first, count) = stops_in_repair(11, 40);
    println!("{first} stops, {count} second stops");
}
/// Every first stop, and every seventh second one, another seventh each time.
#[test]
#[ignore = "takes minutes"]
fn a_stop_in_the_repair_of_every_stop() {
    let (first, count) = stops_in_repair(1, 7);
    println!("{first} stops, {count} second stops");
}

/// T20: each call fails once, with each of the things a disk says: disk full,
/// access denied, somebody has it open, the device is gone.
fn failures(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        jobs.extend(
            (1..=calls(case, part)).flat_map(|n| [112, 5, 32, 1167].map(|c| (case, part, n, c))),
        )
    }
    let jobs = some_of(jobs, every);
    let count = AtomicU64::new(0);
    all_of(jobs, |(case, part, n, code)| {
        let set = set(case, part);
        let world = go(
            case,
            part,
            &set,
            Rules {
                fail: Some((n, code)),
                ..(case.rules)(&set.room)
            },
        );
        // Where a look at a file failed, other things were asked and agreed to.
        let agreed = world
            .as_ref()
            .map(|w| w.agreed.lock().unwrap().clone())
            .unwrap_or_default();
        let gone: Vec<&str> = case
            .gone
            .iter()
            .copied()
            .chain(agreed.iter().map(String::as_str))
            .collect();
        // The process goes on, and what is left open it can carry on itself.
        let r = nothing_lost(&gone, &set.room, &set.before)
            .map_err(|e| format!("after the failure: {e}"));
        let r = r.and_then(|()| match &world {
            None => Ok(()),
            Some(world) => {
                world
                    .repair(case.answer)
                    .map_err(|t| format!("carried on: {t:?}"))?;
                nothing_lost(&gone, &set.room, &set.before).map_err(|e| format!("carried on: {e}"))
            }
        });
        let log = world.map(|w| w.lab.log()).unwrap_or_default();
        if let Err(why) = r.and_then(|()| repaired(&gone, case, &set)) {
            let near: Vec<_> = log
                .iter()
                .filter(|l| l.n.abs_diff(n) < 4)
                .map(|l| (l.n, l.call, &l.at, &l.to, l.ok))
                .collect();
            panic!(
                "{} ({part:?}), call {n} says {code}: {why}; {near:#?}",
                case.name
            )
        }
        count.fetch_add(1, Relaxed);
    });
    count.into_inner()
}
#[test]
#[ignore = "takes minutes"]
fn a_failure_at_every_call_of_every_kind() {
    println!("{} failures", failures(1));
}
#[test]
fn a_failure_at_some_calls_of_every_kind() {
    println!("{} failures", failures(23));
}

/// A name that is taken after the plan is asked about at the end, once, and
/// the job can be cut while it waits.
#[test]
fn cut_while_it_waits() {
    let room = Room::new("waits");
    files(&room, &[("a/1", "one"), ("a/2", "two"), ("b/", "")]);
    let world = World::new(&room, plain_rules(&room)).unwrap();
    let draft = world.engine.plan(
        1,
        &Ask::Copy(vec![room.at("a/1"), room.at("a/2")], room.at("b"), false),
    );
    let (id, _) = world.engine.begin(draft).unwrap();
    files(&room, &[("b/1", "somebody's")]);
    let Outcome::Waiting(q) = world.engine.run(id, &Unwatched, false) else {
        panic!("nothing was asked")
    };
    assert_eq!((q.len(), q[0].to.clone()), (1, Some(room.at("b/1"))));
    drop(world);
    // The next worker asks the same, and takes the answer.
    let world = World::new(&room, plain_rules(&room)).unwrap();
    assert_eq!(world.engine.open_jobs(), [id]);
    let reports = world.repair(replace).unwrap();
    assert_eq!(reports[0].asked, q);
    assert_eq!(
        shown(&seen(&room)),
        ["a/", "a/1=one", "a/2=two", "b/", "b/1=one", "b/2=two"]
    );
    assert!(world
        .lab
        .in_bin()
        .contains_key(&room.at(r"b\1").to_string_lossy().into_owned()));
    assert!(world.turn(id, Kind::Undo).unwrap().all_done());
    assert_eq!(
        shown(&seen(&room)),
        ["a/", "a/1=one", "a/2=two", "b/", "b/1=somebody's"]
    );
}
