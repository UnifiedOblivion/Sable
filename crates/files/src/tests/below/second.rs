//! The second look, 26 December 2026, at what the first review led to. Where
//! the drive's number of a file decides, the lists are read from real files.
use super::{review::*, *};
use platform_win::listing;
use std::sync::atomic::AtomicBool;

/// A folder of the test's own, which stands for `C:\work`.
pub(super) struct Real(pub(super) PathBuf);
impl Real {
    pub(super) fn new(name: &str, files: &[&str]) -> Self {
        let name = format!("sable-second-{name}-{}", std::process::id());
        let real = Self(std::env::temp_dir().join(name));
        for file in files {
            let path = real.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap()
        }
        real
    }
    pub(super) fn call(&self, from: &str, to: &str) {
        std::fs::rename(self.0.join(from), self.0.join(to)).unwrap()
    }
    pub(super) fn found(&self, end: bool) -> Found {
        let of = listing::Below {
            top: &self.0,
            hands: 1,
            most: 100,
            seen: &|_, _| true,
            wanted: &|list| crate::matches(list, "s"),
        };
        let stop = AtomicBool::new(false);
        let (list, reached) = listing::below(&of, &stop, &mut |_, _| true).unwrap();
        assert!((0..list.len()).all(|i| list.id(i) != 0));
        Found {
            loaded: laid(list, Default::default()),
            reached,
            end,
            held: Arc::new(()),
        }
    }
    pub(super) fn answer(&self, s: &mut Stage) {
        let read = s.f.wants().into_iter().find_map(|w| match w {
            Want::Read { ticket, .. } => Some(ticket),
            _ => None,
        });
        let list = listing::read(&self.0, &AtomicBool::new(false), |_| ())
            .unwrap()
            .0;
        let mut l = laid(list, Default::default());
        l.path = HERE.into();
        assert!(s.f.loaded(read.expect("the folder is read"), Ok(l)));
        s.f.lay()
    }
    /// It is open, and looked through for `s`.
    pub(super) fn looks(&self) -> Stage {
        let mut s = Stage::new();
        s.f.motion = false;
        s.f.can.change = true;
        s.f.can.rename = true;
        s.f.show(Path::new(HERE), vec![]);
        self.answer(&mut s);
        s.f.now += 1.;
        let ticket = s.look_below("s");
        assert!(s.f.found(ticket, Ok(self.found(true))));
        s.f.part = Part::List;
        s.f.lay();
        s
    }
}
impl Drop for Real {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
pub(super) fn at(name: &str) -> PathBuf {
    Path::new(HERE).join(name)
}

/// Every number goes up by one, F5, one is chosen, and Escape and Delete
/// come faster than the folder is read again.
#[test]
fn escape_and_delete_before_the_folder_is_read() {
    let real = Real::new("up", &["s 1.txt", "s 2.txt", "s 3.txt"]);
    let mut s = real.looks();
    for i in [3, 2, 1] {
        real.call(&format!("s {i}.txt"), &format!("s {}.txt", i + 1))
    }
    let ticket = look_again(&mut s);
    assert!(s.f.found(ticket, Ok(real.found(true))));
    s.f.lay();
    choose(&mut s, r"C:\work\s 3.txt");
    s.key(Key::Escape, NONE);
    s.f.can.change = true;
    let gone = thrown_away(&mut s);
    assert!(gone.is_empty() || gone == [at("s 3.txt")], "{gone:?} goes")
}
/// A program has written a file anew under its name, as most of them do. It
/// is the one that is chosen, also after Escape.
#[test]
fn a_file_that_was_saved_stays_chosen_after_escape() {
    let real = Real::new("saved", &["s 1.txt", "s 2.txt"]);
    let mut s = real.looks();
    std::fs::write(real.0.join("new"), "anew").unwrap();
    real.call("new", "s 1.txt");
    let ticket = look_again(&mut s);
    assert!(s.f.found(ticket, Ok(real.found(true))));
    s.f.lay();
    choose(&mut s, r"C:\work\s 1.txt");
    s.key(Key::Escape, NONE);
    real.answer(&mut s);
    assert_eq!(s.picked_paths(), [at("s 1.txt")])
}
/// F5, and two names are given while the new search has not found as much as
/// is shown. The new name of the first does not match, and its old one is that
/// of the second by now.
#[test]
fn names_that_are_given_while_another_search_catches_up() {
    let mut wrong = vec![];
    for _ in 0..12 {
        let real = Real::new("catches", &[r"Old\s a.txt", r"Old\s b.txt"]);
        let mut s = real.looks();
        let ticket = look_again(&mut s);
        give_name(&mut s, r"C:\work\Old\s a.txt", "old.txt");
        real.call(r"Old\s a.txt", r"Old\old.txt");
        give_name(&mut s, r"C:\work\Old\s b.txt", "s a.txt");
        real.call(r"Old\s b.txt", r"Old\s a.txt");
        choose(&mut s, r"C:\work\Old\old.txt");
        assert!(s.f.found(ticket, Ok(real.found(true))));
        s.f.lay();
        let shown = s.paths();
        let gone = thrown_away(&mut s);
        let other = at(r"Old\s a.txt");
        if gone.contains(&other) || !shown.contains(&other) {
            wrong.push(format!("shown {shown:?}, {gone:?} goes"))
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}")
}
/// F5 while a name is still being given. The folder was read before the file
/// had it, and that is told before the results come.
#[test]
fn a_name_that_is_given_after_its_folder_was_read() {
    let (mut s, _) = looks(&old(&["a s.txt", "b s.txt"]), true);
    let number = begin_name(&mut s, A, "c s.txt");
    let ticket = look_again(&mut s);
    s.f.renamed(number, &[]);
    s.found(ticket, &old(&["a s.txt", "b s.txt"]), true);
    assert_eq!(sorted(s.paths()), [B, C].map(PathBuf::from));
    assert_eq!(s.picked_paths(), [PathBuf::from(C)])
}
/// `a` becomes `c` and is thrown away, `b` becomes `c`, and F5.
#[test]
fn a_name_that_two_files_had_one_after_the_other() {
    let mut lost = 0;
    for _ in 0..24 {
        let (mut s, _) = looks(&old(&["a s.txt", "b s.txt"]), true);
        give_name(&mut s, A, "c s.txt");
        s.f.settled(&[C.into()], &[], Some(s.f.acts()));
        s.f.lay();
        give_name(&mut s, B, "c s.txt");
        let ticket = look_again(&mut s);
        s.found(ticket, &old(&["c s.txt"]), true);
        assert_eq!(s.paths(), [PathBuf::from(C)]);
        lost += usize::from(s.picked_paths() != [PathBuf::from(C)])
    }
    assert_eq!(lost, 0, "of 24 the choice is lost")
}
/// A menu for three files, of which the last one goes. What is said names
/// that one, or none.
#[test]
fn a_menu_for_several_of_which_one_has_gone() {
    let (mut s, _) = looks(&old(&["a s.txt", "b s.txt", "c s.txt"]), true);
    s.key(Key::Letter('A'), CTRL);
    let at = s.row(0, false);
    let m = menu(&mut s, at);
    s.f.settled(&[C.into()], &[], None);
    s.f.lay();
    s.f.carry_out(&m.wish.on, &Do::Open);
    let note = s.f.note.clone().unwrap_or_default();
    assert!(!note.contains("a s.txt"), "it says: {note}")
}

// What was tried and holds.

/// The new folder of the first review, and then Escape.
#[test]
fn a_new_folder_behind_the_results_and_escape() {
    let mut s = Stage::new();
    s.f.can.change = true;
    s.f.can.rename = true;
    s.show(HERE, &OWN);
    let ticket = s.look_below("new");
    s.f.part = Part::List;
    s.key(Key::Letter('N'), BOTH);
    let acts = s.f.acts();
    let name = "New folder";
    s.f.brought(Path::new(HERE), vec![name.into()], acts, true);
    s.f.look_again(Path::new(HERE));
    s.found(ticket, &[("Old", name, 0, 1, DIR)], true);
    let mut own = OWN.to_vec();
    own.push((name, 0, 1, DIR));
    s.answer(&own);
    assert!(!s.f.is_naming());
    s.key(Key::Escape, NONE);
    s.f.look_again(Path::new(HERE));
    if s.f.has_wants() {
        s.answer(&own);
    }
    assert!(!s.f.is_naming(), "nobody expects it now");
    assert!(s.names().contains(&name.to_string()))
}
/// A folder comes in parts. A search below it, begun after the first, goes on.
#[test]
fn a_search_below_a_folder_that_comes_in_parts() {
    let mut s = Stage::new();
    s.f.show(Path::new(HERE), vec![]);
    let read = s.f.wants().into_iter().find_map(|w| match w {
        Want::Read { ticket, sort, .. } => Some((ticket, sort)),
        _ => None,
    });
    let (read, sort) = read.unwrap();
    let some = |n: usize| {
        let mut l = loaded(&OWN[..n], sort);
        l.path = HERE.into();
        l
    };
    s.f.begun(read, some(2));
    s.f.lay();
    let ticket = s.look_below("same");
    s.f.begun(read, some(3));
    s.f.lay();
    s.found(ticket, &SAME[..1], false);
    assert!(s.f.loaded(read, Ok(some(4))));
    s.f.lay();
    assert!(!s.sought().1.contains(&ticket) && s.f.awaits(ticket));
    s.found(ticket, &SAME, true);
    assert_eq!(s.paths(), PATHS.map(PathBuf::from))
}
