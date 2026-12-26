//! Hears when somebody else changes who opens folders, while Sable has them.
//!
//! A program that had folders before Sable may be removed at any time, and its
//! uninstaller takes its command out of a verb that is Sable's by then. Where
//! it leaves the verb, Windows finds nobody there and no folder opens.
//!
//! Windows tells of a change by itself. Between two of them one thread sleeps,
//! without a clock, and reads nothing.
use super::{claim::Class, registry::*};
use crate::pipe::{End, First};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::INFINITE;

/// How it goes about it.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Nobody has written for so long: an uninstaller is done.
    pub quiet: Duration,
    /// One that never is quiet is not waited for any longer than this.
    pub longest: Duration,
    /// One verb is put right as often as this, in this time. Who still undoes
    /// it then means it, or cannot help it. Another verb that dies for the
    /// first time is no such thing: an uninstaller may take its time.
    pub tries: (usize, Duration),
}
impl Pace {
    pub const REAL: Self = Self {
        quiet: Duration::from_secs(2),
        longest: Duration::from_secs(60),
        tries: (3, Duration::from_secs(3600)),
    };
}

/// Put it right each time a verb of Sable's starts nothing any more, until the
/// end. `dead` names the verbs that start nothing. It is asked at the beginning
/// and after every change, once nobody writes. True when it was given up,
/// because it did not last.
pub fn listen(
    root: &Root,
    end: &End,
    pace: &Pace,
    dead: impl Fn() -> Vec<String>,
    mut repair: impl FnMut(),
) -> bool {
    let hear = |class: Class| root.hear(&format!(r"Classes\{}", class.key())).ok();
    let mut ears: Vec<_> = Class::ALL.map(|class| (class, hear(class))).into();
    // The next that comes. What has changed is heard again from then on.
    let mut next = |wait: u32| {
        ears.retain(|(_, ear)| ear.is_some());
        let events: Vec<_> = ears
            .iter()
            .flat_map(|(_, ear)| ear)
            .map(Ear::event)
            .collect();
        let first = end.or_one_of(&events, wait);
        if let First::Other(i) = first {
            let (class, ear) = &mut ears[i];
            *ear = hear(*class)
        }
        first
    };
    let quiet = pace.quiet.as_millis() as u32;
    let (most, within) = pace.tries;
    // Each verb that was put right, and when.
    let mut tries: Vec<(String, Instant)> = vec![];
    loop {
        let from = Instant::now();
        loop {
            match next(quiet) {
                First::End => return false,
                First::Other(_) if from.elapsed() < pace.longest => {}
                _ => break,
            }
        }
        let dead = dead();
        if !dead.is_empty() {
            tries.retain(|(_, at)| at.elapsed() < within);
            let often = |verb: &String| tries.iter().filter(|(v, _)| v == verb).count() >= most;
            if dead.iter().any(often) {
                return true;
            }
            let now = Instant::now();
            tries.extend(dead.into_iter().map(|verb| (verb, now)));
            repair();
            // Whether it lasts is looked at in the same way.
            continue;
        }
        if next(INFINITE) == First::End {
            return false;
        }
    }
}
