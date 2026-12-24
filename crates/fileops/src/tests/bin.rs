//! What lies in the bin: back to where it was, or gone for good. Only ever the
//! pretended bins of the lab. The owner's is never asked.
use super::{found::*, worker::*, world::Report, world::*};
use crate::{job::*, lab::*, names::plain, plan::*, run::*, sys::*, talk::Hear};
use std::{
    fs,
    path::{Path, PathBuf},
};

const BIN: &str = "$Recycle.Bin/S-1-5-21-0-0-0-1";
/// Things in the bin of a drive: the name there, where it was, and what is in
/// it. `d/in.txt` is a file in a folder that was thrown away.
fn thrown(room: &Room, drive: &str, all: &[(&str, &str, &str)]) {
    for (id, from, content) in all {
        let top = id.split('/').next().unwrap();
        files(
            room,
            &[
                (&format!("{drive}{BIN}/$R{id}"), content),
                (&format!("{drive}{BIN}/$I{top}"), from),
            ],
        )
    }
}
fn lies(room: &Room, drive: &str, id: &str) -> PathBuf {
    room.at(&format!("{drive}{BIN}/$R{id}").replace('/', r"\"))
}
/// What a bin holds, by the names there, its notes included.
fn in_the_bin(room: &Room, drive: &str) -> Vec<String> {
    let list = fs::read_dir(room.at(&format!("{drive}{BIN}")));
    let list = list.into_iter().flatten().flatten();
    let mut all: Vec<_> = list
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}
fn restore(room: &Room, ids: &[&str]) -> Ask {
    Ask::Restore(ids.iter().map(|id| lies(room, "", id)).collect())
}
fn skip(_: &Question) -> Answer {
    Answer::Skip
}
/// The reasons why some of it was not done, by the path the user knows.
fn why_not(room: &Room, r: &Report) -> Vec<(String, Trouble)> {
    let all = r.not.iter().map(|(p, e)| {
        let End::Failed(why) = &e.end else {
            panic!("{r:?}")
        };
        let p = p.strip_prefix(room.path()).unwrap_or(p);
        (p.to_string_lossy().replace('\\', "/"), why.clone())
    });
    all.collect()
}

// --- back ----------------------------------------------------------------

/// Many at once: into a folder that is there, into folders that are not, over
/// a file that has the name by now, a whole folder, and what had been thrown
/// away out of that folder before it went itself.
#[test]
fn it_comes_back_to_where_it_was() {
    let room = Room::new("bin-back");
    files(&room, &[("a/there.txt", "there"), ("c/", "")]);
    thrown(
        &room,
        "",
        &[
            ("8.txt", "whole/in/side.txt", "side"),
            ("7.txt", "whole/before.txt", "before"),
            ("1.txt", "a/one.txt", "one"),
            ("2.txt", "gone/deep/two.txt", "two"),
            ("3.txt", "gone/deep/three.txt", "three"),
            ("4", "gone/other/four", "four"),
            ("5.txt", "a/there.txt", "older"),
            ("6/inside.txt", "whole", "inside"),
        ],
    );
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let (first, before) = (shown(&seen(&room)), everything(&room));
    let all = [
        "8.txt", "7.txt", "1.txt", "2.txt", "3.txt", "4", "5.txt", "6",
    ];
    let r = w.job(&restore(&room, &all), replace).unwrap();
    assert!(r.all_done() && r.not.is_empty(), "{r:#?}");
    let after = [
        "a/",
        "a/one.txt=one",
        "a/there.txt=older",
        "c/",
        "gone/",
        "gone/deep/",
        "gone/deep/three.txt=three",
        "gone/deep/two.txt=two",
        "gone/other/",
        "gone/other/four=four",
        "whole/",
        "whole/before.txt=before",
        "whole/in/",
        "whole/in/side.txt=side",
        "whole/inside.txt=inside",
    ];
    assert_eq!(shown(&seen(&room)), after);
    // What had the name went to the bin, as with every Replace.
    let bin = w.lab.in_bin();
    let there = room.at(r"a\there.txt").to_string_lossy().into_owned();
    assert_eq!(bin.keys().collect::<Vec<_>>(), [&there]);

    // Taken back: all of it is in the bin again, and nothing else has gone.
    for _ in 0..2 {
        let undone = w.turn(r.id, Kind::Undo).unwrap();
        assert!(undone.all_done(), "{undone:#?}");
        assert_eq!(shown(&seen(&room)), first);
        nothing_lost(&[], &room, &before).unwrap();
        let redone = w.turn(r.id, Kind::Redo).unwrap();
        assert!(redone.all_done(), "{redone:#?}");
        assert_eq!(shown(&seen(&room)), after);
    }
    clean(&room).unwrap()
}

/// A name that is taken is asked about before anything is done, and again when
/// it was taken in the last moment. A folder is never put into another one.
#[test]
fn a_taken_name_is_asked_about() {
    let all = [("1.txt", "a/one.txt", "one"), ("2/in.txt", "a/d", "in")];
    let set = |rules: fn(&Room) -> Rules| {
        let room = Room::new("bin-taken");
        files(&room, &[("a/", "")]);
        thrown(&room, "", &all);
        let w = World::new(&room, rules(&room)).unwrap();
        (room, w)
    };
    let there = [("a/one.txt", "newer"), ("a/d/kept.txt", "kept")];
    for (answer, want) in [
        (
            both as fn(&Question) -> Answer,
            vec![
                "a/",
                "a/d (2)/",
                "a/d (2)/in.txt=in",
                "a/d/",
                "a/d/kept.txt=kept",
                "a/one (2).txt=one",
                "a/one.txt=newer",
            ],
        ),
        (
            skip,
            vec!["a/", "a/d/", "a/d/kept.txt=kept", "a/one.txt=newer"],
        ),
    ] {
        let (room, w) = set(plain_rules);
        files(&room, &there);
        let ask = restore(&room, &["1.txt", "2"]);
        let draft = w.engine.plan(1, &ask);
        let of = |q: &Question| (q.to.clone().unwrap(), q.answers.contains(&Answer::Replace));
        let asked: Vec<_> = draft.questions.iter().map(of).collect();
        let want_asked = [(room.at(r"a\one.txt"), true), (room.at(r"a\d"), false)];
        assert_eq!(asked, want_asked);
        let before = everything(&room);
        w.job(&ask, answer).unwrap();
        assert_eq!(shown(&seen(&room)), want);
        nothing_lost(&[], &room, &before).unwrap()
    }
    // Two of one name were thrown away one after the other.
    let (room, w) = set(plain_rules);
    thrown(&room, "", &[("3.txt", "a/one.txt", "another one")]);
    let r = w.job(&restore(&room, &["1.txt", "3.txt"]), both).unwrap();
    assert!(r.all_done(), "{r:?}");
    assert_eq!(
        shown(&seen(&room)),
        ["a/", "a/one (2).txt=another one", "a/one.txt=one"]
    );
    // Somebody takes it when Windows is about to give it.
    let (room, w) = set(|room| {
        let at = room.at("a/one.txt");
        let comes = Box::new(move || fs::write(&at, "just now").unwrap());
        Rules {
            hook: before(|call, _| call == Call::Shell, comes),
            ..plain_rules(room)
        }
    });
    let r = w.job(&restore(&room, &["1.txt"]), both).unwrap();
    let now = shown(&seen(&room));
    let named = r.ends[0].notes.iter().any(|n| matches!(n, Note::Named(_)));
    assert!(r.all_done() && (named || r.asked.len() == 1), "{r:?}");
    assert_eq!(now, ["a/", "a/one (2).txt=one", "a/one.txt=just now"]);
}
/// The name is taken after the plan and before the job has looked: that is
/// asked as well, with every answer there is.
#[test]
fn a_name_that_was_taken_since_is_asked_about() {
    let room = Room::new("bin-late");
    files(&room, &[("a/", "")]);
    thrown(&room, "", &[("1.txt", "a/one.txt", "one")]);
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let id = begin(&w, &restore(&room, &["1.txt"]), replace);
    files(&room, &[("a/one.txt", "since")]);
    let before = everything(&room);
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
        panic!("nothing is asked")
    };
    assert!(matches!(q[0].clash, Clash::Taken(5, _, false, true)));
    let all = [Answer::Both, Answer::Replace, Answer::Skip];
    assert_eq!(q[0].answers, all);
    w.engine.answer(id, &[(0, Answer::Replace)]).unwrap();
    let r = w.engine.run(id, &Unwatched, false);
    assert!(matches!(r, Outcome::Settled(_)), "{r:?}");
    assert_eq!(shown(&seen(&room)), ["a/", "a/one.txt=one"]);
    nothing_lost(&[], &room, &before).unwrap()
}

/// What cannot come back stays where it is, with the reason, and the others
/// come.
#[test]
fn what_cannot_come_back_stays_in_the_bin() {
    let room = Room::new("bin-not");
    files(
        &room,
        &[("a/file", "no folder"), ("b/", ""), ("x.txt", "x")],
    );
    thrown(
        &room,
        "",
        &[
            ("1.txt", "a/one.txt", "one"),
            ("2.txt", "a/two.txt", "two"),
            ("3.txt", "a/three.txt", "three"),
            ("4.txt", "a/file/four.txt", "four"),
            ("5.txt", r"a\..\five.txt", "five"),
        ],
    );
    let note = |id: &str| room.at(&format!("{BIN}/$I{id}"));
    fs::remove_file(note("2.txt")).unwrap();
    fs::write(note("3.txt"), b"nothing that Windows has written").unwrap();
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let place = |id: &str| {
        let at = lies(&room, "", id);
        let at = at.strip_prefix(room.path()).unwrap();
        at.to_string_lossy().replace('\\', "/")
    };
    let mut what = vec![room.at("x.txt"), room.at(&format!("{BIN}/$I1.txt"))];
    let ids = ["1.txt", "2.txt", "3.txt", "4.txt", "5.txt", "6.txt"];
    what.extend(ids.map(|id| lies(&room, "", id)));
    let r = w.job(&Ask::Restore(what), replace).unwrap();
    assert!(r.all_done() && r.ends.len() == 1, "{r:#?}");
    let mut not = why_not(&room, &r);
    not.sort_by_key(|n| n.0.clone());
    let want = [
        (place("2.txt"), Trouble::NoNote),
        (place("3.txt"), Trouble::NoNote),
        (place("5.txt"), Trouble::NoNote),
        (place("6.txt"), Trouble::NotInBin),
        (place("1.txt").replace("/$R", "/$I"), Trouble::NotInBin),
        ("a/file/four.txt".into(), Trouble::Folder),
        ("x.txt".into(), Trouble::NotInBin),
    ];
    for (at, why) in &want {
        assert!(not.contains(&(at.clone(), why.clone())), "{at}: {not:?}")
    }
    assert_eq!(not.len(), want.len());
    let now = shown(&seen(&room));
    assert_eq!(
        now,
        ["a/", "a/file=no folder", "a/one.txt=one", "b/", "x.txt=x"]
    );
}
/// The drive had another letter when it went. It is still this drive, and
/// nothing goes to the one that has the letter now.
#[test]
fn a_drive_with_another_letter_is_still_the_same() {
    let room = Room::new("bin-letter");
    files(&room, &[("b/x/", "")]);
    thrown(&room, "b/", &[("1.txt", "x", "one"), ("2.txt", "x", "two")]);
    let note = |id: &str, from: &str| {
        let at = room.at(&format!("b/{BIN}/$I{id}"));
        fs::write(at, crate::bin::note(Path::new(from))).unwrap()
    };
    note("1.txt", r"Q:\x\one.txt");
    note("2.txt", r"\\server\share\x\two.txt");
    let w = World::new(&room, two_drives(&room)).unwrap();
    let what = ["1.txt", "2.txt"].map(|id| lies(&room, "b/", id));
    let r = w.job(&Ask::Restore(what.into()), replace).unwrap();
    assert!(r.all_done() && r.not.is_empty(), "{r:#?}");
    assert_eq!(
        shown(&seen(&room)),
        ["b/", "b/x/", "b/x/one.txt=one", "b/x/two.txt=two"]
    );
}
/// Into a folder where only an administrator may write, Windows gives it back
/// and asks for that itself.
#[test]
fn into_a_protected_folder() {
    let room = Room::new("bin-protected");
    files(&room, &[("b/", "")]);
    thrown(&room, "", &[("1.txt", "b/one.txt", "one")]);
    let rules = Rules {
        protected: vec![room.at("b")],
        ..Rules::default()
    };
    let w = World::new(&room, rules).unwrap();
    let r = w.job(&restore(&room, &["1.txt"]), replace).unwrap();
    assert!(r.all_done(), "{r:#?}");
    assert_eq!(shown(&seen(&room)), ["b/", "b/one.txt=one"]);
}
/// A disk with exFAT has a bin and no lasting IDs.
#[test]
fn from_a_drive_without_ids() {
    let room = Room::new("bin-exfat");
    files(&room, &[("b/", "")]);
    thrown(
        &room,
        "b/",
        &[
            ("1.txt", "b/x/one.txt", "one"),
            ("2.txt", "b/two.txt", "two"),
        ],
    );
    let w = World::new(&room, a_stick(&room)).unwrap();
    let r = w
        .job(&Ask::Restore(vec![lies(&room, "b/", "1.txt")]), replace)
        .unwrap();
    assert!(r.all_done(), "{r:#?}");
    let after = ["b/", "b/x/", "b/x/one.txt=one"];
    assert_eq!(shown(&seen(&room)), after);
    let ask = Ask::EmptyBin(Some(room.at("b")));
    let r = w.job(&ask, replace).unwrap();
    assert!(r.all_done() && r.ends.len() == 1, "{r:#?}");
    assert_eq!(shown(&seen(&room)), after);
    assert_eq!(in_the_bin(&room, "b/"), ["$I1.txt"]);
}

// --- for good ------------------------------------------------------------

/// The room with three things in the bin of its drive, one of them a folder,
/// and one in that of `b`.
fn full(what: &str) -> Room {
    let room = Room::new(what);
    files(&room, &[("a/x", "x"), ("b/y", "y")]);
    thrown(
        &room,
        "",
        &[
            ("1.txt", "a/one.txt", "one"),
            ("2/in/deep.txt", "a/d", "deep"),
            ("2/side.txt", "a/d", "side"),
            ("3.txt", "a/three.txt", "!three"),
        ],
    );
    thrown(&room, "b/", &[("4.txt", "b/four.txt", "four")]);
    room
}
/// The one question, with how many there are and how large they are.
fn the_question(draft: &Draft) -> (Clash, PathBuf, Vec<Answer>) {
    let [q] = &draft.questions[..] else {
        panic!("{:?}", draft.questions)
    };
    (q.clash.clone(), q.from.clone(), q.answers.clone())
}
/// Yes was said to so many files of that size. Whatever came into the bin
/// since, or is another one now, or was taken out, stays.
#[test]
fn only_what_was_there_goes_for_good() {
    let room = full("bin-empty");
    let w = World::new(&room, two_drives(&room)).unwrap();
    let ask = Ask::EmptyBin(Some(room.at("a")));
    let mut draft = w.engine.plan(1, &ask);
    let size = ["one", "deep", "side", "!three"].map(str::len);
    let clash = Clash::EmptyBin(3, size.iter().sum::<usize>() as u64);
    let answers = vec![Answer::Yes, Answer::Skip];
    assert_eq!(the_question(&draft), (clash, room.at("a"), answers));
    assert_eq!(draft.plan.about.count, 3);
    // Nothing goes while nobody has said yes.
    draft.answer(&*w.lab, &[(0, Answer::Both)]);
    assert_eq!(draft.questions.len(), 1);

    thrown(
        &room,
        "",
        &[
            ("5.txt", "a/five.txt", "came later"),
            ("2/new.txt", "a/d", "put into it"),
        ],
    );
    fs::write(lies(&room, "", "1.txt"), "written since").unwrap();
    // The user has taken it out with Explorer.
    fs::rename(lies(&room, "", "3.txt"), room.at("a/three.txt")).unwrap();
    draft.answer(&*w.lab, &[(0, Answer::Yes)]);
    let r = w.begin(draft, replace).unwrap();
    let ended = |why: &Trouble| {
        let mut ends = r.ends.iter();
        ends.any(|e| e.end == End::Failed(why.clone()))
    };
    assert!(ended(&Trouble::Changed) && ended(&Trouble::Missing));
    assert!(ended(&Trouble::NotEmpty), "{r:#?}");
    let now = tree(room.path());
    let content = |id: &str| now.get(&format!("{BIN}/$R{id}")).map(String::as_str);
    assert_eq!(content("1.txt"), Some("written since"));
    assert_eq!(content("5.txt"), Some("came later"));
    assert_eq!(content("2/new.txt"), Some("put into it"));
    assert_eq!(
        (content("2/side.txt"), content("2/in/deep.txt")),
        (None, None)
    );
    assert_eq!(read(&room, "a/three.txt").as_deref(), Some("!three"));
    // Each that is still there has its note, and can come back.
    for id in ["1.txt", "2", "5.txt"] {
        assert!(in_the_bin(&room, "").contains(&format!("$I{id}")), "{id}")
    }
    assert_eq!(in_the_bin(&room, "b/"), ["$I4.txt", "$R4.txt"]);
    // The report names them as the user knows them.
    let report = w.engine.report(r.id).unwrap();
    let rest: Vec<_> = report.rest.iter().map(|r| r.0.clone()).collect();
    assert!(rest.contains(&room.at(r"a\one.txt")), "{rest:?}");
    assert!(rest.contains(&room.at(r"a\d")), "{rest:?}");
}
/// All drives at once, or one, and the notes go with their files. It cannot be
/// taken back, and is not offered to be.
#[test]
fn the_whole_bin_goes() {
    for all in [false, true] {
        let room = full("bin-whole");
        let w = World::new(&room, two_drives(&room)).unwrap();
        let first = shown(&seen(&room));
        let drive = (!all).then(|| room.at("a"));
        let draft = w.engine.plan(1, &Ask::EmptyBin(drive.clone()));
        let (count, size) = if all { (4, 21) } else { (3, 17) };
        assert_eq!(the_question(&draft).0, Clash::EmptyBin(count, size));
        let r = w.job(&Ask::EmptyBin(drive), replace).unwrap();
        assert!(r.all_done() && r.not.is_empty(), "{r:#?}");
        assert!(in_the_bin(&room, "").is_empty());
        assert_eq!(in_the_bin(&room, "b/").is_empty(), all);
        assert_eq!(shown(&seen(&room)), first);
        assert!(!w.engine.past()[0].can);
        let why = w.turn(r.id, Kind::Undo).unwrap_err();
        assert_eq!(why[0].1, Trouble::NotInBin);
        // An empty one asks nothing and says nothing.
        let r = w.job(&Ask::EmptyBin(Some(room.at("a"))), replace).unwrap();
        assert!(r.ends.is_empty() && r.not.is_empty(), "{r:#?}");
    }
}
/// No is no, and closing the question as well.
#[test]
fn nothing_goes_without_a_yes() {
    let room = full("bin-no");
    let w = World::new(&room, two_drives(&room)).unwrap();
    let first = tree(room.path());
    let r = w.job(&Ask::EmptyBin(None), skip).unwrap();
    assert!(r.ends.is_empty(), "{r:#?}");
    assert_eq!(tree(room.path()), first);
}
/// A link where the bin should be leads to a folder that is none, whatever the
/// names in it are.
#[test]
fn what_a_link_leads_to_is_no_bin() {
    let room = Room::new("bin-link");
    let user = BIN.rsplit('/').next().unwrap();
    let other = format!("other/{user}");
    files(
        &room,
        &[
            ("$Recycle.Bin/", ""),
            (&format!("{other}/$R1"), "one"),
            (&format!("{other}/$I1"), "a/one"),
        ],
    );
    let at = |s: &str| room.at(&s.replace('/', r"\"));
    junction(&at(BIN), &at(&other));
    let w = World::new(&room, plain_rules(&room)).unwrap();
    let first = tree(&room.at("other"));
    let r = w.job(&Ask::EmptyBin(None), replace).unwrap();
    assert_eq!((r.ends.len(), r.not.len()), (0, 1), "{r:?}");
    let r = w.job(&restore(&room, &["1"]), replace).unwrap();
    assert_eq!(why_not(&room, &r)[0].1, Trouble::NotInBin);
    assert_eq!(tree(&room.at("other")), first);
}
/// A note stays when something has the name of what it was about, whoever put
/// it there: without the note nobody would find it.
#[test]
fn a_note_that_is_needed_again_stays() {
    let room = full("bin-again");
    let at = lies(&room, "", "1.txt");
    let comes = Box::new(move || {
        assert!(fs::symlink_metadata(&at).is_err(), "that is too soon");
        fs::write(&at, "just now").unwrap()
    });
    let rules = Rules {
        hook: before(
            |call, at| call == Call::Flush && !plain(at).to_string_lossy().contains("home"),
            comes,
        ),
        ..two_drives(&room)
    };
    let w = World::new(&room, rules).unwrap();
    let r = w.job(&Ask::EmptyBin(Some(room.at("a"))), replace).unwrap();
    assert!(r.all_done(), "{r:?}");
    assert_eq!(in_the_bin(&room, ""), ["$I1.txt", "$R1.txt"]);
}
/// Something without a note is in nobody's list, and a note without its file
/// may be about one that is just coming. Neither is counted, and both stay.
#[test]
fn what_nobody_can_see_is_not_touched() {
    let room = full("bin-unseen");
    fs::remove_file(room.at(&format!("{BIN}/$I3.txt"))).unwrap();
    fs::remove_file(lies(&room, "", "1.txt")).unwrap();
    files(&room, &[(&format!("{BIN}/desktop.ini"), "of Windows")]);
    let w = World::new(&room, two_drives(&room)).unwrap();
    let ask = Ask::EmptyBin(Some(room.at("a")));
    let draft = w.engine.plan(1, &ask);
    assert_eq!(the_question(&draft).0, Clash::EmptyBin(1, 8));
    let r = w.job(&ask, replace).unwrap();
    assert!(r.all_done(), "{r:#?}");
    let left = ["$I1.txt", "$R3.txt", "desktop.ini"];
    assert_eq!(in_the_bin(&room, ""), left);
}
/// A drive that is never changed keeps its bin, also when all are emptied, and
/// nothing comes back out of it.
#[test]
fn a_drive_that_is_never_changed_keeps_its_bin() {
    let room = full("bin-never");
    let b = drive(2, Fs::Ntfs).id;
    let rules = Rules {
        never: vec![b],
        ..two_drives(&room)
    };
    let w = World::new(&room, rules).unwrap();
    let r = w.job(&Ask::EmptyBin(None), replace).unwrap();
    assert!(r.all_done(), "{r:#?}");
    let never = |r: &Report| {
        let mut why = r.not.iter().map(|n| n.1.end.clone());
        why.next() == Some(End::Failed(Trouble::Never)) && why.next().is_none()
    };
    assert!(never(&r), "{r:#?}");
    assert_eq!(in_the_bin(&room, "b/"), ["$I4.txt", "$R4.txt"]);
    let r = w.job(&Ask::Restore(vec![lies(&room, "b/", "4.txt")]), replace);
    assert!(never(&r.unwrap()));
    assert_eq!(in_the_bin(&room, "b/"), ["$I4.txt", "$R4.txt"]);
}
/// "Stop" is looked at before every single one, and a job that was cut does
/// not go on with it. What is left can still come back.
#[test]
fn it_stops_when_it_is_told_to_and_does_not_go_on_by_itself() {
    let removed = |w: &World| {
        let log = w.lab.log().into_iter();
        log.filter(|l| l.call == Call::Remove).map(|l| l.n).next()
    };
    let all = ["one", "deep", "side", "!three"];
    let ask = |room: &Room| Ask::EmptyBin(Some(room.at("a")));
    let room = full("bin-stop");
    let w = World::new(&room, two_drives(&room)).unwrap();
    w.job(&ask(&room), replace).unwrap();
    let first = removed(&w).unwrap();
    for cut in [false, true] {
        let room = full("bin-stop");
        let rules = Rules {
            stop: cut.then_some(Stop::After(first)),
            ..two_drives(&room)
        };
        let before = everything(&room);
        let mut w = World::new(&room, rules).unwrap();
        w.cancel = (!cut).then_some(first);
        let r = w.job(&ask(&room), replace);
        drop(w);
        if cut {
            let w = World::new(&room, two_drives(&room)).unwrap();
            let r = w.repair(replace).unwrap();
            let left = |e: &Ended| e.end == End::Failed(Trouble::Left);
            assert!(r[0].ends.iter().any(left), "{r:#?}")
        } else {
            let ended = |e: &Ended| e.end == End::Cancelled;
            assert!(r.as_ref().unwrap().ends.iter().any(ended), "{r:#?}")
        }
        let now = tree(room.path());
        let left = all.iter().filter(|c| now.values().any(|v| v == **c));
        let left = left.count();
        assert_eq!(left, 3, "one had gone, and no other: {:?}", shown(&now));
        let w = World::new(&room, two_drives(&room)).unwrap();
        let back: Vec<_> = w.lab.in_bin().into_values().collect();
        let r = w.job(&Ask::Restore(back), replace).unwrap();
        assert!(r.all_done(), "{r:#?}");
        nothing_lost(&["one"], &room, &before).unwrap()
    }
}
/// B34: the old file of a Replace that is not over may have to come back out of
/// the bin, and what an open job is to bring back has to be there.
#[test]
fn what_an_open_job_needs_stays_in_the_bin() {
    let all = [("a/1", "new"), ("b/1", "old"), ("b/2", "two")];
    let (room, w) = world("bin-needed", &all, two_drives);
    // The drive goes when the old file has made way.
    let r = w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
    assert!(r.all_done());
    let shell = w.lab.log().into_iter().find(|l| l.call == Call::Shell);
    let n = shell.unwrap().n;
    drop((room, w));
    let (room, w) = world("bin-needed", &all, |r| Rules {
        pull: Some((n + 3, drive(2, Fs::Ntfs).id)),
        ..two_drives(r)
    });
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    let halted = w.engine.run(id, &Unwatched, false);
    assert!(matches!(halted, Outcome::Halted(_)), "{halted:?}");
    w.lab.put_back();
    let job = w.engine.job(id).unwrap();
    assert!(job.state[0].bin.is_some() && job.state[0].placed.is_none());
    thrown(&room, "b/", &[("9.txt", "b/nine.txt", "nine")]);
    let r = w.job(&Ask::EmptyBin(Some(room.at("b"))), replace).unwrap();
    let why = End::Failed(Trouble::InJob(job.plan.number));
    assert_eq!(r.not.iter().map(|n| &n.1.end).collect::<Vec<_>>(), [&why]);
    assert!(r.all_done() && r.ends.len() == 1, "{r:#?}");
    let bin = w.lab.in_bin();
    assert_eq!((bin.len(), read(&room, "b/1")), (1, None));
    let Outcome::Settled(_) = w.engine.run(id, &Unwatched, true) else {
        panic!()
    };
    assert_eq!(read(&room, "b/1").as_deref(), Some("new"));
}

// --- over the pipe -------------------------------------------------------

/// As a window asks for it: which files it is about, in the words of the user,
/// and the end.
#[test]
fn a_window_empties_the_bin_and_takes_something_out() {
    let room = full("bin-pipe");
    let (_, w) = worker(&room, two_drives(&room), 300);
    let window = Window::of(&room);
    let what = vec![lies(&room, "", "1.txt"), lies(&room, "", "2")];
    let n = window.client.ask(Ask::Restore(what));
    let Hear::Begun(id, Kind::Restore, about, _) = window.next(n) else {
        panic!()
    };
    assert_eq!((about.first, about.count), (room.at(r"a\one.txt"), 2));
    assert_eq!(report(window.next(n)).done, 2);
    assert_eq!(read(&room, "a/d/in/deep.txt").as_deref(), Some("deep"));
    let r = report(window.end(window.client.undo(id), replace));
    assert_eq!((r.kind, r.done), (Kind::Undo, 2));

    let n = window.client.ask(Ask::EmptyBin(None));
    let Hear::Asked(round, q, false) = window.next(n) else {
        panic!()
    };
    assert_eq!(q[0].clash, Clash::EmptyBin(4, 21));
    window.client.answer(n, round, vec![(q[0].id, Answer::Yes)]);
    let Hear::Begun(_, Kind::EmptyBin, about, _) = window.next(n) else {
        panic!()
    };
    assert_eq!((about.first, about.count), (PathBuf::new(), 4));
    let r = report(window.next(n));
    assert!(r.rest.is_empty(), "{r:?}");
    assert_eq!(shown(&seen(&room)), ["a/", "a/x=x", "b/", "b/y=y"]);
    drop(window);
    w.join().unwrap().unwrap();
}
/// Two that want the same thing out of the bin, and one that empties it in the
/// same moment: each file is in one place, or was given up by a yes.
#[test]
fn all_at_once() {
    let room = full("bin-at-once");
    let (_, w) = worker(&room, two_drives(&room), 300);
    let back = || vec![lies(&room, "", "1.txt"), lies(&room, "", "3.txt")];
    let asks = [
        Ask::Restore(back()),
        Ask::Restore(back()),
        Ask::EmptyBin(None),
    ];
    std::thread::scope(|s| {
        for ask in asks {
            let window = Window::of(&room);
            s.spawn(move || {
                let answer = |q: &Question| match q.clash {
                    Clash::EmptyBin(..) => Answer::Yes,
                    _ => Answer::Both,
                };
                window.end(window.client.ask(ask), answer)
            });
        }
    });
    let now = tree(room.path());
    for (content, at) in [("one", "a/one.txt"), ("!three", "a/three.txt")] {
        let places: Vec<_> = now.iter().filter(|(_, c)| *c == content).collect();
        let one = places.iter().all(|p| p.0 == at) && places.len() < 2;
        assert!(one, "{content} is at {places:?}")
    }
    w.join().unwrap().unwrap();
    clean(&room).unwrap()
}
