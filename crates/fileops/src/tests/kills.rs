//! T3 with real processes. This test program starts itself again as a worker
//! and ends it, by its handle, at a moment nobody chose. What Windows had in
//! hand just then, a copy or a rename of its own engine included, is as it is
//! after a crash.
use super::{
    changes::{begun, Until},
    stops::*,
    world::*,
};
use crate::{job::*, lab::*, run::*};
use std::{
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering::*},
        Mutex,
    },
    time::{Duration, Instant},
};

const NO_WINDOW: u32 = 0x0800_0000;
/// The other process says this when it begins what it may be killed in.
const GO: &str = "now!";
/// It ended by itself, and the kill came too late.
const TOO_LATE: i32 = 0;

/// What the other process does in its room.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Work {
    Job,
    /// The user ends the job when it has made so many calls.
    Cancelled(u64),
    /// Look after what a killed one has left.
    Repair,
    /// The job waits for an answer that never comes.
    Waits,
}
impl Work {
    fn text(self) -> String {
        match self {
            Self::Job => "job".into(),
            Self::Cancelled(n) => n.to_string(),
            Self::Repair => "repair".into(),
            Self::Waits => "waits".into(),
        }
    }
    fn of(text: &str) -> Self {
        match text {
            "job" => Self::Job,
            "repair" => Self::Repair,
            "waits" => Self::Waits,
            n => Self::Cancelled(n.parse().unwrap()),
        }
    }
}
fn var(what: &str) -> String {
    format!("SABLE_FILES_KILL_{what}")
}

#[test]
#[ignore = "started by the tests below, in another process"]
fn as_a_worker() {
    let get = |what: &str| std::env::var(var(what)).expect("only another test starts this");
    let room = Room::of_another(get("ROOM").as_ref());
    let case = CASES.iter().find(|c| c.name == get("CASE")).unwrap();
    let part = PARTS[get("PART").parse::<usize>().unwrap()];
    let (id, work): (JobId, _) = (get("ID").parse().unwrap(), Work::of(&get("WORK")));
    // Flushes take their time here, as they do for the user.
    let rules = Rules {
        quick: false,
        ..(case.rules)(&room)
    };
    if work == Work::Repair {
        println!("{GO}");
        let _ = World::new(&room, rules).unwrap().repair(case.answer);
        return;
    }
    let world = World::new(&room, rules).unwrap();
    println!("{GO}");
    match (work, part) {
        (Work::Cancelled(n), _) => {
            let id = begun(&world, case, &room).unwrap();
            world.engine.run(id, &Until(world.lab.clone(), n), false);
        }
        (Work::Waits, _) => {
            let id = begun(&world, case, &room).unwrap();
            // Somebody takes a name that was free when the job began.
            std::fs::write(room.at("b/one.txt"), "late").unwrap();
            let r = world.engine.run(id, &Unwatched, false);
            assert!(matches!(r, Outcome::Waiting(_)), "{r:?}");
            std::thread::sleep(Duration::from_secs(60));
        }
        (_, Kind::Copy) => drop(world.job(&(case.ask)(&room), case.answer)),
        (_, part) => drop(world.turn(id, part)),
    }
}

/// Another process at work, killed when this is dropped at the latest.
struct Other(Child, BufReader<std::process::ChildStdout>);
impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Other {
    /// Started, and at the point where its work begins.
    fn start(case: &Case, part: Kind, set: &Set, work: Work) -> Self {
        let part = PARTS.iter().position(|p| *p == part).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::kills::as_a_worker",
                "--ignored",
                "--nocapture",
            ])
            .env(var("ROOM"), set.room.path())
            .env(var("CASE"), case.name)
            .env(var("PART"), part.to_string())
            .env(var("ID"), set.id.to_string())
            .env(var("WORK"), work.text())
            .creation_flags(NO_WINDOW)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut other = Self(child, out);
        let mut line = String::new();
        while !line.ends_with(&format!("{GO}\n")) {
            assert!(
                other.1.read_line(&mut line).unwrap() > 0,
                "it ended at once: {line}"
            );
        }
        other
    }
    /// Let it go to its end. How long that took.
    fn end(mut self) -> Duration {
        let start = Instant::now();
        let mut rest = String::new();
        self.1.read_to_string(&mut rest).unwrap();
        assert!(self.0.wait().unwrap().success(), "{rest}");
        start.elapsed()
    }
    /// Kill it after this long. Whether it was still at work.
    fn kill(mut self, after: Duration) -> bool {
        std::thread::sleep(after);
        let _ = self.0.kill();
        match self.0.wait().unwrap().code() {
            Some(TOO_LATE) => false,
            // This is what a killed one ends with.
            Some(1) => true,
            code => {
                let mut rest = String::new();
                self.1.read_to_string(&mut rest).unwrap();
                panic!("it ended with {code:?}: {rest}")
            }
        }
    }
}

/// So many kills, over all cases, in turn: in the job, in its undo and its
/// redo, after "Cancel", and in the repair of what another kill had left.
fn kills(most: u64) -> [u64; 3] {
    let all = parts();
    // How long each takes when it is left alone, and its number of calls.
    let took: Vec<_> = all
        .iter()
        .map(|(case, part)| {
            (
                Other::start(case, *part, &set(case, *part), Work::Job).end(),
                calls(case, *part),
            )
        })
        .collect();
    // In the job, after "Cancel", and in the repair.
    let count = [const { AtomicU64::new(0) }; 3];
    let turn = AtomicU64::new(0);
    let failed = Mutex::new(());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let mut dice = Dice::fresh();
                while count.iter().map(|c| c.load(Relaxed)).sum::<u64>() < most
                    && !failed.is_poisoned()
                {
                    let n = turn.fetch_add(1, Relaxed) as usize % all.len();
                    let ((case, part), (long, calls)) = (all[n], took[n]);
                    let mut moment = || long.mul_f64(dice.below(1000) as f64 / 1000.);
                    let set = set(case, part);
                    let (first, second) = (moment(), moment());
                    let cancel = part == Kind::Copy && dice.below(4) == 0;
                    let work = if cancel {
                        Work::Cancelled(1 + dice.below(calls))
                    } else {
                        Work::Job
                    };
                    let what =
                        format!("{} ({part:?}), {work:?}, killed after {first:?}", case.name);
                    let killed = Other::start(case, part, &set, work).kill(first);
                    count[usize::from(cancel)].fetch_add(u64::from(killed), Relaxed);
                    let mut r = nothing_lost_yet(case.gone, &set.room, &set.before);
                    if r.is_ok() && dice.below(2) == 0 {
                        let killed = Other::start(case, part, &set, Work::Repair).kill(second);
                        count[2].fetch_add(u64::from(killed), Relaxed);
                        r = nothing_lost_yet(case.gone, &set.room, &set.before)
                            .map_err(|e| format!("its repair, after {second:?}: {e}"));
                    }
                    let r = r.and_then(|()| repaired(case.gone, case, &set));
                    // A job that was cancelled may end anywhere on the way.
                    let r = r.and_then(|()| {
                        if cancel {
                            Ok(())
                        } else {
                            came_to_its_end(case, &set, part)
                        }
                    });
                    if let Err(why) = r {
                        let _one = failed.lock();
                        panic!("{what}: {why}")
                    }
                }
            });
        }
    });
    count.map(AtomicU64::into_inner)
}
#[test]
fn t3_some_real_kills() {
    println!(
        "killed in the job, after Cancel, in the repair: {:?}",
        kills(40)
    );
}
#[test]
#[ignore = "takes minutes"]
fn t3_a_thousand_real_kills() {
    println!(
        "killed in the job, after Cancel, in the repair: {:?}",
        kills(1000)
    );
}

/// Killed while a question waits: it is asked again, and the answer counts.
#[test]
fn t3_killed_while_a_question_waits() {
    let case = CASES.iter().find(|c| c.name == "from a stick").unwrap();
    for n in 0..5 {
        let set = set(case, Kind::Copy);
        let mut other = Other::start(case, Kind::Copy, &set, Work::Waits);
        // It waits as soon as the question is on record.
        while !waits(&set.room) {
            assert_eq!(other.0.try_wait().unwrap(), None);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(other.kill(Duration::from_millis(n)));
        let world = World::new(&set.room, (case.rules)(&set.room)).unwrap();
        let reports = world.repair(both).unwrap();
        assert!(
            reports.len() == 1 && reports[0].asked.len() == 1 && reports[0].all_done(),
            "{reports:#?}"
        );
        assert_eq!(
            shown(&seen(&set.room)),
            [
                "a/",
                "b/",
                "b/dir/",
                "b/dir/two.txt=!two",
                "b/one (2).txt=one",
                "b/one.txt=late"
            ]
        );
    }
}
/// Whether the job in this room has come to its question.
fn waits(room: &Room) -> bool {
    let copy = Room::new("look");
    let _ = std::fs::create_dir(copy.at("home"));
    // The journal is locked for others, and may be read.
    std::fs::copy(room.at("home/journal"), copy.at("home/journal")).is_ok()
        && World::new(&copy, Rules::default()).is_ok_and(|w| {
            let open = w.engine.open_jobs();
            open.iter().any(|id| {
                w.engine
                    .job(*id)
                    .unwrap()
                    .state
                    .iter()
                    .any(|s| s.waiting.is_some())
            })
        })
}
