//! File safety at the boundary between a job and whoever acts while it waits.
use super::{found::*, world::*};
use crate::{
    job::*,
    lab::*,
    plan::{Ask, Question},
    run::*,
    sys::*,
};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc,
    },
};

/// Two distinct files, with the same size and last write time, as when two
/// versions have been unpacked from an archive. Keep the first one alive so
/// there is no question of an ID being reused.
#[test]
fn late_replace_checks_the_identity_shown() {
    let (room, w) = world("late-id", &[("a/x", "new"), ("b/", "")], no_bin);
    let id = begin(&w, &copy(&room, &["a/x"], "b"), replace);
    files(&room, &[("b/x", "old")]);
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
        panic!("no late question")
    };
    assert!(q[0].answers.contains(&Answer::Replace));
    let path = room.at("b/x");
    let when = fs::metadata(&path).unwrap().modified().unwrap();
    fs::rename(&path, room.at("b/shown")).unwrap();
    fs::write(&path, "alt").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(when)
        .unwrap();
    w.engine.answer(id, &[(q[0].id, Answer::Replace)]).unwrap();
    let result = w.engine.run(id, &Unwatched, false);
    assert_eq!(read(&room, "b/shown").as_deref(), Some("old"));
    assert_eq!(
        read(&room, "b/x").as_deref(),
        Some("alt"),
        "{result:?}, all files including the bin: {:?}",
        shown(&tree(room.path()))
    );
}

/// A second job wants to copy both the inner folder and the file in the
/// outer one up one level. The first job already needs the latter's target.
/// Its source must survive, just as when that copy fails during execution.
#[test]
fn a_blocked_copy_keeps_its_source_from_a_replace() {
    let all = [("a/d/d/o", "inner"), ("a/d/o", "outer"), ("wait/o", "next")];
    let (room, w) = world("blocked-copy", &all, |r| Rules {
        always: vec![(Call::Copy, r"wait\bad".into(), 1117)],
        ..no_bin(r)
    });
    let names: Vec<_> = (0..IN_A_ROW).map(|n| format!("wait/bad-{n}")).collect();
    let mut from: Vec<_> = names.iter().map(String::as_str).collect();
    for name in &from {
        files(&room, &[(name, "bad")]);
    }
    from.push("wait/o");
    let id = begin(&w, &copy(&room, &from, "a"), replace);
    assert_eq!(
        w.engine.run(id, &Unwatched, false),
        Outcome::Halted(Trouble::Failing)
    );
    let ask = copy(&room, &["a/d/d", "a/d/o"], "a");
    let report = w.job(&ask, replace).unwrap();
    let mut missed = report.not.iter().map(|(_, e)| &e.end);
    assert!(
        missed.any(|e| matches!(e, End::Failed(Trouble::InJob(_)))),
        "{report:?}"
    );
    assert!(!room.at("a/o").exists());
    assert!(
        has(&room, "outer"),
        "{report:?}, {:?}",
        shown(&tree(room.path()))
    );
}

struct Cancel(Arc<AtomicBool>);
impl Watch for Cancel {
    fn stop(&self) -> bool {
        self.0.load(SeqCst)
    }
}

/// One thread, so the first removal is the only one in flight on Cancel.
#[test]
fn cancel_between_source_removals() {
    let stop = Arc::new(AtomicBool::new(false));
    let all = [("a/1", "one"), ("a/2", "two"), ("a/3", "three"), ("b/", "")];
    let (room, w) = world("stop-removing", &all, |r| Rules {
        hook: before(
            |call, path| call == Call::Remove && path.parent().is_some_and(|p| p.ends_with("a")),
            Box::new({
                let heard = stop.clone();
                move || heard.store(true, SeqCst)
            }),
        ),
        threads: 1,
        ..two_drives(r)
    });
    let ask = moved(&room, &["a/1", "a/2", "a/3"], "b");
    let id = begin(&w, &ask, replace);
    let result = w.engine.run(id, &Cancel(stop.clone()), false);
    assert!(stop.load(SeqCst));
    assert_eq!(tree(&room.at("b")).len(), 3);
    assert_eq!(tree(&room.at("a")).len(), 2, "{result:?}");
}

/// The drive is put on the list just before the original would go. Cancel
/// reaches the journal before the drive comes back and another worker repairs.
#[test]
fn cancel_on_a_listed_drive_survives_restart() {
    let all = [("a/x", "unique"), ("b/", "")];
    let at = {
        let (room, w) = world("which-removal", &all, two_drives);
        w.job(&moved(&room, &["a/x"], "b"), replace).unwrap();
        let log = w.lab.log();
        log.iter()
            .find(|l| l.call == Call::Remove && ends_with(&l.at, r"a\x"))
            .unwrap()
            .n
    };
    let (room, w) = world("listed-cancel", &all, |r| Rules {
        list: Some((at, None)),
        ..two_drives(r)
    });
    let id = begin(&w, &moved(&room, &["a/x"], "b"), replace);
    assert_eq!(
        w.engine.run(id, &Unwatched, false),
        Outcome::Halted(Trouble::Never)
    );
    assert_eq!(read(&room, "a/x"), read(&room, "b/x"));
    w.engine.cancel(id).unwrap();
    drop(w);
    let w = World::new(&room, two_drives(&room)).unwrap();
    assert!(w.engine.job(id).unwrap().cancelled);
    let result = w.engine.run(id, &Unwatched, true);
    assert_eq!(read(&room, "a/x").as_deref(), Some("unique"), "{result:?}");
}

/// A damaged directory can return an I/O error for every selected name
/// before there is even a plan. One thread and no calls already in flight.
#[test]
fn a_failing_drive_gets_a_rest_during_planning_too() {
    let (room, w) = world("bad-entries", &[("b/", "")], |r| Rules {
        always: vec![(Call::Open, r"a\bad".into(), 1117)],
        ..two_drives(r)
    });
    let names: Vec<_> = (0..IN_A_ROW + 4).map(|n| format!("a/bad-{n}")).collect();
    let from: Vec<_> = names.iter().map(String::as_str).collect();
    for path in &from {
        files(&room, &[(path, "bad")]);
    }
    let _ = w.engine.plan(1, &copy(&room, &from, "b"));
    let log = w.lab.log();
    let failed = log.iter().filter(|l| {
        l.call == Call::Open && !l.ok && l.at.parent().is_some_and(|p| p.ends_with("a"))
    });
    assert_eq!(failed.count(), IN_A_ROW as usize);
}

/// Only the names that were free are in Making. This worker never got as
/// far as creating the folder, and another program made one before recovery.
#[test]
fn cancelling_after_a_cut_does_not_remove_somebody_elses_folder() {
    let setup = |stop| {
        let (room, w) = world("making", &[("b/", "")], |r| Rules {
            stop,
            ..two_drives(r)
        });
        let ask = Ask::NewFolder(room.at("b"), name("work"));
        let id = begin(&w, &ask, replace);
        w.engine.run(id, &Unwatched, false);
        (room, w, id)
    };
    let n = {
        let (_room, w, _) = setup(None);
        let log = w.lab.log();
        log.iter().find(|l| l.call == Call::MakeFolder).unwrap().n
    };
    let (room, w, id) = setup(Some(Stop::Before(n)));
    assert!(w.lab.stopped() && !room.at("b/work").exists());
    drop(w);
    fs::create_dir(room.at("b/work")).unwrap();
    let w = World::new(&room, two_drives(&room)).unwrap();
    let job = w.engine.job(id).unwrap();
    assert!(job.state[0].making && job.state[0].made.is_none());
    w.engine.cancel(id).unwrap();
    let result = w.engine.run(id, &Unwatched, true);
    assert!(room.at("b/work").is_dir(), "{result:?}");
}

/// The same two replacements must get the same warning whether the names
/// were taken before the plan or just after it.
#[test]
fn late_replacements_share_one_bin() {
    let all = [("a/x", "x"), ("a/y", "y"), ("b/", "")];
    let (room, w) = world("late-bin", &all, |_| Rules {
        bin: BinIs::Pretend(5),
        ..Rules::default()
    });
    let ask = copy(&room, &["a/x", "a/y"], "b");
    let id = begin(&w, &ask, replace);
    files(&room, &[("b/x", "one"), ("b/y", "two")]);
    let Outcome::Waiting(late) = w.engine.run(id, &Unwatched, false) else {
        panic!("no question")
    };
    let early = w.engine.plan(2, &ask).questions;
    let fits = |q: &Question| matches!(q.clash, Clash::Taken(_, _, _, true));
    assert_eq!((early.len(), late.len()), (2, 2));
    assert!(!early.iter().any(fits));
    assert!(!late.iter().any(fits), "{late:?}");
}

/// The old entry is still on the stick under a different name. Its successor
/// was never part of the permanent delete, even if its timestamp is identical.
#[test]
fn a_stick_does_not_delete_the_successor_of_a_file() {
    let (room, w) = world("stick-delete", &[("b/x", "old")], a_stick);
    let path = room.at("b/x");
    let mut draft = w.engine.plan(1, &Ask::Delete(vec![path.clone()]));
    let question = draft.questions[0].id;
    assert_eq!(draft.plan.items[0].was.unwrap().id, 0);
    let when = fs::metadata(&path).unwrap().modified().unwrap();
    fs::rename(&path, room.at("b/shown")).unwrap();
    fs::write(&path, "new").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(when)
        .unwrap();
    draft.answer(&*w.lab, &[(question, Answer::Yes)]);
    let result = w.begin(draft, |_| Answer::Skip);
    assert!(
        has(&room, "new"),
        "{result:?}, {:?}",
        shown(&tree(room.path()))
    );
}

/// A whole copy on a stick has a hash in the journal. Another process
/// overwrites it in place without changing the length or the recorded time.
#[test]
fn a_whole_copy_on_a_stick_is_checked_again_after_a_question() {
    let (room, w) = world("stick-copy", &[("a/x", "one"), ("b/", "")], a_stick);
    let id = begin(&w, &copy(&room, &["a/x"], "b"), replace);
    files(&room, &[("b/x", "another")]);
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
        panic!("no question")
    };
    let safe = w.engine.job(id).unwrap().state[0].safe.unwrap();
    assert!(safe.id == 0 && safe.hash.is_some());
    let temp = room.at("b").join(temporary(id, 0).os());
    let when = fs::metadata(&temp).unwrap().modified().unwrap();
    fs::write(&temp, "bad").unwrap();
    fs::File::options()
        .write(true)
        .open(&temp)
        .unwrap()
        .set_modified(when)
        .unwrap();
    w.engine.answer(id, &[(q[0].id, Answer::Both)]).unwrap();
    let result = w.engine.run(id, &Unwatched, false);
    let report = w.engine.report(id);
    if report.as_ref().is_some_and(|r| r.done == 1) {
        assert_eq!(
            read(&room, "b/x (2)").as_deref(),
            Some("one"),
            "{result:?}, {report:?}, {:?}",
            shown(&seen(&room))
        );
    }
}
