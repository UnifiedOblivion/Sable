//! Whoever stands in a folder goes along with it.
use super::{truth::*, *};

/// Where every pane of every tab and window is, and whether what it shows was
/// read.
fn places(m: &mut Manager) -> Vec<PathBuf> {
    let tabs = m.windows.iter().flat_map(|w| &w.files.tabs);
    let panes = tabs.flat_map(|t| &t.panes);
    panes.map(|p| p.path.clone()).collect()
}
/// All panes in sight show files, and none waits for any.
fn at_rest(m: &mut Manager) -> bool {
    let panes = m.windows.iter().flat_map(|w| w.files.panes());
    let there = |p: &::files::Pane| p.folder.is_some() && p.going.is_none() && p.trouble.is_none();
    { panes }.all(there)
}
fn stand(at: &[PathBuf]) -> impl Fn(&mut Manager) -> bool + '_ {
    move |m| places(m) == at && at_rest(m)
}
/// The second pane of the first window: its folder as it is read, and what is
/// chosen in it.
fn second(m: &mut Manager) -> (Vec<String>, Vec<String>) {
    let f = m.windows[0].files.panes()[1].folder.as_ref().unwrap();
    let name = |i: u32| f.list.shown(i as usize).into_owned();
    let all = f.rows.iter().map(|i| name(*i)).collect();
    (all, f.picked().into_iter().map(name).collect())
}
/// Two panes, the first at the folder above and the second in `Trip`, a tab
/// behind them in `Trip\sea`, and another window there.
fn stage(room: &Arc<Room>) {
    for name in ["here/Trip/a.txt", "here/Trip/b.txt", "here/Trip/sea/c.txt"] {
        room.file(name, "x");
    }
    room.folder("to");
    open_in(room, "here");
    let trip = room.at("here/Trip");
    key(Key::Letter('\\'), CTRL);
    act(|f| f.show(&trip, vec!["b.txt".into()]));
    assert!(until(5000, at_rest));
    act(|f| {
        f.open_tab(&trip.join("sea"), true);
        f.act(::files::Deed::OtherPane)
    });
    let ask = super::super::super::Ask::Folder(trip.join("sea"));
    manager(|m| m.ask(ask).unwrap());
    assert!(until(5000, |m| {
        m.windows.len() == 2 && m.windows[1].waits.is_none() && at_rest(m)
    }));
    let at = [
        room.at("here"),
        trip.clone(),
        trip.join("sea"),
        trip.join("sea"),
    ];
    assert_eq!(manager(places).unwrap(), at);
}
fn four(room: &Room, trip: &str) -> [PathBuf; 4] {
    let trip = room.at(trip);
    let sea = trip.join("sea");
    [room.at("here"), trip, sea.clone(), sea]
}

/// It gets another name in one pane, and the other pane, the tab behind and
/// the other window stand in the same folder as before. The same for a move
/// and for every step back, also for one of the Notch.
#[test]
fn a_folder_takes_along_whoever_stands_in_it() {
    on_stage(|| {
        let room = Room::new("along");
        stage(&room);
        choose(&["Trip"]);
        key(Key::F(2), PLAIN);
        act(|f| f.write("Voyage"));
        key(Key::Enter, PLAIN);
        let there = until(8000, stand(&four(&room, "here/Voyage")));
        assert!(there, "{:?}", manager(places));
        // What was chosen there still is.
        let all: Vec<String> = ["sea", "a.txt", "b.txt"].map(Into::into).into();
        assert_eq!(manager(second).unwrap(), (all, vec!["b.txt".to_owned()]));
        // And it hears of what comes into it.
        room.file("here/Voyage/new.txt", "x");
        assert!(until(8000, |m| second(m).0.contains(&"new.txt".into())));
        key(Key::Letter('Z'), CTRL);
        let there = until(8000, stand(&four(&room, "here/Trip")));
        let disk = room.at("here/Trip").exists();
        assert!(there, "{disk} {:?} {:?}", manager(both), manager(places));
        // To another folder, and back by somebody else.
        bring(Ask::Move(vec![room.at("here/Trip")], room.at("to")));
        let there = until(8000, stand(&four(&room, "to/Trip")));
        assert!(there, "{:?}", manager(places));
        let turn = |m: &mut Manager| m.moving.as_ref().unwrap().jobs.board.turn(false);
        assert!(until(3000, |m| turn(m).is_some_and(|t| t.kind == Kind::Move)));
        let turn = manager(turn).unwrap().unwrap();
        let mut notch = other(&room);
        notch.turn(&turn);
        let there = until(8000, stand(&four(&room, "here/Trip")));
        assert!(there, "{:?}", manager(places));
        // The Dock moves it.
        notch.ask(Ask::Move(vec![room.at("here/Trip")], room.at("to")));
        let there = until(8000, stand(&four(&room, "to/Trip")));
        assert!(there, "{:?}", manager(places));
        drop(notch);
        leave();
        room.end()
    })
}
/// Something of it was left, so it is still there, and so is whoever stands in
/// it. A copy takes nobody along.
#[test]
fn whoever_stands_in_what_stays_stays_too() {
    on_stage(|| {
        let room = Room::new("stays");
        stage(&room);
        room.file("to/Trip/a.txt", "old, longer");
        bring(Ask::Copy(vec![room.at("here/Trip")], room.at(""), false));
        assert!(until(8000, |m| no_jobs(m) && room.at("Trip/sea/c.txt").exists()));
        bring(Ask::Move(vec![room.at("here/Trip")], room.at("to")));
        assert!(until(8000, asked));
        key(Key::Letter('3'), PLAIN);
        key(Key::Enter, PLAIN);
        assert!(until(8000, |m| no_jobs(m) && room.at("to/Trip/b.txt").exists()));
        assert!(until(3000, |m| second(m).0 == ["a.txt"]));
        settle(300);
        // What lay in it went as a whole, and took its people along.
        let [here, trip, _, _] = four(&room, "here/Trip");
        let sea = room.at("to/Trip/sea");
        let there = until(3000, stand(&[here, trip, sea.clone(), sea]));
        assert!(there, "{:?}", manager(places));
        leave();
        room.end()
    })
}
