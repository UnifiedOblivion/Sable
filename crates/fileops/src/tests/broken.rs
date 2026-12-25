//! B-2: a drive that is there and cannot read or write a file. That one has
//! failed and the job goes on. When one after the other fails, the job waits,
//! and nothing is read a second time that nobody has asked for.
use super::{found::*, world::*};
use crate::{job::*, lab::*, plan::*, run::*, sys::*};
use std::{fs, path::Path, sync::atomic::Ordering::*};

/// How many files in a row fail before the job waits.
const ROW: usize = 8;
/// What Windows says of a bad place on a drive, and also of one that has gone.
const BOTH: [u32; 5] = [1117, 31, 21, 121, 1167];
/// What it only says of a drive that is there.
const BAD: [u32; 7] = [23, 27, 29, 30, 1127, 1392, 1393];

fn broken(side: Side, code: u32) -> End {
    End::Failed(Trouble::Broken(side, code))
}
fn ends(r: &Result<Report, Trouble>) -> Vec<End> {
    let r = r.as_ref().expect("the job does not wait");
    r.ends.iter().map(|e| e.end.clone()).collect()
}
/// How often this was asked of a path with that in it.
fn asked(w: &World, call: Call, part: &str) -> usize {
    let log = w.lab.log().into_iter();
    log.filter(|l| l.call == call && l.at.to_string_lossy().contains(part))
        .count()
}
/// `a` is a drive of its own as well.
fn both_drives(room: &Room) -> Rules {
    Rules {
        volumes: vec![
            (room.at("a"), drive(3, Fs::Ntfs)),
            (room.at("b"), drive(2, Fs::Ntfs)),
        ],
        ..Rules::default()
    }
}
const THREE: [(&str, &str); 4] = [("a/1", "one"), ("a/2", "two"), ("a/3", "three"), ("b/", "")];
/// What is known of a copy that failed in the middle. Windows names neither of
/// the two files, but two of its numbers say what it was doing.
fn in_a_copy(code: u32) -> Side {
    match code {
        29 => Side::Write,
        30 => Side::Read,
        _ => Side::Either,
    }
}

#[test]
fn one_file_that_cannot_be_read_is_one_file() {
    for code in BOTH.into_iter().chain(BAD) {
        for drives in [two_drives, both_drives] {
            let (room, w) = world("bad-read", &THREE, |r| Rules {
                always: vec![(Call::Copy, r"a\2".into(), code)],
                ..drives(r)
            });
            let r = w.job(&copy(&room, &["a/1", "a/2", "a/3"], "b"), replace);
            let bad = broken(in_a_copy(code), code);
            assert_eq!(ends(&r), [End::Done, bad, End::Done]);
            assert!(read(&room, "b/1").is_some() && read(&room, "b/3").is_some());
            assert!(!room.at("b/2").exists() && read(&room, "a/2").is_some());
            assert_eq!(asked(&w, Call::Copy, r"a\2"), 1, "{code}");
            clean(&room).unwrap();
        }
    }
}
/// The side is another one where that is known, and nothing that was written of
/// it stays.
#[test]
fn one_file_that_cannot_be_written_is_one_file() {
    let all = [
        ("a/1", "one"),
        ("a/x/2", "two"),
        ("a/z", "last"),
        ("b/", ""),
    ];
    // The copy itself, its flush, and what is read back of it.
    for (call, moves) in [
        (Call::Copy, false),
        (Call::Flush, false),
        (Call::Copy, true),
        (Call::Read, true),
    ] {
        for code in [1117, 23] {
            let (room, w) = world("bad-write", &all, |r| Rules {
                always: vec![(call, r"b\a\x\.sable".into(), code)],
                ..two_drives(r)
            });
            let ask = if moves { moved } else { copy };
            let r = w.job(&ask(&room, &["a"], "b"), replace);
            let bad = ends(&r).into_iter().filter(|e| *e != End::Done);
            let bad: Vec<_> = bad.filter(|e| !matches!(e, End::Nothing)).collect();
            let side = [Side::Write, Side::Either][usize::from(call == Call::Copy)];
            assert_eq!(bad, [broken(side, code)], "{call:?} {code}: {r:?}");
            assert_eq!(read(&room, "a/x/2").as_deref(), Some("two"));
            assert!(!room.at("b/a/x/2").exists());
            assert!(read(&room, "b/a/1").is_some() && read(&room, "b/a/z").is_some());
            assert_eq!(room.at("a/1").exists(), !moves);
            clean(&room).unwrap();
        }
    }
}
/// A move whose source cannot be read whole leaves it, with all that is on it.
#[test]
fn a_source_that_cannot_be_read_stays() {
    for call in [Call::Copy, Call::Read] {
        for code in [1117, 23] {
            let (room, w) = world("bad-move", &THREE, |r| Rules {
                always: vec![(call, r"a\2".into(), code)],
                ..two_drives(r)
            });
            let r = w.job(&moved(&room, &["a/1", "a/2", "a/3"], "b"), replace);
            let side = [Side::Read, Side::Either][usize::from(call == Call::Copy)];
            assert_eq!(ends(&r), [End::Done, broken(side, code), End::Done]);
            assert_eq!(read(&room, "a/2").as_deref(), Some("two"));
            assert!(!room.at("a/1").exists() && !room.at("b/2").exists());
            clean(&room).unwrap();
        }
    }
}
/// What is not read or written as a whole: a name, and a file that goes.
#[test]
fn a_name_that_cannot_be_changed_is_one_name() {
    for (call, code) in [(Call::Rename, 1117), (Call::Rename, 1393), (Call::Open, 31)] {
        let rules = |r: &Room| Rules {
            always: vec![(call, r"a\2".into(), code)],
            ..plain_rules(r)
        };
        // The plan looks at them all, so only what comes after it fails.
        let (room, w) = world("bad-name", &THREE, plain_rules);
        let pairs = ["1", "2", "3"].map(|n| (room.at("a").join(n), name(&format!("{n}-new"))));
        let id = begin(&w, &Ask::Rename(pairs.to_vec()), replace);
        drop(w);
        let w = World::new(&room, rules(&room)).unwrap();
        let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) else {
            panic!("it waits")
        };
        let side = [Side::Read, Side::Write][usize::from(call == Call::Rename)];
        let ends: Vec<_> = ends.into_iter().map(|e| e.end).collect();
        assert_eq!(ends, [End::Done, broken(side, code), End::Done]);
        assert!(room.at("a/1-new").exists() && room.at("a/2").exists());
    }
}
/// A folder of a drive that is there, and cannot be opened.
#[test]
fn a_folder_that_cannot_be_read_is_one_folder() {
    let all = [
        ("a/1", "one"),
        ("a/d/2", "two"),
        ("a/z", "last"),
        ("b/", ""),
    ];
    for code in [1117, 1392] {
        for drives in [two_drives, both_drives] {
            let (room, w) = world("bad-folder", &all, drives);
            let id = begin(&w, &copy(&room, &["a"], "b"), replace);
            drop(w);
            let bad = Rules {
                always: vec![(Call::Folder, r"\a\d".into(), code)],
                ..drives(&room)
            };
            let w = World::new(&room, bad).unwrap();
            let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) else {
                panic!("it waits")
            };
            let failed = ends.iter().filter(|e| matches!(e.end, End::Failed(_)));
            let failed: Vec<_> = failed.map(|e| e.end.clone()).collect();
            assert_eq!(failed, [broken(Side::Read, code)]);
            assert!(read(&room, "b/a/1").is_some() && read(&room, "b/a/z").is_some());
        }
    }
}
/// The plan says it of the one file as well, and of a drive that has gone it
/// still says that.
#[test]
fn a_plan_tells_a_bad_place_from_a_drive_that_went() {
    for gone in [false, true] {
        let (room, w) = world("bad-plan", &THREE, |r| Rules {
            always: vec![(Call::Open, r"a\2".into(), 1117)],
            ..both_drives(r)
        });
        let ask = copy(&room, &["a/1", "a/2"], "b");
        if gone {
            w.lab.pull_out(drive(3, Fs::Ntfs).id)
        }
        let draft = w.engine.plan(1, &ask);
        let (_, plan) = w.engine.begin(draft).unwrap();
        let why: Vec<_> = plan.not.into_iter().map(|n| n.1.end).collect();
        if gone {
            // A path that is not there is all that is known of the first.
            assert_eq!(why.len(), 2);
            assert_eq!(plan.items.len(), 0);
            let gone = |e: &End| matches!(e, End::Failed(Trouble::Gone | Trouble::Missing));
            assert!(why.iter().all(gone), "{why:?}");
        } else {
            assert_eq!(why, [broken(Side::Read, 1117)]);
        }
    }
}
/// The names are given, and the drive does not say that it has kept them. It
/// is there, so nobody is sent to look for it.
#[test]
fn a_flush_that_fails_is_no_drive_that_went() {
    let (room, w) = world("bad-flush", &THREE, |r| Rules {
        always: vec![(Call::Flush, r"\a".into(), 1117)],
        ..plain_rules(r)
    });
    let ask = Ask::Rename(vec![(room.at("a/1"), name("new"))]);
    assert_eq!(w.job(&ask, replace).unwrap_err(), Trouble::Failing);
    drop(w);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    assert!(w.repair(replace).unwrap().iter().all(Report::all_done));
    assert!(room.at("a/new").exists());
}

// --- one after the other -------------------------------------------------

const MANY: usize = 20;
/// Three good files, and then so many that a drive cannot read.
fn many() -> Vec<(String, String)> {
    let good = (0..3).map(|n| (format!("a/{n}-good"), format!("good {n}")));
    let bad = (0..MANY).map(|n| (format!("a/bad-{n:02}"), format!("bad {n}")));
    good.chain(bad)
        .chain([("b/".into(), String::new())])
        .collect()
}
fn of_many(room: &Room) -> Vec<String> {
    let mut all: Vec<_> = tree(&room.at("a")).into_keys().collect();
    all.sort();
    all.into_iter().map(|n| format!("a/{n}")).collect()
}
fn with_many(what: &str, rules: impl Fn(&Room) -> Rules) -> (Room, World) {
    let all = many();
    let all: Vec<_> = all.iter().map(|(a, b)| (&**a, &**b)).collect();
    world(what, &all, rules)
}
fn ask_many(room: &Room, ask: fn(&Room, &[&str], &str) -> Ask) -> Ask {
    let all = of_many(room);
    ask(room, &all.iter().map(|a| &**a).collect::<Vec<_>>(), "b")
}
fn unreadable(room: &Room) -> Rules {
    Rules {
        always: vec![(Call::Copy, r"a\bad".into(), 1117)],
        ..two_drives(room)
    }
}
/// No file was read twice.
fn never_twice(w: &World) {
    let mut all: Vec<_> = w
        .lab
        .log()
        .into_iter()
        .filter(|l| l.call == Call::Copy)
        .collect();
    let count = all.len();
    all.sort_by(|a, b| a.at.cmp(&b.at));
    all.dedup_by(|a, b| a.at == b.at);
    assert_eq!(all.len(), count, "one was read twice");
}
#[test]
fn a_drive_that_fails_for_file_after_file_is_let_alone() {
    let (room, w) = with_many("row", unreadable);
    let id = begin(&w, &ask_many(&room, moved), replace);
    let bad = |w: &World| asked(w, Call::Copy, r"a\bad");
    // What is good of the same batch is done, and not left half way.
    for (tries, row) in [(1, ROW), (2, 2 * ROW)] {
        let r = w.engine.run(id, &Unwatched, tries > 1);
        assert_eq!(r, Outcome::Halted(Trouble::Failing));
        assert_eq!(bad(&w), row);
        assert!((0..3).all(|n| read(&room, &format!("b/{n}-good")).is_some()));
        assert!((0..3).all(|n| !room.at(&format!("a/{n}-good")).exists()));
        clean(&room).unwrap();
    }
    // The last four are too few to wait for.
    let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, true) else {
        panic!("it waits")
    };
    let end = broken(Side::Either, 1117);
    let failed = ends.iter().filter(|e| e.end == end);
    assert_eq!((failed.count(), bad(&w)), (MANY, MANY));
    never_twice(&w);
    assert!((0..MANY).all(|n| read(&room, &format!("a/bad-{n:02}")).is_some()));
    // The journal says the same to whoever asks later.
    drop(w);
    let w = World::new(&room, two_drives(&room)).unwrap();
    let rest = w.engine.report(id).unwrap().rest;
    let said = rest.iter().filter(|r| r.1.end == end);
    assert_eq!(said.count(), MANY);
}
/// Four are read at once, and those that have begun come to their end. None is
/// good here: one that ends later than the bad ones would begin the row anew.
#[test]
fn the_same_with_four_at_once() {
    let (room, w) = with_many("row-4", |r| Rules {
        threads: 4,
        always: vec![(Call::Copy, r"\a\".into(), 1117)],
        ..two_drives(r)
    });
    let r = w.job(&ask_many(&room, copy), replace);
    assert_eq!(r.unwrap_err(), Trouble::Failing);
    let bad = asked(&w, Call::Copy, r"\a\");
    assert!((ROW..ROW + 4).contains(&bad), "{bad}");
    never_twice(&w);
}
/// The next worker goes on by itself, and with the next files.
#[test]
fn a_new_worker_reads_nothing_twice() {
    // In a job that waits, and in one that is cut before it would.
    for bad in ["bad", "bad-0"] {
        let rules = |r: &Room| Rules {
            always: vec![(Call::Copy, format!(r"a\{bad}"), 1117)],
            ..two_drives(r)
        };
        let (room, w) = with_many("row-new", rules);
        let _ = w.job(&ask_many(&room, copy), replace);
        let of = |w: &World| -> Vec<_> {
            let all = w.lab.log().into_iter().filter(|l| l.call == Call::Copy);
            all.filter(|l| !l.ok).map(|l| l.at).collect()
        };
        let before = of(&w);
        assert_eq!(before.len(), ROW);
        drop(w);
        let w = World::new(&room, rules(&room)).unwrap();
        for id in w.engine.open_jobs() {
            w.engine.run(id, &Unwatched, true);
        }
        let after = of(&w);
        assert!(!after.is_empty() && after.iter().all(|a| !before.contains(a)));
    }
}
/// The user has had enough of it. What was not begun is not begun any more.
#[test]
fn cancel_ends_it_there() {
    struct Stop;
    impl Watch for Stop {
        fn stop(&self) -> bool {
            true
        }
    }
    let (room, w) = with_many("row-end", unreadable);
    let id = begin(&w, &ask_many(&room, moved), replace);
    let r = w.engine.run(id, &Unwatched, false);
    assert_eq!(r, Outcome::Halted(Trouble::Failing));
    let Outcome::Settled(ends) = w.engine.run(id, &Stop, true) else {
        panic!("it waits")
    };
    let count = |end: End| ends.iter().filter(|e| e.end == end).count();
    assert_eq!(count(End::Done), 3);
    assert_eq!(count(broken(Side::Either, 1117)), ROW);
    assert_eq!(count(End::Cancelled), MANY - ROW);
    assert_eq!(asked(&w, Call::Copy, r"a\bad"), ROW);
    clean(&room).unwrap();
}
/// One that goes well between them says that the drive is all right there.
#[test]
fn a_good_one_begins_the_row_anew() {
    let mut all: Vec<_> = (0..MANY)
        .map(|n| (format!("a/{n:02}-bad"), "bad".to_owned()))
        .collect();
    all.extend([5, 11, 17].map(|n| (format!("a/{n:02}-good"), "good".to_owned())));
    all.push(("b/".into(), String::new()));
    let all: Vec<_> = all.iter().map(|(a, b)| (&**a, &**b)).collect();
    let (room, w) = world("row-good", &all, |r| Rules {
        always: vec![(Call::Copy, "-bad".into(), 23)],
        ..two_drives(r)
    });
    let r = w.job(&ask_many(&room, copy), replace);
    let failed = ends(&r)
        .into_iter()
        .filter(|e| *e == broken(Side::Either, 23));
    assert_eq!(failed.count(), MANY);
}
/// Deleting reads nothing, and a drive can fail at it for just as long.
#[test]
fn deletes_wait_as_well_and_go_on() {
    let (room, w) = with_many("row-gone", |r| Rules {
        always: vec![(Call::Remove, r"a\bad".into(), 1117)],
        ..plain_rules(r)
    });
    let all = of_many(&room).iter().map(|a| room.at(a)).collect();
    let id = begin(&w, &Ask::Delete(all), |_| Answer::Yes);
    let bad = |w: &World| asked(w, Call::Remove, r"a\bad");
    let mut resumed = false;
    for row in [ROW, 2 * ROW] {
        let r = w.engine.run(id, &Unwatched, resumed);
        assert_eq!((r, bad(&w)), (Outcome::Halted(Trouble::Failing), row));
        resumed = true
    }
    // "Try again" was said by somebody who is there, so it goes on.
    let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, true) else {
        panic!("it waits")
    };
    let failed = ends.iter().filter(|e| e.end == broken(Side::Write, 1117));
    assert_eq!(failed.count(), MANY);
    assert!(!room.at("a/0-good").exists() && room.at("a/bad-19").exists());
}
/// Windows' engine gets up to 256 at once, and is stopped in between.
#[test]
fn so_does_what_windows_does_for_us() {
    let (room, w) = with_many("row-bin", |r| Rules {
        orders: vec![(r"a\bad".into(), 1117)],
        ..plain_rules(r)
    });
    let all: Vec<_> = of_many(&room).iter().map(|a| room.at(a)).collect();
    let id = begin(&w, &Ask::Recycle(all), replace);
    let bad = |w: &World| w.lab.bad_orders.load(SeqCst) as usize;
    let mut resumed = false;
    for row in [ROW, 2 * ROW] {
        let r = w.engine.run(id, &Unwatched, resumed);
        assert_eq!((r, bad(&w)), (Outcome::Halted(Trouble::Failing), row));
        resumed = true
    }
    let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, true) else {
        panic!("it waits")
    };
    let failed = ends.iter().filter(|e| e.end == broken(Side::Either, 1117));
    assert_eq!((failed.count(), bad(&w)), (MANY, MANY));
    assert_eq!(w.lab.in_bin().len(), 3);
}
/// The drive goes while its files fail: that is a drive that went, and what had
/// failed before is not held against it.
#[test]
fn a_drive_that_goes_meanwhile_is_waited_for() {
    let (room, w) = with_many("row-went", |r| Rules {
        always: vec![(Call::Copy, r"a\bad".into(), 1117)],
        ..both_drives(r)
    });
    let id = begin(&w, &ask_many(&room, copy), replace);
    w.lab.pull_out(drive(3, Fs::Ntfs).id);
    let r = w.engine.run(id, &Unwatched, false);
    assert_eq!(r, Outcome::Halted(Trouble::Gone));
}
/// It waits because its files fail, somebody pulls the drive out to look at it,
/// and says "Try again" before it is back, and then once more.
#[test]
fn a_drive_that_is_pulled_out_to_look_at_it() {
    let (room, w) = with_many("row-out", |r| Rules {
        always: vec![(Call::Copy, r"a\bad".into(), 1117)],
        ..both_drives(r)
    });
    let id = begin(&w, &ask_many(&room, moved), replace);
    let bad = |w: &World| asked(w, Call::Copy, r"a\bad");
    let r = w.engine.run(id, &Unwatched, false);
    assert_eq!(r, Outcome::Halted(Trouble::Failing));
    w.lab.pull_out(drive(3, Fs::Ntfs).id);
    let r = w.engine.run(id, &Unwatched, true);
    assert_eq!(r, Outcome::Halted(Trouble::Gone));
    w.lab.put_back();
    let r = w.engine.run(id, &Unwatched, true);
    assert_eq!((r, bad(&w)), (Outcome::Halted(Trouble::Failing), 2 * ROW));
    let r = w.engine.run(id, &Unwatched, true);
    assert!(matches!(r, Outcome::Settled(_)), "{r:?}");
    assert_eq!(bad(&w), MANY);
    never_twice(&w);
    assert!((0..MANY).all(|n| read(&room, &format!("a/bad-{n:02}")).is_some()));
}
/// One item of a job copies a file that another one replaces, and the first of
/// the two was not begun any more. So the file is not replaced either, for
/// without a bin nothing would have it then.
#[test]
fn a_file_that_is_still_to_be_copied_is_not_replaced() {
    let mut all = vec![
        ("a/d/d/O".to_owned(), "inner"),
        ("a/d/o".to_owned(), "outer"),
    ];
    all.extend((0..ROW).map(|n| (format!("c/bad-{n}"), "bad")));
    let all: Vec<_> = all.iter().map(|(a, b)| (&**a, *b)).collect();
    // Windows copies an encrypted file, and those come after our own.
    let (room, w) = world("row-both", &all, |r| Rules {
        always: vec![(Call::Copy, r"c\bad".into(), 1117)],
        marks: vec![(r.at("a/d/o"), 0x4000, 0)],
        ..no_bin(r)
    });
    let bad: Vec<_> = (0..ROW).map(|n| format!("c/bad-{n}")).collect();
    let mut from = vec!["a/d/d", "a/d/o"];
    from.extend(bad.iter().map(|b| &**b));
    let id = begin(&w, &copy(&room, &from, "a"), replace);
    let r = w.engine.run(id, &Unwatched, false);
    assert_eq!(r, Outcome::Halted(Trouble::Failing));
    assert_eq!(read(&room, "a/d/o").as_deref(), Some("outer"));
    assert!(!room.at("a/o").exists());
    // The one that Windows makes is not encrypted here, and the user is asked.
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, true) else {
        panic!("nothing is asked")
    };
    w.engine.answer(id, &[(q[0].id, Answer::Yes)]).unwrap();
    let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) else {
        panic!("it waits")
    };
    let failed = ends.iter().filter(|e| matches!(e.end, End::Failed(_)));
    assert_eq!(failed.count(), ROW, "{ends:?}");
    assert_eq!(read(&room, "a/o").as_deref(), Some("outer"));
    assert_eq!(read(&room, "a/d/o").as_deref(), Some("inner"));
    clean(&room).unwrap();
}

// --- the real calls ------------------------------------------------------

/// What Windows says of a copy that failed, and what it does not. A file that
/// could not even be opened: which of the two. In the middle it always says that
/// it was writing, also when it could not read, so nobody is told a side then. A
/// part that somebody has locked is the one way to make a real read fail
/// without a bad drive.
#[test]
fn windows_only_says_which_file_could_not_be_opened() {
    use crate::guard::{Guard, Will};
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    windows_core::link!("kernel32.dll" "system" fn LockFile(file: *mut core::ffi::c_void, low: u32, high: u32, size: u32, more: u32) -> i32);
    let room = Room::new("bad-side");
    files(&room, &[("a/1", "0123456789"), ("b/", "")]);
    let sys = crate::real::Real::new(Guard::only(room.path()).unwrap());
    let (a, b) = (
        sys.folder(&room.at("a"), Will::Read).unwrap(),
        sys.folder(&room.at("b"), Will::Change).unwrap(),
    );
    let lock = |at: &Path| {
        let file = fs::OpenOptions::new().read(true).write(true).open(at);
        let file = file.unwrap();
        assert_ne!(unsafe { LockFile(file.as_raw_handle(), 0, 0, 5, 0) }, 0);
        file
    };
    let copy = || sys.copy((&a, &name("1")), (&b, &name("1")), &|_| true);
    let held = lock(&room.at("a/1"));
    let r = copy();
    drop(held);
    assert_eq!(r, Err(Fault::new(Call::Copy, 33)));
    let _ = fs::remove_file(room.at("b/1"));
    let alone = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(room.at("a/1"))
        .unwrap();
    let r = copy();
    drop(alone);
    assert_eq!(r, Err(Fault::new(Call::Read, 32)));
    copy().unwrap();
    assert_eq!(copy(), Err(Fault::new(Call::Write, 80)));
}
