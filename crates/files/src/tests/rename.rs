//! New names, one and many. Nobody changes a file here: what is asked of
//! whoever does is read back, and answered.
use super::*;
use crate::{
    batch::{self, Press},
    menu::{Change, Refusal},
    names::Bad,
};
const HERE: &str = r"C:\work";

fn on_stage(files: &[File]) -> Stage {
    let mut s = Stage::new();
    s.f.can.rename = true;
    s.show(HERE, files);
    s.f.now += 1.;
    s
}
/// The names as they are shown.
fn seen(s: &Stage) -> Vec<String> {
    let f = s.f.pane().folder.as_ref().unwrap();
    f.rows.iter().map(|i| f.shown(*i).into_owned()).collect()
}
/// Choose the one file with this name.
fn choose(s: &mut Stage, name: &str) {
    let row = seen(s).iter().position(|n| n == name);
    s.f.reach_row(0, row.expect(name), Reach::Only);
    s.f.lay()
}
fn on(s: &Stage) -> String {
    let f = s.f.pane().folder.as_ref().unwrap();
    f.shown(f.cursor.unwrap()).into_owned()
}
/// What is written in the box, and what of it is marked.
fn written(s: &Stage) -> (String, String) {
    let n = s.f.naming().expect("a name is written");
    (n.field.text.clone(), n.field.chosen().into())
}
fn note(s: &Stage) -> &str {
    s.f.naming().unwrap().note.as_deref().unwrap_or_default()
}
/// The changes that were asked for: their number, and old and new names.
fn changes(s: &mut Stage) -> Vec<(u64, Vec<(String, String)>)> {
    let pair = |(path, new): (PathBuf, String)| {
        assert_eq!(path.parent().unwrap(), Path::new(HERE));
        let old = path.file_name().unwrap().to_string_lossy().into_owned();
        (old, new)
    };
    let of = |w| match w {
        Want::Change(Change::Rename(number, all)) => {
            Some((number, all.into_iter().map(pair).collect()))
        }
        _ => None,
    };
    s.f.wants().into_iter().filter_map(of).collect()
}
fn pair(old: &str, new: &str) -> (String, String) {
    (old.into(), new.into())
}
fn letters(s: &mut Stage, text: &str) {
    s.key(Key::Letter('A'), CTRL);
    s.text(text)
}

#[test]
fn a_name_is_written_where_it_stands() {
    let mut s = on_stage(&FEW);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::F(2), NONE);
    assert_eq!(written(&s), pair("a.txt", "a"));
    // It has the letters where they stood, and nothing goes to the list.
    let (at, l) = (s.f.layout.naming.unwrap(), &s.f.layout.panes[0]);
    let row = s.f.place(0, 1);
    assert!(at.y >= row.y && at.foot() <= row.foot() && at.right() < l.columns[1].1);
    // Once more, and it marks the ending, and then all of it.
    s.key(Key::F(2), NONE);
    assert_eq!(written(&s).1, "txt");
    s.key(Key::F(2), NONE);
    assert_eq!(written(&s).1, "a.txt");
    s.key(Key::F(2), NONE);
    s.text("notes of ");
    s.f.write("the year");
    assert_eq!(written(&s).0, "notes of the year.txt");
    s.key(Key::Enter, NONE);
    let done = changes(&mut s);
    assert_eq!(done[0].1, [pair("a.txt", "notes of the year.txt")]);
    // It is called so at once, and stays where it was.
    assert!(!s.f.is_naming());
    assert_eq!(seen(&s)[1], "notes of the year.txt");
    // Enter opens it, by its new name.
    s.key(Key::Enter, NONE);
    let opened = s.f.wants().into_iter().any(
        |w| matches!(w, Want::Open(p) if p == [Path::new(HERE).join("notes of the year.txt")]),
    );
    assert!(opened);
    // The folder is read again: now it goes to its place, and is chosen.
    s.f.renamed(done[0].0, &[]);
    s.f.look_again(Path::new(HERE));
    s.answer(&[
        FEW[0],
        FEW[2],
        FEW[3],
        FEW[4],
        ("notes of the year.txt", 10, 4, 0),
    ]);
    assert_eq!(s.names()[3], "notes of the year.txt");
    assert_eq!(s.chosen(), ["notes of the year.txt"]);
    let f = s.f.pane().folder.as_ref().unwrap();
    assert!(f.called.is_empty());
    // A folder is marked whole.
    s.key(Key::Home, NONE);
    s.key(Key::F(2), NONE);
    assert_eq!(written(&s).1, "Folder")
}
#[test]
fn a_name_is_dropped_or_kept_with_what_is_done_next() {
    let mut s = on_stage(&FEW);
    choose(&mut s, "a.txt");
    s.key(Key::F(2), NONE);
    letters(&mut s, "x.txt");
    s.key(Key::Escape, NONE);
    assert!(!s.f.is_naming() && changes(&mut s).is_empty());
    assert_eq!(on(&s), "a.txt");
    // The same name is no change, and neither is a space behind it.
    s.key(Key::F(2), NONE);
    s.key(Key::Enter, NONE);
    s.key(Key::F(2), NONE);
    s.key(Key::End, NONE);
    s.text(" ");
    s.key(Key::Enter, NONE);
    assert!(!s.f.is_naming() && changes(&mut s).is_empty());
    // A press elsewhere keeps it, and does what it does.
    s.key(Key::F(2), NONE);
    s.text("x");
    let there = s.row(2, false);
    s.click(there, NONE);
    assert_eq!(changes(&mut s)[0].1, [pair("a.txt", "x.txt")]);
    assert_eq!(on(&s), "b.txt");
    // So does a key that means something else.
    s.key(Key::F(2), NONE);
    s.text("y");
    s.key(Key::Letter('B'), CTRL);
    assert_eq!(changes(&mut s)[0].1, [pair("b.txt", "y.txt")]);
    // A press into the box is none.
    s.key(Key::F(2), NONE);
    let at = s.middle(Spot::Naming);
    s.click(at, NONE);
    assert!(s.f.is_naming() && written(&s).1.is_empty());
    // Where something would have to be asked, the file keeps its name.
    letters(&mut s, "c.png");
    s.click(there, NONE);
    assert!(!s.f.is_naming() && changes(&mut s).is_empty());
    assert!(s.f.status().0.starts_with("Couldn’t rename “y.txt”"));
    // The window loses the keyboard, and has it again: nothing is lost.
    s.key(Key::F(2), NONE);
    s.text("long");
    s.f.set_active(false);
    s.f.set_active(true);
    assert_eq!(written(&s).0, "long.txt")
}
#[test]
fn tab_goes_on_to_the_next_one_as_they_were_shown() {
    let mut s = on_stage(&FEW);
    choose(&mut s, "a.txt");
    s.key(Key::F(2), NONE);
    s.text("z");
    s.key(Key::Tab, NONE);
    assert_eq!(written(&s), pair("b.txt", "b"));
    s.text("a");
    s.key(Key::Tab, NONE);
    s.key(Key::Tab, SHIFT);
    // The name that was just free again is taken, and that of the other one
    // is not known to the drive yet.
    assert_eq!(written(&s), pair("a.txt", "a"));
    let all: Vec<_> = changes(&mut s).into_iter().map(|c| c.1).collect();
    assert_eq!(all, [[pair("a.txt", "z.txt")], [pair("b.txt", "a.txt")]]);
    // Behind the last one there is none.
    s.key(Key::Tab, NONE);
    s.key(Key::Tab, NONE);
    assert!(!s.f.is_naming());
    assert_eq!(on(&s), "c.png")
}
#[test]
fn what_windows_refuses_is_said_before_enter() {
    let mut s = on_stage(&FEW);
    choose(&mut s, "a.txt");
    s.key(Key::F(2), NONE);
    s.text("a?:b");
    assert_eq!(written(&s).0, "ab.txt");
    s.text("?");
    assert_eq!(note(&s), words::FORBIDDEN);
    s.f.write("c\\d\r\n");
    assert_eq!(written(&s).0, "abcd.txt");
    s.text("e");
    assert_eq!(note(&s), "");
    letters(&mut s, "con.txt");
    assert!(note(&s).contains("Windows"));
    s.key(Key::Enter, NONE);
    assert!(s.f.is_naming());
    letters(&mut s, "");
    s.key(Key::Delete, NONE);
    assert_eq!(note(&s), "");
    s.key(Key::Enter, NONE);
    assert_eq!(note(&s), "Type a name");
    // One that is there, in any capitals, or hidden. Enter offers a free one.
    letters(&mut s, ".HIDDEN");
    assert!(note(&s).contains(".HIDDEN"));
    letters(&mut s, "B.TXT");
    assert!(note(&s).contains("B.TXT"));
    s.key(Key::Enter, NONE);
    assert_eq!(written(&s), pair("B (2).TXT", "B (2)"));
    s.key(Key::Enter, NONE);
    assert_eq!(changes(&mut s)[0].1, [pair("a.txt", "B (2).TXT")]);
    // Its own in other capitals is free.
    s.key(Key::F(2), NONE);
    letters(&mut s, "b (2).txt");
    s.key(Key::Enter, NONE);
    assert_eq!(changes(&mut s)[0].1, [pair("B (2).TXT", "b (2).txt")]);
    // Another ending is asked about once.
    s.key(Key::F(2), NONE);
    letters(&mut s, "b.md");
    s.key(Key::Enter, NONE);
    assert_eq!(note(&s), words::OTHER_ENDING);
    assert!(changes(&mut s).is_empty());
    s.key(Key::Enter, NONE);
    assert_eq!(changes(&mut s)[0].1, [pair("b (2).txt", "b.md")]);
    // A folder has none.
    s.key(Key::Home, NONE);
    s.key(Key::F(2), NONE);
    letters(&mut s, "v1.2");
    s.key(Key::Enter, NONE);
    assert_eq!(changes(&mut s)[0].1, [pair("Folder", "v1.2")])
}
#[test]
fn a_file_that_cannot_have_its_name_gets_its_box_back() {
    let mut s = on_stage(&FEW);
    choose(&mut s, "a.txt");
    s.key(Key::F(2), NONE);
    s.text("new");
    s.key(Key::Enter, NONE);
    let number = changes(&mut s)[0].0;
    let path = |name: &str| Path::new(HERE).join(name);
    s.f.renamed(number + 1, &[(path("a.txt"), Refusal::Busy)]);
    assert!(!s.f.is_naming());
    s.f.renamed(number, &[(path("a.txt"), Refusal::Busy)]);
    s.f.lay();
    assert_eq!(written(&s), pair("new.txt", "new"));
    assert!(note(&s).contains("using"));
    s.key(Key::Escape, NONE);
    assert_eq!(seen(&s)[1], "a.txt");
    // Whoever is at another one by then is not disturbed, but told.
    s.key(Key::F(2), NONE);
    s.text("new");
    s.key(Key::Tab, NONE);
    let number = changes(&mut s)[0].0;
    s.f.renamed(number, &[(path("a.txt"), Refusal::Denied)]);
    assert_eq!(written(&s).0, "b.txt");
    assert!(s.f.status().0.starts_with("Couldn’t rename “a.txt”"));
    assert_eq!(seen(&s)[1], "a.txt");
    s.key(Key::Escape, NONE);
    // A second name that is refused leaves the first one.
    choose(&mut s, "c.png");
    for name in ["one", "two"] {
        s.key(Key::F(2), NONE);
        s.text(name);
        s.key(Key::Enter, NONE)
    }
    let all = changes(&mut s);
    s.f.renamed(all[0].0, &[]);
    s.f.renamed(all[1].0, &[(path("one.png"), Refusal::Taken)]);
    s.key(Key::Escape, NONE);
    assert_eq!(seen(&s)[3], "one.png")
}
#[test]
fn a_slow_second_press_on_the_name_asks_for_a_new_one() {
    let mut s = on_stage(&FEW);
    let on_name = s.row(1, false);
    let wait = |s: &mut Stage, long: f64| {
        s.f.now += long;
        s.f.step(0.);
        s.f.lay();
        s.f.is_naming()
    };
    s.click(on_name, NONE);
    assert!(!wait(&mut s, 0.7));
    s.click(on_name, NONE);
    assert_eq!(s.f.wake_at(), Some(s.f.now + 0.5));
    assert!(!wait(&mut s, 0.3) && wait(&mut s, 0.2));
    s.key(Key::Escape, NONE);
    // The first half of a double click is none.
    s.click(on_name, NONE);
    s.f.now += 0.2;
    s.f.down(Button::Left, on_name, 2, NONE);
    s.f.up(Button::Left, on_name, NONE);
    assert!(!wait(&mut s, 0.6));
    assert!(s.f.wants().iter().any(|w| matches!(w, Want::Open(_))));
    // Neither is a press on its icon, one beside the name, one with a key
    // held, and one that a key follows.
    let icon = (s.f.layout.panes[0].columns[0].1 + 8., on_name.1);
    for (at, m) in [(icon, NONE), (s.row(1, true), NONE), (on_name, SHIFT)] {
        s.click(at, m);
        assert!(!wait(&mut s, 0.6));
        choose(&mut s, "a.txt")
    }
    s.f.now += 1.;
    s.click(on_name, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Up, NONE);
    assert!(!wait(&mut s, 0.6));
    // The press that brings the window to the front only does that.
    s.f.set_active(false);
    s.f.set_active(true);
    s.click(on_name, NONE);
    assert!(!wait(&mut s, 0.6));
    s.click(on_name, NONE);
    assert!(wait(&mut s, 0.6))
}
#[test]
fn without_somebody_who_changes_files_nothing_is_written() {
    let mut s = on_stage(&FEW);
    s.f.can.rename = false;
    let on_name = s.row(1, false);
    s.click(on_name, NONE);
    s.key(Key::F(2), NONE);
    s.f.now += 1.;
    s.click(on_name, NONE);
    s.f.now += 1.;
    s.f.step(0.);
    assert!(!s.f.is_naming() && s.f.wake_at().is_none());
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::F(2), NONE);
    assert!(s.f.batch().is_none())
}
#[test]
fn an_input_method_writes_in_the_box() {
    let mut s = on_stage(&FEW);
    choose(&mut s, "a.txt");
    s.key(Key::F(2), NONE);
    let from = s.f.caret_at().unwrap();
    // It takes the place of what was marked, and is not written yet.
    s.f.compose("にほん", 9);
    s.f.lay();
    assert_eq!(written(&s).0, ".txt");
    assert_eq!(s.f.naming().unwrap().field.seen().text, "にほん.txt");
    assert!(s.f.caret_at().unwrap().0 > from.0);
    s.f.compose("", 0);
    s.f.write("日本");
    s.f.lay();
    assert_eq!(written(&s).0, "日本.txt");
    s.key(Key::Enter, NONE);
    assert_eq!(changes(&mut s)[0].1, [pair("a.txt", "日本.txt")])
}
#[test]
fn below_a_picture_the_box_has_room_and_stays_in_the_list() {
    let mut s = on_stage(&FEW);
    s.key(
        Key::Letter('2'),
        Mods {
            shift: true,
            ..CTRL
        },
    );
    for row in 0..4 {
        s.f.reach_row(0, row, Reach::Only);
        s.key(Key::F(2), NONE);
        s.key(Key::End, NONE);
        s.text(&" and a long name".repeat(4));
        let (at, list) = (s.f.layout.naming.unwrap(), s.f.layout.panes[0].list);
        let tile = s.f.layout.panes[0].tiles[row];
        assert!(at.x >= list.x && at.right() <= list.right());
        assert!(at.w <= 300. && at.y >= tile.picture.foot());
        // The caret stays in it.
        let caret = s.f.caret_at().unwrap().0;
        assert!((at.x..at.right()).contains(&caret), "{caret} {at:?}");
        s.key(Key::Escape, NONE)
    }
}

/// Open the sheet for all files in sight.
fn many_names(files: &[File]) -> Stage {
    let mut s = on_stage(files);
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::F(2), NONE);
    assert!(s.f.batch().is_some());
    s
}
fn new_names(s: &Stage) -> Vec<String> {
    let b = s.f.batch().unwrap();
    (0..b.count()).map(|i| b.line(i).1.to_owned()).collect()
}
fn field(s: &mut Stage, i: usize, text: &str) {
    let at = s.middle(Spot::Batch(Press::Field(i)));
    s.click(at, NONE);
    letters(s, text)
}
#[test]
fn many_files_get_their_names_as_one_change() {
    let mut s = many_names(&FEW);
    // Nothing is changed yet, and nothing can be done.
    assert_eq!(new_names(&s), ["Folder", "a.txt", "b.txt", "c.png"]);
    assert!(!s.f.batch().unwrap().is_ready());
    s.text("Trip ??");
    assert_eq!(
        new_names(&s),
        ["Trip 01", "Trip 02.txt", "Trip 03.txt", "Trip 04.png"]
    );
    field(&mut s, batch::START, "x9");
    assert_eq!(new_names(&s)[..2], ["Trip 09", "Trip 10.txt"]);
    // One name for all of them gets a number behind it.
    field(&mut s, batch::NAME, "Trip");
    assert_eq!(new_names(&s)[3], "Trip (12).png");
    // An empty pattern leaves the names, but for what is sought in them.
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::Delete, NONE);
    field(&mut s, batch::FIND, "B");
    s.key(Key::Tab, NONE);
    s.text("bee");
    assert_eq!(new_names(&s), ["Folder", "a.txt", "bee.txt", "c.png"]);
    let b = s.f.batch().unwrap();
    assert_eq!((b.changed, b.bad, b.is_ready()), (1, 0, true));
    assert!(changes(&mut s).is_empty());
    s.key(Key::Enter, NONE);
    let done = changes(&mut s);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].1, [pair("b.txt", "bee.txt")]);
    assert_eq!(seen(&s)[2], "bee.txt");
    s.f.now += 1.;
    s.f.lay();
    assert!(s.f.batch.is_none() && s.chosen().len() == 4)
}
/// The folder is read again after the last picture, and the names are not those
/// that were agreed to. None is given, and somebody is told why.
#[test]
fn names_that_became_others_are_not_given_and_that_is_said() {
    const SAID: &str = "The folder changed. Check the new names";
    let mut s = many_names(&FEW);
    s.text("Trip ??");
    s.f.look_again(Path::new(HERE));
    for want in s.f.wants() {
        if let Want::Read { ticket, sort, .. } = want {
            let mut l = loaded(&FEW[1..], sort);
            l.path = HERE.into();
            assert!(s.f.loaded(ticket, Ok(l)))
        }
    }
    s.f.key(Key::Enter, NONE, false);
    s.f.lay();
    assert!(s.f.batch().is_some() && changes(&mut s).is_empty());
    assert_eq!(new_names(&s), ["Trip 01.txt", "Trip 02.txt", "Trip 03.png"]);
    assert_eq!(s.f.status(), (SAID.into(), true));
    // These have been seen now.
    s.key(Key::Enter, NONE);
    assert_eq!(changes(&mut s)[0].1.len(), 3);
    assert_ne!(s.f.status().0, SAID)
}
/// Its ending says nothing that its picture does not, and is a part of the
/// name for everybody who does something with it.
#[test]
fn a_shortcut_shows_no_ending_and_keeps_it() {
    let mut s = on_stage(&[("a.txt - Shortcut.lnk", 1, 1, 0), ("b.txt", 1, 1, 0)]);
    let titles = |s: &Stage| {
        let f = s.f.pane().folder.as_ref().unwrap();
        let title = |i: &u32| f.title(*i).into_owned();
        f.rows.iter().map(title).collect::<Vec<_>>()
    };
    assert_eq!(titles(&s), ["a.txt - Shortcut", "b.txt"]);
    assert_eq!(s.names()[0], "a.txt - Shortcut.lnk");
    choose(&mut s, "a.txt - Shortcut.lnk");
    s.key(Key::F(2), NONE);
    assert_eq!(
        written(&s),
        pair("a.txt - Shortcut.lnk", "a.txt - Shortcut")
    );
    s.text("plan");
    s.key(Key::Enter, NONE);
    let wanted = [pair("a.txt - Shortcut.lnk", "plan.lnk")];
    assert_eq!(changes(&mut s)[0].1, wanted);
    // The new name is seen before the folder is read again.
    assert_eq!(titles(&s)[0], "plan")
}
#[test]
fn names_that_clash_are_marked_and_none_is_given() {
    let files = [
        ("1.txt", 1, 1, 0),
        ("2.txt", 1, 1, 0),
        ("3.txt", 1, 1, 0),
        ("4.txt", 1, 1, 0),
        ("Hidden 1.txt", 1, 1, 2),
    ];
    let mut s = on_stage(&files);
    // The first three, all of them but the last.
    choose(&mut s, "1.txt");
    s.key(Key::Down, SHIFT);
    s.key(Key::Down, SHIFT);
    s.key(Key::F(2), NONE);
    // The next one's name is free, for that gets another one too. That of
    // the fourth is not.
    s.text("?");
    field(&mut s, batch::START, "2");
    let bad = |s: &Stage| {
        let b = s.f.batch().unwrap();
        (0..b.count()).map(|i| b.line(i).2).collect::<Vec<_>>()
    };
    assert_eq!(new_names(&s), ["2.txt", "3.txt", "4.txt"]);
    assert_eq!(bad(&s), [None, None, Some(Bad::Taken)]);
    s.key(Key::Enter, NONE);
    assert!(s.f.batch().is_some() && changes(&mut s).is_empty());
    // Nobody sees the hidden one, but its name is taken.
    field(&mut s, batch::NAME, "hidden ?");
    field(&mut s, batch::START, "1");
    assert_eq!(bad(&s), [Some(Bad::Taken), None, None]);
    field(&mut s, batch::NAME, "x*");
    field(&mut s, batch::FIND, "2");
    field(&mut s, batch::REPLACE, "1");
    assert_eq!(bad(&s), [Some(Bad::Twice), Some(Bad::Twice), None]);
    // A name with nothing left in it is none.
    field(&mut s, batch::NAME, "*");
    s.f.reach_write(Spot::Batch(Press::Field(batch::REPLACE)), " ");
    assert_eq!(bad(&s), [None, Some(Bad::Empty), None]);
    // They change places in one step.
    field(&mut s, batch::NAME, "?");
    field(&mut s, batch::START, "1");
    assert_eq!(s.f.batch().unwrap().changed, 0);
    s.key(Key::Enter, NONE);
    assert!(s.f.batch().is_none() && changes(&mut s).is_empty())
}
#[test]
fn the_sheet_is_used_by_keys_and_pointer_and_goes_with_its_folder() {
    let names = many(200);
    let mut s = many_names(&of(&names));
    s.f.motion = false;
    let at = |s: &Stage| s.f.batch().unwrap().at;
    for i in 1..=6 {
        s.key(Key::Tab, NONE);
        assert_eq!(at(&s), i % 6)
    }
    s.key(Key::Tab, SHIFT);
    s.key(Key::Tab, SHIFT);
    // On a button a letter goes nowhere, and Space presses it.
    s.text("x");
    assert_eq!(new_names(&s)[0], names[0]);
    s.key(Key::Space, NONE);
    assert!(s.f.batch().is_none() && !s.f.pane().is_finding(s.f.now));
    s.key(Key::F(2), NONE);
    // The two signs are put in by their buttons.
    s.press(Spot::Batch(Press::Number));
    s.text("-");
    s.press(Spot::Batch(Press::Old));
    assert_eq!(new_names(&s)[6], "007-file 00006.txt");
    // The names scroll, and no more than those in sight have a place.
    let l = |s: &Stage| s.f.layout.batch.clone().unwrap();
    let rows = l(&s).rows;
    assert!(rows.start == 0 && rows.len() < 40);
    s.key(Key::PageDown, NONE);
    assert!(l(&s).rows.start > 5);
    s.f.pointer = Some(s.middle(Spot::Batch(Press::Sheet)));
    s.f.wheel(400., 3., NONE);
    s.f.lay();
    assert_eq!(l(&s).rows.end, 200);
    let thumb = s.middle(Spot::Batch(Press::Thumb));
    s.f.down(Button::Left, thumb, 1, NONE);
    s.f.moved((thumb.0, 0.), NONE);
    s.f.up(Button::Left, (thumb.0, 0.), NONE);
    s.f.lay();
    assert_eq!(l(&s).rows.start, 0);
    // A file below it is not to be reached.
    assert!(matches!(s.f.spot(s.row(3, false)), Some(Spot::Batch(_))));
    // The folder was read again: one file is gone.
    s.f.look_again(Path::new(HERE));
    s.answer(&of(&names[1..]));
    assert_eq!(new_names(&s)[0], "001-file 00001.txt");
    assert_eq!(s.f.batch().unwrap().count(), 199);
    s.key(Key::Escape, NONE);
    assert!(s.f.batch().is_none() && changes(&mut s).is_empty());
    s.f.now += 1.;
    s.f.lay();
    // It goes with a press elsewhere, too.
    s.key(Key::F(2), NONE);
    s.text("x");
    s.press(Spot::Pin(0));
    assert!(s.f.batch().is_none() && changes(&mut s).is_empty())
}
#[test]
#[ignore = "Prints how long the names of many files take with every letter"]
fn time_of_many_names() {
    let names = many(100_000);
    let mut s = on_stage(&of(&names));
    let rows: Vec<u32> = (0..batch::MOST as u32).collect();
    s.f.begin_batch(rows);
    let from = std::time::Instant::now();
    for _ in 0..20 {
        s.f.write("?")
    }
    println!("{:.1?} for each", from.elapsed() / 20)
}
