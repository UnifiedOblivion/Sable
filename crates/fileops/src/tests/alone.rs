//! Steps that only show in one situation of their own, for the table in
//! `steps`: each scenario is good as it is, and goes wrong without its step.
use super::{
    found::*,
    order::{self, repair_in_order},
    power::spoiled,
    second_s::Stop as Ends,
    steps::{steps, writes},
    stops::calls,
    third,
    turns::waits,
    world::*,
};
use crate::{
    job::*,
    journal::{Journal, KEPT},
    lab::*,
    plan::*,
    run::*,
    sys::*,
};
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering::*},
};

type Scenario = fn(Option<Step>) -> Result<(), String>;
/// The scenario of this step, if it needs one.
pub fn alone(step: Step) -> Option<Scenario> {
    Some(match step {
        Step::Record(12 | 13) => a_name_that_is_taken,
        Step::Record(14) => cancelled_and_cut,
        Step::Record(15) => changed_before_it_was_read,
        Step::Record(21) => a_temporary_file_that_stays,
        Step::Record(22) => in_use_and_cut,
        Step::Record(24) => put_back_by_hand,
        Step::Record(27) => a_bad_file_and_a_cut,
        Step::Record(28) => a_drive_that_is_let_alone,
        Step::FlushBack => an_old_file_under_another_name,
        Step::FlushJournal | Step::FlushSwap => a_list_and_a_power_cut,
        Step::FlushAgain => a_stick_after_a_cut,
        Step::Proof | Step::ProofOfStreams => a_wrong_byte_in_a_move,
        Step::ProofOfFolder => a_wrong_byte_on_a_folder,
        Step::ProofOfLinks => another_link,
        Step::ProofAgain => a_byte_that_turned,
        Step::ProofOfAside => an_old_file_that_only_looks_the_same,
        Step::FlushCut => refused_and_a_power_cut,
        Step::RoomInBin => two_that_do_not_fit,
        Step::SameFile => another_file_has_the_name,
        Step::SameTemp => somebody_writes_into_ours,
        Step::SameOld => another_file_than_was_shown,
        Step::StaysWithOld => a_drive_that_goes_in_between,
        Step::SameDrive => third::a_folder_that_leads_to_another_drive,
        Step::WholeFolder => third::a_folder_that_cannot_be_read,
        Step::UnseenAgain | Step::KeepsUnseen => a_report_that_nobody_has_seen,
        Step::OneRound => a_name_while_somebody_else_has_the_turn,
        _ => return None,
    })
}
fn is(what: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if what {
        Ok(())
    } else {
        Err(why())
    }
}
/// A temporary file gets its name.
fn naming(call: Call, path: &Path) -> bool {
    call == Call::Rename && ends_with(path, ".tmp")
}
/// Somebody takes the name at the last moment, and the user keeps both.
fn a_name_that_is_taken(without: Option<Step>) -> Result<(), String> {
    let (room, w) = world("late", &[("a/1", "one"), ("b/", "")], |r| {
        let at = r.at("b/1");
        Rules {
            hook: before(naming, Box::new(move || fs::write(&at, "another").unwrap())),
            without,
            ..two_drives(r)
        }
    });
    let r = w.job(&moved(&room, &["a/1"], "b"), both);
    let r = r.map_err(|t| format!("{t:?}"))?;
    let now = shown(&seen(&room));
    let want = ["a/", "b/", "b/1=another", "b/1 (2)=one"];
    is(
        r.asked.len() == 1 && r.all_done() && now.iter().all(|n| want.contains(&n.as_str())),
        || format!("{:?}, there is {now:?}", r.ends),
    )
}
/// The user ends a move while it copies, and its process ends a little later.
/// The next worker does not go on with it.
fn cancelled_and_cut(without: Option<Step>) -> Result<(), String> {
    let go = |cancel, stop, without| {
        let (room, mut w) = world("cancelled", &[("a/1", "one"), ("b/", "")], |r| Rules {
            stop,
            without,
            ..two_drives(r)
        });
        w.cancel = cancel;
        let _ = w.job(&moved(&room, &["a/1"], "b"), replace);
        let log = w.lab.log();
        (room, log)
    };
    let log = go(None, None, None).1;
    let copied = log.iter().find(|l| l.call == Call::Copy).unwrap().n;
    // Then the first thing that goes on record is that.
    let log = go(Some(copied), None, None).1;
    let written = |l: &&Line| l.n > copied && l.call == Call::Flush && !ends_with(&l.at, ".tmp");
    let first = log.iter().find(written).unwrap().n;
    for n in first..log.last().unwrap().n {
        let (room, _) = go(Some(copied), Some(Stop::After(n)), without);
        let w = World::new(&room, two_drives(&room)).unwrap();
        w.repair(replace).map_err(|t| format!("{n}: {t:?}"))?;
        is(room.at("a/1").exists() && !room.at("b/1").exists(), || {
            format!("it went on after Cancel, cut after {n}")
        })?
    }
    Ok(())
}
/// A move to a stick, cut anywhere. Before a source goes, the new file is
/// flushed once more: nobody knows whether that was done.
fn a_stick_after_a_cut(without: Option<Step>) -> Result<(), String> {
    let case = CASES.iter().find(|c| c.name == "to a stick").unwrap();
    for n in 1..=calls(case, Kind::Copy) {
        repair_in_order(case, Kind::Copy, n, without).map_err(|e| format!("after {n}: {e}"))?;
    }
    Ok(())
}
/// Each write of a move, of files and of a stream, with a wrong byte in it.
fn a_wrong_byte_in_a_move(without: Option<Step>) -> Result<(), String> {
    let case = CASES.iter().find(|c| c.name == "to another drive").unwrap();
    for n in writes(case, Kind::Copy) {
        for seed in 1..6 {
            spoiled((case, Kind::Copy, n, seed), without)?;
        }
    }
    Ok(())
}
/// The same for what is written on a folder that is copied. Its source stays,
/// and the user hears that the stream did not come along.
fn a_wrong_byte_on_a_folder(without: Option<Step>) -> Result<(), String> {
    let all = [("a/d/1", "one"), ("a/d:side", "side"), ("b/", "")];
    let go = |spoil| {
        let (room, w) = world("onfolder", &all, |r| Rules {
            spoil,
            without,
            ..two_drives(r)
        });
        let r = w.job(&copy(&room, &["a/d"], "b"), replace).unwrap();
        (room, r, w.lab.log())
    };
    let log = go(None).2;
    for l in log.iter().filter(|l| ends_with(&l.at, r"\d:side:$data")) {
        let (room, r, _) = go(Some((l.n, 1)));
        let same = read(&room, "b/d:side").as_deref() == Some("side");
        let said = r.ends.iter().any(|e| e.notes.contains(&Note::Streams));
        is(same || said, || format!("{l:?}: {:?}", r.ends))?
    }
    Ok(())
}
/// A source that was written to after the plan and before it was read. Cut
/// anywhere, that one is the source, and it goes when its copy is there.
fn changed_before_it_was_read(without: Option<Step>) -> Result<(), String> {
    for n in opened().. {
        let (room, w) = world("again", &[("a/1", "one"), ("b/", "")], |r| Rules {
            stop: Some(Stop::After(n)),
            without,
            ..two_drives(r)
        });
        let draft = w.engine.plan(7, &moved(&room, &["a/1"], "b"));
        fs::write(room.at("a/1"), "newer").unwrap();
        if draft.refused.is_none() {
            let _ = w.begin(draft, replace);
        }
        let stopped = w.lab.stopped();
        drop(w);
        let w = World::new(&room, two_drives(&room)).unwrap();
        w.repair(replace).map_err(|t| format!("{n}: {t:?}"))?;
        let now = shown(&seen(&room));
        if w.engine
            .jobs()
            .pop()
            .is_some_and(|j| !j.plan.items.is_empty())
        {
            is(now == ["a/", "b/", "b/1=newer"], || {
                format!("after {n}: there is {now:?}")
            })?
        }
        if !stopped {
            break;
        }
    }
    Ok(())
}
/// The user ends a job, and what it had written cannot be removed just then.
/// The next worker does that.
fn a_temporary_file_that_stays(without: Option<Step>) -> Result<(), String> {
    let all = [("a/1", "one"), ("b/", "")];
    let mut left = 0;
    for n in opened().. {
        let (room, mut w) = world("stray", &all, |r| Rules {
            always: vec![(Call::Remove, ".tmp".into(), 5)],
            without,
            ..two_drives(r)
        });
        w.cancel = Some(n);
        let _ = w.job(&copy(&room, &["a/1"], "b"), replace);
        let count = w.lab.count();
        drop(w);
        left += u64::from(clean(&room).is_err());
        let w = World::new(&room, two_drives(&room)).unwrap();
        w.repair(replace).map_err(|t| format!("{n}: {t:?}"))?;
        clean(&room).map_err(|why| format!("cancelled at {n}: {why}"))?;
        if n >= count {
            break;
        }
    }
    is(left > 0, || "it was never left".into())
}
/// Somebody was writing to a file while it was copied, and the process ends.
fn in_use_and_cut(without: Option<Step>) -> Result<(), String> {
    for n in opened().. {
        let (stopped, end) = noted(
            &[("a/1", "one"), ("b/", "")],
            plain_rules,
            &Note::InUse,
            n,
            without,
        );
        if let Some(end) = end {
            is(end.notes.contains(&Note::InUse), || {
                format!("after {n}: {end:?}")
            })?
        }
        if !stopped {
            break;
        }
    }
    Ok(())
}
/// The old file is set aside, somebody takes its name, and the user keeps both.
/// So nothing replaces the old one, and it comes back under another name. That
/// is said when it is on the disk.
fn an_old_file_under_another_name(without: Option<Step>) -> Result<(), String> {
    let (room, w) = world("back", &[("a/1", "new"), ("b/1", "old")], |r| {
        let at = r.at("b/1");
        Rules {
            volumes: vec![(r.at("home"), drive(9, Fs::Ntfs))],
            hook: before(naming, Box::new(move || fs::write(&at, "another").unwrap())),
            without,
            ..no_bin(r)
        }
    });
    let first = |q: &Question| match &q.clash {
        Clash::Taken(3, ..) => replace(q),
        _ => both(q),
    };
    let r = w.job(&copy(&room, &["a/1"], "b"), first);
    let r = r.map_err(|t| format!("{t:?}"))?;
    let old = |n: &Note| match n {
        Note::OldNamed(name) => fs::read_to_string(room.at("b").join(name.os())).ok(),
        _ => None,
    };
    let old = r.ends[0].notes.iter().find_map(old);
    is(old.as_deref() == Some("old"), || {
        format!("{:?}, there is {:?}", r.ends, shown(&seen(&room)))
    })?;
    order::check(&w.lab.log(), vec![], false).map(|_| ())
}
/// Somebody writes to an old file that is set aside, and it keeps its size and
/// its time. Yes was not said to that.
fn an_old_file_that_only_looks_the_same(without: Option<Step>) -> Result<(), String> {
    let (room, w) = world("looks", &[("a/1", "new"), ("b/1", "older")], |r| {
        let b = r.at("b");
        let write = move || {
            let list = fs::read_dir(&b).unwrap().flatten();
            let home = list.map(|e| e.path()).find(|p| p.is_dir()).unwrap();
            let when = fs::metadata(home.join("1")).unwrap().modified().unwrap();
            fs::write(home.join("1"), "OLDER").unwrap();
            let file = fs::File::options().write(true).open(home.join("1"));
            file.unwrap().set_modified(when).unwrap()
        };
        Rules {
            hook: before(naming, Box::new(write)),
            without,
            ..no_bin(r)
        }
    });
    let r = w.job(&copy(&room, &["a/1"], "b"), replace);
    let r = r.map_err(|t| format!("{t:?}"))?;
    let told = r.ends[0].notes == [Note::OldNamed(name("1 (2)"))];
    is(
        told && read(&room, "b/1 (2)").as_deref() == Some("OLDER"),
        || format!("{:?}, there is {:?}", r.ends, shown(&seen(&room))),
    )
}
/// The plan could not be flushed, so the job was refused. Then the power goes,
/// and whatever the disk had of it by then, nobody carries it out later.
fn refused_and_a_power_cut(without: Option<Step>) -> Result<(), String> {
    let all = [("a/1", "one"), ("b/", "")];
    let go = |fail, power| {
        let (room, w) = world("refused", &all, |r| Rules {
            fail,
            power,
            without,
            ..two_drives(r)
        });
        let draft = w.engine.plan(5, &moved(&room, &["a/1"], "b"));
        let said = w.engine.begin(draft).map(|b| b.0);
        (room, w, said)
    };
    let log = go(None, None).1.lab.log();
    let n = log.iter().rfind(|l| l.call == Call::Flush).unwrap().n;
    for seed in 0..12 {
        let (room, w, said) = go(Some((n, 1117)), Some(seed));
        is(said == Err(Trouble::Journal(1117)), || format!("{said:?}"))?;
        // Whatever the dice say: the last thing done to the journal is that.
        let log = w.lab.log();
        let last = log.last().unwrap();
        is(last.ok && last.call == Call::Flush, || format!("{last:?}"))?;
        let lab = w.lab.clone();
        drop(w);
        lab.lose();
        let w = World::new(&room, two_drives(&room)).unwrap();
        w.repair(replace).map_err(|t| format!("{seed}: {t:?}"))?;
        is(room.at("a/1").exists(), || {
            format!("{seed}: refused, and then done")
        })?
    }
    Ok(())
}
/// The user protects a drive, and the power goes at any call of that, with
/// any part of what was not flushed. The jobs are there, a list is there, and
/// once the user has heard that it is set it is the new one.
fn a_list_and_a_power_cut(without: Option<Step>) -> Result<(), String> {
    let (old, new) = (drive(5, Fs::Ntfs).id, drive(6, Fs::Ntfs).id);
    for n in 1.. {
        let mut done = false;
        for seed in n * 6..n * 6 + 6 {
            let (room, w) = world("list", &[("a/1", "one"), ("b/", "")], plain_rules);
            w.job(&copy(&room, &["a/1"], "b"), replace).unwrap();
            w.engine.set_never(vec![old]).unwrap();
            drop(w);
            let lab = Lab::new(
                room.path(),
                Rules {
                    volumes: vec![(room.at("home"), drive(9, Fs::Ntfs))],
                    power: Some(seed),
                    stop: Some(Stop::After(n)),
                    without,
                    ..Rules::default()
                },
            );
            let set = World::over(lab.clone()).is_ok_and(|w| w.engine.set_never(vec![new]).is_ok());
            done = !lab.stopped();
            lab.lose();
            let w = World::new(&room, plain_rules(&room)).map_err(|f| format!("{n}: {f:?}"))?;
            let list = w.engine.never();
            let good = |l: &Vec<VolumeId>| l.contains(&new) || (!set && l.contains(&old));
            is(
                list.as_ref().is_some_and(good) && w.engine.jobs().len() == 1,
                || {
                    let jobs = w.engine.jobs().len();
                    format!("after {n}, seed {seed}, set {set}: {list:?} and {jobs} jobs")
                },
            )?;
            // Whatever the dice say.
            order::check(&lab.log(), vec![], false)?;
        }
        if done {
            break;
        }
    }
    Ok(())
}
/// The new link leads somewhere else than its source, which stays.
fn another_link(without: Option<Step>) -> Result<(), String> {
    let all = [("a/", ""), ("b/", ""), ("t/1", "one"), ("u/2", "two")];
    let (room, w) = world("link", &all, |r| {
        let (made, there) = (AtomicU64::new(0), r.at("u"));
        let hook: Hook = Box::new(move |_, call, path| {
            if call == Call::MakeLink {
                made.store(1, SeqCst)
            } else if call == Call::Open && ends_with(path, ".tmp") && made.swap(0, SeqCst) == 1 {
                fs::remove_dir(path).unwrap();
                junction(path, &there)
            }
        });
        Rules {
            hook: Some(hook),
            without,
            ..two_drives(r)
        }
    });
    junction(&room.at("a/way"), &room.at("t"));
    let r = w.job(&moved(&room, &["a/way"], "b"), replace);
    let leads = |p: &str| fs::read_link(room.at(p)).ok();
    let whole = [leads("a/way"), leads("b/way")]
        .iter()
        .flatten()
        .any(|l| l.ends_with("t"));
    is(whole, || {
        format!("{r:?}, there is {:?}", shown(&seen(&room)))
    })
}
/// A process ends in a move, and a byte of the new file turns before the next
/// one comes. The source does not go for that.
fn a_byte_that_turned(without: Option<Step>) -> Result<(), String> {
    for n in opened().. {
        let (room, w) = world("turned", &[("a/1", "one"), ("b/", "")], |r| Rules {
            stop: Some(Stop::After(n)),
            ..two_drives(r)
        });
        let _ = w.job(&moved(&room, &["a/1"], "b"), replace);
        let stopped = w.lab.stopped();
        drop(w);
        for new in fs::read_dir(room.at("b")).unwrap().flatten() {
            let mut open = fs::File::options();
            let file = open.write(true).open(new.path()).unwrap();
            let when = file.metadata().unwrap().modified().unwrap();
            use std::os::windows::fs::FileExt;
            file.seek_write(b"!", 0).unwrap();
            file.set_modified(when).unwrap()
        }
        let there = room.at("a/1").exists();
        let rules = Rules {
            without,
            ..two_drives(&room)
        };
        let w = World::new(&room, rules).unwrap();
        w.repair(replace).map_err(|t| format!("{n}: {t:?}"))?;
        is(!there || has(&room, "one"), || {
            format!("after {n}: there is {:?}", shown(&seen(&room)))
        })?;
        if !stopped {
            break;
        }
    }
    Ok(())
}
/// Two old files that fit into the bin alone and not together. That one of
/// them will be gone for good, the user hears before they say yes.
fn two_that_do_not_fit(without: Option<Step>) -> Result<(), String> {
    let all = [
        ("a/1", "x"),
        ("a/2", "y"),
        ("b/1", "older"),
        ("b/2", "older"),
    ];
    let (room, w) = world("rs6", &all, |_| Rules {
        bin: BinIs::Pretend(7),
        without,
        ..Rules::default()
    });
    let ask = copy(&room, &["a/1", "a/2"], "b");
    let q = w.engine.plan(1, &ask).questions;
    let undo = |q: &Question| matches!(q.clash, Clash::Taken(_, _, _, true));
    is(q.len() == 2 && !q.iter().any(undo), || format!("{q:?}"))
}
/// Another file has the name by the time it is to be renamed, or moved.
fn another_file_has_the_name(without: Option<Step>) -> Result<(), String> {
    for moves in [false, true] {
        let all = [("a/1", "one"), ("a/9", "another"), ("b/", "")];
        let (room, w) = world("rs12", &all, |_| Rules {
            without,
            ..Rules::default()
        });
        let ask = if moves {
            moved(&room, &["a/1"], "b")
        } else {
            Ask::Rename(vec![(room.at("a/1"), name("2"))])
        };
        let draft = w.engine.plan(1, &ask);
        fs::rename(room.at("a/1"), room.at("a/mine")).unwrap();
        fs::rename(room.at("a/9"), room.at("a/1")).unwrap();
        let r = w.begin(draft, replace);
        is(read(&room, "a/1").as_deref() == Some("another"), || {
            format!("{r:?}, there is {:?}", shown(&seen(&room)))
        })?
    }
    Ok(())
}
/// The user is asked about a name, and somebody writes into our temporary file
/// or puts another file at that name, before they answer.
fn while_the_user_thinks(
    without: Option<Step>,
    deed: fn(&Room, JobId),
    answer: Answer,
    want: &[&str],
) -> Result<(), String> {
    let (room, w) = world("thinks", &[("a/1", "one"), ("b/", "")], |r| Rules {
        without,
        ..two_drives(r)
    });
    let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
    files(&room, &[("b/1", "somebody's")]);
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, false) else {
        return Err("nothing is asked".into());
    };
    deed(&room, id);
    w.engine.answer(id, &[(q[0].id, answer)]).unwrap();
    let r = w.engine.run(id, &Unwatched, false);
    let now = shown(&tree(&room.at("b")));
    is(want.iter().all(|w| now.iter().any(|n| n == w)), || {
        format!("{r:?}, there is {now:?}")
    })
}
fn somebody_writes_into_ours(without: Option<Step>) -> Result<(), String> {
    let deed = |room: &Room, id| {
        let temp = room.at("b").join(temporary(id, 0).to_string());
        fs::write(temp, "one and more").unwrap()
    };
    while_the_user_thinks(without, deed, Answer::Both, &["1 (2)=one"])
}
fn another_file_than_was_shown(without: Option<Step>) -> Result<(), String> {
    let deed = |room: &Room, _| {
        fs::rename(room.at("b/1"), room.at("b/theirs")).unwrap();
        files(room, &[("b/1", "never shown to the user")])
    };
    let want = ["1=never shown to the user", "theirs=somebody's"];
    while_the_user_thinks(without, deed, Answer::Replace, &want)
}
const OLD_AND_NEW: [(&str, &str); 2] = [("a/1", "new"), ("b/1", "old")];
/// The call that gives a new file the name of an old one, which has made way.
fn takes_its_place(rules: fn(&Room) -> Rules) -> u64 {
    let (room, w) = world("in-place", &OLD_AND_NEW, rules);
    let _ = w.job(&copy(&room, &["a/1"], "b"), replace);
    let to = room.at(r"b\1");
    let named = |l: &&Line| {
        let to_it = |t: &std::path::PathBuf| crate::names::plain(t) == to;
        l.call == Call::Rename && l.to.as_ref().is_some_and(to_it)
    };
    let n = w.lab.log().iter().find(named).unwrap().n;
    n
}
/// A process ends in between. The user has put the old file back from the bin
/// by hand, and the bin takes nothing any more. They leave it out.
fn put_back_by_hand(without: Option<Step>) -> Result<(), String> {
    let n = takes_its_place(two_drives);
    let (room, w) = world("by-hand", &OLD_AND_NEW, |r| Rules {
        stop: Some(Stop::Before(n)),
        ..two_drives(r)
    });
    let _ = w.job(&copy(&room, &["a/1"], "b"), replace);
    let lies = w.lab.in_bin().into_values().next().unwrap();
    drop(w);
    fs::rename(lies, room.at("b/1")).unwrap();
    let rules = Rules {
        always: vec![(Call::Shell, String::new(), 5)],
        without,
        ..two_drives(&room)
    };
    let w = World::new(&room, rules).unwrap();
    let id = w.engine.open_jobs()[0];
    let Outcome::Waiting(q) = w.engine.run(id, &Unwatched, true) else {
        return Err("nothing is asked".into());
    };
    is(q[0].answers.contains(&Answer::Skip), || format!("{q:?}"))?;
    w.engine.answer(id, &[(q[0].id, Answer::Skip)]).unwrap();
    let r = w.engine.run(id, &Unwatched, false);
    let over = matches!(r, Outcome::Settled(_));
    is(over && read(&room, "b/1").as_deref() == Some("old"), || {
        format!("asked again: {r:?}")
    })
}
/// A drive fails for file after file, and the process ends while the job waits.
/// The next worker knows that nobody has said yet to go on. When somebody has,
/// and that one is cut, the one after it looks after the job as always.
fn a_drive_that_is_let_alone(without: Option<Step>) -> Result<(), String> {
    let names: Vec<_> = (0..20).map(|n| format!("a/{n:02}")).collect();
    let mut all: Vec<_> = names.iter().map(|n| (n.as_str(), "bad")).collect();
    all.push(("b/", ""));
    let rules = |r: &Room| Rules {
        always: vec![(Call::Copy, r"\a\".into(), 1117)],
        without,
        ..two_drives(r)
    };
    let (room, w) = world("let-alone", &all, rules);
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let id = begin(&w, &copy(&room, &names, "b"), replace);
    let r = w.engine.run(id, &Unwatched, false);
    is(r == Outcome::Halted(Trouble::Failing), || format!("{r:?}"))?;
    drop(w);
    let waits = |w: &World| w.engine.job(id).unwrap().fails;
    let w = World::new(&room, rules(&room)).unwrap();
    is(waits(&w), || "nobody knows that it waits".into())?;
    let calls = w.lab.count();
    drop(w);
    let w = World::new(
        &room,
        Rules {
            // Some calls later it is at work again.
            stop: Some(Stop::After(calls + 12)),
            ..rules(&room)
        },
    );
    let w = w.unwrap();
    w.engine.run(id, &Unwatched, true);
    drop(w);
    let w = World::new(&room, rules(&room)).unwrap();
    is(!waits(&w), || {
        "it was cut, and nobody looks after it".into()
    })
}
/// The drive cannot read one file, and then the process ends. The next one says
/// so of that file, and does not read it once more.
fn a_bad_file_and_a_cut(without: Option<Step>) -> Result<(), String> {
    let all = [("a/1", "one"), ("a/2", "two"), ("b/", "")];
    let rules = |r: &Room| Rules {
        always: vec![(Call::Copy, r"a\1".into(), 1117)],
        ..two_drives(r)
    };
    let tries = |w: &World| {
        let of = |l: &&Line| l.call == Call::Copy && l.at.ends_with("1");
        w.lab.log().iter().filter(of).count()
    };
    let (room, w) = world("bad-cut", &all, rules);
    let _ = w.job(&copy(&room, &["a/1", "a/2"], "b"), replace);
    // Right after the other file has its name: from there on it is on record.
    let log = w.lab.log();
    let named = log.iter().filter(|l| l.call == Call::Rename);
    let n = named.map(|l| l.n).max().unwrap();
    let (room, w) = world("bad-cut", &all, |r| Rules {
        stop: Some(Stop::After(n)),
        without,
        ..rules(r)
    });
    let _ = w.job(&copy(&room, &["a/1", "a/2"], "b"), replace);
    is(tries(&w) == 1, || "it was not read".into())?;
    drop(w);
    let w = World::new(&room, rules(&room)).unwrap();
    let id = w.engine.open_jobs()[0];
    let r = w.engine.run(id, &Unwatched, true);
    let Outcome::Settled(ends) = &r else {
        return Err(format!("it waits: {r:?}"));
    };
    let bad = End::Failed(Trouble::Broken(Side::Either, 1117));
    is(ends[0].end == bad && ends[1].end == End::Done, || {
        format!("{ends:?}")
    })?;
    is(tries(&w) == 0, || "it was read once more".into())
}
/// The drive goes when an old file has made way and the new one has no name
/// yet. The user ends the job, and then the drive is back.
fn a_drive_that_goes_in_between(without: Option<Step>) -> Result<(), String> {
    for rules in [two_drives, two_drives_no_bin] {
        let n = takes_its_place(rules);
        let (room, w) = world("between", &OLD_AND_NEW, |r| Rules {
            pull: Some((n, drive(2, Fs::Ntfs).id)),
            without,
            ..rules(r)
        });
        let id = begin(&w, &copy(&room, &["a/1"], "b"), replace);
        w.engine.run(id, &Unwatched, false);
        let said = w.engine.run(id, &Ends, true);
        w.lab.put_back();
        drop(w);
        let w = World::new(&room, rules(&room)).unwrap();
        w.repair(replace).map_err(|t| format!("{t:?}"))?;
        is(read(&room, "b/1").is_some(), || {
            format!("{said:?}, there is {:?}", shown(&seen(&room)))
        })?
    }
    Ok(())
}
/// Sixty jobs come after one whose report nobody has seen, and it is still
/// told. When it was seen and has something new to say, it is told again.
fn a_report_that_nobody_has_seen(without: Option<Step>) -> Result<(), String> {
    let (room, w) = world("unseen", &[("a/1", "one"), ("b/", "")], plain_rules);
    let plan = w.engine.plan(1, &copy(&room, &["a/1"], "b")).ready().1;
    drop(w);
    let rules = Rules {
        without,
        ..Rules::default()
    };
    let lab = Lab::new(room.path(), rules);
    let mut j = Journal::open(lab, &room.at("home")).unwrap();
    let end = |j: &mut Journal, id, notes| {
        let end = End::Done;
        j.put(id, &[Record::Settled(vec![Ended { end, notes }])])
    };
    for id in 1..=KEPT as u128 + 12 {
        j.begin(id, &plan).unwrap();
        let notes = if id == 1 { vec![Note::InUse] } else { vec![] };
        end(&mut j, id, notes).unwrap()
    }
    j.tidy().unwrap();
    let untold = |j: &Journal| j.job(1).is_some_and(Job::untold);
    is(untold(&j), || "it was thrown away".into())?;
    j.put(1, &[Record::Seen]).unwrap();
    let seen = !untold(&j);
    end(&mut j, 1, vec![Note::Newer]).unwrap();
    is(seen && untold(&j), || "what is new is not told".into())
}
/// Undo of a Replace, and somebody else gets the turn after each of its own.
fn a_name_while_somebody_else_has_the_turn(without: Option<Step>) -> Result<(), String> {
    let case = CASES.iter().find(|c| c.name == "on one drive").unwrap();
    (0..4).try_for_each(|n| waits(case, Kind::Undo, n, false, without).map(|_| ()))
}
/// As they are, all of them are good.
#[test]
fn each_step_alone() {
    for step in steps() {
        if let Some(scenario) = alone(step) {
            scenario(None).unwrap_or_else(|why| panic!("{step:?}: {why}"))
        }
    }
}
