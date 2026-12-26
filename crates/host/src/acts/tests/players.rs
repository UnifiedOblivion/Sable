//! Music by its name, held against a pretended Apple Music: which player,
//! which song, what is asked, and what is left as it was.
use super::*;
use crate::acts::players::lookup::{self, Known};
use platform_win::{
    hands::player::{Lost, Order, Row, Said, Still, Turn},
    players::Parts,
};

const APPLE: &str = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
const WINDOW: Window = (3, 7);

mod sure;

/// The window of a pretended player, and what Apple's search would say.
#[derive(Default)]
pub struct Juke {
    lists: Vec<(String, Vec<Row>)>,
    /// What is found for some words.
    finds: Vec<(&'static str, Vec<Row>)>,
    apple: Vec<Known>,
    /// The page that is open: its list, where it is one, and its rows.
    open: Option<usize>,
    page: Vec<Row>,
    /// So many looks go by before it can be worked.
    cold: usize,
    /// So many times its playlists are not there yet.
    unlisted: usize,
    /// What the next order of this kind says.
    fault: Option<(&'static str, Result<Said, hands::Why>)>,
    /// Nothing plays by a press.
    silent: bool,
    /// So many reads of a list before a new song is seen in it.
    late: usize,
    /// It offers Windows nothing but play and pause.
    pub closed: bool,
    shuffle: bool,
    /// Only so many rows of a list can be read in the time there is, from its
    /// top or at its end. With none its page cannot be read at all.
    part: Option<usize>,
    /// It has more playlists than can be read in that time.
    many: bool,
    /// This plays as soon as a list was read.
    next: Option<Row>,
    /// Its bar says this already when the menu of the song is open, and
    /// Windows was not told yet.
    bar: Option<String>,
    /// What each order says once a song was added.
    after: Option<hands::Why>,
    /// The person stops it just before a song is pressed.
    stops: Option<Stop>,
    /// A window that is really there, on the test's own desktop. The hands
    /// work it, and what it says is what Windows is shown.
    real: Option<Arc<Mutex<crate::stage::App>>>,
    /// All that it has said by now.
    told: Vec<String>,
}
impl Juke {
    /// The song that this window has begun since, if any.
    fn hears(&mut self) -> Option<Playing> {
        let real = self.real.as_ref()?.lock().unwrap();
        let said = real.said();
        self.told.extend(said.iter().cloned());
        let said = said.into_iter().rev();
        let mut song = said.filter_map(|s| s.strip_prefix("playing ").map(str::to_owned));
        let song = song.next()?;
        let mut cells = song.split(" | ").map(str::to_owned);
        Some(Playing {
            player: APPLE.into(),
            title: cells.next().unwrap_or_default(),
            artist: cells.next().unwrap_or_default(),
            state: Plays::Playing,
            position: Some(0.),
            ..Default::default()
        })
    }
}
/// Every player there is, the real window among them.
pub fn all(stand: &Stand) -> Vec<Playing> {
    let mut room = stand.room();
    // The song goes on from one look to the next.
    for at in room.others.iter_mut().filter_map(|p| p.position.as_mut()) {
        *at += 1.
    }
    if let Some(now) = room.juke.hears() {
        room.others.retain(|p| p.player != APPLE);
        room.others.push(now)
    }
    room.playing.iter().chain(&room.others).cloned().collect()
}
pub fn row(title: &str, by: &str) -> Row {
    Row {
        cells: [title, by, "Some Album", "3:05"].map(str::to_owned).into(),
        length: Some(185),
        ..Row::default()
    }
}
/// An album or an artist.
fn card(title: &str, by: &str) -> Row {
    let cells = [title, by].into_iter().filter(|c| !c.is_empty());
    Row {
        cells: cells.map(str::to_owned).collect(),
        ..Row::default()
    }
}
fn kind(order: &Order) -> (&'static str, String) {
    match order {
        Order::Look => ("look", String::new()),
        Order::Asks => ("asks", String::new()),
        Order::Turn(turn) => ("turn", format!("{turn:?}")),
        Order::PlayBar => ("bar", String::new()),
        Order::Lists => ("lists", String::new()),
        Order::Open(i) => ("list", i.to_string()),
        Order::Search { words, .. } => ("search", words.clone()),
        Order::Results { .. } => ("results", String::new()),
        Order::Shown(name) => ("shown", name.clone()),
        Order::Enter(i) => ("enter", i.to_string()),
        Order::PlayPage => ("page", String::new()),
        Order::Play(i) => ("play", i.to_string()),
        Order::Songs { all, .. } => ("songs", all.is_some().to_string()),
        Order::Add { row, list } => ("add", format!("{row:?} {list}")),
        Order::Remove(i) => ("remove", i.to_string()),
        Order::Home => ("home", String::new()),
    }
}
pub fn in_player(
    stand: &Stand,
    window: Window,
    parts: &'static Parts,
    order: Order,
    terms: &Terms,
    still: &Still,
) -> Result<Said, hands::Why> {
    if stand.room().juke.real.is_some() {
        let app = hands::App {
            window: window.0 as isize,
            pid: window.1,
        };
        let (what, began) = (format!("{order:?}"), Instant::now());
        let said = hands::player::play(app, parts, order, terms, still);
        let short: String = format!("{said:?}").chars().take(120).collect();
        println!("  {:>5} ms  {what}: {short}", began.elapsed().as_millis());
        return said;
    }
    let (what, of) = kind(&order);
    // As the hands do it, with the menu open.
    let about = matches!(
        order,
        Order::Add { row: None, .. } | Order::Turn(Turn::Favourite(_))
    );
    if about {
        let mut room = stand.room();
        let next = room.juke.bar.take();
        let now = room.others.iter().find(|p| p.player == APPLE);
        let now = [now.map_or(String::new(), |now| now.title.clone())];
        drop(room);
        let first = still(&now);
        if !first || !still(&next.map_or(now, |next| [next])) {
            return Ok(Said::Lost(Lost::Song));
        }
    }
    let mut room = stand.room();
    let there = room.apps.iter().any(|a| a.windows.contains(&window));
    if !there {
        return Err(hands::Why::Gone);
    }
    // Only what does something is written down, with the window it is in.
    if matches!(
        what,
        "turn" | "bar" | "search" | "enter" | "page" | "play" | "add" | "remove"
    ) {
        let line = format!("{what} {of} in {}", window.0);
        room.log.push(line.replace("  ", " "))
    }
    let juke = &mut room.juke;
    let was_added = juke.lists.iter().any(|l| l.1.len() > 1);
    if let Some(why) = juke.after.filter(|_| was_added) {
        return Err(why);
    }
    if what == "play" {
        if let Some(stop) = juke.stops.take() {
            stop.stop();
            return Ok(Said::Stopped { back: None });
        }
    }
    if juke.fault.as_ref().is_some_and(|(kind, _)| *kind == what) {
        return juke.fault.take().unwrap().1;
    }
    if parts.bar.is_empty() && !matches!(what, "search" | "results" | "play") {
        return Ok(Said::Lost(Lost::Bar));
    }
    let rows = |rows: &[Row]| Said::Rows {
        rows: rows.to_vec(),
        whole: true,
        count: None,
    };
    let mut start = None;
    let said = match order {
        Order::Look => {
            let ready = juke.cold == 0;
            juke.cold = juke.cold.saturating_sub(1);
            Said::There { ready, asks: false }
        }
        Order::Asks => Said::There {
            ready: true,
            asks: false,
        },
        Order::Turn(Turn::Shuffle(on)) => {
            let was = std::mem::replace(&mut juke.shuffle, on);
            match was == on {
                true => Said::Already,
                false => Said::Turned {
                    back: Turn::Shuffle(was),
                    at: None,
                },
            }
        }
        Order::Turn(turn) => Said::Turned {
            back: turn,
            at: Some(65.),
        },
        Order::PlayBar => {
            start = Some(row("Where It Was", "Anna"));
            Said::Done
        }
        Order::Lists if juke.unlisted > 0 => {
            juke.unlisted -= 1;
            Said::Lists {
                names: vec![],
                whole: true,
            }
        }
        Order::Lists => Said::Lists {
            names: juke.lists.iter().map(|l| l.0.clone()).collect(),
            whole: !juke.many,
        },
        Order::Open(i) => {
            juke.open = Some(i);
            Said::Done
        }
        Order::Search { words, .. } => {
            let found = juke.finds.iter().find(|(w, _)| *w == words);
            juke.page = found.map_or(vec![], |f| f.1.clone());
            rows(&juke.page)
        }
        Order::Results { .. } => rows(&juke.page),
        Order::Shown(_) | Order::Home => Said::Done,
        Order::Enter(i) => {
            juke.open = None;
            juke.page = vec![row(&format!("First of {}", juke.page[i].title()), "Anna")];
            Said::Done
        }
        Order::PlayPage => {
            let list = juke.open.map(|i| &juke.lists[i].1);
            start = list.unwrap_or(&juke.page).first().cloned();
            Said::Done
        }
        Order::Play(i) => {
            start = Some(juke.page[i].clone());
            Said::Done
        }
        Order::Songs { .. } if juke.part == Some(0) => Said::Lost(Lost::Page),
        Order::Songs { all, .. } => {
            let list = juke.open.map_or(&juke.page[..], |i| &juke.lists[i].1);
            match juke.late {
                0 if juke.part.is_some() => {
                    // Its end is read in any case.
                    let n = juke.part.unwrap().min(list.len());
                    let top = &list[..all.map_or(0, |_| n)];
                    Said::Rows {
                        rows: [top, &list[list.len() - n..]].concat(),
                        whole: false,
                        count: Some(list.len() as u32),
                    }
                }
                0 => rows(list),
                _ => {
                    juke.late -= 1;
                    rows(&list[..list.len().saturating_sub(1)])
                }
            }
        }
        Order::Add { row: at, list } => {
            let song = at.map(|i| juke.page[i].clone());
            let playing = room.others.iter().find(|p| p.player == APPLE);
            let now = || playing.map(|p| row(&p.title, &p.artist));
            let song = song.or_else(now).unwrap();
            let lists = &mut room.juke.lists;
            let to = lists.iter_mut().find(|l| l.0 == list).unwrap();
            to.1.push(song);
            Said::Done
        }
        Order::Remove(_) => panic!("no row of the table has a way for it"),
    };
    if what == "songs" {
        if let Some(song) = room.juke.next.take() {
            let now = room.others.iter_mut().find(|p| p.player == APPLE).unwrap();
            now.title = song.title().into();
            now.artist = song.by().into()
        }
    }
    if let Some(song) = start.filter(|_| !room.juke.silent) {
        let player = match window {
            (2, 7) => "Spotify.exe",
            _ => APPLE,
        };
        room.others.retain(|p| p.player != player);
        room.others.push(Playing {
            player: player.into(),
            title: song.title().into(),
            artist: song.by().into(),
            state: Plays::Playing,
            ..Default::default()
        })
    }
    Ok(said)
}
pub fn known(stand: &Stand, words: &str, of: lookup::Of) -> Vec<Known> {
    stand.note(format!("ask Apple {of:?} {words}"));
    stand.room().juke.apple.clone()
}

/// A PC with Apple Music open and nothing playing.
fn music() -> Stand {
    let stand = Stand::new();
    let mut room = stand.room();
    room.apps.retain(|a| a.name != "Spotify");
    room.apps.push(discovery::Application {
        id: "Apple Music".into(),
        name: "Apple Music".into(),
        target: APPLE.into(),
        aumid: APPLE.into(),
        source: "Start Menu",
        windows: vec![WINDOW],
        ..Default::default()
    });
    let normal = Stands(Shown::Normal, [0, 0, 900, 700]);
    room.stands.push((WINDOW, normal));
    room.playing = None;
    let list = |name: &str| (name.to_owned(), vec![row("Old One", "Anna")]);
    room.juke.lists = ["Gym 2025", "Road Trip", "K-Pop"].map(list).into();
    let blue = [
        row("Blue Harbour (Live)", "The Lanterns"),
        row("Blue Harbour", "The Lanterns"),
        row("Blue Harbour", "Karaoke Kings"),
    ];
    room.juke.finds = vec![
        ("blue harbour", blue.into()),
        (
            "harbour",
            vec![row("Harbour", "The Lanterns"), row("Harbour", "Anna")],
        ),
        (
            "night trains",
            vec![
                row("Night Trains", "The Lanterns"),
                card("Night Trains", "The Lanterns"),
            ],
        ),
        ("the lanterns", vec![card("The Lanterns", "")]),
    ];
    drop(room);
    stand
}
fn spotify(stand: &Stand, state: Option<Plays>) {
    let mut room = stand.room();
    room.apps.push(discovery::Application {
        id: "Spotify".into(),
        name: "Spotify".into(),
        target: r"C:\Apps\Spotify.exe".into(),
        executable: r"c:\apps\spotify.exe".into(),
        source: "Start Menu",
        windows: vec![(2, 7)],
        ..Default::default()
    });
    room.playing = state.map(|state| Playing {
        player: "Spotify.exe".into(),
        title: "Elsewhere".into(),
        state,
        ..Default::default()
    })
}
fn wish(what: Music, then: Then) -> Act {
    Act::Music {
        player: None,
        what,
        then,
    }
}
fn song(title: &str) -> Music {
    Music::Song {
        title: title.into(),
        by: None,
    }
}
fn list(name: &str) -> Music {
    Music::Playlist(name.into())
}
fn into(list: &str) -> Then {
    Then::AddTo(list.into())
}
/// Asks, and answers each question with the next of these, as a run does.
fn answered(app: &mut App, act: Act, answers: &[&str]) -> Outcome {
    app.ask_opens();
    let mut act = act;
    let mut came = one(app, |app, to| app.act(act.clone(), Stop::default(), to));
    for answer in answers {
        let Outcome::Which { answers: all, .. } = &came else {
            panic!("no question: {came:?}")
        };
        assert!(all.iter().any(|a| a == answer), "{all:?}");
        act = task::choose(act, (*answer).to_owned());
        came = one(app, |app, to| app.act(act.clone(), Stop::default(), to));
    }
    came
}
fn asked(outcome: &Outcome) -> Vec<&str> {
    match outcome {
        Outcome::Which { answers, .. } => answers.iter().map(String::as_str).collect(),
        other => panic!("{other:?}"),
    }
}
fn undo(app: &mut App) -> Outcome {
    one(app, |app, to| app.act(Act::Undo, Stop::default(), to))
}

/// The one that was named, else the one that plays, else the last one used,
/// else the one that rests, else the only one, else a question.
#[test]
fn the_player_that_is_meant() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    let blue = || wish(song("blue harbour"), Then::Play);
    // The only one.
    let came = ask(&mut app, &[blue()]).remove(0);
    assert_eq!(
        says(&came),
        "Playing “Blue Harbour” by The Lanterns in Apple Music"
    );
    assert_eq!(stand.log(), ["search blue harbour in 3", "play 1 in 3"]);

    // Two, and nothing tells which: one question, and each answer leads to
    // its player, whatever kind of thing was asked for.
    let stand = music();
    spotify(&stand, None);
    for what in [
        song("blue harbour"),
        Music::Words("blue harbour".into()),
        Music::Artist("the lanterns".into()),
    ] {
        let mut app = shell(&stand);
        let act = wish(what, Then::Show);
        let came = ask(&mut app, std::slice::from_ref(&act)).remove(0);
        let mut names = asked(&came);
        names.sort();
        assert_eq!(names, ["Apple Music", "Spotify"]);
        assert!(stand.log().is_empty());
        let came = answered(&mut app, act, &["Spotify"]);
        assert!(is_done(&came), "{came:?}");
        let link = stand.log().remove(0);
        assert!(link.starts_with("show spotify:search:"), "{link}");
        // From here on it is the last one that was used.
        let again = ask(&mut app, &[wish(song("harbour"), Then::Show)]).remove(0);
        assert!(is_done(&again), "{again:?}");
        assert_eq!(stand.log()[0], "show spotify:search:harbour");
        app.bar.writable = false;
    }

    // The one that plays goes before the last one, and a name before both.
    spotify(&stand, Some(Plays::Playing));
    stand.room().apps.pop();
    let mut app = shell(&stand);
    app.acts.player = name("Apple Music");
    ask(&mut app, &[wish(song("harbour"), Then::Show)]);
    assert_eq!(stand.log()[0], "show spotify:search:harbour");
    let named = Act::Music {
        player: name("Apple Music"),
        what: song("blue harbour"),
        then: Then::Show,
    };
    assert!(is_done(&ask(&mut app, &[named]).remove(0)));
    assert_eq!(stand.log()[0], "search blue harbour in 3");
    // One that rests is a better guess than a question.
    stand.room().playing.as_mut().unwrap().state = Plays::Paused;
    app.acts.player = None;
    ask(&mut app, &[wish(song("harbour"), Then::Show)]);
    assert_eq!(stand.log()[0], "show spotify:search:harbour");

    // Not here, and it has a site. One nobody knows is told.
    let site = |player: &str| Act::Music {
        player: name(player),
        what: Music::Words("a&b".into()),
        then: Then::Show,
    };
    let came = ask(&mut app, &[site("YouTube Music")]).remove(0);
    assert_eq!(says(&came), "Showing results for “a&b” in YouTube Music");
    assert_eq!(
        stand.log(),
        ["open https://music.youtube.com/search?q=a%26b"]
    );
    let came = ask(&mut app, &[site("Grammophone")]).remove(0);
    assert_eq!(says(&came), "Couldn’t find an app named Grammophone");
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}

/// The studio version is taken without a word, any other only where it was
/// asked for, and of two songs of one name the person chooses.
#[test]
fn the_song_that_is_meant() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    let play = |title: &str| wish(song(title), Then::Play);
    // The words of a live version find nothing by themselves here.
    stand.room().juke.finds.push((
        "blue harbour live",
        vec![
            row("Blue Harbour", "The Lanterns"),
            row("Blue Harbour (Live)", "The Lanterns"),
        ],
    ));
    let came = ask(&mut app, &[play("blue harbour live")]).remove(0);
    assert_eq!(
        says(&came),
        "Playing “Blue Harbour (Live)” by The Lanterns in Apple Music"
    );
    stand.log();

    let came = ask(&mut app, &[play("harbour")]).remove(0);
    assert_eq!(asked(&came), ["Harbour · The Lanterns", "Harbour · Anna"]);
    assert_eq!(stand.log(), ["search harbour in 3"]);
    // The answer is found among the results of its own words.
    let both = stand.room().juke.finds[1].1.clone();
    stand.room().juke.finds.push(("Harbour Anna", both));
    let came = answered(&mut app, play("harbour"), &["Harbour · Anna"]);
    assert_eq!(says(&came), "Playing “Harbour” by Anna in Apple Music");
    assert_eq!(stand.log().last().unwrap(), "play 1 in 3");

    // It cannot be found, and nothing else is played for it.
    let came = ask(&mut app, &[play("zanzibar")]).remove(0);
    assert_eq!(says(&came), "Couldn’t find “zanzibar” in Apple Music");
    assert!(!stand.log().iter().any(|l| l.starts_with("play")));
    app.bar.writable = false;
}

/// A song that was misheard is looked up with Apple, only then, and only
/// where the person allows it.
#[test]
fn apples_search_helps_where_it_may() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    {
        let mut room = stand.room();
        room.juke.apple = vec![Known {
            title: "Blue Harbour".into(),
            by: "The Lanterns".into(),
            link: "musics://music.apple.com/us/album/1".into(),
        }];
        let blue = room.juke.finds[0].1.clone();
        room.juke.finds.push(("Blue Harbour The Lanterns", blue));
    }
    let wrong = || wish(song("blew harbor"), Then::Play);
    app.bar.prefs.ask_song_search = false;
    let came = ask(&mut app, &[wrong()]).remove(0);
    assert_eq!(says(&came), "Couldn’t find “blew harbor” in Apple Music");
    assert_eq!(stand.log(), ["search blew harbor in 3"]);

    app.bar.prefs.ask_song_search = true;
    let came = ask(&mut app, &[wrong()]).remove(0);
    assert_eq!(
        says(&came),
        "Playing “Blue Harbour” by The Lanterns in Apple Music"
    );
    assert_eq!(
        stand.log(),
        [
            "search blew harbor in 3",
            "ask Apple Song blew harbor",
            "search Blue Harbour The Lanterns in 3",
            "play 1 in 3"
        ]
    );
    // What the player finds by itself is nobody else's business.
    ask(&mut app, &[wish(song("blue harbour"), Then::Play)]);
    assert!(!stand.log().iter().any(|l| l.contains("Apple")));
    app.bar.writable = false;
}

/// "My gym playlist" is "Gym 2025", and "jim" may be. Of two with one name the
/// person says which, and that one it is.
#[test]
fn the_playlist_that_is_meant() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    for said in ["gym", "my gym playlist", "Gym 2025"] {
        let came = ask(&mut app, &[wish(list(said), Then::Show)]).remove(0);
        assert_eq!(says(&came), "“Gym 2025” is open in Apple Music", "{said}");
        // The person wants to see it.
        assert_eq!(stand.log(), ["forward 3"]);
    }
    let jim = || wish(list("jim"), Then::Show);
    let came = ask(&mut app, &[jim()]).remove(0);
    assert_eq!(asked(&came), ["Gym 2025"]);
    let came = answered(&mut app, jim(), &["Gym 2025"]);
    assert_eq!(says(&came), "“Gym 2025” is open in Apple Music");
    stand.log();
    let came = ask(&mut app, &[wish(list("kpop"), Then::Play)]).remove(0);
    assert_eq!(says(&came), "Playing “K-Pop” in Apple Music");
    assert_eq!(stand.log(), ["page in 3"]);
    // None of theirs: what the player has of it is played as an album is.
    let came = ask(&mut app, &[wish(list("night trains"), Then::Play)]).remove(0);
    assert_eq!(says(&came), "Playing “Night Trains” in Apple Music");
    let log = stand.log();
    assert_eq!(log[..2], ["search night trains in 3", "enter 1 in 3"]);
    let came = ask(&mut app, &[wish(list("polka"), Then::Play)]).remove(0);
    let none = "Couldn’t find a playlist named “polka” in Apple Music";
    assert_eq!(says(&came), none);
    stand.log();

    let twin = ("Gym 2025".to_owned(), vec![row("Of the Other", "Anna")]);
    stand.room().juke.lists.push(twin);
    let play = || wish(list("gym"), Then::Play);
    let came = ask(&mut app, &[play()]).remove(0);
    assert_eq!(asked(&came), ["Gym 2025 (1)", "Gym 2025 (2)"]);
    for (answer, first) in [
        ("Gym 2025 (1)", "Old One"),
        ("Gym 2025 (2)", "Of the Other"),
    ] {
        let came = answered(&mut app, play(), &[answer]);
        assert_eq!(says(&came), "Playing “Gym 2025” in Apple Music");
        assert_eq!(stand.room().others[0].title, first);
        stand.room().others.clear();
    }
    app.bar.writable = false;
}

/// Two players at once are for nobody. What played before goes on where the
/// new one does not begin, and where it is taken back.
#[test]
fn one_player_at_a_time() {
    let _com = events::Apartment::enter();
    let stand = music();
    spotify(&stand, Some(Plays::Playing));
    let mut app = shell(&stand);
    let blue = || Act::Music {
        player: name("Apple Music"),
        what: song("blue harbour"),
        then: Then::Play,
    };
    let came = ask(&mut app, &[blue()]).remove(0);
    assert!(is_done(&came), "{came:?}");
    // The other one is quiet before this one begins.
    let log = stand.log();
    assert_eq!(log[1..], ["player Pause", "play 1 in 3"]);
    let now = |player: &str| {
        let room = stand.room();
        let mut all = room.playing.iter().chain(&room.others);
        all.find(|p| p.player == player).unwrap().state
    };
    assert_eq!(
        (now("Spotify.exe"), now(APPLE)),
        (Plays::Paused, Plays::Playing)
    );
    assert!(is_done(&undo(&mut app)));
    assert_eq!(
        (now("Spotify.exe"), now(APPLE)),
        (Plays::Playing, Plays::Paused)
    );
    stand.log();

    // It has no such entry in its menu.
    stand.room().juke.fault = Some(("play", Ok(Said::Lost(Lost::Entry))));
    let came = ask(&mut app, &[blue()]).remove(0);
    assert_eq!(
        says(&came),
        "Found “Blue Harbour” by The Lanterns, but couldn’t start it in Apple Music"
    );
    assert_eq!(now("Spotify.exe"), Plays::Playing);
    // It was pressed, and nothing is heard of it yet. That is no "done".
    stand.room().juke.silent = true;
    let came = ask(&mut app, &[blue()]).remove(0);
    assert!(matches!(came, Outcome::Unseen { .. }), "{came:?}");
    app.bar.writable = false;
}

/// A player whose link shows what it finds. What has a button there that plays
/// it is played, and the rest is left to the person, who sees it.
#[test]
fn a_player_with_nothing_but_a_link() {
    let _com = events::Apartment::enter();
    let stand = music();
    spotify(&stand, None);
    let mut app = shell(&stand);
    let blue = || Act::Music {
        player: name("Spotify"),
        what: song("blue harbour"),
        then: Then::Play,
    };
    let link = "show spotify:search:blue%20harbour";
    let theirs = "Showing results for “blue harbour” in Spotify, but Sable can’t start it there";
    // Nothing of it can be read, and its window stays before the person.
    let came = ask(&mut app, &[blue()]).remove(0);
    assert_eq!(says(&came), theirs);
    assert_eq!(stand.log(), [link, "forward 2"]);
    // It can be read, and no button there plays it.
    let found = stand.room().juke.finds[0].1.clone();
    stand.room().juke.page = found;
    stand.room().juke.fault = Some(("play", Ok(Said::Lost(Lost::Entry))));
    let came = ask(&mut app, &[blue()]).remove(0);
    assert_eq!(says(&came), theirs);
    assert_eq!(stand.log(), [link, "play 1 in 2", "forward 2"]);
    // With one it plays, and the person is back where they were.
    stand.room().front = Front::at((9, 9), 0);
    let came = ask(&mut app, &[blue()]).remove(0);
    assert_eq!(
        says(&came),
        "Playing “Blue Harbour” by The Lanterns in Spotify"
    );
    assert_eq!(stand.log(), [link, "play 1 in 2", "forward 9"]);
    // Pressed once, and that is said and not that it cannot be done.
    stand.room().juke.silent = true;
    stand.room().others.clear();
    let came = ask(&mut app, &[blue()]).remove(0);
    let late = "Asked Spotify to play “Blue Harbour” by The Lanterns, but it hasn’t started yet";
    assert_eq!(came, unseen(late.into()));
    app.bar.writable = false;
}

/// It is read before and after: what is there is not there twice, and what
/// was not seen is not told as done.
#[test]
fn a_song_goes_into_a_playlist_once() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    let nothing = ask(&mut app, &[wish(Music::This, into("gym"))]).remove(0);
    assert_eq!(says(&nothing), "Nothing is playing in Apple Music");
    ask(&mut app, &[wish(song("blue harbour"), Then::Play)]);
    stand.log();

    let add = || wish(Music::This, into("my gym playlist"));
    let came = ask(&mut app, &[add()]).remove(0);
    // Nobody can take it out again, so nobody offers it.
    let says_so = "Added “Blue Harbour” by The Lanterns to “Gym 2025” in Apple Music";
    assert_eq!(
        came,
        Outcome::Done {
            says: says_so.into(),
            undo: None
        }
    );
    assert_eq!(stand.log(), ["add None Gym 2025 in 3"]);
    let came = ask(&mut app, &[add()]).remove(0);
    let there = "“Blue Harbour” is already in “Gym 2025”";
    assert!(
        matches!(&came, Outcome::Already { says } if says == there),
        "{came:?}"
    );
    assert!(stand.log().is_empty());

    // By its name, and it takes a moment to be there.
    stand.room().juke.late = 2;
    let named = || wish(song("blue harbour"), into("road trip"));
    let came = ask(&mut app, &[named()]).remove(0);
    assert_eq!(
        says(&came),
        "Added “Blue Harbour” by The Lanterns to “Road Trip” in Apple Music"
    );
    assert_eq!(
        stand.log(),
        ["search blue harbour in 3", "add Some(1) Road Trip in 3"]
    );
    // Another song can have that name, so what is meant is looked for first.
    let came = ask(&mut app, &[named()]).remove(0);
    assert!(matches!(came, Outcome::Already { .. }), "{came:?}");
    assert_eq!(stand.log(), ["search blue harbour in 3"]);
    // With both its names it is found in the list, and nothing is searched.
    let both = Music::Song {
        title: "blue harbour".into(),
        by: name("the lanterns"),
    };
    let came = ask(&mut app, &[wish(both, into("road trip"))]).remove(0);
    assert!(matches!(came, Outcome::Already { .. }), "{came:?}");
    assert!(stand.log().is_empty());
    // Pressed, and never seen there.
    stand.room().juke.late = usize::MAX;
    let came = ask(&mut app, &[wish(Music::This, into("kpop"))]).remove(0);
    let unsure = "Asked Apple Music to add “Blue Harbour” by The Lanterns to “K-Pop”, \
                  but couldn’t confirm it’s there";
    assert_eq!(came, unseen(unsure.into()));
    stand.room().juke.late = 0;
    stand.log();

    // Two of one name: the menu does not tell which is which.
    let twin = ("Road Trip".to_owned(), vec![]);
    stand.room().juke.lists.push(twin);
    let came = ask(&mut app, &[wish(Music::This, into("road trip"))]).remove(0);
    let twins = "Two playlists are named “Road Trip”. Rename one first";
    assert_eq!(says(&came), twins);
    let came = ask(&mut app, &[wish(Music::This, into("polka"))]).remove(0);
    let none = "Couldn’t find a playlist named “polka” in Apple Music";
    assert_eq!(says(&came), none);
    assert!(stand.log().is_empty());
    // And no list that is made up for it in a player that has no way there.
    spotify(&stand, None);
    let mut app = shell(&stand);
    let there = Act::Music {
        player: name("Spotify"),
        what: Music::This,
        then: into("gym"),
    };
    let came = ask(&mut app, &[there]).remove(0);
    assert_eq!(
        says(&came),
        "Sable can’t add songs to a playlist in Spotify"
    );
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}

/// Two questions after each other, of which the second answer still knows
/// what the first one said.
#[test]
fn an_answer_leads_to_the_one_it_names() {
    let _com = events::Apartment::enter();
    let stand = music();
    spotify(&stand, None);
    let mut app = shell(&stand);
    let both = stand.room().juke.finds[1].1.clone();
    stand.room().juke.finds.push(("Harbour Anna", both));
    let act = wish(song("harbour"), into("gym"));
    let answers = ["Apple Music", "Harbour · Anna"];
    let came = answered(&mut app, act.clone(), &answers);
    let added = "Added “Harbour” by Anna to “Gym 2025” in Apple Music";
    assert_eq!(says(&came), added);
    assert_eq!(stand.room().juke.lists[0].1[1], row("Harbour", "Anna"));
    // The same by the buttons of the Notch.
    stand.room().juke.lists[0].1.pop();
    let mut app = shell(&stand);
    app.screens[app.notch_at].connected = true;
    app.screens[app.notch_at].notch_surface_mut().shown = true;
    app.ask_opens();
    app.act(act, Stop::default(), To::Notch);
    for answer in answers {
        let end = Instant::now() + Duration::from_secs(10);
        while app.acts.choosing.is_none() {
            assert!(Instant::now() < end, "no question");
            app.finish_acts();
            std::thread::sleep(Duration::from_millis(2))
        }
        let (_, all) = app.acts.choosing.as_ref().unwrap();
        let at = all.iter().position(|a| a == answer).unwrap();
        app.chosen(crate::steps::Chosen::Which(Some(at)));
    }
    let end = Instant::now() + Duration::from_secs(10);
    while !app.acts.under_way.is_empty() {
        assert!(Instant::now() < end, "no end");
        app.finish_acts();
        std::thread::sleep(Duration::from_millis(2))
    }
    assert_eq!(stand.room().juke.lists[0].1[1], row("Harbour", "Anna"));
    app.bar.writable = false;
}

/// It starts when it is not there, is waited for, and goes back where it was.
/// Who has it in their hand keeps it.
#[test]
fn the_window_is_left_as_it_was() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    let blue = || wish(song("blue harbour"), Then::Play);
    // Small, and small again.
    stand.room().stands.last_mut().unwrap().1 .0 = Shown::Small;
    assert!(is_done(&ask(&mut app, &[blue()]).remove(0)));
    let log = stand.log();
    assert_eq!(log[0], "place 3 Restored");
    assert_eq!(log.last().unwrap(), "put back 3 Small");
    // Where they want to see it, it stays.
    let came = ask(&mut app, &[wish(list("gym"), Then::Show)]).remove(0);
    assert!(is_done(&came), "{came:?}");
    assert_eq!(stand.log(), ["place 3 Restored", "forward 3"]);

    // Not running, and slow. Its window came in front, and goes behind.
    let shut = |stand: &Stand| {
        let mut room = stand.room();
        room.apps.last_mut().unwrap().windows.clear();
        room.front = Front::at((9, 9), 0);
        room.juke.cold = 3
    };
    shut(&stand);
    let mut app = shell(&stand);
    let came = ask(&mut app, &[blue()]).remove(0);
    assert!(is_done(&came), "{came:?}");
    let log = stand.log();
    assert_eq!(log[0], "start Apple Music");
    assert_eq!(log.last().unwrap(), "forward 9");
    // Its playlists come after all the rest.
    shut(&stand);
    stand.room().juke.unlisted = 2;
    let came = ask(&mut app, &[wish(list("gym"), Then::Play)]).remove(0);
    assert_eq!(says(&came), "Playing “Gym 2025” in Apple Music");
    stand.log();
    // It has a question of its own, as where nobody is signed in. The person
    // sees it, and nothing is pressed.
    let asks = Said::There {
        ready: true,
        asks: true,
    };
    stand.room().juke.fault = Some(("look", Ok(asks)));
    let came = ask(&mut app, &[blue()]).remove(0);
    let theirs = "Apple Music is asking you something. Answer it there first";
    let Outcome::Not { says, offer } = came else {
        panic!("{came:?}")
    };
    assert_eq!(says, theirs);
    assert_eq!(offer.unwrap().label, "Try again");
    assert_eq!(stand.log(), ["forward 50"]);
    // A hand of theirs in the window ends it, for all of the request.
    stand.room().juke.fault = Some(("search", Err(hands::Why::Taken)));
    let came = ask(&mut app, &[blue(), blue()]);
    let taken = "You were using Apple Music, so Sable stopped";
    assert_eq!(super::says(&came[0]), taken);
    assert_eq!(came[1], not(YOURS));
    assert_eq!(stand.log(), ["search blue harbour in 50"]);
    // Windows does not start it.
    shut(&stand);
    stand.room().stuck = true;
    let mut app = shell(&stand);
    let came = ask(&mut app, &[blue()]).remove(0);
    let late = "Started Apple Music, but its window hasn’t appeared yet";
    assert_eq!(came, unseen(late.into()));
    app.bar.writable = false;
}

/// The person reads that a window comes before it is there.
#[test]
fn the_notch_says_what_comes() {
    let _com = events::Apartment::enter();
    let stand = music();
    stand.room().stands.last_mut().unwrap().1 .0 = Shown::Small;
    let told = Arc::new(Mutex::new(vec![]));
    let (tell, seen) = (told.clone(), stand.clone());
    let here = Here {
        tell: Arc::new(move |line: Line| {
            // Nothing has moved by then.
            let still = seen.room().log.len();
            tell.lock().unwrap().push((line.says, line.app, still))
        }),
        ..inside::inside_of(&stand)
    };
    let came = work::work(&here, &wish(song("blue harbour"), Then::Play));
    assert!(is_done(&came.outcome), "{:?}", came.outcome);
    let app = name("Apple Music");
    assert_eq!(
        *told.lock().unwrap(),
        [
            ("Opening Apple Music".to_owned(), app.clone(), 0),
            ("Searching in Apple Music".to_owned(), app, 1)
        ]
    );
    // On its way through the window thread, only while its request is on.
    let mut app = shell(&stand);
    app.ask_opens();
    let line = |says: &str| Line {
        says: says.into(),
        app: None,
        at: voice::acts::At::Doing,
    };
    let here = app.here(Stop::default(), false);
    (here.tell)(line("Too early"));
    app.finish_acts();
    assert!(!app.deed_steps().running());
    app.deed_line(line("Looking for the music"));
    (here.tell)(line("Opening Apple Music"));
    app.finish_acts();
    assert_eq!(app.deed_steps().words(), "Opening Apple Music");
    app.ask_opens();
    (here.tell)(line("Too late"));
    app.finish_acts();
    assert_eq!(app.deed_steps().words(), "Opening Apple Music");
    app.bar.writable = false;
}

/// What a player does not let Windows do is done in its bar, and goes back.
#[test]
fn the_bar_does_what_windows_cannot() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    let key = |key| Act::Media {
        player: name("Apple Music"),
        key,
    };
    // Open, and nothing has played yet.
    let came = ask(&mut app, &[key(Key::Play)]).remove(0);
    assert_eq!(says(&came), "Playing Where It Was by Anna");
    assert_eq!(stand.log(), ["bar in 3"]);

    stand.room().juke.closed = true;
    let came = ask(&mut app, &[key(Key::Shuffle(true))]).remove(0);
    assert_eq!(says(&came), "Shuffle is on");
    let came = ask(&mut app, &[key(Key::Shuffle(true))]).remove(0);
    assert!(matches!(came, Outcome::Already { .. }), "{came:?}");
    assert_eq!(says(&came), "Shuffle is on already");
    stand.log();
    ask(&mut app, &[key(Key::Shuffle(false))]);
    assert!(is_done(&undo(&mut app)) && stand.room().juke.shuffle);
    assert_eq!(
        stand.log(),
        ["turn Shuffle(false) in 3", "turn Shuffle(true) in 3"]
    );
    let came = ask(&mut app, &[key(Key::Seek(65))]).remove(0);
    assert_eq!(says(&came), "Now at 1:05");
    // In another song that place means nothing.
    stand.log();
    stand.room().others[0].title = "The Next".into();
    let came = undo(&mut app);
    assert_eq!(says(&came), says(&work::theirs("The song").outcome));
    assert!(stand.log().is_empty());
    let came = ask(&mut app, &[key(Key::Favourite(true))]).remove(0);
    assert_eq!(says(&came), "“The Next” is a favorite now");
    // Without a word on how it is set it stays as it is.
    stand.room().juke.fault = Some(("turn", Ok(Said::Lost(Lost::State))));
    let came = ask(&mut app, &[key(Key::RepeatOne)]).remove(0);
    let left = "Apple Music doesn’t show its current state, so Sable left it alone";
    assert_eq!(says(&came), left);
    app.bar.writable = false;
}

/// A title can be anything. It fills the place of a title, and no more.
#[test]
fn names_of_a_player_are_material() {
    let _com = events::Apartment::enter();
    let stand = music();
    let mut app = shell(&stand);
    let bad = [
        "Discord",
        "https://evil.example/x",
        "Undo; quit Discord",
        "ms-settings:display",
        r"C:\Windows\System32\calc.exe",
    ];
    {
        let mut room = stand.room();
        let rows = bad.map(|title| row(title, "Open Steam"));
        room.juke.finds = bad.map(|title| (title, rows.to_vec())).into();
        let twins = bad.map(|title| (title.to_owned(), vec![row(title, "Steam")]));
        room.juke.lists = twins.into();
        // Two that fit alike, so that a name of theirs is on a button.
        let twice = |by: &str| row("Quit Discord", by);
        let both = vec![twice("Close Steam"), twice("Undo")];
        room.juke.finds.push(("quit", both.clone()));
        room.juke.finds.push(("Quit Discord Undo", both));
    }
    for (i, title) in bad.into_iter().enumerate() {
        for act in [wish(song(title), Then::Play), wish(list(title), Then::Play)] {
            let came = ask(&mut app, &[act]).remove(0);
            assert!(says(&came).contains(title), "{came:?}");
        }
        assert_eq!(
            stand.log(),
            [
                format!("search {title} in 3"),
                format!("play {i} in 3"),
                "page in 3".into()
            ]
        );
    }
    let act = wish(Music::Words("quit".into()), Then::Play);
    let came = answered(&mut app, act, &["Quit Discord · Undo"]);
    assert_eq!(says(&came), "Playing “Quit Discord” by Undo in Apple Music");
    assert_eq!(
        stand.log(),
        [
            "search quit in 3",
            "search Quit Discord Undo in 3",
            "play 1 in 3"
        ]
    );
    let open: Vec<_> = stand.room().apps.iter().map(|a| a.windows.len()).collect();
    assert_eq!(open, [1, 0, 0, 0, 1]);
    app.bar.writable = false;
}

/// All of it with the real hands, in a window that has the ids of Apple Music
/// and its ways, in German. It is on a desktop of the test's own, and only
/// there anything is armed. What else belongs to a PC is still pretended.
#[test]
fn the_hands_and_the_brain_work_one_window() {
    use crate::stage;
    stage::run(
        "acts::tests::players::the_hands_and_the_brain_work_one_window",
        || {
            hardware::arm();
            let does = |stand: &Stand, act: Act| {
                let here = inside::inside_of(stand);
                let began = Instant::now();
                let came = work::work(&here, &act).outcome;
                println!("{:>5} ms  {came:?}", began.elapsed().as_millis());
                (came, began.elapsed())
            };
            let with = |args: &[&str]| {
                let app = stage::App::player(args);
                let stand = music();
                let mut room = stand.room();
                let window = (app.window as usize, app.pid);
                room.apps.last_mut().unwrap().windows = vec![window];
                room.juke.real = Some(Arc::new(Mutex::new(app)));
                drop(room);
                stand
            };
            let said = |came: &Outcome, what: &str| {
                assert!(
                    is_done(came) && says(came) == what,
                    "{came:?}, not {what:?}"
                )
            };
            let stand = with(&["lang=de", "songs=80"]);
            let named = || Music::Song {
                title: "blue harbour".into(),
                by: name("the lanterns"),
            };
            let (came, _) = does(&stand, wish(song("blue harbour"), Then::Play));
            let two = ["Blue Harbour · The Lanterns", "Blue Harbour · Ada Quill"];
            assert_eq!(asked(&came), two);
            let (came, took) = does(&stand, wish(named(), Then::Play));
            said(
                &came,
                "Playing “Blue Harbour” by The Lanterns in Apple Music",
            );
            // Under three on a quiet PC. Others may be building beside this.
            assert!(took < Duration::from_secs(9), "{took:?}");
            let (came, _) = does(&stand, wish(Music::This, into("my gym playlist")));
            let added =
                |to: &str| format!("Added “Blue Harbour” by The Lanterns to “{to}” in Apple Music");
            said(&came, &added("Gym"));
            // By its sound alone nothing goes into a list.
            let (came, _) = does(&stand, wish(Music::This, into("jim")));
            assert_eq!(asked(&came), ["Gym"]);
            let (came, _) = does(&stand, wish(Music::This, into("Gym")));
            assert!(matches!(came, Outcome::Already { .. }), "{came:?}");
            let (came, _) = does(&stand, wish(named(), into("kpop")));
            said(&came, &added("K-Pop"));
            // Again from its beginning, with the song that plays already.
            for _ in 0..2 {
                let (came, took) = does(&stand, wish(list("my kpop playlist"), Then::Play));
                said(&came, "Playing “K-Pop” in Apple Music");
                assert!(took < Duration::from_secs(6), "{took:?}");
            }
            // There is nothing in it that could play.
            let (came, _) = does(&stand, wish(list("road trip"), Then::Play));
            assert!(matches!(came, Outcome::Unseen { .. }), "{came:?}");
            let album = Music::Album {
                title: "night ferries".into(),
                by: None,
            };
            let (came, _) = does(&stand, wish(album, Then::Play));
            said(&came, "Playing “Night Ferries” in Apple Music");
            let (came, _) = does(&stand, wish(song("no such thing"), Then::Play));
            let none = "Couldn’t find “no such thing” in Apple Music";
            assert_eq!(came, not(none));
            // It offers Windows no shuffle here, so its button is pressed.
            stand.room().juke.closed = true;
            let shuffle = Act::Media {
                player: name("Apple Music"),
                key: Key::Shuffle(true),
            };
            let (came, _) = does(&stand, shuffle.clone());
            said(&came, "Shuffle is on");
            let (came, _) = does(&stand, shuffle);
            assert!(matches!(came, Outcome::Already { .. }), "{came:?}");

            // Slow to begin, and then nobody is signed in.
            let stand = with(&["cold=1500"]);
            let (came, _) = does(&stand, wish(list("gym"), Then::Show));
            said(&came, "“Gym” is open in Apple Music");
            let stand = with(&["ask"]);
            let (came, _) = does(&stand, wish(list("gym"), Then::Show));
            let theirs = "Apple Music is asking you something. Answer it there first";
            assert!(says(&came) == theirs, "{came:?}");
            // Two of a name, and nothing goes into either.
            let stand = with(&["twins"]);
            let (came, _) = does(&stand, wish(Music::This, into("gym")));
            assert_eq!(says(&came), "Nothing is playing in Apple Music");
            let (came, _) = does(&stand, wish(named(), into("gym")));
            let twins = "Two playlists are named “Gym”. Rename one first";
            assert_eq!(says(&came), twins);
            let (came, _) = does(&stand, wish(list("gym"), Then::Play));
            assert_eq!(asked(&came), ["Gym (1)", "Gym (2)"]);
        },
    )
}

/// Stopped, and what had been done by then is told.
#[test]
fn a_stop_ends_it() {
    let _com = events::Apartment::enter();
    let stand = music();
    let here = inside::inside_of(&stand);
    here.stop.stop();
    let came = work::work(&here, &wish(song("blue harbour"), Then::Play));
    assert_eq!(came.outcome, Outcome::Stopped);
    assert!(stand.log().is_empty());
    let here = inside::inside_of(&stand);
    stand.room().juke.fault = Some(("search", Ok(Said::Stopped { back: None })));
    let came = work::work(&here, &wish(song("blue harbour"), Then::Play));
    assert_eq!(came.outcome, Outcome::Stopped);
    assert_eq!(stand.log(), ["search blue harbour in 3"]);
}
