use super::*;
use crate::Key;
use platform_win::insides::{Archive, Coding, Member, Text};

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

/// A ZIP with these in it, of so many. A folder ends in a slash.
fn zip(entries: &[(&str, u64)], total: u64) -> Body {
    let member = |(path, size): &(&str, u64)| Member {
        path: path.trim_end_matches('/').into(),
        folder: path.ends_with('/'),
        size: *size,
    };
    let entries = entries.iter().map(member).collect();
    Body::Archive(Archive { entries, total })
}
fn few() -> Body {
    let all = [
        ("b/c/deep.txt", 5),
        ("a10.txt", 1024),
        ("a2.txt", 0),
        ("b/", 0),
        ("empty/", 0),
    ];
    zip(&all, 5)
}
fn in_zip(body: Body, at: Rect, r: &Renderer) -> View {
    let mut v = View::default();
    v.show(Some(facts("C:\\a\\one.zip", false)), 0.);
    v.lay(at, 1., r, 0.);
    let ticket = v.wants().0[0].ticket;
    assert!(v.told(ticket, Told::Body(body), 0.));
    v.still = true;
    v.lay(at, 1., r, 0.);
    v
}
/// What of a ZIP can be pressed, as a screen reader calls it.
fn members(v: &View) -> Vec<String> {
    let of_zip = |p: &Press| matches!(p, Press::Out | Press::Member(_));
    let all = v.presses().into_iter().map(|p| p.0).filter(of_zip);
    all.map(|p| v.name_of(p)).collect()
}
fn member(v: &View, name: &str) -> Press {
    let mut all = v.presses().into_iter().map(|p| p.0);
    all.find(|p| v.name_of(*p).starts_with(name)).unwrap()
}
#[test]
fn a_zip_is_folders_first_and_those_that_only_a_name_tells_of_too() {
    let r = renderer();
    let v = in_zip(few(), AT, &r);
    assert_eq!(
        members(&v),
        [
            "b, Folder, 1 item",
            "empty, Folder, 0 items",
            "a2.txt, 0 B",
            "a10.txt, 1.00 KB"
        ]
    );
    assert!(v.spoken().contains("3 files, 1.00 KB unpacked, 2.00 KB"));
    // The other slash, one too many, and a name that is there twice.
    let odd = [("x\\y\\1.txt", 1), ("x//y/2.txt", 1), ("x/y/2.txt", 7)];
    let mut v = in_zip(zip(&odd, 3), AT, &r);
    v.press(member(&v, "x"));
    v.press(member(&v, "y"));
    assert_eq!(members(&v), ["Back to x", "1.txt, 1 B", "2.txt, 7 B"])
}
#[test]
fn the_way_back_from_a_folder_in_a_zip_leads_to_where_it_lies() {
    let r = renderer();
    let names: Vec<String> = (0..60).map(|i| format!("d{i}/x/file.txt")).collect();
    let all: Vec<_> = names.iter().map(|n| (n.as_str(), 5)).collect();
    let mut v = in_zip(zip(&all, 60), AT, &r);
    assert!(v.scrolls());
    v.turn(700., false);
    let folder = member(&v, "d28,");
    v.press(folder);
    v.lay(AT, 1., &r, 1.);
    assert_eq!(members(&v), ["Back to one.zip", "x, Folder, 1 item"]);
    assert!(v.top == 0. && !v.scrolls());
    v.press(member(&v, "x"));
    assert_eq!(members(&v), ["Back to d28", "file.txt, 5 B"]);
    assert_eq!(v.adds(), "d28, x, 1 item");
    // A file is not opened, and nobody is asked for it.
    v.press(member(&v, "file"));
    assert_eq!(members(&v).len(), 2);
    v.press(Press::Out);
    v.press(Press::Out);
    v.lay(AT, 1., &r, 2.);
    assert_eq!((v.top, v.stop()), (700., Some(folder)));
    v.press(Press::Out);
    assert_eq!(v.top, 700.);
    assert_eq!(v.wants(), (vec![], vec![]));
    // The lines come in once somebody looks, and only where things may move.
    assert!(!v.step(0.007, 5.));
    v.still = false;
    v.press(folder);
    assert!(v.step(0.007, 6.) && v.step(0.007, 6.05));
    assert!(!v.step(0.007, 6.2))
}
#[test]
fn the_keys_go_through_a_zip() {
    let r = renderer();
    let mut v = in_zip(few(), AT, &r);
    let on = |v: &View| v.stop().map(|p| v.name_of(p)).unwrap_or_default();
    let key = |v: &mut View, key: Key| {
        assert!(v.key(key, false));
        on(v)
    };
    assert_eq!(key(&mut v, Key::Up), "b, Folder, 1 item");
    assert_eq!(key(&mut v, Key::Right), "c, Folder, 1 item");
    assert_eq!(key(&mut v, Key::Up), "Back to one.zip");
    assert_eq!(key(&mut v, Key::Up), "Back to one.zip");
    assert_eq!(key(&mut v, Key::Down), "c, Folder, 1 item");
    assert_eq!(key(&mut v, Key::Left), "b, Folder, 1 item");
    assert_eq!(key(&mut v, Key::End), "a10.txt, 1.00 KB");
    assert_eq!(key(&mut v, Key::Right), "a10.txt, 1.00 KB");
    assert_eq!(key(&mut v, Key::Home), "b, Folder, 1 item");
    assert_eq!(key(&mut v, Key::PageDown), "a10.txt, 1.00 KB");
    assert_eq!(key(&mut v, Key::Up), "a2.txt, 0 B");
    // Of an empty folder there is the way back.
    let empty = member(&v, "empty");
    assert!(v.reach(empty) && v.stop() == Some(empty));
    assert_eq!(key(&mut v, Key::Right), "Back to one.zip");
    assert!(v.spoken().ends_with("empty, This folder is empty"));
    assert!(!v.reach(empty));
    assert_eq!(key(&mut v, Key::Left), "empty, Folder, 0 items");
    // The others are for whoever has the view.
    for other in [Key::Tab, Key::Escape, Key::Enter, Key::Space] {
        assert!(!v.key(other, false))
    }
    let mut v = in_zip(text(500), AT, &r);
    assert!(!v.key(Key::Down, false) && v.stop().is_none());
    // The line one goes to comes into sight, whole.
    let names: Vec<String> = (0..60).map(|i| format!("{i}.txt")).collect();
    let all: Vec<_> = names.iter().map(|n| (n.as_str(), 5)).collect();
    let mut v = in_zip(zip(&all, 60), AT, &r);
    for _ in 0..40 {
        v.key(Key::Down, false);
    }
    let at = v.presses().into_iter().find(|p| Some(p.0) == v.stop());
    assert_eq!(at.unwrap().1.h, archive::MEMBER);
    v.key(Key::End, true);
    while v.step(0.007, 1.) {}
    assert_eq!(v.top, v.most())
}
#[test]
fn nothing_in_a_zip_lies_over_something_else() {
    let r = renderer();
    let long = "a name that is longer than any pane is wide, and then goes on";
    let names: Vec<String> = (0..80)
        .map(|i| format!("docs/{long} {i}{}", if i < 9 { "/" } else { ".txt" }))
        .collect();
    let all: Vec<_> = names.iter().map(|n| (n.as_str(), 123_456)).collect();
    let near = 0.01;
    let (narrow, wide) = ((240., 420.), (1100., 620.));
    for (w, h) in [narrow, wide] {
        let at = Rect::new(90., 40., w, h);
        let mut v = in_zip(zip(&all, 80), at, &r);
        v.press(member(&v, "docs"));
        for top in [0., 13., 5000.] {
            v.end(false);
            v.turn(top, false);
            v.lay(at, 1., &r, 1.);
            let all: Vec<_> = v.presses().into_iter().filter(|p| p.1.h > 0.).collect();
            assert!(all.iter().any(|p| p.0 == Press::Thumb));
            for (i, (what, a, _)) in all.iter().enumerate() {
                let inside = a.x >= at.x && a.right() <= at.right();
                assert!(inside && a.y >= v.inner.y && a.foot() <= at.foot() + near);
                for (other, b, _) in &all[i + 1..] {
                    let beside = a.right() <= b.x + near || b.right() <= a.x + near;
                    let below = a.foot() <= b.y + near || b.foot() <= a.y + near;
                    assert!(beside || below, "{what:?} {a:?} {other:?} {b:?}")
                }
            }
        }
    }
}
#[test]
fn a_zip_says_that_it_is_empty_or_not_all_there() {
    let r = renderer();
    let v = in_zip(zip(&[], 0), AT, &r);
    assert!(v.presses().is_empty() && v.stop().is_none());
    assert!(v.spoken().ends_with("This ZIP is empty"));
    let mut v = in_zip(zip(&[("a/", 0), ("b.txt", 1)], 8412), AT, &r);
    assert!(v.spoken().contains("first 2 of 8,412 items"));
    // How much there is in a folder is not known then, nor that it is empty.
    assert_eq!(members(&v), ["a, Folder", "b.txt, 1 B"]);
    assert_eq!(v.high(), 3. * f64::from(archive::MEMBER));
    v.press(member(&v, "a"));
    assert_eq!(v.adds(), "a, Not all items are listed")
}
#[test]
fn a_zip_that_was_written_is_shown_where_one_was_in_it() {
    let r = renderer();
    let mut v = in_zip(few(), AT, &r);
    v.press(member(&v, "b"));
    let again = |v: &mut View, body: Body, size: u64| {
        let mut new = facts("C:\\a\\one.zip", false);
        new.is.as_mut().unwrap().size = size;
        v.show(Some(new), 1.);
        v.lay(AT, 1., &r, 1.);
        let ticket = v.wants().0[0].ticket;
        assert!(v.told(ticket, Told::Body(body), 1.));
        v.lay(AT, 1., &r, 1.);
        members(v)
    };
    let more = zip(&[("b/a.txt", 1), ("b/c/deep.txt", 5)], 2);
    let shown = again(&mut v, more, 1);
    let folder = ["Back to one.zip", "c, Folder, 1 item", "a.txt, 1 B"];
    assert_eq!(shown, folder);
    // The folder is gone, and one is where it was.
    let shown = again(&mut v, zip(&[("z.txt", 1)], 1), 2);
    assert_eq!(shown, ["z.txt, 1 B"]);
    assert_eq!(v.stop(), Some(member(&v, "z")));
    // It is no ZIP any more.
    assert!(again(&mut v, text(3), 3).is_empty() && v.stop().is_none())
}
/// Names and sizes are what somebody wrote into the file.
#[test]
fn a_zip_that_lies_does_no_harm() {
    let r = renderer();
    let below = "/a".repeat(400);
    let deep: Vec<String> = (0..200).map(|i| format!("{i}{below}/f")).collect();
    let all: Vec<_> = deep.iter().map(|n| (n.as_str(), u64::MAX)).collect();
    let mut v = in_zip(zip(&all, 200), AT, &r);
    assert!(v.inside.as_ref().unwrap().is_cut());
    for _ in 0..300 {
        assert!(v.key(Key::Right, false))
    }
    assert_eq!(members(&v), ["Back to a", "a, Folder"]);
    v.lay(AT, 1., &r, 1.);
    let huge = in_zip(zip(&[("a", u64::MAX), ("b", u64::MAX)], 2), AT, &r);
    assert!(huge.spoken().contains("unpacked"));
    // One that is a file and a folder is a folder.
    let both = zip(&[("a", 9), ("a/b", 1), ("a", 9)], 3);
    let v = in_zip(both, AT, &r);
    assert_eq!(members(&v), ["a, Folder, 1 item"]);
    assert!(v.spoken().contains("1 file, 1 B unpacked"))
}
#[test]
fn a_zip_is_drawn_in_a_narrow_pane_and_in_a_wide_one() {
    let prefs = render::Preferences::default();
    let look = prefs.look(render::SurfaceId::Search);
    let skin = crate::Skin::of(look, true, &prefs, None);
    let r = renderer();
    let seen = |v: &View, over: Option<Press>| {
        let draw = |c: &render::Canvas| v.draw(c, &skin, (0., 0.), over);
        r.snapshot(720., 560., 1., draw).unwrap().pixels
    };
    for at in [Rect::new(10., 10., 240., 400.), AT] {
        let mut v = in_zip(few(), at, &r);
        let first = seen(&v, None);
        for name in ["b", "a10"] {
            assert!(seen(&v, Some(member(&v, name))) != first)
        }
        v.press(member(&v, "b"));
        v.lay(at, 1., &r, 1.);
        let folder = seen(&v, None);
        assert!(folder != first && seen(&v, Some(Press::Out)) != folder);
        v.press(Press::Out);
        v.lay(at, 1., &r, 2.);
        assert!(seen(&v, None) == first)
    }
}
