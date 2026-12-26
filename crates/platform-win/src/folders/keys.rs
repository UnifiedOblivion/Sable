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
    /// It is put right as often as this, in this time. Who still undoes it
    /// then means it, or cannot help it.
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
/// end. `dead` says whether that is so. It is asked at the beginning and after
/// every change, once nobody writes. True when it was given up, because it did
/// not last.
pub fn listen(
    root: &Root,
    end: &End,
    pace: &Pace,
    dead: impl Fn() -> bool,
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
    let mut tries: Vec<Instant> = vec![];
    loop {
        let from = Instant::now();
        loop {
            match next(quiet) {
                First::End => return false,
                First::Other(_) if from.elapsed() < pace.longest => {}
                _ => break,
            }
        }
        if dead() {
            tries.retain(|at| at.elapsed() < pace.tries.1);
            if tries.len() == pace.tries.0 {
                return true;
            }
            tries.push(Instant::now());
            repair();
            // Whether it lasts is looked at in the same way.
            continue;
        }
        if next(INFINITE) == First::End {
            return false;
        }
    }
}
