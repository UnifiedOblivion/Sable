//! One file, looked at. A part of its own: it is given a path, a place and a
//! clock, says what it has to know, and draws what it is told. The window
//! has it over the list and at its right side, and the Dock, the Shelf and
//! Search can have one as well.
//!
//! What is known without opening the file stands there in the first picture.
//! The rest comes when it is there, into room that was kept for it.
use crate::{pane::glided, shown::Ground, words, Rect};
use platform_win::{
    insides::{self, Summary},
    listing::Moment,
};
use render::{Image, Renderer};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

mod archive;
mod draw;
mod script;
use archive::Inside;
use script::{rows, Row};
pub use script::{Ink, Script};

/// What is known of a file before it is looked into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub path: PathBuf,
    /// As it is shown, and the words for its type.
    pub name: String,
    pub kind: String,
    /// None where nobody has asked Windows about it yet.
    pub is: Option<insides::Facts>,
    /// It is on another PC, and is looked into only when somebody says so.
    pub closed: bool,
}
impl Facts {
    /// Of a file that nobody has asked Windows about, by its path alone.
    pub fn at(path: PathBuf) -> Self {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = crate::tile::told(name.to_string_lossy()).0.into_owned();
        Self {
            path,
            name,
            ..Default::default()
        }
    }
}
/// What the view wants to know, by its ticket.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub ticket: u64,
    pub path: PathBuf,
    /// The room for a picture, in pixels, and how wide an icon is.
    pub room: (u32, u32),
    pub icon: u32,
    /// Nobody has said yet what its type is called.
    pub words: bool,
    pub what: What,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// What is in it.
    All,
    /// One page of a document, as wide as the room.
    Page(u32),
    /// Bring it to this PC, and then look into it. Somebody has pressed the
    /// button for that.
    Fetch,
}
/// What somebody who may wait has found out.
#[derive(Clone, Debug)]
pub enum Told {
    Facts(Facts),
    Body(Body),
    Page(u32, Option<Arc<Image>>),
    /// It could not be brought here.
    NotFetched,
}
/// What is in a file.
#[derive(Clone, Debug)]
pub enum Body {
    /// An image, or a still of a film, as large as it fits. `of` is how large
    /// the file's own one is, and `long` how many seconds it takes.
    Picture {
        image: Arc<Image>,
        of: Option<(u32, u32)>,
        long: Option<f64>,
    },
    Text(Arc<Script>),
    Folder(Summary),
    /// What a ZIP says is in it.
    Archive(insides::Archive),
    /// A document, by how large each of its pages is.
    Pages(Vec<(f32, f32)>),
    /// Nothing that can be shown, but its icon. A sound has a length.
    Icon(Option<Arc<Image>>, Option<f64>),
}
/// The order of dates, and what day it is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    pub today: Moment,
    pub day_first: bool,
    pub whole_day: bool,
}
/// What of it can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Fetch,
    Thumb,
    /// Above or below the thumb.
    Track(bool),
    /// Out of a folder in a ZIP, to the one around it.
    Out,
    /// A file or a folder in a ZIP, by its number there. A folder is gone
    /// into, and a file only has the keyboard then.
    Member(u32),
}

/// From its edge to what is in it, and between two lines of the head.
pub const INSET: f32 = 16.;
const NAME: f32 = 14.;
const SMALL: f32 = 12.;
const LINE: f32 = 17.;
/// A line of a text, and its letters.
const ROW: f32 = 18.;
const LETTERS: f32 = 12.;
/// Between two pages.
const BETWEEN: f32 = 12.;
/// So much later the view says that it is still being read.
const PATIENCE: f64 = 0.4;
/// While its room changes, a picture of another size is not asked for.
const STILL: f64 = 0.15;
/// The time in which what came late is all there.
const FADE: f64 = 0.1;

#[derive(Default)]
pub struct View {
    /// What it was given, and what is known by now.
    given: Option<Facts>,
    facts: Option<Facts>,
    pub clock: Clock,
    /// Whoever looks wants nothing to move or to fade in.
    pub still: bool,
    /// Room that is left free at the right end of the name, for a button.
    pub aside: f32,
    ticket: u64,
    asked: bool,
    /// When it was shown, and when what is in it came.
    since: f64,
    came: f64,
    /// There from the first moment, and not waited for.
    at_once: bool,
    body: Option<Body>,
    /// Where somebody is in a ZIP.
    inside: Option<Inside>,
    /// What shows through its picture.
    ground: Ground,
    /// The room the picture was made for, and since when it is another one.
    room: (u32, u32),
    other: Option<f64>,
    fetching: bool,
    failed: bool,
    /// Somebody has said that it is to be looked into.
    opened: bool,
    pages: HashMap<u32, Option<Arc<Image>>>,
    waited: Vec<u32>,
    /// The lines of a text, and how many columns they were broken for.
    rows: Vec<Row>,
    columns: usize,
    top: f64,
    glide: Option<f64>,
    asks: Vec<Ask>,
    stops: Vec<u64>,
    /// What stands under the name, broken into lines.
    said: Vec<String>,
    at: Rect,
    /// The part below the head.
    inner: Rect,
    scale: f32,
    /// The width of one letter of a text.
    letter: f32,
    now: f64,
}
impl View {
    pub fn facts(&self) -> Option<&Facts> {
        self.facts.as_ref()
    }
    pub fn body(&self) -> Option<&Body> {
        self.body.as_ref()
    }
    /// Whether it waits for what is in the file.
    pub fn waits(&self) -> bool {
        self.asked && self.body.is_none()
    }
    /// Nothing that is in sight is still on its way.
    pub fn is_whole(&self) -> bool {
        !self.waits() && self.waited.is_empty()
    }
    /// Show a file, or nothing. The same file as before stays as it is.
    pub fn show(&mut self, facts: Option<Facts>, now: f64) {
        self.now = now;
        if self.given == facts {
            return;
        }
        if let (Some(old), Some(new)) = (&self.given, &facts) {
            if (&old.path, old.is, old.closed) == (&new.path, new.is, new.closed) {
                // Windows has only now said what its type is called.
                if let (Some(shown), true) = (&mut self.facts, new.is.is_some()) {
                    (shown.name, shown.kind) = (new.name.clone(), new.kind.clone())
                }
                self.given = facts;
                return;
            }
        }
        if self.asked {
            self.stops.push(self.ticket);
            self.asked = false
        }
        let path = |f: &Option<Facts>| f.as_ref().map(|f| f.path.clone());
        if facts.is_some() && path(&self.given) == path(&facts) && !self.fetching {
            // It was written just now. What it held stays until it is read.
            self.given = facts.clone();
            self.facts = facts;
            return;
        }
        *self = Self {
            given: facts.clone(),
            clock: self.clock,
            aside: self.aside,
            asks: std::mem::take(&mut self.asks),
            stops: std::mem::take(&mut self.stops),
            at: self.at,
            scale: self.scale,
            now,
            since: now,
            facts,
            ..Default::default()
        }
    }
    /// What is to be found out now, and the tickets nobody waits for.
    pub fn wants(&mut self) -> (Vec<Ask>, Vec<u64>) {
        (
            std::mem::take(&mut self.asks),
            std::mem::take(&mut self.stops),
        )
    }
    fn is_away(&self) -> bool {
        let is = self.facts.as_ref().and_then(|f| f.is);
        is.is_some_and(|i| i.away && !i.folder)
    }
    fn is_closed(&self) -> bool {
        !self.opened && self.facts.as_ref().is_some_and(|f| f.closed)
    }
    /// The button in the middle, while nothing is read before it is pressed.
    fn step_in(&self) -> Option<&'static str> {
        match (self.is_closed(), self.is_away()) {
            (true, _) => Some(words::LOOK_IN),
            (_, true) => Some(words::FETCH),
            _ => None,
        }
    }
    fn ask(&mut self, what: What) {
        let Some(facts) = &self.facts else { return };
        let ask = Ask {
            ticket: self.ticket,
            path: facts.path.clone(),
            room: self.room,
            icon: (draw::ICON * self.scale) as u32,
            words: facts.kind.is_empty(),
            what,
        };
        self.asks.push(ask)
    }
    /// Whether an answer with this ticket is for this view.
    pub fn awaits(&self, ticket: u64) -> bool {
        self.asked && self.ticket == ticket
    }
    /// An answer. False when nobody waits for it.
    pub fn told(&mut self, ticket: u64, told: Told, now: f64) -> bool {
        if !self.awaits(ticket) {
            return false;
        }
        self.now = now;
        match told {
            Told::Facts(mut new) => {
                if let Some(old) = self.facts.take() {
                    // What stands there already stays as it is called.
                    new.name = old.name;
                    new.closed = old.closed;
                    if !old.kind.is_empty() {
                        new.kind = old.kind
                    }
                }
                self.facts = Some(new);
                // It waits for the button then, and for nobody's answer.
                self.asked = !self.is_away()
            }
            Told::Body(body) => {
                // The count of a folder grows where it stands.
                let grows = matches!(
                    (&self.body, &body),
                    (Some(Body::Folder(_)), Body::Folder(_))
                );
                let larger = matches!((&self.body, &body), (Some(Body::Picture { .. }), _));
                if !grows && !larger {
                    self.came = now;
                    // What takes a frame or two is there at once.
                    self.at_once = self.still || now - self.since < 0.05
                }
                if let Body::Picture { image, .. } = &body {
                    self.ground = Ground::of(image)
                }
                let was = self.inside.take();
                if let Body::Archive(all) = &body {
                    let mut new = Inside::new(all);
                    if let Some(was) = was {
                        self.top = new.follow(&was, self.top)
                    }
                    self.inside = Some(new)
                }
                self.fetching = false;
                self.body = Some(body);
                self.columns = 0
            }
            Told::Page(n, image) => {
                self.waited.retain(|w| *w != n);
                self.pages.insert(n, image);
            }
            Told::NotFetched => {
                self.fetching = false;
                self.failed = true
            }
        }
        true
    }

    /// Put everything in its place. `at` is where the view has room.
    pub fn lay(&mut self, at: Rect, scale: f32, r: &Renderer, now: f64) {
        self.now = now;
        self.at = at;
        self.scale = scale;
        self.letter = r.line_width("0", LETTERS, 2);
        let (x, w) = (at.x + INSET, (at.w - 2. * INSET).max(1.));
        // As many as all of it needs, so that nothing moves when more of it
        // is known.
        let most = match w {
            440.0.. => 1,
            230.0.. => 2,
            _ => 3,
        };
        let wide = |t: &str| r.line_width(t, SMALL, 0);
        self.said = lines(self.told_of(), w, most, wide);
        let head = INSET - 4. + 20. + most as f32 * LINE + 10.;
        self.inner = Rect::new(x, at.y + head, w, (at.h - head - INSET).max(1.));
        self.begin();
        self.ask_for_room();
        self.fit_text();
        self.top = self.top.min(self.most());
        self.ask_for_pages()
    }
    /// The first question, and another one once a picture has other room.
    fn ask_for_room(&mut self) {
        if self.facts.is_none() {
            return;
        }
        let px = |v: f32| (v * self.scale).max(1.) as u32;
        let room = (px(self.inner.w), px(self.inner.h));
        if !self.asked {
            self.room = room;
            if self.step_in().is_none() {
                self.ticket = crate::ticket();
                self.asked = true;
                self.ask(What::All)
            }
            return;
        }
        if room == self.room {
            self.other = None;
            return;
        }
        let since = *self.other.get_or_insert(self.now);
        if self.now - since < STILL || self.body.is_none() {
            return;
        }
        let old = std::mem::replace(&mut self.room, room);
        self.other = None;
        match &self.body {
            // One that is all there cannot get better.
            Some(Body::Picture { image, of, .. }) if *of != Some((image.width, image.height)) => {
                self.ask(What::All)
            }
            Some(Body::Pages(_)) if old.0 != room.0 => {
                self.waited.clear();
                self.pages.clear()
            }
            _ => {}
        }
    }
    fn fit_text(&mut self) {
        let Some(Body::Text(text)) = &self.body else {
            return;
        };
        let room = self.inner.w - self.beside(text);
        let columns = (room / self.letter.max(1.)).max(1.) as usize;
        if columns != self.columns {
            // The line that was on top stays there.
            let first = (self.top / ROW as f64) as usize;
            let was = self.rows.get(first).map(|r| r.from);
            self.rows = rows(&text.text, columns);
            self.columns = columns;
            if let Some(was) = was.filter(|w| *w > 0) {
                let at = self.rows.partition_point(|r| r.from <= was);
                self.top = at.saturating_sub(1) as f64 * ROW as f64
            }
        }
    }
    /// The room for the numbers of the lines.
    fn beside(&self, text: &Script) -> f32 {
        if !text.code {
            return 0.;
        }
        let figures = text.lines.max(10).ilog10() + 1;
        figures as f32 * self.letter + 16.
    }
    /// The pages in sight and the next one, that are not there.
    fn ask_for_pages(&mut self) {
        let Some(Body::Pages(_)) = &self.body else {
            return;
        };
        let seen: Vec<u32> = self.pages_seen().iter().map(|p| p.0).collect();
        let next = seen.last().map(|n| n + 1);
        for n in seen.iter().copied().chain(next) {
            let there = self.pages.contains_key(&n) || self.waited.contains(&n);
            if !there && self.page_at(n).is_some() {
                self.waited.push(n);
                self.ask(What::Page(n))
            }
        }
        if let (Some(from), Some(to)) = (seen.first(), seen.last()) {
            // A few on either side are kept for the way back.
            let near = from.saturating_sub(3)..=to + 4;
            self.pages.retain(|n, _| near.contains(n))
        }
    }
    /// Where a page is, from the top of the first one.
    fn page_at(&self, n: u32) -> Option<(f64, Rect)> {
        let Some(Body::Pages(all)) = &self.body else {
            return None;
        };
        let w = self.inner.w;
        let high = |(pw, ph): (f32, f32)| (w * ph / pw.max(1.)).round();
        let page = *all.get(n as usize)?;
        let above: f64 = all[..n as usize]
            .iter()
            .map(|p| f64::from(high(*p) + BETWEEN))
            .sum();
        Some((above, Rect::new(self.inner.x, 0., w, high(page))))
    }
    fn pages_seen(&self) -> Vec<(u32, Rect)> {
        let Some(Body::Pages(all)) = &self.body else {
            return vec![];
        };
        let mut seen = vec![];
        let mut y = -self.top;
        for (n, (pw, ph)) in all.iter().enumerate() {
            let high = (self.inner.w * ph / pw.max(1.)).round();
            if y >= f64::from(self.inner.h) {
                break;
            }
            if y + f64::from(high) > 0. {
                let at = Rect::new(self.inner.x, self.inner.y + y as f32, self.inner.w, high);
                seen.push((n as u32, at))
            }
            y += f64::from(high + BETWEEN)
        }
        seen
    }
    /// How high all of it is.
    fn high(&self) -> f64 {
        match &self.body {
            Some(Body::Text(_)) => self.rows.len() as f64 * ROW as f64 + 4.,
            Some(Body::Pages(all)) => {
                let last = self.page_at(all.len().saturating_sub(1) as u32);
                last.map_or(0., |(y, at)| y + at.h as f64)
            }
            Some(Body::Archive(_)) => self.members_high(),
            _ => 0.,
        }
    }
    fn most(&self) -> f64 {
        (self.high() - self.rolls().h as f64).max(0.)
    }
    /// There is more of it than is in sight.
    pub fn scrolls(&self) -> bool {
        self.most() > 0.
    }
    /// Turn it by so many units. `whole` lets it glide there.
    pub fn turn(&mut self, by: f64, whole: bool) {
        let to = (self.glide.unwrap_or(self.top) + by).clamp(0., self.most());
        if whole {
            self.glide = Some(to)
        } else {
            self.glide = None;
            self.top = to
        }
    }
    /// By as much as is in sight, less a line to hold on to.
    pub fn page(&mut self, down: bool, whole: bool) {
        let keeps = match self.inside {
            Some(_) => archive::MEMBER,
            None => ROW * 2.,
        };
        let by = f64::from((self.rolls().h - keeps).max(ROW));
        self.turn(if down { by } else { -by }, whole)
    }
    /// To its beginning, or its end.
    pub fn end(&mut self, last: bool) {
        self.glide = None;
        self.top = if last { self.most() } else { 0. }
    }
    /// The bar at its side: a thumb and the way it has.
    pub fn thumb(&self) -> Option<Rect> {
        let room = self.rolls();
        let track = Rect::new(self.at.x, room.y, self.at.w - 2., room.h);
        crate::layout::thumb(track, self.top, self.most())
    }
    /// Put the thumb where somebody has pulled it.
    pub fn thumb_to(&mut self, y: f32) {
        let Some(thumb) = self.thumb() else { return };
        let room = self.rolls();
        let way = (room.h - 8. - thumb.h).max(1.);
        let part = ((y - room.y - 4.) / way).clamp(0., 1.);
        self.glide = None;
        self.top = (f64::from(part) * self.most()).round()
    }
    /// The next picture. True while something is on its way.
    pub fn step(&mut self, dt: f64, now: f64) -> bool {
        self.now = now;
        if let Some(to) = self.glide {
            let px = 1. / f64::from(self.scale.max(0.1));
            if glided(&mut self.top, to, dt, px) {
                self.glide = None
            }
        }
        self.begin();
        let comes = self.comes().0 < 1.;
        self.glide.is_some() || comes || !self.at_once && now - self.came < FADE
    }
    /// When it looks different although nothing happens.
    pub fn wake_at(&self) -> Option<f64> {
        let slow = (self.waits() || self.fetching).then_some(self.since + PATIENCE);
        let slow = slow.filter(|t| *t > self.now);
        slow.into_iter()
            .chain(self.other.map(|t| t + STILL))
            .min_by(f64::total_cmp)
    }
    /// What can be pressed, and what a screen reader calls it. The names in a
    /// ZIP are none of these words, and [`Self::name_of`] has them.
    pub fn presses(&self) -> Vec<(Press, Rect, &'static str)> {
        let mut all = vec![];
        if let Some(name) = self.step_in().filter(|_| !self.fetching) {
            all.push((Press::Fetch, self.button(), name))
        }
        let members = self.member_presses().into_iter();
        all.extend(members.map(|(press, at)| (press, at, "")));
        if let Some(thumb) = self.thumb() {
            let (x, w) = (thumb.x - 4., thumb.w + 8.);
            let (top, foot) = (self.rolls().y, self.rolls().foot());
            all.push((Press::Track(false), Rect::new(x, top, w, thumb.y - top), ""));
            let below = Rect::new(x, thumb.foot(), w, foot - thumb.foot());
            all.push((Press::Track(true), below, ""));
            all.push((Press::Thumb, Rect::new(x, thumb.y, w, thumb.h), ""))
        }
        all
    }
    /// What a screen reader calls one of them.
    pub fn called(&self, press: Press) -> &'static str {
        let mut all = self.presses().into_iter();
        all.find(|p| p.0 == press).map_or("", |p| p.2)
    }
    pub fn press(&mut self, what: Press) {
        match what {
            // It is asked for as it is laid.
            Press::Fetch if self.is_closed() => (self.opened, self.since) = (true, self.now),
            Press::Fetch if !self.asked || self.failed => {
                self.ticket = crate::ticket();
                (self.asked, self.fetching, self.failed) = (true, true, false);
                self.since = self.now;
                self.ask(What::Fetch)
            }
            Press::Track(down) => self.page(down, !self.still),
            Press::Out => self.go_out(),
            Press::Member(n) => self.go_in(n),
            _ => {}
        }
    }
    /// The button in the middle.
    fn button(&self) -> Rect {
        let (w, h) = (188f32.min(self.inner.w), 32.);
        let y = self.inner.y + self.inner.h * 0.42 + 70.;
        let y = y.min(self.inner.foot() - h - 24.);
        Rect::new(self.inner.x + (self.inner.w - w) / 2., y, w, h)
    }

    /// What stands under the name, piece by piece.
    fn told_of(&self) -> Vec<String> {
        let Some(facts) = &self.facts else {
            return vec![];
        };
        let mut all = vec![facts.kind.clone()];
        all.extend(self.found());
        if let Some(is) = facts.is {
            if !is.folder {
                let mut size = String::new();
                words::size(is.size, &mut size);
                all.push(size)
            }
            if is.time > 0 {
                all.push(self.moment(is.time))
            }
        }
        all.retain(|t| !t.is_empty());
        all
    }
    /// The pieces that nobody knows who has not looked into the file.
    fn found(&self) -> Vec<String> {
        let mut all = vec![];
        match &self.body {
            Some(Body::Picture { of, long, .. }) => {
                all.extend(of.map(words::across));
                all.extend(long.map(words::length))
            }
            Some(Body::Icon(_, long)) => all.extend(long.map(words::length)),
            Some(Body::Pages(pages)) => all.push(words::pages(pages.len())),
            Some(Body::Text(text)) => {
                all.push(words::text_lines(text.lines, text.cut));
                all.push(text.coding.name())
            }
            Some(Body::Archive(_)) => all.extend(self.inside.iter().flat_map(Inside::told)),
            _ => {}
        }
        all
    }
    fn moment(&self, time: i64) -> String {
        let (c, mut out) = (&self.clock, String::new());
        words::moment(
            Moment::of(time),
            c.today,
            c.day_first,
            c.whole_day,
            &mut out,
        );
        out
    }
    /// All that is said of it in one line, for a screen reader.
    pub fn spoken(&self) -> String {
        let Some(facts) = &self.facts else {
            return String::new();
        };
        let mut all = vec![facts.name.clone()];
        all.extend(self.told_of());
        all.extend(self.kept());
        all.join(", ")
    }
    /// The same without what the list says of the file already, for somebody
    /// who goes through the list and has just heard that.
    pub fn adds(&self) -> String {
        let mut all = match &self.inside {
            // Whoever goes through a ZIP has heard what all of it is.
            Some(inside) if inside.is_below() => vec![],
            _ => self.found(),
        };
        all.extend(self.kept());
        all.retain(|t| !t.is_empty());
        all.join(", ")
    }
    /// What is in a folder, where one is in a ZIP, or why nobody has looked.
    fn kept(&self) -> Vec<String> {
        let mut all = vec![];
        if let Some(Body::Folder(summary)) = &self.body {
            all.extend(words::folder(summary))
        }
        all.extend(self.inside.iter().flat_map(Inside::here));
        if self.is_closed() {
            all.push(words::ON_NETWORK.into())
        } else if self.is_away() {
            all.push(words::ONLINE_ONLY.into())
        }
        all
    }
    /// The words of a text that are in sight, for a screen reader.
    pub fn reads(&self) -> Option<String> {
        let Some(Body::Text(text)) = &self.body else {
            return None;
        };
        let seen = self.rows_seen();
        let (from, to) = (self.rows.get(seen.start)?, self.rows.get(seen.end - 1)?);
        Some(text.text[from.from as usize..to.to as usize].into())
    }
    fn rows_seen(&self) -> std::ops::Range<usize> {
        let from = (self.top / ROW as f64) as usize;
        let to = ((self.top + self.inner.h as f64) / ROW as f64).ceil() as usize;
        from.min(self.rows.len())..to.min(self.rows.len())
    }
}
/// What stands between two pieces of a line.
pub(crate) const DOT: &str = "  ·  ";
/// Put pieces into lines, so many at most. One is never broken.
fn lines(pieces: Vec<String>, room: f32, most: usize, wide: impl Fn(&str) -> f32) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for piece in pieces {
        if let Some(last) = all.last_mut() {
            let longer = format!("{last}{DOT}{piece}");
            if wide(&longer) <= room || all.len() == most {
                all.pop();
                all.push(longer);
                continue;
            }
        }
        all.push(piece)
    }
    all
}

#[cfg(test)]
mod tests;
