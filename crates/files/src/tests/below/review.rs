//! Review of the search below, 26 December 2026. Whatever is done with a file
//! that was found means the file that was chosen, also when names change or
//! results arrive in between. Each test says what should be. One that is red
//! is a finding.
use super::*;
use crate::menu::Refusal;

pub(super) const A: &str = r"C:\work\Old\a s.txt";
pub(super) const B: &str = r"C:\work\Old\b s.txt";
pub(super) const C: &str = r"C:\work\Old\c s.txt";
/// Files of one folder below, by their names.
pub(super) fn old<'a>(names: &[&'a str]) -> Vec<Far<'a>> {
    names.iter().map(|n| ("Old", *n, 1, 9, 0)).collect()
}
/// A folder that is looked through for `s`, and these were found so far.
pub(super) fn looks(found: &[Far], end: bool) -> (Stage, u64) {
    let mut s = Stage::new();
    s.f.motion = false;
    s.f.can = crate::menu::Can {
        copy: true,
        change: true,
        rename: true,
        bin: true,
        paste: true,
        guest: true,
    };
    s.show(HERE, &OWN);
    s.f.now += 1.;
    let ticket = s.look_below("s");
    s.found(ticket, found, end);
    s.f.part = Part::List;
    s.f.lay();
    (s, ticket)
}
pub(super) fn choose(s: &mut Stage, path: &str) {
    let row = s.paths().iter().position(|p| p == Path::new(path));
    let row = row.unwrap_or_else(|| panic!("no {path} in {:?}", s.paths()));
    s.f.reach_row(0, row, Reach::Only);
    s.f.lay();
    s.f.wants();
    assert_eq!(s.picked_paths(), [PathBuf::from(path)])
}
/// Write another name for it. The number of the change.
pub(super) fn begin_name(s: &mut Stage, path: &str, name: &str) -> u64 {
    choose(s, path);
    s.key(Key::F(2), NONE);
    s.key(Key::Letter('A'), CTRL);
    s.text(name);
    s.key(Key::Enter, NONE);
    match change(s) {
        Change::Rename(number, all) => {
            assert_eq!(all, [(PathBuf::from(path), name.to_string())]);
            number
        }
        other => panic!("{other:?}"),
    }
}
pub(super) fn give_name(s: &mut Stage, path: &str, name: &str) {
    let number = begin_name(s, path, name);
    s.f.renamed(number, &[]);
    s.f.lay()
}
pub(super) fn look_again(s: &mut Stage) -> u64 {
    s.key(Key::F(5), NONE);
    s.sought().0.expect("it looks again").0
}
pub(super) fn thrown_away(s: &mut Stage) -> Vec<PathBuf> {
    s.key(Key::Delete, NONE);
    let all = s.f.wants().into_iter().filter_map(|w| match w {
        Want::Change(Change::Recycle(paths)) => Some(paths),
        _ => None,
    });
    all.flatten().collect()
}
pub(super) fn sorted(mut all: Vec<PathBuf>) -> Vec<PathBuf> {
    all.sort();
    all
}

/// `a` becomes `c`, and `b` becomes `a`. Then more results arrive of the same
/// search, and Delete is pressed.
#[test]
fn a_chain_of_names_and_the_next_results() {
    let mut wrong = vec![];
    for turn in 0..24 {
        let (mut s, ticket) = looks(&old(&["a s.txt", "b s.txt"]), false);
        give_name(&mut s, A, "c s.txt");
        give_name(&mut s, B, "a s.txt");
        let on = if turn % 2 == 0 { A } else { C };
        choose(&mut s, on);
        let mut more = old(&["a s.txt", "b s.txt"]);
        more.push(("Photos", "z s.txt", 1, 9, 0));
        s.found(ticket, &more, false);
        let shown = sorted(s.paths());
        let gone = thrown_away(&mut s);
        let all = [A, C, r"C:\work\Photos\z s.txt"].map(PathBuf::from);
        if gone != [PathBuf::from(on)] || shown != all {
            wrong.push(format!("chosen {on}: {gone:?} goes, shown {shown:?}"))
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}")
}
/// Three files get the numbers one higher, all at once, while it still looks.
#[test]
fn many_names_that_move_up_by_one_and_the_next_results() {
    let names = ["s 1.txt", "s 2.txt", "s 3.txt"];
    let (mut s, ticket) = looks(&old(&names), false);
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::F(2), NONE);
    for (field, text) in [(batch::NAME, "s ?"), (batch::START, "2")] {
        s.press(Spot::Batch(batch::Press::Field(field)));
        s.key(Key::Letter('A'), CTRL);
        s.text(text)
    }
    s.key(Key::Enter, NONE);
    let Change::Rename(number, all) = change(&mut s) else {
        panic!()
    };
    assert_eq!(all.len(), 3);
    s.f.renamed(number, &[]);
    s.f.lay();
    let new = ["s 2.txt", "s 3.txt", "s 4.txt"].map(|n| Path::new(r"C:\work\Old").join(n));
    assert_eq!(sorted(s.picked_paths()), new);
    let mut more = old(&names);
    more.push(("Photos", "z s.txt", 1, 9, 0));
    s.found(ticket, &more, false);
    assert_eq!(sorted(s.picked_paths()), new, "what is chosen stays so");
    assert_eq!(s.paths().len(), 4);
    assert!(new.iter().all(|n| s.paths().contains(n)), "{:?}", s.paths())
}
/// The same two names, and then F5. The old name of the one is that of the
/// other by now.
#[test]
fn a_chain_of_names_and_another_search() {
    let (mut s, _) = looks(&old(&["a s.txt", "b s.txt"]), true);
    give_name(&mut s, A, "c s.txt");
    give_name(&mut s, B, "a s.txt");
    choose(&mut s, C);
    let ticket = look_again(&mut s);
    assert_eq!(s.picked_paths(), [PathBuf::from(C)]);
    s.found(ticket, &old(&["a s.txt", "c s.txt"]), true);
    assert_eq!(sorted(s.paths()), [A, C].map(PathBuf::from));
    assert_eq!(thrown_away(&mut s), [PathBuf::from(C)])
}
/// One name, F5 and Enter.
#[test]
fn a_new_name_and_another_search() {
    let (mut s, _) = looks(&old(&["a s.txt", "b s.txt"]), true);
    give_name(&mut s, A, "c s.txt");
    assert_eq!(s.picked_paths(), [PathBuf::from(C)]);
    let ticket = look_again(&mut s);
    s.found(ticket, &old(&["b s.txt", "c s.txt"]), true);
    s.key(Key::Enter, NONE);
    let opened = asked(&mut s, |w| match w {
        Want::Open(paths) => Some(paths),
        _ => None,
    });
    assert_eq!(opened, [PathBuf::from(C)])
}
/// The name is still being given when another search finds a file that has it
/// already. The file keeps its own, and stays the one that is chosen.
#[test]
fn a_name_that_is_taken_and_another_search() {
    let (mut s, _) = looks(&old(&["a s.txt", "c s.txt"]), true);
    let number = begin_name(&mut s, A, "b s.txt");
    let ticket = look_again(&mut s);
    s.found(ticket, &old(&["a s.txt", "b s.txt", "c s.txt"]), true);
    s.f.renamed(number, &[(A.into(), Refusal::Taken)]);
    s.f.lay();
    let said = s.f.is_naming() || s.f.note.is_some();
    if s.f.is_naming() {
        s.key(Key::Escape, NONE)
    }
    let gone = thrown_away(&mut s);
    assert_eq!((gone, said), (vec![PathBuf::from(A)], true))
}
/// A folder is made here before anything was found. The first results come
/// before the folder is read again, and one of them has the same name.
#[test]
fn a_new_folder_and_the_first_results() {
    let mut s = Stage::new();
    s.f.can.change = true;
    s.f.can.rename = true;
    s.show(HERE, &OWN);
    let ticket = s.look_below("new");
    s.f.part = Part::List;
    s.key(Key::Letter('N'), BOTH);
    assert_eq!(change(&mut s), Change::NewFolder(HERE.into()));
    let name = "New folder";
    // As the window does when the job is over.
    let acts = s.f.acts();
    let made = Path::new(HERE).join(name);
    s.f.settled(&[], std::slice::from_ref(&made), Some(acts));
    s.f.brought(Path::new(HERE), vec![name.into()], acts, true);
    s.f.look_again(Path::new(HERE));
    s.found(ticket, &[("Old", name, 0, 1, DIR)], false);
    let mut own = OWN.to_vec();
    own.push((name, 0, 1, DIR));
    s.answer(&own);
    if s.f.is_naming() {
        s.key(Key::Letter('A'), CTRL);
        s.text("Trip");
        s.key(Key::Enter, NONE);
        let Change::Rename(_, all) = change(&mut s) else {
            panic!()
        };
        assert_eq!(all[0].0, made, "the new one gets its name, and no other")
    }
    let other = PathBuf::from(r"C:\work\Old\New folder");
    assert!(!s.picked_paths().contains(&other), "nobody has chosen it")
}
/// The same with files that come back to this folder by a step back.
#[test]
fn files_that_come_back_and_the_first_results() {
    let mut s = Stage::new();
    s.f.can.change = true;
    s.show(HERE, &OWN[..3]);
    let ticket = s.look_below("same");
    s.f.part = Part::List;
    s.key(Key::Letter('Z'), CTRL);
    s.f.wants();
    let acts = s.f.acts();
    s.f.settled(&[], &[PATHS[0].into()], Some(acts));
    s.f.brought(Path::new(HERE), vec!["same.txt".into()], acts, false);
    s.f.look_again(Path::new(HERE));
    s.found(ticket, &SAME[1..], false);
    s.answer(&OWN);
    let gone = thrown_away(&mut s);
    let below = |p: &PathBuf| p != Path::new(PATHS[0]);
    assert!(!gone.iter().any(below), "{gone:?} goes")
}
/// The file of an open menu is there no more. What is chosen in the menu is
/// not done with another one.
#[test]
fn a_menu_whose_file_has_gone() {
    for what in [Do::Open, Do::Deed(Deed::Reveal)] {
        let mut s = on_stage();
        let at = s.row(0, false);
        let m = menu(&mut s, at);
        assert_eq!(m.wish.on.paths(), [PathBuf::from(PATHS[0])]);
        s.f.settled(&[PATHS[0].into()], &[], None);
        s.f.lay();
        s.f.carry_out(&m.wish.on, &what);
        for want in s.f.wants() {
            match want {
                Want::Open(paths) => assert_eq!(paths, [PathBuf::from(PATHS[0])], "{what:?}"),
                Want::Read { path, .. } => assert_eq!(path, Path::new(HERE), "{what:?}"),
                _ => {}
            }
        }
    }
}
/// A search that began while another folder was on its way ends when that is
/// there: somebody hears of it, or still waits for it.
#[test]
fn a_search_from_a_folder_that_is_being_left() {
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    s.f.show(Path::new(r"C:\else"), vec![]);
    let mut wants = s.f.wants().into_iter();
    let read = wants.find_map(|w| match w {
        Want::Read { ticket, sort, .. } => Some((ticket, sort)),
        _ => None,
    });
    let (read, sort) = read.unwrap();
    let ticket = s.look_below("same");
    let mut l = loaded(&OWN, sort);
    l.path = r"C:\else".into();
    assert!(s.f.loaded(read, Ok(l)));
    s.f.lay();
    assert_eq!(s.f.pane().path, Path::new(r"C:\else"));
    let ended = s.sought().1.contains(&ticket);
    assert!(ended || s.f.tickets().contains(&ticket), "nobody ends it")
}

// What was tried and holds.

/// Every deed again, with results that arrive before each key: in front of
/// the chosen one, behind it, and with the order turned over.
#[test]
fn results_that_arrive_before_a_key_change_nothing() {
    for (i, path) in PATHS.iter().enumerate() {
        for down in [false, true] {
            let mut s = Stage::new();
            s.f.can.change = true;
            s.show(HERE, &OWN);
            let ticket = s.look_below("same");
            s.found(ticket, &SAME, false);
            s.f.part = Part::List;
            if down {
                let sort = platform_win::listing::Sort {
                    down: true,
                    ..Default::default()
                };
                let room = s.f.room(0);
                s.f.pane_mut().sort_by(sort, room);
                s.f.lay()
            }
            choose(&mut s, path);
            let mut more = SAME.to_vec();
            for way in ["A", "Old 2", "Z"] {
                more.push((way, "same.txt", 1, 1, 0));
                s.found(ticket, &more, false);
                assert_eq!(s.picked_paths(), [PathBuf::from(path)]);
                assert_eq!(thrown_away(&mut s), [PathBuf::from(path)], "{i} {way}")
            }
            // More letters and fewer.
            s.key(Key::Letter('F'), CTRL);
            s.key(Key::End, NONE);
            s.text(".t");
            s.key(Key::Backspace, NONE);
            s.f.part = Part::List;
            s.found(ticket, &more, true);
            assert_eq!(thrown_away(&mut s), [PathBuf::from(path)]);
            // Another search finds them the other way round.
            let ticket = look_again(&mut s);
            more.reverse();
            s.found(ticket, &more, true);
            assert_eq!(thrown_away(&mut s), [PathBuf::from(path)]);
        }
    }
}
/// The folder itself is read again while results are in sight, and Escape.
#[test]
fn the_folder_is_read_again_behind_the_results() {
    for (i, path) in PATHS.iter().enumerate() {
        let mut s = on_stage();
        choose(&mut s, path);
        s.f.look_again(Path::new(HERE));
        s.key(Key::Escape, NONE);
        let now = [("a new one", 1, 1, 0), OWN[2], OWN[3], OWN[0], OWN[1]];
        s.answer(&now);
        let gone = thrown_away(&mut s);
        let own: &[PathBuf] = &[PathBuf::from(PATHS[0])];
        assert_eq!(gone, if i == 0 { own } else { &[] })
    }
}
/// Two panes with the same folder, and results in both.
#[test]
fn two_panes_throw_away_what_each_has_chosen() {
    let mut s = on_stage();
    choose(&mut s, PATHS[1]);
    s.f.act(Deed::Split);
    s.answer(&OWN);
    s.f.pane_mut().filter = Default::default();
    let ticket = {
        s.key(Key::Letter('F'), CTRL);
        s.key(Key::Letter('A'), CTRL);
        s.text("same");
        s.f.wants();
        s.key(Key::Letter('F'), CTRL);
        s.sought().0.expect("a search").0
    };
    let mut other = SAME.to_vec();
    other.reverse();
    s.found(ticket, &other, true);
    s.f.part = Part::List;
    let row = s.paths().iter().position(|p| p == Path::new(PATHS[2]));
    s.f.reach_row(1, row.unwrap(), Reach::Only);
    s.f.lay();
    s.f.wants();
    assert_eq!(thrown_away(&mut s), [PathBuf::from(PATHS[2])]);
    let acts = s.f.acts();
    s.f.settled(&[PATHS[2].into()], &[], Some(acts));
    s.f.lay();
    let left = |s: &Stage, pane: usize| -> Vec<PathBuf> {
        let f = s.f.panes()[pane].folder.as_ref().unwrap();
        f.rows.iter().map(|i| f.path_of(*i)).collect()
    };
    for pane in 0..2 {
        assert_eq!(left(&s, pane), [PATHS[0], PATHS[1]].map(PathBuf::from))
    }
    s.f.act(Deed::OtherPane);
    s.f.lay();
    assert_eq!(thrown_away(&mut s), [PathBuf::from(PATHS[1])])
}

// The same family in a folder that is only read: older than the search.

/// A name was pressed once more, and the folder is read again before its box
/// comes up. A new file stands before the others now.
#[test]
fn a_name_that_waits_for_its_box_and_a_reading_of_the_folder() {
    let mut s = Stage::new();
    s.f.can.rename = true;
    s.show(HERE, &OWN);
    s.f.now += 5.;
    let row = |s: &Stage| s.names().iter().position(|n| n == "same.txt").unwrap();
    let at = s.row(row(&s), false);
    s.click(at, NONE);
    s.f.now += 2.;
    s.click(at, NONE);
    assert!(!s.f.is_naming());
    s.f.look_again(Path::new(HERE));
    let mut now = vec![("new.txt", 1, 1, 0)];
    now.extend(OWN);
    s.answer(&now);
    assert_eq!(s.chosen(), ["same.txt"]);
    s.f.now += 1.;
    s.f.step(0.01);
    s.f.lay();
    let on = s.f.naming().map(|n| {
        let f = s.f.pane().folder.as_ref().unwrap();
        f.path_of(n.entry)
    });
    assert!(
        on.is_none() || on == Some(PathBuf::from(PATHS[0])),
        "{on:?}"
    )
}
/// The sheet for many names is open, the folder is read again, and Enter
/// comes before the next picture.
#[test]
fn many_names_and_a_reading_of_the_folder_before_the_next_picture() {
    let mut s = Stage::new();
    s.f.can.rename = true;
    s.show(HERE, &OWN);
    for (row, how) in [(2, Reach::Only), (3, Reach::Add(true))] {
        s.f.reach_row(0, row, how)
    }
    s.f.lay();
    assert_eq!(s.chosen(), ["other.txt", "same.txt"]);
    s.key(Key::F(2), NONE);
    s.text("trip ?");
    s.f.wants();
    s.f.look_again(Path::new(HERE));
    let read = s.f.wants().into_iter().find_map(|w| match w {
        Want::Read { ticket, sort, .. } => Some((ticket, sort)),
        _ => None,
    });
    let (ticket, sort) = read.unwrap();
    let mut now = vec![("new.txt", 1, 1, 0)];
    now.extend(OWN);
    let mut l = loaded(&now, sort);
    l.path = HERE.into();
    assert!(s.f.loaded(ticket, Ok(l)));
    s.f.key(Key::Enter, NONE, false);
    let Change::Rename(_, all) = change(&mut s) else {
        panic!()
    };
    let from: Vec<PathBuf> = all.into_iter().map(|p| p.0).collect();
    assert_eq!(
        from,
        ["other.txt", "same.txt"].map(|n| Path::new(HERE).join(n))
    )
}

// Names that were given are known to the rows, and not to what looks through
// them. No results arrive here, and nothing is in a hurry.

/// `a` is called `c` now, and `b` is `a`. A letter goes to the file that is
/// called so on the screen.
#[test]
fn a_letter_goes_to_the_name_that_is_seen() {
    let (mut s, _) = looks(&old(&["a s.txt", "b s.txt"]), true);
    give_name(&mut s, A, "c s.txt");
    give_name(&mut s, B, "a s.txt");
    s.f.now += 5.;
    s.text("a");
    assert_eq!(thrown_away(&mut s), [PathBuf::from(A)])
}
/// The same with one letter more in the filter, and all that it leaves.
#[test]
fn a_filter_leaves_the_names_that_are_seen() {
    let (mut s, _) = looks(&old(&["s a.txt", "s b.txt"]), true);
    let at = |name: &str| Path::new(r"C:\work\Old").join(name);
    give_name(&mut s, r"C:\work\Old\s a.txt", "s c.txt");
    give_name(&mut s, r"C:\work\Old\s b.txt", "s a.txt");
    s.key(Key::Letter('F'), CTRL);
    s.key(Key::End, NONE);
    s.text(" a");
    assert!(s.sought().0.is_none(), "more letters look for nothing new");
    s.f.part = Part::List;
    s.key(Key::Letter('A'), CTRL);
    let gone = thrown_away(&mut s);
    assert!(!gone.contains(&at("s c.txt")), "{gone:?} goes for `s a`")
}
/// A file goes while a button is held on another one, which is one of several
/// that are chosen. Let go, it is the one that was pressed.
#[test]
fn a_button_that_is_held_while_a_file_goes() {
    let mut s = on_stage();
    s.key(Key::Letter('A'), CTRL);
    let at = s.row(1, false);
    s.f.moved(at, NONE);
    s.f.down(Button::Left, at, 1, NONE);
    s.f.settled(&[PATHS[0].into()], &[], None);
    s.f.lay();
    s.f.up(Button::Left, at, NONE);
    s.f.lay();
    assert_eq!(s.picked_paths(), [PathBuf::from(PATHS[1])])
}
/// The old report is thrown away, the new one gets its name, and more results
/// arrive of the same search. A name that is free again was no other file's.
#[test]
fn the_name_of_a_file_that_was_thrown_away_and_the_next_results() {
    let (mut s, ticket) = looks(&old(&["a s.txt", "b s.txt"]), false);
    choose(&mut s, A);
    assert_eq!(thrown_away(&mut s), [PathBuf::from(A)]);
    s.f.settled(&[A.into()], &[], Some(s.f.acts()));
    s.f.lay();
    give_name(&mut s, B, "a s.txt");
    assert_eq!(s.paths(), [PathBuf::from(A)]);
    let mut more = old(&["a s.txt", "b s.txt"]);
    more.push(("Photos", "z s.txt", 1, 9, 0));
    s.found(ticket, &more, false);
    let shown = [A, r"C:\work\Photos\z s.txt"].map(PathBuf::from);
    assert_eq!(
        (sorted(s.paths()), s.picked_paths()),
        (shown.into(), vec![A.into()])
    )
}
