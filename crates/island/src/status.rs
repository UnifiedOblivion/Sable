//! What the Notch shows while it rests.
//!
//! The middle stays quiet, as hardware is. What lives there stands to either
//! side of it: at the leading end what it is, at the trailing end how it
//! stands. One activity has the line. A second keeps it company as one small
//! sign at the far end, and a third waits its turn.
use super::*;
use crate::body::MIDDLE;

/// The line as it stands when nothing is under way.
#[derive(Clone, PartialEq)]
pub struct Readout {
    pub time: String,
    pub date: String,
    /// The weather icon and the temperature. Each shows without the other.
    pub sky: Option<WeatherSky>,
    pub temp: String,
    /// The parts from left to right. An empty part takes no room.
    pub order: [NotchPart; 4],
    pub countdown: Option<Countdown>,
    /// Set the clock and the countdown in lit points.
    pub matrix: bool,
}
impl Default for Readout {
    fn default() -> Self {
        Self {
            time: String::new(),
            date: String::new(),
            sky: None,
            temp: String::new(),
            order: NotchPart::DEFAULTS,
            countdown: None,
            matrix: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Countdown {
    pub id: u64,
    pub seconds: u32,
    pub total: u32,
}
impl Countdown {
    fn share(self) -> f32 {
        self.seconds as f32 / self.total.max(1) as f32
    }
}
/// Something the shell has under way, or has to say about the PC, that no
/// other part of the Notch shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errand {
    /// An update on its way in, in hundredths.
    Update(u8),
    /// The charge left in a battery that is running out, in hundredths.
    LowBattery(u8),
    /// Files are being changed, however many jobs that takes: how far, in
    /// hundredths, once that is known.
    Files(Option<u8>),
    /// One of these jobs cannot go on without an answer.
    FilesAsk,
}
impl Errand {
    pub fn is_files(self) -> bool {
        matches!(self, Self::Files(_) | Self::FilesAsk)
    }
}
/// What the resting line can be about, the most pressing first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// What Ask does for the person or has just done, in words. They asked
    /// for it a moment ago and look here for it.
    Deed,
    /// An agent that cannot go on without an answer. A job with files that
    /// cannot comes right after it.
    Asking,
    Recording,
    Timer,
    Errand,
    /// An agent at work, or one that has just finished.
    Agent,
    Music,
    /// The words have been read, and what was done can still be taken back.
    /// It keeps whatever else there is company, before anything else does:
    /// it is gone in a few seconds.
    Undo,
}

/// One piece of the clock and weather. The icon and the temperature make one
/// piece while they stand side by side.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cell {
    Date,
    Clock,
    Sky,
    Temp,
    SkyTemp,
    TempSky,
}
/// A piece and the width it takes.
type Wide = (Cell, f32);
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Cell(Cell),
    /// What the activity is, how it stands, and the small sign of a second.
    Sign(Activity),
    Report(Activity),
    Second(Activity),
    /// What Ask does: what it is about, the words, and what stands at the
    /// very end, which is the one thing there to press.
    Deed,
    Words,
    /// The microphone is open for the answer to a question.
    Mic,
    Tail,
}
/// The sky and the temperature beside it as two pieces, so that each can go
/// its own way while the line changes.
fn apart((piece, x, w): (Piece, f32, f32)) -> [Option<(Piece, f32, f32)>; 2] {
    let (sky, temp) = (Piece::Cell(Cell::Sky), Piece::Cell(Cell::Temp));
    match piece {
        Piece::Cell(Cell::SkyTemp) => [Some((sky, x, 20.)), Some((temp, x + 23., w - 23.))],
        Piece::Cell(Cell::TempSky) => [Some((temp, x, w - 23.)), Some((sky, x + w - 20., 20.))],
        _ => [Some((piece, x, w)), None],
    }
}
/// The pieces at one end, from left to right, each with its width. At most
/// three of the clock and weather, with a report and a second sign.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Side {
    pieces: [(Piece, f32); 5],
    n: usize,
}
impl Side {
    fn new() -> Self {
        Self {
            pieces: [(Piece::Cell(Cell::Date), 0.); 5],
            n: 0,
        }
    }
    fn push(&mut self, piece: Piece, w: f32) {
        self.pieces[self.n] = (piece, w);
        self.n += 1
    }
    fn all(&self) -> &[(Piece, f32)] {
        &self.pieces[..self.n]
    }
    fn width(&self) -> f32 {
        let gaps = self.n.saturating_sub(1) as f32 * BESIDE;
        self.all().iter().map(|p| p.1).sum::<f32>() + gaps
    }
}
/// The line as it is laid out: what stands at either end.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ends {
    lead: Side,
    trail: Side,
    /// One piece with no other beside it stands in the middle.
    alone: bool,
    /// The least that is kept free between the two ends.
    quiet: f32,
}

/// Between two pieces, from the body's side to the first of them, and the
/// least the quiet middle keeps.
const BESIDE: f32 = 9.;
const PAD: f32 = 12.;
const QUIET: f32 = 34.;
/// The same after words, which are quiet enough themselves, and how much
/// further in the line stands over an open sheet.
const AFTER: f32 = 14.;
const INSET: f32 = 5.;
/// How tall the Notch rests with nothing on it, and with a line.
const IDLE: f32 = 24.;
const TALL: f32 = 32.;
/// The line is drawn about this height, in a frame that is then moved to
/// the middle of the body.
const MID: f32 = 12.;
/// Steps the meter goes through before it comes round, so that every one of
/// them can be kept once it is drawn.
const ROUND: u32 = 64;

/// The face of the clock and the countdown. A point is a whole number of
/// device pixels, so on a display at 100% the line is too low for points
/// that can be read and the interface face stands in.
#[derive(Clone, Copy)]
enum Figures {
    Text,
    Points,
}
impl Figures {
    const TALL: f32 = 10.;
    fn new(c: &Canvas, matrix: bool) -> Self {
        if matrix && c.points_fit(Self::TALL) {
            Self::Points
        } else {
            Self::Text
        }
    }
    fn width(self, c: &Canvas, text: &str) -> f32 {
        match self {
            Self::Text => c.measure(text, 13.5, 1 | TABULAR),
            Self::Points => c.matrix_width(text, Self::TALL),
        }
    }
    /// `text`, ending at `right` in the middle of the line.
    fn draw(self, c: &Canvas, text: &str, right: f32, ink: u32) {
        match self {
            Self::Text => c.text_right(text, right - 80., MID, 80., 13.5, 1 | TABULAR, ink),
            Self::Points => {
                let x = c.snap(right - self.width(c, text));
                let y = c.snap(MID - c.matrix_height(Self::TALL) / 2.);
                c.matrix_text(text, x, y, Self::TALL, ink, None)
            }
        }
    }
}
/// Hours, minutes and seconds, with the hours only where `long`.
fn figures(seconds: u32, long: bool, out: &mut [u8; 8]) -> &str {
    let seconds = seconds.min(86_400);
    *out = *b"00:00:00";
    for (i, n) in [
        (0, seconds / 3600),
        (3, seconds / 60 % 60),
        (6, seconds % 60),
    ] {
        out[i] += (n / 10) as u8;
        out[i + 1] += (n % 10) as u8
    }
    std::str::from_utf8(&out[if long { 0 } else { 3 }..]).unwrap_or_default()
}
/// A share in hundredths, with its sign.
fn percent(share: u8, out: &mut [u8; 4]) -> &str {
    let share = share.min(100);
    *out = [
        b'0' + share / 100,
        b'0' + share / 10 % 10,
        b'0' + share % 10,
        b'%',
    ];
    let from = match share {
        100 => 0,
        10.. => 1,
        _ => 2,
    };
    std::str::from_utf8(&out[from..]).unwrap_or_default()
}
/// The bars of the music meter at `step`, from 0 to 1. Each goes round a
/// whole number of times, so the last step leads back to the first.
fn meter(step: u32) -> [f32; 5] {
    const TURNS: [f32; 5] = [5., 3., 7., 4., 6.];
    std::array::from_fn(|i| {
        let at = step as f32 / ROUND as f32 * TAU;
        let beat = (at * 2.).sin() * 0.16;
        let own = (at * TURNS[i] + i as f32 * 1.9).sin() * 0.36;
        (0.5 + own + beat).clamp(0.12, 1.)
    })
}

impl Readout {
    /// The pieces in order, each with its width, and how many there are.
    fn cells(&self) -> ([Wide; 4], usize) {
        // Room for the figures: the icon takes 20 and stands 3 away.
        let figures = if self.temp.len() > 5 { 44. } else { 32. };
        let mut cells = [(Cell::Date, 0.); 4];
        let mut n = 0usize;
        for part in self.order {
            let cell = match part {
                NotchPart::Date if !self.date.is_empty() => (Cell::Date, 42.),
                NotchPart::Clock if !self.time.is_empty() => (Cell::Clock, self.clock_width()),
                NotchPart::Sky if self.sky.is_some() => (Cell::Sky, 20.),
                NotchPart::Temp if !self.temp.is_empty() => (Cell::Temp, figures),
                _ => continue,
            };
            match (n.checked_sub(1).map(|last| cells[last].0), cell.0) {
                (Some(Cell::Sky), Cell::Temp) => cells[n - 1] = (Cell::SkyTemp, 23. + figures),
                (Some(Cell::Temp), Cell::Sky) => cells[n - 1] = (Cell::TempSky, 23. + figures),
                _ if n < cells.len() => {
                    cells[n] = cell;
                    n += 1
                }
                _ => {}
            }
        }
        (cells, n)
    }
    fn clock_width(&self) -> f32 {
        if self.time.contains(' ') {
            61.
        } else {
            39.
        }
    }
    /// With nothing under way, all of it: divided where the two ends come
    /// closest to weighing the same.
    fn spread(&self) -> Ends {
        let (cells, n) = self.cells();
        let cells = &cells[..n];
        let (mut lead, mut trail) = (Side::new(), Side::new());
        let weigh = |cells: &[Wide]| cells.iter().map(|c| c.1).sum::<f32>();
        let uneven = |at: &usize| (weigh(&cells[..*at]) - weigh(&cells[*at..])).abs();
        let at = (1..n)
            .min_by(|a, b| uneven(a).total_cmp(&uneven(b)))
            .unwrap_or(n);
        for (i, (cell, w)) in cells.iter().enumerate() {
            let side = if i < at { &mut lead } else { &mut trail };
            side.push(Piece::Cell(*cell), *w)
        }
        Ends {
            lead,
            trail,
            alone: n == 1,
            quiet: if n == 1 { 0. } else { QUIET },
        }
    }
    fn draw_cell(&self, c: &Canvas, cell: Cell, x: f32, w: f32, dither: f32) {
        let sky = |x: f32| {
            if let Some(sky) = self.sky {
                c.weather_mark(sky, x, MID - 10., 20., 0., 0., dither)
            }
        };
        match cell {
            Cell::Date => c.text_center(&self.date, x - 3., MID, w + 6., 12., 1, LIGHT),
            Cell::Clock => {
                let set = Figures::new(c, self.matrix);
                if let Some((digits, ap)) = self.time.split_once(' ') {
                    // The figures and their half of the day stand in the
                    // middle of the cell together. The room is measured on
                    // noughts, so no minute moves them.
                    let noughts = if digits.len() > 4 { "00:00" } else { "0:00" };
                    let wide = set.width(c, noughts);
                    let left = x + (w - wide - 3. - c.measure(ap, 10., 1)) / 2.;
                    set.draw(c, digits, left + wide, WHITE);
                    c.text(ap, left + wide + 3., MID + 0.8, 20., 10., 1, LIGHT)
                } else {
                    let wide = set.width(c, &self.time);
                    set.draw(c, &self.time, x + (w + wide) / 2., WHITE)
                }
            }
            Cell::Sky => sky(x),
            Cell::Temp => c.text_center(&self.temp, x - 3., MID, w + 6., 12.5, 1, WHITE),
            Cell::SkyTemp => {
                sky(x);
                c.text(&self.temp, x + 24., MID, w - 20., 12.5, 1, WHITE)
            }
            // The same piece turned round.
            Cell::TempSky => {
                c.text_right(&self.temp, x - 4., MID, w - 20., 12.5, 1, WHITE);
                sky(x + w - 20.)
            }
        }
    }
}

impl Island {
    /// What the resting line is about, and what keeps it company.
    pub fn activities(&self) -> (Option<Activity>, Option<Activity>) {
        let agent = self.agent_ear().map(|s| match s.state {
            AgentStatus::Waiting | AgentStatus::Error => Activity::Asking,
            _ => Activity::Agent,
        });
        let asking = agent.filter(|a| *a == Activity::Asking);
        // What the words are about needs no sign beside them.
        let told = self.steps.files && self.steps.speaks();
        let errand = |asks: bool| {
            let errand = self.errand.filter(|e| (*e == Errand::FilesAsk) == asks);
            let errand = errand.filter(|e| !(told && e.is_files()));
            errand.map(|_| Activity::Errand)
        };
        let mut all = [
            asking,
            errand(true),
            self.recording.then_some(Activity::Recording),
            self.readout.countdown.map(|_| Activity::Timer),
            errand(false),
            agent.filter(|a| *a == Activity::Agent),
            (self.side_ears && self.playing).then_some(Activity::Music),
        ]
        .into_iter()
        .flatten();
        if self.steps.speaks() {
            // A question has the line alone, but one about files came by
            // itself and does not hide an agent that waits.
            let beside = |a: &Activity| told && *a == Activity::Asking;
            let second = all.next().filter(|a| self.steps.ask.is_none() || beside(a));
            return (Some(Activity::Deed), second);
        }
        if self.steps.lingers() {
            return match all.next() {
                Some(main) => (Some(main), Some(Activity::Undo)),
                None => (Some(Activity::Undo), None),
            };
        }
        (all.next(), all.next())
    }
    /// The line for what has it and what keeps that company.
    fn line(&self, (main, second): Pair) -> Ends {
        use Activity::*;
        let Some(main) = main else {
            return self.readout.spread();
        };
        let (mut lead, mut trail) = (Side::new(), Side::new());
        if main == Deed {
            lead.push(Piece::Deed, 20.);
            lead.push(Piece::Words, self.deed_words());
            if let Some(second) = second {
                trail.push(Piece::Second(second), 16.)
            }
            if self.steps.hears() {
                trail.push(Piece::Mic, 16.)
            }
            let tail = self.deed_tail();
            if tail > 0. {
                trail.push(Piece::Tail, tail)
            }
            return Ends {
                lead,
                trail,
                alone: false,
                quiet: AFTER,
            };
        }
        let long = |seconds: u32| if seconds >= 3600 { 62. } else { 38. };
        let (sign, report) = match main {
            Deed | Undo => (20., self.deed_tail()),
            Asking | Agent => (22., 20.),
            Recording => (14., long(self.elapsed as u32)),
            Timer => (20., long(self.readout.countdown.map_or(0, |t| t.total))),
            Errand => {
                let room = match self.errand {
                    Some(status::Errand::Files(None)) => 0.,
                    Some(status::Errand::FilesAsk) => 16.,
                    _ => 32.,
                };
                (20., room)
            }
            Music => (20., 18.),
        };
        let undo = main == Undo;
        lead.push(if undo { Piece::Deed } else { Piece::Sign(main) }, sign);
        // A timer and a recording have figures of their own. A clock beside
        // them would be one more number to tell apart. Beside anything else
        // all that is switched on stays where it stood: an agent or a song
        // can be there all day.
        if !matches!(main, Recording | Timer) {
            let rest = self.readout.spread();
            for (piece, w) in rest.lead.all() {
                lead.push(*piece, *w)
            }
            for (piece, w) in rest.trail.all() {
                trail.push(*piece, *w)
            }
        }
        if report > 0. {
            let piece = match undo {
                true => Piece::Tail,
                false => Piece::Report(main),
            };
            trail.push(piece, report)
        }
        match second {
            // It stands as it stood beside its words, in the same place.
            Some(Undo) => trail.push(Piece::Tail, self.deed_tail()),
            Some(second) => trail.push(Piece::Second(second), 16.),
            None => {}
        }
        Ends {
            lead,
            trail,
            alone: false,
            quiet: QUIET,
        }
    }
    /// The width of the line with all that is on it now.
    pub(super) fn line_wide(&self) -> f32 {
        let line = self.line(self.activities());
        let (lead, trail) = (line.lead.width(), line.trail.width());
        if lead + trail > 0. {
            lead + trail + line.quiet + 2. * PAD
        } else {
            0.
        }
    }
    /// How far in from the sides of the body the line stands.
    fn pad(&self) -> f32 {
        PAD + INSET * self.steps.open.x.clamp(0., 1.)
    }
    /// The size the Notch rests at, with the little it swells as the pointer
    /// comes near.
    pub(super) fn rest_size(&self) -> (f32, f32) {
        let near = self.peek_alpha.x;
        let wide = self.line_wide();
        if wide > 0. {
            let tall = if self.steps.speaks() {
                self.deed_tall()
            } else {
                TALL
            };
            return (self.rest_width.max(wide) + 10. * near, tall + 3. * near);
        }
        if self.style == NotchStyle::MinimalHairline {
            // The hairline opens into the full resting pill under the pointer.
            let w = self.rest_width;
            return (
                w * 4. / 7. + (w * 3. / 7. + 10.) * near,
                5. + (IDLE - 5.) * near,
            );
        }
        (self.rest_width + 10. * near, IDLE + 3. * near)
    }
    /// Each piece with its left edge and width, for a body `w` wide.
    fn places(&self, lives: Pair, w: f32) -> impl Iterator<Item = (Piece, f32, f32)> {
        let line = self.line(lives);
        let (from, to) = if line.alone {
            (MIDDLE - line.lead.width() / 2., 0.)
        } else {
            let half = w / 2. - self.pad();
            (MIDDLE - half, MIDDLE + half - line.trail.width())
        };
        [(line.lead, from), (line.trail, to)]
            .into_iter()
            .flat_map(|(side, from)| {
                let mut x = from;
                side.pieces.into_iter().take(side.n).map(move |(piece, w)| {
                    let at = x;
                    x += w + BESIDE;
                    (piece, at, w)
                })
            })
    }
    /// What a click at `x` on the resting line does.
    pub(super) fn rest_control(&self, x: f32) -> Control {
        if let Some(k) = self.deed_key_at(x) {
            return k;
        }
        let on = |which: fn(Piece) -> bool| {
            let mut places = self.places(self.activities(), self.size.0.x);
            places.any(|(piece, at, w)| which(piece) && (x - at - w / 2.).abs() <= w.max(26.) / 2.)
        };
        let files = |piece| {
            use Piece::*;
            matches!(piece, Sign(a) | Report(a) | Second(a) if a == Activity::Errand)
        };
        // Not while Ask has the line: it would have to be taken from it.
        let free = self.steps.files || !self.steps.shows();
        if free && self.errand.is_some_and(Errand::is_files) && on(files) {
            return Control::Jobs;
        }
        let stop = self.readout.countdown.filter(|_| {
            on(|piece| {
                matches!(
                    piece,
                    Piece::Sign(Activity::Timer) | Piece::Second(Activity::Timer)
                )
            })
        });
        // A line of Ask's leads to its steps, every other one to the Hub.
        let line = if self.steps.speaks() && self.steps.listed() > 0 {
            Control::Steps
        } else {
            Control::Expand
        };
        stop.map_or(line, |t| Control::StopTimer(t.id))
    }
    /// What can be pressed at the end of Ask's line, if `x` is on it.
    pub(super) fn deed_key_at(&self, x: f32) -> Option<Control> {
        let k = self.deed_key()?;
        let mut places = self.places(self.activities(), self.size.0.x);
        let on = places.any(|(piece, at, w)| {
            piece == Piece::Tail && (x - at - w / 2.).abs() <= w.max(24.) / 2. + 2.
        });
        on.then_some(k)
    }
    /// How far down the line's frame stands on a body of this height.
    fn line_top(&self) -> f32 {
        let h = if self.steps.open.x > 0. {
            // It stands in the middle of the hardware over an open sheet.
            self.bar.x.min(self.deed_head())
        } else if self.steps.speaks() {
            self.size.1.x.min(self.deed_tall() + 3.)
        } else {
            self.size.1.x.min(TALL + 3.)
        };
        GAP * self.float.x.clamp(0., 1.) + (h / 2.).round() - MID
    }
    /// The one piece of the resting line that moves on its own. Where two
    /// do, all of the line is drawn for them.
    fn alive(&self) -> Option<(Piece, f32, f32)> {
        let works = self.steps.works();
        let mut all = self
            .places(self.activities(), self.size.0.x)
            .filter(|(piece, _, _)| {
                matches!(
                    piece,
                    Piece::Report(Activity::Asking | Activity::Agent | Activity::Music)
                        | Piece::Second(Activity::Asking | Activity::Agent)
                ) || works && *piece == Piece::Words
            });
        let one = all.next();
        one.filter(|_| all.next().is_none())
    }
    pub(super) fn ear_moves(&self) -> bool {
        self.alive().is_some()
    }
    /// Logical patch covering the resting line's one moving piece, once all
    /// else is settled. Pair with [`Self::draw_ear_base`] and
    /// [`Self::draw_ear_overlay`] via [`Renderer::frame_with_overlay`] and
    /// [`Renderer::patch_overlay`].
    pub fn ear_patch(&self) -> Option<(f32, f32, f32, f32)> {
        let (piece, x, w) = self.alive().filter(|_| self.ambient_ear_only)?;
        if piece == Piece::Words {
            let (mid, tall) = (self.line_top() + MID, self.deed_tall() - 8.);
            return Some((x - 2., (mid - tall / 2.).max(0.), w + 4., tall));
        }
        // A tile of lights glows a little past its edge.
        let pad = if piece == Piece::Report(Activity::Music) {
            1.
        } else {
            w * 0.4 + 2.
        };
        let top = self.line_top();
        let (t, b) = ((top + MID - w / 2. - pad).max(0.), top + MID + w / 2. + pad);
        Some((x - pad, t, w + 2. * pad, b - t))
    }
    /// Draws everything except the piece that moves.
    pub fn draw_ear_base(&self, c: &Canvas, p: Palette) {
        let skip = self.ambient_ear_only && self.alive().is_some();
        c.clip(0., 0., 500., 266., || self.contents(c, p, skip));
    }
    /// Draws only the piece that moves, where it stands.
    pub fn draw_ear_overlay(&self, c: &Canvas, p: Palette) {
        if let Some((piece, x, w)) = self.alive().filter(|_| self.ambient_ear_only) {
            let (_own, p) = body::on_hardware(c, p);
            c.local(0., self.line_top(), 1., || {
                self.draw_piece(c, p, piece, x, w)
            })
        }
    }
    /// Which step of its round the music meter is on.
    pub(super) fn meter_step(&self) -> u32 {
        let pace = if self.calm { 15. } else { 30. };
        (self.icon_time * pace) as u32 % ROUND
    }
    /// The resting line on a body `w` wide. `skip` leaves out what moves.
    pub(super) fn draw_line(&self, c: &Canvas, p: Palette, w: f32, skip: bool) {
        let alive = self.alive().filter(|_| skip).map(|a| a.0);
        c.local(0., self.line_top(), 1., || {
            if !self.lives.settled() {
                for (piece, x, w, a) in self.changing(w) {
                    c.fade(a, || self.draw_piece(c, p, piece, x, w))
                }
                return;
            }
            for (piece, x, w) in self.places(self.lives.aim(), w) {
                if alive != Some(piece) {
                    self.draw_piece(c, p, piece, x, w)
                }
            }
        })
    }
    /// One line giving way to another: each piece, its left edge, its width
    /// and how much of it there is. What both have, such as the clock, slides
    /// to its new place and is there throughout. The rest of the old one is
    /// gone before what is new comes in.
    fn changing(&self, w: f32) -> impl Iterator<Item = (Piece, f32, f32, f32)> + '_ {
        let (from, to, _) = self.lives.views();
        let come = self.lives.share(to);
        let soft = |q: f32| {
            let q = q.clamp(0., 1.);
            q * q * (3. - 2. * q)
        };
        let (leaves, comes) = (soft(1. - come / 0.4), soft((come - 0.4) / 0.5));
        let line = move |lives| self.places(lives, w).flat_map(apart).flatten();
        let find = move |lives, piece| line(lives).find(|at| at.0 == piece);
        let old = line(from)
            .filter(move |at| find(to, at.0).is_none())
            .map(move |(piece, x, w)| (piece, x, w, leaves));
        let new = line(to).map(move |(piece, x, w)| match find(from, piece) {
            Some((_, was, _)) => (piece, was + (x - was) * come, w, 1.),
            None => (piece, x, w, comes),
        });
        old.chain(new)
    }
    fn draw_piece(&self, c: &Canvas, p: Palette, piece: Piece, x: f32, w: f32) {
        use Activity::*;
        let mid = x + w / 2.;
        match piece {
            Piece::Cell(cell) => self.readout.draw_cell(c, cell, x, w, self.dither),
            Piece::Deed => self.deed_sign(c, p, x, MID, w),
            Piece::Words => {
                // The words end where the other end of the line begins, also
                // while the body is still on its way to their width.
                let (from, to, _) = self.lives.views();
                let said = |(main, _): &Pair| *main == Some(Activity::Deed);
                let line = if said(&to) { to } else { from };
                let trail = self.line(line).trail.width();
                let right = MIDDLE + self.size.0.x / 2. - self.pad() - trail;
                self.deed_line(c, p, (x, MID), right - if trail > 0. { 8. } else { 0. })
            }
            Piece::Mic => c.glyph(Glyph::Mic, x, MID - w / 2., w, self.lamp()),
            Piece::Tail => self.deed_end(c, p, x + w, MID),
            // Ask has pieces of its own, above.
            Piece::Sign(Deed | Undo) | Piece::Report(Deed | Undo) | Piece::Second(Deed | Undo) => {}
            Piece::Sign(Asking | Agent) => {
                if let Some(agent) = self.agent_ear() {
                    self.agent_identity(c, agent, mid, 20.)
                }
            }
            Piece::Report(Asking | Agent) | Piece::Second(Asking | Agent) => {
                if let Some(agent) = self.agent_ear() {
                    self.agent_emblem(c, agent.state, x, MID - w / 2., w)
                }
            }
            Piece::Sign(Recording) | Piece::Second(Recording) => {
                // It beats once a second, with the figures beside it.
                let on = (self.elapsed as u32).is_multiple_of(2) || self.reduced;
                c.dot(mid, MID, 4., CRIMSON, if on { 1. } else { 0.5 });
                c.ring(mid - 6.5, MID - 6.5, 13., 13., 6.5, CRIMSON, 0.5, 1.)
            }
            Piece::Report(Recording) => {
                let seconds = self.elapsed as u32;
                let text = &mut [0; 8];
                let text = figures(seconds, seconds >= 3600, text);
                Figures::new(c, self.readout.matrix).draw(c, text, x + w, WHITE)
            }
            Piece::Sign(Timer) => self.timer_sign(c, p, mid, 8.2, 2.4),
            Piece::Second(Timer) => self.timer_sign(c, p, mid, 6.4, 2.),
            Piece::Report(Timer) => {
                let Some(t) = self.readout.countdown else {
                    return;
                };
                let set = Figures::new(c, self.readout.matrix);
                let long = t.total >= 3600;
                set.draw(c, figures(t.seconds, long, &mut [0; 8]), x + w, WHITE)
            }
            Piece::Sign(Errand) | Piece::Second(Errand) => self.errand_sign(c, p, mid, w),
            Piece::Report(Errand) => {
                use status::Errand::*;
                let n = match self.errand {
                    Some(Update(n) | LowBattery(n) | Files(Some(n))) => n,
                    Some(FilesAsk) => return self.asks_mark(c, (mid, MID)),
                    Some(Files(None)) | None => return,
                };
                Figures::Text.draw(c, percent(n, &mut [0; 4]), x + w, WHITE)
            }
            Piece::Sign(Music) => self.artwork(c, x, MID - w / 2., w, w * 0.26),
            Piece::Second(Music) => self.artwork(c, x, MID - w / 2., w, w / 2.),
            Piece::Report(Music) => self.draw_meter(c, p, x, w),
        }
    }
    /// The time a countdown has left, as a ring. The square inside it is the
    /// way to stop it.
    fn timer_sign(&self, c: &Canvas, p: Palette, x: f32, r: f32, width: f32) {
        let Some(t) = self.readout.countdown else {
            return;
        };
        let hot = self.heat(Control::StopTimer(t.id)).clamp(0., 1.);
        let gauge = RingGauge {
            x,
            y: MID,
            r,
            width,
            value: t.share(),
            done: 0.,
        };
        c.ring_gauge(gauge, None, AMBER_LIGHT, p);
        let side = c.snap(r * (0.68 + 0.22 * hot));
        let ink = mix(AMBER_LIGHT, WHITE, 0.5 * hot);
        let at = (c.snap(x - side / 2.), c.snap(MID - side / 2.));
        c.fill(at.0, at.1, side, side, 1.5, ink, 1.)
    }
    fn errand_sign(&self, c: &Canvas, p: Palette, x: f32, w: f32) {
        let gauge = |n: u8, glyph| {
            let gauge = RingGauge {
                x,
                y: MID,
                r: w * 0.41,
                width: 2.2,
                value: f32::from(n) / 100.,
                done: 0.,
            };
            c.ring_gauge(gauge, None, self.lamp(), p);
            c.glyph(glyph, x - w * 0.26, MID - w * 0.26, w * 0.52, WHITE)
        };
        match self.errand {
            Some(status::Errand::Update(n)) => gauge(n, Glyph::Down),
            Some(status::Errand::Files(Some(n))) => gauge(n, Glyph::Folder),
            Some(of @ (status::Errand::Files(None) | status::Errand::FilesAsk)) => {
                c.glyph(Glyph::Folder, x - w / 2., MID - w / 2., w, WHITE);
                // In its small place it has no report beside it.
                if of == status::Errand::FilesAsk && w < 20. {
                    self.asks_mark(c, (x + w * 0.4, MID + w * 0.3))
                }
            }
            Some(status::Errand::LowBattery(_)) => {
                c.glyph(Glyph::Battery, x - w / 2., MID - w / 2., w, ROSE)
            }
            None => {}
        }
    }
    /// The small meter of a track that plays, in the hand of each style: bars
    /// of light, cells that fill, or plain lines.
    pub(super) fn draw_meter(&self, c: &Canvas, p: Palette, x: f32, w: f32) {
        let bars = if self.micro && !self.reduced {
            meter(self.meter_step())
        } else {
            [0.45, 0.8, 0.6, 1., 0.5]
        };
        match p.style {
            InterfaceStyle::Dither => {
                // Whole pixels on a grid that never moves.
                let cell = c.px.max((1. / c.px).floor().max(1.) * c.px);
                let (mark, step) = (2. * cell, 3. * cell);
                let rows = ((w - 2.) / step).floor();
                let wide = 5. * step + 4. * cell - cell;
                let left = c.snap(x + (w - wide) / 2.);
                let foot = c.snap(MID + rows * step / 2.);
                for (i, bar) in bars.iter().enumerate() {
                    let lit = (bar * rows).round().max(1.) as usize;
                    for row in 0..rows as usize {
                        let (at, y) = (
                            left + i as f32 * (step + cell),
                            foot - (row + 1) as f32 * step,
                        );
                        let (ink, a) = if row < lit {
                            (mix(self.lamp(), WHITE, row as f32 / rows * 0.7), 1.)
                        } else {
                            (WHITE, 0.16)
                        };
                        c.fill(at, y, mark, mark, 0., ink, a)
                    }
                }
            }
            style => {
                let focus = style == InterfaceStyle::Focus;
                let (thick, tall) = if focus { (1.5, 12.) } else { (2.2, 15.) };
                let (step, hue) = ((w - thick) / 4., self.lamp());
                for (i, bar) in bars.iter().enumerate() {
                    let h = (bar * tall).max(thick);
                    let (at, y) = (x + i as f32 * step, MID - h / 2.);
                    if focus || p.contrast {
                        c.fill(at, y, thick, h, thick / 2., WHITE, 0.9)
                    } else {
                        let light = [(0., mix(hue, WHITE, 0.78), 1.), (1., hue, 1.)];
                        c.linear(at, y, thick, h, thick / 2., false, &light)
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line() -> Readout {
        Readout {
            time: "9:41".into(),
            date: "Wed 23".into(),
            sky: Some(WeatherSky::ClearDay),
            temp: "72°F".into(),
            ..Default::default()
        }
    }
    fn timer() -> Countdown {
        Countdown {
            id: 789,
            seconds: 3599,
            total: 3600,
        }
    }
    fn agent(state: AgentStatus) -> std::sync::Arc<[AgentSession]> {
        [AgentSession {
            state,
            ..Default::default()
        }]
        .into()
    }
    fn pieces(i: &Island) -> (Vec<Piece>, Vec<Piece>) {
        let line = i.line(i.activities());
        let side = |s: &Side| s.all().iter().map(|p| p.0).collect();
        (side(&line.lead), side(&line.trail))
    }
    /// The pieces stand at the two ends in the user's order, clear of one
    /// another, with the middle left quiet.
    #[test]
    fn the_line_stands_either_side_of_a_quiet_middle() {
        use NotchPart::*;
        for order in [
            NotchPart::DEFAULTS,
            [Temp, Clock, Date, Sky],
            [Clock, Sky, Temp, Date],
            [Sky, Clock, Temp, Date],
        ] {
            let mut i = Island {
                readout: Readout { order, ..line() },
                ..Default::default()
            };
            i.update(1., true);
            let (w, _) = i.surface_size();
            let places: Vec<_> = i.places((None, None), w).collect();
            let (cells, n) = i.readout.cells();
            let shown: Vec<_> = places.iter().map(|p| p.0).collect();
            let want: Vec<_> = cells[..n].iter().map(|c| Piece::Cell(c.0)).collect();
            assert_eq!(shown, want);
            let gaps: Vec<_> = places
                .windows(2)
                .map(|p| p[1].1 - p[0].1 - p[0].2)
                .collect();
            assert!(gaps.iter().all(|g| *g >= BESIDE - 0.01), "{gaps:?}");
            assert_eq!(gaps.iter().filter(|g| **g >= QUIET - 0.01).count(), 1);
            let (first, last) = (places[0], places[places.len() - 1]);
            assert!((first.1 - (MIDDLE - w / 2. + PAD)).abs() < 0.01);
            assert!((last.1 + last.2 - (MIDDLE + w / 2. - PAD)).abs() < 0.01);
        }
        // One piece alone stands in the middle.
        let i = Island {
            readout: Readout {
                time: "20:41".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let (_, x, w) = i.places((None, None), 164.).next().unwrap();
        assert_eq!(x + w / 2., MIDDLE);
    }
    /// The icon and its temperature are one piece while they are neighbours.
    #[test]
    fn the_weather_joins_side_by_side() {
        use NotchPart::*;
        let kinds = |order, time: &str| {
            let r = Readout {
                order,
                time: time.into(),
                ..line()
            };
            let (cells, n) = r.cells();
            cells[..n].iter().map(|c| c.0).collect::<Vec<_>>()
        };
        assert_eq!(kinds([Clock, Sky, Temp, Date], "9:41")[1], Cell::SkyTemp);
        assert_eq!(kinds([Clock, Temp, Sky, Date], "9:41")[1], Cell::TempSky);
        // A hidden part between them does not keep them apart.
        assert_eq!(
            kinds([Sky, Clock, Temp, Date], ""),
            [Cell::SkyTemp, Cell::Date]
        );
        assert_eq!(
            kinds([Sky, Clock, Temp, Date], "9:41"),
            [Cell::Sky, Cell::Clock, Cell::Temp, Cell::Date]
        );
    }
    /// Two things at once have a clear order, and the second is one sign.
    #[test]
    fn the_most_pressing_activity_has_the_line() {
        use Activity::*;
        let mut i = Island {
            readout: line(),
            ..Default::default()
        };
        assert_eq!(i.activities(), (None, None));
        i.playing = true;
        assert_eq!(i.activities(), (Some(Music), None));
        i.readout.countdown = Some(timer());
        assert_eq!(i.activities(), (Some(Timer), Some(Music)));
        i.agents.rows = agent(AgentStatus::Waiting);
        assert_eq!(i.activities(), (Some(Asking), Some(Timer)));
        i.agents.priority = AgentEarPriority::Off;
        i.errand = Some(status::Errand::LowBattery(9));
        i.recording = true;
        assert_eq!(i.activities(), (Some(Recording), Some(Timer)));
        // The Now playing setting keeps music off the line.
        i = Island {
            playing: true,
            side_ears: false,
            ..Default::default()
        };
        assert_eq!(i.activities(), (None, None));
        // Beside music all that is switched on stays where it stood.
        i.side_ears = true;
        i.readout = line();
        assert_eq!(
            pieces(&i),
            (
                vec![
                    Piece::Sign(Music),
                    Piece::Cell(Cell::Date),
                    Piece::Cell(Cell::Clock)
                ],
                vec![Piece::Cell(Cell::SkyTemp), Piece::Report(Music)]
            )
        );
        // A timer has figures of its own.
        i.readout.countdown = Some(timer());
        assert_eq!(
            pieces(&i),
            (
                vec![Piece::Sign(Timer)],
                vec![Piece::Report(Timer), Piece::Second(Music)]
            )
        );
    }
    /// Whatever is switched on is there while an agent works or a song plays,
    /// in any order, with room for all of it and a quiet middle.
    #[test]
    fn an_activity_hides_no_part_of_the_line() {
        use NotchPart::*;
        let cells = |at: &[(Piece, f32, f32)]| {
            let of = |at: &(Piece, f32, f32)| match at.0 {
                Piece::Cell(cell) => Some(cell),
                _ => None,
            };
            at.iter().filter_map(of).collect::<Vec<_>>()
        };
        for order in [
            NotchPart::DEFAULTS,
            [Temp, Clock, Date, Sky],
            [Sky, Clock, Temp, Date],
        ] {
            for hidden in [None, Some(Date), Some(Clock), Some(Sky), Some(Temp)] {
                let mut r = Readout { order, ..line() };
                match hidden {
                    Some(Date) => r.date.clear(),
                    Some(Clock) => r.time.clear(),
                    Some(Sky) => r.sky = None,
                    Some(Temp) => r.temp.clear(),
                    None => {}
                }
                let (all, n) = r.cells();
                let want: Vec<_> = all[..n].iter().map(|c| c.0).collect();
                let mut i = Island {
                    readout: r,
                    playing: true,
                    ..Default::default()
                };
                i.agents.rows = agent(AgentStatus::Working);
                i.agents.priority = AgentEarPriority::AlwaysShow;
                i.update(1., true);
                let lives = i.activities();
                assert_eq!(lives, (Some(Activity::Agent), Some(Activity::Music)));
                let (w, _) = i.surface_size();
                let places: Vec<_> = i.places(lives, w).collect();
                assert_eq!(cells(&places), want);
                let gap = |p: &[(Piece, f32, f32)]| p[1].1 - p[0].1 - p[0].2;
                let gaps: Vec<_> = places.windows(2).map(gap).collect();
                assert!(gaps.iter().all(|g| *g >= BESIDE - 0.01), "{gaps:?}");
                assert!(gaps.iter().any(|g| *g >= QUIET - 0.01), "{gaps:?}");
            }
        }
    }
    /// The stop is the ring itself, at rest only, whether the timer has the
    /// line or keeps another activity company.
    #[test]
    fn a_countdown_is_stopped_on_its_ring() {
        for style in [
            NotchStyle::MinimalHairline,
            NotchStyle::FloatingPill,
            NotchStyle::HardwareNotch,
        ] {
            for asking in [false, true] {
                let mut i = Island {
                    style,
                    rest_width: 92.,
                    ..Default::default()
                };
                i.readout.countdown = Some(timer());
                if asking {
                    i.agents.rows = agent(AgentStatus::Waiting)
                }
                i.update(1., true);
                let (w, _) = i.surface_size();
                let ring = i.places(i.activities(), w).find(|(piece, _, _)| {
                    matches!(
                        piece,
                        Piece::Sign(Activity::Timer) | Piece::Second(Activity::Timer)
                    )
                });
                let (_, x, wide) = ring.unwrap();
                let stop = Some(Control::StopTimer(789));
                assert_eq!(i.control(x + wide / 2., 15.), stop);
                assert_eq!(i.control(MIDDLE, 15.), Some(Control::Expand));
                i.state = State::Glance;
                assert_eq!(i.control(x + wide / 2., 15.), Some(Control::Expand));
            }
        }
    }
    /// Only the piece that moves is drawn again, and it comes out exactly as
    /// a whole new frame would have it.
    #[test]
    fn the_moving_piece_is_drawn_alone_and_alike() {
        let (r, _) = headless(16, 16).unwrap();
        let prefs = Preferences::default();
        for style in InterfaceStyle::ALL {
            let prefs = Preferences {
                interface_style: *style,
                ..prefs.clone()
            };
            let p = Palette::for_preferences(Look::default(), true, &prefs, VIOLET);
            for playing in [true, false] {
                let mut i = Island {
                    playing,
                    calm: true,
                    readout: line(),
                    signal: SignalStyle::from_prefs(&prefs, VIOLET),
                    ..Default::default()
                };
                if !playing {
                    i.agents.rows = agent(AgentStatus::Working)
                }
                for _ in 0..240 {
                    i.update(1. / 60., false);
                }
                assert!(i.ambient && i.ambient_ear_only, "{style:?} {playing}");
                let (x, y, w, h) = i.ear_patch().unwrap();
                assert!(w < 44. && h < 44. && y + h <= TALL + 6.);
                let whole = r.snapshot(500., 40., 1., |c| i.draw(c, p)).unwrap();
                let parts = r
                    .snapshot(500., 40., 1., |c| {
                        i.draw_ear_base(c, p);
                        i.draw_ear_overlay(c, p)
                    })
                    .unwrap();
                assert!(whole.pixels == parts.pixels, "{style:?} {playing}");
                // Nothing outside the patch changes from step to step.
                let before = i.ambient_lights().unwrap();
                for _ in 0..12 {
                    i.update(1. / 60., false);
                }
                assert_ne!(i.ambient_lights().unwrap(), before);
                let next = r.snapshot(500., 40., 1., |c| i.draw(c, p)).unwrap();
                for (n, (a, b)) in whole
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(next.pixels.as_chunks::<4>().0)
                    .enumerate()
                {
                    let (px, py) = ((n % 500) as f32, (n / 500) as f32);
                    let inside = px >= x.floor()
                        && px < (x + w).ceil()
                        && py >= y.floor()
                        && py < (y + h).ceil();
                    assert!(inside || a == b, "{style:?} {playing} {px} {py}");
                }
            }
        }
    }
    /// As one line gives way to another the clock and the weather slide and
    /// are never away. What only one of the lines has never shows through
    /// what only the other has, and turned back it all goes the way it came.
    #[test]
    fn a_line_changes_round_what_it_keeps() {
        let mut i = Island {
            readout: line(),
            ..Default::default()
        };
        // It gives way to music and comes back after it.
        i.agents.rows = agent(AgentStatus::Working);
        i.update(1., true);
        let mut told = vec![];
        for playing in [true, false] {
            i.playing = playing;
            let mut way = vec![];
            for _ in 0..12 {
                i.update(1. / 60., false);
                if i.lives.settled() {
                    break;
                }
                let now: Vec<_> = i.changing(300.).collect();
                for kept in [Cell::Date, Cell::Clock, Cell::Sky, Cell::Temp] {
                    let of = |at: &&(Piece, f32, f32, f32)| at.0 == Piece::Cell(kept);
                    let here: Vec<_> = now.iter().filter(of).collect();
                    assert!(here.len() == 1 && here[0].3 == 1., "{kept:?}");
                }
                let most = |piece: Piece| {
                    let of = now.iter().filter(|at| at.0 == piece);
                    of.map(|at| at.3).fold(0., f32::max)
                };
                let (mark, art) = (
                    most(Piece::Sign(Activity::Agent)),
                    most(Piece::Sign(Activity::Music)),
                );
                assert!(mark.min(art) < 0.01, "{mark} {art}");
                way.push(now)
            }
            assert!(way.len() > 6);
            told.push(way)
        }
        // Turned back in the middle, it retraces its steps.
        let back = &told[1];
        assert!(told[0].iter().any(|step| step
            .iter()
            .zip(&back[0])
            .all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.5)));
    }
    #[test]
    fn figures_read_as_they_are_said() {
        assert_eq!(figures(833, false, &mut [0; 8]), "13:53");
        assert_eq!(figures(3723, true, &mut [0; 8]), "01:02:03");
        let share = |n| percent(n, &mut [0; 4]).to_owned();
        assert_eq!([7, 42, 100].map(share), ["7%", "42%", "100%"]);
        // The meter comes round to where it began.
        assert!(meter(0)
            .iter()
            .zip(meter(ROUND))
            .all(|(a, b)| (a - b).abs() < 1e-3))
    }
}
