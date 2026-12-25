//! A drive that the user puts into the list of those that Sable leaves alone,
//! while a job is at work on it or waits in the journal.
use super::{stops::*, world::*};
use crate::{job::*, lab::*, names::*, run::*, sys::*};
use std::{
    collections::BTreeMap,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{atomic::Ordering::*, Arc, Mutex},
};

/// One drive of a room, and what was on it when it came into the list.
#[derive(Clone)]
pub struct Drive {
    room: PathBuf,
    /// Those that stand for drives of their own.
    volumes: Vec<PathBuf>,
    /// As in `Rules::list`.
    which: Option<PathBuf>,
    was: Arc<Mutex<Option<BTreeMap<String, String>>>>,
}
impl Drive {
    /// By folders of the room.
    pub fn new(room: &Room, volumes: &[&str], which: Option<&str>) -> Self {
        Self {
            room: room.path().to_owned(),
            volumes: volumes.iter().map(|v| room.at(v)).collect(),
            which: which.map(|w| room.at(w)),
            was: Arc::default(),
        }
    }
    /// Every name on it, with what is in it, and its size, dates and marks.
    /// There is no change that this does not show.
    pub fn now(&self) -> BTreeMap<String, String> {
        let all = tree(&self.room).into_iter();
        all.filter(|(k, _)| self.has(&self.room.join(k)))
            .map(|(k, content)| {
                let path = verbatim(&self.room.join(k.trim_end_matches('/'))).unwrap();
                let look = fs::symlink_metadata(path).map(|m| {
                    let dates = (m.creation_time(), m.last_write_time());
                    (m.len(), dates, m.file_attributes())
                });
                (k, format!("{content:?} {look:?}"))
            })
            .collect()
    }
    /// Whether something is on it, whichever way its path is written. Sable's
    /// own folder never is.
    fn has(&self, path: &Path) -> bool {
        let mut parts = path.components();
        let room = self.room.file_name();
        if !parts.any(|p| Some(p.as_os_str()) == room) {
            return false;
        }
        let path = self.room.join(parts.as_path());
        let on = self.volumes.iter().find(|v| path.starts_with(v));
        !path.starts_with(self.room.join("home")) && on == self.which.as_ref()
    }
    /// It comes into the list before the call with this number.
    fn hook(&self, at: u64) -> Hook {
        let drive = self.clone();
        Box::new(move |n, _, _| {
            if n == at {
                let mut was = drive.was.lock().unwrap();
                was.get_or_insert_with(|| drive.now());
            }
        })
    }
    /// How often something was done there since, and that has to be never: by
    /// what the calls said, and by what is on the disk.
    fn is_left_alone(&self, world: &World, from: u64, may_read: bool) -> Result<(), String> {
        let did = |l: &Line| {
            let on = |at: &PathBuf| self.has(at);
            let read = matches!(
                l.call,
                Call::Look
                    | Call::Read
                    | Call::List
                    | Call::Streams
                    | Call::LinkData
                    | Call::ById
                    | Call::Space
                    | Call::Bin
            );
            // To open is to read or to change, and the disk says which. So it
            // does for an order to Windows' engine, which answers for itself.
            let unsaid = matches!(l.call, Call::Folder | Call::Open);
            let there = match (l.call, may_read) {
                (Call::Shell, _) => false,
                (Call::Copy, true) => l.to.as_ref().is_some_and(on),
                (_, true) if read || unsaid => false,
                _ => on(&l.at) || l.to.as_ref().is_some_and(on),
            };
            l.n >= from && l.ok && there
        };
        let log = world.lab.log();
        let did: Vec<_> = log.iter().filter(|l| did(l)).collect();
        if let Some(first) = did.first() {
            return Err(format!("{} calls went there, first {first:?}", did.len()));
        }
        let Some(was) = self.was.lock().unwrap().clone() else {
            return Ok(());
        };
        let now = self.now();
        let changed = |k: &&String| was.get(*k) != now.get(*k);
        let mut all: Vec<_> = was.keys().chain(now.keys()).filter(changed).collect();
        all.sort();
        all.dedup();
        let Some(first) = all.first() else {
            return Ok(());
        };
        Err(format!(
            "{} changes there, first {first}: {:?}, and it was {:?}",
            all.len(),
            now.get(*first),
            was.get(*first)
        ))
    }
}
/// What was written there and may not be removed is in the journal by its name,
/// whole or not.
fn halves_are_on_record(world: &World, set: &Set) -> Result<(), String> {
    let all = tree(set.room.path());
    for job in world.engine.jobs() {
        for (n, state) in job.state.iter().enumerate() {
            let name = temporary(job.id, n).to_string();
            let known = state.stray || state.safe.is_some();
            if !known && all.keys().any(|k| k.ends_with(&name)) {
                return Err(format!("{name} is there, and on no record: {state:?}"));
            }
        }
    }
    Ok(())
}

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
/// Such a drive is as good as away: from that call on nothing happens there.
/// The job waits for it, says nothing that is not so, and goes on when it is
/// off the list again.
fn listed(case: &Case, part: Kind, how: &Listed) -> Result<(), String> {
    let set = set(case, part);
    // The path is of another room than this one.
    let own = |d: &PathBuf| set.room.path().join(d.file_name().unwrap());
    let volumes = (case.rules)(&set.room).volumes.into_iter();
    let drive = Drive {
        room: set.room.path().to_owned(),
        volumes: volumes.map(|v| v.0).collect(),
        which: how.drive.as_ref().map(own),
        was: Arc::default(),
    };
    let open = |n| {
        let rules = Rules {
            list: Some((n, drive.which.clone())),
            may_read: how.may_read,
            hook: Some(drive.hook(n)),
            ..(case.rules)(&set.room)
        };
        World::over(Lab::new(set.room.path(), rules)).map_err(|f| format!("no journal: {f:?}"))
    };
    let mut world = open(how.n)?;
    let mut from = how.n;
    go_on(case, part, &set, &world);
    drive.is_left_alone(&world, from, how.may_read)?;
    halves_are_on_record(&world, &set)?;
    // It came while the job was planned, and the user has heard of that.
    let not_all = world.not_all.load(SeqCst);
    if how.then == Then::Ends {
        drop(world);
        world = open(1)?;
        from = 1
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
    drive
        .is_left_alone(&world, from, how.may_read)
        .map_err(|why| format!("while it waits: {why}"))?;
    halves_are_on_record(&world, &set)?;
    world.lab.off_the_list();
    let waits = |why| format!("it still waits: {why:?}");
    if how.then == Then::Cancel {
        // A file under a name of ours is not left there: when another one has
        // its name by now, the user is asked, also after the end.
        world.repair(|q| q.answers[0]).map_err(waits)?;
        let agreed = world.agreed.lock().unwrap();
        let gone = case.gone.iter().copied();
        let gone: Vec<&str> = gone.chain(agreed.iter().map(String::as_str)).collect();
        nothing_lost(&gone, &set.room, &set.before)?;
        return what_is_left_is_told(&world, &set);
    }
    for id in world.engine.open_jobs() {
        if let Outcome::Halted(why) = world.engine.run(id, &Unwatched, true) {
            return Err(waits(why));
        }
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
