//! Section 14 of the safety rules: what was believed, asked of this PC.
//! Each test states the answer the engine is built on, so that a Windows
//! that answers otherwise is seen.
use crate::{guard::*, lab::*, names::*, real::Real, sys::*};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

fn real(room: &Room) -> Real {
    Real::new(Guard::only(room.path()).unwrap())
}
fn name(s: &str) -> Name {
    Name::known(&s.encode_utf16().collect::<Vec<_>>()).unwrap()
}
const GO: Told = &|_| true;

/// The day a file was made. Explorer's copy is made today, and says when the
/// first was written. Sable does the same.
#[test]
fn a_copy_of_windows_is_made_today() {
    let room = Room::new("today");
    let sys = real(&room);
    fs::create_dir_all(room.at("from/d")).unwrap();
    fs::create_dir(room.at("to")).unwrap();
    fs::write(room.at("from/x.txt"), b"old").unwrap();
    let at = |s: &str| sys.folder(&room.at(s), Will::Change).unwrap();
    let old = 120_000_000_000_000_000;
    let long_ago = Dress {
        attrs: None,
        written: Some(old),
        created: Some(old),
    };
    for n in ["x.txt", "d"] {
        let file = sys.open(&at("from"), &name(n), How::Dress).unwrap();
        sys.dress(&file, long_ago).unwrap();
        let order = Order::Copy {
            from: (&at("from"), &name(n)),
            to: (&at("to"), &name(n)),
        };
        sys.shell(&[order], false, GO).pop().unwrap().unwrap();
        let look = sys.open(&at("to"), &name(n), How::Look).unwrap().look;
        println!("{n}: made {}, written {}", look.created, look.written);
        assert!(look.created > old, "{n}");
        assert_eq!(look.written, old, "{n}");
    }
}

/// Can `CopyFile2` read beside our own handle, which shares reading only and
/// may delete? And can the streams be opened beside it, and anyone else write?
#[test]
fn a_copy_beside_the_handle_that_will_delete() {
    let room = Room::new("beside");
    let sys = real(&room);
    fs::write(room.at("a.txt"), b"content").unwrap();
    fs::write(room.at("a.txt:mark"), b"side").unwrap();
    let home = sys.folder(room.path(), Will::Change).unwrap();
    let held = sys.open(&home, &name("a.txt"), How::Take).unwrap();
    let beside = sys.copy((&home, &name("a.txt")), (&home, &name("b.txt")), GO);
    println!("CopyFile2 beside a handle with DELETE that shares reading only: {beside:?}");
    let streams = sys.streams(&held).unwrap();
    assert_eq!(streams.len(), 2);
    let side = streams.iter().find(|s| !s.main()).unwrap();
    let side = sys.open_stream(&home, &name("a.txt"), side, How::Take);
    println!(
        "a stream beside it: {:?}",
        side.as_ref().map(|f| f.look.stamp.size)
    );
    let writer = fs::OpenOptions::new().write(true).open(room.at("a.txt"));
    let mover = fs::rename(room.at("a.txt"), room.at("c.txt"));
    println!(
        "somebody else: writes {:?}, renames {:?}",
        writer.is_ok(),
        mover.is_ok()
    );
    assert!(writer.is_err() && mover.is_err() && side.is_ok());
    // Another stream can be added all the same. The file then stays as it is,
    // and with that stream on the list it goes.
    fs::write(room.at("a.txt:late"), b"late").unwrap();
    let more = sys.streams(&held).unwrap();
    let kept = sys.remove(held, Some(&streams));
    assert_eq!(kept.unwrap_err().code, CHANGED);
    let read = |p: &str| fs::read(room.at(p)).unwrap();
    assert_eq!(
        (read("a.txt"), read("a.txt:late")),
        (b"content".to_vec(), b"late".to_vec())
    );
    let held = sys.open(&home, &name("a.txt"), How::Take).unwrap();
    sys.remove(held, Some(&more)).unwrap();
    drop(side);
    assert!(!room.at("a.txt").exists());
    // The engine is built on this answer.
    assert_eq!(beside.is_ok(), super::super::COPIES_BESIDE);
}

/// Names of ours through Windows' engine: they come back as they were asked.
#[test]
fn our_names_through_windows() {
    let room = Room::new("ours");
    let sys = real(&room);
    let home = sys.folder(room.path(), Will::Change).unwrap();
    for (from, to) in [
        ("1", ".sable-0-1.parked"),
        ("2.txt", ".sable-0-2.parked"),
        (".sable-0-1.parked", "3"),
        (".sable-0-2.parked", "4.txt"),
    ] {
        if !from.starts_with('.') {
            fs::write(room.at(from), b"x").unwrap();
        }
        let r = sys.shell(
            &[Order::Rename {
                from: (&home, &name(from)),
                to: (&home, &name(to)),
            }],
            false,
            GO,
        );
        println!("{from} to {to}: {r:?}, {:?}", list(room.path()));
        assert_eq!(r, [Ok(Arrived::Named(name(to)))]);
        assert!(room.at(to).exists());
    }
}

/// Windows' engine on threads that are new and soon gone again: one ends as
/// the next one begins, which is when COM went down below it and took the
/// whole program along (`shell::apartment`).
#[test]
#[ignore = "takes a minute"]
fn windows_engine_again_and_again() {
    let until = Instant::now() + std::time::Duration::from_secs(60);
    let count = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| {
                let room = Room::new("again");
                fs::write(room.at("1"), b"x").unwrap();
                while Instant::now() < until {
                    for (from, to) in [("1", "2"), ("2", "1")] {
                        let sys = real(&room);
                        let home = sys.folder(room.path(), Will::Change).unwrap();
                        let r = sys.shell(
                            &[Order::Rename {
                                from: (&home, &name(from)),
                                to: (&home, &name(to)),
                            }],
                            false,
                            GO,
                        );
                        assert_eq!(r, [Ok(Arrived::Named(name(to)))]);
                        count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            });
        }
    });
    println!("{count:?} rounds");
}

/// Does "take another name when it is taken" hold for more than a copy?
#[test]
fn another_name_when_the_first_is_taken() {
    let room = Room::new("collide");
    let sys = real(&room);
    for d in ["from", "to"] {
        fs::create_dir(room.at(d)).unwrap();
    }
    let read = |s: &str| fs::read_to_string(room.at(s)).unwrap_or_else(|_| "<none>".into());
    let (a, b) = (
        sys.folder(&room.at("from"), Will::Change).unwrap(),
        sys.folder(&room.at("to"), Will::Change).unwrap(),
    );
    fs::write(room.at("from/x.txt"), b"new").unwrap();
    fs::write(room.at("to/x.txt"), b"old").unwrap();
    let r = sys.shell(
        &[Order::Copy {
            from: (&a, &name("x.txt")),
            to: (&b, &name("x.txt")),
        }],
        false,
        GO,
    );
    println!(
        "copy a file: {r:?}, the old one says {:?}",
        read("to/x.txt")
    );
    assert_eq!(read("to/x.txt"), "old");
    fs::write(room.at("from/y.txt"), b"new").unwrap();
    let r = sys.shell(
        &[Order::Rename {
            from: (&a, &name("y.txt")),
            to: (&a, &name("x.txt")),
        }],
        false,
        GO,
    );
    println!(
        "rename a file: {r:?}, the taken one says {:?}, {:?}",
        read("from/x.txt"),
        list(&room.at("from"))
    );
    fs::write(room.at("from/z.txt"), b"moved").unwrap();
    let r = sys.shell(
        &[Order::Rename {
            from: (&a, &name("z.txt")),
            to: (&b, &name("x.txt")),
        }],
        false,
        GO,
    );
    println!("move a file: {r:?}, {:?}", list(&room.at("to")));
    assert_eq!(read("to/x.txt"), "old");
    assert_eq!(read("from/x.txt"), "new");
    fs::write(room.at("from/x.txt"), b"still").unwrap();
    // Folders: into one with the same name inside.
    for (d, t) in [("from/d", "new"), ("to/d", "old")] {
        fs::create_dir(room.at(d)).unwrap();
        fs::write(room.at(d).join("in.txt"), t).unwrap();
    }
    let r = sys.shell(
        &[Order::Copy {
            from: (&a, &name("d")),
            to: (&b, &name("d")),
        }],
        false,
        GO,
    );
    println!(
        "copy a folder: {r:?}, {:?}, the old one inside says {:?}",
        list(&room.at("to")),
        read("to/d/in.txt")
    );
    assert_eq!(read("to/d/in.txt"), "old");
    fs::create_dir(room.at("from/e")).unwrap();
    let r = sys.shell(
        &[Order::Rename {
            from: (&a, &name("e")),
            to: (&a, &name("d")),
        }],
        false,
        GO,
    );
    println!("rename a folder: {r:?}, {:?}", list(&room.at("from")));
    assert_eq!(read("from/d/in.txt"), "new");
}
fn list(at: &Path) -> Vec<String> {
    let mut all: Vec<_> = fs::read_dir(at)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

/// The bin of Windows: where a file goes, that it is found there by its ID
/// alone, and that it comes back without taking the place of another. Only
/// files of this test go in, and exactly those come out again.
#[test]
#[ignore = "puts four small files of its own into the real bin and takes them out"]
fn into_the_bin_and_out_by_id() {
    let room = Room::new("bin");
    let sys = real(&room);
    let home = sys.folder(room.path(), Will::Change).unwrap();
    println!("the bin may take {:?}", sys.bin(&home).unwrap());
    for n in ["one.txt", "日本語.txt", "gone.txt"] {
        fs::write(room.at(n), n).unwrap();
    }
    fs::create_dir(room.at("folder")).unwrap();
    fs::write(room.at("folder/in.txt"), b"in").unwrap();
    let names = ["one.txt", "日本語.txt", "gone.txt", "folder"].map(name);
    let before: Vec<_> = names
        .iter()
        .map(|n| sys.open(&home, n, How::Look).unwrap().stamp())
        .collect();
    let orders: Vec<_> = names
        .iter()
        .map(|n| Order::Recycle { at: &home, name: n })
        .collect();
    let t = Instant::now();
    let r = sys.shell(&orders, false, GO);
    println!(
        "four to the bin in {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let mut lie = vec![];
    for (r, was) in r.iter().zip(&before) {
        let Ok(Arrived::Binned(b)) = r else {
            panic!("{r:?}")
        };
        assert!(
            b.stamp.unchanged(was),
            "the same file, by ID, size and time"
        );
        let t = Instant::now();
        let found = sys.by_id(&home, was.id).unwrap().unwrap();
        println!(
            "found by ID in {:.3} ms, in the bin {}",
            t.elapsed().as_secs_f64() * 1000.0,
            found.bin
        );
        assert!(found.bin && found.at == *b);
        assert_eq!(
            crate::bin::came_from(&b.place).unwrap().parent(),
            Some(room.path())
        );
        lie.push(b.clone());
    }
    // One name was taken meanwhile.
    fs::write(room.at("one.txt"), b"newer").unwrap();
    let back: Vec<_> = lie
        .iter()
        .zip(&names)
        .map(|(b, n)| Order::Restore {
            bin: &b.place,
            to: (&home, n),
        })
        .collect();
    let r = sys.shell(&back, false, GO);
    println!("out again: {r:?}");
    println!("{:?}", list(room.path()));
    let said = |s: &str| fs::read_to_string(room.at(s)).unwrap_or_default();
    println!("the newer one says {:?}", said("one.txt"));
    let mut notes = 0;
    for (b, was) in lie.iter().zip(&before) {
        let note = b.place.with_file_name(
            b.place
                .file_name()
                .unwrap()
                .to_string_lossy()
                .replacen("$R", "$I", 1),
        );
        let left = note.exists();
        println!("left in the bin: file {}, note {left}", b.place.exists());
        if left
            && !b.place.exists()
            && crate::bin::came_from(&b.place).is_some_and(|p| p.starts_with(room.path()))
        {
            // Of this very test, and about nothing any more.
            fs::remove_file(&note).unwrap();
        }
        notes += usize::from(left);
        let now = sys.by_id(&home, was.id).unwrap().unwrap();
        assert!(!now.bin && now.at.stamp.unchanged(was));
    }
    assert_eq!(said("one.txt"), "newer");
    // Windows leaves its notes behind, shows none of them and counts none. The
    // engine leaves them to Windows. A test takes its own away again.
    println!("notes that Windows left behind: {notes}");
}

/// A file with a path that Windows' bin does not take.
fn a_long_one(room: &Room) -> (PathBuf, Name) {
    let folder = room.at(&["x".repeat(90), "y".repeat(90)].join("/"));
    fs::create_dir_all(verbatim(&folder).unwrap()).unwrap();
    let file = "z".repeat(90);
    fs::write(verbatim(&folder.join(&file)).unwrap(), b"long").unwrap();
    assert!(folder.join(&file).as_os_str().len() > 259);
    (folder, name(&file))
}
/// Windows gives a long path another beginning when it says how it went.
#[test]
fn windows_answers_for_a_long_path() {
    let room = Room::new("long");
    let sys = real(&room);
    let (folder, long) = a_long_one(&room);
    let at = sys.folder(&folder, Will::Change).unwrap();
    let home = sys.folder(room.path(), Will::Change).unwrap();
    // Out of there and into it again.
    let short = name("short");
    for (from, to) in [
        ((&at, &long), (&home, &short)),
        ((&home, &short), (&at, &short)),
    ] {
        let r = sys.shell(&[Order::Copy { from, to }], false, GO);
        assert_eq!(r, [Ok(Arrived::Named(short.clone()))]);
    }
}
/// What Windows would destroy in place of taking it to the bin stays, and that
/// is said. No plan has such an order; this is the net below.
#[test]
#[ignore = "asks the real bin for a file that it does not take"]
fn the_bin_does_not_take_it_and_it_stays() {
    let room = Room::new("refused");
    let sys = real(&room);
    let (folder, long) = a_long_one(&room);
    let at = sys.folder(&folder, Will::Change).unwrap();
    let before = sys.open(&at, &long, How::Look).unwrap().stamp();
    let r = sys.shell(
        &[Order::Recycle {
            at: &at,
            name: &long,
        }],
        false,
        GO,
    );
    println!("{r:?}");
    if let Ok(Arrived::Binned(b)) = &r[0] {
        // A Windows that does take it. It is the test's own, and comes out.
        let back = Order::Restore {
            bin: &b.place,
            to: (&at, &long),
        };
        println!("out again: {:?}", sys.shell(&[back], false, GO));
    }
    assert_eq!(r, [Err(Fault::new(Call::Shell, NO_BIN))]);
    assert_eq!(sys.open(&at, &long, How::Look).unwrap().stamp(), before);
}

/// A flush without waiting for the disk, and one full flush for all.
#[test]
fn many_flushes_share_one_wait() {
    let room = Room::new("later");
    let sys = real(&room);
    let home = sys.folder(room.path(), Will::Change).unwrap();
    let make = |set: &str| -> Vec<File> {
        (0..200)
            .map(|n| {
                let f = sys
                    .open(&home, &name(&format!("{set}{n}")), How::New)
                    .unwrap();
                sys.write(&f, 0, &vec![n as u8; 9000]).unwrap();
                f
            })
            .collect()
    };
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let each = make("each");
    let t = Instant::now();
    each.iter().for_each(|f| sys.flush(f, Flush::Disk).unwrap());
    let one = ms(t);
    let later = make("later");
    let t = Instant::now();
    later
        .iter()
        .for_each(|f| sys.flush(f, Flush::Later).unwrap());
    let sent = ms(t);
    let t = Instant::now();
    sys.flush(&later[199], Flush::Disk).unwrap();
    println!("200 files of 9 KB: a full flush each {one:.0} ms, sent {sent:.0} ms and one flush {:.1} ms", ms(t));
    let t = Instant::now();
    for (n, f) in later.iter().enumerate() {
        sys.rename(f, &home, &name(&format!("done{n}"))).unwrap();
    }
    let renamed = ms(t);
    let t = Instant::now();
    sys.flush(&later[199], Flush::Disk).unwrap();
    let file = ms(t);
    let t = Instant::now();
    sys.flush_folder(&home).unwrap();
    println!(
        "200 renames {renamed:.0} ms, flush by a file {file:.2} ms, by the folder {:.2} ms",
        ms(t)
    );
    drop(later);
    fs::rename(room.at("done0"), room.at("again")).unwrap();
    let t = Instant::now();
    sys.flush_folder(&home).unwrap();
    println!("one rename, flush by the folder {:.2} ms", ms(t));
}

/// What handles and names can do that the engine relies on.
#[test]
fn small_things_the_engine_stands_on() {
    let room = Room::new("small");
    let sys = real(&room);
    let home = sys.folder(room.path(), Will::Change).unwrap();
    let ours = |n: &str| {
        let f = sys.open(&home, &name(n), How::New).unwrap();
        sys.write(&f, 0, n.as_bytes()).unwrap();
        f
    };
    println!("{:?} {:?}", home.volume, home.place);
    // A folder that is held cannot be renamed or removed, nor what is above.
    fs::create_dir_all(room.at("up/down")).unwrap();
    let down = sys.folder(&room.at("up/down"), Will::Read).unwrap();
    assert!(fs::rename(room.at("up/down"), room.at("up/x")).is_err());
    assert!(fs::rename(room.at("up"), room.at("x")).is_err());
    assert!(fs::remove_dir(room.at("up/down")).is_err());
    drop(down);
    fs::rename(room.at("up"), room.at("x")).unwrap();
    // A rename never replaces, and one of case alone is one rename.
    let (a, _b) = (ours("a"), ours("b"));
    assert_eq!(
        sys.rename(&a, &home, &name("b")).unwrap_err().why(),
        Why::Taken
    );
    sys.rename(&a, &home, &name("A")).unwrap();
    assert!(list(room.path()).contains(&"A".to_string()));
    // Read-only: flushed through a handle that was there before the mark,
    // removed in one step.
    let r = ours("r");
    let mark = |attrs| Dress {
        attrs: Some(attrs),
        written: None,
        created: None,
    };
    sys.dress(&r, mark(READ_ONLY)).unwrap();
    sys.flush(&r, Flush::Disk).unwrap();
    let id = r.stamp().id;
    drop(r);
    assert_eq!(
        sys.open(&home, &name("r"), How::Ours).unwrap_err().why(),
        Why::Denied
    );
    let r = sys.open(&home, &name("r"), How::Remove).unwrap();
    assert!(r.look.read_only() && r.stamp().id == id);
    // Somebody who looks at it meanwhile does not keep the name.
    let look = sys.open(&home, &name("r"), How::Look).unwrap();
    sys.remove(r, None).unwrap();
    assert!(!room.at("r").exists());
    drop(look);
    assert!(sys.by_id(&home, id).unwrap().is_none_or(|f| !f.bin));
    // By ID, wherever it went.
    let id = a.stamp().id;
    assert_eq!(
        sys.by_id(&home, id).unwrap().unwrap().at.place,
        home.place.join("A")
    );
    assert!(sys.by_id(&home, 0x1234_5678_9abc).unwrap().is_none());
    // Names Windows' own programs cannot reach.
    for n in ["twin.", "twin ", "CON", "nul.txt", " lead"] {
        drop(ours(n));
        let f = sys.open(&home, &name(n), How::Remove).unwrap();
        sys.remove(f, None).unwrap();
    }
    // Links are made again as what they are.
    fs::create_dir(room.at("real")).unwrap();
    junction(&room.at("j"), &room.at("real"));
    std::os::windows::fs::symlink_file(room.at("A"), room.at("s")).unwrap();
    std::os::windows::fs::symlink_dir("real", room.at("sd")).unwrap();
    for (n, dir) in [("j", true), ("s", false), ("sd", true)] {
        let l = sys.open(&home, &name(n), How::Look).unwrap();
        assert!(l.look.link() && l.look.directory() == dir);
        let data = sys.link_data(&l).unwrap();
        let new = name(&format!("{n}2"));
        sys.make_link(&home, &new, dir, &data).unwrap();
        let l = sys.open(&home, &new, How::Remove).unwrap();
        assert!(
            crate::links::same(&data, &sys.link_data(&l).unwrap()),
            "{n}"
        );
        sys.remove(l, None).unwrap();
    }
    assert!(room.at("real").exists() && room.at("A").exists());
    // Who holds it.
    let t = Instant::now();
    let who = sys.holders(&home, &name("A"));
    println!(
        "holders in {:.0} ms: {who:?}",
        t.elapsed().as_secs_f64() * 1000.0
    );
    assert!(who.iter().any(|h| h.process == std::process::id()));
    assert!(sys.space(&home).unwrap() > 0);
}
