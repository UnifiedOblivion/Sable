//! The clipboard with another program, both ways. Each of these is a process
//! of its own with a clipboard of its own, see [`apart`].
use super::{
    apart::{apart, Other},
    *,
};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    time::{Duration, Instant},
};

/// A window that hears of the clipboard, as one of the program does.
fn open_here(room: &Arc<Room>, folder: &str) -> HWND {
    let hwnd = open_in(room, folder);
    manager(|m| m.moving.as_mut().unwrap().clip.listen(true));
    hwnd
}
fn close(room: &Room) {
    manager(|m| m.moving.as_mut().unwrap().clip.leave());
    leave();
    room.end()
}
fn seq() -> u32 {
    platform_win::clipboard::sequence()
}
/// Press a key that puts something there, and wait until it is.
fn gives(letter: char) {
    let was = seq();
    key(Key::Letter(letter), CTRL);
    let there = until(5000, |_| seq() != was && platform_win::exchange::holds());
    let note = manager(|m| m.windows[0].files.note.clone());
    assert!(
        there,
        "{was} is {} now, and the window says {note:?}",
        seq()
    )
}
fn cut(m: &mut Manager) -> Vec<String> {
    let shared = m.shared.borrow();
    let names = shared.cut.values().flatten();
    let mut names: Vec<_> = names.map(|n| n.to_string_lossy().into_owned()).collect();
    names.sort();
    names
}
/// How many rows of the folder that is shown stand there faded.
fn faded(m: &mut Manager) -> usize {
    let f = m.windows[0].files.pane().folder.as_ref().unwrap();
    f.rows.iter().filter(|i| f.cut.has(**i)).count()
}
fn how(m: &mut Manager) -> String {
    how_it_is(m)
}
/// Wait, and say how it stands if that was in vain.
fn comes(is: impl FnMut(&mut Manager) -> bool) {
    let there = until(12_000, is);
    assert!(there, "{}", manager(how).unwrap())
}

#[test]
fn another_program_pastes_what_was_copied_here() {
    apart(|| {
        let room = Room::new("copied");
        room.file("here/a.txt", "a");
        room.file("here/b.txt", "b");
        let mut other = Other::new("pastes", &[room.folder("there")]);
        open_here(&room, "here");
        choose(&["a.txt", "b.txt"]);
        gives('C');
        other.tell("copy");
        // The window lives on while another program reads from it.
        settle(300);
        assert_eq!(other.hears("pasted"), "2 Some(5)");
        assert_eq!(room.names("there"), ["a.txt", "b.txt"]);
        assert_eq!(room.names("here"), ["a.txt", "b.txt"]);
        assert_eq!(manager(faded), Some(0));
        close(&room)
    })
}

/// What Explorer does: it moves the files, and says that nothing is left.
#[test]
fn what_was_cut_here_and_moved_by_another_program_is_gone_and_not_faded() {
    apart(|| {
        let room = Room::new("cut");
        room.file("here/a.txt", "a");
        room.file("here/b.txt", "b");
        let mut other = Other::new("pastes", &[room.folder("there")]);
        open_here(&room, "here");
        choose(&["a.txt"]);
        gives('X');
        comes(|m| faded(m) == 1);
        assert_eq!(
            room.names("here"),
            ["a.txt", "b.txt"],
            "nothing is moved yet"
        );
        other.tell("move");
        comes(|m| shown(m).0 == ["b.txt"] && cut(m).is_empty());
        assert_eq!(other.hears("pasted"), "1 Some(2)");
        assert_eq!(room.names("there"), ["a.txt"]);
        assert!(
            until(3000, |_| !platform_win::exchange::holds()),
            "it is pasted once only"
        );
        assert!(room.in_bin().is_empty());
        close(&room)
    })
}

/// A program that copies and leaves the rest to us: into the bin with them,
/// for it may be wrong.
#[test]
fn what_another_program_leaves_us_to_remove_goes_to_the_bin() {
    apart(|| {
        let room = Room::new("left");
        room.file("here/a.txt", "a");
        room.file("here/b.txt", "b");
        let mut other = Other::new("pastes", &[room.folder("there")]);
        open_here(&room, "here");
        choose(&["a.txt"]);
        gives('X');
        other.tell("leave");
        comes(|m| shown(m).0 == ["b.txt"]);
        assert_eq!(room.names("there"), ["a.txt"]);
        assert_eq!(room.in_bin(), [room.at("here/a.txt")]);
        close(&room)
    })
}
/// Between the cut and the paste somebody has saved another file at that name.
/// That one was never cut.
#[test]
fn a_file_that_was_not_cut_stays_whatever_name_it_has() {
    apart(|| {
        let room = Room::new("notcut");
        let file = room.file("here/a.txt", "first draft");
        let mut other = Other::new("pastes", &[room.folder("there")]);
        open_here(&room, "here");
        choose(&["a.txt"]);
        gives('X');
        std::fs::rename(&file, room.at("first.txt")).unwrap();
        std::fs::write(&file, "second draft").unwrap();
        other.tell("leave");
        other.hears("pasted");
        settle(600);
        comes(no_jobs);
        let (here, binned) = (room.names("here"), room.in_bin());
        close(&room);
        assert_eq!(here, ["a.txt"]);
        assert!(binned.is_empty());
    })
}
/// The same words from a program that was only given a copy.
#[test]
fn what_was_copied_is_never_removed_whatever_another_program_says() {
    apart(|| {
        let room = Room::new("never");
        room.file("here/a.txt", "a");
        let mut other = Other::new("pastes", &[room.folder("there")]);
        open_here(&room, "here");
        choose(&["a.txt"]);
        gives('C');
        other.tell("leave");
        settle(1200);
        other.hears("pasted");
        assert_eq!(room.names("here"), ["a.txt"]);
        assert!(room.in_bin().is_empty());
        close(&room)
    })
}

#[test]
fn files_another_program_copied_come_in_and_are_chosen() {
    apart(|| {
        let room = Room::new("theirs");
        let files = [
            room.file("there/a.txt", "new"),
            room.file("there/b.txt", "b"),
        ];
        room.file("here/x.txt", "x");
        let _other = Other::new("copies", &files);
        open_here(&room, "here");
        assert_eq!(manager(faded), Some(0));
        key(Key::Letter('V'), CTRL);
        comes(|m| chosen(m) == ["a.txt", "b.txt"]);
        assert_eq!(room.names("there"), ["a.txt", "b.txt"]);
        assert!(platform_win::exchange::holds(), "it can be pasted again");
        // In the folder it lies in it gets a number.
        manager(|m| {
            let hwnd = m.windows[0].hwnd;
            m.change(hwnd, Change::Paste(room.at("there")))
        });
        // Until then one of them has a name the engine works with.
        comes(|_| room.names("there") == ["a (2).txt", "a.txt", "b (2).txt", "b.txt"]);
        close(&room)
    })
}
#[test]
fn files_another_program_cut_are_moved_once_and_it_hears_that_nothing_is_left() {
    apart(|| {
        let room = Room::new("theircut");
        let files = [room.file("there/a.txt", "a"), room.file("there/b.txt", "b")];
        room.folder("here");
        let other = Other::new("cuts", &files);
        open_here(&room, "there");
        comes(|m| faded(m) == 2);
        manager(|m| {
            let hwnd = m.windows[0].hwnd;
            m.change(hwnd, Change::Paste(room.at("here")))
        });
        comes(|m| shown(m).0.is_empty() && cut(m).is_empty());
        assert_eq!(room.names("here"), ["a.txt", "b.txt"]);
        assert_eq!(other.hears("Logical Performed DropEffect"), "2");
        // With anything else it would remove them.
        assert_eq!(other.hears("Performed DropEffect"), "0");
        assert_eq!(other.hears("Paste Succeeded"), "0");
        assert!(until(3000, |_| !platform_win::exchange::holds()));
        close(&room)
    })
}

/// Cut, and then something in the way: the files stay cut until it is
/// settled, and one that is left out is not lost.
#[test]
fn cut_files_stay_faded_until_the_question_is_answered() {
    apart(|| {
        let room = Room::new("faded");
        room.file("here/a.txt", "new");
        room.file("to/a.txt", "old, and longer");
        open_here(&room, "here");
        choose(&["a.txt"]);
        gives('X');
        comes(|m| faded(m) == 1);
        manager(|m| {
            let hwnd = m.windows[0].hwnd;
            m.change(hwnd, Change::Paste(room.at("to")))
        });
        comes(asked);
        settle(200);
        assert_eq!(manager(faded), Some(1));
        // Everything is left where it is.
        key(Key::Escape, PLAIN);
        comes(|m| no_jobs(m) && !asked(m));
        settle(200);
        assert_eq!(room.read("here/a.txt"), "new");
        assert_eq!(room.read("to/a.txt"), "old, and longer");
        assert_eq!(
            manager(faded),
            Some(1),
            "it was not moved, so it is still cut"
        );
        assert!(platform_win::exchange::holds());
        close(&room)
    })
}

fn mark(path: PathBuf) -> Option<String> {
    let mut mark = path.into_os_string();
    mark.push(":Zone.Identifier");
    std::fs::read_to_string(mark).ok()
}
#[test]
fn files_that_are_only_promised_come_whole_with_their_mark() {
    apart(|| {
        let room = Room::new("promised");
        room.file("here/letter.txt", "an older one");
        let all = [
            r"letter.txt>Dear all".into(),
            r"Trip/>".into(),
            r"Trip\sea.txt>waves".into(),
            r"letter.txt>Another with one subject".into(),
        ];
        let _other = Other::new("promises", &all);
        open_here(&room, "here");
        key(Key::Letter('V'), CTRL);
        comes(asked);
        assert_eq!(room.names("here"), ["letter.txt"], "nothing is changed yet");
        key(Key::Letter('1'), PLAIN);
        key(Key::Enter, PLAIN);
        comes(|m| no_jobs(m) && shown(m).0.len() == 4);
        assert_eq!(
            room.names("here"),
            ["Trip", "letter (2).txt", "letter (3).txt", "letter.txt"]
        );
        assert_eq!(room.read("here/letter.txt"), "an older one");
        assert_eq!(room.read("here/Trip/sea.txt"), "waves");
        for name in ["here/Trip/sea.txt", "here/letter (2).txt"] {
            assert!(mark(room.at(name)).unwrap().contains("ZoneId=3"), "{name}")
        }
        // Undo takes them away again, and nothing of the user's goes.
        comes(says("Undo"));
        key(Key::Letter('Z'), CTRL);
        comes(|m| shown(m).0 == ["letter.txt"]);
        close(&room)
    })
}
#[test]
fn a_program_that_stops_in_the_middle_leaves_nothing_and_is_told_of() {
    apart(|| {
        let room = Room::new("breaks");
        room.file("here/x.txt", "x");
        let all = [
            "whole.txt>all of it".into(),
            "half.txt>only the first…".into(),
        ];
        let _other = Other::new("promises", &all);
        open_here(&room, "here");
        key(Key::Letter('V'), CTRL);
        comes(says("Close"));
        let line = manager(line_of).unwrap().unwrap();
        assert!(line.contains("stopped partway through"), "{line}");
        assert_eq!(room.names("here"), ["x.txt"]);
        assert!(room.names("home-arriving").is_empty());
        press_named("Close");
        assert!(until(3000, |m| line_of(m).is_none()));
        close(&room)
    })
}
#[test]
fn a_promised_name_that_leads_somewhere_else_is_refused_with_all_of_them() {
    apart(|| {
        let room = Room::new("hostile");
        room.file("here/x.txt", "x");
        // The parent is the shared Windows temp directory. An existing
        // file there belongs to somebody else and says nothing about this paste.
        let name = format!(
            "bad-{:08x}.txt",
            windows::core::GUID::new().unwrap().to_u128() as u32
        );
        let outside = format!(r"..\..\..\{name}");
        let all = ["good.txt>good".into(), format!("{outside}>bad").into()];
        let _other = Other::new("promises", &all);
        open_here(&room, "here");
        key(Key::Letter('V'), CTRL);
        comes(says("Close"));
        let line = manager(line_of).unwrap().unwrap();
        assert!(line.contains(&outside), "{line}");
        assert_eq!(room.names("here"), ["x.txt"]);
        assert!(!room.at(&name).exists() && !room.at(&format!("../{name}")).exists());
        assert!(room.names("home-arriving").is_empty());
        close(&room)
    })
}

#[test]
fn a_text_becomes_a_file_whose_name_is_to_be_written() {
    becomes("text", "Text.txt")
}
#[test]
fn a_picture_becomes_a_file_whose_name_is_to_be_written() {
    becomes("picture", "Picture.bmp")
}
fn becomes(what: &'static str, name: &'static str) {
    apart(move || {
        let room = Room::new(what);
        room.file("here/x.txt", "x");
        let _other = Other::new(what, &["Some words".into()]);
        open_here(&room, "here");
        key(Key::Letter('V'), CTRL);
        comes(|m| m.windows[0].files.is_naming());
        assert_eq!(manager(chosen).unwrap(), [name]);
        let bytes = std::fs::read(room.at("here").join(name)).unwrap();
        match what {
            "text" => assert!(String::from_utf8_lossy(&bytes).ends_with("Some words")),
            _ => assert!(bytes.starts_with(b"BM") && bytes.len() > 54),
        }
        key(Key::Escape, PLAIN);
        close(&room)
    })
}

/// It says that it has files, and does not answer when it is asked for them.
#[test]
fn a_program_that_hangs_holds_nobody_up() {
    apart(|| {
        let room = Room::new("hangs");
        room.file("here/a.txt", "a");
        room.file("here/b.txt", "b");
        let _other = Other::new("cuts", &[]);
        let begun = Instant::now();
        open_here(&room, "here");
        key(Key::Letter('V'), CTRL);
        comes(says("Cancel"));
        let line = manager(line_of).unwrap().unwrap();
        assert!(line.starts_with("Waiting for"), "{line}");
        // Everything else goes on.
        key(Key::Home, PLAIN);
        key(Key::Down, PLAIN);
        assert_eq!(manager(chosen).unwrap(), ["b.txt"]);
        press_named("Cancel");
        assert!(until(2000, |m| line_of(m).is_none()));
        assert!(begun.elapsed().as_secs() < 8, "{:?}", begun.elapsed());
        // The reader still hangs in the other program. Nobody waits for it.
        leave();
        room.end()
    })
}
#[test]
fn a_program_that_has_nothing_after_all_is_told_of() {
    apart(|| {
        let room = Room::new("forgets");
        room.file("here/a.txt", "a");
        let _other = Other::new("forgets", &[]);
        open_here(&room, "here");
        key(Key::Letter('V'), CTRL);
        comes(says("Close"));
        assert_eq!(room.names("here"), ["a.txt"]);
        close(&room)
    })
}
#[test]
fn a_clipboard_that_another_program_holds_is_said_and_nothing_is_lost() {
    apart(|| {
        let room = Room::new("holds");
        room.file("here/a.txt", "a");
        let mut other = Other::new("holds", &[]);
        open_here(&room, "here");
        choose(&["a.txt"]);
        key(Key::Letter('X'), CTRL);
        comes(|m| line_of(m).is_some() || m.windows[0].files.note.is_some());
        assert_eq!(
            manager(faded),
            Some(0),
            "it was not cut, and does not look so"
        );
        other.tell("let go");
        other.hears("let go");
        gives('X');
        comes(|m| faded(m) == 1);
        close(&room)
    })
}

/// Somebody looks at the clipboard in the middle of a paste, as our own
/// windows do whenever something was copied. The paste waits for that: what
/// was cut is still to be moved, and nobody is told that it stopped.
#[test]
fn a_paste_waits_for_whoever_reads_the_clipboard() {
    use platform_win::exchange::{Offer, MOVE};
    use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};
    apart(|| {
        let room = Room::new("between");
        let file = room.file("there/a.txt", "a");
        let _other = Other::new("cuts", std::slice::from_ref(&file));
        let offer = Offer::clipboard().unwrap();
        let reads = || {
            let (says, hears) = mpsc::channel();
            let reader = std::thread::spawn(move || unsafe {
                while OpenClipboard(None).is_err() {
                    std::thread::yield_now()
                }
                says.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                CloseClipboard().unwrap()
            });
            hears.recv().unwrap();
            reader
        };
        let reader = reads();
        assert_eq!(offer.preferred(), Some(MOVE));
        reader.join().unwrap();
        let reader = reads();
        assert_eq!(offer.files(), Some(vec![file]));
        reader.join().unwrap();
        drop(offer);
        room.end()
    })
}

/// A name that is no text, and one that is longer than Windows' old limit.
#[test]
fn names_that_are_no_text_and_long_ones_go_both_ways() {
    apart(|| {
        let room = Room::new("odd");
        room.folder("here");
        let odd = OsString::from_wide(&[0x61, 0xd83d, 0x62]);
        let long = OsString::from("x".repeat(240));
        for name in [&odd, &long] {
            let path = room.at("here").join(name);
            std::fs::write(fileops::names::verbatim(&path).unwrap(), "odd").unwrap()
        }
        room.folder("to");
        open_here(&room, "here");
        key(Key::Letter('A'), CTRL);
        gives('X');
        comes(|m| faded(m) == 2);
        manager(|m| {
            let hwnd = m.windows[0].hwnd;
            m.change(hwnd, Change::Paste(room.at("to")))
        });
        comes(|m| shown(m).0.is_empty());
        let all = std::fs::read_dir(room.at("to")).unwrap().flatten();
        let all: Vec<_> = all.map(|e| e.file_name()).collect();
        assert!(all.contains(&odd) && all.contains(&long), "{all:?}");
        close(&room)
    })
}

#[test]
fn what_was_copied_is_there_when_the_program_is_gone() {
    apart(|| {
        let room = Room::new("stays");
        room.file("here/a.txt", "a");
        let mut other = Other::new("pastes", &[room.folder("there")]);
        open_here(&room, "here");
        choose(&["a.txt"]);
        gives('C');
        manager(|m| m.moving.as_mut().unwrap().clip.leave());
        assert!(!platform_win::exchange::is_ours());
        // No message is taken any more, as if the process had ended.
        other.tell("copy");
        assert_eq!(other.hears("pasted"), "1 Some(5)");
        assert_eq!(room.names("there"), ["a.txt"]);
        leave();
        room.end()
    })
}

#[test]
fn fifty_thousand_files_are_cut_and_left_where_they_are_after_all() {
    a_large_folder(false)
}
#[test]
#[ignore = "A measurement, for a release build"]
fn fifty_thousand_files_are_cut_and_moved() {
    a_large_folder(true)
}
/// The longest the thread of the windows was not free, while something came to
/// be so.
fn longest(ms: u64, mut is: impl FnMut(&mut Manager) -> bool) -> std::time::Duration {
    let (mut last, mut most) = (Instant::now(), std::time::Duration::ZERO);
    let there = until(ms, |m| {
        most = most.max(last.elapsed());
        let is = is(m);
        last = Instant::now();
        is
    });
    assert!(there, "{}", manager(line_of).flatten().unwrap_or_default());
    most
}
fn a_large_folder(whole: bool) {
    const MANY: usize = 50_000;
    apart(move || {
        let room = Room::new("many");
        room.rules.stays.store(8000, SeqCst);
        room.folder("to");
        let here = room.folder("here");
        std::thread::scope(|s| {
            for part in 0..8 {
                let here = &here;
                s.spawn(move || {
                    for i in (part..MANY).step_by(8) {
                        std::fs::write(here.join(format!("{i:05}.txt")), "").unwrap()
                    }
                });
            }
        });
        open_here(&room, "here");
        assert!(until(20_000, |m| shown(m).0.len() == MANY));
        key(Key::Letter('A'), CTRL);
        let begun = Instant::now();
        key(Key::Letter('X'), CTRL);
        let press = begun.elapsed();
        let stood = longest(20_000, |m| faded(m) == MANY);
        println!("The key took {press:?}, all were faded after {:?}, and the window stood still for {stood:?}", begun.elapsed());
        manager(|m| {
            let hwnd = m.windows[0].hwnd;
            m.change(hwnd, Change::Paste(room.at("to")))
        });
        let begun = Instant::now();
        let count = |at: &str| std::fs::read_dir(room.at(at)).unwrap().count();
        if whole {
            let stood = longest(80_000, |m| no_jobs(m) && shown(m).0.is_empty());
            println!(
                "All were moved after {:?}, and the window stood still for {stood:?}",
                begun.elapsed()
            );
            assert_eq!((count("here"), count("to")), (0, MANY));
        } else {
            longest(20_000, says("Cancel"));
            press_named("Cancel");
            longest(40_000, no_jobs);
            assert_eq!((count("here"), count("to")), (MANY, 0));
            assert_eq!(manager(faded), Some(MANY), "they are still cut")
        }
        close(&room)
    })
}
