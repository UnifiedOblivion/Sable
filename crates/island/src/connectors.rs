//! What a question needs from another app: what is being read, or an action
//! that waits for a yes. It lies on the Notch's own sheet, under the head.
use super::*;

pub enum ConnectorCard {
    Read(Vec<(Brand, String)>),
    Write {
        brand: Brand,
        name: String,
        summary: String,
    },
}
/// The card's left edge and width, and the height of its keys.
const LEFT: f32 = 32.;
const WIDE: f32 = 436.;
const KEY: f32 = 30.;
/// The most lines of text on it, how far apart they are, and where they
/// start under what is being read.
const LINES: usize = 3;
const PITCH: f32 = 17.;
const READ: f32 = 58.;

impl Island {
    /// How tall the card is while something is read: its sources, what came
    /// of them, and the line at the foot.
    pub(super) fn reading_height(&self) -> f32 {
        let lines = self.preview_lines.len().clamp(1, LINES);
        7. + READ + lines as f32 * PITCH + 34.
    }
    /// The top of the card in the Notch's window.
    pub(super) fn connector_top(&self) -> f32 {
        GAP * self.float.x + self.size.1.x + 7.
    }
    /// The card, from the top of the Notch.
    pub(super) fn draw_connector(&self, c: &Canvas, p: Palette, card: &ConnectorCard) {
        let _ink = c.pale_scope(p.light);
        let come = self.preview_reveal.x.clamp(0., 1.);
        let y = self.size.1.x + 7. + 6. * (1. - come);
        let time = (self.micro && !self.reduced).then_some(self.icon_time);
        c.fade(come, || {
            c.local(0., y, 1., || {
                match card {
                    ConnectorCard::Read(sources) => self.reading(c, p, sources, time),
                    ConnectorCard::Write {
                        brand,
                        name,
                        summary,
                    } => self.confirming(c, p, (*brand, name, summary), time),
                }
                let (from, ink) = if matches!(card, ConnectorCard::Read(_)) {
                    (READ, WHITE)
                } else {
                    (82., p.secondary_ink())
                };
                for (i, line) in self.preview_lines.iter().take(LINES).enumerate() {
                    let y = from + i as f32 * PITCH;
                    c.text(line, LEFT, y, WIDE, 12.5, 0, ink)
                }
            })
        })
    }
    fn reading(&self, c: &Canvas, p: Palette, sources: &[(Brand, String)], time: Option<f32>) {
        let live = self.live_preview.as_ref().is_some_and(|lp| lp.streaming);
        let mut x = LEFT;
        for (brand, label) in sources.iter().take(2) {
            let wide = c.measure(label, 13., 1).min(150.);
            c.brand(*brand, x, 6., 30.);
            c.text(label, x + 40., 20.5, wide + 1., 13., 1, WHITE);
            // A source is read, then it is in.
            let at = (x + 48. + wide, 12.);
            if self.signal.enabled {
                let (kind, time) = if live {
                    (Signal::Syncing, self.signal_time(self.icon_time))
                } else {
                    (Signal::Done, None)
                };
                c.signal(at.0, at.1, 18., kind, time, 0., self.signal)
            } else {
                let state = if live {
                    AgentStatus::Working
                } else {
                    AgentStatus::Completed
                };
                c.emblem(state, at.0, at.1, 18., time, false)
            }
            x = at.0 + 34.
        }
        let quiet = p.secondary_ink();
        let foot = self.reading_height() - 7. - 22.;
        c.glyph(Glyph::Shield, LEFT, foot - 6.5, 14., quiet);
        c.text("Automatic read", LEFT + 21., foot, 160., 11.5, 1, quiet);
        let count = if live {
            "Reading…"
        } else {
            &self.preview_count
        };
        c.text_right(count, LEFT + WIDE - 160., foot, 160., 11.5, 1, quiet)
    }
    fn confirming(
        &self,
        c: &Canvas,
        p: Palette,
        (brand, name, summary): (Brand, &str, &str),
        time: Option<f32>,
    ) {
        let quiet = p.secondary_ink();
        c.brand(brand, LEFT, 8., 38.);
        c.text("Confirm Write", LEFT + 50., 18.5, 200., 14.5, 1, WHITE);
        c.text(name, LEFT + 50., 37., 200., 12., 0, quiet);
        let words = "Awaiting approval";
        let wide = c.measure(words, 12., 1);
        let x = LEFT + WIDE - wide - 1.;
        let amber = self.word(c, if c.is_pale() { 0x87500b } else { 0xffc56b });
        c.text(words, x, 26.5, wide + 2., 12., 1, amber);
        if self.signal.enabled {
            let time = self.attention_time(self.icon_time);
            c.signal(x - 29., 16., 22., Signal::Attention, time, 0., self.signal)
        } else {
            let still = self.agents.style == AgentAttentionStyle::Quiet;
            c.emblem(AgentStatus::Waiting, x - 29., 16., 22., time, still)
        }
        c.text(summary, LEFT, 61., WIDE, 13.5, 1, WHITE);
        let only = if summary.starts_with("Send message") {
            "Only this message"
        } else {
            "Only this action"
        };
        c.text(only, LEFT, 152.5, 215., 12., 0, quiet);
        for (approve, x, w, label) in [(false, 284., 74., "Cancel"), (true, 368., 99., "Approve")] {
            let k = Control::WriteDecision(approve);
            self.button(c, k, (x, 138., w, KEY), c.pill(KEY), || {
                self.answer(c, p, (x, 138., w, KEY), label, approve, self.heat(k))
            })
        }
    }
    /// One of two answers: the one that lets something happen is filled with
    /// the accent, and the one that does not is quiet.
    pub(super) fn answer(
        &self,
        c: &Canvas,
        p: Palette,
        bounds @ (x, y, w, h): (f32, f32, f32, f32),
        label: &str,
        yes: bool,
        heat: f32,
    ) {
        let r = c.pill(h);
        if !yes || p.contrast || c.theme().is_some() {
            self.plate(c, p, bounds, r, heat);
            return c.text_center(label, x, y + h / 2. - 0.5, w, 12.5, 1, WHITE);
        }
        let (face, ink) = if p.focus {
            (WHITE, INK)
        } else {
            (self.hue, panel::on_light(self.hue))
        };
        c.fill(x, y, w, h, r, face, 1.);
        c.fill(x, y, w, h, r, 0xffffff, 0.12 * heat.min(1.));
        // Ink on a light keeps its own colour on every sheet.
        c.inked(p.focus && p.light, || {
            c.text_center(label, x, y + h / 2. - 0.5, w, 12.5, 1, ink)
        })
    }
}
