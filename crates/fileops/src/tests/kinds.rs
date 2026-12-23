//! Each kind of job when nothing goes wrong: done, taken back, done again.
use super::world::*;
use crate::{job::*, lab::*};

/// Done, undone, redone and undone once more, with the whole tree compared
/// every time, times and attributes included where they matter.
#[test]
fn every_kind_there_and_back() {
    for case in CASES {
        let room = Room::new("kinds");
        files(&room, case.files);
        let world = World::new(&room, (case.rules)(&room)).unwrap();
        let before = seen(&room);
        let report = world.job(&(case.ask)(&room), case.answer).unwrap();
        assert!(
            report.all_done() && report.not.is_empty(),
            "{}: {report:#?}",
            case.name
        );
        let after = seen(&room);
        assert_eq!(shown(&after), case.after, "{}", case.name);
        clean(&room).unwrap();
        assert!(world.engine.open_jobs().is_empty());
        let past = world.engine.past();
        assert_eq!(
            (past.len(), past[0].can, past[0].undone),
            (1, case.undo, false),
            "{}",
            case.name
        );
        if !case.undo {
            let why = world.turn(report.id, Kind::Undo).unwrap_err();
            assert!(
                why.iter()
                    .any(|w| matches!(w.1, Trouble::NotInBin | Trouble::Denied)),
                "{}: {why:?}",
                case.name
            );
            assert_eq!(seen(&room), after, "{}", case.name);
            continue;
        }
        for round in 0..2 {
            let undone = world.turn(report.id, Kind::Undo).unwrap();
            assert!(undone.all_done(), "{} back {round}: {undone:#?}", case.name);
            assert_eq!(
                shown(&seen(&room)),
                shown(&before),
                "{} back {round}",
                case.name
            );
            assert!(world.engine.past()[0].undone);
            assert!(
                world.turn(report.id, Kind::Undo).is_err(),
                "it was taken back already"
            );
            let redone = world.turn(report.id, Kind::Redo).unwrap();
            assert!(
                redone.all_done(),
                "{} again {round}: {redone:#?}",
                case.name
            );
            assert_eq!(
                shown(&seen(&room)),
                shown(&after),
                "{} again {round}",
                case.name
            );
            assert!(!world.engine.past()[0].undone);
        }
        clean(&room).unwrap();
    }
}
