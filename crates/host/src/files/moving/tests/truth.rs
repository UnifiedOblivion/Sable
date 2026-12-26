//! What is said about a job is so, whoever asked for it and whatever comes
//! after it.
use super::*;

/// The Dock, or whatever else of Sable changes files beside the windows.
pub fn other(room: &Arc<Room>) -> Jobs {
    let jobs = Jobs::new(&room.home(), room.start(), || {});
    // As when a worker rings that has started for somebody else.
    manager(|m| m.moving.as_ref().unwrap().jobs.join());
    jobs
}
/// How the jobs of a window stand, the oldest first.
pub fn stands(m: &mut Manager) -> Vec<State> {
    let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
    jobs.iter().map(|j| j.state.clone()).collect()
}
pub fn note(m: &mut Manager) -> Option<String> {
    m.windows[0].files.note.clone()
}
/// A picture of the window for whoever looks at the words.
pub fn shot(name: &str) {
    let Some(dir) = std::env::var_os("SABLE_REVIEW") else {
        return;
    };
    settle(300);
    let image = photograph(manager(|m| m.windows[0].hwnd).unwrap());
    let path = Path::new(&dir).join(format!("{name}.png"));
    std::fs::write(path, encode_png(&image).unwrap()).unwrap()
}
/// So many files that take a while to copy.
pub fn large(room: &Room, folder: &str, n: usize) -> Vec<PathBuf> {
    let text = "x".repeat((1 << 20) + 1);
    let file = |i| room.file(&format!("{folder}/{i}.bin"), &text);
    (0..n).map(file).collect()
}
pub fn both(m: &mut Manager) -> [String; 2] {
    [line_of(m), also(m)].map(Option::unwrap_or_default)
}
/// It was said long enough that these went well.
pub fn later() {
    manager(|m| {
        let moving = m.moving.as_mut().unwrap();
        let over = moving.mine.values_mut().filter_map(|m| m.over.as_mut());
        over.for_each(|at| *at -= 11.)
    });
}
/// A file that another program does not let go is asked to go to the bin.
fn one_is_left(room: &Room, file: &str) {
    use std::os::windows::fs::OpenOptionsExt;
    let mut how = std::fs::OpenOptions::new();
    let held = how.read(true).share_mode(0).open(room.at(file)).unwrap();
    ask(Change::Recycle(vec![room.at(file)]));
    let left = |m: &mut Manager| line_of(m).is_some_and(|l| l.contains("failed"));
    assert!(until(12000, left), "{}", manager(how_it_is).unwrap());
    drop(held)
}

/// Where the line leads when a step back was refused.
fn way(m: &mut Manager) -> Option<(PathBuf, Vec<OsString>)> {
    let moving = m.moving.as_ref().unwrap();
    let job = moving.jobs.board.jobs.last()?;
    ways::on(moving, job).map(|w| (w.folder, w.files))
}
/// One of the names is in use again, so nothing comes back. The line says so,
/// and leads to the files in the bin.
#[test]
fn a_step_back_that_was_refused_says_that_nothing_came_back() {
    on_stage(|| {
        let room = Room::new("refused");
        for name in ["a", "b", "c", "d"] {
            room.file(&format!("here/{name}.txt"), name);
        }
        open_in(&room, "here");
        let thrown = ["a", "b", "c"].map(|n| room.at(&format!("here/{n}.txt")));
        ask(Change::Recycle(thrown.to_vec()));
        assert!(until(8000, |m| no_jobs(m) && shown(m).0 == ["d.txt"]));
        room.file("here/b.txt", "newer");
        room.file("here/c.txt", "newer");
        key(Key::Letter('Z'), CTRL);
        let refused =
            "Nothing was undone because of “c.txt” and 1 more. That name is already taken";
        let there = until(8000, |m| line_of(m).as_deref() == Some(refused));
        assert!(there, "{}", manager(how_it_is).unwrap());
        assert_eq!(room.in_bin(), thrown);
        assert!(until(3000, says(said_as::IN_BIN)));
        shot("a1-refused");
        // The bin itself is not opened here: it is that of this PC.
        let files = thrown.clone().map(PathBuf::into_os_string).to_vec();
        assert_eq!(manager(way).unwrap(), Some((Place::Bin.path(), files)));
        press_named("Show");
        assert!(until(3000, asked));
        let rows = manager(|m| m.windows[0].files.ledger().unwrap().say.rows.len());
        assert_eq!(rows, Some(2));
        leave();
        room.end()
    })
}
/// Somebody has changed one of two copies. Neither goes, and the line leads to
/// the one that was changed.
#[test]
fn a_copy_that_was_changed_is_shown_when_it_stays() {
    on_stage(|| {
        let room = Room::new("changed");
        let from = ["a", "b"].map(|n| room.file(&format!("from/{n}.txt"), n));
        room.folder("to");
        open_in(&room, "from");
        bring(Ask::Copy(from.to_vec(), room.at("to"), false));
        assert!(until(8000, |m| no_jobs(m) && room.names("to").len() == 2));
        room.file("to/b.txt", "and more");
        key(Key::Letter('Z'), CTRL);
        let refused = "Nothing was undone because of “b.txt”. It changed since then";
        let there = until(8000, |m| line_of(m).is_some_and(|l| l.starts_with(refused)));
        assert!(there, "{}", manager(how_it_is).unwrap());
        assert_eq!(room.names("to"), ["a.txt", "b.txt"]);
        assert!(until(3000, says(said_as::WHERE)));
        press_named(said_as::WHERE);
        assert!(until(5000, |m| chosen(m) == ["b.txt"]));
        let at = manager(|m| m.windows[0].files.pane().path.clone());
        assert_eq!(at, Some(room.at("to")));
        leave();
        room.end()
    })
}

/// What went wrong stays until it is closed, and hides nothing that comes
/// after it: neither how far a copy is, with Cancel, nor what was done last,
/// with Undo.
#[test]
fn an_old_message_hides_nothing_that_comes_after_it() {
    on_stage(|| {
        let room = Room::new("oldline");
        for name in ["a", "b", "c"] {
            room.file(&format!("here/{name}.txt"), name);
        }
        let from = large(&room, "from", 40);
        room.folder("to");
        open_in(&room, "here");
        one_is_left(&room, "here/a.txt");
        // The end of what is done after it.
        ask(Change::Recycle(vec![room.at("here/b.txt")]));
        let gone = |m: &mut Manager| line_of(m).is_some_and(|l| l.starts_with("“b.txt” moved"));
        assert!(until(8000, gone), "{}", manager(how_it_is).unwrap());
        assert!(until(3000, says("Undo")));
        let more = said_as::more(1);
        assert!(until(3000, says(&more)), "that it waits is seen");
        // It comes at a press, and by itself as soon as the line is free.
        let left = |text: &str| text.starts_with("“a.txt” failed");
        press_named(&more);
        assert!(until(3000, |m| line_of(m).is_some_and(|l| left(&l))));
        assert!(until(3000, |m| !says(&more)(m)));
        // A job that runs keeps its place, whatever comes and goes beside it.
        room.rules.slow.store(150, SeqCst);
        bring(Ask::Copy(from, room.at("to"), false));
        let runs = |m: &mut Manager| {
            let d = m.windows[0].files.doing();
            d.is_some_and(|d| d.share.is_some_and(|s| s > 0.02))
        };
        assert!(until(8000, runs), "{}", manager(how_it_is).unwrap());
        assert!(until(3000, says("Cancel")));
        later();
        assert!(until(3000, |m| left(&both(m)[1])), "{:?}", manager(both));
        assert_eq!(manager(both).unwrap()[0], "Copying 40 items to to");
        ask(Change::Recycle(vec![room.at("here/c.txt")]));
        let gone = |m: &mut Manager| also(m).is_some_and(|l| l.starts_with("“c.txt” moved"));
        assert!(until(8000, gone), "{:?}", manager(both));
        for name in ["Undo", "Cancel", &more] {
            assert!(until(3000, says(name)), "{name}")
        }
        shot("a7-beside-a-copy");
        later();
        assert!(until(3000, |m| left(&both(m)[1])), "{:?}", manager(both));
        press_named("Cancel");
        assert!(until(8000, no_jobs));
        // Once it is closed it is gone, and nothing else is.
        let stopped = |m: &mut Manager| line_of(m).is_some_and(|l| l.contains("cancelled"));
        assert!(until(3000, stopped), "{:?}", manager(both));
        later();
        assert!(until(3000, |m| left(&both(m)[0])), "{:?}", manager(both));
        press_named("Close");
        assert!(until(3000, |m| line_of(m).is_none()));
        leave();
        room.end()
    })
}

/// A drive cannot read one file, and does so the next time. The others are
/// there, and that one is tried again from the line or from its row.
#[test]
fn a_file_a_drive_could_not_read_can_be_tried_again() {
    on_stage(|| {
        let room = Room::new("broken");
        room.file("here/x.txt", "x");
        room.folder("to");
        open_in(&room, "here");
        for bad in [&["1.bin"][..], &["1.bin", "2.bin"]] {
            let from = large(&room, "from", 3);
            *room.rules.broken.lock().unwrap() = Some((bad[0], 1117));
            // The second one is missing by then, and cannot be tried again.
            if bad.len() > 1 {
                std::fs::remove_file(room.at("from").join(bad[1])).unwrap()
            }
            bring(Ask::Copy(from, room.at("to"), false));
            assert!(until(8000, no_jobs), "{}", manager(how_it_is).unwrap());
            if bad.len() > 1 {
                assert!(until(3000, says("Show")), "{}", manager(how_it_is).unwrap());
                press_named("Show");
                assert!(until(3000, asked))
            }
            let there = until(3000, says("Try again"));
            assert!(there, "{}", manager(how_it_is).unwrap());
            assert!(!room.at("to").join(bad[0]).exists());
            *room.rules.broken.lock().unwrap() = None;
            press_named("Try again");
            let there = until(8000, |m| no_jobs(m) && room.at("to").join(bad[0]).exists());
            assert!(there, "{}", manager(how_it_is).unwrap());
            for name in room.names("to") {
                std::fs::remove_file(room.at("to").join(name)).unwrap()
            }
            key(Key::Escape, PLAIN);
            later()
        }
        leave();
        room.end()
    })
}

/// A move is called off while its drive is gone. What had moved by then is
/// said, with the step that takes it back, and so is the half file that stays
/// there, with its folder.
#[test]
fn what_moved_before_a_cancel_is_said_and_can_be_taken_back() {
    on_stage(|| {
        let room = Room::new("calledoff");
        large(&room, "here/Trip/Days", 6);
        room.file("here/x.txt", "x");
        let stick = room.folder("Stick");
        *room.rules.other.lock().unwrap() = Some(stick.clone());
        open_in(&room, "here");
        room.rules.slow.store(150, SeqCst);
        bring(Ask::Move(vec![room.at("here/Trip")], stick.clone()));
        let begun = |m: &mut Manager| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            jobs[0].share().is_some_and(|s| s > 0.3)
        };
        assert!(until(8000, begun), "{}", manager(how_it_is).unwrap());
        *room.rules.gone.lock().unwrap() = Some(stick);
        let halted = |m: &mut Manager| stands(m).contains(&State::Halted(Trouble::Gone));
        assert!(until(8000, halted), "{}", manager(how_it_is).unwrap());
        assert!(until(3000, says("Cancel")));
        press_named("Cancel");
        assert!(until(8000, no_jobs), "{}", manager(how_it_is).unwrap());
        assert!(until(3000, says("Undo")), "{}", manager(how_it_is).unwrap());
        assert!(manager(says("Close")).unwrap());
        let line = manager(line_of).unwrap().unwrap();
        for part in [
            " files moved, ",
            " cancelled. What was written of “",
            r".bin” may be left in “Stick\Trip\Days” as “.sable-",
        ] {
            assert!(line.contains(part), "{line}")
        }
        shot("b4-called-off");
        *room.rules.gone.lock().unwrap() = None;
        room.rules.slow.store(0, SeqCst);
        press_named("Undo");
        assert!(until(8000, |m| no_jobs(m)
            && room.names("here/Trip/Days").len() == 6));
        leave();
        room.end()
    })
}

/// The Dock is at work when Ctrl+Z is pressed in a window. What was done before
/// that stays as it is.
#[test]
fn a_step_back_waits_for_the_dock_too() {
    on_stage(|| {
        let room = Room::new("busydock");
        let one = room.file("here/one.txt", "1");
        let two = room.file("here/two.txt", "2");
        room.folder("to");
        open_in(&room, "here");
        bring(Ask::Move(vec![one], room.at("to")));
        assert!(until(8000, |m| no_jobs(m) && shown(m).0 == ["two.txt"]));
        // Somebody else has the turn in Windows' engine.
        room.rules.turn.store(true, SeqCst);
        let mut dock = other(&room);
        dock.ask(Ask::Recycle(vec![two]));
        let waits = |m: &mut Manager| {
            let all = stands(m);
            all.iter().any(|s| matches!(s, State::WaitsForWindows(_)))
        };
        assert!(until(8000, waits), "{}", manager(how_it_is).unwrap());
        key(Key::Letter('Z'), CTRL);
        settle(800);
        assert_eq!(room.names("to"), ["one.txt"], "that is older");
        assert_eq!(manager(note).unwrap().as_deref(), Some(said_as::BUSY));
        // And once the Dock is done, that is what goes back.
        room.rules.turn.store(false, SeqCst);
        assert!(until(8000, |m| no_jobs(m) && room.in_bin().len() == 1));
        key(Key::Letter('Z'), CTRL);
        assert!(until(8000, |m| no_jobs(m) && room.in_bin().is_empty()));
        assert_eq!(room.names("here"), ["two.txt"]);
        assert_eq!(room.names("to"), ["one.txt"]);
        drop(dock);
        leave();
        room.end()
    })
}
/// One that waits for its drive may wait for ever. What was done after it can
/// be taken back, and what was done before it cannot.
#[test]
fn a_step_back_never_goes_past_one_that_is_held_up() {
    on_stage(|| {
        let room = Room::new("pasthalted");
        let one = room.file("here/one.txt", "1");
        let large = "x".repeat((1 << 20) + 1);
        let from: Vec<_> = (0..6)
            .map(|i| room.file(&format!("from/{i}.txt"), &large))
            .collect();
        room.folder("to");
        room.folder("stick");
        open_in(&room, "here");
        bring(Ask::Move(vec![one], room.at("to")));
        assert!(until(8000, |m| no_jobs(m) && shown(m).0.is_empty()));
        room.rules.slow.store(150, SeqCst);
        bring(Ask::Copy(from, room.at("stick"), false));
        let begun = |m: &mut Manager| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            jobs.iter().any(|j| j.share().is_some_and(|s| s > 0.1))
        };
        assert!(until(8000, begun));
        *room.rules.gone.lock().unwrap() = Some(room.at("stick"));
        let halted = |m: &mut Manager| stands(m).contains(&State::Halted(Trouble::Gone));
        assert!(until(8000, halted), "{}", manager(how_it_is).unwrap());
        key(Key::Letter('Z'), CTRL);
        settle(800);
        assert_eq!(room.names("to"), ["one.txt"]);
        assert_eq!(manager(note).unwrap().as_deref(), Some(said_as::BUSY));
        // Something newer.
        room.rules.slow.store(0, SeqCst);
        make_folder();
        assert!(until(8000, |m| m.windows[0].files.is_naming()));
        key(Key::Escape, PLAIN);
        key(Key::Letter('Z'), CTRL);
        assert!(until(8000, |_| room.names("here").is_empty()));
        assert_eq!(room.names("to"), ["one.txt"]);
        *room.rules.gone.lock().unwrap() = None;
        leave();
        room.end()
    })
}
