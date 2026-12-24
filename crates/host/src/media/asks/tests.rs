//! The player here is this test program itself, started once more with a
//! window nobody sees. `may_touch` lets a test work no other.
use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
};
use windows::{
    core::{w, PCWSTR},
    Foundation::TimeSpan,
    Media::*,
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::{Threading::GetCurrentThreadId, WinRT::ISystemMediaTransportControlsInterop},
        UI::{Shell::SetCurrentProcessExplicitAppUserModelID, WindowsAndMessaging::*},
    },
};

fn row(player: &str, plays: bool, current: bool) -> Row {
    Row {
        player: player.into(),
        plays,
        current,
    }
}
fn app(exe: &str) -> Which {
    Which::Named(AppId {
        name: exe.into(),
        family: None,
        exe: format!(r"C:\Apps\{exe}.exe").into(),
    })
}
/// "Pause Spotify" while a video plays in the browser means Spotify. Without a
/// name the one that plays is meant, whichever Windows holds for the current.
#[test]
fn the_named_player_then_the_one_that_plays_then_the_last() {
    let video = [
        row("Spotify.exe", false, false),
        row("Vivaldi.AB12", true, true),
    ];
    assert_eq!(pick(&video, &app("spotify"), ""), Some(0));
    assert_eq!(pick(&video, &Which::Any, "Spotify.exe"), Some(1));
    assert_eq!(pick(&video, &app("deezer"), ""), None);
    assert_eq!(
        pick(&video, &Which::This("Vivaldi.AB12".into()), ""),
        Some(1)
    );
    let music = [
        row("Vivaldi.AB12", false, true),
        row("Spotify.exe", true, false),
    ];
    assert_eq!(pick(&music, &Which::Any, "Vivaldi.AB12"), Some(1));
    let rest = [
        row("Vivaldi.AB12", false, true),
        row("Spotify.exe", false, false),
    ];
    assert_eq!(pick(&rest, &Which::Any, "Spotify.exe"), Some(1));
    assert_eq!(pick(&rest, &Which::Any, "gone.exe"), Some(0));
    assert_eq!(pick(&[], &Which::Any, ""), None);
    // Both play: the one that has the media keys.
    let both = [
        row("Spotify.exe", true, false),
        row("Vivaldi.AB12", true, true),
    ];
    assert_eq!(pick(&both, &Which::Any, "Spotify.exe"), Some(1));
}
#[test]
fn apple_music_has_its_album_in_the_artist() {
    let apple = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
    let split = |player: &str, artist: &str, album: &str| {
        let (artist, album) = credits(player, artist.into(), album.into());
        format!("{artist}|{album}")
    };
    assert_eq!(split(apple, "Queen \u{2014} Jazz", ""), "Queen|Jazz");
    assert_eq!(split(apple, "Queen \u{2014} Jazz", "Other"), "Queen|Other");
    assert_eq!(split(apple, "Queen", ""), "Queen|");
    let whole = "Queen \u{2014} Jazz|";
    assert_eq!(split("Spotify.exe", "Queen \u{2014} Jazz", ""), whole);
}

fn song(title: &str, position: f32, report: i64) -> Facts {
    Facts {
        playing: Playing {
            title: title.into(),
            state: State::Playing,
            position: Some(position),
            length: 200.,
            shuffle: Some(false),
            repeat: Some(Key::RepeatOff),
            ..Default::default()
        },
        report: (report, 0),
        ..Default::default()
    }
}
/// The state decides, and a report of the player that shows something else is
/// no sign that it did as it was told.
#[test]
fn only_what_follows_counts_as_done() {
    let before = song("One", 60., 1);
    let done = |key, now: &Facts| followed(key, &before, Some(now), 0.5);
    let other = song("Two", 0., 2);
    // The player reports a second later, still in the same song.
    let same = song("One", 61., 2);
    let anew = song("One", 0.5, 2);
    for key in [Key::Next, Key::Previous] {
        assert!(done(key, &other) && done(key, &anew) && !done(key, &same));
        assert!(!done(key, &before));
        // Between two songs there may be no title for a moment.
        assert!(!done(key, &song("", 70., 2)));
    }
    assert!(done(Key::Seek(120), &song("One", 121., 2)));
    assert!(!done(Key::Seek(120), &same));
    assert!(done(Key::Skip(-30), &song("One", 30.4, 2)));
    assert!(!done(Key::Skip(-30), &same));
    // A short skip lies within what a player tells anyway: it takes a report.
    assert!(!done(Key::Skip(1), &before) && done(Key::Skip(1), &same));

    let mut paused = before.clone();
    paused.playing.state = State::Paused;
    assert!(done(Key::Pause, &paused) && !done(Key::Pause, &before));
    assert!(!done(Key::Stop, &paused) && !done(Key::Play, &paused));
    // One that is about to play is not to be heard yet.
    let mut soon = before.clone();
    soon.changing = true;
    assert!(!done(Key::Play, &soon) && !done(Key::Pause, &soon));
    // Only a stop may take the player away.
    assert!(followed(Key::Stop, &before, None, 0.5));
    assert!(!followed(Key::Pause, &before, None, 0.5));

    let mut mixed = before.clone();
    mixed.playing.shuffle = Some(true);
    mixed.playing.repeat = Some(Key::RepeatAll);
    assert!(done(Key::Shuffle(true), &mixed) && !done(Key::Shuffle(true), &before));
    assert!(done(Key::RepeatAll, &mixed) && !done(Key::RepeatOne, &mixed));
    // A player that does not say has not shown it.
    let mut silent = before.clone();
    silent.playing.shuffle = None;
    assert!(!done(Key::Shuffle(true), &silent) && !done(Key::Shuffle(false), &silent));
}
#[test]
fn a_seek_stays_in_the_song_and_knows_its_way_back() {
    let mut now = song("One", 60., 1);
    let to = |key, now: &Facts| target(key, &now.playing);
    assert_eq!(to(Key::Seek(500), &now), Some(200.));
    assert_eq!(to(Key::Skip(-90), &now), Some(0.));
    assert_eq!(to(Key::Skip(15), &now), Some(75.));
    now.offers = Offers {
        play: true,
        pause: true,
        next: true,
        seek: true,
        shuffle: true,
        ..Default::default()
    };
    assert_eq!(back(Key::Skip(15), &now, &now), Some(Key::Seek(60)));
    assert_eq!(back(Key::Pause, &now, &now), Some(Key::Play));
    assert_eq!(
        back(Key::Shuffle(true), &now, &now),
        Some(Key::Shuffle(false))
    );
    // This one has no way back to the song before.
    assert_eq!(back(Key::Next, &now, &now), None);
    // "Previous" went to the start of the same song, so back is a place in it.
    assert_eq!(back(Key::Previous, &now, &now), Some(Key::Seek(60)));
    now.playing.position = None;
    assert_eq!(to(Key::Skip(15), &now), None);
}
/// A test is never armed, so it can work the player it started and no other.
#[test]
fn a_foreign_player_is_not_touched() {
    assert!(!hardware::armed());
    for foreign in [
        "Spotify.exe",
        "Vivaldi.AB12",
        "AppleInc.AppleMusicWin_x!App",
        "",
    ] {
        assert!(!may_touch(foreign), "{foreign}")
    }
    assert!(may_touch("Sable.Test.One"));
}
#[test]
fn a_call_that_hangs_ends_with_its_time_or_the_stop() {
    let stop = Stop::default();
    let began = Instant::now();
    let kept = Mutex::new(None);
    let hangs = |done: Done<bool>| {
        *kept.lock().unwrap() = Some(done);
        Ok(())
    };
    let short = Duration::from_millis(80);
    assert_eq!(within(short, &stop, hangs), None);
    assert!(began.elapsed() >= short);
    stop.stop();
    assert_eq!(within(Duration::from_secs(20), &stop, hangs), None);
    assert!(began.elapsed() < Duration::from_secs(5));
    let stop = Stop::default();
    let answers = |done: Done<bool>| {
        done(Some(true));
        Ok(())
    };
    assert_eq!(within(short, &stop, answers), Some(true));
}

// ---- A player of our own ----

const SONGS: [&str; 3] = ["Sable test one", "Sable test two", "Sable test three"];
struct Song {
    controls: SystemMediaTransportControls,
    index: usize,
    /// Does nothing it is told.
    deaf: bool,
    /// Takes its session away with a stop.
    leaves: bool,
}
impl Song {
    fn show(&self) -> Result<()> {
        let words = self.controls.DisplayUpdater()?;
        words.SetType(MediaPlaybackType::Music)?;
        let song = words.MusicProperties()?;
        song.SetTitle(&HSTRING::from(SONGS[self.index]))?;
        song.SetArtist(&HSTRING::from("Sable"))?;
        words.Update()
    }
    fn at(&self, second: i64) -> Result<()> {
        let time = |second: i64| TimeSpan {
            Duration: second * 10_000_000,
        };
        let line = SystemMediaTransportControlsTimelineProperties::new()?;
        line.SetStartTime(time(0))?;
        line.SetMinSeekTime(time(0))?;
        line.SetEndTime(time(200))?;
        line.SetMaxSeekTime(time(200))?;
        line.SetPosition(time(second))?;
        self.controls.UpdateTimelineProperties(&line)
    }
    fn press(&mut self, button: SystemMediaTransportControlsButton) -> Result<()> {
        use SystemMediaTransportControlsButton as B;
        if self.deaf {
            return Ok(());
        }
        let c = &self.controls;
        let step = match button {
            B::Play => return c.SetPlaybackStatus(MediaPlaybackStatus::Playing),
            B::Pause => return c.SetPlaybackStatus(MediaPlaybackStatus::Paused),
            B::Stop if self.leaves => return c.SetIsEnabled(false),
            B::Stop => return c.SetPlaybackStatus(MediaPlaybackStatus::Stopped),
            B::Next => 1,
            B::Previous => SONGS.len() - 1,
            _ => return Ok(()),
        };
        self.index = (self.index + step) % SONGS.len();
        self.show()?;
        self.at(0)
    }
}
/// What `SABLE_TEST_PLAYER` says: a name, the state it begins in, and what it
/// can do beyond play, pause and next.
fn play(plan: &str) -> Result<()> {
    let mut words = plan.split(' ');
    let name = words.next().unwrap_or_default();
    let status = match words.next() {
        Some("playing") => MediaPlaybackStatus::Playing,
        Some("paused") => MediaPlaybackStatus::Paused,
        _ => MediaPlaybackStatus::Stopped,
    };
    let can: Vec<&str> = words.collect();
    let can = |what: &str| can.contains(&what);
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(name))?;
        RoInitialize(RO_INIT_MULTITHREADED)?;
        // Never shown. Windows only wants to know whose player it is.
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        let c = controls(window)?;
        c.SetIsPlayEnabled(true)?;
        c.SetIsPauseEnabled(true)?;
        c.SetIsNextEnabled(true)?;
        c.SetIsPreviousEnabled(can("all"))?;
        c.SetIsStopEnabled(can("all"))?;
        let song = Arc::new(Mutex::new(Song {
            controls: c.clone(),
            index: 0,
            deaf: can("deaf"),
            leaves: can("leaves"),
        }));
        let pressed = song.clone();
        c.ButtonPressed(
            &TypedEventHandler::new(
                move |_,
                      args: windows::core::Ref<
                    SystemMediaTransportControlsButtonPressedEventArgs,
                >| { pressed.lock().unwrap().press(args.ok()?.Button()?) },
            ),
        )?;
        if can("all") {
            let here = c.clone();
            c.ShuffleEnabledChangeRequested(&TypedEventHandler::new(
                move |_, args: windows::core::Ref<ShuffleEnabledChangeRequestedEventArgs>| {
                    here.SetShuffleEnabled(args.ok()?.RequestedShuffleEnabled()?)
                },
            ))?;
            let here = c.clone();
            c.AutoRepeatModeChangeRequested(&TypedEventHandler::new(
                move |_, args: windows::core::Ref<AutoRepeatModeChangeRequestedEventArgs>| {
                    here.SetAutoRepeatMode(args.ok()?.RequestedAutoRepeatMode()?)
                },
            ))?;
            let sought = song.clone();
            c.PlaybackPositionChangeRequested(&TypedEventHandler::new(
                move |_, args: windows::core::Ref<PlaybackPositionChangeRequestedEventArgs>| {
                    let to = args.ok()?.RequestedPlaybackPosition()?;
                    sought.lock().unwrap().at(to.Duration / 10_000_000)
                },
            ))?;
        }
        c.SetIsEnabled(true)?;
        c.SetPlaybackStatus(status)?;
        song.lock().unwrap().show()?;
        song.lock().unwrap().at(60)?;
        println!("ready");
        let thread = GetCurrentThreadId();
        std::thread::spawn(move || {
            // It ends when the test does.
            let _ = std::io::stdin().read_line(&mut String::new());
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        });
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
        c.SetIsEnabled(false)?;
        DestroyWindow(window)
    }
}
fn controls(window: HWND) -> Result<SystemMediaTransportControls> {
    type Class = SystemMediaTransportControls;
    let door = windows::core::factory::<Class, ISystemMediaTransportControlsInterop>()?;
    unsafe { door.GetForWindow(window) }
}
#[test]
#[ignore = "The other half of the test below: it starts this"]
fn a_test_player() {
    if let Ok(plan) = std::env::var("SABLE_TEST_PLAYER") {
        play(&plan).unwrap()
    }
}
struct Own {
    child: Child,
    name: String,
    _said: BufReader<ChildStdout>,
}
impl Own {
    fn start(name: &str, plan: &str) -> Self {
        let name = format!("Sable.Test.{name}{}", std::process::id());
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["media::asks::tests::a_test_player", "--exact"])
            .args(["--ignored", "--nocapture"])
            .env("SABLE_TEST_PLAYER", format!("{name} {plan}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains("ready") {
            line.clear();
            assert!(said.read_line(&mut line).unwrap() > 0, "it ended at once")
        }
        Self {
            child,
            name,
            _said: said,
        }
    }
    fn which(&self) -> Which {
        Which::This(self.name.clone())
    }
}
impl Drop for Own {
    fn drop(&mut self) {
        if let Some(mut end) = self.child.stdin.take() {
            let _ = writeln!(end);
        }
        let _ = self.child.wait();
    }
}
/// Waits until Windows shows the player, with all it was told of it.
fn shown(players: &Players, own: &Own) -> Playing {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let all = players.all(&Stop::default());
        let one = all.into_iter().find(|p| p.player == own.name);
        if let Some(one) = one.filter(|p| !p.title.is_empty() && p.position.is_some()) {
            return one;
        }
        assert!(Instant::now() < end, "Windows never showed the player");
        std::thread::sleep(Duration::from_millis(20))
    }
}
/// Every key on real players of our own, one of which hears nothing. It shows
/// a test song on the Notch of a running Sable for a few seconds, so it does
/// not start while somebody else plays.
#[test]
#[ignore = "Shows three test players to Windows for a few seconds"]
fn a_player_does_as_it_is_asked() {
    let stop = Stop::default();
    let players = Players::default();
    let busy = players.all(&stop).iter().any(|p| p.state == State::Playing);
    assert!(!busy, "somebody is listening to something: run it later");

    let one = Own::start("One", "playing all");
    let two = Own::start("Two", "stopped");
    let deaf = Own::start("Deaf", "paused deaf");
    let first = shown(&players, &one);
    assert_eq!(
        (first.title.as_str(), first.state),
        (SONGS[0], State::Playing)
    );
    // A stopped player is a player.
    assert_eq!(shown(&players, &two).state, State::Stopped);
    assert_eq!(shown(&players, &deaf).state, State::Paused);

    let mut times = vec![];
    let mut ask = |which: &Which, key| {
        let began = Instant::now();
        let answer = players.ask(which, key, &stop);
        times.push((key, began.elapsed().as_secs_f64() * 1000.));
        answer
    };
    let done = |answer: Answer| match answer {
        Answer::Done { now, back } => (now, back.map(|b| b.key)),
        other => panic!("not done: {other:?}"),
    };
    // Unnamed, it is the one that plays, though another came later.
    assert!(matches!(ask(&Which::Any, Key::Now), Answer::Already(p) if p.player == one.name));
    let to = one.which();
    assert!(matches!(ask(&to, Key::Play), Answer::Already(_)));
    let (now, back) = done(ask(&to, Key::Pause));
    assert_eq!((now.state, back), (State::Paused, Some(Key::Play)));
    assert!(matches!(ask(&to, Key::Pause), Answer::Already(_)));
    // Nobody plays. The last that did is meant.
    let (now, _) = done(ask(&Which::Any, Key::Play));
    assert_eq!(
        (now.player.as_str(), now.state),
        (one.name.as_str(), State::Playing)
    );
    let (now, back) = done(ask(&to, Key::Next));
    assert_eq!((now.title.as_str(), back), (SONGS[1], Some(Key::Previous)));
    let (now, back) = done(ask(&to, Key::Previous));
    assert_eq!((now.title.as_str(), back), (SONGS[0], Some(Key::Next)));
    let (now, _) = done(ask(&to, Key::Seek(120)));
    assert!((now.position.unwrap() - 120.).abs() < 3.);
    let (now, back) = done(ask(&to, Key::Skip(-30)));
    assert!((now.position.unwrap() - 90.).abs() < 3.);
    assert!(matches!(back, Some(Key::Seek(118..=123))));
    let (now, back) = done(ask(&to, Key::Shuffle(true)));
    assert_eq!((now.shuffle, back), (Some(true), Some(Key::Shuffle(false))));
    let (now, back) = done(ask(&to, Key::RepeatOne));
    assert_eq!(
        (now.repeat, back),
        (Some(Key::RepeatOne), Some(Key::RepeatOff))
    );
    let (now, back) = done(ask(&to, Key::Stop));
    assert_eq!((now.state, back), (State::Stopped, Some(Key::Play)));

    // The second player is stopped, and does less. A key it does not offer is
    // an answer of its own, for its window to take over.
    let to = two.which();
    for key in [
        Key::Previous,
        Key::Stop,
        Key::Seek(10),
        Key::Shuffle(true),
        Key::RepeatAll,
        Key::Favourite(true),
    ] {
        let answer = ask(&to, key);
        let already = key == Key::Stop && matches!(answer, Answer::Already(_));
        assert!(
            already || matches!(answer, Answer::NotOffered(_)),
            "{key:?} {answer:?}"
        );
    }
    assert_eq!(done(ask(&to, Key::Play)).0.state, State::Playing);
    // The other one is untouched by all of this.
    assert_eq!(shown(&players, &one).state, State::Stopped);

    // One that takes the order and does nothing is not called done.
    let began = Instant::now();
    assert!(matches!(ask(&deaf.which(), Key::Play), Answer::Unsure(p) if p.state == State::Paused));
    assert!(began.elapsed() >= STATE && began.elapsed() < STATE + CALL);
    // The stop ends the wait for it.
    let (other, began) = (stop.clone(), Instant::now());
    let hand = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        other.stop()
    });
    assert_eq!(
        players.ask(&deaf.which(), Key::Next, &stop),
        Answer::Stopped
    );
    assert!(began.elapsed() < Duration::from_millis(900));
    hand.join().unwrap();
    let gone = two.which();
    drop(two);
    let stop = Stop::default();
    let end = Instant::now() + Duration::from_secs(5);
    while players.ask(&gone, Key::Now, &stop) != Answer::NoPlayer {
        assert!(Instant::now() < end, "a player that ended is still there")
    }
    for (key, ms) in times {
        println!("{key:?}: {ms:.1} ms")
    }
}
/// The Notch goes on drawing the current player as before: its place in the
/// song while it rests in one, and nothing once it stopped. The listener and
/// the asks know the same players.
#[test]
#[ignore = "Shows a test player to Windows for a second"]
fn the_notch_draws_what_it_drew() {
    let mut monitor = super::super::Monitor::default();
    monitor.start();
    let own = Own::start("Drawn", "paused all");
    let updates = monitor.updates.as_ref().unwrap();
    let until = |test: &dyn Fn(&island::Player) -> bool| loop {
        let player = updates.recv_timeout(Duration::from_secs(10));
        let player = player.expect("the Notch was not told");
        if test(&player) {
            return player;
        }
    };
    let drawn = until(&|p| p.title == SONGS[0] && p.duration > 0. && p.buttons == [true; 3]);
    assert_eq!((drawn.artist.as_str(), drawn.duration), ("Sable", 200.));
    assert!(drawn.position == 60. && drawn.rate == 0. && drawn.seek);
    let ask = |key| monitor.players.ask(&own.which(), key, &Stop::default());
    assert!(matches!(ask(Key::Play), Answer::Done { .. }));
    assert_eq!(until(&|p| p.rate > 0.).title, SONGS[0]);
    assert!(matches!(ask(Key::Stop), Answer::Done { .. }));
    until(&|p| p.title.is_empty());
}
/// A player that takes its session away has stopped.
#[test]
#[ignore = "Shows a test player to Windows for a second"]
fn a_player_that_leaves_has_stopped() {
    let (stop, players) = (Stop::default(), Players::default());
    let own = Own::start("Leaves", "paused all leaves");
    shown(&players, &own);
    match players.ask(&own.which(), Key::Stop, &stop) {
        Answer::Done { now, back } => assert_eq!((now.state, back), (State::Stopped, None)),
        other => panic!("{other:?}"),
    }
}
