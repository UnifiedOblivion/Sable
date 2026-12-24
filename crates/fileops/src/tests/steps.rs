//! What the safety stands on, taken out one at a time: each flush, each proof
//! and each record. Whatever is taken out, a test has to turn red, or it guards
//! nothing.
use super::{order::*, power::*, stops::*, world::*};
use crate::{job::*, sys::*};
use std::sync::Mutex;

/// Every step, with its name for the table.
fn steps() -> Vec<Step> {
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
        FlushDirect,
        FlushFirst,
        FlushCleared,
        FlushEnd,
        FlushAgain,
        FlushRecord,
        FlushJournal,
        FlushSwap,
        Proof,
        ProofOfStreams,
        ProofOfLinks,
        ProofOfFolder,
        ProofAgain,
    ];
    // Those of the first record, a plan, and of the two that are not about a
    // job have tests of their own: without them nothing goes at all.
    all.extend((2..=23).filter(|n| ![18, 20].contains(n)).map(Record));
    all
}
/// Red in none of the ways below, and why that is so.
const NOT_SEEN: &[(Step, &str)] = &[];

/// The ways to notice that a step is not there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// The log of the calls, read strictly.
    Order,
    /// The same for a repair.
    Repair,
    /// A power cut that takes what was not flushed.
    Power,
    /// A copy that differs from its source.
    Spoiled,
}
const WAYS: [Way; 4] = [Way::Order, Way::Repair, Way::Power, Way::Spoiled];
/// One try of each way, and what it says with this step taken out.
#[derive(Clone, Copy)]
enum Try {
    Order(&'static Case, Kind),
    Repair(&'static Case, Kind, u64),
    Power(Cut),
    Spoiled(&'static Case, Kind, u64, u64),
}
impl Try {
    fn says(self, without: Option<Step>) -> Result<(), String> {
        match self {
            Self::Order(case, part) => in_order(case, part, without).map(|_| ()),
            Self::Repair(case, part, n) => repair_in_order(case, part, n, without).map(|_| ()),
            Self::Power(cut) => survives(&cut, without),
            Self::Spoiled(case, part, n, seed) => {
                spoiled((case, part, n, seed), without).map(|_| ())
            }
        }
    }
    fn name(self) -> String {
        match self {
            Self::Order(c, p) => format!("{} ({p:?})", c.name),
            Self::Repair(c, p, n) => format!("{} ({p:?}) after {n}", c.name),
            Self::Power(cut) => format!("{cut:?}"),
            Self::Spoiled(c, p, n, s) => format!("{} ({p:?}) call {n}, {s}", c.name),
        }
    }
}
/// The same ones in the same order each time, so many of a way.
fn tries(way: Way, most: usize) -> Vec<Try> {
    let calls = || {
        let all = parts().into_iter();
        all.flat_map(|(c, p)| (1..=calls(c, p)).map(move |n| (c, p, n)))
    };
    let mut all: Vec<Try> = match way {
        Way::Order => parts().iter().map(|(c, p)| Try::Order(c, *p)).collect(),
        Way::Repair => calls().map(|(c, p, n)| Try::Repair(c, p, n)).collect(),
        Way::Power => cuts(1).into_iter().map(Try::Power).collect(),
        Way::Spoiled => calls()
            .flat_map(|(c, p, n)| [1, 2].map(|s| Try::Spoiled(c, p, n, s)))
            .collect(),
    };
    let mut dice = Dice::seed(7);
    for n in (1..all.len()).rev() {
        all.swap(n, dice.below(n as u64 + 1) as usize)
    }
    all.truncate(most);
    all
}
/// The first try that is good as it is and bad without this step.
fn red(step: Step, tries: &[Try]) -> Option<String> {
    let bad = |t: &&Try| t.says(Some(step)).is_err() && t.says(None).is_ok();
    tries.iter().find(bad).map(|t| t.name())
}
/// Each step, and where its absence was seen. With `all`, every way is tried
/// for every step, for the table. Otherwise the first one is enough.
fn table(all: bool, most: usize) -> Vec<(Step, Vec<(Way, Option<String>)>)> {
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
        let mut seen = vec![];
        for (way, tries) in &tries {
            if all || !seen.iter().any(|s: &(Way, Option<String>)| s.1.is_some()) {
                seen.push((*way, red(step, tries)))
            }
        }
        out.lock().unwrap().push((n, step, seen))
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| (o.1, o.2)).collect()
}
fn check(all: bool, most: usize) {
    let table = table(all, most);
    let mut wrong = vec![];
    for (step, seen) in &table {
        let red: Vec<_> = seen.iter().filter(|s| s.1.is_some()).collect();
        println!("{step:?}");
        for (way, by) in &red {
            println!("    {way:?}: {}", by.as_ref().unwrap())
        }
        let known = NOT_SEEN.iter().find(|k| k.0 == *step);
        if let Some((_, why)) = known {
            println!("    not seen: {why}")
        }
        if red.is_empty() != known.is_some() {
            wrong.push(*step)
        }
    }
    assert!(wrong.is_empty(), "nobody notices without {wrong:?}")
}
#[test]
fn every_step_is_needed() {
    check(false, 150)
}
#[test]
#[ignore = "takes minutes"]
fn every_step_in_every_way() {
    check(true, 1500)
}
