//! The window for somebody who has a keyboard and nothing else: every part is
//! reached, can be used, and is left again.
use super::*;
use crate::preview::{Body, Press, Script, Told, What};
use platform_win::insides::{Coding, Text};

const MANY: [File; 3] = [
    ("a.txt", 10, 1, 0),
    ("far.jpg", 50, 5, 0x40_0000),
    ("sub", 0, 6, 0x10),
];
fn on_stage() -> Stage {
    let mut s = Stage::new();
    s.f.motion = false;
    s.show(r"C:\work", &MANY);
    s
}
fn long_text() -> Told {
    let text = Text {
        text: "a line\n".repeat(500),
        coding: Coding::Utf8,
        cut: false,
    };
    Told::Body(Body::Text(Arc::new(Script::new(text, "txt"))))
}
fn asks(s: &mut Stage) -> Vec<crate::preview::Ask> {
    let wants = s.f.wants().into_iter();
    let ask = |w| match w {
        Want::Peek(ask) => Some(ask),
        _ => None,
    };
    wants.filter_map(ask).collect()
}
#[test]
fn every_part_is_reached_by_one_key_and_left_by_another() {
    let mut s = on_stage();
    s.f.act(Deed::Beside);
    s.f.lay();
    let round = |s: &mut Stage, key: Mods| {
        let mut all = vec![s.f.part];
        loop {
            s.key(Key::F(6), key);
            if s.f.part == Part::List {
                return all;
            }
            // Each of them says where the keyboard is.
            assert!(
                s.f.part == Part::Filter || s.f.stop_at().is_some() || s.f.part == Part::Look,
                "{:?}",
                s.f.part
            );
            all.push(s.f.part)
        }
    };
    let there = round(&mut s, NONE);
    assert_eq!(
        there,
        [
            Part::List,
            Part::Look,
            Part::Side,
            Part::Tabs,
            Part::Bar,
            Part::Filter,
            Part::Header
        ]
    );
    let mut back = round(&mut s, SHIFT);
    back[1..].reverse();
    assert_eq!(back, there);
    // Escape leads home from everywhere.
    for n in 1..there.len() {
        (0..n).for_each(|_| s.key(Key::F(6), NONE));
        s.key(Key::Escape, NONE);
        assert_eq!(s.f.part, Part::List)
    }
    // A pane that goes takes the keyboard to the list.
    s.key(Key::F(6), NONE);
    s.key(Key::Letter('P'), ALT);
    assert_eq!(s.f.part, Part::List)
}
#[test]
fn shift_and_tab_go_back_out_of_the_filter() {
    let mut s = on_stage();
    s.key(Key::Letter('F'), CTRL);
    s.key(Key::Tab, SHIFT);
    assert_eq!(s.f.part, Part::Bar);
    s.key(Key::Letter('F'), CTRL);
    s.key(Key::Tab, NONE);
    assert_eq!(s.f.part, Part::List)
}
#[test]
fn the_button_in_a_preview_is_pressed_by_a_key() {
    let mut s = on_stage();
    s.text("far");
    s.f.now += 5.;
    s.key(Key::Space, NONE);
    s.key(Key::Tab, NONE);
    let button = Spot::LookAt(true, Press::Fetch);
    assert_eq!((s.f.part, s.f.stop_at()), (Part::Look, Some(button)));
    asks(&mut s);
    s.key(Key::Enter, NONE);
    let all = asks(&mut s);
    assert_eq!((all.len(), all[0].what), (1, What::Fetch));
    // Then there is only the button that closes it, and Escape does that.
    assert_eq!(s.f.stop_at(), Some(Spot::ClosePeek));
    s.key(Key::Escape, NONE);
    assert!(s.f.peek.is_none() && s.f.part == Part::List);
    // In the pane beside the files it is the same button.
    s.f.act(Deed::Beside);
    s.f.lay();
    asks(&mut s);
    s.key(Key::F(6), NONE);
    assert_eq!(s.f.stop_at(), Some(Spot::LookAt(false, Press::Fetch)));
    s.key(Key::Space, NONE);
    assert_eq!(asks(&mut s)[0].what, What::Fetch)
}
#[test]
fn a_long_text_beside_the_files_is_read_to_its_end_by_keys() {
    let mut s = on_stage();
    s.f.act(Deed::Beside);
    s.text("a.t");
    s.f.now += 5.;
    let ticket = asks(&mut s).last().unwrap().ticket;
    assert!(s.f.peeked(ticket, long_text()));
    s.f.lay();
    s.key(Key::F(6), NONE);
    assert_eq!((s.f.part, s.f.stop_at()), (Part::Look, None));
    let first = |s: &Stage| s.f.view(false).unwrap().reads().unwrap().len();
    let whole = first(&s);
    let top = |s: &Stage| s.f.view(false).unwrap().thumb().unwrap().y;
    let from = top(&s);
    s.key(Key::Down, NONE);
    let line = top(&s);
    s.key(Key::PageDown, NONE);
    let page = top(&s);
    assert!(line > from && page > line + 1.);
    s.key(Key::End, NONE);
    assert!(top(&s) > page && first(&s) <= whole);
    s.key(Key::Home, NONE);
    assert_eq!(top(&s), from);
    // It is made wider as a column is.
    let wide = |s: &Stage| s.f.layout.beside.unwrap().w;
    let was = wide(&s);
    s.f.wants();
    s.key(Key::Right, SHIFT);
    assert!(wide(&s) > was);
    assert!(s.f.wants().iter().any(|w| matches!(w, Want::Keep)));
    s.key(Key::Left, SHIFT);
    assert_eq!(wide(&s), was);
    // The file stays chosen, and nothing of this moved the list.
    assert_eq!(s.chosen(), ["a.txt"])
}
/// Windows is told that nothing shall move: then nothing is ever on its way,
/// whatever is pressed, turned or opened.
#[test]
fn without_motion_nothing_is_on_its_way() {
    for motion in [true, false] {
        let mut s = on_stage();
        s.f.motion = motion;
        let mut moved = 0;
        let mut step = |s: &mut Stage| {
            s.f.lay();
            moved += usize::from(s.f.step(0.016));
            // Whatever began has ended before the next thing is done.
            s.f.now += 3.;
            s.f.step(3.);
        };
        s.click(s.row(2, false), NONE);
        s.click(s.row(1, false), NONE);
        step(&mut s);
        s.key(Key::Space, NONE);
        step(&mut s);
        s.f.now += 1.;
        let ticket = asks(&mut s).last().unwrap().ticket;
        assert!(s.f.peeked(ticket, long_text()));
        step(&mut s);
        let track = Spot::LookAt(true, Press::Track(true));
        let at = s.middle(track);
        s.f.down(Button::Left, at, 1, NONE);
        step(&mut s);
        s.f.up(Button::Left, at, NONE);
        s.f.wheel(-1., 3., NONE);
        step(&mut s);
        s.key(Key::PageDown, NONE);
        step(&mut s);
        s.key(Key::Escape, NONE);
        step(&mut s);
        // All of these move for everybody else.
        assert_eq!(moved, if motion { 7 } else { 0 })
    }
}
/// Files in the bin are chosen by where they were. Two may have one name, and
/// of two from one place the last that was thrown away is meant.
#[test]
fn files_in_the_bin_are_chosen_by_where_they_were() {
    let mut s = on_stage();
    let names = [r"C:\Work\b.txt", r"c:\work\A.TXT", r"C:\Work\gone.txt"];
    let names = names.map(OsString::from).into();
    s.f.show(&Place::Bin.path(), names);
    let times = [("a", 10), ("b", 20), ("b", 90), ("b", 50), ("c", 60)];
    let files = times.map(|(name, time)| (format!(r"C:\Work\{name}.txt"), time));
    let other = (r"C:\Other\a.txt", 1, 95, 0);
    let files: Vec<_> = files.iter().map(|f| (&*f.0, 1, f.1, 0)).collect();
    s.answer_bin(&[&files[..], &[other]].concat());
    let f = s.f.pane().folder.as_ref().unwrap();
    let chosen: Vec<_> = f.chosen.each().collect();
    assert_eq!(chosen, [0, 2]);
}
/// Many pinned folders, a low window or large letters: what does not fit is
/// scrolled to and not lost.
#[test]
fn places_without_room_are_scrolled_to() {
    let mut s = on_stage();
    let pin = |i| Pin {
        home: None,
        path: format!(r"C:\pinned\{i}").into(),
    };
    s.f.shared.borrow_mut().pins = (0..20).map(pin).collect();
    s.f.size.1 = 460.;
    s.f.lay();
    let side = s.f.layout.side;
    let seen = |s: &Stage, spot: Spot| {
        let (at, side) = (s.f.control(spot).unwrap().at, s.f.layout.side);
        let within = at.y >= side.y && at.foot() <= side.foot();
        assert!(at.h == 0. || within, "{spot:?}: {at:?} in {side:?}");
        at.h > 0.
    };
    assert!(seen(&s, Spot::Pin(0)) && !seen(&s, Spot::Drive(0)));
    s.key(Key::F(6), NONE);
    assert_eq!(s.f.part, Part::Side);
    let stops = s.f.stops().len();
    // Twenty folders, three places, a drive and the button at the foot.
    assert_eq!(stops, 25);
    for i in 0..stops - 1 {
        let on = s.f.stop_at().unwrap();
        assert!(seen(&s, on), "{i}: {on:?}");
        s.key(Key::Down, NONE)
    }
    assert!(seen(&s, Spot::Drive(0)) && !seen(&s, Spot::Pin(0)));
    s.key(Key::Home, NONE);
    assert!(seen(&s, Spot::Pin(0)));
    // The wheel goes there too, and the files stay where they are.
    s.f.moved((side.x + 30., side.mid()), NONE);
    s.f.wheel(9., 3., NONE);
    s.f.lay();
    assert!(seen(&s, Spot::Drive(0)));
    s.f.wheel(-9., 3., NONE);
    s.f.lay();
    assert!(seen(&s, Spot::Pin(0)));
    // With room for all of them there is nothing to scroll.
    s.f.wheel(9., 3., NONE);
    s.f.size.1 = 1200.;
    s.f.lay();
    assert!(seen(&s, Spot::Pin(0)) && seen(&s, Spot::Drive(0)))
}
