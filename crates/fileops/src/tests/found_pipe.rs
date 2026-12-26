//! The findings of the reviews that need a window and a worker. Where the
//! worker has to go away at one certain moment, a pretended one is at the
//! other end of the pipe: it reads and says what the test wants.
use super::{
    worker::{connect, report, rules, worker, Window, SOON},
    world::{files, plain_rules, replace, seen, shown, two_drives, World},
};
use crate::{
    job::*,
    lab::*,
    pipe::{self, Pipe, Server},
    plan::*,
    sys::*,
    talk::*,
    work,
};
use std::{
    fs, io,
    sync::{
        atomic::{AtomicU32, Ordering::*},
        Arc,
    },
    time::Duration,
};

/// How long nothing has to come, where nothing is to come.
const QUIET: Duration = Duration::from_millis(400);
/// A worker that does nothing by itself.
struct Pretended(Server);
impl Pretended {
    fn new(room: &Room) -> Self {
        let _ = fs::create_dir(room.at("home"));
        Self(Server::new(&pipe::name(&room.at("home"))).unwrap())
    }
    fn within(&mut self, time: Duration) -> Option<Arc<Pipe>> {
        let came = self.0.accept(time.as_millis() as u32);
        came.ok().flatten().map(Arc::new)
    }
    /// The next window, which has to come, however busy the PC is.
    fn come(&mut self) -> Option<Arc<Pipe>> {
        self.within(SOON)
    }
    /// One that should not come.
    fn soon(&mut self) -> Option<Arc<Pipe>> {
        self.within(QUIET)
    }
}
fn hears(pipe: &Pipe) -> (u128, Say) {
    let (n, say) = unframe::<Say>(|into| pipe.read(into)).unwrap();
    (n, say.unwrap())
}
/// Everything that comes until it is quiet. A window that has come has
/// something to say.
fn all_of(pipe: &Arc<Pipe>) -> Vec<(u128, Say)> {
    let (to, from) = std::sync::mpsc::channel();
    let reads = pipe.clone();
    let t = std::thread::spawn(move || {
        while let Ok((n, Some(say))) = unframe::<Say>(|into| reads.read(into)) {
            let _ = to.send((n, say));
        }
    });
    let mut out: Vec<_> = from.recv_timeout(SOON).into_iter().collect();
    while let Ok(it) = from.recv_timeout(QUIET) {
        out.push(it)
    }
    pipe.close();
    t.join().unwrap();
    out
}
fn say(pipe: &Pipe, number: u128, hear: &Hear) {
    pipe.write(&frame(number, hear)).unwrap()
}
fn ask(room: &Room, n: u32) -> Ask {
    Ask::Recycle(vec![room.at(&format!("a/{n}"))])
}

/// W4: "copy this, then delete it" is never sent the other way round.
#[test]
fn w4_requests_come_again_in_their_order() {
    let room = Room::new("w4");
    let mut worker = Pretended::new(&room);
    let window = Window::of(&room);
    let asked: Vec<_> = (0..12).map(|n| window.client.ask(ask(&room, n))).collect();
    let pipe = worker.come().unwrap();
    let first: Vec<_> = (0..12).map(|_| hears(&pipe).0).collect();
    assert_eq!(first, asked);
    pipe.close();
    drop(pipe);
    let again: Vec<_> = all_of(&worker.come().unwrap())
        .iter()
        .map(|s| s.0)
        .collect();
    assert_eq!(again, asked);
}
/// W5: a list that could not be written does not come back over a newer one.
#[test]
fn w5_an_old_list_does_not_come_back() {
    let room = Room::new("w5");
    let mut worker = Pretended::new(&room);
    let window = Window::of(&room);
    let one = |n: u8| vec![drive(n, Fs::Ntfs).id];
    let old = window.client.never(Some(vec![]));
    let pipe = worker.come().unwrap();
    assert_eq!(hears(&pipe).0, old);
    // As the worker of before said it.
    say(&pipe, old, &Hear::Halted(Trouble::Full));
    let new = window.client.never(Some(one(2)));
    assert_eq!(hears(&pipe).0, new);
    pipe.close();
    drop(pipe);
    let again = all_of(&worker.come().unwrap());
    assert_eq!(again, [(new, Say::Never(Some(one(2))))]);
}
/// W5: and the worker says so with a last word.
#[test]
fn w5_a_list_that_cannot_be_written() {
    let room = Room::new("w5r");
    files(&room, &[("a/1", "one")]);
    drop(World::new(&room, plain_rules(&room)).unwrap());
    let calls = {
        let w = World::new(&room, plain_rules(&room)).unwrap();
        w.lab.count()
    };
    let bad = Rules {
        always: vec![
            (Call::Write, "home".into(), 112),
            (Call::Reserve, "home".into(), 112),
        ],
        from: calls,
        ..rules()
    };
    let (_, w) = worker(&room, bad, 300);
    let window = Window::of(&room);
    let all = vec![drive(2, Fs::Ntfs).id];
    let hear = window.next(window.client.never(Some(all.clone())));
    assert!(
        matches!(&hear, Hear::Refused(why) if why[0].1 == Trouble::Full),
        "{hear:?}"
    );
    // What the user has said holds in this worker all the same.
    let Hear::Never(now, true) = window.next(window.client.never(None)) else {
        panic!()
    };
    assert_eq!(now, all);
    drop(window);
    w.join().unwrap().unwrap();
}
/// W7: the worker goes just after it was told to end a job. The next one does
/// not begin that job again.
#[test]
fn w7_a_cancelled_request_stays_cancelled() {
    let room = Room::new("w7");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let mut worker = Pretended::new(&room);
    let window = Window::of(&room);
    let n = window
        .client
        .ask(Ask::Copy(vec![room.at("a/1")], room.at("b"), false));
    let pipe = worker.come().unwrap();
    assert!(matches!(hears(&pipe), (_, Say::Ask(_))));
    window.client.cancel(n);
    assert_eq!(hears(&pipe), (n, Say::Cancel));
    pipe.close();
    drop(pipe);
    let again = worker.soon().map(|p| all_of(&p)).unwrap_or_default();
    assert!(again.iter().all(|s| s.1 == Say::Cancel), "{again:?}");
    // A real one knows nothing of that number, and says so.
    drop(worker);
    let (_, w) = self::worker(&room, rules(), 300);
    window.client.cancel(n);
    assert_eq!(window.next(n), Hear::Dropped);
    assert!(!room.at("b/1").exists());
    drop(window);
    w.join().unwrap().unwrap();
}
/// W10: a job that waits for its drive is on record. Nobody has to be asked
/// again for it, and "no worker" is not true.
#[test]
fn w10_a_job_that_waits_for_its_drive() {
    let room = Room::new("w10");
    let mut worker = Pretended::new(&room);
    let window = Window::of(&room);
    let n = window.client.ask(ask(&room, 1));
    let pipe = worker.come().unwrap();
    assert_eq!(hears(&pipe).0, n);
    say(
        &pipe,
        n,
        &Hear::Begun(1, Kind::Recycle, About::default(), vec![]),
    );
    say(&pipe, n, &Hear::Halted(Trouble::Gone));
    assert!(matches!(window.next(n), Hear::Begun(..)));
    assert_eq!(window.next(n), Hear::Halted(Trouble::Gone));
    pipe.close();
    drop(pipe);
    assert!(worker.soon().is_none(), "nothing is asked, so nobody comes");
    // The drive is back.
    window.client.resume();
    let pipe = worker.come().unwrap();
    let said: Vec<_> = all_of(&pipe).into_iter().map(|s| s.1).collect();
    assert!(said.contains(&Say::Resume), "{said:?}");
}
/// "Try again" comes to a worker whose time has just ended. It has greeted this
/// window long ago, and only an answer says that it has heard this. Without one
/// the next worker hears it, and with one nobody is asked once more.
#[test]
fn try_again_in_the_last_moment() {
    let room = Room::new("again-late");
    let mut worker = Pretended::new(&room);
    let window = Window::of(&room);
    let n = window.client.ask(ask(&room, 1));
    let pipe = worker.come().unwrap();
    assert_eq!(hears(&pipe).0, n);
    say(&pipe, 0, &Hear::Hello(VERSION));
    let begun = Hear::Begun(1, Kind::Recycle, About::default(), vec![]);
    say(&pipe, n, &begun);
    say(&pipe, n, &Hear::Halted(Trouble::Gone));
    assert!(matches!(window.next(n), Hear::Begun(..)));
    assert_eq!(window.next(n), Hear::Halted(Trouble::Gone));
    window.client.resume();
    let again = hears(&pipe);
    assert_eq!(again.1, Say::Resume);
    pipe.close();
    drop(pipe);
    let next = worker.come().expect("nobody has heard it");
    // The job that waits comes first, as always.
    assert!([hears(&next), hears(&next)].contains(&again));
    say(&next, again.0, &Hear::Hello(VERSION));
    say(&next, n, &Hear::Halted(Trouble::Gone));
    assert_eq!(window.next(n), Hear::Halted(Trouble::Gone));
    next.close();
    drop(next);
    assert!(worker.soon().is_none(), "it was heard");
    // The answer is for the client, and a window knows of no such job.
    while let Some((number, hear)) = window.any(QUIET) {
        assert_ne!(number, again.0, "{hear:?}")
    }
}
/// The calls that look for this folder, in their order.
fn looks_for(at: &std::path::Path, call: Call, folder: &str) -> bool {
    call == Call::Folder && at.ends_with(folder)
}
/// "Try again" comes when the job has just come as far as it can, and before it
/// waits. The job goes on.
#[test]
fn try_again_before_the_job_waits() {
    let job = |what: &str| {
        let room = Room::new(what);
        files(&room, &[("a/1", "one"), ("b/", "")]);
        let world = World::new(&room, two_drives(&room)).unwrap();
        let from = vec![room.at("a/1")];
        let draft = world.engine.plan(9, &Ask::Move(from, room.at("b")));
        world.engine.begin(draft).unwrap();
        room
    };
    let out = |room: &Room| Rules {
        pull: Some((1, drive(2, Fs::Ntfs).id)),
        ..two_drives(room)
    };
    // How often the job looks for its drive before it waits.
    let room = job("again-looks");
    let (lab, w) = worker(&room, out(&room), 300);
    let window = Window::of(&room);
    window.client.past();
    while window.next(9) != Hear::Halted(Trouble::Gone) {}
    let log = lab.log();
    let looks = log.iter().filter(|l| looks_for(&l.at, l.call, "b")).count();
    assert!(looks > 0);
    drop(window);
    w.join().unwrap().unwrap();

    // In the last of them it is said, and after it the drive is there.
    let room = job("again-early");
    let (home, count) = (room.at("home"), AtomicU32::new(0));
    // Weak, or the lab and its hook would keep each other, and the room.
    let there = Arc::new(std::sync::OnceLock::<std::sync::Weak<Lab>>::new());
    let (lab, said) = (there.clone(), std::sync::Mutex::new(None));
    let hook: Hook = Box::new(move |_, call, at| {
        if !looks_for(at, call, "b") {
            return;
        }
        let n = count.fetch_add(1, SeqCst) as usize + 1;
        if n == looks {
            *said.lock().unwrap() = Some(says_again(&home))
        } else if n == looks + 1 {
            lab.wait().upgrade().expect("it is at work").put_back()
        }
    });
    let rules = Rules {
        hook: Some(hook),
        ..out(&room)
    };
    let (lab, w) = worker(&room, rules, 300);
    let _ = there.set(Arc::downgrade(&lab));
    let window = Window::of(&room);
    window.client.past();
    let end = window.within(SOON, 9).expect("it was said to nobody");
    assert_eq!(report(end).done, 1);
    drop((window, lab));
    w.join().unwrap().unwrap();
}
/// Many files on a drive that can read none of them.
fn all_bad(room: &Room, many: usize) -> Ask {
    let names: Vec<_> = (0..many).map(|n| format!("a/bad-{n:02}")).collect();
    let all: Vec<_> = names.iter().map(|n| (n.as_str(), "bad")).collect();
    files(room, &all);
    files(room, &[("b/", "")]);
    let from = names.iter().map(|n| room.at(n)).collect();
    Ask::Copy(from, room.at("b"), false)
}
/// `tried` is called for each of them, before it fails, with its number.
fn bad_drive(room: &Room, count: &Arc<AtomicU32>, tried: Box<dyn Fn(u32) + Send + Sync>) -> Rules {
    let count = count.clone();
    let hook: Hook = Box::new(move |_, call, _| {
        if call == Call::Copy {
            tried(count.fetch_add(1, SeqCst) + 1)
        }
    });
    Rules {
        hook: Some(hook),
        always: vec![(Call::Copy, r"a\bad".into(), 1117)],
        ..two_drives(room)
    }
}
/// A drive fails for one file after the other. What was said before anybody
/// could know that is no reason to go on with it.
#[test]
fn try_again_is_not_meant_for_a_drive_that_fails_later() {
    let room = Room::new("again-fails");
    let (ask, home) = (all_bad(&room, 10), room.at("home"));
    let (count, said) = (Arc::new(AtomicU32::new(0)), std::sync::Mutex::new(None));
    let tried = move |n| {
        if n == 8 {
            *said.lock().unwrap() = Some(says_again(&home))
        }
    };
    let rules = bad_drive(&room, &count, Box::new(tried));
    let (_, w) = worker(&room, rules, 300);
    let window = Window::of(&room);
    let n = window.client.ask(ask);
    assert!(matches!(window.next(n), Hear::Begun(..)));
    assert_eq!(window.next(n), Hear::Halted(Trouble::Failing));
    std::thread::sleep(QUIET);
    assert_eq!(count.load(SeqCst), 8);
    window.client.again(n);
    assert_eq!(report(window.next(n)).done, 0);
    assert_eq!(count.load(SeqCst), 10);
    drop(window);
    w.join().unwrap().unwrap();
}
/// A job waits because its drive fails for one file after the other. A window
/// that comes, a list of drives, and another worker are no reason to ask more
/// of that drive. Only the button of this job is, and Cancel, which asks for
/// nothing. Whoever wants something else is not held up.
#[test]
fn only_the_button_goes_on_with_a_drive_that_fails() {
    for cancels in [false, true] {
        let room = Room::new("again-button");
        let (ask, count) = (all_bad(&room, 18), Arc::new(AtomicU32::new(0)));
        let comes_up = || worker(&room, bad_drive(&room, &count, Box::new(|_| ())), 300).1;
        let tried = |n: u32| {
            std::thread::sleep(QUIET);
            assert_eq!(count.load(SeqCst), n)
        };
        let waits = |window: &Window, n| {
            assert!(matches!(window.next(n), Hear::Begun(..)));
            assert_eq!(window.next(n), Hear::Halted(Trouble::Failing))
        };
        let w = comes_up();
        let window = Window::of(&room);
        let n = window.client.ask(ask);
        waits(&window, n);
        tried(8);
        let other = Window::of(&room);
        other.client.resume();
        waits(&other, n);
        let list = other.client.never(Some(vec![]));
        assert!(matches!(other.next(list), Hear::Never(..)));
        tried(8);
        drop((window, other));
        w.join().unwrap().unwrap();

        let w = comes_up();
        let window = Window::of(&room);
        window.client.resume();
        waits(&window, n);
        let name = crate::names::Name::text("new").unwrap();
        let new = window.client.ask(Ask::NewFolder(room.at("b"), name));
        assert_eq!(report(window.end(new, replace)).done, 1);
        tried(8);
        drop(window);
        w.join().unwrap().unwrap();

        // The first word that this worker hears, whenever it hears it.
        let w = comes_up();
        let window = Window::of(&room);
        window.client.again(n);
        // It may have said before that it waits.
        while !(window.next(n) == Hear::Halted(Trouble::Failing) && count.load(SeqCst) >= 16) {}
        tried(16);
        drop(window);
        w.join().unwrap().unwrap();

        let w = comes_up();
        let window = Window::of(&room);
        if cancels {
            window.client.cancel(n)
        } else {
            window.client.again(n)
        }
        let r = report(window.next_end(n));
        let ended = r.rest.iter().filter(|r| r.1.end == End::Cancelled);
        let (left, all) = if cancels { (2, 16) } else { (0, 18) };
        assert_eq!((ended.count(), r.rest.len()), (left, 18), "{r:?}");
        tried(all);
        drop(window);
        w.join().unwrap().unwrap();
    }
}
/// Say it to the worker of this folder, and give it the time to hear that.
fn says_again(home: &std::path::Path) -> Pipe {
    let pipe = loop {
        match Pipe::connect(&pipe::name(home)) {
            Ok(pipe) => break pipe,
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    pipe.write(&frame(5, &Say::Resume)).unwrap();
    std::thread::sleep(QUIET);
    pipe
}
/// A window that only wants to hear what there is asks nothing that has a last
/// word. When the worker goes before it has said a word, that window has heard
/// nothing, and asks the next one. After its answer it has heard all there was,
/// and nobody is asked again.
#[test]
fn a_worker_that_goes_without_a_word_is_not_the_last() {
    let room = Room::new("no-word");
    let mut worker = Pretended::new(&room);
    let window = Window::of(&room);
    window.client.resume();
    window.client.seen(7);
    let wants = [Say::Resume, Say::Seen(7)];
    let first = worker.come().unwrap();
    assert_eq!([hears(&first).1, hears(&first).1], wants);
    first.close();
    drop(first);
    let next = worker.come().expect("it has heard nothing yet");
    let said = [hears(&next), hears(&next)];
    assert_eq!([&said[0].1, &said[1].1], [&wants[0], &wants[1]]);
    say(&next, 0, &Hear::Hello(VERSION));
    say(&next, said[0].0, &Hear::Hello(VERSION));
    assert_eq!(window.any(SOON), Some((0, Hear::Hello(VERSION))));
    next.close();
    drop(next);
    assert!(worker.soon().is_none(), "it has heard all there was");
}
/// The worker has had nothing to do for its time, and in the last moment a
/// window comes for the report that nobody has seen. It hears it, and the
/// worker stays for it.
#[test]
fn a_window_that_comes_in_the_last_moment() {
    let room = Room::new("last-moment");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let world = World::new(&room, plain_rules(&room)).unwrap();
    let from = vec![room.at("a/1"), room.at("a/not")];
    let r = world.job(&Ask::Copy(from, room.at("b"), false), replace);
    let id = r.unwrap().id;
    drop(world);
    let idle = Duration::from_secs(2);
    let (lab, home) = (Lab::new(room.path(), rules()), room.at("home"));
    let w = std::thread::spawn(move || {
        // When it is let in, the time is over.
        let accept = |server: &mut Server, ms| {
            let came = server.accept(ms);
            if let Ok(Some(_)) = came {
                std::thread::sleep(idle)
            }
            came
        };
        work::run_with(lab, &home, || idle, accept, |_| {})
    });
    let pipe = connect(&room);
    let hear = || unframe::<Hear>(|into| pipe.read(into)).map(|h| h.1);
    assert_eq!(hear().unwrap(), Some(Hear::Hello(VERSION)));
    let Some(Hear::Ended(report)) = hear().unwrap() else {
        panic!()
    };
    assert_eq!(report.id, id);
    pipe.write(&frame(5, &Say::Past)).unwrap();
    assert!(matches!(hear().unwrap(), Some(Hear::Past(_))));
    drop(pipe);
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
}
/// W14 and S11: a job whose drive never comes back holds nobody up, and can be
/// closed. B34: what it needs stays, and whoever wants to change it hears of
/// that at once.
#[test]
fn w14_a_lost_drive_holds_nobody_up() {
    let room = Room::new("w14");
    let all = [("a/1", "one"), ("a/2", "two"), ("a/4", "four"), ("b/", "")];
    files(&room, &all);
    let world = World::new(&room, two_drives(&room)).unwrap();
    let from = vec![room.at("a/1"), room.at("a/2")];
    let draft = world.engine.plan(9, &Ask::Move(from, room.at("b")));
    let (id, _) = world.engine.begin(draft).unwrap();
    drop(world);
    let gone = || Rules {
        always: vec![(Call::Folder, r"\b".into(), 1167)],
        ..two_drives(&room)
    };
    // Also after a restart, where such jobs come first.
    for (old, new) in [("a/4", "3"), ("a/3", "4")] {
        let (_, w) = worker(&room, gone(), 300);
        let window = Window::of(&room);
        let rename = |old: &str, new| {
            let new = crate::names::Name::text(new).unwrap();
            let n = window.client.ask(Ask::Rename(vec![(room.at(old), new)]));
            let end = window.within(Duration::from_secs(8), n);
            report(end.expect("it is not queued"))
        };
        assert_eq!(rename(old, new).done, 1);
        let r = rename("a/1", "5");
        let needed = |e: &Ended| e.end == End::Failed(Trouble::InJob(9));
        assert!(r.done == 0 && r.rest.iter().all(|e| needed(&e.1)), "{r:?}");
        assert_eq!(r.rest.len(), 1);
        drop(window);
        w.join().unwrap().unwrap();
    }
    // The user gives it up.
    let (_, w) = worker(&room, gone(), 300);
    let window = Window::of(&room);
    window.client.cancel(9);
    let r = report(
        window
            .within(Duration::from_secs(8), 9)
            .expect("it can be closed"),
    );
    assert_eq!(r.id, id);
    assert!(r.rest.iter().all(|e| e.1.end == End::Cancelled), "{r:?}");
    // And then its files are the user's again.
    let n = window.client.ask(Ask::Recycle(vec![room.at("a/1")]));
    assert_eq!(report(window.end(n, replace)).done, 1);
    drop(window);
    w.join().unwrap().unwrap();
    assert!(!crate::journal::has_open_jobs(&room.at("home")));
    assert_eq!(shown(&seen(&room)), ["a/", "a/2=two", "a/4=four", "b/"]);
}
/// W17: a report may be longer than any one message.
#[test]
fn w17_a_report_of_any_length() {
    let path = std::path::PathBuf::from(format!(r"C:\{}", "a folder\\".repeat(20)));
    let one = |n: u32| Question {
        id: n,
        from: path.join(n.to_string()),
        to: Some(path.join(n.to_string())),
        clash: Clash::Taken(1, 2, false, true),
        answers: vec![Answer::Both, Answer::Replace, Answer::Skip],
    };
    let hear = Hear::Asked(1, (0..190_000).map(one).collect(), false);
    let all = frame(7, &hear);
    assert!(all.len() > 64 << 20, "{}", all.len());
    let mut at = 0;
    let got = unframe::<Hear>(|into| {
        into.copy_from_slice(&all[at..at + into.len()]);
        at += into.len();
        Ok(())
    });
    let (n, got) = got.unwrap();
    assert!(n == 7 && got == Some(hear) && at == all.len());
}
/// W18: an error while nobody comes is no reason to leave the jobs alone.
#[test]
fn w18_an_error_in_accept_does_not_end_the_worker() {
    let room = Room::new("w18");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    let slow = Rules {
        hook: Some(Box::new(|_, _, _| {
            std::thread::sleep(Duration::from_millis(20))
        })),
        ..rules()
    };
    fs::create_dir(room.at("home")).unwrap();
    let lab = Lab::new(room.path(), slow);
    let (home, fails) = (room.at("home"), AtomicU32::new(0));
    let w = std::thread::spawn(move || {
        // The first window comes. After that it fails a few times.
        let accept = |server: &mut Server, ms| match fails.fetch_add(1, SeqCst) {
            0 => server.accept(5000),
            1..=5 => Err(io::Error::from_raw_os_error(1450)),
            _ => server.accept(ms),
        };
        work::run_with(lab, &home, || QUIET, accept, |_| {})
    });
    let window = Window::of(&room);
    let n = window
        .client
        .ask(Ask::Move(vec![room.at("a/1")], room.at("b")));
    assert_eq!(report(window.end(n, replace)).done, 1);
    drop(window);
    assert_eq!(w.join().unwrap().unwrap(), work::Left::Idle);
}
/// S20: the drive goes while the answer is taken in. Not the journal.
#[test]
fn s20_an_answer_while_the_drive_is_gone() {
    let room = Room::new("s20a");
    files(&room, &[("a/1", "one"), ("b/", "")]);
    // Somebody takes the name while the file is copied.
    let at = room.at("b/1");
    let taken = Rules {
        hook: Some(Box::new(move |_, call, _| {
            if call == Call::Copy {
                fs::write(&at, "somebody's").unwrap()
            }
        })),
        ..two_drives(&room)
    };
    let (lab, w) = worker(&room, taken, 300);
    let window = Window::of(&room);
    let n = window
        .client
        .ask(Ask::Copy(vec![room.at("a/1")], room.at("b"), false));
    assert!(matches!(window.next(n), Hear::Begun(..)));
    let Hear::Asked(round, q, true) = window.next(n) else {
        panic!()
    };
    lab.pull_out(drive(2, Fs::Ntfs).id);
    window
        .client
        .answer(n, round, vec![(q[0].id, Answer::Both)]);
    assert_eq!(window.next(n), Hear::Halted(Trouble::Gone));
    drop(window);
    let _ = w.join().unwrap();
}
