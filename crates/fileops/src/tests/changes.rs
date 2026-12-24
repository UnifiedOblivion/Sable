//! T15 and T18, and "Cancel" at every moment: what others do while a job runs.
use super::{stops::*, world::*};
use crate::{job::*, lab::*, run::*, sys::*};
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering::*},
        Arc, Mutex,
    },
};

// --- T15 -----------------------------------------------------------------

/// What somebody else does to one file, in the middle of a job.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Write something else into it.
    Edit,
    /// Another file under its name, as most programs save.
    Save,
    Delete,
    /// Something new under a name that is free.
    Create,
}
const DEEDS: [Deed; 4] = [Deed::Edit, Deed::Save, Deed::Delete, Deed::Create];
/// Do it as another program would. What it left and what it took, if Windows
/// allowed it.
pub fn deed(at: &Path, deed: Deed, new: &str) -> (Option<String>, Option<String>) {
    let old = fs::read_to_string(at).ok();
    let free = fs::symlink_metadata(at).is_err();
    let ok = match deed {
        // In place, with the same handle all along, or not at all.
        Deed::Edit if !free => fs::OpenOptions::new()
            .write(true)
            .open(at)
            .is_ok_and(|mut f| {
                use std::io::Write;
                f.set_len(0).is_ok() && f.write_all(new.as_bytes()).is_ok()
            }),
        Deed::Save if !free => {
            let beside = at.with_extension("saved");
            fs::write(&beside, new).unwrap();
            let r = fs::rename(&beside, at);
            let _ = fs::remove_file(&beside);
            r.is_ok()
        }
        Deed::Delete if !free => {
            return (None, fs::remove_file(at).is_ok().then_some(old).flatten())
        }
        Deed::Create if free => {
            let _ = fs::create_dir(at.parent().unwrap());
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(at)
                .is_ok_and(|mut f| {
                    use std::io::Write;
                    f.write_all(new.as_bytes()).is_ok()
                })
        }
        _ => false,
    };
    if ok {
        (Some(new.to_owned()), old)
    } else {
        (None, None)
    }
}
/// Files a deed may be about: those of the case, before and after it. Notes
/// about what is in the bin are Windows' own.
pub fn victims(case: &Case) -> Vec<String> {
    let before = case
        .files
        .iter()
        .filter(|f| !f.0.ends_with('/'))
        .map(|f| f.0.to_owned());
    let after = case
        .after
        .iter()
        .filter_map(|a| a.split_once('='))
        .map(|a| a.0.to_owned());
    let users = |p: &String| !p.contains(':') && !p.contains("/$I");
    let all: BTreeSet<_> = before.chain(after).filter(users).collect();
    all.into_iter().collect()
}
/// Somebody does something before a call of the job. Whatever they wrote is
/// there afterwards, and so is everything else that they did not remove.
fn meddled(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        let files = victims(case);
        for n in 1..=calls(case, part) {
            for file in &files {
                jobs.extend(DEEDS.map(|d| (case, part, n, file.clone(), d)))
            }
        }
    }
    let jobs = some_of(jobs, every);
    let did = AtomicU64::new(0);
    all_of(jobs, |(case, part, n, file, what)| {
        let set = set(case, part);
        let (at, done) = (set.room.at(&file), Arc::new(Mutex::new((None, None))));
        let there = done.clone();
        let hook: Hook = Box::new(move |k, _, _| {
            if k == n {
                *there.lock().unwrap() = deed(&at, what, "somebody else's")
            }
        });
        let world = go(
            case,
            part,
            &set,
            Rules {
                hook: Some(hook),
                ..(case.rules)(&set.room)
            },
        );
        let (new, old) = done.lock().unwrap().clone();
        did.fetch_add(u64::from(new.is_some() || old.is_some()), Relaxed);
        let agreed = world
            .as_ref()
            .map(|w| w.agreed.lock().unwrap().clone())
            .unwrap_or_default();
        let mut gone: Vec<&str> = case
            .gone
            .iter()
            .copied()
            .chain(agreed.iter().map(String::as_str))
            .collect();
        gone.extend(old.as_deref());
        // A stream goes with the file that somebody replaced or deleted.
        gone.extend(
            case.files
                .iter()
                .filter(|f| old.is_some() && f.0.contains(':'))
                .map(|f| f.1),
        );
        let mut all = set.before.clone();
        all.extend(new.clone());
        let r = nothing_lost(&gone, &set.room, &all).and_then(|()| {
            drop(world);
            let world =
                World::new(&set.room, (case.rules)(&set.room)).map_err(|f| format!("{f:?}"))?;
            world.repair(case.answer).map_err(|t| format!("{t:?}"))?;
            nothing_lost(&gone, &set.room, &all)?;
            clean(&set.room)
        });
        if let Err(why) = r {
            panic!(
                "{} ({part:?}), before call {n} {what:?} {file}, left {new:?} took {old:?}: {why}",
                case.name
            )
        }
    });
    did.into_inner()
}
#[test]
fn t15_somebody_changes_some_files() {
    println!("{} deeds", meddled(211));
}
#[test]
#[ignore = "takes minutes"]
fn t15_somebody_changes_every_file() {
    println!("{} deeds", meddled(3));
}

// --- Cancel --------------------------------------------------------------

/// Says stop when so many calls have been made.
pub struct Until(pub Arc<Lab>, pub u64);
impl Watch for Until {
    fn stop(&self) -> bool {
        self.0.count() >= self.1
    }
}
/// The user ends the job at a call. What it had begun is finished or taken
/// back, and what it had done can be undone.
fn cancelled(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        if part == Kind::Copy {
            jobs.extend((1..=calls(case, part)).map(|n| (case, n)))
        }
    }
    let jobs = some_of(jobs, every);
    let count = AtomicU64::new(0);
    all_of(jobs, |(case, n)| {
        let set = set(case, Kind::Copy);
        let world = World::new(&set.room, (case.rules)(&set.room)).unwrap();
        let fail = |why: String| -> ! { panic!("{}, cancelled at call {n}: {why}", case.name) };
        let mut draft = world.engine.plan(1, &(case.ask)(&set.room));
        let answers: Vec<_> = draft
            .questions
            .iter()
            .map(|q| (q.id, (case.answer)(q)))
            .collect();
        draft.answer(&*world.lab, &answers);
        let (id, _) = world.engine.begin(draft).unwrap();
        let ends = match world.engine.run(id, &Until(world.lab.clone(), n), false) {
            Outcome::Settled(ends) => ends,
            other => fail(format!("{other:?}")),
        };
        nothing_lost(case.gone, &set.room, &set.before)
            .and_then(|()| clean(&set.room))
            .unwrap_or_else(|e| fail(e));
        let done = ends.iter().filter(|e| e.end == End::Done).count();
        let now = shown(&seen(&set.room));
        if done == 0 && now != shown(&set.first) {
            fail(format!("nothing was done, and there is {now:#?}"))
        }
        if ends.iter().any(|e| matches!(e.end, End::Failed(_))) {
            fail(format!("{ends:#?}"))
        }
        // What was done goes back, and all is as it was.
        if done > 0 && case.undo {
            match world.turn(id, Kind::Undo) {
                Ok(r) if r.all_done() => {}
                other => fail(format!("{other:#?}")),
            }
            let now = shown(&seen(&set.room));
            if now != shown(&set.first) {
                fail(format!("taken back, and there is {now:#?}, {ends:#?}"))
            }
        }
        count.fetch_add(1, Relaxed);
    });
    count.into_inner()
}
#[test]
fn cancelled_at_some_calls() {
    println!("{} times cancelled", cancelled(5));
}
#[test]
#[ignore = "takes minutes"]
fn cancelled_at_every_call() {
    println!("{} times cancelled", cancelled(1));
}
/// A draft of the case's job with the case's answers, on record.
pub fn begun(world: &World, case: &Case, room: &Room) -> Result<JobId, Trouble> {
    let mut draft = world.engine.plan(1, &(case.ask)(room));
    let answers: Vec<_> = draft
        .questions
        .iter()
        .map(|q| (q.id, (case.answer)(q)))
        .collect();
    draft.answer(&*world.lab, &answers);
    world.engine.begin(draft).map(|b| b.0)
}
/// Says that the program has to end when so many calls have been made.
struct Leaves(Arc<Lab>, u64);
impl Watch for Leaves {
    fn leave(&self) -> bool {
        self.0.count() >= self.1
    }
}
/// Setup wants the program to go, at any call. The job stops soon after, and
/// the next worker brings it to its end as if nothing had been.
fn asked_to_leave(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, _) in parts().into_iter().filter(|p| p.1 == Kind::Copy) {
        jobs.extend((1..=calls(case, Kind::Copy)).map(|n| (case, n)))
    }
    check_all(some_of(jobs, every), |(case, n)| {
        let set = set(case, Kind::Copy);
        let world = World::new(&set.room, (case.rules)(&set.room)).unwrap();
        let id = begun(&world, case, &set.room).unwrap();
        let outcome = world.engine.run(id, &Leaves(world.lab.clone(), n), false);
        let left = match outcome {
            Outcome::Settled(_) => 0,
            Outcome::Halted(Trouble::Left) => 1,
            other => return Err(format!("{}, left at {n}: {other:?}", case.name)),
        };
        drop(world);
        in_one_of_two_places(case, &set)
            .and_then(|()| repaired(case.gone, case, &set))
            .and_then(|()| came_to_its_end(case, &set, Kind::Copy))
            .map_err(|why| format!("{}, left at {n}: {why}", case.name))?;
        Ok(left)
    })
}
#[test]
fn asked_to_leave_at_some_calls() {
    let count = asked_to_leave(7);
    println!("{count} times left");
    assert!(count > 0);
}
#[test]
#[ignore = "takes minutes"]
fn asked_to_leave_at_every_call() {
    println!("{} times left", asked_to_leave(1));
}
/// T3: the user ends the job, and then its process ends as well, at every
/// call that comes after.
fn stopped_after_cancel(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        if part == Kind::Copy {
            let all = calls(case, part);
            for n in 1..=all {
                // Later than the last call of the job there is nothing.
                jobs.extend(
                    (n + 1..=all)
                        .flat_map(|s| [Stop::Middle(s), Stop::After(s)])
                        .map(|s| (case, n, s)),
                )
            }
        }
    }
    let count = AtomicU64::new(0);
    all_of(some_of(jobs, every), |(case, n, stop)| {
        let set = set(case, Kind::Copy);
        let rules = Rules {
            stop: Some(stop),
            ..(case.rules)(&set.room)
        };
        let Ok(world) = World::new(&set.room, rules) else {
            return;
        };
        if let Ok(id) = begun(&world, case, &set.room) {
            world.engine.run(id, &Until(world.lab.clone(), n), false);
        }
        let stopped = world.lab.stopped();
        drop(world);
        let r = nothing_lost_yet(case.gone, &set.room, &set.before)
            .map_err(|e| format!("at the stop: {e}"));
        if let Err(why) = r.and_then(|()| repaired(case.gone, case, &set)) {
            panic!("{}, cancelled at call {n}, {stop:?}: {why}", case.name)
        }
        count.fetch_add(u64::from(stopped), Relaxed);
    });
    count.into_inner()
}
#[test]
fn stopped_after_cancel_at_some_calls() {
    println!("{} times cancelled and stopped", stopped_after_cancel(499));
}
#[test]
#[ignore = "takes minutes"]
fn stopped_after_cancel_at_many_calls() {
    println!("{} times cancelled and stopped", stopped_after_cancel(23));
}

// --- T18 -----------------------------------------------------------------

/// The journal's drive is full, read-only or gone from some call on. The job
/// stops where it is, and goes on when the drive is back.
fn no_journal(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        jobs.extend(
            (1..=calls(case, part)).flat_map(|n| [112, 19, 1167].map(|c| (case, part, n, c))),
        )
    }
    let jobs = some_of(jobs, every);
    let count = AtomicU64::new(0);
    all_of(jobs, |(case, part, n, code)| {
        let set = set(case, part);
        let calls = [
            Call::Write,
            Call::Flush,
            Call::Reserve,
            Call::Swap,
            Call::Rename,
        ];
        let always = calls.map(|c| (c, r"\home".to_owned(), code)).to_vec();
        let world = go(
            case,
            part,
            &set,
            Rules {
                always,
                from: n,
                ..(case.rules)(&set.room)
            },
        );
        // Nothing is changed any more once the journal cannot be written.
        let log = world.as_ref().map(|w| w.lab.log()).unwrap_or_default();
        let broken = log.iter().position(|l| {
            !l.ok
                && l.at.to_string_lossy().contains("home")
                && matches!(l.call, Call::Write | Call::Flush)
        });
        let after = broken.map_or(&[][..], |b| &log[b..]);
        let names = after.iter().find(|l| {
            matches!(l.call, Call::Rename | Call::Shell | Call::MakeFolder)
                || (l.call == Call::Remove && !l.at.to_string_lossy().contains(".tmp"))
        });
        let r = match names {
            Some(l) => Err(format!("it went on without its journal: {l:?}")),
            None => nothing_lost(case.gone, &set.room, &set.before),
        };
        drop(world);
        let r = r
            .and_then(|()| repaired(case.gone, case, &set))
            .and_then(|()| came_to_its_end(case, &set, part));
        if let Err(why) = r {
            panic!(
                "{} ({part:?}), no journal ({code}) from call {n}: {why}",
                case.name
            )
        }
        count.fetch_add(1, Relaxed);
    });
    count.into_inner()
}
#[test]
fn t18_the_journal_fails_at_some_calls() {
    println!("{} times without a journal", no_journal(29));
}
#[test]
#[ignore = "takes minutes"]
fn t18_the_journal_fails_at_every_call() {
    println!("{} times without a journal", no_journal(1));
}
