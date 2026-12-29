//! The disks as they are at their worst: the power goes and takes with it what
//! was not flushed, a drive is pulled out and put back, and a copy is not the
//! same as what it was made from.
use super::{stops::*, world::*};
use crate::{job::*, lab::*, run::*, sys::*};
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering::*},
        Arc,
    },
};

/// One cut: which job of a case, where, and what the disks still had in their
/// memory.
#[derive(Clone, Copy)]
pub struct Cut {
    pub case: &'static Case,
    pub part: Kind,
    pub stop: Stop,
    pub seed: u64,
    pub deaf: bool,
}
impl std::fmt::Debug for Cut {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (case, deaf) = (self.case.name, if self.deaf { ", deaf" } else { "" });
        let (part, stop, seed) = (self.part, self.stop, self.seed);
        write!(f, "{case} ({part:?}), {stop:?}, seed {seed}{deaf}")
    }
}
/// The case's drives with a memory each, and the journal on one of its own.
/// Then nobody can say that its flush was theirs.
pub fn forgetful(case: &Case, room: &Room, seed: u64) -> Rules {
    let mut rules = (case.rules)(room);
    rules.volumes.push((room.at("home"), drive(9, Fs::Ntfs)));
    rules.power = Some(seed);
    // Every other one, or as it is asked for: 1 for all of them, 0 for none.
    let asked = std::env::var("SABLE_FILES_HARSH").ok();
    rules.harsh = asked.map_or(seed % 2 == 1, |a| a == "1");
    rules
}
/// The job of a case until the power goes, or until it is done.
fn until_the_power_goes(cut: &Cut, set: &Set, without: Option<Step>) {
    until_it_stops(cut, set, without).lose()
}
/// The same when only the process ends, and the disks still know everything.
fn until_it_stops(cut: &Cut, set: &Set, without: Option<Step>) -> Arc<Lab> {
    let lab = Lab::new(
        set.room.path(),
        Rules {
            stop: Some(cut.stop),
            deaf: cut.deaf,
            without,
            ..forgetful(cut.case, &set.room, cut.seed)
        },
    );
    if let Ok(world) = World::over(lab.clone()) {
        go_on(cut.case, cut.part, set, &world)
    }
    lab
}
/// A case whose drives may lose what nobody has flushed.
fn set_torn(case: &Case, part: Kind) -> Set {
    Set {
        torn: protects(case).then_some("b/"),
        ..set(case, part)
    }
}
/// After the repair. What was lost in a protected folder is not there, and it
/// is said: then the rest cannot come to its end as if nothing had been.
fn well_again(case: &Case, part: Kind, set: &Set) -> Result<(), String> {
    repaired(case.gone, case, set)?;
    if set.torn.is_some() {
        return Ok(());
    }
    came_to_its_end(case, set, part)
}
/// Everything that is asked after a power cut.
pub fn survives(cut: &Cut, without: Option<Step>) -> Result<(), String> {
    let (case, set) = (cut.case, set_torn(cut.case, cut.part));
    until_the_power_goes(cut, &set, without);
    in_one_of_two_places(case, &set).map_err(|e| format!("at the cut: {e}"))?;
    if cut.deaf {
        // What such a drive promises nobody about: that a name which was
        // removed stays away. Every content is there all the same.
        let world = World::new(&set.room, (case.rules)(&set.room))
            .map_err(|f| format!("no journal: {f:?}"))?;
        let r = world.repair(case.answer);
        drop(world);
        return r
            .map_err(|t| format!("repair: {t:?}"))
            .and_then(|_| nothing_lost(case.gone, &set.room, &set.before));
    }
    well_again(case, cut.part, &set)
}
/// Every cut of every case, with this seed for the first and one more for each
/// that follows.
pub fn cuts(seed: u64) -> Vec<Cut> {
    let mut out: Vec<Cut> = vec![];
    for (case, part) in parts() {
        let stick = (case.rules)(&Room::new("asks"))
            .volumes
            .iter()
            .any(|v| v.1.local && !v.1.lasting_ids());
        let kinds: &[bool] = if stick { &[false, true] } else { &[false] };
        for n in 1..=calls(case, part) {
            for deaf in kinds {
                out.push(Cut {
                    case,
                    part,
                    stop: Stop::After(n),
                    seed: seed + out.len() as u64,
                    deaf: *deaf,
                })
            }
        }
    }
    out
}
fn power(seeds: u64, every: usize) -> u64 {
    let first = seed();
    let all = (0..seeds).flat_map(|s| some_of(cuts(first + s * 1_000_003), every));
    check_all(all.collect(), |cut| {
        survives(&cut, None)
            .map(|()| 1)
            .map_err(|why| format!("{cut:?}: {why}"))
    })
}
/// Another one each time, or the one that is to be seen again.
fn seed() -> u64 {
    std::env::var("SABLE_FILES_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| Dice::fresh().below(1 << 40))
}
/// T9 as far as it can be had without a virtual machine: whatever was not
/// flushed is lost, in any order and page by page.
#[test]
fn a_power_cut_at_some_calls() {
    println!("{} power cuts", power(1, 7));
}
#[test]
#[ignore = "takes minutes"]
fn a_power_cut_at_every_call() {
    println!("{} power cuts", power(12, 1));
}
/// The power goes, or only the process ends, and in the repair of that the
/// power goes. What the first one had not flushed may be lost only then, when
/// the second one has seen it.
fn twice(some: usize, every: u64) -> (u64, u64) {
    let begin = AtomicUsize::new(std::process::id() as usize);
    let first = AtomicU64::new(0);
    let all = some_of(cuts(seed()), some);
    let count = check_all(all.into_iter().filter(|c| !c.deaf).collect(), |cut| {
        first.fetch_add(1, Relaxed);
        let mut n = begin.fetch_add(1, Relaxed) as u64 % every + 1;
        for done in 1.. {
            let set = set_torn(cut.case, cut.part);
            let before = until_it_stops(&cut, &set, None);
            let killed = (n + cut.seed).is_multiple_of(2);
            if !killed {
                before.lose()
            }
            let lab = Lab::new(
                set.room.path(),
                Rules {
                    stop: Some(Stop::After(n)),
                    memory: before.disk.clone().filter(|_| killed),
                    ..forgetful(cut.case, &set.room, cut.seed + n)
                },
            );
            drop(before);
            if let Ok(world) = World::over(lab.clone()) {
                let _ = world.repair(cut.case.answer);
            }
            lab.lose();
            in_one_of_two_places(cut.case, &set)
                .map_err(|e| format!("at the second cut: {e}"))
                .and_then(|()| well_again(cut.case, cut.part, &set))
                .map_err(|why| format!("{cut:?}, killed {killed}, then after {n}: {why}"))?;
            if !lab.stopped() {
                return Ok(done);
            }
            n += every
        }
        unreachable!()
    });
    (first.into_inner(), count)
}
fn stopped_copy() -> (&'static Case, Set) {
    let copy = CASES.iter().find(|c| c.name == "copy both").unwrap();
    let set = set(copy, Kind::Copy);
    let first = go(
        copy,
        Kind::Copy,
        &set,
        Rules {
            stop: Some(Stop::Middle(60)),
            ..(copy.rules)(&set.room)
        },
    )
    .unwrap();
    assert!(first.lab.stopped());
    (copy, set)
}

#[test]
fn a_second_interruption_while_recreating_a_staged_folder() {
    // A folder got an ID before the first stop. Its replacement does not
    // yet have one on record at the second stop.
    let mut unstamped = false;
    for second in 47..=56 {
        let (copy, set) = stopped_copy();
        let repair = World::new(
            &set.room,
            Rules {
                stop: Some(Stop::Middle(second)),
                ..(copy.rules)(&set.room)
            },
        )
        .unwrap();
        let _ = repair.repair(copy.answer);
        assert!(repair.lab.stopped());
        drop(repair);
        // A new check can shift the stop by a call. Make sure at least
        // one run really stops between creation and the new Safe record.
        let interrupted = World::new(&set.room, (copy.rules)(&set.room)).unwrap();
        let job = interrupted.engine.jobs().pop().unwrap();
        let temp = set.room.at("b/dir").join(temporary(job.id, 1).os());
        unstamped |= job.state[1].safe.is_none() && temp.is_dir();
        drop(interrupted);
        repaired(copy.gone, copy, &set).unwrap();
        came_to_its_end(copy, &set, Kind::Copy).unwrap();
    }
    assert!(unstamped);
}

#[test]
fn a_strangers_empty_directory_under_the_staged_name_survives_repair() {
    use crate::guard::Will;
    let (copy, set) = stopped_copy();
    let world = World::new(&set.room, (copy.rules)(&set.room)).unwrap();
    let job = world.engine.jobs().pop().unwrap();
    let parent = set.room.at("b/dir");
    let name = temporary(job.id, 1);
    let path = parent.join(name.os());
    let identity = || {
        let dir = world.lab.folder(&parent, Will::Read).unwrap();
        world.lab.open(&dir, &name, How::Look).unwrap().stamp().id
    };
    let original = job.state[1].safe.unwrap().id;
    assert_ne!(original, 0);
    assert_eq!(identity(), original);
    // Keep the old directory alive so Windows cannot reuse its ID.
    std::fs::rename(&path, set.room.at("old")).unwrap();
    std::fs::create_dir(&path).unwrap();
    let foreign = identity();
    assert_ne!(foreign, original);
    world.repair(copy.answer).unwrap();
    assert_eq!(identity(), foreign);
    assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
}

fn cross_drive_repair(
    part: Kind,
    first: u64,
    seed: u64,
    second: u64,
    repair_seed: u64,
    killed: bool,
) {
    let case = CASES.iter().find(|c| c.name == "to another drive").unwrap();
    let cut = Cut {
        case,
        part,
        stop: Stop::After(first),
        seed,
        deaf: false,
    };
    let set = set_torn(case, cut.part);
    let before = until_it_stops(&cut, &set, None);
    assert!(before.stopped());
    if !killed {
        before.lose()
    }
    let lab = Lab::new(
        set.room.path(),
        Rules {
            stop: Some(Stop::After(second)),
            memory: before.disk.clone().filter(|_| killed),
            ..forgetful(case, &set.room, repair_seed)
        },
    );
    drop(before);
    if let Ok(world) = World::over(lab.clone()) {
        let _ = world.repair(case.answer);
    }
    assert!(lab.stopped());
    lab.lose();
    in_one_of_two_places(case, &set).unwrap();
    well_again(case, cut.part, &set).unwrap();
}

#[test]
fn a_power_cut_while_repairing_a_cross_drive_undo() {
    cross_drive_repair(Kind::Undo, 51, 804_247_683_973, 49, 804_247_684_022, true);
}

#[test]
fn a_power_cut_while_replacing_a_staged_folder_during_undo() {
    // Lose the same directory entries around the write and flush of the
    // replacement folders' IDs. The first interruption left both staged.
    for second in 55..=58 {
        cross_drive_repair(
            Kind::Undo,
            51,
            710_620_205_777,
            second,
            710_620_205_832,
            true,
        );
    }
}

#[test]
fn two_power_cuts_during_a_cross_drive_copy() {
    // Keep the same pattern of lost directory entries as the second
    // interruption moves through the retry and its journal write.
    for second in 78..=83 {
        cross_drive_repair(
            Kind::Copy,
            93,
            787_162_696_871,
            second,
            787_162_696_949,
            false,
        );
    }
}

#[test]
fn a_power_cut_in_some_repairs() {
    let (first, count) = twice(41, 50);
    println!("{first} power cuts, {count} in their repair");
}
#[test]
#[ignore = "takes minutes"]
fn a_power_cut_in_the_repair_of_every_one() {
    let (first, count) = twice(1, 23);
    println!("{first} power cuts, {count} in their repair");
}

/// A drive is pulled out before some call. The job waits for it, says nothing
/// that is not so, and goes on when it is back.
fn pulled(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        let drives: BTreeSet<u8> = (case.rules)(&Room::new("asks"))
            .volumes
            .iter()
            .map(|v| v.1.id.guid as u8)
            .collect();
        for n in 1..=calls(case, part) {
            jobs.extend(drives.iter().map(|d| (case, part, n, *d)))
        }
    }
    check_all(some_of(jobs, every), |(case, part, n, d)| {
        pulled_out(case, part, n, d)
            .map(|()| 1)
            .map_err(|why| format!("{} ({part:?}), drive {d} before {n}: {why}", case.name))
    })
}
fn pulled_out(case: &Case, part: Kind, n: u64, d: u8) -> Result<(), String> {
    let set = set_torn(case, part);
    let mut rules = forgetful(case, &set.room, n);
    let volume = rules.volumes.iter().find(|v| v.1.id.guid == u128::from(d));
    rules.pull = Some((n, volume.unwrap().1.id));
    let lab = Lab::new(set.room.path(), rules);
    let world = World::over(lab.clone()).map_err(|f| format!("no journal: {f:?}"))?;
    go_on(case, part, &set, &world);
    let open = world.engine.open_jobs();
    for job in world.engine.jobs().iter().filter(|j| !open.contains(&j.id)) {
        // One that was settled came to its end before, or never needed it.
        let gone = |e: &Ended| {
            matches!(&e.end, End::Failed(_)) || e.notes.iter().any(|n| matches!(n, Note::Stays(_)))
        };
        if job.settled.iter().flatten().any(gone) {
            return Err(format!("it was settled as {:?}", job.settled));
        }
    }
    lab.put_back();
    // The same process goes on with it.
    for id in open {
        if let Outcome::Halted(why) = world.engine.run(id, &Unwatched, true) {
            return Err(format!("it still waits: {why:?}"));
        }
    }
    // It went while the job was planned, and the user has heard of that.
    if world.not_all.load(SeqCst) {
        drop(world);
        return repaired(case.gone, case, &set);
    }
    drop(world);
    well_again(case, part, &set)
}
#[test]
fn a_drive_pulled_out_at_some_calls() {
    println!("{} times pulled out", pulled(17));
}
#[test]
#[ignore = "takes minutes"]
fn a_drive_pulled_out_at_every_call() {
    println!("{} times pulled out", pulled(1));
}

/// Something that is written is not what was read: one wrong byte in a file
/// or a stream, without a word from the disk. A source never goes for that.
pub fn spoiled(
    (case, part, n, seed): (&Case, Kind, u64, u64),
    without: Option<Step>,
) -> Result<u64, String> {
    let set = set(case, part);
    let rules = Rules {
        spoil: Some((n, seed)),
        without,
        ..(case.rules)(&set.room)
    };
    drop(go(case, part, &set, rules));
    // The wrong one may be there as well. A copy is not proven, only told.
    let now = contents(&tree(set.room.path()));
    let lost = set
        .before
        .iter()
        .find(|c| !now.contains(*c) && !case.gone.contains(&c.as_str()));
    match lost {
        Some(lost) => Err(format!(
            "{} ({part:?}), call {n} spoiled with {seed}: {lost:?} is lost, there is {now:?}",
            case.name
        )),
        None => Ok(1),
    }
}
fn not_the_same(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        jobs.extend((1..=calls(case, part)).flat_map(|n| [1, 2].map(|s| (case, part, n, s))))
    }
    check_all(some_of(jobs, every), |job| spoiled(job, None))
}
#[test]
fn some_copies_that_are_none() {
    println!("{} wrong bytes", not_the_same(7));
}
#[test]
#[ignore = "takes minutes"]
fn every_copy_that_is_none() {
    println!("{} wrong bytes", not_the_same(1));
}
