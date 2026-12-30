//! The Side Notch: a strip of the display's edge with a sign on it for each
//! thing at work. It opens into a panel with that work, saved answers, notes
//! and tools.
//!
//! The strip and the panel are one body. It is drawn out of the edge and goes
//! back into it, and the signs travel between their places in the two.
use super::*;
use platform_win::agents::Status;
#[cfg(test)]
pub mod actor;
#[cfg(test)]
mod bench;
mod composer;
mod figure;
mod letters;
mod lights;
mod live;
pub mod sample;
#[cfg(test)]
mod sheets;
#[cfg(test)]
pub use sheets::pixels;
#[cfg(test)]
mod tests;
mod views;
use composer::Field;
use letters::Letters;
use lights::{MarkKey, Pose, TURN};
use live::{Kid, Parts};
pub(crate) use views::VIEWS;
use views::{Destination, Lack, Link};

/// The box the Side Notch is drawn in, hard against its screen edge. `H` is
/// what its place on the edge and its size are worked out from. The box is
/// taller than that, up to `TALLEST`, where the display has the room.
pub const W: f32 = 268.;
pub const H: f32 = 440.;
const TALLEST: f32 = 520.;
const PANEL: f32 = 236.;
/// Every view stands on one grid: the margin of its words, the inset of what
/// is laid under them, the middle of a row's sign and the line its words
/// start on.
const INSET: f32 = 16.;
const PLATE: f32 = 8.;
const SIGN: f32 = 30.;
const TEXT: f32 = 54.;
/// The closed tab with nothing at work, and with signs in it.
const TAB: f32 = 14.;
const RAIL: f32 = 28.;
/// A sign in the tab: two pixels for each of its lights at 100%. And how far
/// one stands below the last.
const MARK: f32 = 18.;
const PITCH: f32 = 24.;
/// A sign at the head of its row.
const LISTED: f32 = 27.;
/// What the tab adds for the number of those it has no sign for.
const COUNT: f32 = 14.;
const HEAD: f32 = 52.;
const ROW: f32 = 44.;
const FOOT: f32 = 40.;
/// The most rows the panel lists at once, and the most signs in the tab.
const ROWS: usize = 6;
const LIGHTS: usize = 7;
/// The steps a countdown's ring is drawn in.
const ARC: f32 = 72.;
/// The clock of the signs starts over after whole turns of all of them, as
/// the Notch's does.
const LOOP: f32 = 1044.;
/// How long one that has finished stays bright, in seconds.
const FRESH: u64 = 300;
/// How long a row takes to come and to go, in seconds.
const COME: f32 = 0.24;
const GO: f32 = 0.16;
/// How long the caret shows, and how long it does not.
const BLINK: f32 = 0.53;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Working,
    /// Its children are working. Nothing needs the user's attention.
    Idle,
    Waiting,
    Failed,
    Done,
    Timer,
    /// The person stopped it or said no.
    Left,
}
impl Tone {
    fn status(self) -> Option<Status> {
        Some(match self {
            Self::Working => Status::Working,
            Self::Waiting => Status::Waiting,
            Self::Failed => Status::Error,
            Self::Done => Status::Completed,
            Self::Idle | Self::Timer | Self::Left => return None,
        })
    }
    fn word(self) -> &'static str {
        match self {
            Self::Working => "Working",
            Self::Idle => "Waiting",
            Self::Waiting => "Needs you",
            Self::Failed => "Failed",
            Self::Done => "Done",
            Self::Timer | Self::Left => "",
        }
    }
    /// The ink a state is named in, as the Notch's Agents tab names it.
    fn ink(self, pale: bool, dim: u32) -> u32 {
        let (dark, light) = match self {
            Self::Working | Self::Idle | Self::Left => return dim,
            Self::Waiting => (0xffc56b, 0x7a460a),
            Self::Failed => (0xff839b, 0x9c1b3a),
            Self::Done => (0x64e2bb, 0x065a42),
            Self::Timer => (0xffb448, 0x8a3c06),
        };
        if pale {
            light
        } else {
            dark
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A session, by its place among the monitor's rows.
    Agent(usize),
    /// A countdown: its id, when it ends and how long it runs, in
    /// milliseconds.
    Timer(u64, u64, u64),
    /// The web research running in the background.
    Research,
    /// What Ask is doing, did or has to know, where no display has a Notch.
    Ask,
}
impl Default for Target {
    fn default() -> Self {
        Self::Agent(0)
    }
}
/// The buttons of Ask's row, and how much of the time for them is left, of
/// a hundred.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub words: Vec<String>,
    /// The one that agrees.
    pub lead: Option<usize>,
    pub left: Option<u8>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// The same thing keeps the same number for as long as it is listed.
    pub key: u64,
    pub tone: Tone,
    pub title: String,
    /// The app and the project of an agent, and the project alone.
    pub detail: String,
    pub place: String,
    /// The app an agent runs in, for its logo.
    pub brand: Option<Brand>,
    pub target: Target,
    /// The step an agent is on now.
    pub doing: String,
    /// What one that waits has asked for.
    pub wants: String,
    /// Its sub-agents at work.
    pub kids: Vec<Kid>,
    /// When it began, or began to wait, in seconds.
    pub since: u64,
    /// It can be answered from here.
    pub asks: bool,
    /// What Ask's row has to press.
    pub choices: Choices,
    /// It has just finished.
    pub fresh: bool,
}
impl Item {
    /// The closed rail has one sign per session. In the open panel each
    /// child has a light of its own, leaving the parent still.
    fn rail_tone(&self) -> Tone {
        if self.tone == Tone::Idle {
            Tone::Working
        } else {
            self.tone
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab,
    View(SideView),
    Previous,
    Next,
    Row(usize),
    /// Answer the row that waits: no or yes.
    Decide(usize, bool),
    Review(island::Review),
    /// One of the buttons of Ask's row.
    Choose(usize, u8),
    /// Keep the panel open after the pointer leaves.
    Pin,
    /// The one action a view offers while it has nothing to list, and the
    /// voice in the empty field of Ask.
    Act,
    /// The page of Settings that has more of this view.
    Foot,
    /// The field, and what sends it.
    Write,
    Send,
    /// Start a countdown of so many minutes, and end the one that runs.
    Start(u8),
    Halt,
    Panel,
}
/// Where one row, note, answer or tool stands in its page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Slot {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// Lines of its first words, of what is under them, and of sub-agents.
    lines: u8,
    more: u8,
    kids: u8,
}
/// A view's rows, how tall they are together, how much of that shows, and
/// how far they have been scrolled.
#[derive(Default)]
struct Page {
    slots: Vec<Slot>,
    all: f32,
    seen: f32,
    scroll: Spring,
    to: f32,
}
impl Page {
    /// Show as many whole rows as `budget` and `most` allow, and one at least.
    fn fit(&mut self, budget: f32, most: f32) {
        let room = budget.min(most) + 0.5;
        let ends = self.slots.iter().map(|s| s.y + s.h);
        let whole = ends.filter(|end| *end <= room).fold(0., f32::max);
        let first = self.slots.first().map_or(0., |s| s.h.min(most));
        self.seen = whole.max(first).min(self.all);
        self.to = self.to.min(self.rest()).max(0.)
    }
    /// How far it can be scrolled.
    fn rest(&self) -> f32 {
        (self.all - self.seen).max(0.)
    }
    fn over(&self) -> bool {
        self.rest() > 0.5
    }
    /// The rows it starts and ends with once it is still.
    fn range(&self) -> (usize, usize) {
        let first = self.slots.iter().position(|s| s.y >= self.to - 0.5);
        let end = self.to + self.seen + 0.5;
        let last = self.slots.iter().rposition(|s| s.y + s.h <= end);
        let first = first.unwrap_or(0);
        (first, last.unwrap_or(first).max(first))
    }
    /// On by a row, so what shows starts with a whole one.
    fn nudge(&mut self, down: bool) -> bool {
        let at = self.to;
        let mut tops = self.slots.iter().map(|s| s.y);
        let next = if down {
            tops.find(|y| *y > at + 0.5)
        } else {
            tops.rfind(|y| *y < at - 0.5)
        };
        self.go(next.unwrap_or(if down { at } else { 0. }))
    }
    /// On by as much as shows.
    fn turn(&mut self, down: bool) -> bool {
        let at = self.to;
        let mut slots = self.slots.iter();
        let next = if down {
            slots.find(|s| s.y + s.h > at + self.seen + 0.5)
        } else {
            slots.find(|s| s.y >= at - self.seen - 0.5)
        };
        self.go(next.map_or(at, |s| s.y))
    }
    fn go(&mut self, to: f32) -> bool {
        let to = to.clamp(0., self.rest());
        std::mem::replace(&mut self.to, to) != to
    }
}
/// What the panel remembers of a row from one list to the next: where it is,
/// where its sign stands in the tab, and what it is turning from.
#[derive(Clone, Copy, Default)]
struct Seat {
    row: Spring,
    mark: Spring,
    /// Nought as it arrives, one once it is there.
    age: f32,
    /// The state its sign turns from, and how far it has come.
    from: Option<Tone>,
    turn: f32,
    /// The clock when it last began something new.
    said: f32,
    /// It has been given its first place.
    placed: bool,
}
/// A row that has ended and is on its way out.
struct Leaving {
    item: Item,
    seat: Seat,
    t: f32,
}
/// The view that is giving way to the next.
struct Past {
    view: SideView,
    page: Page,
    links: Vec<Link>,
    /// What it had between its rows and its foot.
    below: f32,
}
/// What an open panel looks like behind its signs and its running words.
#[derive(Clone, Copy, PartialEq)]
struct OpenKey {
    rev: u32,
    over: Option<Hit>,
    pinned: bool,
    scroll: u32,
    minute: u64,
}
/// Everything that stands still in a settled Side Notch.
#[derive(Clone, Copy, PartialEq)]
struct BaseKey {
    bounds: RECT,
    scale: u32,
    skin: Palette,
    backdrop: glass::Backdrop,
    glass: bool,
    right: bool,
    count: usize,
    lead: Option<Tone>,
    /// The body itself, as `shape` gives it.
    plate: [u32; 5],
    shoulder: NotchShoulder,
    corners: CornerStyle,
    open: Option<OpenKey>,
}
/// All of a settled Side Notch whose signs move.
#[derive(Clone, Copy, PartialEq)]
pub struct OverlayKey {
    base: BaseKey,
    style: SignalStyle,
    quiet: bool,
    tint: u32,
    marks: [Option<MarkKey>; LIGHTS],
}
pub struct Side {
    pub items: Vec<Item>,
    pub approval: Option<island::Approval>,
    seats: Vec<Seat>,
    leaving: Vec<Leaving>,
    /// Counts changes of the list, so a picture of it can be told from the
    /// next.
    rev: u32,
    pub view: SideView,
    home: SideView,
    links: Vec<Link>,
    page: Page,
    /// The view on its way out, and how far the next one has come.
    old: Option<Past>,
    swap: f32,
    change: ViewChange,
    /// The panel's width now, the one asked for, and the widest its window
    /// has to hold on the way.
    panel: f32,
    asked: f32,
    room: f32,
    pull: Spring,
    limit: usize,
    notes_revision: u64,
    letters: Letters,
    /// How tall its window is, and where in that the middle of the tab is.
    high: f32,
    mid: f32,
    /// The panel's top, held while its height changes.
    top: Option<f32>,
    depth: Spring,
    pub right: bool,
    /// Show the tab with nothing at work, too.
    pub always: bool,
    /// Balanced motion: nothing swings, and a sign moves on fifteen times a
    /// second.
    pub calm: bool,
    /// How the status lights are set, as the Notch has them.
    pub signal: SignalStyle,
    /// One colour for every light, where Settings asks for it, and how far
    /// they shine.
    lamp: Option<u32>,
    shine: f32,
    /// Icon animations are on, and how icons move.
    pub micro: bool,
    manner: Manner,
    /// The quiet attention style: a sign that waits holds still.
    pub quiet: bool,
    /// How strong the Dither style's halftone is here. Zero in any other
    /// interface style.
    pub dither: f32,
    /// Large figures are set in points.
    points: bool,
    shoulder: NotchShoulder,
    /// The accent, for what the Dither style lights.
    pub tint: u32,
    /// A full-screen app covers the display, or the setting is off.
    pub away: bool,
    pub open: bool,
    pub pinned: bool,
    pub over: Option<Hit>,
    pub pressed: Option<Hit>,
    /// What was pressed last, while it still springs back.
    gave: Option<Hit>,
    held: Spring,
    /// The pointer's screen row when the tab was pressed, the place then,
    /// and whether it has since been dragged.
    pub drag: Option<(i32, f32, bool)>,
    /// Where along the edge the tab sits, 0 to 1.
    pub place: f32,
    /// The time rows count their timers down to, in milliseconds.
    pub now_ms: u64,
    pub reveal: Spring,
    /// How far the research in the background has come, once it says.
    pub step: Option<voice::research::Step>,
    /// The width leads and the height follows, so the panel is pulled out
    /// of its tab. `lead` is the seconds since it was opened or closed.
    grow: Spring,
    rise: Spring,
    lead: f32,
    was_open: bool,
    /// The lozenge under the chosen view, by its place among the four.
    seat: Spring,
    /// The tab is in hand and being moved.
    grab: Spring,
    lift: Spring,
    /// The light under the pointer, and the box it glides over.
    glow: Spring,
    lit: [Spring; 4],
    /// That light is over a row with a plate of its own, which lights
    /// instead.
    bare: bool,
    /// The tab widens from a grip to a rail when it has signs to hold, and
    /// grows as tall as they stack.
    wide: Spring,
    tall: Spring,
    /// One that has just finished, and how far its ripple has run.
    ripple: Option<(u64, f32)>,
    /// A glyph that plays once under the pointer or a press, and since when.
    play: Option<(Hit, f32)>,
    /// What is typed under Ask and under Notes.
    fields: [Field; 2],
    typing: bool,
    /// The countdown the Tools strip shows: its id, its end and its length.
    pub clock: Option<(u64, u64, u64)>,
    /// What keeps a view from having anything to show.
    lack: Option<Lack>,
    /// When the next bright one steps back, in seconds.
    stale: Option<u64>,
    /// The clock the signs move on, and whether motion is reduced.
    time: f32,
    still: bool,
}
impl Default for Side {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            approval: None,
            seats: Vec::new(),
            leaving: Vec::new(),
            rev: 0,
            view: SideView::Live,
            home: SideView::Live,
            links: Vec::new(),
            page: Page::default(),
            old: None,
            swap: 1.,
            change: ViewChange::Theme,
            panel: PANEL,
            asked: PANEL,
            room: PANEL,
            pull: Spring::new(PANEL),
            limit: ROWS,
            notes_revision: 0,
            letters: Letters::default(),
            high: TALLEST,
            mid: TALLEST / 2.,
            top: None,
            depth: Spring::new(0.),
            right: false,
            always: true,
            calm: false,
            signal: SignalStyle::default(),
            lamp: None,
            shine: 1.,
            micro: true,
            manner: Manner::default(),
            quiet: false,
            dither: 0.,
            points: false,
            shoulder: NotchShoulder::Natural,
            tint: VIOLET,
            away: true,
            open: false,
            pinned: false,
            over: None,
            pressed: None,
            gave: None,
            held: Spring::new(0.),
            drag: None,
            place: 0.5,
            now_ms: 0,
            reveal: Spring::new(0.),
            step: None,
            grow: Spring::new(0.),
            rise: Spring::new(0.),
            lead: 1.,
            was_open: false,
            seat: Spring::new(0.),
            grab: Spring::new(0.),
            lift: Spring::new(0.),
            glow: Spring::new(0.),
            lit: [Spring::new(0.); 4],
            bare: false,
            wide: Spring::new(0.),
            tall: Spring::new(48.),
            ripple: None,
            play: None,
            fields: Default::default(),
            typing: false,
            clock: None,
            lack: None,
            stale: None,
            time: 0.,
            still: false,
        }
    }
}
fn blend(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Slow at both ends.
fn ease(q: f32) -> f32 {
    let q = q.clamp(0., 1.);
    q * q * (3. - 2. * q)
}
/// What is left of a countdown, formatted into a stack buffer.
fn remaining_str(ms: u64, buf: &mut [u8; 16]) -> &str {
    use std::io::Write;
    let s = ms.div_ceil(1000);
    let mut out = &mut buf[..];
    if s >= 3600 {
        let _ = write!(out, "{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    } else {
        let _ = write!(out, "{}:{:02}", s / 60, s % 60);
    }
    let n = 16 - out.len();
    std::str::from_utf8(&buf[..n]).unwrap_or("")
}
/// What is left of a countdown, as a clock reads it.
pub fn remaining(ms: u64) -> String {
    let mut buf = [0u8; 16];
    remaining_str(ms, &mut buf).to_owned()
}

/// What is at work, and what of it moves.
impl Side {
    pub(super) fn review_size(&self) -> (f32, usize) {
        let rows = ((self.high - HEAD - 126.) / Paragraph::STEP).clamp(4., 10.);
        (self.panel - 2. * PLATE, rows as usize)
    }
    pub(super) fn set_approval(&mut self, review: Option<island::Approval>) {
        if self.approval.is_some() || review.is_some() {
            self.rev = self.rev.wrapping_add(1);
            self.pressed = None;
            self.over = None;
            self.approval = review;
        }
    }
    pub(super) fn take_approval(&mut self) -> Option<island::Approval> {
        self.rev = self.rev.wrapping_add(1);
        self.approval.take()
    }
    pub(super) fn unlock_review(&mut self, now: std::time::Instant) -> bool {
        let changed = self.approval.as_mut().is_some_and(|a| a.tick(now));
        if changed {
            self.rev = self.rev.wrapping_add(1);
        }
        changed
    }
    pub(super) fn review_painted(&mut self, now: std::time::Instant) {
        if self.open
            && self.view == SideView::Live
            && self.settled()
            && self.reveal.x >= 0.98
            && self.depth.x + 0.5 >= self.panel_height()
        {
            if let Some(card) = &mut self.approval {
                card.painted(now);
            }
        }
    }
    /// Whether the Side Notch belongs on screen now.
    pub fn wanted(&self) -> bool {
        !self.away && (self.always || !self.items.is_empty() || self.pinned)
    }
    /// Nothing of it is left to draw.
    pub fn gone(&self) -> bool {
        !self.wanted() && self.reveal.x <= 0.
    }
    /// Whether a sign of this kind moves: an agent at work always, one that
    /// waits unless the quiet style holds it, and nothing with icon
    /// animations off, motion reduced or still lights.
    fn moves(&self, tone: Tone) -> bool {
        self.micro
            && !self.still
            && (!self.signal.enabled || self.signal.animated)
            && match tone {
                Tone::Working => true,
                Tone::Waiting => !self.quiet,
                _ => false,
            }
    }
    /// It moves for as long as something at work can be seen.
    pub fn pulsing(&self) -> bool {
        self.reveal.x > 0.
            && self.visible_work().iter().any(|i| {
                if self.open {
                    self.moves(i.tone) || i.kids.iter().any(|kid| self.moves(kid.tone))
                } else {
                    self.moves(i.rail_tone())
                }
            })
    }
    /// A timer that can be seen counts down by the second.
    pub fn counting(&self) -> bool {
        let strip = self.open && self.view == SideView::Tools && self.clock.is_some();
        self.reveal.x > 0. && (strip || self.visible_work().iter().any(|i| i.tone == Tone::Timer))
    }
    fn visible_work(&self) -> &[Item] {
        let count = self.items.len();
        if !self.open {
            return &self.items[..count.min(LIGHTS)];
        }
        if self.approval.is_some() || self.view != SideView::Live || count == 0 {
            return &[];
        }
        if self.page.slots.len() != count {
            return &self.items[..count.min(self.limit)];
        }
        let (from, to) = self.page.range();
        &self.items[from..(to + 1).min(count)]
    }
    fn count(&self) -> usize {
        if self.view == SideView::Live {
            self.items.len()
        } else {
            self.links.len()
        }
    }
    /// How many more are at work than the tab has signs for.
    fn more(&self) -> usize {
        self.items.len().saturating_sub(LIGHTS)
    }
    /// The signs move by the clock: a long wait between paints is that much
    /// of their turn, and no step of a spring.
    pub fn breathe(&mut self, seconds: f32, reduce: bool) {
        self.still = reduce;
        if self.pulsing() {
            self.time = (self.time + seconds) % LOOP;
        }
        if let Some(field) = self.field_mut().filter(|_| !reduce) {
            field.blink = (field.blink + seconds) % (2. * BLINK)
        }
    }
    /// The clock a sign of this kind moves on, or none while it holds still.
    /// Balanced motion steps it fifteen times a second.
    fn mark_time(&self, tone: Tone) -> Option<f32> {
        self.moves(tone).then(|| {
            if self.calm {
                (self.time * 15.).floor() / 15.
            } else {
                self.time
            }
        })
    }
    /// How much of a countdown is left, in steps of its ring.
    fn arc(&self, due: u64, total: u64) -> u32 {
        let share = due.saturating_sub(self.now_ms) as f32 / total.max(1) as f32;
        (share.clamp(0., 1.) * ARC).ceil() as u32
    }
    /// Take the list as it is now. A row that was there before keeps its
    /// place and its sign, one with a new state turns into it, and one that
    /// has gone fades from where it was. Says whether the closed tab looks
    /// any different.
    fn set_items(&mut self, items: Vec<Item>) -> bool {
        let sign = |i: &Item| (i.key, i.tone, i.fresh);
        let differs = self.items.iter().map(sign).ne(items.iter().map(sign));
        self.reseat();
        fn put(list: &[Item]) -> Option<(&str, &[String])> {
            let item = list.iter().find(|i| i.target == Target::Ask)?;
            Some((&item.title, &item.choices.words))
        }
        let same_ask = put(&self.items) == put(&items);
        let was = std::mem::replace(&mut self.items, items);
        let keys: Vec<u64> = was.iter().map(|i| i.key).collect();
        let seats = std::mem::take(&mut self.seats);
        let mut pool: Vec<_> = was.into_iter().zip(seats).map(Some).collect();
        for item in &self.items {
            let same = |p: &&mut Option<(Item, Seat)>| {
                p.as_ref().is_some_and(|(was, _)| was.key == item.key)
            };
            let seat = match pool.iter_mut().find(same).and_then(Option::take) {
                Some((was, mut seat)) => {
                    if was.tone != item.tone {
                        // A passive parent must not keep painting the old
                        // coding sign while its children take over.
                        (seat.from, seat.turn) = if item.tone == Tone::Idle {
                            (None, 1.)
                        } else {
                            (Some(was.tone), 0.)
                        };
                        seat.said = self.time;
                        if item.tone == Tone::Done {
                            self.ripple = Some((item.key, 0.))
                        }
                    } else if was.doing != item.doing {
                        seat.said = self.time
                    }
                    seat
                }
                None => Seat {
                    turn: 1.,
                    said: self.time,
                    ..Default::default()
                },
            };
            self.seats.push(seat)
        }
        if self.reveal.x > 0. {
            let gone = pool.into_iter().flatten().take(LIGHTS);
            self.leaving
                .extend(gone.map(|(item, seat)| Leaving { item, seat, t: 0. }))
        }
        self.follow(&keys, same_ask);
        self.rev = self.rev.wrapping_add(1);
        self.lay();
        differs
    }
    /// The pointer stays on the same row, and a press on it holds, while the
    /// list moves under it. A press on one of Ask's buttons is only for what
    /// stood there when it began.
    fn follow(&mut self, keys: &[u64], same_ask: bool) {
        if self.view != SideView::Live {
            return;
        }
        let now = |hit: Hit| {
            let place = |i: usize| {
                let key = keys.get(i)?;
                self.items.iter().position(|item| item.key == *key)
            };
            match hit {
                Hit::Row(i) => place(i).map(Hit::Row),
                Hit::Decide(i, yes) => place(i)
                    .filter(|i| self.items[*i].asks)
                    .map(|i| Hit::Decide(i, yes)),
                Hit::Choose(i, k) => place(i).filter(|_| same_ask).map(|i| Hit::Choose(i, k)),
                other => Some(other),
            }
        };
        let (over, pressed) = (self.over.and_then(now), self.pressed.and_then(now));
        (self.over, self.pressed) = (over, pressed)
    }
    /// A list that was set directly has no seats yet.
    fn reseat(&mut self) {
        if self.seats.len() != self.items.len() {
            self.seats.clear();
            let seat = Seat {
                turn: 1.,
                age: 1.,
                ..Default::default()
            };
            self.seats.resize(self.items.len(), seat)
        }
    }
}

/// Where everything stands. Hit testing and drawing both read it here.
impl Side {
    fn width(&self) -> f32 {
        W + (self.room - PANEL)
    }
    /// How tall the signs stack in the tab, with the number of the rest.
    fn stack_height(&self) -> f32 {
        let count = self.items.len().clamp(1, LIGHTS) as f32;
        let more = if self.more() > 0 { COUNT } else { 0. };
        MARK + PITCH * (count - 1.) + more
    }
    fn tab_height(&self) -> f32 {
        // In hand it makes room for a caret at either end.
        (self.stack_height() + 24.).max(48.) + 18. * self.grab.x
    }
    /// How wide the tab stands out from its edge.
    fn tab_width(&self) -> f32 {
        blend(TAB, RAIL, self.wide.x) + 4. * self.lift.x
    }
    /// Where a sign stands in the tab, down from the middle of it.
    fn rail_at(&self, i: usize) -> f32 {
        (MARK - self.stack_height()) / 2. + PITCH * i as f32
    }
    /// The middle of the signs' column.
    fn rail_x(&self) -> f32 {
        let half = self.tab_width() / 2. - (1. - self.reveal.x) * (RAIL + 10.);
        if self.right {
            self.width() - half
        } else {
            half
        }
    }
    /// What stands between a view's page and the foot.
    fn below(&self) -> f32 {
        match self.view {
            SideView::Live => 0.,
            SideView::Tools => views::STRIP,
            _ if self.blank().is_some_and(|b| b.act.is_some()) => 0.,
            _ => self.field().map_or(0., |f| f.height() + composer::GAP),
        }
    }
    /// How tall the panel wants to be.
    fn panel_height(&self) -> f32 {
        if let Some(a) = &self.approval {
            return HEAD + a.height() + PLATE;
        }
        let page = self.blank().map_or(self.page.seen, |b| b.height());
        HEAD + page + self.below() + FOOT
    }
    /// The panel hangs about the middle of the tab, and keeps its head where
    /// it is while its height changes.
    fn panel_top(&self) -> f32 {
        let room = self.high - self.depth.x;
        let about = self.mid - self.depth.x / 2.;
        self.top.unwrap_or(about).min(room - 15.).max(15.)
    }
    /// The most that stands between the head and the foot.
    fn most(&self) -> f32 {
        self.high - 30. - HEAD - FOOT
    }
    /// The body as it stands now, measured from the docking edge: how far
    /// it has slid past that edge, its top, width, height and corner.
    fn plate(&self) -> (f32, f32, f32, f32, f32) {
        let g = self.grow.x.clamp(0., 1.1);
        let up = self.rise.x.clamp(0., 1.06);
        let away = (1. - self.reveal.x) * (RAIL + 10.);
        (
            -away,
            blend(self.mid - self.tall.x / 2., self.panel_top(), up),
            blend(self.tab_width(), self.panel, g),
            blend(self.tall.x, self.depth.x, up),
            blend(blend(7., 12., self.wide.x), 20., g.min(1.)),
        )
    }
    /// The same plate in the window: on the right edge it is mirrored.
    pub fn shape(&self) -> (f32, f32, f32, f32, f32) {
        let (x, y, w, h, r) = self.plate();
        (
            if self.right { self.width() - x - w } else { x },
            y,
            w,
            h,
            r,
        )
    }
    /// The top and the height of the body now. What is on the panel hangs from
    /// these, so its head and its foot ride on the body while it opens.
    fn crown(&self) -> f32 {
        self.plate().1
    }
    fn deep(&self) -> f32 {
        self.plate().3
    }
    /// Where what is on the panel starts. On the right edge that rides on the
    /// side of the body that comes out, so nothing on it is left behind.
    fn left(&self) -> f32 {
        if self.right {
            self.shape().0
        } else {
            0.
        }
    }
    /// The panel is open and still, or near enough to take a click.
    fn settled(&self) -> bool {
        self.grow.x >= 0.98 && self.rise.x >= 0.98
    }
    /// The page's box down from the panel's corner.
    fn page_box(&self) -> (f32, f32, f32, f32) {
        let seen = self.page.seen.min(self.page_room(self.below()));
        (0., HEAD, self.panel, seen)
    }
    /// What the body leaves for rows now, over this much below them.
    fn page_room(&self, below: f32) -> f32 {
        (self.deep() - HEAD - FOOT - below).max(0.)
    }
    /// The four views, and the pin on the panel's free side.
    fn tabs_box(&self) -> (f32, f32, f32, f32) {
        let x = if self.right { 48. } else { 12. };
        (x, 12., self.panel - 60., 28.)
    }
    fn pin_box(&self) -> (f32, f32, f32, f32) {
        let x = if self.right { 10. } else { self.panel - 42. };
        (x, 10., 32., 32.)
    }
    /// One of the pager's buttons, over the foot.
    fn pager_box(&self, next: bool) -> (f32, f32, f32, f32) {
        let x = self.panel - if next { 40. } else { 70. };
        (x, self.deep() - FOOT + 5., 30., 30.)
    }
    /// The box of a target, from the panel's own corner. Everything that is
    /// lit, pressed or drawn as a button stands in the box it answers in.
    fn target_box(&self, hit: Hit) -> Option<(f32, f32, f32, f32)> {
        let slot = |i: usize| {
            let s = self.page.slots.get(i)?;
            Some((s.x, HEAD + s.y - self.page.scroll.x, s.w, s.h))
        };
        match hit {
            Hit::Review(k) => self
                .approval
                .as_ref()?
                .buttons()
                .find(|(b, _)| *b == k)
                .map(|(_, (x, y, w, h))| (PLATE + x, HEAD + y, w, h)),
            Hit::Row(i) => slot(i),
            Hit::Decide(i, _) | Hit::Choose(i, _) => {
                let (_, y, ..) = slot(i)?;
                let top = y + Self::answers_top(&self.page.slots[i]);
                let all = self.answers(i).into_iter().flatten();
                let mut own = all.filter(|a| a.0 == hit);
                own.next()
                    .map(|(_, _, (dx, dy, w))| (TEXT + dx, top + dy, w, 28.))
            }
            Hit::Pin => Some(self.pin_box()),
            Hit::Previous | Hit::Next => Some(self.pager_box(hit == Hit::Next)),
            Hit::Act => match self.blank().filter(|b| b.act.is_some()) {
                Some(blank) => Some(self.act_box(&blank)),
                None => self.send_box(),
            },
            Hit::Foot => {
                let w = self.panel - 2. * PLATE;
                let w = if self.page.over() { w - 66. } else { w };
                Some((PLATE, self.deep() - FOOT + 3., w, FOOT - 9.))
            }
            Hit::Write => self.field_box(),
            Hit::Send => self.send_box(),
            Hit::Start(_) | Hit::Halt => self.strip_box(hit),
            Hit::Tab | Hit::View(_) | Hit::Panel => None,
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (sx, sy, w, h, _) = self.shape();
        if !(sx..sx + w).contains(&x) || !(sy..sy + h).contains(&y) {
            return None;
        }
        if self.grow.x < 0.5 {
            return Some(Hit::Tab);
        }
        if !self.settled() {
            return Some(Hit::Panel);
        }
        let at = (x - sx, y - sy);
        let on = |hit: Hit| self.target_box(hit).is_some_and(|b| inside(b, at));
        Some(if at.1 < HEAD {
            self.head_hit(at)
        } else if let Some(a) = &self.approval {
            a.hit(at.0 - PLATE, at.1 - HEAD)
                .map_or(Hit::Panel, Hit::Review)
        } else if at.1 >= h - FOOT {
            let pages = self.page.over();
            let turn = [Hit::Previous, Hit::Next];
            let turn = turn.into_iter().find(|k| pages && on(*k));
            turn.or_else(|| on(Hit::Foot).then_some(Hit::Foot))
                .unwrap_or(Hit::Panel)
        } else {
            self.body_hit(at, on)
        })
    }
    fn head_hit(&self, at: (f32, f32)) -> Hit {
        if inside(self.pin_box(), at) {
            return Hit::Pin;
        }
        let (x, y, w, h) = self.tabs_box();
        // They answer a little above and below the bar they stand in.
        if !inside((x, y - 4., w, h + 8.), at) {
            return Hit::Panel;
        }
        let i = ((at.0 - x) / (w / 4.)) as usize;
        SideView::ALL.get(i).copied().map_or(Hit::Panel, Hit::View)
    }
    fn body_hit(&self, at: (f32, f32), on: impl Fn(Hit) -> bool) -> Hit {
        // What lies in the field comes before the field.
        let act = if self.field().is_some_and(|f| !f.text.is_empty()) {
            Hit::Send
        } else {
            Hit::Act
        };
        let over = [
            act,
            Hit::Halt,
            Hit::Start(5),
            Hit::Start(15),
            Hit::Start(25),
            Hit::Write,
        ];
        if let Some(hit) = over.into_iter().find(|k| on(*k)) {
            return hit;
        }
        if self.blank().is_some() || !inside(self.page_box(), at) {
            return Hit::Panel;
        }
        for i in 0..self.page.slots.len() {
            if on(Hit::Row(i)) {
                let answers = self.answers(i).into_iter().flatten();
                let answer = answers.map(|a| a.0).find(|k| on(*k));
                return answer.unwrap_or(Hit::Row(i));
            }
        }
        Hit::Panel
    }
}
fn inside((x, y, w, h): (f32, f32, f32, f32), (px, py): (f32, f32)) -> bool {
    (x..x + w).contains(&px) && (y..y + h).contains(&py)
}

/// Motion.
impl Side {
    /// Set the view's rows out again.
    fn lay(&mut self) {
        let mut page = std::mem::take(&mut self.page);
        page.slots.clear();
        (page.all, page.seen) = (0., 0.);
        match self.view {
            SideView::Live => self.lay_live(&mut page),
            SideView::Ask => self.lay_answers(&mut page),
            SideView::Notes => self.lay_notes(&mut page),
            SideView::Tools => self.lay_tools(&mut page),
        }
        self.page = page
    }
    /// Move everything one step on. True while any of it is still moving.
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        self.reseat();
        if self.page.slots.len() != self.count() {
            self.lay()
        }
        let wanted = self.wanted();
        if !wanted {
            self.open = false
        }
        if !self.open
            || self.view != SideView::Live
            || self
                .approval
                .as_ref()
                .is_some_and(|a| a.width != self.panel - 2. * PLATE)
        {
            self.set_approval(None);
        }
        // The tab takes its size at once while it is out of sight, and
        // glides to a new one while it shows.
        let unseen = reduce || self.reveal.x <= 0.;
        let mut moving = self.reveal.fade(wanted, 0.2, 0.16, dt, reduce);
        moving |= self.move_body(dt, reduce, unseen);
        moving |= self.move_list(dt, reduce, unseen);
        moving |= self.move_pointer(dt, reduce);
        moving |= self.move_view(dt, reduce);
        moving
    }
    fn move_body(&mut self, dt: f32, reduce: bool, unseen: bool) -> bool {
        let marks = if self.items.is_empty() { 0. } else { 1. };
        let mut moving = self.wide.step(marks, 22., dt, unseen);
        moving |= self.tall.step(self.tab_height(), 22., dt, unseen);
        // Pulled out sideways first and let down after, and gathered up
        // before it goes back in.
        if self.was_open != self.open {
            self.was_open = self.open;
            self.lead = 0.
        }
        self.lead = (self.lead + dt).min(1.);
        let hold = 0.5 + 0.5 * ease(self.lead / 0.14);
        let target = if self.open { 1. } else { 0. };
        let (across, down) = if self.open {
            (23., 20. * hold)
        } else {
            (20. * hold, 24.)
        };
        let zeta = if self.calm { 1. } else { 0.84 };
        // A shut panel takes its height before it opens.
        let shut = self.grow.x <= 0. && self.rise.x <= 0.;
        if let Some(field) = self.field_mut() {
            moving |= field.step(dt, reduce || shut)
        }
        moving |= self.grow.sway(target, across, zeta, dt, reduce)
            | self.rise.sway(target, down, zeta, dt, reduce);
        moving |= self
            .depth
            .step(self.panel_height(), 24., dt, reduce || shut);
        moving |= self.pull.step(self.asked, 26., dt, reduce || shut);
        if self.panel != self.pull.x {
            // The rows are as wide as the panel all the way.
            self.panel = self.pull.x;
            self.lay()
        }
        let dragged = self.drag.is_some_and(|d| d.2);
        moving |= self.grab.fade(dragged, 0.14, 0.18, dt, reduce);
        moving
    }
    fn move_list(&mut self, dt: f32, reduce: bool, unseen: bool) -> bool {
        let mut moving = false;
        let live = self.view == SideView::Live;
        // The row the pointer holds stays under it: the others make way.
        for i in 0..self.items.len() {
            let rail = self.rail_at(i);
            let row = self.page.slots.get(i).filter(|_| live).map(|s| s.y);
            let shown = i < LIGHTS;
            let seat = &mut self.seats[i];
            let jump = unseen || !seat.placed;
            seat.placed = true;
            moving |= seat.mark.step(rail, 22., dt, jump) && shown;
            if let Some(y) = row {
                moving |= seat.row.step(y, 20., dt, jump || !self.open)
            }
            if seat.age < 1. {
                let age = seat.age + dt / COME;
                seat.age = if unseen { 1. } else { age.min(1.) };
                moving |= seat.age < 1.
            }
            if seat.turn < 1. {
                let turn = seat.turn + dt / TURN;
                seat.turn = if unseen { 1. } else { turn.min(1.) };
                moving |= seat.turn < 1.
            }
            if seat.turn >= 1. {
                seat.from = None
            }
        }
        for gone in &mut self.leaving {
            gone.t += dt / GO
        }
        self.leaving.retain(|gone| gone.t < 1. && !unseen);
        moving |= !self.leaving.is_empty();
        if let Some((_, t)) = &mut self.ripple {
            *t += dt / RIPPLE;
            if *t >= 1. || unseen {
                self.ripple = None
            } else {
                moving = true
            }
        }
        moving | self.page.scroll.step(self.page.to, 24., dt, reduce)
    }
    fn move_pointer(&mut self, dt: f32, reduce: bool) -> bool {
        let over = self.over.is_some() || self.drag.is_some();
        let dragged = self.drag.is_some_and(|d| d.2);
        // The tab comes out to meet the pointer and gives a little under it.
        let held = self.pressed == Some(Hit::Tab) && !dragged;
        let out = match (over && !self.open, held) {
            (true, false) => 1.,
            (true, true) => 0.3,
            _ => 0.,
        };
        let mut moving = self.lift.step(out, 26., dt, reduce);
        // One light glides over rows, tools and the foot.
        let lit = self
            .over
            .map(|k| match k {
                Hit::Decide(i, _) | Hit::Choose(i, _) => Hit::Row(i),
                other => other,
            })
            .filter(|k| matches!(k, Hit::Row(_) | Hit::Foot))
            .and_then(|k| self.target_box(k));
        if let Some((x, y, w, h)) = lit {
            let row = match self.over {
                Some(Hit::Row(i) | Hit::Decide(i, _) | Hit::Choose(i, _)) => self.items.get(i),
                _ => None,
            };
            let bare = self.view == SideView::Live && row.is_some_and(Self::asks);
            // It does not glide between a plate and a plain row.
            let first = self.glow.x <= 0. || bare != self.bare;
            self.bare = bare;
            for (spring, to) in self.lit.iter_mut().zip([x, y, w, h]) {
                moving |= spring.step(to, 32., dt, reduce || first)
            }
        }
        moving |= self.glow.fade(lit.is_some(), 0.1, 0.16, dt, reduce);
        let down = self.pressed.filter(|k| self.over == Some(*k));
        if down.is_some() {
            self.gave = down
        }
        let to = if down.is_some() { 1. } else { 0. };
        moving |= self.held.step(to, 42., dt, reduce);
        if let Some((_, t)) = &mut self.play {
            *t += dt;
            if *t >= 1. || reduce {
                self.play = None
            } else {
                moving = true
            }
        }
        moving
    }
    fn move_view(&mut self, dt: f32, reduce: bool) -> bool {
        let seat = self.view as usize as f32;
        let zeta = if self.calm { 1. } else { 0.82 };
        let unseen = reduce || self.grow.x <= 0.;
        let mut moving = self.seat.sway(seat, 25., zeta, dt, unseen);
        if self.old.is_some() {
            self.swap += dt / view_change_seconds(self.change);
            if self.swap >= 1. || unseen {
                (self.swap, self.old) = (1., None)
            } else {
                moving = true
            }
        }
        moving
    }
    /// How much of its size a control keeps while it is pressed.
    fn give(&self, k: Hit) -> f32 {
        if self.gave == Some(k) {
            1. - 0.035 * self.held.x
        } else {
            1.
        }
    }
    /// Play a glyph once.
    fn start_play(&mut self, hit: Hit) {
        if self.manner.plays.is_some() && !self.still {
            self.play = Some((hit, 0.))
        }
    }
    /// Another view: the one there gives way to it.
    fn turn_to(&mut self, view: SideView) {
        self.top = self.open.then(|| self.panel_top());
        if self.open && self.view != view {
            self.old = Some(Past {
                below: self.below(),
                view: self.view,
                page: std::mem::take(&mut self.page),
                links: std::mem::take(&mut self.links),
            });
            self.swap = 0.;
            self.glow = Spring::new(0.);
            if view == SideView::Live {
                // Its rows come in where they belong.
                self.seats.iter_mut().for_each(|s| s.placed = false)
            }
        }
        if !self.open {
            self.page = Page::default()
        }
        self.view = view;
        self.open = true
    }
}

/// Pictures.
impl Side {
    /// Whether nothing moves but the signs, the running words and the
    /// digits, so only those need drawing again.
    pub fn overlay_ready(&self) -> bool {
        let shut = self.grow.x == 0. && self.rise.x == 0.;
        let open = self.open
            && self.view == SideView::Live
            && self.grow.x == 1.
            && self.rise.x == 1.
            && !self.items.is_empty();
        self.reveal.x == 1.
            && self.grab.x == 0.
            && (shut || open)
            && (self.pulsing() || self.counting())
    }
    /// The box all of that lies in.
    pub fn overlay_box(&self) -> (f32, f32, f32, f32) {
        if self.grow.x > 0. {
            let (_, y, w, h) = self.page_box();
            return (self.left(), self.crown() + y, w, h);
        }
        let count = self.items.len().clamp(1, LIGHTS) as f32;
        let half = MARK / 2. + 4.;
        let top = self.mid + self.rail_at(0) - half;
        let x = self.rail_x() - half;
        (x, top, half * 2., PITCH * (count - 1.) + half * 2.)
    }
    fn marks(&self) -> [Option<MarkKey>; LIGHTS] {
        let mut marks = [None; LIGHTS];
        if !self.open {
            let rows = self.items.iter().zip(&self.seats);
            for (to, (item, seat)) in marks.iter_mut().zip(rows) {
                *to = Some(self.mark_key(item, seat))
            }
        }
        marks
    }
    fn open_key(&self) -> Option<OpenKey> {
        self.open.then(|| OpenKey {
            rev: self.rev,
            over: self.over,
            pinned: self.pinned,
            scroll: self.page.scroll.x.to_bits(),
            minute: self.now_ms / 60_000,
        })
    }
    /// All that stands still in a settled Side Notch.
    pub fn draw_base(&self, c: &Canvas, skin: Palette, hue: u32) {
        self.draw_body(c, skin);
        let _ink = c.pale_scope(skin.light);
        let (x, y, w, h, _) = self.shape();
        let _edge = c.clip_scope(x, y, w, h);
        if self.grow.x > 0. {
            self.draw_panel(c, (skin, hue), Parts::Still)
        } else {
            self.draw_rail(c, skin)
        }
    }
    /// And all that moves on it.
    pub fn draw_overlay(&self, c: &Canvas, skin: Palette, hue: u32) {
        let _ink = c.pale_scope(skin.light);
        let (x, y, w, h, _) = self.shape();
        let _edge = c.clip_scope(x, y, w, h);
        if self.grow.x > 0. {
            self.draw_panel(c, (skin, hue), Parts::Moving)
        } else {
            self.draw_lights(c, skin)
        }
    }
    /// What stands on the body of a settled one, without the body.
    fn draw_contents(&self, c: &Canvas, skin: Palette, hue: u32) {
        let _ink = c.pale_scope(skin.light);
        let (x, y, w, h, _) = self.shape();
        let _edge = c.clip_scope(x, y, w, h);
        if self.grow.x > 0. {
            self.draw_panel(c, (skin, hue), Parts::Still);
            self.draw_panel(c, (skin, hue), Parts::Moving)
        } else {
            self.draw_rail(c, skin);
            self.draw_lights(c, skin)
        }
    }
    pub fn draw(&self, c: &Canvas, skin: Palette, hue: u32) {
        if self.reveal.x <= 0. {
            return;
        }
        c.fade(self.reveal.x, || {
            if self.grow.x <= 0. && self.rise.x <= 0. && self.grab.x <= 0. {
                self.draw_base(c, skin, hue);
                self.draw_overlay(c, skin, hue);
                return self.draw_ripple(c, skin);
            }
            self.draw_body(c, skin);
            let _ink = c.pale_scope(skin.light);
            self.draw_grab(c);
            let (x, y, w, h, _) = self.shape();
            let _edge = c.clip_scope(x, y, w, h);
            self.draw_rail(c, skin);
            self.draw_lights(c, skin);
            let q = self.clarity();
            if q >= 1. {
                self.draw_panel(c, (skin, hue), Parts::Still);
                self.draw_panel(c, (skin, hue), Parts::Moving)
            } else if q > 0. {
                // The content comes into focus on the body as it opens.
                let still = |c: &Canvas| {
                    let _ink = c.pale_scope(skin.light);
                    self.draw_panel(c, (skin, hue), Parts::Still);
                    self.draw_panel(c, (skin, hue), Parts::Moving)
                };
                c.view_change(self.change, (x, y, w, h), q, |_| {}, still, hue, skin)
            }
            self.carry(c, skin);
            self.draw_ripple(c, skin)
        })
    }
    /// How far the content of the panel is there to be read.
    fn clarity(&self) -> f32 {
        let least = self.grow.x.min(self.rise.x);
        if least >= 0.995 {
            return 1.;
        }
        ease((least - 0.12) / 0.78)
    }
    /// How many signs travel between the tab and their own rows, while the
    /// panel is on its way. The rest go out where they stand.
    fn carried(&self) -> usize {
        let on_the_way = self.grow.x > 0. && self.grow.x < 1.;
        if !on_the_way || self.view != SideView::Live || self.page.scroll.x > 0. {
            return 0;
        }
        let shown = self.page.slots.iter().filter(|s| s.y < self.page.seen);
        shown.count().min(self.items.len()).min(LIGHTS)
    }
    /// The travelling signs: each leaves its place in the tab for its row,
    /// and grows to the size it has there.
    fn carry(&self, c: &Canvas, skin: Palette) {
        // They are there before the words beside them can be read.
        let t = ease(self.grow.x / 0.8);
        let down = ease(self.rise.x / 0.62);
        let row = self.left() + SIGN;
        let from = self.rail_x();
        let top = self.crown() + HEAD;
        // The foot takes its room as it comes in.
        let foot = self.crown() + self.deep() - FOOT * self.clarity();
        let rows = self.items.iter().zip(&self.seats);
        for (item, seat) in rows.take(self.carried()) {
            let start = self.mid + seat.mark.x;
            let y = blend(start, top + seat.row.x + ROW / 2., down);
            // One the body has no room for yet comes up as it gets there.
            let part = blend(1., (foot - y) / 22., down).clamp(0., 1.);
            let pose = Pose {
                at: (blend(from, row, t), y),
                size: blend(MARK, LISTED, t),
                part: seat.age.min(1.) * part,
                row: false,
                free: true,
            };
            self.mark(c, skin, item, seat, pose)
        }
    }
    /// What the closed tab holds besides its signs: a quiet grip while
    /// nothing is at work, and the number of those with no sign of their own.
    fn draw_rail(&self, c: &Canvas, skin: Palette) {
        let out = 1. - self.grow.x.max(0.) / 0.35;
        if out <= 0. {
            return;
        }
        let x = self.rail_x();
        if self.items.is_empty() {
            return c.fade(out, || self.draw_grip(c, skin, x));
        }
        let n = self.more();
        if self.dither > 0. && n == 0 {
            // Dither: light dissolves up from the foot of the rail, in the
            // ink of whatever leads the list. What waits comes first.
            let ink = self.items[0].rail_tone().ink(c.is_pale(), self.tint);
            let (_, y, _, h, _) = self.shape();
            let w = self.tab_width();
            let strength = self.dither.min(1.) * 0.8 * out;
            c.dither_fade(x - w / 2. + 2., y + h - 12., w - 4., 10., ink, strength)
        }
        if n > 0 {
            let words = live::short(format_args!("+{}", n.min(99)));
            let y = self.mid + self.stack_height() / 2. - 3.;
            c.fade(out, || {
                c.text_center(&words, x - 14., y, 28., 10.5, 1 | TABULAR, LIGHT)
            })
        }
    }
    fn draw_grip(&self, c: &Canvas, skin: Palette, x: f32) {
        let faint = if skin.contrast { 0.8 } else { 0.42 };
        if self.dither <= 0. {
            let y = c.snap(self.mid - 8.);
            return c.fill(c.snap(x - 1.), y, 2., 16., 1., WHITE, faint);
        }
        for i in 0..3 {
            let y = c.snap(self.mid - 9. + 7. * i as f32);
            c.fill(c.snap(x - 2.), y, 4., 4., 0., WHITE, faint)
        }
    }
    /// The signs in the tab, one for each thing at work. While the panel
    /// opens, those with no row to go to go out light by light.
    fn draw_lights(&self, c: &Canvas, skin: Palette) {
        let out = (1. - self.grow.x.max(0.) / 0.35).min(1.);
        if out <= 0. {
            return;
        }
        let x = self.rail_x();
        let still = self.grow.x <= 0. && self.reveal.x >= 1.;
        let pose = |seat: &Seat, part: f32| Pose {
            at: (x, self.mid + seat.mark.x),
            size: MARK,
            part: part * out,
            row: false,
            free: !still,
        };
        let rows = self.items.iter().zip(&self.seats).take(LIGHTS);
        for (i, (item, seat)) in rows.enumerate().skip(self.carried()) {
            // One that passes others on its way goes faint until it is by
            // them, so no two signs are read as one. A move of one place
            // passes nothing.
            let far = (self.rail_at(i) - seat.mark.x).abs();
            let clear = 1. - 0.75 * ((far - PITCH) / 12.).clamp(0., 1.);
            self.mark(c, skin, item, seat, pose(seat, seat.age.min(1.) * clear))
        }
        if self.grow.x <= 0. {
            for gone in &self.leaving {
                self.mark(
                    c,
                    skin,
                    &gone.item,
                    &gone.seat,
                    pose(&gone.seat, 1. - gone.t),
                )
            }
        }
    }
    /// One wave runs from the sign of what has just finished.
    fn draw_ripple(&self, c: &Canvas, skin: Palette) {
        let Some((key, t)) = self.ripple.filter(|_| !self.still && !skin.contrast) else {
            return;
        };
        let Some(i) = self.items.iter().position(|i| i.key == key) else {
            return;
        };
        let seat = &self.seats[i];
        let hue = Tone::Done.ink(skin.light, 0);
        let (x, y, w, h, r) = self.shape();
        if self.grow.x <= 0. {
            if i < LIGHTS {
                let at = (self.rail_x(), self.mid + seat.mark.x);
                c.success_ripple(at, (x, y, w, h), r, t, hue, skin)
            }
            return;
        }
        let Some(slot) =
            self.page.slots.get(i).filter(|_| {
                self.view == SideView::Live && self.clarity() >= 1. && self.old.is_none()
            })
        else {
            return;
        };
        // In a row it stays about the sign, clear of the words.
        let (_, top, _, seen) = self.page_box();
        let y = self.crown() + top + seat.row.x - self.page.scroll.x;
        let about = (x + SIGN - 22., y, 44., slot.h.min(ROW));
        let _edge = c.clip_scope(x, self.crown() + top, w, seen);
        c.success_ripple((x + SIGN, y + ROW / 2.), about, 12., t, hue, skin)
    }
}

/// The Notch's material, thick enough for the small words here over any
/// desktop.
fn reading(notch: Palette) -> Palette {
    island::paper::reading(notch.reading_surface(), DIM)
}
impl Side {
    /// Take its edge, its lights and its motion from Settings.
    fn wear(&mut self, p: &Preferences, palette: &Palette, hue: u32, still: bool) {
        self.right = p.side_notch_edge == SideEdge::Right;
        self.calm = p.balanced_motion;
        self.signal = SignalStyle::from_prefs(p, hue);
        self.lamp = match p.signal_color {
            SignalColor::Spectrum => None,
            SignalColor::Accent => Some(hue),
            SignalColor::Pearl => Some(0xdce6f4),
        };
        self.shine = if p.increase_contrast {
            0.
        } else {
            p.signal_glow
        };
        self.micro = p.icon_micro_animations && p.fades;
        self.manner = Manner::new(palette, p, still);
        self.quiet = p.agent_attention_style == AgentAttentionStyle::Quiet;
        self.dither = p.dither();
        self.points = p.matrix_numerals();
        self.shoulder = p.notch_shoulder;
        self.change = palette.view_change(p.view_change);
        self.tint = hue
    }
}
/// A number for something that is named by words.
fn number(words: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    words.hash(&mut h);
    h.finish()
}
/// The row of a research running in the background: its question, and what
/// it is doing now.
fn research_item(question: &str, step: Option<voice::research::Step>) -> Item {
    use voice::research::Step;
    Item {
        key: number("research"),
        tone: Tone::Working,
        title: question.split_whitespace().collect::<Vec<_>>().join(" "),
        detail: "Research".into(),
        doing: match step {
            None => "Searching the web".into(),
            Some(Step::Found(1)) => "1 page found".into(),
            Some(Step::Found(n)) => format!("{n} pages found"),
            Some(Step::Writing) => "Writing the report".into(),
        },
        target: Target::Research,
        ..Default::default()
    }
}
/// What Ask has to say, as the first row. Its buttons are the ones that the
/// line in the Notch would have.
fn ask_item(steps: &island::steps::Steps) -> Item {
    use crate::steps::files::says as files_say;
    use island::steps::{Ask, At, Key};
    let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect();
    // A question about files waits for as long as it takes.
    let counts = steps.asks() && !steps.files || steps.key() == Some(&Key::Undo);
    let (tone, choices) = match (&steps.ask, steps.key()) {
        (Some(Ask::May { no, yes }), _) => (Tone::Waiting, (words(&[no, yes]), Some(1))),
        (Some(Ask::Which(answers)), _) => {
            let names = answers.iter().map(|a| a.name.clone());
            let none = if steps.files {
                files_say::LATER
            } else {
                "None of these"
            };
            let none = std::iter::once(none.to_owned());
            (Tone::Waiting, (names.chain(none).collect(), None))
        }
        (None, _) if steps.running() => (Tone::Working, (words(&["Stop"]), None)),
        (None, key) => (
            match steps.mark() {
                At::Failed => Tone::Failed,
                At::Unseen => Tone::Waiting,
                At::Left => Tone::Left,
                At::Doing | At::Seen => Tone::Done,
            },
            match key {
                Some(Key::Undo) => (words(&["Undo"]), None),
                Some(Key::Offer(label)) => (words(&[label]), Some(0)),
                None => (vec![], None),
            },
        ),
    };
    let doing = match (tone, steps.mark()) {
        _ if steps.asks() => tone.word(),
        (Tone::Working, _) | (_, At::Doing | At::Seen) => tone.word(),
        (_, mark) => mark.word(),
    };
    Item {
        key: number("ask"),
        tone,
        title: steps.words(),
        detail: if steps.files { files_say::FILES } else { "Ask" }.into(),
        doing: doing.into(),
        choices: Choices {
            words: choices.0,
            lead: choices.1,
            left: counts.then(|| (steps.span.left() * 100.).round() as u8),
        },
        target: Target::Ask,
        fresh: true,
        ..Default::default()
    }
}
/// One session as a row.
fn session_item(i: usize, s: &AgentSession, now: u64, approvals: bool) -> Item {
    let tone = match s.main_signal() {
        Some(Status::Waiting) => Tone::Waiting,
        Some(Status::Error) => Tone::Failed,
        Some(Status::Working) => Tone::Working,
        Some(Status::Completed) => Tone::Done,
        None => Tone::Idle,
    };
    let through = matches!(tone, Tone::Idle | Tone::Failed);
    let source = match s.active_children() {
        1 if through => "Sub-agent".to_owned(),
        n if through && n > 0 => format!("{n} sub-agents"),
        _ => s.provider_label().to_owned(),
    };
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let wants = s.pending_prompt.as_deref().unwrap_or(&s.detail);
    let at_work = |c: &&AgentChild| matches!(c.state, Status::Working | Status::Waiting);
    Item {
        key: number(&s.id),
        tone,
        title: if s.title.is_empty() {
            s.project_name().to_owned()
        } else {
            one_line(&s.title)
        },
        detail: if s.title.is_empty() {
            source
        } else {
            format!("{source} · {}", s.project_name())
        },
        place: if s.title.is_empty() {
            String::new()
        } else {
            s.project_name().to_owned()
        },
        brand: Some(island::Agents::brand(s)),
        target: Target::Agent(i),
        doing: if tone == Tone::Working {
            one_line(&s.activity)
        } else {
            String::new()
        },
        wants: if tone == Tone::Waiting {
            one_line(wants).chars().take(240).collect()
        } else {
            String::new()
        },
        kids: s
            .children
            .iter()
            .filter(at_work)
            .map(|c| Kid {
                tone: if c.state == Status::Waiting {
                    Tone::Waiting
                } else {
                    Tone::Working
                },
                title: if c.title.trim().is_empty() {
                    "Sub-agent".into()
                } else {
                    one_line(&c.title)
                },
            })
            .collect(),
        since: match tone {
            Tone::Working => s.started_at,
            Tone::Waiting => s.updated_at,
            _ => 0,
        },
        asks: approvals && s.request().is_some(),
        choices: Choices::default(),
        fresh: tone == Tone::Done && now.saturating_sub(s.updated_at) < FRESH,
    }
}
/// The rows for the sessions and timers at work: what needs the owner
/// first, then failures, work in hand, and what has finished. A row keeps
/// its place among those in the same state: a new step does not move it.
pub fn items(
    sessions: &[AgentSession],
    timers: &[notebook::Entry],
    now_ms: u64,
    approvals: bool,
) -> Vec<Item> {
    let place = |s: &AgentSession| match s.state {
        Status::Waiting => (0, s.updated_at),
        Status::Error => (1, u64::MAX - s.updated_at),
        Status::Working => (2, s.started_at),
        Status::Completed => (3, u64::MAX - s.updated_at),
    };
    let mut rows: Vec<_> = sessions.iter().enumerate().collect();
    rows.sort_by(|(_, a), (_, b)| place(a).cmp(&place(b)).then_with(|| a.id.cmp(&b.id)));
    let now = now_ms / 1000;
    let mut items: Vec<Item> = rows
        .into_iter()
        .map(|(i, s)| session_item(i, s, now, approvals))
        .collect();
    let running = |n: &&notebook::Entry| !n.done && n.timer_ms > 0 && n.due > now_ms;
    items.extend(timers.iter().filter(running).map(|n| Item {
        key: n.id ^ number("timer"),
        tone: Tone::Timer,
        title: if n.body.trim().is_empty() {
            "Timer".to_owned()
        } else {
            n.body.clone()
        },
        detail: format!("{} countdown", remaining(n.timer_ms)),
        target: Target::Timer(n.id, n.due, n.timer_ms),
        ..Default::default()
    }));
    items
}
/// Keep a single logical layout for the plate, signs, glass and hit regions.
/// Apply the requested size before fitting the expanded window to the display.
/// It hangs on the work area, so a taskbar on the same edge does not cover it.
fn placement(mut m: Monitor, size: NotchScale, right: bool, place: f32, width: f32) -> Placed {
    m.scale *= size.factor();
    let m = App::fitted(m, width, H);
    let work = m.work.bottom - m.work.top;
    let w = (width * m.scale).round() as i32;
    let least = (H * m.scale).round() as i32;
    let left = if right { m.work.right - w } else { m.work.left };
    let span = (work - least).max(0) as f32;
    // The middle of the tab, which the taller window is then hung about.
    let mid = m.work.top + (span * place).round() as i32 + least / 2;
    let h = ((TALLEST * m.scale).round() as i32).min(work).max(least);
    let last = (m.work.bottom - h).max(m.work.top);
    let top = (mid - h / 2).clamp(m.work.top, last);
    Placed {
        bounds: RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        },
        scale: m.scale,
        high: h as f32 / m.scale,
        mid: (mid - top) as f32 / m.scale,
        span,
    }
}
/// Where the window is, and where in it the tab is.
struct Placed {
    bounds: RECT,
    scale: f32,
    high: f32,
    mid: f32,
    /// How far the tab can be moved along its edge, in pixels.
    span: f32,
}
impl App {
    /// The display the Side Notch hangs on: the main one.
    fn side_screen(&self) -> Option<usize> {
        self.screens.iter().position(|s| s.connected && s.primary)
    }
    pub fn place_side(&mut self) {
        let Some(placed) = self.side_placement() else {
            return;
        };
        (self.side.bounds, self.side.scale) = (placed.bounds, placed.scale);
        let n = &mut self.side_notch;
        if n.high != placed.high {
            n.high = placed.high;
            n.lay()
        }
        n.mid = placed.mid
    }
    fn side_placement(&self) -> Option<Placed> {
        Some(placement(
            self.screens[self.side_screen()?].monitor(),
            self.bar.prefs.side_notch_scale,
            self.side_notch.right,
            self.side_notch.place,
            self.side_notch.width(),
        ))
    }
    /// Take the Side Notch's settings, and its place unless it is in hand.
    pub fn style_side(&mut self) {
        let p = &self.bar.prefs;
        let n = &mut self.side_notch;
        n.asked = p.side_notch_width as f32;
        n.room = n.asked.max(if n.open { n.panel } else { 0. });
        n.limit = p.side_notch_rows as usize;
        if n.home != p.side_notch_view || !n.open {
            n.home = p.side_notch_view;
            if n.open {
                n.turn_to(n.home)
            } else {
                n.view = n.home
            }
        }
        if !p.side_notch_hover {
            self.side_open_at = None;
        }
        if !p.side_notch {
            n.pinned = false;
            n.open = false;
            // Nothing opens or closes one that is off, so nothing waits to.
            (self.side_open_at, self.side_close_at) = (None, None)
        }
        let palette = self.palettes[NOTCH];
        let hue = if let Some(theme) = self.theme {
            theme.highlight
        } else if palette.light {
            p.accent_on(SurfaceId::Notch)
        } else {
            p.accent.ramp().live
        };
        // Leave a grip for saved items when both live sources are off.
        n.always = p.side_notch_show == SideShow::Always
            || !(p.monitor_agents && p.side_notch_agents || p.side_notch_timers);
        n.wear(p, &palette, hue, self.reduce || !p.fades);
        if n.drag.is_none() {
            n.place = p.side_notch_place
        }
        self.place_side();
        self.sync_side();
        self.refresh_side_page();
    }
    /// What is at work now, from every source that Settings lets in.
    fn side_items(&self, now_ms: u64) -> Vec<Item> {
        let p = &self.bar.prefs;
        let agents: &[AgentSession] = if p.monitor_agents && p.side_notch_agents {
            &self.agents.rows
        } else {
            &[]
        };
        let timers: &[notebook::Entry] = if p.side_notch_timers {
            &self.notebook.entries
        } else {
            &[]
        };
        let mut items = items(agents, timers, now_ms, p.agent_approvals);
        if let Some((question, _)) = self.research.running() {
            // Among the work in hand, after what needs the owner.
            let urgent = |i: &&Item| matches!(i.tone, Tone::Waiting | Tone::Failed);
            let at = items.iter().take_while(urgent).count();
            items.insert(at, research_item(question, self.side_notch.step))
        }
        // The person has just asked for it, so it is before everything.
        if let Some(steps) = self.deed_beside() {
            items.insert(0, ask_item(steps))
        }
        items
    }
    /// List what is at work now, and whether the Side Notch may show.
    pub fn sync_side(&mut self) {
        let on = self.bar.writable && self.bar.prefs.side_notch;
        let away = !on
            || self
                .side_screen()
                .is_none_or(|s| self.screens[s].fullscreen);
        let now_ms = artifacts::now_ms();
        if self.research.running().is_none() {
            self.side_notch.step = None
        }
        let items = if on {
            self.side_items(now_ms)
        } else {
            Vec::new()
        };
        let now = now_ms / 1000;
        let bright = |s: &AgentSession| {
            let until = s.updated_at + FRESH;
            (s.state == Status::Completed && until > now).then_some(until)
        };
        self.side_notch.stale = self.agents.rows.iter().filter_map(bright).min();
        self.side_timers = self.notebook.timer_mark();
        let clock = self.notebook.timer().map(|t| (t.id, t.due, t.timer_ms));
        let lack = self.side_lack();
        let n = &mut self.side_notch;
        let mut dirty = n.away != away;
        n.away = away;
        n.now_ms = now_ms;
        if n.items != items {
            // A closed tab says nothing of a step, so a new one draws nothing.
            dirty |= n.set_items(items) || n.open
        }
        if n.open && (n.clock != clock || n.lack != lack) {
            dirty = true
        }
        (n.clock, n.lack) = (clock, lack);
        self.side.dirty |= dirty
    }
    /// What the Side Notch owes this pass of the loop: its list, the hover
    /// that opens it, the wait that closes it, and its slow lights.
    pub fn side_tick(&mut self, t: f64) {
        if !self.bar.writable || (!self.bar.prefs.side_notch && self.side_notch.gone()) {
            return;
        }
        let away = !self.bar.prefs.side_notch
            || self
                .side_screen()
                .is_none_or(|s| self.screens[s].fullscreen);
        let faded = self
            .side_notch
            .stale
            .is_some_and(|at| artifacts::now_ms() / 1000 >= at);
        if faded || self.side_timers != self.notebook.timer_mark() || away != self.side_notch.away {
            self.sync_side()
        }
        if self.side_notch.open
            && self.side_notch.view == SideView::Notes
            && self.side_notch.notes_revision != self.notebook.revision
        {
            self.refresh_side_page();
        }
        self.side_keys_tick(t);
        if self.side_open_at.is_some_and(|at| at <= t) {
            self.side_open_at = None;
            if self.side_notch.wanted() {
                self.open_side_page(self.side_notch.home);
            }
        }
        if self.side_close_at.is_some_and(|at| at <= t) {
            self.side_close_at = None;
            let kept = self.side_notch.pinned || self.deed_calls();
            if !kept && !self.keyed(access::Place::Side) {
                self.side_notch.open = false;
                self.side.dirty = true
            }
        }
        if self.side.shown {
            let due = self.side_step();
            if due.is_some_and(|step| t - self.side_painted >= step) {
                self.side.dirty = true
            }
        }
    }
    /// The caret shows while the keyboard is in the field. Once it has left
    /// the panel, that closes as it does after the pointer.
    fn side_keys_tick(&mut self, t: f64) {
        let typing = self.side_typing();
        let n = &mut self.side_notch;
        if n.typing == typing {
            return;
        }
        n.typing = typing;
        if let Some(field) = n.field_mut() {
            field.blink = 0.
        }
        self.side.dirty = true;
        let away = n.over.is_none() && !self.keyed(access::Place::Side);
        if !typing && away && self.side_close_at.is_none() {
            self.side_close_at = Some(t + 0.45)
        }
    }
    /// Seconds between paints while nothing but a light or a countdown
    /// changes: the light steps, a countdown turns once a second, a caret
    /// blinks, and how long a row has been at it is told in minutes.
    fn side_step(&self) -> Option<f64> {
        let n = &self.side_notch;
        if n.pulsing() && !self.reduce {
            Some(1. / self.bar.prefs.light_steps())
        } else if n.typing && !self.reduce {
            Some(BLINK as f64)
        } else if n.counting() {
            Some(1.)
        } else if n.open && n.visible_work().iter().any(|i| i.since > 0) {
            Some(60.)
        } else {
            None
        }
    }
    /// The loop may sleep no longer than the Side Notch's next step.
    pub fn side_timeout(&self, timeout: f64, now: f64) -> f64 {
        let timeout = match self.side_notch.stale {
            Some(at) => {
                let left = (at * 1000).saturating_sub(artifacts::now_ms());
                timeout.min(left as f64 / 1000. + 0.05)
            }
            None => timeout,
        };
        match self.side_step().filter(|_| self.side.shown) {
            Some(step) => timeout.min((self.side_painted + step - now).max(0.)),
            None => timeout,
        }
    }
    /// Let go of what only an open panel needs.
    fn side_shut(&mut self) {
        let n = &mut self.side_notch;
        if n.open || n.grow.x != 0. || n.rise.x != 0. {
            return;
        }
        n.links.clear();
        (n.old, n.top, n.gave, n.play) = (None, None, None, None);
        n.page = Page::default()
    }
    pub fn paint_side(&mut self, t: f64) -> Result<()> {
        self.side.dirty = false;
        let dt = ((t - self.side_painted) as f32).clamp(0., 0.25);
        let waited = ((t - self.side_painted) as f32).clamp(0., 1.);
        self.side_painted = t;
        // The light breathes by the clock. A spring never plays the idle
        // wait before its first frame: that frame is one frame long.
        let still = self.reduce || !self.bar.prefs.fades;
        let n = &mut self.side_notch;
        n.breathe(if n.typing { waited } else { dt }, still);
        let step = if self.side.motion { 0.05 } else { 1. / 60. };
        n.learn(&self.renderer);
        n.wrap_field(&self.renderer);
        let speed = self.bar.prefs.animation_speed.factor();
        let moving = n.update(dt.min(step) * speed, still);
        if !moving && n.room != n.asked {
            n.room = n.asked;
            self.place_side()
        }
        self.side_shut();
        self.side.motion = moving;
        let chrome = (self.side.hwnd(), self.side.bounds, self.side.scale);
        if self.side_notch.gone() {
            self.side_overlay = None;
            if self.side.shown {
                self.side.hide();
                self.set_glass(NOTCH, chrome, None, 0.)
            }
            return Ok(());
        }
        if !self.side.shown {
            self.place_side()
        }
        self.side_notch.now_ms = artifacts::now_ms();
        if self.draw_side(moving)? {
            return Ok(());
        }
        let (hwnd, b, scale) = (self.side.hwnd(), self.side.bounds, self.side.scale);
        let side = &self.side_notch;
        let (x, y, w, h, _) = side.shape();
        native::update_hit(hwnd, b, scale, native::Region::Side { x, y, w, h });
        self.side.cache.as_ref().unwrap().submit(hwnd, b, 255)?;
        if !self.side.shown {
            backdrop(hwnd, false, false);
            self.side.show_quiet()
        }
        let (outline, opacity) = (side.outline(), side.reveal.x);
        self.side_notch.review_painted(std::time::Instant::now());
        self.set_glass(NOTCH, (hwnd, b, scale), Some(outline), opacity);
        Ok(())
    }
    /// Draw the Side Notch. While only its signs move they are drawn over a
    /// picture of the rest, and true says that this is already on screen.
    fn draw_side(&mut self, moving: bool) -> Result<bool> {
        let (hwnd, b, scale) = (self.side.hwnd(), self.side.bounds, self.side.scale);
        let skin = reading(self.palettes[NOTCH]);
        let side = &self.side_notch;
        let hue = side.tint;
        let keys = self.access.keys.as_ref();
        let ring = keys.and_then(|k| k.ring(access::Place::Side, (b, scale), None));
        if moving || ring.is_some() || !side.overlay_ready() {
            self.side_overlay = None;
            self.renderer.frame(&mut self.side.cache, b, scale, |c| {
                side.draw(c, skin, hue);
                if let Some(ring) = ring {
                    let (x, y, w, h, _) = side.shape();
                    let within = access::Ring { x, y, w, h };
                    access::draw_ring(c, skin, hue, ring, Some(within))
                }
            })?;
            return Ok(false);
        }
        let (x, y, w, h, r) = side.shape();
        let key = OverlayKey {
            base: BaseKey {
                bounds: b,
                scale: scale.to_bits(),
                skin,
                backdrop: self.backdrops[NOTCH],
                glass: self.palettes[NOTCH].glass && !self.glass_failed,
                right: side.right,
                count: side.items.len(),
                lead: side.items.first().map(|i| i.tone),
                plate: [x, y, w, h, r].map(f32::to_bits),
                shoulder: side.shoulder,
                corners: render::corners(),
                open: side.open_key(),
            },
            style: side.signal,
            quiet: side.quiet,
            tint: side.tint,
            marks: side.marks(),
        };
        let kept = self.side.cache.as_ref().is_some_and(Cache::has_overlay);
        if self.side.shown && kept && !side.open && self.side_overlay == Some(key) {
            return Ok(true);
        }
        if self.side.shown && self.side_overlay.is_some_and(|prev| prev.base == key.base) {
            // The light that runs through words never repeats, so an open
            // panel keeps no pictures of it.
            let again = (side.signal.animated && !side.open).then_some(key);
            let dirty = self
                .renderer
                .patch_cycle(&mut self.side.cache, b, scale, again, |c| {
                    side.draw_overlay(c, skin, hue)
                })?;
            if let Some(dirty) = dirty {
                let cache = self.side.cache.as_ref().unwrap();
                cache.submit_dirty(hwnd, b, 255, Some(dirty))?;
                self.side_overlay = Some(key);
                return Ok(true);
            }
        }
        self.renderer.frame_with_overlay(
            &mut self.side.cache,
            b,
            scale,
            side.overlay_box(),
            |c| side.draw_base(c, skin, hue),
            |c| side.draw_overlay(c, skin, hue),
        )?;
        self.side_overlay = Some(key);
        Ok(false)
    }
    /// The pointer on the Side Notch: `x` and `y` in its own units.
    pub fn side_mouse(&mut self, id: u32, x: f32, y: f32) -> Result<bool> {
        let leave = id == native::LEAVE;
        let mut point = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut point);
        }
        let hit = if leave {
            None
        } else {
            self.side_notch.hit(x, y)
        };
        let n = &mut self.side_notch;
        let mut dirty = n.over != hit || id != WM_MOUSEMOVE;
        if n.over != hit && matches!(hit, Some(Hit::Row(_))) && n.view == SideView::Tools {
            n.start_play(hit.unwrap())
        }
        n.over = hit;
        if id == WM_MOUSEMOVE && self.side_drag(point.y) {
            return Ok(true);
        }
        if id == WM_MOUSEMOVE && self.side_notch.pressed == Some(Hit::Write) {
            self.side_caret((x, y), true);
            return Ok(false);
        }
        let n = &mut self.side_notch;
        if hit.is_some() {
            self.side_close_at = None;
            if self.bar.prefs.side_notch_hover
                && !n.open
                && n.drag.is_none()
                && self.side_open_at.is_none()
            {
                self.side_open_at = Some(now() + 0.24)
            }
        } else if n.drag.is_none() {
            self.side_open_at = None;
            if n.open && !n.pinned && self.side_close_at.is_none() {
                self.side_close_at = Some(now() + 0.45)
            }
        }
        if id == WM_LBUTTONDOWN {
            n.pressed = hit;
            if hit == Some(Hit::Tab) {
                n.drag = Some((point.y, n.place, false))
            }
            if hit == Some(Hit::Write) {
                self.side_press(Hit::Write)?;
                self.side_caret((x, y), false)
            }
        }
        if id == WM_LBUTTONUP {
            let n = &mut self.side_notch;
            let pressed = n.pressed.take();
            if let Some((_, _, true)) = n.drag.take() {
                let place = n.place;
                self.side.dirty = true;
                self.patch_settings(serde_json::json!({ "side_notch_place": place }))?;
                return Ok(false);
            }
            let whole = pressed == hit && hit != Some(Hit::Write);
            if let Some(hit) = pressed.filter(|_| whole) {
                dirty = true;
                self.side_open_at = None;
                self.side_press(hit)?
            }
        }
        self.side.dirty |= dirty;
        Ok(!matches!(hit, None | Some(Hit::Panel | Hit::Write)))
    }
    /// Past a few pixels the pressed tab is moved along its edge.
    fn side_drag(&mut self, y: i32) -> bool {
        let Some((from, place, dragged)) = &mut self.side_notch.drag else {
            return false;
        };
        if !*dragged && (y - *from).abs() <= 5 {
            return false;
        }
        *dragged = true;
        let (from, place) = (*from, *place);
        let span = self.side_placement().map_or(1., |p| p.span.max(1.));
        let moved = (y - from) as f32 / span;
        self.side_notch.place = (place + moved).clamp(0., 1.);
        self.side_open_at = None;
        self.place_side();
        self.side.dirty = true;
        true
    }
    /// The wheel over the open panel takes its rows on by one.
    pub fn side_wheel(&mut self, notches: f32) {
        let n = &mut self.side_notch;
        if let Some(a) = &mut n.approval {
            if a.wheel(notches) {
                n.rev = n.rev.wrapping_add(1);
                self.side.dirty = true;
            }
            return;
        }
        if n.open && n.settled() && n.page.over() && notches != 0. {
            self.side.dirty |= n.page.nudge(notches < 0.)
        }
    }
    /// Do what a target of the Side Notch does, from the pointer, the keys
    /// or a screen reader.
    pub fn side_press(&mut self, hit: Hit) -> Result<()> {
        let n = &mut self.side_notch;
        self.side.dirty = true;
        match hit {
            Hit::Tab => {
                if n.open {
                    n.set_approval(None);
                    n.open = false;
                    n.pinned = false
                } else {
                    let home = n.home;
                    self.open_side_page(home)
                }
            }
            Hit::View(view) => self.open_side_page(view),
            Hit::Previous | Hit::Next => {
                n.page.turn(hit == Hit::Next);
            }
            Hit::Pin => {
                n.pinned = !n.pinned;
                n.start_play(Hit::Pin)
            }
            Hit::Act => self.side_act()?,
            Hit::Row(i) if n.view == SideView::Live => self.side_row(i),
            Hit::Row(i) => {
                if let Some(target) = n.links.get(i).and_then(|l| l.destination) {
                    self.follow_side_link(target)?
                }
            }
            Hit::Decide(i, yes) => {
                if let Some(Target::Agent(k)) = n.items.get(i).map(|i| i.target.clone()) {
                    if yes {
                        self.review_agent(k, true)
                    } else {
                        self.agent_action(k, Some(false))
                    }
                }
            }
            Hit::Review(action) => self.review_press(action, true),
            Hit::Choose(_, k) => self.deed_pick(k.into()),
            Hit::Foot => self.side_foot()?,
            Hit::Write => self.keys_on(access::Place::Side, access::What::Side(Hit::Write))?,
            Hit::Send => self.side_send()?,
            Hit::Start(minutes) => {
                let length = u64::from(minutes) * 60_000;
                self.notebook.start_timer(String::new(), length);
                self.side_timer_changed()
            }
            Hit::Halt => {
                if let Some((id, ..)) = n.clock {
                    self.notebook.stop_timer(id);
                    self.side_timer_changed()
                }
            }
            Hit::Panel => {}
        }
        Ok(())
    }
    fn side_timer_changed(&mut self) {
        self.ui.dirty = true;
        self.mark_notches();
        self.sync_side()
    }
    /// Open the Side Notch on its first view, for the keyboard.
    pub fn open_side(&mut self) {
        self.open_side_page(self.side_notch.home)
    }
    fn side_row(&mut self, i: usize) {
        match self.side_notch.items.get(i).map(|item| item.target.clone()) {
            Some(Target::Agent(k)) => {
                self.side_notch.open = self.side_notch.pinned;
                self.agent_action(k, None)
            }
            Some(Target::Timer(id, ..)) => {
                if self.notebook.stop_timer(id) {
                    self.ui.dirty = true;
                    self.mark_notches()
                }
                self.sync_side()
            }
            // The report lands in Ask history, beside the ones before it.
            Some(Target::Research) => {
                let _ = self.follow_side_link(Destination::Page(answers::PAGE, None));
            }
            // It has a button for each thing it can do.
            Some(Target::Ask) | None => {}
        }
    }
}
