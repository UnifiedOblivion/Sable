//! The findings of the second review, part W: what Windows does. `rw` is the
//! number of its experiment, `w` that of the finding. The checks it took out
//! are in `alone`.
use super::{found::*, world::*};
use crate::{guard::*, job::*, lab::*, names::*, plan::*, real::Real, run::*, sys::*};
use std::{
    fs,
    os::windows::{fs::MetadataExt, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        Arc,
    },
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::Memory::*,
};

/// A program that has a file mapped and has closed its handle, as `mmap` in
/// most languages leaves it. The address, for as long as the test runs.
fn mapped(at: &Path) -> usize {
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(at)
        .unwrap();
    unsafe {
        let map = CreateFileMappingW(
            HANDLE(file.as_raw_handle()),
            None,
            PAGE_READWRITE,
            0,
            0,
            None,
        )
        .unwrap();
        let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, 0);
        CloseHandle(map).unwrap();
        assert!(!view.Value.is_null());
        view.Value as usize
    }
}
fn put(at: usize, text: &[u8]) {
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), at as *mut u8, text.len()) }
}
/// The mapped content is another one from here on.
fn later(view: &Arc<AtomicUsize>) -> Box<dyn Fn() + Send + Sync> {
    let view = view.clone();
    Box::new(move || put(view.load(SeqCst), b"LATER"))
}
fn unmap(at: usize) {
    unsafe {
        let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
            Value: at as *mut _,
        });
    }
}

/// Safety 5: nobody writes to a source between its proof and its removal.
#[test]
fn rw1_a_mapped_file_is_moved_to_another_drive() {
    let mut bad = vec![];
    for (call, end) in [
        (Call::Copy, r"\a\1"),
        (Call::Rename, ".tmp"),
        (Call::Remove, r"\a\1"),
    ] {
        let view = Arc::new(AtomicUsize::new(0));
        let v = view.clone();
        let (room, w) = world("rw1", &[("a/1", "first"), ("b/", "")], |r| Rules {
            hook: before(move |c, p| c == call && ends_with(p, end), later(&v)),
            ..two_drives(r)
        });
        view.store(mapped(&room.at("a/1")), SeqCst);
        let r = w.job(&moved(&room, &["a/1"], "b"), replace);
        let line = format!(
            "{call:?}: later is there {}, {r:?}, {:?}",
            has(&room, "LATER"),
            shown(&seen(&room))
        );
        // Held like that it is busy: it stays, and nothing of it is written.
        if !has(&room, "LATER") && !room.at("a/1").exists() {
            bad.push(line)
        }
        unmap(view.load(SeqCst));
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
/// T8: a writer that is not seen passes only if the copy is reported.
#[test]
fn rw2_a_mapped_file_is_copied() {
    let view = Arc::new(AtomicUsize::new(0));
    let v = view.clone();
    let (room, w) = world("rw2", &[("a/1", "first"), ("b/", "")], |r| Rules {
        hook: before(|c, p| c == Call::Rename && ends_with(p, ".tmp"), later(&v)),
        ..plain_rules(r)
    });
    view.store(mapped(&room.at("a/1")), SeqCst);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    unmap(view.load(SeqCst));
    assert_eq!(read(&room, "a/1").as_deref(), Some("LATER"));
    let later = read(&room, "b/1").as_deref() == Some("LATER");
    assert!(later || r.ends[0].notes == [Note::InUse], "{r:?}");
}
/// The same for a file that goes for good, and for one that is set aside.
#[test]
fn rw3_a_mapped_old_file_without_a_bin() {
    let view = Arc::new(AtomicUsize::new(0));
    let v = view.clone();
    let (room, w) = world("rw3", &[("a/1", "new"), ("b/1", "older")], |r| Rules {
        hook: before(|c, p| c == Call::Rename && ends_with(p, ".tmp"), later(&v)),
        ..no_bin(r)
    });
    view.store(mapped(&room.at("b/1")), SeqCst);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace);
    assert!(has(&room, "LATER"), "{r:?}");
    drop(w);
    unmap(view.load(SeqCst));
    // The next start of the worker, when the other program has gone.
    let w = World::new(&room, no_bin(&room)).unwrap();
    let r = w.repair(replace);
    assert!(has(&room, "LATER"), "{r:?}");
    assert!(w.engine.open_jobs().is_empty());
}

/// Safety 4: "dates arrive with it". After a move there is no other place to
/// read them from.
#[test]
fn rw4_a_move_keeps_the_day_a_file_was_made() {
    let (room, w) = world(
        "rw4",
        &[("a/1", "one"), ("a/d/2", "two"), ("b/", "")],
        two_drives,
    );
    let sys = Real::new(Guard::only(room.path()).unwrap());
    let old = 120_000_000_000_000_000;
    for (folder, n) in [("a", "1"), ("a/d", "2"), ("a", "d")] {
        let at = sys.folder(&room.at(folder), Will::Change).unwrap();
        let f = sys.open(&at, &name(n), How::Dress).unwrap();
        let dress = Dress {
            attrs: None,
            written: Some(old + 7),
            created: Some(old),
        };
        sys.dress(&f, dress).unwrap();
    }
    let r = w.job(&moved(&room, &["a/1", "a/d"], "b"), replace).unwrap();
    assert!(r.all_done(), "{r:?}");
    let made = |p: &str| fs::metadata(room.at(p)).unwrap().creation_time();
    let all = ["b/1", "b/d/2", "b/d"].map(|p| (p, made(p) == old));
    assert_eq!(all, ["b/1", "b/d/2", "b/d"].map(|p| (p, true)));
}

/// "Keep both" gives a number, and takes nothing of the name away.
#[test]
fn rw5_both_keeps_the_whole_name() {
    let long = "Minutes of the meeting. What was said about the roof, who pays for it, and when they start";
    let (room, w) = world("rw5", &[("a/", ""), ("b/", "")], plain_rules);
    fs::write(room.at("a").join(long), "mine").unwrap();
    fs::write(room.at("b").join(long), "other").unwrap();
    w.job(
        &Ask::Move(vec![room.at("a").join(long)], room.at("b")),
        both,
    )
    .unwrap();
    let new = fs::read_to_string(room.at("b").join(format!("{long} (2)")));
    assert_eq!(new.ok().as_deref(), Some("mine"));
}

/// A name that is only the short form of another file's name.
#[test]
fn rw6_the_question_names_the_file_that_would_go() {
    const LONG: &str = "Letters to grandmother.txt";
    let from = [("a/LETTER~1.TXT", "other"), ("b/", "")];
    // There from the beginning, and only when the new file is to be named.
    for late in [false, true] {
        let (room, w) = world("rw6", &from, |r| {
            let at = r.at("b").join(LONG);
            let write = move || fs::write(&at, "letters").unwrap();
            if !late {
                write()
            }
            let naming = |c, p: &Path| c == Call::Rename && ends_with(p, ".tmp");
            Rules {
                short: Some(("LETTER~1.TXT", LONG)),
                hook: late.then(|| before(naming, Box::new(write))).flatten(),
                ..no_bin(r)
            }
        });
        let ask = copy(&room, &["a/LETTER~1.TXT"], "b");
        let early = w.engine.plan(1, &ask).questions;
        let r = w.job(&ask, replace).unwrap();
        let asked = if late { &r.asked } else { &early };
        assert_eq!(asked[0].to, Some(room.at("b").join(LONG)), "late {late}");
        assert_eq!(read(&room, "b/LETTER~1.TXT").as_deref(), Some("other"));
        assert!(!has(&room, "letters") && r.all_done(), "{r:?}");
    }
}

/// Something the user wrote beside the content of a copy, and then Undo.
#[test]
fn rw7_undo_of_a_copy_with_a_stream_of_the_users() {
    for (n, keep) in [false, true].into_iter().enumerate() {
        let (room, w) = world("rw7", &[("a/1", "one"), ("b/", "")], plain_rules);
        let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
        let time = fs::metadata(room.at("b/1")).unwrap().last_write_time();
        fs::write(room.at("b/1:side"), "by the user").unwrap();
        if keep {
            // As programs that tag files do, and `Set-Content -Stream` tools.
            let sys = Real::new(Guard::only(room.path()).unwrap());
            let at = sys.folder(&room.at("b"), Will::Change).unwrap();
            let f = sys.open(&at, &name("1"), How::Dress).unwrap();
            sys.dress(
                &f,
                Dress {
                    attrs: None,
                    written: Some(time),
                    created: None,
                },
            )
            .unwrap();
        }
        let r = w.turn(r.id, Kind::Undo);
        assert!(has(&room, "by the user"), "{n} {r:?}");
    }
}

/// A folder that tells `readme` and `README` apart, or false where this
/// Windows does not make one.
fn cased(room: &Room, folder: &str) -> bool {
    use windows::Win32::Storage::FileSystem::*;
    let sys = Real::new(Guard::only(room.path()).unwrap());
    let above = sys.folder(room.path(), Will::Change).unwrap();
    let at = sys.open(&above, &name(folder), How::Dress).unwrap();
    let info = FILE_CASE_SENSITIVE_INFO { Flags: 1 };
    let (class, from) = (FileCaseSensitiveInfo, (&raw const info).cast());
    unsafe { SetFileInformationByHandle(at.raw(), class, from, 4) }.is_ok()
}
/// Files that differ in letters only, through each kind of job.
#[test]
fn rw9_letters_apart() {
    for (what, rules) in [
        ("one", plain_rules as fn(&Room) -> Rules),
        ("two", two_drives),
        ("nobin", two_drives_no_bin),
    ] {
        for kind in 0..4 {
            let (room, w) = world("rw9", &[("a/", ""), ("b/", "")], rules);
            if !cased(&room, "a") || !cased(&room, "b") {
                return;
            }
            for (p, t) in [("a/f", "1"), ("a/F", "2"), ("b/f", "3"), ("b/F", "4")] {
                fs::write(verbatim(&room.at(p)).unwrap(), t).unwrap()
            }
            let at = |p: &str| verbatim(&room.at(p)).unwrap();
            let ask = match kind {
                0 => Ask::Move(vec![at("a/f"), at("a/F")], room.at("b")),
                1 => Ask::Copy(vec![at("a/f"), at("a/F")], room.at("b"), false),
                2 => Ask::Rename(vec![(at("a/f"), name("F")), (at("a/F"), name("f"))]),
                _ => Ask::Rename(vec![(at("a/f"), name("F"))]),
            };
            let files = || {
                let all = ["a", "b"].iter().flat_map(|d| {
                    let list = fs::read_dir(at(d)).unwrap().flatten();
                    let files = list.filter(|e| e.path().is_file());
                    files.map(move |e| {
                        let holds = fs::read_to_string(e.path()).unwrap();
                        format!("{d}/{}={holds}", e.file_name().display())
                    })
                });
                all.collect::<Vec<_>>()
            };
            let first = files();
            let r = w.job(&ask, replace).unwrap();
            let now = files();
            // Each of them is there, under some name. Without a bin those that
            // were in the way may be gone: the user has said yes to that.
            let in_the_way: &[&str] = if kind == 3 { &["2"] } else { &["3", "4"] };
            for holds in ["1", "2", "3", "4"] {
                let there = now.iter().any(|f| f.ends_with(holds)) || has(&room, holds);
                let gone = what == "nobin" && in_the_way.contains(&holds);
                assert!(there || gone, "{what} {kind} {now:?}");
            }
            if w.turn(r.id, Kind::Undo).is_ok_and(|u| u.all_done()) {
                assert_eq!(files(), first, "{what} {kind}")
            }
        }
    }
}
/// The mapped old file once more, when the other program goes on for a while
/// and Windows has written its pages out.
#[test]
fn rw10_a_mapped_old_file_after_a_while() {
    for flush in [false, true] {
        let view = Arc::new(AtomicUsize::new(0));
        let v = view.clone();
        let (room, w) = world("rw10", &[("a/1", "new"), ("b/1", "older")], |r| Rules {
            hook: before(|c, p| c == Call::Rename && ends_with(p, ".tmp"), later(&v)),
            ..no_bin(r)
        });
        view.store(mapped(&room.at("b/1")), SeqCst);
        w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
        drop(w);
        if flush {
            unsafe { FlushViewOfFile(view.load(SeqCst) as *const _, 0) }.unwrap();
        }
        std::thread::sleep(std::time::Duration::from_secs(8));
        unmap(view.load(SeqCst));
        let w = World::new(&room, no_bin(&room)).unwrap();
        w.repair(replace).unwrap();
        assert!(has(&room, "LATER"), "flushed {flush}");
    }
}
/// A name of Windows' own that the engine keeps: the marks of a copy that was
/// read-only and hidden, on every way, also after a cut.
#[test]
fn rw11_marks_after_every_cut() {
    let all = [("a/1", "!one"), ("b/", "")];
    let mut lost = vec![];
    for rules in [plain_rules as fn(&Room) -> Rules, two_drives] {
        for n in opened().. {
            let (room, w) = world("rw11", &all, |r| Rules {
                stop: Some(Stop::After(n)),
                ..rules(r)
            });
            let ask = if n % 2 == 0 {
                copy(&room, &["a/1"], "b")
            } else {
                moved(&room, &["a/1"], "b")
            };
            let _ = w.job(&ask, replace);
            let stopped = w.lab.stopped();
            drop(w);
            let w = World::new(&room, rules(&room)).unwrap();
            w.repair(replace).unwrap();
            for p in ["a/1", "b/1"] {
                if let Ok(m) = fs::metadata(room.at(p)) {
                    if !m.permissions().readonly() {
                        lost.push((n, n % 2 == 0, p))
                    }
                }
            }
            if !stopped {
                break;
            }
        }
    }
    assert!(lost.is_empty(), "{lost:?}");
}
/// Undo of a copy when the copy, or its original, was edited through a map.
/// Windows does not move the time of a file for that, and says so.
#[test]
fn rw12_undo_of_a_copy_that_was_edited_through_a_map() {
    let mut lost = vec![];
    for (edited, keeps) in [("b/1", "LATER"), ("a/1", "first")] {
        let (room, w) = world("rw12", &[("a/1", "first"), ("b/", "")], plain_rules);
        let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
        let view = mapped(&room.at(edited));
        put(view, b"LATER");
        unsafe { FlushViewOfFile(view as *const _, 0) }.unwrap();
        unmap(view);
        // The program is done with it, and some time goes by.
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!(read(&room, edited).as_deref(), Some("LATER"));
        let r = w.turn(r.id, Kind::Undo);
        if !has(&room, keeps) {
            lost.push((edited, keeps, format!("{r:?}")))
        }
    }
    assert!(lost.is_empty(), "{lost:?}");
}
/// Without a bin a copy goes only while its original has all of it. If not,
/// it is asked, and what is left out stays.
#[test]
fn w1_undo_without_a_bin_asks_for_what_is_nowhere_else() {
    let set = |at: &Path, content: &str, when| {
        fs::write(at, content).unwrap();
        let file = fs::File::options().write(true).open(at).unwrap();
        file.set_modified(when).unwrap()
    };
    // What is done to it, what would be lost, and whether that is seen before
    // anything begins.
    type Deed = fn(&Room, &dyn Fn(&Path, &str, std::time::SystemTime));
    let all: [(Deed, Option<(&str, bool)>); 5] = [
        (|_, _| {}, None),
        // Under the same size and time, so only the content tells.
        (
            |r, set| {
                let when = fs::metadata(r.at("b/1")).unwrap().modified().unwrap();
                set(&r.at("b/1:side"), "tag", when)
            },
            Some(("tag", false)),
        ),
        (
            |r, set| {
                let when = fs::metadata(r.at("b/1")).unwrap().modified().unwrap();
                set(&r.at("b/1"), "ONE", when)
            },
            Some(("ONE", false)),
        ),
        (
            |r, _| fs::write(r.at("a/1"), "another one").unwrap(),
            Some(("one", true)),
        ),
        (
            |r, _| fs::remove_file(r.at("a/1")).unwrap(),
            Some(("one", true)),
        ),
    ];
    for (n, (deed, lost)) in all.into_iter().enumerate() {
        for yes in [false, true] {
            let what = format!("{n}, yes {yes}");
            let (room, w) = world("w1n", &[("a/1", "one"), ("b/", "")], no_bin);
            let id = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap().id;
            deed(&room, &set);
            let mut draft = w.engine.undo(7, id).unwrap();
            let said = if yes { Answer::Yes } else { Answer::Skip };
            let early = !draft.questions.is_empty();
            let answers: Vec<_> = draft.questions.iter().map(|q| (q.id, said)).collect();
            draft.answer(&*w.lab, &answers);
            let (id, _) = w.engine.begin(draft).unwrap();
            let mut r = w.engine.run(id, &crate::run::Unwatched, false);
            let late = matches!(r, Outcome::Waiting(_));
            if let Outcome::Waiting(q) = &r {
                assert_eq!((q.len(), &q[0].clash), (1, &Clash::NoBin), "{what}");
                assert!(room.at("b/1").exists(), "{what}");
                w.engine.answer(id, &[(q[0].id, said)]).unwrap();
                r = w.engine.run(id, &crate::run::Unwatched, false);
            }
            assert!(matches!(r, Outcome::Settled(_)), "{what}: {r:?}");
            assert_eq!(
                lost.map(|l| l.1),
                (early || late).then_some(early),
                "{what}"
            );
            let goes = yes || lost.is_none();
            assert_eq!(room.at("b/1").exists(), !goes, "{what}");
            if let Some((content, _)) = lost {
                assert_eq!(has(&room, content), !yes, "{what}")
            }
        }
    }
}
/// Undo of a Replace takes the new file back by the same way: what was written
/// on it since goes with it to the bin, and the old one returns.
#[test]
fn w1_undo_of_a_replace_keeps_what_was_written_on_the_new_file() {
    let all = [("a/1", "one"), ("b/1", "older")];
    let (room, w) = world("w1r2", &all, plain_rules);
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    let when = fs::metadata(room.at("b/1")).unwrap().modified().unwrap();
    fs::write(room.at("b/1:side"), "tag").unwrap();
    let file = fs::File::options().write(true).open(room.at("b/1"));
    file.unwrap().set_modified(when).unwrap();
    let r = w.turn(r.id, Kind::Undo).unwrap();
    assert!(r.all_done() && r.asked.is_empty(), "{r:?}");
    assert_eq!(read(&room, "b/1").as_deref(), Some("older"));
    assert!(has(&room, "tag") && read(&room, "a/1").is_some());
}

/// The way people know a path by is what Windows' engine is given. Not every
/// name is text, and one that is not may not become its neighbour.
#[test]
fn rw13_a_name_on_a_share_that_is_not_text() {
    use std::os::windows::ffi::OsStringExt;
    let units = |s: &str, u: u16| {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(u);
        PathBuf::from(std::ffi::OsString::from_wide(&v))
    };
    let at = plain(&units(r"\\?\UNC\server\share\a", 0xd800));
    let neighbour = units(r"\\server\share\a", 0xfffd);
    assert_eq!(plain(&units(r"\\?\C:\a", 0xd800)), units(r"C:\a", 0xd800));
    assert_ne!(at, neighbour, "it is given to Windows as another file");
}
/// Files with just the name of a device: Windows' own engine does not find
/// them, so its bin does not take them, and "for good" is asked about.
#[test]
fn rw14_device_names_through_windows() {
    let room = Room::new("rw14");
    let sys = Real::new(Guard::only(room.path()).unwrap());
    let home = sys.folder(room.path(), Will::Change).unwrap();
    for n in ["NUL", "nul.txt", "CON", "aux.c", "COM1", "x\u{202e}y"] {
        let at = home.place.join(n);
        fs::write(&at, "mine").unwrap();
        let from = (&home, &name(n));
        let (a, b) = (name("copied"), name("renamed"));
        for order in [
            Order::Copy {
                from,
                to: (&home, &a),
            },
            Order::Rename {
                from,
                to: (&home, &b),
            },
        ] {
            let r = sys.shell(&[order], false, &|_, _| true, &|_| true);
            assert_eq!(r[0].is_err(), name(n).is_a_device(), "{n}: {r:?}");
        }
        assert_eq!(at.exists(), name(n).is_a_device(), "{n}");
        for left in ["copied", "renamed"] {
            let _ = fs::remove_file(home.place.join(left));
        }
    }
    drop(home);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let ask = Ask::Recycle(vec![room.at("NUL")]);
    let asked = w.engine.plan(1, &ask).questions;
    assert!(
        asked.len() == 1 && asked[0].clash == Clash::NoBin,
        "{asked:?}"
    );
    assert!(w.job(&ask, replace).unwrap().all_done());
    assert!(!verbatim(&room.at("NUL")).unwrap().exists());
}
/// W9: a path longer than 260 to another PC and from there, which only Windows'
/// engine writes to.
#[test]
fn rw15_a_long_path_to_a_server() {
    let deep = |at: &str| format!("{at}/{0}/{0}/{0}", "d".repeat(90));
    let at = |room: &Room, p: &str| verbatim(&room.at(p)).unwrap();
    for (from, to) in [
        (deep("a"), "b".to_owned()),
        ("a".to_owned(), deep("b")),
        (deep("b"), "a".to_owned()),
        ("b".to_owned(), deep("a")),
    ] {
        for moving in [false, true] {
            let room = Room::new("rw15");
            fs::create_dir_all(at(&room, &from)).unwrap();
            fs::create_dir_all(at(&room, &to)).unwrap();
            let (old, new) = (format!("{from}/f.txt"), format!("{to}/f.txt"));
            fs::write(at(&room, &old), "long").unwrap();
            let server = Volume {
                local: false,
                ..drive(3, Fs::Other)
            };
            let rules = Rules {
                volumes: vec![(room.at("b"), server)],
                windows: true,
                ..Rules::default()
            };
            let w = World::new(&room, rules).unwrap();
            let ask = if moving { moved } else { copy };
            let r = w.job(&ask(&room, &[&old], &to), replace).unwrap();
            println!("{} to {}, {moving}: {:?}", from.len(), to.len(), r.ends);
            let read = |p: &str| fs::read_to_string(at(&room, p)).ok();
            assert!(r.all_done(), "{r:?}");
            assert_eq!(read(&new).as_deref(), Some("long"));
            assert_eq!(read(&old).is_some(), !moving);
        }
    }
}
/// Linux below Windows (`\\wsl.localhost`) and Samba tell `f` and `F` apart
/// and do not say so. Two files that were chosen are two files.
#[test]
fn rw16_letters_apart_on_a_server_that_does_not_say_so() {
    let mut bad = vec![];
    for kind in 0..3 {
        let (room, w) = world("rw16", &[("a/", ""), ("b/", "")], |r| {
            let server = Volume {
                local: false,
                ..drive(3, Fs::Other)
            };
            Rules {
                volumes: vec![(r.at("a"), server)],
                ..Rules::default()
            }
        });
        if !cased(&room, "a") {
            return;
        }
        let at = |p: &str| verbatim(&room.at(p)).unwrap();
        fs::write(at("a/f"), "1").unwrap();
        fs::write(at("a/F"), "2").unwrap();
        let both_of = vec![at("a/f"), at("a/F")];
        let ask = match kind {
            0 => Ask::Copy(both_of, room.at("b"), false),
            1 => Ask::Move(both_of, room.at("b")),
            _ => Ask::Delete(both_of),
        };
        let r = w.job(&ask, both).unwrap();
        if r.not.iter().any(|n| n.1.end == End::Nothing) {
            bad.push(kind)
        }
    }
    assert!(
        bad.is_empty(),
        "one of two files was called the same file: {bad:?}"
    );
}

// --- right today, and seen by no ordinary test when it is taken out -------

/// Yes was said to one file. What has been written since does not go for good.
#[test]
fn rs3_for_good_only_what_was_asked_about() {
    let (room, w) = world("rs3", &[("a/1", "one")], plain_rules);
    let mut draft = w.engine.plan(1, &Ask::Delete(vec![room.at("a/1")]));
    draft.answer(&*w.lab, &[(draft.questions[0].id, Answer::Yes)]);
    fs::write(room.at("a/1"), "written since").unwrap();
    let r = w.begin(draft, replace);
    assert!(has(&room, "written since"), "{r:?}");
}
/// The old file is written to just as it is set aside, where it is held, and
/// after that.
#[test]
fn rs2_rs13_an_old_file_that_is_written_to_while_it_goes() {
    for late in [false, true] {
        let (room, w) = world("rs13", &[("a/1", "new"), ("b/1", "older")], |r| {
            let b = r.at("b");
            let write = move || {
                let list = fs::read_dir(&b).unwrap().flatten();
                let aside = list.map(|e| e.path()).find(|p| p.is_dir());
                let at = if late { aside.unwrap() } else { b.clone() }.join("1");
                assert_eq!(fs::write(at, "written since").is_ok(), late)
            };
            let end = if late { ".tmp" } else { r"\b\1" };
            Rules {
                hook: before(
                    move |c, p| c == Call::Rename && ends_with(p, end),
                    Box::new(write),
                ),
                ..no_bin(r)
            }
        });
        // Yes to the file that was there, and both for what came since.
        let first = |q: &Question| match &q.clash {
            Clash::Taken(5, ..) => replace(q),
            _ => both(q),
        };
        let r = w.job(&copy(&room, &["a/1"], "b"), first);
        assert_eq!(has(&room, "written since"), late, "{r:?}");
    }
}
/// Written to when the job is settled, just before it goes for good.
#[test]
fn rs13_an_old_file_that_is_written_to_at_the_very_end() {
    let (room, w) = world("rs13e", &[("a/1", "new"), ("b/1", "older")], |r| {
        let (b, opens) = (r.at("b"), AtomicUsize::new(0));
        let hook: Hook = Box::new(move |_, call, path| {
            let aside = ends_with(path, r"\1") && path.to_string_lossy().contains(".sable-");
            // The first one looks whether it has to come back.
            if call == Call::Open && aside && opens.fetch_add(1, SeqCst) == 1 {
                let list = fs::read_dir(&b).unwrap().flatten();
                let home = list.map(|e| e.path()).find(|p| p.is_dir()).unwrap();
                fs::write(home.join("1"), "written since").unwrap()
            }
        });
        Rules {
            hook: Some(hook),
            ..no_bin(r)
        }
    });
    let r = w.job(&copy(&room, &["a/1"], "b"), replace);
    assert!(has(&room, "written since"), "{r:?}");
}
