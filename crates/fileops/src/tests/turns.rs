//! One job at a time in Windows' engine, and nobody knows for how long somebody
//! else has it: until a question of Windows on the screen is answered. A job
//! that waits meanwhile has all its names in their places.
use super::{found::begin, stops::*, world::*};
use crate::{
    job::*,
    lab::*,
    run::*,
    sys::{Step, Sys},
};
use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicBool, Ordering::*},
        Mutex,
    },
};

/// Somebody else has the turn, and does not let go before this has looked.
struct Waits<'a> {
    lab: &'a Lab,
    room: &'a Room,
    /// What stands there before the job and after it.
    names: &'a BTreeSet<String>,
    /// Then the user ends the job. If not, the other one lets go.
    ends: bool,
    waited: AtomicBool,
    missing: Mutex<Vec<String>>,
}
impl Watch for Waits<'_> {
    fn stop(&self) -> bool {
        self.ends && self.waited.load(SeqCst)
    }
    fn waits(&self) {
        if !self.waited.swap(true, SeqCst) {
            let now = seen(self.room);
            let not = self.names.iter().filter(|n| !now.contains_key(*n));
            self.missing.lock().unwrap().extend(not.cloned())
        } else if self.ends {
            let mut missing = self.missing.lock().unwrap();
            missing.push("a way to end it".into());
            self.lab.give_turns()
        }
        if !self.ends {
            self.lab.give_turns()
        }
    }
}
/// The job of this case that comes next, over a turn that it gets so often.
/// Nothing when it never had to wait.
pub fn waits(
    case: &Case,
    part: Kind,
    turns: u64,
    ends: bool,
    without: Option<Step>,
) -> Result<bool, String> {
    let of = |r: &Room| World::new(r, (case.rules)(r)).unwrap();
    // What there is in the end.
    let other = set(case, part);
    let before: BTreeSet<_> = seen(&other.room).into_keys().collect();
    go_on(case, part, &other, &of(&other.room));
    let after = seen(&other.room);
    let names = before
        .into_iter()
        .filter(|n| after.contains_key(n))
        .collect();

    let set = set(case, part);
    let rules = Rules {
        turns: Some(turns),
        without,
        ..(case.rules)(&set.room)
    };
    let w = World::new(&set.room, rules).unwrap();
    let id = if part == Kind::Copy {
        begin(&w, &(case.ask)(&set.room), case.answer)
    } else {
        let turned = if part == Kind::Undo {
            w.engine.undo(w.lab.random(), set.id)
        } else {
            w.engine.redo(w.lab.random(), set.id)
        };
        w.engine.begin(turned.unwrap()).unwrap().0
    };
    let watch = Waits {
        lab: &w.lab,
        room: &set.room,
        names: &names,
        ends,
        waited: AtomicBool::new(false),
        missing: Mutex::default(),
    };
    let mut rounds = 0..5;
    let report = loop {
        match w.engine.run(id, &watch, false) {
            Outcome::Settled(ends) => break ends,
            Outcome::Waiting(q) if rounds.next().is_some() => {
                let answers: Vec<_> = q.iter().map(|q| (q.id, (case.answer)(q))).collect();
                w.engine.answer(id, &answers).unwrap()
            }
            r => return Err(format!("it does not end: {r:?}")),
        }
    };
    let missing = watch.missing.into_inner().unwrap();
    if !missing.is_empty() {
        return Err(format!("missing while it waits: {missing:?}"));
    }
    if !watch.waited.into_inner() {
        return Ok(false);
    }
    let now = seen(&set.room);
    if !ends && shown(&now) != shown(&after) {
        return Err(format!("in the end: {:#?}, and {report:?}", shown(&now)));
    }
    let not: Vec<_> = names.iter().filter(|n| !now.contains_key(*n)).collect();
    if !not.is_empty() {
        return Err(format!("missing in the end: {not:?}, and {report:?}"));
    }
    nothing_lost(case.gone, &set.room, &set.before)?;
    clean(&set.room)?;
    Ok(true)
}
/// For each job that needs Windows' engine, before each time that it does.
#[test]
fn every_name_is_there_while_a_job_waits() {
    let count = check_all(parts(), |(case, part)| {
        let mut count = 0;
        for turns in 0..100 {
            for ends in [false, true] {
                let r = waits(case, part, turns, ends, None);
                let what = if ends { "ended" } else { "goes on" };
                let is = |why| format!("{} ({part:?}), turn {turns}, {what}: {why}", case.name);
                if !r.map_err(is)? {
                    return Ok(count);
                }
                count += 1
            }
        }
        Err(format!("{} ({part:?}) has no end", case.name))
    });
    println!("{count} waits");
    assert!(count > 60, "{count}")
}
