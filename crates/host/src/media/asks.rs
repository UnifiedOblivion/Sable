//! What a person asks of a player, through the session it shows Windows. Every
//! player is within reach, not only the one Windows holds for the current one,
//! and what came of it is told from the state or the title that follows.
//!
//! An ask waits on the thread it is made on, a worker's. It borrows what the
//! listener already holds and leaves nothing behind.
use platform_win::{hardware, sound::AppId};
use std::{
    sync::{mpsc, Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use voice::acts::{Key, Stop};
use windows::{
    core::{Result, HSTRING},
    Foundation::TypedEventHandler,
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackControls as Controls,
            GlobalSystemMediaTransportControlsSessionPlaybackInfo as Info,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode as Repeat,
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

/// How long a player may take to answer a call. A hung one never does.
const CALL: Duration = Duration::from_secs(2);
/// How long its state may take to follow, and how long another title.
const STATE: Duration = Duration::from_secs(2);
const TITLE: Duration = Duration::from_secs(5);
/// A player that says no can have done it all the same.
const REFUSED: Duration = Duration::from_millis(300);
/// How often a wait looks whether it was stopped.
const LOOK: Duration = Duration::from_millis(50);
/// Players tell their position in steps, and some only by the second.
const NEAR: f32 = 2.;
/// The sound and the words of Apple Music both need its package.
const APPLE: &str = "AppleInc.AppleMusicWin_";

#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    Named(AppId),
    /// One player by the name it gives itself, for a way back.
    This(String),
    /// The one that plays, else the one that played last.
    Any,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    Playing,
    Paused,
    /// Still a player: it can be told to play.
    #[default]
    Stopped,
}
/// A player and what it plays. The words are material: they are shown, and
/// never an order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing {
    /// The name the player gives itself. `AppId::of_player` finds its app.
    pub player: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub state: State,
    /// In seconds. `None` where the player does not tell.
    pub position: Option<f32>,
    pub length: f32,
    pub shuffle: Option<bool>,
    /// `RepeatOff`, `RepeatOne` or `RepeatAll`.
    pub repeat: Option<Key>,
}
/// What to ask, and of whom, to take an ask back.
#[derive(Clone, Debug, PartialEq)]
pub struct Back {
    pub player: String,
    pub key: Key,
    /// The song it leads away from, where it is about songs. In another one
    /// the same key goes somewhere else.
    pub title: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Done {
        now: Playing,
        back: Option<Back>,
    },
    /// It was so, and nothing was sent. Also the answer to `Now`.
    Already(Playing),
    /// The player does not let Windows do this. Its own window may.
    NotOffered(Playing),
    /// It was sent, and the state did not follow in time.
    Unsure(Playing),
    /// No player, or the named one has shown Windows nothing yet.
    NoPlayer,
    /// This process may not work a player: a proof or a test.
    Off,
    Stopped,
}

/// Whether this process may work a player. Sable may in a session, a proof
/// never, a test only the player it started itself.
fn may_touch(player: &str) -> bool {
    hardware::armed() || cfg!(test) && player.starts_with("Sable.Test.")
}

/// An apartment for the length of an ask. The answers of a player come on
/// threads of Windows, so this one may sleep.
struct Apartment(bool);
impl Apartment {
    fn enter() -> Self {
        Self(unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok())
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() }
        }
    }
}
type Done<T> = Box<dyn FnOnce(Option<T>) + Send>;
/// Starts a call and waits for its answer. `None` where none came in time.
fn within<T: Send + 'static>(
    limit: Duration,
    stop: &Stop,
    start: impl FnOnce(Done<T>) -> Result<()>,
) -> Option<T> {
    let (tell, told) = mpsc::channel();
    start(Box::new(move |answer| {
        let _ = tell.send(answer);
    }))
    .ok()?;
    let end = Instant::now() + limit;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match told.recv_timeout(left.min(LOOK)) {
            Ok(answer) => return answer,
            Err(mpsc::RecvTimeoutError::Timeout) if !left.is_zero() && !stop.stopped() => {}
            Err(_) => return None,
        }
    }
}

/// Where a song stands, as the player last told it.
pub struct Line {
    pub start: i64,
    pub length: f32,
    /// By now, a while after it was told.
    pub position: f32,
    /// Changes with every report.
    report: (i64, i64),
}
/// `None` where the player tells no length.
pub fn line(session: &Session, rate: f32) -> Result<Option<Line>> {
    let Ok(t) = session.GetTimelineProperties() else {
        return Ok(None);
    };
    let start = t.StartTime()?.Duration;
    let span = t.EndTime()?.Duration.saturating_sub(start);
    if !(1..=10_000_000 * 86400 * 30i64).contains(&span) {
        return Ok(None);
    }
    let length = span as f32 / 1e7;
    let told = t.Position()?.Duration;
    let mut position = told.saturating_sub(start).clamp(0, span) as f32 / 1e7;
    let at = t.LastUpdatedTime().map_or(0, |at| at.UniversalTime);
    let unix = at.saturating_sub(116444736000000000) as f64 / 1e7;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let elapsed = now.unwrap_or_default().as_secs_f64() - unix;
    if (0.0..length as f64).contains(&elapsed) {
        position += elapsed as f32 * rate;
    }
    Ok(Some(Line {
        start,
        length,
        position,
        report: (at, told),
    }))
}
/// How fast it plays, and zero while it does not.
pub fn rate(state: &Info) -> Result<f32> {
    if state.PlaybackStatus()? != Status::Playing {
        return Ok(0.);
    }
    let rate = state.PlaybackRate().and_then(|r| r.Value());
    Ok(rate.unwrap_or(1.).clamp(0.1, 16.) as f32)
}

/// What a player lets Windows do now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Offers {
    play: bool,
    pause: bool,
    next: bool,
    previous: bool,
    stop: bool,
    seek: bool,
    shuffle: bool,
    repeat: bool,
}
impl Offers {
    fn read(c: &Controls) -> Self {
        Self {
            play: c.IsPlayEnabled().unwrap_or(false),
            pause: c.IsPauseEnabled().unwrap_or(false),
            next: c.IsNextEnabled().unwrap_or(false),
            previous: c.IsPreviousEnabled().unwrap_or(false),
            stop: c.IsStopEnabled().unwrap_or(false),
            seek: c.IsPlaybackPositionEnabled().unwrap_or(false),
            shuffle: c.IsShuffleEnabled().unwrap_or(false),
            repeat: c.IsRepeatEnabled().unwrap_or(false),
        }
    }
    fn has(&self, key: Key) -> bool {
        match key {
            Key::Play => self.play,
            Key::Pause => self.pause,
            Key::Next => self.next,
            Key::Previous => self.previous,
            Key::Stop => self.stop,
            Key::Seek(_) | Key::Skip(_) => self.seek,
            Key::Shuffle(_) => self.shuffle,
            Key::RepeatOff | Key::RepeatOne | Key::RepeatAll => self.repeat,
            // Windows has no word for it. The player's own window does.
            Key::Favourite(_) => false,
            Key::Now => true,
        }
    }
}
/// A player as it is now.
#[derive(Clone, Debug, Default)]
struct Facts {
    playing: Playing,
    /// Between two songs, or about to begin: not to be heard yet.
    changing: bool,
    offers: Offers,
    start: i64,
    report: (i64, i64),
}
impl Facts {
    /// `words` are the title and all that belongs to it from an earlier look,
    /// where they cannot have changed or do not matter.
    fn read(session: &Session, words: Option<&Playing>, stop: &Stop) -> Option<Self> {
        let state = session.GetPlaybackInfo().ok()?;
        let status = state.PlaybackStatus().ok()?;
        if status == Status::Closed {
            return None;
        }
        let mut playing = match words {
            Some(words) => words.clone(),
            None => Self::words(session, stop)?,
        };
        playing.state = match status {
            Status::Playing | Status::Changing => State::Playing,
            Status::Paused => State::Paused,
            _ => State::Stopped,
        };
        let line = line(session, rate(&state).ok()?).ok().flatten();
        playing.position = line.as_ref().map(|l| l.position.min(l.length));
        playing.length = line.as_ref().map_or(0., |l| l.length);
        playing.shuffle = state.IsShuffleActive().and_then(|v| v.Value()).ok();
        let repeat = state.AutoRepeatMode().and_then(|v| v.Value()).ok();
        playing.repeat = repeat.map(|mode| match mode {
            Repeat::Track => Key::RepeatOne,
            Repeat::List => Key::RepeatAll,
            _ => Key::RepeatOff,
        });
        let mut offers = Offers::read(&state.Controls().ok()?);
        // There is nowhere to go in a song without a length.
        offers.seek &= line.is_some();
        Some(Self {
            playing,
            changing: status == Status::Changing,
            offers,
            start: line.as_ref().map_or(0, |l| l.start),
            report: line.map_or((0, 0), |l| l.report),
        })
    }
    fn words(session: &Session, stop: &Stop) -> Option<Playing> {
        let player = session.SourceAppUserModelId().ok()?.to_string();
        let info = within(CALL, stop, |done| {
            session
                .TryGetMediaPropertiesAsync()?
                .when(move |info| done(info.ok()))
        });
        if stop.stopped() {
            return None;
        }
        // One that tells no title can still be paused.
        let Some(info) = info else {
            return Some(Playing {
                player,
                ..Default::default()
            });
        };
        let text = |text: Result<HSTRING>| text.unwrap_or_default().to_string();
        let (artist, album) = credits(&player, text(info.Artist()), text(info.AlbumTitle()));
        Some(Playing {
            title: text(info.Title()),
            artist: match artist.is_empty() {
                true => text(info.Subtitle()),
                false => artist,
            },
            album,
            player,
            ..Default::default()
        })
    }
}
/// Apple Music writes "Artist — Album" where only the artist belongs.
fn credits(player: &str, artist: String, album: String) -> (String, String) {
    match artist.split_once(" \u{2014} ") {
        Some((one, other)) if player.starts_with(APPLE) => {
            let album = if album.is_empty() { other } else { &album };
            (one.into(), album.into())
        }
        _ => (artist, album),
    }
}
/// The second of the song that a seek or a skip goes to.
fn target(key: Key, now: &Playing) -> Option<f32> {
    let to = match key {
        Key::Seek(second) => second as f32,
        Key::Skip(seconds) => now.position? + seconds as f32,
        _ => return None,
    };
    Some(to.clamp(0., now.length))
}
fn already(key: Key, now: &Facts) -> bool {
    let playing = &now.playing;
    match key {
        Key::Now => true,
        Key::Play => playing.state == State::Playing && !now.changing,
        Key::Pause => playing.state != State::Playing,
        Key::Stop => playing.state == State::Stopped,
        Key::Shuffle(on) => playing.shuffle == Some(on),
        Key::RepeatOff | Key::RepeatOne | Key::RepeatAll => playing.repeat == Some(key),
        _ => false,
    }
}
/// Whether what is there now shows that it was done. `after` is how long ago
/// it was sent, for a song goes on meanwhile.
fn followed(key: Key, before: &Facts, now: Option<&Facts>, after: f32) -> bool {
    let Some(now) = now else {
        // A player may take its session away as it stops.
        return key == Key::Stop;
    };
    let (old, new) = (&before.playing, &now.playing);
    let words = |p: &Playing| (p.title.clone(), p.artist.clone(), p.album.clone());
    let other = !new.title.is_empty() && words(old) != words(new);
    let told = before.report != now.report;
    match key {
        // Back at the start is what "previous" does in the middle of a song,
        // and "next" where one song repeats.
        Key::Next | Key::Previous => {
            let anew = old.position.is_some_and(|p| p > 3.) && new.position.is_some_and(|p| p < 3.);
            other || (told && anew)
        }
        // Past the end the next song begins.
        Key::Seek(_) | Key::Skip(_) => {
            let to = target(key, old);
            let near = to.zip(new.position).is_some_and(|(to, at)| {
                let late = if new.state == State::Playing {
                    after
                } else {
                    0.
                };
                (-NEAR..=NEAR + late).contains(&(at - to))
            });
            other || (told && near)
        }
        _ => already(key, now),
    }
}
/// What takes an ask back, where the player offers it.
fn back(key: Key, before: &Facts, now: &Facts) -> Option<Key> {
    let old = &before.playing;
    let back = match key {
        Key::Play => Key::Pause,
        Key::Pause | Key::Stop => Key::Play,
        Key::Next => Key::Previous,
        Key::Previous if old.title != now.playing.title => Key::Next,
        Key::Previous | Key::Seek(_) | Key::Skip(_) => Key::Seek(old.position? as u32),
        // Many players tell neither before it was switched on once.
        Key::Shuffle(_) => Key::Shuffle(old.shuffle.unwrap_or(false)),
        Key::RepeatOff | Key::RepeatOne | Key::RepeatAll => old.repeat.unwrap_or(Key::RepeatOff),
        Key::Favourite(_) | Key::Now => return None,
    };
    (back != key && now.offers.has(back)).then_some(back)
}
fn send(session: &Session, key: Key, before: &Facts, stop: &Stop) -> Option<bool> {
    within(CALL, stop, |done| {
        let sent = match key {
            Key::Play => session.TryPlayAsync(),
            Key::Pause => session.TryPauseAsync(),
            Key::Next => session.TrySkipNextAsync(),
            Key::Previous => session.TrySkipPreviousAsync(),
            Key::Stop => session.TryStopAsync(),
            Key::Shuffle(on) => session.TryChangeShuffleActiveAsync(on),
            Key::RepeatOff => session.TryChangeAutoRepeatModeAsync(Repeat::None),
            Key::RepeatOne => session.TryChangeAutoRepeatModeAsync(Repeat::Track),
            Key::RepeatAll => session.TryChangeAutoRepeatModeAsync(Repeat::List),
            Key::Seek(_) | Key::Skip(_) | Key::Favourite(_) | Key::Now => {
                let to = target(key, &before.playing).unwrap_or(0.) as f64 * 1e7;
                session.TryChangePlaybackPositionAsync(before.start.saturating_add(to as i64))
            }
        }?;
        sent.when(move |taken| done(taken.ok()))
    })
}
/// Rings at each change of one player, until it is dropped.
struct Events<'a> {
    session: &'a Session,
    tokens: [Option<i64>; 3],
}
impl<'a> Events<'a> {
    fn listen(session: &'a Session, ring: &mpsc::Sender<()>) -> Self {
        macro_rules! rings {
            () => {{
                let ring = ring.clone();
                &TypedEventHandler::new(move |_, _| {
                    let _ = ring.send(());
                    Ok(())
                })
            }};
        }
        let tokens = [
            session.PlaybackInfoChanged(rings!()).ok(),
            session.TimelinePropertiesChanged(rings!()).ok(),
            session.MediaPropertiesChanged(rings!()).ok(),
        ];
        Self { session, tokens }
    }
}
impl Drop for Events<'_> {
    fn drop(&mut self) {
        let [info, line, words] = self.tokens;
        let s = self.session;
        let _ = info.map(|token| s.RemovePlaybackInfoChanged(token));
        let _ = line.map(|token| s.RemoveTimelinePropertiesChanged(token));
        let _ = words.map(|token| s.RemoveMediaPropertiesChanged(token));
    }
}

struct Row {
    player: String,
    plays: bool,
    /// The one Windows gives the media keys to.
    current: bool,
}
/// The player that is meant: of those that fit, the one that plays, else the
/// last that did.
fn pick(rows: &[Row], which: &Which, last: &str) -> Option<usize> {
    let fits = |row: &Row| match which {
        Which::Named(app) => app.plays_as(&row.player),
        Which::This(player) => row.player == *player,
        Which::Any => true,
    };
    let find = |test: &dyn Fn(&Row) -> bool| rows.iter().position(|r| fits(r) && test(r));
    find(&|r| r.plays && r.current)
        .or_else(|| find(&|r| r.plays))
        .or_else(|| find(&|r| r.player == last))
        .or_else(|| find(&|r| r.current))
        .or_else(|| find(&|_| true))
}

/// The players on this PC. Every copy asks the same ones.
#[derive(Clone, Default)]
pub struct Players(Arc<Known>);
#[derive(Default)]
struct Known {
    manager: OnceLock<Manager>,
    /// The player that was last heard to play, by the name it gives itself.
    last: Mutex<String>,
}
impl Players {
    /// The listener has this already. Making it takes 30 ms.
    pub fn know(&self, manager: &Manager) {
        let _ = self.0.manager.set(manager.clone());
    }
    pub fn heard(&self, session: &Session) {
        if let Ok(player) = session.SourceAppUserModelId() {
            self.remember(&player.to_string())
        }
    }
    fn remember(&self, player: &str) {
        if let Ok(mut last) = self.0.last.lock() {
            if *last != player {
                *last = player.into()
            }
        }
    }
    fn manager(&self, stop: &Stop) -> Option<Manager> {
        if let Some(known) = self.0.manager.get() {
            return Some(known.clone());
        }
        let made = within(CALL, stop, |done| {
            Manager::RequestAsync()?.when(move |made| done(made.ok()))
        })?;
        self.know(&made);
        Some(made)
    }
    fn find(&self, which: &Which, stop: &Stop) -> Option<Session> {
        let manager = self.manager(stop)?;
        let all: Vec<Session> = manager.GetSessions().ok()?.into_iter().collect();
        let current = manager.GetCurrentSession().ok();
        let rows: Vec<Row> = all
            .iter()
            .map(|s| Row {
                player: s.SourceAppUserModelId().unwrap_or_default().to_string(),
                plays: s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) == Ok(Status::Playing),
                current: current.as_ref() == Some(s),
            })
            .collect();
        let last = self.0.last.lock().map(|l| l.clone()).unwrap_or_default();
        pick(&rows, which, &last).map(|i| all[i].clone())
    }
    /// Every player that shows itself to Windows, stopped ones too.
    // No act needs them all yet.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn all(&self, stop: &Stop) -> Vec<Playing> {
        let _com = Apartment::enter();
        let all = self.manager(stop).and_then(|m| m.GetSessions().ok());
        let read = |s: Session| Some(Facts::read(&s, None, stop)?.playing);
        all.into_iter().flatten().filter_map(read).collect()
    }
    /// Asks one player for one thing and waits until its state shows it, five
    /// seconds at most. Call it on a worker.
    pub fn ask(&self, which: &Which, key: Key, stop: &Stop) -> Answer {
        let _com = Apartment::enter();
        let none = || match stop.stopped() {
            true => Answer::Stopped,
            false => Answer::NoPlayer,
        };
        let Some(session) = self.find(which, stop) else {
            return none();
        };
        let Some(before) = Facts::read(&session, None, stop) else {
            return none();
        };
        if already(key, &before) {
            return Answer::Already(before.playing);
        }
        if !before.offers.has(key) {
            return Answer::NotOffered(before.playing);
        }
        if !may_touch(&before.playing.player) {
            return Answer::Off;
        }
        if stop.stopped() {
            return Answer::Stopped;
        }
        self.remember(&before.playing.player);
        let (ring, rung) = mpsc::channel();
        let _events = Events::listen(&session, &ring);
        let sent = Instant::now();
        let taken = send(&session, key, &before, stop);
        let titled = matches!(key, Key::Next | Key::Previous | Key::Seek(_) | Key::Skip(_));
        let end = Instant::now()
            + match key {
                _ if taken == Some(false) => REFUSED,
                Key::Next | Key::Previous => TITLE,
                _ => STATE,
            };
        loop {
            let words = (!titled).then_some(&before.playing);
            let now = Facts::read(&session, words, stop);
            if followed(key, &before, now.as_ref(), sent.elapsed().as_secs_f32()) {
                let back = now.as_ref().and_then(|now| back(key, &before, now));
                let player = before.playing.player.clone();
                let title = now.as_ref().filter(|_| titled);
                let title = title.map(|now| now.playing.title.clone());
                return Answer::Done {
                    back: back.map(|key| Back { player, key, title }),
                    now: now.map_or(
                        Playing {
                            state: State::Stopped,
                            ..before.playing
                        },
                        |now| now.playing,
                    ),
                };
            }
            if stop.stopped() {
                return Answer::Stopped;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let now = now.map_or(before.playing, |now| now.playing);
                return match taken {
                    Some(false) => Answer::NotOffered(now),
                    _ => Answer::Unsure(now),
                };
            }
            let _ = rung.recv_timeout(left.min(LOOK));
            // A song that changes rings for each of its parts.
            while rung.try_recv().is_ok() {}
        }
    }
}

#[cfg(test)]
mod tests;
