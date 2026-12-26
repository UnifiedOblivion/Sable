//! What the line counts and names is what the job has done.
use super::{truth::*, *};
use std::{fs::File, os::windows::fs::OpenOptionsExt};

/// Another program has this file open and lets nobody rename or remove it.
fn hold(room: &Room, file: &str) -> File {
    let mut how = std::fs::OpenOptions::new();
    how.read(true).share_mode(1).open(room.at(file)).unwrap()
}
fn is_line(text: impl Into<String>) -> impl Fn(&mut Manager) -> bool {
    let text = Some(text.into());
    move |m| line_of(m) == text
}

/// Many files get new names, and one of them is in use. The line says which
/// one and why until somebody closes it, and tries just that one again.
#[test]
fn one_of_many_names_is_told_by_the_file_and_why() {
    on_stage(|| {
        let room = Room::new("many");
        for i in 0..40 {
            room.file(&format!("here/IMG_{i:02}.jpg"), "x");
        }
        open_in(&room, "here");
        let held = hold(&room, "here/IMG_07.jpg");
        key(Key::Letter('A'), CTRL);
        key(Key::F(2), PLAIN);
        act(|f| f.write("Sea ??"));
        key(Key::Enter, PLAIN);
        let left = "“IMG_07.jpg” failed. Another app is using it. \
                    Close it there and try again";
        assert!(
            until(12000, is_line(left)),
            "{}",
            manager(how_it_is).unwrap()
        );
        shot("a2-one-of-many");
        let far = |m: &mut Manager| m.windows[0].files.doing().map(|d| d.far.clone());
        assert_eq!(manager(far).unwrap().unwrap(), "39 items renamed, 1 failed");
        assert!(!manager(|m| m.windows[0].files.is_naming()).unwrap());
        assert_eq!(manager(note).unwrap(), None, "it is said once");
        // Another key does not take it away, nor does the time.
        key(Key::Down, PLAIN);
        later();
        settle(200);
        assert!(manager(is_line(left)).unwrap());
        assert!(until(3000, |m| {
            let (all, _) = shown(m);
            all.len() == 40 && all.contains(&"IMG_07.jpg".into())
        }));
        drop(held);
        press_named("Try again");
        assert!(until(8000, |m| no_jobs(m) && !room.at("here/IMG_07.jpg").exists()));
        assert_eq!(room.names("here").len(), 40);
        assert!(until(3000, |m| line_of(m).is_none_or(|l| !l.contains("failed"))));
        leave();
        room.end()
    })
}
/// Some files of a folder were left out by choice. That is no trouble: so many
/// are said, and all of it can be taken back.
#[test]
fn a_folder_with_files_left_out_is_moved_in_part() {
    on_stage(|| {
        let room = Room::new("part");
        for name in ["a", "b", "c"] {
            room.file(&format!("from/Trip/{name}.txt"), "new");
        }
        for name in ["a", "b"] {
            room.file(&format!("here/Trip/{name}.txt"), "old, longer");
        }
        open_in(&room, "here");
        bring(Ask::Move(vec![room.at("from/Trip")], room.at("here")));
        assert!(until(8000, asked));
        for _ in 0..2 {
            key(Key::Letter('3'), PLAIN)
        }
        key(Key::Enter, PLAIN);
        let part = is_line("“Trip” partially moved, 2 skipped");
        assert!(until(8000, part), "{}", manager(how_it_is).unwrap());
        shot("a3-in-part");
        assert!(until(3000, says("Undo")) && !manager(says("Close")).unwrap());
        assert_eq!(room.names("from/Trip"), ["a.txt", "b.txt"]);
        press_named("Undo");
        assert!(until(8000, |m| no_jobs(m) && room.names("from/Trip").len() == 3));
        assert_eq!(room.names("here/Trip"), ["a.txt", "b.txt"]);
        leave();
        room.end()
    })
}
/// Half of a folder is not all of it, whatever else is counted.
#[test]
fn a_folder_that_was_ended_in_the_middle_is_not_called_done() {
    on_stage(|| {
        let room = Room::new("half");
        for d in 0..4 {
            large(&room, &format!("from/trip/d{d}"), 3);
        }
        room.folder("to");
        open_in(&room, "to");
        room.rules.slow.store(150, SeqCst);
        bring(Ask::Copy(vec![room.at("from/trip")], room.at("to"), false));
        let some = |m: &mut Manager| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            jobs[0].share().is_some_and(|s| s > 0.2)
        };
        assert!(until(12000, some));
        press_named("Cancel");
        assert!(until(8000, no_jobs), "{}", manager(how_it_is).unwrap());
        // So many as lie there.
        let came = |d| room.names(&format!("to/trip/d{d}")).len();
        let came: usize = (0..4)
            .filter(|d| room.at(&format!("to/trip/d{d}")).exists())
            .map(came)
            .sum();
        assert!(came > 1 && came < 12, "{came}");
        let part = format!("{came} files copied, {} cancelled", 12 - came);
        assert!(
            until(3000, is_line(part)),
            "{}",
            manager(how_it_is).unwrap()
        );
        assert!(until(3000, says("Undo")));
        leave();
        room.end()
    })
}
/// Delete is pressed twice at once. The second finds its files on their way
/// already, and there is nothing to say about that.
#[test]
fn a_second_delete_at_once_takes_no_undo_away() {
    on_stage(|| {
        let room = Room::new("twice");
        for name in ["a", "b", "c"] {
            room.file(&format!("here/{name}.txt"), name);
        }
        open_in(&room, "here");
        let (a, b) = (room.at("here/a.txt"), room.at("here/b.txt"));
        ask(Change::Recycle(vec![a.clone()]));
        ask(Change::Recycle(vec![a.clone()]));
        assert!(until(8000, |m| no_jobs(m) && room.in_bin().len() == 1));
        let gone = is_line("“a.txt” moved to the Recycle Bin");
        assert!(until(3000, gone), "{}", manager(how_it_is).unwrap());
        settle(300);
        assert!(manager(says("Undo")).unwrap());
        assert_eq!(manager(stands).unwrap().len(), 1);
        // One of two is new, and only that one counts.
        ask(Change::Recycle(vec![a, b]));
        let gone = is_line("1 item moved to the Recycle Bin");
        assert!(until(8000, gone), "{}", manager(how_it_is).unwrap());
        assert!(until(3000, says("Undo")));
        // What was gone before somebody else took it is still told.
        room.file("here/x.txt", "x");
        std::fs::remove_file(room.at("here/x.txt")).unwrap();
        ask(Change::Recycle(vec![room.at("here/x.txt")]));
        let left = |m: &mut Manager| line_of(m).is_some_and(|l| l.starts_with("“x.txt” failed"));
        assert!(until(8000, left), "{}", manager(how_it_is).unwrap());
        leave();
        room.end()
    })
}
/// The Notch takes back what a window has just said to be moved.
#[test]
fn a_line_goes_when_its_job_was_undone_elsewhere() {
    on_stage(|| {
        let room = Room::new("elsewhere");
        let trip = room.file("from/trip.txt", "x");
        room.folder("to");
        open_in(&room, "from");
        bring(Ask::Move(vec![trip.clone()], room.at("to")));
        let moved = is_line("“trip.txt” moved");
        assert!(until(8000, moved), "{}", manager(how_it_is).unwrap());
        assert!(until(3000, says("Undo")));
        let turn = |m: &mut Manager| m.moving.as_ref().unwrap().jobs.board.turn(false);
        assert!(until(3000, |m| turn(m).is_some()));
        let turn = manager(turn).unwrap().unwrap();
        let mut notch = other(&room);
        notch.turn(&turn);
        assert!(until(8000, |_| trip.exists()));
        let stale = |m: &mut Manager| line_of(m).is_some_and(|l| l.contains("moved"));
        assert!(until(3000, |m| !stale(m)), "{:?}", manager(line_of));
        // A step back of one's own stays, with the way forward.
        ask(Change::Recycle(vec![trip.clone()]));
        assert!(until(8000, says("Undo")));
        press_named("Undo");
        assert!(until(8000, |m| trip.exists() && is_line("Undone")(m)));
        settle(400);
        assert!(manager(is_line("Undone")).unwrap() && manager(says("Redo")).unwrap());
        drop(notch);
        leave();
        room.end()
    })
}
/// What could not be done was done after all. The refusal has nothing to say
/// any more.
#[test]
fn a_refusal_goes_once_the_same_thing_has_worked() {
    on_stage(|| {
        let room = Room::new("after");
        let a = room.file("here/a.txt", "a");
        room.file("here/b.txt", "b");
        open_in(&room, "here");
        ask(Change::Recycle(vec![a.clone()]));
        assert!(until(8000, |m| no_jobs(m) && !a.exists()));
        room.file("here/a.txt", "newer");
        key(Key::Letter('Z'), CTRL);
        let refused = |m: &mut Manager| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            jobs.iter()
                .any(|j| matches!(j.state, State::Over(Over::Refused(_))))
        };
        assert!(until(8000, refused));
        std::fs::remove_file(&a).unwrap();
        key(Key::Letter('Z'), CTRL);
        assert!(until(8000, |m| a.exists() && is_line("Undone")(m)));
        assert!(until(3000, |m| !refused(m)));
        // The same for a file that somebody had open.
        let held = hold(&room, "here/b.txt");
        ask(Change::Recycle(vec![room.at("here/b.txt")]));
        let left = |m: &mut Manager| line_of(m).is_some_and(|l| l.starts_with("“b.txt” failed"));
        assert!(until(12000, left), "{}", manager(how_it_is).unwrap());
        drop(held);
        ask(Change::Recycle(vec![room.at("here/b.txt")]));
        assert!(until(8000, is_line("“b.txt” moved to the Recycle Bin")));
        later();
        assert!(
            until(3000, |m| line_of(m).is_none()),
            "{:?}",
            manager(line_of)
        );
        leave();
        room.end()
    })
}
/// The engine may say why without saying of what. No line has an empty name in
/// it, and a folder that was not made is not "left".
#[test]
fn a_folder_that_was_not_made_has_its_name() {
    on_stage(|| {
        let room = Room::new("notmade");
        room.file("here/a.txt", "a");
        open_in(&room, "here");
        for path in [PathBuf::new(), room.at("here/New folder")] {
            manager(|m| {
                let by = m.by(m.windows[0].hwnd);
                let name = Name::text(said_as::NEW_FOLDER).unwrap();
                let ask = Ask::NewFolder(room.at("nowhere"), name);
                m.begin(by, ask, Mine::default());
                let board = &mut m.moving.as_mut().unwrap().jobs.board;
                let number = board.jobs.last().unwrap().number;
                let why = vec![(path, Trouble::Denied)];
                let said = board.hear(number, fileops::talk::Hear::Refused(why), now());
                m.hear_job(said.unwrap());
                m.line_up(true)
            });
            let line = "Couldn’t create “New folder”. Windows doesn’t allow this here";
            assert_eq!(manager(line_of).unwrap().as_deref(), Some(line));
            manager(|m| {
                let hwnd = m.windows[0].hwnd;
                let number = m.windows[0].files.doing().unwrap().number;
                m.step_of_job(hwnd, number, Step::Close)
            });
        }
        leave();
        room.end()
    })
}
