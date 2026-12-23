//! The battery: a cell that fills, a ring, or a rule of ticks. A PC without
//! one says so once, plainly.
use super::*;
use platform_win::vitals::Power;

const RING: usize = 1;
const TICKS: usize = 2;
/// Where a battery on its own is low, and where that is urgent.
const LOW: u8 = 20;
const LAST: u8 = 8;

#[derive(Default)]
pub struct Battery {
    power: Option<Power>,
    /// How it stands: `Charging`, `Plugged in`, `On battery`.
    says: &'static str,
    /// How long it lasts, where Windows has an estimate.
    left: String,
    level: Spring,
    read: bool,
}
impl Battery {
    fn hue(&self, v: &View) -> u32 {
        match self.power {
            Some(p) if !p.plugged && p.charge <= LAST => readable(ROSE, v.p),
            Some(p) if !p.plugged && p.charge <= LOW => readable(AMBER, v.p),
            _ => v.hue,
        }
    }
    /// A cell on its side: a wall, a tip, and what is in it.
    fn cell(&self, v: &View, (x, y, w, h): Box4) {
        let (c, p, hue) = (v.c, v.p, self.hue(v));
        let share = self.level.x.clamp(0., 1.);
        let body = w - 8.;
        let r = (h * 0.26).min(16.);
        let wall = if p.focus { 1.5 } else { 2. };
        c.ring(
            x,
            y,
            body,
            h,
            r,
            WHITE,
            if p.contrast { 0.9 } else { 0.4 },
            wall,
        );
        c.fill(x + body + 3., y + h * 0.32, 4., h * 0.36, 2., WHITE, 0.4);
        let gap = wall + 3.;
        let (ix, iy, iw, ih) = (x + gap, y + gap, body - 2. * gap, h - 2. * gap);
        let inner = concentric(r, gap);
        if v.dither() {
            let pitch = c.grid(4.);
            let (cols, rows) = ((iw / pitch) as usize, (ih / pitch) as usize);
            let left = ix + (iw - cols as f32 * pitch) / 2.;
            let top = iy + (ih - rows as f32 * pitch) / 2.;
            let head = share * cols as f32;
            let rest = v.waiting();
            return c.print(left, top, (cols, rows), pitch, 1., |i, j| {
                // The edge of what is in it breaks up, cell by cell.
                let edge = ((i * 7 + j * 13) % 10) as f32 / 10. * 3. - 1.5;
                if (i as f32) < head + edge * f32::from(share < 0.99) {
                    Tone::new(0.5 + 0.5 * i as f32 / head.max(1.), hue)
                } else {
                    rest
                }
            });
        }
        let fill = (iw * share).max(inner.min(ih) * 0.8);
        if p.focus {
            return c.fill(ix, iy, fill, ih, inner, hue, 1.);
        }
        let top = mix(hue, 0xffffff, 0.3);
        c.linear(
            ix,
            iy,
            fill,
            ih,
            inner,
            false,
            &[(0., top, 1.), (0.5, hue, 1.), (1., mix(hue, 0, 0.18), 1.)],
        )
    }
    fn bolt(&self, v: &View, (x, y, size): (f32, f32, f32)) {
        if self.power.is_some_and(|p| p.charging) {
            v.c.glyph(Glyph::Power, x, y, size, WHITE)
        }
    }
    fn ring(&self, v: &View, (x, y, r): (f32, f32, f32), width: f32) {
        v.c.ring_gauge(
            RingGauge {
                x,
                y,
                r,
                width,
                value: self.level.x,
                done: 0.,
            },
            v.phase.filter(|_| self.power.is_some_and(|p| p.charging)),
            self.hue(v),
            v.p,
        )
    }
    fn words(&self, v: &View, (x, y, w): (f32, f32, f32)) {
        v.text(self.says, x, y, w, (BODY, 1), WHITE);
        v.text(&self.left, x, y + 20., w, (LABEL, 1), v.quiet())
    }
}
impl Part for Battery {
    fn feed(&mut self, s: &Sources, _: &Plan) -> bool {
        if self.read && s.power == self.power {
            return false;
        }
        self.read = true;
        self.power = s.power;
        let Some(p) = s.power else {
            (self.says, self.left) = ("Plugged in", String::new());
            return true;
        };
        self.says = match (p.charging, p.plugged) {
            (true, _) if p.charge < 100 => "Charging",
            (_, true) if p.charge >= 100 => "Full",
            (_, true) => "Plugged in",
            _ => "On battery",
        };
        self.left = match p.left {
            Some(seconds) if !p.plugged => format!("{} left", length(seconds.div_ceil(60))),
            _ => String::new(),
        };
        true
    }
    fn due(&self, _: &Sources, _: &Plan) -> f64 {
        // Windows tells when it is plugged in. The charge itself is slow.
        if self.power.is_some() {
            60.
        } else {
            f64::INFINITY
        }
    }
    fn step(&mut self, dt: f32, motion: Motion) -> bool {
        let level = self.power.map_or(1., |p| f32::from(p.charge) / 100.);
        self.level.step(level, 9., dt, motion == Motion::Reduced)
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn lights(&self) -> (bool, bool) {
        (self.power.is_some_and(|p| p.charging), false)
    }
    fn draw(&self, v: &View) {
        let Some(power) = self.power else {
            return v.empty(Glyph::Power, "Plugged in", "This PC has no battery");
        };
        let at = v.at;
        let text = Percent::new(f32::from(power.charge) / 100.);
        match (at.size, at.face) {
            (WidgetSize::Small, RING) => {
                self.ring(v, (82., 82., 58.), 9.);
                let wide = v.figure_width(&text, 21.);
                v.figure(&text, (82. - wide / 2.).round(), 70., 21.);
                self.bolt(v, (74., 100., 16.))
            }
            (WidgetSize::Small, face) => {
                v.text(self.says, M, M + 6., at.room(), (LABEL, 1), v.quiet());
                v.figure(&text, M, 40., 35.);
                if face == TICKS {
                    v.c.tick_gauge(
                        (M, 116., at.room(), 24.),
                        self.level.x,
                        v.phase,
                        self.hue(v),
                        v.p,
                    )
                } else {
                    self.cell(v, (M, 100., at.room(), 46.))
                }
            }
            (WidgetSize::Medium, RING) => {
                self.ring(v, (82., 82., 58.), 9.);
                let wide = v.figure_width(&text, 21.);
                v.figure(&text, (82. - wide / 2.).round(), 72., 21.);
                self.words(v, (168., 74., at.right() - 168.));
                self.bolt(v, (168., 40., 20.))
            }
            (WidgetSize::Medium, face) => {
                v.figure(&text, M, M + 4., 42.);
                let x = 172.;
                self.words(v, (x, 32., at.right() - x));
                if face == TICKS {
                    v.c.tick_gauge(
                        (M, 104., at.room(), 32.),
                        self.level.x,
                        v.phase,
                        self.hue(v),
                        v.p,
                    )
                } else {
                    self.cell(v, (M, 84., at.room(), 62.))
                }
            }
            (WidgetSize::Large, face) => {
                v.text(self.says, M, 24., at.room(), (17., 1), WHITE);
                v.text(&self.left, M, 46., at.room(), (LABEL, 1), v.quiet());
                match face {
                    RING => {
                        self.ring(v, (at.w / 2., 188., 100.), 12.);
                        let wide = v.figure_width(&text, 42.);
                        v.figure(&text, (at.w / 2. - wide / 2.).round(), 167., 42.);
                        self.bolt(v, (at.w / 2. - 10., 222., 20.));
                    }
                    TICKS => {
                        v.figure(&text, M, 92., 77.);
                        v.c.tick_gauge(
                            (M, 212., at.room(), 56.),
                            self.level.x,
                            v.phase,
                            self.hue(v),
                            v.p,
                        );
                        for (i, name) in ["0", "25", "50", "75", "100"].into_iter().enumerate() {
                            let x = M + at.room() * i as f32 / 4.;
                            let y = at.foot() - 24.;
                            match i {
                                4 => v.right(name, x, y, 30., (TINY, 1), v.quiet()),
                                0 => v.text(name, x, y, 30., (TINY, 1), v.quiet()),
                                _ => v.centre(name, x - 15., y, 30., (TINY, 1), v.quiet()),
                            }
                        }
                    }
                    _ => {
                        self.cell(v, (M, 76., at.room(), 132.));
                        v.figure(&text, M, 236., 77.);
                        self.bolt(v, (at.right() - 32., 258., 32.))
                    }
                }
            }
        }
    }
    fn natural(&self, at: &Plan) -> f32 {
        if self.power.is_none() {
            164.
        } else {
            at.h
        }
    }
    fn glance(&self) -> Glance {
        match self.power {
            None => Glance {
                label: String::new(),
                figure: String::new(),
                words: "Plugged in".into(),
                picture: Picture::Mark(Glyph::Power),
                action: Action::Open,
            },
            Some(p) => Glance {
                label: self.says.into(),
                figure: format!("{}%", p.charge),
                words: self.left.clone(),
                picture: Picture::Ring(f32::from(p.charge) / 100.),
                action: Action::Open,
            },
        }
    }
}
