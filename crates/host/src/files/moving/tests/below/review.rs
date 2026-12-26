//! Review of the search below, 26 December 2026: names that change while
//! results are in sight, with the real worker on real files. Each file says
//! in its text which one it is. A test that is red is a finding.
use super::*;

fn find(room: &Arc<Room>, word: &str) {
    open_in(room, "here");
    look(word);
    comes("results", over);
    act(|f| f.part = ::files::Part::List)
}
fn give_name(room: &Room, from: &str, name: &str) {
    choose_at(room, from);
    key(Key::F(2), PLAIN);
    key(Key::Letter('A'), CTRL);
    act(|f| f.write(name));
    key(Key::Enter, PLAIN);
    let to = room.at(from).with_file_name(name);
    comes("its name", |m| {
        let done = no_jobs(m) && to.exists() && paths(m).contains(&to);
        done && !room.at(from).exists()
    });
    settle(100)
}
fn look_again() {
    key(Key::F(5), PLAIN);
    comes("the next results", over)
}
/// What Delete throws away now.
fn thrown_away(room: &Room) -> Vec<PathBuf> {
    key(Key::Delete, PLAIN);
    settle(100);
    comes("the bin", no_jobs);
    room.in_bin()
}
/// The old report makes way, the new one gets its name, and F5. The old one
/// is chosen and thrown away.
#[test]
fn a_file_that_made_way_for_another_is_the_one_that_goes() {
    on_stage(|| {
        let room = Room::new("belowchain");
        room.file("here/Old/report.txt", "last year");
        room.file("here/Old/report new.txt", "this year");
        find(&room, "report");
        give_name(&room, "here/Old/report.txt", "report old.txt");
        give_name(&room, "here/Old/report new.txt", "report.txt");
        choose_at(&room, "here/Old/report old.txt");
        look_again();
        let gone = thrown_away(&room);
        assert_eq!(room.names("here/Old"), ["report.txt"]);
        assert_eq!(room.read("here/Old/report.txt"), "this year");
        assert_eq!(gone, [room.at("here/Old/report old.txt")]);
        leave();
        room.end()
    })
}
/// Another program has done the same, F5 shows it, one is chosen there, and
/// Escape leads back to the folder.
#[test]
fn the_choice_goes_back_to_the_folder_with_its_file() {
    on_stage(|| {
        let room = Room::new("belowback");
        room.file("here/report.txt", "last year");
        room.file("here/report new.txt", "this year");
        room.file("here/Old/report.txt", "long ago");
        find(&room, "report");
        let at = |name: &str| room.at("here").join(name);
        std::fs::rename(at("report.txt"), at("report old.txt")).unwrap();
        std::fs::rename(at("report new.txt"), at("report.txt")).unwrap();
        look_again();
        choose_at(&room, "here/report.txt");
        key(Key::Escape, PLAIN);
        let now = [at("report old.txt"), at("report.txt")];
        comes("the folder", |m| {
            let mut all = paths(m);
            all.sort();
            !m.windows[0].files.pane().is_found() && all == now
        });
        settle(200);
        let gone = thrown_away(&room);
        assert_eq!(gone, [room.at("here/report.txt")]);
        leave();
        room.end()
    })
}
/// Second look: every number goes up by one, F5, one is chosen, and Escape
/// and Delete are pressed one right after the other.
#[test]
fn escape_and_delete_in_one_breath() {
    on_stage(|| {
        let room = Room::new("belowbreath");
        for i in 1..4 {
            room.file(&format!("here/s {i}.txt"), &format!("file {i}"));
        }
        find(&room, "s");
        let at = |i: u32| room.at("here").join(format!("s {i}.txt"));
        for i in [3, 2, 1] {
            std::fs::rename(at(i), at(i + 1)).unwrap()
        }
        look_again();
        choose_at(&room, "here/s 3.txt");
        act(|f| {
            f.key(Key::Escape, PLAIN, false);
            f.key(Key::Delete, PLAIN, false)
        });
        settle(300);
        comes("the bin", no_jobs);
        let gone = room.in_bin();
        println!("in the bin: {gone:?}");
        assert!(gone.is_empty() || gone == [at(3)], "{gone:?}");
        leave();
        room.end()
    })
}
/// Third look: a program saves a file and keeps the old one under a name that
/// the filter does not match. The saved one is chosen, and Escape.
#[test]
fn a_saved_file_and_the_copy_of_the_old_one() {
    on_stage(|| {
        let room = Room::new("belowsaved");
        room.file("here/report.txt", "last year");
        room.file("here/other.txt", "another");
        find(&room, "report");
        let at = |name: &str| room.at("here").join(name);
        std::fs::rename(at("report.txt"), at("old.bak")).unwrap();
        room.file("here/report.txt", "this year");
        look_again();
        choose_at(&room, "here/report.txt");
        // The search goes, and then the filter.
        key(Key::Escape, PLAIN);
        key(Key::Escape, PLAIN);
        comes("the folder", |m| paths(m).contains(&at("old.bak")));
        settle(200);
        let shown = manager(paths).unwrap();
        let gone = thrown_away(&room);
        println!("shown {shown:?}, in the bin: {gone:?}");
        assert!(gone.is_empty() || gone == [at("report.txt")], "{gone:?}");
        leave();
        room.end()
    })
}
/// Last look: one file has two names in the folder. The first is chosen among
/// the results, Escape, and something else is written into the folder.
#[test]
fn a_file_with_two_names_and_another_that_comes() {
    on_stage(|| {
        let room = Room::new("belowtwo");
        room.file("here/report 1.txt", "the same");
        let at = |name: &str| room.at("here").join(name);
        std::fs::hard_link(at("report 1.txt"), at("report 2.txt")).unwrap();
        find(&room, "report");
        choose_at(&room, "here/report 1.txt");
        key(Key::Escape, PLAIN);
        key(Key::Escape, PLAIN);
        room.file("here/another.txt", "another");
        comes("another", |m| paths(m).contains(&at("another.txt")));
        settle(200);
        let gone = thrown_away(&room);
        println!("in the bin: {gone:?}");
        assert!(gone.is_empty() || gone == [at("report 1.txt")], "{gone:?}");
        leave();
        room.end()
    })
}
