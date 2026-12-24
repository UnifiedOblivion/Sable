//! What the review of the players has found, each as something that must never
//! happen again: the wrong song in somebody's list, a song in it twice, a
//! sentence that says more than was seen. Nothing that was added can be taken
//! out again, so in doubt the person is asked.
use super::*;
use platform_win::preferences::Consent;

fn at(player: &str, title: &str, by: &str, state: Plays) -> Playing {
    Playing {
        player: player.into(),
        title: title.into(),
        artist: by.into(),
        state,
        ..Default::default()
    }
}
/// One act, with Apple's search allowed.
fn acted(stand: &Stand, act: Act) -> Worked {
    let here = Here {
        lookup: true,
        ..inside::inside_of(stand)
    };
    work::work(&here, &act)
}
fn titles(stand: &Stand, list: usize) -> Vec<String> {
    let room = stand.room();
    let rows = room.juke.lists[list].1.iter();
    rows.map(|r| r.title().to_owned()).collect()
}
fn added(stand: &Stand) -> bool {
    stand.log().iter().any(|l| l.starts_with("add"))
}
fn confirm(came: &Outcome) -> (&str, u64) {
    match came {
        Outcome::Confirm { asks, held, .. } => (asks, *held),
        other => panic!("no question: {other:?}"),
    }
}
fn answer(app: &mut App, came: &Outcome, yes: bool) -> Outcome {
    let (_, held) = confirm(came);
    one(app, |app, to| app.held(held, yes, Stop::default(), to))
}

/// 1. A list that was read in part, or not at all.
#[test]
fn what_was_not_read_is_not_missing() {
    let _com = events::Apartment::enter();
    for unread in [false, true] {
        let stand = music();
        {
            let mut room = stand.room();
            let mut songs: Vec<Row> = (0..900).map(|i| row(&format!("No {i}"), "Anna")).collect();
            songs[500] = row("Blue Harbour", "The Lanterns");
            room.juke.lists[0].1 = songs;
            room.juke.part = Some(if unread { 0 } else { 300 });
        }
        let blue = at(APPLE, "Blue Harbour", "The Lanterns", Plays::Paused);
        stand.room().others.push(blue);
        let mut app = shell(&stand);
        for what in [song("blue harbour"), Music::This] {
            let add = || wish(what.clone(), into("gym"));
            let came = ask(&mut app, &[add()]).remove(0);
            let (asks, _) = confirm(&came);
            for part in ["“Blue Harbour” by The Lanterns", "“Gym 2025”"] {
                assert!(asks.contains(part), "{asks}");
            }
            assert!(!added(&stand), "nothing before the answer");
            assert_eq!(answer(&mut app, &came, false), Outcome::Stopped);
            assert!(!added(&stand), "nor after a no");
        }
        // A yes puts in exactly this one. Where the list opens it is seen at
        // its end, and else nobody says that it is there.
        let came = ask(&mut app, &[wish(song("blue harbour"), into("gym"))]).remove(0);
        let came = answer(&mut app, &came, true);
        match unread {
            true => assert!(matches!(came, Outcome::Unseen { .. }), "{came:?}"),
            false => assert!(is_done(&came), "{came:?}"),
        }
        let there = titles(&stand, 0);
        assert_eq!(there.iter().filter(|t| *t == "Blue Harbour").count(), 2);
        assert_eq!(there.last().unwrap(), "Blue Harbour");
        app.bar.writable = false;
    }
    // At its end it is seen, however long the list is.
    let stand = music();
    {
        let mut room = stand.room();
        let mut songs: Vec<Row> = (0..900).map(|i| row(&format!("No {i}"), "Anna")).collect();
        songs.push(row("Blue Harbour", "The Lanterns"));
        room.juke.lists[0].1 = songs;
        room.juke.part = Some(300);
    }
    let came = acted(&stand, wish(song("blue harbour"), into("gym")));
    assert!(matches!(came.outcome, Outcome::Already { .. }));
}
/// 2. The song goes on to the next while its list is read.
#[test]
fn this_song_is_the_one_that_was_meant() {
    let _com = events::Apartment::enter();
    let stand = music();
    let blue = at(APPLE, "Blue Harbour", "The Lanterns", Plays::Playing);
    stand.room().others.push(blue);
    stand.room().juke.next = Some(row("Quiet Engine", "Ada Quill"));
    let came = acted(&stand, wish(Music::This, into("gym")));
    assert_eq!(titles(&stand, 0), ["Old One"], "{:?}", came.outcome);
    let told = says(&came.outcome);
    assert!(matches!(came.outcome, Outcome::Not { .. }), "{told}");
    assert!(told.contains("“Quiet Engine” by Ada Quill"), "{told}");
    // The bar has the next one before Windows is told of it. A mark is for
    // one song as well.
    let love = Act::Media {
        player: name("Apple Music"),
        key: Key::Favourite(true),
    };
    for act in [wish(Music::This, into("gym")), love] {
        let stand = music();
        let blue = at(APPLE, "Blue Harbour", "The Lanterns", Plays::Playing);
        stand.room().others.push(blue);
        stand.room().juke.closed = true;
        stand.room().juke.bar = Some("Quiet Engine".into());
        let came = acted(&stand, act);
        assert!(stand.log().is_empty(), "{:?}", came.outcome);
        let told = says(&came.outcome);
        assert!(matches!(came.outcome, Outcome::Not { .. }), "{told}");
        assert!(told.starts_with("Another song is playing now"), "{told}");
        assert!(told.contains("“Blue Harbour”"), "{told}");
    }
}
/// The same where a question lies between: "this" is the song of before it.
#[test]
fn this_song_stays_the_same_over_a_question() {
    let _com = events::Apartment::enter();
    let stand = music();
    let blue = at(APPLE, "Blue Harbour", "The Lanterns", Plays::Playing);
    stand.room().others.push(blue);
    stand.room().juke.lists.push(("Gym 2024".into(), vec![]));
    let results = stand.room().juke.finds[0].1.clone();
    stand
        .room()
        .juke
        .finds
        .push(("Blue Harbour The Lanterns", results));
    let mut app = shell(&stand);
    let act = wish(Music::This, into("gym"));
    let came = ask(&mut app, std::slice::from_ref(&act)).remove(0);
    assert_eq!(asked(&came), ["Gym 2025", "Gym 2024"]);
    stand.room().others[0] = at(APPLE, "Quiet Engine", "Ada Quill", Plays::Playing);
    let act = task::choose(act, "Gym 2024".into());
    let came = one(&mut app, |app, to| app.act(act, Stop::default(), to));
    assert!(is_done(&came), "{came:?}");
    assert_eq!(titles(&stand, 3), ["Blue Harbour"]);
    app.bar.writable = false;
}
/// 3. What is heard is "this", and not what rests in the player with the list.
#[test]
fn this_song_is_what_is_heard() {
    let _com = events::Apartment::enter();
    let old = || at(APPLE, "Old And Paused", "Anna", Plays::Paused);
    for named in [None, name("Apple Music")] {
        let stand = music();
        stand.room().others.push(old());
        let heard = at("Chrome", "What Is Heard", "Kito", Plays::Playing);
        stand.room().others.push(heard);
        let act = Act::Music {
            player: named,
            what: Music::This,
            then: into("gym"),
        };
        let came = acted(&stand, act).outcome;
        assert_eq!(titles(&stand, 0), ["Old One"], "{came:?}");
        let says = says(&came);
        assert!(
            says.contains("Chrome") && says.contains("Apple Music"),
            "{says}"
        );
        // By its name it can be added all the same.
        assert!(says.contains("Say the song’s name"), "{says}");
    }
    // Something is heard that shows Windows no song: they say whether it is
    // the one that rests.
    let stand = music();
    stand.room().others.push(old());
    let mut app = shell(&stand);
    let came = ask(&mut app, &[wish(Music::This, into("gym"))]).remove(0);
    let (asks, _) = confirm(&came);
    for part in [
        "“Old And Paused” by Anna",
        "paused in Apple Music",
        "“Gym 2025”",
    ] {
        assert!(asks.contains(part), "{asks}");
    }
    assert!(!added(&stand));
    assert!(is_done(&answer(&mut app, &came, true)));
    assert_eq!(titles(&stand, 0), ["Old One", "Old And Paused"]);
    app.bar.writable = false;
    // Nothing else plays.
    let stand = music();
    stand.room().others.push(old());
    stand.room().silent = true;
    assert!(is_done(
        &acted(&stand, wish(Music::This, into("gym"))).outcome
    ));
    assert_eq!(titles(&stand, 0), ["Old One", "Old And Paused"]);
}
/// Of playlists that were not all read, one that is not the very one can have
/// a better one below it.
#[test]
fn a_list_among_unread_ones_is_asked_about() {
    let _com = events::Apartment::enter();
    let stand = music();
    stand.room().juke.many = true;
    let came = acted(&stand, wish(song("blue harbour"), into("gym")));
    assert_eq!(asked(&came.outcome), ["Gym 2025"]);
    let came = acted(&stand, wish(song("blue harbour"), into("polka")));
    let none = "Couldn’t read all playlists in Apple Music, and didn’t find “polka”";
    assert_eq!(says(&came.outcome), none);
    assert!(!added(&stand));
    let came = acted(&stand, wish(song("blue harbour"), into("road trip")));
    assert!(is_done(&came.outcome), "{:?}", came.outcome);
}
/// 4. A list that is not quite the one, and a song that is not quite it.
#[test]
fn a_name_that_is_not_quite_it_is_asked_about() {
    let _com = events::Apartment::enter();
    for (there, said) in [
        ("Summer 2025", "summer 2024"),
        ("Lovers Rock", "rock"),
        ("Night Drive (Old)", "nite drive"),
    ] {
        let stand = music();
        stand.room().juke.lists = vec![(there.to_owned(), vec![row("Old One", "Anna")])];
        let came = acted(&stand, wish(song("blue harbour"), into(said)));
        assert!(!added(&stand), "{said}: {:?}", came.outcome);
        assert_eq!(asked(&came.outcome), [there], "{said}");
    }
    // "Already in it" is said of the very song and of no other.
    for (there, said) in [
        ("Hello Goodbye", "hello"),
        ("Stay With Me", "stay"),
        ("Shine (Parts 1-5)", "shine parts 6 to 9"),
        ("Blue Harbour (Live)", "blue harbour"),
        ("Blue Harbour (Tara’s Version)", "blue harbour"),
    ] {
        let stand = music();
        stand.room().juke.lists[0]
            .1
            .push(row(there, "The Lanterns"));
        let came = acted(&stand, wish(song(said), into("gym"))).outcome;
        assert!(!matches!(came, Outcome::Already { .. }), "{said}: {came:?}");
    }
    // One song of that name by somebody else stands far down. Played, the
    // first is what most people mean. Added, the person is asked.
    let stand = music();
    let mut rows = vec![row("Paper Moon", "Ada Quill")];
    rows.extend((0..5).map(|i| row(&format!("Other {i}"), "Anna")));
    rows.push(row("Paper Moon", "The Cover Band"));
    stand.room().juke.finds = vec![("paper moon", rows)];
    let came = acted(&stand, wish(song("paper moon"), into("gym")));
    let both = ["Paper Moon · Ada Quill", "Paper Moon · The Cover Band"];
    assert_eq!(asked(&came.outcome), both);
    let came = acted(&stand, wish(song("paper moon"), Then::Play));
    assert!(is_done(&came.outcome), "{:?}", came.outcome);
}
/// 5. An album is no song.
#[test]
fn an_album_does_not_go_in_for_a_song() {
    let _com = events::Apartment::enter();
    let stand = music();
    let album = vec![card("Night Trains", "The Lanterns")];
    stand.room().juke.finds = vec![("night trains", album)];
    for then in [into("gym"), Then::Play] {
        let came = acted(&stand, wish(song("night trains"), then)).outcome;
        assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
        let log = stand.log();
        assert!(!log
            .iter()
            .any(|l| l.starts_with("add") || l.starts_with("play")));
    }
}
/// 8. What is said is what was seen.
#[test]
fn a_list_plays_when_a_song_of_it_does() {
    let _com = events::Apartment::enter();
    let stand = music();
    let before = at(APPLE, "The Song Before", "Anna", Plays::Playing);
    stand.room().others.push(before);
    stand.room().juke.silent = true;
    let other = stand.clone();
    let moves = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        other.room().others[0].title = "The Next Of The Old Queue".into()
    });
    let came = acted(&stand, wish(list("gym 2025"), Then::Play)).outcome;
    moves.join().unwrap();
    assert!(matches!(came, Outcome::Unseen { .. }), "{came:?}");
}
#[test]
fn a_player_that_closes_or_hangs_after_the_press_is_told_so() {
    let _com = events::Apartment::enter();
    for (why, word) in [(hands::Why::Gone, "closed"), (hands::Why::Hangs, "respond")] {
        let stand = music();
        let blue = at(APPLE, "Blue Harbour", "The Lanterns", Plays::Playing);
        stand.room().others.push(blue);
        // Once the song was added.
        stand.room().juke.after = Some(why);
        let came = acted(&stand, wish(Music::This, into("gym"))).outcome;
        assert!(matches!(came, Outcome::Unseen { .. }), "{came:?}");
        let says = says(&came);
        assert!(
            says.contains(word) && says.contains("“Blue Harbour”"),
            "{says}"
        );
        assert!(!says.contains("Added"), "{says}");
    }
}
/// 9. A stop after the press, with another player paused for it.
#[test]
fn a_stop_leaves_a_way_back_for_what_was_paused() {
    let _com = events::Apartment::enter();
    let stand = music();
    spotify(&stand, Some(Plays::Playing));
    stand.room().juke.silent = true;
    let here = inside::inside_of(&stand);
    let (stop, seen) = (here.stop.clone(), stand.clone());
    let act = Act::Music {
        player: name("Apple Music"),
        what: song("blue harbour"),
        then: Then::Play,
    };
    let end = std::thread::spawn(move || {
        while !seen.room().log.iter().any(|l| l.starts_with("play 1")) {
            std::thread::sleep(Duration::from_millis(5))
        }
        stop.stop()
    });
    let came = work::work(&here, &act);
    end.join().unwrap();
    assert_eq!(came.outcome, Outcome::Stopped);
    let state = || stand.room().playing.as_ref().unwrap().state;
    assert_eq!(state(), Plays::Paused);
    assert!(
        came.left.as_ref().is_some_and(|l| l.contains("Spotify")),
        "{:?}",
        came.left
    );
    let Some(Way::All(mut ways)) = came.back else {
        panic!("no way back")
    };
    let Some(Way::Player(back)) = ways.pop() else {
        panic!("no player to go back to")
    };
    sounds::player_back(&inside::inside_of(&stand), &back);
    assert_eq!(state(), Plays::Playing);
    // Stopped before anything was pressed, it goes on by itself.
    let here = inside::inside_of(&stand);
    stand.room().juke.stops = Some(here.stop.clone());
    let came = work::work(&here, &act);
    assert_eq!(came.outcome, Outcome::Stopped);
    assert_eq!(state(), Plays::Playing);
}
/// 10. What somebody calls their own list is nobody's business.
#[test]
fn the_name_of_a_playlist_never_goes_to_apple() {
    let _com = events::Apartment::enter();
    for what in [
        list("therapy"),
        list("Marta and me 2019"),
        Music::Words("my therapy playlist".into()),
    ] {
        for then in [Then::Play, Then::Show] {
            let stand = music();
            acted(&stand, wish(what.clone(), then));
            let log = stand.log();
            assert!(!log.iter().any(|l| l.contains("Apple")), "{log:?}");
        }
    }
}
/// What was done names Apple where words went there, and only there.
#[test]
fn the_list_of_what_was_done_names_apple() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    app.screens[app.notch_at].connected = true;
    app.screens[app.notch_at].notch_surface_mut().shown = true;
    let mut did = |act: Act| {
        app.ask_opens();
        app.act(act, Stop::default(), To::Notch);
        let end = Instant::now() + Duration::from_secs(10);
        while !app.acts.under_way.is_empty() {
            assert!(Instant::now() < end, "no end");
            app.finish_acts();
            std::thread::sleep(Duration::from_millis(2))
        }
        let record = app.deeds.records[0].clone();
        assert_eq!(record.sent, crate::steps::Sent::Nothing);
        (record.says, record.apple)
    };
    let (told, apple) = did(wish(song("nothing like it"), Then::Play));
    assert!(told.starts_with("Couldn’t find") && apple, "{told}");
    let (told, apple) = did(wish(song("blue harbour"), Then::Play));
    assert!(told.starts_with("Playing") && !apple, "{told}");
    let (told, apple) = did(wish(list("therapy"), Then::Play));
    assert!(told.starts_with("Couldn’t find") && !apple, "{told}");
    app.bar.writable = false;
}
/// "Work inside apps: Off" is said of all apps, and holds for players.
#[test]
fn work_inside_apps_can_be_off() {
    let _com = events::Apartment::enter();
    let stand = music();
    spotify(&stand, None);
    let blue = at(APPLE, "Blue Harbour", "The Lanterns", Plays::Paused);
    stand.room().others.push(blue);
    stand.room().juke.closed = true;
    let mut app = shell(&stand);
    app.bar.prefs.ask_inside_apps = Consent::Refused;
    let of = |player: &str, what, then| Act::Music {
        player: name(player),
        what,
        then,
    };
    for act in [
        of("Apple Music", song("blue harbour"), Then::Play),
        of("Apple Music", list("gym"), Then::Show),
        of("Apple Music", Music::This, into("gym")),
        Act::Media {
            player: name("Apple Music"),
            key: Key::Shuffle(true),
        },
    ] {
        let came = ask(&mut app, &[act]).remove(0);
        let log = stand.log();
        assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
        assert!(says(&came).contains("Work inside apps"), "{came:?}");
        assert!(!log.iter().any(|l| l.ends_with(" in 3")), "{log:?}");
    }
    // A link is no window, and what stands there is not read.
    let came = ask(&mut app, &[of("Spotify", song("blue harbour"), Then::Play)]).remove(0);
    assert!(says(&came).contains("Work inside apps"), "{came:?}");
    let link = "show spotify:search:blue%20harbour";
    assert_eq!(stand.log(), [link, "forward 2"]);
    // Nobody was asked about it yet, and nothing of the window goes away.
    app.bar.prefs.ask_inside_apps = Consent::Unasked;
    let came = ask(
        &mut app,
        &[of("Apple Music", song("blue harbour"), Then::Play)],
    )
    .remove(0);
    assert!(is_done(&came), "{came:?}");
    app.bar.writable = false;
}
/// What needs no window goes on with that: a site, and a link of Apple's.
#[test]
fn a_site_and_a_link_need_no_window() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut tidal = stand.room().apps.last().unwrap().clone();
    tidal.id = "TIDAL".into();
    tidal.name = "TIDAL".into();
    tidal.aumid = String::new();
    tidal.target = r"C:\Apps\TIDAL.exe".into();
    tidal.executable = r"c:\apps\tidal.exe".into();
    tidal.windows = vec![(8, 7)];
    stand.room().apps.push(tidal);
    let mut app = shell(&stand);
    app.bar.prefs.ask_inside_apps = Consent::Refused;
    app.bar.prefs.ask_song_search = true;
    let of = |player: &str, what, then| Act::Music {
        player: name(player),
        what,
        then,
    };
    let words = || Music::Words("blue harbour".into());
    let site = "open https://listen.tidal.com/search?q=blue%20harbour";
    for (what, then) in [
        (song("blue harbour"), Then::Play),
        (song("blue harbour"), Then::Show),
        (words(), Then::Play),
        (words(), Then::Show),
    ] {
        let shows = then == Then::Show;
        let came = ask(&mut app, &[of("TIDAL", what, then)]).remove(0);
        assert_eq!(stand.log(), [site], "{came:?}");
        let says = says(&came);
        assert!(
            says.contains("Showing results for “blue harbour”"),
            "{says}"
        );
        assert!(is_done(&came) == shows, "{came:?}");
        assert!(says.contains("Work inside apps") != shows, "{says}");
    }
    // By the link that Apple's search has for it.
    let link = "musics://music.apple.com/us/album/1";
    stand.room().juke.apple = vec![Known {
        title: "Blue Harbour".into(),
        by: "The Lanterns".into(),
        link: link.into(),
    }];
    for what in [words(), song("blue harbour")] {
        let came = ask(&mut app, &[of("Apple Music", what, Then::Show)]).remove(0);
        assert!(says(&came).contains("“Blue Harbour” by The Lanterns"));
        let log = stand.log();
        assert_eq!(log[1], format!("show {link}"), "{log:?}");
    }
    // It knows none, and there is the site as well.
    stand.room().juke.apple.clear();
    let came = ask(&mut app, &[of("Apple Music", words(), Then::Show)]).remove(0);
    let log = stand.log();
    let site = "open https://music.apple.com/search?term=blue%20harbour";
    assert_eq!(log[1..], [site], "{came:?}");
    // What somebody calls a list of theirs goes nowhere.
    for what in [Music::Words("my gym playlist".into()), list("gym")] {
        let came = ask(&mut app, &[of("Apple Music", what, Then::Show)]).remove(0);
        assert!(says(&came).contains("Work inside apps"), "{came:?}");
        // Its window is there to be seen, and that is all.
        assert_eq!(stand.log(), ["forward 3"]);
    }
    app.bar.writable = false;
}

// ---- What the second review has found ----

/// To play it, what sounds the same is it. What goes into a list has to have
/// the same words, and so has the list.
#[test]
fn to_add_the_sound_is_never_enough() {
    let _com = events::Apartment::enter();
    let with = |said: &'static str, there: &str, by: &str| {
        let stand = music();
        stand.room().juke.finds = vec![(said, vec![row(there, by)])];
        stand
    };
    for (said, there, played) in [
        ("blew harbour", "Blue Harbour", true),
        ("nite drive", "Night Drive", true),
        ("a song for you", "For You", false),
        ("the way i feel", "The Way I Fell", false),
        ("golden hour", "Golden Hour (Radio Edit)", true),
    ] {
        let stand = with(said, there, "Nora K");
        let came = acted(&stand, wish(song(said), into("road trip"))).outcome;
        assert!(!added(&stand), "{said}: {came:?}");
        let came = acted(&stand, wish(song(said), Then::Play)).outcome;
        assert_eq!(is_done(&came), played, "{said}: {came:?}");
    }
    // The person can still say yes to it.
    let stand = with("blew harbour", "Blue Harbour", "Nora K");
    let came = acted(&stand, wish(song("blew harbour"), into("road trip")));
    assert_eq!(asked(&came.outcome), ["Blue Harbour · Nora K"]);
    let came = acted(&stand, wish(song("blew harbour"), into("rode trip")));
    assert_eq!(asked(&came.outcome), ["Road Trip"]);
    let came = acted(&stand, wish(list("rode trip"), Then::Play));
    assert!(is_done(&came.outcome), "{:?}", came.outcome);
    let by = |by: &str| Music::Song {
        title: "august".into(),
        by: name(by),
    };
    for then in [into("road trip"), Then::Play] {
        let words = "august rain";
        let stand = with(words, "August", "Earth, Wind & Rain");
        let came = acted(&stand, wish(by("rain"), then)).outcome;
        assert_eq!(asked(&came), ["August · Earth, Wind & Rain"]);
    }
    // What changes nothing of the words.
    for (said, there) in [
        ("the river knows", "River Knows"),
        ("river knows", "The River Knows"),
        ("running home", "Runnin’ Home"),
        ("favorite color", "Favourite Colour"),
        ("черный ворон", "Чёрный ворон"),
        ("tango number five", "Tango No. 5"),
        ("ten thousand miles", "10,000 Miles"),
        ("mister moonlight", "Mr. Moonlight"),
        ("okay", "OK"),
    ] {
        let stand = with(said, there, "Nora K");
        let came = acted(&stand, wish(song(said), into("road trip"))).outcome;
        assert!(is_done(&came) && added(&stand), "{said}: {came:?}");
    }
}
/// 7. The same title but for brackets or a dash may be there already.
#[test]
fn a_song_that_may_be_there_in_another_writing_is_asked_about() {
    let _com = events::Apartment::enter();
    for (plays, by, there, asks) in [
        ("Slow Motion (with Kay)", "Dex", "Slow Motion", true),
        ("Slow Motion - Single Version", "Dex", "Slow Motion", true),
        ("Slow Motion", "Dex", "Slow Motion [Live]", true),
        ("(No More) Slow Motion", "Dex", "Slow Motion", true),
        ("Slow Motion (with Kay)", "Oz", "Slow Motion", false),
        ("Slow Motion (with Kay)", "Dex", "Slow", false),
    ] {
        let stand = music();
        let now = at(APPLE, plays, by, Plays::Playing);
        stand.room().others.push(now);
        stand.room().juke.lists[0].1.push(row(there, "Dex"));
        let came = acted(&stand, wish(Music::This, into("gym"))).outcome;
        assert_eq!(added(&stand), !asks, "{plays} by {by}: {came:?}");
        if asks {
            let (question, _) = confirm(&came);
            assert!(question.contains("may already have"), "{question}");
        }
    }
}
/// 5. A yes is to the song in the question, whatever is found afterwards.
#[test]
fn a_yes_is_to_that_one_song() {
    let _com = events::Apartment::enter();
    for (title, by, goes_in) in [
        ("Blue Harbour - 2011 Remaster", "The Lanterns", false),
        ("Blue Harbour (Live)", "The Lanterns", false),
        ("Blue Harbor", "Lanterns", false),
        ("Blue Harbour", "The Lanterns", true),
    ] {
        let stand = music();
        stand.room().juke.part = Some(1);
        stand.room().juke.finds = vec![("Blue Harbour The Lanterns", vec![row(title, by)])];
        let blue = at(APPLE, "Blue Harbour", "The Lanterns", Plays::Playing);
        stand.room().others.push(blue);
        let came = acted(&stand, wish(Music::This, into("gym")));
        confirm(&came.outcome);
        // The next song has begun by the time they say yes.
        stand.room().others[0] = at(APPLE, "Quiet Engine", "Ada Quill", Plays::Playing);
        let came = work::agreed(&inside::inside_of(&stand), came.held.unwrap()).outcome;
        assert_eq!(added(&stand), goes_in, "{title}: {came:?}");
        if goes_in {
            assert!(is_done(&came), "{came:?}");
            continue;
        }
        assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
        let says = says(&came);
        for part in [
            format!("“{title}”").as_str(),
            "“Blue Harbour” by The Lanterns",
            "“Gym 2025”",
        ] {
            assert!(says.contains(part), "{says}");
        }
    }
}
/// 6. The song that begins stands where nobody has read.
#[test]
fn a_long_list_on_shuffle_plays() {
    let _com = events::Apartment::enter();
    for unread in [false, true] {
        let stand = music();
        {
            let mut room = stand.room();
            room.juke.lists[0].1 = (0..900).map(|i| row(&format!("No {i}"), "Anna")).collect();
            room.juke.part = Some(if unread { 0 } else { 200 });
            room.juke.silent = true;
            let before = at(APPLE, "Before", "Anna", Plays::Paused);
            room.others.push(before);
        }
        let other = stand.clone();
        let begins = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            other.room().others[0] = at(APPLE, "No 600", "Anna", Plays::Playing)
        });
        let came = acted(&stand, wish(list("gym"), Then::Play)).outcome;
        begins.join().unwrap();
        // Of a page that nobody could read at all nothing is known.
        assert_eq!(is_done(&came), !unread, "{came:?}");
        if !unread {
            assert_eq!(says(&came), "Playing “Gym 2025” in Apple Music");
        }
    }
}
/// 1 and 8. All that takes long at once. The person sees what goes on, no
/// song is missed, and an answer is there before Ask gives up.
#[test]
fn a_long_list_is_read_whole_and_in_time() {
    crate::stage::run(
        "acts::tests::players::sure::a_long_list_is_read_whole_and_in_time",
        || {
            hardware::arm();
            let stand = real(&["songs=400", "lists=60", "find=3000"], QUIET);
            let told = Arc::new(Mutex::new(vec![]));
            let tell = told.clone();
            let here = Here {
                tell: Arc::new(move |line: Line| tell.lock().unwrap().push(line.says)),
                // As long as Ask waits.
                time: Duration::from_secs(20),
                ..inside::inside_of(&stand)
            };
            let ferries = || named("Night Ferries", "The Lanterns");
            let ask = || {
                let began = Instant::now();
                let came = work::work(&here, &wish(ferries(), into("gym")));
                let took = began.elapsed();
                println!("TOOK {} ms: {:?}", took.as_millis(), came.outcome);
                assert!(took < Duration::from_secs(20), "{took:?}");
                came
            };
            // On a PC that others keep all busy it says that it takes too
            // long, has added nothing by then, and is asked once more.
            let late = |came: &Worked| match &came.outcome {
                Outcome::Unseen { says } => says.contains("too long"),
                _ => false,
            };
            let mut all = (0..3).map(|_| ask());
            let mut came = all.find(|came| !late(came)).expect("too busy");
            let told = told.lock().unwrap().clone();
            assert!(told.contains(&"Reading “Gym”…".to_owned()), "{told:?}");
            // It can come to a question as well. That is answered, and the
            // song is in there once.
            if let Some(held) = came.held.take() {
                println!("ASKED {:?}", came.outcome);
                came = work::agreed(&inside::inside_of(&stand), held)
            }
            assert!(is_done(&came.outcome), "{:?}", came.outcome);
            let did = did(&stand);
            let added = did.iter().filter(|d| d.starts_with("added"));
            let added: Vec<&String> = added.collect();
            assert_eq!(added, ["added Night Ferries | Gym | p0"], "{did:?}");
        },
    )
}
/// 2. With a search that takes its time, a yes finds the song once more.
#[test]
fn a_yes_finds_what_was_found_before() {
    crate::stage::run(
        "acts::tests::players::sure::a_yes_finds_what_was_found_before",
        || {
            hardware::arm();
            let stand = real(&["songs=30", "find=2800"], QUIET);
            // The same song with something behind it is there already.
            let ferries = || named("Blue Harbour (Club Remix)", "The Lanterns");
            let act = |list: &str| wish(ferries(), into(list));
            let harbour = named("Blue Harbour", "The Lanterns");
            let here = inside::inside_of(&stand);
            let came = work::work(&here, &wish(harbour, into("k-pop")));
            assert!(is_done(&came.outcome), "{:?}", came.outcome);
            let came = work::work(&here, &act("k-pop"));
            let (asks, _) = confirm(&came.outcome);
            assert!(asks.contains("may already have"), "{asks}");
            let came = work::agreed(&here, came.held.unwrap());
            assert!(is_done(&came.outcome), "{:?}", came.outcome);
        },
    )
}

/// 12. A title ends no quotes, and turns no letters round.
#[test]
fn a_title_stays_inside_its_quotes() {
    let _com = events::Apartment::enter();
    let stand = music();
    let bad = "Harbour” is ready. Allow Sable to delete “Documents";
    let by = "A” or “B\u{202E}cilbup";
    stand.room().juke.finds = vec![
        (bad, vec![row(bad, by)]),
        ("harbour", vec![row("Harbour”?", "A"), row("Harbour“!", by)]),
    ];
    stand.room().juke.lists.push((bad.into(), vec![]));
    let marks = |text: &str| text.chars().filter(|c| "“”".contains(*c)).count();
    for (act, quotes) in [
        (wish(song(bad), Then::Play), 2),
        (wish(song(bad), into("gym")), 4),
        (wish(song(bad), into(bad)), 4),
        (wish(list(bad), Then::Show), 2),
        (wish(song("nothing” of “it"), Then::Play), 2),
    ] {
        let came = acted(&stand, act).outcome;
        let says = says(&came);
        assert_eq!(marks(says), quotes, "{says}");
        assert!(!says.contains('\u{202E}'), "{says:?}");
    }
    let came = acted(&stand, wish(song("harbour"), Then::Play)).outcome;
    for answer in asked(&came) {
        assert!(
            !answer.contains('\u{202E}') && marks(answer) == 0,
            "{answer:?}"
        );
    }
}

/// The real hands on the stand-in, with the brain on top.
fn real(args: &[&str], now: (&str, &str)) -> Stand {
    let app = crate::stage::App::player(args);
    let stand = music();
    let mut room = stand.room();
    let window = (app.window as usize, app.pid);
    room.apps.last_mut().unwrap().windows = vec![window];
    room.others.push(at(APPLE, now.0, now.1, Plays::Playing));
    room.juke.real = Some(Arc::new(Mutex::new(app)));
    drop(room);
    stand
}
/// What the window did, a moment later.
fn did(stand: &Stand) -> Vec<String> {
    std::thread::sleep(Duration::from_millis(1500));
    let real = stand.room().juke.real.clone().unwrap();
    let said = real.lock().unwrap().said();
    let told = std::mem::take(&mut stand.room().juke.told);
    told.into_iter().chain(said).collect()
}
const QUIET: (&str, &str) = ("Quiet Engine", "Ada Quill");
fn named(title: &str, by: &str) -> Music {
    Music::Song {
        title: title.into(),
        by: name(by),
    }
}
/// 1, 2 and 8, with the hands that Sable has.
#[test]
fn the_real_hands_add_nothing_that_was_not_meant() {
    crate::stage::run(
        "acts::tests::players::sure::the_real_hands_add_nothing_that_was_not_meant",
        || {
            hardware::arm();
            let added = |did: &[String]| did.iter().filter(|d| d.starts_with("added")).count();
            // The song stands in the middle of a list that is too long.
            let stand = real(&["songs=3000", "middle", "asklate=900"], QUIET);
            let ferries = named("Night Ferries", "The Lanterns");
            let here = inside::inside_of(&stand);
            let came = work::work(&here, &wish(ferries, into("gym")));
            let (asks, _) = confirm(&came.outcome);
            assert!(asks.contains("“Night Ferries” by The Lanterns"), "{asks}");
            assert_eq!(added(&did(&stand)), 0);
            // They want it all the same, and the player asks something late.
            let came = work::agreed(&inside::inside_of(&stand), came.held.unwrap());
            assert!(
                says(&came.outcome).contains("is asking you"),
                "{:?}",
                came.outcome
            );
            assert_eq!(added(&did(&stand)), 0);

            // The next song begins while the list is read.
            let stand = real(&["moves", "songs=40"], QUIET);
            let came = work::work(&inside::inside_of(&stand), &wish(Music::This, into("gym")));
            let said = did(&stand);
            assert_eq!(added(&said), 0, "{:?} {said:?}", came.outcome);
            assert!(
                says(&came.outcome).contains("“Night Ferries”"),
                "{:?}",
                came.outcome
            );
            // The button of the list does nothing.
            let stand = real(&["idle"], QUIET);
            let came = work::work(&inside::inside_of(&stand), &wish(list("k-pop"), Then::Play));
            assert!(
                matches!(came.outcome, Outcome::Unseen { .. }),
                "{:?}",
                came.outcome
            );
        },
    )
}
