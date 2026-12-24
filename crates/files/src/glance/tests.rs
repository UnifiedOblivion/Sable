use super::*;
use crate::preview::{Body, What};
use platform_win::listing::now_ticks;

const HOUR: i64 = 36_000_000_000;
const ROOM: (f32, f32) = (900., 800.);

fn clock() -> Clock {
    Clock {
        today: Moment::now(),
        day_first: true,
        whole_day: true,
    }
}
fn one(name: &str, hours: i64, flags: u8) -> Newest {
    Newest {
        name: name.into(),
        time: now_ticks() - hours * HOUR,
        size: 2_400_000,
        flags,
    }
}
fn holds(newest: Vec<Newest>) -> Result<Latest, Trouble> {
    Ok(Latest {
        folders: 2,
        files: 1204,
        newest,
        at: None,
    })
}
fn downloads(room: (f32, f32)) -> Glance {
    let mut g = Glance::new(
        r"C:\one\Downloads".into(),
        "Downloads".into(),
        clock(),
        room,
    );
    let names = [
        "a.png", "b.pdf", "c.zip", "d.txt", "e.docx", "f.mp4", "g.exe",
    ];
    let all = (0..).zip(names).map(|(i, n)| one(n, 400 + i, 0));
    g.read(&holds(all.collect()));
    g
}
fn image() -> Arc<Image> {
    Arc::new(Image {
        width: 32,
        height: 20,
        pixels: vec![255; 32 * 20 * 4],
    })
}
/// Every spot answers at its own middle, and none is too small to press.
fn is_sound(g: &Glance) {
    let (w, h) = g.size();
    for (spot, at) in g.spots() {
        let middle = (at.x + at.w / 2., at.mid());
        let over = g.hit(middle.0, middle.1);
        // The button in a row lies over the row, and what is in a file over
        // the file.
        let covered = matches!((spot, over), (Spot::Body, Some(Spot::In(_))));
        assert!(over == Some(spot) || covered, "{spot:?} {over:?}");
        assert!(at.w >= 24. && at.h >= 24., "{spot:?} {at:?}");
        assert!(at.x >= 0. && at.right() <= w && at.foot() <= h, "{spot:?}");
    }
}

#[test]
fn the_newest_stand_over_their_folder() {
    let g = downloads(ROOM);
    assert_eq!((g.len(), g.count()), (NEWEST, "1,204 files, 2 folders"));
    is_sound(&g);
    let at = |spot| g.place(spot).unwrap();
    assert!(at(Spot::File(0)).y < at(Spot::File(5)).y);
    assert!(at(Spot::File(5)).foot() < at(Spot::Whole).y);
    assert_eq!(g.file(1).unwrap().0, Path::new(r"C:\one\Downloads\b.pdf"));
    // A low display names fewer, and one at least.
    let low = downloads((900., 190.));
    assert_eq!(low.len(), 2);
    is_sound(&low);
    assert_eq!(downloads((900., 10.)).len(), 1)
}
#[test]
fn what_is_known_of_a_file_outlives_a_new_reading() {
    let mut g = downloads(ROOM);
    let path = g.file(1).unwrap().0.to_owned();
    assert!(g.icon(&path, image()) && g.picture(&path, image()));
    assert!(!g.icon(Path::new(r"C:\elsewhere.txt"), image()));
    let was: Vec<Newest> = g
        .files
        .iter()
        .map(|f| Newest {
            name: f.path.file_name().unwrap().into(),
            time: f.is.time,
            size: f.is.size,
            flags: 0,
        })
        .collect();
    // One has come, and stands before the others.
    let mut now = was.clone();
    now.insert(0, one("new.txt", 0, 0));
    g.read(&holds(now));
    assert_eq!(g.file(0).unwrap().0.file_name().unwrap(), "new.txt");
    assert_eq!(g.file(2).unwrap().0, path);
    assert!(g.files[2].picture.is_some() && g.files[2].icon.is_some());
    // Written anew it is another one, whatever it is called.
    let mut now = was;
    now[1].size += 1;
    g.read(&holds(now));
    assert!(g.files[1].picture.is_none())
}
/// While the pointer is on a file, no other one may take its place.
#[test]
fn nothing_moves_under_the_pointer() {
    let mut g = downloads(ROOM);
    assert!(!g.holds_still());
    for (spot, holds) in [
        (Spot::File(2), true),
        (Spot::Eye(2), true),
        (Spot::Whole, false),
    ] {
        g.over = Some(spot);
        assert_eq!(g.holds_still(), holds, "{spot:?}")
    }
    g.look(2, 0.);
    assert!(g.holds_still())
}
#[test]
fn files_are_looked_at_one_after_another() {
    let r = render::headless(8, 8).unwrap().0;
    let mut g = downloads(ROOM);
    g.look(0, 0.);
    g.lay(1., &r, 0.);
    is_sound(&g);
    let (asks, stops) = g.wants();
    assert_eq!((asks.len(), stops.len()), (1, 0));
    assert_eq!(
        (asks[0].what, &*asks[0].path),
        (What::All, g.file(0).unwrap().0)
    );
    assert!(!g.look_on(false, 0.1), "it is the first");
    assert!(g.look_on(true, 0.1));
    g.lay(1., &r, 0.1);
    let (next, stops) = g.wants();
    assert_eq!(stops, [asks[0].ticket]);
    let body = || Told::Body(Body::Icon(None, None));
    assert!(!g.told(asks[0].ticket, body(), 0.2), "nobody waits for it");
    assert!(g.told(next[0].ticket, body(), 0.2));
    assert_eq!(g.of(Spot::Open), Some(1));
    assert_eq!(g.put_away(), Some(1));
    assert_eq!(g.wants().1, [next[0].ticket]);
    assert_eq!((g.looks_at(), g.put_away()), (None, None));
    // One that is left before anybody was asked for it is not asked for.
    g.look(3, 1.);
    g.lay(1., &r, 1.);
    g.put_away();
    assert!(g.wants().0.is_empty());
    for i in 0..NEWEST - 1 {
        g.look(i, 2.);
        assert!(g.look_on(true, 2.))
    }
    assert!(!g.look_on(true, 2.), "it is the last")
}
/// Nothing that is only online is asked for before somebody says so.
#[test]
fn one_that_is_online_only_waits_for_a_button() {
    let r = render::headless(8, 8).unwrap().0;
    let mut g = Glance::new(r"C:\one".into(), "One".into(), clock(), ROOM);
    g.read(&holds(vec![one("far away.jpg", 3, AWAY)]));
    assert!(g.spoken(0).unwrap().1.ends_with(words::ONLINE_ONLY));
    g.look(0, 0.);
    g.lay(1., &r, 0.);
    assert!(g.wants().0.is_empty());
    let fetch = Spot::In(Press::Fetch);
    assert!(g.place(fetch).is_some());
    g.press(Press::Fetch);
    g.lay(1., &r, 0.1);
    assert_eq!(g.wants().0[0].what, What::Fetch)
}
/// Whoever wants no endings has none here either, but over what is in a file
/// stands its whole name. A file on another PC waits for a button too, for
/// whoever does not want such files looked into.
#[test]
fn the_card_goes_by_what_was_chosen_for_files() {
    let r = render::headless(8, 8).unwrap().0;
    let chosen = Choices {
        endings: false,
        network: false,
        ..Default::default()
    };
    for (far, asks) in [(false, 1), (true, 0)] {
        let mut g = Glance::new(r"C:\one".into(), "One".into(), clock(), ROOM);
        g.choose(chosen, far);
        g.read(&holds(vec![
            one("letter.docx", 1, 0),
            one("setup.exe", 2, 0),
            one("v1.old", 3, FOLDER),
        ]));
        let names: Vec<_> = g.files.iter().map(|f| &*f.name).collect();
        assert_eq!(names, ["letter", "setup.exe", "v1.old"]);
        g.look(0, 0.);
        assert!(g.look_spoken().unwrap().0.contains("letter.docx"));
        g.lay(1., &r, 0.);
        assert_eq!(g.wants().0.len(), asks);
        assert_eq!(g.button(), if far { words::LOOK_IN } else { "" });
        if far {
            g.press(Press::Fetch);
            g.lay(1., &r, 0.1);
            assert_eq!(g.wants().0[0].what, What::All)
        }
    }
}
#[test]
fn a_folder_with_nothing_to_name_says_why() {
    let mut g = Glance::new(r"C:\one".into(), "One".into(), clock(), ROOM);
    assert!(g.waits() && g.is_empty());
    assert_eq!(g.says(), Some(NO_ANSWER));
    is_sound(&g);
    let empty = Latest::default();
    g.read(&Ok(empty));
    assert_eq!((g.says(), g.count()), (Some(EMPTY), ""));
    g.read(&Err(Trouble::Refused));
    assert!(g.says().unwrap().contains("One") && !g.waits());
    g.is_away();
    assert_eq!(g.says(), Some(AWAY_FOLDER));
    // The way into it is there all the same.
    assert_eq!(g.spots().len(), 1);
    is_sound(&g)
}
/// `cute<turned>gpj.exe` reads as a picture. What it is stands beside it.
#[test]
fn a_name_that_hides_its_ending_is_seen_through() {
    let mut g = Glance::new(r"C:\one".into(), "One".into(), clock(), ROOM);
    g.read(&holds(vec![
        one("cute\u{202e}gpj.exe", 1, 0),
        one("plain.exe", 2, 0),
        one("odd\u{202e}folder.exe", 3, FOLDER),
    ]));
    let tags: Vec<_> = g.files.iter().map(|f| f.tag.as_deref()).collect();
    assert_eq!(tags, [Some(".exe"), None, None]);
    assert_eq!(g.spoken(0).unwrap().0, "cutegpj.exe, .exe");
    assert!(g.spoken(2).unwrap().1.starts_with(words::FOLDER));
    // The path is still the real one.
    assert!(g.file(0).unwrap().0.to_string_lossy().contains('\u{202e}'))
}
