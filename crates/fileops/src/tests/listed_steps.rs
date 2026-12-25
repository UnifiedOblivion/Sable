//! A drive comes into the list while something on it is open: each step alone,
//! Windows' engine between two files, and the middle of one large file.
use super::{found::*, listed::Drive, world::*};
use crate::{guard::*, job::*, lab::*, real::Real, run::*, shell::Shell, sys::*};
use std::{fs, path::Path, sync::Arc};

/// What is open does not notice that its drive is in the list by now. So each
/// step asks for itself, and none of them does anything there.
#[test]
fn every_step_asks_for_itself() {
    let all = [
        ("a/", ""),
        ("a/mine", "mine"),
        ("b/", ""),
        ("b/read", "read"),
        ("b/write", "write"),
        ("b/dress", "dress"),
        ("b/name", "name"),
        ("b/go", "go"),
        ("b/d/x", "x"),
    ];
    let room = Room::new("listed-steps");
    files(&room, &all);
    fs::write(room.at("b/read:side"), "side").unwrap();
    junction(&room.at("b/link"), &room.at("b/d"));
    let real = Real::new(Guard::only(room.path()).unwrap());
    let list = |alone| {
        let at = room.at("b");
        real.guard.pretend(vec![Pretended { at, alone }])
    };
    let refused = |what: &str, r: Res<()>| {
        let why = r.map_err(|f| f.why());
        assert_eq!(why, Err(Why::Refused), "{what}");
    };
    for alone in [Alone::Whole, Alone::Changes] {
        list(None);
        let folder = |s: &str| real.folder(&room.at(s), Will::Change).unwrap();
        let (a, b) = (&folder("a"), &folder("b"));
        let open = |at, s: &str, how| real.open(at, &name(s), how).unwrap();
        let (read, link) = (&open(b, "read", How::Read), &open(b, "link", How::Look));
        let (write, dress) = (&open(b, "write", How::Ours), &open(b, "dress", How::Dress));
        let (named, go) = (&open(b, "name", How::Rename), open(b, "go", How::Remove));
        let mine = &open(a, "mine", How::Rename);
        let side = real.streams(read).unwrap();
        let side = side.iter().find(|s| !s.main()).unwrap();
        let data = real.link_data(link).unwrap();
        let drive = Drive::new(&room, &["b"], Some("b"));
        let before = drive.now();
        list(Some(alone));

        // Whatever changes something there.
        let new = &name("new");
        for how in [How::New, How::Dress, How::Rename, How::Remove, How::Take] {
            let at = if how == How::New { "new" } else { "write" };
            let r = real.open(b, &name(at), how);
            refused(&format!("{how:?}"), r.map(drop))
        }
        let r = real.open_stream(b, &name("read"), side, How::Take);
        refused("a stream", r.map(drop));
        refused("write", real.write(write, 0, b"other"));
        refused("reserve", real.reserve(write, 1 << 16));
        refused("flush", real.flush(write, Flush::Disk));
        refused("flush later", real.flush(write, Flush::Later));
        refused("flush names", real.flush_folder(b));
        refused("make a folder", real.make_folder(b, new));
        refused("make a link", real.make_link(b, new, true, &data));
        let day = Dress {
            attrs: None,
            written: Some(1 << 57),
            created: None,
        };
        refused("dress", real.dress(dress, day));
        refused("rename there", real.rename(named, b, new));
        refused("rename out", real.rename(named, a, new));
        refused("rename in", real.rename(mine, b, new));
        refused("swap", real.swap(named, b, &name("write")));
        let mine = &name("mine");
        refused("copy in", real.copy((a, mine), (b, new), &|_| true));
        let order = |from, to| {
            let mut said = real.shell(&[Order::Copy { from, to }], false, &|_, _| true, &|_| true);
            said.pop().unwrap().map(drop)
        };
        refused("Windows copies in", order((a, mine), (b, new)));
        let from = (b, &name("dress"));
        let rename = [Order::Rename { from, to: (b, new) }];
        let said = real.shell(&rename, false, &|_, _| true, &|_| true).pop();
        refused("Windows renames", said.unwrap().map(drop));
        refused("remove", real.remove(go, None));

        // And whatever reads, unless only changes are ruled out.
        let mut into = [0; 4];
        let out = &name("out");
        let reads: [(&str, Res<()>); 12] = [
            ("open", real.open(b, &name("d"), How::Look).map(drop)),
            ("open to read", {
                let r = real.open_stream(b, &name("read"), side, How::Read);
                r.map(drop)
            }),
            ("look", real.look(read).map(drop)),
            ("name", real.name(read).map(drop)),
            ("list", real.list(b).map(drop)),
            ("read", real.read(read, 0, &mut into).map(drop)),
            ("streams", real.streams(read).map(drop)),
            ("a link", real.link_data(link).map(drop)),
            ("by its ID", real.by_id(b, read.stamp().id).map(drop)),
            ("space", real.space(b).map(drop)),
            (
                "copy out",
                real.copy((b, &name("read")), (a, out), &|_| true),
            ),
            (
                "Windows copies out",
                order((b, &name("read")), (a, &name("out too"))),
            ),
        ];
        for (what, r) in reads {
            if alone == Alone::Whole {
                refused(what, r)
            } else {
                assert_eq!(r, Ok(()), "{what}")
            }
        }
        for out in ["a/out", "a/out too"] {
            assert_eq!(fs::remove_file(room.at(out)).is_ok(), alone != Alone::Whole);
        }
        assert_eq!(drive.now(), before);
        // Off the list again, the same handle does what it did.
        list(None);
        assert_eq!(real.write(write, 0, b"write"), Ok(()));
        assert_eq!(real.rename(named, b, &name("name")), Ok(()));
    }
}

/// The list comes while Windows' engine works through an order for several
/// files. What it has begun is whole, and nothing more is begun.
#[test]
fn windows_begins_nothing_more() {
    let five = ["1", "2", "3", "4", "5"];
    // A copy needs no turn, a rename does.
    for renames in [false, true] {
        // As soon as so many new names are there.
        for came in 0..5 {
            let room = Room::new("listed-engine");
            fs::create_dir(room.at("b")).unwrap();
            for f in five {
                fs::write(room.at(f), f).unwrap()
            }
            let real = Real::new(Guard::only(room.path()).unwrap());
            let folder = |at: &Path| real.folder(at, Will::Change).unwrap();
            let (a, b) = (folder(room.path()), folder(&room.at("b")));
            let new = |f: &str| name(&format!("{f} new"));
            let names: Vec<_> = five.iter().map(|f| (name(f), new(f))).collect();
            let order = |(old, new)| {
                let from = (&a, old);
                if renames {
                    Order::Rename {
                        from,
                        to: (&a, new),
                    }
                } else {
                    Order::Copy {
                        from,
                        to: (&b, new),
                    }
                }
            };
            let orders: Vec<_> = names.iter().map(|(old, new)| order((old, new))).collect();
            let at = if renames {
                room.path().to_owned()
            } else {
                room.at("b")
            };
            let there = {
                let new: Vec<_> = names.iter().map(|n| at.join(n.1.os())).collect();
                move || new.iter().filter(|n| n.exists()).count()
            };
            let still: Still = Arc::new(move || there() < came);
            let shell = Shell::default();
            let said = shell.run(&orders, false, &|_, _| true, &|_| true, still, &|_, _| None);
            for ((old, new), r) in names.iter().zip(&said) {
                let there = at.join(new.os()).exists();
                match r {
                    Ok(Arrived::Named(n)) => assert!(there && n == new, "{came}: {said:?}"),
                    Err(f) if f.why() == Why::Refused => assert!(!there, "{came}: {said:?}"),
                    r => panic!("{came}: {r:?} of {said:?}"),
                }
                let gone = !room.path().join(old.os()).exists();
                assert_eq!(gone, renames && there, "{came}: {said:?}");
            }
            let done = said.iter().filter(|r| r.is_ok()).count();
            // The one it was at is taken back, or comes to its end.
            assert!(done.abs_diff(came) <= 1, "{came}: {said:?}")
        }
    }
}

/// Puts a drive into the list as soon as some of a large file is written.
struct Lists<'a>(&'a Lab, Option<&'a str>);
impl Watch for Lists<'_> {
    fn progress(&self, p: Progress) {
        if !p.checking && p.bytes > 0 && p.bytes < p.all_bytes {
            self.0.list_it(self.1.map(|d| self.0.room.join(d)))
        }
    }
}
/// It stops in the middle of a large file. Half of it stays, because to remove
/// it would be a change like any other, and the journal knows of it. The job
/// goes on whole later, or it is ended and says what is left there.
#[test]
fn half_of_a_large_file() {
    let content: String = (0..1 << 20).map(|n| format!("{n:07} ")).collect();
    let all = [("a/big", &*content), ("b/", "")];
    // Written to that drive, or read from it.
    for (listed, moves, cancel) in [
        (Some("b"), false, false),
        (Some("b"), true, false),
        (Some("b"), true, true),
        (None, false, false),
        (None, true, false),
        (None, true, true),
    ] {
        let what = format!("{listed:?}, moves {moves}, cancel {cancel}");
        let (room, w) = world("listed-large", &all, two_drives);
        let ask = if moves { moved } else { copy };
        let id = begin(&w, &ask(&room, &["a/big"], "b"), replace);
        let halted = Outcome::Halted(Trouble::Never);
        let r = w.engine.run(id, &Lists(&w.lab, listed), false);
        assert_eq!(r, halted, "{what}");
        let temp = room.at("b").join(temporary(id, 0).os());
        let half = fs::read(&temp).unwrap();
        assert_ne!(half, content.as_bytes(), "{what}");
        assert!(w.engine.job(id).unwrap().state[0].stray, "{what}");
        let drive = Drive::new(&room, &["b"], listed);
        let before = drive.now();
        assert_eq!(w.engine.run(id, &Unwatched, true), halted, "{what}");
        if cancel {
            w.engine.cancel(id).unwrap();
            let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, true) else {
                panic!("{what}: it is not over")
            };
            let left = Note::Left(temporary(id, 0));
            let notes = listed.map(|_| left).into_iter().collect();
            let end = End::Cancelled;
            assert_eq!(ends, [Ended { end, notes }], "{what}");
            assert_eq!(temp.exists(), listed.is_some(), "{what}");
        }
        assert_eq!(drive.now(), before, "{what}");
        w.lab.off_the_list();
        w.repair(replace).unwrap();
        clean(&room).unwrap();
        assert!(w.engine.open_jobs().is_empty(), "{what}");
        let there = |path| read(&room, path).as_deref() == Some(&*content);
        let (source, target) = (!moves || cancel, !cancel);
        assert_eq!((there("a/big"), there("b/big")), (source, target), "{what}");
    }
}
