//! What is in a file, over the list and beside it, as the keys and the
//! pointer have it.
use super::*;
use crate::preview::{Ask, Body, Press, Script, Told, What};
use platform_win::insides::{Coding, Text};

const MANY: [File; 6] = [
    ("a.txt", 10, 1, 0),
    ("b.txt", 20, 2, 0),
    ("c.txt", 30, 3, 0),
    ("d e.txt", 40, 4, 0),
    ("far.jpg", 50, 5, 0x40_0000),
    ("sub", 0, 6, 0x10),
];
fn on_stage() -> Stage {
    let mut s = Stage::new();
    s.f.motion = false;
    s.show(r"C:\work", &MANY);
    s
}
/// What the window wants to know of files, and whom it waits for no longer.
fn asks(s: &mut Stage) -> (Vec<Ask>, Vec<u64>) {
    let (mut asks, mut stops) = (vec![], vec![]);
    for want in s.f.wants() {
        match want {
            Want::Peek(ask) => asks.push(ask),
            Want::Unpeek(ticket) => stops.push(ticket),
            _ => {}
        }
    }
    (asks, stops)
}
fn named(asks: &[Ask]) -> Vec<String> {
    let name = |a: &Ask| a.path.file_name().unwrap().to_string_lossy().into_owned();
    asks.iter().map(name).collect()
}
fn long_text() -> Told {
    let text = Text {
        text: "a line\n".repeat(500),
        coding: Coding::Utf8,
        cut: false,
    };
    Told::Body(Body::Text(Arc::new(Script::new(text, "txt"))))
}

#[test]
fn a_zip_can_be_browsed_from_the_keyboard_without_opening_a_file() {
    use platform_win::insides::{Archive, Member};
    let mut s = Stage::new();
    s.f.motion = false;
    s.show(r"C:\work", &[("sample.zip", 256, 1, 0)]);
    s.key(Key::Down, NONE);
    s.key(Key::Space, NONE);
    let (asks, _) = asks(&mut s);
    let zip = Archive {
        entries: vec![Member {
            path: "folder/a.txt".into(),
            folder: false,
            size: 4,
        }],
        total: 1,
    };
    assert!(s.f.peeked(asks[0].ticket, Told::Body(Body::Archive(zip))));
    s.f.lay();
    s.key(Key::Right, NONE);
    let inner = s.f.stop_at().unwrap();
    let Spot::LookAt(true, Press::Member(n)) = inner else {
        panic!()
    };
    assert!(s
        .f
        .view(true)
        .unwrap()
        .name_of(Press::Member(n))
        .contains("a.txt"));
    s.key(Key::Enter, NONE);
    assert_eq!(s.f.stop_at(), Some(inner));
    s.key(Key::Left, NONE);
    assert_ne!(s.f.stop_at(), Some(inner));
    s.key(Key::Enter, NONE);
    assert_eq!(s.f.stop_at(), Some(inner));
    s.key(Key::Space, NONE);
    assert!(s.f.layout.peek.is_none());
}

#[test]
fn space_opens_the_chosen_file_and_the_arrows_go_on_through_the_list() {
    let mut s = on_stage();
    s.key(Key::Down, NONE);
    s.key(Key::Space, NONE);
    assert!(s.f.layout.peek.is_some());
    let (first, _) = asks(&mut s);
    // Folders come first in this list, so it began with that one.
    assert_eq!(named(&first), ["sub"]);
    s.key(Key::Down, NONE);
    let (next, stops) = asks(&mut s);
    assert_eq!(
        (named(&next), stops),
        (vec!["a.txt".into()], vec![first[0].ticket])
    );
    assert_eq!(s.chosen(), ["a.txt"]);
    // Held down it does nothing more, and pressed again it closes.
    s.f.key(Key::Space, NONE, true);
    s.f.lay();
    assert!(s.f.layout.peek.is_some());
    s.key(Key::Space, NONE);
    assert!(s.f.layout.peek.is_none());
    assert_eq!(asks(&mut s), (vec![], vec![next[0].ticket]));
    // Escape takes it first, and the choice only after that.
    s.key(Key::Space, NONE);
    s.key(Key::Escape, NONE);
    assert!(s.f.layout.peek.is_none());
    assert_eq!(s.chosen(), ["a.txt"]);
    s.key(Key::Escape, NONE);
    assert!(s.chosen().is_empty())
}
#[test]
fn a_space_in_a_word_is_a_letter() {
    let mut s = on_stage();
    s.text("d");
    s.key(Key::Space, NONE);
    s.text(" e");
    assert!(s.f.layout.peek.is_none());
    assert_eq!(s.chosen(), ["d e.txt"]);
    // In the filter it is one always.
    s.key(Key::Letter('F'), CTRL);
    s.key(Key::Space, NONE);
    s.text(" ");
    assert!(s.f.layout.peek.is_none());
    assert_eq!(s.f.pane().filter.text, " ")
}
#[test]
fn a_long_text_is_paged_and_the_list_stays() {
    let mut s = on_stage();
    s.key(Key::End, NONE);
    s.key(Key::Home, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Space, NONE);
    let ticket = asks(&mut s).0[0].ticket;
    assert!(s.f.peeked(ticket, long_text()));
    s.f.lay();
    s.key(Key::PageDown, NONE);
    assert_eq!(s.chosen(), ["a.txt"]);
    let top = |s: &Stage| s.f.view(true).unwrap().reads().unwrap().len();
    assert!(top(&s) > 0);
    // The wheel turns what it is over.
    let at = s.f.layout.peek.unwrap();
    let list = s.f.pane().top();
    s.f.moved((at.x + 60., at.mid()), NONE);
    s.f.wheel(2., 3., NONE);
    s.f.lay();
    assert_eq!(s.f.pane().top(), list);
    s.key(Key::End, NONE);
    assert_eq!(s.chosen(), ["a.txt"]);
    s.key(Key::Down, NONE);
    assert_eq!(s.chosen(), ["b.txt"])
}
#[test]
fn it_goes_with_its_folder_and_with_a_press_elsewhere() {
    let mut s = on_stage();
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Space, NONE);
    let at = s.f.layout.peek.unwrap();
    // What lies under it is not pressed.
    s.f.down(Button::Left, (at.x + 80., at.mid()), 1, NONE);
    s.f.up(Button::Left, (at.x + 80., at.mid()), NONE);
    s.f.lay();
    assert!(s.f.layout.peek.is_some());
    assert_eq!(s.chosen(), ["a.txt"]);
    s.press(Spot::ClosePeek);
    assert!(s.f.layout.peek.is_none());
    s.key(Key::Space, NONE);
    let list = s.f.layout.panes[0].list;
    let beside = (list.x + 6., list.foot() - 4.);
    s.f.down(Button::Left, beside, 1, NONE);
    s.f.up(Button::Left, beside, NONE);
    s.f.lay();
    assert!(s.f.layout.peek.is_none());
    s.key(Key::Home, NONE);
    s.key(Key::Space, NONE);
    s.key(Key::Enter, NONE);
    assert_eq!(s.answer(&[("x", 1, 1, 0)]), Path::new(r"C:\work\sub"));
    assert!(s.f.layout.peek.is_none())
}
#[test]
fn the_pane_at_the_right_follows_the_choice() {
    let mut s = on_stage();
    let wide = s.f.layout.panes[0].sheet.w;
    s.key(Key::Letter('P'), ALT);
    let beside = s.f.layout.beside.unwrap();
    let l = &s.f.layout.panes[0];
    assert!(l.sheet.w < wide && l.sheet.right() < beside.x);
    assert_eq!(asks(&mut s).0, []);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    let (all, _) = asks(&mut s);
    assert_eq!(all.last().unwrap().path, Path::new(r"C:\work\a.txt"));
    assert_eq!(s.f.view(false).unwrap().facts().unwrap().name, "a.txt");
    // Both at once, each with its own room.
    s.key(Key::Space, NONE);
    let (all, _) = asks(&mut s);
    assert_eq!(named(&all), ["a.txt"]);
    assert!(all[0].room.0 > beside.w as u32);
    s.key(Key::Space, NONE);
    // It is pulled wider, and never takes all of the window.
    let edge = s.f.control(Spot::PreviewEdge).unwrap().at;
    let from = (edge.x + 4., edge.mid());
    s.f.down(Button::Left, from, 1, NONE);
    assert!(s.f.sizes());
    s.f.moved((from.0 - 100., from.1), NONE);
    s.f.up(Button::Left, (from.0 - 100., from.1), NONE);
    s.f.lay();
    assert!((s.f.layout.beside.unwrap().w - beside.w - 100.).abs() < 6.);
    s.f.beside.width = 5000.;
    s.f.lay();
    assert!(s.f.layout.panes[0].sheet.w >= 280.);
    // In a window too narrow for both the files have all of it.
    s.f.size.0 = 580.;
    s.f.lay();
    assert!(s.f.layout.beside.is_none() && s.f.beside.on);
    s.f.size.0 = 1180.;
    s.press(Spot::Preview);
    assert!(s.f.layout.beside.is_none());
    let ticket = all[0].ticket;
    assert!(!s.f.peeked(ticket, long_text()))
}
#[test]
fn what_is_only_online_is_fetched_by_its_button_alone() {
    let mut s = on_stage();
    s.text("far");
    s.f.now += 5.;
    s.key(Key::Space, NONE);
    assert_eq!(asks(&mut s).0, []);
    s.press(Spot::LookAt(true, Press::Fetch));
    let (all, _) = asks(&mut s);
    assert_eq!((all.len(), all[0].what), (1, What::Fetch))
}
#[test]
fn the_sheet_comes_out_of_its_file_and_goes_back() {
    let mut s = on_stage();
    s.f.motion = true;
    s.key(Key::Down, NONE);
    let row = s.f.place(0, 0);
    s.key(Key::Space, NONE);
    let place = |s: &Stage| s.f.peek.as_ref().map(|p| p.sheet.now(s.f.now));
    let (first, ..) = place(&s).unwrap();
    assert_eq!((first.y, first.h), (row.y, row.h));
    let whole = s.f.layout.peek.unwrap();
    let mut last = first.h;
    for i in 1..=10 {
        s.f.now += 0.018;
        assert_eq!(s.f.step(0.018), i < 10);
        let (at, seen, words) = place(&s).unwrap();
        assert!(at.h >= last && seen == 1. && (i < 2 || words == 1.));
        last = at.h
    }
    assert_eq!(place(&s).unwrap().0, whole);
    // On its way back it holds nobody up.
    s.key(Key::Space, NONE);
    assert!(s.f.layout.peek.is_none() && s.f.peek.is_some());
    s.key(Key::Down, NONE);
    assert_eq!(s.chosen(), ["a.txt"]);
    s.f.now += 0.13;
    s.f.lay();
    assert!(s.f.peek.is_none())
}
