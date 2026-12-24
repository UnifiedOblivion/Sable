//! Music by its name: a song, an album, an artist or a playlist is found in a
//! player, then played, shown or put into a playlist. Which door leads there
//! is written in the row of that player, and the doors are tried in one order
//! for all of them: what it shows Windows, its own links, its window.
//!
//! What a player shows is material. A title fills the place of a title, and
//! no word of it is ever an order, an app or an address.
use super::{
    already, done, inside, not,
    pc::{Front, Put, Shown, Stood, Window},
    sounds, unseen,
    work::{self, no, theirs, Here, Not, Way, Worked},
};
use crate::media::asks::{Answer, Back, Playing, State, Which};
use platform_win::{
    discovery::Application,
    hands::{
        self,
        player::{Lost, Order, Row, Said, Turn},
        Kind, Why,
    },
    players::{self, Parts, Player, Repeat},
    sound::AppId,
};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use voice::{
    acts::{self, Act, Key, Music, Offer, Outcome, Place, Then},
    apps::Among,
};

pub mod lookup;
mod pick;
use lookup::Of;
use pick::{Fit, Tune};

/// How long a player may take from its first window until it can be worked.
const READY: Duration = Duration::from_secs(10);
/// How long its playlists may come after that.
const COMES: Duration = Duration::from_secs(3);
/// How long until a song that was started shows itself to Windows.
const PLAYS: Duration = match cfg!(test) {
    true => Duration::from_millis(1500),
    false => Duration::from_secs(5),
};
/// How long a new song may take to stand in its list.
const LANDS: Duration = Duration::from_millis(2500);
const OPENS: Duration = match cfg!(test) {
    true => Duration::from_millis(200),
    false => Duration::from_secs(3),
};
const LOOK: Duration = Duration::from_millis(100);
/// Whoever waits for the outcome waits twenty seconds. What was not begun by
/// then is not begun any more.
const ALL: Duration = match cfg!(test) {
    // Others may be building beside a test, and nobody waits for it.
    true => Duration::from_secs(40),
    false => Duration::from_secs(16),
};

/// What Sable did in the window of a player, and what takes it back.
#[derive(Clone)]
pub enum Undoing {
    /// A part of the bar. With the song it was about, where it was about one.
    Turned {
        window: Window,
        app: String,
        parts: &'static Parts,
        turn: Turn,
        title: Option<String>,
    },
    /// A song that was put into a list.
    Added {
        window: Window,
        app: String,
        parts: &'static Parts,
        list: String,
        row: Row,
    },
}

enum Whose {
    App(String, Box<Application>, &'static Player),
    /// It is not installed here, and has a site.
    Site(&'static Player),
}
fn quoted(name: &str) -> String {
    format!("“{name}”")
}
/// The same act for one player.
fn with(act: &Act, player: &str) -> Act {
    match act.clone() {
        Act::Music { what, then, .. } => Act::Music {
            player: Some(player.to_owned()),
            what,
            then,
        },
        act => act,
    }
}
/// A question, and what is done for each of its answers.
fn which(asks: &str, all: Vec<(String, Act, Option<usize>)>) -> Not {
    let (mut answers, mut picks) = (vec![], vec![]);
    for (answer, act, nth) in all {
        if !answers.contains(&answer) {
            answers.push(answer);
            picks.push((act, nth))
        }
    }
    Box::new(Worked {
        picks,
        ..Outcome::Which {
            asks: asks.into(),
            answers,
        }
        .into()
    })
}
/// The player that is meant: the one that was named, else the one that plays,
/// else the last that Ask has used, else the only one there is.
fn whose(here: &Here, said: Option<&str>, act: &Act) -> Result<Whose, Not> {
    let app = |name: String, app: &Application| {
        let known = players::of(app).unwrap_or(&players::OTHER);
        Whose::App(name, Box::new(app.clone()), known)
    };
    if let Some(said) = said {
        return match here.app(said, Among::Installed) {
            Ok((name, found)) => Ok(app(name, found)),
            Err(no) => match (&no.outcome, players::called(said)) {
                (Outcome::Which { asks, answers }, _) => {
                    let each = answers.iter().map(|a| (a.clone(), with(act, a), None));
                    Err(which(asks, each.collect()))
                }
                (_, Some(known)) if !known.site.is_empty() => Ok(Whose::Site(known)),
                _ => Err(no),
            },
        };
    }
    let mut installed: Vec<(&Application, &'static Player)> = vec![];
    for app in here.known().entries() {
        let Some(known) = players::of(app) else {
            continue;
        };
        // One app can be listed twice. The one with a window is the one.
        match installed.iter_mut().find(|(_, k)| k.name == known.name) {
            Some((there, _)) if there.windows.is_empty() && !app.windows.is_empty() => *there = app,
            Some(_) => {}
            None => installed.push((app, known)),
        }
    }
    // What holds only the files of this PC is not asked for a song while
    // there is one that has them all.
    if installed.iter().any(|(_, known)| known.catalogue) {
        installed.retain(|(app, known)| known.catalogue || here.player.as_ref() == Some(&app.name))
    }
    let sessions = here.pc.players(&here.stop);
    let shown = |plays: bool| {
        let mut all = sessions.iter();
        all.find_map(|p| {
            let is = |(a, _): &&(&Application, _)| AppId::of(a).plays_as(&p.player);
            let of = installed.iter().find(is)?;
            ((p.state == State::Playing) == plays).then_some(*of)
        })
    };
    let last = || {
        let last = here.player.as_ref()?;
        installed.iter().find(|(a, _)| a.name == *last).copied()
    };
    let one = match installed.as_slice() {
        [one] => Some(*one),
        _ => shown(true).or_else(last).or_else(|| shown(false)),
    };
    match one {
        Some((found, _)) => Ok(app(found.name.clone(), found)),
        None if installed.is_empty() => Err(not("Couldn’t find a music player on this PC").into()),
        None => {
            let each = installed
                .iter()
                .map(|(a, _)| (a.name.clone(), with(act, &a.name), None));
            Err(which("Which player?", each.collect()))
        }
    }
}

/// One player, for the length of one act.
struct At<'a> {
    here: &'a Here,
    act: &'a Act,
    name: String,
    app: Box<Application>,
    id: AppId,
    known: &'static Player,
    window: Cell<Option<Window>>,
    /// What makes its window small again.
    small: RefCell<Option<Stood>>,
    /// Who was in front before.
    front: Front,
    /// There is something in it for the person to see.
    stays: Cell<bool>,
    /// Sable has just started it.
    cold: Cell<bool>,
    end: Instant,
}

pub fn music(here: &Here, act: &Act) -> Result<Worked, Not> {
    let Act::Music { player, what, then } = act else {
        return Ok(not("That isn’t music").into());
    };
    let (name, app, known) = match whose(here, player.as_deref(), act)? {
        Whose::App(name, app, known) => (name, app, known),
        Whose::Site(known) => return site(here, known, what, then),
    };
    let at = At {
        here,
        act,
        id: AppId::of(&app),
        window: Cell::new(app.windows.first().copied()),
        small: Default::default(),
        front: here.pc.front(),
        stays: Cell::new(*then == Then::Show),
        cold: Default::default(),
        end: Instant::now() + ALL,
        name,
        app,
        known,
    };
    let came = match (what, then) {
        (Music::This, Then::Play) => sounds::media(here, Some(&at.name), Key::Play),
        (Music::This, Then::Show) => work::open(here, &at.name),
        (_, Then::AddTo(_)) if !known.parts.menus => Ok(not(&format!(
            "Sable can’t add songs to a playlist in {}",
            at.name
        ))
        .into()),
        (what, Then::AddTo(list)) => at.add(what, list),
        (Music::Playlist(name), _) => at.playlist(name, then),
        (Music::Words(words), Then::Show) => at.show(words),
        (Music::Words(words), Then::Play) if pick::is_list(words) => at.playlist(words, then),
        (Music::Words(words), Then::Play) => at.song(words, None),
        (Music::Song { title, by }, Then::Play) => at.song(title, by.as_deref()),
        (Music::Song { title, by }, Then::Show) => at.show(&together(title, by.as_deref())),
        (Music::Album { title, by }, _) => at.page(title, by.as_deref(), Of::Album, then),
        (Music::Artist(name), _) => at.page(name, None, Of::Artist, then),
    };
    at.leave(at.stays.get() || matches!(&came, Err(no) if no.asks_there));
    let of = |mut worked: Worked| {
        worked.app = worked.app.or(Some(at.name.clone()));
        worked
    };
    came.map(of).map_err(|no| Box::new(of(*no)))
}
fn together(title: &str, by: Option<&str>) -> String {
    match by {
        Some(by) if !by.trim().is_empty() => format!("{title} {by}"),
        _ => title.to_owned(),
    }
}
/// What is searched for, in words.
fn sought(what: &Music) -> String {
    match what {
        Music::This => String::new(),
        Music::Song { title, by } | Music::Album { title, by } => together(title, by.as_deref()),
        Music::Artist(name) | Music::Playlist(name) | Music::Words(name) => name.clone(),
    }
}
/// A player that is a site, or an app that is not here and has one.
fn site(here: &Here, known: &Player, what: &Music, then: &Then) -> Result<Worked, Not> {
    let words = sought(what);
    let name = known.name;
    if words.trim().is_empty() || matches!(then, Then::AddTo(_)) {
        return Ok(not(&format!("{name} isn’t installed on this PC")).into());
    }
    let before = here.pc.front();
    if !here.pc.open(&players::filled(known.site, &words)) {
        return Ok(not(&format!("Windows couldn’t open {name}")).into());
    }
    let there = here.until(OPENS, LOOK, || here.pc.front() != before)?;
    Ok(opened(&words, name, then, there).of(name))
}
/// The results are there, and who asked for more than that is told so.
fn opened(words: &str, name: &str, then: &Then, seen: bool) -> Worked {
    let words = quoted(words);
    match then {
        Then::Show if seen => done(format!("Showing results for {words} in {name}")).into(),
        Then::Show => unseen(format!("Asked {name} to show results for {words}")).into(),
        _ => not(&format!(
            "Showing results for {words} in {name}, but Sable can’t start it there"
        ))
        .into(),
    }
}

impl At<'_> {
    // ---- Its window ----

    fn again(&self) -> Option<Offer> {
        Some(Offer {
            label: "Try again".into(),
            act: Box::new(with(self.act, &self.name)),
        })
    }
    fn not(&self, says: String) -> Not {
        not(&says).into()
    }
    fn why(&self, why: Why) -> Not {
        let name = &self.name;
        let says = match why {
            Why::Taken => format!("You were using {name}, so Sable stopped"),
            Why::Changed | Why::Old => format!("{name} changed while Sable was working in it"),
            Why::Hangs => format!("{name} isn’t responding"),
            why => return no(why).into(),
        };
        Box::new(Worked {
            touched: why == Why::Taken,
            ..Outcome::Not {
                says,
                offer: self.again(),
            }
            .into()
        })
    }
    /// It wants to know something of the person first: who they are, or
    /// whether a song may stand in a list twice.
    fn asks(&self) -> Not {
        Box::new(Worked {
            asks_there: true,
            ..Outcome::Not {
                says: format!(
                    "{} is asking you something. Answer it there first",
                    self.name
                ),
                offer: self.again(),
            }
            .into()
        })
    }
    fn order(&self, order: Order) -> Result<Said, Not> {
        if self.here.stop.stopped() {
            return Err(Outcome::Stopped.into());
        }
        let Some(window) = self.window.get() else {
            return Err(self.not(format!("{} has no open window", self.name)));
        };
        if Instant::now() >= self.end {
            return Err(unseen(format!("{} is taking too long", self.name)).into());
        }
        let terms = self.here.terms();
        let said = self
            .here
            .pc
            .in_player(window, &self.known.parts, order, &terms);
        match said {
            Ok(Said::Stopped { .. }) => Err(Outcome::Stopped.into()),
            Ok(Said::Asks) => Err(self.asks()),
            Ok(said) => Ok(said),
            Err(_) if self.here.stop.stopped() => Err(Outcome::Stopped.into()),
            Err(why) => Err(self.why(why)),
        }
    }
    /// Its window, open and able to be worked. Before it comes in front of
    /// the person they are told.
    fn open(&self) -> Result<(), Not> {
        let here = self.here;
        let opening = format!("Opening {}", self.name);
        if let Some(window) = self.window.get() {
            let small = here.pc.stands(window).is_some_and(|s| s.0 == Shown::Small);
            if small {
                here.says(&opening, &self.name);
                let put = here.pc.place(window, Place::Restored);
                if let Ok(Put::Done(stood) | Put::Unseen(stood)) = put {
                    *self.small.borrow_mut() = Some(stood)
                }
            }
        } else {
            here.says(&opening, &self.name);
            self.cold.set(true);
            if !here.pc.start(&self.app) {
                return Err(self.not(format!("Windows couldn’t open {}", self.name)));
            }
            self.appears()?
        }
        if let Some(window) = self.window.get() {
            here.pc.works(window)
        }
        // Of a player nobody knows, nothing tells that it is ready.
        if self.known.parts.bar.is_empty() {
            return Ok(());
        }
        let end = Instant::now() + READY;
        loop {
            match self.order(Order::Look) {
                Ok(Said::There { asks: true, .. }) => return Err(self.asks()),
                Ok(Said::There { ready: true, .. }) => return Ok(()),
                // One that just begins is not to be read at every moment.
                Err(no) if !self.cold.get() || no.outcome == Outcome::Stopped => return Err(no),
                _ => {}
            }
            if Instant::now() >= end {
                return Err(Outcome::Not {
                    says: format!("Couldn’t find controls in {}", self.name),
                    offer: self.again(),
                }
                .into());
            }
            if here.stop.wait(LOOK) {
                return Err(Outcome::Stopped.into());
            }
        }
    }
    /// Waits for its window, once it was told to open.
    fn appears(&self) -> Result<(), Not> {
        let all = RefCell::new(vec![(*self.app).clone()]);
        let there = self.here.until(work::STARTS, LOOK, || {
            let mut all = all.borrow_mut();
            self.here.pc.windows(&mut all);
            self.window.set(all[0].windows.first().copied());
            self.window.get().is_some()
        })?;
        if there {
            return Ok(());
        }
        let says = format!("Started {}, but its window hasn’t appeared yet", self.name);
        Err(unseen(says).into())
    }
    /// Its window goes where it was, and the person where they were, unless
    /// they wanted to see it.
    fn leave(&self, stays: bool) {
        let pc = &self.here.pc;
        let small = self.small.borrow_mut().take();
        let Some(window) = self.window.get() else {
            return;
        };
        if stays {
            pc.forward(window);
            return;
        }
        if let Some(stood) = small {
            let _ = pc.put_back(&stood);
        }
        if self.front.window != window && pc.front().window == window {
            pc.forward(self.front.window);
        }
    }

    // ---- What plays ----

    fn now(&self) -> Option<Playing> {
        let which = Which::Named(self.id.clone());
        match self.here.pc.player(&which, Key::Now, &self.here.stop) {
            Answer::Already(now) => Some(now),
            _ => None,
        }
    }
    /// Two players at once are for nobody. What was paused, to go on where
    /// this one does not begin.
    fn hush(&self) -> Vec<Back> {
        let pc = &self.here.pc;
        let mut hushed = vec![];
        for other in pc.players(&self.here.stop) {
            if other.state != State::Playing || self.id.plays_as(&other.player) {
                continue;
            }
            let which = Which::This(other.player);
            if let Answer::Done { back, .. } = pc.player(&which, Key::Pause, &self.here.stop) {
                hushed.extend(back)
            }
        }
        hushed
    }
    /// Presses what plays something, and waits until it is what plays.
    fn start(
        &self,
        press: Order,
        is: impl Fn(&Playing, Option<&Playing>) -> bool,
    ) -> Result<Started, Not> {
        let before = self.now();
        let hushed = self.hush();
        let resume = || {
            for back in &hushed {
                let which = Which::This(back.player.clone());
                self.here.pc.player(&which, back.key, &self.here.stop);
            }
        };
        match self.order(press) {
            Ok(Said::Done) => {}
            Ok(_) => {
                resume();
                return Ok(Started::Lost);
            }
            Err(no) => {
                resume();
                return Err(no);
            }
        }
        let now = RefCell::new(None);
        let plays = self.here.until(PLAYS, LOOK, || {
            let new = self.now();
            let so = new
                .as_ref()
                .is_some_and(|n| n.state == State::Playing && is(n, before.as_ref()));
            *now.borrow_mut() = new;
            so
        })?;
        let now = now.into_inner();
        // Where it played before there is no way back to that place.
        let other = before.is_some_and(|b| b.state == State::Playing);
        let mut ways: Vec<Way> = vec![];
        if let Some(now) = now.as_ref().filter(|_| plays && !other) {
            ways.push(Way::Player(Back {
                player: now.player.clone(),
                key: Key::Pause,
                title: None,
            }))
        }
        ways.extend(hushed.into_iter().map(Way::Player));
        let back = (!ways.is_empty()).then_some(Way::All(ways));
        Ok(match (now, plays) {
            (Some(now), true) => Started::Plays(now, back),
            _ => Started::Unseen(back),
        })
    }

    // ---- What is found ----

    fn searching(&self) {
        let says = format!("Searching in {}", self.name);
        self.here.says(&says, &self.name)
    }
    fn found_none(&self, what: &str, by: Option<&str>) -> Not {
        let by = by.map_or(String::new(), |by| format!(" by {by}"));
        let says = format!("Couldn’t find {}{by} in {}", quoted(what), self.name);
        self.not(says)
    }
    /// The one row that is meant. The player's own search goes first, and
    /// Apple's helps where the words are not quite those of the title.
    fn find(&self, title: &str, by: Option<&str>, of: Of) -> Result<(Row, usize), Not> {
        let here = self.here;
        let mut words = together(title, by);
        let (mut name, mut whose) = (title.to_owned(), by.map(str::to_owned));
        let mut helped = false;
        self.searching();
        loop {
            let ends = if of == Of::Song {
                name.clone()
            } else {
                String::new()
            };
            let order = Order::Search {
                words: words.clone(),
                title: ends,
            };
            let rows = match self.order(order)? {
                Said::Rows { rows, .. } => rows,
                _ => return Err(self.not(format!("Couldn’t search in {}", self.name))),
            };
            match meant(&rows, &name, whose.as_deref(), of) {
                Fit::One(i) => return Ok((rows[i].clone(), i)),
                Fit::Few(few) => {
                    let few = few.iter().map(|i| (rows[*i].title(), rows[*i].by()));
                    return Err(self.which_of(few.collect(), of));
                }
                Fit::None if helped || !self.known.apple || !here.lookup => {
                    return Err(self.found_none(title, by))
                }
                Fit::None => helped = true,
            }
            let known = here.pc.known(&words, of, &here.stop);
            let tunes: Vec<Tune> = known
                .iter()
                .map(|k| Tune {
                    title: &k.title,
                    by: &k.by,
                })
                .collect();
            let fit = match of {
                Of::Artist => pick::name(title, &tunes.iter().map(|t| t.title).collect::<Vec<_>>()),
                _ => pick::tune(title, by, &tunes),
            };
            match fit {
                Fit::One(i) => {
                    name = known[i].title.clone();
                    whose = Some(known[i].by.clone()).filter(|by| !by.is_empty());
                    words = together(&name, whose.as_deref())
                }
                Fit::Few(few) => {
                    let few = few.iter().map(|i| (tunes[*i].title, tunes[*i].by));
                    return Err(self.which_of(few.collect(), of));
                }
                Fit::None => return Err(self.found_none(title, by)),
            }
        }
    }
    /// The person says which. Each answer leads to exactly this one.
    fn which_of(&self, few: Vec<(&str, &str)>, of: Of) -> Not {
        let Act::Music { then, .. } = self.act else {
            return not("That isn’t music").into();
        };
        let each = few.into_iter().map(|(title, by)| {
            let (title, by) = (title.to_owned(), by.to_owned());
            let answer = match by.is_empty() || of == Of::Artist {
                true => title.clone(),
                false => format!("{title} · {by}"),
            };
            let by = Some(by).filter(|by| !by.is_empty());
            let what = match of {
                Of::Song => Music::Song { title, by },
                Of::Album => Music::Album { title, by },
                Of::Artist => Music::Artist(title),
            };
            let act = Act::Music {
                player: Some(self.name.clone()),
                what,
                then: then.clone(),
            };
            (answer, act, None)
        });
        let asks = match of {
            Of::Song => "Which song?",
            Of::Album => "Which album?",
            Of::Artist => "Which artist?",
        };
        which(asks, each.collect())
    }

    // ---- Songs ----

    fn song(&self, title: &str, by: Option<&str>) -> Result<Worked, Not> {
        let words = together(title, by);
        if !self.known.parts.menus {
            return self.song_elsewhere(title, by, &words);
        }
        self.open()?;
        let (row, i) = self.find(title, by, Of::Song)?;
        if let Some(worked) = self.plays(&row, i)? {
            return Ok(worked);
        }
        let song = called(row.title(), row.by());
        Ok(Outcome::Not {
            says: format!("Found {song}, but couldn’t start it in {}", self.name),
            offer: self.to_see(),
        }
        .into())
    }
    /// Plays one row that was found. None where nothing there does that.
    fn plays(&self, row: &Row, i: usize) -> Result<Option<Worked>, Not> {
        let wanted = of(row);
        let is = |now: &Playing, _: Option<&Playing>| pick::same(wanted, song_of(now));
        let (outcome, back) = match self.start(Order::Play(i), is)? {
            Started::Plays(now, back) => {
                let song = called(&now.title, &now.artist);
                (done(format!("Playing {song} in {}", self.name)), back)
            }
            Started::Unseen(back) => {
                let (name, song) = (&self.name, called(row.title(), row.by()));
                let says = format!("Asked {name} to play {song}, but it hasn’t started yet");
                (unseen(says), back)
            }
            Started::Lost => return Ok(None),
        };
        Ok(Some(Worked::from(outcome).with(back)))
    }
    /// The page with what was found is still there, for the person's hand.
    fn to_see(&self) -> Option<Offer> {
        Some(Offer {
            label: format!("Show {}", self.name),
            act: Box::new(Act::Open {
                app: self.name.clone(),
            }),
        })
    }
    /// In a player that only shows what it finds, by a link or by its search.
    /// A song is started there where a button says that it plays it.
    fn song_elsewhere(&self, title: &str, by: Option<&str>, words: &str) -> Result<Worked, Not> {
        let rows = match self.results(words, title)? {
            Shows::Rows(rows) => rows,
            Shows::Opened => vec![],
        };
        if let Fit::One(i) = meant(&rows, title, by, Of::Song) {
            if let Some(worked) = self.plays(&rows[i], i)? {
                return Ok(worked);
            }
        }
        self.stays.set(true);
        Ok(opened(words, &self.name, &Then::Play, true))
    }

    // ---- Words ----

    /// Shows what the player finds for some words, or the playlist they are.
    fn show(&self, words: &str) -> Result<Worked, Not> {
        if self.known.parts.menus && pick::is_list(words) {
            return self.playlist(words, &Then::Show);
        }
        self.found(words)
    }
    fn found(&self, words: &str) -> Result<Worked, Not> {
        Ok(match self.results(words, "")? {
            Shows::Rows(rows) if rows.is_empty() && self.known.parts.menus => {
                return Err(self.found_none(words, None))
            }
            _ => opened(words, &self.name, &Then::Show, true),
        })
    }
    /// Has it search, by its own link where it has one, else in its window,
    /// else on its site.
    fn results(&self, words: &str, title: &str) -> Result<Shows, Not> {
        let here = self.here;
        self.searching();
        if !self.known.link.is_empty() {
            let link = players::filled(self.known.link, words);
            if here.pc.show_in(&self.app, &link) {
                self.appears()?;
                if title.is_empty() {
                    return Ok(Shows::Opened);
                }
                let order = Order::Results {
                    title: title.to_owned(),
                };
                // What cannot be read is there to be seen all the same.
                return Ok(match self.order(order) {
                    Ok(Said::Rows { rows, .. }) => Shows::Rows(rows),
                    Err(no) if no.outcome == Outcome::Stopped => return Err(no),
                    _ => Shows::Opened,
                });
            }
        }
        self.open()?;
        let order = Order::Search {
            words: words.to_owned(),
            title: title.to_owned(),
        };
        match self.order(order) {
            Ok(Said::Rows { rows, .. }) => return Ok(Shows::Rows(rows)),
            Err(no) if no.touched || no.asks_there || no.outcome == Outcome::Stopped => {
                return Err(no)
            }
            _ => {}
        }
        if !self.known.site.is_empty() && !self.known.parts.menus {
            let before = here.pc.front();
            if here.pc.open(&players::filled(self.known.site, words)) {
                here.until(OPENS, LOOK, || here.pc.front() != before)?;
                // It is the browser that the person looks at now.
                self.window.set(None);
                return Ok(Shows::Opened);
            }
        }
        Err(Outcome::Not {
            says: format!("Couldn’t search in {}", self.name),
            offer: self.to_see(),
        }
        .into())
    }

    // ---- Albums and artists ----

    fn page(&self, name: &str, by: Option<&str>, of: Of, then: &Then) -> Result<Worked, Not> {
        let words = together(name, by);
        if !self.known.parts.menus {
            self.results(&words, "")?;
            self.stays.set(true);
            return Ok(opened(&words, &self.name, then, true));
        }
        self.open()?;
        let title = match self.find(name, by, of) {
            Ok((row, i)) => match self.order(Order::Enter(i))? {
                Said::Done => row.title().to_owned(),
                _ => return Err(self.no_page(row.title())),
            },
            Err(no) => {
                let none =
                    matches!(no.outcome, Outcome::Not { .. }) && !no.touched && !no.asks_there;
                match none.then(|| self.by_link(name, by, of)).flatten() {
                    Some(title) => title,
                    None => return Err(no),
                }
            }
        };
        if *then == Then::Show {
            return Ok(done(format!("{} is open in {}", quoted(&title), self.name)).into());
        }
        self.whole_page(&title)
    }
    fn no_page(&self, title: &str) -> Not {
        Outcome::Not {
            says: format!("Couldn’t open {} in {}", quoted(title), self.name),
            offer: self.to_see(),
        }
        .into()
    }
    /// Apple's own link to what its public search has found.
    fn by_link(&self, name: &str, by: Option<&str>, of: Of) -> Option<String> {
        let here = self.here;
        if !self.known.apple || !here.lookup {
            return None;
        }
        let known = here.pc.known(&together(name, by), of, &here.stop);
        let tunes = known.iter().map(|k| Tune {
            title: &k.title,
            by: &k.by,
        });
        let Fit::One(i) = pick::tune(name, by, &tunes.collect::<Vec<_>>()) else {
            return None;
        };
        let known = &known[i];
        if known.link.is_empty() || !here.pc.show_in(&self.app, &known.link) {
            return None;
        }
        let shown = self.order(Order::Shown(known.title.clone())).ok()?;
        (shown == Said::Done).then(|| known.title.clone())
    }
    /// Plays all of the page that is open.
    fn whole_page(&self, title: &str) -> Result<Worked, Not> {
        // The list can begin with the song that plays, and then that begins
        // again.
        let new = |now: &Playing, before: Option<&Playing>| {
            before.is_none_or(|b| {
                let again = now.position.zip(b.position).is_some_and(|(n, b)| n < b);
                b.title != now.title || b.state != State::Playing || again
            })
        };
        Ok(match self.start(Order::PlayPage, new)? {
            Started::Plays(_, back) => {
                Worked::from(done(format!("Playing {} in {}", quoted(title), self.name))).with(back)
            }
            Started::Unseen(back) => Worked::from(unseen(format!(
                "Asked {} to play {}, but nothing changed yet",
                self.name,
                quoted(title)
            )))
            .with(back),
            Started::Lost => Outcome::Not {
                says: format!(
                    "Opened {}, but couldn’t start playback in {}",
                    quoted(title),
                    self.name
                ),
                offer: self.to_see(),
            }
            .into(),
        })
    }

    // ---- Playlists ----

    fn lists(&self) -> Result<Vec<String>, Not> {
        let read = || -> Result<Vec<String>, Not> {
            Ok(match self.order(Order::Lists)? {
                Said::Lists(all) => all,
                _ => vec![],
            })
        };
        let mut all = read()?;
        // While it begins they can come after the rest of its window.
        let end = Instant::now() + COMES;
        while self.cold.get() && Instant::now() < end {
            if self.here.stop.wait(LOOK * 3) {
                return Err(Outcome::Stopped.into());
            }
            let now = read()?;
            self.cold.set(now.is_empty() || now != all);
            all = now
        }
        self.cold.set(false);
        Ok(all)
    }
    /// The one list that is meant. Of two with one name the person says
    /// which, by where it stands.
    fn list(&self, said: &str, all: &[String]) -> Result<Option<usize>, Not> {
        let Act::Music { what, then, .. } = self.act else {
            return Ok(None);
        };
        let names: Vec<&str> = all.iter().map(String::as_str).collect();
        // The answer to that question.
        if let Some(nth) = self.here.nth {
            let mut same = names.iter().enumerate().filter(|(_, n)| **n == said);
            return Ok(same.nth(nth).map(|(i, _)| i));
        }
        let exact: Vec<usize> = (0..all.len()).filter(|i| all[*i] == said).collect();
        let few = match (exact.as_slice(), pick::name(said, &names)) {
            ([one], _) => return Ok(Some(*one)),
            ([], Fit::None) => return Ok(None),
            ([], Fit::One(i)) => return Ok(Some(i)),
            ([], Fit::Few(few)) => few,
            (exact, _) => exact.to_vec(),
        };
        // To add to one of two that nothing tells apart is refused further
        // on, and no answer would help.
        if matches!(then, Then::AddTo(_)) && few.iter().all(|i| all[*i] == all[few[0]]) {
            return Ok(Some(few[0]));
        }
        let each = few.iter().map(|i| {
            let name = &all[*i];
            let nth = names[..*i].iter().filter(|n| *n == name).count();
            let twin = names.iter().filter(|n| *n == name).count() > 1;
            let answer = match twin {
                true => format!("{name} ({})", nth + 1),
                false => name.clone(),
            };
            let (mut what, mut then) = (what.clone(), then.clone());
            match &mut then {
                Then::AddTo(list) => *list = name.clone(),
                _ => what = Music::Playlist(name.clone()),
            }
            let act = Act::Music {
                player: Some(self.name.clone()),
                what,
                then,
            };
            (answer, act, twin.then_some(nth))
        });
        Err(which("Which playlist?", each.collect()))
    }
    fn playlist(&self, said: &str, then: &Then) -> Result<Worked, Not> {
        if !self.known.parts.menus {
            return self.list_elsewhere(said, then);
        }
        self.open()?;
        let all = self.lists()?;
        let title = match self.list(said, &all)? {
            Some(i) => match self.order(Order::Open(i))? {
                Said::Done => all[i].clone(),
                _ => return Err(self.no_page(&all[i])),
            },
            // The person looks for one, and what there is of it is an answer.
            None if *then == Then::Show => return self.found(said),
            // One of Apple's own, which stands in no list of the person's.
            None => {
                let (row, i) = self.find(said, None, Of::Album).map_err(|mut no| {
                    if let Outcome::Not { says, .. } = &mut no.outcome {
                        if !no.touched && !no.asks_there {
                            let name = quoted(said);
                            *says =
                                format!("Couldn’t find a playlist named {name} in {}", self.name)
                        }
                    }
                    no
                })?;
                match self.order(Order::Enter(i))? {
                    Said::Done => row.title().to_owned(),
                    _ => return Err(self.no_page(row.title())),
                }
            }
        };
        if *then == Then::Show {
            return Ok(done(format!("{} is open in {}", quoted(&title), self.name)).into());
        }
        self.whole_page(&title)
    }
    /// In a player nobody knows more of: what has the name of the list in its
    /// window is opened as any other control is, with a question where the
    /// hands have one.
    fn list_elsewhere(&self, said: &str, then: &Then) -> Result<Worked, Not> {
        self.open()?;
        let Some(window) = self.window.get() else {
            return Err(self.not(format!("{} has no open window", self.name)));
        };
        let here = self.here;
        let none = || Outcome::Not {
            says: format!(
                "Couldn’t find a playlist named {} in {}",
                quoted(said),
                self.name
            ),
            offer: self.to_see(),
        };
        let view = here.pc.look(window, None, &here.terms()).map_err(no)?;
        let kinds = [Kind::Item, Kind::Link, Kind::Choice, Kind::Tab];
        let items = view.items.iter().filter(|i| kinds.contains(&i.kind));
        let items: Vec<(u16, String)> = items.map(|i| (i.n, i.name.clone())).collect();
        let names: Vec<&str> = items.iter().map(|(_, name)| name.as_str()).collect();
        let Fit::One(i) = pick::name(said, &names) else {
            return Ok(none().into());
        };
        let (n, title) = items[i].clone();
        let worked = inside::use_one(here, window, &self.name, view, n, acts::Work::Press);
        let there = matches!(worked.outcome, Outcome::Done { .. });
        if *then == Then::Show || !there {
            return Ok(worked);
        }
        match self.order(Order::Shown(title.clone())) {
            Ok(Said::Done) => self.whole_page(&title),
            _ => Ok(worked),
        }
    }

    // ---- Into a playlist ----

    fn add(&self, what: &Music, list: &str) -> Result<Worked, Not> {
        let (title, by) = match what {
            Music::This => {
                let now = self.now().filter(|now| !now.title.is_empty());
                let Some(now) = now else {
                    return Err(self.not(format!("Nothing is playing in {}", self.name)));
                };
                (now.title, Some(now.artist).filter(|by| !by.is_empty()))
            }
            Music::Song { title, by } => (title.clone(), by.clone()),
            Music::Words(words) => (words.clone(), None),
            _ => return Ok(not("Sable can only add one song at a time to a playlist").into()),
        };
        self.open()?;
        let all = self.lists()?;
        let Some(i) = self.list(list, &all)? else {
            let name = quoted(list);
            let says = format!("Couldn’t find a playlist named {name} in {}", self.name);
            return Err(self.not(says));
        };
        let name = &all[i];
        // The menu it goes through has nothing but the name.
        if all.iter().filter(|l| *l == name).count() > 1 {
            let says = format!("Two playlists are named {}. Rename one first", quoted(name));
            return Err(self.not(says));
        }
        let there = self.songs(i, true)?;
        let is_there = |song: Tune| there.iter().any(|r| pick::same(of(r), song));
        let already =
            |song: &str| already(&format!("{} is already in {}", quoted(song), quoted(name)));
        let (row, song) = match what {
            Music::This => (None, plain(&title, by.as_deref())),
            _ => {
                if let Fit::One(k) = meant(&there, &title, by.as_deref(), Of::Song) {
                    return Ok(already(there[k].title()).into());
                }
                let (row, k) = self.find(&title, by.as_deref(), Of::Song)?;
                (Some(k), row)
            }
        };
        if is_there(of(&song)) {
            self.order(Order::Home)?;
            return Ok(already(song.title()).into());
        }
        let order = Order::Add {
            row,
            list: name.clone(),
        };
        match self.order(order)? {
            Said::Done => {}
            Said::Lost(Lost::Twins) => {
                let says = format!("Two playlists are named {}. Rename one first", quoted(name));
                return Err(self.not(says));
            }
            _ => {
                let says = format!(
                    "Couldn’t add {} to {} in {}",
                    quoted(song.title()),
                    quoted(name),
                    self.name
                );
                return Err(self.not(says));
            }
        }
        let other = (0..all.len()).find(|o| *o != i);
        let landed = self.lands(i, other, &song);
        if self.here.stop.stopped() {
            let mut stopped = Worked::from(Outcome::Stopped);
            stopped.left = Some(format!(
                "Tried to add {} to {}",
                quoted(song.title()),
                quoted(name)
            ));
            return Ok(stopped);
        }
        let _ = self.order(Order::Home);
        let Some(row) = landed else {
            let says = format!(
                "Asked {} to add {} to {}, but couldn’t confirm it’s there",
                self.name,
                quoted(song.title()),
                quoted(name)
            );
            return Ok(unseen(says).into());
        };
        let back = self
            .window
            .get()
            .filter(|_| !self.known.parts.remove.is_empty());
        let back = back.map(|window| {
            Way::Window(Undoing::Added {
                window,
                app: self.name.clone(),
                parts: &self.known.parts,
                list: name.clone(),
                row,
            })
        });
        let says = format!(
            "Added {} to {} in {}",
            quoted(song.title()),
            quoted(name),
            self.name
        );
        Ok(Worked::from(done(says)).with(back))
    }
    /// The songs of one of the lists. None where its page cannot be read.
    fn songs(&self, i: usize, all: bool) -> Result<Vec<Row>, Not> {
        if self.order(Order::Open(i))? != Said::Done {
            return Ok(vec![]);
        }
        Ok(match self.order(Order::Songs { all })? {
            Said::Rows { rows, .. } => rows,
            _ => vec![],
        })
    }
    /// The new song as it stands in the list now. `other` is any other list.
    fn lands(&self, i: usize, other: Option<usize>, song: &Row) -> Option<Row> {
        let end = Instant::now() + LANDS;
        let mut fresh = false;
        loop {
            let rows = self.songs(i, false).ok()?;
            let there = rows.iter().rev().find(|r| pick::same(of(r), of(song)));
            if let Some(row) = there {
                return Some(row.clone());
            }
            if fresh && Instant::now() >= end {
                return None;
            }
            // Some pages are only new once they were left.
            if !std::mem::replace(&mut fresh, true) {
                let _ = self.order(other.map_or(Order::Home, Order::Open));
            }
            if self.here.stop.wait(LOOK) {
                return None;
            }
        }
    }
}
enum Started {
    Plays(Playing, Option<Way>),
    /// Asked once, and it shows nothing of it.
    Unseen(Option<Way>),
    /// There is nothing that would play it.
    Lost,
}
enum Shows {
    Rows(Vec<Row>),
    /// They are there, for the person to see.
    Opened,
}
fn of(row: &Row) -> Tune<'_> {
    Tune {
        title: row.title(),
        by: row.by(),
    }
}
fn song_of(now: &Playing) -> Tune<'_> {
    Tune {
        title: &now.title,
        by: &now.artist,
    }
}
fn plain(title: &str, by: Option<&str>) -> Row {
    Row {
        cells: std::iter::once(title)
            .chain(by)
            .map(str::to_owned)
            .collect(),
        length: None,
    }
}
fn called(title: &str, by: &str) -> String {
    match by.is_empty() {
        true => quoted(title),
        false => format!("{} by {by}", quoted(title)),
    }
}
/// Which of the rows is meant.
fn meant(rows: &[Row], title: &str, by: Option<&str>, kind: Of) -> Fit {
    let songs = rows.iter().any(Row::song);
    let fits = |r: &&(usize, &Row)| match kind {
        // Where no row tells that it is a song, all of them may be one.
        Of::Song => r.1.song() || !songs,
        _ => !r.1.song(),
    };
    let all: Vec<(usize, &Row)> = rows.iter().enumerate().collect();
    let all: Vec<(usize, &Row)> = all.iter().filter(fits).copied().collect();
    // The answer to a question is this one and no other.
    let exact = |(_, r): &&(usize, &Row)| Some(r.by()) == by && r.title() == title;
    if let Some((i, _)) = all.iter().find(exact) {
        return Fit::One(*i);
    }
    let fit = match kind {
        Of::Artist => {
            let names: Vec<&str> = all.iter().map(|(_, r)| r.title()).collect();
            // An album can have the name of who made it.
            match pick::name(title, &names) {
                Fit::Few(few) if few.iter().all(|i| names[*i] == names[few[0]]) => Fit::One(few[0]),
                fit => fit,
            }
        }
        _ => {
            let tunes: Vec<Tune> = all.iter().map(|(_, r)| of(r)).collect();
            pick::tune(title, by, &tunes)
        }
    };
    match fit {
        Fit::One(i) => Fit::One(all[i].0),
        Fit::Few(few) => Fit::Few(few.into_iter().map(|i| all[i].0).collect()),
        Fit::None => Fit::None,
    }
}

// ---- The bar of a player ----

fn turn(key: Key) -> Option<Turn> {
    Some(match key {
        Key::Shuffle(on) => Turn::Shuffle(on),
        Key::RepeatOff => Turn::Repeat(Repeat::Off),
        Key::RepeatOne => Turn::Repeat(Repeat::One),
        Key::RepeatAll => Turn::Repeat(Repeat::All),
        Key::Seek(second) => Turn::Seek(second.into()),
        Key::Skip(seconds) => Turn::Skip(seconds.into()),
        Key::Favourite(on) => Turn::Favourite(on),
        Key::Play | Key::Pause | Key::Next | Key::Previous | Key::Stop | Key::Now => return None,
    })
}
/// What a part of the bar is now, in words.
fn turned(turn: Turn, at: Option<f64>, title: &str) -> String {
    let key = match turn {
        Turn::Shuffle(on) => Key::Shuffle(on),
        Turn::Repeat(Repeat::Off) => Key::RepeatOff,
        Turn::Repeat(Repeat::One) => Key::RepeatOne,
        Turn::Repeat(Repeat::All) => Key::RepeatAll,
        Turn::Seek(_) | Turn::Skip(_) => Key::Seek(0),
        Turn::Favourite(on) => {
            let song = match title {
                "" => "This song".to_owned(),
                title => quoted(title),
            };
            return match on {
                true => format!("{song} is a favorite now"),
                false => format!("{song} is no longer a favorite"),
            };
        }
    };
    let now = Playing {
        position: at.map(|at| at as f32),
        ..Default::default()
    };
    sounds::shows(key, &now)
}
/// What a player does not let Windows do, in its own window. `None` where that
/// has no way either.
pub fn in_window(here: &Here, name: &str, now: Option<&Playing>, key: Key) -> Option<Worked> {
    let turn = turn(key)?;
    let app = here.known().entries().iter().find(|a| a.name == name)?;
    let known = players::of(app).unwrap_or(&players::OTHER);
    let title = now.map_or("", |now| now.title.as_str());
    let Some(window) = app.windows.first().copied() else {
        return (!known.parts.bar.is_empty()).then(|| {
            Outcome::Not {
                says: format!("Open {} first, then try again", app.name),
                offer: Some(Offer {
                    label: "Open".into(),
                    act: Box::new(Act::Open {
                        app: app.name.clone(),
                    }),
                }),
            }
            .into()
        });
    };
    if known.parts.bar.is_empty() {
        return shuffle_by_name(here, window, &app.name, key);
    }
    let about = matches!(turn, Turn::Favourite(_) | Turn::Seek(_) | Turn::Skip(_));
    let undoing = |back| {
        Way::Window(Undoing::Turned {
            window,
            app: app.name.clone(),
            parts: &known.parts,
            turn: back,
            title: about.then(|| title.to_owned()),
        })
    };
    let said = here
        .pc
        .in_player(window, &known.parts, Order::Turn(turn), &here.terms());
    Some(worked(said, turn, &app.name, title, undoing))
}
fn worked(
    said: Result<Said, Why>,
    turn: Turn,
    name: &str,
    title: &str,
    undoing: impl Fn(Turn) -> Way,
) -> Worked {
    let unseen = || unseen(format!("Asked {name}, but nothing changed yet"));
    match said {
        Ok(Said::Turned { back, at }) => {
            Worked::from(done(turned(turn, at, title))).with(Some(undoing(back)))
        }
        Ok(Said::Already) => {
            let says = turned(turn, None, title);
            already(&format!("{} already", says.trim_end_matches(" now"))).into()
        }
        Ok(Said::Unseen { back }) => Worked::from(unseen()).with(back.map(undoing)),
        Ok(Said::Stopped { back }) => Worked::from(Outcome::Stopped).with(back.map(undoing)),
        Ok(Said::Lost(Lost::State)) => not(&format!(
            "{name} doesn’t show its current state, so Sable left it alone"
        ))
        .into(),
        Ok(_) => not(&format!("Couldn’t find that control in {name}")).into(),
        Err(Why::Taken) => not(&format!("You were using {name}, so Sable stopped")).into(),
        Err(why) => no(why).into(),
    }
}
/// Most players have a switch of that name, and it shows how it is.
fn shuffle_by_name(here: &Here, window: Window, app: &str, key: Key) -> Option<Worked> {
    let Key::Shuffle(on) = key else { return None };
    for kind in [Kind::Switch, Kind::Button] {
        let found = here.pc.find(window, "shuffle", kind, &here.terms());
        let Ok(hands::Found::One(view)) = found else {
            continue;
        };
        let item = view.items.first()?;
        let shows = matches!(item.state, hands::State::On | hands::State::Off);
        if shows {
            let n = item.n;
            let work = acts::Work::Switch(on);
            return Some(inside::use_one(here, window, app, view, n, work));
        }
    }
    None
}
/// A player that is open and has shown Windows nothing yet: its own button.
pub fn begins(here: &Here, name: &str) -> Option<Worked> {
    let app = here.known().entries().iter().find(|a| a.name == name)?;
    let known = players::of(app).filter(|k| !k.parts.bar.is_empty())?;
    let window = app.windows.first().copied()?;
    let which = Which::Named(AppId::of(app));
    let said = here
        .pc
        .in_player(window, &known.parts, Order::PlayBar, &here.terms());
    match said {
        Ok(Said::Done) => {}
        Ok(_) => return None,
        Err(why) => return Some(no(why).into()),
    }
    let now = RefCell::new(None);
    let plays = here.until(PLAYS, LOOK, || {
        let Answer::Already(new) = here.pc.player(&which, Key::Now, &here.stop) else {
            return false;
        };
        let plays = new.state == State::Playing;
        *now.borrow_mut() = Some(new);
        plays
    });
    Some(match (plays, now.into_inner()) {
        (Err(no), _) => *no,
        (Ok(true), Some(now)) => {
            let back = Way::Player(Back {
                player: now.player.clone(),
                key: Key::Pause,
                title: None,
            });
            Worked::from(done(sounds::shows(Key::Play, &now))).with(Some(back))
        }
        _ => unseen(format!("Asked {name}, but nothing changed yet")).into(),
    })
}

// ---- The way back ----

pub fn back(here: &Here, undoing: &Undoing) -> Worked {
    let ask = |window, parts, order| here.pc.in_player(window, parts, order, &here.terms());
    match undoing {
        Undoing::Turned {
            window,
            app,
            parts,
            turn,
            title,
        } => {
            if let Some(title) = title {
                let known = here.known().entries().iter().find(|a| a.name == *app);
                let which = known.map(|a| Which::Named(AppId::of(a)));
                let now = which.map(|w| here.pc.player(&w, Key::Now, &here.stop));
                if matches!(&now, Some(Answer::Already(now)) if now.title != *title) {
                    return theirs("The song");
                }
            }
            let said = ask(*window, parts, Order::Turn(*turn));
            let title = title.as_deref().unwrap_or_default();
            let mut worked = worked(said, *turn, app, title, |_| Way::Window(undoing.clone()));
            worked.back = None;
            worked
        }
        Undoing::Added {
            window,
            app,
            parts,
            list,
            row,
        } => {
            let gone = || theirs(&quoted(list));
            let taken = || -> Result<Option<Worked>, Why> {
                let Said::Lists(all) = ask(*window, parts, Order::Lists)? else {
                    return Ok(None);
                };
                let mut same = (0..all.len()).filter(|i| all[*i] == *list);
                let (Some(i), None) = (same.next(), same.next()) else {
                    return Ok(None);
                };
                if ask(*window, parts, Order::Open(i))? != Said::Done {
                    return Ok(None);
                }
                let there = |said| match said {
                    Said::Rows { rows, .. } => rows.iter().rposition(|r| r == row),
                    _ => None,
                };
                let Some(at) = there(ask(*window, parts, Order::Songs { all: false })?) else {
                    return Ok(None);
                };
                let removed = ask(*window, parts, Order::Remove(at))?;
                let title = quoted(row.title());
                let list_name = quoted(list);
                if removed != Said::Done {
                    let says = format!("Couldn’t remove {title} from {list_name} in {app}");
                    return Ok(Some(not(&says).into()));
                }
                let mut left = Some(at);
                for _ in 0..10 {
                    left = there(ask(*window, parts, Order::Songs { all: false })?);
                    if left.is_none() || here.stop.wait(LOOK) {
                        break;
                    }
                }
                let _ = ask(*window, parts, Order::Home);
                Ok(Some(match left {
                    None => done(format!("Removed {title} from {list_name} in {app}")).into(),
                    Some(_) => Worked {
                        // Once more, and it could be another one that goes.
                        over: true,
                        ..unseen(format!(
                            "Asked {app} to remove {title} from {list_name}, but it’s still there"
                        ))
                        .into()
                    },
                }))
            };
            match taken() {
                Ok(Some(worked)) => worked,
                Ok(None) => gone(),
                Err(why) => Worked {
                    over: why == Why::Gone,
                    ..no(why).into()
                },
            }
        }
    }
}
