//! A drive that the user puts into the list of those that Sable leaves alone,
//! while a job is at work on it or waits in the journal.
use super::{stops::*, world::*};
use crate::{job::*, lab::*, run::*};
use std::{path::PathBuf, sync::atomic::Ordering::*};

/// What comes next, while the drive is still in the list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Then {
    /// It goes off the list again.
    Off,
    /// The process ends, and the next one finds the drive there from the first.
    Ends,
    /// The user ends the job.
    Cancel,
}
/// The drive comes into the list before this call.
#[derive(Clone, Debug)]
struct Listed {
    n: u64,
    /// As in `Rules::list`.
    drive: Option<PathBuf>,
    may_read: bool,
    then: Then,
}
/// Such a drive is as good as away: the job waits for it, says nothing that is
/// not so, and goes on when it is off the list again.
fn listed(case: &Case, part: Kind, how: &Listed) -> Result<(), String> {
    let set = set(case, part);
    // The path is of another room than this one.
    let own = |d: &PathBuf| set.room.path().join(d.file_name().unwrap());
    let drive = how.drive.as_ref().map(own);
    let open = |n| {
        let rules = Rules {
            list: Some((n, drive.clone())),
            may_read: how.may_read,
            ..(case.rules)(&set.room)
        };
        World::over(Lab::new(set.room.path(), rules)).map_err(|f| format!("no journal: {f:?}"))
    };
    let mut world = open(how.n)?;
    go_on(case, part, &set, &world);
    // It came while the job was planned, and the user has heard of that.
    let not_all = world.not_all.load(SeqCst);
    if how.then == Then::Ends {
        drop(world);
        world = open(1)?;
    }
    let waits = world.engine.open_jobs();
    for job in world
        .engine
        .jobs()
        .iter()
        .filter(|j| !waits.contains(&j.id))
    {
        let gone = |e: &Ended| {
            matches!(&e.end, End::Failed(_)) || e.notes.iter().any(|n| matches!(n, Note::Stays(_)))
        };
        if job.settled.iter().flatten().any(gone) {
            return Err(format!("it was settled as {:?}", job.settled));
        }
    }
    for id in &waits {
        if how.then == Then::Cancel {
            world.engine.cancel(*id).unwrap()
        }
        match world.engine.run(*id, &Unwatched, true) {
            Outcome::Halted(why) if why != Trouble::Never => {
                return Err(format!("it waits for something else: {why:?}"))
            }
            _ => {}
        }
    }
    world.lab.off_the_list();
    for id in world.engine.open_jobs() {
        if let Outcome::Halted(why) = world.engine.run(id, &Unwatched, true) {
            return Err(format!("it still waits: {why:?}"));
        }
    }
    if how.then == Then::Cancel {
        let agreed = world.agreed.lock().unwrap();
        let gone = case.gone.iter().copied();
        let gone: Vec<&str> = gone.chain(agreed.iter().map(String::as_str)).collect();
        nothing_lost(&gone, &set.room, &set.before)?;
        return what_is_left_is_told(&world, &set);
    }
    drop(world);
    repaired(case.gone, case, &set)?;
    if not_all {
        return Ok(());
    }
    came_to_its_end(case, &set, part)
}
/// A job that was closed without its drive has said what it has left there. An
/// empty folder of ours is nothing to tell of.
fn what_is_left_is_told(world: &World, set: &Set) -> Result<(), String> {
    let jobs = world.engine.jobs();
    let ends: Vec<_> = jobs
        .iter()
        .flat_map(|j| j.settled.iter().flatten())
        .collect();
    let all = tree(set.room.path());
    let ours = all.iter().filter(|(k, _)| k.contains(".sable-"));
    for (path, _) in ours.filter(|(k, _)| !k.ends_with('/')) {
        let is = |name: &crate::names::Name| path.contains(&*name.os().to_string_lossy());
        let told = |e: &&Ended| {
            matches!(&e.end, End::Failed(Trouble::Half(name)) if is(name))
                || e.notes
                    .iter()
                    .any(|note| matches!(note, Note::Left(name) | Note::OldAside(name) if is(name)))
        };
        let Some(end) = ends.iter().find(|e| told(e)) else {
            return Err(format!("{path} is there, and nobody hears of it: {ends:?}"));
        };
        // Nothing has touched what it was to be a copy of.
        if let (End::Failed(Trouble::Half(_)), true) = (&end.end, how_many(&all, path) > 1) {
            return Err(format!("{path} is not all there is: {end:?}"));
        }
    }
    Ok(())
}
/// In how many places its content is.
fn how_many(all: &std::collections::BTreeMap<String, String>, path: &str) -> usize {
    all.values().filter(|c| **c == all[path]).count()
}
fn at_calls(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        let volumes = (case.rules)(&Room::new("asks")).volumes;
        let drives: Vec<_> = volumes.into_iter().map(|v| Some(v.0)).collect();
        for n in 1..=calls(case, part) {
            for drive in drives.iter().cloned().chain([None]) {
                for then in [Then::Off, Then::Ends, Then::Cancel] {
                    jobs.extend([false, true].map(|may_read| {
                        let drive = drive.clone();
                        let how = Listed {
                            n,
                            drive,
                            may_read,
                            then,
                        };
                        (case, part, how)
                    }))
                }
            }
        }
    }
    check_all(some_of(jobs, every), |(case, part, how)| {
        listed(case, part, &how)
            .map(|()| 1)
            .map_err(|why| format!("{} ({part:?}), {how:?}: {why}", case.name))
    })
}
#[test]
fn a_drive_comes_into_the_list_at_some_calls() {
    println!("{} times", at_calls(41));
}
#[test]
#[ignore = "takes minutes"]
fn a_drive_comes_into_the_list_at_every_call() {
    println!("{} times", at_calls(1));
}
