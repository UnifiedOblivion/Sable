//! What is said about a job is so, whoever asked for it and whatever comes
//! after it.
use super::*;

/// The Dock, or whatever else of Sable changes files beside the windows.
fn other(room: &Arc<Room>) -> Jobs {
    let jobs = Jobs::new(&room.home(), room.start(), || {});
    // As when a worker rings that has started for somebody else.
    manager(|m| m.moving.as_ref().unwrap().jobs.join());
    jobs
}
/// How the jobs of a window stand, the oldest first.
fn stands(m: &mut Manager) -> Vec<State> {
    let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
    jobs.iter().map(|j| j.state.clone()).collect()
}
fn note(m: &mut Manager) -> Option<String> {
    m.windows[0].files.note.clone()
}

/// The Dock is at work when Ctrl+Z is pressed in a window. What was done before
/// that stays as it is.
#[test]
fn a_step_back_waits_for_the_dock_too() {
    on_stage(|| {
        let room = Room::new("busydock");
        let one = room.file("here/one.txt", "1");
        let two = room.file("here/two.txt", "2");
        room.folder("to");
        open_in(&room, "here");
        bring(Ask::Move(vec![one], room.at("to")));
        assert!(until(8000, |m| no_jobs(m) && shown(m).0 == ["two.txt"]));
        // Somebody else has the turn in Windows' engine.
        room.rules.turn.store(true, SeqCst);
        let mut dock = other(&room);
        dock.ask(Ask::Recycle(vec![two]));
        let waits = |m: &mut Manager| {
            let all = stands(m);
            all.iter().any(|s| matches!(s, State::WaitsForWindows(_)))
        };
        assert!(until(8000, waits), "{}", manager(how_it_is).unwrap());
        key(Key::Letter('Z'), CTRL);
        settle(800);
        assert_eq!(room.names("to"), ["one.txt"], "that is older");
        assert_eq!(manager(note).unwrap().as_deref(), Some(said_as::BUSY));
        // And once the Dock is done, that is what goes back.
        room.rules.turn.store(false, SeqCst);
        assert!(until(8000, |m| no_jobs(m) && room.in_bin().len() == 1));
        key(Key::Letter('Z'), CTRL);
        assert!(until(8000, |m| no_jobs(m) && room.in_bin().is_empty()));
        assert_eq!(room.names("here"), ["two.txt"]);
        assert_eq!(room.names("to"), ["one.txt"]);
        drop(dock);
        leave();
        room.end()
    })
}
/// One that waits for its drive may wait for ever. What was done after it can
/// be taken back, and what was done before it cannot.
#[test]
fn a_step_back_never_goes_past_one_that_is_held_up() {
    on_stage(|| {
        let room = Room::new("pasthalted");
        let one = room.file("here/one.txt", "1");
        let large = "x".repeat((1 << 20) + 1);
        let from: Vec<_> = (0..6)
            .map(|i| room.file(&format!("from/{i}.txt"), &large))
            .collect();
        room.folder("to");
        room.folder("stick");
        open_in(&room, "here");
        bring(Ask::Move(vec![one], room.at("to")));
        assert!(until(8000, |m| no_jobs(m) && shown(m).0.is_empty()));
        room.rules.slow.store(150, SeqCst);
        bring(Ask::Copy(from, room.at("stick"), false));
        let begun = |m: &mut Manager| {
            let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
            jobs.iter().any(|j| j.share().is_some_and(|s| s > 0.1))
        };
        assert!(until(8000, begun));
        *room.rules.gone.lock().unwrap() = Some(room.at("stick"));
        let halted = |m: &mut Manager| stands(m).contains(&State::Halted(Trouble::Gone));
        assert!(until(8000, halted), "{}", manager(how_it_is).unwrap());
        key(Key::Letter('Z'), CTRL);
        settle(800);
        assert_eq!(room.names("to"), ["one.txt"]);
        assert_eq!(manager(note).unwrap().as_deref(), Some(said_as::BUSY));
        // Something newer.
        room.rules.slow.store(0, SeqCst);
        make_folder();
        assert!(until(8000, |m| m.windows[0].files.is_naming()));
        key(Key::Escape, PLAIN);
        key(Key::Letter('Z'), CTRL);
        assert!(until(8000, |_| room.names("here").is_empty()));
        assert_eq!(room.names("to"), ["one.txt"]);
        *room.rules.gone.lock().unwrap() = None;
        leave();
        room.end()
    })
}
