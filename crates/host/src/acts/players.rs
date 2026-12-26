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
        player::{any_song, Lost, Order, Row, Said, Still, Turn},
        Kind, Why,
    },
    players::{self, Parts, Player, Repeat},
    sound::AppId,
};
use std::{
    cell::{Cell, RefCell},
    sync::{atomic::Ordering::SeqCst, Arc},
    time::{Duration, Instant},
};
use voice::{
    acts::{self, Act, Key, Music, Offer, Outcome, Place, Stop, Then},
    apps::Among,
    task::asks::quoted,
};

mod add;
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
/// So long before whoever asked stops waiting it all ends, with an outcome.
const MARGIN: Duration = Duration::from_secs(1);
/// In less time than this nothing new is begun.
const BEGINS: Duration = Duration::from_secs(3);
/// How long the songs of a list are read for. A list that takes longer counts
/// as read in part.
const READS: Duration = Duration::from_secs(10);
/// The same while something else is waited for.
const LOOKS: Duration = Duration::from_secs(4);
/// What a search takes, and what it takes to add a song and to see it there.
const SEARCHES: Duration = Duration::from_secs(4);
const ADDS: Duration = Duration::from_secs(6);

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
/// Words of a player where no quotes stand round them: an artist, and what is
/// on a button. They are as short and as plain as those inside of quotes.
pub fn bare(words: &str) -> String {
    quoted(words).trim_matches(['“', '”']).to_owned()
}
/// Nothing of the window is read or pressed: the person has said so for all
/// apps.
pub fn barred(what: &str, name: &str) -> Outcome {
    Outcome::Not {
        says: format!(
            "“Work inside apps” is off in Settings → Ask, so Sable can’t {what} in {name}"
        ),
        offer: Some(Offer {
            label: format!("Show {name}"),
            act: Box::new(Act::Open {
                app: name.to_owned(),
            }),
        }),
    }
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
    /// The person said yes to this song in this list, and to no other.
    agreed: bool,
    /// They know what is in the list, or that it could not be read whole, and
    /// want the song in it all the same.
    unread: bool,
    /// Words of it went to Apple's search.
    apple: Cell<bool>,
    /// Nobody waits for the outcome any more.
    end: Instant,
}

pub fn music(here: &Here, act: &Act) -> Result<Worked, Not> {
    go(here, act, None)
}
/// The person said yes to this song in this list.
pub fn agreed(here: &Here, act: &Act, unread: bool) -> Worked {
    go(here, act, Some(unread)).unwrap_or_else(|no| *no)
}
fn go(here: &Here, act: &Act, yes: Option<bool>) -> Result<Worked, Not> {
    let end = Instant::now() + here.time.saturating_sub(MARGIN);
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
        agreed: yes.is_some(),
        unread: yes == Some(true),
        apple: Default::default(),
        end,
        name,
        app,
        known,
    };
    // Without its window a player has only its links.
    let shut = !here.in_apps && known.parts.menus;
    let came = match (what, then) {
        (Music::This, Then::Play) => sounds::media(here, Some(&at.name), Key::Play),
        (Music::This, Then::Show) => work::open(here, &at.name),
        (_, Then::AddTo(_)) if !known.parts.menus => {
            let says = format!("Sable can’t add songs to a playlist in {}", at.name);
            Ok(not(&says).into())
        }
        (what, Then::AddTo(list)) => at.add(what, list),
        (Music::Song { title, by }, _) if shut => at.link(title, by.as_deref(), Of::Song, then),
        (Music::Playlist(name), _) => at.playlist(name, then),
        (Music::Words(words), Then::Show) if shut && !pick::is_list(words) => {
            at.link(words, None, Of::Song, then)
        }
        (Music::Words(words), Then::Show) => at.show(words),
        (Music::Words(words), Then::Play) if pick::is_list(words) => at.playlist(words, then),
        (Music::Words(words), Then::Play) if shut => at.link(words, None, Of::Song, then),
        (Music::Words(words), Then::Play) => at.song(words, None),
        (Music::Song { title, by }, Then::Play) => at.song(title, by.as_deref()),
        (Music::Song { title, by }, Then::Show) => at.show(&together(title, by.as_deref())),
        (Music::Album { title, by }, _) if shut => at.link(title, by.as_deref(), Of::Album, then),
        (Music::Artist(name), _) if shut => at.link(name, None, Of::Artist, then),
        (Music::Album { title, by }, _) => at.page(title, by.as_deref(), Of::Album, then),
        (Music::Artist(name), _) => at.page(name, None, Of::Artist, then),
    };
    at.leave(at.stays.get() || matches!(&came, Err(no) if no.asks_there));
    let of = |mut worked: Worked| {
        worked.app = worked.app.or(Some(at.name.clone()));
        worked.apple |= at.apple.get();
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
    // What somebody calls a list of theirs is nothing to search Apple for.
    let list = match what {
        Music::Playlist(_) => true,
        Music::Words(words) => pick::is_list(words),
        _ => false,
    };
    if words.trim().is_empty() || matches!(then, Then::AddTo(_)) || list && known.apple {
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
            Why::Gone => format!("{name} closed while Sable was working in it"),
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
        self.order_for(order, &any_song())
    }
    /// What it cannot do while its window is closed to Sable.
    fn barred(&self) -> Not {
        let what = match self.act {
            Act::Music {
                then: Then::AddTo(_),
                ..
            } => "add songs to playlists",
            Act::Music {
                then: Then::Show, ..
            } => "search for music",
            _ => "start music",
        };
        barred(what, &self.name).into()
    }
    /// How long somebody still waits for this.
    fn left(&self) -> Duration {
        self.end.saturating_duration_since(Instant::now())
    }
    /// What stops the hands: the person, and the end of that time.
    fn terms(&self) -> hands::Terms {
        let (mut terms, end) = (self.here.terms(), self.end);
        let stopped = terms.stop.clone();
        terms.stop = Arc::new(move || stopped() || Instant::now() >= end);
        terms
    }
    /// The same for the song that plays, as long as that is the one.
    fn order_for(&self, order: Order, still: &Still) -> Result<Said, Not> {
        if self.here.stop.stopped() {
            return Err(Outcome::Stopped.into());
        }
        if !self.here.in_apps {
            return Err(self.barred());
        }
        let Some(window) = self.window.get() else {
            return Err(self.not(format!("{} has no open window", self.name)));
        };
        let late = || Box::new(unseen(format!("{} is taking too long", self.name)).into());
        // To put its page back takes no time.
        let least = match order {
            Order::Home => Duration::ZERO,
            _ => BEGINS,
        };
        if self.left() <= least {
            return Err(late());
        }
        let said = self
            .here
            .pc
            .in_player(window, &self.known.parts, order, &self.terms(), still);
        match said {
            Ok(Said::Stopped { .. }) if self.left().is_zero() && !self.here.stop.stopped() => {
                Err(late())
            }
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
        if !here.in_apps {
            return Err(self.barred());
        }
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
    /// Two players at once are for nobody. What was paused, by its name, to go
    /// on where this one does not begin.
    fn hush(&self) -> Vec<(Back, String)> {
        let pc = &self.here.pc;
        let mut hushed = vec![];
        for other in pc.players(&self.here.stop) {
            if other.state != State::Playing || self.id.plays_as(&other.player) {
                continue;
            }
            let name = AppId::of_player(&other.player, self.here.known().entries()).name;
            let which = Which::This(other.player);
            if let Answer::Done { back, .. } = pc.player(&which, Key::Pause, &self.here.stop) {
                hushed.extend(back.map(|back| (back, name)))
            }
        }
        hushed
    }
    /// Presses what plays something, and waits until it is what plays. `what`
    /// is that, in words.
    fn start(
        &self,
        press: Order,
        what: &str,
        is: impl Fn(&Playing, Option<&Playing>) -> bool,
    ) -> Result<Started, Not> {
        let before = self.now();
        let hushed = self.hush();
        // A stop is for what Sable began, and not for what was there.
        let resume = || {
            for (back, _) in &hushed {
                let which = Which::This(back.player.clone());
                self.here.pc.player(&which, back.key, &Stop::default());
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
        let plays = self.here.until(PLAYS.min(self.left()), LOOK, || {
            let new = self.now();
            let so = new
                .as_ref()
                .is_some_and(|n| n.state == State::Playing && is(n, before.as_ref()));
            *now.borrow_mut() = new;
            so
        });
        let now = now.into_inner();
        // Where it played before there is no way back to that place.
        let other = before.is_some_and(|b| b.state == State::Playing);
        let begun = match &plays {
            Ok(plays) => *plays,
            // Stopped while it was on its way: what plays here now is that.
            Err(_) => now.as_ref().is_some_and(|n| n.state == State::Playing),
        };
        let mut ways: Vec<Way> = vec![];
        if let Some(now) = now.as_ref().filter(|_| begun && !other) {
            ways.push(Way::Player(Back {
                player: now.player.clone(),
                key: Key::Pause,
                title: None,
            }))
        }
        let (hushed, names): (Vec<Back>, Vec<String>) = hushed.into_iter().unzip();
        ways.extend(hushed.into_iter().map(Way::Player));
        let back = (!ways.is_empty()).then_some(Way::All(ways));
        let plays = match plays {
            Ok(plays) => plays,
            Err(mut stopped) => {
                let (name, others) = (&self.name, names.join(" and "));
                stopped.left = Some(match names.is_empty() {
                    true => format!("Asked {name} to play {what}"),
                    false => format!("Paused {others} and asked {name} to play {what}"),
                });
                stopped.back = back;
                return Err(stopped);
            }
        };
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
        let what = called(what, by.unwrap_or_default());
        self.not(format!("Couldn’t find {what} in {}", self.name))
    }
    /// Whether what is found stays where it goes, so that no guess is good
    /// enough.
    fn keeps(&self) -> bool {
        matches!(
            self.act,
            Act::Music {
                then: Then::AddTo(_),
                ..
            }
        )
    }
    fn meant(&self, rows: &[Row], title: &str, by: Option<&str>, of: Of) -> Fit {
        // In a window that is known a song has its length beside it, and what
        // has none is an album.
        meant(rows, title, by, of, self.known.parts.menus, self.keeps())
    }
    fn tune(&self, title: &str, by: Option<&str>, all: &[Tune]) -> Fit {
        match self.keeps() {
            true => pick::tune_to_keep(title, by, all),
            false => pick::tune(title, by, all),
        }
    }
    /// What Apple's public search knows, with a note that it was asked.
    fn known_to_apple(&self, words: &str, of: Of) -> Vec<lookup::Known> {
        let here = self.here;
        if !self.known.apple || !here.lookup {
            return vec![];
        }
        let (known, went) = here.pc.known(words, of, &here.stop);
        self.apple.set(self.apple.get() || went);
        known
    }
    fn search(&self, words: &str, title: &str) -> Result<Vec<Row>, Not> {
        let order = Order::Search {
            words: words.to_owned(),
            title: title.to_owned(),
        };
        match self.order(order)? {
            Said::Rows { rows, .. } => Ok(rows),
            _ => Err(self.not(format!("Couldn’t search in {}", self.name))),
        }
    }
    /// The song the person has said yes to, as it was written in the question.
    /// Whatever else is found for its words is not that one.
    fn find_that(&self, title: &str, by: Option<&str>, list: &str) -> Result<(Row, usize), Not> {
        self.searching();
        let rows = self.search(&together(title, by), title)?;
        let that = Tune {
            title,
            by: by.unwrap_or_default(),
        };
        let is = |r: &Row| r.song() && pick::written_alike(of(r), that);
        if let Some(i) = rows.iter().position(is) {
            return Ok((rows[i].clone(), i));
        }
        let found = match self.meant(&rows, title, by, Of::Song) {
            Fit::One(i) => i,
            Fit::Few(few) => few[0],
            Fit::None => return Err(self.found_none(title, by)),
        };
        Err(self.not(format!(
            "Found {} instead, so Sable didn’t add {} to {}",
            called(rows[found].title(), rows[found].by()),
            called(title, that.by),
            quoted(list)
        )))
    }
    /// The one row that is meant. The player's own search goes first, and
    /// Apple's helps where the words are not quite those of the title.
    /// `helps`: it may, as they are no name of a list of the person's.
    fn find(
        &self,
        title: &str,
        by: Option<&str>,
        of: Of,
        helps: bool,
    ) -> Result<(Row, usize), Not> {
        let mut words = together(title, by);
        let (mut name, mut whose) = (title.to_owned(), by.map(str::to_owned));
        let mut helped = !helps;
        self.searching();
        loop {
            let rows = self.search(&words, if of == Of::Song { &name } else { "" })?;
            match self.meant(&rows, &name, whose.as_deref(), of) {
                Fit::One(i) => return Ok((rows[i].clone(), i)),
                Fit::Few(few) => {
                    let few = few.iter().map(|i| (rows[*i].title(), rows[*i].by()));
                    return Err(self.which_of(few.collect(), of));
                }
                Fit::None if helped => return Err(self.found_none(title, by)),
                Fit::None => helped = true,
            }
            let known = self.known_to_apple(&words, of);
            let tunes: Vec<Tune> = known
                .iter()
                .map(|k| Tune {
                    title: &k.title,
                    by: &k.by,
                })
                .collect();
            let fit = match of {
                Of::Artist => {
                    let names: Vec<&str> = tunes.iter().map(|t| t.title).collect();
                    pick::whole_name(title, &names)
                }
                _ => self.tune(title, by, &tunes),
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
                true => bare(&title),
                false => format!("{} · {}", bare(&title), bare(&by)),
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
        let (row, i) = self.find(title, by, Of::Song, true)?;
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
        let what = called(row.title(), row.by());
        let (outcome, back) = match self.start(Order::Play(i), &what, is)? {
            Started::Plays(now, back) => {
                let song = called(&now.title, &now.artist);
                (done(format!("Playing {song} in {}", self.name)), back)
            }
            Started::Unseen(back) => {
                let name = &self.name;
                let says = format!("Asked {name} to play {what}, but it hasn’t started yet");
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
        if let Fit::One(i) = self.meant(&rows, title, by, Of::Song) {
            if let Some(worked) = self.plays(&rows[i], i)? {
                return Ok(worked);
            }
        }
        self.stays.set(true);
        if !self.here.in_apps {
            return Ok(self.there_only(&format!("results for {}", quoted(words))));
        }
        Ok(opened(words, &self.name, &Then::Play, true))
    }
    /// Shown by a link, and started by the person: its window is closed to
    /// Sable.
    fn there_only(&self, what: &str) -> Worked {
        not(&format!(
            "Showing {what} in {}. Turn on “Work inside apps” in Settings → Ask to start it",
            self.name
        ))
        .into()
    }
    /// By Apple's link alone, where its window is closed to Sable, and else on
    /// its site.
    fn link(&self, name: &str, by: Option<&str>, of: Of, then: &Then) -> Result<Worked, Not> {
        let Some(known) = self.by_link(name, by, of) else {
            let words = together(name, by);
            return match self.on_site(&words)? {
                false => Err(self.barred()),
                true if *then == Then::Show => Ok(opened(&words, &self.name, then, true)),
                true => Ok(self.there_only(&format!("results for {}", quoted(&words)))),
            };
        };
        self.stays.set(true);
        let what = called(&known.title, &known.by);
        Ok(match then {
            Then::Show => unseen(format!("Asked {} to show {what}", self.name)).into(),
            _ => self.there_only(&what),
        })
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
            if here.pc.show_in(&self.app, &link, &here.stop) {
                self.appears()?;
                if title.is_empty() || !here.in_apps {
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
        if !here.in_apps {
            // Its site needs no window.
            return match self.on_site(words)? {
                true => Ok(Shows::Opened),
                false => Err(self.barred()),
            };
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
        if !self.known.parts.menus && self.on_site(words)? {
            return Ok(Shows::Opened);
        }
        Err(Outcome::Not {
            says: format!("Couldn’t search in {}", self.name),
            offer: self.to_see(),
        }
        .into())
    }
    /// Has its site search, where it has one.
    fn on_site(&self, words: &str) -> Result<bool, Not> {
        let pc = &self.here.pc;
        let before = pc.front();
        if self.known.site.is_empty() || !pc.open(&players::filled(self.known.site, words)) {
            return Ok(false);
        }
        self.here.until(OPENS, LOOK, || pc.front() != before)?;
        // It is the browser that the person looks at now.
        self.window.set(None);
        Ok(true)
    }

    // ---- Albums and artists ----

    fn page(&self, name: &str, by: Option<&str>, of: Of, then: &Then) -> Result<Worked, Not> {
        let words = together(name, by);
        if !self.known.parts.menus {
            self.results(&words, "")?;
            self.stays.set(true);
            if !self.here.in_apps && *then == Then::Play {
                return Ok(self.there_only(&format!("results for {}", quoted(&words))));
            }
            return Ok(opened(&words, &self.name, then, true));
        }
        self.open()?;
        let title = match self.find(name, by, of, true) {
            Ok((row, i)) => match self.order(Order::Enter(i))? {
                Said::Done => row.title().to_owned(),
                _ => return Err(self.no_page(row.title())),
            },
            Err(no) => {
                let none =
                    matches!(no.outcome, Outcome::Not { .. }) && !no.touched && !no.asks_there;
                let known = none.then(|| self.by_link(name, by, of)).flatten();
                let Some(known) = known else {
                    return Err(no);
                };
                match self.order(Order::Shown(known.title.clone())) {
                    Ok(Said::Done) => known.title,
                    _ => return Err(no),
                }
            }
        };
        if *then == Then::Show {
            return Ok(done(format!("{} is open in {}", quoted(&title), self.name)).into());
        }
        self.whole_page(&title, of)
    }
    fn no_page(&self, title: &str) -> Not {
        Outcome::Not {
            says: format!("Couldn’t open {} in {}", quoted(title), self.name),
            offer: self.to_see(),
        }
        .into()
    }
    /// Opens Apple's own link to what its public search has found.
    fn by_link(&self, name: &str, by: Option<&str>, of: Of) -> Option<lookup::Known> {
        let here = self.here;
        let mut known = self.known_to_apple(&together(name, by), of);
        let tunes = known.iter().map(|k| Tune {
            title: &k.title,
            by: &k.by,
        });
        let Fit::One(i) = pick::tune(name, by, &tunes.collect::<Vec<_>>()) else {
            return None;
        };
        let known = known.swap_remove(i);
        let there = !known.link.is_empty() && here.pc.show_in(&self.app, &known.link, &here.stop);
        there.then_some(known)
    }
    /// Whether the song that plays is one of the page that is open. One that
    /// began with the press is, where the page is too long to be read whole:
    /// it can stand in the rest. `None` where it cannot be read at all.
    fn holds(&self, now: &Playing) -> Option<bool> {
        let order = Order::Songs {
            all: Some(LOOKS.min(self.left())),
            until: Some(now.title.clone()),
        };
        match self.order(order) {
            Ok(Said::Rows { rows, whole, .. }) => {
                let there = rows.iter().any(|r| pick::same(of(r), song_of(now)));
                // At one of its title by somebody else nobody has read on.
                let title = now.title.to_lowercase();
                let other = rows.iter().any(|r| r.title().to_lowercase() == title);
                let part = !whole && !other && rows.iter().any(Row::song);
                (there || whole || part).then_some(there || part)
            }
            _ => None,
        }
    }
    /// Plays all of the page that is open. It plays once a song of that page
    /// does: a queue from before goes on to its next song as well.
    fn whole_page(&self, title: &str, of: Of) -> Result<Worked, Not> {
        // The list can begin with the song that plays, and then that begins
        // again.
        let new = |now: &Playing, before: Option<&Playing>| {
            before.is_none_or(|b| {
                let again = now.position.zip(b.position).is_some_and(|(n, b)| n < b);
                b.title != now.title || b.state != State::Playing || again
            })
        };
        // The last new song, and whether it is one of them.
        let last = RefCell::new((String::new(), None));
        let is = |now: &Playing, before: Option<&Playing>| {
            if !new(now, before) {
                return false;
            }
            let mut last = last.borrow_mut();
            if last.0 != now.title {
                let theirs = of == Of::Artist && pick::is_by(title, &now.artist);
                let holds = if theirs { Some(true) } else { self.holds(now) };
                *last = (now.title.clone(), holds)
            }
            last.1 != Some(false)
        };
        let what = quoted(title);
        let started = self.start(Order::PlayPage, &what, is)?;
        let (other, holds) = last.into_inner();
        let asked = format!("Asked {} to play {what}", self.name);
        Ok(match started {
            Started::Plays(_, back) if holds == Some(true) => {
                Worked::from(done(format!("Playing {what} in {}", self.name))).with(back)
            }
            Started::Plays(_, back) | Started::Unseen(back) => {
                let but = match other.is_empty() {
                    true => "nothing changed yet".into(),
                    false => format!("couldn’t confirm {} is from there", quoted(&other)),
                };
                Worked::from(unseen(format!("{asked}, but {but}"))).with(back)
            }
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

    /// The playlists of the person, and whether these are all of them.
    fn lists(&self) -> Result<(Vec<String>, bool), Not> {
        let read = || -> Result<(Vec<String>, bool), Not> {
            Ok(match self.order(Order::Lists)? {
                Said::Lists { names, whole } => (names, whole),
                _ => (vec![], false),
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
            self.cold.set(now.0.is_empty() || now != all);
            all = now
        }
        self.cold.set(false);
        Ok(all)
    }
    fn no_list(&self, said: &str, all: &[String], whole: bool) -> Not {
        let (said, name) = (quoted(said), &self.name);
        self.not(match all.is_empty() {
            true => format!("Couldn’t find any playlists in {name}"),
            false if whole => format!("Couldn’t find a playlist named {said} in {name}"),
            false => {
                format!("Couldn’t read all playlists in {name}, and didn’t find {said}")
            }
        })
    }
    /// The one list that is meant. Of two with one name the person says
    /// which, by where it stands. `what` goes on with the answer.
    fn list(
        &self,
        said: &str,
        all: &[String],
        whole: bool,
        what: &Music,
    ) -> Result<Option<usize>, Not> {
        let Act::Music { then, .. } = self.act else {
            return Ok(None);
        };
        let names: Vec<&str> = all.iter().map(String::as_str).collect();
        // The answer to that question.
        if let Some(nth) = self.here.nth {
            let mut same = names.iter().enumerate().filter(|(_, n)| **n == said);
            return Ok(same.nth(nth).map(|(i, _)| i));
        }
        let exact: Vec<usize> = (0..all.len()).filter(|i| all[*i] == said).collect();
        // The only one with a word in it is that among all of them.
        let fit = match then {
            Then::AddTo(_) => pick::name_to_keep(said, &names, whole),
            _ if whole => pick::name(said, &names),
            _ => pick::whole_name(said, &names),
        };
        let few = match (exact.as_slice(), fit) {
            ([one], _) => return Ok(Some(*one)),
            ([], Fit::None) => return Ok(None),
            ([], Fit::One(i)) => return Ok(Some(i)),
            ([], Fit::Few(few)) => few,
            (exact, _) => exact.to_vec(),
        };
        // To add to one of two that nothing tells apart is refused further
        // on, and no answer would help. One alone only comes close.
        let alike = few.len() > 1 && few.iter().all(|i| all[*i] == all[few[0]]);
        if matches!(then, Then::AddTo(_)) && alike {
            return Ok(Some(few[0]));
        }
        let each = few.iter().map(|i| {
            let name = &all[*i];
            let nth = names[..*i].iter().filter(|n| *n == name).count();
            let twin = names.iter().filter(|n| *n == name).count() > 1;
            let answer = match twin {
                true => format!("{} ({})", bare(name), nth + 1),
                false => bare(name),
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
        let (all, whole) = self.lists()?;
        let what = Music::Playlist(said.to_owned());
        let title = match self.list(said, &all, whole, &what)? {
            Some(i) => match self.order(Order::Open(i))? {
                Said::Done => all[i].clone(),
                _ => return Err(self.no_page(&all[i])),
            },
            // The person looks for one, and what there is of it is an answer.
            None if *then == Then::Show => return self.found(said),
            // One of the player's own, which stands in no list of the
            // person's. Its name is looked for there and nowhere else.
            None => {
                let none = self.found_none(said, None).outcome;
                let found = self.find(said, None, Of::Album, false);
                let (row, i) = found.map_err(|no| match no.outcome == none {
                    true => self.no_list(said, &all, whole),
                    false => no,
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
        self.whole_page(&title, Of::Album)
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
            Ok(Said::Done) => self.whole_page(&title, Of::Album),
            _ => Ok(worked),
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
        ..Row::default()
    }
}
fn called(title: &str, by: &str) -> String {
    match by.is_empty() {
        true => quoted(title),
        false => format!("{} by {}", quoted(title), bare(by)),
    }
}
/// Which of the rows is meant. `tells`: in this window a song can be told from
/// an album. `keeps`: it stays where it goes.
fn meant(rows: &[Row], title: &str, by: Option<&str>, kind: Of, tells: bool, keeps: bool) -> Fit {
    let songs = tells || rows.iter().any(Row::song);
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
            match pick::whole_name(title, &names) {
                Fit::Few(few) if few.iter().all(|i| names[*i] == names[few[0]]) => Fit::One(few[0]),
                fit => fit,
            }
        }
        _ => {
            let tunes: Vec<Tune> = all.iter().map(|(_, r)| of(r)).collect();
            match keeps {
                true => pick::tune_to_keep(title, by, &tunes),
                false => pick::tune(title, by, &tunes),
            }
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
fn this_song(title: &str) -> String {
    match title {
        "" => "This song".into(),
        title => quoted(title),
    }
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
            let song = this_song(title);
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
    if known.parts.bar.is_empty() && !matches!(turn, Turn::Shuffle(_)) {
        return None;
    }
    if !here.in_apps {
        return Some(barred("use that control", &app.name).into());
    }
    if known.parts.bar.is_empty() {
        return shuffle_by_name(here, window, &app.name, key);
    }
    let marks = matches!(turn, Turn::Favourite(_));
    if marks && title.is_empty() {
        return Some(not(&format!("Nothing is playing in {}", app.name)).into());
    }
    let id = AppId::of(app);
    // A mark is for this song, and the next one can begin at any moment.
    let still = match now.filter(|_| marks) {
        Some(now) => add::still(here, &id, title, Some(&now.artist)),
        None => any_song(),
    };
    let about = marks || matches!(turn, Turn::Seek(_) | Turn::Skip(_));
    let undoing = |back| {
        Way::Window(Undoing::Turned {
            window,
            app: app.name.clone(),
            parts: &known.parts,
            turn: back,
            title: about.then(|| title.to_owned()),
        })
    };
    let (parts, terms) = (&known.parts, here.terms());
    let said = here
        .pc
        .in_player(window, parts, Order::Turn(turn), &terms, &still);
    if said == Ok(Said::Lost(Lost::Song)) {
        let now = match here.pc.player(&Which::Named(id), Key::Now, &here.stop) {
            Answer::Already(now) => Some(now),
            _ => None,
        };
        let now = add::instead(now, title);
        let says = format!(
            "{now}, so Sable didn’t change favorites for {}",
            quoted(title)
        );
        return Some(not(&says).into());
    }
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
            if turn == Turn::Favourite(false) {
                return already(&format!("{} isn’t a favorite", this_song(title))).into();
            }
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
    if !here.in_apps {
        return Some(barred("start music", &app.name).into());
    }
    let which = Which::Named(AppId::of(app));
    let (parts, terms) = (&known.parts, here.terms());
    let said = here
        .pc
        .in_player(window, parts, Order::PlayBar, &terms, &any_song());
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
    if !here.in_apps {
        let (Undoing::Turned { app, .. } | Undoing::Added { app, .. }) = undoing;
        return barred("undo that", app).into();
    }
    let ask = |window, parts, order| {
        let terms = here.terms();
        here.pc.in_player(window, parts, order, &terms, &any_song())
    };
    match undoing {
        Undoing::Turned {
            window,
            app,
            parts,
            turn,
            title,
        } => {
            let mut still = any_song();
            if let Some(title) = title {
                let known = here.known().entries().iter().find(|a| a.name == *app);
                let id = known.map(AppId::of);
                let which = id.clone().map(Which::Named);
                let now = which.map(|w| here.pc.player(&w, Key::Now, &here.stop));
                if matches!(&now, Some(Answer::Already(now)) if now.title != *title) {
                    return theirs("The song");
                }
                if let (Some(id), Turn::Favourite(_)) = (id, turn) {
                    still = add::still(here, &id, title, None)
                }
            }
            let (terms, order) = (here.terms(), Order::Turn(*turn));
            let said = here.pc.in_player(*window, parts, order, &terms, &still);
            if said == Ok(Said::Lost(Lost::Song)) {
                return theirs("The song");
            }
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
            let read = || {
                let end = Order::Songs {
                    all: None,
                    until: None,
                };
                ask(*window, parts, end)
            };
            let taken = || -> Result<Option<Worked>, Why> {
                // From here on the page that is open now is the one before.
                ask(*window, parts, Order::Look)?;
                let Said::Lists { names, .. } = ask(*window, parts, Order::Lists)? else {
                    return Ok(None);
                };
                let mut same = (0..names.len()).filter(|i| names[*i] == *list);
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
                let Some(at) = there(read()?) else {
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
                    left = there(read()?);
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
