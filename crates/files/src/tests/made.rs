//! What was just made, brought or named is in sight, whatever the filter says.
use super::*;
use crate::menu::Change;
const HERE: &str = r"C:\work";

/// A folder of which only the names with this in them are shown.
fn filtered(files: &[File], text: &str) -> Stage {
    let mut s = Stage::new();
    s.f.can.rename = true;
    s.show(HERE, files);
    s.f.now += 1.;
    s.key(Key::Letter('F'), CTRL);
    s.text(text);
    s.key(Key::Enter, NONE);
    s
}
/// A job has brought these, and the folder is read again.
fn brought(s: &mut Stage, names: &[&str], new: bool, files: &[File]) {
    let names = names.iter().map(OsString::from).collect();
    s.f.brought(Path::new(HERE), names, s.f.acts(), new);
    s.f.look_again(Path::new(HERE));
    s.answer(files);
}
fn filter(s: &Stage) -> &str {
    &s.f.pane().filter.text
}

#[test]
fn a_new_folder_is_seen_behind_a_filter_and_gets_its_name() {
    let mut s = filtered(&FEW, "a.txt");
    assert_eq!(s.names(), ["a.txt"]);
    let mut more = FEW.to_vec();
    more.push(("New folder", 0, 9, 0x10));
    brought(&mut s, &["New folder"], true, &more);
    assert_eq!((filter(&s), s.names().len()), ("", 5));
    assert_eq!(s.chosen(), ["New folder"]);
    let n = s.f.naming().expect("it asks for its name");
    assert_eq!(n.field.text, "New folder");
}
#[test]
fn what_is_pasted_is_seen_behind_a_filter() {
    let mut s = filtered(&FEW, "a.txt");
    let mut more = FEW.to_vec();
    more.extend([("aa.txt", 1, 9, 0), ("z.md", 1, 9, 0)]);
    brought(&mut s, &["aa.txt", "z.md"], false, &more);
    assert_eq!(filter(&s), "");
    assert_eq!(s.chosen(), ["aa.txt", "z.md"]);
    // What the filter shows anyway leaves it alone.
    let mut s = filtered(&FEW, "txt");
    let mut more = FEW.to_vec();
    more.push(("aa.txt", 1, 9, 0));
    brought(&mut s, &["aa.txt"], false, &more);
    assert_eq!((filter(&s), s.chosen()), ("txt", vec!["aa.txt".into()]));
    // So does one who has gone on to something else.
    let acts = s.f.acts();
    s.key(Key::Home, NONE);
    more.push(("z.md", 1, 9, 0));
    s.f.brought(Path::new(HERE), vec!["z.md".into()], acts, false);
    s.f.look_again(Path::new(HERE));
    s.answer(&more);
    assert_eq!(filter(&s), "txt")
}
/// It would be gone from under the eyes of whoever has just named it.
#[test]
fn a_file_with_another_name_stays_until_the_filter_changes() {
    let mut s = filtered(&FEW, "txt");
    let all = s.names();
    let at = all.iter().position(|n| n == "a.txt").unwrap();
    s.f.reach_row(0, at, Reach::Only);
    s.f.lay();
    s.key(Key::F(2), NONE);
    s.key(Key::Letter('A'), CTRL);
    s.text("a.md");
    s.key(Key::Enter, NONE);
    // It has another ending, which is asked about.
    s.key(Key::Enter, NONE);
    let number = s.f.wants().into_iter().find_map(|w| match w {
        Want::Change(Change::Rename(number, _)) => Some(number),
        _ => None,
    });
    let mut now = FEW.to_vec();
    now.iter_mut().find(|f| f.0 == "a.txt").unwrap().0 = "a.md";
    for _ in 0..2 {
        s.f.renamed(number.unwrap(), &[]);
        brought(&mut s, &["a.md"], false, &now);
        assert_eq!((filter(&s), s.names().len()), ("txt", all.len()));
        assert_eq!(s.chosen(), ["a.md"])
    }
    // Another order leaves it there too.
    s.f.sort(0, By::Modified);
    s.f.lay();
    assert!(s.names().contains(&"a.md".into()));
    // Another filter is about all files again.
    s.key(Key::Letter('F'), CTRL);
    s.text("tx");
    assert!(!s.names().contains(&"a.md".into()), "{:?}", s.names())
}
