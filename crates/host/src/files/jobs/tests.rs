use super::{
    room::Room,
    words::{doing, how_far, over, turn},
    *,
};
use platform_win::now;
use std::{
    sync::{atomic::Ordering::SeqCst, mpsc},
    time::{Duration, Instant},
};

/// Jobs in a room, and whether they rang.
struct Stage {
    room: Arc<Room>,
    jobs: Jobs,
    rung: mpsc::Receiver<()>,
    said: Vec<Said>,
}
impl Stage {
    fn new(what: &str) -> Self {
        Self::of(Room::new(what))
    }
    fn of(room: Arc<Room>) -> Self {
        let (ring, rung) = mpsc::channel();
        let ring = Mutex::new(ring);
        let ring = move || {
            let _ = ring.lock().unwrap().send(());
        };
        Self {
            jobs: Jobs::new(&room.home(), room.start(), ring),
            room,
            rung,
            said: vec![],
        }
    }
    /// Take up what is said until something is so.
    fn until(&mut self, what: &str, mut is: impl FnMut(&Board, &[Said]) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !is(&self.jobs.board, &self.said) {
            let left = end.saturating_duration_since(Instant::now());
            let rung = self.rung.recv_timeout(left);
            let all = || self.jobs.board.jobs.iter().map(|j| j.state.clone());
            assert!(rung.is_ok(), "{what}: {:?}", all().collect::<Vec<_>>());
            self.said.extend(self.jobs.take_up(now()))
        }
    }
    /// The worker's last word on a job.
    fn end(&mut self, number: u128) -> Over {
        self.until("an end", |b, _| b.job(number).is_some_and(Job::is_over));
        match &self.jobs.board.job(number).unwrap().state {
            State::Over(over) => over.clone(),
            _ => unreachable!(),
        }
    }
    fn done(&mut self, number: u128) -> Report {
        match self.end(number) {
            Over::Done(report) => report,
            other => panic!("{other:?}"),
        }
    }
    fn asked(&mut self, number: u128) -> Vec<Question> {
        self.until("a question", |b, _| {
            b.job(number).is_some_and(|j| !j.questions().is_empty())
        });
        self.jobs.board.job(number).unwrap().questions().to_vec()
    }
    /// What Undo covers is known by now.
    fn turns(&mut self) {
        self.said.clear();
        self.until("the past", |b, said| {
            !b.stale && said.contains(&Said::Turns)
        })
    }
}

#[test]
fn a_copy_from_the_wish_to_undo_and_back() {
    let mut s = Stage::new("whole");
    let from = [
        s.room.file("a/one.txt", "one"),
        s.room.file("a/two.txt", "two"),
    ];
    let to = s.room.folder("b");
    let n = s.jobs.ask(Ask::Copy(from.to_vec(), to, false));
    let job = s.jobs.board.job(n).unwrap();
    assert!(job.own && !job.begun && job.is_at_work());
    assert_eq!(doing(job), "Copying 2 items to b");
    assert_eq!(s.jobs.board.turn(false), None, "nobody knows yet");
    let report = s.done(n);
    assert_eq!((report.done, report.rest.len()), (2, 0));
    let job = s.jobs.board.job(n).unwrap();
    assert!(job.begun && !job.has_trouble());
    assert_eq!(over(job), "2 items copied");
    assert_eq!(s.room.names("b"), ["one.txt", "two.txt"]);
    s.turns();
    let board = &s.jobs.board;
    let step = board.turn(false).unwrap();
    assert_eq!(board.turn_of(board.job(n).unwrap()), Some(step.clone()));
    assert_eq!(turn(&step), "Undo copying 2 items");
    assert_eq!(board.turn(true), None);
    // Back, by the keys.
    assert!(s.jobs.step(false));
    s.until("the step", |b, _| b.jobs.len() == 2);
    let back = s.jobs.board.jobs[1].number;
    s.done(back);
    assert_eq!(s.room.names("b"), [""; 0]);
    s.turns();
    let board = &s.jobs.board;
    assert_eq!(board.turn(false), None, "there was nothing before");
    let again = board.turn_of(board.job(back).unwrap()).unwrap();
    assert!(again.redo && board.turn(true) == Some(again.clone()));
    // And forward, by the button beside the line.
    let again = s.jobs.turn(&again);
    s.done(again);
    assert_eq!(s.room.names("b"), ["one.txt", "two.txt"]);
    assert_eq!(s.room.read("b/two.txt"), "two");
    drop(s.jobs);
    s.room.end()
}

/// Whoever presses the keys twice takes back two things, one after the other,
/// and a third time says that there is no more.
#[test]
fn steps_come_one_after_another() {
    let mut s = Stage::new("steps");
    for name in ["one", "two"] {
        let name = Name::text(name).unwrap();
        let n = s.jobs.ask(Ask::NewFolder(s.room.at(""), name));
        s.done(n);
    }
    assert_eq!(s.room.names(""), ["home", "one", "two"]);
    for _ in 0..3 {
        assert!(s.jobs.step(false))
    }
    let none = Said::NoTurn { redo: false };
    s.until("all of them", |_, said| said.contains(&none));
    assert_eq!(s.room.names(""), ["home"]);
    // The last that went comes first.
    assert!(s.jobs.step(true));
    s.until("one again", |b, _| {
        b.jobs.len() == 5 && b.jobs.iter().all(Job::is_over)
    });
    assert_eq!(s.room.names(""), ["home", "one"]);
    drop(s.jobs);
    s.room.end()
}

/// Whoever comes to a worker is told of all open jobs. Only one that was not
/// named by then is asked for, and an answer of the worker before says nothing.
#[test]
fn only_a_job_that_was_not_named_has_ended() {
    let mut b = Board::default();
    let begun = || Hear::Begun(9, Kind::Copy, talked::About::default(), vec![]);
    for n in [1, 2] {
        b.hear(n, begun(), 0.);
    }
    b.small.insert(50, Small::Past);
    b.hear(50, Hear::Past(vec![]), 0.);
    b.hear(0, Hear::Hello(VERSION), 0.);
    assert_eq!((&b.unnamed[..], b.is_told), (&[1, 2][..], false));
    b.hear(2, begun(), 0.);
    b.small.insert(51, Small::Past);
    b.hear(51, Hear::Past(vec![]), 0.);
    assert_eq!((&b.unnamed[..], b.is_told), (&[1][..], true));
    // One that leaves names nothing, and the next one does.
    b.hear(0, Hear::Hello(VERSION), 0.);
    b.hear(0, Hear::Leaving, 0.);
    assert!(b.unnamed.is_empty());
    // It is not on record any more, so nobody says that it was cancelled.
    assert_eq!(b.hear(1, Hear::Dropped, 0.), Some(Said::Over(1)));
    assert!(b.job(1).is_none() && b.job(2).is_some());
}
/// The engine counts folders and what lies in them alike. Nothing is called
/// done of which only a part is, no folder is counted as a file, and one that
/// stands there for a file in it has no trouble of its own.
#[test]
fn an_end_counts_no_folder_and_says_what_is_done_in_part() {
    let end = |end, notes: &[Note]| Ended {
        end,
        notes: notes.to_vec(),
    };
    let busy = || end(End::Failed(Trouble::Busy(vec![])), &[]);
    let stays = || end(End::Done, &[Note::Stays(Trouble::NotEmpty)]);
    let full = || end(End::Failed(Trouble::NotEmpty), &[]);
    let (skipped, ended) = (|| end(End::Skipped, &[]), || end(End::Cancelled, &[]));
    let missing = || end(End::Failed(Trouble::Missing), &[]);
    // What is done, with the folders and without. A `/` ends a folder.
    type Rest = Vec<(&'static str, Ended)>;
    type Case = (Kind, usize, [u32; 2], Rest, &'static str, usize);
    let all: [Case; 18] = [
        (Kind::Move, 1, [7, 5], vec![], "“Trip” moved", 0),
        (Kind::Move, 3, [7, 5], vec![], "3 items moved", 0),
        // A flat list, of which each one is known.
        (
            Kind::Copy,
            4,
            [1, 1],
            vec![("a", busy()), ("b", skipped()), ("c", ended())],
            "1 item copied, 1 failed, 1 skipped, 1 cancelled",
            1,
        ),
        (
            Kind::Copy,
            1,
            [0, 0],
            vec![("Trip/", busy())],
            "1 failed",
            1,
        ),
        (
            Kind::Copy,
            1,
            [0, 0],
            vec![("Trip/", skipped())],
            "1 skipped",
            0,
        ),
        // Something in a folder was left. On one drive another folder in it may
        // have gone as a whole.
        (
            Kind::Move,
            1,
            [4, 3],
            vec![("Trip/", stays()), ("Trip/a", busy())],
            "“Trip” partially moved, 1 failed",
            1,
        ),
        (
            Kind::Move,
            1,
            [0, 0],
            vec![("Trip/", stays()), ("Trip/a", skipped())],
            "1 skipped",
            0,
        ),
        (
            Kind::Move,
            2,
            [4, 3],
            vec![
                ("Trip/", stays()),
                ("Trip/sea/", stays()),
                ("Trip/sea/a", skipped()),
            ],
            "Some items moved, 1 skipped",
            0,
        ),
        (
            Kind::Delete,
            1,
            [4, 3],
            vec![("Trip/", full()), ("Trip/a", busy())],
            "3 files deleted, 1 failed",
            1,
        ),
        // Somebody has put something in meanwhile.
        (
            Kind::Move,
            1,
            [4, 3],
            vec![("Trip/", stays())],
            "“Trip” moved",
            1,
        ),
        (
            Kind::Copy,
            1,
            [5, 4],
            vec![("Trip/d/", ended()), ("Trip/d/a", ended())],
            "4 files copied, 1 cancelled",
            0,
        ),
        // Only folders are there by now, or only folders are missing.
        (
            Kind::Copy,
            1,
            [2, 0],
            vec![("Trip/a", ended())],
            "“Trip” partially copied, the rest cancelled",
            0,
        ),
        (
            Kind::Copy,
            1,
            [2, 1],
            vec![("Trip/d/", ended())],
            "1 file copied, the rest cancelled",
            0,
        ),
        // Nobody knows what is in a folder that was not opened, or whether what
        // was named and is not there was one.
        (
            Kind::Copy,
            1,
            [5, 4],
            vec![("Trip/d/", missing())],
            "“Trip” partially copied, 1 failed",
            1,
        ),
        (
            Kind::Copy,
            2,
            [5, 4],
            vec![("a", missing())],
            "Some items copied, 1 failed",
            1,
        ),
        // It has a word to it, and is one more that is done.
        (
            Kind::Copy,
            1,
            [3, 2],
            vec![
                ("Trip/a", end(End::Done, &[Note::InUse])),
                ("Trip/b", busy()),
            ],
            "3 files copied, 1 failed",
            2,
        ),
        (
            Kind::EmptyBin,
            0,
            [9, 7],
            vec![("Trip/", busy())],
            "9 items permanently deleted, 1 failed",
            1,
        ),
        (
            Kind::Undo,
            3,
            [2, 2],
            vec![("a", busy())],
            "Partially undone, 1 failed",
            1,
        ),
    ];
    for (i, (kind, count, [done, files], rest, says, told)) in all.into_iter().enumerate() {
        let mut b = Board::default();
        let about = talked::About {
            first: r"C:\from\Trip".into(),
            count: count as u32,
            to: None,
        };
        b.hear(1, Hear::Begun(9, kind, about, vec![]), 0.);
        let from = Path::new(r"C:\from");
        let folders = rest.iter().enumerate().filter(|(_, r)| r.0.ends_with('/'));
        let folders = folders.map(|(i, _)| i as u32).collect();
        let path = |p: &str| from.join(p.trim_end_matches('/'));
        let rest = rest.into_iter().map(|(p, e)| (path(p), e)).collect();
        let report = Report {
            id: 9,
            kind,
            done,
            rest,
            files,
            folders,
        };
        b.hear(1, Hear::Ended(report), 0.);
        let job = b.job(1).unwrap();
        assert_eq!(
            (over(job).as_str(), job.told().count()),
            (says, told),
            "{i}"
        )
    }
}
/// So many files lie in this folder and below it.
fn files_in(room: &Room, at: &str) -> usize {
    fn count(at: &Path) -> usize {
        let all = std::fs::read_dir(at).into_iter().flatten().flatten();
        all.map(|e| match e.file_type().unwrap().is_dir() {
            true => count(&e.path()),
            false => 1,
        })
        .sum()
    }
    count(&room.at(at))
}
/// `a/trip` with twelve files in three folders, and one with nothing in it.
fn trip(room: &Room, text: &str) -> PathBuf {
    for i in 0..12 {
        room.file(&format!("a/trip/d{}/{i}.bin", i % 3), text);
    }
    room.folder("a/trip/empty");
    room.folder("b");
    room.at("a/trip")
}
/// What is said is what lies there, by the reports of the real worker: for a
/// copy, and for a move to another drive.
#[test]
fn half_of_a_folder_is_told_in_files() {
    for moves in [false, true] {
        let mut s = Stage::new("half");
        let contents = "x".repeat((1 << 20) + 1);
        let trip = trip(&s.room, &contents);
        let to = s.room.at("b");
        *s.room.rules.other.lock().unwrap() = Some(to.clone());
        s.room.rules.slow.store(60, SeqCst);
        let ask = match moves {
            true => Ask::Move(vec![trip], to),
            false => Ask::Copy(vec![trip], to, false),
        };
        let n = s.jobs.ask(ask);
        s.until("some of it", |b, _| {
            b.job(n).unwrap().share().is_some_and(|s| s > 0.3)
        });
        s.jobs.cancel(n);
        let report = s.done(n);
        let (left, came) = (files_in(&s.room, "a"), files_in(&s.room, "b"));
        assert!(came > 1 && came < 12, "{came}");
        // A stop between committing a destination and removing its source
        // keeps both. Only the originals named in the warning may remain.
        let job = s.jobs.board.job(n).unwrap();
        let stayed: HashSet<_> = job
            .told()
            .filter(|(_, (_, e))| {
                e.end == End::Done && e.notes.contains(&Note::Stays(Trouble::Left))
            })
            .map(|(_, (path, _))| path.clone())
            .collect();
        let mut both = HashSet::new();
        let mut arrivals = 0;
        let intact = |path: &Path| {
            if !path.try_exists().unwrap() {
                return false;
            }
            assert!(
                std::fs::read(path).unwrap() == contents.as_bytes(),
                "{path:?}"
            );
            true
        };
        for i in 0..12 {
            let name = format!("trip/d{}/{i}.bin", i % 3);
            let source = s.room.at("a").join(&name);
            let here = intact(&source);
            let there = intact(&s.room.at("b").join(&name));
            arrivals += usize::from(there);
            assert!(here || (moves && there), "{name}: {report:?}");
            if moves && here && there {
                both.insert(source);
            }
        }
        assert_eq!(both, stayed, "{report:?}");
        assert_eq!(came, arrivals);
        assert_eq!(left, if moves { 12 - came + stayed.len() } else { 12 });
        assert!(report.done > report.files, "folders were made: {report:?}");
        let did = if moves { "moved" } else { "copied" };
        let says = format!("{came} files {did}, {} cancelled", 12 - came);
        assert_eq!(over(job), says, "{report:?}");
        drop(s.jobs);
        s.room.end()
    }
}
/// The same where something is left, each time with what the worker reports.
#[test]
fn only_what_is_a_file_is_told_as_one() {
    use std::os::windows::fs::OpenOptionsExt;
    let hold = |path: PathBuf| {
        let mut how = std::fs::OpenOptions::new();
        how.read(true).share_mode(0).open(path).unwrap()
    };
    // The folder goes to another drive, or stays on its own.
    let stage = |other: bool| {
        let s = Stage::new("left");
        let trip = trip(&s.room, "x");
        let to = s.room.at("b");
        if other {
            *s.room.rules.other.lock().unwrap() = Some(to.clone())
        }
        (s, trip, to)
    };
    let ends = |mut s: Stage, n: u128, says: &str, came: usize| {
        let report = s.done(n);
        let job = s.jobs.board.job(n).unwrap();
        assert_eq!(over(job), says, "{report:?}");
        assert_eq!(files_in(&s.room, "b"), came, "{says}");
        drop(s.jobs);
        s.room.end()
    };
    // Somebody has one of the files open.
    for (moves, did) in [(false, "copied"), (true, "moved")] {
        let (mut s, trip, to) = stage(true);
        let held = hold(trip.join("d1/4.bin"));
        let n = s.jobs.ask(match moves {
            true => Ask::Move(vec![trip], to),
            false => Ask::Copy(vec![trip], to, false),
        });
        ends(s, n, &format!("11 files {did}, 1 failed"), 11);
        drop(held)
    }
    // A folder that nobody may open has files, and nobody knows how many.
    let (mut s, trip, to) = stage(true);
    *s.room.rules.closed.lock().unwrap() = Some(trip.join("d1"));
    let n = s.jobs.ask(Ask::Copy(vec![trip], to, false));
    ends(s, n, "“trip” partially copied, 1 failed", 8);
    // What was named and is not there may have been a folder.
    let (mut s, trip, to) = stage(true);
    let gone = trip.with_file_name("gone");
    let n = s.jobs.ask(Ask::Copy(vec![trip, gone], to, false));
    ends(s, n, "Some items copied, 1 failed", 12);
    // On its drive a folder goes as a whole: two of these three did.
    let (mut s, trip, to) = stage(false);
    s.room.file("b/trip/d0/3.bin", "old, longer");
    let n = s.jobs.ask(Ask::Move(vec![trip], to));
    let q = s.asked(n);
    s.jobs.answer(n, vec![(q[0].id, Answer::Skip)]);
    ends(s, n, "“trip” partially moved, 1 skipped", 12);
    // Deleted for good, one by one.
    let (mut s, trip, _) = stage(false);
    let held = hold(trip.join("d1/4.bin"));
    let n = s.jobs.ask(Ask::Delete(vec![trip]));
    let q = s.asked(n);
    s.jobs.answer(n, vec![(q[0].id, Answer::Yes)]);
    ends(s, n, "11 files deleted, 1 failed", 0);
    drop(held)
}
/// What Undo would take back while something is copied is not that copy, so
/// it takes back nothing.
#[test]
fn a_step_back_waits_for_what_is_under_way() {
    let mut s = Stage::new("busy");
    let first = s
        .jobs
        .ask(Ask::NewFolder(s.room.at(""), Name::text("first").unwrap()));
    s.done(first);
    s.room
        .rules
        .slow
        .store(200, std::sync::atomic::Ordering::SeqCst);
    let from = s.room.file("a/slow.txt", "slow");
    let n = s.jobs.ask(Ask::Copy(vec![from], s.room.at("first"), false));
    assert!(!s.jobs.step(false));
    s.done(n);
    assert!(s.room.at("first/slow.txt").exists());
    assert!(s.jobs.step(false));
    s.until("the step", |b, _| {
        b.jobs.len() == 3 && b.jobs.iter().all(Job::is_over)
    });
    assert_eq!(s.room.names("first"), [""; 0], "the copy, not the folder");
    drop(s.jobs);
    s.room.end()
}

#[test]
fn a_question_is_answered_by_its_number() {
    let mut s = Stage::new("asks");
    let from: Vec<_> = (0..3)
        .map(|i| s.room.file(&format!("a/{i}.txt"), "new"))
        .collect();
    for i in 0..3 {
        s.room.file(&format!("b/{i}.txt"), "older");
    }
    let n = s.jobs.ask(Ask::Move(from, s.room.at("b")));
    let q = s.asked(n);
    let job = s.jobs.board.job(n).unwrap();
    assert!(!job.begun && q.len() == 3);
    assert_eq!(how_far(job, now()), "3 files need a decision");
    assert_eq!(s.jobs.board.asking().count(), 1);
    assert!(matches!(q[0].clash, Clash::Taken(5, _, false, true)));
    // One of them is forgotten, and asked again.
    s.jobs
        .answer(n, vec![(q[0].id, Answer::Both), (q[1].id, Answer::Replace)]);
    assert!(s.jobs.board.job(n).unwrap().questions().is_empty());
    let q = s.asked(n);
    assert_eq!(q.len(), 1);
    assert_eq!(s.room.read("b/1.txt"), "older", "nothing is changed yet");
    s.jobs.answer(n, vec![(q[0].id, Answer::Skip)]);
    let report = s.done(n);
    assert_eq!(report.done, 2);
    let job = s.jobs.board.job(n).unwrap();
    assert_eq!(over(job), "2 items moved, 1 skipped");
    assert!(!job.has_trouble(), "the user has left it out");
    assert_eq!(s.room.names("b"), ["0 (2).txt", "0.txt", "1.txt", "2.txt"]);
    assert_eq!(
        (s.room.read("b/1.txt"), s.room.read("b/2.txt")),
        ("new".into(), "older".into())
    );
    assert_eq!(s.room.names("a"), ["2.txt"]);
    assert_eq!(s.room.in_bin(), [s.room.at("b/1.txt")]);
    drop(s.jobs);
    s.room.end()
}

/// Progress goes up and is over only at the end. Cancel keeps whole files and
/// says how many.
#[test]
fn how_far_it_is_and_cancel() {
    let mut s = Stage::new("far");
    // Small files are done by the hundred, and only a hundred is told. Each of
    // these is one to itself.
    let text = "x".repeat((1 << 20) + 1);
    let from: Vec<_> = (0..20)
        .map(|i| s.room.file(&format!("a/{i}.txt"), &text))
        .collect();
    let to = s.room.folder("b");
    s.room
        .rules
        .slow
        .store(100, std::sync::atomic::Ordering::SeqCst);
    let n = s.jobs.ask(Ask::Copy(from, to, false));
    let mut last = 0.;
    s.until("some of it", |b, _| {
        let job = b.job(n).unwrap();
        let share = job.share().unwrap_or(0.);
        assert!(share >= last && share < 1., "{last} {:?}", job.state);
        last = share;
        share > 0.1
    });
    s.jobs.cancel(n);
    let job = s.jobs.board.job(n).unwrap();
    assert!(job.stopping && !job.is_over());
    assert_eq!(how_far(job, now()), "Stopping");
    let report = s.done(n);
    let whole = s.room.names("b");
    assert_eq!(report.done as usize, whole.len());
    assert!(whole.len() < 20 && whole.iter().all(|f| f.ends_with(".txt")));
    let job = s.jobs.board.job(n).unwrap();
    assert!(!job.has_trouble() && !job.stopping);
    let ended = format!("{} cancelled", 20 - whole.len());
    assert!(over(job).ends_with(&ended), "{}", over(job));
    drop(s.jobs);
    s.room.end()
}

/// What failed is named with its reason, and the rest is done.
#[test]
fn what_could_not_be_done_is_told() {
    let mut s = Stage::new("trouble");
    let there = s.room.file("a/there.txt", "x");
    let gone = s.room.at("a/gone.txt");
    let to = s.room.folder("b");
    let n = s.jobs.ask(Ask::Copy(vec![there, gone.clone()], to, false));
    s.done(n);
    let job = s.jobs.board.job(n).unwrap();
    assert!(job.has_trouble());
    assert_eq!(over(job), "1 item copied, 1 failed");
    let State::Over(Over::Done(report)) = &job.state else {
        panic!("{:?}", job.state)
    };
    let [(path, ended)] = &report.rest[..] else {
        panic!("{report:?}")
    };
    assert_eq!(
        (path, ended.end.clone()),
        (&gone, End::Failed(Trouble::Missing))
    );
    assert_eq!(words::ended(job, path, ended), "It’s no longer there");
    // Seen, it leaves, and does not come back when it is told once more.
    let report = s.done(n);
    s.jobs.seen(n);
    let again = s.jobs.board.hear(n, Hear::Ended(report), now());
    assert!(again.is_none() && s.jobs.board.jobs.is_empty());
    drop(s.jobs);
    s.room.end()
}

/// Whoever ends a job without its drive may have a half file there. It is named
/// with the folder it would lie in, as far as that is known for sure, and nobody
/// says that it is there: the drive could not be looked at. Where the source is
/// gone, the copy was seen to be whole.
#[test]
fn a_half_file_is_named_with_its_folder() {
    let name = Name::text(".sable-1-0.tmp").unwrap();
    let ends = [
        Ended {
            end: End::Cancelled,
            notes: vec![Note::Left(name.clone())],
        },
        Ended {
            end: End::Failed(Trouble::Half(name)),
            notes: vec![],
        },
    ];
    let mut job = Job::new(1);
    job.kind = Some(Kind::Move);
    job.about = About {
        first: r"C:\a\Trip".into(),
        count: 1,
        to: Some(r"E:\Stick".into()),
        of: None,
    };
    for (count, path, at) in [
        (1, r"C:\a\Trip", "in “Stick”"),
        (1, r"C:\a\Trip\d1\x.bin", r"in “Stick\Trip\d1”"),
        // It may have been chosen in a search, or lie in a folder that was.
        (2, r"C:\a\Trip\d1\x.bin", "somewhere in “Stick”"),
        (2, r"C:\a\x.bin", "in “Stick”"),
        (2, r"C:\other\x.bin", "somewhere in “Stick”"),
    ] {
        job.about.count = count;
        let path = Path::new(path);
        let file = words::name(path);
        for (e, is, not_seen) in [
            (&ends[0], "may be left", ". Sable couldn’t check the drive"),
            (&ends[1], "is saved", ""),
        ] {
            let said = words::ended(&job, path, e);
            let wanted = format!("{is} as “.sable-1-0.tmp” {at}{not_seen}");
            assert!(said.ends_with(&wanted), "{said}");
            let half = words::half_left(&job, path, e).unwrap();
            let wanted =
                format!("What was written of “{file}” {is} {at} as “.sable-1-0.tmp”{not_seen}");
            assert_eq!(half, wanted)
        }
        let why = Trouble::Half(Name::text("x").unwrap());
        assert!(words::failed(&job, path, &why).ends_with(at))
    }
    job.about.to = Some(r"E:\".into());
    job.about.count = 1;
    let half = words::half_left(&job, Path::new(r"C:\a\Trip\x"), &ends[0]);
    assert!(half.unwrap().contains(r"in “E:\Trip”"));
}

/// A name may hold signs that turn the letters after them round, and then it
/// ends otherwise than it seems. No word about a job has them.
#[test]
fn no_name_turns_the_words_round() {
    let bad = Path::new("C:\\a\\bill\u{202e}fdp.exe");
    let name = || Name::of(bad).unwrap();
    let holder = Holder {
        process: 1,
        name: "\u{202e}moc.elgoog".into(),
    };
    let mut job = Job::new(1);
    job.kind = Some(Kind::Move);
    job.about.first = bad.into();
    job.about.count = 1;
    let turned = Turn {
        redo: false,
        id: 1,
        kind: Kind::Move,
        first: bad.into(),
        count: 1,
    };
    for text in [
        doing(&job),
        words::behind(&job),
        turn(&turned),
        words::failed(&job, bad, &Trouble::Half(name())),
        words::trouble(&Trouble::Busy(vec![holder])),
        words::note(&Note::OldNamed(name())),
        words::note(&Note::Elsewhere(bad.join("x"))),
        words::go_to("\u{202e}x"),
        words::bad_name(None, &name().to_string()),
    ] {
        assert!(!text.contains('\u{202e}'), "{text:?}")
    }
    assert_eq!(doing(&job), "Moving “billfdp.exe”")
}

/// A job goes on when the one who asked for it has gone, and somebody who
/// comes later hears of it.
#[test]
fn another_process_hears_of_a_job() {
    let mut s = Stage::new("others");
    let mut other = Stage::of(s.room.clone());
    // A question that holds the worker, so that both are there.
    let from = s.room.file("a/x.txt", "new");
    s.room.file("b/x.txt", "old");
    let n = s
        .jobs
        .ask(Ask::Copy(vec![from.clone()], s.room.at("b"), false));
    let q = s.asked(n);
    // Only whoever has something to say has a connection.
    other.jobs.join();
    let drive = other.jobs.on_drive(s.room.at("a"));
    let none = Said::OnDrive(drive, vec![]);
    other.until("a connection", |_, said| said.contains(&none));
    s.jobs.answer(n, vec![(q[0].id, Answer::Both)]);
    s.done(n);
    other.until("the end", |b, _| b.job(n).is_some_and(Job::is_over));
    let job = other.jobs.board.job(n).unwrap();
    assert!(!job.own && job.kind == Some(Kind::Copy));
    // What it is about, too, and where it went.
    assert_eq!(doing(job), "Copying “x.txt” to b");
    assert_eq!(over(job), "“x.txt” copied");
    other.turns();
    let step = other.jobs.board.turn(false).unwrap();
    assert_eq!((step.first, step.count), (from, 1));
    drop((s.jobs, other.jobs));
    s.room.end()
}

/// Nobody was there when a job ended with trouble. Whoever comes next hears of
/// it, and once somebody has read it nobody else does.
#[test]
fn a_report_nobody_has_seen_comes_to_the_next_one() {
    let mut s = Stage::new("unseen");
    let gone = s.room.at("a/gone.txt");
    let there = s.room.file("a/there.txt", "x");
    let n = s
        .jobs
        .ask(Ask::Copy(vec![there, gone], s.room.folder("b"), false));
    s.done(n);
    let room = s.room.clone();
    drop(s.jobs);
    room.is_quiet();
    assert!(fileops::journal::has_news(&room.home()));
    let mut next = Stage::of(room.clone());
    next.jobs.look();
    next.until("the report", |b, _| b.job(n).is_some_and(Job::is_over));
    let job = next.jobs.board.job(n).unwrap();
    assert!(job.has_trouble() && !job.own);
    next.jobs.seen(n);
    // Its last word is on the disk when a new question is answered.
    next.turns();
    drop(next.jobs);
    room.is_quiet();
    assert!(!fileops::journal::has_news(&room.home()));
    room.end()
}

/// What had begun is never lost: it is said to go on later, and does.
#[test]
fn a_job_outlives_its_worker() {
    let mut b = Board::default();
    let about = talked::About {
        first: r"C:\a\x.txt".into(),
        count: 1,
        to: Some(r"C:\b".into()),
    };
    let begun = || Hear::Begun(3, Kind::Copy, about.clone(), vec![]);
    b.asked(7, Kind::Copy, About::default(), true);
    b.asked(8, Kind::Move, About::default(), true);
    let far = |b: &Board, n| how_far(b.job(n).unwrap(), 0.);
    b.hear(7, begun(), 0.);
    assert_eq!(b.hear(7, Hear::Waits(Some(8)), 0.), Some(Said::Job(7)));
    assert_eq!(far(&b, 7), "Waiting for Windows to finish another job");
    assert_eq!(b.hear(0, Hear::Leaving, 0.), Some(Said::Leaving));
    assert_eq!(far(&b, 7), "Paused until Sable starts again");
    assert_eq!(b.job(8).unwrap().state, State::Looks, "the next one looks");
    // The next worker could not be had. Only the one that had not begun is
    // over with that.
    for n in [7, 8] {
        b.hear(n, Hear::NoWorker(5), 0.);
    }
    let job = b.job(7).unwrap();
    assert!(job.is_halted() && job.has_trouble() && !job.is_over());
    assert_eq!(b.job(8).unwrap().state, State::Over(Over::Nobody(5)));
    // Somebody has started one after all.
    b.hear(7, begun(), 0.);
    assert_eq!(doing(b.job(7).unwrap()), "Copying “x.txt” to b");
    assert!(b.job(7).unwrap().is_at_work())
}

#[test]
fn there_is_nobody_to_ask() {
    let room = Room::new("nobody");
    let no = || Err(io::Error::from_raw_os_error(2));
    let mut s = Stage::of(room.clone());
    let (ring, rung) = mpsc::channel();
    let ring = Mutex::new(ring);
    s.rung = rung;
    s.jobs = Jobs::new(&room.home(), no, move || {
        let _ = ring.lock().unwrap().send(());
    });
    let n = s.jobs.ask(Ask::Recycle(vec![room.at("home")]));
    assert_eq!(s.end(n), Over::Nobody(2));
    assert!(s.jobs.board.job(n).unwrap().has_trouble());
    drop(s.jobs);
    room.end()
}

/// Whoever is at rest hears that a worker has come, without asking.
#[test]
fn everybody_with_an_ear_is_rung() {
    crate::files_window::stage::on_stage(|| {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let heard = std::rc::Rc::new(std::cell::Cell::new(0));
        let ear = |by: i32| {
            let heard = heard.clone();
            Ear::new(move || heard.set(heard.get() + by)).unwrap()
        };
        let (one, two) = (ear(1), ear(10));
        let listen = || unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        };
        ring();
        listen();
        assert_eq!(heard.get(), 11);
        drop(one);
        ring();
        listen();
        assert_eq!(heard.get(), 21);
        drop(two)
    })
}
