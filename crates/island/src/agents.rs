//! The agents: what each is doing, and what one of them is waiting for.
//!
//! A session that cannot go on without an answer stands first, in a card of
//! its own with its answers in it. The others are rows with no box round
//! them. Every row ends in the light of its state, so the lights stand in one
//! column and a glance down it is enough.
use super::*;
use crate::body::CORNER;
use crate::panel::{past_corner, within, Box4, LEFT, TOP, WIDE};
use std::io::Write;
use std::sync::Arc;

#[derive(Default)]
pub struct Agents {
    pub rows: Arc<[AgentSession]>,
    pub approval: Option<Approval>,
    pub now: u64,
    pub time: f32,
    pub page: usize,
    pub priority: AgentEarPriority,
    pub style: AgentAttentionStyle,
    pub paused: bool,
    /// One line to a session, so a page holds five of them instead of three.
    pub compact: bool,
    /// How each row on show is seated, while the tab is open. A row that
    /// arrives eases in, and a row whose place changes glides to it.
    seats: [Seat; SEATS],
    /// The tab was open at the last update, on this page.
    seated: Option<usize>,
}
/// More than a page can hold, so no row on show goes without a seat.
const SEATS: usize = 8;
/// A row's key, how far in it is from 0 to 1, where it started from as an
/// offset, and the top it is drawn at.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Seat {
    key: u64,
    age: f32,
    from: (f32, f32),
    y: f32,
}
/// A row's key. Sessions are told apart by their id, and a row without one
/// by its place.
fn key(s: &AgentSession, index: usize) -> u64 {
    if s.id.is_empty() {
        return index as u64 + 1;
    }
    s.id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ byte as u64).wrapping_mul(0x100_0000_01b3)
    }) | 1 << 63
}
/// The top of the first row, and how much height a page has for its rows.
const FIRST: f32 = TOP;
const PAGE: f32 = 150.;
/// A session's row, on two lines and on one.
const ROW: f32 = 42.;
const ROW_COMPACT: f32 = 30.;
/// The card of a session that waits, and what it keeps clear below it.
const CARD: f32 = 58.;
const CALL: f32 = CARD + 6.;
/// A sub-agent's line under the session that started it.
const LINE: f32 = 21.;
const LINE_COMPACT: f32 = 20.;
/// The most lines under one row. More sub-agents than this end in a count.
const SHOWN: usize = 4;
/// Where a row's words start, where its last words end, and the middle of
/// the column of lights.
const WORDS: f32 = LEFT + 52.;
const END: f32 = 428.;
const LIGHTS: f32 = 443.;
/// The line under the rows: a new task, and the next page.
const FOOT: f32 = 28.;
const DISPATCH: (f32, f32) = (LEFT - 6., 92.);
const NEXT: (f32, f32) = (LEFT + WIDE - 76., 82.);

/// Where a row sits: its page, its top, and the sub-agent lines under it.
#[derive(Clone, Copy)]
struct Slot {
    index: usize,
    page: usize,
    y: f32,
    lines: usize,
    height: f32,
}
fn at_work(kid: &&AgentChild) -> bool {
    matches!(kid.state, AgentStatus::Working | AgentStatus::Waiting)
}
/// The sub-agents a row has room for, those still at work first, and how
/// many are left over.
fn shown(s: &AgentSession, lines: usize) -> (impl Iterator<Item = &AgentChild>, usize) {
    let fit = if s.children.len() > lines {
        lines.saturating_sub(1)
    } else {
        lines
    };
    (
        s.children
            .iter()
            .filter(at_work)
            .chain(s.children.iter().filter(|kid| !at_work(kid)))
            .take(fit),
        s.children.len() - fit.min(s.children.len()),
    )
}
/// Seconds in a fixed-pitch face, so the digits hold still as they change.
fn digits(c: &Canvas, label: &str, right: f32, y: f32, ink: u32) {
    // Reuse the same DirectWrite layouts even as seconds roll over.
    c.renderer().warm_clock_digits();
    let mut x = right;
    for i in (0..label.len()).rev() {
        let digit = &label[i..i + 1];
        x -= DIGIT;
        if digit != " " {
            c.text(digit, x, y, 4096., 11., 2, ink);
        }
    }
}
const DIGIT: f32 = 6.5;

fn elapsed(seconds: u64, buf: &mut [u8; 40]) -> &str {
    let mut out = &mut buf[..];
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        write!(out, "{h}h {m:02}m {s:02}s")
    } else if m > 0 {
        write!(out, "{m}m {s:02}s")
    } else {
        write!(out, "{s}s")
    }
    .unwrap();
    let n = 40 - out.len();
    std::str::from_utf8(&buf[..n]).unwrap()
}
fn tally<'a>(count: usize, label: &str, buf: &'a mut [u8; 32]) -> &'a str {
    let mut out = &mut buf[..];
    write!(out, "{count} {label}").unwrap();
    let n = 32 - out.len();
    std::str::from_utf8(&buf[..n]).unwrap()
}
/// What a click on a row does, in two parts so the name of an app stays its
/// own.
fn opening(s: &AgentSession) -> (&'static str, &str) {
    match (s.observed(), s.state) {
        (true, AgentStatus::Waiting) => ("", "Answer in T3"),
        (true, _) => ("", "Open thread"),
        _ => ("Focus", s.host_name()),
    }
}
/// A state's colour as a word, before it is carried to what the sheet needs.
fn tone(c: &Canvas, state: AgentStatus, hue: u32) -> u32 {
    match (state, c.is_pale()) {
        (AgentStatus::Working, _) => hue,
        (AgentStatus::Waiting, true) => 0x87500b,
        (AgentStatus::Waiting, false) => 0xffc56b,
        (AgentStatus::Completed, true) => 0x076449,
        (AgentStatus::Completed, false) => 0x64e2bb,
        (AgentStatus::Error, true) => 0x9c1b3a,
        (AgentStatus::Error, false) => 0xff839b,
    }
}
impl Agents {
    /// Both Notches use the host mark for T3 Code and Orca sessions.
    pub fn brand(s: &AgentSession) -> Brand {
        match s.host {
            AgentHost::T3Code => Brand::T3Code,
            AgentHost::Orca => Brand::Orca,
            _ => s.harness.into(),
        }
    }
    pub fn badge_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|s| s.badge(self.now))
            .map(|s| {
                (s.agent_count(AgentStatus::Working) + s.agent_count(AgentStatus::Waiting)).max(1)
            })
            .sum()
    }
    fn count(&self, state: AgentStatus) -> usize {
        self.rows.iter().map(|s| s.agent_count(state)).sum()
    }
    /// The first session, when it waits: it gets the card. With one line to a
    /// session it keeps to its line, as the user asked.
    fn calls(&self, index: usize) -> bool {
        index == 0
            && !self.compact
            && self
                .rows
                .first()
                .is_some_and(|s| s.state == AgentStatus::Waiting)
    }
    /// The height of a session's row, and of a sub-agent's line under it.
    fn row(&self, index: usize) -> f32 {
        if self.calls(index) {
            CALL
        } else if self.compact {
            ROW_COMPACT
        } else {
            ROW
        }
    }
    fn line(&self) -> f32 {
        if self.compact {
            LINE_COMPACT
        } else {
            LINE
        }
    }
    /// Rows fill a page from the top. A row whose sub-agents do not all fit
    /// keeps the lines there is room for, when that is at least two, and
    /// otherwise starts the next page.
    fn layout(&self) -> impl Iterator<Item = Slot> + '_ {
        let (mut page, mut used) = (0, 0.);
        let line = self.line();
        self.rows.iter().enumerate().map(move |(index, s)| {
            let row = self.row(index);
            let mut lines = s.children.len().min(SHOWN);
            let room = ((PAGE - row - used) / line + 0.01).floor();
            if (lines as f32) > room {
                if lines > 0 && room >= 2. {
                    lines = room as usize
                } else {
                    page += 1;
                    used = 0.;
                }
            }
            let height = row + line * lines as f32;
            let slot = Slot {
                index,
                page,
                y: FIRST + used,
                lines,
                height,
            };
            used += height;
            slot
        })
    }
    pub fn pages(&self) -> usize {
        self.layout().last().map_or(1, |slot| slot.page + 1)
    }
    /// The top of the line under the rows. The fullest page sets it, so the
    /// way on does not move as the pages turn.
    pub(super) fn foot(&self) -> f32 {
        if let Some(a) = &self.approval {
            return FIRST + a.height() - FOOT;
        }
        if self.rows.is_empty() {
            return FIRST + 76.;
        }
        let deep = self.layout().map(|slot| slot.y + slot.height);
        deep.fold(FIRST, f32::max) + 4.
    }
    /// Seat the rows on show. A row that arrives while the tab is open
    /// rises into place, a turned page slides in from the side, and a row
    /// whose slot moved glides to it. The tab's own opening seats every row
    /// at once, since the whole tab fades in then. Returns whether any row
    /// is still on its way.
    pub(super) fn settle(&mut self, dt: f32, instant: bool) -> bool {
        let (opened, turned) = match self.seated {
            None => (true, false),
            Some(page) => (false, page != self.page),
        };
        self.seated = Some(self.page);
        let (old, mut next, mut moving) = (self.seats, [Seat::default(); SEATS], false);
        for (n, slot) in self
            .layout()
            .filter(|slot| slot.page == self.page)
            .take(SEATS)
            .enumerate()
        {
            let key = key(&self.rows[slot.index], slot.index);
            let mut seat = match old.iter().find(|seat| seat.key == key) {
                Some(seat) if !turned => *seat,
                _ => Seat {
                    key,
                    age: if opened { 1. } else { 0. },
                    from: if turned { (14., 0.) } else { (0., 7.) },
                    y: slot.y,
                },
            };
            if instant {
                seat.age = 1.;
                seat.y = slot.y
            } else {
                seat.age = (seat.age + dt / 0.24).min(1.);
                seat.y += (slot.y - seat.y) * (1. - (-dt * 17.).exp());
                if (slot.y - seat.y).abs() < 0.2 {
                    seat.y = slot.y
                }
            }
            moving |= seat.age < 1. || seat.y != slot.y;
            next[n] = seat
        }
        self.seats = next;
        moving
    }
    /// The tab is not on show. Its rows are seated afresh when it next is.
    pub(super) fn unseat(&mut self) {
        self.seated = None
    }
    /// How to draw a row: its opacity and its offset from its slot.
    fn seat(&self, slot: Slot) -> (f32, f32, f32) {
        let key = key(&self.rows[slot.index], slot.index);
        let Some(seat) = self.seats.iter().find(|seat| seat.key == key) else {
            return (1., 0., 0.);
        };
        // Fast at first, then settling.
        let left = (1. - seat.age).powi(3);
        (
            1. - left,
            seat.from.0 * left,
            seat.from.1 * left + seat.y - slot.y,
        )
    }
    fn visible(&self) -> impl Iterator<Item = (Slot, &AgentSession)> {
        self.layout()
            .filter(|slot| slot.page == self.page)
            .map(|slot| (slot, &self.rows[slot.index]))
    }
    pub(super) fn visible_states(&self) -> (bool, bool, bool) {
        if self.approval.is_some() {
            return (false, false, false);
        }
        let (mut working, mut waiting, mut completed) = (false, false, false);
        let mut mark = |state: AgentStatus| match state {
            AgentStatus::Working => working = true,
            AgentStatus::Waiting => waiting = true,
            AgentStatus::Completed => completed = true,
            AgentStatus::Error => {}
        };
        for (slot, row) in self.visible() {
            if let Some(state) = row.main_signal() {
                mark(state);
            }
            if slot.lines > 0 {
                for kid in shown(row, slot.lines).0 {
                    mark(kid.state);
                }
            }
        }
        (working, waiting, completed)
    }
    pub(super) fn moving(&self, ear: Option<AgentStatus>) -> bool {
        let active = |state: AgentStatus| match state {
            AgentStatus::Waiting => self.style != AgentAttentionStyle::Quiet,
            AgentStatus::Working => true,
            AgentStatus::Completed => self.time < 0.78,
            AgentStatus::Error => false,
        };
        if let Some(state) = ear {
            active(state)
        } else {
            self.visible().any(|(slot, s)| {
                s.main_signal().is_some_and(active)
                    || (slot.lines > 0 && shown(s, slot.lines).0.any(|kid| active(kid.state)))
            })
        }
    }
    /// The two answers to a request, the one that denies it first.
    fn answers(&self, slot: &Slot) -> [Box4; 2] {
        let (no, yes, h, right) = if self.calls(slot.index) {
            (62., 88., 30., LEFT + WIDE - 12.)
        } else if self.compact {
            (50., 74., 24., LEFT + WIDE - 4.)
        } else {
            (52., 76., 26., LEFT + WIDE - 4.)
        };
        let tall = if self.calls(slot.index) {
            CARD
        } else {
            self.row(slot.index)
        };
        let top = slot.y + (tall - h) / 2.;
        let left = right - yes;
        [(left - 8. - no, top, no, h), (left, top, yes, h)]
    }
    pub(super) fn control(&self, x: f32, y: f32) -> Option<Control> {
        if let Some(a) = &self.approval {
            return a.hit(x - LEFT, y - FIRST).map(Control::Review);
        }
        let foot = self.foot();
        let key = |(l, w): (f32, f32)| within((l, foot, w, FOOT), x, y);
        if key(DISPATCH) {
            return Some(Control::Dispatch);
        }
        if self.pages() > 1 && key(NEXT) {
            return Some(Control::AgentPage);
        }
        if !(LEFT..LEFT + WIDE).contains(&x) {
            return None;
        }
        // A sub-agent's line opens the session that started it.
        let (slot, row) = self
            .visible()
            .find(|(slot, _)| (slot.y..slot.y + slot.height).contains(&y))?;
        if row.request().is_some() {
            let answers = self.answers(&slot);
            if let Some(i) = answers.iter().position(|b| within(*b, x, y)) {
                return Some(Control::Decision(slot.index, i == 1));
            }
        }
        Some(Control::FocusAgent(slot.index))
    }
}
impl Island {
    pub(super) fn agent_identity(&self, c: &Canvas, s: &AgentSession, point: f32, size: f32) {
        let n = self.agents.badge_count();
        if n <= 1 {
            return c.brand(Agents::brand(s), point - size / 2., 12. - size / 2., size);
        }
        let mut buf = [0u8; 3];
        let count = if n > 99 {
            "99+"
        } else {
            let mut out = &mut buf[..];
            let _ = write!(out, "{n}");
            let len = 3 - out.len();
            std::str::from_utf8(&buf[..len]).unwrap_or("")
        };
        let done = self
            .agents
            .rows
            .iter()
            .any(|s| s.state == AgentStatus::Completed && s.badge(self.agents.now));
        let ink = if done && self.agents.style != AgentAttentionStyle::Quiet {
            tone(c, AgentStatus::Completed, self.hue)
        } else {
            self.hue
        };
        c.fill(point - 12., 2.5, 24., 19., c.pill(19.), ink, 0.16);
        c.ring(point - 12., 2.5, 24., 19., c.pill(19.), ink, 0.35, c.px);
        let size = if n > 99 { 9.5 } else { 12. };
        c.text_center(count, point - 12., 12., 24., size, 1, WHITE);
    }
    pub fn agent_ear(&self) -> Option<&AgentSession> {
        let a = &self.agents;
        if a.paused || a.priority == AgentEarPriority::Off {
            return None;
        }
        a.rows.iter().find(|s| {
            s.badge(a.now)
                && (a.priority == AgentEarPriority::AlwaysShow
                    || s.state == AgentStatus::Waiting
                    || !self.playing)
        })
    }
    pub(super) fn agent_emblem(&self, c: &Canvas, state: AgentStatus, x: f32, y: f32, w: f32) {
        if self.signal.enabled {
            // The tile takes the emblem's place about the same centre and
            // moves only when the emblem would: on the agents' clock, which
            // stops when no row is active. A quiet wait holds still, a
            // finished row lands once, and an error does not move.
            let t = self.agents.time * self.speed;
            let time = match state {
                AgentStatus::Waiting => self.attention_time(t),
                AgentStatus::Working => self.signal_time(t),
                AgentStatus::Completed => self.signal_time(self.agents.time).filter(|t| *t < 0.78),
                AgentStatus::Error => None,
            };
            let size = w.max(18.);
            let inset = (size - w) / 2.;
            c.signal(
                x - inset,
                y - inset,
                size,
                Signal::agent(state),
                time,
                0.,
                self.signal,
            );
            return;
        }
        c.emblem(
            state,
            x,
            y,
            w,
            (self.micro && !self.reduced).then_some(self.agents.time),
            self.agents.style == AgentAttentionStyle::Quiet,
        )
    }
    /// A row's light, in the column at the end of the rows.
    fn agent_light(&self, c: &Canvas, state: AgentStatus, mid: f32, size: f32) {
        self.agent_emblem(c, state, LIGHTS - size / 2., mid - size / 2., size)
    }
    /// What a session is doing, in a word or two, and the colour of it. The
    /// step it is on, when that is known, says more than the word for the
    /// state its light already shows.
    fn agent_word<'a>(&self, c: &Canvas, s: &'a AgentSession) -> (&'a str, u32) {
        let Some(state) = s.main_signal() else {
            return ("Waiting", self.word(c, DIM));
        };
        let word = match state {
            AgentStatus::Working if !s.activity.is_empty() => s.activity.as_str(),
            AgentStatus::Working => "Working",
            // A request names what the row's two buttons answer.
            AgentStatus::Waiting if s.request().is_some() => "Needs approval",
            AgentStatus::Waiting => "Waiting",
            AgentStatus::Completed => "Completed",
            AgentStatus::Error => "Error",
        };
        (word, self.word(c, tone(c, state, self.hue)))
    }
    /// Where a thread works: its project folder, its worktree when it has
    /// one, then the model. A delegated thread whose parent has no row names
    /// that parent in place of the folder, behind the mark sub-agents carry.
    fn agent_place(
        &self,
        c: &Canvas,
        s: &AgentSession,
        (x, mid, max): (f32, f32, f32),
        quiet: u32,
    ) {
        let end = x + max;
        let name = if s.parent_title.is_empty() {
            c.glyph(Glyph::Folder, x, mid - 6., 12., quiet);
            s.project_name()
        } else {
            c.line(x + 3., mid - 5.5, x + 3., mid + 0.5, 1.25, quiet, 0.85);
            c.line(x + 3., mid + 0.5, x + 10.5, mid + 0.5, 1.25, quiet, 0.85);
            &s.parent_title
        };
        let mut x = x + 17.;
        // The model keeps room when the names run long. One line to a
        // session has no such room, so there the folder comes first.
        let reserve = if s.model.is_empty() || self.agents.compact || max < 200. {
            0.
        } else {
            92.
        };
        let piece = |text: &str, x: f32| {
            let w = c.measure(text, 11.5, 0).min((end - x - reserve).max(0.));
            if w >= 12. {
                c.text(text, x, mid, w + 1., 11.5, 0, quiet);
                w
            } else {
                0.
            }
        };
        x += piece(name, x);
        if s.parent_title.is_empty() && !s.worktree.is_empty() && end - x - reserve > 30. {
            c.text("/", x + 4., mid, 8., 11.5, 0, quiet);
            x += 12. + piece(&s.worktree, x + 12.);
        }
        if s.model.is_empty() || end - x < 44. {
            return;
        }
        c.text(&s.model, x + 12., mid, end - x - 12., 11.5, 0, quiet)
    }
    /// The words for what a click on a row does, ending at `right`.
    fn agent_opening(&self, c: &Canvas, s: &AgentSession, right: f32, mid: f32) {
        let (verb, name) = opening(s);
        let wide = c.measure(name, 11.5, 1);
        c.text(name, right - wide, mid, wide + 2., 11.5, 1, WHITE);
        if !verb.is_empty() {
            let own = c.measure(verb, 11.5, 1);
            c.text(verb, right - wide - 4. - own, mid, own + 2., 11.5, 1, WHITE)
        }
    }
    fn opening_width(c: &Canvas, s: &AgentSession) -> f32 {
        let (verb, name) = opening(s);
        let verb = if verb.is_empty() {
            0.
        } else {
            c.measure(verb, 11.5, 1) + 4.
        };
        verb + c.measure(name, 11.5, 1)
    }
    /// The sub-agents of a row, hung from its mark on a thin rail so they
    /// read as part of that session and never as sessions of their own.
    fn agent_children(&self, c: &Canvas, p: Palette, s: &AgentSession, top: f32, lines: usize) {
        if lines == 0 {
            return;
        }
        let a = &self.agents;
        let quiet = p.secondary_ink();
        let rail = LEFT + if a.compact { 18. } else { 23. };
        let line = a.line();
        let middle = |n: usize| top + line * (n as f32 + 0.5) - 3.;
        let hair = c.px.max(1.);
        c.line(rail, top - 5., rail, middle(lines - 1), hair, WHITE, 0.22);
        let branch = |mid: f32| c.line(rail, mid, rail + 14., mid, hair, WHITE, 0.22);
        let (kids, more) = shown(s, lines);
        let mut n = 0;
        for kid in kids {
            let mid = middle(n);
            n += 1;
            branch(mid);
            self.agent_light(c, kid.state, mid, 12.);
            let word = |name| (name, self.word(c, tone(c, kid.state, self.hue)));
            let mut buf = [0; 40];
            let wide = match kid.state {
                AgentStatus::Working => {
                    let time = elapsed(a.now.saturating_sub(kid.started_at), &mut buf);
                    digits(c, time, END, mid, quiet);
                    time.len() as f32 * DIGIT
                }
                state => {
                    let (label, ink) = word(match state {
                        AgentStatus::Waiting => "Waiting",
                        AgentStatus::Completed => "Done",
                        _ => "Failed",
                    });
                    c.text_right(label, END - 70., mid, 70., 11., 1, ink);
                    c.measure(label, 11., 1)
                }
            };
            let end = END - wide - 12.;
            let room = end - WORDS;
            let most = if kid.model.is_empty() {
                room
            } else {
                room * 0.64
            };
            let w = c.measure(&kid.title, 12., 0).min(most);
            c.text(&kid.title, WORDS, mid, w + 1., 12., 0, WHITE);
            if !kid.model.is_empty() {
                let x = WORDS + w + 9.;
                c.text(&kid.model, x, mid, end - x, 11., 0, quiet)
            }
        }
        if more > 0 {
            let mid = middle(n);
            branch(mid);
            let mut bytes = [0u8; 32];
            let mut out = &mut bytes[..];
            let _ = write!(out, "+{more} more");
            let len = 32 - out.len();
            let label = std::str::from_utf8(&bytes[..len]).unwrap_or_default();
            c.text(label, WORDS, mid, 200., 11.5, 0, quiet)
        }
    }
    /// Deny and Approve, for a session that asks.
    fn agent_answers(&self, c: &Canvas, p: Palette, slot: &Slot) {
        for (yes, bounds) in [false, true].into_iter().zip(self.agents.answers(slot)) {
            let k = Control::Decision(slot.index, yes);
            self.button(c, k, bounds, c.pill(bounds.3), || {
                let label = if yes { "Approve" } else { "Deny" };
                self.answer(c, p, bounds, label, yes, self.heat(k))
            })
        }
    }
    /// The session that waits: who asks, for what, and the answers. It is
    /// the one card on the page.
    fn agent_call(&self, c: &Canvas, p: Palette, slot: &Slot, s: &AgentSession) {
        let k = Control::FocusAgent(slot.index);
        let card = (LEFT, slot.y, WIDE, CARD);
        let r = concentric(CORNER, 16.);
        self.plate(c, p, card, r, self.heat(k) * 0.6);
        if self.agents.style != AgentAttentionStyle::Quiet && !p.contrast {
            self.call_light(c, p, card, r)
        }
        let (above, below) = (slot.y + 20., slot.y + 39.);
        c.brand(Agents::brand(s), LEFT + 10., slot.y + 11., 34.);
        // Its state stands on its mark, so the whole of the line beside it
        // is for what is asked.
        self.agent_emblem(c, s.state, LEFT + 29., slot.y + 32., 18.);
        let asks = s.request().is_some();
        let end = if asks {
            let answers = self.agents.answers(slot);
            self.agent_answers(c, p, slot);
            answers[0].0 - 12.
        } else {
            let wide = Self::opening_width(c, s) + 28.;
            let bounds = (LEFT + WIDE - 12. - wide, slot.y + 14., wide, 30.);
            self.plate(c, p, bounds, c.pill(30.), self.heat(k));
            self.agent_opening(c, s, bounds.0 + wide - 14., bounds.1 + 14.5);
            bounds.0 - 12.
        };
        let quiet = p.secondary_ink();
        let room = end - WORDS;
        let wide = c.measure(s.heading(), 13.5, 1).min(room);
        c.text(s.heading(), WORDS, above, wide + 1., 13.5, 1, WHITE);
        let after = WORDS + wide + 10.;
        if end - after > 60. {
            self.agent_place(c, s, (after, above, end - after), quiet)
        }
        // What it asks for is the line to read. Without one, its state is.
        let (word, ink) = self.agent_word(c, s);
        let ask = s.pending_prompt.as_deref().unwrap_or(&s.detail);
        let line = if ask.is_empty() { word } else { ask };
        c.text(line, WORDS, below, room, 12.5, 1, ink)
    }
    /// The amber of the session that waits, thrown from its mark. It is spent
    /// before the middle of the card, and its marks stop short of the words.
    fn call_light(&self, c: &Canvas, p: Palette, (x, y, w, h): Box4, r: f32) {
        let ink = 0xffb647;
        let from = (x + 27., y + h / 2.);
        match p.style {
            InterfaceStyle::Sable => {
                let light = [(0., ink, 1.), (0.4, ink, 0.45), (1., ink, 0.)];
                let a = if c.is_pale() { 0.36 } else { 0.24 };
                c.radial(x, y, w, h, r, from, (w * 0.4, h * 1.5), &light, a)
            }
            InterfaceStyle::Dither => {
                let cell = c.grid(4.);
                let size = (((WORDS - 4. - x) / cell) as usize, (h / cell) as usize);
                c.print(x, y, size, 4., self.dither.min(1.) * 0.9, |i, j| {
                    let (u, v) = ((i as f32 + 0.5) * cell, (j as f32 + 0.5) * cell);
                    if past_corner((u, v), h, r) {
                        return render::Tone::NONE;
                    }
                    let d = (u / (WORDS - x)).hypot((y + v - from.1) / (h * 1.2));
                    render::Tone::new((1. - d).max(0.) * 0.6, ink)
                })
            }
            // Focus says it in words and with the light of the state.
            InterfaceStyle::Focus => {}
        }
    }
    /// A session on two lines: its name, and what it is doing and where. The
    /// time stands at the end, and gives way to what a click does while the
    /// pointer is there.
    fn agent_plain(&self, c: &Canvas, p: Palette, slot: &Slot, s: &AgentSession) {
        let a = &self.agents;
        let (index, y, mid) = (slot.index, slot.y, slot.y + ROW / 2.);
        let k = Control::FocusAgent(index);
        c.wash(LEFT, y + 1., WIDE, ROW - 2., 10., self.heat(k));
        c.brand(Agents::brand(s), LEFT + 8., mid - 15., 30.);
        let quiet = p.secondary_ink();
        let (above, below) = (mid - 8., mid + 8.);
        let end = if s.request().is_some() {
            let answers = a.answers(slot);
            self.agent_answers(c, p, slot);
            self.agent_emblem(c, s.state, answers[0].0 - 24., mid - 7., 14.);
            answers[0].0 - 34.
        } else {
            let signal = s.main_signal();
            if let Some(state) = signal {
                self.agent_light(c, state, mid, 15.);
            }
            let mut buf = [0; 40];
            let time = match signal {
                Some(AgentStatus::Working) => elapsed(a.now.saturating_sub(s.started_at), &mut buf),
                Some(AgentStatus::Completed) => {
                    elapsed(s.updated_at.saturating_sub(s.started_at), &mut buf)
                }
                _ => "",
            };
            // A session that waits always says where it is answered.
            let told = if s.state == AgentStatus::Waiting {
                1.
            } else {
                self.hover.amount(k).clamp(0., 1.)
            };
            if told < 1. && !time.is_empty() {
                c.fade(1. - told, || digits(c, time, END, mid, quiet))
            }
            let mut wide = time.len() as f32 * DIGIT;
            if told > 0. {
                wide = wide.max(Self::opening_width(c, s));
                c.fade(told, || self.agent_opening(c, s, END, mid))
            }
            END - wide - 14.
        };
        let room = end - WORDS;
        c.text(s.heading(), WORDS, above, room, 13., 1, WHITE);
        let (word, ink) = self.agent_word(c, s);
        let wide = c.measure(word, 11.5, 1).min(room.min(176.));
        c.text(word, WORDS, below, wide + 1., 11.5, 1, ink);
        let x = WORDS + wide + 10.;
        if end - x < 44. {
            return;
        }
        if s.state == AgentStatus::Error && !s.detail.is_empty() {
            c.text(&s.detail, x, below, end - x, 11.5, 0, quiet)
        } else {
            self.agent_place(c, s, (x, below, end - x), quiet)
        }
    }
    /// A session on one line: its mark and title, where it works, then its
    /// state with the step it is on, and the time. A request keeps its two
    /// buttons. The whole line opens the session.
    fn agent_line(&self, c: &Canvas, p: Palette, slot: &Slot, s: &AgentSession) {
        let a = &self.agents;
        let (y, mid) = (slot.y, slot.y + ROW_COMPACT / 2.);
        let k = Control::FocusAgent(slot.index);
        c.wash(LEFT, y + 1., WIDE, ROW_COMPACT - 2., 8., self.heat(k));
        c.brand(Agents::brand(s), LEFT + 7., mid - 11., 22.);
        let quiet = p.secondary_ink();
        let left = LEFT + 40.;
        let asks = s.request().is_some();
        // Where the state starts. A request has its buttons there instead.
        let state = if asks { 299. } else { 296. };
        let wide = c.measure(s.heading(), 12.5, 1).min(130.);
        c.text(s.heading(), left, mid, wide + 1., 12.5, 1, WHITE);
        let x = left + wide + 10.;
        if state - 10. - x > 44. && s.state != AgentStatus::Error {
            self.agent_place(c, s, (x, mid, state - 10. - x), quiet)
        }
        if asks {
            self.agent_emblem(c, s.state, state, mid - 7., 14.);
            return self.agent_answers(c, p, slot);
        }
        let signal = s.main_signal();
        if let Some(state) = signal {
            self.agent_light(c, state, mid, 14.);
        }
        let (word, ink) = self.agent_word(c, s);
        if signal != Some(AgentStatus::Working) {
            return c.text(word, state, mid, END - state, 11.5, 1, ink);
        }
        let mut buf = [0; 40];
        let time = elapsed(a.now.saturating_sub(s.started_at), &mut buf);
        let beside = END - state - time.len() as f32 * DIGIT - 8.;
        // A step that fits sits beside the time. A longer one takes the
        // time's room, and the time comes back under the pointer.
        let timed = if c.measure(word, 11.5, 1) > beside {
            self.hover.amount(k).clamp(0., 1.)
        } else {
            1.
        };
        if timed < 1. {
            c.fade(1. - timed, || {
                c.text(word, state, mid, END - state, 11.5, 1, ink)
            })
        }
        if timed > 0. {
            c.fade(timed, || {
                c.text(word, state, mid, beside, 11.5, 1, ink);
                digits(c, time, END, mid, quiet)
            })
        }
    }
    pub(super) fn agent_rows(&self, c: &Canvas, p: Palette) {
        let a = &self.agents;
        if let Some(review) = &a.approval {
            review.draw(c, p, LEFT, FIRST);
            for (action, (x, y, w, h)) in review.buttons() {
                let k = Control::Review(action);
                let bounds = (LEFT + x, FIRST + y, w, h);
                c.fade(review.opacity(action), || {
                    self.button(c, k, bounds, c.pill(h), || {
                        self.answer(
                            c,
                            p,
                            bounds,
                            action.label(),
                            action == Review::Cancel,
                            self.heat(k),
                        )
                    })
                });
            }
            return;
        }
        if a.rows.is_empty() {
            let (title, hint) = if a.paused {
                (
                    "Monitoring is paused",
                    "Turn monitoring on in Settings to follow tasks.",
                )
            } else {
                (
                    "No active agents",
                    "Dispatch a task or enable live hooks in Settings.",
                )
            };
            c.text_center(title, LEFT, TOP + 24., WIDE, 14., 1, WHITE);
            c.text_center(hint, LEFT, TOP + 46., WIDE, 12., 0, p.secondary_ink())
        }
        for (slot, s) in a.visible() {
            // A seated row is drawn as it stands. One on its way is drawn
            // through its own fade and offset, sub-agents and all.
            let (alpha, dx, dy) = a.seat(slot);
            let row = || self.agent_row(c, p, &slot, s);
            if alpha >= 1. && dx == 0. && dy == 0. {
                row()
            } else {
                c.fade(alpha, || c.local(dx, dy, 1., row))
            }
        }
        self.agent_foot(c, p)
    }
    fn agent_row(&self, c: &Canvas, p: Palette, slot: &Slot, s: &AgentSession) {
        let a = &self.agents;
        let top = slot.y + a.row(slot.index);
        self.agent_children(c, p, s, top, slot.lines);
        if a.calls(slot.index) {
            self.agent_call(c, p, slot, s)
        } else if a.compact {
            self.agent_line(c, p, slot, s)
        } else {
            self.agent_plain(c, p, slot, s)
        }
    }
    /// How many wait and how many work, on the hardware beside the signs.
    pub(super) fn agent_tally(&self, c: &Canvas, right: f32, mid: f32) {
        let mut right = right;
        for (state, label, ink) in [
            (AgentStatus::Working, "working", DIM),
            (AgentStatus::Waiting, "waiting", 0xffc56b),
        ] {
            let count = self.agents.count(state);
            if count > 0 {
                let mut words = [0; 32];
                let words = tally(count, label, &mut words);
                let wide = c.measure(words, 11.5, 1);
                c.text(words, right - wide, mid, wide + 2., 11.5, 1, ink);
                right -= wide + 12.
            }
        }
    }
    fn agent_foot(&self, c: &Canvas, p: Palette) {
        let a = &self.agents;
        let quiet = p.secondary_ink();
        let (top, mid) = (a.foot(), a.foot() + FOOT / 2.);
        let round = c.pill(FOOT).min(10.);
        let (x, w) = DISPATCH;
        let k = Control::Dispatch;
        self.button(c, k, (x, top, w, FOOT), round, || {
            let ink = mix(quiet, WHITE, self.hover.amount(k));
            c.glyph(Glyph::Plus, x + 6., mid - 7.5, 15., ink);
            c.text("Dispatch", x + 28., mid - 0.5, w - 30., 12., 1, ink)
        });
        let pages = a.pages();
        if pages > 1 {
            let (x, w) = NEXT;
            let k = Control::AgentPage;
            self.button(c, k, (x, top, w, FOOT), round, || {
                let ink = mix(quiet, WHITE, self.hover.amount(k));
                let mut bytes = [0u8; 48];
                let mut out = &mut bytes[..];
                let _ = write!(out, "{} / {}", a.page + 1, pages);
                let len = 48 - out.len();
                let page = std::str::from_utf8(&bytes[..len]).unwrap_or("Next");
                c.text_right(page, x, mid - 0.5, w - 26., 12., 1 | TABULAR, ink);
                c.glyph(Glyph::Right, x + w - 21., mid - 7., 14., ink)
            })
        }
    }
}
#[test]
fn elapsed_rollovers_and_arbitration() {
    let mut list = Agents {
        rows: Arc::from([
            AgentSession {
                state: AgentStatus::Waiting,
                ..Default::default()
            },
            AgentSession::default(),
            AgentSession {
                state: AgentStatus::Completed,
                updated_at: 10,
                ..Default::default()
            },
            AgentSession::default(),
        ]),
        now: 15,
        ..Default::default()
    };
    assert_eq!(list.badge_count(), 4);
    list.now = 16;
    assert_eq!(list.badge_count(), 3);
    let line = list.foot() + FOOT / 2.;
    assert_eq!(list.control(NEXT.0 + 20., line), Some(Control::AgentPage));
    assert_eq!(
        list.control(DISPATCH.0 + 20., line),
        Some(Control::Dispatch)
    );
    list.page = 1;
    assert_eq!(
        list.control(130., FIRST + 14.),
        Some(Control::FocusAgent(3))
    );
    assert_eq!(list.control(130., FIRST + 60.), None);
    // The way on stays where it was.
    assert_eq!(list.foot() + FOOT / 2., line);
    // Completed sub-agents take half rows without adding to the badge.
    let kid = |state| AgentChild {
        state,
        ..Default::default()
    };
    let with = |n: usize| AgentSession {
        children: vec![kid(AgentStatus::Completed); n],
        ..Default::default()
    };
    let mut list = Agents {
        rows: Arc::from([with(0), with(4), with(1), with(0), with(9)]),
        ..Default::default()
    };
    let slots: Vec<_> = list
        .layout()
        .map(|s| (s.page, s.y - FIRST, s.lines))
        .collect();
    // The second row keeps three of its four lines to stay on the page.
    assert_eq!(
        slots,
        [
            (0, 0., 0),
            (0, ROW, 3),
            (1, 0., 1),
            (1, ROW + LINE, 0),
            (2, 0., 4)
        ]
    );
    assert_eq!((list.pages(), list.badge_count()), (3, 5));
    assert_eq!(
        list.control(130., FIRST + 2. * ROW + LINE),
        Some(Control::FocusAgent(1))
    );
    list.page = 2;
    let mut busy = with(9);
    busy.children[7].state = AgentStatus::Working;
    let (first, more) = shown(&busy, 4);
    assert_eq!(first.map(|k| k.state).next(), Some(AgentStatus::Working));
    assert_eq!(more, 6);
    assert_eq!(shown(&with(4), 4).1, 0);
    for (sec, label) in [
        (0, "0s"),
        (48, "48s"),
        (60, "1m 00s"),
        (82, "1m 22s"),
        (3600, "1h 00m 00s"),
        (3661, "1h 01m 01s"),
    ] {
        assert_eq!(elapsed(sec, &mut [0; 40]), label)
    }
    let mut i = Island {
        playing: true,
        ..Default::default()
    };
    i.agents.rows = Arc::from([AgentSession::default()]);
    assert!(i.agent_ear().is_none());
    i.agents.priority = AgentEarPriority::AlwaysShow;
    assert!(i.agent_ear().is_some());
    i.agents.priority = AgentEarPriority::Off;
    assert!(i.agent_ear().is_none());
    i.agents.priority = AgentEarPriority::AttentionFirst;
    i.playing = false;
    assert!(i.agent_ear().is_some());
    i.playing = true;
    i.agents.rows = Arc::from([AgentSession {
        state: AgentStatus::Waiting,
        approval_id: Some("check".into()),
        ..Default::default()
    }]);
    assert!(i.agent_ear().is_some());
}

/// A session that asks stands first in a card of its own. Its answers are in
/// reach in every layout, and big enough for a hand.
#[test]
fn a_request_has_its_answers_in_reach() {
    let asks = AgentSession {
        state: AgentStatus::Waiting,
        approval_id: Some("check".into()),
        ..Default::default()
    };
    let mut a = Agents {
        rows: Arc::from([asks.clone(), asks, AgentSession::default()]),
        ..Default::default()
    };
    for compact in [false, true] {
        a.compact = compact;
        assert_eq!(a.pages(), 1);
        assert_eq!(a.calls(0), !compact);
        assert!(!a.calls(1));
        for slot in a.layout().take(2).collect::<Vec<_>>() {
            for (yes, b) in [false, true].into_iter().zip(a.answers(&slot)) {
                assert!(b.2 >= 24. && b.3 >= 24.);
                assert_eq!(
                    a.control(b.0 + b.2 / 2., b.1 + b.3 / 2.),
                    Some(Control::Decision(slot.index, yes))
                );
                // Beside an answer the row itself is met.
                assert_eq!(
                    a.control(200., b.1 + b.3 / 2.),
                    Some(Control::FocusAgent(slot.index))
                );
            }
        }
    }
}

#[test]
fn rows_ease_in_glide_to_their_slots_and_slide_with_the_page() {
    let row = |id: &str| AgentSession {
        id: id.into(),
        ..Default::default()
    };
    let slot = |a: &Agents, n: usize| a.layout().nth(n).unwrap();
    let rest = |a: &mut Agents| {
        for _ in 0..90 {
            a.settle(1. / 60., false);
        }
        assert!(!a.settle(1. / 60., false));
    };
    let mut a = Agents {
        rows: [row("a"), row("b")].into(),
        ..Default::default()
    };
    // The tab's own opening seats every row at once.
    assert!(!a.settle(1. / 60., false));
    assert_eq!(a.seat(slot(&a, 0)), (1., 0., 0.));
    // A row that arrives while the tab is open rises in. The others hold.
    a.rows = [row("a"), row("b"), row("c")].into();
    assert!(a.settle(1. / 60., false));
    assert_eq!(a.seat(slot(&a, 1)), (1., 0., 0.));
    let (alpha, dx, dy) = a.seat(slot(&a, 2));
    assert!(alpha > 0. && alpha < 1. && dx == 0. && dy > 0. && dy < 7.);
    rest(&mut a);
    assert_eq!(a.seat(slot(&a, 2)), (1., 0., 0.));
    // The first row leaves. Those under it glide up from where they were.
    a.rows = [row("b"), row("c")].into();
    assert!(a.settle(1. / 60., false));
    let (alpha, dx, dy) = a.seat(slot(&a, 0));
    assert!(alpha == 1. && dx == 0. && dy > 0. && dy < ROW, "{dy}");
    rest(&mut a);
    assert_eq!(a.seat(slot(&a, 1)), (1., 0., 0.));
    // A turned page slides in from the side.
    a.rows = (0..5).map(|_| AgentSession::default()).collect();
    rest(&mut a);
    a.page = 1;
    assert!(a.settle(1. / 60., false));
    let (alpha, dx, dy) = a.seat(slot(&a, 3));
    assert!(alpha < 1. && dx > 0. && dx < 14. && dy == 0.);
    // Reduced motion, and fades turned off, seat every row at once.
    a.page = 0;
    assert!(!a.settle(1. / 60., true));
    assert_eq!(a.seat(slot(&a, 0)), (1., 0., 0.));
    // So does coming back to the tab.
    a.unseat();
    a.rows = [row("z")].into();
    assert!(!a.settle(1. / 60., false));
    assert_eq!(a.seat(slot(&a, 0)), (1., 0., 0.));
}

#[test]
fn one_line_to_a_session_fits_five_on_a_page() {
    let mut a = Agents {
        rows: (0..7)
            .map(|n| AgentSession {
                state: AgentStatus::Waiting,
                approval_id: (n == 4).then(|| "check".into()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    assert_eq!(a.pages(), 3);
    a.compact = true;
    assert_eq!(a.pages(), 2);
    let on = |a: &Agents, page| a.layout().filter(|slot| slot.page == page).count();
    assert_eq!((on(&a, 0), on(&a, 1)), (5, 2));
    // Each row answers the pointer over its own line, the fifth included.
    let fifth = FIRST + 4. * 30. + 15.;
    assert_eq!(a.control(200., fifth), Some(Control::FocusAgent(4)));
    assert_eq!(a.control(420., fifth), Some(Control::Decision(4, true)));
    assert_eq!(a.control(345., fifth), Some(Control::Decision(4, false)));
    assert_eq!(a.control(200., FIRST + 15.), Some(Control::FocusAgent(0)));
    // Sub-agents take lines from the same page, so fewer sessions fit.
    a.rows = (0..5)
        .map(|n| AgentSession {
            children: if n == 0 {
                vec![AgentChild::default(); 3]
            } else {
                vec![]
            },
            ..Default::default()
        })
        .collect();
    assert_eq!((on(&a, 0), on(&a, 1)), (3, 2));
}

#[test]
fn session_brand_uses_only_the_reported_host() {
    let mut session = AgentSession {
        host: AgentHost::Orca,
        harness: AgentHarness::Codex,
        title: "Orca".into(),
        ..Default::default()
    };
    assert_eq!(Agents::brand(&session), Brand::Orca);
    session.host = AgentHost::T3Code;
    assert_eq!(Agents::brand(&session), Brand::T3Code);
    session.host = AgentHost::DesktopApp;
    assert_eq!(Agents::brand(&session), Brand::Codex);
}

#[test]
fn passive_parent_leaves_counts_and_motion_to_its_children() {
    for compact in [false, true] {
        let mut list = Agents {
            compact,
            rows: Arc::from([AgentSession {
                state: AgentStatus::Working,
                main_state: Some(AgentStatus::Completed),
                children: vec![AgentChild::default(); 2],
                ..Default::default()
            }]),
            ..Default::default()
        };
        assert_eq!(list.rows[0].main_signal(), None);
        assert_eq!(list.count(AgentStatus::Working), 2);
        assert_eq!(list.count(AgentStatus::Waiting), 0);
        assert_eq!(list.badge_count(), 2);
        assert!(!list.calls(0));
        assert_eq!(list.visible_states(), (true, false, false));
        assert!(list.moving(None));

        Arc::make_mut(&mut list.rows)[0].main_state = Some(AgentStatus::Working);
        assert_eq!(list.count(AgentStatus::Working), 3);
        assert_eq!(list.badge_count(), 3);
        Arc::make_mut(&mut list.rows)[0].main_state = Some(AgentStatus::Error);
        assert_eq!(list.rows[0].main_signal(), Some(AgentStatus::Error));
        assert_eq!(list.count(AgentStatus::Working), 2);

        let row = &mut Arc::make_mut(&mut list.rows)[0];
        row.state = AgentStatus::Waiting;
        row.children[0].state = AgentStatus::Waiting;
        assert_eq!(row.main_signal(), Some(AgentStatus::Waiting));
        assert_eq!(row.agent_count(AgentStatus::Working), 1);
        assert_eq!(row.agent_count(AgentStatus::Waiting), 1);
        row.attention_key = "also-main".into();
        assert_eq!(row.agent_count(AgentStatus::Waiting), 2);
        assert_eq!(list.calls(0), !compact);
    }
}

#[test]
fn top_notch_customizations_and_subagent_motion() {
    // Subagent-only working session (main orchestrator Completed) drives ear and motion.
    let subagent_only = AgentSession {
        id: "t3:main".into(),
        title: "Orchestrator".into(),
        state: AgentStatus::Working,
        main_state: Some(AgentStatus::Completed),
        started_at: 100,
        updated_at: 105,
        children: vec![AgentChild {
            id: "t3:sub1".into(),
            title: "Audit helper".into(),
            state: AgentStatus::Working,
            started_at: 100,
            updated_at: 105,
            ..Default::default()
        }],
        ..Default::default()
    };
    for style in [
        NotchStyle::HardwareNotch,
        NotchStyle::FloatingPill,
        NotchStyle::MinimalHairline,
    ] {
        for mode in [SignalMode::Matrix, SignalMode::Still, SignalMode::Classic] {
            for attention in [AgentAttentionStyle::SoftTint, AgentAttentionStyle::Quiet] {
                for priority in [
                    AgentEarPriority::AttentionFirst,
                    AgentEarPriority::AlwaysShow,
                    AgentEarPriority::Off,
                ] {
                    let prefs = Preferences {
                        signal_mode: mode,
                        ..Default::default()
                    };
                    let mut i = Island {
                        state: State::Rest,
                        style,
                        animate: true,
                        signal: SignalStyle::from_prefs(&prefs, VIOLET),
                        ..Default::default()
                    };
                    i.agents.priority = priority;
                    i.agents.style = attention;
                    i.agents.now = 105;
                    i.agents.rows = Arc::from([subagent_only.clone()]);
                    let expected_ear = if priority == AgentEarPriority::Off {
                        None
                    } else {
                        Some(AgentStatus::Working)
                    };
                    assert_eq!(
                        i.agent_ear().map(|s| s.state),
                        expected_ear,
                        "{style:?} {mode:?} {attention:?} {priority:?}"
                    );
                    // Settle springs first so update() reports pure status-light motion.
                    i.update(1., true);
                    let moving = i.update(1. / 60., false);
                    let expect_moving = expected_ear.is_some() && mode != SignalMode::Still;
                    assert_eq!(
                        moving, expect_moving,
                        "rest motion {style:?} {mode:?} {attention:?} {priority:?}"
                    );
                    // Reduced motion or disabled icon animations hold lights still.
                    assert!(!i.update(1. / 60., true));
                    i.micro = false;
                    assert!(!i.update(1. / 60., false));
                }
            }
        }
    }
    // Completed row keeps ear for 6s badge window, flashes < 0.78s, then settles and expires.
    let mut i = Island {
        state: State::Rest,
        animate: true,
        signal: SignalStyle::from_prefs(&Preferences::default(), VIOLET),
        ..Default::default()
    };
    i.agents.now = 200;
    i.agents.time = 0.1;
    i.agents.rows = Arc::from([AgentSession {
        state: AgentStatus::Completed,
        updated_at: 199,
        ..Default::default()
    }]);
    assert_eq!(i.agent_ear().map(|s| s.state), Some(AgentStatus::Completed));
    assert!(i.agents.moving(i.agent_ear().map(|s| s.state)));
    i.agents.time = 1.0;
    assert!(!i.agents.moving(i.agent_ear().map(|s| s.state)));
    i.agents.now = 206;
    assert!(i.agent_ear().is_none());

    // Expanded panel with a quiet Waiting parent still animates when a visible child is Working.
    let mut expanded = Agents {
        style: AgentAttentionStyle::Quiet,
        rows: Arc::from([AgentSession {
            state: AgentStatus::Waiting,
            children: vec![AgentChild {
                state: AgentStatus::Working,
                ..Default::default()
            }],
            ..Default::default()
        }]),
        ..Default::default()
    };
    assert!(expanded.moving(None));
    expanded.rows = Arc::from([AgentSession {
        state: AgentStatus::Waiting,
        ..Default::default()
    }]);
    assert!(!expanded.moving(None));
}
