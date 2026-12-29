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

/// A folder dropped into itself is still a source. Neither a move nor
/// a copy can replace its contents, but a new name there is fine.
#[test]
fn a_selected_destination_protects_its_contents_from_replace() {
    let all = [("a/x", "new"), ("a/d/x", "old"), ("a/y", "other")];
    for moving in [true, false] {
        let (room, w) = world("selected-destination", &all, no_bin);
        let request = if moving { moved } else { copy };
        let ask = request(&room, &["a/x", "a/d", "a/y"], "a/d/");
        let report = w.job(&ask, replace).unwrap();
        assert!(
            report
                .not
                .iter()
                .any(|(_, e)| e.end == End::Failed(Trouble::Itself)),
            "{report:?}"
        );
        assert!(
            report
                .not
                .iter()
                .any(|(_, e)| e.end == End::Failed(Trouble::Needed)),
            "{report:?}"
        );
        assert_eq!(fs::read_to_string(room.at("a/x")).unwrap(), "new");
        assert_eq!(fs::read_to_string(room.at("a/d/x")).unwrap(), "old");
        assert_eq!(fs::read_to_string(room.at("a/d/y")).unwrap(), "other");
        assert_eq!(room.at("a/y").exists(), !moving);
        clean(&room).unwrap();
    }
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

fn same_time_as(room: &Room, file: &str, other: &std::path::Path) {
    let when = fs::metadata(other).unwrap().modified().unwrap();
    fs::File::options()
        .write(true)
        .open(room.at(file))
        .unwrap()
        .set_modified(when)
        .unwrap();
}

/// The question can also come before the plan is written.
#[test]
fn early_replace_on_a_stick_checks_the_identity_shown() {
    let files = [("a/x", "one"), ("b/x", "two")];
    let (room, w) = world("early-id", &files, |r| Rules {
        bin: BinIs::Off,
        ..a_stick(r)
    });
    let mut draft = w.engine.plan(1, &copy(&room, &["a/x"], "b"));
    let q = draft.questions[0].clone();
    assert!(q.answers.contains(&Answer::Replace));
    let shown = room.at("b/shown");
    fs::rename(room.at("b/x"), &shown).unwrap();
    fs::write(room.at("b/x"), "alt").unwrap();
    same_time_as(&room, "b/x", &shown);
    draft.answer(&*w.lab, &[(q.id, Answer::Replace)]);
    let result = w.begin(draft, |_| Answer::Skip);
    assert!(has(&room, "alt"), "{result:?}, {:?}", seen(&room));
}

/// A cut while a clash waits. The complete temporary file is moved away.
/// The unrelated file under the final name has the same length and date.
#[test]
fn recovery_checks_the_final_name_on_a_stick_too() {
    let (room, w) = world("final-id", &[("a/x", "one"), ("b/", "")], a_stick);
    let id = begin(&w, &copy(&room, &["a/x"], "b"), replace);
    files(&room, &[("b/x", "bad")]);
    let result = w.engine.run(id, &Unwatched, false);
    assert!(matches!(result, Outcome::Waiting(_)));
    let safe = w.engine.job(id).unwrap().state[0].safe.unwrap();
    assert!(safe.id == 0 && safe.hash.is_some());
    drop(w);
    let temp = room.at("b").join(temporary(id, 0).os());
    same_time_as(&room, "b/x", &temp);
    fs::rename(temp, room.at("b/elsewhere")).unwrap();
    let w = World::new(&room, a_stick(&room)).unwrap();
    let result = w.engine.run(id, &Unwatched, true);
    let told = w.engine.report(id);
    assert!(
        !told.is_some_and(|r| r.done == 1) || read(&room, "b/x").as_deref() == Some("one"),
        "{result:?}, {:?}",
        seen(&room)
    );
}

/// The new limit leaves out a selected source before it becomes an item.
/// The first folder still has a file which would replace that source.
#[test]
fn a_copy_left_out_by_the_drive_limit_also_keeps_its_source() {
    let all = [("a/d/d/o", "inner"), ("a/d/o", "outer")];
    let (room, w) = world("limit-copy", &all, |r| Rules {
        always: vec![(Call::Open, r"wait\bad".into(), 1117)],
        ..no_bin(r)
    });
    let names: Vec<_> = (0..IN_A_ROW).map(|n| format!("wait/bad-{n}")).collect();
    let mut from = vec!["a/d/d"];
    for name in &names {
        files(&room, &[(name, "bad")]);
        from.push(name);
    }
    from.push("a/d/o");
    let result = w.job(&copy(&room, &from, "a"), replace).unwrap();
    let missed = result.not.iter().find(|(p, _)| p.ends_with("a/d/o"));
    assert_eq!(missed.unwrap().1.end, End::Failed(Trouble::Failing));
    assert!(has(&room, "outer"), "{result:?}, {:?}", seen(&room));
}

#[test]
fn the_drive_limit_also_applies_inside_one_selected_folder() {
    let (room, w) = world("bad-folder", &[("b/", "")], |r| Rules {
        always: vec![(Call::Open, r"a\bad".into(), 1117)],
        ..two_drives(r)
    });
    for n in 0..IN_A_ROW + 4 {
        files(&room, &[(&format!("a/bad-{n}"), "bad")]);
    }
    let _ = w.engine.plan(1, &copy(&room, &["a"], "b"));
    let log = w.lab.log();
    let failed = log.iter().filter(|l| {
        l.call == Call::Open && !l.ok && l.at.parent().is_some_and(|p| p.ends_with("a"))
    });
    assert_eq!(failed.count(), IN_A_ROW as usize);
}

/// What cannot be read cannot be recognized when the answer comes back.
#[test]
fn an_unreadable_file_does_not_keep_offering_a_useless_replace() {
    let (room, w) = world("no-hash", &[("a/x", "one"), ("b/", "")], |r| Rules {
        always: vec![(Call::Read, r"b\x".into(), 5)],
        ..a_stick(r)
    });
    let id = begin(&w, &copy(&room, &["a/x"], "b"), replace);
    files(&room, &[("b/x", "old")]);
    for _ in 0..3 {
        let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
            return;
        };
        if !q[0].answers.contains(&Answer::Replace) {
            return;
        }
        w.engine.answer(id, &[(q[0].id, Answer::Replace)]).unwrap();
    }
    panic!("the same file still offers Replace every time");
}

/// A stranger created this directory while the worker was gone. Even an
/// empty one can have data of its own in a named stream.
#[test]
fn a_found_folder_does_not_get_its_stream_overwritten() {
    let setup = |stop| {
        let (room, w) = world("found-stream", &[("a/d/", ""), ("b/", "")], |r| Rules {
            stop,
            ..two_drives(r)
        });
        fs::write(room.at("a/d:side"), "longer").unwrap();
        let id = begin(&w, &copy(&room, &["a/d"], "b"), replace);
        w.engine.run(id, &Unwatched, false);
        (room, w, id)
    };
    let n = {
        let (_room, w, _) = setup(None);
        let log = w.lab.log();
        log.iter().find(|l| l.call == Call::MakeFolder).unwrap().n
    };
    let (room, w, id) = setup(Some(Stop::Before(n)));
    assert!(w.lab.stopped() && !room.at("b/d").exists());
    drop(w);
    fs::create_dir(room.at("b/d")).unwrap();
    fs::write(room.at("b/d:side"), "long").unwrap();
    let w = World::new(&room, two_drives(&room)).unwrap();
    let result = w.engine.run(id, &Unwatched, true);
    assert_eq!(
        read(&room, "b/d:side").as_deref(),
        Some("long"),
        "{result:?}"
    );
}

/// Cancel arrives during the last open of an empty folder, before removal.
#[test]
fn cancel_while_opening_a_folder_for_permanent_delete() {
    let setup = |when| {
        let stop = Arc::new(AtomicBool::new(false));
        let (room, w) = world("cancel-folder", &[("a/d/", "")], |r| {
            let stop = stop.clone();
            Rules {
                hook: Some(Box::new(move |n, call, _| {
                    if n == when && call == Call::Open {
                        stop.store(true, SeqCst);
                    }
                })),
                ..no_bin(r)
            }
        });
        let id = begin(&w, &Ask::Delete(vec![room.at("a/d")]), |_| Answer::Yes);
        let result = w.engine.run(id, &Cancel(stop.clone()), false);
        (room, w, stop.load(SeqCst), result)
    };
    let n = {
        let (room, w, _, _) = setup(0);
        assert!(!room.at("a/d").exists());
        let log = w.lab.log();
        log.iter()
            .rfind(|l| l.call == Call::Open && l.at.ends_with("a/d"))
            .unwrap()
            .n
    };
    let (room, _w, heard, result) = setup(n);
    assert!(heard);
    assert!(room.at("a/d").is_dir(), "{result:?}");
}

/// Recovery asks if it should stop, and only then flushes the journal.
/// The user can still cancel while the disk is busy with that flush.
#[test]
fn cancel_in_the_last_flush_before_recovery_removes_the_source() {
    let all = [("a/x", "unique"), ("b/", "")];
    let at = {
        let (room, w) = world("remove-at", &all, two_drives);
        w.job(&moved(&room, &["a/x"], "b"), replace).unwrap();
        let log = w.lab.log();
        log.iter()
            .find(|l| l.call == Call::Remove && ends_with(&l.at, r"a\x"))
            .unwrap()
            .n
    };
    let repair = |when| {
        let (room, w) = world("flush-cancel", &all, |r| Rules {
            list: Some((at, None)),
            ..two_drives(r)
        });
        let id = begin(&w, &moved(&room, &["a/x"], "b"), replace);
        assert_eq!(
            w.engine.run(id, &Unwatched, false),
            Outcome::Halted(Trouble::Never)
        );
        drop(w);
        let stop = Arc::new(AtomicBool::new(false));
        let heard = stop.clone();
        let rules = Rules {
            hook: Some(Box::new(move |n, call, path| {
                if n == when && call == Call::Flush && path.ends_with("journal") {
                    heard.store(true, SeqCst)
                }
            })),
            ..two_drives(&room)
        };
        let w = World::new(&room, rules).unwrap();
        let result = w.engine.run(id, &Cancel(stop.clone()), true);
        (room, w, stop.load(SeqCst), result)
    };
    let last = {
        let (_room, w, _, _) = repair(0);
        let log = w.lab.log();
        log.iter()
            .take_while(|l| l.call != Call::Remove)
            .filter(|l| l.call == Call::Flush && l.at.ends_with("journal"))
            .map(|l| l.n)
            .max()
            .unwrap()
    };
    let (room, _w, heard, result) = repair(last);
    assert!(heard);
    assert_eq!(read(&room, "a/x").as_deref(), Some("unique"), "{result:?}");
}

/// The bin was emptied after a deletion. Ctrl+Z says so once, and then takes
/// back what was done before that.
#[test]
fn a_step_that_can_never_be_taken_back_lets_the_one_before_through() {
    let (room, w) = world("spent", &[("a/x", "one"), ("a/y", "two")], plain_rules);
    let named = Ask::Rename(vec![(room.at("a/x"), name("z"))]);
    let named = w.job(&named, replace).unwrap().id;
    let gone = Ask::Recycle(vec![room.at("a/y")]);
    let gone = w.job(&gone, replace).unwrap().id;
    let next = || w.engine.past().into_iter().find(|p| p.can && !p.undone);
    // Something in the way can go away again: it stays the next step.
    files(&room, &[("a/y", "in the way")]);
    assert!(w.turn(gone, Kind::Undo).is_err());
    assert_eq!(next().unwrap().id, gone);
    fs::remove_file(room.at("a/y")).unwrap();
    for (_, place) in w.lab.in_bin() {
        fs::remove_file(place).unwrap()
    }
    let why = w.turn(gone, Kind::Undo).unwrap_err();
    assert_eq!(why[0].1, Trouble::NotInBin);
    assert_eq!(next().unwrap().id, named);
    assert!(w.turn(named, Kind::Undo).unwrap().all_done());
    assert_eq!(read(&room, "a/x").as_deref(), Some("one"));
}

/// A file other than the safe one was put at its temporary name.
#[test]
fn recovery_does_not_remove_a_stranger_with_a_different_id() {
    let (room, w) = world("temp-id", &[("a/x", "one"), ("b/", "")], two_drives);
    let id = begin(&w, &copy(&room, &["a/x"], "b"), replace);
    files(&room, &[("b/x", "taken")]);
    let result = w.engine.run(id, &Unwatched, false);
    assert!(matches!(result, Outcome::Waiting(_)));
    assert_ne!(w.engine.job(id).unwrap().state[0].safe.unwrap().id, 0);
    drop(w);
    let temp = room.at("b").join(temporary(id, 0).os());
    fs::rename(&temp, room.at("b/elsewhere")).unwrap();
    fs::write(&temp, "stranger").unwrap();
    let w = World::new(&room, two_drives(&room)).unwrap();
    let result = w.engine.run(id, &Unwatched, true);
    assert!(has(&room, "stranger"), "{result:?}, {:?}", seen(&room));
}
