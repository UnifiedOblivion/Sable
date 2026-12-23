//! The clock: digits, a dial, digits that turn over, and points that fill
//! with the minutes of the hour.
use super::*;

const DIAL: usize = 1;
const FLIP: usize = 2;
const POINTS: usize = 3;

#[derive(Clone, Default, PartialEq)]
struct Facts {
    digits: String,
    half: String,
    day: String,
    date: String,
    week: String,
    /// Seconds since midnight.
    time: u32,
    /// What is due next: when, and what it is.
    next: Vec<(String, String)>,
}
#[derive(Default)]
pub struct Clock {
    facts: Facts,
    time: Reading,
    /// The pointer is on the dial, so it has a second hand.
    here: bool,
}
impl Clock {
    /// The line under the time: what is next, or that nothing is.
    fn next(&self, v: &View, y: f32) {
        match self.facts.next.first() {
            Some((due, body)) => v.pair(body, due, y),
            None => v.text("Nothing due", M, y, v.at.room(), (LABEL, 1), v.quiet()),
        }
    }
    fn heading(&self, v: &View, y: f32) {
        let f = &self.facts;
        let at = &v.at;
        if at.small() {
            v.text(&f.day, M, y, at.room() - 28., (LABEL, 1), v.quiet());
            return v.right(&f.half, at.right(), y, 28., (LABEL, 1), v.quiet());
        }
        v.text(&f.day, M, y, 110., (HEAD, 1), WHITE);
        let x = M + v.wide(&f.day, (HEAD, 1)) + 8.;
        v.text(&f.date, x, y, at.right() - x - 70., (LABEL, 1), v.quiet());
        v.right(&f.week, at.right(), y, 64., (LABEL, 1), v.quiet())
    }
    /// The time as tall as the box has room for, with the half of the day
    /// at its foot. Returns where it ends.
    fn digits(&self, v: &View, top: f32, room: f32, most: f32) -> f32 {
        let (f, at) = (&self.facts, &v.at);
        let beside = if at.small() || f.half.is_empty() {
            0.
        } else {
            30.
        };
        let height = v.fit(&f.digits, at.room() - beside, most);
        let top = (top + (room - height) / 2.).round();
        let right = self.time.draw(v, M, top, height);
        if beside > 0. {
            v.text(
                &f.half,
                right + 8.,
                top + height - 5.,
                24.,
                (BODY, 1),
                v.quiet(),
            )
        }
        top + height
    }
    fn flips(&self, v: &View, top: f32, room: f32) {
        let (c, f) = (v.c, &self.facts);
        let beside = if f.half.is_empty() { 0. } else { 28. };
        let wide = v.at.room() - beside;
        let mut height = room;
        while c.flip_width(&f.digits, height, v.p) > wide {
            height -= 4.
        }
        let top = (top + (room - height) / 2.).round();
        c.flip(&f.digits, self.time.change(), (M, top), height, v.hue, v.p);
        let x = M + c.flip_width(&f.digits, height, v.p) + 8.;
        if beside > 0. {
            // On the foot of the cards, or of the digits where there are none.
            let foot = if v.p.focus { height * 0.78 } else { height };
            v.text(&f.half, x, top + foot - 7., 24., (BODY, 1), v.quiet())
        }
    }
    /// Hours over minutes, for the small one.
    fn stacked(&self, v: &View) {
        let (c, f) = (v.c, &self.facts);
        // Two cards over two cards, so an hour of one digit has its nought.
        let (hours, minutes) = self.time.text.split_once(':').unwrap_or_default();
        let was = self.time.change();
        let was = was.and_then(|(old, t)| old.split_once(':').map(|(h, m)| (h, m, t)));
        let height = 62.;
        let wide = c.flip_width("00", height, v.p);
        let left = if f.half.is_empty() {
            ((v.at.w - wide) / 2.).round()
        } else {
            M
        };
        for (text, old, top) in [
            (hours, was.map(|(h, _, t)| (h, t)), M),
            (minutes, was.map(|(_, m, t)| (m, t)), M + height + 8.),
        ] {
            let x = left + wide - c.flip_width(text, height, v.p);
            c.flip(text, old, (x, top), height, v.hue, v.p)
        }
        let right = v.at.right();
        v.right(&f.half, right, v.at.foot() - 7., 30., (BODY, 1), v.quiet())
    }
    fn dial(&self, v: &View, x: f32, y: f32, r: f32) {
        v.c.dial(
            Dial {
                x,
                y,
                r,
                time: self.facts.time as f32,
                seconds: self.here,
            },
            v.hue,
            v.p,
        )
    }
    /// A point for every minute of the hour, lit as they go.
    fn minutes(&self, v: &View, (x, y, w): (f32, f32, f32), cols: usize) {
        let c = v.c;
        let gone = (self.facts.time / 60 % 60) as usize;
        let pitch = c.grid((w / cols as f32).floor());
        let rest = v.waiting();
        c.print(x, y, (cols, 60 / cols), pitch, 1., |i, j| {
            let n = j * cols + i;
            if n < gone {
                // The hour behind fades, and the minute just gone is lit.
                let near = 1. - (gone - 1 - n) as f32 / 60.;
                Tone::new(0.4 + 0.5 * near, v.hue)
            } else if n == gone {
                Tone::new(0.95, v.p.ink())
            } else {
                rest
            }
        })
    }
    /// The day as a rule of ticks with its hours.
    fn day(&self, v: &View, y: f32) {
        let (c, at) = (v.c, &v.at);
        c.tick_gauge(
            (M, y, at.room(), 16.),
            self.facts.time as f32 / 86_400.,
            None,
            v.hue,
            v.p,
        );
        let twelve = !self.facts.half.is_empty();
        let names = if twelve {
            ["12 AM", "6 AM", "Noon", "6 PM"]
        } else {
            ["0", "6", "12", "18"]
        };
        for (i, name) in names.into_iter().enumerate() {
            let x = M + at.room() * i as f32 / 4.;
            v.text(name, x, y + 28., 60., (TINY, 1), v.quiet())
        }
    }
    /// Everything of the large one that lies under the time.
    fn story(&self, v: &View, top: f32) {
        self.day(v, top);
        v.rule(top + 44.);
        let rows = ((v.at.foot() - top - 48.) / 28.) as usize;
        if self.facts.next.is_empty() {
            return self.next(v, top + 64.);
        }
        for (i, (due, body)) in self.facts.next.iter().take(rows).enumerate() {
            v.pair(body, due, top + 64. + i as f32 * 28.)
        }
    }
}
impl Part for Clock {
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn feed(&mut self, s: &Sources, at: &Plan) -> bool {
        let (digits, half) = when::clock(&s.now, s.prefs.clock_format);
        let today = s.today();
        let units = s.prefs.measurement_system;
        let mut time = u32::from(s.now.wHour) * 3600 + u32::from(s.now.wMinute) * 60;
        if self.here && at.face == DIAL {
            time += u32::from(s.now.wSecond)
        }
        let facts = Facts {
            day: when::DAYS[when::weekday(today)].into(),
            date: when::day_text(today, units),
            week: format!("Week {}", when::week(today)),
            time,
            next: s
                .ahead()
                .into_iter()
                .take(if at.large() { 4 } else { 1 })
                .map(|e| {
                    (
                        when::due_text(e.due, today, s.prefs).1,
                        first_line(&e.body).to_owned(),
                    )
                })
                .collect(),
            digits,
            half,
        };
        if at.face == FLIP && at.small() && facts.digits.len() < 5 {
            self.time.set(&format!("0{}", facts.digits))
        } else {
            self.time.set(&facts.digits)
        }
        let changed = facts != self.facts;
        self.facts = facts;
        changed
    }
    fn due(&self, s: &Sources, at: &Plan) -> f64 {
        if self.here && at.face == DIAL {
            1. - f64::from(s.now.wMilliseconds) / 1000.
        } else {
            s.minute()
        }
    }
    fn step(&mut self, dt: f32, motion: Motion) -> bool {
        self.time.update(dt, motion == Motion::Reduced)
    }
    fn point(&mut self, _: Option<Action>, here: bool) -> bool {
        std::mem::replace(&mut self.here, here) != here
    }
    fn draw(&self, v: &View) {
        let at = v.at;
        let forced = View {
            at: Plan { matrix: true, ..at },
            ..*v
        };
        let v = if at.face == POINTS { &forced } else { v };
        match (at.face, at.size) {
            (DIAL, WidgetSize::Small) => self.dial(v, SIDE / 2., SIDE / 2., 66.),
            (DIAL, WidgetSize::Medium) => {
                self.dial(v, SIDE / 2., SIDE / 2., 66.);
                let (x, w) = (SIDE + 12., at.right() - SIDE - 12.);
                let f = &self.facts;
                v.text(&f.day, x, 26., w, (HEAD, 1), WHITE);
                v.text(&f.date, x, 46., w, (LABEL, 1), v.quiet());
                let right = self.time.draw(v, x, 66., v.fit(&f.digits, w - 28., 28.));
                v.text(&f.half, right + 6., 88., 24., (LABEL, 1), v.quiet());
                match f.next.first() {
                    Some((due, body)) => {
                        v.text(due, x, 122., w, (TINY, 1), v.quiet());
                        v.text(body, x, 140., w, (BODY, 1), WHITE)
                    }
                    None => v.text("Nothing due", x, 140., w, (LABEL, 1), v.quiet()),
                }
            }
            (DIAL, WidgetSize::Large) => {
                self.dial(v, at.w / 2., 120., 100.);
                let f = &self.facts;
                v.text(&f.day, M, 248., 150., (HEAD, 1), WHITE);
                v.text(&f.date, M, 268., 180., (LABEL, 1), v.quiet());
                let height = 21.;
                let half = if f.half.is_empty() { 0. } else { 26. };
                let wide = v.figure_width(&f.digits, height);
                let right = self.time.draw(v, at.right() - half - wide, 246., height);
                v.text(&f.half, right + 6., 262., 24., (LABEL, 1), v.quiet());
                v.rule(290.);
                self.next(v, 310.)
            }
            (FLIP, WidgetSize::Small) => self.stacked(v),
            (_, WidgetSize::Small) => {
                self.heading(v, M + 6.);
                if at.face == POINTS {
                    self.digits(v, 34., 48., 42.);
                    self.minutes(v, (M, 90., 132.), 12)
                } else {
                    self.digits(v, 32., 100., 49.);
                    v.text(
                        &self.facts.date,
                        M,
                        at.foot() - 6.,
                        at.room(),
                        (BODY, 1),
                        WHITE,
                    )
                }
            }
            (face, WidgetSize::Medium) => {
                self.heading(v, M + 6.);
                match face {
                    FLIP => self.flips(v, 38., 80.),
                    POINTS => {
                        self.digits(v, 36., 60., 49.);
                        return self.minutes(v, (M, 104., 308.), 20);
                    }
                    _ => {
                        self.digits(v, 36., 88., 70.);
                    }
                }
                self.next(v, at.foot() - 6.)
            }
            (face, WidgetSize::Large) => {
                self.heading(v, M + 6.);
                if face == FLIP {
                    self.flips(v, 44., 92.)
                } else {
                    self.digits(v, 44., 92., 91.);
                }
                if face == POINTS {
                    self.minutes(v, (M, 152., 308.), 20);
                    v.rule(212.);
                    for (i, (due, body)) in self.facts.next.iter().take(3).enumerate() {
                        v.pair(body, due, 236. + i as f32 * 28.)
                    }
                    if self.facts.next.is_empty() {
                        self.next(v, 236.)
                    }
                } else {
                    self.story(v, 160.)
                }
            }
        }
    }
    fn glance(&self) -> Glance {
        let f = &self.facts;
        let next = f.next.first();
        Glance {
            label: f.day.clone(),
            figure: match f.half.as_str() {
                "" => f.digits.clone(),
                half => format!("{} {half}", f.digits),
            },
            words: next.map_or_else(|| f.date.clone(), |(due, body)| format!("{due}  {body}")),
            picture: Picture::Dial(f.time as f32),
            action: Action::Open,
        }
    }
}
