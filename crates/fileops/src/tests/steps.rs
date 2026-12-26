//! What the safety stands on, taken out one at a time: each flush, each proof
//! and each record. Whatever is taken out, a test has to turn red, or it guards
//! nothing.
use super::{alone::*, order::*, power::*, stops::*, world::*};
use crate::{job::*, journal, lab::*, sys::*};
use std::sync::Mutex;

/// Every step, with its name for the table.
pub fn steps() -> Vec<Step> {
    use Step::*;
    let mut all = vec![
        FlushNew,
        FlushStreams,
        FlushSent,
        FlushNames,
        FlushOnStick,
        FlushMade,
        FlushStream,
        FlushAside,
        FlushParked,
        FlushRenamed,
        FlushBack,
        FlushRestored,
        FlushBinned,
        FlushEmptied,
        FlushDirect,
        FlushFirst,
        FlushCleared,
        FlushEnd,
        FlushAgain,
        FlushRecord,
        FlushCut,
        FlushFound,
        FlushJournal,
        FlushSwap,
        Proof,
        ProofOfStreams,
        ProofOfLinks,
        ProofOfFolder,
        ProofAgain,
        ProofOfAside,
        RoomInBin,
        SameFile,
        SameTemp,
        SameOld,
        StaysWithOld,
        SameDrive,
        WholeFolder,
        UnseenAgain,
        KeepsUnseen,
        OneRound,
    ];
    // Those of the first record, a plan, of the two that are not about a job,
    // and of a report that was seen have tests of their own.
    all.extend((2..=24).filter(|n| ![18, 20].contains(n)).map(Record));
    all.extend([Record(27), Record(28)]);
    all
}
/// Red in none of the ways below, and why that is so.
const NOT_SEEN: &[(Step, &str)] = &[
    (
        Step::FlushAside,
        "a second net: the drive is flushed again before anything is said or removed. On a stick \
         it shortens the moment in which an entry could be lost, and the simulated one renames \
         in one step",
    ),
    (Step::FlushParked, "the same, for a parked name"),
    (
        Step::FlushSwap,
        "a second net: a list that was set stands in both files, and the flush of the second one \
         writes the name of the first. A smaller journal that is lost leaves the larger one",
    ),
    (
        Step::Record(19),
        "without it the source is found in the bin by its ID. A drive without IDs has no bin",
    ),
];

/// The ways to notice that a step is not there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// The log of the calls, read strictly.
    Order,
    /// A situation made for this step.
    Alone,
    /// The job comes to its end, is told as it is, and is taken back.
    End,
    /// The log of a repair.
    Repair,
    /// A power cut that takes what was not flushed.
    Power,
    /// A copy that differs from its source.
    Spoiled,
}
const WAYS: [Way; 6] = [
    Way::Order,
    Way::Alone,
    Way::End,
    Way::Repair,
    Way::Spoiled,
    Way::Power,
];
/// One try of each way, and what it says with this step taken out.
#[derive(Clone, Copy)]
enum Try {
    Order(&'static Case, Kind),
    Alone,
    End(&'static Case, Kind),
    Repair(&'static Case, Kind, u64),
    Power(Cut),
    Spoiled(&'static Case, Kind, u64, u64),
}
impl Try {
    /// Whether it is good as it is and bad without this step.
    fn is_red(self, step: Step) -> bool {
        self.says(step, Some(step)).is_err() && self.says(step, None).is_ok()
    }
    fn says(self, about: Step, without: Option<Step>) -> Result<(), String> {
        match self {
            Self::Order(case, part) => in_order(case, part, without).map(|_| ()),
            Self::Alone => alone(about).map_or(Ok(()), |scenario| scenario(without)),
            Self::End(case, part) => ends_well(case, part, without),
            Self::Repair(case, part, n) => repair_in_order(case, part, n, without).map(|_| ()),
            Self::Power(cut) => survives(&cut, without),
            Self::Spoiled(case, part, n, seed) => {
                spoiled((case, part, n, seed), without).map(|_| ())
            }
        }
    }
    fn name(self) -> String {
        match self {
            Self::Order(c, p) | Self::End(c, p) => format!("{} ({p:?})", c.name),
            Self::Alone => "a situation of its own".into(),
            Self::Repair(c, p, n) => format!("{} ({p:?}) after {n}", c.name),
            Self::Power(cut) => format!("{cut:?}"),
            Self::Spoiled(c, p, n, s) => format!("{} ({p:?}) call {n}, {s}", c.name),
        }
    }
}
/// A job without a cut: nothing is open after it, what it says is so, and
/// Undo brings back what there was.
fn ends_well(case: &Case, part: Kind, without: Option<Step>) -> Result<(), String> {
    let set = set(case, part);
    let rules = || Rules {
        without,
        ..(case.rules)(&set.room)
    };
    drop(go(case, part, &set, rules()));
    let open = |j: &Job| !j.closed();
    if journal::jobs_in(&set.room.at("home")).iter().any(open) {
        return Err("a job is still open".into());
    }
    came_to_its_end(case, &set, part)?;
    if !case.undo || part != Kind::Copy {
        return Ok(());
    }
    let world = World::new(&set.room, rules()).map_err(|f| format!("no journal: {f:?}"))?;
    let id = world.engine.jobs().pop().ok_or("no job")?.id;
    let undone = world.turn(id, Kind::Undo);
    let now = shown(&seen(&set.room));
    if !undone.as_ref().is_ok_and(Report::all_done) || now != shown(&set.first) {
        return Err(format!("taken back: {undone:?}, there is {now:?}"));
    }
    Ok(())
}
/// The calls of a job that write what the user has.
pub fn writes(case: &'static Case, part: Kind) -> Vec<u64> {
    let set = set(case, part);
    let world = go(case, part, &set, (case.rules)(&set.room)).unwrap();
    let writes = |l: &&Line| {
        matches!(l.call, Call::Copy | Call::Write | Call::Shell)
            && !l.at.starts_with(set.room.at("home"))
    };
    let log = world.lab.log();
    log.iter().filter(writes).map(|l| l.n).collect()
}
/// The same ones in the same order each time, so many of a way.
fn tries(way: Way, most: usize) -> Vec<Try> {
    let calls = || {
        let all = parts().into_iter();
        all.flat_map(|(c, p)| (1..=calls(c, p)).map(move |n| (c, p, n)))
    };
    let mut all: Vec<Try> = match way {
        Way::Order => parts().iter().map(|(c, p)| Try::Order(c, *p)).collect(),
        Way::Alone => vec![Try::Alone],
        Way::End => parts().iter().map(|(c, p)| Try::End(c, *p)).collect(),
        Way::Repair => calls().map(|(c, p, n)| Try::Repair(c, p, n)).collect(),
        Way::Power => cuts(1).into_iter().map(Try::Power).collect(),
        Way::Spoiled => parts()
            .into_iter()
            .flat_map(|(c, p)| writes(c, p).into_iter().map(move |n| (c, p, n)))
            .flat_map(|(c, p, n)| [1, 2, 3].map(|s| Try::Spoiled(c, p, n, s)))
            .collect(),
    };
    let mut dice = Dice::seed(7);
    for n in (1..all.len()).rev() {
        all.swap(n, dice.below(n as u64 + 1) as usize)
    }
    all.truncate(most);
    all
}
/// Where the absence of a step was seen, by the way it was.
type Seen = Vec<(Way, String)>;
/// Each step, and where its absence was seen. With `all`, every way is tried
/// for every step, for the table. Otherwise the first one is enough.
fn table(all: bool, most: usize) -> Vec<(Step, Seen)> {
    let tries = WAYS.map(|w| (w, tries(w, most)));
    let out = Mutex::new(vec![]);
    // Such a part of them as `1/3`, for several processes beside each other.
    let part = std::env::var("SABLE_FILES_PART").ok().and_then(|p| {
        let (n, of) = p.split_once('/')?;
        Some((n.parse::<usize>().ok()?, of.parse::<usize>().ok()?))
    });
    let mine = |n: &usize| part.is_none_or(|(k, of)| n % of == k % of);
    let steps = steps().into_iter().enumerate().filter(|s| mine(&s.0));
    all_of(steps.collect(), |(n, step)| {
        let mut seen = Seen::new();
        for (way, tries) in &tries {
            if all || seen.is_empty() {
                let red = tries.iter().find(|t| t.is_red(step));
                seen.extend(red.map(|t| (*way, t.name())))
            }
        }
        out.lock().unwrap().push((n, step, seen))
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| (o.1, o.2)).collect()
}
fn check(all: bool, most: usize) {
    let mut wrong = vec![];
    for (step, seen) in table(all, most) {
        println!("{step:?}");
        for (way, by) in &seen {
            println!("    {way:?}: {by}")
        }
        let known = NOT_SEEN.iter().find(|k| k.0 == step);
        if let Some((_, why)) = known {
            println!("    not seen: {why}")
        }
        if seen.is_empty() != known.is_some() {
            wrong.push(step)
        }
    }
    assert!(wrong.is_empty(), "nobody notices without {wrong:?}")
}
#[test]
fn every_step_is_needed() {
    check(false, 60)
}
#[test]
#[ignore = "takes minutes"]
fn every_step_in_every_way() {
    check(true, 1500)
}
