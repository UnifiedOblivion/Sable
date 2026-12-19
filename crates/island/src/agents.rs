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
}
impl Slot {
    fn height(&self) -> f32 {
        ROW + LINE * self.lines as f32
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
    let glyphs = "0123456789hms";
    for i in 0..glyphs.len() {
        c.measure(&glyphs[i..i + 1], 11., 2);
    }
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
    fn layout(&self) -> impl Iterator<Item = Slot> + '_ {
        let (mut page, mut used) = (0, 0.);
        self.rows.iter().enumerate().map(move |(index, s)| {
            let mut lines = s.children.len().min(SHOWN);
            let room = ((2. * ROW - used) / LINE).floor();
            if (lines as f32) > room {
                if lines > 0 && room >= 2. {
                    lines = room as usize
                } else {
                    page += 1;
                    used = 0.;
                }
            }
            let height = ROW + LINE * lines as f32;
            let slot = Slot {
                index,
                page,
                y: FIRST + used,
                lines,
            };
            used += height;
            slot
        })
    }
    pub fn pages(&self) -> usize {
        self.layout().last().map_or(1, |slot| slot.page + 1)
    }
    fn visible(&self) -> impl Iterator<Item = (Slot, &AgentSession)> {
        self.layout()
            .filter(|slot| slot.page == self.page)
            .map(|slot| (slot, &self.rows[slot.index]))
    }
    pub(super) fn moving(&self, ear: bool) -> bool {
        let active = |s: &AgentSession| match s.state {
            AgentStatus::Waiting => self.style != AgentAttentionStyle::Quiet,
            AgentStatus::Working => true,
            AgentStatus::Completed => self.time < 0.78,
            AgentStatus::Error => false,
        };
        if ear {
            self.rows
                .iter()
                .find(|s| s.badge(self.now))
                .is_some_and(active)
        } else {
            self.visible().any(|(_, s)| active(s))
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
        if row.request().is_some() && (y - slot.y - 25.).abs() <= 14. {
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
        // The model keeps room when the names run long.
        let reserve = if s.model.is_empty() { 0. } else { 92. };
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
        c.dot(x + 7., mid + 0.5, 1.25, DIM, 0.7);
        c.text(&s.model, x + 14., mid, end - x - 14., 11.5, 0, DIM)
    }
    /// The sub-agents of a row, hung from its tile on a thin rail so they
    /// read as part of that session and never as sessions of their own.
    fn agent_children(&self, c: &Canvas, s: &AgentSession, top: f32, lines: usize) {
        if lines == 0 {
            return;
        }
        let a = &self.agents;
        let (rail, ink) = (61., WHITE);
        let middle = |n: usize| top + LINE * (n as f32 + 0.5) - 3.;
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
            let (index, y) = (slot.index, slot.y);
            if y > FIRST {
                c.fill(44., y, 412., c.px, 0., WHITE, 0.09)
            }
            self.agent_children(c, s, y + ROW, slot.lines);
            let state = s.state;
            if state == AgentStatus::Waiting && a.style != AgentAttentionStyle::Quiet {
                c.clip(24., y, 56., ROW, || {
                    c.glow(48., y + 25., 32., 25., 0xffb647, 0.03);
                });
                if self.dither > 0. {
                    // Dither style: a still amber ridge along the base of a
                    // row that waits, where a working row runs its track.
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
                    274.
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
            if state == AgentStatus::Working {
                if t3 {
                    self.agent_place(c, s, 89., y + 32., 237.)
                } else {
                    c.text(&s.detail, 89., y + 32., 237., 11.5, 0, DIM)
                }
                c.fill(89., y + 43., 226., 1.5, 0.75, WHITE, 0.10);
                let t = if self.micro
                    && !self.reduced
                    && (!self.signal.enabled || self.signal.animated)
                {
                    (a.time * 0.55).fract()
                } else {
                    0.36
                };
                c.fill(
                    89. + 146. * (0.5 - 0.5 * (t * TAU).cos()),
                    y + 43.,
                    80.,
                    1.5,
                    0.75,
                    self.avatar_hue.unwrap_or(self.hue),
                    1.,
                );
                c.text_right("Working", 399., y + 15., 57., 12., 1, self.hue);
                let mut buf = [0; 40];
                let label = elapsed(a.now.saturating_sub(s.started_at), &mut buf);
                clock(c, label, 456., y + 33.);
                continue;
            }
            let (label, color) = match state {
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
            self.agent_emblem(c, state, 89., y + 26., 16.);
            c.text(label, 111., y + 34., 100., 11.5, 1, color);
            let x = 119. + c.measure(label, 11.5, 1);
            let mut buf = [0; 40];
            if t3 && state != AgentStatus::Error {
                self.agent_place(c, s, x, y + 34., 320. - x)
            } else {
                let detail = if state == AgentStatus::Completed {
                    elapsed(s.updated_at.saturating_sub(s.started_at), &mut buf)
                } else {
                    s.pending_prompt.as_deref().unwrap_or(&s.detail)
                };
                c.text(detail, x, y + 34., 320. - x, 11.5, 0, DIM)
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
                                if yes { self.hue } else { WHITE },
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
                        if c.is_pale() {
                            0x87500b
                        } else {
                            0xffc56b
                        }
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
                self.hue,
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
