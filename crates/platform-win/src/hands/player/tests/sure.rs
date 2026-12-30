//! What the review of the players has found: a part that is known by its id
//! and is something else, a menu that comes after a stop, a player that is
//! gone or stuck, and the words other languages have for "play".
use super::*;

/// By the one list of names that Ask has.
fn with_the_list(app: &stage::App, order: Order) -> Result<Said, Why> {
    let of = App {
        window: app.window,
        pid: app.pid,
    };
    let terms = Terms {
        weigh: Arc::new(|name| match hurts_nobody(name) {
            true => Weight::Free,
            false => Weight::Asks,
        }),
        ..Terms::free()
    };
    play(of, parts(), order, &terms, &any_song())
}
/// A run that is stopped after so long.
fn stopped_after(app: &stage::App, ms: u64, order: Order) -> Result<Said, Why> {
    let of = App {
        window: app.window,
        pid: app.pid,
    };
    let start = Instant::now();
    let terms = Terms {
        stop: Arc::new(move || start.elapsed() > Duration::from_millis(ms)),
        ..Terms::free()
    };
    let said = play(of, parts(), order, &terms, &any_song());
    println!("{:>5} ms  {said:?}", start.elapsed().as_millis());
    said
}
/// Whether each menu that came has gone again, some time later.
fn no_menu_is_left(app: &stage::App) {
    std::thread::sleep(Duration::from_millis(2500));
    let said = app.said();
    let count = |what: &str| said.iter().filter(|s| *s == what).count();
    assert!(count("menu open") > 0, "none came: {said:?}");
    assert_eq!(count("menu open"), count("menu closed"), "{said:?}");
}

/// The id of the button of a page is known, and what it does is not.
#[test]
fn a_button_that_does_not_say_play_is_not_pressed() {
    stage::run(
        "hands::player::tests::sure::a_button_that_does_not_say_play_is_not_pressed",
        || {
            for name in [
                "Try_It_Free",
                "Get_3_Months_Free",
                "無料で始める",
                "Subscribe",
                "Pause",
                "Play_Next",
            ] {
                let app = stage::App::player(&[&format!("button={name}")]);
                lists(&app);
                assert_eq!(does(&app, Order::Open(1)), Ok(Said::Done));
                app.said();
                let said = does(&app, Order::PlayPage);
                assert_eq!(deeds(&app), [""; 0], "{name} was pressed");
                assert!(!matches!(said, Ok(Said::Done)), "{name}: {said:?}");
            }
            // One that says it in another language, and one with no name.
            for name in ["再生", "تشغيل", "\u{E768}"] {
                let app = stage::App::player(&[&format!("button={name}")]);
                lists(&app);
                assert_eq!(does(&app, Order::Open(1)), Ok(Said::Done));
                assert_eq!(does(&app, Order::PlayPage), Ok(Said::Done), "{name}");
                follows(&app, "playing Quiet Engine");
            }
        },
    )
}
/// A switch in the menu of the song is the one for favorites only where it
/// says so.
#[test]
fn a_switch_that_is_not_known_is_left_alone() {
    stage::run(
        "hands::player::tests::sure::a_switch_that_is_not_known_is_left_alone",
        || {
            let love = || Order::Turn(Turn::Favourite(true));
            let app = stage::App::player(&["love=Suggest_Less"]);
            app.said();
            assert_eq!(does(&app, love()), Ok(Said::Lost(Lost::Entry)));
            assert_eq!(deeds(&app), [""; 0]);
            // Beside one that is known it stays as it is.
            let app = stage::App::player(&["less"]);
            app.said();
            let back = Turn::Favourite(false);
            assert_eq!(does(&app, love()), Ok(Said::Turned { back, at: None }));
            assert_eq!(deeds(&app), ["favourite True"]);
        },
    )
}
/// The next song begins while the menu is open. It gets nothing that was for
/// the one before.
#[test]
fn a_song_that_plays_no_more_gets_nothing() {
    stage::run(
        "hands::player::tests::sure::a_song_that_plays_no_more_gets_nothing",
        || {
            let app = stage::App::player(&[]);
            let of = App {
                window: app.window,
                pid: app.pid,
            };
            lists(&app);
            app.said();
            // How often it was asked, and the words of the bar with it.
            for right in [0, 1] {
                for order in [
                    Order::Turn(Turn::Favourite(true)),
                    Order::Add {
                        row: None,
                        list: "K-Pop".into(),
                    },
                ] {
                    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                    let times = asked.clone();
                    let still: Still = Arc::new(move |bar| {
                        assert!(bar.contains(&"Quiet Engine".to_owned()), "{bar:?}");
                        times.fetch_add(1, Ordering::SeqCst) < right
                    });
                    let said = play(of, parts(), order, &Terms::free(), &still);
                    assert_eq!(said, Ok(Said::Lost(Lost::Song)));
                    assert_eq!(asked.load(Ordering::SeqCst), right + 1);
                }
            }
            let said = app.said();
            let menus = |what: &str| said.iter().filter(|s| *s == what).count();
            // And of the first two no menu was opened at all.
            assert_eq!((menus("menu open"), menus("menu closed")), (2, 2));
            assert_eq!(said.len(), 4, "{said:?}");
        },
    )
}
#[test]
fn a_playlist_menu_dismissed_before_the_last_press_is_left_alone() {
    stage::run(
        "hands::player::tests::sure::a_playlist_menu_dismissed_before_the_last_press_is_left_alone",
        || {
            let app = stage::App::player(&["shelf"]);
            let of = App {
                window: app.window,
                pid: app.pid,
            };
            lists(&app);
            app.said();
            // On the second song check the playlist has already been found.
            // Close just the stand-in's popup, on the private test desktop.
            let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let times = asked.clone();
            let still: Still = Arc::new(move |_| {
                if times.fetch_add(1, Ordering::SeqCst) == 1 {
                    let popup = work::windows_of(of.pid)
                        .into_iter()
                        .map(|w| HWND(w as _))
                        .find(|w| class(*w) == POPUP)
                        .unwrap();
                    unsafe {
                        let input =
                            FindWindowExW(Some(popup), None, w!("InputSiteWindowClass"), None)
                                .unwrap();
                        let sent = SendMessageTimeoutW(
                            input,
                            WM_KEYDOWN,
                            WPARAM(VK_ESCAPE.0 as usize),
                            LPARAM(0x0001_0001),
                            SMTO_ABORTIFHUNG,
                            2000,
                            None,
                        );
                        assert_ne!(sent.0, 0);
                    }
                }
                true
            });
            let order = Order::Add {
                row: None,
                list: "K-Pop".into(),
            };
            let said = play(of, parts(), order, &Terms::free(), &still);
            assert_eq!(asked.load(Ordering::SeqCst), 2);
            // WPF reports Closed only once the fade has finished. Read each
            // line in order so an intervening command cannot be skipped.
            for line in ["menu open", "menu closed"] {
                assert_eq!(app.hears("", Duration::from_secs(3)).as_deref(), Some(line));
            }
            assert!(deeds(&app).is_empty());
            assert_eq!(said, Err(Why::Taken));
        },
    )
}
#[test]
fn a_menu_that_comes_after_all_is_closed() {
    stage::run(
        "hands::player::tests::sure::a_menu_that_comes_after_all_is_closed",
        || {
            // Stopped while it is on its way.
            let app = stage::App::player(&["menulate=1200"]);
            lists(&app);
            app.said();
            let add = || Order::Add {
                row: None,
                list: "K-Pop".into(),
            };
            let said = stopped_after(&app, 500, add());
            assert_eq!(said, Ok(Said::Stopped { back: None }));
            no_menu_is_left(&app);
            // It took too long.
            let app = stage::App::player(&["menulate=3600"]);
            let found = search(&app, "blue harbour", "Blue Harbour");
            app.said();
            let song = at(&found, &HARBOUR);
            assert_eq!(does(&app, Order::Play(song)), Ok(Said::Lost(Lost::Menu)));
            no_menu_is_left(&app);
            // Stopped with the menu open, and the playlists still to come.
            let app = stage::App::player(&["slow=2500"]);
            lists(&app);
            app.said();
            let said = stopped_after(&app, 1500, add());
            assert_eq!(said, Ok(Said::Stopped { back: None }));
            no_menu_is_left(&app);
        },
    )
}
/// Nothing found is another thing than nobody there to ask.
#[test]
fn a_player_that_is_gone_or_stuck_is_told_as_that() {
    stage::run(
        "hands::player::tests::sure::a_player_that_is_gone_or_stuck_is_told_as_that",
        || {
            let words = || Order::Search {
                words: "blue harbour".into(),
                title: "Blue Harbour".into(),
            };
            let app = stage::App::player(&["die=search"]);
            assert_eq!(does(&app, words()), Err(Why::Gone));
            let app = stage::App::player(&["hang=search"]);
            assert_eq!(does(&app, words()), Err(Why::Hangs));
            let app = stage::App::player(&["hang=menu"]);
            let found = search(&app, "blue harbour", "Blue Harbour");
            let song = at(&found, &HARBOUR);
            assert_eq!(does(&app, Order::Play(song)), Err(Why::Hangs));
            // It was pressed by then, and that is known. What came of it is
            // asked next.
            for (how, why) in [("die=add", Why::Gone), ("hang=add", Why::Hangs)] {
                let app = stage::App::player(&[how]);
                lists(&app);
                let add = Order::Add {
                    row: None,
                    list: "Gym".into(),
                };
                assert_eq!(does(&app, add), Ok(Said::Done), "{how}");
                assert_eq!(does(&app, Order::Open(0)), Err(why), "{how}");
            }
        },
    )
}
/// As Apple Music has it in these languages, with the names that Ask knows.
#[test]
fn a_song_is_played_in_languages_that_write_otherwise() {
    stage::run(
        "hands::player::tests::sure::a_song_is_played_in_languages_that_write_otherwise",
        || {
            for says in ["「{}」を再生", "تشغيل_«{}»", "Speel_‘{}’_af"] {
                let app = stage::App::player(&[&format!("says={says}")]);
                let found = search(&app, "blue harbour", "Blue Harbour");
                let song = at(&found, &HARBOUR);
                app.said();
                let mut said = with_the_list(&app, Order::Play(song));
                // On one slow core a menu can take longer than Sable waits
                // for it. That is told rightly, and this is about the words.
                if matches!(said, Err(Why::Hangs) | Ok(Said::Lost(Lost::Menu))) {
                    println!("{says}: {said:?}, once more");
                    said = with_the_list(&app, Order::Play(song))
                }
                assert_eq!(said, Ok(Said::Done), "{says}");
                follows(&app, "playing Blue Harbour | The Lanterns");
            }
        },
    )
}
/// "Play" and "Add to Playlist" in the languages Windows and the players come
/// in: known as that, and free by the one list.
#[test]
fn play_and_add_are_known_in_every_language() {
    let known = ["Blue Harbour".to_owned(), "The Lanterns".to_owned()];
    for (language, play, add) in LANGUAGES {
        let play = play.replace("{}", "Blue Harbour");
        assert!(plays(&play, &known), "{language}: {play}");
        let rest = without(&play, &known);
        // There the word means to start and to turn on as well, and the list
        // is for every app. Beside the title of a song it is known.
        let more = ["ar", "he"].contains(language);
        assert_eq!(hurts_nobody(&rest), !more, "{language}: {rest}");
        assert!(hurts_nobody(add), "{language}: {add}");
        assert!(says::add(add) && !plays(add, &known), "{language}: {add}");
    }
    for name in ["Add", "Lisää", "Add to Cart", "Speel", "Play for $4.99"] {
        assert!(!says::add(name), "{name}");
        assert!(name == "Speel" || !hurts_nobody(name), "{name}");
    }
    let mut all: Vec<_> = LANGUAGES.iter().map(|l| l.0).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), LANGUAGES.len());
}
const LANGUAGES: &[(&str, &str, &str)] = &[
    ("ar", "تشغيل «{}»", "إضافة إلى قائمة تشغيل"),
    ("bg", "Пускане на „{}“", "Добавяне към плейлист"),
    ("ca", "Reproduir “{}”", "Afegir a una llista de reproducció"),
    ("cs", "Přehrát „{}“", "Přidat do playlistu"),
    ("da", "Afspil “{}”", "Føj til playliste"),
    ("de", "„{}“ wiedergeben", "Zur Playlist hinzufügen"),
    ("el", "Αναπαραγωγή «{}»", "Προσθήκη σε λίστα αναπαραγωγής"),
    ("en", "Play “{}”", "Add to Playlist"),
    ("es", "Reproducir “{}”", "Agregar a playlist"),
    ("fi", "Toista ”{}”", "Lisää soittolistaan"),
    ("fr", "Lire « {} »", "Ajouter à une playlist"),
    ("he", "הפעל את ״{}״", "הוסף לפלייליסט"),
    ("hi", "“{}” चलाएँ", "प्लेलिस्ट में जोड़ें"),
    ("hr", "Reproduciraj „{}”", "Dodaj na playlistu"),
    ("hu", "„{}” lejátszása", "Hozzáadás lejátszási listához"),
    ("id", "Putar “{}”", "Tambah ke Daftar Putar"),
    ("it", "Riproduci “{}”", "Aggiungi alla playlist"),
    ("ja", "“{}”を再生", "プレイリストに追加"),
    ("ko", "‘{}’ 재생", "플레이리스트에 추가"),
    ("ms", "Mainkan “{}”", "Tambah ke Senarai Main"),
    ("nb", "Spill av «{}»", "Legg til i spilleliste"),
    ("nl", "Speel ‘{}’ af", "Voeg toe aan afspeellijst"),
    ("pl", "Odtwórz „{}”", "Dodaj do playlisty"),
    ("pt", "Reproduzir “{}”", "Adicionar à playlist"),
    ("ro", "Redă „{}”", "Adaugă în playlist"),
    ("ru", "Воспроизвести «{}»", "Добавить в плейлист"),
    ("sk", "Prehrať „{}“", "Pridať do playlistu"),
    ("sv", "Spela upp ”{}”", "Lägg till i spellista"),
    ("th", "เล่น “{}”", "เพิ่มไปยังเพลย์ลิสต์"),
    ("tr", "“{}” Çal", "Çalma Listesine Ekle"),
    ("uk", "Відтворити «{}»", "Додати в список відтворення"),
    ("vi", "Phát “{}”", "Thêm vào playlist"),
    ("zh", "播放“{}”", "添加到歌单"),
];
/// The songs of the first playlist, and whether that is all of it. Others may
/// be building beside a test, and this is not about the time: where that was
/// over it is read once more.
fn read_all(app: &stage::App) -> (Vec<Row>, bool) {
    lists(app);
    assert_eq!(does(app, Order::Open(0)), Ok(Said::Done));
    let read = || {
        let start = Instant::now();
        match does(app, songs_for(15)) {
            Ok(Said::Rows { rows, whole, .. }) => (rows, whole, start.elapsed().as_secs() >= 15),
            other => panic!("{other:?}"),
        }
    };
    let mut all = (0..3).map(|_| read());
    let (rows, whole, _) = all.find(|(_, _, late)| !late).expect("too busy");
    (rows, whole)
}
/// A row that only has a button, as one to add songs with is. No song is
/// missing there.
#[test]
fn a_row_without_words_is_no_gap() {
    stage::run(
        "hands::player::tests::sure::a_row_without_words_is_no_gap",
        || {
            for args in [&["songs=5", "blank"][..], &["songs=60", "blank"]] {
                let (rows, whole) = read_all(&stage::App::player(args));
                assert!(whole, "{args:?}: {} rows", rows.len());
                assert!(rows.last().unwrap().title().starts_with("Song 0"));
            }
        },
    )
}
/// Every song of it once and in its order, also where the player only gets
/// the next ones when somebody has come to the end.
#[test]
fn a_list_is_read_for_as_long_as_songs_come() {
    stage::run(
        "hands::player::tests::sure::a_list_is_read_for_as_long_as_songs_come",
        || {
            for args in [&["songs=120", "grows=40"][..], &["songs=90"]] {
                let (rows, whole) = read_all(&stage::App::player(args));
                let titles: Vec<&str> = rows[1..].iter().map(Row::title).collect();
                let all: Vec<String> = (1..=titles.len()).map(|i| format!("Song {i:03}")).collect();
                assert_eq!(titles, all, "{args:?}");
                assert!(
                    whole && args[0] == format!("songs={}", all.len()),
                    "{args:?}"
                );
            }
        },
    )
}
/// The same words are searched again, over the page that Sable has opened
/// meanwhile. That page is not what was found, however long the search takes.
#[test]
fn the_page_of_sable_is_never_a_result() {
    stage::run(
        "hands::player::tests::sure::the_page_of_sable_is_never_a_result",
        || {
            let app = stage::App::player(&["songs=30", "find=2800"]);
            let ferries = || search(&app, "night ferries the lanterns", "Night Ferries");
            let found = ferries();
            lists(&app);
            assert_eq!(does(&app, Order::Open(0)), Ok(Said::Done));
            assert_eq!(ferries(), found);
            // The results of that search are results as they were.
            assert_eq!(ferries(), found);
        },
    )
}
/// The page that was open before one request is not gone back to by another.
#[test]
fn the_page_of_before_is_that_of_the_same_request() {
    stage::run(
        "hands::player::tests::sure::the_page_of_before_is_that_of_the_same_request",
        || {
            let app = stage::App::player(&[]);
            // The first request leaves its page to the person.
            lists(&app);
            assert_eq!(does(&app, Order::Open(1)), Ok(Said::Done));
            lists(&app);
            assert_eq!(does(&app, Order::Open(2)), Ok(Said::Done));
            // The next one comes from there, and goes back there.
            does(&app, Order::Look).unwrap();
            lists(&app);
            assert_eq!(does(&app, Order::Open(0)), Ok(Said::Done));
            app.said();
            assert_eq!(does(&app, Order::Home), Ok(Said::Done));
            follows(&app, "shows Roadtrip 2024");
        },
    )
}
