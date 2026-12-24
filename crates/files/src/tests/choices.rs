//! What is chosen for all windows, seen from one of them.
use super::*;
use platform_win::listing::ANY_FOLDER;

const FILES: [File; 6] = [
    ("Folder", 0, 1, 0x10),
    ("Music", 0, 1, 0x11),
    ("a.jpg", 9, 1, 0),
    ("b.txt", 9, 1, 0),
    (".cache", 9, 1, 2),
    ("desktop.ini", 9, 1, 6),
];
fn stage() -> Stage {
    let mut s = Stage::new();
    s.show(r"C:\work", &FILES);
    s
}
/// As Settings changes it, for this window and all others.
fn choose(s: &mut Stage, how: impl FnOnce(&mut Choices)) {
    let mut choices = s.f.choices();
    how(&mut choices);
    s.f.shared.borrow_mut().choose(choices);
    s.f.take_choices();
    s.f.lay()
}
fn view(s: &Stage) -> (Shape, Option<By>) {
    let pane = s.f.pane();
    (pane.shape, pane.sort().group)
}

#[test]
fn a_key_chooses_for_all_windows_and_says_so() {
    let mut s = stage();
    assert_eq!(s.names().len(), 4);
    s.key(Key::Letter('H'), CTRL);
    assert!(matches!(s.f.wants()[..], [Want::Choose]));
    // A file of Windows itself is not what somebody wants to see with it.
    assert_eq!(s.names().len(), 5);
    s.key(Key::Letter('='), CTRL);
    assert!(matches!(s.f.wants()[..], [Want::Choose]));
    let choices = s.f.choices();
    assert_eq!((choices.hidden, choices.row), (true, Row::High));
    assert_eq!(s.f.row, Row::High);
    choose(&mut s, |c| (c.system, c.row) = (true, Row::Low));
    assert_eq!((s.names().len(), s.f.row), (6, Row::Low));
    // Settings has written it down already.
    assert!(s.f.wants().is_empty())
}
#[test]
fn an_empty_folder_says_what_is_in_it_all_the_same() {
    let mut s = Stage::new();
    let more = |s: &Stage| s.f.state(0).unwrap().more;
    s.show(r"C:\one", &[(".cache", 9, 1, 2), ("desktop.ini", 9, 1, 6)]);
    assert_eq!(more(&s), words::empty(1, 1).more);
    s.show(r"C:\two", &[("desktop.ini", 9, 1, 6)]);
    assert_eq!(more(&s), words::empty(0, 1).more);
    // The key would show nothing, so nobody is sent there.
    assert!(!more(&s).contains("Ctrl+H"));
    choose(&mut s, |c| c.system = true);
    assert_eq!(more(&s), words::empty(1, 0).more)
}
#[test]
fn a_folder_that_was_changed_by_hand_keeps_its_view() {
    let mut s = stage();
    choose(&mut s, |c| {
        (c.shape, c.group) = (Shape::Icons(96), Some(By::Size))
    });
    assert_eq!(view(&s), (Shape::Icons(96), Some(By::Size)));
    s.show(r"C:\other", &FILES);
    assert_eq!(view(&s), (Shape::Icons(96), Some(By::Size)));
    s.f.act(Deed::Look(Shape::Details));
    s.f.lay();
    choose(&mut s, |c| (c.shape, c.group) = (Shape::Icons(48), None));
    assert_eq!(view(&s), (Shape::Details, Some(By::Size)));
    s.show(r"C:\third", &FILES);
    assert_eq!(view(&s), (Shape::Icons(48), None))
}
#[test]
fn nothing_is_read_for_a_picture_nobody_wants() {
    let mut s = stage();
    choose(&mut s, |c| c.shape = Shape::Icons(96));
    assert!(!s.f.pictureless(false).is_empty());
    choose(&mut s, |c| c.pictures = false);
    assert!(s.f.pictureless(false).is_empty());
    choose(&mut s, |c| (c.pictures, c.network) = (true, false));
    assert!(!s.f.pictureless(false).is_empty());
    // Neither pictures nor the icons that lie in files.
    let far = [("a.jpg", 9, 1, 0), ("setup.exe", 9, 1, 0)];
    s.show(r"\\server\share", &far);
    assert!(s.f.pictureless(false).is_empty() && s.f.missing().0.is_empty());
    choose(&mut s, |c| c.network = true);
    assert!(!s.f.pictureless(false).is_empty() && !s.f.missing().0.is_empty())
}
#[test]
fn folders_and_drives_look_as_in_windows_for_those_who_want_that() {
    let mut s = stage();
    let skin = Skin::of(
        render::Look::default(),
        false,
        &render::Preferences::default(),
        None,
    );
    let asked = |s: &mut Stage| {
        s.f.lay();
        let (w, h) = s.f.size;
        let r = s.f.renderer.clone();
        r.snapshot(w, h, 1., |c| s.f.draw(c, &skin)).unwrap();
        let own = s.f.missing().1.into_iter();
        let own = own.filter(|k| k.0.contains(['\\', ':']));
        own.map(|k| k.0.to_string()).collect::<Vec<_>>()
    };
    assert!(asked(&mut s).is_empty());
    choose(&mut s, |c| c.windows_icons = true);
    let all = asked(&mut s);
    // One folder stands for all, and the one that Windows marks for itself.
    for one in [
        ANY_FOLDER,
        r"C:\work\Music",
        r"C:\Users\one\Desktop",
        r"C:\",
        &Place::Bin.path().to_string_lossy(),
    ] {
        assert!(all.iter().any(|k| k == one), "{one}: {all:?}")
    }
    assert!(!all.iter().any(|k| k == r"C:\work\Folder"));
    // What has come is not asked for again. Where there is none, ours stands.
    let kinds = s.f.missing().1;
    for (key, px) in kinds {
        let kind = platform_win::listing::Kind {
            words: "".into(),
            icon: None,
        };
        s.f.shared.borrow_mut().kinds.add(px, vec![(key, kind)])
    }
    assert!(asked(&mut s).is_empty())
}
#[test]
fn a_name_without_its_ending_is_renamed_with_it() {
    let mut s = stage();
    s.f.can.rename = true;
    choose(&mut s, |c| c.endings = false);
    let mut cell = String::new();
    let f = s.f.pane().folder.as_ref().unwrap();
    s.f.cell(f, f.rows[3], By::Name, &mut cell);
    assert_eq!(cell, "b");
    s.text("b");
    s.f.rename();
    // Nobody changes a type without seeing it.
    assert_eq!(s.f.naming().unwrap().field.text, "b.txt")
}
