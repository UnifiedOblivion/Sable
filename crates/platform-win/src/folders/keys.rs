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
    /// After Windows has refused, before it is asked again. The second time it
    /// is twice as long.
    pub refused: Duration,
}
impl Pace {
    pub const REAL: Self = Self {
        quiet: Duration::from_secs(2),
        longest: Duration::from_secs(60),
        tries: (3, Duration::from_secs(3600)),
        refused: Duration::from_secs(60),
    };
}
/// Why nobody listens any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Told,
    /// Somebody undoes it again and again.
    Undone,
    /// Windows does not let it be put right.
    Refused,
}

/// Put it right each time a verb of Sable's starts nothing any more, until the
/// end, or until it has to be given up. `dead` names the verbs that start
/// nothing. It is asked at the beginning and after every change, once nobody
/// writes. `repair` says whether Windows let it be done.
pub fn listen(
    root: &Root,
    end: &End,
    pace: &Pace,
    dead: impl Fn() -> Vec<String>,
    mut repair: impl FnMut() -> bool,
) -> Over {
    let hear = |class: Class| root.hear(&format!(r"Classes\{}", class.key())).ok();
    let all = || Vec::from(Class::ALL.map(|class| (class, hear(class))));
    let mut ears = all();
    // The next that comes. What has changed is heard again from then on.
    let mut next = |wait: u32| {
        ears.retain(|(_, ear)| ear.is_some());
        let events: Vec<_> = ears
            .iter()
            .flat_map(|(_, ear)| ear)
            .map(Ear::event)
            .collect();
        let first = end.or_one_of(&events, wait);
        match first {
            First::Other(i) => {
                let (class, ear) = &mut ears[i];
                *ear = hear(*class)
            }
            // Something is wrong with one of them. So all are made again, but
            // not over and over at once.
            First::Failed => {
                if end.comes_within(pace.refused.as_millis() as u32) {
                    return First::End;
                }
                ears = all()
            }
            First::End | First::Nobody => {}
        }
        first
    };
    let quiet = pace.quiet.as_millis() as u32;
    let (most, within) = pace.tries;
    // Each verb that was put right, and when.
    let mut tries: Vec<(String, Instant)> = vec![];
    let mut refused = 0;
    loop {
        let from = Instant::now();
        loop {
            match next(quiet) {
                First::End => return Over::Told,
                First::Other(_) if from.elapsed() < pace.longest => {}
                _ => break,
            }
        }
        let dead = dead();
        if dead.is_empty() {
            refused = 0;
            if next(INFINITE) == First::End {
                return Over::Told;
            }
            continue;
        }
        tries.retain(|(_, at)| at.elapsed() < within);
        let often = |verb: &String| tries.iter().filter(|(v, _)| v == verb).count() >= most;
        if dead.iter().any(often) {
            return Over::Undone;
        }
        if repair() {
            refused = 0;
            let now = Instant::now();
            tries.extend(dead.into_iter().map(|verb| (verb, now)))
        } else {
            refused += 1;
            if refused == most {
                return Over::Refused;
            }
            // What changes meanwhile is heard afterwards.
            if end.comes_within((pace.refused * refused as u32).as_millis() as u32) {
                return Over::Told;
            }
        }
        // Whether it lasts is looked at in the same way.
    }
}
