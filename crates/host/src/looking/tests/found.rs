//! What Search does with the files and folders it finds, for somebody whose
//! folders open in Sable and for everybody else.
use super::*;
use crate::{
    launcher::{look::On as Of, Hit},
    menu::Action,
};

/// Search is open over these folders of the tests, with files in the first.
fn search(folders: &[&str], files: &[(&str, &[u8])], typed: &str) -> Room {
    let mut r = Room::new(folders);
    for (name, bytes) in files {
        newer(&r.dirs[0], name, 1, bytes);
    }
    open(&mut r, files, typed);
    r
}
pub fn open(r: &mut Room, files: &[(&str, &[u8])], typed: &str) {
    let inventory = std::mem::take(&mut r.app.bar.inventory);
    r.app.bar.install(inventory);
    r.app.open(true).unwrap();
    find(r, files, typed)
}
/// This is typed, and these are found for it.
fn find(r: &mut Room, files: &[(&str, &[u8])], typed: &str) {
    r.app.bar.set(typed);
    for (name, bytes) in files {
        let path = r.dirs[0].0.join(name);
        let info = search::FileInfo {
            bytes: bytes.len() as u64,
            modified_ms: None,
        };
        let s = &mut r.app.bar.search;
        s.add_file_with_info(s.generation, name, &path.to_string_lossy(), "", Some(info))
    }
}
/// A key as it comes from the keyboard. True where it is typed as well.
pub fn press(r: &mut Room, key: VIRTUAL_KEY) -> bool {
    let typed = r.app.search_key(key.0, false).unwrap();
    if typed && key == VK_SPACE {
        r.app.bar.edit(Some(' '), false)
    }
    typed
}
/// The arrows have gone to this result.
pub fn choose(r: &mut Room, name: &str) {
    let s = &r.app.bar.search;
    let mut hits = s.hits.iter();
    let i = hits.position(|h| &*s.entry(h.id).unwrap().title == name);
    r.app.bar.select(i.unwrap());
    r.app.access.in_results = true
}
fn spoken(r: &Room) -> (String, String) {
    let look = r.app.bar.look_spoken().unwrap_or_default();
    (look.0, look.1.unwrap_or_default())
}
/// Passes of the loop with Search drawn in each.
pub fn until(r: &mut Room, what: &str, is: impl Fn(&Room) -> bool) {
    r.until(what, |r| {
        r.app.paint_search(1. / 60.).unwrap();
        is(r)
    })
}
fn rows(r: &mut Room) -> Vec<Action> {
    r.app.bar.show_menu(None);
    let menu = r.app.bar.menu.take().unwrap();
    menu.rows.iter().map(|row| row.action).collect()
}

#[test]
fn space_looks_into_what_was_found() {
    on_stage(|| {
        let long = b"a\n".repeat(900);
        let files: [(&str, &[u8]); 3] = [
            ("qz one.txt", b"the first"),
            ("qz two.txt", b"the second"),
            ("qz zoo.txt", &long),
        ];
        let mut r = search(&["Found"], &files, "qz");
        // In the field it is a space.
        assert!(press(&mut r, VK_SPACE));
        assert!(!r.app.bar.is_looked_into());
        assert_eq!(r.app.bar.query, "qz ");
        find(&mut r, &files, "qz");
        choose(&mut r, "qz one.txt");
        assert!(!press(&mut r, VK_SPACE));
        assert!(r.app.bar.is_looked_into());
        assert_eq!(r.app.bar.query, "qz");
        until(&mut r, "read", |r| spoken(r).1.contains("the first"));
        assert!(spoken(&r).0.starts_with("qz one.txt"));
        // Held down it is one press, and nothing that is typed.
        assert!(!r.app.search_key(VK_SPACE.0, true).unwrap());
        assert!(r.app.bar.is_looked_into());
        // It goes on with the arrows.
        press(&mut r, VK_DOWN);
        until(&mut r, "the next", |r| spoken(r).1.contains("the second"));
        press(&mut r, VK_DOWN);
        until(&mut r, "the long one", |r| spoken(r).1.starts_with("a\n"));
        // Its bar is pulled with the pointer.
        let top = |r: &Room| r.app.bar.look_thumb().unwrap();
        let from = top(&r);
        r.app.bar.look_pull(from + 5., true);
        r.app.bar.look_pull(from + 45., false);
        assert!((top(&r) - from - 40.).abs() < 1.5);
        r.app.bar.look_turn(-1., false);
        assert!(top(&r) > from + 40.);
        // What can be pressed is where it is drawn.
        let bar = &r.app.bar;
        let (x, y) = (bar.width() - 33., 94.);
        assert_eq!(bar.hit(x, y), Some(Hit::Look(Of::Close)));
        assert_eq!(bar.hit(120., 300.), Some(Hit::Look(Of::Body)));
        // Esc goes back to the results, and Search stays.
        press(&mut r, VK_ESCAPE);
        assert!(!r.app.bar.is_looked_into() && r.app.visible);
        assert_eq!(r.app.bar.query, "qz");
        let looks = |hit| matches!(hit, Some(Hit::Look(_)));
        assert!(!looks(r.app.bar.hit(120., 300.)));
        // Whoever types on is back at them as well.
        assert!(!press(&mut r, VK_SPACE));
        r.app.bar.edit(Some('x'), false);
        until(&mut r, "back", |r| !r.app.bar.is_looked_into());
        // It can be shown where it lies, without a mouse.
        find(&mut r, &files, "qz");
        choose(&mut r, "qz two.txt");
        let shows = Hit::Button(Action::Location);
        assert_eq!(r.app.bar.target_words(shows).1, "Ctrl Enter");
        r.app.bar_click(shows).unwrap();
        let there = r.dirs[0].0.join("qz two.txt");
        assert_eq!(r.app.handover.asked[1], [there]);
        assert!(!r.app.visible);
        r.until("over", |r| r.at_work() == (0, false))
    })
}
/// Search closes while its file is still being read.
#[test]
fn nobody_waits_for_a_search_that_has_closed() {
    on_stage(|| {
        let files: [(&str, &[u8]); 1] = [("qz one.txt", b"the first")];
        let mut r = search(&["Closing"], &files, "qz");
        choose(&mut r, "qz one.txt");
        press(&mut r, VK_SPACE);
        r.app.paint_search(1. / 60.).unwrap();
        assert!(r.app.looking.looks.is_some());
        r.app.close(false, false).unwrap();
        until(&mut r, "closed", |r| !r.app.closing);
        assert!(!r.app.bar.is_looked_into());
        assert_eq!(r.app.bar.look_wants(), Default::default());
        // It comes up again as it always does.
        r.app.open(true).unwrap();
        r.some(100);
        assert!(!r.app.bar.is_looked_into())
    })
}
#[test]
fn a_folder_that_was_found_opens_where_folders_do() {
    on_stage(|| {
        let mut r = search(&["Qzfolder"], &[], "qzfolder");
        newer(&r.dirs[0], "in it.txt", 1, b"1");
        choose(&mut r, "Qzfolder");
        assert_eq!(r.app.bar.looks_at(), Some(&*r.dirs[0].0));
        // What is in it is told without opening it.
        assert!(!press(&mut r, VK_SPACE));
        until(&mut r, "counted", |r| spoken(r).0.contains("1 file"));
        press(&mut r, VK_SPACE);
        // The menu says it too, and has its own way to where it lies.
        let mine = rows(&mut r);
        assert_eq!(mine[..3], [Action::Primary, Action::Look, Action::New]);
        let shows = mine.iter().filter(|a| **a == Action::Location);
        assert_eq!(shows.count(), 1);
        press(&mut r, VK_RETURN);
        assert_eq!(r.app.handover.asked[0], [r.dirs[0].0.clone()]);
        assert!(!r.app.visible)
    })
}
/// The 0.8.4 folder action works with every file manager. Only Sable
/// offers the inline preview and uses Space to open it.
#[test]
fn search_is_as_it_was_for_others() {
    on_stage(|| {
        use Action::*;
        let files: [(&str, &[u8]); 1] = [("qz one.txt", b"1")];
        let mut r = search(&["Theirs"], &files, "qz");
        choose(&mut r, "qz one.txt");
        assert_eq!(rows(&mut r), [Primary, Look, Location, Name, Path]);
        r.app.close(false, false).unwrap();
        r.app.handover.pretends = false;
        r.app.open(true).unwrap();
        find(&mut r, &files, "qz");
        choose(&mut r, "qz one.txt");
        assert_eq!(rows(&mut r), [Primary, Location, Name, Path]);
        assert!(press(&mut r, VK_SPACE));
        assert!(!r.app.bar.is_looked_into());
        assert_eq!(r.app.bar.query, "qz ");
        r.app.paint_search(1. / 60.).unwrap();
        assert!(r.app.looking.looks.is_none())
    })
}
