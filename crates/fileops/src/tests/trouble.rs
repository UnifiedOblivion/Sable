//! What gets in the way of a job, and of the repair of one that was cut:
//! somebody holds a file for as long as it runs, the user says stop, a call
//! fails, or a file is removed that was there twice.
use super::{changes::*, stops::*, world::*};
use crate::{job::*, lab::*, plan::Ask, run::*};
use std::{
    fs,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering::*},
        Arc, Mutex,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Bother {
    /// Somebody opens a file and lets others do this much with it.
    Hold(u32),
    /// The same with every file that has a name of ours just then.
    HoldOurs,
    Cancel,
    Fail(u32),
    /// Somebody removes a file whose content is under another name as well.
    Remove,
    /// Somebody writes something else into a file.
    Write(Deed),
}
const KINDS: [Bother; 9] = [
    Bother::Write(Deed::Edit),
    Bother::Write(Deed::Save),
    // Nobody else gets at it, or only to read it.
    Bother::Hold(0),
    Bother::Hold(1),
    Bother::HoldOurs,
    Bother::Cancel,
    Bother::Fail(32),
    Bother::Fail(5),
    Bother::Remove,
];

/// Files below here that have a name of ours.
fn ours(at: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(at).into_iter().flatten().flatten() {
        if e.file_name() == "home" {
            continue;
        }
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            ours(&e.path(), out)
        } else if e.file_name().to_string_lossy().starts_with(".sable-") {
            out.push(e.path())
        }
    }
}
/// Copies that the journal calls whole, before they have their names.
fn whole(room: &Room, case: &Case) -> Vec<String> {
    let Ok(world) = World::new(room, (case.rules)(room)) else {
        return vec![];
    };
    let mut out = vec![];
    for job in world.engine.jobs() {
        for (n, item) in job.plan.items.iter().enumerate() {
            if let (Some(_), Some(to)) = (job.state[n].safe, &item.to) {
                let folder = &job.plan.folders[to.folder as usize].shown;
                out.extend(fs::read_to_string(folder.join(temporary(job.id, n).os())))
            }
        }
    }
    out
}
/// Somebody removes this one, if its content is elsewhere as well: under
/// another name of the user's, or in a copy that is on record.
fn remove_double(room: &Room, file: &str, all: &[String], whole: &[String]) {
    // A link only shows what is elsewhere.
    let read = |f: &str| {
        let file = fs::symlink_metadata(room.at(f)).is_ok_and(|m| m.is_file());
        file.then(|| fs::read_to_string(room.at(f)).ok()).flatten()
    };
    let Some(content) = read(file) else { return };
    // The same name in other letters is the same file.
    let other = |o: &&String| o.to_lowercase() != file.to_lowercase();
    let mut others = all.iter().filter(other);
    if whole.contains(&content) || others.any(|o| read(o).as_ref() == Some(&content)) {
        let _ = fs::remove_file(room.at(file));
    }
}

/// One trouble at one call.
#[derive(Clone, Debug)]
struct Plan {
    part: Kind,
    /// The job was cut here before, and this is about its repair.
    cut: Option<Stop>,
    /// Before the repair, everything that was there twice was removed once.
    alone: bool,
    n: u64,
    what: Bother,
    file: String,
}
/// Whether the job came as far as that call.
fn bothered(case: &Case, plan: &Plan, expected: Option<crate::sys::Call>) -> Result<bool, String> {
    let mut set = set(case, plan.part);
    let all = victims(case);
    if plan.cut.is_some() {
        let stop = Rules {
            stop: plan.cut,
            ..(case.rules)(&set.room)
        };
        go(case, plan.part, &set, stop);
    }
    if plan.alone {
        let whole = whole(&set.room, case);
        all.iter()
            .for_each(|f| remove_double(&set.room, f, &all, &whole))
    }
    let held = Arc::new(Mutex::new(vec![]));
    // What somebody wrote, and what they wrote over.
    let wrote = Arc::new(Mutex::new((None, None)));
    let mut rules = (case.rules)(&set.room);
    match plan.what {
        Bother::Cancel => {}
        Bother::Fail(code) => rules.fail = Some((plan.n, code)),
        what => {
            let (held, wrote, plan) = (held.clone(), wrote.clone(), plan.clone());
            let room = Room::of_another(set.room.path());
            rules.hook = Some(Box::new(move |n, _, _| {
                if n != plan.n {
                    return;
                }
                let hold = |at: PathBuf, share| {
                    let file = fs::OpenOptions::new().read(true).share_mode(share).open(at);
                    held.lock().unwrap().extend(file)
                };
                match what {
                    Bother::Hold(share) => hold(room.at(&plan.file), share),
                    Bother::HoldOurs => {
                        let mut found = vec![];
                        ours(room.path(), &mut found);
                        found.into_iter().for_each(|f| hold(f, 0))
                    }
                    Bother::Write(what) => {
                        *wrote.lock().unwrap() = deed(&room.at(&plan.file), what, "somebody else's")
                    }
                    _ => remove_double(&room, &plan.file, &all, &[]),
                }
            }))
        }
    }
    // A journal that could not be opened is as good as no call at all.
    let (mut agreed, mut came) = (vec![], expected.is_none());
    if let Ok(mut world) = World::new(&set.room, rules) {
        world.cancel = (plan.what == Bother::Cancel).then_some(plan.n);
        if plan.cut.is_some() {
            let _ = world.repair(case.answer);
        } else if plan.part == Kind::Copy {
            let _ = world.job(&(case.ask)(&set.room), case.answer);
        } else {
            let _ = world.turn(set.id, plan.part);
        }
        agreed = world.agreed.lock().unwrap().clone();
        if let Some(call) = expected {
            let log = world.lab.log();
            let injected = log.iter().find(|l| l.n == plan.n);
            assert_eq!(injected.map(|l| (l.call, l.ok)), Some((call, false)));
        }
        came = world.lab.count() >= plan.n
    }
    held.lock().unwrap().clear();
    let (new, old) = std::mem::take(&mut *wrote.lock().unwrap());
    let mut gone: Vec<&str> = case
        .gone
        .iter()
        .copied()
        .chain(agreed.iter().chain(&old).map(String::as_str))
        .collect();
    if old.is_some() {
        // The streams of a file go with it when another one takes its place.
        let streams = case.files.iter().filter(|f| f.0.contains(':'));
        gone.extend(streams.map(|f| f.1))
    }
    set.before.extend(new);
    // What somebody else has changed is not where a report says it is.
    let changed = plan.alone || matches!(plan.what, Bother::Remove | Bother::Write(_));
    looked_after(&gone, case, &set, !changed)?;
    Ok(came)
}
/// Each kind of trouble at the calls of the job itself.
fn in_the_job(every: usize) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        let files = victims(case);
        for n in 1..=calls(case, part) {
            for what in KINDS {
                let about = match what {
                    Bother::Hold(_) | Bother::Remove | Bother::Write(_) => files.clone(),
                    _ => vec![String::new()],
                };
                jobs.extend(about.into_iter().map(|file| {
                    let plan = Plan {
                        part,
                        cut: None,
                        alone: false,
                        n,
                        what,
                        file,
                    };
                    (case, plan)
                }))
            }
        }
    }
    check_all(some_of(jobs, every), |(case, plan)| {
        bothered(case, &plan, None)
            .map(|_| 1)
            .map_err(|why| format!("{}, {plan:?}: {why}", case.name))
    })
}
/// The same in the repair of a job that was cut, after `some` of its calls.
/// Every time another kind of trouble, at every so many calls.
fn in_the_repair(some: usize, every: u64) -> u64 {
    let mut jobs = vec![];
    for (case, part) in parts() {
        let cuts = 1..=calls(case, part);
        jobs.extend(cuts.flat_map(|n| [false, true].map(|alone| (case, part, n, alone))))
    }
    let turn = AtomicUsize::new(std::process::id() as usize);
    check_all(some_of(jobs, some), |(case, part, cut, alone)| {
        let mut count = 0;
        let mut files = victims(case);
        if files.is_empty() {
            // Only folders. Nobody gets hold of those here.
            files.push(String::new())
        }
        for what in KINDS {
            let mut n = turn.fetch_add(1, Relaxed) as u64 % every + 1;
            loop {
                let file = turn.fetch_add(1, Relaxed) % files.len();
                let plan = Plan {
                    part,
                    cut: Some(Stop::After(cut)),
                    alone,
                    n,
                    what,
                    file: files[file].clone(),
                };
                let came = bothered(case, &plan, None)
                    .map_err(|why| format!("{}, {plan:?}: {why}", case.name))?;
                count += 1;
                if !came {
                    break;
                }
                n += every
            }
        }
        Ok(count)
    })
}
#[test]
fn trouble_at_some_calls() {
    println!("{} times trouble", in_the_job(97));
}
#[test]
#[ignore = "takes minutes"]
fn trouble_at_every_call() {
    println!("{} times trouble", in_the_job(1));
}
#[test]
fn trouble_in_some_repairs() {
    println!("{} times trouble", in_the_repair(37, 60));
}

#[test]
fn sharing_violation_repairing_a_redone_restore() {
    let case = CASES.iter().find(|c| c.name == "out of the bin").unwrap();
    let plan = Plan {
        part: Kind::Redo,
        cut: Some(Stop::After(35)),
        alone: false,
        n: 18,
        what: Bother::Fail(32),
        file: "a/two.txt".into(),
    };
    assert!(bothered(case, &plan, Some(crate::sys::Call::Folder)).unwrap());
}

#[test]
fn sharing_violation_repairing_a_cross_drive_move_without_a_bin() {
    let case = CASES
        .iter()
        .find(|c| c.name == "to another drive without a bin")
        .unwrap();
    let plan = Plan {
        part: Kind::Copy,
        cut: Some(Stop::After(50)),
        alone: true,
        n: 21,
        what: Bother::Fail(32),
        file: "b/dir/two.txt".into(),
    };
    assert!(bothered(case, &plan, Some(crate::sys::Call::Folder)).unwrap());
}

/// Every stop, and each time other calls of its repair.
#[test]
#[ignore = "takes an hour"]
fn trouble_in_the_repair_of_every_stop() {
    println!("{} times trouble", in_the_repair(1, 61));
}

/// The copy is on record, its process ended, and then its source went. What
/// lies under the temporary name is all there is, and nothing takes it away:
/// nobody who holds it, and not the user who says skip or stop.
#[test]
fn the_only_copy_is_never_taken_away() {
    let cut = |n| {
        let room = Room::new("only");
        files(&room, &[("a/one", "one"), ("b/", "")]);
        let stop = Rules {
            stop: Some(Stop::After(n)),
            ..Rules::default()
        };
        if let Ok(w) = World::new(&room, stop) {
            let ask = Ask::Copy(vec![room.at("a/one")], room.at("b"), false);
            let _ = w.job(&ask, both);
        }
        let w = World::new(&room, Rules::default()).unwrap();
        let job = w.engine.jobs().pop();
        let temp = job
            .filter(|j| j.state[0].safe.is_some())
            .map(|j| room.at("b").join(temporary(j.id, 0).os()))
            .filter(|t| t.exists());
        (room, temp)
    };
    // The first call after which it is on record.
    let n = (1..).find(|n| cut(*n).1.is_some()).unwrap();
    for answer in [Answer::Again, Answer::Skip] {
        let (room, temp) = cut(n);
        let temp = temp.unwrap();
        fs::remove_file(room.at("a/one")).unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&temp)
            .unwrap();
        let w = World::new(&room, Rules::default()).unwrap();
        let id = w.engine.open_jobs()[0];
        let asked = |outcome| match outcome {
            Outcome::Waiting(q) => {
                assert_eq!(q[0].clash, Clash::Stuck(32));
                assert_eq!(q[0].answers, [Answer::Again, Answer::Skip])
            }
            other => panic!("{answer:?}: {other:?}"),
        };
        asked(w.engine.run(id, &Unwatched, true));
        w.engine.answer(id, &[(0, answer)]).unwrap();
        if answer == Answer::Skip {
            // Not waited for any longer. It stays, and is told where.
            let name = temporary(id, 0);
            let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) else {
                panic!()
            };
            assert_eq!(ends[0].end, End::Failed(Trouble::Half(name)));
            drop((held, w));
            // Nor does the next worker take it away.
            let w = World::new(&room, Rules::default()).unwrap();
            w.repair(both).unwrap();
            assert_eq!(fs::read_to_string(&temp).unwrap(), "one");
            continue;
        }
        asked(w.engine.run(id, &Unwatched, false));
        drop(held);
        w.engine.answer(id, &[(0, Answer::Again)]).unwrap();
        let ended = w.engine.run(id, &Unwatched, false);
        assert!(matches!(&ended, Outcome::Settled(e) if e[0].end == End::Done));
        assert_eq!(fs::read_to_string(room.at("b/one")).unwrap(), "one");
        clean(&room).unwrap();
    }
    let (room, _) = cut(n);
    fs::remove_file(room.at("a/one")).unwrap();
    let mut w = World::new(&room, Rules::default()).unwrap();
    w.cancel = Some(0);
    w.repair(both).unwrap();
    assert_eq!(fs::read_to_string(room.at("b/one")).unwrap(), "one");
    clean(&room).unwrap();
}
