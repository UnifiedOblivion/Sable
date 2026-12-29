//! What two reviews found in the engine, one test for each: `w…` from the one
//! about Windows, `s…` from the one about what happens in time, `n…` from what
//! the honest disk showed after them. All of them failed before the repair.
use super::{changes::*, order::*, power::*, stops::*, world::*};
use crate::{guard::*, job::*, journal, lab::*, names::*, plan::*, real, run::*, sys::*};
use std::{
    fs,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        Mutex,
    },
};

pub fn world(what: &str, all: &[(&str, &str)], rules: impl Fn(&Room) -> Rules) -> (Room, World) {
    let room = Room::new(what);
    files(&room, all);
    let world = World::new(&room, rules(&room)).unwrap();
    (room, world)
}
/// Somebody does this, once, before the first call of which that is true.
pub fn before(
    when: impl Fn(Call, &Path) -> bool + Send + Sync + 'static,
    deed: Deed2,
) -> Option<Hook> {
    let done = AtomicBool::new(false);
    Some(Box::new(move |_, call, path| {
        if !done.load(SeqCst) && when(call, path) && !done.swap(true, SeqCst) {
            deed()
        }
    }))
}
type Deed2 = Box<dyn Fn() + Send + Sync>;
pub fn ends_with(path: &Path, end: &str) -> bool {
    let text = plain(path).to_string_lossy().to_lowercase();
    text.ends_with(end)
}
/// Every content below the room, streams and bins included.
pub fn has(room: &Room, content: &str) -> bool {
    tree(room.path()).values().any(|v| v == content)
}
pub fn read(room: &Room, path: &str) -> Option<String> {
    fs::read_to_string(room.at(path)).ok()
}
pub fn begin(w: &World, ask: &Ask, answer: fn(&Question) -> Answer) -> JobId {
    let mut draft = w.engine.plan(w.lab.random(), ask);
    let answers: Vec<_> = draft.questions.iter().map(|q| (q.id, answer(q))).collect();
    draft.answer(&*w.lab, &answers);
    w.engine.begin(draft).unwrap().0
}
pub fn copy(room: &Room, from: &[&str], to: &str) -> Ask {
    Ask::Copy(
        from.iter().map(|f| room.at(f)).collect(),
        room.at(to),
        false,
    )
}
pub fn moved(room: &Room, from: &[&str], to: &str) -> Ask {
    Ask::Move(from.iter().map(|f| room.at(f)).collect(), room.at(to))
}
/// The first call after the journal is open, for a job that is cut from there
/// on.
pub fn opened() -> u64 {
    let (_room, w) = world("opened", &[], plain_rules);
    w.lab.count() + 1
}
/// Whether anything is said about it beyond "done".
fn told(r: &Report, n: usize) -> bool {
    r.ends[n].end != End::Done || !r.ends[n].notes.is_empty()
}

// --- loses data ----------------------------------------------------------

/// W1, W25 and W26: to Windows' engine `twin.\f.txt` is `twin\f.txt`.
#[test]
fn w1_a_neighbour_is_never_taken() {
    let set = |rules: fn(&Room) -> Rules| {
        let (room, w) = world(
            "w1",
            &[("a/twin/f.txt", "neighbour"), ("c/f.txt", "new")],
            rules,
        );
        let at = verbatim(&room.at("a/twin.")).unwrap();
        fs::create_dir(&at).unwrap();
        fs::write(at.join("f.txt"), "chosen").unwrap();
        (room, w, at.join("f.txt"))
    };
    for rules in [plain_rules, a_server] {
        // To the bin, or if it must be for good: this one, and no other.
        let (room, w, file) = set(rules);
        let r = w.job(&Ask::Recycle(vec![file.clone()]), replace);
        assert_eq!(read(&room, "a/twin/f.txt").as_deref(), Some("neighbour"));
        assert!(!file.exists(), "{r:?}");
        // Another name for it.
        let (room, w, file) = set(rules);
        let _ = w.job(&Ask::Rename(vec![(file.clone(), name("g.txt"))]), replace);
        assert_eq!(read(&room, "a/twin/f.txt").as_deref(), Some("neighbour"));
        assert!(!room.at("a/twin/g.txt").exists());
        // Replaced by another one.
        let (room, w, file) = set(rules);
        let to = file.parent().unwrap().to_owned();
        let _ = w.job(&Ask::Copy(vec![room.at("c/f.txt")], to, false), replace);
        assert_eq!(read(&room, "a/twin/f.txt").as_deref(), Some("neighbour"));
        let now = fs::read_to_string(&file).unwrap();
        assert!(now == "new" || now == "chosen", "{now}");
        // Into it, and out of it again.
        let (room, w, _) = set(rules);
        let r = w.job(&copy(&room, &["c/f.txt"], "a/twin."), both);
        if let Ok(r) = r {
            let _ = w.turn(r.id, Kind::Undo);
        }
        assert_eq!(read(&room, "a/twin/f.txt").as_deref(), Some("neighbour"));
        assert_eq!(fs::read_dir(room.at("a/twin")).unwrap().count(), 1);
    }
}
/// `a` is on another PC.
fn a_server(room: &Room) -> Rules {
    let server = Volume {
        local: false,
        ..drive(3, Fs::Other)
    };
    Rules {
        volumes: vec![(room.at("a"), server)],
        ..Rules::default()
    }
}
/// W1 with Windows' real engine: such a path never reaches it. A space in
/// front of a folder's name is no such path, which is measured here.
#[test]
fn w1_windows_is_not_asked_about_another_path() {
    let room = Room::new("w1r");
    let make = |folder: &str, content: &str| {
        let at = verbatim(&room.at(folder)).unwrap();
        fs::create_dir(&at).unwrap();
        fs::write(at.join("f.txt"), content).unwrap();
    };
    for (folder, content) in [
        ("x", "1"),
        ("x.", "2"),
        ("x ", "3"),
        ("y", "4"),
        (" y", "5"),
    ] {
        make(folder, content)
    }
    let sys = crate::Real::new(Guard::only(room.path()).unwrap());
    let there = |folder: &str, name: &str| {
        let at = verbatim(&room.at(folder)).unwrap();
        fs::read_to_string(at.join(name)).ok()
    };
    for (folder, content, fine) in [("x.", "2", false), ("x ", "3", false), (" y", "5", true)] {
        let at = sys.folder(&room.at(folder), Will::Change).unwrap();
        let order = Order::Rename {
            from: (&at, &name("f.txt")),
            to: (&at, &name("g.txt")),
        };
        let said = sys.shell(&[order], false, &|_, _| true, &|_| true);
        let said = said.into_iter().next().unwrap();
        assert_eq!(said.is_ok(), fine, "{folder:?} {said:?}");
        assert!(fine || said.unwrap_err().code == 123);
        let now = there(folder, if fine { "g.txt" } else { "f.txt" });
        assert_eq!(now.as_deref(), Some(content));
    }
    assert_eq!(there("x", "f.txt").as_deref(), Some("1"));
    assert_eq!(there("y", "f.txt").as_deref(), Some("4"));
}
/// W1 and W25: Windows did it and said nothing. That is not "the user has
/// ended it", and where the file is now is looked up.
#[test]
fn w1_no_answer_is_not_cancelled() {
    let mute = |_: &Room| Rules {
        mute: true,
        ..Rules::default()
    };
    let (room, w) = world("w1m", &[("a/1", "one"), ("a/2", "two")], mute);
    let r = w
        .job(&Ask::Recycle(vec![room.at("a/1"), room.at("a/2")]), replace)
        .unwrap();
    assert!(!room.at("a/1").exists());
    assert!(r.ends.iter().all(|e| e.end == End::Done), "{:?}", r.ends);
    assert_eq!(w.engine.job(r.id).unwrap().state[1].bin.iter().count(), 1);
}
/// W2: a folder becomes a junction between the list it is in and the walk.
#[test]
fn w2_a_folder_that_becomes_a_junction() {
    let all = [
        ("a/t/x", "x"),
        ("a/u", "u"),
        ("out/keep", "keep"),
        ("b/", ""),
    ];
    for (n, ask) in [
        (|r| Ask::Delete(vec![r.at("a")])) as fn(&Room) -> Ask,
        |r| Ask::Move(vec![r.at("a")], r.at("b")),
        |r| Ask::Recycle(vec![r.at("a")]),
    ]
    .into_iter()
    .enumerate()
    {
        let (room, w) = world("w2", &all, |r| {
            let (t, away, out) = (r.at("a/t"), r.at("t"), r.at("out"));
            let turn = move || {
                fs::rename(&t, &away).unwrap();
                junction(&t, &out)
            };
            Rules {
                hook: before(
                    |c, p| c == Call::Folder && ends_with(p, r"\a\t"),
                    Box::new(turn),
                ),
                ..two_drives(r)
            }
        });
        let r = w.job(&ask(&room), replace);
        assert_eq!(
            read(&room, "out/keep").as_deref(),
            Some("keep"),
            "{n} {r:?}"
        );
        assert_eq!(read(&room, "t/x").as_deref(), Some("x"));
    }
}
/// W3 and S2: a stream that comes while its file is moved away.
#[test]
fn w3_a_stream_that_comes_late() {
    // Before the copy, in it, before the name, and just before the source goes.
    let moments = [
        (Call::Copy, ""),
        (Call::Read, ""),
        (Call::Rename, ".tmp"),
        (Call::Flush, r"\b"),
        (Call::Remove, r"\a\1"),
    ];
    for rules in [two_drives, a_stick] {
        for (call, end) in moments {
            let (room, w) = world("w3", &[("a/1", "one"), ("b/", "")], |r| {
                let at = r.at("a/1:side");
                Rules {
                    hook: before(
                        move |c, p| c == call && ends_with(p, end),
                        Box::new(move || {
                            let _ = fs::write(&at, "late");
                        }),
                    ),
                    ..rules(r)
                }
            });
            let r = w.job(&moved(&room, &["a/1"], "b"), skip_streams).unwrap();
            // Not too late for it to have been written at all.
            assert!(has(&room, "late"), "{call:?} {r:?}");
            assert_eq!(read(&room, "b/1").as_deref(), Some("one"));
            if room.at("a/1").exists() {
                assert!(told(&r, 0), "{call:?}")
            }
        }
    }
}
/// No to losing anything, and yes to the rest.
fn skip_streams(q: &Question) -> Answer {
    match &q.clash {
        Clash::Streams(_) => Answer::Skip,
        _ => replace(q),
    }
}
/// W3 again, after a cut: the source is proven anew then.
#[test]
fn w3_a_stream_that_comes_while_the_worker_is_gone() {
    let (room, w) = world("w3c", &[("a/1", "one"), ("b/", "")], two_drives);
    let id = begin(&w, &moved(&room, &["a/1"], "b"), replace);
    let begun = w.lab.count();
    w.engine.run(id, &Unwatched, false);
    let last = w.lab.count();
    drop(w);
    for n in begun..=last {
        let (room, w) = world("w3c", &[("a/1", "one"), ("b/", "")], |r| Rules {
            stop: Some(Stop::After(n)),
            ..two_drives(r)
        });
        drop(w.job(&moved(&room, &["a/1"], "b"), replace));
        drop(w);
        if !room.at("a/1").exists() {
            break;
        }
        fs::write(room.at("a/1:side"), "late").unwrap();
        let w = World::new(&room, two_drives(&room)).unwrap();
        w.repair(replace).unwrap();
        assert!(has(&room, "late"), "after call {n}");
    }
}
/// W6: a server has no GUID, and one serial number for all of its shares.
#[test]
fn w6_two_shares_are_two_drives() {
    let id = |p: &str| real::identity(Path::new(p), 7);
    let one = id(r"\\?\UNC\server\one");
    assert_ne!(one, id(r"\\?\UNC\server\two"));
    // "Never change this drive" still means the whole disk of that server.
    assert!(one.either(&id(r"\\?\UNC\server\two")));
    assert_eq!(one, id(r"\\?\UNC\Server\ONE"));
    let drive = id(r"\\?\Volume{b67b676d-2e3e-4455-a57b-702106362341}");
    assert_eq!(drive.guid, 0xb67b676d_2e3e_4455_a57b_702106362341);
}
/// S1: what is written on a folder goes along, or the folder stays.
#[test]
fn s1_the_streams_of_a_folder() {
    let all = [
        ("a/d/1", "one"),
        ("a/d:side", "of the folder"),
        ("b/d/2", "two"),
    ];
    for rules in [plain_rules, two_drives, a_stick] {
        let (room, w) = world("s1", &all, rules);
        let r = w.job(&moved(&room, &["a/d"], "b"), replace).unwrap();
        assert!(has(&room, "of the folder"), "{r:?}");
        assert_eq!(read(&room, "b/d/1").as_deref(), Some("one"));
        assert!((0..r.ends.len()).any(|n| told(&r, n)), "{r:?}");
    }
    // Made, and cut before that was on record.
    let all = [("a/d/1", "one"), ("a/d:side", "of the folder"), ("b/", "")];
    for n in opened().. {
        let (room, w) = world("s1c", &all, |r| Rules {
            stop: Some(Stop::After(n)),
            ..two_drives(r)
        });
        let _ = w.job(&moved(&room, &["a/d"], "b"), replace);
        let stopped = w.lab.stopped();
        drop(w);
        let w = World::new(&room, two_drives(&room)).unwrap();
        w.repair(replace).unwrap();
        assert!(has(&room, "of the folder"), "after call {n}");
        if !stopped {
            break;
        }
    }
    // Written on a folder that this job had made.
    let (room, w) = world("s1u", &[("a/d/1", "one"), ("b/", "")], plain_rules);
    let r = w.job(&copy(&room, &["a/d"], "b"), replace).unwrap();
    fs::write(room.at("b/d:side"), "by the user").unwrap();
    let r = w.turn(r.id, Kind::Undo).unwrap();
    assert!(has(&room, "by the user"), "{r:?}");
}

// --- says something untrue -----------------------------------------------

/// Held open, so that nobody can even look into it.
fn shut(at: &Path) -> fs::File {
    let mut open = fs::File::options();
    // 0x0200_0000 opens a folder.
    open.read(true).share_mode(0).custom_flags(0x0200_0000);
    open.open(at).unwrap()
}
/// W8: after "Yes, for good" all of a folder can go, or none of it does.
#[test]
fn w8_for_good_is_all_or_nothing() {
    let (room, w) = world("w8", &[("a/d/1", "one"), ("a/d/s/2", "two")], no_bin);
    let ask = Ask::Recycle(vec![room.at("a/d")]);
    let mut draft = w.engine.plan(1, &ask);
    let held = shut(&room.at("a/d/s"));
    draft.answer(&*w.lab, &[(draft.questions[0].id, Answer::Yes)]);
    drop(held);
    let r = w.begin(draft, replace).unwrap();
    assert_eq!(r.not.len(), 1);
    assert_eq!(read(&room, "a/d/1").as_deref(), Some("one"), "{r:?}");
}
/// W8 again: a folder that cannot be looked into is not made at the target.
#[test]
fn w8_a_folder_that_cannot_be_read() {
    let (room, w) = world(
        "w8c",
        &[("a/d/1", "1"), ("a/d/s/2", "2"), ("b/", "")],
        plain_rules,
    );
    let held = shut(&room.at("a/d/s"));
    let r = w.job(&copy(&room, &["a/d"], "b"), replace).unwrap();
    drop(held);
    assert_eq!(r.not.len(), 1);
    assert!(room.at("b/d/1").exists() && !room.at("b/d/s").exists());
}
/// W9 and S19: an editor saves in the very moment. Its file went to the bin
/// instead, and the user hears where it is now.
#[test]
fn w9_what_went_to_the_bin_by_mistake() {
    // It comes back, under another name when its own is taken by then.
    for taken in [true, false] {
        for replaces in [true, false] {
            let all = [("a/x", "old"), ("c/x", "new")];
            let (room, w) = world("w9", &all, |r| {
                let at = r.at("a/x");
                let shells = AtomicU64::new(0);
                let hook: Hook = Box::new(move |_, call, _| {
                    if call != Call::Shell {
                        return;
                    }
                    match shells.fetch_add(1, SeqCst) {
                        0 => {
                            deed(&at, Deed::Save, "saved");
                        }
                        1 if taken => fs::write(&at, "another").unwrap(),
                        _ => {}
                    }
                });
                Rules {
                    hook: Some(hook),
                    ..Rules::default()
                }
            });
            let r = w.job(&asked(&room, replaces), first).unwrap();
            assert!(has(&room, "saved"), "{r:?}");
            let named = |n: &Note| matches!(n, Note::OldNamed(x) if *x == name("x (2)"));
            let said = r.ends[0].notes.iter().any(named);
            assert_eq!(
                said,
                taken,
                "{replaces} {:?} {:#?}",
                r.ends,
                tree(room.path())
            );
        }
    }
}
/// S19: it does not come back at all.
#[test]
fn s19_a_wrong_file_that_stays_in_the_bin() {
    for replaces in [true, false] {
        let count = {
            let (room, w) = world("s19", &[("a/x", "old"), ("c/x", "new")], |r| {
                saved_at_the_bin(r, u64::MAX)
            });
            let _ = w.job(&asked(&room, replaces), first);
            let log = w.lab.log();
            let mut shells = log.iter().filter(|l| l.call == Call::Shell);
            shells.nth(1).expect("the way back").n
        };
        let (room, w) = world("s19", &[("a/x", "old"), ("c/x", "new")], |r| {
            saved_at_the_bin(r, count)
        });
        let r = w.job(&asked(&room, replaces), first).unwrap();
        let said = |n: &Note| matches!(n, Note::OldInBin(_));
        assert!(has(&room, "saved") && !room.at("a/x").exists() || replaces);
        assert!(r.ends[0].notes.iter().any(said), "{replaces} {:?}", r.ends);
    }
}
/// Yes to the file that was there at first, and both for one that came since.
fn first(q: &Question) -> Answer {
    match &q.clash {
        Clash::Taken(3, ..) => replace(q),
        _ => both(q),
    }
}
fn asked(room: &Room, replaces: bool) -> Ask {
    if replaces {
        copy(room, &["c/x"], "a")
    } else {
        Ask::Recycle(vec![room.at("a/x")])
    }
}
fn saved_at_the_bin(room: &Room, fails: u64) -> Rules {
    let at = room.at("a/x");
    Rules {
        hook: before(
            |c, _| c == Call::Shell,
            Box::new(move || {
                deed(&at, Deed::Save, "saved");
            }),
        ),
        always: vec![(Call::Shell, String::new(), 5)],
        from: fails,
        ..Rules::default()
    }
}
/// W11: a file keeps the letters of its name, however it was asked for.
#[test]
fn w11_a_name_keeps_its_letters() {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::{core::HSTRING, Win32::Storage::FileSystem::GetShortPathNameW};
    let long = "a rather long name.txt";
    let all = [
        ("a/ReadMe.TXT", "1"),
        ("a/a rather long name.txt", "2"),
        ("b/", ""),
    ];
    let there = |room: &Room| -> Vec<String> {
        let list = fs::read_dir(room.at("b")).unwrap().flatten();
        list.map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    };
    for rules in [plain_rules, two_drives] {
        for moving in [true, false] {
            let room = Room::new("w11");
            files(&room, &all);
            let mut short = [0; 400];
            let path = HSTRING::from(room.at("a").join(long).as_os_str());
            let n = unsafe { GetShortPathNameW(&path, Some(&mut short)) } as usize;
            assert!(n > 0 && n < short.len());
            // Windows shortens the room too. Keep the root the guard knows.
            let short = PathBuf::from(OsString::from_wide(&short[..n]));
            let mut leaf = short.file_name().unwrap();
            let mut rules = rules(&room);
            if leaf == long {
                // A volume with short names switched off.
                rules.short = Some(("ARATHE~1.TXT", long));
                leaf = "ARATHE~1.TXT".as_ref();
            }
            let w = World::new(&room, rules).unwrap();
            let from = vec![room.at("a/readme.txt"), room.at("a").join(leaf)];
            let ask = if moving {
                Ask::Move(from, room.at("b"))
            } else {
                Ask::Copy(from, room.at("b"), false)
            };
            let r = w.job(&ask, replace).unwrap();
            assert!(r.not.is_empty() && r.all_done(), "{r:?}");
            assert_eq!(there(&room), [long, "ReadMe.TXT"], "{r:?}");
        }
    }
}
/// W12: a folder's list is old where a file has several names.
#[test]
fn w12_an_old_list_is_not_a_change() {
    let (room, w) = world(
        "w12",
        &[("a/d/1", "one"), ("b/", ""), ("c/", "")],
        plain_rules,
    );
    fs::hard_link(room.at("a/d/1"), room.at("c/1")).unwrap();
    fs::write(room.at("c/1"), "longer than it was").unwrap();
    let r = w.job(&copy(&room, &["a/d"], "b"), replace).unwrap();
    assert!((0..r.ends.len()).all(|n| !told(&r, n)), "{:?}", r.ends);
}
/// S3: "Cancel" while the drive is away is not forgotten.
#[test]
fn s3_cancel_while_the_drive_is_away() {
    struct Stop;
    impl Watch for Stop {
        fn stop(&self) -> bool {
            true
        }
    }
    let all = [("a/1", "one"), ("b/", "")];
    let away = |r: &Room| Rules {
        always: vec![(Call::Folder, r"\b".into(), 1167)],
        ..two_drives(r)
    };
    let (room, w) = world("s3", &all, two_drives);
    let id = begin(&w, &moved(&room, &["a/1"], "b"), replace);
    drop(w);
    let w = World::new(&room, away(&room)).unwrap();
    w.engine.run(id, &Unwatched, true);
    w.engine.run(id, &Stop, true);
    drop(w);
    let w = World::new(&room, two_drives(&room)).unwrap();
    w.repair(replace).unwrap();
    assert_eq!(read(&room, "a/1").as_deref(), Some("one"));
    assert!(!room.at("b/1").exists());
}
/// S5: a list of drives that cannot be read is not an empty one.
#[test]
fn s5_a_damaged_list_is_not_an_empty_one() {
    let drives = |r: &Room| Rules {
        volumes: vec![(r.at("b"), drive(2, Fs::Ntfs))],
        ..Rules::default()
    };
    let (room, w) = world("s5", &[("a/1", "one"), ("b/", "")], drives);
    w.engine.set_never(vec![drive(2, Fs::Ntfs).id]).unwrap();
    drop(w);
    let copies: Vec<_> = fs::read_dir(room.at("home")).unwrap().flatten().collect();
    let kept: Vec<_> = copies.iter().map(|e| fs::read(e.path()).unwrap()).collect();
    let damage = |which: &[usize], at: usize| {
        for (n, e) in copies.iter().enumerate() {
            let mut all = kept[n].clone();
            if which.contains(&n) && !all.is_empty() {
                let at = at % all.len();
                all[at] ^= 0x41
            }
            fs::write(e.path(), all).unwrap()
        }
    };
    let one = |n: usize| vec![n];
    let every: Vec<_> = (0..copies.len())
        .map(one)
        .chain([(0..copies.len()).collect()])
        .collect();
    for which in every {
        for at in (0..90).step_by(3) {
            damage(&which, at);
            let w = World::new(&room, drives(&room)).unwrap();
            let _ = w.job(&copy(&room, &["a/1"], "b"), replace);
            assert!(!room.at("b/1").exists(), "byte {at} of {which:?}");
        }
    }
}
/// S6: what is to be said about a file is not lost with the worker.
#[test]
fn s6_notes_survive_a_stop() {
    let one = &[("a/1", "one"), ("b/", "")][..];
    let marked = &[("a/1", "one"), ("a/1:Zone.Identifier", "mark"), ("b/", "")][..];
    let cases = [
        (one, plain_rules as fn(&Room) -> Rules, Note::InUse),
        (one, plain_rules, Note::Newer),
        (marked, a_stick, Note::Mark),
    ];
    for (all, rules, note) in cases {
        for n in opened().. {
            let (stopped, end) = noted(all, rules, &note, n, None);
            if let Some(end) = end {
                assert!(
                    end.notes.contains(&note),
                    "after {n}: {end:?} without {note:?}"
                )
            }
            if !stopped {
                break;
            }
        }
    }
}
/// A copy of which this is to be said, stopped after a call and repaired.
/// Whether it was stopped, and how it ended when the repair did not copy again.
pub fn noted(
    all: &[(&str, &str)],
    rules: fn(&Room) -> Rules,
    note: &Note,
    n: u64,
    without: Option<Step>,
) -> (bool, Option<Ended>) {
    let (room, w) = world("s6", all, |r| Rules {
        stop: Some(Stop::After(n)),
        without,
        ..rules(r)
    });
    // Somebody writes to it, or has just done so.
    let held = (*note == Note::InUse).then(|| {
        let mut open = fs::File::options();
        open.append(true).open(room.at("a/1")).unwrap()
    });
    let draft = w.engine.plan(7, &copy(&room, &["a/1"], "b"));
    if *note == Note::Newer {
        fs::write(room.at("a/1"), "newer").unwrap()
    }
    if draft.refused.is_none() && draft.questions.is_empty() {
        let _ = w.begin(draft, replace);
    }
    let stopped = w.lab.stopped();
    drop((w, held));
    let w = World::new(&room, rules(&room)).unwrap();
    w.repair(replace).unwrap();
    let copied = w.lab.log().iter().any(|l| l.call == Call::Copy);
    let settled = w.engine.jobs().pop().and_then(|j| j.settled);
    let end = settled.and_then(|mut e| e.pop());
    let end = end.filter(|e| !copied && e.end == End::Done);
    (stopped, end)
}
/// S7: "in the bin" is on record, and the cut has brought the file back.
#[test]
fn s7_an_old_file_that_is_back_from_the_bin() {
    let all = [("a/1", "new"), ("b/1", "old")];
    let (room, w) = world("s7", &all, two_drives);
    let ask = |r: &Room| copy(r, &["a/1"], "b");
    drop(w.job(&ask(&room), replace));
    let log = w.lab.log();
    drop(w);
    let shell = log.iter().position(|l| l.call == Call::Shell).unwrap();
    let after = log[shell..].iter().filter(|l| l.call == Call::Flush);
    for n in after.map(|l| l.n).take(3) {
        let (room, w) = world("s7", &all, |r| Rules {
            stop: Some(Stop::After(n)),
            ..two_drives(r)
        });
        drop(w.job(&ask(&room), replace));
        let bin = w.lab.in_bin();
        drop(w);
        // As the disk has it that did not keep the move to the bin.
        if let (Some(lies), false) = (bin.values().next(), room.at("b/1").exists()) {
            fs::rename(lies, room.at("b/1")).unwrap()
        }
        let w = World::new(&room, two_drives(&room)).unwrap();
        let r = w.repair(replace).unwrap();
        assert!(r.iter().all(|r| r.asked.is_empty()), "{n}: {r:?}");
        assert_eq!(read(&room, "b/1").as_deref(), Some("new"));
        let id = w.engine.jobs().pop().unwrap().id;
        assert!(w.turn(id, Kind::Undo).unwrap().all_done());
        assert_eq!(read(&room, "b/1").as_deref(), Some("old"));
    }
}
/// S8: the drive of the source is pulled out. Its files are not missing.
#[test]
fn s8_a_source_drive_that_is_pulled_out() {
    let all = [("a/1", "one"), ("a/d/2", "two"), ("b/", "")];
    let with = |r: &Room, pull| Rules {
        volumes: vec![(r.at("a"), drive(4, Fs::Ntfs))],
        pull,
        ..Rules::default()
    };
    let from = ["a/1", "a/d"];
    let (room, w) = world("s8", &all, |r| with(r, None));
    let id = begin(&w, &moved(&room, &from, "b"), replace);
    let begun = w.lab.count();
    w.engine.run(id, &Unwatched, false);
    let last = w.lab.count();
    drop(w);
    for n in begun..last {
        let pull = Some((n, drive(4, Fs::Ntfs).id));
        let (room, w) = world("s8", &all, |r| with(r, pull));
        let id = begin(&w, &moved(&room, &from, "b"), replace);
        if let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) {
            assert!(ends.iter().all(|e| e.end == End::Done), "{n}: {ends:?}");
            let stays = |e: &Ended| e.notes.iter().any(|n| matches!(n, Note::Stays(_)));
            assert!(!ends.iter().any(stays), "{n}: {ends:?}");
        }
        w.lab.put_back();
        w.repair(replace).unwrap();
        assert_eq!(
            shown(&seen(&room)),
            ["a/", "b/", "b/1=one", "b/d/", "b/d/2=two"]
        );
    }
}
/// S9: most programs save a file as a new one. After a cut that is the newer
/// source of a copy, and not a source that is gone.
#[test]
fn s9_a_source_that_was_saved_after_a_cut() {
    let all = [("a/1", "one"), ("b/", "")];
    for n in opened().. {
        let (room, w) = world("s9", &all, |_| Rules {
            stop: Some(Stop::Middle(n)),
            ..Rules::default()
        });
        drop(w.job(&copy(&room, &["a/1"], "b"), replace));
        let stopped = w.lab.stopped();
        drop(w);
        deed(&room.at("a/1"), Deed::Save, "saved");
        let w = World::new(&room, Rules::default()).unwrap();
        w.repair(replace).unwrap();
        clean(&room).unwrap_or_else(|e| panic!("{n}: {e}"));
        if let Some(ends) = w.engine.jobs().pop().and_then(|j| j.settled) {
            assert_eq!(ends[0].end, End::Done, "{n}: {ends:?}");
            let now = read(&room, "b/1").unwrap();
            assert!(now == "one" || now == "saved", "{n}: {now}");
        }
        if !stopped {
            break;
        }
    }
}
fn case(name: &str) -> &'static Case {
    CASES.iter().find(|c| c.name == name).unwrap()
}
/// S10: gone is said when it is on the disk.
#[test]
fn s10_gone_for_good_is_on_the_disk() {
    for name in ["for good", "to the bin", "to another drive"] {
        in_order(case(name), Kind::Copy, None).unwrap();
    }
}

// --- gets stuck or leaves rubbish ----------------------------------------

/// W15: `Keep both` where a drive has no volume GUID.
#[test]
fn w15_both_on_a_server() {
    let (room, w) = world("w15", &[("c/1", "one"), ("a/", "")], |r| {
        let at = r.at("a/1");
        Rules {
            hook: before(
                |c, p| c == Call::Rename && ends_with(p, ".tmp"),
                Box::new(move || fs::write(&at, "somebody's").unwrap()),
            ),
            ..a_server(r)
        }
    });
    let r = w.job(&copy(&room, &["c/1"], "a"), both).unwrap();
    assert_eq!(r.ends[0].end, End::Done, "{r:?}");
    assert_eq!(read(&room, "a/1 (2)").as_deref(), Some("one"));
    clean(&room).unwrap()
}
/// W16: many servers say that they are NTFS. Their IDs do not last for that.
#[test]
fn w16_a_share_that_calls_itself_ntfs() {
    let share = Volume {
        local: false,
        ..drive(3, Fs::Ntfs)
    };
    assert!(!share.lasting_ids() && !share.flush_later());
    assert!(drive(3, Fs::Ntfs).lasting_ids());
}
/// S12: folders that were made just before a cut are taken back as well.
#[test]
fn s12_folders_made_before_a_cut() {
    let all = [("a/d/e/1", "one"), ("a/d/f/", ""), ("b/", "")];
    for n in opened().. {
        let (room, w) = world("s12", &all, |_| Rules {
            stop: Some(Stop::After(n)),
            ..Rules::default()
        });
        let first = seen(&room);
        drop(w.job(&copy(&room, &["a/d"], "b"), replace));
        let stopped = w.lab.stopped();
        drop(w);
        let w = World::new(&room, Rules::default()).unwrap();
        w.repair(replace).unwrap();
        if let Some(job) = w.engine.jobs().pop() {
            w.turn(job.id, Kind::Undo).unwrap();
            assert_eq!(shown(&seen(&room)), shown(&first), "after call {n}");
        }
        if !stopped {
            break;
        }
    }
}
/// S13: what an Undo could not do can be undone when nothing stands against it
/// any more, and the same for doing it again.
#[test]
fn s13_undo_what_was_left() {
    let all = [("a/1", "one"), ("a/2", "two"), ("b/", "")];
    let (room, w) = world("s13", &all, plain_rules);
    let first = seen(&room);
    let r = w.job(&copy(&room, &["a/1", "a/2"], "b"), replace).unwrap();
    let after = seen(&room);
    // Somebody reads it, so it cannot go.
    let hold = |p: &str| {
        let mut open = fs::File::options();
        open.read(true).share_mode(1).open(room.at(p)).unwrap()
    };
    let held = hold("b/2");
    let u = w.turn(r.id, Kind::Undo).unwrap();
    assert!(!u.all_done() && !room.at("b/1").exists());
    assert!(w.engine.past()[0].can && !w.engine.past()[0].undone);
    drop(held);
    let u = w.turn(r.id, Kind::Undo).unwrap();
    assert!(u.all_done(), "{u:?}");
    assert_eq!(seen(&room), first);
    assert!(w.engine.past()[0].undone);
    assert!(w.turn(r.id, Kind::Undo).is_err(), "there is nothing left");
    // And there again, both of them.
    assert!(w.turn(r.id, Kind::Redo).unwrap().all_done());
    assert_eq!(contents(&seen(&room)), contents(&after));
    assert_eq!(seen(&room).len(), after.len());
    // One was taken back and done again, the other one never left.
    let held = hold("b/2");
    assert!(!w.turn(r.id, Kind::Undo).unwrap().all_done());
    assert!(w.turn(r.id, Kind::Redo).unwrap().all_done());
    drop(held);
    assert_eq!(seen(&room).len(), after.len());
    let u = w.turn(r.id, Kind::Undo).unwrap();
    assert!(u.all_done() && u.ends.len() == 2, "{u:?}");
    assert_eq!(seen(&room), first);
}
/// S14: nobody looks after what was set aside once it is said to be gone, so
/// it has to be.
#[test]
fn s14_set_aside_and_gone() {
    for name in ["to a stick", "copy without a bin"] {
        in_order(case(name), Kind::Copy, None).unwrap();
    }
}
/// S15: a scanner reads the new file for a moment, as soon as it is there.
#[test]
fn s15_a_scanner_reads_the_new_file() {
    let (room, w) = world("s15", &[("a/1", "one"), ("b/", "")], |_| {
        let (reads, looks) = (Mutex::new(None), AtomicU64::new(0));
        Rules {
            hook: Some(Box::new(move |_, call, path| {
                if call != Call::Open || !ends_with(path, ".tmp") {
                    return;
                }
                let mut reads = reads.lock().unwrap();
                match looks.fetch_add(1, SeqCst) {
                    // The first one makes room for it, and it is not there.
                    _ if !path.exists() => {}
                    0..=2 if reads.is_none() => {
                        let mut open = fs::File::options();
                        *reads = open.read(true).share_mode(1).open(path).ok()
                    }
                    4.. => *reads = None,
                    _ => {}
                }
            })),
            ..Rules::default()
        }
    });
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    assert!(r.all_done(), "{:?}", r.ends);
    assert!(w.lab.waited.load(SeqCst) > 0);
}

// --- smaller -------------------------------------------------------------

/// W13: a drive that cannot keep a file encrypted is asked about, as with
/// streams. No file of this PC is encrypted for that: the lab says it is.
#[test]
fn w13_encryption_is_not_lost_in_silence() {
    for moving in [true, false] {
        let (room, w) = world("w13", &[("a/1", "secret"), ("b/", "")], |r| Rules {
            marks: vec![(r.at("a/1"), 0x4000, 0)],
            ..a_stick(r)
        });
        let ask = if moving {
            moved(&room, &["a/1"], "b")
        } else {
            copy(&room, &["a/1"], "b")
        };
        let draft = w.engine.plan(1, &ask);
        assert_eq!(draft.questions.len(), 1, "moving {moving}");
        assert_eq!(draft.questions[0].answers, [Answer::Yes, Answer::Skip]);
    }
}
/// W19: a link that is copied keeps its dates and marks.
#[test]
fn w19_a_link_keeps_its_dates() {
    use std::os::windows::fs::MetadataExt;
    let (room, w) = world("w19", &[("a/", ""), ("b/", ""), ("t/", "")], two_drives);
    junction(&room.at("a/j"), &room.at("t"));
    let sys = Lab::new(room.path(), Rules::default());
    let at = sys.folder(&room.at("a"), Will::Change).unwrap();
    let link = sys.open(&at, &name("j"), How::Dress).unwrap();
    let dress = Dress {
        attrs: Some(HIDDEN | 0x10),
        written: Some(130_000_000_000_000_000),
        created: Some(120_000_000_000_000_000),
    };
    sys.dress(&link, dress).unwrap();
    drop((link, at));
    let was = fs::symlink_metadata(room.at("a/j")).unwrap();
    let r = w.job(&moved(&room, &["a/j"], "b"), replace).unwrap();
    assert!(r.all_done());
    let is = fs::symlink_metadata(room.at("b/j")).unwrap();
    assert_eq!(is.last_write_time(), was.last_write_time());
    assert_eq!(is.creation_time(), was.creation_time());
    assert_eq!(is.file_attributes(), was.file_attributes());
}
/// W20: a sparse file needs the room that it takes, and not its length.
#[test]
fn w20_a_sparse_file_has_room() {
    use windows::Win32::{
        Foundation::HANDLE,
        System::{Ioctl::FSCTL_SET_SPARSE, IO::DeviceIoControl},
    };
    let (room, w) = world("w20", &[("a/1", "x"), ("b/", "")], |r| Rules {
        space: Some(10 << 20),
        ..two_drives(r)
    });
    let file = fs::File::options()
        .write(true)
        .open(room.at("a/1"))
        .unwrap();
    let raw = HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&file));
    unsafe { DeviceIoControl(raw, FSCTL_SET_SPARSE, None, 0, None, 0, None, None) }.unwrap();
    file.set_len(100 << 20).unwrap();
    drop(file);
    let draft = w.engine.plan(1, &copy(&room, &["a/1"], "b"));
    assert_eq!(draft.refused, None);
    drop(w);
    // A stick has no holes in its files.
    let w = World::new(
        &room,
        Rules {
            space: Some(10 << 20),
            ..a_stick(&room)
        },
    )
    .unwrap();
    let draft = w.engine.plan(1, &copy(&room, &["a/1"], "b"));
    assert_eq!(draft.refused, Some(Trouble::Full));
}
/// W21: a Windows that does not know one of the flags of `CopyFile2`.
#[test]
fn w21_an_older_windows_copies_too() {
    let asked = Mutex::new(vec![]);
    let r = real::with_flags(|flags| {
        asked.lock().unwrap().push(flags);
        // COPY_FILE_ENABLE_SPARSE_COPY came with 22H2.
        if flags.0 & 0x2000_0000 != 0 {
            return Err(Fault::new(Call::Copy, 87));
        }
        Ok(())
    });
    assert_eq!(r, Ok(()), "{asked:?}");
    let first = asked.lock().unwrap()[0];
    assert!(first.0 & 0x2000_0000 != 0 && asked.lock().unwrap().iter().all(|f| f.0 & 1 != 0));
}
/// W24: a folder that a cloud keeps, or another PC, is moved by Windows.
#[test]
fn w24_a_cloud_folder_is_moved_by_windows() {
    let (room, w) = world("w24", &[("a/d/1", "one"), ("b/", "")], |r| Rules {
        marks: vec![(r.at("a/d"), 0x400, 0x9000_001a)],
        ..Rules::default()
    });
    let draft = w.engine.plan(1, &moved(&room, &["a/d"], "b"));
    assert_eq!(draft.plan.items[0].writer, Writer::Windows);
    let r = w.begin(draft, replace).unwrap();
    assert!(r.all_done() && room.at("b/d/1").exists(), "{r:?}");
    assert!(w.turn(r.id, Kind::Undo).unwrap().all_done() && room.at("a/d/1").exists());
}
/// S16: "Both", and then somebody has that name too, and it is to be replaced.
#[test]
fn s16_both_and_then_replace() {
    let (room, w) = world("s16", &[("a/1", "new"), ("b/1", "old")], no_bin);
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    fs::write(room.at("b/1"), "edited").unwrap();
    let ask = |answer: Answer| {
        let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
            panic!("nothing was asked")
        };
        w.engine.answer(id, &[(q[0].id, answer)]).unwrap();
    };
    ask(Answer::Both);
    fs::write(room.at("b/1 (2)"), "another").unwrap();
    ask(Answer::Replace);
    let Outcome::Settled(ends) = w.engine.run(id, &Unwatched, false) else {
        panic!("{:?}", tree(room.path()))
    };
    assert_eq!(ends[0].end, End::Done, "{ends:?}");
    assert_eq!(read(&room, "b/1").as_deref(), Some("edited"));
    assert_eq!(read(&room, "b/1 (2)").as_deref(), Some("new"));
    clean(&room).unwrap()
}
/// S18: on a full drive something can still be deleted, to make room.
#[test]
fn s18_a_full_drive_can_be_cleared() {
    let (room, w) = world("s18", &[("a/1", "one"), ("a/2", "two")], plain_rules);
    drop(w);
    let full = || Rules {
        full: true,
        ..Rules::default()
    };
    for (what, ask) in [
        ("a/1", (|p| Ask::Recycle(vec![p])) as fn(PathBuf) -> Ask),
        ("a/2", |p| Ask::Delete(vec![p])),
    ] {
        let w = World::new(&room, full()).unwrap();
        let r = w.job(&ask(room.at(what)), replace);
        assert!(r.as_ref().is_ok_and(Report::all_done), "{r:?}");
        assert!(!room.at(what).exists());
    }
}
/// S20: a target that cannot be flushed is no trouble with the journal.
#[test]
fn s20_a_target_that_cannot_be_flushed() {
    let bad = |r: &Room| Rules {
        always: vec![(Call::Flush, r"\b".into(), 23)],
        ..two_drives(r)
    };
    let (room, w) = world("s20", &[("a/1", "one"), ("b/", "")], bad);
    let r = w.job(&moved(&room, &["a/1"], "b"), replace);
    assert!(!matches!(r, Err(Trouble::Journal(_))), "{r:?}");
    assert_eq!(read(&room, "a/1").as_deref(), Some("one"));
}

// --- found on the way ----------------------------------------------------

/// N1: Windows says that the flush of a file writes that file. It does not say
/// so of its other streams, so each has its own.
#[test]
fn n1_every_stream_is_flushed() {
    let (room, w) = world(
        "n1",
        &[("a/1", "one"), ("a/1:side", "s"), ("b/", "")],
        plain_rules,
    );
    w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    let log = w.lab.log();
    let named = log.iter().position(|l| l.call == Call::Rename).unwrap();
    let flushed = |l: &Line| l.call == Call::Flush && ends_with(&l.at, ".tmp:side:$data");
    assert!(log[..named].iter().any(flushed));
}
/// N2: a new worker sees names that no disk has yet, when only the last one
/// was killed. It has to flush them before it writes down what it saw.
#[test]
fn n2_what_a_new_worker_sees_is_on_the_disk() {
    let case = case("on one drive");
    for n in (1..calls(case, Kind::Copy)).step_by(3) {
        repair_in_order(case, Kind::Copy, n, None).unwrap_or_else(|e| panic!("{n}: {e}"));
    }
}
/// N3: nobody can flush what Windows writes into a protected folder. When a
/// power cut took it, its source comes back out of the bin.
#[test]
fn n3_what_the_power_took_from_a_protected_folder() {
    let case = case("moved into a protected folder");
    let go = |stop| {
        let set = set(case, Kind::Copy);
        let rules = (case.rules)(&set.room);
        let world = World::new(&set.room, Rules { stop, ..rules }).unwrap();
        let _ = world.job(&(case.ask)(&set.room), case.answer);
        (set.room, world)
    };
    let log = go(None).1.lab.log();
    let shells = log.iter().filter(|l| l.call == Call::Shell);
    // The first one copies, the next one takes the first source away.
    let (first, last) = (shells.map(|l| l.n).nth(1).unwrap(), log.last().unwrap().n);
    for n in first..last {
        let (room, w) = go(Some(Stop::After(n)));
        drop(w);
        fs::write(room.at("b/one (2).txt"), "\0\0\0").unwrap();
        let w = World::new(&room, (case.rules)(&room)).unwrap();
        let open = !w.engine.open_jobs().is_empty();
        w.repair(case.answer).unwrap();
        let ends = w.engine.jobs().pop().unwrap().settled.unwrap();
        if open {
            assert_eq!(read(&room, "a/one.txt").as_deref(), Some("one"), "{n}");
            assert_eq!(ends[0].end, End::Failed(Trouble::Differs), "{n}: {ends:?}");
        }
    }
}
/// N6: only the worker was killed, and the next one reads records that no disk
/// has yet. It renames because of them. When the power goes then, they have to
/// be there, or the one after it does all of that once more.
#[test]
fn n6_what_a_new_worker_reads_is_on_the_disk() {
    let case = case("copy both");
    for n in 1..=calls(case, Kind::Copy) {
        let set = set(case, Kind::Copy);
        let stop = Some(Stop::After(n));
        let first = Lab::new(
            set.room.path(),
            Rules {
                stop,
                ..forgetful(case, &set.room, n)
            },
        );
        if let Ok(world) = World::over(first.clone()) {
            go_on(case, Kind::Copy, &set, &world)
        }
        let next = Lab::new(
            set.room.path(),
            Rules {
                memory: first.disk.clone(),
                ..forgetful(case, &set.room, n)
            },
        );
        drop(first);
        let world = World::over(next.clone()).unwrap();
        let read = format!("{:?}", world.engine.jobs());
        drop(world);
        next.lose();
        let there = format!("{:?}", journal::jobs_in(&set.room.at("home")));
        assert_eq!(there, read, "killed after {n}");
    }
}
/// N7: N3, and in the repair of that the power goes again. The source is back
/// by then, and the record still says that it lies in the bin.
#[test]
fn n7_a_source_that_is_back_from_the_bin() {
    let case = case("moved into a protected folder");
    let go = |set: &Set, stop: Option<u64>| {
        let stop = stop.map(Stop::After);
        let rules = (case.rules)(&set.room);
        World::new(&set.room, Rules { stop, ..rules })
    };
    let begun = |stop| {
        let set = set(case, Kind::Copy);
        let w = go(&set, stop).unwrap();
        let _ = w.job(&(case.ask)(&set.room), case.answer);
        (set, w.lab.log())
    };
    // Both sources are in the bin after this, and the job is not settled yet.
    let log = begun(None).1;
    let last = log.iter().rfind(|l| l.call == Call::Shell).unwrap().n;
    for m in 1.. {
        let (set, _) = begun(Some(last));
        fs::write(set.room.at("b/one (2).txt"), "\0\0\0").unwrap();
        let over = go(&set, Some(m)).is_ok_and(|w| {
            let _ = w.repair(case.answer);
            !w.lab.stopped()
        });
        let w = go(&set, None).unwrap();
        w.repair(case.answer).unwrap();
        let ends = w.engine.jobs().pop().unwrap().settled.unwrap();
        assert_eq!(read(&set.room, "a/one.txt").as_deref(), Some("one"), "{m}");
        assert_eq!(ends[0].end, End::Failed(Trouble::Differs), "{m}: {ends:?}");
        if over {
            break;
        }
    }
}
/// N8: a file went to the bin and its process ended. The next one is refused
/// an answer when it asks where the file is. That is no reason to call it lost,
/// or to say that it stayed.
#[test]
fn n8_the_disk_does_not_say_where_it_is() {
    for name in ["to the bin", "moved into a protected folder"] {
        let case = case(name);
        let begun = |stop: Option<u64>| {
            let set = set(case, Kind::Copy);
            let rules = Rules {
                stop: stop.map(Stop::After),
                ..(case.rules)(&set.room)
            };
            let log = go(case, Kind::Copy, &set, rules).unwrap().lab.log();
            (set, log)
        };
        let log = begun(None).1;
        let last = log.iter().rfind(|l| l.call == Call::Shell).unwrap().n;
        for code in [5, 32] {
            for n in 1.. {
                let (set, _) = begun(Some(last));
                let rules = Rules {
                    fail: Some((n, code)),
                    ..(case.rules)(&set.room)
                };
                let mut over = false;
                if let Ok(w) = World::new(&set.room, rules) {
                    let _ = w.repair(case.answer);
                    over = w.lab.count() < n
                }
                repaired(case.gone, case, &set)
                    .unwrap_or_else(|why| panic!("{name}, {code} at {n}: {why}"));
                if over {
                    break;
                }
            }
        }
    }
}
/// N5: half of what is written on a folder is there after a cut. It is written
/// over, and what somebody else has put there is not.
#[test]
fn n5_half_a_stream_on_a_folder() {
    let all = [("a/d/1", "one"), ("a/d:side", "side of d"), ("b/", "")];
    for half in [
        "side",
        "\0\0\0\0 of d",
        "\0\0\0\0\0\0\0\0\0",
        "",
        "by the user",
    ] {
        let ours = half != "by the user";
        for n in opened().. {
            let (room, w) = world("n5", &all, |r| Rules {
                stop: Some(Stop::After(n)),
                ..two_drives(r)
            });
            let _ = w.job(&moved(&room, &["a/d"], "b"), replace);
            let stopped = w.lab.stopped();
            drop(w);
            // Only while its source is there is it looked at again.
            let there = room.at("b/d:side").exists() && room.at("a/d").exists();
            if there {
                fs::write(room.at("b/d:side"), half).unwrap()
            }
            let w = World::new(&room, two_drives(&room)).unwrap();
            w.repair(replace).unwrap();
            assert!(has(&room, "side of d"), "{half:?} after {n}");
            let now = read(&room, "b/d:side");
            let open = w.lab.log().iter().any(|l| l.call == Call::Remove);
            if there && ours && open {
                assert_eq!(now.as_deref(), Some("side of d"), "{half:?} after {n}")
            }
            if there && !ours {
                assert_eq!(now.as_deref(), Some(half), "after {n}")
            }
            if !stopped {
                break;
            }
        }
    }
}
/// N4: W9 once more, for the source of a move into a protected folder.
#[test]
fn n4_another_source_goes_to_the_bin() {
    let case = case("moved into a protected folder");
    let set = set(case, Kind::Copy);
    let at = set.room.at("a/one.txt");
    let shells = AtomicU64::new(0);
    let save = move || {
        deed(&at, Deed::Save, "saved");
    };
    let rules = Rules {
        hook: before(
            move |c, _| c == Call::Shell && shells.fetch_add(1, SeqCst) == 1,
            Box::new(save),
        ),
        ..(case.rules)(&set.room)
    };
    let w = World::new(&set.room, rules).unwrap();
    let r = w.job(&(case.ask)(&set.room), case.answer).unwrap();
    assert_eq!(read(&set.room, "a/one.txt").as_deref(), Some("saved"));
    assert_eq!(read(&set.room, "b/one (2).txt").as_deref(), Some("one"));
    let stays = Note::Stays(Trouble::Changed);
    assert!(r.ends[0].notes.contains(&stays), "{:?}", r.ends);
}
