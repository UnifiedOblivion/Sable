//! T1, T2, T4 to T8, T12 and T19: one situation each, and what must come of
//! it.
use super::{found::begin, world::*};
use crate::{engine::Engine, guard::*, job::*, lab::*, names::*, plan::*, run::*, sys::*};
use std::{
    fs,
    os::windows::fs::{symlink_dir, symlink_file, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};

fn skip(q: &Question) -> Answer {
    *[Answer::Skip, Answer::Again]
        .iter()
        .find(|a| q.answers.contains(a))
        .unwrap()
}
/// A room with these files and an engine over it.
fn world(what: &str, all: &[(&str, &str)], rules: fn(&Room) -> Rules) -> (Room, World) {
    let room = Room::new(what);
    files(&room, all);
    let world = World::new(&room, rules(&room)).unwrap();
    (room, world)
}
fn ends(report: &Report) -> Vec<End> {
    report.ends.iter().map(|e| e.end.clone()).collect()
}
/// What a target of a job says, by the path the user knows.
fn failed(why: Trouble) -> Vec<End> {
    vec![End::Failed(why)]
}

// --- T1 ------------------------------------------------------------------

/// Empty files, empty folders and paths of 474 letters, there and back.
#[test]
fn t1_empty_and_long() {
    for rules in [plain_rules, two_drives] {
        let (room, w) = world(
            "t1",
            &[("a/empty.txt", ""), ("a/none/", ""), ("b/", "")],
            rules,
        );
        let mut deep = room.at("a");
        while deep.as_os_str().len() < 420 {
            deep.push("a folder with a rather long name");
        }
        fs::create_dir_all(verbatim(&deep).unwrap()).unwrap();
        deep.push(format!("{}.txt", "x".repeat(470 - deep.as_os_str().len())));
        assert!(deep.as_os_str().len() >= 474);
        fs::write(verbatim(&deep).unwrap(), b"deep").unwrap();
        let before = seen(&room);
        let copied = w
            .job(&Ask::Copy(vec![room.at("a")], room.at("b"), false), replace)
            .unwrap();
        assert!(copied.all_done(), "{copied:#?}");
        let (one, two) = (tree(&room.at("a")), tree(&room.at("b/a")));
        assert!(one == two && one.len() > 10);
        assert!(w.turn(copied.id, Kind::Undo).unwrap().all_done());
        assert_eq!(seen(&room), before);
        let moved = w
            .job(&Ask::Move(vec![room.at("a")], room.at("b")), replace)
            .unwrap();
        assert!(moved.all_done(), "{moved:#?}");
        assert_eq!(tree(&room.at("b/a")), one);
        assert!(!room.at("a").exists());
        assert!(w.turn(moved.id, Kind::Undo).unwrap().all_done());
        assert_eq!(seen(&room), before);
        // A path like this does not fit into the bin, so it is asked.
        let gone = w.job(&Ask::Delete(vec![room.at("a")]), replace).unwrap();
        assert!(gone.all_done() && !room.at("a").exists());
    }
}
/// 10,000 small files and one of a gigabyte, compared byte by byte.
#[test]
#[ignore = "takes a minute and three gigabytes"]
fn t1_many_and_large() {
    for (count, large) in [(10_000u32, 0u64), (0, 1 << 30)] {
        let room = Room::new("t1-many");
        fs::create_dir_all(room.at("b")).unwrap();
        for n in 0..count {
            let dir = room.at(&format!("a/{}", n / 500));
            if n % 500 == 0 {
                fs::create_dir_all(&dir).unwrap()
            }
            fs::write(
                dir.join(format!("{n}.txt")),
                vec![n as u8; (n * 7 % 20_000) as usize],
            )
            .unwrap()
        }
        if large > 0 {
            fs::create_dir_all(room.at("a")).unwrap();
            let part: Vec<u8> = (0..1u32 << 20)
                .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8)
                .collect();
            let mut f = fs::File::create(room.at("a/large.bin")).unwrap();
            for n in 0..large >> 20 {
                use std::io::Write;
                f.write_all(&n.to_le_bytes()).unwrap();
                f.write_all(&part[8..]).unwrap();
            }
        }
        let w = World::new(
            &room,
            Rules {
                threads: 4,
                quick: false,
                ..two_drives(&room)
            },
        )
        .unwrap();
        let copied = w
            .job(&Ask::Copy(vec![room.at("a")], room.at("b"), false), replace)
            .unwrap();
        assert!(copied.all_done());
        same_files(&room.at("a"), &room.at("b/a"));
        assert!(w.turn(copied.id, Kind::Undo).unwrap().all_done());
        assert!(!room.at("b/a").exists());
        let sums = sums(&room.at("a"));
        let moved = w
            .job(&Ask::Move(vec![room.at("a")], room.at("b")), replace)
            .unwrap();
        assert!(moved.all_done() && !room.at("a").exists());
        assert_eq!(self::sums(&room.at("b/a")), sums);
        clean(&room).unwrap();
        println!("{count} files and {large} bytes: the same after a copy and a move");
    }
}
/// Every file below, by its hash.
fn sums(at: &Path) -> std::collections::BTreeMap<PathBuf, [u8; 32]> {
    fn walk(
        sys: &dyn Sys,
        base: &Path,
        at: &Path,
        out: &mut std::collections::BTreeMap<PathBuf, [u8; 32]>,
    ) {
        let folder = sys.folder(at, Will::Read).unwrap();
        for e in sys.list(&folder).unwrap() {
            let path = at.join(e.name.os());
            if e.look.folder() {
                walk(sys, base, &path, out)
            } else {
                let file = sys.open(&folder, &e.name, How::Read).unwrap();
                out.insert(
                    path.strip_prefix(base).unwrap().to_owned(),
                    crate::prove::hash(sys, &file).unwrap(),
                );
            }
        }
    }
    let sys = crate::Real::new(Guard::only(at).unwrap());
    let mut out = Default::default();
    walk(&sys, at, at, &mut out);
    out
}
fn same_files(a: &Path, b: &Path) {
    assert_eq!(sums(a), sums(b))
}

// --- T2 ------------------------------------------------------------------

/// Every kind of clash, on every way, with every answer.
#[test]
fn t2_every_clash_and_every_answer() {
    type Files = &'static [(&'static str, &'static str)];
    let clashes: [(&str, Files, bool); 7] = [
        ("file on file", &[("a/x", "new"), ("b/x", "old")], true),
        (
            "file on a read-only one",
            &[("a/x", "new"), ("b/x", "!old")],
            true,
        ),
        (
            "a read-only file on file",
            &[("a/x", "!new"), ("b/x", "old")],
            true,
        ),
        (
            "file on folder",
            &[("a/x", "new"), ("b/x/in", "old")],
            false,
        ),
        (
            "folder on file",
            &[("a/x/in", "new"), ("b/x", "old")],
            false,
        ),
        (
            "folder on folder",
            &[
                ("a/x/in", "new"),
                ("a/x/more", "more"),
                ("b/x/in", "old"),
                ("b/x/other", "other"),
            ],
            true,
        ),
        ("another case", &[("a/X", "new"), ("b/x", "old")], true),
    ];
    let mut count = 0;
    for (what, all, replaces) in clashes {
        for (rules, moving) in [
            (plain_rules as fn(&Room) -> Rules, false),
            (plain_rules, true),
            (two_drives, true),
            (two_drives, false),
        ] {
            for answer in [replace as fn(&Question) -> Answer, both, skip] {
                let (room, w) = world("t2", all, rules);
                let (first, from) = (
                    seen(&room),
                    vec![room.at(if what == "another case" { "a/X" } else { "a/x" })],
                );
                let ask = if moving {
                    Ask::Move(from, room.at("b"))
                } else {
                    Ask::Copy(from, room.at("b"), false)
                };
                let case = format!(
                    "{what}, moving {moving}, {:?}",
                    answer(&w.engine.plan(1, &ask).questions[0])
                );
                // Looking changes nothing, and neither does closing the window.
                let draft = w.engine.plan(1, &ask);
                assert_eq!(draft.questions.len(), 1, "{case}");
                assert_eq!(
                    draft.questions[0].answers.contains(&Answer::Replace),
                    replaces,
                    "{case}"
                );
                assert_eq!(seen(&room), first, "{case}");
                let r = w.job(&ask, answer).unwrap();
                nothing_lost(&[], &room, &contents(&first))
                    .unwrap_or_else(|e| panic!("{case}: {e}"));
                clean(&room).unwrap();
                let now = seen(&room);
                let picked = answer(&draft.questions[0]);
                let bin = w.lab.in_bin();
                match picked {
                    Answer::Skip => {
                        // Only what was asked about stays.
                        assert!(
                            now.iter()
                                .filter(|(k, _)| k.starts_with("b/"))
                                .all(|(k, v)| k.ends_with("more") || first.get(k) == Some(v)),
                            "{case}: {now:#?}"
                        );
                        assert!(
                            r.not.iter().any(|n| n.1.end == End::Skipped),
                            "{case}: {r:#?}"
                        );
                    }
                    Answer::Replace => {
                        // The old file is in the bin, and it says where from.
                        assert_eq!(bin.len(), 1, "{case}");
                        assert!(
                            Path::new(bin.keys().next().unwrap()).starts_with(room.at("b")),
                            "{case}"
                        );
                    }
                    _ => assert!(bin.is_empty(), "{case}"),
                }
                let first = &first;
                if !r.ends.is_empty() {
                    assert!(
                        w.turn(r.id, Kind::Undo)
                            .unwrap_or_else(|e| panic!("{case}: {e:?}"))
                            .all_done(),
                        "{case}"
                    );
                    assert_eq!(shown(&seen(&room)), shown(first), "{case}");
                }
                count += 1;
            }
        }
    }
    println!("{count} clashes");
}
/// Two sources with one name, and the same file twice.
#[test]
fn t2_two_sources_with_one_name() {
    let (room, w) = world(
        "t2-twin",
        &[("a/x", "one"), ("c/x", "two"), ("b/", "")],
        plain_rules,
    );
    let r = w
        .job(
            &Ask::Copy(
                vec![room.at("a/x"), room.at("c/x"), room.at("a/x")],
                room.at("b"),
                false,
            ),
            both,
        )
        .unwrap();
    assert!(r.all_done());
    assert_eq!(
        r.not.iter().map(|n| n.1.end.clone()).collect::<Vec<_>>(),
        [End::Nothing]
    );
    assert_eq!(shown(&tree(&room.at("b"))), ["x=one", "x (2)=two"]);
    // What lies inside of another source goes with it, by whichever way.
    let (room, w) = world("t2-in", &[("a/d/in/y", "y"), ("b/", "")], plain_rules);
    junction(&room.at("way"), &room.at("a"));
    let r = w
        .job(
            &Ask::Move(
                vec![
                    room.at("a/D/in/y"),
                    room.at("a/d"),
                    room.at("way/d/in"),
                    room.at("a/D"),
                ],
                room.at("b"),
            ),
            both,
        )
        .unwrap();
    assert!(
        r.all_done() && r.ends.len() == 1 && r.not.iter().all(|n| n.1.end == End::Nothing),
        "{r:#?}"
    );
    assert_eq!(shown(&tree(&room.at("b"))), ["d/", "d/in/", "d/in/y=y"]);
}
/// A name that another item of the same job gives up is free. Its file goes
/// where it was to go, and not to the bin.
#[test]
fn t2_a_name_that_is_given_up() {
    let all = [("a/d/d/o", "inner"), ("a/d/o", "outer")];
    let (room, w) = world("t2-given", &all, plain_rules);
    let first = seen(&room);
    let ask = Ask::Move(vec![room.at("a/d/d"), room.at("a/d/o")], room.at("a"));
    assert!(w.engine.plan(1, &ask).questions.is_empty());
    let r = w.job(&ask, replace).unwrap();
    assert!(r.all_done(), "{r:#?}");
    let after = ["a/", "a/d/", "a/d/o=inner", "a/o=outer"];
    assert_eq!(shown(&seen(&room)), after);
    assert!(w.lab.in_bin().is_empty());
    assert!(w.turn(r.id, Kind::Undo).unwrap().all_done());
    assert_eq!(seen(&room), first);
    // The other one stays, because the user leaves it out: a late clash.
    let (room, w) = world("t2-kept", &[all[0], all[1], ("a/o", "taken")], plain_rules);
    let ask = Ask::Move(vec![room.at("a/d/d"), room.at("a/d/o")], room.at("a"));
    assert_eq!(w.engine.plan(1, &ask).questions.len(), 1);
    let r = w.job(&ask, skip).unwrap();
    assert_eq!((r.asked.len(), ends(&r)[0].clone()), (1, End::Skipped));
    let after = [
        "a/",
        "a/d/",
        "a/d/d/",
        "a/d/d/o=inner",
        "a/d/o=outer",
        "a/o=taken",
    ];
    assert_eq!(shown(&seen(&room)), after);
}
/// One item of a job copies a file that another one replaces. The copy is of
/// the file that was there, however large each of them is, and when it fails,
/// that file stays.
#[test]
fn t2_a_file_that_is_copied_and_replaced() {
    let large = |c: &str| c.repeat((3 << 20) / c.len());
    for (inner, outer) in [(false, false), (false, true), (true, false), (true, true)] {
        let size = |big: bool, c: &str| if big { large(c) } else { c.to_owned() };
        let (inner, outer) = (size(inner, "inner"), size(outer, "outer"));
        let room = Room::new("t2-both");
        files(&room, &[("a/d/d/o", &inner), ("a/d/o", &outer)]);
        let ask = |r: &Room| Ask::Copy(vec![r.at("a/d/d"), r.at("a/d/o")], r.at("a"), false);
        // The copy of the outer one fails first: it is not replaced either.
        let rules = Rules {
            always: vec![(Call::Copy, r"a\d\o".into(), 5)],
            ..no_bin(&room)
        };
        let w = World::new(&room, rules).unwrap();
        let first = seen(&room);
        let r = w.job(&ask(&room), replace).unwrap();
        let mut ends = ends(&r);
        ends.sort_by_key(|e| *e != End::Failed(Trouble::Needed));
        assert_eq!(ends.len(), 2);
        assert_eq!(ends[0], End::Failed(Trouble::Needed));
        assert!(matches!(ends[1], End::Failed(_)));
        assert!(seen(&room) == first, "something has changed");
        clean(&room).unwrap();
        drop(w);
        let w = World::new(&room, no_bin(&room)).unwrap();
        let r = w.job(&ask(&room), replace).unwrap();
        assert!(r.all_done() && r.asked.is_empty(), "{r:#?}");
        let read = |s: &str| fs::read_to_string(room.at(s)).unwrap();
        assert!(read("a/d/d/o") == inner && read("a/d/o") == inner);
        assert!(read("a/o") == outer, "a copy of what replaced it");
    }
}
/// The same, and the user is asked about the copy: it would not be encrypted.
/// As long as they have not said, nothing has that file but itself.
#[test]
fn t2_a_file_that_is_asked_about_is_not_replaced() {
    for answer in [Answer::Yes, Answer::Skip] {
        let room = Room::new("t2-asked");
        files(&room, &[("a/d/d/O", "inner"), ("a/d/o", "outer")]);
        let rules = Rules {
            marks: vec![(room.at("a/d/o"), 0x4000, 0)],
            ..no_bin(&room)
        };
        let w = World::new(&room, rules).unwrap();
        let ask = Ask::Copy(
            vec![room.at("a/d/d"), room.at("a/d/o")],
            room.at("a"),
            false,
        );
        let id = begin(&w, &ask, replace);
        let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
            panic!("nothing is asked")
        };
        assert_eq!((q.len(), &q[0].clash), (1, &Clash::Encryption));
        let read = |s: &str| fs::read_to_string(room.at(s)).ok();
        assert_eq!(read("a/d/o").as_deref(), Some("outer"));
        w.engine.answer(id, &[(q[0].id, answer)]).unwrap();
        let r = w.engine.run(id, &Unwatched, false);
        assert!(matches!(r, Outcome::Settled(_)), "{r:?}");
        let copied = (answer == Answer::Yes).then_some("outer");
        assert_eq!(read("a/o").as_deref(), copied);
        assert_eq!(read("a/d/o").as_deref(), Some("inner"));
        clean(&room).unwrap()
    }
}
/// The new file goes when the old one is in the bin already. Nothing is
/// replaced then, and the old one returns.
#[test]
fn t2_a_new_file_that_never_comes() {
    let room = Room::new("t2-never");
    files(&room, &[("a/x", "new"), ("b/x", "old")]);
    let (at, binned) = (room.at("a/x"), std::sync::atomic::AtomicBool::new(false));
    let hook: Hook = Box::new(move |_, call, _| {
        use std::sync::atomic::Ordering::*;
        if binned.swap(call == Call::Shell || binned.load(SeqCst), SeqCst) {
            let _ = fs::remove_file(&at);
        }
    });
    let rules = Rules {
        hook: Some(hook),
        ..Rules::default()
    };
    let w = World::new(&room, rules).unwrap();
    let r = w
        .job(&Ask::Move(vec![room.at("a/x")], room.at("b")), replace)
        .unwrap();
    assert_eq!(ends(&r), failed(Trouble::Missing));
    assert_eq!(shown(&seen(&room)), ["a/", "b/", "b/x=old"]);
    assert!(w.lab.in_bin().is_empty() && w.engine.open_jobs().is_empty());
}
/// Into itself, onto itself, and beside itself.
#[test]
fn t2_itself() {
    let (room, w) = world("t2-self", &[("a/x", "one"), ("a/d/in/y", "y")], plain_rules);
    let first = seen(&room);
    for ask in [
        Ask::Copy(vec![room.at("a/d")], room.at("a/d/in"), false),
        Ask::Move(vec![room.at("a/d")], room.at("a/d")),
    ] {
        let r = w.job(&ask, both).unwrap();
        assert_eq!(r.not[0].1.end, End::Failed(Trouble::Itself), "{r:#?}");
    }
    for ask in [
        Ask::Copy(vec![room.at("a/x")], room.at("a"), false),
        Ask::Move(vec![room.at("a/x"), room.at("a/d")], room.at("a")),
    ] {
        let r = w.job(&ask, both).unwrap();
        assert!(
            r.ends.is_empty() && r.not.iter().all(|n| n.1.end == End::Nothing),
            "{r:#?}"
        );
    }
    assert_eq!(seen(&room), first);
    let r = w
        .job(
            &Ask::Copy(vec![room.at("a/x"), room.at("a/d")], room.at("a"), true),
            both,
        )
        .unwrap();
    assert!(r.all_done() && r.asked.is_empty());
    assert_eq!(
        shown(&seen(&room)),
        [
            "a/",
            "a/d (2)/",
            "a/d (2)/in/",
            "a/d (2)/in/y=y",
            "a/d/",
            "a/d/in/",
            "a/d/in/y=y",
            "a/x=one",
            "a/x (2)=one"
        ]
    );
}

// --- T4 ------------------------------------------------------------------

/// The file with the name is touched, and its neighbour with nearly the same
/// name is not.
#[test]
fn t4_names() {
    let long = "x".repeat(255);
    let names = [
        "dot.",
        "space ",
        " before",
        "CON",
        "nul.txt",
        &long,
        "\u{1f600}.txt",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd}.txt",
        "e\u{301}.txt",
    ];
    let near = [
        "dot",
        "space",
        "before",
        "CON.x",
        "nul.x",
        &long[1..],
        "\u{1f601}.txt",
        "\u{5e9}\u{5dc}\u{5d5}.txt",
        "\u{e9}.txt",
    ];
    for (n, m) in names.iter().zip(near) {
        for rules in [plain_rules, two_drives] {
            let room = Room::new("t4");
            for d in ["a", "b"] {
                fs::create_dir(room.at(d)).unwrap();
            }
            let at = |d: &str, n: &str| verbatim(&room.at("x")).unwrap().with_file_name(d).join(n);
            let has = |d: &str, n: &str| fs::read_to_string(at(d, n)).ok();
            fs::write(at("a", n), b"this one").unwrap();
            fs::write(at("a", m), b"its neighbour").unwrap();
            fs::write(at("b", m), b"another").unwrap();
            let w = World::new(&room, rules(&room)).unwrap();
            let alone = || {
                assert!(
                    has("a", m).as_deref() == Some("its neighbour")
                        && has("b", m).as_deref() == Some("another"),
                    "{n:?}"
                )
            };
            let r = w
                .job(&Ask::Copy(vec![at("a", n)], room.at("b"), false), replace)
                .unwrap();
            assert!(r.all_done() && !r.ends.is_empty(), "{n:?}: {r:#?}");
            assert_eq!(has("b", n).as_deref(), Some("this one"), "{n:?}");
            alone();
            assert!(w.turn(r.id, Kind::Undo).unwrap().all_done());
            assert!(has("b", n).is_none() && has("a", n).is_some(), "{n:?}");
            alone();
            let r = w
                .job(&Ask::Move(vec![at("a", n)], room.at("b")), replace)
                .unwrap();
            assert!(
                r.all_done() && has("b", n).is_some() && has("a", n).is_none(),
                "{n:?}: {r:#?}"
            );
            alone();
            let r = w
                .job(&Ask::Rename(vec![(at("b", n), name("good.txt"))]), replace)
                .unwrap();
            assert!(
                r.all_done() && has("b", "good.txt").is_some() && has("b", n).is_none(),
                "{n:?}: {r:#?}"
            );
            alone();
            assert!(w.turn(r.id, Kind::Undo).unwrap().all_done());
            // The bin takes it or it is asked, and then this one goes.
            let r = w.job(&Ask::Recycle(vec![at("b", n)]), replace).unwrap();
            assert!(r.all_done() && has("b", n).is_none(), "{n:?}: {r:#?}");
            alone();
        }
    }
}
/// Names from a window or another program that are not a name.
#[test]
fn t4_names_that_are_none() {
    let (room, w) = world("t4-bad", &[("a/x", "x"), ("b/y", "y")], plain_rules);
    let first = seen(&room);
    for bad in [
        "..", ".", "", "a/b", "a\\b", "a:b", "x.", "x ", "CON", "a\0b", "a*b",
    ] {
        let units: Vec<u16> = bad.encode_utf16().collect();
        let Some(n) = Name::known(&units) else {
            continue;
        };
        let r = w
            .job(&Ask::Rename(vec![(room.at("a/x"), n)]), replace)
            .unwrap();
        assert!(
            r.ends.is_empty() && r.not[0].1.end == End::Failed(Trouble::BadName),
            "{bad:?}: {r:#?}"
        );
    }
    for bad in [r"a\..\b\y", r"a\x:side", "", r"\\?\", r"a\nothing"] {
        let r = w.job(&Ask::Delete(vec![room.path().join(bad)]), replace);
        assert!(
            r.as_ref().is_ok_and(|r| r.ends.is_empty()),
            "{bad:?}: {r:#?}"
        );
    }
    assert_eq!(seen(&room), first);
}
/// `readme` and `README` in one folder, where Windows allows it.
#[test]
fn t4_twins_that_differ_in_case() {
    let (room, _) = world(
        "t4-case",
        &[("a/", ""), ("b/", ""), ("c/readme", "theirs")],
        plain_rules,
    );
    let on = |d: &str| {
        Command::new("fsutil")
            .args(["file", "setCaseSensitiveInfo"])
            .arg(room.at(d))
            .arg("enable")
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !(on("a") && on("b")) {
        println!("not run: Windows does not make a folder case-sensitive here");
        return;
    }
    files(&room, &[("a/readme", "small"), ("a/README", "large")]);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let r = w
        .job(
            &Ask::Copy(
                vec![room.at("a/readme"), room.at("a/README")],
                room.at("b"),
                false,
            ),
            both,
        )
        .unwrap();
    assert!(r.all_done() && r.not.is_empty(), "{r:#?}");
    assert_eq!(
        shown(&tree(&room.at("b"))),
        ["README=large", "readme=small"]
    );
    // Into a folder that takes both for one name.
    let r = w
        .job(
            &Ask::Copy(
                vec![room.at("a/readme"), room.at("a/README")],
                room.at("c"),
                false,
            ),
            both,
        )
        .unwrap();
    assert!(r.all_done());
    assert_eq!(
        contents(&tree(&room.at("c"))),
        ["theirs", "small", "large"].map(String::from).into()
    );
    let r = w
        .job(&Ask::Delete(vec![room.at("a/README")]), replace)
        .unwrap();
    assert!(r.all_done());
    assert_eq!(shown(&tree(&room.at("a"))), ["readme=small"]);
}

// --- T5 ------------------------------------------------------------------

/// Junctions, links, a link to its own parent and hard links. Nothing outside
/// of the tree changes, and it ends.
#[test]
fn t5_links() {
    for rules in [plain_rules, two_drives] {
        for what in ["copy", "move", "bin", "for good"] {
            let all = [
                ("a/t/f", "f"),
                ("a/t/d/g", "g"),
                ("out/keep", "keep"),
                ("out/d/deep", "deep"),
                ("b/", ""),
            ];
            let (room, w) = world("t5", &all, rules);
            junction(&room.at("a/t/away"), &room.at("out"));
            junction(&room.at("a/t/self"), &room.at("a/t"));
            symlink_file(room.at("out/keep"), room.at("a/t/link")).unwrap();
            symlink_dir(r"..\..\out\d", room.at("a/t/dir")).unwrap();
            fs::hard_link(room.at("a/t/f"), room.at("a/t/hard")).unwrap();
            fs::hard_link(room.at("out/keep"), room.at("a/t/second")).unwrap();
            let (first, out) = (tree(&room.at("a/t")), tree(&room.at("out")));
            let links = first.values().filter(|v| v.starts_with("-> ")).count();
            assert_eq!(links, 4);
            let from = vec![room.at("a/t")];
            let ask = match what {
                "copy" => Ask::Copy(from, room.at("b"), false),
                "move" => Ask::Move(from, room.at("b")),
                "bin" => Ask::Recycle(from),
                _ => Ask::Delete(from),
            };
            let r = w.job(&ask, replace).unwrap();
            assert!(r.all_done() && r.not.is_empty(), "{what}: {r:#?}");
            assert_eq!(tree(&room.at("out")), out, "{what}");
            if what == "copy" || what == "move" {
                assert_eq!(tree(&room.at("b/t")), first, "{what}");
            }
            assert_eq!(room.at("a/t").exists(), what == "copy");
            if what != "for good" {
                assert!(w.turn(r.id, Kind::Undo).unwrap().all_done(), "{what}");
                assert_eq!(tree(&room.at("a/t")), first, "{what}");
                assert_eq!(tree(&room.at("out")), out, "{what}");
            }
        }
    }
}
/// A link that this user may not make stays where it is, and is reported.
#[test]
fn t5_a_link_that_cannot_be_made() {
    let (room, w) = world(
        "t5-no",
        &[("a/t/f", "f"), ("out/keep", "keep"), ("b/", "")],
        |r| Rules {
            links: false,
            ..two_drives(r)
        },
    );
    symlink_file(room.at("out/keep"), room.at("a/t/link")).unwrap();
    junction(&room.at("a/t/away"), &room.at("out"));
    let r = w
        .job(&Ask::Move(vec![room.at("a/t")], room.at("b")), replace)
        .unwrap();
    assert_eq!(
        r.not,
        [(
            room.at(r"a\t\link"),
            Ended {
                end: End::Failed(Trouble::Link),
                notes: vec![]
            }
        )]
    );
    assert_eq!(
        shown(&tree(&room.at("a"))).len(),
        2,
        "the folder and the link are still there"
    );
    assert!(room.at("b/t/away").exists() && room.at("b/t/f").exists());
    assert_eq!(fs::read_to_string(room.at("out/keep")).unwrap(), "keep");
}

// --- T6 ------------------------------------------------------------------

/// No bin, a bin that is too small, and one that is emptied before Undo.
#[test]
fn t6_the_bin() {
    let all = [
        ("a/one", "one"),
        ("a/two", "two and more"),
        ("b/one", "old one"),
    ];
    let small = |_: &Room| Rules {
        bin: BinIs::Pretend(10),
        ..Rules::default()
    };
    let stick = |r: &Room| Rules {
        volumes: vec![(r.at("a"), drive(4, Fs::ExFat))],
        ..Rules::default()
    };
    let off = |_: &Room| Rules {
        bin: BinIs::Off,
        ..Rules::default()
    };
    for rules in [small as fn(&Room) -> Rules, stick, off] {
        let (room, w) = world("t6", &all, rules);
        let first = seen(&room);
        let ask = Ask::Recycle(vec![room.at("a/one"), room.at("a/two")]);
        // Both do not fit together, though each might alone.
        let q = w.engine.plan(1, &ask).questions;
        assert!(
            q.len() == 2
                && q.iter()
                    .all(|q| q.clash == Clash::NoBin && q.answers == [Answer::Yes, Answer::Skip]),
            "{q:#?}"
        );
        let r = w.job(&ask, skip).unwrap();
        assert!(r.ends.is_empty());
        assert_eq!(seen(&room), first, "nothing goes without a yes");
        // Replacing says so too.
        let small = matches!(
            w.engine
                .plan(1, &Ask::Copy(vec![room.at("a/one")], room.at("b"), false))
                .questions[0]
                .clash,
            Clash::Taken(_, _, _, true)
        );
        assert_eq!(small, rules(&room).bin != BinIs::Off);
        let r = w.job(&ask, replace).unwrap();
        assert!(r.all_done() && w.lab.in_bin().is_empty(), "{r:#?}");
        assert_eq!(shown(&seen(&room)), ["a/", "b/", "b/one=old one"]);
        assert!(!w.engine.past()[0].can);
    }
}
#[test]
fn t6_a_bin_emptied_before_undo() {
    let (room, w) = world(
        "t6-empty",
        &[("a/one", "one"), ("a/two", "two"), ("b/one", "old one")],
        plain_rules,
    );
    let copied = w
        .job(
            &Ask::Copy(vec![room.at("a/one")], room.at("b"), false),
            replace,
        )
        .unwrap();
    let binned = w
        .job(
            &Ask::Recycle(vec![room.at("a/one"), room.at("a/two")]),
            replace,
        )
        .unwrap();
    let bin = w.lab.in_bin();
    assert_eq!(bin.len(), 3);
    let (was, place) = bin.iter().find(|b| b.0.ends_with(r"a\two")).unwrap();
    fs::remove_file(place).unwrap();
    let first = seen(&room);
    let why = w.turn(binned.id, Kind::Undo).unwrap_err();
    assert_eq!(why, [(PathBuf::from(was), Trouble::NotInBin)]);
    assert_eq!(seen(&room), first, "all of it or nothing");
    fs::remove_file(bin.iter().find(|b| b.0.ends_with(r"b\one")).unwrap().1).unwrap();
    let why = w.turn(copied.id, Kind::Undo).unwrap_err();
    assert_eq!(why, [(room.at(r"b\one"), Trouble::NotInBin)]);
    assert_eq!(seen(&room), first);
}
/// The bin says no only when it is asked: what it does not take stays, and
/// the old file of a Replace is asked about again.
#[test]
fn t6_a_bin_that_refuses_late() {
    let (room, w) = world(
        "t6-late",
        &[("a/one", "one"), ("b/one", "old one")],
        plain_rules,
    );
    let first = seen(&room);
    let ask = Ask::Copy(vec![room.at("a/one")], room.at("b"), false);
    let mut draft = w.engine.plan(1, &ask);
    draft.answer(&*w.lab, &[(0, Answer::Replace)]);
    let (id, _) = w.engine.begin(draft).unwrap();
    drop(w);
    let w = World::new(
        &room,
        Rules {
            bin: BinIs::Off,
            ..Rules::default()
        },
    )
    .unwrap();
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, true) else {
        panic!()
    };
    assert_eq!(
        (q[0].clash.clone(), q[0].answers.len()),
        (Clash::Taken(7, q[0].written(), false, false), 3)
    );
    w.engine.answer(id, &[(0, Answer::Skip)]).unwrap();
    let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) else {
        panic!()
    };
    assert_eq!(ends[0].end, End::Skipped);
    assert_eq!(seen(&room), first);
    clean(&room).unwrap();
}
impl Question {
    fn written(&self) -> u64 {
        if let Clash::Taken(_, written, ..) = self.clash {
            written
        } else {
            0
        }
    }
}

// --- T7 ------------------------------------------------------------------

/// Undo after an edit, after the name was used again, after the original went,
/// after a restart, and with a folder that was there before.
#[test]
fn t7_undo_when_something_has_changed() {
    let all = [
        ("a/one", "one"),
        ("a/d/in", "in"),
        ("b/one", "old one"),
        ("b/empty/", ""),
    ];
    let start = |ask: fn(&Room) -> Ask| {
        let (room, w) = world("t7", &all, plain_rules);
        let r = w.job(&ask(&room), replace).unwrap();
        assert!(r.all_done());
        (room, w, r.id)
    };
    let copy = |r: &Room| Ask::Copy(vec![r.at("a/one"), r.at("a/d")], r.at("b"), false);
    let refused = |room: &Room, w: &World, id: JobId, why: Trouble| {
        let first = seen(room);
        let said = w.turn(id, Kind::Undo).unwrap_err();
        assert!(said.iter().any(|s| s.1 == why), "{said:?}");
        assert_eq!(seen(room), first, "nothing changed");
    };
    // The copy was edited: it is the user's now.
    let (room, w, id) = start(copy);
    fs::write(room.at("b/one"), b"edited").unwrap();
    refused(&room, &w, id, Trouble::Changed);
    // The original was edited: the copy is the only one of its kind. To the
    // bin, and the old file returns.
    let (room, w, id) = start(copy);
    fs::write(room.at("a/one"), b"edited").unwrap();
    let r = w.turn(id, Kind::Undo).unwrap();
    assert!(
        r.all_done() && r.ends.iter().any(|e| e.notes == [Note::Binned]),
        "{r:#?}"
    );
    assert_eq!(
        shown(&seen(&room)),
        [
            "a/",
            "a/d/",
            "a/d/in=in",
            "a/one=edited",
            "b/",
            "b/empty/",
            "b/one=old one"
        ]
    );
    nothing_lost(
        &[],
        &room,
        &["one", "old one", "in", "edited"].map(String::from).into(),
    )
    .unwrap();
    // The original is gone.
    let (room, w, id) = start(copy);
    fs::remove_file(room.at("a/one")).unwrap();
    assert!(w.turn(id, Kind::Undo).unwrap().all_done());
    nothing_lost(
        &[],
        &room,
        &["one", "old one", "in"].map(String::from).into(),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(room.at("b/one")).unwrap(), "old one");
    // And that can be done again.
    let r = w.turn(id, Kind::Redo).unwrap();
    assert!(r.all_done(), "{r:#?}");
    assert_eq!(fs::read_to_string(room.at("b/one")).unwrap(), "one");
    assert!(w.turn(id, Kind::Undo).unwrap().all_done());
    assert_eq!(fs::read_to_string(room.at("b/one")).unwrap(), "old one");
    // The old name is in use again.
    let (room, w, id) = start(|r| Ask::Move(vec![r.at("a/one"), r.at("a/d")], r.at("b")));
    fs::write(room.at("a/one"), b"somebody's").unwrap();
    refused(&room, &w, id, Trouble::Taken);
    fs::remove_file(room.at("a/one")).unwrap();
    // After a restart, with a file that came into the folder since.
    fs::write(room.at("b/d/mine"), b"mine").unwrap();
    drop(w);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    assert!(w.turn(id, Kind::Undo).unwrap().all_done());
    assert_eq!(
        shown(&seen(&room)),
        [
            "a/",
            "a/d/",
            "a/d/in=in",
            "a/d/mine=mine",
            "a/one=one",
            "b/",
            "b/empty/",
            "b/one=old one"
        ]
    );
    // A copy into a folder: what came into it since keeps it there.
    let (room, w, id) = start(copy);
    fs::write(room.at("b/d/mine"), b"mine").unwrap();
    let r = w.turn(id, Kind::Undo).unwrap();
    assert!(
        r.ends
            .iter()
            .any(|e| e.notes == [Note::Stays(Trouble::NotEmpty)]),
        "{r:#?}"
    );
    assert_eq!(
        shown(&seen(&room)),
        [
            "a/",
            "a/d/",
            "a/d/in=in",
            "a/one=one",
            "b/",
            "b/d/",
            "b/d/mine=mine",
            "b/empty/",
            "b/one=old one"
        ]
    );
}
/// Only the last fifty can be taken back, and a list says which.
#[test]
fn t7_the_last_fifty() {
    let (room, w) = world("t7-fifty", &[("a/", "")], plain_rules);
    let ids: Vec<_> = (0..60)
        .map(|_| {
            w.job(&Ask::NewFolder(room.at("a"), name("n")), replace)
                .unwrap()
                .id
        })
        .collect();
    let past = w.engine.past();
    assert_eq!(past.len(), 50);
    assert_eq!((past[0].id, past[49].id), (ids[59], ids[10]));
    assert!(w.turn(ids[0], Kind::Undo).is_err());
    drop(w);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    assert!(w.turn(ids[59], Kind::Undo).unwrap().all_done());
    assert!(!room.at("a/n (60)").exists() && room.at("a/n (59)").exists());
}

// --- T8 ------------------------------------------------------------------

/// A file that somebody holds. Who it is, no half a file, the source kept.
#[test]
fn t8_held_by_somebody() {
    let rules = |r: &Room| Rules {
        quick: false,
        ..two_drives(r)
    };
    let all = [
        ("a/one", "one"),
        ("a/two", "two"),
        ("b/one", "old one"),
        ("a/d/in", "in"),
    ];
    let (room, w) = world("t8", &all, rules);
    let first = seen(&room);
    let hold = |path: &str, share: u32| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(share)
            .open(room.at(path))
            .unwrap()
    };
    let us = |t: &End| matches!(t, End::Failed(Trouble::Busy(who)) if who.iter().any(|h| h.process == std::process::id()));
    // Nobody else may even read it.
    let held = hold("a/one", 0);
    for ask in [
        Ask::Copy(vec![room.at("a/one")], room.at("b"), false),
        Ask::Move(vec![room.at("a/one")], room.at("b")),
    ] {
        let r = w.job(&ask, replace).unwrap();
        assert!(us(&r.ends[0].end), "{r:#?}");
    }
    drop(held);
    // It may be read and not removed: a move leaves it, a copy goes on.
    let held = hold("a/two", 1);
    let r = w
        .job(&Ask::Move(vec![room.at("a/two")], room.at("b")), replace)
        .unwrap();
    assert!(us(&r.ends[0].end), "{r:#?}");
    let r = w
        .job(&Ask::Recycle(vec![room.at("a/two")]), replace)
        .unwrap();
    assert!(us(&r.ends[0].end), "{r:#?}");
    let r = w
        .job(&Ask::Delete(vec![room.at("a/two")]), replace)
        .unwrap();
    assert!(us(&r.ends[0].end), "{r:#?}");
    drop(held);
    assert_eq!(seen(&room), first);
    clean(&room).unwrap();
    // The old file of a Replace: the new one waits, and can be left out.
    let held = hold("b/one", 1);
    let mut draft = w
        .engine
        .plan(1, &Ask::Copy(vec![room.at("a/one")], room.at("b"), false));
    draft.answer(&*w.lab, &[(0, Answer::Replace)]);
    let (id, _) = w.engine.begin(draft).unwrap();
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
        panic!()
    };
    assert_eq!(
        (q[0].clash.clone(), q[0].answers.len()),
        (Clash::Stuck(32), 3),
        "{q:#?}"
    );
    // Asked again, it says the same.
    w.engine.answer(id, &[(0, Answer::Again)]).unwrap();
    assert!(matches!(
        w.engine.run(id, &Unwatched, false),
        Outcome::Waiting(_)
    ));
    w.engine.answer(id, &[(0, Answer::Skip)]).unwrap();
    let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) else {
        panic!()
    };
    assert_eq!(ends[0].end, End::Skipped);
    drop(held);
    assert_eq!(seen(&room), first);
    // Something inside of a folder is open: it is not renamed. Windows then
    // says "denied", which would be the wrong thing to tell.
    let held = hold("a/d/in", 7);
    let r = w
        .job(&Ask::Rename(vec![(room.at("a/d"), name("e"))]), replace)
        .unwrap();
    assert!(
        matches!(r.ends[0].end, End::Failed(Trouble::Busy(_))),
        "{r:#?}"
    );
    drop(held);
    assert_eq!(seen(&room), first);
    clean(&room).unwrap();
}
/// A program that has the file open for writing keeps it open past our look,
/// and writes in place at the same size. The copy is reported.
#[test]
fn t8_a_writer_that_stays() {
    use std::io::{Seek, Write};
    let (room, _) = world(
        "t8-writer",
        &[("a/log", "aaaaaaaa"), ("b/", "")],
        plain_rules,
    );
    let writer = std::sync::Mutex::new(
        fs::OpenOptions::new()
            .write(true)
            .share_mode(7)
            .open(room.at("a/log"))
            .unwrap(),
    );
    let hook: Hook = Box::new(move |_, call, at| {
        if matches!(call, Call::Copy | Call::Look) && at.ends_with(r"a\log") {
            let mut w = writer.lock().unwrap();
            w.rewind().unwrap();
            w.write_all(b"bbbbbbbb").unwrap();
        }
    });
    let w = World::new(
        &room,
        Rules {
            hook: Some(hook),
            ..Rules::default()
        },
    )
    .unwrap();
    let r = w
        .job(
            &Ask::Copy(vec![room.at("a/log")], room.at("b"), false),
            replace,
        )
        .unwrap();
    assert_eq!(ends(&r), [End::Done]);
    assert!(r.ends[0].notes.contains(&Note::InUse), "{r:#?}");
    // To move it would lose what comes next.
    let r = w
        .job(&Ask::Move(vec![room.at("a/log")], room.at("b")), both)
        .unwrap();
    assert!(r.all_done(), "a rename on one drive takes the writer along");
    drop(w);
    let (room, w) = world(
        "t8-writer",
        &[("a/log", "aaaaaaaa"), ("b/", "")],
        two_drives,
    );
    let _writer = fs::OpenOptions::new()
        .write(true)
        .share_mode(7)
        .open(room.at("a/log"))
        .unwrap();
    let r = w
        .job(&Ask::Move(vec![room.at("a/log")], room.at("b")), both)
        .unwrap();
    assert_eq!(ends(&r), failed(Trouble::Busy(vec![])));
    assert!(room.at("a/log").exists() && tree(&room.at("b")).is_empty());
}

// --- T12 -----------------------------------------------------------------

const SPARSE: u32 = 0x200;
/// Streams of files and folders, the mark, dates, attributes, sparse files
/// and permissions.
#[test]
fn t12_what_goes_along() {
    for (rules, moving) in [
        (plain_rules as fn(&Room) -> Rules, false),
        (two_drives, true),
        (plain_rules, true),
    ] {
        let all = [
            ("a/d/x.exe", "program"),
            ("a/d/x.exe:Zone.Identifier", "[ZoneTransfer]\r\nZoneId=3"),
            ("a/d/x.exe:side", "side"),
            ("a/d/hidden", "h"),
            ("b/", ""),
        ];
        let (room, _) = world("t12", &all, rules);
        files(
            &room,
            &[("a/d/x.exe:Zone.Identifier", "[ZoneTransfer]\r\nZoneId=3")],
        );
        fs::write(room.at("a/d:side"), b"on the folder").unwrap();
        let sparse = fs::File::create(room.at("a/d/sparse")).unwrap();
        assert!(Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(room.at("a/d/sparse"))
            .output()
            .unwrap()
            .status
            .success());
        sparse.set_len(64 << 20).unwrap();
        drop(sparse);
        // Somebody of their own on it.
        let who = Command::new("icacls")
            .arg(room.at("a/d/x.exe"))
            .args(["/grant", "*S-1-1-0:(R)"])
            .output()
            .unwrap();
        assert!(who.status.success());
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        let times = fs::FileTimes::new().set_modified(old);
        fs::File::options()
            .write(true)
            .open(room.at("a/d/x.exe"))
            .unwrap()
            .set_times(times)
            .unwrap();
        for (path, attrs) in [("a/d/hidden", "+h"), ("a/d/x.exe", "+r"), ("a/d", "+h")] {
            assert!(Command::new("attrib")
                .arg(attrs)
                .arg(room.at(path).to_string_lossy().replace('/', "\\"))
                .status()
                .unwrap()
                .success());
        }
        fs::File::options()
            .access_mode(0x100)
            .custom_flags(0x0200_0000)
            .open(room.at("a/d"))
            .unwrap()
            .set_times(times)
            .unwrap();
        let look = |p: &str| fs::symlink_metadata(room.at(p)).unwrap();
        let (first, folder) = (look("a/d/x.exe"), look("a/d"));
        let w = World::new(&room, rules(&room)).unwrap();
        let from = vec![room.at("a/d")];
        let r = w
            .job(
                &if moving {
                    Ask::Move(from, room.at("b"))
                } else {
                    Ask::Copy(from, room.at("b"), false)
                },
                replace,
            )
            .unwrap();
        assert!(r.all_done(), "{r:#?}");
        let (new, dir) = (look("b/d/x.exe"), look("b/d"));
        assert_eq!(
            (new.file_attributes(), new.last_write_time()),
            (first.file_attributes(), first.last_write_time())
        );
        assert_eq!(
            (dir.file_attributes(), dir.last_write_time()),
            (folder.file_attributes(), folder.last_write_time())
        );
        assert_eq!(
            fs::read_to_string(room.at("b/d/x.exe:Zone.Identifier")).unwrap(),
            "[ZoneTransfer]\r\nZoneId=3"
        );
        assert_eq!(
            fs::read_to_string(room.at("b/d/x.exe:side")).unwrap(),
            "side"
        );
        assert_eq!(
            fs::read_to_string(room.at("b/d:side")).unwrap(),
            "on the folder"
        );
        assert!(
            look("b/d/hidden").file_attributes() & 2 != 0
                && look("b/d/sparse").file_attributes() & SPARSE != 0
        );
        assert_eq!(look("b/d/sparse").len(), 64 << 20);
        // A copy takes the permissions of where it goes, as in Explorer.
        let who = String::from_utf8_lossy(
            &Command::new("icacls")
                .arg(room.at("b/d/x.exe"))
                .arg("/findsid")
                .arg("*S-1-1-0")
                .output()
                .unwrap()
                .stdout,
        )
        .into_owned();
        let kept = who.contains("x.exe");
        println!(
            "moving {moving}: its own permissions {}",
            if kept { "kept" } else { "left behind" }
        );
        assert_eq!(
            kept,
            moving && !rules(&room).volumes.iter().any(|v| v.0 == room.at("b"))
        );
        // And all of it comes back.
        let r = w.turn(r.id, Kind::Undo).unwrap();
        assert!(r.all_done(), "{r:#?}");
        let (new, dir) = (look("a/d/x.exe"), look("a/d"));
        assert_eq!(
            (new.file_attributes(), new.last_write_time()),
            (first.file_attributes(), first.last_write_time())
        );
        assert_eq!(
            (dir.file_attributes(), dir.last_write_time()),
            (folder.file_attributes(), folder.last_write_time())
        );
        assert_eq!(
            fs::read_to_string(room.at("a/d/x.exe:side")).unwrap(),
            "side"
        );
        assert_eq!(
            fs::read_to_string(room.at("a/d:side")).unwrap(),
            "on the folder",
            "moving {moving}"
        );
    }
}

// --- T19 -----------------------------------------------------------------

/// Another drive under the same letter is not the drive of the plan.
#[test]
fn t19_a_cloned_volume() {
    let (room, w) = world("t19", &[("a/x", "x"), ("b/", "")], two_drives);
    let first = seen(&room);
    let draft = w
        .engine
        .plan(1, &Ask::Move(vec![room.at("a/x")], room.at("b")));
    let (id, _) = w.engine.begin(draft).unwrap();
    drop(w);
    // The clone has the serial number of the first, and its files their IDs.
    let clone = |r: &Room| {
        let mut v = drive(2, Fs::Ntfs);
        v.id.guid = 77;
        Rules {
            volumes: vec![(r.at("b"), v)],
            ..Rules::default()
        }
    };
    let w = World::new(&room, clone(&room)).unwrap();
    assert_eq!(
        w.engine.run(id, &Unwatched, true),
        Outcome::Halted(Trouble::Gone)
    );
    assert_eq!(seen(&room), first);
    assert_eq!(w.engine.open_jobs(), [id], "it waits for its drive");
    drop(w);
    let w = World::new(&room, two_drives(&room)).unwrap();
    assert!(w.repair(replace).unwrap()[0].all_done());
    assert_eq!(shown(&seen(&room)), ["a/", "b/", "b/x=x"]);
    drop(w);
    let w = World::new(&room, clone(&room)).unwrap();
    assert!(w.turn(id, Kind::Undo).is_err());
    assert_eq!(shown(&seen(&room)), ["a/", "b/", "b/x=x"]);
}
/// "Never change this drive", also by way of a junction.
#[test]
fn t19_a_junction_to_a_protected_drive() {
    let rules = |r: &Room| Rules {
        never: vec![drive(2, Fs::Ntfs).id],
        ..two_drives(r)
    };
    let (room, w) = world(
        "t19-never",
        &[("a/x", "x"), ("b/y", "y"), ("a/", "")],
        rules,
    );
    junction(&room.at("a/way"), &room.at("b"));
    let first = seen(&room);
    for ask in [
        Ask::Copy(vec![room.at("a/x")], room.at("a/way"), false),
        Ask::Copy(vec![room.at("a/x")], room.at("b"), false),
        Ask::NewFolder(room.at("a/way"), name("n")),
    ] {
        assert_eq!(w.job(&ask, replace).unwrap_err(), Trouble::Never);
    }
    for ask in [
        Ask::Move(vec![room.at("a/way/y")], room.at("a")),
        Ask::Recycle(vec![room.at("a/way/y")]),
        Ask::Delete(vec![room.at("a/way/y"), room.at("b/y")]),
        Ask::Rename(vec![(room.at("a/way/y"), name("z"))]),
    ] {
        let r = w.job(&ask, replace).unwrap();
        assert!(
            r.ends.is_empty() && r.not.iter().all(|n| n.1.end == End::Failed(Trouble::Never)),
            "{r:#?}"
        );
    }
    assert_eq!(seen(&room), first);
}
/// One file by two paths is one file.
#[test]
fn t19_one_file_by_two_paths() {
    let (room, w) = world("t19-two", &[("b/x", "x"), ("b/d/y", "y")], plain_rules);
    junction(&room.at("way"), &room.at("b"));
    let first = seen(&room);
    for ask in [
        Ask::Copy(vec![room.at("way/x")], room.at("b"), false),
        Ask::Move(vec![room.at("way/x"), room.at("way/d")], room.at("b")),
        Ask::Move(vec![room.at("b/x")], room.at("way")),
    ] {
        let r = w.job(&ask, replace).unwrap();
        assert!(
            r.ends.is_empty() && r.not.iter().all(|n| n.1.end == End::Nothing),
            "{r:#?}"
        );
        assert_eq!(seen(&room), first);
    }
    // Into itself, by way of the junction.
    let r = w
        .job(
            &Ask::Copy(vec![room.at("b")], room.at("way/d"), false),
            both,
        )
        .unwrap();
    assert_eq!(r.not[0].1.end, End::Failed(Trouble::Itself));
    fs::hard_link(room.at("b/x"), room.at("b/d/x")).unwrap();
    let r = w
        .job(
            &Ask::Copy(vec![room.at("b/x")], room.at("b/d"), false),
            replace,
        )
        .unwrap();
    assert_eq!(r.not[0].1.end, End::Nothing, "a hard link to itself");
}
/// A stick: names, Undo, and a file that has streams.
#[test]
fn t19_fat_and_exfat() {
    for fs in [Fs::Fat, Fs::ExFat] {
        let room = Room::new("t19-fat");
        files(
            &room,
            &[
                ("a/one", "1"),
                ("a/two", "22"),
                ("a/three", "!333"),
                ("b/", ""),
                ("c/s", "streams"),
                ("c/s:side", "side"),
            ],
        );
        let w = World::new(
            &room,
            Rules {
                volumes: vec![(room.at("a"), drive(5, fs))],
                ..Rules::default()
            },
        )
        .unwrap();
        let first = seen(&room);
        let pairs = [("a/one", "two"), ("a/two", "three"), ("a/three", "one")]
            .map(|(a, b)| (room.at(a), name(b)));
        let r = w.job(&Ask::Rename(pairs.to_vec()), replace).unwrap();
        assert!(r.all_done(), "{fs:?}: {r:#?}");
        assert_eq!(
            shown(&tree(&room.at("a"))),
            ["one=!333", "three=22", "two=1"]
        );
        assert!(w.turn(r.id, Kind::Undo).unwrap().all_done());
        assert_eq!(seen(&room), first);
        // The stream is lost on the way, and that is asked before a move.
        let ask = Ask::Move(vec![room.at("c/s")], room.at("a"));
        let q = w.engine.plan(1, &ask).questions;
        assert_eq!(q[0].clash, Clash::Streams(vec![":side:$DATA".into()]));
        assert_eq!(q[0].answers, [Answer::Yes, Answer::Skip]);
        let r = w.job(&ask, skip).unwrap();
        assert!(r.ends.is_empty());
        assert_eq!(seen(&room), first);
        let r = w
            .job(
                &Ask::Copy(vec![room.at("c/s")], room.at("a"), false),
                replace,
            )
            .unwrap();
        assert!(r.all_done() && r.ends[0].notes == [Note::Streams], "{r:#?}");
        // Without an ID the content is what tells a copy from an edit.
        fs::write(room.at("a/s"), b"STREAMS").unwrap();
        let when = fs::metadata(room.at("c/s")).unwrap().modified().unwrap();
        fs::File::options()
            .write(true)
            .open(room.at("a/s"))
            .unwrap()
            .set_modified(when)
            .unwrap();
        assert!(
            w.turn(r.id, Kind::Undo).is_err(),
            "the same size and time, and another content"
        );
        assert_eq!(fs::read_to_string(room.at("a/s")).unwrap(), "STREAMS");
        // Nor is a file of its size and time the original of a copy: that one
        // may be the last of its kind, and goes to the bin.
        let r = w
            .job(
                &Ask::Copy(vec![room.at("a/two")], room.at("b"), false),
                replace,
            )
            .unwrap();
        let when = fs::metadata(room.at("a/two")).unwrap().modified().unwrap();
        fs::write(room.at("a/two"), b"33").unwrap();
        fs::File::options()
            .write(true)
            .open(room.at("a/two"))
            .unwrap()
            .set_modified(when)
            .unwrap();
        let r = w.turn(r.id, Kind::Undo).unwrap();
        assert!(r.all_done() && r.ends[0].notes == [Note::Binned], "{r:#?}");
        nothing_lost(
            &[],
            &room,
            &["22", "33", "STREAMS", "streams", "side", "1", "!333"]
                .map(String::from)
                .into(),
        )
        .unwrap();
        super::order::check(&w.lab.log(), vec![], false).unwrap();
    }
}
/// The job knows what it was asked with, and takes it once.
#[test]
fn a_number_is_one_job() {
    let (room, w) = world("number", &[("a/x", "x"), ("b/", "")], plain_rules);
    let draft = w
        .engine
        .plan(42, &Ask::Copy(vec![room.at("a/x")], room.at("b"), false));
    let (id, _) = w.engine.begin(draft).unwrap();
    assert_eq!(w.engine.numbered(42), Some(id));
    assert_eq!(w.engine.numbered(43), None);
    drop(w);
    let lab = Lab::new(room.path(), plain_rules(&room));
    assert_eq!(
        Engine::open(lab, &room.at("home")).unwrap().numbered(42),
        Some(id)
    );
}
