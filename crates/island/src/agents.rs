use super::*;
use std::io::Write;
use std::sync::Arc;

#[derive(Default)]
pub struct Agents {
    pub rows: Arc<[AgentSession]>,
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
const FIRST: f32 = 47.;
const ROW: f32 = 50.;
const FOOT: f32 = FIRST + 3. * ROW;
/// A sub-agent takes half a row under the session that started it.
const LINE: f32 = 25.;
/// The most lines under one row. More sub-agents than this end in a count.
const SHOWN: usize = 4;

/// Where a row sits: its page, its top, and the sub-agent lines under it.
#[derive(Clone, Copy)]
struct Slot {
    index: usize,
    page: usize,
    y: f32,
    lines: usize,
    height: f32,
}
impl Slot {
    fn height(&self) -> f32 {
        self.height
    }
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
fn clock(c: &Canvas, label: &str, right: f32, y: f32) {
    // Reuse the same DirectWrite layouts even as seconds roll over.
    c.renderer().warm_clock_digits();
    let mut x = right;
    for i in (0..label.len()).rev() {
        let digit = &label[i..i + 1];
        x -= 6.5;
        if digit != " " {
            c.text(digit, x, y, 4096., 11., 2, DIM);
        }
    }
}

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
impl Agents {
    fn badge_count(&self) -> usize {
        self.rows.iter().filter(|s| s.badge(self.now)).count()
    }
    /// Rows fill a page from the top. A row whose sub-agents do not all fit
    /// keeps the lines there is room for, when that is at least two, and
    /// otherwise starts the next page.
    /// The height of a session's row, and of a sub-agent's line under it.
    fn row(&self) -> f32 {
        if self.compact {
            30.
        } else {
            ROW
        }
    }
    fn line(&self) -> f32 {
        if self.compact {
            20.
        } else {
            LINE
        }
    }
    fn layout(&self) -> impl Iterator<Item = Slot> + '_ {
        let (mut page, mut used) = (0, 0.);
        let (row, line) = (self.row(), self.line());
        self.rows.iter().enumerate().map(move |(index, s)| {
            let mut lines = s.children.len().min(SHOWN);
            // The page is three full rows tall whatever the row height.
            let room = ((3. * ROW - row - used) / line + 0.01).floor();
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
        let (mut working, mut waiting, mut completed) = (false, false, false);
        let mut mark = |state: AgentStatus| match state {
            AgentStatus::Working => working = true,
            AgentStatus::Waiting => waiting = true,
            AgentStatus::Completed => completed = true,
            AgentStatus::Error => {}
        };
        for (slot, row) in self.visible() {
            mark(row.state);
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
                active(s.state)
                    || (slot.lines > 0 && shown(s, slot.lines).0.any(|kid| active(kid.state)))
            })
        }
    }
    pub(super) fn control(&self, x: f32, y: f32) -> Option<Control> {
        if (FOOT..236.).contains(&y) {
            if (356. ..457.).contains(&x) {
                return Some(Control::Dispatch);
            }
            if self.pages() > 1 && (274. ..351.).contains(&x) {
                return Some(Control::AgentPage);
            }
        }
        if !(FIRST..FOOT).contains(&y) || !(40. ..456.).contains(&x) {
            return None;
        }
        // A sub-agent's line opens the session that started it.
        let (slot, row) = self
            .visible()
            .find(|(slot, _)| (slot.y..slot.y + slot.height()).contains(&y))?;
        let at = slot.index;
        let reach = if self.compact { 11. } else { 14. };
        if row.request().is_some() && (y - slot.y - self.row() / 2.).abs() <= reach {
            if (329. ..379.).contains(&x) {
                return Some(Control::Decision(at, false));
            }
            if (385. ..456.).contains(&x) {
                return Some(Control::Decision(at, true));
            }
        }
        Some(Control::FocusAgent(at))
    }
}
impl Island {
    pub(super) fn agent_identity(&self, c: &Canvas, s: &AgentSession, point: f32, size: f32) {
        let n = self.agents.badge_count();
        if n <= 1 {
            c.brand(
                if s.host == AgentHost::T3Code {
                    Brand::T3Code
                } else {
                    s.harness.into()
                },
                point - size / 2.,
                12. - size / 2.,
                size,
            );
            return;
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
            if c.is_pale() {
                0x076449
            } else {
                0x64e2bb
            }
        } else {
            self.hue
        };
        c.fill(point - 12., 2.5, 24., 19., c.pill(19.), ink, 0.16);
        c.ring(point - 12., 2.5, 24., 19., c.pill(19.), ink, 0.35, c.px);
        c.text_center(
            count,
            point - 12.,
            12.,
            24.,
            if n > 99 { 9.5 } else { 12. },
            1,
            WHITE,
        );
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
    /// Where a thread works: its project folder, its worktree when it has
    /// one, then the model. A delegated thread whose parent has no row names
    /// that parent in place of the folder, behind the mark sub-agents carry.
    fn agent_place(&self, c: &Canvas, s: &AgentSession, x: f32, mid: f32, max: f32) {
        let end = x + max;
        let name = if s.parent_title.is_empty() {
            c.glyph(Glyph::Folder, x, mid - 6.5, 12., DIM);
            s.project_name()
        } else {
            c.line(x + 3., mid - 5.5, x + 3., mid + 0.5, 1.25, DIM, 0.85);
            c.line(x + 3., mid + 0.5, x + 10.5, mid + 0.5, 1.25, DIM, 0.85);
            &s.parent_title
        };
        let mut x = x + 17.;
        // The model keeps room when the names run long. One line to a
        // session has no such room, so there the folder comes first.
        let reserve = if s.model.is_empty() || self.agents.compact {
            0.
        } else {
            92.
        };
        let piece = |text: &str, x: f32| {
            let w = c.measure(text, 11.5, 0).min((end - x - reserve).max(0.));
            if w >= 12. {
                c.text(text, x, mid, w + 1., 11.5, 0, DIM);
                w
            } else {
                0.
            }
        };
        x += piece(name, x);
        if s.parent_title.is_empty() && !s.worktree.is_empty() && end - x - reserve > 30. {
            c.text("/", x + 4., mid, 8., 11.5, 0, DIM);
            x += 12. + piece(&s.worktree, x + 12.);
        }
        if s.model.is_empty() || end - x < 30. {
            return;
        }
        c.line(x + 7., mid - 4., x + 7., mid + 4., c.px.max(1.), DIM, 0.48);
        c.text(&s.model, x + 14., mid, end - x - 14., 11.5, 0, DIM)
    }
    /// The sub-agents of a row, hung from its tile on a thin rail so they
    /// read as part of that session and never as sessions of their own.
    fn agent_children(&self, c: &Canvas, s: &AgentSession, top: f32, lines: usize) {
        if lines == 0 {
            return;
        }
        let a = &self.agents;
        // The rail drops from the middle of the session's tile.
        let (rail, ink) = (if a.compact { 55. } else { 61. }, WHITE);
        let line = a.line();
        let middle = |n: usize| top + line * (n as f32 + 0.5) - 3.;
        c.line(
            rail,
            top - 7.,
            rail,
            middle(lines - 1),
            c.px.max(1.),
            ink,
            0.2,
        );
        let (kids, more) = shown(s, lines);
        let mut n = 0;
        for kid in kids {
            let mid = middle(n);
            n += 1;
            c.line(rail, mid, rail + 12., mid, c.px.max(1.), ink, 0.2);
            self.agent_emblem(c, kid.state, 79., mid - 6.5, 13.);
            let mut buf = [0; 40];
            let (label, color) = match kid.state {
                AgentStatus::Working => {
                    (elapsed(a.now.saturating_sub(kid.started_at), &mut buf), DIM)
                }
                AgentStatus::Waiting => ("Waiting", if c.is_pale() { 0x87500b } else { 0xffc56b }),
                AgentStatus::Completed => ("Done", if c.is_pale() { 0x076449 } else { 0x64e2bb }),
                AgentStatus::Error => ("Failed", if c.is_pale() { 0x9c1b3a } else { 0xff839b }),
            };
            let color = self.word(c, color);
            if kid.state == AgentStatus::Working {
                clock(c, label, 456., mid)
            } else {
                c.text_right(label, 386., mid, 70., 11., 1, color)
            }
            let w =
                c.measure(&kid.title, 12., 0)
                    .min(if kid.model.is_empty() { 276. } else { 172. });
            c.text(&kid.title, 101., mid, w + 1., 12., 0, WHITE);
            if !kid.model.is_empty() {
                c.text(&kid.model, 109. + w, mid, 276. - w - 8., 11., 0, DIM)
            }
        }
        if more > 0 {
            let mid = middle(n);
            c.line(rail, mid, rail + 12., mid, c.px.max(1.), ink, 0.2);
            let mut bytes = [0u8; 32];
            let mut out = &mut bytes[..];
            let _ = write!(out, "+{more} more");
            let len = 32 - out.len();
            c.text(
                std::str::from_utf8(&bytes[..len]).unwrap_or_default(),
                101.,
                mid,
                200.,
                11.5,
                0,
                DIM,
            )
        }
    }
    /// A session on one line: its tile and title, where it works, then its
    /// state with the step it is on, and the time. A request keeps its two
    /// buttons. The whole line opens the session.
    fn agent_line(&self, c: &Canvas, s: &AgentSession, index: usize, y: f32) {
        let a = &self.agents;
        let (state, mid) = (s.state, y + 15.);
        c.wash(
            40.,
            y + 1.,
            420.,
            28.,
            8.,
            self.heat(Control::FocusAgent(index)),
        );
        let t3 = s.host == AgentHost::T3Code;
        c.brand(
            if t3 { Brand::T3Code } else { s.harness.into() },
            44.,
            y + 4.,
            22.,
        );
        let name = s.heading();
        let wide = c.measure(name, 12.5, 1).min(136.);
        c.text(name, 74., mid, wide + 1., 12.5, 1, WHITE);
        let x = 84. + wide;
        if 286. - x > 44. {
            if t3 && state != AgentStatus::Error {
                self.agent_place(c, s, x, mid, 286. - x)
            } else if !t3 {
                c.glyph(Glyph::Folder, x, mid - 6.5, 12., DIM);
                c.text(s.project_name(), x + 17., mid, 269. - x, 11.5, 0, DIM)
            }
        }
        self.agent_emblem(c, state, 292., mid - 7., 14.);
        if s.request().is_some() {
            for (yes, x, w, title) in [(false, 329., 50., "Deny"), (true, 385., 71., "Approve")] {
                self.button(
                    c,
                    Control::Decision(index, yes),
                    (x, mid - 11., w, 22.),
                    6.,
                    || {
                        let ink = if yes { self.hue } else { WHITE };
                        c.fill(x, mid - 11., w, 22., 6., ink, if yes { 0.22 } else { 0.06 });
                        c.ring(
                            x,
                            mid - 11.,
                            w,
                            22.,
                            6.,
                            ink,
                            if yes { 0.6 } else { 0.13 },
                            c.px,
                        );
                        c.text_center(title, x, mid, w, 11., 1, ink)
                    },
                )
            }
            return;
        }
        let (label, color) = match state {
            AgentStatus::Working if !s.activity.is_empty() => (s.activity.as_str(), self.hue),
            AgentStatus::Working => ("Working", self.hue),
            AgentStatus::Waiting => ("Waiting", if c.is_pale() { 0x87500b } else { 0xffc56b }),
            AgentStatus::Completed => ("Completed", if c.is_pale() { 0x076449 } else { 0x64e2bb }),
            _ => ("Error", if c.is_pale() { 0x9c1b3a } else { 0xff839b }),
        };
        let color = self.word(c, color);
        let mut buf = [0; 40];
        if state == AgentStatus::Working {
            let time = elapsed(a.now.saturating_sub(s.started_at), &mut buf);
            // A step that fits sits beside the time. A longer one takes the
            // time's room, and the time comes back under the pointer.
            let timed = if c.measure(label, 11.5, 1) > 86. {
                self.hover.amount(Control::FocusAgent(index)).clamp(0., 1.)
            } else {
                1.
            };
            if timed < 1. {
                c.fade(1. - timed, || {
                    c.text(label, 312., mid, 144., 11.5, 1, color)
                })
            }
            if timed > 0. {
                c.fade(timed, || {
                    c.text(label, 312., mid, 86., 11.5, 1, color);
                    clock(c, time, 456., mid)
                })
            }
        } else {
            c.text(label, 312., mid, 144., 11.5, 1, color)
        }
    }
    pub(super) fn agent_rows(&self, c: &Canvas) {
        let a = &self.agents;
        if a.rows.is_empty() {
            c.text_center(
                if a.paused {
                    "Monitoring is paused"
                } else {
                    "No active sessions"
                },
                44.,
                108.,
                412.,
                15.,
                1,
                WHITE,
            );
            c.text_center(
                if a.paused {
                    "Turn monitoring on in Settings to follow tasks."
                } else {
                    "Dispatch a task or enable live hooks in Settings."
                },
                44.,
                131.,
                412.,
                12.,
                0,
                DIM,
            )
        }
        for (slot, s) in a.visible() {
            // A seated row is drawn as it stands. One on its way is drawn
            // through its own fade and offset, sub-agents and all.
            let (alpha, dx, dy) = a.seat(slot);
            if alpha >= 1. && dx == 0. && dy == 0. {
                self.agent_row(c, slot, s)
            } else {
                c.fade(alpha, || c.local(dx, dy, 1., || self.agent_row(c, slot, s)))
            }
        }
        self.agent_foot(c)
    }
    fn agent_row(&self, c: &Canvas, slot: Slot, s: &AgentSession) {
        let a = &self.agents;
        {
            // No rule between rows: the tiles and the space around them keep
            // the sessions apart.
            let (index, y) = (slot.index, slot.y);
            self.agent_children(c, s, y + a.row(), slot.lines);
            if a.compact {
                self.agent_line(c, s, index, y);
                return;
            }
            let state = s.state;
            if state == AgentStatus::Waiting && a.style != AgentAttentionStyle::Quiet {
                c.clip(24., y, 56., ROW, || {
                    c.glow(48., y + 25., 32., 25., 0xffb647, 0.03);
                });
                if self.dither > 0. {
                    // Dither style: a still amber ridge along the base of a
                    // row that waits.
                    c.halftone(
                        89.,
                        y + 43.,
                        226.,
                        5.,
                        if c.is_pale() { 0x87500b } else { 0xffb647 },
                        self.dither.min(1.) * 0.55,
                    );
                }
            }
            let t3 = s.host == AgentHost::T3Code;
            c.brand(
                if t3 { Brand::T3Code } else { s.harness.into() },
                44.,
                y + 8.,
                34.,
            );
            let name = s.heading();
            let max = if t3 {
                if state == AgentStatus::Working {
                    292.
                } else {
                    228.
                }
            } else {
                109.
            };
            c.text(name, 89., y + 15., max, 13., 1, WHITE);
            if !t3 {
                let folder = 89. + c.measure(name, 13., 1).min(max) + 12.;
                c.glyph(Glyph::Folder, folder, y + 10., 12., DIM);
                c.text(
                    s.project_name(),
                    folder + 17.,
                    y + 15.,
                    302. - folder,
                    11.5,
                    0,
                    DIM,
                );
            }
            let mid = y + 25.;
            // Every state reads the same way: its tile, its name, then where
            // and with what. A working row's tile is the one thing that moves.
            let (label, color) = match state {
                // The step it is on, when that is known, says more than the
                // word for the state its tile already shows.
                AgentStatus::Working if !s.activity.is_empty() => (s.activity.as_str(), self.hue),
                AgentStatus::Working => ("Working", self.hue),
                // A request names what the row's two buttons answer.
                AgentStatus::Waiting => (
                    if s.request().is_some() {
                        "Needs approval"
                    } else {
                        "Waiting"
                    },
                    if c.is_pale() { 0x87500b } else { 0xffc56b },
                ),
                AgentStatus::Completed => {
                    ("Completed", if c.is_pale() { 0x076449 } else { 0x64e2bb })
                }
                _ => ("Error", if c.is_pale() { 0x9c1b3a } else { 0xff839b }),
            };
            let color = self.word(c, color);
            self.agent_emblem(c, state, 89., y + 26., 16.);
            // A long step gives way to the folder and model after it.
            let wide = c.measure(label, 11.5, 1).min(168.);
            c.text(label, 111., y + 34., wide + 1., 11.5, 1, color);
            let x = 119. + wide;
            let mut buf = [0; 40];
            // A working row has no button, so its second line runs on.
            let end = if state == AgentStatus::Working {
                456.
            } else {
                320.
            };
            if t3 && state != AgentStatus::Error {
                self.agent_place(c, s, x, y + 34., end - x)
            } else {
                let detail = if state == AgentStatus::Completed {
                    elapsed(s.updated_at.saturating_sub(s.started_at), &mut buf)
                } else {
                    s.pending_prompt.as_deref().unwrap_or(&s.detail)
                };
                c.text(detail, x, y + 34., end - x, 11.5, 0, DIM)
            }
            if state == AgentStatus::Working {
                let mut buf = [0; 40];
                let label = elapsed(a.now.saturating_sub(s.started_at), &mut buf);
                clock(c, label, 456., y + 16.);
                return;
            }
            if s.request().is_some() {
                for (yes, x, w, title) in [(false, 329., 50., "Deny"), (true, 385., 71., "Approve")]
                {
                    self.button(
                        c,
                        Control::Decision(index, yes),
                        (x, mid - 14., w, 28.),
                        6.,
                        || {
                            c.fill(
                                x,
                                mid - 14.,
                                w,
                                28.,
                                6.,
                                if yes { self.hue } else { WHITE },
                                if yes { 0.22 } else { 0.06 },
                            );
                            c.ring(
                                x,
                                mid - 14.,
                                w,
                                28.,
                                6.,
                                if yes { self.hue } else { WHITE },
                                if yes { 0.6 } else { 0.13 },
                                c.px,
                            );
                            c.text_center(
                                title,
                                x,
                                mid,
                                w,
                                11.5,
                                1,
                                if yes { self.word(c, self.hue) } else { WHITE },
                            )
                        },
                    )
                }
            } else {
                self.button(
                    c,
                    Control::FocusAgent(index),
                    (326., mid - 14., 130., 28.),
                    6.,
                    || {
                        c.fill(326., mid - 14., 130., 28., 6., WHITE, 0.055);
                        if s.observed() {
                            c.text_center(
                                if state == AgentStatus::Waiting {
                                    "Answer in T3"
                                } else {
                                    "Open thread"
                                },
                                326.,
                                mid,
                                130.,
                                11.5,
                                1,
                                WHITE,
                            );
                            return;
                        }
                        if s.host == AgentHost::T3Code || s.host == AgentHost::Orca {
                            c.brand(
                                if s.host == AgentHost::Orca {
                                    Brand::Orca
                                } else {
                                    Brand::T3Code
                                },
                                334.,
                                mid - 9.,
                                18.,
                            )
                        } else {
                            c.glyph(Glyph::Terminal, 335., mid - 7., 14., DIM)
                        }
                        c.text("Focus", 358., mid, 35., 11., 1, WHITE);
                        c.text(s.host_name(), 393., mid, 60., 11., 1, WHITE)
                    },
                )
            }
        }
    }
    fn agent_foot(&self, c: &Canvas) {
        let a = &self.agents;
        c.fill(44., FOOT, 412., c.px, 0., WHITE, 0.12);
        let mut x = 44.;
        for (state, label) in [
            (AgentStatus::Waiting, "waiting"),
            (AgentStatus::Working, "working"),
        ] {
            let count = a.rows.iter().filter(|s| s.state == state).count();
            if count > 0 {
                c.text(
                    tally(count, label, &mut [0; 32]),
                    x,
                    219.,
                    90.,
                    12.,
                    0,
                    if state == AgentStatus::Waiting {
                        self.word(c, if c.is_pale() { 0x87500b } else { 0xffc56b })
                    } else {
                        DIM
                    },
                );
                x += 88.;
            }
        }
        let pages = a.pages();
        if pages > 1 {
            let mut bytes = [0u8; 48];
            let mut out = &mut bytes[..];
            let _ = write!(out, "{} / {}  ›", a.page + 1, pages);
            let len = 48 - out.len();
            c.fill(274., 205., 77., 28., 6., self.hue, 0.085);
            c.text_center(
                std::str::from_utf8(&bytes[..len]).unwrap_or("Next"),
                274.,
                219.,
                77.,
                12.,
                1,
                self.word(c, self.hue),
            )
        }
        self.button(c, Control::Dispatch, (356., 205., 100., 28.), 6., || {
            c.fill(356., 205., 100., 28., 6., WHITE, 0.065);
            c.glyph(Glyph::Plus, 367., 212., 14., WHITE);
            c.text("Dispatch", 387., 219., 65., 12., 1, WHITE)
        })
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
    assert_eq!(list.control(300., 216.), Some(Control::AgentPage));
    list.page = 1;
    assert_eq!(list.control(130., 60.), Some(Control::FocusAgent(3)));
    assert_eq!(list.control(130., 110.), None);
    // Sub-agents take half rows under their session, never a count of their own.
    let kid = |state| AgentChild {
        state,
        ..Default::default()
    };
    let with = |n: usize| AgentSession {
        children: vec![kid(AgentStatus::Completed); n],
        ..Default::default()
    };
    let mut list = Agents {
        rows: Arc::from([with(0), with(3), with(1), with(0), with(9)]),
        ..Default::default()
    };
    let slots: Vec<_> = list
        .layout()
        .map(|s| (s.page, s.y - FIRST, s.lines))
        .collect();
    // The second row keeps two of its three lines to stay on the page.
    assert_eq!(
        slots,
        [(0, 0., 0), (0, 50., 2), (1, 0., 1), (1, 75., 0), (2, 0., 4)]
    );
    assert_eq!((list.pages(), list.badge_count()), (3, 5));
    assert_eq!(
        list.control(130., FIRST + 120.),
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
    assert_eq!(
        i.agents.control(420., 74.),
        Some(Control::Decision(0, true))
    );
    assert_eq!(
        i.agents.control(345., 74.),
        Some(Control::Decision(0, false))
    );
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
