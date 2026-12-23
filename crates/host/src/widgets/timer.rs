//! The focus timer: a ring that closes, a rule of ticks, or a point for
//! every minute that is left. The large one adds the week.
use super::focus::{Day, Now, Stage, LENGTHS, MINUTE};
use super::*;

const TICKS: usize = 1;
const POINTS: usize = 2;
/// Seconds a session that ends takes to leave, and its check to come.
const CLOSE: f32 = 0.5;

#[derive(Clone, PartialEq)]
struct Facts {
    now: Now,
    name: String,
    /// The length the next session starts with, in minutes.
    chosen: u16,
    /// What the line under the name says: when it ends, or how it stands.
    says: String,
    today: String,
    /// How long the session is.
    length: String,
    week: [f32; 7],
    /// The column of today, and the weekday the week starts on.
    day: usize,
    start: usize,
    total: String,
    /// The share of the week's aim that is done, where there is an aim.
    aim: Option<f32>,
}
impl Facts {
    /// The line beside a session under way. The large one says what today
    /// holds with the week, so there it is the length of the session.
    fn beside(&self, at: &Plan) -> (&'static str, &str) {
        if at.large() {
            ("Session", &self.length)
        } else {
            ("Today", &self.today)
        }
    }
}
pub struct Timer {
    facts: Option<Facts>,
    figure: Reading,
    /// How the session stood when it ended, and how far its end has come.
    from: Stage,
    close: Spring,
    /// How far the ring of a success has travelled.
    ripple: f32,
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            facts: None,
            figure: Reading::default(),
            from: Stage::Running,
            close: Spring::default(),
            ripple: 1.,
        }
    }
}
/// The time left as a clock counts it: `24:32`, or `1:05:00`.
pub fn countdown(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}
/// The box the ring or the points stand in, in every size.
const FACE: f32 = SIDE;
/// The middle and the radius of the ring, and the width of its band.
const RING: (f32, f32) = (82., 58.);
const BAND: f32 = 8.;
/// Where the words and the buttons beside it start.
const BESIDE: f32 = 160.;
/// The size of a button, and of the first one in a small widget.
const BUTTON: f32 = 32.;

/// The length after this one, round to the first.
fn following(minutes: u16) -> u16 {
    LENGTHS
        .into_iter()
        .find(|n| *n > minutes)
        .unwrap_or(LENGTHS[0])
}

impl Timer {
    /// Where the figure of a small one can be clicked.
    fn figure_box(at: &Plan) -> Box4 {
        match at.face {
            TICKS => (M - 6., 32., at.room() + 12., 46.),
            POINTS => (M - 6., 114., 92., 36.),
            _ => (40., 46., 84., 36.),
        }
    }
    fn value(now: &Now) -> f32 {
        match now.stage {
            Stage::Idle => 0.,
            Stage::Done => 1.,
            _ => 1. - now.left as f32 / now.total.max(1) as f32,
        }
    }
    /// What is left to see of a session that has ended, and how much of its
    /// check. The one is gone before the other comes.
    fn turn(&self) -> (f32, f32) {
        let x = 2. * self.close.x;
        ((1. - x).clamp(0., 1.), (x - 1.).clamp(0., 1.))
    }
    fn ring(&self, v: &View, f: &Facts) {
        let (show, done) = self.turn();
        let (at, r) = RING;
        v.c.ring_gauge(
            RingGauge {
                x: at,
                y: at,
                r,
                width: BAND,
                value: Self::value(&f.now),
                done,
            },
            v.phase.filter(|_| f.now.stage == Stage::Running),
            v.hue,
            v.p,
        );
        if show > 0. {
            v.c.fade(show, || {
                let height = v.fit(&self.figure.text, 84., 21.);
                let wide = v.figure_width(&self.figure.text, height);
                // The button of the small one stands under the figure.
                let top = if v.at.small() { 56. } else { at - height / 2. };
                self.figure.draw(v, (at - wide / 2.).round(), top, height);
            })
        }
    }
    /// A point for each minute of the session. The ones that are left are
    /// lit, and the one in hand fades as it goes.
    fn points(&self, v: &View, f: &Facts, (x, y, w, h): Box4) {
        let c = v.c;
        let count = (f.now.total as f32 / MINUTE as f32).ceil().max(1.) as usize;
        let (cols, rows, pitch) = grid(count, w, h);
        let pitch = c.grid(pitch.floor());
        let left = f.now.left as f32 / MINUTE as f32;
        let done = f.now.stage == Stage::Done;
        let rest = v.waiting();
        // It stands in the middle of its box, whatever the length.
        let x = x + (w - cols as f32 * pitch) / 2.;
        let y = y + (h - rows as f32 * pitch) / 2.;
        c.print(x, y, (cols, rows), pitch, 1., |i, j| {
            let n = j * cols + i;
            if n >= count {
                return Tone::NONE;
            }
            // They go out from the last to the first.
            let on = if done {
                1.
            } else {
                (left - n as f32).clamp(0., 1.)
            };
            if on <= 0. {
                return rest;
            }
            Tone::new(
                rest.light + (0.86 - rest.light) * on,
                if on > 0.2 { v.hue } else { rest.color },
            )
        })
    }
    /// The line under the name, or what the button under the pointer does.
    fn says<'a>(&self, v: &View, f: &'a Facts) -> &'a str {
        match v.over.target {
            Some(action) if action != Action::Open && !matches!(action, Action::Length(_)) => {
                action.label()
            }
            _ => &f.says,
        }
    }
    fn buttons(&self, v: &View, f: &Facts) {
        match f.now.stage {
            Stage::Idle => {
                if v.at.small() {
                    return v.round(Action::Start, Glyph::Play, true);
                }
                v.go(Action::Start, "Start", Glyph::Play);
                for minutes in LENGTHS {
                    let label = Count::new(minutes.into());
                    v.chip(Action::Length(minutes), &label, None, minutes == f.chosen)
                }
            }
            Stage::Running | Stage::Paused => Self::going(v, f.now.stage),
            // The ring closes into a check of its own. Elsewhere one takes
            // the place of the first button.
            Stage::Done => {
                let (at, (show, done)) = (v.at, self.turn());
                if show > 0. {
                    // They answer no more, so they are not among the places
                    // of the widget.
                    let mut spots = Vec::new();
                    Self::places(&at, self.from, f.chosen, &mut spots);
                    let v = View {
                        spots: &spots,
                        pressed: None,
                        ..*v
                    };
                    return v.c.fade(show, || Self::going(&v, self.from));
                }
                let (x, y) = match (at.face, at.small()) {
                    (TICKS, true) => (at.right() - 36., 112.),
                    (TICKS, false) => (at.right() - 36., 40.),
                    (POINTS, true) => (at.right() - 36., 114.),
                    (POINTS, false) => (BESIDE, 110.),
                    _ => return,
                };
                v.c.fade(done, || {
                    v.c.disc(x + 18., y + 18., 18., 18., v.hue, 1.);
                    let ink = calendar::on_accent(v.hue);
                    v.c.inked(false, || v.c.glyph(Glyph::Check, x + 9., y + 9., 18., ink))
                })
            }
        }
    }
    /// The buttons of a session under way.
    fn going(v: &View, stage: Stage) {
        if stage == Stage::Paused {
            v.round(Action::Resume, Glyph::Play, true)
        } else {
            v.round(Action::Pause, Glyph::Pause, true)
        }
        v.chip(Action::AddFive, "+5", None, false);
        v.round(Action::Finish, Glyph::Check, false);
        v.round(Action::Discard, Glyph::Trash, false)
    }
    /// Where the buttons are at a stage.
    fn places(at: &Plan, stage: Stage, chosen: u16, out: &mut Vec<Spot>) {
        let mut put = |action, x: f32, y: f32, w: f32, h: f32| {
            out.push(Spot {
                action,
                at: (x, y, w, h),
            })
        };
        let first = match stage {
            Stage::Idle => Some(Action::Start),
            Stage::Running => Some(Action::Pause),
            Stage::Paused => Some(Action::Resume),
            Stage::Done => None,
        };
        let going = matches!(stage, Stage::Running | Stage::Paused);
        if at.small() && stage == Stage::Idle {
            // There is no room for the four lengths, so the figure turns
            // through them.
            let (x, y, w, h) = Self::figure_box(at);
            put(Action::Length(following(chosen)), x, y, w, h)
        }
        match (at.size, at.face, first) {
            (_, _, None) => {}
            (WidgetSize::Small, TICKS, Some(first)) => {
                put(first, M, 112., 36., 36.);
                if going {
                    put(Action::AddFive, 60., 114., 44., BUTTON);
                    put(Action::Finish, 112., 112., 36., 36.)
                }
            }
            (WidgetSize::Small, POINTS, Some(first)) => {
                put(first, at.right() - 36., 114., 36., 36.)
            }
            (WidgetSize::Small, _, Some(first)) => put(first, 64., 86., 36., 36.),
            (_, TICKS, Some(first)) => {
                if going {
                    let x = at.right() - 4. * BUTTON - 24.;
                    put(first, x, 42., BUTTON, BUTTON);
                    put(Action::AddFive, x + 36., 42., 44., BUTTON);
                    put(Action::Finish, x + 84., 42., BUTTON, BUTTON);
                    put(Action::Discard, x + 120., 42., BUTTON, BUTTON)
                } else {
                    put(first, at.right() - 96., 42., 96., BUTTON);
                    let step = (at.room() + 8.) / 4.;
                    for (i, n) in LENGTHS.into_iter().enumerate() {
                        put(Action::Length(n), M + step * i as f32, 122., step - 8., 28.)
                    }
                }
            }
            (_, _, Some(first)) => {
                if going {
                    put(first, BESIDE, 110., 36., 36.);
                    put(Action::AddFive, BESIDE + 44., 112., 44., BUTTON);
                    put(Action::Finish, BESIDE + 96., 112., BUTTON, BUTTON);
                    put(Action::Discard, BESIDE + 132., 112., BUTTON, BUTTON)
                } else {
                    let w = at.right() - BESIDE;
                    let step = (w + 5.) / 4.;
                    for (i, n) in LENGTHS.into_iter().enumerate() {
                        put(
                            Action::Length(n),
                            BESIDE + step * i as f32,
                            68.,
                            step - 5.,
                            28.,
                        )
                    }
                    put(first, BESIDE, 112., w, BUTTON)
                }
            }
        }
    }
    /// What a small one says of a session that is done.
    fn logged(&self, v: &View, f: &Facts, y: f32) {
        v.c.fade(self.turn().1, || {
            v.text(&f.says, M, y, 92., (LABEL, 1), WHITE)
        })
    }
    fn small(&self, v: &View, f: &Facts) {
        let at = v.at;
        if f.now.stage == Stage::Idle {
            let next = Action::Length(following(f.chosen));
            v.lit(next, Self::figure_box(&at), 10.)
        }
        match at.face {
            TICKS => {
                v.text(&f.name, M, M + 6., at.room(), (LABEL, 1), v.quiet());
                let height = v.fit(&self.figure.text, at.room(), 35.);
                self.figure.draw(v, M, 38., height);
                self.ticks(v, f, (M, 86., at.room(), 12.));
                if f.now.stage == Stage::Done {
                    self.logged(v, f, 130.)
                }
            }
            POINTS => {
                self.points(v, f, (M, M, at.room(), 88.));
                if f.now.stage == Stage::Done {
                    self.logged(v, f, 132.)
                }
                let show = self.turn().0;
                if show > 0. {
                    let height = v.fit(&self.figure.text, 90., 21.);
                    v.c.fade(show, || {
                        self.figure.draw(v, M, 122., height);
                    })
                }
            }
            _ => self.ring(v, f),
        }
    }
    fn ticks(&self, v: &View, f: &Facts, area: Box4) {
        v.c.tick_gauge(
            area,
            Self::value(&f.now),
            v.phase.filter(|_| f.now.stage == Stage::Running),
            v.hue,
            v.p,
        )
    }
    /// The upper part of the medium and the large one.
    fn medium(&self, v: &View, f: &Facts) {
        let at = v.at;
        let right = at.right();
        if at.face == TICKS {
            let says = self.says(v, f);
            let wide = v.wide(says, (LABEL, 1)).min(150.) + 1.;
            v.right(says, right, M + 6., wide, (LABEL, 1), v.quiet());
            v.text(&f.name, M, M + 6., at.room() - wide - 12., (BODY, 1), WHITE);
            let height = v.fit(&self.figure.text, 156., 42.);
            self.figure.draw(v, M, 38. + (42. - height) / 2., height);
            self.ticks(v, f, (M, 94., at.room(), 14.));
            if f.now.stage != Stage::Idle {
                let (name, reads) = f.beside(&at);
                v.pair(name, reads, 138.)
            }
            return;
        }
        if at.face == POINTS {
            self.points(v, f, (M, M, 124., 104.));
            let height = v.fit(&self.figure.text, 124., 21.);
            let wide = v.figure_width(&self.figure.text, height);
            self.figure.draw(v, (78. - wide / 2.).round(), 127., height);
        } else {
            self.ring(v, f)
        }
        let w = right - BESIDE;
        v.text(&f.name, BESIDE, 26., w, (HEAD, 1), WHITE);
        v.text(self.says(v, f), BESIDE, 46., w, (LABEL, 1), v.quiet());
        if f.now.stage != Stage::Idle {
            let (name, reads) = f.beside(&at);
            v.text(name, BESIDE, 80., 60., (LABEL, 1), v.quiet());
            let x = BESIDE + v.wide(name, (LABEL, 1)) + 8.;
            v.text(reads, x, 80., right - x, (LABEL, 1 | TABULAR), WHITE)
        }
    }
    /// The week under it: a bar for each day, and the aim where there is one.
    fn week(&self, v: &View, f: &Facts) {
        let (at, quiet) = (v.at, v.quiet());
        v.rule(FACE + 4.);
        v.pair("This week", &f.total, 190.);
        let top = match f.aim {
            Some(share) => {
                v.bar((M, 204., at.room(), 8.), share, v.hue);
                224.
            }
            None => 208.,
        };
        let foot = at.foot();
        let area = (M, top, at.room(), foot - 44. - top);
        v.c.bar_gauge(area, &f.week, Some(f.day), v.hue, v.p);
        let step = at.room() / 7.;
        for col in 0..7 {
            let name = &when::DAYS[(f.start + col) % 7][..2];
            let x = M + step * col as f32;
            let ink = if col == f.day { WHITE } else { quiet };
            v.centre(name, x, foot - 32., step, (TINY, 1), ink)
        }
        v.pair("Today", &f.today, foot - 7.)
    }
}
/// The columns, the rows and the pitch in which `count` points fill the box
/// best.
fn grid(count: usize, w: f32, h: f32) -> (usize, usize, f32) {
    (1..=count)
        .map(|cols| {
            let rows = count.div_ceil(cols);
            (cols, rows, (w / cols as f32).min(h / rows as f32))
        })
        // A short session is a few points and not a few plates.
        .map(|(cols, rows, pitch)| (cols, rows, pitch.min(26.)))
        .max_by(|a, b| a.2.total_cmp(&b.2).then(b.1.cmp(&a.1)))
        .unwrap_or((1, 1, 26.))
}
/// `1h 20m  ·  3 sessions`.
fn day_text(day: Day) -> String {
    match day.sessions {
        0 if day.minutes == 0 => "Nothing yet".into(),
        1 => format!("{}  ·  1 session", length(day.minutes)),
        n => format!("{}  ·  {n} sessions", length(day.minutes)),
    }
}
impl Part for Timer {
    fn feed(&mut self, s: &Sources, _: &Plan) -> bool {
        let now = s.focus.now(s.ms);
        let today = s.today();
        let start = when::week_start(today, s.prefs.measurement_system);
        let week = s.focus.log.week(start);
        let minutes: u32 = week.iter().map(|d| d.minutes).sum();
        let goal = u32::from(s.prefs.focus_goal_hours);
        // The tallest bar is the best day, and never less than an hour.
        let most = week.iter().map(|d| d.minutes).max().unwrap_or(0).max(60) as f32;
        let facts = Facts {
            name: if now.name.is_empty() {
                "Focus".into()
            } else {
                first_line(&now.name).to_owned()
            },
            chosen: s.focus.minutes,
            says: match now.stage {
                Stage::Idle => "Ready".into(),
                Stage::Paused => "Paused".into(),
                Stage::Running => {
                    let (_, end) = when::due_text(s.ms + now.left, today, s.prefs);
                    format!("Ends {end}")
                }
                Stage::Done => {
                    let minutes = (now.total + MINUTE / 2) / MINUTE;
                    format!("Logged {}", length(minutes as u32))
                }
            },
            today: day_text(s.focus.log.day(today)),
            length: length(now.total.div_ceil(MINUTE) as u32),
            week: week.map(|d| d.minutes as f32 / most),
            day: (today - start) as usize,
            start: when::weekday(start),
            total: match goal {
                0 => length(minutes),
                goal => format!("{} of {goal}h", length(minutes)),
            },
            aim: (goal > 0).then(|| (minutes as f32 / (goal * 60) as f32).min(1.)),
            now,
        };
        let same = self.facts.as_ref() == Some(&facts);
        if same {
            return false;
        }
        let was = self.facts.as_ref().map(|f| f.now.stage);
        let done = facts.now.stage == Stage::Done;
        if let Some(was) = was.filter(|w| done && *w != Stage::Done) {
            self.from = was;
            self.ripple = 0.;
            self.close = Spring::default()
        } else if !done {
            self.close = Spring::default()
        }
        // A count is not a change to play. It simply reads the next second.
        self.figure.put(&countdown(facts.now.left));
        self.facts = Some(facts);
        true
    }
    fn due(&self, s: &Sources, _: &Plan) -> f64 {
        match &self.facts {
            Some(f) if f.now.stage == Stage::Running => {
                (f.now.left.saturating_sub(1) % 1000 + 1) as f64 / 1000.
            }
            // The day turns, and with it Today.
            _ => {
                86_400.
                    - f64::from(s.now.wHour) * 3600.
                    - f64::from(s.now.wMinute) * 60.
                    - f64::from(s.now.wSecond)
            }
        }
    }
    fn step(&mut self, dt: f32, motion: Motion) -> bool {
        let still = motion == Motion::Reduced;
        let done = self
            .facts
            .as_ref()
            .is_some_and(|f| f.now.stage == Stage::Done);
        self.ripple = if still {
            1.
        } else {
            (self.ripple + dt / RIPPLE).min(1.)
        };
        (done && self.close.fade(true, CLOSE, CLOSE, dt, still)) | (self.ripple < 1.)
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        if let Some(f) = &self.facts {
            Self::places(at, f.now.stage, f.chosen, out);
            out.push(Spot {
                action: Action::Open,
                at: (0., 0., at.w, at.h),
            })
        }
    }
    fn lights(&self) -> (bool, bool) {
        let running = self
            .facts
            .as_ref()
            .is_some_and(|f| f.now.stage == Stage::Running);
        (running, false)
    }
    fn draw(&self, v: &View) {
        let Some(f) = &self.facts else {
            return;
        };
        if v.at.small() {
            self.small(v, f)
        } else {
            self.medium(v, f)
        }
        self.buttons(v, f);
        if v.at.large() {
            self.week(v, f)
        }
        if self.ripple < 1. {
            let at = v.at;
            let middle = if at.face == TICKS {
                (at.w / 2., 98.)
            } else {
                (RING.0, RING.0)
            };
            v.c.success_ripple(middle, (0., 0., at.w, at.h), at.r, self.ripple, v.hue, v.p)
        }
    }
    fn natural(&self, _: &Plan) -> f32 {
        340.
    }
    fn glance(&self) -> Glance {
        let f = self.facts.as_ref();
        let stage = f.map_or(Stage::Idle, |f| f.now.stage);
        Glance {
            label: f.map_or_else(String::new, |f| match stage {
                Stage::Idle => String::new(),
                _ => f.name.clone(),
            }),
            figure: self.figure.text.clone(),
            words: f.map_or_else(String::new, |f| match stage {
                Stage::Idle => format!("Today  {}", f.today),
                _ => f.says.clone(),
            }),
            picture: Picture::Ring(f.map_or(0., |f| Self::value(&f.now))),
            action: match stage {
                Stage::Idle => Action::Start,
                Stage::Running => Action::Pause,
                Stage::Paused => Action::Resume,
                Stage::Done => Action::Open,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minutes_fill_their_box_whatever_the_length() {
        for count in 1..=240 {
            let (cols, rows, pitch) = grid(count, 132., 88.);
            assert!(cols * rows >= count && (rows - 1) * cols < count, "{count}");
            assert!(cols as f32 * pitch <= 132.01 && rows as f32 * pitch <= 88.01);
            assert!(pitch >= 6., "{count}: {pitch}")
        }
        assert_eq!(grid(25, 88., 88.).0, 5)
    }
    #[test]
    fn the_lengths_follow_each_other_round() {
        let round: Vec<_> = LENGTHS.into_iter().map(following).collect();
        assert_eq!(round, [25, 45, 60, 15]);
        // A length from elsewhere joins them.
        assert_eq!((following(20), following(240)), (25, 15))
    }
    #[test]
    fn a_session_is_gone_before_its_check_comes() {
        let mut timer = Timer::default();
        assert_eq!(timer.turn(), (1., 0.));
        for step in 0..=100 {
            timer.close.x = step as f32 / 100.;
            let (left, check) = timer.turn();
            assert!(left == 0. || check == 0., "{step}: {left} {check}")
        }
        assert_eq!(timer.turn(), (0., 1.))
    }
    #[test]
    fn countdowns_read_the_second_they_are_in() {
        for (ms, text) in [
            (25 * MINUTE, "25:00"),
            (25 * MINUTE - 1, "25:00"),
            (24 * MINUTE + 59_000, "24:59"),
            (1, "0:01"),
            (0, "0:00"),
            (65 * MINUTE, "1:05:00"),
        ] {
            assert_eq!(countdown(ms), text)
        }
    }
}
