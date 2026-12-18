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
    fn visible(&self) -> impl Iterator<Item = (usize, &AgentSession)> {
        self.rows.iter().enumerate().skip(self.page * 3).take(3)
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
            if self.rows.len() > 3 && (274. ..351.).contains(&x) {
                return Some(Control::AgentPage);
            }
        }
        if !(FIRST..FOOT).contains(&y) || !(40. ..456.).contains(&x) {
            return None;
        }
        let at = self.page * 3 + ((y - FIRST) / ROW) as usize;
        let row = self.rows.get(at)?;
        if row.request().is_some() && ((y - FIRST) % ROW - 25.).abs() <= 14. {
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
        for (index, s) in a.visible() {
            let y = FIRST + ROW * (index % 3) as f32;
            if index % 3 != 0 {
                c.fill(44., y, 412., c.px, 0., WHITE, 0.09)
            }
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
            c.brand(s.harness.into(), 44., y + 8., 34.);
            let name = s.harness.label();
            c.text(name, 89., y + 15., 109., 13., 1, WHITE);
            let folder = 89. + c.measure(name, 13., 1) + 12.;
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
            let mid = y + 25.;
            if state == AgentStatus::Working {
                c.text(&s.detail, 89., y + 32., 237., 11.5, 0, DIM);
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
                self.agent_emblem(c, state, 382., y + 7., 16.);
                c.text_right("Working", 399., y + 15., 57., 12., 1, self.hue);
                // Reuse the same DirectWrite layouts even as seconds roll over.
                let mut buf = [0; 40];
                let label = elapsed(a.now.saturating_sub(s.started_at), &mut buf);
                let glyphs = "0123456789hms";
                for i in 0..glyphs.len() {
                    c.measure(&glyphs[i..i + 1], 11., 2);
                }
                let mut x = 456.;
                for i in (0..label.len()).rev() {
                    let digit = &label[i..i + 1];
                    x -= 6.5;
                    if digit != " " {
                        c.text(digit, x, y + 33., 4096., 11., 2, DIM);
                    }
                }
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
            let detail = if state == AgentStatus::Completed {
                elapsed(s.updated_at.saturating_sub(s.started_at), &mut buf)
            } else {
                s.pending_prompt.as_deref().unwrap_or(&s.detail)
            };
            c.text(detail, x, y + 34., 320. - x, 11.5, 0, DIM);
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
        for (state, label, x) in [
            (AgentStatus::Waiting, "waiting", 44.),
            (AgentStatus::Working, "working", 148.),
        ] {
            let count = a.rows.iter().filter(|s| s.state == state).count();
            if count > 0 {
                self.agent_emblem(c, state, x, 211., 16.);
                c.text(
                    tally(count, label, &mut [0; 32]),
                    x + 22.,
                    219.,
                    90.,
                    12.,
                    0,
                    DIM,
                )
            }
        }
        if a.rows.len() > 3 {
            c.text_center(
                if a.page + 1 == a.rows.len().div_ceil(3) {
                    "First"
                } else {
                    "Next"
                },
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
