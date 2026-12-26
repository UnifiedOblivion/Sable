//! Who hears of what: reports that nobody has seen, a job that was ended when
//! nobody was there to hear it, and files that an open job still needs.
use super::{
    found::{begin, copy, ends_with, moved, read, world},
    second_s::left_aside,
    worker::{report, rules, worker, Window},
    world::*,
};
use crate::{engine::nothing_of, job::*, journal, lab::*, plan::*, run::*, sys::*, talk::*};
use platform_win::turn::Turn;
use std::{
    io,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const SOON: Duration = Duration::from_secs(10);
/// Everything a window hears that has just come, however long the worker takes
/// to come up, and what follows until it is quiet.
fn all_of(window: &Window) -> Vec<(u128, Hear)> {
    // Its answer comes after all that a window is told when it comes.
    let last = window.client.past();
    let next = || Some(window.any(SOON).expect("an answer")).filter(|h| h.0 != last);
    let mut all: Vec<_> = std::iter::from_fn(next).collect();
    all.extend(std::iter::from_fn(|| {
        window.any(Duration::from_millis(300))
    }));
    all
}
/// How long a worker stays when its windows have gone.
const STAYS: u64 = 1000;
fn until(what: &str, is: impl Fn() -> bool) {
    let begun = Instant::now();
    while !is() {
        assert!(begun.elapsed() < SOON, "{what}");
        std::thread::sleep(Duration::from_millis(10))
    }
}
/// A drive so slow that there is time to say something.
fn slow(room: &Room) -> Rules {
    Rules {
        hook: Some(Box::new(|_, _, _| {
            std::thread::sleep(Duration::from_millis(1))
        })),
        ..two_drives(room)
    }
}
fn many(room: &Room) -> Ask {
    let names: Vec<_> = (0..60).map(|n| format!("a/{n}")).collect();
    let all: Vec<_> = names.iter().map(|n| (n.as_str(), "content")).collect();
    files(room, &all);
    files(room, &[("b/", "")]);
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    moved(room, &names, "b")
}
/// Some of them have moved, and nothing goes on with the others.
fn ended_in_the_middle(room: &Room) {
    let job = journal::jobs_in(&room.at("home")).pop().unwrap();
    let ends = job.settled.expect("it is over");
    let done = ends.iter().filter(|e| e.end == End::Done).count();
    let not = ends.iter().filter(|e| e.end == End::Cancelled).count();
    assert!(job.cancelled && not > 0 && done + not == 60, "{done} {not}");
    let there = |at: &str| std::fs::read_dir(room.at(at)).unwrap().count();
    assert_eq!((there("a"), there("b")), (not, done));
    assert!(!journal::has_cancels(&room.at("home")));
}

/// S6: a report waits for a window that shows it, over the end of any worker.
#[test]
fn a_report_comes_until_somebody_has_seen_it() {
    let room = Room::new("told");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let home = room.at("home");
    let (_, w) = worker(&room, rules(), STAYS);
    let window = Window::of(&room);
    let n = window.client.ask(copy(&room, &["a/1", "a/not"], "b"));
    let first = report(window.end(n, replace));
    assert_eq!((first.done, first.rest.len()), (1, 1));
    // It heard it, and went before it could show it.
    drop(window);
    w.join().unwrap().unwrap();
    assert!(journal::has_news(&home) && !journal::has_open_jobs(&home));

    let (_, w) = worker(&room, rules(), STAYS);
    let window = Window::of(&room);
    window.client.resume();
    let all = all_of(&window);
    assert!(all.contains(&(n, Hear::Ended(first.clone()))), "{all:?}");
    window.client.seen(first.id);
    until("it is on record", || !journal::has_news(&home));
    drop(window);
    w.join().unwrap().unwrap();

    let (_, w) = worker(&room, rules(), STAYS);
    let window = Window::of(&room);
    window.client.resume();
    let all = all_of(&window);
    assert!(all.iter().all(|h| matches!(h.1, Hear::Hello(_))), "{all:?}");
    drop(window);
    w.join().unwrap().unwrap();
}
/// A job of another version is one word to the first window that comes, and
/// none after that window has shown it.
#[test]
fn a_job_of_another_version_is_told_once() {
    let room = Room::new("told-strange");
    let home = room.at("home");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("journal"), journal::of_another_version(5)).unwrap();
    let words = [Some(Hear::Strange(1)), Some(Hear::Strange(1)), None];
    for (round, word) in words.into_iter().enumerate() {
        assert_eq!(journal::has_news(&home), word.is_some());
        let (_, w) = worker(&room, rules(), STAYS);
        let window = Window::of(&room);
        window.client.resume();
        let mut all: Vec<_> = all_of(&window).into_iter().map(|h| h.1).collect();
        all.retain(|h| !matches!(h, Hear::Hello(_)));
        assert_eq!(all, word.into_iter().collect::<Vec<_>>());
        // The first one went before it could show it.
        if round == 1 {
            window.client.seen_lost();
            until("it is on record", || !journal::has_news(&home))
        }
        drop(window);
        w.join().unwrap().unwrap();
    }
}
/// Which name each thing has in the end that the request names, when that is
/// not the one it was asked with: from the plan, from an answer, or from the
/// last moment. Not of what lies in a folder.
#[test]
fn the_report_says_which_name_it_got() {
    let set = || {
        let room = Room::new("named");
        let all = [
            ("a/1", "one"),
            ("a/d/2", "two"),
            ("a/New folder/", ""),
            ("b/1", "old one"),
            ("b/d/2", "old two"),
            ("b/e", "e"),
            ("c/", ""),
        ];
        files(&room, &all);
        files(
            &room,
            &[("$Recycle.Bin/S-1-5-21-0-0-0-1/$R1", "thrown away")],
        );
        files(&room, &[("$Recycle.Bin/S-1-5-21-0-0-0-1/$I1", "b/e")]);
        room
    };
    /// A request, and what it names with the name that has in the end.
    type Named = (fn(&Room) -> Ask, &'static [(&'static str, &'static str)]);
    let asks: [Named; 7] = [
        (
            |r| Ask::Copy(vec![r.at("a/1"), r.at("a/d")], r.at("a"), true),
            &[(r"a\1", "1 (2)"), (r"a\d", "d (2)")],
        ),
        // One gets a number, and so does one in the folder that is there.
        (|r| copy(r, &["a/1", "a/d"], "b"), &[(r"a\1", "1 (2)")]),
        (|r| moved(r, &["a/1", "a/d"], "b"), &[(r"a\1", "1 (2)")]),
        (
            |r| Ask::Rename(vec![(r.at("b/1"), name("e"))]),
            &[(r"b\1", "e (2)")],
        ),
        (
            |r| Ask::NewFolder(r.at("a"), name("New folder")),
            &[(r"a\New folder (2)", "New folder (2)")],
        ),
        (
            |r| Ask::Restore(vec![r.at(r"$Recycle.Bin\S-1-5-21-0-0-0-1\$R1")]),
            &[(r"b\e (2)", "e (2)")],
        ),
        // Nothing has another name than it was to have.
        (|r| Ask::Rename(vec![(r.at("b/1"), name("3"))]), &[]),
    ];
    for (ask, want) in asks {
        for cut in [false, true] {
            let room = set();
            let world = World::new(&room, plain_rules(&room)).unwrap();
            let r = world.job(&ask(&room), both).unwrap();
            let (all, n) = (r.ends.len(), world.lab.count());
            let of = |room: &Room, r: &crate::talk::Report| {
                let one = |(at, e): &(std::path::PathBuf, Ended)| match &e.notes[..] {
                    [Note::Named(name)] if e.end == End::Done => {
                        let at = at.strip_prefix(room.path()).unwrap();
                        (at.to_string_lossy().into_owned(), name.to_string())
                    }
                    _ => panic!("{r:?}"),
                };
                r.rest.iter().map(one).collect::<Vec<_>>()
            };
            let want: Vec<_> = want.iter().map(|w| (w.0.into(), w.1.into())).collect();
            let said = world.engine.report(r.id).unwrap();
            assert_eq!((of(&room, &said), said.done), (want.clone(), all as u32));
            drop(world);
            // It is no news, and is told as it was, by a new worker too.
            assert!(!journal::has_news(&room.at("home")));
            let world = World::new(&room, plain_rules(&room)).unwrap();
            assert!(world.engine.unseen().is_empty());
            assert_eq!(world.engine.report(r.id).unwrap(), said);
            drop(world);
            if !cut {
                continue;
            }
            // And the same when the job was cut and went on.
            for n in (1..=n).step_by(3) {
                let room = set();
                let stop = Rules {
                    stop: Some(Stop::After(n)),
                    ..plain_rules(&room)
                };
                if let Ok(world) = World::new(&room, stop) {
                    let _ = world.job(&ask(&room), both);
                }
                let world = World::new(&room, plain_rules(&room)).unwrap();
                world.repair(both).unwrap();
                if let Some(job) = world.engine.jobs().pop() {
                    let said = world.engine.report(job.id).unwrap();
                    assert_eq!(of(&room, &said), want, "after {n}")
                }
            }
        }
    }
    // The name is taken when the job is at work, and the user keeps both.
    let room = set();
    let world = World::new(&room, plain_rules(&room)).unwrap();
    let id = begin(&world, &moved(&room, &["a/1"], "c"), both);
    files(&room, &[("c/1", "since")]);
    let Outcome::Waiting(q) = world.engine.run(id, &Unwatched, false) else {
        panic!()
    };
    let answers = [(q[0].id, Answer::Both)];
    world.engine.answer(id, &answers).unwrap();
    world.engine.run(id, &Unwatched, false);
    let said = world.engine.report(id).unwrap();
    assert_eq!(said.rest[0].1.notes, [Note::Named(name("1 (2)"))]);
    assert_eq!((said.done, said.rest.len()), (1, 1));
}
/// Of folders with several files, ended at every moment: how many files came,
/// and which of the rest are folders. A folder that was left out in the plan is
/// one of these too, and what is not there at all is none.
#[test]
fn the_report_tells_files_from_folders() {
    // Small files come in one batch, all or none. A large one parts it.
    let large = "2".repeat((1 << 20) + 1);
    let all = [
        ("a/d/1", "one"),
        ("a/d/2", &large),
        ("a/d/e/3", "three"),
        ("a/d/e/4", "four"),
        ("a/d/f/", ""),
        ("a/g/5", "five"),
        ("b/g", "a file"),
    ];
    let skip = |q: &Question| match q.answers.contains(&Answer::Skip) {
        true => Answer::Skip,
        false => both(q),
    };
    // The places of the folders, by their names.
    let folders = |r: &crate::talk::Report| {
        let one =
            |at: &std::path::Path| "defg".contains(&*at.file_name().unwrap().to_string_lossy());
        let all = r.rest.iter().enumerate().filter(|(_, it)| one(&it.0));
        all.map(|(n, _)| n as u32).collect::<Vec<_>>()
    };
    for ask in [copy, moved] {
        let run = |cancel| {
            let (room, mut w) = world("parts", &all, two_drives);
            w.cancel = cancel;
            let ask = ask(&room, &["a/not", "a/g", "a/d"], "b");
            let id = w.job(&ask, skip).unwrap().id;
            let came = tree(&room.at("b/d"));
            let came = came.values().filter(|c| !c.is_empty()).count();
            let said = w.engine.report(id).unwrap();
            // One that came with a word to it, as when its source stays after
            // a Cancel, is in `rest`, and whoever shows this counts it there.
            let word = |(n, e): (usize, &Ended)| {
                e.end == End::Done && !e.well() && !said.folders.contains(&(n as u32))
            };
            let words = said.rest.iter().map(|it| &it.1).enumerate();
            let words = words.filter(|it| word(*it)).count();
            assert_eq!(said.files as usize + words, came, "{cancel:?}: {said:?}");
            assert_eq!(said.folders, folders(&said), "{cancel:?}: {said:?}");
            assert!(said.done >= said.files && said.folders.len() < said.rest.len());
            (said, w.lab.count())
        };
        let (whole, n) = run(None);
        assert_eq!((whole.files, whole.rest.len()), (4, 2), "{whole:?}");
        assert!(whole.done > 4 && whole.folders.len() == 1, "{whole:?}");
        let cut: Vec<_> = (1..=n).step_by(3).map(|n| run(Some(n)).0).collect();
        // Some files had come and some had not, beside a folder that was made;
        // and there were folders that had not come.
        let half = |r: &crate::talk::Report| (1..4).contains(&r.files) && r.done > r.files;
        assert!(cut.iter().any(half), "{cut:?}");
        assert!(cut.iter().any(|r| r.folders.len() > 1), "{cut:?}");
    }
    // Nothing is left to be done: there is no job, and the report is the same.
    let (room, w) = world("parts-none", &all, two_drives);
    let mut draft = w.engine.plan(1, &copy(&room, &["a/not", "a/g"], "b"));
    let skips: Vec<_> = draft.questions.iter().map(|q| (q.id, skip(q))).collect();
    draft.answer(&*w.lab, &skips);
    let (id, plan) = w.engine.begin(draft).unwrap();
    let said = nothing_of(id, &plan);
    assert!(w.engine.report(id).is_none() && plan.items.is_empty());
    assert_eq!((said.done, said.files, said.rest.len()), (0, 0, 2));
    assert_eq!(said.folders, folders(&said), "{said:?}");
    assert_eq!(said.folders.len(), 1);
}
/// S13 and S5: a job that is over and seen, and only has something to clear
/// away on a drive that is not there, is not told as one that is at work.
#[test]
fn what_is_only_cleared_away_is_not_told() {
    let (room, w, said) = left_aside();
    let id = w.engine.open_jobs()[0];
    let number = w.engine.job(id).unwrap().plan.number;
    assert!(w.engine.report(id).is_some(), "{said:?}");
    let gone = || Rules {
        always: vec![(Call::Folder, r"\b".into(), 1167)],
        // The window comes while the worker still looks at it.
        hook: Some(Box::new(|_, call, at| {
            if call == Call::Folder && ends_with(at, r"\b") {
                std::thread::sleep(Duration::from_millis(200))
            }
        })),
        ..two_drives_no_bin(&room)
    };
    drop(w);
    for seen in [false, true] {
        let (_, w) = worker(&room, gone(), STAYS);
        let window = Window::of(&room);
        window.client.resume();
        let all = all_of(&window);
        let about: Vec<_> = all.iter().filter(|h| h.0 == number).collect();
        let ended = |h: &&(u128, Hear)| matches!(&h.1, Hear::Ended(r) if r.id == id);
        assert_eq!(about.is_empty(), seen, "{about:?}");
        assert!(about.iter().all(ended), "{about:?}");
        window.client.seen(id);
        let on_record = || journal::jobs_in(&room.at("home"))[0].seen;
        until("it is on record", on_record);
        drop(window);
        w.join().unwrap().unwrap();
        assert!(journal::has_open_jobs(&room.at("home")));
    }
}

/// S9: no worker can be had. That the job was ended is on the disk before the
/// window hears that, and the next worker knows it before it does anything.
#[test]
fn s9_ended_while_nobody_is_there() {
    let room = Room::new("nobody-hears");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let home = room.at("home");
    let world = World::new(&room, two_drives(&room)).unwrap();
    let draft = world.engine.plan(9, &moved(&room, &["a/1"], "b"));
    world.engine.begin(draft).unwrap();
    drop(world);
    // The job was asked for by another window, in another process.
    let window = Window::new(&room, || Err(io::Error::from_raw_os_error(2)));
    window.client.cancel(9);
    assert_eq!(window.next(9), Hear::NoWorker(2));
    assert!(journal::has_cancels(&home));
    drop(window);

    let (_, w) = worker(&room, two_drives(&room), 200);
    let window = Window::of(&room);
    window.client.resume();
    let r = report(window.next_end(9));
    assert_eq!(r.rest[0].1.end, End::Cancelled, "{r:?}");
    drop(window);
    w.join().unwrap().unwrap();
    assert!(!journal::has_cancels(&home) && !journal::has_open_jobs(&home));
    assert_eq!(shown(&seen(&room)), ["a/", "a/1=one", "b/"]);
}
/// The same when a worker is there after all, and at work.
#[test]
fn s9_a_worker_finds_what_was_left_for_the_next_one() {
    let room = Room::new("left-word");
    let ask = many(&room);
    let (_, w) = worker(&room, slow(&room), 200);
    let window = Window::of(&room);
    let n = window.client.ask(ask);
    assert!(matches!(window.next(n), Hear::Begun(..)));
    journal::leave_cancel(&room.at("home"), n).unwrap();
    window.next_end(n);
    drop(window);
    w.join().unwrap().unwrap();
    ended_in_the_middle(&room)
}
/// The user ends a job and closes the window at once.
#[test]
fn s9_a_window_that_goes_right_after() {
    let room = Room::new("goes-after");
    let ask = many(&room);
    let (_, w) = worker(&room, slow(&room), 200);
    let window = Window::of(&room);
    let n = window.client.ask(ask);
    assert!(matches!(window.next(n), Hear::Begun(..)));
    window.client.cancel(n);
    drop(window);
    // The program may end here, and nobody would say it again.
    let home = room.at("home");
    let left = journal::has_cancels(&home);
    assert!(left || journal::jobs_in(&home)[0].cancelled);
    w.join().unwrap().unwrap();
    ended_in_the_middle(&room)
}

/// The program is to be replaced. That waits for the worker, which stops in
/// the middle of its job, and the next one goes on with it. While it cannot
/// stop, whoever waits hears that.
#[test]
fn the_program_waits_for_its_worker() {
    let room = Room::new("make-way");
    let home = room.at("home");
    assert!(
        crate::work::make_way(&home, Duration::ZERO),
        "there is none"
    );
    let ask = many(&room);
    let hook: Hook = Box::new(|n, call, _| {
        // The first file takes long, and cannot be broken off.
        let first = call == Call::Copy && n < 700;
        std::thread::sleep(Duration::from_millis(if first { 700 } else { 1 }))
    });
    let rules = Rules {
        hook: Some(hook),
        ..two_drives(&room)
    };
    let (_, w) = worker(&room, rules, 60_000);
    let window = Window::of(&room);
    let n = window.client.ask(ask);
    assert!(matches!(window.next(n), Hear::Begun(..)));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!crate::work::make_way(&home, Duration::from_millis(100)));
    assert!(crate::work::make_way(&home, SOON));
    while window.any(SOON).expect("it says that it leaves") != (0, Hear::Leaving) {}
    assert_eq!(w.join().unwrap().unwrap(), crate::work::Left::Asked);
    assert!(journal::has_open_jobs(&home), "it was in the middle");
    // The window still waits, and hears the end from the next one.
    let (_, w) = worker(&room, two_drives(&room), 200);
    assert_eq!(report(window.next_end(n)).done, 60);
    drop(window);
    w.join().unwrap().unwrap();
    clean(&room).unwrap()
}

/// B-3: a window whose job has stopped for an update starts nobody before that
/// had its time, or the next worker would often have the lock first. When none
/// comes, or when one gives up, the job goes on by itself. Each time that takes
/// one more worker than before, and no other.
#[test]
fn a_window_leaves_an_update_its_time() {
    for comes in [true, false] {
        let room = Room::new("its-time");
        let (home, ask) = (room.at("home"), many(&room));
        // The last one is the first.
        let labs: Vec<_> = [two_drives, two_drives, two_drives, slow]
            .map(|rules| Lab::new(room.path(), rules(&room)))
            .into();
        let other = labs[0].clone();
        let (labs, workers) = (Mutex::new(labs), Arc::new(Mutex::new(vec![])));
        let (all, at) = (workers.clone(), home.clone());
        let started = move || {
            let lab = labs.lock().unwrap().pop().expect("far too many");
            let at = at.clone();
            let work = move || crate::work::run(lab, &at, Duration::from_millis(300));
            all.lock().unwrap().push(std::thread::spawn(work));
            Ok(())
        };
        let count = || workers.lock().unwrap().len();
        let window = Window::new(&room, started);
        let n = window.client.ask(ask);
        assert!(matches!(window.next(n), Hear::Begun(..)));
        assert!(crate::work::make_way(&home, SOON));
        // An update that is as late as none ever is.
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(count(), 1, "somebody was started for the job");
        assert!(journal::has_open_jobs(&home), "it was in the middle");
        if comes {
            let lock = crate::work::lock(&*other, &home);
            drop(lock.expect("nobody else has it"))
        }
        let end = window.within(2 * SOON, n).expect("the job goes on");
        assert_eq!((report(end).done, count()), (60, 2));
        drop(window);
        for w in workers.lock().unwrap().drain(..) {
            w.join().unwrap().unwrap();
        }
        clean(&room).unwrap()
    }
}

/// Windows' own engine does something for somebody else of Sable. The job comes
/// after that, and says that it waits.
#[test]
fn a_job_that_waits_for_windows_says_so() {
    let room = Room::new("waits");
    files(&room, &[("a/1", "one")]);
    // Another run of these tests may have it for a while. A worker that has
    // nothing to do does not wait that long.
    let turn = Turn::take(|| true).unwrap();
    let (_, w) = worker(&room, from_a_server(&room), 200);
    let window = Window::of(&room);
    let new = crate::names::Name::text("2").unwrap();
    let n = window.client.ask(Ask::Rename(vec![(room.at("a/1"), new)]));
    let until = Instant::now() + SOON;
    while window.any(SOON) != Some((n, Hear::Waits(None))) {
        assert!(Instant::now() < until, "it does not say so")
    }
    assert_eq!(read(&room, "a/1").as_deref(), Some("one"));
    drop(turn);
    assert_eq!(report(window.next_end(n)).done, 1);
    assert_eq!(read(&room, "a/2").as_deref(), Some("one"));
    drop(window);
    w.join().unwrap().unwrap();
}

/// Writes down every word on how far a job is, and before which call it came:
/// the next one, or the one that is not over yet.
struct Words(Arc<Lab>, Mutex<Vec<(u64, Progress)>>);
impl Watch for Words {
    fn progress(&self, p: Progress) {
        let done = self.0.log().len() as u64;
        self.1.lock().unwrap().push((done + 1, p))
    }
}
fn words(w: &World, id: JobId, resumed: bool) -> (Outcome, Vec<(u64, Progress)>) {
    let words = Words(w.lab.clone(), Mutex::default());
    let outcome = w.engine.run(id, &words, resumed);
    (outcome, words.1.into_inner().unwrap())
}
/// A job of small files is one batch, and nothing of it is settled before the
/// last one is written. On a slow drive that takes long, and it is told all the
/// same: file by file, never back, and full at the end.
#[test]
fn a_batch_says_how_far_it_is() {
    type Case = (Call, fn(&Room) -> Rules, fn(&Room) -> Ask, usize);
    fn a(r: &Room) -> Vec<std::path::PathBuf> {
        (0..60).map(|n| r.at(&format!("a/{n}"))).collect()
    }
    let all: [Case; 5] = [
        (Call::Copy, two_drives, |r| Ask::Move(a(r), r.at("b")), 50),
        (
            Call::Copy,
            two_drives,
            |r| Ask::Copy(a(r), r.at("b"), false),
            50,
        ),
        // Windows' own engine, which says it twenty times a second.
        (
            Call::Shell,
            from_a_server,
            |r| Ask::Copy(a(r), r.at("b"), false),
            1,
        ),
        (Call::Shell, plain_rules, |r| Ask::Recycle(a(r)), 50),
        (Call::Remove, plain_rules, |r| Ask::Delete(a(r)), 50),
    ];
    for (call, rules, ask, least) in all {
        let room = Room::new("words");
        many(&room);
        let w = World::new(&room, rules(&room)).unwrap();
        let ask = ask(&room);
        let id = begin(&w, &ask, replace);
        let (outcome, words) = words(&w, id, false);
        assert!(matches!(outcome, Outcome::Settled(_)), "{outcome:?}");
        // Said before the last of the calls that take the time was over.
        let log = w.lab.log();
        let last = log.iter().rfind(|l| l.call == call).unwrap().n;
        let what = format!("{call:?}: {words:?}");
        let mut inside: Vec<_> = words.iter().filter(|w| w.0 <= last).collect();
        inside.retain(|w| (1..60).contains(&w.1.items));
        inside.dedup_by_key(|w| w.1.items);
        assert!(inside.len() >= least, "{what}");
        let far = |w: &(u64, Progress)| (w.1.items, w.1.bytes);
        assert!(words.is_sorted_by_key(far), "{what}");
        let writes = matches!(ask, Ask::Copy(..) | Ask::Move(..));
        let bytes = if writes { 420 } else { 0 };
        let last = words.last().unwrap().1;
        assert_eq!((last.items, last.all_items), (60, 60), "{what}");
        assert_eq!((last.bytes, last.all_bytes), (bytes, bytes), "{what}");
    }
}
/// What was done before a question, or by the last worker, still counts.
#[test]
fn a_job_that_goes_on_is_as_far_as_it_was() {
    let room = Room::new("as-far");
    let ask = many(&room);
    let w = World::new(&room, two_drives(&room)).unwrap();
    let id = begin(&w, &ask, replace);
    // The name of the last one is taken when its turn comes.
    files(&room, &[("b/59", "another")]);
    let (Outcome::Waiting(q), _) = words(&w, id, false) else {
        panic!()
    };
    let far = |w: &(u64, Progress)| w.1.items >= 59 && w.1.bytes >= 59 * 7;
    w.engine.answer(id, &[(q[0].id, Answer::Again)]).unwrap();
    let (_, all) = words(&w, id, false);
    assert!(all.iter().all(far), "{all:?}");
    drop(w);
    // The next worker looks at each of them first.
    let w = World::new(&room, two_drives(&room)).unwrap();
    let (_, all) = words(&w, id, true);
    assert!(far(all.last().unwrap()), "{all:?}")
}
/// What every job said about itself when it began and while it went on.
fn abouts(all: &[(u128, Hear)], number: u128) -> (Vec<About>, Vec<About>) {
    let of = |f: fn(&Hear) -> Option<&About>| {
        let mine = all.iter().filter(|h| h.0 == number);
        mine.filter_map(|h| f(&h.1).cloned()).collect()
    };
    let begun = of(|h| match h {
        Hear::Begun(_, _, about, _) => Some(about),
        _ => None,
    });
    let goes_on = of(|h| match h {
        Hear::Progress(_, about) => Some(about),
        _ => None,
    });
    (begun, goes_on)
}
/// A window hears of a job that another process has asked for which files it is
/// about and where they go: while it runs, when the window comes later, and
/// from the next worker, which has only the journal.
#[test]
fn every_window_hears_what_a_job_is_about() {
    let room = Room::new("about");
    let ask = many(&room);
    let about = About {
        first: room.at(r"a/0"),
        count: 60,
        to: Some(room.at("b")),
    };
    let (_, w) = worker(&room, slow(&room), STAYS);
    let (one, other) = (Window::of(&room), Window::of(&room));
    other.client.resume();
    assert!(matches!(other.any(SOON), Some((0, Hear::Hello(_)))));
    let n = one.client.ask(ask);
    let is_told = |all: &[(u128, Hear)]| {
        let (begun, goes_on) = abouts(all, n);
        assert!(!begun.is_empty() && !goes_on.is_empty(), "{all:?}");
        for said in begun.iter().chain(&goes_on) {
            assert_eq!(*said, about)
        }
    };
    assert!(matches!(one.next(n), Hear::Begun(..)));
    let late = Window::of(&room);
    late.client.resume();
    for window in [&other, &late] {
        let mut all = vec![];
        while matches!(abouts(&all, n), (begun, goes_on) if begun.is_empty() || goes_on.is_empty())
        {
            all.push(window.any(SOON).expect("it hears of it"))
        }
        is_told(&all)
    }
    crate::work::make_way(&room.at("home"), SOON);
    w.join().unwrap().unwrap();
    drop((one, other, late));

    let (_, w) = worker(&room, slow(&room), STAYS);
    let window = Window::of(&room);
    window.client.resume();
    let mut all = vec![];
    while !all.iter().any(|h| matches!(h, (_, Hear::Ended(_)))) {
        all.push(window.any(SOON).expect("it goes on"))
    }
    is_told(&all);
    // A step back is about the same files.
    let Some((_, Hear::Ended(r))) = all.pop() else {
        panic!()
    };
    let n = window.client.undo(r.id);
    let Hear::Begun(_, Kind::Undo, of, _) = window.next(n) else {
        panic!()
    };
    assert_eq!(of, about);
    window.next_end(n);
    drop(window);
    w.join().unwrap().unwrap();
}
/// What a job says of itself, by what it was asked for: as the user named it,
/// and not the files that lie in it.
#[test]
fn what_each_request_is_about() {
    let (at, to) = (|s: &str| std::path::PathBuf::from(s), r"C:\to");
    let two = || vec![at(r"C:\a\dir"), at(r"C:\a\2")];
    let name = |s: &str| crate::names::Name::text(s).unwrap();
    let about = |ask: Ask| About::of(&ask);
    let some = |first: &str, count, to: Option<&str>| About {
        first: at(first),
        count,
        to: to.map(at),
    };
    let dir = r"C:\a\dir";
    assert_eq!(
        about(Ask::Copy(two(), at(to), false)),
        some(dir, 2, Some(to))
    );
    assert_eq!(about(Ask::Move(two(), at(to))), some(dir, 2, Some(to)));
    assert_eq!(about(Ask::Recycle(two())), some(dir, 2, None));
    assert_eq!(about(Ask::Delete(two())), some(dir, 2, None));
    let pairs = vec![(at(dir), name("x")), (at(r"C:\a\2"), name("y"))];
    assert_eq!(about(Ask::Rename(pairs)), some(dir, 2, None));
    let new = Ask::NewFolder(at(r"C:\a"), name("new"));
    assert_eq!(about(new), some(r"C:\a\new", 1, None));
}

/// B34, below the worker: a file or a name that an open job needs is left as
/// it is, and what else was asked for is done.
#[test]
fn b34_what_an_open_job_needs_stays() {
    let all = [("a/1", "one"), ("a/2", "two"), ("a/3", "three"), ("c/", "")];
    let (room, w) = world("b34", &all, two_drives);
    files(&room, &[("b/", "")]);
    let first = w.job(&copy(&room, &["a/1"], "c"), replace).unwrap();
    let id = begin(&w, &moved(&room, &["a/2", "c/1"], "b"), replace);
    let number = w.engine.job(id).unwrap().plan.number;
    let needed = Trouble::InJob(number);
    let not = |r: &super::world::Report| {
        let all = r.not.iter().map(|(p, e)| (p.clone(), e.end.clone()));
        all.collect::<Vec<_>>()
    };
    let one = |p: &str| vec![(room.at(&p.replace('/', "\\")), End::Failed(needed.clone()))];
    // To take it away, also with the folder it is in.
    for ask in [Ask::Recycle, Ask::Delete] {
        let r = w.job(&ask(vec![room.at("a/2")]), |_| Answer::Yes).unwrap();
        assert!(not(&r) == one("a/2") && r.ends.is_empty(), "{r:?}");
    }
    let r = w.job(&Ask::Recycle(vec![room.at("a")]), replace).unwrap();
    assert_eq!(not(&r), one("a"));
    // To take the name it will have. What else was asked for is done.
    files(&room, &[("d/2", "another")]);
    let r = w.job(&copy(&room, &["d/2", "a/3"], "b"), replace).unwrap();
    assert!(
        not(&r) == one("d/2") && r.ends.len() == 1 && r.all_done(),
        "{r:?}"
    );
    // Undo does all of it or nothing.
    let why = w.turn(first.id, Kind::Undo).unwrap_err();
    assert_eq!(why, [(room.at(r"c\1"), needed)]);
    // To read it takes nothing from it.
    let r = w.job(&copy(&room, &["a/2"], "d"), both).unwrap();
    assert!(r.not.is_empty() && r.all_done(), "{r:?}");
    // It still comes to its end as if nobody had asked.
    assert!(matches!(
        w.engine.run(id, &Unwatched, true),
        Outcome::Settled(_)
    ));
    assert_eq!(read(&room, "b/2").as_deref(), Some("two"));
    assert_eq!(read(&room, "b/1").as_deref(), Some("one"));
}
