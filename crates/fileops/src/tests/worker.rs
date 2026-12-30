//! The worker and its windows, over the real pipe: T16, one lock, the number
//! that is accepted once, and what happens when either side goes.
use super::{
    found::copy,
    world::{
        both, clean, contents, files, name, nothing_lost, replace, seen, shown, tree, two_drives,
        World,
    },
};
use crate::{client::*, job::*, lab::*, pipe::Server, plan::*, sys::*, talk::*, work};
use std::{
    cell::RefCell,
    fs, io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::*},
        mpsc::*,
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Longer than anything takes that comes at all.
pub const SOON: Duration = Duration::from_secs(20);
pub fn rules() -> Rules {
    Rules {
        threads: 2,
        ..Rules::default()
    }
}
/// A worker of a test. A window of a test does not start another one, so this
/// one stays for it, however long the PC takes from one word to the next. Only
/// when the test says so does it go after `idle` with nothing to do.
pub struct Works {
    thread: JoinHandle<io::Result<work::Left>>,
    may_go: Arc<AtomicBool>,
}
impl Works {
    pub fn may_go(&self) {
        self.may_go.store(true, SeqCst)
    }
    pub fn join(self) -> std::thread::Result<io::Result<work::Left>> {
        self.may_go();
        self.thread.join()
    }
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }
}
/// A worker on a thread of this process.
pub fn worker(room: &Room, rules: Rules, idle: u64) -> (Arc<Lab>, Works) {
    let _ = fs::create_dir(room.at("home"));
    let lab = Lab::new(room.path(), rules);
    let (sys, home) = (lab.clone(), room.at("home"));
    let may_go = Arc::new(AtomicBool::new(false));
    let may = may_go.clone();
    let thread = std::thread::spawn(move || {
        let idle = Duration::from_millis(idle);
        let stays = || if may.load(SeqCst) { idle } else { SOON };
        // It looks as often as one that goes after that time.
        let looks = (idle.as_millis() as u32 / 4).clamp(10, 1000);
        let accept = |server: &mut Server, _| server.accept(looks);
        work::run_with(sys, &home, stays, accept, |_| {})
    });
    (lab, Works { thread, may_go })
}
/// A window that writes down what it hears.
pub struct Window {
    pub client: Client,
    heard: Receiver<(u128, Hear)>,
    /// What came about another number while one was waited for. Two jobs are
    /// told of in any order, so it is not lost.
    kept: RefCell<Vec<(u128, Hear)>>,
}
impl Window {
    pub fn new(room: &Room, start: impl Fn() -> io::Result<()> + Send + Sync + 'static) -> Self {
        let _ = fs::create_dir(room.at("home"));
        let (to, heard) = channel();
        let to = std::sync::Mutex::new(to);
        let client = Client::new(&room.at("home"), start, move |n, h| {
            let _ = to.lock().unwrap().send((n, h));
        });
        let kept = RefCell::default();
        Self {
            client,
            heard,
            kept,
        }
    }
    /// The next word about this number, also one that was kept.
    fn about(&self, number: u128, until: Instant) -> Option<Hear> {
        let kept = self.kept.borrow().iter().position(|k| k.0 == number);
        if let Some(at) = kept {
            return Some(self.kept.borrow_mut().remove(at).1);
        }
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let (n, hear) = self.heard.recv_timeout(left).ok()?;
            if n == number {
                return Some(hear);
            }
            self.kept.borrow_mut().push((n, hear))
        }
    }
    pub fn of(room: &Room) -> Self {
        Self::new(room, || Ok(()))
    }
    /// The next word about this number that is not only on the way.
    pub fn next(&self, number: u128) -> Hear {
        let until = Instant::now() + SOON;
        loop {
            let hear = self.about(number, until).expect("an answer in time");
            match hear {
                // Tests in other processes want their turn with Windows too.
                Hear::Progress(..) | Hear::Queued | Hear::Waits(_) | Hear::Hello(_) => {}
                hear => return hear,
            }
        }
    }
    /// Whatever comes next, about any number.
    pub fn any(&self, time: Duration) -> Option<(u128, Hear)> {
        self.heard.recv_timeout(time).ok()
    }
    /// The last word, if it comes within this time.
    pub fn within(&self, time: Duration, number: u128) -> Option<Hear> {
        let until = Instant::now() + time;
        loop {
            let hear = self.about(number, until)?;
            if matches!(hear, Hear::Ended(_) | Hear::Refused(_) | Hear::Dropped) {
                return Some(hear);
            }
        }
    }
    /// The last word, whatever is said before it.
    pub fn next_end(&self, number: u128) -> Hear {
        self.within(SOON, number).expect("a last word in time")
    }
    /// Until the last word, with these answers to every question.
    pub fn end(&self, number: u128, answer: fn(&Question) -> Answer) -> Hear {
        loop {
            match self.next(number) {
                Hear::Asked(round, questions, _) => {
                    let answers = questions.iter().map(|q| (q.id, answer(q))).collect();
                    self.client.answer(number, round, answers)
                }
                Hear::Begun(..) => {}
                // A worker that was stopped in the lab can still say so, and
                // the window believes that its job waits. A real one is gone
                // without a word. This one has hung up after that time.
                Hear::Halted(Trouble::Journal(STOPPED)) => {
                    std::thread::sleep(Duration::from_secs(1));
                    self.client.resume()
                }
                hear => return hear,
            }
        }
    }
}
pub fn report(hear: Hear) -> Report {
    match hear {
        Hear::Ended(r) => r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_job_a_question_and_undo_over_the_pipe() {
    let room = Room::new("worker");
    files(&room, &[("a/1", "one"), ("a/2", "two"), ("b/1", "old")]);
    let (lab, w) = worker(&room, rules(), 300);
    let window = Window::of(&room);
    let first = seen(&room);
    let copy = Ask::Copy(vec![room.at("a/1"), room.at("a/2")], room.at("b"), false);
    let n = window.client.ask(copy.clone());
    let Hear::Asked(round, q, false) = window.next(n) else {
        panic!()
    };
    assert_eq!((q.len(), q[0].to.as_deref()), (1, Some(&*room.at(r"b\1"))));
    assert_eq!(seen(&room), first, "nothing changes before the answer");
    // An answer to another round is not one.
    window
        .client
        .answer(n, round + 1, vec![(q[0].id, Answer::Skip)]);
    window
        .client
        .answer(n, round, vec![(q[0].id, Answer::Replace)]);
    let Hear::Begun(id, Kind::Copy, _, _) = window.next(n) else {
        panic!()
    };
    let r = report(window.next(n));
    assert_eq!((r.id, r.done, r.rest.len()), (id, 2, 0));
    let past = window.client.past();
    let Hear::Past(jobs) = window.next(past) else {
        panic!()
    };
    assert!(jobs.len() == 1 && jobs[0].id == id && jobs[0].can && jobs[0].count == 2);
    let r = report(window.end(window.client.undo(id), replace));
    assert_eq!((r.kind, r.done), (Kind::Undo, 2));
    assert_eq!(seen(&room), first);
    let Hear::Refused(why) = window.next(window.client.undo(id)) else {
        panic!()
    };
    assert_eq!(why[0].1, Trouble::Missing);
    assert_eq!(report(window.end(window.client.redo(id), replace)).done, 2);
    // A question that is closed leaves nothing behind.
    let n = window.client.ask(copy);
    assert!(matches!(window.next(n), Hear::Asked(_, _, false)));
    window.client.cancel(n);
    assert_eq!(window.next(n), Hear::Dropped);
    // Who holds a file, and which jobs use a drive.
    let Hear::Holders(who) = window.next(window.client.holders(room.at("a/1"))) else {
        panic!()
    };
    assert!(who.is_empty());
    assert_eq!(
        window.next(window.client.on_drive(room.at("a"))),
        Hear::OnDrive(vec![])
    );
    // Quiet for a while: it ends, though the window is still open.
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
    assert!(!lab.stopped());
    assert!(
        work::lock(&*lab, &room.at("home")).is_some(),
        "the lock is free again"
    );
}
/// Nothing of it is done, and the window hears of what: by where it was to be.
#[test]
fn a_refusal_names_the_thing() {
    let room = Room::new("refusal");
    files(&room, &[("a/1", "one"), ("shut/", ""), ("b/", "")]);
    let b = Volume {
        read_only: true,
        ..drive(2, Fs::Ntfs)
    };
    let rules = Rules {
        protected: vec![room.at("shut")],
        volumes: vec![(room.at("b"), b)],
        ..rules()
    };
    let (_lab, w) = worker(&room, rules, 300);
    let window = Window::of(&room);
    let refused = |number, path: &str, why| {
        let hear = window.end(number, replace);
        assert_eq!(hear, Hear::Refused(vec![(room.at(path), why)]))
    };
    let ask = |ask| window.client.ask(ask);
    let shut = Ask::NewFolder(room.at("shut"), name("new"));
    refused(ask(shut), r"shut\new", Trouble::Denied);
    let nowhere = Ask::NewFolder(room.at("none"), name("new"));
    refused(ask(nowhere), r"none\new", Trouble::Missing);
    refused(ask(copy(&room, &["a/1"], "b")), r"b\1", Trouble::Denied);
    // Taken back already.
    let made = Ask::NewFolder(room.at("a"), name("new"));
    let id = report(window.end(ask(made), replace)).id;
    report(window.end(window.client.undo(id), replace));
    refused(window.client.undo(id), r"a\new", Trouble::Missing);
    drop(window);
    w.join().unwrap().unwrap();
}
/// T16: two windows, the Shelf and the Dock, with the same files at once.
#[test]
fn t16_the_same_files_from_everywhere() {
    for moving in [false, true] {
        let room = Room::new("t16");
        let names: Vec<String> = (0..20).map(|n| format!("a/{n}")).collect();
        let all: Vec<_> = names
            .iter()
            .map(|n| (n.as_str(), n.as_str()))
            .chain([("b/", "")])
            .collect();
        files(&room, &all);
        let before = contents(&seen(&room));
        let (_, w) = worker(&room, rules(), 400);
        let windows: Vec<_> = (0..4).map(|_| Window::of(&room)).collect();
        let from: Vec<PathBuf> = names.iter().map(|n| room.at(n)).collect();
        let ask = |_: usize| {
            if moving {
                Ask::Move(from.clone(), room.at("b"))
            } else {
                Ask::Copy(from.clone(), room.at("b"), false)
            }
        };
        let numbers: Vec<_> = windows
            .iter()
            .enumerate()
            .map(|(n, w)| w.client.ask(ask(n)))
            .collect();
        let reports: Vec<_> = std::thread::scope(|s| {
            let each: Vec<_> = windows
                .into_iter()
                .zip(&numbers)
                .map(|(w, n)| s.spawn(move || report(w.end(*n, both))))
                .collect();
            each.into_iter().map(|e| e.join().unwrap()).collect()
        });
        nothing_lost(&[], &room, &before).unwrap();
        clean(&room).unwrap();
        let now = tree(&room.at("b"));
        let done: u32 = reports.iter().map(|r| r.done).sum();
        if moving {
            // One of them had the files, and the others are told so.
            assert_eq!((now.len(), done), (20, 20), "{reports:#?}");
            assert!(reports
                .iter()
                .flat_map(|r| &r.rest)
                .all(|r| r.1.end == End::Failed(Trouble::Missing)));
        } else {
            assert_eq!((now.len(), done), (80, 80));
        }
        assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
    }
}
/// A file that waits under its parked name cannot be left out. The worker does
/// not answer for a user who said stop, again and again, while it is stuck.
#[test]
fn what_cannot_be_left_out_waits_for_the_user() {
    let room = Room::new("circle");
    files(&room, &[("a/1", "one"), ("a/2", "two")]);
    let before = contents(&seen(&room));
    let stuck = Rules {
        always: vec![(Call::Rename, ".parked".into(), 5)],
        ..rules()
    };
    let (lab, w) = worker(&room, stuck, 300);
    let window = Window::of(&room);
    let n = window.client.ask(Ask::Rename(vec![
        (room.at("a/1"), name("2")),
        (room.at("a/2"), name("1")),
    ]));
    let asked = || loop {
        match window.next(n) {
            Hear::Asked(..) => return,
            Hear::Begun(..) => {}
            other => panic!("{other:?}"),
        }
    };
    asked();
    window.client.cancel(n);
    asked();
    let calls = lab.count();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(lab.count(), calls, "nothing happens until somebody answers");
    drop(window);
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
    // The next one finds it, and nothing is in its way any more.
    let world = World::new(&room, rules()).unwrap();
    world.repair(both).unwrap();
    nothing_lost(&[], &room, &before).unwrap();
    clean(&room).unwrap();
}
/// The same request again, from any window, is the same job.
#[test]
fn a_number_is_accepted_once() {
    let room = Room::new("once");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let (_, w) = worker(&room, rules(), 300);
    let pipe = connect(&room);
    let say = Say::Ask(Ask::Copy(vec![room.at("a/1")], room.at("b"), true));
    for _ in 0..3 {
        pipe.write(&frame(77, &say)).unwrap()
    }
    let mut ended = vec![];
    while ended.len() < 3 {
        if let (77, Some(Hear::Ended(r))) = unframe::<Hear>(|b| pipe.read(b)).unwrap() {
            ended.push(r)
        }
        pipe.write(&frame(77, &say)).unwrap()
    }
    assert!(ended.iter().all(|r| *r == ended[0]));
    drop(pipe);
    w.join().unwrap().unwrap();
    // And another worker knows it from the journal.
    let (_, w) = worker(&room, rules(), 300);
    let pipe = connect(&room);
    pipe.write(&frame(77, &say)).unwrap();
    loop {
        if let (77, Some(Hear::Ended(r))) = unframe::<Hear>(|b| pipe.read(b)).unwrap() {
            break assert_eq!(r, ended[0]);
        }
    }
    drop(pipe);
    w.join().unwrap().unwrap();
    assert_eq!(shown(&tree(&room.at("b"))), ["1=one"]);
}
pub fn connect(room: &Room) -> crate::pipe::Pipe {
    let until = Instant::now() + SOON;
    loop {
        match crate::pipe::Pipe::connect(&crate::pipe::name(&room.at("home"))) {
            Ok(p) => return p,
            Err(e) if Instant::now() > until => panic!("{e}"),
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}
/// What does not follow the rules of the pipe is answered or let go of, and
/// the worker stays.
#[test]
fn a_window_that_talks_nonsense() {
    let room = Room::new("nonsense");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let (_, w) = worker(&room, rules(), 500);
    let bad = connect(&room);
    bad.write(&[0xff; 64]).unwrap();
    // It is hung up on.
    while unframe::<Hear>(|b| bad.read(b)).is_ok() {}
    // Another version: told so.
    let newer = connect(&room);
    let mut say = frame(5, &Say::Past);
    say[4..6].copy_from_slice(&99u16.to_le_bytes());
    newer.write(&say).unwrap();
    assert_eq!(
        unframe::<Hear>(|b| newer.read(b)).unwrap().1,
        Some(Hear::Hello(VERSION))
    );
    assert_eq!(
        unframe::<Hear>(|b| newer.read(b)).unwrap(),
        (5, Some(Hear::Unknown))
    );
    // A path that leads nowhere changes nothing.
    let window = Window::of(&room);
    let r = report(window.end(
        window.client.ask(Ask::Delete(vec![
            r"C:\Windows\notepad.exe".into(),
            "".into(),
            r"..\x".into(),
        ])),
        replace,
    ));
    assert!(r.done == 0 && r.rest.len() == 3, "{r:#?}");
    drop((bad, newer, window));
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
}
/// A window goes while its question is open: nothing was changed. One goes
/// while its job runs: the job comes to its end.
#[test]
fn a_window_that_goes() {
    let room = Room::new("goes");
    files(&room, &[("a/1", "one"), ("a/2", "two"), ("b/1", "old")]);
    let first = seen(&room);
    let (_, w) = worker(&room, rules(), 500);
    let window = Window::of(&room);
    let n = window
        .client
        .ask(Ask::Move(vec![room.at("a/1")], room.at("b")));
    assert!(matches!(window.next(n), Hear::Asked(..)));
    drop(window);
    let window = Window::of(&room);
    let n = window
        .client
        .ask(Ask::Move(vec![room.at("a/2")], room.at("b")));
    assert!(matches!(window.next(n), Hear::Begun(..)));
    drop(window);
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
    let mut want = first;
    let two = want.remove("a/2").unwrap();
    want.insert("b/2".into(), two);
    assert_eq!(seen(&room), want);
}
/// One worker at a time, by the lock.
#[test]
fn there_is_one_worker() {
    let room = Room::new("one");
    files(&room, &[("a/1", "one")]);
    let (_, first) = worker(&room, rules(), 400);
    let _window = connect(&room);
    let (_, second) = worker(&room, rules(), 400);
    assert_eq!(second.join().unwrap().unwrap(), work::Left::Another);
    assert_eq!(first.join().unwrap().unwrap(), work::Left::Idle);
}
/// A detached lookup can still have the journal open after the pipe closes.
#[test]
fn the_lock_lasts_until_the_last_user_of_the_journal_is_gone() {
    let room = Room::new("last-reader");
    files(&room, &[("a/1", "one")]);
    let (started, waiting) = channel();
    let (release, go) = channel();
    let go = std::sync::Mutex::new(go);
    let slow = Rules {
        quick: true,
        hook: Some(Box::new(move |_, call, path| {
            if call == Call::Folder && path.ends_with("a") {
                started.send(()).unwrap();
                go.lock().unwrap().recv_timeout(SOON).unwrap();
            }
        })),
        ..rules()
    };
    let (lab, first) = worker(&room, slow, 100);
    let window = Window::of(&room);
    window.client.holders(room.at("a/1"));
    waiting.recv_timeout(SOON).unwrap();
    drop(window);
    assert_eq!(first.join().unwrap().unwrap(), work::Left::Idle);
    let free = work::lock(&*lab, &room.at("home")).is_some();
    release.send(()).unwrap();
    let (_, second) = worker(&room, rules(), 100);
    assert_eq!(second.join().unwrap().unwrap(), work::Left::Idle);
    assert!(
        !free,
        "a replacement could start with the journal still open"
    );
}
/// Setup asks the program to end while a job is at work, or while one waits
/// for its user. The worker goes, and the next one brings both to their end.
#[test]
fn a_worker_that_is_asked_to_leave() {
    let room = Arc::new(Room::new("leaves"));
    let names: Vec<_> = (0..40).map(|n| format!("a/{n}")).collect();
    let mut all: Vec<_> = names.iter().map(|n| (n.as_str(), "content")).collect();
    all.extend([("c/1", "one"), ("b/1", "old"), ("d/", "")]);
    files(&room, &all);
    let slow = |r: &Room| Rules {
        hook: Some(Box::new(|_, _, _| {
            std::thread::sleep(Duration::from_millis(1))
        })),
        ..two_drives(r)
    };
    let (to, leave) = channel::<work::Leave>();
    let to = std::sync::Mutex::new(to);
    let (went, first) = channel();
    let went = std::sync::Mutex::new(went);
    let at = room.clone();
    let start = move || {
        let _ = fs::create_dir(at.at("home"));
        let (lab, home) = (Lab::new(at.path(), slow(&at)), at.at("home"));
        let to = to.lock().unwrap().clone();
        let w = std::thread::spawn(move || {
            let idle = || Duration::from_millis(400);
            let asked = |l| to.send(l).unwrap();
            work::run_with(lab, &home, idle, crate::pipe::Server::accept, asked)
        });
        went.lock().unwrap().send(w).unwrap();
        Ok(())
    };
    let window = Window::new(&room, start);
    let asks = window
        .client
        .ask(Ask::Copy(vec![room.at("c/1")], room.at("b"), false));
    assert!(matches!(window.next(asks), Hear::Asked(..)));
    let from = names.iter().map(|n| room.at(n)).collect();
    let n = window.client.ask(Ask::Move(from, room.at("d")));
    assert!(matches!(window.next(n), Hear::Begun(..)));
    let mut leave = leave.recv().unwrap();
    // No at first, or yes at once when it was just between two steps.
    let until = Instant::now() + SOON;
    while !leave() {
        assert!(Instant::now() < until, "it does not go");
        std::thread::sleep(Duration::from_millis(5))
    }
    // On a busy PC the window may have started another one beside it.
    let ended = || {
        let all = std::iter::from_fn(|| first.recv_timeout(SOON).ok());
        let mut how = all.map(|w| w.join().unwrap().unwrap());
        how.find(|h| *h != work::Left::Another)
    };
    assert_eq!(ended(), Some(work::Left::Asked));
    // The window starts the next one by itself.
    assert_eq!(report(window.end(n, replace)).done, 40);
    assert_eq!(report(window.end(asks, both)).done, 1);
    drop(window);
    assert_eq!(ended(), Some(work::Left::Idle));
    clean(&room).unwrap();
    assert_eq!(fs::read_dir(room.at("d")).unwrap().count(), 40);
    assert_eq!(fs::read_dir(room.at("a")).unwrap().count(), 0);
}
/// The worker dies in the middle of a job. The window starts another one,
/// which repairs first, and the window hears how it ended.
#[test]
fn a_worker_that_dies() {
    let room = Arc::new(Room::new("dies"));
    files(
        &room,
        &[
            ("a/1", "one"),
            ("a/2", "two"),
            ("a/3", "three"),
            ("b/1", "old"),
        ],
    );
    let started = Arc::new(AtomicU32::new(0));
    let (to, workers) = channel();
    let to = std::sync::Mutex::new(to);
    let window = {
        let (at, started) = (room.clone(), started.clone());
        Window::new(&room, move || {
            // The first one stops at a call in the middle of its work. A real
            // one would be gone at once; this one does nothing any more, and
            // hangs up when it has been quiet for long enough.
            let first = started.fetch_add(1, SeqCst) == 0;
            let rules = Rules {
                stop: first.then_some(Stop::After(70)),
                ..two_drives(&at)
            };
            let (lab, w) = worker(&at, rules, 400);
            w.may_go();
            to.lock().unwrap().send((lab, w)).unwrap();
            Ok(())
        })
    };
    let n = window.client.ask(Ask::Move(
        vec![room.at("a/1"), room.at("a/2"), room.at("a/3")],
        room.at("b"),
    ));
    let r = report(window.end(n, replace));
    assert_eq!((r.done, r.rest.len()), (3, 0));
    assert_eq!(
        shown(&seen(&room)),
        ["a/", "b/", "b/1=one", "b/2=two", "b/3=three"]
    );
    assert_eq!(started.load(SeqCst), 2, "one died and one repaired");
    drop(window);
    let all: Vec<_> = workers.iter().take(2).collect();
    assert!(all[0].0.stopped() && !all[1].0.stopped());
    all.into_iter().for_each(|(_, w)| {
        let _ = w.join().unwrap();
    });
}
/// Nobody can start a worker: whoever asked is told, and nothing was done.
#[test]
fn no_worker_at_all() {
    let room = Room::new("nobody");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let window = Window::new(&room, || Err(io::Error::from_raw_os_error(2)));
    let n = window.client.ask(Ask::Recycle(vec![room.at("a/1")]));
    assert_eq!(window.next(n), Hear::NoWorker(2));
    assert!(room.at("a/1").exists());
    // A button in another window retries a job by its original number.
    window.client.again(9);
    assert_eq!(window.any(SOON), Some((9, Hear::NoWorker(2))));
}
/// A list of drives that are never changed holds at once and after a restart.
#[test]
fn never_change_this_drive() {
    let room = Room::new("never");
    files(&room, &[("a/1", "one"), ("b/2", "two")]);
    let first = seen(&room);
    let with = || Rules {
        volumes: vec![(room.at("b"), drive(2, Fs::Ntfs))],
        ..rules()
    };
    for round in 0..2 {
        let (_, w) = worker(&room, with(), 300);
        let window = Window::of(&room);
        if round == 0 {
            let all = vec![drive(2, Fs::Ntfs).id];
            assert_eq!(
                window.next(window.client.never(Some(all.clone()))),
                Hear::Never(all, true)
            );
        }
        let Hear::Refused(why) = window.end(
            window
                .client
                .ask(Ask::Copy(vec![room.at("a/1")], room.at("b"), false)),
            replace,
        ) else {
            panic!()
        };
        assert_eq!(why[0].1, Trouble::Never);
        let r = report(window.end(
            window.client.ask(Ask::Recycle(vec![room.at("b/2")])),
            replace,
        ));
        assert_eq!(r.rest[0].1.end, End::Failed(Trouble::Never));
        assert_eq!(seen(&room), first);
        if round == 1 {
            assert_eq!(
                window.next(window.client.never(Some(vec![]))),
                Hear::Never(vec![], true)
            );
            assert_eq!(
                report(window.end(
                    window.client.ask(Ask::Recycle(vec![room.at("b/2")])),
                    replace
                ))
                .done,
                1
            );
        }
        drop(window);
        w.join().unwrap().unwrap();
    }
}
/// A job that waits for its drive goes on when somebody says it is back, and
/// other jobs do not wait for it.
#[test]
fn a_drive_that_comes_back() {
    let room = Room::new("back");
    files(
        &room,
        &[("a/1", "one"), ("a/2", "two"), ("b/", ""), ("c/", "")],
    );
    // On record, and cut before anything was done.
    let world = World::new(&room, two_drives(&room)).unwrap();
    let draft = world
        .engine
        .plan(9, &Ask::Move(vec![room.at("a/1")], room.at("b")));
    world.engine.begin(draft).unwrap();
    drop(world);
    // The drive is not there: every folder on it is missing.
    let gone = Rules {
        always: vec![(Call::Folder, r"\b".into(), 1167)],
        ..two_drives(&room)
    };
    let (_, w) = worker(&room, gone, 600);
    let window = Window::of(&room);
    let r = report(
        window.end(
            window
                .client
                .ask(Ask::Copy(vec![room.at("a/2")], room.at("c"), false)),
            replace,
        ),
    );
    assert_eq!(r.done, 1);
    assert!(room.at("a/1").exists());
    // It ends all the same, and the job stays on record.
    drop(window);
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
    assert!(crate::journal::has_open_jobs(&room.at("home")));
    let (_, w) = worker(&room, two_drives(&room), 300);
    let window = Window::of(&room);
    window.client.resume();
    drop(window);
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
    assert!(!crate::journal::has_open_jobs(&room.at("home")));
    assert_eq!(
        shown(&seen(&room)),
        ["a/", "a/2=two", "b/", "b/1=one", "c/", "c/2=two"]
    );
}
