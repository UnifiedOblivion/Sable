//! The menu without a window and without another program: it is asked for,
//! pressed and typed into, and what other programs would say is told to it.
use super::*;
use crate::{tests::*, Button, Part, Spot, Want};

const ALL: Can = Can {
    copy: true,
    change: true,
    rename: true,
    bin: true,
    paste: true,
    guest: true,
};
const ALT: Mods = Mods { alt: true, ..NONE };
const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ..CTRL
};
const FEW: [(&str, u64, i64, u32); 6] = [
    ("Folder", 0, 5, 0x10),
    ("Other", 0, 5, 0x10),
    ("a.txt", 10, 4, 0),
    ("b.txt", 30, 3, 0),
    ("c.png", 20, 2, 0),
    ("setup.exe", 20, 2, 0),
];
fn stage(can: Can) -> Stage {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    s.f.can = can;
    s.f.wants();
    s
}
fn wish(s: &mut Stage) -> Wish {
    match s.f.wants().pop() {
        Some(Want::Menu(wish)) => wish,
        _ => panic!("no menu was asked for"),
    }
}
fn right(s: &mut Stage, at: (f32, f32), m: Mods) -> Wish {
    s.f.down(Button::Right, at, 1, m);
    s.f.up(Button::Right, at, m);
    s.f.lay();
    wish(s)
}
/// The menu of a right click on a row.
fn on_row(s: &mut Stage, row: usize) -> Menu {
    let at = s.row(row, false);
    let wish = right(s, at, NONE);
    Menu::new(&s.f, wish, None)
}
fn names(m: &Menu) -> Vec<&str> {
    m.rows.iter().map(|r| &*r.name).collect()
}
fn at(m: &Menu, name: &str) -> usize {
    let is = |r: &Row| r.name == name;
    let found = m.rows.iter().position(is);
    found.unwrap_or_else(|| panic!("{name} is not among {:?}", names(m)))
}
fn press(m: &mut Menu, name: &str) -> Said {
    let r = m.row_at(at(m, name));
    let at = (r.x + 60., r.mid());
    m.down(at);
    m.up(at)
}
fn their(id: u32, name: &str) -> Their {
    Their {
        id,
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn nothing_stands_there_that_nobody_would_do() {
    // No process changes files, and none runs the code of others.
    let mut s = stage(Can::default());
    let m = on_row(&mut s, 0);
    assert_eq!(
        names(&m),
        [
            "Open",
            "Open in new tab",
            "Open in new window",
            "Copy as path",
            "Open in terminal"
        ]
    );
    assert_eq!(names(&on_row(&mut s, 2)), ["Open", "Copy as path"]);
    assert_eq!(m.asked, Asked::No);
    // With everybody there.
    let mut s = stage(ALL);
    assert_eq!(
        names(&on_row(&mut s, 2)),
        [
            "Open",
            "Open with",
            "Cut",
            "Copy",
            "Copy as path",
            "Rename",
            "Delete",
            "Delete permanently",
            "Share",
            "Properties",
            "More options",
            "",
            "",
            ""
        ]
    );
    let program = on_row(&mut s, 5);
    assert!(names(&program).contains(&"Run as administrator"));
    assert!(!names(&program).contains(&"Open with"));
    // A folder takes what is on the clipboard. The key would put it elsewhere.
    let folder = on_row(&mut s, 0);
    assert_eq!(folder.rows[at(&folder, "Paste")].keys, "");
    assert!(!names(&folder).contains(&"Share"));
    // Folders alone, and folders with files.
    s.click(s.row(0, false), NONE);
    s.click(s.row(1, false), CTRL);
    assert_eq!(on_row(&mut s, 0).rows[0].name, "Open in new tabs");
    s.click(s.row(2, false), CTRL);
    let mixed = on_row(&mut s, 0);
    assert_eq!(mixed.rows[0].name, "Open");
    assert!(!names(&mixed).contains(&"Share") && !names(&mixed).contains(&"Open with"));
    let On::Files(p) = &mixed.wish.on else {
        panic!()
    };
    assert_eq!((p.count(), p.folders, p.ending()), (3, 2, None))
}
#[test]
fn it_opens_on_files_on_space_on_places_and_on_tabs() {
    let mut s = stage(ALL);
    // A row that was not chosen is, and one among several leaves them.
    s.click(s.row(2, false), NONE);
    s.click(s.row(3, false), CTRL);
    on_row(&mut s, 3);
    assert_eq!(s.chosen(), ["a.txt", "b.txt"]);
    on_row(&mut s, 4);
    assert_eq!(s.chosen(), ["c.png"]);
    // Below the last row there is only the folder.
    let list = s.f.layout.panes[0].list;
    let w = right(&mut s, (list.x + 200., list.foot() - 20.), NONE);
    assert!(matches!(&w.on, On::Folder(p) if p == Path::new(r"C:\work")));
    assert!(s.chosen().is_empty());
    let middle = |s: &Stage, spot| {
        let at = s.f.control(spot).unwrap().at;
        (at.x + 20., at.mid())
    };
    let at = middle(&s, Spot::Pin(1));
    let w = right(&mut s, at, NONE);
    assert!(matches!(&w.on, On::Place(p) if p == Path::new(r"C:\Users\one\Downloads")));
    let at = middle(&s, Spot::Drive(0));
    assert!(matches!(right(&mut s, at, NONE).on, On::Place(_)));
    s.f.open_tab(Path::new(r"C:\other"), true);
    s.answer(&FEW);
    let at = middle(&s, Spot::Tab(1));
    let w = right(&mut s, at, NONE);
    assert!(matches!(&w.on, On::Tab(1, p) if p == Path::new(r"C:\other")));
    assert_eq!(s.f.tab, 0);
    // Shift asks for Windows' own, where somebody can show it.
    let at = s.row(2, false);
    assert!(right(&mut s, at, SHIFT).whole);
    s.f.can.guest = false;
    assert!(!right(&mut s, at, SHIFT).whole);
    // On the path or a button there is none.
    let at = middle(&s, Spot::Up);
    s.f.down(Button::Right, at, 1, NONE);
    s.f.up(Button::Right, at, NONE);
    assert!(s.f.wants().is_empty())
}
#[test]
fn the_keyboard_opens_it_where_it_is() {
    let mut s = stage(ALL);
    // Nothing is chosen: it is about the folder.
    s.key(Key::Menu, NONE);
    assert!(matches!(wish(&mut s).on, On::Folder(_)));
    s.click(s.row(3, false), NONE);
    s.key(Key::F(10), SHIFT);
    let w = wish(&mut s);
    assert!(w.keys && matches!(&w.on, On::Files(p) if p.names().unwrap() == ["b.txt"]));
    // Under the row, not over it.
    assert_eq!((w.at.y, w.at.h), (s.f.place(0, 3).y, 28.));
    let m = Menu::new(&s.f, w, None);
    assert_eq!(m.at, Some(0));
    // F6 leads to the places and then to the tabs.
    s.key(Key::F(6), NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Menu, NONE);
    let w = wish(&mut s);
    assert!(matches!(&w.on, On::Place(p) if p == Path::new(r"C:\Users\one\Downloads")));
    assert_eq!(w.at, s.f.control(Spot::Pin(1)).unwrap().at);
    s.key(Key::F(6), NONE);
    s.key(Key::Menu, NONE);
    assert!(matches!(wish(&mut s).on, On::Tab(0, _)))
}
/// Every key that stands beside a row does in the window what the row does.
#[test]
fn the_keys_beside_the_rows_work_without_the_menu() {
    let read = |text: &str| {
        let mut m = NONE;
        let mut key = None;
        for part in text.split('+') {
            match part {
                "Ctrl" => m.ctrl = true,
                "Shift" => m.shift = true,
                "Alt" => m.alt = true,
                "Enter" => key = Some(Key::Enter),
                "Del" => key = Some(Key::Delete),
                f if f.len() > 1 => key = f[1..].parse().ok().map(Key::F),
                one => key = one.chars().next().map(Key::Letter),
            }
        }
        (key.unwrap(), m)
    };
    let told = |s: &mut Stage| -> Vec<String> {
        let say = |w: Want| match w {
            Want::Change(c) => format!("{c:?}"),
            Want::Errand(e) => format!("{e:?}"),
            Want::Copy(t) => t,
            Want::Open(p) => format!("open {p:?}"),
            Want::Read { path, .. } => format!("read {path:?}"),
            Want::Menu(w) => format!("menu {:?}", w.asks),
            _ => "other".into(),
        };
        s.f.wants().into_iter().map(say).collect()
    };
    let mut seen = 0;
    for row in [Some(0), Some(2), Some(5), None] {
        let new = || {
            let mut s = stage(ALL);
            if let Some(row) = row {
                s.click(s.row(row, false), NONE)
            }
            s.key(Key::Menu, NONE);
            let wish = wish(&mut s);
            let m = Menu::new(&s.f, wish, None);
            (s, m)
        };
        let count = new().1.rows.len();
        for i in 0..count {
            let (mut s, m) = new();
            let r = &m.rows[i];
            if r.keys.is_empty() {
                continue;
            }
            let (key, mods) = read(r.keys);
            assert!(s.f.carry_out(&m.wish.on, &r.what), "{}", r.name);
            let by_row = (told(&mut s), s.f.tabs.len());
            let (mut s, _) = new();
            s.f.key(key, mods, false);
            let by_key = (told(&mut s), s.f.tabs.len());
            if r.what == Do::Act(Act::Delete) {
                // The key asks first.
                assert_eq!(by_key.0, ["menu Some(Delete)"]);
            } else {
                assert_eq!(by_row, by_key, "{} {}", r.name, r.keys);
            }
            // In the menu it does the same, but for Enter.
            if r.keys != "Enter" {
                let (_, mut m) = new();
                let said = m.key(key, mods, false);
                if r.twice {
                    assert_eq!(said, Said::Stay);
                    assert!(m.is_armed(i))
                } else {
                    assert_eq!(said, Said::Do(r.what.clone()), "{}", r.keys)
                }
            }
            seen += 1
        }
    }
    assert!(seen > 25);
    // Where nobody is there to do it, they do nothing at all.
    let mut s = stage(Can::default());
    s.click(s.row(2, false), NONE);
    for keys in [
        "Ctrl+X",
        "Ctrl+C",
        "Ctrl+V",
        "Del",
        "Shift+Del",
        "F2",
        "Alt+Enter",
    ] {
        let (key, m) = read(keys);
        s.f.key(key, m, false);
        assert!(s.f.wants().is_empty(), "{keys}")
    }
    // A text that is written in keeps its own.
    let mut s = stage(ALL);
    s.click(s.row(2, false), NONE);
    s.key(Key::Letter('F'), CTRL);
    s.text("a");
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::Letter('X'), CTRL);
    assert!(s.f.wants().iter().all(|w| matches!(w, Want::Copy(_))))
}
#[test]
fn what_destroys_is_pressed_twice() {
    let mut s = stage(ALL);
    let mut m = on_row(&mut s, 2);
    m.now = 10.;
    let gone = Said::Do(Do::Act(Act::Delete));
    assert_eq!(press(&mut m, "Delete"), Said::Do(Do::Act(Act::Recycle)));
    assert_eq!(press(&mut m, "Delete permanently"), Said::Stay);
    let row = at(&m, "Delete permanently");
    assert_eq!(m.row_words(row).unwrap().0, words::ARMED);
    // The second half of a double click answers nothing.
    m.now += 0.2;
    assert_eq!(press(&mut m, "Delete permanently"), Said::Stay);
    // Going elsewhere takes the question back.
    let away = m.row_at(0);
    m.moved(Some((away.x + 5., away.mid())));
    m.now += 1.;
    assert_eq!(press(&mut m, "Delete permanently"), Said::Stay);
    m.now += 1.;
    assert_eq!(press(&mut m, "Delete permanently"), gone);
    // Its keys open the menu with the question asked, and answer it.
    s.key(Key::Delete, SHIFT);
    let w = wish(&mut s);
    let mut m = Menu::new(&s.f, w, None);
    assert!(m.is_armed(at(&m, "Delete permanently")));
    m.now += 0.1;
    assert_eq!(m.key(Key::Delete, SHIFT, true), Said::Stay);
    m.now += 1.;
    assert_eq!(m.key(Key::Delete, SHIFT, false), gone);
    assert!(s.f.carry_out(&m.wish.on, &Do::Act(Act::Delete)));
    let wants = s.f.wants();
    let path = PathBuf::from(r"C:\work\a.txt");
    assert!(matches!(&wants[..], [Want::Change(Change::Delete(p))] if p[..] == [path]))
}
#[test]
fn it_is_gone_through_with_the_keyboard() {
    let mut s = stage(ALL);
    s.key(Key::Menu, NONE);
    let w = wish(&mut s);
    let mut m = Menu::new(&s.f, w, None);
    let name = |m: &Menu| m.rows[m.at.unwrap()].name.to_string();
    assert_eq!(name(&m), "Sort by");
    // Up from the first goes to the last that can be chosen: nothing is in
    // the rows kept for others yet.
    m.key(Key::Up, NONE, false);
    assert_eq!(name(&m), "More options");
    m.key(Key::Home, NONE, false);
    m.key(Key::Right, NONE, false);
    assert_eq!(names(&m), ["Back", "Name", "Modified", "Type", "Size"]);
    assert_eq!(name(&m), "Name");
    assert_eq!(m.rows[1].trail, Trail::Radio(true));
    m.key(Key::Left, NONE, false);
    assert_eq!(name(&m), "Sort by");
    m.key(Key::Enter, NONE, false);
    m.key(Key::Down, NONE, false);
    let said = m.key(Key::Enter, NONE, false);
    assert_eq!(said, Said::Do(Do::Deed(Deed::Sort(By::Modified))));
    // Escape goes back a page first, and then closes it.
    assert_eq!(m.key(Key::Escape, NONE, false), Said::Stay);
    assert_eq!(m.key(Key::Escape, NONE, false), Said::Go);
    for key in [Key::Menu, Key::F(10)] {
        assert_eq!(m.key(key, NONE, false), Said::Go)
    }
}
#[test]
fn typing_finds_a_row_on_any_page() {
    let mut s = stage(ALL);
    let mut m = on_row(&mut s, 2);
    let zip = Their {
        more: vec![their(2, "Add to archive"), their(3, "Test archive")],
        ..their(1, "Zipper")
    };
    m.answer(vec![zip, their(4, "Scan with Guard")], vec![]);
    m.answer_with(vec![
        With {
            id: 7,
            name: "Notepad".into(),
            icon: None,
            usual: true,
        },
        With {
            id: 8,
            name: "Painter".into(),
            icon: None,
            usual: false,
        },
    ]);
    let kind = |m: &mut Menu, text: &str| {
        text.chars()
            .for_each(|c| assert_eq!(m.letter(c), Said::Stay))
    };
    kind(&mut m, "arch");
    assert_eq!(names(&m), ["Add to archive", "Test archive"]);
    assert_eq!(m.rows[0].aside, "in Zipper");
    assert_eq!(m.at, Some(0));
    m.key(Key::Down, NONE, false);
    assert_eq!(m.key(Key::Enter, NONE, false), Said::Do(Do::Theirs(3)));
    // Escape takes the text away first.
    assert_eq!(m.key(Key::Escape, NONE, false), Said::Stay);
    assert_eq!(m.rows[0].name, "Open");
    kind(&mut m, "pa");
    // What begins with it is best, then a word in it, then any part.
    assert_eq!(names(&m), ["Painter", "Copy as path", "Notepad"]);
    m.key(Key::Backspace, NONE, false);
    m.key(Key::Backspace, NONE, false);
    assert_eq!(m.rows[0].name, "Open");
    kind(&mut m, "qqq");
    assert_eq!(names(&m), [words::NO_MATCH]);
    assert_eq!(m.key(Key::Enter, NONE, false), Said::Stay);
    m.key(Key::Escape, NONE, false);
    // A space alone presses, and in a text it is a letter.
    m.key(Key::Home, NONE, false);
    assert_eq!(m.letter(' '), Said::Do(Do::Open));
    kind(&mut m, "delete f");
    assert_eq!(names(&m), ["Delete permanently"]);
    assert_eq!(m.key(Key::Enter, NONE, false), Said::Stay);
    assert!(m.is_armed(0))
}
#[test]
fn other_programs_fill_the_room_that_was_kept() {
    let mut s = stage(ALL);
    let places = |m: &Menu| -> Vec<(String, f32)> {
        let named = m
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.name.is_empty());
        named.map(|(i, r)| (r.name.to_string(), m.top(i))).collect()
    };
    // The first time nothing is known: some rows are kept.
    let mut m = on_row(&mut s, 2);
    let (before, high) = (places(&m), m.height());
    m.answer(
        vec![their(1, "Zipper"), their(2, "Guard"), their(3, "Git")],
        vec![],
    );
    assert_eq!(places(&m)[..before.len()], before);
    assert_eq!(m.height(), high);
    // The next time they stand there at once, in quiet ink.
    let last = m.theirs().to_vec();
    let at_row = s.row(2, false);
    let w = right(&mut s, at_row, NONE);
    let mut m = Menu::new(&s.f, w, Some(last));
    let before = places(&m);
    assert_eq!(m.rows[at(&m, "Guard")].stand, Stand::Soon);
    // One went, one came, and their order is another one.
    m.answer(
        vec![their(9, "Paint"), their(8, "Git"), their(7, "Zipper")],
        vec![],
    );
    let after = places(&m);
    for (name, top) in &before {
        if name != "Guard" {
            assert!(after.contains(&(name.clone(), *top)), "{name} moved")
        }
    }
    let of = |name: &str| after.iter().find(|a| a.0 == name).unwrap().1;
    let guard = before.iter().find(|b| b.0 == "Guard").unwrap().1;
    assert_eq!(of("Paint"), guard);
    assert_eq!(m.rows[at(&m, "Git")].what, Do::Theirs(8));
    // Nothing came in its place: it stays there and cannot be pressed.
    let last = m.theirs().to_vec();
    let w = right(&mut s, at_row, NONE);
    let mut m = Menu::new(&s.f, w, Some(last));
    m.answer(vec![their(5, "Git")], vec![]);
    let gone = at(&m, "Zipper");
    assert_eq!(m.rows[gone].stand, Stand::Off);
    assert_eq!(press(&mut m, "Zipper"), Said::Stay);
    // Nobody adds anything: their group is gone, line and all.
    let mut m = on_row(&mut s, 2);
    m.answer(vec![], vec![]);
    assert_eq!(names(&m).last(), Some(&"More options"))
}
#[test]
fn a_row_pressed_too_early_waits_for_its_program() {
    let mut s = stage(ALL);
    let last = vec![their(1, "Zipper"), their(2, "Guard")];
    let at_row = s.row(2, false);
    let mut open = |last: &[Their]| {
        let w = right(&mut s, at_row, NONE);
        let last = (!last.is_empty()).then(|| last.to_vec());
        Menu::new(&s.f, w, last)
    };
    // Others answer first. It still waits, and theirs can be used already.
    let mut m = open(&last);
    m.now += 1.;
    press(&mut m, "Guard");
    let (row, high) = (at(&m, "Guard"), m.height());
    assert_eq!(
        m.answer_so_far(vec![their(11, "Zipper")], vec![]),
        Said::Stay
    );
    assert!(m.is_waiting());
    assert_eq!(m.rows[at(&m, "Zipper")].stand, Stand::Ready);
    assert_eq!((at(&m, "Guard"), m.height()), (row, high));
    let said = m.answer_so_far(vec![their(11, "Zipper"), their(12, "Guard")], vec![]);
    assert_eq!(said, Said::Do(Do::Theirs(12)));
    let mut m = open(&last);
    m.now += 1.;
    assert_eq!(press(&mut m, "Guard"), Said::Stay);
    assert!(m.is_waiting());
    let said = m.answer(vec![their(11, "Zipper"), their(12, "Guard")], vec![]);
    assert_eq!(said, Said::Do(Do::Theirs(12)));
    // It is not there any more, so nothing is done.
    let mut m = open(&last);
    press(&mut m, "Guard");
    assert_eq!(m.answer(vec![their(11, "Zipper")], vec![]), Said::Stay);
    assert!(!m.is_waiting());
    // A row that comes up under a hand on its way is not pressed by it.
    let mut m = open(&[]);
    m.now += 1.;
    let first = m.row_at(m.rows.len() - 3);
    let place = (first.x + 40., first.mid());
    m.moved(Some(place));
    m.answer(vec![their(1, "Zipper")], vec![]);
    m.moved(Some(place));
    m.now += 0.05;
    m.down(place);
    assert_eq!(m.up(place), Said::Stay);
    m.now += 0.5;
    m.down(place);
    assert_eq!(m.up(place), Said::Do(Do::Theirs(1)))
}
#[test]
fn who_did_not_answer_is_named_and_can_be_asked_again() {
    let mut s = stage(ALL);
    let mut m = on_row(&mut s, 2);
    m.answer(vec![their(1, "Zipper")], vec!["Odd Tools".into()]);
    m.now += 1.;
    let row = words::left_out("Odd Tools");
    assert_eq!(press(&mut m, &row), Said::Do(Do::Again(0)));
    // The rest stays where it is while that one is asked.
    let (place, high) = (at(&m, "Zipper"), m.height());
    m.ask_again();
    assert_eq!((at(&m, "Zipper"), m.height()), (place, high));
    assert_eq!(m.rows[place].stand, Stand::Soon);
    assert_eq!(m.rows[place + 1].stand, Stand::Kept);
    m.answer(vec![their(4, "Zipper"), their(5, "Odd")], vec![]);
    assert_eq!((at(&m, "Odd"), m.height()), (place + 1, high));
    // Where nobody added anything the last time, no room is kept.
    let at_row = s.row(2, false);
    let w = right(&mut s, at_row, NONE);
    let mut m = Menu::new(&s.f, w, Some(vec![]));
    assert_eq!(names(&m).last(), Some(&"More options"));
    m.answer_so_far(vec![their(1, "New here")], vec![]);
    assert_eq!(names(&m).last(), Some(&"New here"))
}
#[test]
fn what_has_no_room_is_a_page_away() {
    let mut s = stage(ALL);
    let many: Vec<Their> = (1..=20).map(|i| their(i, &format!("Tool {i}"))).collect();
    let mut m = on_row(&mut s, 2);
    m.now += 1.;
    m.answer(many.clone(), vec![]);
    assert_eq!(names(&m).last(), Some(&"13 more"));
    press(&mut m, "13 more");
    assert_eq!(m.rows.len(), 14);
    assert_eq!(press(&mut m, "Tool 20"), Said::Stay);
    m.now += 1.;
    assert_eq!(press(&mut m, "Tool 20"), Said::Do(Do::Theirs(20)));
    // On a low display the card ends where the display does, and is scrolled.
    let mut m = on_row(&mut s, 2);
    m.set_room(200.);
    m.answer(many, vec![]);
    assert_eq!(m.height(), 200.);
    m.key(Key::End, NONE, false);
    let r = m.row_at(m.at.unwrap());
    assert!(r.y > 0. && r.foot() <= 200.);
    assert_eq!(m.hit((60., r.mid())), m.at);
    m.key(Key::Home, NONE, false);
    assert_eq!(m.row_at(0).y, 8.)
}
#[test]
fn it_stays_on_the_display_at_every_edge_and_corner() {
    let work = Rect::new(-1000., 0., 1000., 800.);
    let size = (304., 500.);
    for x in [-1000., -999., -700., -304., -303., -20., -1.] {
        for y in [0., 1., 290., 299., 301., 499., 501., 799.] {
            let at = Rect::new(x, y, 0., 0.);
            let ((l, t), room) = stand(at, size, work);
            let (r, f) = (l + size.0, t + size.1);
            assert!(l >= work.x && r <= work.right(), "{x} {y}");
            assert!(t >= work.y && f <= work.foot(), "{x} {y}");
            assert!(t + room <= work.foot() && room >= size.1);
            // The pointer is on no row, so nothing is pressed by accident.
            let inside = x > l + 7. && x < r - 7. && y > t + 4. && y < f - 4.;
            assert!(!inside, "{x} {y} is over the card at {l} {t}")
        }
    }
    // Down and to the right wherever there is room.
    let ((l, t), room) = stand(Rect::new(-900., 100., 0., 0.), size, work);
    assert_eq!((l, t, room), (-900., 100., 700.));
    // Beside a row the keyboard is on, never over it.
    for y in [0., 100., 400., 772.] {
        let row = Rect::new(-990., y, 0., 28.);
        let ((_, t), _) = stand(row, (304., 300.), work);
        assert!(t >= y + 28. || t + 300. <= y, "{y}")
    }
    // Higher than the display: as high as it, and scrolled.
    let ((_, t), room) = stand(Rect::new(-500., 300., 0., 0.), (304., 2000.), work);
    assert_eq!((t, room), (0., 800.))
}
#[test]
fn tabs_and_places_do_what_their_rows_say() {
    let mut s = stage(ALL);
    for name in ["one", "two", "three"] {
        s.f.open_tab(&Path::new(r"C:\").join(name), true);
        s.answer(&FEW);
    }
    let on = |s: &Stage, i: usize| {
        let tab = &s.f.tabs[i];
        On::Tab(i, tab.panes[tab.pane].path.clone())
    };
    let titles = |s: &Stage| -> Vec<String> { (0..s.f.tabs.len()).map(|i| s.f.title(i)).collect() };
    assert_eq!(titles(&s), ["work", "one", "two", "three"]);
    let wish = |on| Wish {
        on,
        at: Rect::default(),
        keys: false,
        whole: false,
        asks: None,
    };
    let m = Menu::new(&s.f, wish(on(&s, 1)), None);
    assert_eq!(
        names(&m),
        [
            "New tab",
            "Move to new window",
            "Copy as path",
            "Close tab",
            "Close other tabs",
            "Close tabs to the right"
        ]
    );
    // Its keys close the tab that is open, and that is another one.
    assert_eq!(m.rows[3].keys, "");
    let to = on(&s, 1);
    s.f.carry_out(&to, &Do::CloseRight);
    assert_eq!(titles(&s), ["work", "one"]);
    s.f.carry_out(&to, &Do::CloseTab);
    assert_eq!(titles(&s), ["work"]);
    let m = Menu::new(&s.f, wish(on(&s, 0)), None);
    assert_eq!(
        names(&m),
        ["New tab", "Reopen closed tab", "Copy as path", "Close tab"]
    );
    for _ in 0..3 {
        s.f.carry_out(&on(&s, 0), &Do::Deed(Deed::ReopenTab));
    }
    let at = titles(&s).iter().position(|t| t == "two").unwrap();
    s.f.carry_out(&on(&s, at), &Do::CloseOthers);
    assert_eq!(titles(&s), ["two"]);
    s.f.wants();
    s.show(r"C:\two", &FEW);
    let place = On::Place(r"C:\Users\one\Downloads".into());
    s.f.carry_out(&place, &Do::Terminal);
    s.f.carry_out(&place, &Do::CopyPath);
    s.f.carry_out(&place, &Do::Properties);
    let wants = s.f.wants();
    let path = place.folder();
    assert!(matches!(&wants[0], Want::Start("wt", p) if p == path));
    assert!(matches!(&wants[1], Want::Copy(t) if t == r#""C:\Users\one\Downloads""#));
    assert!(
        matches!(&wants[2], Want::Errand(Errand::Properties(p)) if p[..] == *std::slice::from_ref(path))
    );
    // What only the owner of the menu can do is given back.
    assert!(!s.f.carry_out(&place, &Do::Whole));
    s.key(Key::Enter, ALT);
    assert!(matches!(&s.f.wants()[..], [Want::Errand(_)]))
}
/// Every key that changes files or asks Windows about them.
const CHANGES: [(Key, Mods); 7] = [
    (Key::Letter('X'), CTRL),
    (Key::Letter('C'), CTRL),
    (Key::Letter('V'), CTRL),
    (Key::Delete, NONE),
    (Key::Delete, SHIFT),
    (Key::F(2), NONE),
    (Key::Enter, ALT),
];
#[test]
fn in_the_bin_things_are_only_put_back() {
    let mut s = stage(ALL);
    s.f.show(&Place::Bin.path(), vec![]);
    s.answer_bin(&[
        (r"C:\Work\a.txt", 10, 30, 0),
        (r"C:\Work\b.txt", 5, 40, 0),
        (r"C:\Else\c.exe", 5, 50, 0),
    ]);
    s.f.wants();
    // The newest is on top. Its path is the one it had.
    let m = on_row(&mut s, 0);
    assert_eq!(names(&m), ["Restore", "Copy as path"]);
    assert_eq!((m.asked, m.wish.whole), (Asked::No, false));
    s.f.carry_out(&m.wish.on, &Do::CopyPath);
    assert!(matches!(&s.f.wants()[..], [Want::Copy(t)] if t == "\"C:\\Else\\c.exe\""));
    s.f.carry_out(&m.wish.on, &m.rows[0].what);
    assert!(
        matches!(&s.f.wants()[..], [Want::Change(Change::Restore(b))]
        if b.len() == 1 && b[0].from == Path::new(r"C:\Else\c.exe"))
    );
    // No key reaches a file there, whether one is chosen or none.
    for chosen in [true, false] {
        if !chosen {
            s.key(Key::Escape, NONE);
            assert!(s.chosen().is_empty())
        }
        for (key, m) in CHANGES.into_iter().chain([(Key::Letter('N'), CTRL_SHIFT)]) {
            s.key(key, m);
            assert!(s.f.wants().is_empty(), "{key:?}")
        }
    }
    // The empty space is the bin itself, also with Shift.
    let list = s.f.layout.panes[0].list;
    let at = (list.x + 200., list.foot() - 20.);
    let w = right(&mut s, at, SHIFT);
    let mut m = Menu::new(&s.f, w, None);
    assert_eq!(names(&m), ["Sort by", "Refresh", "Empty Recycle Bin"]);
    assert!(m.rows[2].danger && m.asked == Asked::No);
    s.f.carry_out(&m.wish.on, &m.rows[2].what);
    assert!(matches!(&s.f.wants()[..], [Want::Change(Change::EmptyBin)]));
    // It is sorted by the columns it has.
    m.now += 1.;
    press(&mut m, "Sort by");
    assert_eq!(
        names(&m)[1..],
        ["Name", "Original location", "Deleted", "Type", "Size"]
    );
    assert_eq!(m.rows[3].trail, Trail::Radio(true));
    // While nobody can do it, it is not offered.
    s.f.can = Can { bin: false, ..ALL };
    assert_eq!(names(&on_row(&mut s, 0)), ["Copy as path"]);
    let w = right(&mut s, at, NONE);
    assert_eq!(names(&Menu::new(&s.f, w, None)), ["Sort by", "Refresh"])
}
#[test]
fn what_stands_on_a_page_has_the_menu_of_what_it_is() {
    let mut s = stage(ALL);
    furnish(&mut s);
    s.f.act(Deed::Go(Place::Home));
    s.f.lay();
    s.f.wants();
    let cell = |s: &Stage, name: &str| {
        let all = &s.f.layout.panes[0].cells;
        let k = all.iter().position(|c| c.name == name);
        Spot::Cell(0, k.unwrap_or_else(|| panic!("{name}")))
    };
    let open = |s: &mut Stage, spot| {
        let at = s.f.control(spot).unwrap().at;
        let w = right(s, (at.x + 20., at.mid()), NONE);
        Menu::new(&s.f, w, None)
    };
    // A pinned folder and a drive are places, as they are at the side.
    let work = cell(&s, "Work");
    let m = open(&mut s, work);
    assert!(matches!(&m.wish.on, On::Place(p) if p == Path::new(r"C:\Work")));
    assert!(names(&m).contains(&"Properties") && !names(&m).contains(&"Delete"));
    let k = s.f.layout.panes[0]
        .cells
        .iter()
        .position(|c| c.section == crate::Section::Drives && c.path == Path::new(r"E:\"));
    for spot in [Spot::Cell(0, k.unwrap()), Spot::Out(0, k.unwrap())] {
        let m = open(&mut s, spot);
        assert!(matches!(&m.wish.on, On::Place(p) if p == Path::new(r"E:\")))
    }
    // A file that was used last is a file, and its keys do the same.
    let plan = cell(&s, "plan.docx");
    let m = open(&mut s, plan);
    let On::Files(p) = &m.wish.on else { panic!() };
    let path = PathBuf::from(r"C:\Work\plan.docx");
    assert_eq!((p.paths(), p.ending()), (vec![path.clone()], Some("docx")));
    assert!(names(&m).contains(&"Open with") && names(&m).contains(&"Delete"));
    s.f.carry_out(&m.wish.on, &Do::Open);
    assert!(matches!(&s.f.wants()[..], [Want::Open(p)] if p[..] == [path.clone()]));
    s.key(Key::Delete, NONE);
    assert!(
        matches!(&s.f.wants()[..], [Want::Change(Change::Recycle(p))] if p[..] == [path.clone()])
    );
    s.key(Key::Menu, NONE);
    let w = wish(&mut s);
    assert_eq!(w.at, s.f.control(plan).unwrap().at);
    assert!(w.keys && matches!(w.on, On::Files(_)));
    // With a folder chosen the keys for files do nothing.
    let old = cell(&s, "Old");
    s.click(s.middle(old), NONE);
    for (key, m) in CHANGES.into_iter().take(6) {
        s.key(key, m);
        assert!(s.f.wants().is_empty(), "{key:?}")
    }
    s.key(Key::Enter, ALT);
    assert!(matches!(
        &s.f.wants()[..],
        [Want::Errand(Errand::Properties(p))] if p[..] == [PathBuf::from(r"C:\Work\Old")]
    ));
    // Between them there is nothing to have a menu for.
    s.key(Key::Escape, NONE);
    s.key(Key::Menu, NONE);
    assert!(s.f.wants().is_empty());
    // The places at the side, and a tab that shows one.
    let place = |place: Place| Place::ALL.iter().position(|p| *p == place).unwrap();
    let m = open(&mut s, Spot::Place(place(Place::Pc)));
    let three = ["Open", "Open in new tab", "Open in new window"];
    assert_eq!(names(&m), three);
    let m = open(&mut s, Spot::Place(place(Place::Bin)));
    assert_eq!(names(&m)[..3], three);
    assert_eq!(names(&m)[3..], ["Empty Recycle Bin"]);
    let m = open(&mut s, Spot::Tab(0));
    assert!(!names(&m).contains(&"Copy as path"))
}
/// The arrows and the headers have a list of their own, which the keys for a
/// menu open as the right button does.
#[test]
fn arrows_and_columns_keep_their_lists() {
    let mut s = stage(ALL);
    s.show(r"C:\other", &FEW);
    let listed = |s: &mut Stage, spot: Spot| {
        s.f.lay();
        let is = s.f.listed() == Some(spot) && s.f.wants().is_empty();
        s.key(Key::Escape, NONE);
        is && s.f.listed().is_none()
    };
    let column = Spot::Column(0, By::Size);
    for spot in [Spot::Back, column] {
        let at = s.middle(spot);
        s.f.down(Button::Right, at, 1, NONE);
        s.f.up(Button::Right, at, NONE);
        assert!(listed(&mut s, spot), "{spot:?}")
    }
    for (part, spot) in [(Part::Bar, Spot::Back), (Part::Header, column)] {
        for (key, m) in [(Key::Menu, NONE), (Key::F(10), SHIFT)] {
            s.f.part = part;
            s.f.place = s.f.stops().iter().position(|p| *p == spot).unwrap();
            s.key(key, m);
            assert!(listed(&mut s, spot), "{spot:?} {key:?}")
        }
    }
}
