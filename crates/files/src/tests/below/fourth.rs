//! The last look, 26 December 2026, at the way back from what was found: which
//! file a row stands for until the folder is read again, and after that. A
//! test that is red is a finding.
use super::{review::*, second::*, third::*, *};
use crate::menu::Refusal;

/// The number of the reading that is asked for.
fn reads(s: &mut Stage) -> Option<u64> {
    let mut all = s.f.wants().into_iter();
    all.find_map(|w| match w {
        Want::Read { ticket, .. } => Some(ticket),
        _ => None,
    })
}
/// F5 has found these, one is chosen, and Escape. The reading of the folder.
fn back(s: &mut Stage, found: &[Numbered], on: &str) -> u64 {
    let ticket = look_again(s);
    assert!(s.f.found(ticket, Ok(given(found, true))));
    s.f.lay();
    choose(s, at(on).to_str().unwrap());
    s.key(Key::Escape, NONE);
    assert_eq!(s.picked_paths(), [at(on)]);
    reads(s).expect("the folder is read")
}
const SAVED: [(&str, u64); 3] = [("old.bak", 1), ("s 1.txt", 9), ("s 2.txt", 2)];
/// A program has saved `s 1.txt` and kept the old one. It is chosen, and the
/// folder is still being read.
fn saved() -> (Stage, u64) {
    let own = [("s 1.txt", 1), ("s 2.txt", 2)];
    let all = own.map(|f| ("", f.0, f.1));
    let (mut s, _) = has_found(&own, &all, true);
    let read = back(&mut s, &[("", "s 1.txt", 9), ("", "s 2.txt", 2)], "s 1.txt");
    (s, read)
}
fn comes(s: &mut Stage, read: u64, files: &[(&str, u64)]) {
    s.f.loaded(read, Ok(here(files)));
    s.f.lay()
}

/// One file with two names from the start. The first of them is chosen among
/// the results, and the folder is read after Escape.
#[test]
fn a_file_with_two_names_and_escape() {
    let own = [("s 1.txt", 5), ("s 2.txt", 5)];
    let (mut s, _) = has_found(&own, &own.map(|f| ("", f.0, f.1)), true);
    choose(&mut s, at("s 1.txt").to_str().unwrap());
    s.key(Key::Escape, NONE);
    s.f.look_again(Path::new(HERE));
    is_read(&mut s, &own);
    let gone = thrown_away(&mut s);
    assert!(gone.is_empty() || gone == [at("s 1.txt")], "{gone:?} goes")
}
/// The same in a folder where nobody has looked for anything.
#[test]
fn a_file_with_two_names_in_any_folder() {
    let own = [("s 1.txt", 5), ("s 2.txt", 5)];
    let mut s = Stage::new();
    s.f.can.change = true;
    s.f.show(Path::new(HERE), vec![]);
    is_read(&mut s, &own);
    s.f.part = Part::List;
    choose(&mut s, at("s 1.txt").to_str().unwrap());
    s.f.look_again(Path::new(HERE));
    is_read(&mut s, &own);
    let gone = thrown_away(&mut s);
    assert!(gone.is_empty() || gone == [at("s 1.txt")], "{gone:?} goes")
}
/// The saved file gets a name before the folder is read, and that is refused.
#[test]
fn a_saved_file_whose_new_name_is_refused() {
    let (mut s, read) = saved();
    s.key(Key::F(2), NONE);
    s.key(Key::Letter('A'), CTRL);
    s.text("s 9.txt");
    s.key(Key::Enter, NONE);
    let Change::Rename(number, all) = change(&mut s) else {
        panic!()
    };
    assert_eq!(all[0].0, at("s 1.txt"));
    comes(&mut s, read, &SAVED);
    s.f.renamed(number, &[(at("s 1.txt"), Refusal::Taken)]);
    s.f.lay();
    let said = s.f.is_naming() || s.f.note.is_some();
    assert_eq!((s.picked_paths(), said), (vec![at("s 1.txt")], true))
}
/// The same, and it gets its name while the folder is read, which has passed
/// it by then.
#[test]
fn a_saved_file_that_gets_a_name_while_the_folder_is_read() {
    let (mut s, read) = saved();
    give_name(&mut s, at("s 1.txt").to_str().unwrap(), "s 9.txt");
    comes(&mut s, read, &SAVED);
    let picked = s.picked_paths();
    let same = [vec![at("s 9.txt")], vec![at("s 1.txt")]];
    assert!(same.contains(&picked), "{picked:?} is chosen")
}
/// A folder that comes in parts. A search below it finds names that are newer
/// than what is still on its way.
#[test]
fn a_reading_in_parts_that_began_before_the_names_changed() {
    let before = [("s 1.txt", 1), ("s 2.txt", 2), ("s 3.txt", 3)];
    let mut s = Stage::new();
    s.f.can.change = true;
    s.f.show(Path::new(HERE), vec![]);
    let read = reads(&mut s).unwrap();
    s.f.begun(read, here(&before[..2]));
    s.f.lay();
    let ticket = s.look_below("s");
    let up = [("", "s 2.txt", 1), ("", "s 3.txt", 2), ("", "s 4.txt", 3)];
    assert!(s.f.found(ticket, Ok(given(&up, true))));
    s.f.part = Part::List;
    s.f.lay();
    choose(&mut s, at("s 3.txt").to_str().unwrap());
    s.key(Key::Escape, NONE);
    assert_eq!(s.picked_paths(), [at("s 3.txt")]);
    let again = reads(&mut s);
    comes(&mut s, read, &before);
    let gone = thrown_away(&mut s);
    let right = gone.is_empty() || gone == [at("s 3.txt")];
    assert!(right, "{gone:?} goes, read once more: {again:?}")
}
/// Two saved files are chosen, and the sheet for many names is open when the
/// folder has been read.
#[test]
fn the_sheet_for_many_names_and_saved_files() {
    let own = [("s 1.txt", 1), ("s 2.txt", 2)];
    let (mut s, _) = has_found(&own, &own.map(|f| ("", f.0, f.1)), true);
    let ticket = look_again(&mut s);
    let new = [("", "s 1.txt", 8), ("", "s 2.txt", 9)];
    assert!(s.f.found(ticket, Ok(given(&new, true))));
    s.f.lay();
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::Escape, NONE);
    let read = reads(&mut s).unwrap();
    s.key(Key::F(2), NONE);
    assert!(s.f.batch().is_some());
    let now = [
        ("one.bak", 1),
        ("s 1.txt", 8),
        ("s 2.txt", 9),
        ("two.bak", 2),
    ];
    comes(&mut s, read, &now);
    for (field, text) in [(batch::NAME, "s ?"), (batch::START, "5")] {
        s.press(Spot::Batch(batch::Press::Field(field)));
        s.key(Key::Letter('A'), CTRL);
        s.text(text)
    }
    s.key(Key::Enter, NONE);
    let all = s.f.wants().into_iter().filter_map(|w| match w {
        Want::Change(Change::Rename(_, all)) => Some(all),
        _ => None,
    });
    let from: Vec<PathBuf> = all.flatten().map(|n| n.0).collect();
    let right = from.is_empty() || sorted(from.clone()) == ["s 1.txt", "s 2.txt"].map(at);
    assert!(right, "{from:?} get names")
}

// What was tried and holds.

/// To another folder and back before the folder is read.
#[test]
fn elsewhere_and_back_before_the_folder_is_read() {
    let own = [("s 1.txt", 1), ("s 2.txt", 2), ("s 3.txt", 3)];
    let (mut s, _) = has_found(&own, &own.map(|f| ("", f.0, f.1)), true);
    let up = [("", "s 2.txt", 1), ("", "s 3.txt", 2), ("", "s 4.txt", 3)];
    back(&mut s, &up, "s 3.txt");
    s.f.show(Path::new(r"C:\else"), vec![]);
    let read = reads(&mut s).unwrap();
    let mut other = here(&[("x", 7)]);
    other.path = r"C:\else".into();
    assert!(s.f.loaded(read, Ok(other)));
    s.f.lay();
    s.f.act(Deed::Back);
    let read = reads(&mut s).unwrap();
    comes(&mut s, read, &up.map(|f| (f.1, f.2)));
    assert_eq!(s.picked_paths(), [at("s 3.txt")])
}
/// The filter gets longer before the folder is read, and goes after that.
#[test]
fn a_filter_that_is_typed_before_the_folder_is_read() {
    let (mut s, read) = saved();
    s.key(Key::Letter('F'), CTRL);
    s.key(Key::End, NONE);
    s.text(" 1");
    comes(&mut s, read, &SAVED);
    assert_eq!(s.picked_paths(), [at("s 1.txt")]);
    s.f.part = Part::List;
    s.key(Key::Escape, NONE);
    assert_eq!(s.paths().len(), 3);
    assert_eq!(thrown_away(&mut s), [at("s 1.txt")])
}
/// Another search, and Escape, all before the folder is read. Every way back
/// asks once, and the answer for none.
#[test]
fn a_second_search_before_the_folder_is_read() {
    let (mut s, _) = saved();
    s.key(Key::Letter('F'), CTRL);
    let mut ticket = s.sought().0;
    if ticket.is_none() {
        s.key(Key::Letter('F'), CTRL);
        ticket = s.sought().0
    }
    let found = [("", "s 1.txt", 9), ("", "s 2.txt", 2)];
    let ticket = ticket.expect("a search").0;
    assert!(s.f.found(ticket, Ok(given(&found, true))));
    s.f.part = Part::List;
    s.f.lay();
    assert_eq!(s.picked_paths(), [at("s 1.txt")]);
    s.key(Key::Escape, NONE);
    let read = reads(&mut s).expect("the folder is read");
    for _ in 0..4 {
        s.f.now += 1.;
        s.f.lay();
        assert_eq!(reads(&mut s), None, "it is asked once")
    }
    comes(&mut s, read, &SAVED);
    assert_eq!(s.picked_paths(), [at("s 1.txt")]);
    s.key(Key::Escape, NONE);
    assert_eq!(s.picked_paths(), [at("s 1.txt")]);
    assert_eq!(reads(&mut s), None)
}
