//! What the shell looks into without a window of Files: a folder in the Dock,
//! a file that is looked at from there, and one that Search found. The card
//! over the Dock is [`glance`], in the window of the previews. Here is who
//! reads for it and what a press does. What Search shows is its own.
//!
//! None of it is there before somebody rests on a folder. A thread reads the
//! folder once and ends, what hears of changes in it goes with the card, and
//! a folder nobody waits for is given up on the way. The thread that draws the
//! Dock asks nothing of a drive: one that does not answer costs a line on the
//! card, and never the Dock.
use super::*;
use crate::{
    files::choices,
    files_window::{looks::Looks, order_of_dates},
};
use ::files::{
    glance::{self, Glance, PICTURE},
    preview::{Clock, Press, Told},
    words, Choices,
};
use platform_win::{
    insides,
    listing::{self, Latest, Moment, Opened, Trouble, Watch, AWAY, FOLDER},
    pictures::{has_picture, is_ours, Maker, Store},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::JoinHandle,
    time::Instant,
};

/// Wakes the loop. What was found is in the line of [`Looking`].
pub const FOUND: u32 = WM_APP + 75;
/// The pointer rests on a folder for this long before it is read.
const RESTS: f64 = 0.08;
/// The card comes without the files when nobody has answered after this long.
const PATIENCE: f64 = 0.3;
/// A folder that changes all the time is read no more often than this.
const AGAIN: f64 = 0.5;
/// So many drives may keep a thread waiting. Then no other one is asked.
const STUCK: usize = 4;
/// A picture that takes longer is not shown.
const LIMIT: Duration = Duration::from_secs(4);
/// The pointer goes this far, in units, before a file is dragged.
const SHAKE: f32 = 6.;

/// What the user has chosen for the windows of Files, for one folder.
#[derive(Clone, Copy)]
struct Chosen {
    choices: Choices,
    /// The folder is on another PC.
    far: bool,
}
impl Chosen {
    /// Its files are looked into without being asked.
    fn may_look(&self) -> bool {
        self.choices.network || !self.far
    }
}
enum News {
    Read(Chosen, std::result::Result<Latest, Trouble>),
    /// Its list is in a cloud, and was not asked for.
    Away,
    Watched(Watch),
    Icon(PathBuf, Arc<Image>),
    Picture(PathBuf, Arc<Image>),
    /// About a file that is looked at, by its ticket.
    Looked(u64, Told),
    /// A file could not be opened, in words for the user.
    Failed(String),
}
/// How a thread reaches the loop. The number says which card it is for.
#[derive(Clone)]
struct Post {
    line: mpsc::Sender<(u64, News)>,
    thread: u32,
}
impl Post {
    fn send(&self, to: u64, news: News) {
        if self.line.send((to, news)).is_ok() {
            unsafe {
                let _ = PostThreadMessageW(self.thread, FOUND, WPARAM(0), LPARAM(0));
            }
        }
    }
}
/// A folder that is to be read, for one card.
struct Question {
    card: u64,
    path: PathBuf,
    /// Where it is written down what the user has chosen.
    data: Option<PathBuf>,
    /// How large its pictures are, in pixels.
    px: u32,
    /// It was read before, and somebody hears already when it changes.
    again: bool,
    /// Set when it does. A folder may change a thousand times a second, and
    /// the loop hears of that once.
    changed: Arc<AtomicBool>,
    /// Nobody waits for it any more.
    over: AtomicBool,
}
impl Question {
    fn is_over(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }
    fn answer(&self, post: &Post) {
        #[cfg(test)]
        tests::waits_for(&self.path);
        let tell = |news| {
            if !self.is_over() {
                post.send(self.card, news)
            }
        };
        let is = insides::facts(&self.path);
        if is.is_some_and(|is| is.folder && is.away) {
            return tell(News::Away);
        }
        let chosen = Chosen {
            choices: chosen(self.data.as_deref()),
            far: listing::is_far(&self.path),
        };
        let seen = chosen.choices.seen();
        let shows = |marks| seen.shows(|mark| marks & mark != 0);
        let since = listing::written(&self.path);
        let found = listing::newest(&self.path, glance::NEWEST, &shows, &self.over);
        let all = found.as_ref().ok().cloned();
        tell(News::Read(chosen, found));
        let Some(all) = all.filter(|_| !self.is_over()) else {
            return;
        };
        if !self.again {
            let changed = self.changed.clone();
            let hears = move || changed.store(true, Ordering::Relaxed);
            if let Some(watch) = listing::watch(&self.path, all.at, since, hears) {
                tell(News::Watched(watch))
            }
        }
        self.icons(&all, chosen, &tell);
        if chosen.may_look() && chosen.choices.pictures {
            self.pictures(&all, &tell)
        }
    }
    /// The files of it that have something to show: one that is only online
    /// has its type's icon, which nobody has to fetch.
    fn files<'a>(&'a self, all: &'a Latest) -> impl Iterator<Item = (PathBuf, String, bool)> + 'a {
        let files = all.newest.iter().filter(|n| !n.is(FOLDER));
        files.take_while(|_| !self.is_over()).map(|n| {
            let path = self.path.join(&n.name);
            let ending = path.extension().unwrap_or_default().to_string_lossy();
            let ending = ending.to_lowercase();
            (path, ending, n.is(AWAY))
        })
    }
    fn icons(&self, all: &Latest, chosen: Chosen, tell: &dyn Fn(News)) {
        for (path, ending, _) in self.files(all) {
            if let Some(icon) = listing::kind(&ending, self.px).icon {
                tell(News::Icon(path, icon))
            }
        }
        // The icon a program brings along is in the program.
        if !chosen.may_look() {
            return;
        }
        for (path, ending, away) in self.files(all) {
            if !away && listing::has_own_icon(&ending) {
                if let Some(icon) = listing::own_icon(&path, self.px) {
                    tell(News::Icon(path, Arc::new(icon)))
                }
            }
        }
    }
    /// Pictures that Windows has, and those of common images made here. No
    /// other maker's code runs in the shell for them.
    fn pictures(&self, all: &Latest, tell: &dyn Fn(News)) {
        let store = Store::new().ok();
        let maker = Maker::new().ok();
        for (path, ending, away) in self.files(all) {
            if away || !has_picture(&ending) && !is_ours(&ending) {
                continue;
            }
            let there = || store.as_ref()?.find(&path, self.px);
            let from = Instant::now();
            let go_on = || !self.is_over() && from.elapsed() < LIMIT;
            let room = (self.px, self.px);
            let made = |maker: &Maker| maker.picture_or(&path, room, &go_on, &there).ok();
            let picture = if is_ours(&ending) {
                maker.as_ref().and_then(made)
            } else {
                there()
            };
            if let Some(picture) = picture {
                tell(News::Picture(path, Arc::new(picture)))
            }
        }
    }
}
/// What the user has chosen for the windows of Files. It is written in this
/// folder.
fn chosen(data: Option<&Path>) -> Choices {
    data.map_or_else(Choices::default, |data| choices::read(data).0)
}
/// A card, and what goes on for it.
struct Card {
    number: u64,
    /// Its tile, as the previews count them.
    tile: usize,
    path: PathBuf,
    data: Option<PathBuf>,
    px: u32,
    /// The card itself, until the previews have it.
    held: Option<Box<Glance>>,
    /// When it comes, whether its files are known or not. None while the
    /// pointer has not rested for long enough to open anything.
    opens: Option<f64>,
    /// When its folder was last asked for, and whether it changed since.
    asked: f64,
    changed: Arc<AtomicBool>,
    _watch: Option<Watch>,
}
/// Where the button went down on a card.
#[derive(Clone, Copy)]
struct Pressed {
    spot: glance::Spot,
    at: POINT,
    /// From the top of the thumb to the pointer.
    grip: f32,
}
#[derive(Default)]
pub struct Looking {
    line: Option<(Post, mpsc::Receiver<(u64, News)>)>,
    /// The card that is shown, and the one that may come next.
    shown: Option<Card>,
    next: Option<Card>,
    reads: Vec<(Arc<Question>, JoinHandle<()>)>,
    looks: Option<Arc<Looks>>,
    /// The tickets of what is still to be found out for the card.
    tickets: Vec<u64>,
    pressed: Option<Pressed>,
    cards: u64,
}
impl Looking {
    fn post(&mut self) -> Post {
        let (post, _) = self.line.get_or_insert_with(|| {
            let (line, news) = mpsc::channel();
            let thread = unsafe { GetCurrentThreadId() };
            (Post { line, thread }, news)
        });
        post.clone()
    }
    /// Whoever looks into files for the shell. It has threads only while
    /// somebody looks at one.
    fn looks(&mut self) -> Arc<Looks> {
        if let Some(looks) = &self.looks {
            return looks.clone();
        }
        let post = self.post();
        let looks = Looks::new(move |ticket, told| post.send(0, News::Looked(ticket, told)));
        // The process that knows films and documents is this very program,
        // which a test is not.
        if !cfg!(test) {
            if let Ok(start) = files::guest::keeper::Start::pictures() {
                looks.join(start)
            }
        }
        self.looks.insert(looks).clone()
    }
    /// Read a folder for a card. One that a thread is on already, because its
    /// drive does not answer, is not asked for by a second one.
    fn read(&mut self, card: &mut Card, again: bool, t: f64) {
        card.asked = t;
        card.changed.store(false, Ordering::Relaxed);
        self.reads.retain(|(_, thread)| !thread.is_finished());
        if self.reads.len() >= STUCK || self.reads.iter().any(|(q, _)| q.path == card.path) {
            return;
        }
        let question = Arc::new(Question {
            card: card.number,
            path: card.path.clone(),
            data: card.data.clone(),
            px: card.px,
            again,
            changed: card.changed.clone(),
            over: AtomicBool::new(false),
        });
        let (post, asked) = (self.post(), question.clone());
        let thread = std::thread::Builder::new()
            .name("sable-folder".into())
            .spawn(move || {
                let _apartment = platform_win::Apartment::enter();
                asked.answer(&post)
            });
        match thread {
            Ok(thread) => self.reads.push((question, thread)),
            Err(e) => eprintln!("Dock: no thread to read a folder: {e}"),
        }
    }
    /// A thread is on this folder for this card.
    fn is_read(&self, card: &Card) -> bool {
        let mut reads = self.reads.iter();
        reads.any(|(q, thread)| q.card == card.number && !thread.is_finished())
    }
    fn card(&mut self, number: u64) -> Option<&mut Card> {
        let cards = self.next.iter_mut().chain(&mut self.shown);
        cards.into_iter().find(|c| c.number == number)
    }
    /// Nobody waits for this card any more.
    fn leave(&self, card: Option<Card>) {
        let Some(card) = card else { return };
        for (question, _) in self.reads.iter().filter(|(q, _)| q.card == card.number) {
            question.over.store(true, Ordering::Relaxed)
        }
    }
    /// The file that was looked at on the card is not any more.
    fn forget(&mut self) {
        let looks = self.looks.as_ref().filter(|_| !self.tickets.is_empty());
        if let Some(looks) = looks {
            self.tickets.iter().for_each(|t| looks.stop(*t))
        }
        self.tickets.clear();
        self.pressed = None
    }
    /// How many threads there are, and whether anything is kept at all.
    #[cfg(test)]
    pub fn at_work(&mut self) -> (usize, bool) {
        self.reads.retain(|(_, thread)| !thread.is_finished());
        let kept = self.shown.is_some() || self.next.is_some() || !self.tickets.is_empty();
        (self.reads.len(), kept)
    }
}

impl App {
    /// The Dock looks into its folders for somebody whose folders open in
    /// Sable, and who lets previews show what is in things.
    pub fn shows_folders(&self) -> bool {
        self.uses_files() && !self.bar.prefs.preview_private
    }
    /// The folder a tile of a Dock stands for, and its name.
    pub fn folder_under(&self, tile: usize) -> Option<(PathBuf, String)> {
        if !self.shows_folders() {
            return None;
        }
        let (s, i) = cockpit::tile_of(tile);
        let (_, dock) = self.screens.get(s)?.dock.as_ref()?;
        let tile = dock.apps.get(i.wrapping_sub(dock.suite_count()))?;
        if tile.kind != ItemKind::Folder {
            return None;
        }
        let mut apps = self.bar.inventory.apps.iter();
        let folder = apps.find(|a| a.id == tile.id)?;
        Some((PathBuf::from(&folder.target), tile.name.clone()))
    }
    /// Begin to read the folder under the pointer. Its card comes later, or
    /// never.
    fn begin_card(&mut self, tile: usize, t: f64) {
        if self.looking.next.as_ref().is_some_and(|c| c.tile == tile) {
            return;
        }
        let Some((path, name)) = self.folder_under(tile) else {
            return;
        };
        let Some((anchor, work, scale)) = self.over_tile(tile) else {
            return;
        };
        let (day_first, whole_day) = order_of_dates();
        let clock = Clock {
            today: Moment::now(),
            day_first,
            whole_day,
        };
        let room = window_preview::room(anchor, work, scale);
        let last = self.looking.next.take();
        self.looking.leave(last);
        self.looking.cards += 1;
        let mut card = Card {
            number: self.looking.cards,
            tile,
            path: path.clone(),
            data: self.files_data(),
            px: (PICTURE * scale).round() as u32,
            held: Some(Box::new(Glance::new(path, name, clock, room))),
            opens: None,
            asked: t,
            changed: Default::default(),
            _watch: None,
        };
        self.looking.read(&mut card, false, t);
        self.looking.next = Some(card)
    }
    /// The card of a folder is to come, as soon as its files are known.
    pub fn open_folder_card(&mut self, tile: usize, t: f64) {
        self.begin_card(tile, t);
        if let Some(card) = &mut self.looking.next {
            card.opens = Some(t + PATIENCE)
        }
    }
    /// What was found since the last pass, and what is to be done about it.
    /// `t` is the time of the pass.
    pub fn look_pass(&mut self, t: f64) -> Result<()> {
        if self.looking.line.is_none() && !self.previews.phase.active() {
            return Ok(());
        }
        if let Some((tile, since)) = self.previews.phase.next() {
            if t - since >= RESTS {
                self.begin_card(tile, t)
            }
        }
        self.look_away();
        self.search.dirty |= self.bar.look_wakes().is_some_and(|at| at <= t);
        // A thread that is done has sent all it had to say, so this comes
        // before that is read.
        let done = |l: &Looking, c: &Option<Card>| c.as_ref().is_some_and(|c| !l.is_read(c));
        let idle = (
            done(&self.looking, &self.looking.next),
            done(&self.looking, &self.looking.shown),
        );
        while let Some((to, news)) = self.found() {
            self.take_in(to, news, t)
        }
        self.read_again(idle, t);
        self.bring_card(t)
    }
    fn found(&self) -> Option<(u64, News)> {
        self.looking.line.as_ref()?.1.try_recv().ok()
    }
    /// Let go of what nobody looks at any more.
    fn look_away(&mut self) {
        let phase = self.previews.phase;
        let about = |tile| phase.next().is_some_and(|n| n.0 == tile) || phase.tile() == Some(tile);
        if let Some(card) = self.looking.next.take_if(|c| !about(c.tile)) {
            self.looking.leave(Some(card))
        }
        if self.looking.shown.is_some() && self.previews.glance().is_none() {
            let card = self.looking.shown.take();
            self.looking.leave(card);
            self.looking.forget()
        }
    }
    /// Do something to a card, wherever it is.
    fn on_card<T>(&mut self, number: u64, change: impl FnOnce(&mut Glance) -> T) -> Option<T> {
        let is = |c: &&mut Card| c.number == number;
        if let Some(card) = self.looking.next.as_mut().filter(is) {
            return card.held.as_mut().map(|g| change(g));
        }
        self.looking.shown.as_mut().filter(is)?;
        self.previews.change(change)
    }
    fn take_in(&mut self, to: u64, news: News, t: f64) {
        let card = self.looking.card(to);
        match news {
            News::Failed(why) => self.notice(why),
            News::Looked(ticket, told) if self.bar.look_awaits(ticket) => {
                self.bar.look_told(ticket, told, t);
                self.search.dirty = true
            }
            News::Looked(ticket, told) => {
                self.previews.change(|g| g.told(ticket, told, t));
            }
            News::Watched(watch) => {
                if let Some(card) = card {
                    card._watch = Some(watch)
                }
            }
            News::Read(chosen, found) => {
                let tile = card.map(|c| c.tile);
                let taken = self.on_card(to, |g| {
                    let (waited, still) = (g.waits(), g.holds_still());
                    if !still {
                        g.choose(chosen.choices, chosen.far);
                        g.read(&found)
                    }
                    (still, waited.then(|| g.first()))
                });
                match (taken, tile, &self.looking.shown) {
                    // A row under the pointer stays the one it was. The folder
                    // is read again when the pointer has left.
                    (Some((true, _)), _, Some(card)) => card.changed.store(true, Ordering::Relaxed),
                    (Some((_, Some(first))), Some(tile), Some(card)) if card.number == to => {
                        self.keys_on_card(tile, first)
                    }
                    _ => {}
                }
            }
            News::Away => {
                self.on_card(to, Glance::is_away);
            }
            News::Icon(path, icon) => {
                self.on_card(to, |g| g.icon(&path, icon));
            }
            News::Picture(path, picture) => {
                self.on_card(to, |g| g.picture(&path, picture));
            }
        }
    }
    /// Read a folder that has changed once more, or one that somebody else's
    /// question kept from being read. `idle` says of which card no thread was
    /// at work before the news was read.
    fn read_again(&mut self, idle: (bool, bool), t: f64) {
        let waits = |c: &Card| c.held.as_ref().is_some_and(|g| g.waits());
        if let Some(mut card) = self.looking.next.take_if(|c| idle.0 && waits(c)) {
            self.looking.read(&mut card, false, t);
            self.looking.next = Some(card)
        }
        let Some((glance, ..)) = self.previews.glance().filter(|_| idle.1) else {
            return;
        };
        let (waits, still) = (glance.waits(), glance.holds_still());
        let due =
            |c: &Card| waits || c.changed.load(Ordering::Relaxed) && !still && t - c.asked >= AGAIN;
        if let Some(mut card) = self.looking.shown.take_if(|c| due(c)) {
            self.looking.read(&mut card, !waits, t);
            self.looking.shown = Some(card)
        }
    }
    /// The card comes once its files are known, or when it has waited for
    /// them long enough.
    fn bring_card(&mut self, t: f64) -> Result<()> {
        let ready = |c: &mut Card| {
            let waits = c.held.as_ref().is_some_and(|g| g.waits());
            c.opens.is_some_and(|by| !waits || by <= t)
        };
        let Some(mut card) = self.looking.next.take_if(ready) else {
            return Ok(());
        };
        let place = self.over_tile(card.tile);
        let (Some((anchor, work, scale)), Some(glance)) = (place, card.held.take()) else {
            self.looking.leave(Some(card));
            return Ok(());
        };
        let (tile, first) = (card.tile, glance.first());
        let (s, _) = cockpit::tile_of(tile);
        let elsewhere = |other| cockpit::tile_of(other).0 != s;
        if self.previews.tile().is_some_and(elsewhere) {
            self.close_preview(false)
        }
        let last = self.looking.shown.take();
        self.looking.leave(last);
        self.looking.forget();
        self.looking.shown = Some(card);
        self.previews
            .show_folder(tile, glance, anchor, work, scale)?;
        if let Some((surface, dock)) = &mut self.screens[s].dock {
            dock.previewing = true;
            surface.dirty = true
        }
        self.keys_on_card(tile, first);
        Ok(())
    }
    /// The card that was to come does not any more.
    pub fn drop_next_card(&mut self) {
        let card = self.looking.next.take();
        self.looking.leave(card)
    }
    /// Ask for what the card has to know after it was laid out.
    pub fn look_asks(&mut self) {
        let (asks, stops) = self.previews.wants();
        if asks.is_empty() && stops.is_empty() {
            return;
        }
        let looks = self.looking.looks();
        for ticket in stops {
            looks.stop(ticket);
            self.looking.tickets.retain(|t| *t != ticket)
        }
        for ask in asks {
            if !self.looking.tickets.contains(&ask.ticket) {
                self.looking.tickets.push(ask.ticket)
            }
            looks.ask(ask)
        }
    }

    // ---- A result of Search ----

    /// Look into the chosen result. False where there is nothing to look into.
    pub fn look_at_result(&mut self) -> bool {
        if self.bar.looks_at().is_none() {
            return false;
        }
        let network = chosen(self.files_data().as_deref()).network;
        self.bar.look(now(), network)
    }
    /// The next frame of the file that is looked at in Search. True while it
    /// moves.
    pub fn look_in_search(&mut self, dt: f32) -> bool {
        let scale = self.search.scale;
        let moves = self
            .bar
            .step_look(dt, now(), &self.renderer, scale, self.reduce);
        self.ask_for_search();
        moves
    }
    /// Search has closed, and nobody waits for an answer.
    pub fn look_ends(&mut self) {
        self.bar.drop_look();
        self.ask_for_search()
    }
    fn ask_for_search(&mut self) {
        let (asks, stops) = self.bar.look_wants();
        if asks.is_empty() && stops.is_empty() {
            return;
        }
        let looks = self.looking.looks();
        stops.into_iter().for_each(|ticket| looks.stop(ticket));
        asks.into_iter().for_each(|ask| looks.ask(ask))
    }

    // ---- What a press does ----

    /// The button went down on the card, at a point of the screen.
    pub fn card_down(&mut self, spot: glance::Spot, at: POINT) {
        let y = self.on_the_card(at).map_or(0., |p| p.1);
        let glance = self.previews.glance().map(|(g, ..)| g);
        let thumb = glance.and_then(|g| g.thumb());
        self.looking.pressed = Some(Pressed {
            spot,
            at,
            grip: y - thumb.unwrap_or(0.),
        })
    }
    /// A point of the screen on the card, in its units.
    fn on_the_card(&self, at: POINT) -> Option<(f32, f32)> {
        let (_, place, scale) = self.previews.glance()?;
        let to = |v: i32, from: i32| (v - from) as f32 / scale;
        Some((to(at.x, place.left), to(at.y, place.top)))
    }
    /// The pointer has moved with the button down. A file goes with it, and
    /// so does the thumb of a file that is looked at.
    pub fn card_pulled(&mut self, at: POINT) -> Result<()> {
        let (Some(pressed), Some(here)) = (self.looking.pressed, self.on_the_card(at)) else {
            return Ok(());
        };
        let scale = self.previews.glance().map_or(1., |g| g.2);
        let far = (at.x - pressed.at.x).abs().max((at.y - pressed.at.y).abs());
        match pressed.spot {
            glance::Spot::In(Press::Thumb) => {
                self.previews.change(|g| g.pull(here.1 - pressed.grip));
            }
            glance::Spot::File(i) if far as f32 > SHAKE * scale => return self.drag_looked(i),
            _ => {}
        }
        Ok(())
    }
    /// The button came up. It counts where it went down.
    pub fn card_up(&mut self, spot: Option<glance::Spot>) -> Result<()> {
        match self.looking.pressed.take() {
            Some(pressed) if Some(pressed.spot) == spot => self.card_press(pressed.spot),
            _ => Ok(()),
        }
    }
    /// The button is down on the card.
    pub fn card_is_held(&self) -> bool {
        self.looking.pressed.is_some()
    }
    pub fn card_press(&mut self, spot: glance::Spot) -> Result<()> {
        let Some((glance, ..)) = self.previews.glance() else {
            return Ok(());
        };
        let file = glance.of(spot).and_then(|i| glance.file(i));
        let file = file.map(|(path, _)| path.to_path_buf());
        let whole = glance.path.clone();
        match spot {
            glance::Spot::Eye(i) => {
                self.previews.change(|g| g.look(i, now()));
            }
            glance::Spot::Back => {
                self.previews.change(Glance::put_away);
            }
            glance::Spot::In(press) => {
                self.previews.change(|g| g.press(press));
            }
            glance::Spot::Body => {}
            // A proof opens nothing on the user's desktop.
            _ if !self.bar.writable => {}
            glance::Spot::Whole => {
                self.open_folder(&whole);
                self.close_preview(true)
            }
            glance::Spot::File(_) | glance::Spot::Open => {
                if let Some(path) = file {
                    self.open_looked(path)
                }
                self.close_preview(true)
            }
        }
        Ok(())
    }
    /// Open a file with its program, and a folder the way folders open here.
    /// Either may wait for its drive, so it is not done on this thread.
    pub fn open_looked(&mut self, path: PathBuf) {
        let post = self.looking.post();
        let open = move || match listing::open_file(&path) {
            Opened::Started => {}
            Opened::Folder(to) => {
                platform_win::folders::open(&to);
            }
            // The user was asked for more rights, and said no.
            Opened::Failed(code) if code == ERROR_CANCELLED.0 => {}
            Opened::Failed(code) => {
                let name = path.file_name().unwrap_or(path.as_os_str());
                let why = words::not_opened(&name.to_string_lossy(), code);
                post.send(0, News::Failed(why))
            }
        };
        let made = std::thread::Builder::new().name("sable-open".into());
        if let Err(e) = made.spawn(open) {
            eprintln!("Dock: no thread to open a file: {e}")
        }
    }
    /// Drag a file of the card to wherever it is let go. The card goes, so it
    /// is in nobody's way.
    fn drag_looked(&mut self, i: usize) -> Result<()> {
        let (Some((glance, ..)), Some(hwnd)) = (self.previews.glance(), self.previews.hwnd())
        else {
            return Ok(());
        };
        let Some((path, folder)) = glance.file(i) else {
            return Ok(());
        };
        let carried = [(path.to_path_buf(), folder)];
        let card = glance.in_hand(i);
        self.close_preview(true);
        self.hand_out(hwnd, &carried, card)
    }
    /// Hand files that lie in a folder to a drag. What becomes of them is
    /// between their folder and whoever takes them, as it is for a drag out
    /// of a window: here none is deleted, whatever the other one says.
    fn hand_out(
        &mut self,
        hwnd: HWND,
        carried: &[platform_win::dragout::Carried],
        card: Option<Arc<Image>>,
    ) -> Result<()> {
        unsafe {
            let _ = ReleaseCapture();
        }
        let card = card.as_ref().map(|image| {
            let middle = (image.width as i32 / 2, image.height as i32 / 2);
            (&**image, middle)
        });
        platform_win::dragout::drag(hwnd, carried, card, platform_win::dragout::Wants::Usual);
        // The drag ran a loop of its own. Catch up with what it missed.
        self.mark_docks();
        self.mark_notches();
        self.refresh_windows();
        self.shelf_tick(now())
    }
}

#[cfg(test)]
mod tests;
