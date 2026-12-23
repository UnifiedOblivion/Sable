//! The processor and the memory: rings, bars, or a trace of the last two
//! minutes. The reading is taken by the shell, every two seconds and only
//! while a widget that shows it can be seen.
use super::*;
use platform_win::vitals::{Reading as Load_, Vitals};

const BARS: usize = 1;
const TRACE: usize = 2;
/// How many readings are kept, and the seconds between two of them.
pub const KEPT: usize = 60;
pub const EVERY: f64 = 2.;

/// The last two minutes of readings, oldest first.
#[derive(Default)]
pub struct History {
    vitals: Vitals,
    pub cpu: Vec<f32>,
    pub memory: Vec<f32>,
    pub last: Load_,
    /// When the last one was taken.
    at: Option<f64>,
}
impl History {
    /// Take a reading if one is due at `t`. True when it was.
    pub fn read(&mut self, t: f64) -> bool {
        if self.at.is_some_and(|at| t - at < EVERY - 0.05) {
            return false;
        }
        // After a pause the last one is too old to stand beside this one:
        // what came between was not seen.
        let stale = self.at.is_none_or(|at| t - at > EVERY * 3.);
        self.at = Some(t);
        let now = self.vitals.read();
        if stale {
            self.cpu.clear();
            self.memory.clear();
            // Processor load is what was done between two readings.
            self.last = Load_ {
                cpu: self.last.cpu,
                ..now
            };
            return true;
        }
        self.push(now);
        true
    }
    pub fn push(&mut self, now: Load_) {
        self.last = now;
        for (list, v) in [(&mut self.cpu, now.cpu), (&mut self.memory, now.memory)] {
            if list.len() == KEPT {
                list.remove(0);
            }
            list.push(v)
        }
    }
}

#[derive(Default)]
pub struct Load {
    cpu: Vec<f32>,
    memory: Vec<f32>,
    now: Load_,
    used: String,
    whole: String,
    /// The two gauges on their way to the reading, while someone looks.
    seen: (Spring, Spring),
    here: bool,
}
impl Load {
    fn ring(&self, v: &View, (x, y, r): (f32, f32, f32), width: f32, share: f32, hue: u32) {
        v.c.ring_gauge(
            RingGauge {
                x,
                y,
                r,
                width,
                value: share,
                done: 0.,
            },
            v.phase,
            hue,
            v.p,
        )
    }
    /// A figure in the middle of a ring, with what it is under it.
    fn inside(&self, v: &View, (x, y): (f32, f32), share: f32, label: &str, height: f32) {
        let text = Percent::new(share);
        let wide = v.figure_width(&text, height);
        v.figure(&text, (x - wide / 2.).round(), y - height / 2. - 4., height);
        v.centre(
            label,
            x - 40.,
            y + height / 2. + 8.,
            80.,
            (TINY, 1),
            v.quiet(),
        )
    }
    /// The memory in the second colour: ink, so the two are told apart by
    /// more than their place.
    fn second(&self, v: &View) -> u32 {
        if v.p.light {
            0x3a3f4c
        } else {
            0xcfd3de
        }
    }
    /// A name, a percentage, and what is drawn under them.
    fn row(&self, v: &View, name: &str, share: f32, (x, y, w): (f32, f32, f32)) {
        v.text(name, x, y, w - 44., (LABEL, 1), v.quiet());
        v.right(
            &Percent::new(share),
            x + w,
            y,
            44.,
            (LABEL, 1 | TABULAR),
            WHITE,
        )
    }
    fn trace(&self, v: &View, area: Box4, values: &[f32], hue: u32) {
        let c = v.c;
        let (x, y, w, h) = area;
        c.fill(x, c.snap(y + h), w, c.px, 0., WHITE, 0.14);
        if values.len() > 1 {
            // A short past stands at the right, where now is.
            let share = values.len() as f32 / KEPT as f32;
            let wide = (w - 4.) * share.max(0.1);
            c.trace((x + w - 4. - wide, y, wide, h), values, v.phase, hue, v.p)
        }
    }
    /// The last readings as bars, with now lit.
    fn bars(&self, v: &View, (x, y, w, h): Box4, values: &[f32], hue: u32) {
        let count = ((w / 11.) as usize).clamp(4, 28);
        let mut shown = [0.; 28];
        let from = values.len().saturating_sub(count);
        let have = &values[from..];
        let first = count - have.len();
        shown[first..count].copy_from_slice(have);
        v.c.bar_gauge((x, y, w, h), &shown[..count], Some(count - 1), hue, v.p)
    }
    fn small(&self, v: &View) {
        let at = v.at;
        let (cpu, memory) = (self.seen.0.x, self.seen.1.x);
        match at.face {
            BARS => {
                self.row(v, "Processor", self.now.cpu, (M, 26., at.room()));
                v.bar((M, 40., at.room(), 12.), cpu, v.hue);
                self.row(v, "Memory", self.now.memory, (M, 96., at.room()));
                v.bar((M, 110., at.room(), 12.), memory, self.second(v))
            }
            TRACE => {
                v.text("Processor", M, M + 6., at.room(), (LABEL, 1), v.quiet());
                v.figure(&Percent::new(self.now.cpu), M, 36., 28.);
                self.trace(v, (M, 84., at.room(), 60.), &self.cpu, v.hue)
            }
            _ => {
                self.ring(v, (82., 82., 58.), 7., cpu, v.hue);
                self.ring(v, (82., 82., 43.), 7., memory, self.second(v));
                let text = Percent::new(self.now.cpu);
                let height = 14.;
                let wide = v.figure_width(&text, height);
                v.figure(&text, (82. - wide / 2.).round(), 75., height);
            }
        }
    }
    fn medium(&self, v: &View) {
        let at = v.at;
        match at.face {
            BARS => {
                let w = (at.room() - 20.) / 2.;
                for (i, (name, share, values, hue)) in self.both(v).into_iter().enumerate() {
                    let x = M + i as f32 * (w + 20.);
                    self.row(v, name, share, (x, M + 6., w));
                    self.bars(v, (x, 38., w, 84.), values, hue)
                }
                self.memory(v, at.foot() - 6.)
            }
            TRACE => {
                for (i, (name, share, values, hue)) in self.both(v).into_iter().enumerate() {
                    let y = i as f32 * 68.;
                    v.text(name, M, y + 28., 76., (LABEL, 1), v.quiet());
                    v.figure(&Percent::new(share), M, y + 40., 21.);
                    self.trace(v, (104., y + 20., at.room() - 88., 44.), values, hue)
                }
            }
            _ => {
                self.ring(v, (72., 76., 46.), 8., self.seen.0.x, v.hue);
                self.inside(v, (72., 76.), self.now.cpu, "Processor", 14.);
                let hue = self.second(v);
                self.ring(v, (192., 76., 46.), 8., self.seen.1.x, hue);
                self.inside(v, (192., 76.), self.now.memory, "Memory", 14.);
                let x = 260.;
                let w = at.right() - x;
                v.text("In use", x, 48., w, (TINY, 1), v.quiet());
                v.text(&self.used, x, 66., w, (BODY, 1), WHITE);
                v.text("Of", x, 90., w, (TINY, 1), v.quiet());
                v.text(&self.whole, x, 108., w, (BODY, 1), WHITE)
            }
        }
    }
    fn both<'a>(&'a self, v: &View) -> [(&'static str, f32, &'a [f32], u32); 2] {
        [
            ("Processor", self.now.cpu, &self.cpu, v.hue),
            ("Memory", self.now.memory, &self.memory, self.second(v)),
        ]
    }
    fn memory(&self, v: &View, y: f32) {
        let x = M + v.wide(&self.used, (LABEL, 1)) + 4.;
        v.text(&self.used, M, y, 90., (LABEL, 1), WHITE);
        v.text("of", x, y, 16., (LABEL, 1), v.quiet());
        let x = x + v.wide("of", (LABEL, 1)) + 4.;
        v.text(&self.whole, x, y, 90., (LABEL, 1), WHITE);
        let x = x + v.wide(&self.whole, (LABEL, 1)) + 4.;
        v.text("in use", x, y, 60., (LABEL, 1), v.quiet())
    }
    fn large(&self, v: &View) {
        let at = v.at;
        if at.face == 0 {
            let x = at.w / 4.;
            for (i, (name, share, ..)) in self.both(v).into_iter().enumerate() {
                let x = x + 4. + i as f32 * (at.w / 2. - 8.);
                let (seen, hue) = if i == 0 {
                    (self.seen.0.x, v.hue)
                } else {
                    (self.seen.1.x, self.second(v))
                };
                self.ring(v, (x, 86., 54.), 9., seen, hue);
                self.inside(v, (x, 86.), share, name, 21.)
            }
            v.rule(164.);
            v.text("The last two minutes", M, 184., 200., (LABEL, 1), v.quiet());
            let h = at.foot() - 24. - 204.;
            self.trace(v, (M, 200., at.room(), h), &self.cpu, v.hue);
            return self.memory(v, at.foot() - 6.);
        }
        let h = ((at.h - 2. * M - 30.) / 2.).floor();
        for (i, (name, share, values, hue)) in self.both(v).into_iter().enumerate() {
            let y = M + i as f32 * (h + 6.);
            v.text(name, M, y + 8., 120., (LABEL, 1), v.quiet());
            v.figure(&Percent::new(share), M, y + 22., 28.);
            let area = (M, y + 60., at.room(), h - 72.);
            if at.face == BARS {
                self.bars(v, area, values, hue)
            } else {
                self.trace(v, area, values, hue)
            }
        }
        self.memory(v, at.foot() - 6.)
    }
}
impl Part for Load {
    fn feed(&mut self, s: &Sources, _: &Plan) -> bool {
        let now = s.vitals.last;
        if now == self.now && s.vitals.cpu.len() == self.cpu.len() {
            return false;
        }
        self.cpu.clone_from(&s.vitals.cpu);
        self.memory.clone_from(&s.vitals.memory);
        self.now = now;
        self.used = files::size(now.memory_used);
        self.whole = files::size(now.memory_total);
        true
    }
    fn due(&self, _: &Sources, _: &Plan) -> f64 {
        EVERY
    }
    fn step(&mut self, dt: f32, motion: Motion) -> bool {
        // With nobody there the gauges take the reading at once. A glide on
        // every one of them would keep the PC busy to say how busy it is.
        let still = motion == Motion::Reduced || !self.here;
        self.seen.0.step(self.now.cpu, 9., dt, still)
            | self.seen.1.step(self.now.memory, 9., dt, still)
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn point(&mut self, _: Option<Action>, here: bool) -> bool {
        self.here = here;
        false
    }
    fn lights(&self) -> (bool, bool) {
        (true, false)
    }
    fn draw(&self, v: &View) {
        if self.now.memory_total == 0 {
            return v.empty(
                Glyph::Sliders,
                "Reading",
                "The first reading takes two seconds",
            );
        }
        match v.at.size {
            WidgetSize::Small => self.small(v),
            WidgetSize::Medium => self.medium(v),
            WidgetSize::Large => self.large(v),
        }
    }
    fn glance(&self) -> Glance {
        Glance {
            label: "Processor".into(),
            figure: Percent::new(self.now.cpu).to_owned(),
            words: format!("Memory {}", &*Percent::new(self.now.memory)),
            picture: if self.cpu.len() > 1 {
                Picture::Trace(self.cpu.clone())
            } else {
                Picture::Ring(self.now.cpu)
            },
            action: Action::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readings_are_two_seconds_apart_and_old_ones_go() {
        let mut h = History::default();
        assert!(h.read(10.) && !h.read(11.) && h.read(12.));
        for i in 0..80 {
            h.push(Load_ {
                cpu: i as f32 / 100.,
                ..Default::default()
            })
        }
        assert_eq!((h.cpu.len(), h.cpu[0], h.cpu[59]), (KEPT, 0.2, 0.79));
        // Nobody looked for a minute, so what was kept is not the past.
        assert!(h.read(80.) && h.cpu.is_empty());
        assert!(h.last.memory_total > 0)
    }
}
