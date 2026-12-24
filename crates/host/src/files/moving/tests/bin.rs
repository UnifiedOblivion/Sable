//! Out of the bin and out of it for good, and what is said that is about no
//! job of today. The bin is a folder of the room.
use super::*;

fn throw_away(room: &Room, names: &[&str]) {
    let what = names.iter().map(|n| room.at(n)).collect();
    ask(Change::Recycle(what));
    let there = names.len();
    assert!(until(8000, |m| no_jobs(m) && room.in_bin().len() == there));
}

/// Each goes back to where it was, a folder that is gone is made again, and
/// what has the name now stays. The one that got a number is known by it.
#[test]
fn what_was_thrown_away_goes_back_to_where_it_was() {
    on_stage(|| {
        let room = Room::new("restore");
        for name in ["a.txt", "b.txt", "deep/c.txt"] {
            room.file(&format!("here/{name}"), name);
        }
        open_in(&room, "here");
        assert!(manager(|m| m.can().bin).unwrap());
        throw_away(&room, &["here/a.txt", "here/b.txt", "here/deep/c.txt"]);
        std::fs::remove_dir(room.at("here/deep")).unwrap();
        room.file("here/b.txt", "newer");
        ask(Change::Restore(room.binned()));
        assert!(until(8000, asked));
        // Before the worker has said where it was, nobody reads "$R0a1b…".
        let line = manager(|m| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            said_as::doing(jobs.last().unwrap())
        });
        assert_eq!(line.unwrap(), "Restoring 3 items");
        press_named("Keep both");
        let there = until(8000, |m| chosen(m) == ["a.txt", "b (2).txt"] && no_jobs(m));
        assert!(there, "{}", manager(how_it_is).unwrap());
        assert_eq!(
            ["a", "b", "b (2)", "deep/c"].map(|n| room.read(&format!("here/{n}.txt"))),
            ["a.txt", "newer", "b.txt", "deep/c.txt"]
        );
        assert_eq!(room.in_bin(), [""; 0].map(PathBuf::from));
        // And that can be taken back as well.
        assert!(until(3000, says("Undo")));
        press_named("Undo");
        assert!(until(8000, |m| no_jobs(m) && room.in_bin().len() == 3));
        assert!(until(3000, |m| shown(m).0 == ["b.txt"]));
        leave();
        room.end()
    })
}

/// One that somebody else has restored since is said to be gone, and one
/// whose note is lost says so and stays.
#[test]
fn what_cannot_go_back_says_why() {
    on_stage(|| {
        let room = Room::new("norestore");
        for name in ["a", "b"] {
            room.file(&format!("here/{name}.txt"), name);
        }
        open_in(&room, "here");
        throw_away(&room, &["here/a.txt", "here/b.txt"]);
        let [a, b] = &room.binned()[..] else {
            panic!("two were thrown away")
        };
        std::fs::remove_file(&a.place).unwrap();
        let name = b.place.file_name().unwrap().to_string_lossy();
        let note = b.place.with_file_name(name.replacen("$R", "$I", 1));
        std::fs::remove_file(note).unwrap();
        ask(Change::Restore(vec![a.clone(), b.clone()]));
        assert!(until(8000, says("Show")));
        press_named("Show");
        assert!(until(3000, asked));
        let more = manager(|m| {
            let l = m.windows[0].files.ledger().unwrap();
            l.say.rows.iter().map(|r| r.more.clone()).collect()
        });
        let more: Vec<String> = more.unwrap();
        let why = |t: Trouble| said_as::trouble(&t);
        assert!(more.contains(&why(Trouble::NotInBin)), "{more:?}");
        assert!(more.contains(&why(Trouble::NoNote)), "{more:?}");
        assert!(b.place.exists());
        leave();
        room.end()
    })
}

/// It is asked once, with how many and how much. Enter alone empties nothing,
/// and what comes in after that stays.
#[test]
fn the_bin_is_emptied_after_one_question() {
    on_stage(|| {
        let room = Room::new("empty");
        for name in ["a", "b", "c"] {
            room.file(&format!("here/{name}.txt"), "0123456789");
        }
        open_in(&room, "here");
        throw_away(&room, &["here/a.txt", "here/b.txt"]);
        ask(Change::EmptyBin);
        assert!(until(8000, asked));
        let (title, row, foot) = manager(|m| {
            let l = m.windows[0].files.ledger().unwrap();
            let foot: Vec<_> = l.foot().into_iter().map(|f| f.1).collect();
            (l.say.title.clone(), l.say.rows[0].clone(), foot)
        })
        .unwrap();
        assert_eq!(title, "Delete 2 items for good?");
        assert_eq!(row.name, "Recycle Bin");
        assert!(row.more.starts_with("20 B. "), "{}", row.more);
        assert_eq!(foot, ["Empty the Recycle Bin", "Cancel"]);
        key(Key::Enter, PLAIN);
        settle(300);
        assert_eq!(room.in_bin().len(), 2, "that takes a word");
        if !manager(asked).unwrap() {
            ask(Change::EmptyBin);
            assert!(until(8000, asked))
        }
        // Meanwhile one more is thrown away.
        ask(Change::Recycle(vec![room.at("here/c.txt")]));
        assert!(until(8000, |_| room.in_bin().len() == 3));
        press_named("Empty the Recycle Bin");
        assert!(until(8000, |m| no_jobs(m) && room.in_bin().len() == 1));
        assert_eq!(room.in_bin(), [room.at("here/c.txt")]);
        assert!(!manager(says("Undo")).unwrap() || !manager(line_of).unwrap().is_none());
        leave();
        room.end()
    })
}

/// A job waits for its drive, and another one wants to take a file it needs.
/// The line leads to the first, and that one can be ended there.
#[test]
fn a_job_in_the_way_is_led_to() {
    on_stage(|| {
        let room = Room::new("inthway");
        let large = "x".repeat((1 << 20) + 1);
        let from: Vec<_> = (0..6)
            .map(|i| room.file(&format!("from/{i}.txt"), &large))
            .collect();
        room.folder("to");
        open_in(&room, "from");
        room.rules.slow.store(150, SeqCst);
        bring(Ask::Copy(from, room.at("to"), false));
        let begun = |m: &mut Manager| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            jobs[0].share().is_some_and(|s| s > 0.1)
        };
        assert!(until(8000, begun));
        *room.rules.gone.lock().unwrap() = Some(room.at("to"));
        let line = |text: &'static str| {
            move |m: &mut Manager| line_of(m).is_some_and(|l| l.contains(text))
        };
        assert!(until(20000, line("The drive is not here")));
        ask(Change::Recycle(vec![room.at("from/5.txt")]));
        let there = until(8000, says("Show that job"));
        assert!(there, "{}", manager(how_it_is).unwrap());
        assert!(manager(line("Another job")).unwrap());
        press_named("Show that job");
        assert!(until(3000, line("The drive is not here")));
        press_named("Cancel");
        // That one is over, so the other one can be tried again.
        let there = until(8000, says("Try again"));
        assert!(there, "{}", manager(how_it_is).unwrap());
        assert!(until(8000, line("5.txt")));
        room.rules.gone.lock().unwrap().take();
        press_named("Try again");
        assert!(until(8000, |_| room.in_bin() == [room.at("from/5.txt")]));
        leave();
        room.end()
    })
}

/// Windows does one thing after another, and may have asked somebody something
/// meanwhile. The line says so, leads to the job before this one, and hears
/// Cancel all the time.
#[test]
fn a_job_behind_another_one_says_so_and_can_be_ended() {
    on_stage(|| {
        let room = Room::new("behind");
        room.file("here/a.txt", "a");
        let long = "a very long name that says nothing at all.txt";
        room.file(&format!("here/{long}"), "b");
        open_in(&room, "here");
        room.rules.turn.store(true, SeqCst);
        ask(Change::Recycle(vec![room.at("here").join(long)]));
        let far = |m: &mut Manager| m.windows[0].files.doing().map(|d| d.far.clone());
        let waits = |m: &mut Manager| far(m).is_some_and(|f| f.contains("another job"));
        assert!(until(8000, waits), "{}", manager(how_it_is).unwrap());
        // The second one: the worker of the room does not know whom Windows
        // is at work for, so that is said here.
        ask(Change::Recycle(vec![room.at("here/a.txt")]));
        assert!(until(8000, |m| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            let waits = |j: &Job| matches!(j.state, State::WaitsForWindows(_));
            jobs.len() == 2 && jobs.iter().all(waits)
        }));
        manager(|m| {
            let board = &mut m.moving.as_mut().unwrap().jobs.board;
            let (first, second) = (board.jobs[0].number, board.jobs[1].number);
            let waits = fileops::talk::Hear::Waits(Some(first));
            board.hear(second, waits, now());
        });
        let named = |m: &mut Manager| {
            let other = "Moving “a very long … at all.txt” to the Recycle Bin";
            far(m).is_some_and(|f| f.ends_with(other))
        };
        assert!(until(3000, named), "{:?}", manager(far));
        press_named("Show that job");
        assert!(until(3000, |m| line_of(m).is_some_and(|l| l.contains(long))));
        press_named("Cancel");
        assert!(until(8000, |m| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            let is_it = |j: &Job| said_as::doing(j).contains(long);
            !jobs.iter().any(|j| !j.is_over() && is_it(j))
        }));
        assert!(room.in_bin().is_empty() && room.at("here").join(long).exists());
        room.rules.turn.store(false, SeqCst);
        assert!(until(8000, no_jobs));
        assert_eq!(room.in_bin(), [room.at("here/a.txt")]);
        leave();
        room.end()
    })
}

/// What a damaged record still named is listed, leads to its folder, and goes
/// when it was read.
#[test]
fn files_of_a_damaged_record_are_told() {
    on_stage(|| {
        let room = Room::new("lost");
        room.file("there/a.txt", "a");
        room.folder("here");
        open_in(&room, "here");
        let lost = vec![room.at("there/a.txt"), room.home().join("journal")];
        manager(|m| {
            m.hear_job(Said::Lost(lost));
            m.line_up(true)
        });
        press_named("Show");
        assert!(until(3000, asked));
        let rows = manager(|m| m.windows[0].files.ledger().unwrap().say.rows.clone()).unwrap();
        assert_eq!(rows[0].more, said_as::LOST);
        assert_eq!(rows[1].more, said_as::LOST_RECORD);
        press_named("Show in its folder");
        assert!(until(5000, |m| chosen(m) == ["a.txt"]));
        assert!(manager(says("Close")).unwrap(), "it was not put away yet");
        press_named("Close");
        assert!(manager(line_of).unwrap().is_none());
        leave();
        room.end()
    })
}

/// Nobody knows any more which drives must not be changed. They are asked for
/// again, and the line stays until the worker has them.
#[test]
fn the_drives_are_asked_for_again() {
    use platform_win::listing::{Drive, DriveKind};
    on_stage(|| {
        let room = Room::new("drives");
        room.folder("here");
        open_in(&room, "here");
        let top: PathBuf = room.home().ancestors().last().unwrap().into();
        manager(|m| {
            m.shared.borrow_mut().drives = ["One", "Two"]
                .map(|label| Drive {
                    root: top.clone(),
                    letter: 'C',
                    label: label.into(),
                    kind: DriveKind::Fixed,
                    room: None,
                    comes_out: false,
                })
                .into();
            m.hear_job(Said::Drives { known: false });
            m.line_up(true)
        });
        assert_eq!(manager(line_of).unwrap().unwrap(), said_as::DRIVES);
        press_named("Choose drives");
        assert!(until(3000, asked));
        // Put away without an answer, it is asked again later.
        key(Key::Escape, PLAIN);
        assert!(until(3000, |m| !asked(m)));
        assert!(manager(line_of).unwrap().is_some());
        press_named("Choose drives");
        assert!(until(3000, asked));
        let names: Vec<String> = manager(|m| {
            let l = m.windows[0].files.ledger().unwrap();
            l.say.rows.iter().map(|r| r.name.clone()).collect()
        })
        .unwrap();
        assert_eq!(names, ["One (C:)", "Two (C:)"]);
        key(Key::Letter('2'), PLAIN);
        key(Key::Letter('1'), PLAIN);
        key(Key::Enter, PLAIN);
        assert!(until(8000, |m| line_of(m).is_none()));
        leave();
        room.end()
    })
}
