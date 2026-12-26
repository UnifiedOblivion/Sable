//! The third look, 26 December 2026, at how a file is known by its number and
//! by its name. A test that is red is a finding.
use super::{review::*, second::*, *};
use platform_win::listing;
use std::sync::atomic::AtomicBool;

fn finds(s: &mut Stage, real: &Real) {
    let ticket = look_again(s);
    assert!(s.f.found(ticket, Ok(real.found(true))));
    s.f.lay()
}
/// Every number goes up by one.
fn up(real: &Real) {
    for i in [3, 2, 1] {
        real.call(&format!("s {i}.txt"), &format!("s {}.txt", i + 1))
    }
}
const THREE: [&str; 3] = ["s 1.txt", "s 2.txt", "s 3.txt"];

/// A program saves a file and keeps the old one as a copy with another name,
/// which the filter does not match. The saved one is chosen, and Escape.
#[test]
fn a_file_that_was_saved_with_a_copy_kept_of_the_old_one() {
    let real = Real::new("copy", &["s 1.txt", "s 2.txt"]);
    let mut s = real.looks();
    real.call("s 1.txt", "old.bak");
    std::fs::write(real.0.join("s 1.txt"), "anew").unwrap();
    finds(&mut s, &real);
    choose(&mut s, r"C:\work\s 1.txt");
    // The search goes, and then the filter.
    s.key(Key::Escape, NONE);
    s.key(Key::Escape, NONE);
    assert_eq!(s.picked_paths(), [at("s 1.txt")]);
    s.f.look_again(Path::new(HERE));
    real.answer(&mut s);
    let gone = thrown_away(&mut s);
    assert!(gone.is_empty() || gone == [at("s 1.txt")], "{gone:?} goes")
}
/// One file has got a second name since the folder was read. Each of the two
/// is chosen once.
#[test]
fn a_file_that_got_a_second_name() {
    let mut wrong = vec![];
    for turn in 0..16 {
        let real = Real::new("second", &["s 1.txt"]);
        let mut s = real.looks();
        std::fs::hard_link(real.0.join("s 1.txt"), real.0.join("s 2.txt")).unwrap();
        finds(&mut s, &real);
        let on = at(["s 1.txt", "s 2.txt"][turn % 2]);
        choose(&mut s, on.to_str().unwrap());
        s.key(Key::Escape, NONE);
        let gone = thrown_away(&mut s);
        if !gone.is_empty() && gone != [on.clone()] {
            wrong.push(format!("chosen {on:?}, {gone:?} goes"))
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}")
}
/// What a search has found: the way, the name and the number of each.
pub(super) type Numbered<'a> = (&'a str, &'a str, u64);
pub(super) fn given(files: &[Numbered], end: bool) -> Found {
    let list = Listing::sample_below(files.iter().map(|f| (f.0, f.1, 1, 9, 0)));
    let ids: Vec<u64> = files.iter().map(|f| f.2).collect();
    Found {
        loaded: laid(list.numbered(&ids), Default::default()),
        reached: Reached::default(),
        end,
        held: Arc::new(()),
    }
}
pub(super) fn here(files: &[(&str, u64)]) -> Loaded {
    let list = Listing::sample(files.iter().map(|f| (f.0, 1, 9, 0)));
    let ids: Vec<u64> = files.iter().map(|f| f.1).collect();
    let mut all = laid(list.numbered(&ids), Default::default());
    all.path = HERE.into();
    all
}
pub(super) fn is_read(s: &mut Stage, files: &[(&str, u64)]) {
    let read = s.f.wants().into_iter().find_map(|w| match w {
        Want::Read { ticket, .. } => Some(ticket),
        _ => None,
    });
    assert!(s
        .f
        .loaded(read.expect("the folder is read"), Ok(here(files))));
    s.f.lay()
}
/// These were found in a folder that holds `own`.
pub(super) fn has_found(own: &[(&str, u64)], found: &[Numbered], end: bool) -> (Stage, u64) {
    let mut s = Stage::new();
    s.f.motion = false;
    s.f.can.change = true;
    s.f.can.rename = true;
    s.f.show(Path::new(HERE), vec![]);
    is_read(&mut s, own);
    s.f.now += 1.;
    let ticket = s.look_below("s");
    assert!(s.f.found(ticket, Ok(given(found, end))));
    s.f.part = Part::List;
    s.f.lay();
    (s, ticket)
}
/// A drive without numbers. F5, and two names are given before its results
/// come. The new name of the first does not match.
#[test]
fn names_without_numbers_while_another_search_catches_up() {
    let mut wrong = vec![];
    for _ in 0..24 {
        let two = [("Old", "a s.txt", 0), ("Old", "b s.txt", 0)];
        let (mut s, _) = has_found(&[("x", 0)], &two, true);
        let ticket = look_again(&mut s);
        give_name(&mut s, A, "old.txt");
        give_name(&mut s, B, "a s.txt");
        choose(&mut s, r"C:\work\Old\old.txt");
        assert!(s.f.found(ticket, Ok(given(&two[..1], true))));
        s.f.lay();
        let shown = s.paths();
        let gone = thrown_away(&mut s);
        if gone.contains(&PathBuf::from(A)) || shown != [PathBuf::from(A)] {
            wrong.push(format!("shown {shown:?}, {gone:?} goes"))
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}")
}
/// The same, and both new names match. The first one is known: the second has
/// its old name.
#[test]
fn a_chain_without_numbers_while_another_search_catches_up() {
    let two = [("Old", "a s.txt", 0), ("Old", "b s.txt", 0)];
    let (mut s, _) = has_found(&[("x", 0)], &two, true);
    let ticket = look_again(&mut s);
    give_name(&mut s, A, "c s.txt");
    give_name(&mut s, B, "a s.txt");
    choose(&mut s, C);
    let now = [("Old", "a s.txt", 0), ("Old", "c s.txt", 0)];
    assert!(s.f.found(ticket, Ok(given(&now, true))));
    s.f.lay();
    assert_eq!(s.picked_paths(), [PathBuf::from(C)])
}
/// A file of the folder itself gets a name, the search that goes on gives it
/// once more with that, and Escape.
#[test]
fn a_file_that_was_given_twice_and_escape() {
    let (a, b, c) = (("a s.txt", 1), ("b s.txt", 2), ("c s.txt", 1));
    let all = [a, b, c].map(|f| ("", f.0, f.1));
    let (mut s, ticket) = has_found(&[a, b], &all[..2], false);
    give_name(&mut s, r"C:\work\a s.txt", "c s.txt");
    assert!(s.f.found(ticket, Ok(given(&all, true))));
    s.f.lay();
    assert_eq!(sorted(s.paths()), ["b s.txt", "c s.txt"].map(at));
    assert_eq!(s.picked_paths(), [at("c s.txt")]);
    s.key(Key::Escape, NONE);
    let shown = sorted(s.paths());
    is_read(&mut s, &[b, c]);
    assert_eq!(
        s.picked_paths(),
        [at("c s.txt")],
        "{shown:?} until it is read"
    )
}
/// The folder was being read before the names changed, and that comes only
/// after Escape.
#[test]
fn a_reading_that_began_before_the_names_changed() {
    let real = Real::new("before", &THREE);
    let mut s = real.looks();
    s.key(Key::Escape, NONE);
    s.f.wants();
    s.f.look_again(Path::new(HERE));
    let read = s.f.wants().into_iter().find_map(|w| match w {
        Want::Read { ticket, .. } => Some(ticket),
        _ => None,
    });
    let list = listing::read(&real.0, &AtomicBool::new(false), |_| ());
    let mut before = laid(list.unwrap().0, Default::default());
    before.path = HERE.into();
    s.key(Key::Letter('F'), CTRL);
    let mut ticket = s.sought().0;
    if ticket.is_none() {
        s.key(Key::Letter('F'), CTRL);
        ticket = s.sought().0
    }
    up(&real);
    assert!(s.f.found(ticket.expect("a search").0, Ok(real.found(true))));
    s.f.part = Part::List;
    s.f.lay();
    choose(&mut s, r"C:\work\s 3.txt");
    s.key(Key::Escape, NONE);
    s.f.loaded(read.expect("it is read"), Ok(before));
    s.f.lay();
    let gone = thrown_away(&mut s);
    assert!(gone.is_empty() || gone == [at("s 3.txt")], "{gone:?} goes")
}

// What was tried and holds.

/// F2 right after Escape means the file by the name it has, and the next
/// reading says all names itself.
#[test]
fn a_name_right_after_escape() {
    let real = Real::new("f2", &THREE);
    let mut s = real.looks();
    up(&real);
    finds(&mut s, &real);
    choose(&mut s, r"C:\work\s 3.txt");
    s.key(Key::Escape, NONE);
    assert_eq!(sorted(s.paths()), ["s 2.txt", "s 3.txt", "s 4.txt"].map(at));
    s.key(Key::F(2), NONE);
    s.key(Key::Letter('A'), CTRL);
    s.text("s 9.txt");
    let mut read = None;
    s.key(Key::Enter, NONE);
    let mut asked = None;
    for want in s.f.wants() {
        match want {
            Want::Change(Change::Rename(number, all)) => asked = Some((number, all)),
            Want::Read { ticket, .. } => read = Some(ticket),
            _ => {}
        }
    }
    let (number, all) = asked.expect("a new name");
    assert_eq!(all, [(at("s 3.txt"), "s 9.txt".to_string())]);
    real.call("s 3.txt", "s 9.txt");
    s.f.renamed(number, &[]);
    real.call("s 4.txt", "s 5.txt");
    let list = listing::read(&real.0, &AtomicBool::new(false), |_| ());
    let mut now = laid(list.unwrap().0, Default::default());
    now.path = HERE.into();
    assert!(s.f.loaded(read.expect("it is read"), Ok(now)));
    s.f.lay();
    assert_eq!(sorted(s.paths()), ["s 2.txt", "s 5.txt", "s 9.txt"].map(at));
    assert_eq!(s.picked_paths(), [at("s 9.txt")])
}
/// A name that was told after F5 is not kept once another program has given
/// the file one more, and F5.
#[test]
fn a_name_that_was_given_while_it_looked_is_not_kept_for_ever() {
    let real = Real::new("kept", &[r"Old\s a.txt", r"Old\s b.txt"]);
    let mut s = real.looks();
    let number = begin_name(&mut s, r"C:\work\Old\s a.txt", "s c.txt");
    let ticket = look_again(&mut s);
    let before = real.found(true);
    real.call(r"Old\s a.txt", r"Old\s c.txt");
    s.f.renamed(number, &[]);
    assert!(s.f.found(ticket, Ok(before)));
    s.f.lay();
    assert_eq!(s.picked_paths(), [at(r"Old\s c.txt")]);
    real.call(r"Old\s c.txt", r"Old\s d.txt");
    finds(&mut s, &real);
    assert_eq!(sorted(s.paths()), [r"Old\s b.txt", r"Old\s d.txt"].map(at))
}
