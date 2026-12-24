//! Second review, part S. Each of these fails at 100a95d, but where it says so.
use super::{
    found::{begin, copy, moved, read, world},
    worker::{rules, worker, Window},
    world::*,
};
use crate::{job::*, journal, lab::*, pipe, plan::*, run::*, sys::*, talk::*};
use std::{
    fs,
    time::{Duration, Instant},
};

struct Stop;
impl Watch for Stop {
    fn stop(&self) -> bool {
        true
    }
}
fn pipe_to(room: &Room) -> pipe::Pipe {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match pipe::Pipe::connect(&pipe::name(&room.at("home"))) {
            Ok(p) => return p,
            Err(e) if Instant::now() > until => panic!("{e}"),
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}
/// The worker has done all it can do by itself.
fn quiet(lab: &Lab) {
    let mut last = 0;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let now = lab.count();
        if now == last && now > 0 {
            return;
        }
        last = now
    }
}

/// The drive goes after the old file went to its bin and before the new one
/// has its name. The user ends the job. The file is not where it was to be.
fn done_without_its_name(ask: fn(&Room) -> Ask) {
    let all = [("a/1", "new"), ("b/y/1", "newer"), ("b/1", "old")];
    let (room, w) = world("e2s-1", &all, two_drives);
    let id = begin(&w, &ask(&room), replace);
    w.engine.run(id, &Unwatched, false);
    let to = room.at(r"b\1");
    let log = w.lab.log();
    let named = |l: &&Line| {
        l.call == Call::Rename && l.to.as_ref().is_some_and(|t| crate::names::plain(t) == to)
    };
    let n = log.iter().find(named).unwrap().n;
    drop((w, room));

    let (room, w) = world("e2s-1", &all, |r| Rules {
        pull: Some((n, drive(2, Fs::Ntfs).id)),
        ..two_drives(r)
    });
    let id = begin(&w, &ask(&room), replace);
    let first = w.engine.run(id, &Unwatched, false);
    assert_eq!(first, Outcome::Halted(Trouble::Gone));
    let second = w.engine.run(id, &Stop, true);
    let open = w.engine.open_jobs();
    w.lab.put_back();
    drop(w);
    // The drive is back, and a new worker looks after everything.
    let w = World::new(&room, two_drives(&room)).unwrap();
    w.repair(replace).unwrap();
    let undo = w.turn(id, Kind::Undo).map(|r| r.ends);
    let there = shown(&seen(&room));
    let Outcome::Settled(ends) = second else {
        // Kept open is right as well.
        assert!(!open.is_empty());
        return;
    };
    assert!(
        ends[0].end != End::Done || read(&room, "b/1").as_deref() != None,
        "said {ends:?}; there is {there:?}; undo: {undo:?}"
    );
}
#[test]
fn e1_copy_done_without_its_name() {
    done_without_its_name(|r| copy(r, &["a/1"], "b"))
}
#[test]
fn e1_move_done_without_its_name() {
    done_without_its_name(|r| moved(r, &["a/1"], "b"))
}
#[test]
fn e1_rename_done_without_its_name() {
    done_without_its_name(|r| moved(r, &["b/y/1"], "b"))
}

/// The flush of the plan fails: "refused, nothing was changed". The next start
/// finds the plan and carries it out.
#[test]
fn e2_a_refused_job_is_done_later() {
    let all = [("a/1", "one"), ("b/", "")];
    let (room, w) = world("e2s-2", &all, two_drives);
    begin(&w, &moved(&room, &["a/1"], "b"), replace);
    let n = w
        .lab
        .log()
        .iter()
        .rfind(|l| l.call == Call::Flush)
        .unwrap()
        .n;
    drop((w, room));
    let (room, w) = world("e2s-2", &all, |r| Rules {
        fail: Some((n, 1117)),
        ..two_drives(r)
    });
    let draft = w.engine.plan(5, &moved(&room, &["a/1"], "b"));
    let said = w.engine.begin(draft).unwrap_err();
    assert_eq!(said, Trouble::Journal(1117));
    drop(w);
    let open = journal::has_open_jobs(&room.at("home"));
    let w = World::new(&room, two_drives(&room)).unwrap();
    w.repair(replace).unwrap();
    assert!(
        !open && read(&room, "a/1").is_some(),
        "refused, and then done: {:?}",
        shown(&seen(&room))
    );
}

/// One of two could not be planned. The worker goes, and the window asks again
/// with the same number, as the client does.
#[test]
fn e3_what_was_not_in_the_plan_is_forgotten() {
    let room = Room::new("e2s-3");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let ask = copy(&room, &["a/1", "a/not there"], "b");
    let world = World::new(&room, plain_rules(&room)).unwrap();
    let (_, not) = world.engine.begin(world.engine.plan(9, &ask)).unwrap();
    assert_eq!(not.len(), 1);
    drop(world);
    let (_, w) = worker(&room, rules(), 300);
    let pipe = pipe_to(&room);
    pipe.write(&frame(9, &Say::Ask(ask))).unwrap();
    let r = loop {
        if let (9, Some(Hear::Ended(r))) = unframe::<Hear>(|b| pipe.read(b)).unwrap() {
            break r;
        }
    };
    drop(pipe);
    w.join().unwrap().unwrap();
    assert_eq!(r.rest.len(), 1, "one of two was never copied: {r:?}");
}

/// A job that waits is found by a worker that has no window yet.
#[test]
fn e4_a_question_that_nobody_hears() {
    let room = Room::new("e2s-4");
    files(&room, &[("a/1", "one"), ("a/2", "two"), ("b/", "")]);
    let world = World::new(&room, plain_rules(&room)).unwrap();
    let draft = world.engine.plan(9, &copy(&room, &["a/1"], "b"));
    world.engine.begin(draft).unwrap();
    drop(world);
    files(&room, &[("b/1", "somebody's")]);
    let (lab, w) = worker(&room, rules(), 1500);
    quiet(&lab);
    let window = Window::of(&room);
    // Another window comes and wants something with the same file.
    let n = window.client.ask(copy(&room, &["a/2"], "b"));
    assert!(window.within(Duration::from_secs(3), n).is_some());
    let n = window.client.ask(copy(&room, &["a/1"], "b"));
    let mut heard = vec![];
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && heard.is_empty() {
        if let Some(h) = window.any(Duration::from_millis(200)) {
            if matches!(h.1, Hear::Asked(..)) {
                heard.push(h)
            }
        }
    }
    let stuck = window.within(Duration::from_millis(500), n).is_none();
    drop(window);
    w.join().unwrap().unwrap();
    assert!(
        heard.iter().any(|h| h.0 == 9),
        "job 9 waits and nobody is asked; the other one is stuck: {stuck}"
    );
}
/// The same for the last word, about a job that did not go well.
#[test]
fn e5_an_end_that_nobody_hears() {
    let room = Room::new("e2s-5");
    files(&room, &[("a/1", "one"), ("a/2", "two")]);
    let world = World::new(&room, plain_rules(&room)).unwrap();
    let id = begin(
        &world,
        &Ask::Delete(vec![room.at("a/1"), room.at("a/2")]),
        replace,
    );
    drop(world);
    let (lab, w) = worker(&room, rules(), 1000);
    quiet(&lab);
    let window = Window::of(&room);
    let n = window.client.past();
    let mut heard = vec![];
    while let Some(h) = window.any(Duration::from_millis(500)) {
        heard.push(h)
    }
    drop(window);
    w.join().unwrap().unwrap();
    let ended = |h: &(u128, Hear)| matches!(&h.1, Hear::Ended(r) if r.id == id);
    assert!(
        heard.iter().any(ended),
        "two files were left, and all that is heard is {:?}",
        heard.iter().filter(|h| h.0 == n).collect::<Vec<_>>()
    );
}

/// Two jobs of before use the same files. The first asks, and then no job of
/// any window begins.
#[test]
fn e6_one_question_holds_up_everybody() {
    let room = Room::new("e2s-6");
    files(
        &room,
        &[("a/1", "one"), ("b/", ""), ("c/3", "three"), ("d/", "")],
    );
    let world = World::new(&room, plain_rules(&room)).unwrap();
    for n in [8, 9] {
        let draft = world.engine.plan(n, &copy(&room, &["a/1"], "b"));
        world.engine.begin(draft).unwrap();
    }
    drop(world);
    files(&room, &[("b/1", "somebody's")]);
    let (lab, w) = worker(&room, rules(), 700);
    quiet(&lab);
    let window = Window::of(&room);
    let n = window.client.ask(copy(&room, &["c/3"], "d"));
    let r = window.within(Duration::from_secs(4), n);
    drop(window);
    // Nobody is there any more, and it has been idle for four times its time.
    std::thread::sleep(Duration::from_secs(3));
    let ended = w.is_finished();
    // Its thread is left behind: it would never come to an end.
    assert!(
        r.is_some() && ended,
        "a job with other files came to {r:?}; the worker has ended: {ended}"
    );
}

/// Nothing was deleted, and it is said that it was.
#[test]
fn e7_deleted_and_still_there() {
    let (room, w) = world("e2s-7", &[("a/1", "one"), ("a/2", "two")], plain_rules);
    begin(
        &w,
        &Ask::Delete(vec![room.at("a/1"), room.at("a/2")]),
        replace,
    );
    drop(w);
    // The worker never came to it, and the user has named it otherwise.
    fs::rename(room.at("a/1"), room.at("a/kept")).unwrap();
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let r = w.repair(replace).unwrap();
    assert_eq!(read(&room, "a/kept").as_deref(), Some("one"));
    assert_ne!(r[0].ends[0].end, End::Done, "{:?}", r[0].ends);
}

/// The old file is back from the bin by the user's hand, the bin takes it no
/// more, and the user says skip.
#[test]
fn e8_skip_is_not_taken() {
    let all = [("a/1", "new"), ("b/1", "old")];
    let (room, w) = world("e2s-8", &all, two_drives);
    drop(w.job(&copy(&room, &["a/1"], "b"), replace));
    let to = room.at(r"b\1");
    let log = w.lab.log();
    let named = |l: &&Line| {
        l.call == Call::Rename && l.to.as_ref().is_some_and(|t| crate::names::plain(t) == to)
    };
    let n = log.iter().find(named).unwrap().n;
    drop((w, room));
    let (room, w) = world("e2s-8", &all, |r| Rules {
        stop: Some(crate::lab::Stop::Before(n)),
        ..two_drives(r)
    });
    drop(w.job(&copy(&room, &["a/1"], "b"), replace));
    let lies = w.lab.in_bin().into_values().next().unwrap();
    drop(w);
    fs::rename(lies, room.at("b/1")).unwrap();
    let w = World::new(
        &room,
        Rules {
            always: vec![(Call::Shell, String::new(), 5)],
            ..two_drives(&room)
        },
    )
    .unwrap();
    let id = w.engine.open_jobs()[0];
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, true) else {
        panic!()
    };
    assert!(q[0].answers.contains(&Answer::Skip), "{q:?}");
    w.engine.answer(id, &[(q[0].id, Answer::Skip)]).unwrap();
    let r = w.engine.run(id, &Unwatched, false);
    assert!(matches!(r, Outcome::Settled(_)), "asked again: {r:?}");
}

/// No bin. The drive goes when all is in place, and the user ends the job.
/// The drive comes back with the folder of ours, and nobody looks after it.
#[test]
fn e9_an_old_file_set_aside_for_ever() {
    let all = [("a/1", "new"), ("b/1", "old")];
    let (room, w) = world("e2s-9", &all, two_drives_no_bin);
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    w.engine.run(id, &Unwatched, false);
    // From the first time that something of the set-aside folder is asked
    // about after the names were flushed.
    let log = w.lab.log();
    let to = room.at(r"b\1");
    let named = log
        .iter()
        .position(|l| {
            l.call == Call::Rename && l.to.as_ref().is_some_and(|t| crate::names::plain(t) == to)
        })
        .unwrap();
    let n = log[named..]
        .iter()
        .filter(|l| l.call == Call::Flush)
        .nth(1)
        .unwrap()
        .n
        + 1;
    drop((w, room));
    let (room, w) = world("e2s-9", &all, |r| Rules {
        pull: Some((n, drive(2, Fs::Ntfs).id)),
        ..two_drives_no_bin(r)
    });
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    let first = w.engine.run(id, &Unwatched, false);
    let second = w.engine.run(id, &Stop, true);
    w.lab.put_back();
    drop(w);
    let w = World::new(&room, two_drives_no_bin(&room)).unwrap();
    w.repair(replace).unwrap();
    let there = shown(&seen(&room));
    assert!(
        !there.iter().any(|t| t.contains(".sable-")),
        "{first:?}, {second:?}, {there:?}"
    );
}

/// The journal is gone and the list beside it is not. Nobody is told.
#[test]
fn e10_a_journal_that_is_gone() {
    let (room, w) = world("e2s-10", &[("a/1", "one"), ("a/2", "two")], plain_rules);
    let ask = Ask::Rename(vec![
        (room.at("a/1"), name("2")),
        (room.at("a/2"), name("1")),
    ]);
    let id = begin(&w, &ask, replace);
    w.engine.run(id, &Unwatched, false);
    let parks = |l: &&Line| {
        l.to.as_ref()
            .is_some_and(|t| t.to_string_lossy().ends_with(".parked"))
    };
    let n = w.lab.log().iter().find(parks).unwrap().n;
    drop((w, room));
    let (room, w) = world("e2s-10", &[("a/1", "one"), ("a/2", "two")], |_| Rules {
        stop: Some(crate::lab::Stop::After(n)),
        ..Rules::default()
    });
    let ask = Ask::Rename(vec![
        (room.at("a/1"), name("2")),
        (room.at("a/2"), name("1")),
    ]);
    let id = begin(&w, &ask, replace);
    w.engine.run(id, &Unwatched, false);
    drop(w);
    fs::remove_file(room.at("home/journal")).unwrap();
    let w = World::new(&room, plain_rules(&room)).unwrap();
    assert!(
        !w.engine.lost().is_empty() || w.engine.never().is_none(),
        "nothing is said, and there is {:?}",
        shown(&seen(&room))
    );
}

/// E4 once more, with a file of the user's under a name of ours.
#[test]
fn e4b_a_parked_file_that_nobody_hears_of() {
    let all = [("a/1", "one"), ("a/2", "two"), ("c/3", "three"), ("d/", "")];
    let ask = |r: &Room| Ask::Rename(vec![(r.at("a/1"), name("2")), (r.at("a/2"), name("1"))]);
    let (room, w) = world("e2s-4b", &all, plain_rules);
    let id = begin(&w, &ask(&room), replace);
    w.engine.run(id, &Unwatched, false);
    let parks = |l: &&Line| {
        l.to.as_ref()
            .is_some_and(|t| t.to_string_lossy().ends_with(".parked"))
    };
    let n = w.lab.log().iter().find(parks).unwrap().n;
    drop((w, room));
    let (room, w) = world("e2s-4b", &all, |_| Rules {
        stop: Some(crate::lab::Stop::After(n)),
        ..Rules::default()
    });
    let id = begin(&w, &ask(&room), replace);
    w.engine.run(id, &Unwatched, false);
    drop(w);
    // An editor saves the file that it still has open.
    files(&room, &[("a/1", "saved")]);
    let (lab, w) = worker(&room, rules(), 1500);
    quiet(&lab);
    let window = Window::of(&room);
    let n = window.client.ask(copy(&room, &["c/3"], "d"));
    let mut heard = vec![];
    while let Some(h) = window.any(Duration::from_millis(700)) {
        heard.push(h)
    }
    drop(window);
    w.join().unwrap().unwrap();
    assert!(
        heard.iter().any(|h| matches!(h.1, Hear::Asked(..))),
        "{} words, none about it, and there is {:?}",
        heard.iter().filter(|h| h.0 != n).count(),
        shown(&seen(&room))
    );
}

/// The worker hangs up a few times, as one does that was asked to leave and
/// still has a job in hand. The user has ended that job. The next worker goes
/// on with it.
#[test]
fn e11_a_cancel_that_is_forgotten() {
    let room = Room::new("e2s-11");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    fs::create_dir(room.at("home")).unwrap();
    let mut server = pipe::Server::new(&pipe::name(&room.at("home"))).unwrap();
    let mut come = || server.accept(2000).ok().flatten();
    let window = Window::of(&room);
    let n = window.client.ask(moved(&room, &["a/1"], "b"));
    let first = come().unwrap();
    let (heard, _) = unframe::<Say>(|b| first.read(b)).unwrap();
    assert_eq!(heard, n);
    first
        .write(&frame(n, &Hear::Begun(7, Kind::Move, vec![])))
        .unwrap();
    assert!(matches!(window.next(n), Hear::Begun(..)));
    drop(first);
    window.client.cancel(n);
    for _ in 0..2 {
        drop(come())
    }
    assert!(matches!(window.next(n), Hear::NoWorker(_)));
    // Another worker. It is asked for something else.
    let past = window.client.past();
    let next = come().unwrap();
    let mut said = vec![];
    while said
        .last()
        .is_none_or(|s: &(u128, Option<Say>)| s.0 != past)
    {
        said.push(unframe::<Say>(|b| next.read(b)).unwrap())
    }
    assert!(
        said.contains(&(n, Some(Say::Cancel))),
        "the job is on record, and this worker hears {said:?}"
    );
}
/// The same with a worker that is really leaving.
#[test]
fn e11b_no_worker_while_it_leaves() {
    let room = Room::new("e2s-11b");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    fs::create_dir(room.at("home")).unwrap();
    let lab = Lab::new(
        room.path(),
        Rules {
            hook: Some(Box::new(|_, call, _| {
                if call == Call::Copy {
                    std::thread::sleep(Duration::from_millis(1500))
                }
            })),
            ..rules()
        },
    );
    let (to, leave) = std::sync::mpsc::channel();
    let home = room.at("home");
    let w = std::thread::spawn(move || {
        let idle = Duration::from_millis(400);
        crate::work::run_with(lab, &home, idle, pipe::Server::accept, |l| {
            to.send(l).unwrap()
        })
    });
    let mut leave = leave.recv().unwrap();
    let window = Window::of(&room);
    let n = window.client.ask(copy(&room, &["a/1"], "b"));
    assert!(matches!(window.next(n), Hear::Begun(..)));
    std::thread::sleep(Duration::from_millis(200));
    let begun = Instant::now();
    assert!(!leave(), "it is at work");
    let mut said = None;
    while begun.elapsed() < Duration::from_millis(1000) && said.is_none() {
        said = window
            .any(Duration::from_millis(50))
            .filter(|h| matches!(h.1, Hear::NoWorker(_)))
    }
    let after = begun.elapsed();
    w.join().unwrap().unwrap();
    assert!(
        said.is_none(),
        "{said:?} after {after:?}, and it was at work"
    );
}

/// The old file is in the bin, a stranger has its name, and the user says
/// stop. The worker keeps both for them, and says nothing of it.
#[test]
fn e12_kept_beside_without_a_word() {
    let room = Room::new("e2s-12");
    files(&room, &[("a/1", "new"), ("b/1", "old")]);
    let at = room.at("b/1");
    let taken = Rules {
        hook: super::found::before(
            {
                let at = at.clone();
                move |c, _| c == Call::Rename && !at.exists()
            },
            Box::new(move || fs::write(&at, "somebody's").unwrap()),
        ),
        ..two_drives(&room)
    };
    let (_, w) = worker(&room, taken, 400);
    let window = Window::of(&room);
    let n = window.client.ask(copy(&room, &["a/1"], "b"));
    let Hear::Asked(round, q, false) = window.next(n) else {
        panic!()
    };
    window
        .client
        .answer(n, round, vec![(q[0].id, Answer::Replace)]);
    assert!(matches!(window.next(n), Hear::Begun(..)));
    let Hear::Asked(_, q, true) = window.next(n) else {
        panic!()
    };
    assert_eq!(q[0].answers, [Answer::Both]);
    window.client.cancel(n);
    let end = window.next(n);
    drop(window);
    w.join().unwrap().unwrap();
    let Hear::Ended(r) = end else {
        panic!("{end:?}")
    };
    assert!(
        !r.rest.is_empty(),
        "after stop: {r:?}, and there is {:?}",
        shown(&seen(&room))
    );
}

/// E2 with a Replace that cannot be undone: after "refused" the old file is
/// destroyed at the next start.
#[test]
fn e2b_a_refused_replace_destroys_the_old_file() {
    let all = [("a/1", "new"), ("b/1", "the only old one")];
    let (room, w) = world("e2s-2b", &all, two_drives_no_bin);
    begin(&w, &copy(&room, &["a/1"], "b"), replace);
    let n = w
        .lab
        .log()
        .iter()
        .rfind(|l| l.call == Call::Flush)
        .unwrap()
        .n;
    drop((w, room));
    let (room, w) = world("e2s-2b", &all, |r| Rules {
        fail: Some((n, 1117)),
        ..two_drives_no_bin(r)
    });
    let mut draft = w.engine.plan(5, &copy(&room, &["a/1"], "b"));
    let q = draft.questions[0].id;
    draft.answer(&*w.lab, &[(q, Answer::Replace)]);
    assert_eq!(w.engine.begin(draft).unwrap_err(), Trouble::Journal(1117));
    assert!(super::found::has(&room, "the only old one"));
    drop(w);
    let w = World::new(&room, two_drives_no_bin(&room)).unwrap();
    w.repair(replace).unwrap();
    assert!(
        super::found::has(&room, "the only old one"),
        "refused, and then: {:?}",
        shown(&tree(room.path()))
    );
}

/// A program has its file open, lets others remove it, and removes it itself
/// while it is copied. All of it was read. Then the target will not flush. By
/// the table (B1) what was written keeps its name and the user is told.
#[test]
fn e14_the_last_copy_goes_without_a_cut() {
    use std::os::windows::fs::OpenOptionsExt;
    let all = [("a/1", "all there is"), ("b/", "")];
    let hold = |room: &Room| {
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(7)
            .open(room.at("a/1"))
            .unwrap()
    };
    let (room, w) = world("e2s-14", &all, two_drives);
    let _held = hold(&room);
    w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    let log = w.lab.log();
    let copied = log.iter().position(|l| l.call == Call::Copy).unwrap();
    let n = log[copied..]
        .iter()
        .find(|l| l.call == Call::Flush)
        .unwrap()
        .n;
    drop((_held, w, room));

    let (room, w) = world("e2s-14", &all, |r| {
        let at = r.at("a/1");
        Rules {
            fail: Some((n, 1117)),
            hook: Some(Box::new(move |k, _, _| {
                if k == n {
                    fs::remove_file(&at).unwrap()
                }
            })),
            ..two_drives(r)
        }
    });
    let held = hold(&room);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace);
    drop(held);
    assert!(
        super::found::has(&room, "all there is"),
        "{:?}, and there is {:?}",
        r.map(|r| r.ends),
        shown(&seen(&room))
    );
}

/// Shift+Delete, yes, and then stop, when three of forty have gone.
#[test]
fn e15_stop_does_not_stop_a_delete() {
    let names: Vec<_> = (10..50).map(|n| format!("a/{n}")).collect();
    let all: Vec<_> = names.iter().map(|n| (n.as_str(), n.as_str())).collect();
    let ask = |r: &Room| Ask::Delete(names.iter().map(|n| r.at(n)).collect());
    let (room, w) = world("e2s-15", &all, plain_rules);
    w.job(&ask(&room), replace).unwrap();
    let log = w.lab.log();
    let n = log
        .iter()
        .filter(|l| l.call == Call::Remove && l.at.to_string_lossy().contains(r"\a\"));
    let n = n.map(|l| l.n).nth(2).unwrap();
    drop((w, room));
    let (room, mut w) = world("e2s-15", &all, plain_rules);
    w.cancel = Some(n);
    let r = w.job(&ask(&room), replace).unwrap();
    let left = fs::read_dir(room.at("a")).unwrap().count();
    let done = r.ends.iter().filter(|e| e.end == End::Done).count();
    assert!(left >= 30, "{done} went for good, {left} are left");
}

/// The same for an Undo that has no bin: every copy that is taken back goes for
/// good. And for the old files of a Replace that are only set aside: once the
/// user has said stop, those that are left come back beside the new ones.
#[test]
fn s1_stop_stops_whatever_goes_for_good() {
    let names: Vec<_> = (10..50).map(|n| format!("a/{n}")).collect();
    let old: Vec<_> = (10..50)
        .map(|n| (format!("b/{n}"), format!("old {n}")))
        .collect();
    let all: Vec<_> = names.iter().map(|n| (n.as_str(), n.as_str())).collect();
    let both: Vec<_> = old.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let from: Vec<_> = names.iter().map(String::as_str).collect();
    // The third time that something goes that is no temporary file.
    let third = |w: &World, inside: &str| {
        let log = w.lab.log();
        let goes = |l: &&Line| l.call == Call::Remove && l.at.to_string_lossy().contains(inside);
        log.iter().filter(goes).nth(2).unwrap().n
    };
    let copied = |all: &[(&str, &str)], what| {
        let (room, w) = world(what, &[all, &[("b/", "")]].concat(), no_bin);
        (room, w)
    };
    // Undo.
    let (room, w) = copied(&all, "s1u");
    let id = w.job(&copy(&room, &from, "b"), replace).unwrap().id;
    w.turn(id, Kind::Undo).unwrap();
    let n = third(&w, r"\b\");
    drop((w, room));
    let (room, mut w) = copied(&all, "s1u");
    let id = w.job(&copy(&room, &from, "b"), replace).unwrap().id;
    w.cancel = Some(n);
    let r = w.turn(id, Kind::Undo).unwrap();
    // It is asked before that call, and heard after it.
    let left = 37;
    assert_eq!(fs::read_dir(room.at("b")).unwrap().count(), left, "{r:?}");
    let cancelled = r.ends.iter().filter(|e| e.end == End::Cancelled);
    assert_eq!(cancelled.count(), left);
    // Replace.
    let (room, w) = copied(&[&all[..], &both].concat(), "s1r");
    w.job(&copy(&room, &from, "b"), replace).unwrap();
    let n = third(&w, ".sable-");
    drop((w, room));
    let (room, mut w) = copied(&[&all[..], &both].concat(), "s1r");
    w.cancel = Some(n);
    let r = w.job(&copy(&room, &from, "b"), replace).unwrap();
    let there = seen(&room);
    let back = |n: &u32| there.get(&format!("b/{n} (2)")) == Some(&format!("old {n}"));
    assert_eq!((10..50).filter(back).count(), left, "{:?}", shown(&there));
    let told = |e: &&Ended| matches!(e.notes[..], [Note::OldNamed(_)]);
    assert_eq!(r.ends.iter().filter(told).count(), left);
    clean(&room).unwrap();
}
/// The plan cannot be flushed, and it cannot be cut off either. Nobody knows
/// whether the next start finds it, so it is not said that it was refused.
#[test]
fn s2_not_refused_when_nobody_knows() {
    let all = [("a/1", "one"), ("b/", "")];
    let (room, w) = world("s2", &all, two_drives);
    begin(&w, &moved(&room, &["a/1"], "b"), replace);
    let n = w
        .lab
        .log()
        .iter()
        .rfind(|l| l.call == Call::Flush)
        .unwrap()
        .n;
    drop((w, room));
    let (room, w) = world("s2", &all, |r| Rules {
        always: [Call::Flush, Call::Reserve]
            .map(|c| (c, r"\home".to_owned(), 1117))
            .to_vec(),
        from: n,
        ..two_drives(r)
    });
    let id = begin(&w, &moved(&room, &["a/1"], "b"), replace);
    let r = w.engine.run(id, &Unwatched, false);
    assert_eq!(r, Outcome::Halted(Trouble::Journal(1117)));
    assert!(read(&room, "a/1").is_some() && w.engine.open_jobs() == [id]);
    drop(w);
    let w = World::new(&room, two_drives(&room)).unwrap();
    w.repair(replace).unwrap();
    assert!(super::found::has(&room, "one") && w.engine.open_jobs().is_empty());
}

// --- Steps that no test misses -------------------------------------------
// These are green at 100a95d. Each turns red when one check is taken out that
// the ordinary tests did not notice.

/// `whole_already`: the temporary file is still the one on record.
#[test]
fn g1_somebody_writes_into_our_file_while_we_ask() {
    let (room, w) = world("e2s-g1", &[("a/1", "one"), ("b/", "")], two_drives);
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    files(&room, &[("b/1", "somebody's")]);
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
        panic!()
    };
    let temp = temporary(id, 0).to_string();
    fs::write(room.at("b").join(temp), "xxx and more").unwrap();
    w.engine.answer(id, &[(q[0].id, Answer::Both)]).unwrap();
    w.engine.run(id, &Unwatched, false);
    assert_eq!(read(&room, "b/1 (2)").as_deref(), Some("one"));
}
/// `turn`: the file that is moved is the one that was chosen.
#[test]
fn g3_another_file_has_the_name_by_then() {
    let (room, w) = world("e2s-g3", &[("a/1", "one"), ("b/", "")], plain_rules);
    let id = begin(&w, &moved(&room, &["a/1"], "b"), replace);
    fs::rename(room.at("a/1"), room.at("a/mine")).unwrap();
    files(&room, &[("a/1", "another file")]);
    w.engine.run(id, &Unwatched, false);
    assert_eq!(read(&room, "a/1").as_deref(), Some("another file"));
}
/// S16. The user ends a move to a stick. Its temporary file is taken away, and
/// then the worker goes. The old file over there has the size and the time of
/// the new one, and is still the old one.
#[test]
fn s16_an_old_file_that_looks_like_the_new_one() {
    let go = |cancel, stop| {
        let room = Room::new("s16");
        files(&room, &[("a/1", "new"), ("b/1", "old")]);
        for at in ["a/1", "b/1"] {
            let file = fs::File::options().write(true).open(room.at(at)).unwrap();
            let when = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
            file.set_modified(when).unwrap()
        }
        let rules = Rules {
            stop,
            ..a_stick(&room)
        };
        let mut w = World::new(&room, rules).unwrap();
        w.cancel = cancel;
        let _ = w.job(&moved(&room, &["a/1"], "b"), replace);
        let log = w.lab.log();
        (room, log)
    };
    let log = go(None, None).1;
    let copied = log.iter().find(|l| l.call == Call::Copy).unwrap().n;
    let mut seen = 0;
    for cancel in copied..log.last().unwrap().n {
        let log = go(Some(cancel), None).1;
        let taken = |l: &&Line| l.call == Call::Remove && l.at.to_string_lossy().ends_with(".tmp");
        let Some(taken) = log.iter().find(taken) else {
            continue;
        };
        let room = go(Some(cancel), Some(crate::lab::Stop::After(taken.n))).0;
        let w = World::new(&room, a_stick(&room)).unwrap();
        let r = w.repair(replace).unwrap();
        assert_eq!(r[0].ends[0].end, End::Cancelled, "at {cancel}: {r:?}");
        assert_eq!(read(&room, "a/1").as_deref(), Some("new"));
        assert_eq!(read(&room, "b/1").as_deref(), Some("old"));
        seen += 1
    }
    assert!(seen > 0)
}
/// `give_up`: an old file that is set aside over there is looked after.
#[test]
fn g9_an_old_file_set_aside_on_a_drive_that_is_gone() {
    let all = [("a/1", "new"), ("b/1", "old")];
    let (room, w) = world("e2s-g9", &all, two_drives_no_bin);
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    w.engine.run(id, &Unwatched, false);
    let to = room.at(r"b\1");
    let log = w.lab.log();
    let named = |l: &&Line| {
        l.call == Call::Rename && l.to.as_ref().is_some_and(|t| crate::names::plain(t) == to)
    };
    let n = log.iter().find(named).unwrap().n;
    drop((w, room));
    let (room, w) = world("e2s-g9", &all, |r| Rules {
        pull: Some((n, drive(2, Fs::Ntfs).id)),
        ..two_drives_no_bin(r)
    });
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    w.engine.run(id, &Unwatched, false);
    w.engine.run(id, &Stop, true);
    w.lab.put_back();
    drop(w);
    let w = World::new(&room, two_drives_no_bin(&room)).unwrap();
    w.repair(replace).unwrap();
    assert!(read(&room, "b/1").is_some(), "{:?}", shown(&seen(&room)));
}
