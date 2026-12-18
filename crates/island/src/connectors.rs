use super::*;

pub enum ConnectorCard {
    Read(Vec<(Brand, String)>),
    Write {
        brand: Brand,
        name: String,
        summary: String,
    },
}

impl Island {
    pub(super) fn connector_top(&self) -> f32 {
        GAP * self.float.x + self.size.1.x + 7. - 9. * (1. - self.preview_seat.x)
    }

    pub(super) fn draw_connector(&self, c: &Canvas, p: Palette, card: &ConnectorCard) {
        let y = self.connector_top();
        let skin = if p.glass {
            Palette {
                alpha: p.alpha.max(0.94),
                ..p
            }
        } else {
            p
        };
        let time = (self.micro && !self.reduced).then_some(self.icon_time);
        let height = self.preview_height.x.clamp(80., 180.);
        c.fade(self.preview_reveal.x.clamp(0., 1.), || {
            c.local(0., y, 1., || {
                c.panel(14., 0., 472., height, 14., skin);
                c.clip(14., 0., 472., height, || {
                    c.inked(p.light, || {
                        match card {
                            ConnectorCard::Read(sources) => {
                                c.mark(Mark::Ask(time.unwrap_or_default()), 32., 10., 24.);
                                c.text("Voice Ask", 64., 22., 160., 14., 1, WHITE);
                                let live =
                                    self.live_preview.as_ref().is_some_and(|lp| lp.streaming);
                                let pulse = if live {
                                    time.map_or(1., |t| 0.84 + 0.16 * (t * 4.).cos())
                                } else {
                                    1.
                                };
                                let mut x = 32.;
                                for (brand, label) in sources.iter().take(2) {
                                    let width = (c.measure(label, 12., 1) + 68.).min(211.);
                                    c.fill(x, 41., width, 33., 9., WHITE, 0.055 * pulse);
                                    c.ring(x, 41., width, 33., 9., WHITE, 0.13 * pulse, c.px);
                                    c.brand(*brand, x + 4., 45., 25.);
                                    c.text(label, x + 35., 57.5, width - 64., 12., 1, WHITE);
                                    if self.signal.enabled {
                                        // A source is read, then it is in.
                                        c.signal(
                                            x + width - 24.5,
                                            48.5,
                                            18.,
                                            if live { Signal::Syncing } else { Signal::Done },
                                            if live {
                                                self.signal_time(self.icon_time)
                                            } else {
                                                None
                                            },
                                            0.,
                                            self.signal,
                                        );
                                    } else {
                                        c.emblem(
                                            if live {
                                                AgentStatus::Working
                                            } else {
                                                AgentStatus::Completed
                                            },
                                            x + width - 24.,
                                            49.,
                                            17.,
                                            time,
                                            false,
                                        );
                                    }
                                    x += width + 9.;
                                }
                                c.mark(Mark::Guard, 32., 148., 18.);
                                c.text("Automatic read", 57., 157., 160., 11.5, 1, DIM);
                                c.text_right(
                                    if live {
                                        "Reading…"
                                    } else {
                                        &self.preview_count
                                    },
                                    300.,
                                    157.,
                                    167.,
                                    11.,
                                    2,
                                    DIM,
                                );
                            }
                            ConnectorCard::Write {
                                brand,
                                name,
                                summary,
                            } => {
                                let quiet = self.agents.style == AgentAttentionStyle::Quiet;
                                if !quiet {
                                    c.glow(30., 33., 28., 25., 0xffb647, 0.03);
                                }
                                c.brand(*brand, 33., 12., 39.);
                                c.text("Confirm Write", 83., 22., 205., 15., 1, WHITE);
                                c.text(name, 83., 41., 205., 12., 0, DIM);
                                if self.signal.enabled {
                                    c.signal(
                                        313.5,
                                        19.5,
                                        24.,
                                        Signal::Attention,
                                        self.attention_time(self.icon_time),
                                        0.,
                                        self.signal,
                                    );
                                } else {
                                    c.emblem(AgentStatus::Waiting, 314., 20., 23., time, quiet);
                                }
                                c.text(
                                    "Awaiting approval",
                                    344.,
                                    32.,
                                    123.,
                                    12.,
                                    1,
                                    if p.light { 0x87500b } else { 0xffc56b },
                                );
                                c.text(summary, 33., 70., 434., 13., 1, WHITE);
                                c.text(
                                    if summary.starts_with("Send message") {
                                        "Only this message"
                                    } else {
                                        "Only this action"
                                    },
                                    33.,
                                    153.,
                                    215.,
                                    11.5,
                                    0,
                                    DIM,
                                );
                                for (approve, x, w, label) in
                                    [(false, 284., 74., "Cancel"), (true, 368., 99., "Approve")]
                                {
                                    self.button(
                                        c,
                                        Control::WriteDecision(approve),
                                        (x, 138., w, 30.),
                                        7.,
                                        || {
                                            c.fill(
                                                x,
                                                138.,
                                                w,
                                                30.,
                                                7.,
                                                if approve { self.hue } else { WHITE },
                                                if approve { 0.28 } else { 0.08 },
                                            );
                                            c.ring(
                                                x,
                                                138.,
                                                w,
                                                30.,
                                                7.,
                                                if approve { self.hue } else { WHITE },
                                                if approve { 0.7 } else { 0.18 },
                                                c.px,
                                            );
                                            if approve {
                                                c.glyph(Glyph::Check, x + 11., 146., 14., WHITE)
                                            }
                                            c.text_center(
                                                label,
                                                x + if approve { 8. } else { 0. },
                                                153.,
                                                w,
                                                12.5,
                                                1,
                                                WHITE,
                                            );
                                        },
                                    );
                                }
                            }
                        }
                        for (i, line) in self.preview_lines.iter().take(3).enumerate() {
                            c.text(
                                line,
                                33.,
                                89. + i as f32 * 16.,
                                434.,
                                12.5,
                                0,
                                if matches!(card, ConnectorCard::Read(_)) {
                                    WHITE
                                } else {
                                    DIM
                                },
                            );
                        }
                        c.fill(33., 132., 434., c.px, 0., WHITE, 0.11);
                    })
                });
            })
        })
    }
}
