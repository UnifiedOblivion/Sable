//! A third review: what the repairs of the second one and the new kinds of job
//! do to somebody's files. Each says what should be so.
use super::{found::*, world::*};
use crate::{guard::Will, job::*, lab::*, plan::*, run::*, sys::*};
use std::{fs, sync::Mutex, time::*};

const BIN: &str = "$Recycle.Bin/S-1-5-21-0-0-0-1";
fn thrown(room: &Room, drive: &str, all: &[(&str, &str, &str)]) {
    for (id, from, content) in all {
        let top = id.split('/').next().unwrap();
        let (r, i) = (
            format!("{drive}{BIN}/$R{id}"),
            format!("{drive}{BIN}/$I{top}"),
        );
        files(room, &[(&r, content), (&i, from)])
    }
}
fn lies(room: &Room, drive: &str, id: &str) -> std::path::PathBuf {
    room.at(&format!("{drive}{BIN}/$R{id}").replace('/', r"\"))
}

/// `C:\d\d` and `C:\d\o` to `C:\`, where only an administrator may write, and
/// everybody below it. What an administrator is asked for comes after all else,
/// so nothing else of that job may replace a file that it still has to copy.
/// Nothing does: all of the job is asked for, and what is replaces nothing.
#[test]
fn nothing_is_replaced_where_an_administrator_is_asked_for() {
    let all = [("a/d/d/o", "inner"), ("a/d/o", "outer")];
    for (moving, windows) in [(false, true), (false, false), (true, true), (true, false)] {
        for answer in [replace, both] {
            let (room, w) = world("t3-root", &all, |r| Rules {
                protected: vec![r.at("a")],
                open: vec![r.at("a/d")],
                windows,
                ..no_bin(r)
            });
            let before = contents(&seen(&room));
            let ask = if moving { moved } else { copy };
            let ask = ask(&room, &["a/d/d", "a/d/o"], "a");
            let draft = w.engine.plan(1, &ask);
            let items = &draft.plan.items;
            assert_eq!(items.len(), 2);
            assert!(items.iter().all(|i| i.writer == Writer::Asking));
            let can = |q: &Question| q.answers.contains(&Answer::Replace);
            assert!(!draft.questions.is_empty() && !draft.questions.iter().any(can));
            let r = w.job(&ask, answer).unwrap();
            nothing_lost(&[], &room, &before).unwrap();
            assert_eq!(read(&room, "a/o").as_deref(), Some("outer"), "{r:?}");
            // Nobody can be asked for the way back, so nothing of it is tried.
            assert!(w.engine.undo(2, r.id).is_err());
        }
    }
}
/// Undo of "restore" when the bin has no room for it any more. B10: that is
/// "no bin", and nothing older is pushed out for it.
#[test]
fn undo_of_a_restore_asks_when_the_bin_is_too_small() {
    let room = Room::new("t3-small");
    files(&room, &[("a/", "")]);
    thrown(&room, "", &[("1.txt", "a/one.txt", "a large file")]);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let r = w
        .job(&Ask::Restore(vec![lies(&room, "", "1.txt")]), replace)
        .unwrap();
    drop(w);
    let small = Rules {
        bin: BinIs::Pretend(3),
        ..Rules::default()
    };
    let w = World::new(&room, small).unwrap();
    // What the ordinary way to the bin says of the same file.
    let plain = w.engine.plan(1, &Ask::Recycle(vec![room.at("a/one.txt")]));
    assert_eq!(plain.questions[0].clash, Clash::NoBin);
    match w.engine.undo(2, r.id) {
        Err(_) => {}
        Ok(draft) => assert!(!draft.questions.is_empty(), "it goes there without a word"),
    }
}
/// The same for Redo of a Replace: the old file gives way again.
#[test]
fn redo_of_a_replace_asks_when_the_bin_is_too_small() {
    let all = [("a/1", "new"), ("b/1", "an old and large file")];
    let (room, w) = world("t3-redo", &all, plain_rules);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    w.turn(r.id, Kind::Undo).unwrap();
    drop(w);
    let small = Rules {
        bin: BinIs::Pretend(5),
        ..Rules::default()
    };
    let w = World::new(&room, small).unwrap();
    match w.engine.redo(2, r.id) {
        Err(_) => {}
        Ok(draft) => assert!(!draft.questions.is_empty(), "it goes there without a word"),
    }
}

fn small(free: u64) -> Rules {
    Rules {
        bin: BinIs::Pretend(free),
        ..Rules::default()
    }
}
/// What was restored in place of another file goes for good after a yes, and the
/// other one comes back. After a no nothing has happened.
#[test]
fn a_yes_to_undo_of_a_restore_without_room() {
    let make = || {
        let room = Room::new("t3-yes");
        files(&room, &[("a/one.txt", "newer")]);
        let all = [("1.txt", "a/one.txt", "one"), ("2.txt", "a/two.txt", "2")];
        thrown(&room, "", &all);
        let w = World::new(&room, plain_rules(&room)).unwrap();
        let what = ["1.txt", "2.txt"].map(|n| lies(&room, "", n));
        let r = w.job(&Ask::Restore(what.into()), replace).unwrap();
        assert!(r.all_done());
        drop(w);
        // Room for one of them.
        let w = World::new(&room, small(2)).unwrap();
        (room, w, r.id)
    };
    let (room, w, id) = make();
    let draft = w.engine.undo(2, id).unwrap();
    let asked: Vec<_> = draft.questions.iter().map(|q| &q.from).collect();
    assert_eq!(asked, [&room.at(r"a\one.txt")]);
    let undone = w.turn(id, Kind::Undo).unwrap();
    assert!(undone.all_done(), "{undone:#?}");
    assert_eq!(shown(&seen(&room)), ["a/", "a/one.txt=newer"]);
    let bin = w.lab.in_bin();
    assert_eq!(bin.len(), 1, "{bin:?}");
    assert!(!has(&room, "one"), "that is what the yes was for");
    // It is gone, and the other one could be done again: all or nothing.
    let not = w.turn(id, Kind::Redo).unwrap_err();
    assert_eq!(not, [(room.at(r"a\one.txt"), Trouble::NotInBin)]);
    clean(&room).unwrap();

    let (room, w, id) = make();
    let before = shown(&tree(room.path()));
    let mut draft = w.engine.undo(2, id).unwrap();
    let no = [(draft.questions[0].id, Answer::Skip)];
    draft.answer(&*w.lab, &no);
    let (id, _) = w.engine.begin(draft).unwrap();
    let r = w.engine.run(id, &Unwatched, false);
    assert!(matches!(r, Outcome::Settled(_)), "{r:?}");
    assert_eq!(read(&room, "a/one.txt").as_deref(), Some("one"));
    let still = before
        .iter()
        .filter(|l| l.contains("one") || l.contains("newer"));
    let now = shown(&tree(room.path()));
    assert!(still.into_iter().all(|l| now.contains(l)), "{now:?}")
}
/// A folder counts with all that was put into it since it was restored.
#[test]
fn a_restored_folder_that_has_grown() {
    let room = Room::new("t3-grown");
    thrown(&room, "", &[("1/in.txt", "a/d", "in")]);
    files(&room, &[("a/", "")]);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let what = vec![lies(&room, "", "1")];
    let r = w.job(&Ask::Restore(what), replace).unwrap();
    drop(w);
    let asks = |free| {
        let w = World::new(&room, small(free)).unwrap();
        let draft = w.engine.undo(2, r.id).unwrap();
        draft.questions.iter().any(|q| q.clash == Clash::NoBin)
    };
    assert!(asks(1) && !asks(2));
    files(&room, &[("a/d/more/new.txt", "a new and large one")]);
    assert!(asks(2) && asks(20) && !asks(21));
    // And with a yes all of it goes, as nothing of it can come back.
    let w = World::new(&room, small(2)).unwrap();
    let undone = w.turn(r.id, Kind::Undo).unwrap();
    assert!(undone.all_done(), "{undone:#?}");
    assert_eq!(shown(&seen(&room)), ["a/"]);
    let not = w.turn(r.id, Kind::Redo).unwrap_err();
    assert_eq!(not, [(room.at(r"a\d"), Trouble::NotInBin)])
}
/// A folder that came out of the bin, and a file that had gone out of it before
/// and came back into it.
fn a_file_in_its_folder() -> (Room, JobId) {
    let room = Room::new("t3-nested");
    thrown(
        &room,
        "",
        &[
            ("2/in.txt", "a/d", "in d"),
            ("1.txt", "a/d/new.txt", "deep"),
        ],
    );
    files(&room, &[("a/", "")]);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let what = ["2", "1.txt"].map(|n| lies(&room, "", n));
    let r = w.job(&Ask::Restore(what.into()), replace).unwrap();
    assert!(r.all_done(), "{r:?}");
    drop(w);
    (room, r.id)
}
/// Both go back into the bin, one after the other. Whatever fails on the way:
/// what is said to stay is there, so the folder does not go without a file that
/// could not.
#[test]
fn a_folder_stays_with_what_could_not_leave_it() {
    let mut stayed = 0;
    for n in 1.. {
        let (room, id) = a_file_in_its_folder();
        let rules = Rules {
            fail: Some((n, 32)),
            ..Rules::default()
        };
        let Ok(w) = World::new(&room, rules) else {
            continue;
        };
        let calls = w.lab.count();
        let r = w.turn(id, Kind::Undo);
        if w.lab.count() < n {
            assert!(calls > 0 && stayed > 0, "{stayed}");
            break;
        }
        let Ok(r) = r else { continue };
        let job = w.engine.job(r.id).unwrap();
        for (item, end) in job.plan.items.iter().zip(&r.ends) {
            if let (End::Failed(why), Act::Recycle) = (&end.end, item.act) {
                let at = item.path(&job.plan.folders);
                assert!(at.exists(), "{n}: {at:?} went, {r:#?}");
                stayed += usize::from(*why == Trouble::NotEmpty)
            }
        }
    }
}
/// They count together, and once. Without room for both, the question is about
/// the folder with all that is in it.
#[test]
fn a_folder_and_a_file_in_it_count_once() {
    let (room, id) = a_file_in_its_folder();
    let w = World::new(&room, small(8)).unwrap();
    assert!(w.engine.undo(2, id).unwrap().questions.is_empty());
    drop(w);
    let w = World::new(&room, small(7)).unwrap();
    let asked = w.engine.undo(2, id).unwrap().questions;
    let about: Vec<_> = asked.iter().map(|q| (&q.clash, &q.from)).collect();
    assert_eq!(about, [(&Clash::NoBin, &room.at(r"a\d"))]);
    let undone = w.turn(id, Kind::Undo).unwrap();
    assert!(undone.all_done(), "{undone:#?}");
    assert_eq!(shown(&seen(&room)), ["a/"]);
    assert!(w.lab.in_bin().is_empty())
}
/// With a yes, the old file of a Replace that is done again goes for good, and
/// not before the new one is there.
#[test]
fn a_yes_to_redo_of_a_replace_without_room() {
    let all = [("a/1", "new"), ("b/1", "an old and large file")];
    let (room, w) = world("t3-again", &all, plain_rules);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    w.turn(r.id, Kind::Undo).unwrap();
    drop(w);
    let w = World::new(&room, small(5)).unwrap();
    let draft = w.engine.redo(2, r.id).unwrap();
    let q = &draft.questions[0];
    assert_eq!(
        (&q.clash, q.to.as_ref()),
        (&Clash::NoBin, Some(&room.at(r"b\1")))
    );
    let again = w.turn(r.id, Kind::Redo).unwrap();
    assert!(again.all_done(), "{again:#?}");
    assert_eq!(read(&room, "b/1").as_deref(), Some("new"));
    assert!(!has(&room, "an old and large file"));
    let not = w.turn(r.id, Kind::Undo).unwrap_err();
    assert_eq!(not[0].1, Trouble::NotInBin);
    clean(&room).unwrap()
}

/// The bin is being emptied, by a yes, and somebody takes a Replace back. Its
/// old file is on its way out for good, so nothing may be changed.
#[test]
fn undo_hears_that_the_bin_is_being_emptied() {
    let all = [("a/1", "new"), ("b/1", "old")];
    let (room, w) = world("t3-emptied", &all, plain_rules);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    let empty = begin(&w, &Ask::EmptyBin(None), replace);
    let undo = w.engine.undo(7, r.id).map_err(|_| ());
    let Ok(draft) = undo else { return };
    let (id, _) = w.engine.begin(draft).unwrap();
    // One thread each: the bin is emptied while the new file leaves.
    assert!(matches!(
        w.engine.run(empty, &Unwatched, false),
        Outcome::Settled(_)
    ));
    let r = w.engine.run(id, &Unwatched, false);
    panic!(
        "it began, and ended with {r:?}; b/1 is {:?}",
        read(&room, "b/1")
    )
}

/// The source of a move into a protected folder lies in the bin, and nobody
/// has compared it since the power went. The bin is emptied.
#[test]
fn the_source_of_an_unproven_move_stays_in_the_bin() {
    let all = [("a/1", "one"), ("b/", "")];
    let rules = |r: &Room| Rules {
        protected: vec![r.at("b")],
        windows: true,
        ..two_drives(r)
    };
    // How far it is when the source has just gone.
    let (room, w) = world("t3-source", &all, rules);
    assert!(w
        .job(&moved(&room, &["a/1"], "b"), replace)
        .unwrap()
        .all_done());
    let log = w.lab.log();
    let last = log.iter().rfind(|l| l.call == Call::Shell).unwrap().n;
    drop((room, w));
    let mut bad = vec![];
    for after in 0..6 {
        let (room, w) = world("t3-source", &all, |r| Rules {
            stop: Some(Stop::After(last + after)),
            ..rules(r)
        });
        let _ = w.job(&moved(&room, &["a/1"], "b"), replace);
        drop(w);
        // The power has taken a part of what nobody could flush.
        fs::write(room.at("b/1"), "o\0\0").unwrap();
        // The drive of the target is not there when the next worker looks.
        let w = World::new(&room, rules(&room)).unwrap();
        let Some(id) = w.engine.open_jobs().pop() else {
            continue;
        };
        w.lab.pull_out(drive(2, Fs::Ntfs).id);
        let halted = w.engine.run(id, &Unwatched, true);
        if !matches!(halted, Outcome::Halted(_)) {
            continue;
        }
        let was = w.lab.in_bin().len();
        w.lab.put_back();
        // Only the bin of the first drive.
        let r = w.job(&Ask::EmptyBin(Some(room.at("a"))), replace).unwrap();
        if was == 1 && w.lab.in_bin().is_empty() {
            let end = w.engine.run(id, &Unwatched, true);
            bad.push(format!(
                "+{after}: {r:?}\n{end:?}\n{:?}",
                shown(&seen(&room))
            ))
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n---\n"))
}

/// One note that cannot be read just now. It is still in the bin, and the user
/// hears that.
#[test]
fn what_could_not_be_read_in_the_bin_is_said() {
    let room = Room::new("t3-note");
    thrown(
        &room,
        "",
        &[("1.txt", "a/one", "one"), ("2.txt", "a/two", "two")],
    );
    let w = World::new(
        &room,
        Rules {
            always: vec![(Call::Open, "$I2.txt".into(), 32)],
            ..Rules::default()
        },
    )
    .unwrap();
    let r = w.job(&Ask::EmptyBin(None), replace).unwrap();
    let report = w.engine.report(r.id).unwrap();
    assert_eq!(w.lab.in_bin().len(), 1);
    assert!(!report.rest.is_empty(), "{report:?}");
    // By its place in the bin, and the reason is not that it has no note.
    let (at, ended) = &report.rest[0];
    assert_eq!(*at, lies(&room, "", "2.txt"));
    let busy = matches!(ended.end, End::Failed(Trouble::Busy(_)));
    assert!(busy, "{report:?}")
}

/// The bin of one drive is a link to that of another. The question was about
/// the first.
#[test]
fn a_link_to_the_bin_of_another_drive() {
    let room = Room::new("t3-other");
    files(&room, &[("$Recycle.Bin/", ""), ("b/", "")]);
    thrown(&room, "b/", &[("4.txt", "b/four.txt", "four")]);
    junction(
        &room.at(&BIN.replace('/', r"\")),
        &room.at(&format!("b/{BIN}").replace('/', r"\")),
    );
    let w = World::new(&room, two_drives(&room)).unwrap();
    let r = w.job(&Ask::EmptyBin(Some(room.at("a"))), replace).unwrap();
    assert!(read(&room, &format!("b/{BIN}/$R4.txt")).is_some(), "{r:?}")
}

/// Nothing comes back, and nothing is left of the way there.
#[test]
fn no_empty_folders_when_nothing_came_back() {
    let room = Room::new("t3-folders");
    thrown(&room, "", &[("1.txt", "gone/deep/one.txt", "one")]);
    let w = World::new(
        &room,
        Rules {
            always: vec![(Call::Shell, String::new(), 32)],
            ..Rules::default()
        },
    )
    .unwrap();
    let r = w
        .job(&Ask::Restore(vec![lies(&room, "", "1.txt")]), replace)
        .unwrap();
    assert!(!r.all_done());
    assert_eq!(shown(&seen(&room)), [""; 0], "{r:?}")
}
/// The folder it was in is a link to another one now.
#[test]
fn a_folder_that_is_a_link_now() {
    let room = Room::new("t3-link");
    files(&room, &[("c/", "")]);
    junction(&room.at("a"), &room.at("c"));
    thrown(&room, "", &[("1.txt", "a/one.txt", "one")]);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let r = w
        .job(&Ask::Restore(vec![lies(&room, "", "1.txt")]), replace)
        .unwrap();
    let report = w.engine.report(r.id).unwrap();
    let elsewhere = read(&room, "c/one.txt").is_some();
    assert!(!elsewhere || !report.rest.is_empty(), "{report:?} {r:?}");
    // In full, as its name alone says nothing. And that is no trouble.
    let at = room.at(r"c\one.txt");
    assert_eq!(r.ends[0].notes, [Note::Elsewhere(at)]);
    assert!(r.ends[0].well())
}

struct Stops(Instant, u64, Mutex<bool>);
impl Watch for Stops {
    fn stop(&self) -> bool {
        self.0.elapsed() > Duration::from_millis(self.1)
    }
    fn waits(&self) {
        *self.2.lock().unwrap() = true
    }
}
/// The user says stop while the job waits for its turn in Windows' engine.
/// Nothing has begun, so nothing begins.
#[test]
fn stop_is_heard_while_a_job_waits_for_its_turn() {
    let (room, w) = world("t3-turn", &[("a/1", "one")], from_a_server);
    let id = begin(&w, &Ask::Rename(vec![(room.at("a/1"), name("2"))]), replace);
    let turn = platform_win::turn::Turn::take(|| true).unwrap();
    std::thread::scope(|s| {
        let job = s.spawn(|| {
            let watch = Stops(Instant::now(), 400, Mutex::default());
            let begun = Instant::now();
            let r = w.engine.run(id, &watch, false);
            let waited = *watch.2.lock().unwrap();
            (r, begun.elapsed(), waited)
        });
        std::thread::sleep(Duration::from_millis(1500));
        let still = !job.is_finished();
        drop(turn);
        let (r, took, waited) = job.join().unwrap();
        assert!(waited);
        assert!(
            !still && read(&room, "a/1").is_some(),
            "stopped at 400 ms, ended at {took:?} with {r:?}; {:?}",
            shown(&seen(&room))
        )
    })
}

/// The program has to end while a job waits. It goes at once, and the next
/// worker does the rest.
#[test]
fn a_job_that_waits_for_its_turn_lets_the_program_go() {
    struct Leaves(Instant);
    impl Watch for Leaves {
        fn leave(&self) -> bool {
            self.0.elapsed() > Duration::from_millis(400)
        }
    }
    let (room, w) = world("t3-leaves", &[("a/1", "one")], from_a_server);
    let id = begin(&w, &Ask::Rename(vec![(room.at("a/1"), name("2"))]), replace);
    let turn = platform_win::turn::Turn::take(|| true).unwrap();
    std::thread::scope(|s| {
        let job = s.spawn(|| w.engine.run(id, &Leaves(Instant::now()), false));
        let left = job.join().unwrap();
        assert_eq!(left, Outcome::Halted(Trouble::Left));
    });
    assert_eq!(read(&room, "a/1").as_deref(), Some("one"));
    drop(turn);
    let r = w.engine.run(id, &Unwatched, true);
    assert!(matches!(r, Outcome::Settled(_)), "{r:?}");
    assert_eq!(read(&room, "a/2").as_deref(), Some("one"))
}
/// Stop, a moment before Windows gets the order. Nothing of it is done, and
/// what was on record for it does no harm.
#[test]
fn stop_is_heard_right_before_the_order() {
    type Job = (&'static str, fn(&Room) -> Rules, fn(&Room) -> Ask);
    let all: [Job; 5] = [
        ("an old file", plain_rules, |r| copy(r, &["a/1"], "b")),
        ("to the bin", plain_rules, |r| {
            Ask::Recycle(vec![r.at("a/1"), r.at("b/1")])
        }),
        ("out of the bin", plain_rules, |r| {
            Ask::Restore(vec![lies(r, "", "7.txt")])
        }),
        ("a name on a server", from_a_server, |r| {
            Ask::Rename(vec![(r.at("a/1"), name("3"))])
        }),
        ("from a server", from_a_server, |r| copy(r, &["a/2"], "b")),
    ];
    for (what, rules, ask) in all {
        let make = |cancel| {
            let room = Room::new("t3-before");
            let had = [("a/1", "one"), ("a/2", "two"), ("b/1", "old")];
            files(&room, &had);
            thrown(&room, "", &[("7.txt", "c/seven.txt", "seven")]);
            let before = everything(&room);
            let mut w = World::new(&room, rules(&room)).unwrap();
            w.cancel = cancel;
            let r = w.job(&ask(&room), replace).unwrap();
            (room, w, r, before)
        };
        let log = make(None).1.lab.log();
        let first = log.iter().find(|l| l.call == Call::Shell).unwrap().n;
        let (room, w, r, before) = make(Some(first - 1));
        let ended = |e: &Ended| e.end == End::Cancelled && e.notes.is_empty();
        let file = |n: &usize| w.engine.job(r.id).unwrap().plan.items[*n].act != Act::Folder;
        let files = (0..r.ends.len()).filter(file);
        assert!(
            files.into_iter().all(|n| ended(&r.ends[n])),
            "{what}: {r:#?}"
        );
        assert_eq!(w.lab.in_bin().len(), 1, "{what}");
        assert_eq!(
            shown(&seen(&room)),
            ["a/", "a/1=one", "a/2=two", "b/", "b/1=old"],
            "{what}"
        );
        nothing_lost(&[], &room, &before).unwrap();
        clean(&room).unwrap()
    }
}
/// The same for a move into a protected folder, whose source is the last thing
/// to go. The new file is there by then, and the source stays.
#[test]
fn stop_is_heard_before_a_source_goes() {
    let make = |cancel| {
        let (room, mut w) = world("t3-stays", &[("a/1", "one"), ("b/", "")], |r| Rules {
            protected: vec![r.at("b")],
            ..two_drives(r)
        });
        w.cancel = cancel;
        let r = w.job(&moved(&room, &["a/1"], "b"), replace).unwrap();
        (room, w, r)
    };
    let log = make(None).1.lab.log();
    let last = log.iter().rfind(|l| l.call == Call::Shell).unwrap().n;
    let (room, w, r) = make(Some(last - 1));
    let e = &r.ends[0];
    let stays = Note::Stays(Trouble::Left);
    assert!(e.end == End::Done && e.notes.contains(&stays), "{r:?}");
    assert!(w.lab.in_bin().is_empty());
    let both = [read(&room, "a/1"), read(&room, "b/1")];
    assert_eq!(both, [Some("one".into()), Some("one".into())])
}
/// Whoever waits says which job Windows is at work for, and hears when that is
/// another one.
#[test]
fn whoever_waits_says_for_whom() {
    use super::worker::{report, worker, Window};
    use crate::talk::Hear;
    const SOON: Duration = Duration::from_secs(20);
    let room = Room::new("t3-whom");
    files(&room, &[("a/1", "one"), ("c/2", "two")]);
    let on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let go = on.clone();
    let until = move || {
        while !go.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10))
        }
    };
    let rules = Rules {
        hook: before(|call, _| call == Call::Shell, Box::new(until)),
        ..from_a_server(&room)
    };
    let turn = platform_win::turn::Turn::take(|| true).unwrap();
    let (_, w) = worker(&room, rules, 300);
    let window = Window::of(&room);
    let first = window.client.ask(Ask::Recycle(vec![room.at("c/2")]));
    let pair = (room.at("a/1"), name("2"));
    let second = window.client.ask(Ask::Rename(vec![pair]));
    let says = |any: &[(u128, Option<u128>)]| {
        let end = Instant::now() + SOON;
        loop {
            if let Some((number, Hear::Waits(behind))) = window.any(SOON) {
                if any.contains(&(number, behind)) {
                    return number;
                }
            }
            assert!(Instant::now() < end, "it does not say one of {any:?}")
        }
    };
    let nobody = [(first, None), (second, None)];
    let one = says(&nobody);
    let other = if one == first { second } else { first };
    says(&[(other, None)]);
    drop(turn);
    // One of them goes in, and its order stands there as one with a question on
    // the screen would.
    let waits = says(&[(first, Some(second)), (second, Some(first))]);
    on.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(report(window.next_end(waits)).done, 1);
    drop(window);
    w.join().unwrap().unwrap();
    assert_eq!(read(&room, "a/2").as_deref(), Some("one"));
}

/// A name that is a device, from a note that lies: by Windows' real engine, in
/// a room.
#[test]
fn a_device_as_a_name_for_windows() {
    for dev in ["NUL", "CON", "COM1"] {
        let room = Room::new("t3-device");
        files(&room, &[("a/1", "one"), ("b/", "")]);
        let sys = crate::Real::new(crate::guard::Guard::only(room.path()).unwrap());
        let (a, b) = (
            sys.folder(&room.at("a"), Will::Change).unwrap(),
            sys.folder(&room.at("b"), Will::Change).unwrap(),
        );
        let order = Order::Rename {
            from: (&a, &name("1")),
            to: (&b, &name(dev)),
        };
        let said = sys.shell(&[order], false, &|_, _| true, &|_| true);
        println!("{dev}: {said:?} {:?}", shown(&seen(&room)));
        assert!(everything(&room).contains("one"));
    }
}

/// Stop, before each call of a job: whatever is said of an item is so, and
/// nothing is lost.
fn stops_everywhere(
    what: &str,
    make: &dyn Fn() -> Room,
    rules: fn(&Room) -> Rules,
    job: &dyn Fn(&World, &Room) -> Result<super::world::Report, String>,
    gone: &[&str],
) {
    let calls = {
        let room = make();
        let w = World::new(&room, rules(&room)).unwrap();
        job(&w, &room).unwrap();
        w.lab.count()
    };
    let mut bad = vec![];
    for n in 1..=calls {
        let room = make();
        let before = everything(&room);
        let mut w = World::new(&room, rules(&room)).unwrap();
        w.cancel = Some(n);
        let r = match job(&w, &room) {
            Ok(r) => r,
            Err(why) => {
                bad.push(format!("{n}: {why}"));
                continue;
            }
        };
        if let Err(why) = nothing_lost(gone, &room, &before) {
            bad.push(format!("{n}: {why}\n{r:?}"))
        }
        if let Err(why) = clean_but_for(&room, &r.ends) {
            bad.push(format!("{n}: {why}"))
        }
        // Said as done is done, and said as not done is as it was.
        let j = w.engine.job(r.id).unwrap();
        for (item, e) in j.plan.items.iter().zip(&r.ends) {
            let is = |at: &Option<At>| {
                at.as_ref().map(|a| {
                    let f = &j.plan.folders[a.folder as usize].shown;
                    fs::symlink_metadata(f.join(a.name.os())).is_ok()
                })
            };
            let named = e.notes.iter().any(|n| matches!(n, Note::Named(_)));
            let so = match (&item.act, &e.end) {
                (Act::Restore, End::Done) => is(&item.to) == Some(true),
                (Act::Restore, End::Cancelled) => {
                    let id = item.back.as_ref().unwrap().stamp.id;
                    let near = w.lab.folder(room.path(), Will::Read).unwrap();
                    w.lab.by_id(&near, id).unwrap().is_some_and(|f| f.bin)
                }
                (Act::Unmake | Act::Recycle | Act::Delete, End::Cancelled) => {
                    is(&item.from) == Some(true)
                }
                (Act::Unmake | Act::Recycle, End::Done) => {
                    is(&item.from) == Some(false) || item.back.is_some()
                }
                (Act::Delete, End::Done) => is(&item.from) == Some(false),
                _ => true,
            };
            if !so && !named {
                bad.push(format!("{n}: {:?} {:?} is not so", item.act, e))
            }
        }
    }
    println!("{what}: {calls} calls");
    assert!(
        bad.is_empty(),
        "{what}: {}",
        bad[..bad.len().min(6)].join("\n")
    )
}
#[test]
fn stop_at_every_call_of_the_new_jobs() {
    let bin = || {
        let room = Room::new("t3-stops");
        files(&room, &[("a/one.txt", "newer"), ("c/", "")]);
        let all = [
            ("1.txt", "a/one.txt", "one"),
            ("2/in.txt", "gone/d", "in"),
            ("3.txt", "gone/d/three.txt", "three"),
            ("4.txt", "gone/four.txt", "four"),
        ];
        thrown(&room, "", &all);
        room
    };
    let back = |w: &World, room: &Room| {
        let what = ["1.txt", "2", "3.txt", "4.txt"].map(|i| lies(room, "", i));
        w.job(&Ask::Restore(what.into()), replace)
            .map_err(|e| format!("{e:?}"))
    };
    stops_everywhere("restore", &bin, plain_rules, &back, &[]);
    stops_everywhere("restore, no bin", &bin, no_bin, &back, &["newer"]);
    let undo = |w: &World, room: &Room| {
        let quiet = w.cancel;
        let r = back(w, room)?;
        if quiet.is_some_and(|n| n <= w.lab.count()) {
            return Ok(r);
        }
        w.turn(r.id, Kind::Undo).map_err(|e| format!("{e:?}"))
    };
    stops_everywhere("undo of restore", &bin, plain_rules, &undo, &[]);
    let two = || {
        let room = Room::new("t3-stops");
        let all = [
            ("a/1", "one"),
            ("a/2", "two"),
            ("a/d/3", "three"),
            ("b/1", "old one"),
        ];
        files(&room, &all);
        room
    };
    for (what, rules) in [
        ("undo of copy", two_drives as fn(&Room) -> Rules),
        ("undo of copy, no bin", two_drives_no_bin),
    ] {
        let undo = |w: &World, room: &Room| {
            let ask = copy(room, &["a/1", "a/2", "a/d"], "b");
            let ask = if what.contains("no bin") {
                copy(room, &["a/2", "a/d"], "b")
            } else {
                ask
            };
            let r = w.job(&ask, replace).map_err(|e| format!("{e:?}"))?;
            if w.cancel.is_some_and(|n| n <= w.lab.count()) {
                return Ok(r);
            }
            w.turn(r.id, Kind::Undo).map_err(|e| format!("{e:?}"))
        };
        stops_everywhere(what, &two, rules, &undo, &[]);
    }
}

/// Into a protected folder Windows asks for an administrator. After a restart
/// nobody is there who has just asked for that: nothing of it goes on.
#[test]
fn no_administrator_is_asked_for_after_a_restart() {
    let rules = |r: &Room| Rules {
        protected: vec![r.at("b")],
        ..Rules::default()
    };
    let make = || {
        let room = Room::new("t3-asks");
        files(&room, &[("b/", "")]);
        thrown(&room, "", &[("1.txt", "b/one.txt", "one")]);
        room
    };
    let ask = |r: &Room| Ask::Restore(vec![lies(r, "", "1.txt")]);
    let room = make();
    let w = World::new(&room, rules(&room)).unwrap();
    w.job(&ask(&room), replace).unwrap();
    let log = w.lab.log();
    let n = log.iter().find(|l| l.call == Call::Shell).unwrap().n;
    drop(w);
    let room = make();
    let cut = Rules {
        stop: Some(Stop::Before(n)),
        ..rules(&room)
    };
    let w = World::new(&room, cut).unwrap();
    let _ = w.job(&ask(&room), replace);
    drop(w);
    // Nobody is there, however often it starts.
    for _ in 0..2 {
        let w = World::new(&room, rules(&room)).unwrap();
        let r = w.engine.run(w.engine.open_jobs()[0], &Unwatched, true);
        let asked = w.lab.log().iter().any(|l| l.call == Call::Shell);
        assert!(!asked, "{r:?}")
    }
    let w = World::new(&room, rules(&room)).unwrap();
    let r = w.repair(replace).unwrap();
    assert_eq!(r[0].asked.len(), 1, "{r:?}");
    assert_eq!(read(&room, "b/one.txt").as_deref(), Some("one"))
}
/// Where a job that needs an administrator can be cut, with what is there
/// before and what comes of it. All of `b` is protected.
type Asks = (&'static [(&'static str, &'static str)], fn(&Room) -> Ask);
const ASKS: [Asks; 4] = [
    (&[("a/1", "1"), ("a/2", "2"), ("b/", "")], |r| {
        copy(r, &["a/1", "a/2"], "b")
    }),
    (&[("a/1", "1"), ("a/2", "2"), ("b/", "")], |r| {
        moved(r, &["a/1", "a/2"], "b")
    }),
    (&[("b/1", "1"), ("b/2", "2"), ("b/3", "3")], |r| {
        let to = [("b/1", "4"), ("b/2", "5"), ("b/3", "6")];
        Ask::Rename(to.map(|(at, new)| (r.at(at), name(new))).into())
    }),
    // One of them has a name of ours for a while.
    (&[("b/1", "1"), ("b/2", "2")], |r| {
        let to = [("b/1", "2"), ("b/2", "1")];
        Ask::Rename(to.map(|(at, new)| (r.at(at), name(new))).into())
    }),
];
/// Each of them is cut at every call, and a new worker comes. Without a word it
/// has Windows do nothing, and asks once for all of it. With a yes the job comes
/// to its end, with a no the rest stays, and a file under a name of ours is
/// never left there: for that one there is only the yes.
#[test]
fn a_cut_job_asks_once_before_windows_does() {
    let rules = |r: &Room| Rules {
        protected: vec![r.at("b")],
        ..Rules::default()
    };
    let shell = |w: &World| w.lab.log().iter().any(|l| l.call == Call::Shell);
    let hidden = |room: &Room| seen(room).keys().any(|p| p.to_string().contains(".sable"));
    let (mut asked, mut only_yes) = (0, 0);
    for (all, ask) in ASKS {
        let (room, w) = world("t3-cut", all, rules);
        let begun = w.lab.count();
        w.job(&ask(&room), replace).unwrap();
        let (calls, after) = (w.lab.count(), shown(&seen(&room)));
        drop((room, w));
        for n in begun + 1..=calls {
            for how in ["yes", "no", "cancel"] {
                let (room, w) = world("t3-cut", all, |r| Rules {
                    stop: Some(Stop::After(n)),
                    ..rules(r)
                });
                let _ = w.job(&ask(&room), replace);
                drop(w);
                let w = World::new(&room, rules(&room)).unwrap();
                let Some(id) = w.engine.open_jobs().first().copied() else {
                    continue;
                };
                if how == "cancel" {
                    w.engine.cancel(id).unwrap()
                }
                let was = hidden(&room);
                let mut r = w.engine.run(id, &Unwatched, true);
                assert!(!shell(&w), "{how} after {n}: {r:?}");
                if let Outcome::Waiting(q) = &r {
                    let can = (&q[0].clash, &q[0].answers[..]);
                    let (Clash::Asks(_), [Answer::Yes, rest @ ..]) = can else {
                        panic!("{how} after {n}: {q:?}")
                    };
                    assert_eq!((q.len(), rest.is_empty()), (1, was), "{how} after {n}");
                    asked += 1;
                    only_yes += usize::from(was);
                    let no = how == "no" && !was;
                    let answer = if no { Answer::Skip } else { Answer::Yes };
                    w.engine.answer(id, &[(q[0].id, answer)]).unwrap();
                    r = w.engine.run(id, &Unwatched, false);
                    assert_eq!(shell(&w), !no, "{how} after {n}: {r:?}");
                } else {
                    assert!(!was, "{how} after {n}: {r:?}")
                }
                // Half of a circle goes on where the other half was ended.
                if let (Outcome::Waiting(q), "cancel", true) = (&r, how, was) {
                    assert!(matches!(q[0].clash, Clash::Taken(..)), "{q:?}");
                    let both = [(q[0].id, Answer::Both)];
                    w.engine.answer(id, &both).unwrap();
                    r = w.engine.run(id, &Unwatched, false)
                }
                let Outcome::Settled(ends) = r else {
                    panic!("{how} after {n}: {r:?}")
                };
                assert!(!hidden(&room), "{how} after {n}: {ends:?}");
                let left = |e: &Ended| e.end == End::Failed(Trouble::Left) || !e.notes.is_empty();
                if how == "yes" && !ends.iter().any(left) {
                    assert_eq!(shown(&seen(&room)), after, "{how} after {n}: {ends:?}")
                }
                drop(w);
                clean(&room).unwrap()
            }
        }
    }
    assert!(asked > 20 && only_yes > 2, "{asked} {only_yes}")
}
/// Taken out: a folder in the bin that cannot be read whole is left whole. A
/// scenario of `alone`, as the next one, and the tests are there.
pub fn a_folder_that_cannot_be_read(without: Option<Step>) -> Result<(), String> {
    let room = Room::new("t3-whole");
    let all = [("2/a.txt", "a/d", "a"), ("2/z/in.txt", "a/d", "in")];
    thrown(&room, "", &all);
    thrown(&room, "", &[("3.txt", "a/three", "three")]);
    let w = World::new(
        &room,
        Rules {
            always: vec![(Call::List, r"$R2\z".into(), 5)],
            without,
            ..Rules::default()
        },
    )
    .unwrap();
    let r = w.job(&Ask::EmptyBin(None), replace).unwrap();
    let has = |id: &str| read(&room, &format!("{BIN}/$R{id}")).is_some();
    let whole = has("2/a.txt") && has("2/z/in.txt") && !has("3.txt");
    (r.not.len() == 1 && whole)
        .then_some(())
        .ok_or(format!("{r:?}, there is {:?}", w.lab.in_bin()))
}
/// Taken out: what was in a folder that leads to another drive by now stays in
/// the bin. (The lab says so by the drive, as Windows' engine would copy.)
pub fn a_folder_that_leads_to_another_drive(without: Option<Step>) -> Result<(), String> {
    let room = Room::new("t3-away");
    files(&room, &[("b/", "")]);
    junction(&room.at("a"), &room.at("b"));
    thrown(&room, "", &[("1.txt", "a/one.txt", "one")]);
    let rules = Rules {
        without,
        ..two_drives(&room)
    };
    let w = World::new(&room, rules).unwrap();
    let r = w
        .job(&Ask::Restore(vec![lies(&room, "", "1.txt")]), replace)
        .unwrap();
    let stays = read(&room, "b/one.txt").is_none() && w.lab.in_bin().len() == 1;
    (r.not.len() == 1 && stays)
        .then_some(())
        .ok_or(format!("{r:?}, there is {:?}", shown(&seen(&room))))
}
/// The same cut as in `the_source_of_an_unproven_move_stays_in_the_bin`, and
/// nobody empties the bin: the repair sees that the target is not whole, and
/// brings the source back. So the source is needed there.
#[test]
fn an_unproven_move_brings_its_source_back() {
    let all = [("a/1", "one"), ("b/", "")];
    let rules = |r: &Room| Rules {
        protected: vec![r.at("b")],
        windows: true,
        ..two_drives(r)
    };
    let (room, w) = world("t3-back", &all, rules);
    w.job(&moved(&room, &["a/1"], "b"), replace).unwrap();
    let log = w.lab.log();
    let last = log.iter().rfind(|l| l.call == Call::Shell).unwrap().n;
    drop((room, w));
    let (room, w) = world("t3-back", &all, |r| Rules {
        stop: Some(Stop::After(last)),
        ..rules(r)
    });
    let _ = w.job(&moved(&room, &["a/1"], "b"), replace);
    drop(w);
    fs::write(room.at("b/1"), "o\0\0").unwrap();
    let w = World::new(&room, rules(&room)).unwrap();
    let r = w.repair(replace).unwrap();
    assert_eq!(read(&room, "a/1").as_deref(), Some("one"), "{r:?}")
}
/// A copy taken back lies in the bin, the bin is emptied, and the copy is
/// wanted again. Its original is still there.
#[test]
fn a_copy_can_be_made_again_after_the_bin_was_emptied() {
    let (room, w) = world("t3-again", &[("a/1", "one"), ("b/", "")], plain_rules);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    w.turn(r.id, Kind::Undo).unwrap();
    w.job(&Ask::EmptyBin(None), replace).unwrap();
    let again = w.turn(r.id, Kind::Redo);
    assert!(again.is_ok(), "{again:?}")
}
