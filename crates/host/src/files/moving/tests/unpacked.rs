//! What comes from a program that names its files only once they are let go,
//! as an archive program does: until then it names a folder of its own.
use super::{
    super::drops::verb_now,
    apart::{apart, drags::UNPACKS},
    drag::{At, LEFT},
    drops::{begin, close, comes, end, soon, Hand},
    truth::note,
    *,
};
use ::files::{words, Cargo, May, Verb};
use platform_win::exchange::{COPY, MOVE, NONE};
use std::{
    cell::Cell,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

/// The folder of its own, and what it will name in it.
fn archive(room: &Room, names: &[&str]) -> Vec<PathBuf> {
    let own = room.folder("temp/7zE1");
    let files = names.iter().map(|n| own.join(n)).collect();
    [vec![own], files].concat()
}
/// How long something that was sent to a window of this thread lay there at
/// most, while this was done.
fn longest_wait(work: impl FnOnce()) -> Duration {
    thread_local!(static LONGEST: Cell<Duration> = const { Cell::new(Duration::ZERO) });
    static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    unsafe extern "system" fn hears(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_APP {
            let sent = Duration::from_millis(w.0 as u64);
            let waited = BEGAN.get().unwrap().elapsed().saturating_sub(sent);
            LONGEST.set(LONGEST.get().max(waited))
        }
        DefWindowProcW(h, m, w, l)
    }
    let began = *BEGAN.get_or_init(Instant::now);
    LONGEST.set(Duration::ZERO);
    let window = unsafe {
        let class = windows::core::w!("SableTestLongestWait");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(hears),
            lpszClassName: class,
            ..Default::default()
        });
        let (how, look) = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
        let parent = Some(HWND_MESSAGE);
        CreateWindowExW(how, class, None, look, 0, 0, 0, 0, parent, None, None, None).unwrap()
    };
    let (at, over) = (window.0 as isize, AtomicBool::new(false));
    std::thread::scope(|s| {
        s.spawn(|| {
            while !over.load(SeqCst) {
                let sent = WPARAM(began.elapsed().as_millis() as usize);
                unsafe {
                    let _ = PostMessageW(Some(HWND(at as _)), WM_APP, sent, LPARAM(0));
                }
                std::thread::sleep(Duration::from_millis(10))
            }
        });
        work();
        settle(100);
        over.store(true, SeqCst)
    });
    unsafe { DestroyWindow(window).unwrap() };
    LONGEST.get()
}

/// Its own folder is no file of anybody's.
#[test]
fn files_that_are_named_at_the_drop_are_those_that_come() {
    apart(|| {
        let names = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"];
        for (how, shown, told) in [
            ("unpacks copies", COPY, COPY),
            ("unpacks copies silent", COPY, COPY),
            ("unpacks", MOVE, NONE),
        ] {
            let (room, ..) = begin("named", &[]);
            let mut hand = Hand::new(how, &archive(&room, &names));
            assert_eq!(hand.over(At::Blank, LEFT), shown);
            hand.drops(At::Blank);
            assert_eq!(hand.done(), told, "{how}");
            comes(|m| no_jobs(m) && chosen(m) == names);
            assert_eq!(room.names("here"), [&names[..], &["x.txt"]].concat());
            for name in names {
                assert_eq!(room.read(&format!("here/{name}")), name)
            }
            let left = room.names("temp/7zE1").len();
            assert_eq!(left, if told == COPY { 5 } else { 0 });
            end(&room)
        }
    })
}

/// It names nothing in the end, or only its folder with nothing in it.
#[test]
fn nothing_that_came_is_never_called_copied() {
    apart(|| {
        for how in [
            "unpacks copies nothing",
            "unpacks copies empty",
            "unpacks nothing",
            "unpacks empty",
        ] {
            let (room, ..) = begin("nothing", &[]);
            let mut hand = Hand::new(how, &archive(&room, &["a.txt"]));
            hand.over(At::Blank, LEFT);
            hand.drops(At::Blank);
            assert_eq!(hand.done(), NONE, "{how}");
            comes(|m| no_jobs(m) && says("Close")(m));
            let line = manager(line_of).unwrap().unwrap();
            assert!(line.contains("nothing was copied"), "{how}: {line}");
            settle(200);
            assert_eq!(room.names("here"), ["x.txt"], "{how}");
            assert!(room.at("temp/7zE1").exists());
            end(&room)
        }
        // An empty folder that lies in an archive is one of its files.
        let (room, ..) = begin("nothing", &[]);
        let files = archive(&room, &["Empty"]);
        std::fs::create_dir(&files[1]).unwrap();
        let mut hand = Hand::new("unpacks", &files);
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        comes(|m| no_jobs(m) && chosen(m) == ["Empty"]);
        end(&room)
    })
}

/// What was shown before was said of its own folder. The files may lie
/// elsewhere, and nobody has seen that.
#[test]
fn what_is_named_at_the_drop_is_looked_at_anew() {
    apart(|| {
        // It names the very folder it is let go on.
        let (room, ..) = begin("anew", &[]);
        room.folder("here/Deep");
        let deep = room.at("here").join("Deep");
        comes(|m| shown(m).0.len() == 2);
        let own = room.folder("temp/7zE1");
        let mut hand = Hand::new("unpacks", &[own.clone(), deep]);
        assert_eq!(hand.over(At::Row("Deep"), LEFT), MOVE);
        hand.drops(At::Row("Deep"));
        assert_eq!(hand.done(), NONE);
        assert_eq!(manager(note).unwrap().as_deref(), Some(words::INTO_ITSELF));
        assert!(manager(no_jobs).unwrap());
        assert_eq!(room.names("here"), ["Deep", "x.txt"]);
        // What was to be copied is not moved, whatever drive it is on now.
        let mail = room.file("mail/a.txt", "a.txt");
        let elsewhere = PathBuf::from(r"Q:\7zE1");
        let mut hand = Hand::new("unpacks", &[elsewhere, mail]);
        assert_eq!(hand.over(At::Blank, LEFT), COPY);
        hand.drops(At::Blank);
        hand.done();
        comes(|m| no_jobs(m) && room.at("here/a.txt").exists());
        assert_eq!(room.names("mail"), ["a.txt"]);
        // The engine is asked about what it names now: this lies where it may
        // do nothing.
        let other = Room::new("anew");
        let file = other.file("mail/b.txt", "b.txt");
        let mut hand = Hand::new("unpacks", &[own, file]);
        assert_eq!(hand.over(At::Blank, LEFT), MOVE);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        comes(|m| no_jobs(m) && says("Close")(m));
        assert_eq!(room.names("here"), ["Deep", "a.txt", "x.txt"]);
        assert_eq!(other.names("mail"), ["b.txt"]);
        other.end();
        end(&room)
    })
}
#[test]
fn only_what_was_shown_to_be_moved_leaves_its_place() {
    let to = Path::new(r"C:\here");
    let now = |file: &str, may: May, asks, shown| {
        let cargo = Cargo::new(&[file.into()], may, asks);
        verb_now(&cargo, to, shown, PLAIN)
    };
    let all = May {
        copy: true,
        moves: true,
        link: true,
    };
    let near = r"C:\there\a.txt";
    assert_eq!(now(near, all, false, Verb::Move), Ok(Verb::Move));
    assert_eq!(now(near, all, false, Verb::Copy), Ok(Verb::Copy));
    // With the right button the menu says it once more.
    assert_eq!(now(near, all, true, Verb::Copy), Ok(Verb::Move));
    assert_eq!(now(r"E:\a.txt", all, false, Verb::Move), Ok(Verb::Copy));
    let only = May { copy: false, ..all };
    let not = now(near, only, false, Verb::Copy);
    assert_eq!(not, Err(::files::Not::Allowed));
}

/// The window can be used, and says what it waits for.
#[test]
fn the_window_goes_on_while_a_program_unpacks() {
    apart(|| {
        let (room, ..) = begin("slowly", &[]);
        let mut hand = Hand::new("unpacks copies slow", &archive(&room, &["a.txt"]));
        hand.over(At::Blank, LEFT);
        let begun = Instant::now();
        let waited = longest_wait(|| {
            hand.drops(At::Blank);
            hand.done();
        });
        let all = begun.elapsed();
        println!("the window stood still for {waited:?} of {all:?}");
        assert!(all >= UNPACKS && waited < UNPACKS / 2, "{waited:?}");
        comes(|m| no_jobs(m) && chosen(m) == ["a.txt"]);
        end(&room)
    })
}

/// Whoever does not want to wait for it says so in the line, or closes the
/// window.
#[test]
fn a_program_that_unpacks_is_not_waited_for_for_good() {
    apart(|| {
        for closes in [false, true] {
            let (room, _, hwnd) = begin("calledoff", &[]);
            let mut hand = Hand::new("unpacks slow", &archive(&room, &["a.txt"]));
            hand.over(At::Blank, LEFT);
            let window = hwnd.0 as isize;
            soon(move || {
                let can = manager(says("Cancel")) == Some(true);
                if can && closes {
                    close(window)
                } else if can {
                    press_named("Cancel")
                }
                can
            });
            hand.drops(At::Blank);
            assert_eq!(hand.done(), NONE);
            settle(300);
            assert!(manager(no_jobs).unwrap());
            assert_eq!(room.names("here"), ["x.txt"]);
            assert_eq!(room.names("temp/7zE1"), ["a.txt"]);
            drop(hand);
            end(&room)
        }
    })
}
