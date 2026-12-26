//! Changes from a window, by the real worker in a room of the test.
use super::{super::stage::*, *};
use crate::files::jobs::room::Room;
use ::files::{Button, Key, Mods};
use std::sync::atomic::Ordering::SeqCst;

mod along;
pub mod apart;
mod below;
mod bin;
mod clip;
mod drag;
mod drops;
mod truth;
mod unpacked;
mod words;

const PLAIN: Mods = Mods {
    ctrl: false,
    shift: false,
    alt: false,
};
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
/// A window on a folder of a room, whose changes the worker of the room
/// makes.
fn open_in(room: &Arc<Room>, folder: &str) -> HWND {
    let hwnd = open(&room.at(folder), Preferences::default());
    join(room);
    assert!(until(5000, is_there));
    hwnd
}
fn join(room: &Arc<Room>) {
    manager(|m| {
        let (post, joins) = (m.post.clone(), m.post.clone());
        let jobs = Jobs::new(&room.home(), room.start(), move || post.send(News::Jobs));
        let ear = Ear::new(move || joins.send(News::Worker)).unwrap();
        let mut moving = Moving::new(jobs, Some(ear), m.post.clone());
        // All rooms lie in the real one.
        moving.drags.temp = Some(room.folder("temp"));
        m.moving = Some(moving)
    });
}
/// Do something in the first window as if a person did.
fn act<T>(f: impl FnOnce(&mut Files) -> T) -> T {
    manager(|m| {
        let can = m.can();
        let w = &mut m.windows[0];
        let hwnd = w.hwnd;
        (w.files.now, w.files.can) = (now(), can);
        w.files.lay();
        let done = f(&mut w.files);
        w.dirty = true;
        m.serve(hwnd);
        done
    })
    .unwrap()
}
fn key(key: Key, m: Mods) {
    act(|f| f.key(key, m, false))
}
/// The names in the folder that is shown, and those that are chosen.
fn shown(m: &mut Manager) -> (Vec<String>, Vec<String>) {
    let Some(f) = m.windows[0].files.pane().folder.as_ref() else {
        return Default::default();
    };
    let name = |i: &&u32| f.list.shown(**i as usize).into_owned();
    let chosen = f.rows.iter().filter(|i| f.chosen.has(**i));
    (
        f.rows.iter().map(|i| name(&i)).collect(),
        chosen.map(|i| name(&i)).collect(),
    )
}
fn chosen(m: &mut Manager) -> Vec<String> {
    shown(m).1
}
fn choose(names: &[&str]) {
    act(|f| {
        let folder = f.pane_mut().folder.as_mut().unwrap();
        let rows = folder.rows.clone();
        folder.chosen.clear();
        for i in rows.iter() {
            if names.contains(&&*folder.list.shown(*i as usize)) {
                let list = folder.list.clone();
                folder.chosen.set(&list, *i, true);
                folder.cursor = Some(*i)
            }
        }
    })
}
fn ask(what: Change) {
    manager(|m| {
        let hwnd = m.windows[0].hwnd;
        m.change(hwnd, what)
    });
}
/// What a paste of these files into a folder will come to.
fn bring(ask: Ask) {
    manager(|m| {
        let by = m.by(m.windows[0].hwnd);
        m.begin(by, ask, Mine::default())
    });
}
fn line_of(m: &mut Manager) -> Option<String> {
    m.windows[0].files.doing().map(|d| d.what.clone())
}
/// What stands before that, while the other job goes on.
fn also(m: &mut Manager) -> Option<String> {
    m.windows[0].files.also().map(|d| d.what.clone())
}
/// A button of the sheet or of a line.
fn is_ours(spot: Spot) -> bool {
    matches!(spot, Spot::Ledger(_) | Spot::Doing(_) | Spot::Also(_))
}
/// For a test that waited in vain.
fn how_it_is(m: &mut Manager) -> String {
    let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
    let jobs: Vec<_> = jobs.iter().map(|j| format!("{:?}", j.state)).collect();
    let sheet = m.windows[0].files.ledger().map(|l| l.say.title.clone());
    let (line, shown) = (line_of(m), shown(m));
    format!("{jobs:#?}\nline {line:?}, sheet {sheet:?}, {shown:?}")
}
fn no_jobs(m: &mut Manager) -> bool {
    let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
    jobs.iter().all(Job::is_over)
}
/// Press the button of a sheet or the line that says this.
fn press_named(name: &str) {
    act(|f| {
        let all: Vec<_> = f.layout.controls.iter().map(|c| c.name.clone()).collect();
        let is = |c: &&::files::Control| c.name == name && is_ours(c.spot);
        let Some(at) = f.layout.controls.iter().find(is).map(|c| c.at) else {
            panic!("no “{name}” among {all:?}")
        };
        let at = (at.x + at.w / 2., at.mid());
        f.down(Button::Left, at, 1, PLAIN);
        f.up(Button::Left, at, PLAIN)
    })
}
fn says(name: &str) -> impl Fn(&mut Manager) -> bool + '_ {
    move |m| {
        m.windows[0]
            .files
            .layout
            .controls
            .iter()
            // The window has a button to close it too.
            .any(|c| c.name == name && is_ours(c.spot))
    }
}
fn asked(m: &mut Manager) -> bool {
    m.windows[0].files.ledger().is_some()
}

#[test]
fn a_delete_leaves_the_next_file_chosen_and_undo_brings_it_back() {
    on_stage(|| {
        let room = Room::new("bin");
        for name in ["a", "b", "c", "d"] {
            room.file(&format!("here/{name}.txt"), name);
        }
        open_in(&room, "here");
        choose(&["b.txt"]);
        key(Key::Delete, PLAIN);
        assert!(until(8000, |m| {
            shown(m)
                == (
                    ["a.txt", "c.txt", "d.txt"].map(Into::into).into(),
                    vec!["c.txt".into()],
                )
        }));
        assert_eq!(room.in_bin(), [room.at("here/b.txt")]);
        assert!(until(3000, says("Undo")));
        assert_eq!(
            manager(line_of).unwrap().unwrap(),
            "“b.txt” moved to the Recycle Bin"
        );
        key(Key::Letter('Z'), CTRL);
        assert!(until(8000, |m| chosen(m) == ["b.txt"]));
        assert_eq!(room.read("here/b.txt"), "b");
        assert!(until(3000, says("Redo")));
        key(Key::Letter('Y'), CTRL);
        assert!(until(8000, |m| shown(m).0.len() == 3 && chosen(m) == ["c.txt"]));
        leave();
        room.end()
    })
}

#[test]
fn delete_for_good_was_asked_already_and_asks_no_more() {
    on_stage(|| {
        let room = Room::new("forever");
        room.file("here/a.txt", "a");
        room.file("here/b.txt", "b");
        open_in(&room, "here");
        ask(Change::Delete(vec![room.at("here/a.txt")]));
        assert!(until(8000, |m| {
            assert!(!asked(m));
            shown(m).0 == ["b.txt"]
        }));
        assert_eq!(room.in_bin(), [] as [PathBuf; 0]);
        leave();
        room.end()
    })
}

#[test]
fn a_new_folder_is_there_with_its_name_to_be_written() {
    on_stage(|| {
        let room = Room::new("folder");
        room.file("here/x.txt", "x");
        open_in(&room, "here");
        make_folder();
        assert!(until(8000, |m| m.windows[0].files.is_naming()));
        assert_eq!(manager(chosen).unwrap(), ["New folder"]);
        act(|f| {
            f.write("Letters");
            f.key(Key::Enter, PLAIN, false)
        });
        assert!(until(8000, |m| shown(m).0.contains(&"Letters".into())));
        assert_eq!(room.names("here"), ["Letters", "x.txt"]);
        leave();
        room.end()
    })
}
fn make_folder() {
    let shift = Mods {
        shift: true,
        ..CTRL
    };
    key(Key::Letter('N'), shift)
}
/// The worker gives a number, and says which name came of it.
#[test]
fn what_got_a_number_is_chosen_by_its_new_name() {
    on_stage(|| {
        let room = Room::new("number");
        let from = vec![room.file("here/a.txt", "new")];
        room.folder("here/New folder");
        open_in(&room, "here");
        make_folder();
        assert!(until(8000, |m| m.windows[0].files.is_naming()));
        assert_eq!(manager(chosen).unwrap(), ["New folder (2)"]);
        key(Key::Escape, PLAIN);
        bring(Ask::Copy(from, room.at("here"), true));
        let there = until(8000, |m| chosen(m) == ["a (2).txt"]);
        assert!(there, "{}", manager(how_it_is).unwrap());
        leave();
        room.end()
    })
}

/// The name was free when it was written, and is taken when the worker comes
/// to it.
#[test]
fn a_name_that_was_taken_meanwhile_is_said_in_its_box() {
    on_stage(|| {
        let room = Room::new("names");
        room.file("here/a.txt", "a");
        room.file("here/b.txt", "b");
        open_in(&room, "here");
        // Two files change names with each other: no number is needed.
        ask(Change::Rename(
            71,
            vec![
                (room.at("here/a.txt"), "b.txt".into()),
                (room.at("here/b.txt"), "a.txt".into()),
            ],
        ));
        assert!(until(8000, no_jobs));
        assert_eq!(
            (room.read("here/a.txt"), room.read("here/b.txt")),
            ("b".into(), "a".into())
        );
        choose(&["a.txt"]);
        key(Key::F(2), PLAIN);
        act(|f| f.write("c"));
        // Somebody was faster, and nobody has read the folder since.
        manager(|m| m.watched.clear());
        room.file("here/c.txt", "c");
        key(Key::Enter, PLAIN);
        let said = |m: &mut Manager| {
            let naming = m.windows[0].files.naming();
            naming.and_then(|n| n.note.clone()).is_some()
        };
        assert!(until(8000, said));
        assert_eq!(room.names("here"), ["a.txt", "b.txt", "c.txt"]);
        assert!(!manager(asked).unwrap(), "the box says it, and no sheet");
        leave();
        room.end()
    })
}

#[test]
fn clashes_are_all_asked_before_anything_changes() {
    on_stage(|| {
        let room = Room::new("clash");
        let from: Vec<PathBuf> = ["a", "b", "c", "d"]
            .map(|n| room.file(&format!("from/{n}.txt"), "new"))
            .into();
        for name in ["a", "B", "c"] {
            room.file(&format!("to/{name}.txt"), "old, and longer");
        }
        open_in(&room, "to");
        bring(Ask::Copy(from, room.at("to"), false));
        assert!(until(8000, asked));
        assert_eq!(
            room.names("to"),
            ["B.txt", "a.txt", "c.txt"],
            "nothing is changed yet"
        );
        manager(|m| {
            let l = m.windows[0].files.ledger().unwrap();
            assert_eq!(
                (l.say.rows.len(), l.undecided(), l.say.begun),
                (3, 3, false)
            );
            // The file that would go is called by its true name.
            assert!(
                l.say.rows[1].more.contains("“B.txt”"),
                "{}",
                l.say.rows[1].more
            );
            assert_eq!(l.say.list.size(1), 15)
        });
        // The first is kept beside, the second replaced, and the third stays.
        for c in ['1', '2', '3'] {
            key(Key::Letter(c), PLAIN)
        }
        key(Key::Enter, PLAIN);
        // The one with a number is in `what_got_a_number_is_chosen_…`.
        let there = until(8000, |m| {
            let chosen = chosen(m);
            ["b.txt", "d.txt"]
                .iter()
                .all(|n| chosen.iter().any(|c| c == n))
        });
        assert!(there, "{}", manager(how_it_is).unwrap());
        let read = |n: &str| room.read(&format!("to/{n}.txt"));
        assert_eq!(
            ["a", "a (2)", "b", "c", "d"].map(read),
            ["old, and longer", "new", "new", "old, and longer", "new"]
        );
        assert_eq!(
            room.in_bin(),
            [room.at("to/B.txt")],
            "what was replaced is not lost"
        );
        leave();
        room.end()
    })
}

#[test]
fn escape_ends_a_job_that_has_not_begun() {
    on_stage(|| {
        let room = Room::new("escape");
        let from = vec![room.file("from/a.txt", "new")];
        room.file("to/a.txt", "old");
        open_in(&room, "to");
        bring(Ask::Move(from, room.at("to")));
        assert!(until(8000, asked));
        // One file has one question, and Enter destroys nothing.
        let on = manager(|m| m.windows[0].files.ledger().unwrap().foot()[0].1.clone());
        assert_eq!(on.unwrap(), "Keep both");
        key(Key::Escape, PLAIN);
        assert!(until(8000, |m| !asked(m) && no_jobs(m)));
        assert_eq!(
            (room.read("to/a.txt"), room.read("from/a.txt")),
            ("old".into(), "new".into())
        );
        leave();
        room.end()
    })
}

/// Nobody has answered, and the window is closed. The question comes back in
/// the next one, and what was asked for is done then.
#[test]
fn a_question_nobody_answered_comes_back_with_the_next_window() {
    on_stage(|| {
        let room = Room::new("next");
        let from = vec![room.file("from/a.txt", "new")];
        room.file("to/a.txt", "old");
        open_in(&room, "to");
        bring(Ask::Copy(from, room.at("to"), false));
        assert!(until(8000, asked));
        manager(|m| m.close(0));
        assert!(!manager(|m| m.moving.as_ref().unwrap().may_go()).unwrap());
        settle(200);
        manager(|m| m.ask(super::super::Ask::Folder(room.at("from"))).unwrap());
        assert!(until(8000, asked));
        press_named("Replace");
        assert!(until(8000, no_jobs));
        assert_eq!(room.read("to/a.txt"), "new");
        assert!(manager(|m| m.moving.as_ref().unwrap().may_go()).unwrap());
        leave();
        room.end()
    })
}

#[test]
fn a_job_that_takes_time_says_how_far_it_is_and_can_be_ended() {
    on_stage(|| {
        let room = Room::new("line");
        let large = "x".repeat((1 << 20) + 1);
        let from = (0..12).map(|i| room.file(&format!("from/{i:02}.bin"), &large));
        let from: Vec<_> = from.collect();
        room.folder("to");
        open_in(&room, "to");
        room.rules.slow.store(120, SeqCst);
        bring(Ask::Copy(from, room.at("to"), false));
        let runs = |m: &mut Manager| {
            let d = m.windows[0].files.doing();
            d.is_some_and(|d| d.share.is_some_and(|s| s > 0.1) && d.far.contains('%'))
        };
        assert!(until(8000, runs));
        assert_eq!(manager(line_of).unwrap().unwrap(), "Copying 12 items to to");
        assert!(manager(asked) == Some(false));
        press_named("Cancel");
        assert!(until(8000, no_jobs));
        assert!(until(3000, says("Undo")), "what was done can be taken back");
        let done = room.names("to").len();
        assert!((1..12).contains(&done), "{done}");
        // It goes by itself.
        manager(|m| {
            let moving = m.moving.as_mut().unwrap();
            moving
                .mine
                .values_mut()
                .for_each(|m| m.over = Some(now() - 9.9))
        });
        assert!(until(3000, |m| m.windows[0].files.doing().is_none()));
        leave();
        room.end()
    })
}

/// The window goes in the middle of a job. What had begun is done all the
/// same.
#[test]
fn a_window_that_closes_leaves_its_job_to_the_worker() {
    on_stage(|| {
        let room = Room::new("closed");
        let large = "x".repeat((1 << 20) + 1);
        let from = (0..8).map(|i| room.file(&format!("from/{i}.bin"), &large));
        let from: Vec<_> = from.collect();
        room.folder("to");
        open_in(&room, "to");
        room.rules.slow.store(60, SeqCst);
        bring(Ask::Move(from, room.at("to")));
        assert!(until(8000, |m| m.moving.as_ref().unwrap().jobs.board.jobs
            [0]
        .begun));
        manager(|m| m.close(0));
        leave();
        room.is_quiet();
        assert_eq!((room.names("to").len(), room.names("from").len()), (8, 0));
        room.end()
    })
}

/// Somebody has a file open. The line says who and leads there, and the same
/// file alone is tried once more.
#[test]
fn what_failed_is_named_with_its_reason_and_the_next_step() {
    use fileops::sys::Holder;
    use std::os::windows::fs::OpenOptionsExt;
    on_stage(|| {
        let room = Room::new("held");
        let from: Vec<_> = ["a", "b", "c"]
            .map(|n| room.file(&format!("from/{n}.txt"), n))
            .into();
        room.folder("to");
        open_in(&room, "from");
        let alone = |name: &str| {
            let mut how = std::fs::OpenOptions::new();
            how.read(true).share_mode(0).open(room.at(name)).unwrap()
        };
        // This process has a window here, and stands for the program.
        *room.rules.held.lock().unwrap() = vec![Holder {
            process: std::process::id(),
            name: "Ledger".into(),
        }];
        let held = alone("from/b.txt");
        bring(Ask::Move(from.clone(), room.at("to")));
        assert!(until(20000, says("Go to Ledger")));
        let line = manager(line_of).unwrap().unwrap();
        assert!(
            line.contains("“b.txt”") && line.contains("Ledger"),
            "{line}"
        );
        assert_eq!(room.names("to"), ["a.txt", "c.txt"]);
        press_named("Go to Ledger");
        let to = manager(|m| m.went_to)
            .unwrap()
            .expect("a window of the program");
        let mut process = 0;
        // Other tests of this process have theirs on the same desktop.
        unsafe { GetWindowThreadProcessId(to, Some(&mut process)) };
        assert_eq!(process, std::process::id());
        drop(held);
        press_named("Try again");
        assert!(until(8000, |m| no_jobs(m) && shown(m).0.is_empty()));
        assert_eq!(room.names("to"), ["a.txt", "b.txt", "c.txt"]);
        // Two of them are told on a sheet, each with its reason.
        let two = [alone("to/a.txt"), alone("to/c.txt")];
        room.rules.held.lock().unwrap().clear();
        let from = ["a", "b", "c"].map(|n| room.at(&format!("to/{n}.txt")));
        bring(Ask::Move(from.into(), room.at("from")));
        assert!(until(20000, says("Show")));
        press_named("Show");
        assert!(until(3000, asked));
        let rows = manager(|m| {
            let l = m.windows[0].files.ledger().unwrap();
            let rows = l.say.rows.iter();
            rows.map(|r| (r.name.clone(), r.more.clone()))
                .collect::<Vec<_>>()
        });
        let why = "Another program is using it. Close it there and try again";
        let row = |n: &str| (n.to_owned(), why.to_owned());
        assert_eq!(rows.unwrap(), [row("a.txt"), row("c.txt")]);
        drop(two);
        press_named("Try all again");
        assert!(until(8000, |m| no_jobs(m) && shown(m).0.len() == 3));
        assert!(!manager(asked).unwrap());
        leave();
        room.end()
    })
}

/// Whoever has gone on to something else is not pulled away from it.
#[test]
fn nothing_is_chosen_for_somebody_who_goes_on() {
    on_stage(|| {
        let room = Room::new("goes-on");
        let from = vec![room.file("from/z.txt", "z")];
        room.file("to/a.txt", "a");
        room.file("to/b.txt", "b");
        open_in(&room, "to");
        room.rules.slow.store(300, SeqCst);
        bring(Ask::Copy(from, room.at("to"), false));
        settle(50);
        key(Key::Down, PLAIN);
        let on = manager(chosen).unwrap();
        assert!(until(8000, |m| shown(m).0.len() == 3));
        settle(300);
        assert_eq!(manager(chosen).unwrap(), on);
        leave();
        room.end()
    })
}

#[test]
fn what_is_tried_again_goes_where_it_was_going() {
    let ask = Ask::Copy(
        vec![r"C:\from\Trip".into(), r"C:\from\a.txt".into()],
        r"C:\to".into(),
        false,
    );
    let left = [
        r"c:\from\trip\sea\1.jpg".into(),
        r"C:\from\Trip\sea\2.jpg".into(),
        PathBuf::from(r"C:\from\a.txt"),
    ];
    let copy = |from: &[&str], to: &str| {
        let from = from.iter().map(|f| f.into()).collect();
        Ask::Copy(from, to.into(), false)
    };
    let all = once_more(&ask, &left);
    assert_eq!(
        all[1..],
        [
            copy(&[r"C:\from\Trip\sea\2.jpg"], r"C:\to\Trip\sea"),
            copy(&[r"C:\from\a.txt"], r"C:\to")
        ]
    );
    assert_eq!(
        all[0],
        copy(&[r"c:\from\trip\sea\1.jpg"], r"C:\to\trip\sea")
    )
}
