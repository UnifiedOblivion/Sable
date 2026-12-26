//! The stand-in for a player, on a desktop of its own: see `player.cs`.
use super::*;
use crate::{players::PLAYERS, stage};
use std::time::Instant;

mod sure;

fn parts() -> &'static Parts {
    &PLAYERS[0].parts
}
fn does(app: &stage::App, order: Order) -> Result<Said, Why> {
    with(app, parts(), order)
}
fn with(app: &stage::App, parts: &'static Parts, order: Order) -> Result<Said, Why> {
    let of = App {
        window: app.window,
        pid: app.pid,
    };
    let start = Instant::now();
    let what = format!("{order:?}");
    let said = play(of, parts, order, &Terms::free(), &any_song());
    let short: String = format!("{said:?}").chars().take(160).collect();
    println!("{:>5} ms  {what}: {short}", start.elapsed().as_millis());
    said
}
fn lists(app: &stage::App) -> Vec<String> {
    match does(app, Order::Lists) {
        Ok(Said::Lists { names, .. }) => names,
        other => panic!("{other:?}"),
    }
}
/// All of them, in the time a request has for it, or the end.
fn songs(all: bool) -> Order {
    let all = all.then_some(Duration::from_secs(10));
    Order::Songs { all, until: None }
}
fn songs_for(seconds: u64) -> Order {
    let all = Some(Duration::from_secs(seconds));
    Order::Songs { all, until: None }
}
fn rows(said: Result<Said, Why>) -> Vec<Row> {
    match said {
        Ok(Said::Rows { rows, .. }) => rows,
        other => panic!("{other:?}"),
    }
}
fn search(app: &stage::App, words: &str, title: &str) -> Vec<Row> {
    rows(does(
        app,
        Order::Search {
            words: words.into(),
            title: title.into(),
        },
    ))
}
fn at(rows: &[Row], cells: &[&str]) -> usize {
    let there = rows.iter().position(|r| r.cells == cells);
    there.unwrap_or_else(|| panic!("no {cells:?} in {rows:#?}"))
}
fn follows(app: &stage::App, what: &str) {
    let heard = app.hears(what, Duration::from_secs(3));
    assert!(heard.is_some(), "nothing said {what:?}");
}
/// What the player did in a while, without the opening of menus.
fn deeds(app: &stage::App) -> Vec<String> {
    std::thread::sleep(Duration::from_millis(400));
    let mut said = app.said();
    said.retain(|s| !s.starts_with("menu "));
    said
}
const HARBOUR: [&str; 3] = ["Blue Harbour", "The Lanterns", "Night Ferries"];

#[test]
fn a_length_is_told_from_a_number_and_from_a_title() {
    for (text, seconds) in [
        ("3:05", Some(185)),
        ("1:02:03", Some(3723)),
        ("12:59", Some(779)),
        ("4:5", None),
        ("305", None),
        ("a:05", None),
        ("", None),
        ("3:05:", None),
        ("100:00", None),
    ] {
        assert_eq!(length(text), seconds, "{text}");
    }
}
#[test]
fn the_name_of_a_repeat_button_is_read_in_many_languages() {
    use Repeat::*;
    for (name, state) in [
        ("Do Not Repeat", Some(Off)),
        ("Repeat Off", Some(Off)),
        ("Don’t repeat", Some(Off)),
        ("Repeat All", Some(All)),
        ("Repeat One", Some(One)),
        ("Nicht wiederholen", Some(Off)),
        ("Alle wiederholen", Some(All)),
        ("Titel wiederholen", Some(One)),
        ("Ne pas répéter", Some(Off)),
        ("Tout répéter", Some(All)),
        ("Répéter un titre", Some(One)),
        ("No repetir", Some(Off)),
        ("Repetir todo", Some(All)),
        ("リピートしない", Some(Off)),
        ("すべてリピート", Some(All)),
        ("1曲をリピート", Some(One)),
        ("반복 안 함", Some(Off)),
        ("전체 반복", Some(All)),
        ("한 곡 반복", Some(One)),
        // What says nothing is not guessed at.
        ("Repeat", None),
        ("Wiederholen", None),
        ("", None),
    ] {
        assert_eq!(repeats(name), state, "{name}");
    }
}
#[test]
fn only_what_says_that_it_plays_this_now_plays_it() {
    let known = ["Send Me Next".to_owned(), "Ada Quill".to_owned()];
    for name in [
        "Play",
        "Wiedergeben",
        "Play Send Me Next by Ada Quill",
        "Spill av «Send Me Next» av Ada Quill",
        "Ada Quillの「Send Me Next」を再生",
        "„Send Me Next“ wiedergeben",
        "「Send Me Next」を再生",
    ] {
        assert!(plays(name, &known), "{name}");
    }
    for name in [
        "Play next Send Me Next",
        "Send Me Next",
        "Delete Send Me Next",
        "Play Send Me Next last",
        "Subscribe to play Send Me Next",
        "Start playing Send Me Next free",
        "",
    ] {
        assert!(!plays(name, &known), "{name}");
    }
    assert_eq!(without("Play “Buy It”", &["Buy It".into()]), "Play");
}
#[test]
fn an_unarmed_program_works_no_player() {
    let app = App { window: 1, pid: 1 };
    for order in [
        Order::Look,
        Order::PlayBar,
        Order::Turn(Turn::Shuffle(true)),
        Order::Lists,
    ] {
        let said = play(app, parts(), order, &Terms::free(), &any_song());
        assert_eq!(said, Err(Why::Unarmed));
    }
}

#[test]
fn the_bar_follows_and_says_how_it_was() {
    stage::run(
        "hands::player::tests::the_bar_follows_and_says_how_it_was",
        || {
            for args in [&["lang=de"][..], &["late=700"]] {
                let app = stage::App::player(args);
                let turn = |t| does(&app, Order::Turn(t)).unwrap();
                let back = |back| Said::Turned { back, at: None };
                assert_eq!(
                    does(&app, Order::Look),
                    Ok(Said::There {
                        ready: true,
                        asks: false
                    })
                );
                assert_eq!(turn(Turn::Shuffle(true)), back(Turn::Shuffle(false)));
                assert_eq!(turn(Turn::Shuffle(true)), Said::Already);
                assert_eq!(turn(Turn::Shuffle(false)), back(Turn::Shuffle(true)));
                app.said();
                // From off to one it goes by all, and each is waited for.
                let off = Turn::Repeat(Repeat::Off);
                assert_eq!(turn(Turn::Repeat(Repeat::One)), back(off));
                assert_eq!(deeds(&app), ["repeat pressed"; 2]);
                assert_eq!(turn(Turn::Repeat(Repeat::One)), Said::Already);
                assert_eq!(turn(off), back(Turn::Repeat(Repeat::One)));
                assert_eq!(deeds(&app), ["repeat pressed"]);

                let Said::Turned { back: was, at } = turn(Turn::Seek(90.)) else {
                    panic!()
                };
                assert_eq!((was, at), (Turn::Seek(0.), Some(90.)));
                let Said::Turned { at, .. } = turn(Turn::Skip(-30.)) else {
                    panic!()
                };
                assert_eq!(at, Some(60.));
                // The song has 178 seconds.
                let Said::Turned { at, .. } = turn(Turn::Seek(9999.)) else {
                    panic!()
                };
                assert_eq!(at, Some(178.));
                app.said();

                let loves = |on: bool| back(Turn::Favourite(!on));
                assert_eq!(turn(Turn::Favourite(true)), loves(true));
                assert_eq!(turn(Turn::Favourite(true)), Said::Already);
                assert_eq!(turn(Turn::Favourite(false)), loves(false));
                assert_eq!(deeds(&app), ["favourite True", "favourite False"]);
                assert_eq!(does(&app, Order::PlayBar), Ok(Said::Done));
                assert_eq!(deeds(&app), ["the button of the bar"]);
            }
        },
    )
}
/// What does not say how it is, is left alone. What does not follow is
/// pressed once.
#[test]
fn a_bar_that_does_not_follow_is_told() {
    stage::run(
        "hands::player::tests::a_bar_that_does_not_follow_is_told",
        || {
            let app = stage::App::player(&["nostate"]);
            let all = Order::Turn(Turn::Repeat(Repeat::All));
            assert_eq!(does(&app, all.clone()), Ok(Said::Lost(Lost::State)));
            assert!(!deeds(&app).contains(&"repeat pressed".to_owned()));
            let app = stage::App::player(&["stuck"]);
            app.said();
            let back = Some(Turn::Repeat(Repeat::Off));
            assert_eq!(does(&app, all), Ok(Said::Unseen { back }));
            assert_eq!(deeds(&app), ["repeat pressed"]);
        },
    )
}
#[test]
fn a_playlist_far_down_is_found_opened_and_played() {
    stage::run(
        "hands::player::tests::a_playlist_far_down_is_found_opened_and_played",
        || {
            let app = stage::App::player(&["lists=60", "lang=de"]);
            let all = lists(&app);
            assert_eq!(all.len(), 64, "{all:?}");
            assert_eq!(all[..3], ["Gym", "K-Pop", "Roadtrip 2024"]);
            assert_eq!(all[63], "Zebra Crossing");
            app.said();
            assert_eq!(does(&app, Order::Open(63)), Ok(Said::Done));
            assert_eq!(
                deeds(&app),
                ["opens Zebra Crossing | p63", "shows Zebra Crossing"]
            );
            assert_eq!(does(&app, Order::Open(1)), Ok(Said::Done));
            app.said();
            assert_eq!(does(&app, Order::PlayPage), Ok(Said::Done));
            follows(
                &app,
                "playing Quiet Engine | Ada Quill | Paper Boats | all of K-Pop",
            );
            // The page that is there already is not opened again.
            assert_eq!(does(&app, Order::Open(1)), Ok(Said::Done));
            assert_eq!(deeds(&app), [""; 0]);
            assert_eq!(does(&app, Order::Home), Ok(Said::Done));
        },
    )
}
#[test]
fn a_song_is_found_and_played_by_its_own_entry() {
    stage::run(
        "hands::player::tests::a_song_is_found_and_played_by_its_own_entry",
        || {
            for args in [&["lang=de"][..], &["find=900"]] {
                let app = stage::App::player(args);
                let found = search(&app, "blue harbour", "Blue Harbour");
                let song = at(&found, &HARBOUR);
                assert_eq!(found[song].length, Some(185));
                // What comes next has a row of that name, and is no result.
                assert!(!found
                    .iter()
                    .any(|r| r.cells.contains(&"Somebody Else".into())));
                at(&found, &["Night Ferries", "The Lanterns"]);
                app.said();
                assert_eq!(does(&app, Order::Play(song)), Ok(Said::Done));
                let played = "playing Blue Harbour | The Lanterns | Night Ferries | menu";
                assert_eq!(deeds(&app), [played]);
                // The same words find the same rows, and are waited for.
                let again = search(&app, "blue harbour", "Blue Harbour");
                assert_eq!(again, found);
                // A title that would cost something as a button.
                let moon = search(&app, "buy me a moon", "Buy Me a Moon");
                let moon = at(&moon, &["Buy Me a Moon", "The Lanterns", "Night Ferries"]);
                app.said();
                assert_eq!(does(&app, Order::Play(moon)), Ok(Said::Done));
                follows(&app, "playing Buy Me a Moon");
                let none = search(&app, "no such thing", "No Such Thing");
                assert_eq!(none, []);
            }
        },
    )
}
/// As Apple Music was in December 2026: see `shelf` in `player.cs`.
#[test]
fn a_song_without_a_length_plays_from_a_minimized_window_and_leaves_no_menu() {
    stage::run(
        "hands::player::tests::a_song_without_a_length_plays_from_a_minimized_window_and_leaves_no_menu",
        || {
            let app = stage::App::player(&["shelf"]);
            let window = HWND(app.window as _);
            let small = || unsafe { IsIconic(window) }.as_bool();
            let menus = || {
                let mut all = work::windows_of(app.pid);
                all.retain(|w| class(HWND(*w as _)) == POPUP);
                all.len()
            };
            let asks = |asks| Ok(Said::There { ready: true, asks });
            let place = || unsafe {
                let mut place = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                GetWindowPlacement(window, &mut place).unwrap();
                (place.flags, place.rcNormalPosition)
            };
            for minimized in [false, true] {
                if minimized {
                    // From over the whole screen, where it goes back to.
                    let _ = unsafe { ShowWindow(window, SW_SHOWMAXIMIZED) };
                    let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
                    assert_eq!(place().0, WPF_RESTORETOMAXIMIZED);
                }
                let before = place();
                assert_eq!(does(&app, Order::Look), asks(false));
                let found = search(&app, "blue harbour", "Blue Harbour");
                let song = at(&found, &HARBOUR[..2]);
                assert!(found[song].song() && found[song].length.is_none());
                app.said();
                assert_eq!(does(&app, Order::Play(song)), Ok(Said::Done));
                assert_eq!(menus(), 0);
                let played = "playing Blue Harbour | The Lanterns | Night Ferries | menu";
                assert_eq!(deeds(&app), [played]);
                assert_eq!((small(), place()), (minimized, before));
                assert_eq!(does(&app, Order::Asks), asks(false));
            }
        },
    )
}
#[test]
fn an_album_opens_as_a_page_and_plays_whole() {
    stage::run(
        "hands::player::tests::an_album_opens_as_a_page_and_plays_whole",
        || {
            let app = stage::App::player(&[]);
            let found = search(&app, "night ferries", "Night Ferries");
            let album = at(&found, &["Night Ferries", "The Lanterns"]);
            assert_eq!(does(&app, Order::Enter(album)), Ok(Said::Done));
            let all = rows(does(&app, songs(true)));
            assert_eq!(all.len(), 4, "the head and three songs: {all:?}");
            app.said();
            assert_eq!(does(&app, Order::PlayPage), Ok(Said::Done));
            follows(
                &app,
                "playing Blue Harbour | The Lanterns | Night Ferries | all of Night Ferries",
            );
        },
    )
}
/// A page that a link has opened, so that nobody here has searched for it.
#[test]
fn a_page_that_a_link_has_opened_is_read() {
    stage::run(
        "hands::player::tests::a_page_that_a_link_has_opened_is_read",
        || {
            let app = stage::App::player(&[]);
            let found = search(&app, "night ferries", "Night Ferries");
            let results = |title: &str| Order::Results {
                title: title.into(),
            };
            let read = rows(does(&app, results("Night Ferries")));
            assert_eq!(read, found);
            let album = at(&read, &["Night Ferries", "The Lanterns"]);
            assert_eq!(does(&app, Order::Enter(album)), Ok(Said::Done));
            let shown = |name: &str| Order::Shown(name.into());
            assert_eq!(does(&app, shown("Night Ferries")), Ok(Said::Done));
            app.said();
            assert_eq!(does(&app, Order::PlayPage), Ok(Said::Done));
            follows(&app, "playing Blue Harbour");
            // Another page is not taken for it.
            let other = does(&app, shown("Some Other Page"));
            assert_eq!(other, Ok(Said::Lost(Lost::Page)));
        },
    )
}
#[test]
fn a_song_goes_into_a_playlist_and_is_seen_there() {
    stage::run(
        "hands::player::tests::a_song_goes_into_a_playlist_and_is_seen_there",
        || {
            for args in [&["lang=de", "songs=300"][..], &["songs=300"]] {
                let app = stage::App::player(args);
                assert_eq!(lists(&app).len(), 3);
                // What plays.
                app.said();
                let add = |row| Order::Add {
                    row,
                    list: "Gym".into(),
                };
                assert_eq!(does(&app, add(None)), Ok(Said::Done));
                // An entry for sharing has the same name.
                assert_eq!(deeds(&app), ["added Quiet Engine | Gym | p0"]);
                let found = search(&app, "blue harbour", "Blue Harbour");
                app.said();
                let song = at(&found, &HARBOUR);
                assert_eq!(does(&app, add(Some(song))), Ok(Said::Done));
                assert_eq!(deeds(&app), ["added Blue Harbour | Gym | p0"]);
                // At the end of a long list.
                assert_eq!(does(&app, Order::Open(0)), Ok(Said::Done));
                let end = rows(does(&app, songs(false)));
                assert_eq!(end.last().unwrap().cells, HARBOUR);
                assert!(end.len() < 60, "only the end: {}", end.len());
                // From its top, and no further than to the song.
                let to = Order::Songs {
                    all: Some(Duration::from_secs(10)),
                    until: Some("song 004".into()),
                };
                let Ok(Said::Rows { rows, whole, .. }) = does(&app, to) else {
                    panic!("nothing")
                };
                assert_eq!(rows[4].title(), "Song 004");
                assert!(!whole && rows.len() < 60, "{}", rows.len());
            }
        },
    )
}
#[test]
fn a_long_playlist_is_read_whole() {
    stage::run(
        "hands::player::tests::a_long_playlist_is_read_whole",
        || {
            let read = |app: &stage::App| {
                lists(app);
                assert_eq!(does(app, Order::Open(0)), Ok(Said::Done));
                match does(app, songs(true)) {
                    Ok(Said::Rows { rows, whole, .. }) => (rows, whole),
                    other => panic!("{other:?}"),
                }
            };
            // The time for it is over sooner on a PC that others keep busy.
            let short = stage::App::player(&["songs=60"]);
            let whole = (0..4).map(|_| read(&short)).find(|(_, whole)| *whole);
            let (rows, _) = whole.expect("never read to its end");
            // Its head and every song, each once.
            assert_eq!(rows.len(), 61);
            for (i, row) in rows.iter().enumerate().skip(1) {
                assert_eq!(row.cells[0], format!("Song {i:03}"));
            }
            // One that would take too long is said to be read in part.
            let (rows, whole) = read(&stage::App::player(&["songs=3000"]));
            assert!(!whole && rows.len() > 40, "{}", rows.len());
        },
    )
}
/// Measures, and asserts only that nothing is missing. On a quiet PC, and
/// beside something that builds.
#[test]
#[ignore = "measures"]
fn how_long_a_playlist_takes() {
    stage::run("hands::player::tests::how_long_a_playlist_takes", || {
        for songs in [80, 200, 400] {
            let app = stage::App::player(&[&format!("songs={songs}")]);
            lists(&app);
            for _ in 0..3 {
                assert_eq!(does(&app, Order::Open(0)), Ok(Said::Done));
                let start = Instant::now();
                let said = does(&app, songs_for(20));
                let Ok(Said::Rows { rows, whole, .. }) = said else {
                    panic!("{said:?}")
                };
                let took = start.elapsed().as_millis();
                println!("READ {songs} songs in {took} ms, whole {whole}");
                assert!(!whole || rows.len() == songs + 1, "{}", rows.len());
            }
        }
    })
}
/// Where the word "playlist" says which entry it is, and where none does.
#[test]
fn playlists_that_come_late_into_a_menu_are_waited_for() {
    stage::run(
        "hands::player::tests::playlists_that_come_late_into_a_menu_are_waited_for",
        || {
            for args in [["slow=1400", "lang=de"], ["slow=1400", "lang=nl"]] {
                let app = stage::App::player(&args);
                lists(&app);
                app.said();
                let add = Order::Add {
                    row: None,
                    list: "K-Pop".into(),
                };
                assert_eq!(does(&app, add), Ok(Said::Done), "{args:?}");
                assert_eq!(deeds(&app), ["added Quiet Engine | K-Pop | p1"]);
            }
        },
    )
}
#[test]
fn what_is_not_clear_in_a_menu_is_left_alone() {
    stage::run(
        "hands::player::tests::what_is_not_clear_in_a_menu_is_left_alone",
        || {
            let app = stage::App::player(&["twins"]);
            assert_eq!(lists(&app), ["Gym", "K-Pop", "Roadtrip 2024", "Gym"]);
            app.said();
            let add = |list: &str| Order::Add {
                row: None,
                list: list.into(),
            };
            assert_eq!(does(&app, add("Gym")), Ok(Said::Lost(Lost::Twins)));
            assert_eq!(does(&app, add("Nobody’s")), Ok(Said::Lost(Lost::Entry)));
            // Nor is the way out of a playlist taken where nobody knows it.
            assert_eq!(does(&app, Order::Open(0)), Ok(Said::Done));
            app.said();
            does(&app, songs(false)).unwrap();
            assert_eq!(does(&app, Order::Remove(1)), Ok(Said::Lost(Lost::Menu)));
            assert_eq!(deeds(&app), [""; 0]);
            // And no menu stays open.
            let app = stage::App::player(&["again"]);
            lists(&app);
            assert_eq!(does(&app, add("K-Pop")), Ok(Said::Asks));
            let asks = does(&app, Order::Look);
            assert_eq!(
                asks,
                Ok(Said::There {
                    ready: true,
                    asks: true
                })
            );
        },
    )
}
/// Known in no version yet, but the way is there for when it is.
#[test]
fn a_song_comes_out_of_a_playlist_by_its_id_alone() {
    static KNOWN: std::sync::OnceLock<Parts> = std::sync::OnceLock::new();
    stage::run(
        "hands::player::tests::a_song_comes_out_of_a_playlist_by_its_id_alone",
        || {
            let known = KNOWN.get_or_init(|| Parts {
                remove: "RemoveFromPlaylist",
                ..PLAYERS[0].parts
            });
            let app = stage::App::player(&["lang=de"]);
            lists(&app);
            assert_eq!(with(&app, known, Order::Open(0)), Ok(Said::Done));
            let last = rows(with(&app, known, songs(false))).len() - 1;
            app.said();
            assert_eq!(with(&app, known, Order::Remove(last)), Ok(Said::Done));
            assert_eq!(deeds(&app)[0], "removed Song 012 | Gym");
        },
    )
}
#[test]
fn the_hand_of_the_person_goes_first() {
    stage::run(
        "hands::player::tests::the_hand_of_the_person_goes_first",
        || {
            // Other words in the box.
            let app = stage::App::player(&["touch=search"]);
            let words = Order::Search {
                words: "blue harbour".into(),
                title: "Blue Harbour".into(),
            };
            assert_eq!(does(&app, words), Err(Why::Taken));
            // Another list.
            let app = stage::App::player(&["touch=page", "page=400"]);
            lists(&app);
            assert_eq!(does(&app, Order::Open(0)), Err(Why::Taken));
            // A menu that is gone again.
            let app = stage::App::player(&["touch=menu"]);
            let found = search(&app, "blue harbour", "Blue Harbour");
            lists(&app);
            app.said();
            let song = at(&found, &HARBOUR);
            for order in [
                Order::Play(song),
                Order::Add {
                    row: Some(song),
                    list: "K-Pop".into(),
                },
            ] {
                let said = does(&app, order);
                assert!(!matches!(said, Ok(Said::Done)), "{said:?}");
            }
            assert_eq!(deeds(&app), [""; 0]);
            // Rows that have become others.
            let app = stage::App::player(&["shifts"]);
            let found = search(&app, "blue harbour", "Blue Harbour");
            let song = at(&found, &HARBOUR);
            follows(&app, "shifted");
            assert_eq!(does(&app, Order::Play(song)), Err(Why::Changed));
            assert_eq!(deeds(&app), [""; 0]);
        },
    )
}
#[test]
fn a_player_that_is_not_ready_is_told_from_one_that_asks() {
    stage::run(
        "hands::player::tests::a_player_that_is_not_ready_is_told_from_one_that_asks",
        || {
            let there = |ready, asks| Ok(Said::There { ready, asks });
            let cold = stage::App::player(&["cold=1800"]);
            assert_eq!(does(&cold, Order::Look), there(false, false));
            let start = Instant::now();
            while does(&cold, Order::Look) != there(true, false) {
                assert!(start.elapsed() < Duration::from_secs(8));
                std::thread::sleep(Duration::from_millis(100));
            }
            let inside = stage::App::player(&["ask", "lang=de"]);
            assert_eq!(does(&inside, Order::Look), there(true, true));
            let before = stage::App::player(&["askin"]);
            assert_eq!(does(&before, Order::Look), there(true, true));
        },
    )
}
/// Another version, with none of the ids: the box to search with is found as
/// in any window, and the rest is said to be missing.
#[test]
fn a_window_without_its_ids_is_searched_like_any_other() {
    stage::run(
        "hands::player::tests::a_window_without_its_ids_is_searched_like_any_other",
        || {
            let app = stage::App::player(&["noids"]);
            for turn in [
                Turn::Shuffle(true),
                Turn::Repeat(Repeat::All),
                Turn::Seek(10.),
                Turn::Favourite(true),
            ] {
                assert_eq!(does(&app, Order::Turn(turn)), Ok(Said::Lost(Lost::Bar)));
            }
            assert_eq!(lists(&app), [""; 0]);
            app.said();
            // The button behind the box is out of the plain view as well.
            let words = Order::Search {
                words: "blue harbour".into(),
                title: String::new(),
            };
            assert_eq!(does(&app, words), Ok(Said::Lost(Lost::Search)));
            assert_eq!(deeds(&app), [""; 0]);
        },
    )
}
#[test]
fn nothing_is_begun_after_a_stop() {
    stage::run(
        "hands::player::tests::nothing_is_begun_after_a_stop",
        || {
            let app = stage::App::player(&[]);
            app.said();
            let of = App {
                window: app.window,
                pid: app.pid,
            };
            let stopped = Terms {
                stop: Arc::new(|| true),
                ..Terms::free()
            };
            for order in [
                Order::Turn(Turn::Shuffle(true)),
                Order::Lists,
                Order::PlayBar,
            ] {
                let said = play(of, parts(), order, &stopped, &any_song());
                assert_eq!(said, Ok(Said::Stopped { back: None }));
            }
            // In the middle of three presses, and what was changed is known.
            let started = Instant::now();
            let soon = Terms {
                stop: Arc::new(move || started.elapsed() > Duration::from_millis(400)),
                ..Terms::free()
            };
            let one = Order::Turn(Turn::Repeat(Repeat::One));
            let said = play(of, parts(), one, &soon, &any_song());
            let back = Some(Turn::Repeat(Repeat::Off));
            assert_eq!(said, Ok(Said::Stopped { back }));
            assert_eq!(deeds(&app), ["repeat pressed"]);
        },
    )
}
