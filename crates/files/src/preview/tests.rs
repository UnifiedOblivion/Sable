use super::*;
use platform_win::insides::{Coding, Text};

fn renderer() -> Renderer {
    render::headless(8, 8).unwrap().0
}
fn facts(path: &str, away: bool) -> Facts {
    Facts {
        path: path.into(),
        name: path.rsplit('\\').next().unwrap().into(),
        kind: "Text document".into(),
        is: Some(insides::Facts {
            folder: false,
            size: 2048,
            time: 133_000_000_000_000_000,
            away,
        }),
        closed: false,
    }
}
const AT: Rect = Rect::new(100., 50., 600., 500.);
fn text(lines: usize) -> Body {
    let text: String = (0..lines).map(|i| format!("line {i}\n")).collect();
    let text = Text {
        text,
        coding: Coding::Utf8,
        cut: false,
    };
    Body::Text(Arc::new(Script::new(text, "txt")))
}
fn image(width: u32, height: u32) -> Arc<Image> {
    Arc::new(Image {
        width,
        height,
        pixels: vec![255; (width * height * 4) as usize],
    })
}

#[test]
fn a_file_is_asked_about_once_and_one_that_is_passed_no_longer() {
    let r = renderer();
    let mut v = View::default();
    v.show(Some(facts("C:\\a\\one.txt", false)), 0.);
    v.lay(AT, 1., &r, 0.);
    let (asks, stops) = v.wants();
    assert_eq!((asks.len(), stops.len()), (1, 0));
    assert_eq!(asks[0].what, What::All);
    v.show(Some(facts("C:\\a\\one.txt", false)), 0.1);
    v.lay(AT, 1., &r, 0.1);
    assert_eq!(v.wants(), (vec![], vec![]));
    // The next one: the first is not waited for, and its answer is nobody's.
    v.show(Some(facts("C:\\a\\two.txt", false)), 0.2);
    v.lay(AT, 1., &r, 0.2);
    let (next, stops) = v.wants();
    assert_eq!(stops, [asks[0].ticket]);
    assert!(!v.told(asks[0].ticket, Told::Body(text(3)), 0.3));
    assert!(v.body().is_none() && v.waits());
    assert!(v.told(next[0].ticket, Told::Body(text(3)), 0.3));
    assert!(v.body().is_some());
    // The words for a type may come late, and nothing is read again for it.
    let mut same = facts("C:\\a\\two.txt", false);
    same.kind = "Notes".into();
    v.show(Some(same), 0.4);
    v.lay(AT, 1., &r, 0.4);
    assert_eq!(v.wants(), (vec![], vec![]));
    assert!(v
        .spoken()
        .starts_with("two.txt, Notes, 3 lines, UTF-8, 2.00 KB"));
    v.show(None, 0.5);
    assert_eq!(v.wants(), (vec![], vec![next[0].ticket]))
}
/// Files on other PCs, for those who want none of them read by itself.
#[test]
fn a_file_on_the_network_can_wait_until_somebody_wants_to_see_it() {
    let r = renderer();
    let mut v = View::default();
    let closed = Facts {
        closed: true,
        ..facts("N:\\a\\one.txt", false)
    };
    v.show(Some(closed.clone()), 0.);
    v.lay(AT, 1., &r, 0.);
    assert_eq!(v.wants(), (vec![], vec![]));
    assert!(!v.waits() && v.wake_at().is_none());
    assert!(v.spoken().ends_with(words::ON_NETWORK));
    let named = |v: &View| v.presses().iter().map(|p| (p.0, p.2)).collect::<Vec<_>>();
    assert_eq!(named(&v), [(Press::Fetch, words::LOOK_IN)]);
    v.press(Press::Fetch);
    v.lay(AT, 1., &r, 0.1);
    let (asks, _) = v.wants();
    assert_eq!((asks.len(), asks[0].what), (1, What::All));
    // What is found out about it does not close it again.
    v.told(
        asks[0].ticket,
        Told::Facts(facts("N:\\a\\one.txt", false)),
        0.2,
    );
    assert!(v.told(asks[0].ticket, Told::Body(text(3)), 0.2));
    assert!(v.presses().is_empty() && !v.spoken().ends_with(words::ON_NETWORK));
    // The next one waits again, until all of them may be read.
    let next = |closed| Facts {
        closed,
        ..facts("N:\\a\\two.txt", false)
    };
    v.show(Some(next(true)), 0.3);
    v.lay(AT, 1., &r, 0.3);
    assert!(v.wants().0.is_empty());
    v.show(Some(next(false)), 0.4);
    v.lay(AT, 1., &r, 0.4);
    assert_eq!(v.wants().0.len(), 1)
}
#[test]
fn a_file_that_was_written_keeps_what_is_shown_until_it_is_read() {
    let r = renderer();
    let mut v = View::default();
    v.show(Some(facts("C:\\a\\one.txt", false)), 0.);
    v.lay(AT, 1., &r, 0.);
    let first = v.wants().0[0].ticket;
    v.told(first, Told::Body(text(200)), 0.01);
    v.lay(AT, 1., &r, 0.02);
    v.turn(900., false);
    let mut new = facts("C:\\a\\one.txt", false);
    new.is.as_mut().unwrap().size += 1;
    v.show(Some(new), 1.);
    v.lay(AT, 1., &r, 1.);
    let (asks, stops) = v.wants();
    assert_eq!((asks.len(), stops), (1, vec![first]));
    assert!(v.body().is_some() && v.top == 900.);
    v.told(asks[0].ticket, Told::Body(text(210)), 1.1);
    v.lay(AT, 1., &r, 1.1);
    assert_eq!(v.top, 900.)
}
#[test]
fn what_is_only_online_waits_for_the_button() {
    let r = renderer();
    let mut v = View::default();
    v.show(Some(facts("C:\\a\\far.jpg", true)), 0.);
    v.lay(AT, 1., &r, 0.);
    assert_eq!(v.wants(), (vec![], vec![]));
    assert_eq!(v.presses()[0].0, Press::Fetch);
    v.press(Press::Fetch);
    v.lay(AT, 1., &r, 0.1);
    let (asks, _) = v.wants();
    assert_eq!((asks.len(), asks[0].what), (1, What::Fetch));
    assert!(v.presses().is_empty());
    // It failed, and can be tried again.
    v.told(asks[0].ticket, Told::NotFetched, 1.);
    assert_eq!(v.presses()[0].0, Press::Fetch);
    v.press(Press::Fetch);
    let (asks, _) = v.wants();
    assert_eq!(asks.len(), 1);
    v.told(
        asks[0].ticket,
        Told::Facts(facts("C:\\a\\far.jpg", false)),
        2.,
    );
    v.told(asks[0].ticket, Told::Body(text(1)), 2.);
    assert!(v.presses().is_empty() && !v.is_away());
    // One whose path alone was known says so itself.
    let mut v = View::default();
    let only = Facts {
        path: "C:\\a\\far.jpg".into(),
        name: "far.jpg".into(),
        ..Default::default()
    };
    v.show(Some(only.clone()), 0.);
    v.lay(AT, 1., &r, 0.);
    let ticket = v.wants().0[0].ticket;
    v.told(ticket, Told::Facts(facts("C:\\a\\far.jpg", true)), 0.1);
    v.show(Some(only), 0.2);
    v.lay(AT, 1., &r, 0.2);
    assert_eq!((v.presses()[0].0, v.waits()), (Press::Fetch, false))
}
#[test]
fn a_picture_is_made_again_once_its_room_stands_still() {
    let r = renderer();
    let mut v = View::default();
    v.show(Some(facts("C:\\a\\one.jpg", false)), 0.);
    v.lay(AT, 1., &r, 0.);
    let ask = v.wants().0.remove(0);
    let body = |w, of| Body::Picture {
        image: image(w, 100),
        of: Some((of, 100)),
        long: None,
    };
    v.told(ask.ticket, Told::Body(body(200, 4000)), 0.1);
    v.lay(AT, 1., &r, 0.1);
    let wide = Rect { w: 900., ..AT };
    v.lay(wide, 1., &r, 0.2);
    assert!(v.wants().0.is_empty());
    assert_eq!(v.wake_at(), Some(0.2 + STILL));
    v.lay(wide, 1., &r, 0.5);
    let again = v.wants().0;
    assert_eq!(again.len(), 1);
    assert!(again[0].room.0 > ask.room.0 && again[0].ticket == ask.ticket);
    // One that is there as large as it is needs no other.
    v.told(ask.ticket, Told::Body(body(200, 200)), 0.6);
    v.lay(AT, 1., &r, 0.7);
    v.lay(AT, 1., &r, 1.);
    assert!(v.wants().0.is_empty())
}
#[test]
fn a_text_is_scrolled_and_keeps_its_first_line_when_it_is_broken_anew() {
    let r = renderer();
    let mut v = View::default();
    v.show(Some(facts("C:\\a\\one.txt", false)), 0.);
    v.lay(AT, 1., &r, 0.);
    let ticket = v.wants().0[0].ticket;
    let long = "many words in a line that is longer than its room will be. ".repeat(3);
    let all = format!("{long}\n").repeat(100);
    let all = Text {
        text: all,
        coding: Coding::Utf16,
        cut: true,
    };
    let script = Arc::new(Script::new(all, "txt"));
    v.told(ticket, Told::Body(Body::Text(script)), 0.1);
    v.lay(AT, 1., &r, 0.1);
    assert!(v.scrolls());
    v.end(true);
    assert!(v.rows_seen().end == v.rows.len());
    v.end(false);
    v.page(true, false);
    let first = v.rows[(v.top / ROW as f64) as usize];
    v.lay(Rect { w: 320., ..AT }, 1., &r, 0.2);
    let now = v.rows[(v.top / ROW as f64) as usize];
    assert!(
        now.from <= first.from && now.to >= first.from,
        "{first:?} {now:?}"
    );
    assert!(v.reads().unwrap().starts_with(char::is_alphabetic));
    // A notch glides, and ends where it was turned to.
    v.end(false);
    v.turn(96., true);
    while v.step(0.007, 1.) {}
    assert_eq!(v.top, 96.);
    // The thumb goes all the way.
    v.thumb_to(5000.);
    assert_eq!(v.top, v.most())
}
#[test]
fn only_the_pages_in_sight_are_asked_for() {
    let r = renderer();
    let mut v = View::default();
    v.show(Some(facts("C:\\a\\one.pdf", false)), 0.);
    v.lay(AT, 1., &r, 0.);
    let ticket = v.wants().0[0].ticket;
    v.told(
        ticket,
        Told::Body(Body::Pages(vec![(600., 800.); 400])),
        0.1,
    );
    v.lay(AT, 1., &r, 0.1);
    let asked = |v: &mut View| -> Vec<What> { v.wants().0.iter().map(|a| a.what).collect() };
    assert_eq!(asked(&mut v), [What::Page(0), What::Page(1)]);
    v.lay(AT, 1., &r, 0.2);
    assert_eq!(asked(&mut v), []);
    v.end(true);
    v.lay(AT, 1., &r, 0.3);
    let last = asked(&mut v);
    assert_eq!(last.last(), Some(&What::Page(399)));
    v.told(ticket, Told::Page(0, Some(image(8, 8))), 0.4);
    v.lay(AT, 1., &r, 0.4);
    // It is far away by now.
    assert!(!v.pages.contains_key(&0))
}
/// A program in a folder does not look like a letter there.
#[test]
fn no_name_in_a_folder_turns_its_letters_round() {
    let prefs = render::Preferences::default();
    let look = prefs.look(render::SurfaceId::Search);
    let skin = crate::Skin::of(look, true, &prefs, None);
    let shown = |name: &str| {
        let r = renderer();
        let mut v = View::default();
        v.show(Some(facts(r"C:\one", false)), 0.);
        v.lay(AT, 1., &r, 0.);
        let ticket = v.wants().0[0].ticket;
        let of = Summary {
            files: 1,
            newest: vec![(name.into(), 0, false)],
            ..Default::default()
        };
        assert!(v.told(ticket, Told::Body(Body::Folder(of)), 0.));
        v.lay(AT, 1., &r, 0.);
        let draw = |c: &render::Canvas| v.draw(c, &skin, (0., 0.), None);
        r.snapshot(720., 560., 1., draw).unwrap().pixels
    };
    assert_ne!(shown("bill.exe"), shown("billfdp.exe"));
    assert!(shown("bill\u{202e}fdp.exe") == shown("billfdp.exe"))
}
#[test]
fn what_is_known_stands_in_its_lines() {
    let pieces = |n: usize| (0..n).map(|i| format!("piece {i}")).collect::<Vec<_>>();
    let wide = |t: &str| t.chars().count() as f32;
    assert_eq!(lines(pieces(2), 100., 1, wide).len(), 1);
    assert_eq!(lines(pieces(4), 20., 2, wide).len(), 2);
    assert_eq!(lines(pieces(4), 12., 9, wide).len(), 4);
    assert!(lines(vec![], 20., 2, wide).is_empty());
    assert_eq!(words::length(3725.4), "1:02:05");
    assert_eq!(words::length(59.6), "1:00")
}
