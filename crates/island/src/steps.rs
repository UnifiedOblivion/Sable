//! What Ask does for the person: the step it is on, what came of it, and what
//! it has to be told.
//!
//! All of it is the resting line. A step is one line, the next takes its
//! place, and the way to stop or to take back stands at its end. A question
//! is the same line grown to a sentence, with its answers on the sheet that
//! comes out under it. The shell says what is so and keeps the times. This
//! file gives it a form.
use super::*;
use crate::body::MIDDLE;
use crate::grip::{Grip, Held};
use crate::panel::{within, Box4};
use std::sync::Arc;
use std::time::Instant;

/// How a step stands. One that was tried and whose end could not be read
/// back is neither done nor failed, and never looks like either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum At {
    #[default]
    Doing,
    Seen,
    Unseen,
    Failed,
    /// The person stopped it or said no. Nothing went wrong, and nothing was
    /// done.
    Left,
}
impl At {
    /// What a list says beside a step that did not go as asked.
    pub fn word(self) -> &'static str {
        match self {
            Self::Doing | Self::Seen | Self::Left => "",
            Self::Unseen => "Not confirmed",
            Self::Failed => "Failed",
        }
    }
}
/// What a step is about: an app's own icon, or a sign.
#[derive(Clone, Debug)]
pub enum Face {
    Image(Arc<Image>),
    Glyph(Glyph),
}
impl Face {
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Image(a), Self::Image(b)) => Arc::ptr_eq(a, b),
            (Self::Glyph(a), Self::Glyph(b)) => a == b,
            _ => false,
        }
    }
}
#[derive(Clone, Default)]
pub struct Step {
    pub says: String,
    pub face: Option<Face>,
    pub mark: At,
    /// How far it is, for something that goes on beside what the line tells.
    pub far: String,
}
/// What can be pressed at the end of a line that says what came of an act.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Undo,
    /// The nearest thing that can be done instead, by its name.
    Offer(String),
}
/// What came of an act, in Sable's own words.
#[derive(Clone, Default)]
pub struct End {
    pub says: String,
    /// What to know or to do about it, on a line of its own.
    pub next: String,
    pub face: Option<Face>,
    pub mark: At,
    pub key: Option<Key>,
}
#[derive(Clone, Debug)]
pub struct Answer {
    pub name: String,
    pub face: Option<Face>,
}
#[derive(Clone, Debug)]
pub enum Ask {
    /// May this be done? Both answers are verbs, and the first is the safe
    /// one.
    May { no: String, yes: String },
    /// Which of these? At most [`ANSWERS`].
    Which(Vec<Answer>),
}
/// The most answers there are to choose from.
pub const ANSWERS: usize = 3;
/// Nothing decides a question in its first moments, in seconds: a key or a
/// click that was already on its way was meant for something else.
pub const SETTLE: f32 = 0.5;

/// A stretch of time that ends by itself, and shows how much of it is left.
#[derive(Clone, Copy, Debug, Default)]
pub struct Span {
    pub at: Option<Instant>,
    /// Seconds that had gone before `at`, and all there are.
    pub gone: f32,
    pub long: f32,
}
/// The steps the time that is left is drawn in: a pixel or a mark at a time.
const PARTS: f32 = 40.;
impl Span {
    pub fn new(at: Instant, long: f32) -> Self {
        Self {
            at: Some(at),
            gone: 0.,
            long,
        }
    }
    pub fn gone(&self) -> f32 {
        self.gone + self.at.map_or(0., |at| at.elapsed().as_secs_f32())
    }
    /// The share that is left, as it is drawn.
    pub fn left(&self) -> f32 {
        if self.long <= 0. {
            return 0.;
        }
        let part = (1. - self.gone() / self.long).clamp(0., 1.);
        (part * PARTS).ceil() / PARTS
    }
    /// Seconds until less of it is shown.
    fn next(&self) -> Option<f32> {
        let part = self.long / PARTS;
        let gone = self.gone();
        (part > 0. && gone < self.long).then_some(part - gone % part + 0.002)
    }
}

/// How much of an act is on the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shown {
    #[default]
    Nothing,
    /// The words have it.
    Words,
    /// They have been read. Only the way back is left.
    Key,
}
/// What stands at the very end of the line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Tail {
    #[default]
    Bare,
    Stop,
    /// None of the answers.
    Dismiss,
    Key(Key),
    /// How it went, where there is nothing to press.
    Mark(At),
}
/// How tall what can be pressed there is, and the word on it.
const KEY: f32 = 22.;
const LABEL: f32 = 12.;
impl Tail {
    fn label(&self) -> &str {
        match self {
            Self::Key(Key::Undo) => "Undo",
            Self::Key(Key::Offer(label)) => label,
            _ => "",
        }
    }
    fn control(&self) -> Option<Control> {
        Some(match self {
            Self::Bare | Self::Mark(_) => return None,
            Self::Stop => Control::StopRun,
            Self::Dismiss => Control::Dismiss,
            Self::Key(Key::Undo) => Control::Undo,
            Self::Key(Key::Offer(_)) => Control::Offer,
        })
    }
    fn width(&self, measure: &impl Fn(&str, f32) -> f32) -> f32 {
        match self {
            Self::Bare => 0.,
            Self::Stop | Self::Dismiss => KEY,
            Self::Mark(_) => 18.,
            Self::Key(_) => (measure(self.label(), LABEL).ceil() + 24.).clamp(48., 120.),
        }
    }
}
/// The line as it is said: a step, an end or a question.
#[derive(Clone, Default)]
struct Said {
    says: String,
    next: String,
    face: Option<Face>,
    mark: At,
    /// It is a question, set larger and on as many lines as it needs.
    asks: bool,
    tail: Tail,
    /// The lines it is set on, the widest of them, and the room of the tail.
    rows: Vec<String>,
    wide: f32,
    tail_wide: f32,
    /// How wide it has been. A line whose figures change does not shrink and
    /// grow with them.
    was_wide: f32,
}
/// Size of the words, of a question, and of what follows them.
const SAID: f32 = 13.;
const ASKED: f32 = 14.;
const NEXT: f32 = 12.;
/// The most room the words get, and the most lines of a question.
const ROOM: f32 = 292.;
const ASK_ROOM: f32 = 336.;
const ROWS: usize = 3;
/// From one line of the words to the next.
const PITCH: f32 = 18.;
const ASK_PITCH: f32 = 20.;
impl Said {
    fn size(&self) -> f32 {
        if self.asks {
            ASKED
        } else {
            SAID
        }
    }
    fn pitch(&self) -> f32 {
        if self.asks {
            ASK_PITCH
        } else {
            PITCH
        }
    }
    /// Set the words on lines. Before there is anything to measure with, a
    /// little more room is taken than they need.
    fn set(&mut self, measure: impl Fn(&str, f32) -> f32) {
        let size = self.size();
        let (room, most) = match self.asks {
            true => (ASK_ROOM, ROWS),
            // One line, and a second only where the first cannot hold it.
            false => (ROOM, if self.next.is_empty() { 2 } else { 1 }),
        };
        let mut rows = fit_lines(&self.says, room, |s| measure(s, size));
        if rows.len() > most {
            // The painter ends the last one with an ellipsis.
            let rest = rows.split_off(most - 1);
            rows.push(rest.join(" "))
        }
        let widest = rows.iter().map(|r| measure(r, size)).fold(0., f32::max);
        self.wide = widest.min(room);
        if !self.next.is_empty() {
            self.wide = self.wide.max(measure(&self.next, NEXT).min(ROOM));
            rows.push(self.next.clone())
        }
        self.wide = (self.wide.ceil() + 1.).max(self.was_wide);
        self.tail_wide = self.tail.width(&measure);
        self.rows = rows
    }
    fn tall(&self) -> f32 {
        self.rows.len().saturating_sub(1) as f32 * self.pitch()
    }
    fn draw(&self, c: &Canvas, p: Palette, (x, y): (f32, f32), light: Light) {
        let (size, w) = (self.size(), self.wide + 2.);
        let top = y - self.tall() / 2.;
        for (i, row) in self.rows.iter().enumerate() {
            let y = top + i as f32 * self.pitch() - 0.5;
            let after = i > 0 && !self.next.is_empty();
            if after {
                c.text(row, x, y, w, NEXT, 0, p.secondary_ink())
            } else if let Light::Passing(phase, hue) = light {
                c.passing_text(row, (x, y), w, (size, 1), phase, hue, p)
            } else {
                c.text(row, x, y, w, size, 1, WHITE)
            }
        }
    }
}
#[derive(Clone, Copy)]
enum Light {
    Plain,
    /// The words of work in progress, with the light on its way through.
    Passing(Option<f32>, u32),
}

/// Everything Ask is doing, as the Notch is told of it. Jobs that change
/// files use the same line while Ask has no need of it.
#[derive(Default)]
pub struct Steps {
    /// It is about files now.
    pub files: bool,
    shown: Shown,
    said: Said,
    /// The line before this one, and how far this one has taken over.
    was: Option<Said>,
    turn: f32,
    /// The painter has yet to measure the words.
    fresh: bool,
    /// The run so far, the oldest step first, and whether it goes on.
    pub run: Vec<Step>,
    running: bool,
    pub ask: Option<Ask>,
    /// The question before, while its answers leave the sheet.
    asked: Option<Ask>,
    /// How long there is to answer, or to take something back.
    pub span: Span,
    /// The microphone is open for an answer in words.
    hears: bool,
    /// How far the sheet with the answers or the steps has come out.
    pub open: Spring,
    /// How many of the newest steps the reader has scrolled past.
    scroll: usize,
    feed: Spring,
    /// Seconds the light has been passing, and since the last end.
    time: f32,
    age: f32,
    /// The line on the rim that tells who has the keys.
    pub(super) held: Held,
}
/// How long the sign of an end acts.
const ACTS: f32 = 0.9;
/// The light passes in this many steps, and takes so long to come round.
const ROUND: u32 = 27;
const AROUND: f32 = 1.8;

impl Steps {
    fn say(&mut self, mut said: Said) {
        said.set(notice::about);
        self.fresh = true;
        let old = std::mem::replace(&mut self.said, said);
        let same = old.says == self.said.says
            && old.next == self.said.next
            && old.asks == self.said.asks
            && old.tail == self.said.tail;
        if self.shown != Shown::Words {
            self.was = None;
            self.turn = 1.
        } else if !same {
            self.was = Some(old);
            self.turn = 0.
        }
        self.shown = Shown::Words
    }
    /// A step began, or the one that was on came to an end. One that never
    /// said how it ended was not seen to.
    pub fn step(&mut self, step: Step) {
        self.go_on(step, true)
    }
    /// The step that was on served only this one, and is no line of the list.
    pub fn step_instead(&mut self, step: Step) {
        self.go_on(step, false)
    }
    fn go_on(&mut self, step: Step, keep: bool) {
        if !self.running() {
            self.run.clear()
        }
        self.running = true;
        self.close();
        let before = self.listed();
        let last = self.run.last_mut().filter(|s| s.mark == At::Doing);
        match last {
            Some(last) if !keep || step.mark != At::Doing => *last = step.clone(),
            last => {
                if let Some(last) = last {
                    last.mark = At::Unseen
                }
                self.run.push(step.clone())
            }
        }
        self.lower(before);
        self.say(Said {
            says: step.says,
            face: step.face,
            mark: step.mark,
            tail: Tail::Stop,
            ..Default::default()
        })
    }
    /// A job with files that goes on, with the stop at its end, and the ones
    /// beside it on the list.
    pub fn job(&mut self, job: Step, beside: Vec<Step>) {
        self.close();
        let before = self.listed();
        self.run = beside;
        self.run.push(job.clone());
        self.running = true;
        self.lower(before);
        if self.speaks() && self.said.says == job.says && self.said.tail == Tail::Stop {
            // Its figures change where they stand.
            self.said.was_wide = self.said.wide;
            self.said.next = job.far;
            self.said.set(notice::about);
            self.fresh = true;
            return;
        }
        self.say(Said {
            says: job.says,
            next: job.far,
            face: job.face,
            mark: job.mark,
            tail: Tail::Stop,
            ..Default::default()
        })
    }
    /// What came of it all. `long` is how long it can be taken back or taken
    /// up, in seconds.
    pub fn end(&mut self, end: End, at: Instant, long: f32) {
        let before = self.listed();
        if !self.running() {
            // It is about an act of its own, not about the run before it.
            self.run.clear()
        }
        if let Some(last) = self.run.last_mut().filter(|s| s.mark == At::Doing) {
            last.mark = if end.mark == At::Seen {
                At::Seen
            } else {
                At::Unseen
            }
        }
        self.running = false;
        self.close();
        self.lower(before);
        self.age = 0.;
        self.span = Span::new(at, long);
        // What to know about it is set apart from what happened.
        let (says, next) = match end.says.split_once(". ") {
            Some((says, next)) if end.next.is_empty() => (says.to_owned(), next.to_owned()),
            _ => (end.says, end.next),
        };
        self.say(Said {
            says,
            next,
            face: end.face,
            mark: end.mark,
            tail: match end.key {
                Some(key) => Tail::Key(key),
                None if matches!(end.mark, At::Doing | At::Left) => Tail::Bare,
                None => Tail::Mark(end.mark),
            },
            ..Default::default()
        })
    }
    /// What else could be tried, named beside an end that has been told.
    pub fn offer(&mut self, name: String, at: Instant, long: f32) {
        if self.running || self.ask.is_some() || !self.speaks() {
            return;
        }
        self.span = Span::new(at, long);
        let said = Said {
            tail: Tail::Key(Key::Offer(name)),
            ..self.said.clone()
        };
        self.say(said)
    }
    /// The question has its answer. A run goes on with the step it was on,
    /// and otherwise there is nothing to say until the act has been done.
    pub fn answered(&mut self) {
        if self.ask.is_none() {
            return;
        }
        match self.run.last().cloned().filter(|_| self.running()) {
            Some(step) => {
                self.close();
                self.say(Said {
                    says: step.says,
                    face: step.face,
                    mark: step.mark,
                    tail: Tail::Stop,
                    ..Default::default()
                })
            }
            // Its words and answers go as they are.
            None => self.clear(),
        }
    }
    /// The picture of the app has come, and the line had none.
    pub fn picture(&mut self, face: Face) {
        if self.said.face.is_none() {
            self.said.face = Some(face.clone())
        }
        if let Some(step) = self.run.last_mut().filter(|s| s.face.is_none()) {
            step.face = Some(face)
        }
    }
    /// Ask the person. The line becomes the question, and its answers come
    /// out under it.
    pub fn ask(&mut self, asks: String, face: Option<Face>, ask: Ask, at: Instant, long: f32) {
        // A question in the middle of a run is about what it is doing.
        let face = face.or_else(|| self.said.face.clone().filter(|_| self.running()));
        self.span = Span::new(at, long);
        let (ask, tail) = match ask {
            Ask::Which(mut answers) => {
                answers.truncate(ANSWERS);
                (Ask::Which(answers), Tail::Dismiss)
            }
            may if self.running() => (may, Tail::Stop),
            may => (may, Tail::Bare),
        };
        self.close();
        self.ask = Some(ask);
        self.say(Said {
            says: asks,
            face,
            asks: true,
            tail,
            ..Default::default()
        })
    }
    /// The question is over, whatever came of it.
    fn close(&mut self) {
        self.asked = self.ask.take().or(self.asked.take());
        self.hears = false
    }
    /// The microphone opened for an answer in words, or closed. It is shown
    /// for as long as it is open.
    pub fn hear(&mut self, open: bool) {
        self.fresh |= self.hears != open;
        self.hears = open
    }
    pub fn hears(&self) -> bool {
        self.hears && self.ask.is_some()
    }
    /// What has been done and is listed under the line, which itself has the
    /// step that is on. An act of one step has nothing to tell beside it.
    pub fn listed(&self) -> usize {
        match self.run.len() {
            n if self.running => n.saturating_sub(1),
            1 => 0,
            n => n,
        }
    }
    /// A step came down from the line onto the list: what was there makes
    /// room for it. Whoever is reading further down keeps their place.
    fn lower(&mut self, before: usize) {
        let more = self.listed().saturating_sub(before);
        if self.scroll > 0 {
            self.scroll += more
        }
        self.feed.x += more as f32
    }
    /// The words have been read. The way back stays while there is one.
    pub fn fold(&mut self) {
        self.shown = if self.key() == Some(&Key::Undo) {
            Shown::Key
        } else {
            Shown::Nothing
        }
    }
    /// Nothing is left to say. What is on its way out keeps its words until
    /// it is gone.
    pub fn clear(&mut self) {
        self.shown = Shown::Nothing;
        self.held.grip = Grip::Free
    }
    /// Whoever had the line lets go of it. What comes next is no part of that
    /// run, and is about files or not.
    pub fn pass_on(&mut self, files: bool) {
        self.run.clear();
        self.running = false;
        self.scroll = 0;
        self.files = files
    }
    /// Who has the pointer and the keys now.
    pub fn hold(&mut self, grip: Grip) {
        self.held.grip = grip
    }
    pub fn grip(&self) -> Grip {
        self.held.grip
    }
    /// Say what the line on another display says, with its stop and without
    /// its list: whoever looks here can end it here.
    pub fn echo(&mut self, of: &Self) {
        self.close();
        self.run.clear();
        self.running = true;
        self.held.grip = of.held.grip;
        self.say(Said {
            says: of.said.says.clone(),
            face: of.said.face.clone(),
            mark: of.said.mark,
            tail: Tail::Stop,
            ..Default::default()
        })
    }
    /// A run is under way.
    pub fn running(&self) -> bool {
        self.running && self.shows()
    }
    pub fn shows(&self) -> bool {
        self.shown != Shown::Nothing
    }
    /// A question waits for its answer.
    pub fn asks(&self) -> bool {
        self.ask.is_some() && self.shows()
    }
    /// The words have the line.
    pub fn speaks(&self) -> bool {
        self.shown == Shown::Words
    }
    pub(super) fn lingers(&self) -> bool {
        self.shown == Shown::Key
    }
    pub fn key(&self) -> Option<&Key> {
        match &self.said.tail {
            Tail::Key(key) if self.shows() => Some(key),
            _ => None,
        }
    }
    pub fn mark(&self) -> At {
        self.said.mark
    }
    pub fn face(&self) -> Option<&Face> {
        self.said.face.as_ref()
    }
    /// What the line says, for a screen reader.
    pub fn words(&self) -> String {
        match (self.shown, self.said.next.as_str()) {
            (Shown::Nothing, _) => String::new(),
            (_, "") => self.said.says.clone(),
            (_, next) => format!("{}. {next}", self.said.says.trim_end_matches('.')),
        }
    }
    /// Whether the question has been there long enough to be answered.
    pub fn settled(&self) -> bool {
        self.ask.is_none() || self.span.gone() >= SETTLE
    }
    /// Seconds until less of the time that is left is shown.
    pub fn next(&self) -> Option<f32> {
        let counts = self.key() == Some(&Key::Undo) || self.ask.is_some();
        self.span.next().filter(|_| counts && self.shows())
    }
    /// How many of its parts the time that is left has, as it is drawn.
    pub fn parts(&self) -> u32 {
        (self.span.left() * PARTS).round() as u32
    }
    /// How far the answers have come alive.
    fn live(&self) -> f32 {
        (self.span.gone() / SETTLE).clamp(0., 1.)
    }
    /// The step of the light that passes through the words of the work.
    pub(super) fn pass(&self) -> u32 {
        (self.time / AROUND * ROUND as f32) as u32 % ROUND
    }
    /// There is something under way to look at.
    pub(super) fn works(&self) -> bool {
        self.running && self.ask.is_none() && self.speaks()
    }
    /// How tall the hardware is that holds the words, at rest and over the
    /// sheet. One line has the height every resting line has.
    fn head(&self, open: bool) -> f32 {
        let tall = self.said.tall();
        if open {
            38. + tall
        } else if tall > 0. {
            30. + tall
        } else {
            32.
        }
    }
    /// How many steps the sheet shows at once.
    fn rows(&self) -> usize {
        self.listed().min(LIST)
    }
    /// The first step in view, counted from the newest.
    fn first(&self) -> usize {
        self.scroll.min(self.listed() - self.rows())
    }
}
/// How wide the sheet is with the answers or the steps on it.
const SHEET: (f32, f32) = (316., 420.);
/// The answers to a question: from the head, how tall, and from the sides.
const OVER: f32 = 12.;
const ANSWER: f32 = 34.;
const SIDE: f32 = 14.;
/// The rows to choose from, how far one is from the next, and from the
/// sides.
const CHOICE: f32 = 36.;
const CHOICES: f32 = 40.;
const BESIDE: f32 = 10.;
/// The rows of the steps: from the head to the first, how tall one is, and
/// the most there is room for.
const LEAD: f32 = 8.;
const ROW: f32 = 26.;
const LIST: usize = 5;
/// Where the marks of the steps stand, and from there their words.
const MARKS: f32 = 27.;
const WORDS: f32 = 19.;

impl Island {
    /// The line stands on the hardware at rest, and over an open sheet.
    pub(super) fn on_line(&self) -> bool {
        let line = |s| matches!(s, State::Rest | State::Steps);
        let (from, to, _) = self.views.views();
        line(from) && line(to)
    }
    /// What the piece at the end of the line does.
    pub(super) fn deed_key(&self) -> Option<Control> {
        let tail = &self.steps.said.tail;
        tail.control().filter(|_| self.steps.shows())
    }
    pub(super) fn deed_tail(&self) -> f32 {
        self.steps.said.tail_wide
    }
    pub(super) fn deed_words(&self) -> f32 {
        self.steps.said.wide
    }
    /// How tall the resting Notch is with the words on it, and the hardware
    /// over an open sheet.
    pub(super) fn deed_tall(&self) -> f32 {
        self.steps.head(false)
    }
    pub(super) fn deed_head(&self) -> f32 {
        self.steps.head(true)
    }
    /// The size of the Notch with its answers or its steps under the line.
    pub(super) fn deed_size(&self, line: f32) -> (f32, f32) {
        let s = &self.steps;
        let (least, under) = match &s.ask {
            Some(Ask::May { .. }) => (SHEET.0, OVER + ANSWER + SIDE),
            Some(Ask::Which(answers)) => (SHEET.0, answers.len() as f32 * CHOICES + 14.),
            None => (372., s.rows() as f32 * ROW + 20.),
        };
        let wide = (line + 12.).clamp(least, SHEET.1);
        (wide, self.deed_head() + under)
    }
    /// The left edge and the width of the sheet as it stands.
    fn deed_sides(&self) -> (f32, f32) {
        let w = self.size.0.x;
        (MIDDLE - w / 2., w)
    }
    /// The answers, each with its box, from the top of the Notch.
    fn answers(&self, ask: &Ask) -> impl Iterator<Item = (usize, Box4)> {
        let (left, w) = self.deed_sides();
        let top = self.bar.x;
        let (count, may) = match ask {
            Ask::May { .. } => (2, true),
            Ask::Which(answers) => (answers.len(), false),
        };
        (0..count).map(move |i| {
            let at = if may {
                let wide = (w - 2. * SIDE - 8.) / 2.;
                let x = left + SIDE + i as f32 * (wide + 8.);
                (x, top + OVER, wide, ANSWER)
            } else {
                let y = top + 6. + i as f32 * CHOICES;
                (left + BESIDE, y, w - 2. * BESIDE, CHOICE)
            };
            (i, at)
        })
    }
    /// What is at a place on the sheet or on the line above it, from the top
    /// of the Notch.
    pub(super) fn deed_control(&self, x: f32, y: f32) -> Option<Control> {
        if y < self.bar.x {
            let on = self.deed_key_at(x);
            let list = self.steps.ask.is_none() && self.steps.listed() > 0;
            return on.or(list.then_some(Control::Steps));
        }
        if self.steps.open.x < 0.9 {
            return None;
        }
        let ask = self.steps.ask.as_ref()?;
        let at = self.answers(ask).find(|(_, b)| within(*b, x, y));
        at.map(|(i, _)| Control::Answer(i))
    }
    /// Move the words, the sheet and the light on. Returns whether anything
    /// moves, and whether the light does, which goes in steps.
    pub(super) fn step_deed(&mut self, dt: f32, instant: bool, animated: bool) -> (bool, bool) {
        let up = self.state == State::Steps;
        let line = up || self.state == State::Rest;
        let s = &mut self.steps;
        self.needs_measure |= std::mem::take(&mut s.fresh);
        let mut moving = s.open.fade(up, 0.24, 0.15, dt, instant);
        moving |= s.held.update(dt, instant);
        s.turn = if instant {
            1.
        } else {
            (s.turn + dt / 0.3).min(1.)
        };
        moving |= s.turn < 1.;
        if s.turn >= 1. {
            s.was = None;
            s.asked = None
        }
        if s.shows() && s.age < ACTS {
            s.age = if animated { s.age + dt } else { ACTS };
            moving |= line && animated
        }
        // The answers fill as they come alive.
        moving |= up && s.ask.is_some() && s.live() < 1.;
        // A step is on the list once it has left the line.
        if s.turn >= 0.4 || s.open.x == 0. {
            let first = s.first() as f32;
            moving |= s.feed.step(first, 21., dt, instant || s.open.x == 0.)
        }
        let lit = line && s.works() && animated;
        if lit {
            s.time = (s.time + dt) % AROUND
        }
        let gone =
            s.shown == Shown::Nothing && s.open.x == 0. && !s.held.there() && self.lives.settled();
        if gone && !s.said.says.is_empty() {
            // Out of sight: nothing of it is kept.
            *s = Steps::default()
        }
        (moving, lit)
    }
    /// Set the words with the painter's own measure.
    pub(super) fn measure_deed(&mut self, c: &Canvas) {
        if !self.steps.shows() {
            return;
        }
        self.steps.said.set(|text, size| c.measure(text, size, 1));
        if self.reduced {
            // Nothing moves on to the size that has just been measured.
            let (w, h) = self.target();
            self.size = Spring2D(Spring::new(w), Spring::new(h));
            self.bar = Spring::new(self.bar_target(h))
        }
    }
    /// The steps on the sheet, the newest first, each with its place: for a
    /// screen reader, which reads those out of view as well.
    pub fn listed_steps(&self) -> impl Iterator<Item = (&Step, Box4)> {
        let s = &self.steps;
        let (left, w) = self.deed_sides();
        let (top, first) = (self.bar.x + LEAD, s.first());
        let done = s.run[..s.listed()].iter().rev().enumerate();
        done.map(move |(i, step)| {
            let row = i.clamp(first, first + LIST - 1) - first;
            (step, (left, top + row as f32 * ROW, w, ROW))
        })
    }
    pub fn scroll_steps(&mut self, delta: f32) {
        let s = &mut self.steps;
        let by = (delta.signum() * delta.abs().ceil()) as isize;
        s.scroll = s.first().saturating_add_signed(-by);
        s.scroll = s.first()
    }

    // ---- Drawing ----

    fn draw_face(&self, c: &Canvas, p: Palette, face: Option<&Face>, at: (f32, f32), size: f32) {
        match face {
            Some(Face::Image(img)) => c.image_arc(img, at.0, at.1, size, size),
            Some(Face::Glyph(glyph)) => c.widget_icon(*glyph, at.0, at.1, size, p, false),
            // Nothing of its own: it is Ask at work.
            None => c.suite(8, at.0, at.1, size),
        }
    }
    /// Draw what this line has in the place where the one before it had
    /// something of the kind. What both have stays. Otherwise the old one is
    /// gone before the new one comes, which rises into its place by `far`.
    fn take_over(
        &self,
        c: &Canvas,
        far: f32,
        same: impl Fn(&Said, &Said) -> bool,
        draw: impl Fn(&Said),
    ) {
        let s = &self.steps;
        let Some(was) = s.was.as_ref().filter(|was| !same(was, &s.said)) else {
            return draw(&s.said);
        };
        let come = s.turn * s.turn * (3. - 2. * s.turn);
        c.fade(handover(1. - come, false), || {
            c.local(0., -far * come, 1., || draw(was))
        });
        c.fade(handover(come, true), || {
            c.local(0., far * (1. - come), 1., || draw(&s.said))
        })
    }
    /// What the line is about, at its leading end.
    pub(super) fn deed_sign(&self, c: &Canvas, p: Palette, x: f32, y: f32, size: f32) {
        let same = |a: &Said, b: &Said| match (&a.face, &b.face) {
            (Some(a), Some(b)) => a.same_as(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        self.take_over(c, 0., same, |said| {
            self.draw_face(c, p, said.face.as_ref(), (x, y - size / 2.), size)
        });
        let said = &self.steps.said;
        // It is done: one ring of light leaves what it was done to.
        let s = &self.steps;
        let done = said.mark == At::Seen && !s.running && s.ask.is_none() && s.speaks();
        if done && self.micro && !self.reduced && !self.calm {
            let about = (x - 13., y - 16., size + 26., 32.);
            let t = (s.age - 0.1) / render::RIPPLE;
            c.success_ripple((x + size / 2., y), about, 10., t, self.lamp(), p)
        }
        // How it went stands on the corner of what it is about, where the
        // end of the line has something to press.
        if matches!(said.tail, Tail::Key(_)) && matches!(said.mark, At::Unseen | At::Failed) {
            let at = (x + size - 2.5, y + size / 2. - 2.5);
            c.dot(at.0, at.1, 7., 0, 1.);
            self.badge(c, self.lit_mark(p, said.mark), said.mark, at, 5.5)
        }
    }
    /// Something waits for an answer.
    pub(super) fn asks_mark(&self, c: &Canvas, at: (f32, f32)) {
        self.badge(c, AMBER, At::Unseen, at, 6.5)
    }
    /// How a step went, as a small round sign.
    fn badge(&self, c: &Canvas, ink: u32, mark: At, (x, y): (f32, f32), r: f32) {
        c.dot(x, y, r, ink, 1.);
        // Ink on a light keeps its own colour on every sheet.
        let ink = if c.is_pale() { INK } else { 0x1a0f08 };
        match mark {
            At::Failed => {
                let side = r * 1.4;
                c.glyph(Glyph::Close, x - side / 2., y - side / 2., side, ink)
            }
            _ => c.text_center("?", x - 9., y - 0.4, 18., r * 1.7, 1, ink),
        }
    }
    /// The colour of a mark on the hardware, which is black under every
    /// sheet. Focus has no colour for what went well.
    fn lit_mark(&self, p: Palette, mark: At) -> u32 {
        match mark {
            At::Unseen => AMBER,
            At::Failed => ROSE,
            _ if p.style == InterfaceStyle::Focus => WHITE,
            _ => self.lamp(),
        }
    }
    /// The same on the sheet under it, where it has to read as a word does.
    fn mark_ink(&self, c: &Canvas, p: Palette, mark: At) -> u32 {
        let own = match mark {
            At::Unseen | At::Failed if c.is_pale() => mix(self.lit_mark(p, mark), 0x3a1200, 0.62),
            At::Unseen | At::Failed => return self.lit_mark(p, mark),
            _ if p.style == InterfaceStyle::Focus => WHITE,
            _ => self.lit(c),
        };
        self.word(c, own)
    }
    /// The accent as it is lit where this is drawn: on the hardware, or on
    /// the sheet.
    fn lit(&self, c: &Canvas) -> u32 {
        if c.is_pale() {
            self.hue
        } else {
            self.lamp()
        }
    }
    /// The words of the line, in the room up to `right`.
    pub(super) fn deed_line(&self, c: &Canvas, p: Palette, (x, y): (f32, f32), right: f32) {
        let s = &self.steps;
        // It leaves the way it reads, upward, and the next comes from below.
        let far = if self.calm { 3. } else { 7. };
        let same = |a: &Said, b: &Said| a.says == b.says && a.next == b.next && a.asks == b.asks;
        self.take_over(c, far, same, |said| {
            // Each has the room it had beside what stood at its own end.
            let room = right + s.said.tail_wide - said.tail_wide - x;
            let tall = said.tall() + 26.;
            let _room = c.clip_scope(x - 2., y - tall / 2., room.max(0.) + 2., tall);
            let light = if matches!(said.tail, Tail::Stop) && !said.asks {
                let still = !self.micro || self.reduced;
                let at = s.pass() as f32 / ROUND as f32 / 0.62;
                Light::Passing((!still).then_some(at), self.lamp())
            } else {
                Light::Plain
            };
            said.draw(c, p, (x, y), light)
        })
    }
    /// What stands at the end of the line, up to `right`: the stop, the way
    /// back, the thing to do instead, or how it went.
    pub(super) fn deed_end(&self, c: &Canvas, p: Palette, right: f32, y: f32) {
        let same = |a: &Said, b: &Said| a.tail == b.tail;
        self.take_over(c, 0., same, |said| {
            self.draw_tail(c, p, said, (right - said.tail_wide, y))
        })
    }
    fn draw_tail(&self, c: &Canvas, p: Palette, said: &Said, (x, y): (f32, f32)) {
        let left = self.steps.span.left();
        let (w, h) = (said.tail_wide, KEY);
        let top = y - h / 2.;
        let bounds = (x, top, w, h);
        let Some(k) = said.tail.control() else {
            if let Tail::Mark(mark) = said.tail {
                self.deed_mark(c, p, mark, (x + w / 2., y))
            }
            return;
        };
        let r = c.pill(h);
        let heat = self.heat(k).min(1.);
        self.button(c, k, bounds, r, || match said.tail {
            Tail::Stop => {
                c.fill(x, top, w, h, r, WHITE, 0.13 + 0.1 * heat);
                self.framed(c, p, bounds, r);
                let side = c.snap(8.);
                let at = (c.snap(x + (w - side) / 2.), c.snap(y - side / 2.));
                c.fill(at.0, at.1, side, side, 2., WHITE, 1.)
            }
            Tail::Dismiss => {
                if self.steps.span.long > 0. {
                    let gauge = RingGauge {
                        x: x + w / 2.,
                        y,
                        r: 10.,
                        width: 1.6,
                        value: left,
                        done: 0.,
                    };
                    c.ring_gauge(gauge, None, self.lamp(), p)
                } else {
                    // Nothing runs out.
                    c.fill(x, top, w, h, r, WHITE, 0.13 + 0.1 * heat);
                    self.framed(c, p, bounds, r)
                }
                let ink = mix(LIGHT, WHITE, heat);
                c.glyph(Glyph::Close, x + w / 2. - 6., y - 6., 12., ink)
            }
            _ => {
                self.plate(c, p, bounds, r, heat);
                if k == Control::Undo {
                    self.time_left(c, p, bounds, r, left)
                }
                c.text_center(said.tail.label(), x, y - 0.5, w, LABEL, 1, WHITE)
            }
        })
    }
    /// An edge for a control whose face alone would not be seen.
    fn framed(&self, c: &Canvas, p: Palette, (x, y, w, h): Box4, r: f32) {
        if p.contrast || c.theme().is_some() {
            c.ring(x, y, w, h, r, WHITE, 0.6, 1.)
        }
    }
    /// How an act went, where nothing can be pressed for it.
    fn deed_mark(&self, c: &Canvas, p: Palette, mark: At, (x, y): (f32, f32)) {
        let how = Manner {
            world: World::of(&p),
            calm: self.calm,
            plays: (self.micro && !self.reduced).then_some(IconMotion::Subtle),
        };
        let age = (self.steps.age - 0.12).max(0.);
        let ink = self.lit_mark(p, mark);
        match mark {
            At::Seen => {
                let t = 0.62 + 0.38 * how.change(Moving::DownloadCheck, age);
                c.moving(Moving::DownloadCheck, t, (x - 9., y - 9.), 18., ink, how)
            }
            At::Unseen | At::Failed => self.badge(c, ink, mark, (x, y), 7.5),
            At::Doing | At::Left => {}
        }
    }
    /// The time that is left, inside what will go or be taken when it is
    /// over: light that runs out of its rim in Sable, a tone that drains
    /// from it in Focus, a scale of marks along its foot in Dither, and a
    /// bar there where only plain inks are seen.
    fn time_left(&self, c: &Canvas, p: Palette, (x, y, w, h): Box4, r: f32, left: f32) {
        let plain = p.contrast || c.theme().is_some();
        if p.style == InterfaceStyle::Dither && !plain {
            let cell = (1. / c.px).round().max(1.) * c.px;
            let (step, tall) = (3. * cell, 3. * cell);
            let room = w - 2. * r.max(4.);
            let count = (room / step) as usize;
            let from = c.snap(x + (w - count as f32 * step + 2. * cell) / 2.);
            let (y, lit) = (c.snap(y + h) - tall, (left * count as f32).ceil() as usize);
            for i in 0..count {
                let (ink, a) = if i < lit {
                    (self.lit(c), 1.)
                } else {
                    (WHITE, 0.2)
                };
                c.fill(from + i as f32 * step, y, cell, tall, 0., ink, a)
            }
            return;
        }
        let _part = c.clip_scope(x, y, c.snap(w * left), h);
        if plain {
            let _foot = c.clip_scope(x, y + h - 3., w, 3.);
            return c.fill(x, y, w, h, r, WHITE, 1.);
        }
        if p.style == InterfaceStyle::Focus {
            return c.fill(x, y, w, h, r, WHITE, 0.13);
        }
        // Nothing of it runs behind the word.
        let thin = (1.25 / c.px).round().max(1.) * c.px;
        let half = thin / 2.;
        let (w, h, r) = (w - thin, h - thin, r - half);
        c.ring(x + half, y + half, w, h, r, self.lit(c), 1., thin)
    }
    /// What lies on the sheet under the line.
    pub(super) fn deed_sheet(&self, c: &Canvas, p: Palette) {
        let s = &self.steps;
        let come = s.open.x.clamp(0., 1.);
        let _ink = c.pale_scope(p.light);
        let turned = s.turn * s.turn * (3. - 2. * s.turn);
        c.fade(((come - 0.3) / 0.7).clamp(0., 1.), || {
            c.local(0., 8. * (1. - come), 1., || {
                let Some(old) = &s.asked else {
                    return self.deed_page(c, p, s.ask.as_ref());
                };
                c.fade(handover(1. - turned, false), || {
                    self.deed_page(c, p, Some(old))
                });
                // Where the sheet goes in with the answer nothing follows.
                if self.state == State::Steps {
                    c.fade(handover(turned, true), || {
                        self.deed_page(c, p, s.ask.as_ref())
                    })
                }
            })
        })
    }
    fn deed_page(&self, c: &Canvas, p: Palette, ask: Option<&Ask>) {
        match ask {
            Some(ask @ Ask::May { no, yes }) => self.draw_may(c, p, ask, [no, yes]),
            Some(ask @ Ask::Which(answers)) => self.draw_which(c, p, ask, answers),
            None => self.draw_run(c, p),
        }
    }
    fn draw_may(&self, c: &Canvas, p: Palette, ask: &Ask, labels: [&str; 2]) {
        let s = &self.steps;
        for (i, bounds) in self.answers(ask) {
            let k = Control::Answer(i);
            let (x, y, w, h) = bounds;
            let r = c.pill(h);
            self.button(c, k, bounds, r, || {
                if i == 0 {
                    self.plate(c, p, bounds, r, self.heat(k));
                    // It is what happens when nobody answers.
                    self.time_left(c, p, bounds, r, s.span.left());
                    return c.text_center(labels[0], x, y + h / 2. - 0.5, w, 12.5, 1, WHITE);
                }
                // It lights up as it comes alive.
                let live = s.live();
                let live = if self.reduced {
                    live.floor()
                } else {
                    live * live
                };
                if live < 1. {
                    self.plate(c, p, bounds, r, 0.);
                    c.text_center(labels[1], x, y + h / 2. - 0.5, w, 12.5, 1, WHITE)
                }
                c.fade(live, || {
                    self.answer(c, p, bounds, labels[1], true, self.heat(k))
                })
            })
        }
    }
    fn draw_which(&self, c: &Canvas, p: Palette, ask: &Ask, answers: &[Answer]) {
        const NUMBER: [&str; ANSWERS] = ["1", "2", "3"];
        for ((i, bounds), answer) in self.answers(ask).zip(answers) {
            let k = Control::Answer(i);
            let (x, y, w, h) = bounds;
            let r = c.pill(h).min(concentric(body::CORNER, BESIDE));
            self.button(c, k, bounds, r, || {
                self.plate(c, p, bounds, r, self.heat(k));
                let at = (x + 9., y + (h - 22.) / 2.);
                let window = Face::Glyph(Glyph::Window);
                let face = answer.face.as_ref().unwrap_or(&window);
                self.draw_face(c, p, Some(face), at, 22.);
                c.text(
                    &answer.name,
                    x + 41.,
                    y + h / 2. - 0.5,
                    w - 82.,
                    13.,
                    1,
                    WHITE,
                );
                self.keycap(c, x + w - 30., y + (h - 18.) / 2., 20., NUMBER[i])
            })
        }
    }
    /// What has been done, the newest first: a step that is over comes down
    /// here from the line.
    fn draw_run(&self, c: &Canvas, p: Palette) {
        let s = &self.steps;
        let (left, w) = self.deed_sides();
        let top = self.bar.x + LEAD;
        let feed = s.feed.x.max(0.);
        let tall = s.rows() as f32 * ROW;
        self.draw_run_rail(c, (left + w - 10., top + 4., tall - 8.));
        let _view = c.clip_scope(left, top - LEAD, w, tall + LEAD);
        let done = s.run[..s.listed()].iter().rev().enumerate();
        for (i, step) in done.skip(feed as usize).take(LIST + 1) {
            let place = i as f32 - feed;
            // It is not cut off at the edges of the view, it goes.
            let there = (1. + place).min(LIST as f32 - place).clamp(0., 1.);
            let y = top + (place + 0.5) * ROW;
            c.fade(there * there, || {
                self.draw_step(c, p, step, (left + MARKS, y), left + w - 20.)
            })
        }
    }
    fn draw_step(&self, c: &Canvas, p: Palette, step: &Step, (x, y): (f32, f32), right: f32) {
        let (mark, ink) = (step.mark, self.mark_ink(c, p, step.mark));
        match mark {
            At::Doing => {
                if let Some(face) = &step.face {
                    self.draw_face(c, p, Some(face), (x - 8., y - 8.), 16.)
                }
            }
            At::Seen => c.glyph(Glyph::Check, x - 7., y - 7., 14., ink),
            At::Unseen | At::Failed => self.badge(c, ink, mark, (x, y), 6.5),
            At::Left => c.glyph(Glyph::Minus, x - 7., y - 7., 14., p.secondary_ink()),
        }
        let mut room = right - x - WORDS;
        let quiet = (step.far.as_str(), p.secondary_ink());
        for (word, ink) in [(mark.word(), ink), quiet] {
            if !word.is_empty() {
                let wide = c.measure(word, 11.5, 1) + 12.;
                c.text_right(word, right - wide, y - 0.5, wide, 11.5, 1, ink);
                room -= wide
            }
        }
        let said = match mark {
            At::Seen | At::Left => p.secondary_ink(),
            _ => WHITE,
        };
        c.text(&step.says, x + WORDS, y - 0.5, room, 13., 1, said)
    }
    /// Beside a run that is longer than the sheet: where its view is.
    fn draw_run_rail(&self, c: &Canvas, (x, top, tall): (f32, f32, f32)) {
        let s = &self.steps;
        if s.listed() <= LIST {
            return;
        }
        let part = tall / s.listed() as f32;
        c.fill(x, top, 3., tall, 1.5, WHITE, 0.09);
        c.fill(
            x,
            top + part * s.feed.x.clamp(0., (s.listed() - LIST) as f32),
            3.,
            part * LIST as f32,
            1.5,
            LIGHT,
            0.6,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::{headless, Cache};
    use std::time::Duration;

    fn doing(says: &str) -> Step {
        Step {
            says: says.into(),
            ..Default::default()
        }
    }
    fn end(says: &str, mark: At, key: Option<Key>) -> End {
        End {
            says: says.into(),
            mark,
            key,
            ..Default::default()
        }
    }
    fn may() -> Ask {
        Ask::May {
            no: "Keep it".into(),
            yes: "Delete".into(),
        }
    }
    fn which(n: usize) -> Ask {
        let answer = |i| Answer {
            name: format!("Teams {i}"),
            face: None,
        };
        Ask::Which((0..n).map(answer).collect())
    }
    /// A moment so many seconds ago.
    fn ago(seconds: f32) -> Instant {
        Instant::now() - Duration::from_secs_f32(seconds)
    }
    fn settle(i: &mut Island) {
        i.update(1., true);
        for _ in 0..90 {
            i.update(1. / 60., false);
        }
    }
    /// What is under every place of the Notch, in steps of two.
    fn controls(i: &Island) -> Vec<Control> {
        let (w, h) = i.surface_size();
        let mut found = vec![];
        for y in 0..(h / 2.) as usize {
            for x in 0..(w / 2.) as usize {
                let at = (MIDDLE - w / 2. + x as f32 * 2., y as f32 * 2. + 1.);
                if let Some(k) = i.control(at.0, at.1).filter(|k| !found.contains(k)) {
                    found.push(k)
                }
            }
        }
        found
    }

    #[test]
    fn a_step_that_was_not_seen_to_never_looks_done() {
        let mut s = Steps::default();
        s.step(doing("Opening Music"));
        s.step(doing("Searching"));
        assert_eq!(s.run[0].mark, At::Unseen);
        s.step(Step {
            mark: At::Seen,
            ..doing("Searched")
        });
        assert_eq!((s.run.len(), s.run[1].mark), (2, At::Seen));
        s.step(doing("Adding"));
        s.step_instead(doing("Pressing Play"));
        assert_eq!((s.run.len(), s.run[2].says.as_str()), (3, "Pressing Play"));
        s.end(end("Stopped", At::Left, None), Instant::now(), 0.);
        assert_eq!(s.run[2].mark, At::Unseen);
        assert_ne!(At::Unseen.word(), At::Seen.word());
        assert_ne!(At::Unseen.word(), At::Failed.word());
    }
    #[test]
    fn the_list_has_what_is_over_and_the_line_what_is_on() {
        let mut s = Steps::default();
        s.step(doing("One"));
        assert_eq!(s.listed(), 0);
        s.step(doing("Two"));
        s.step(doing("Three"));
        assert_eq!((s.listed(), s.words().as_str()), (2, "Three"));
        s.end(end("Done", At::Seen, None), Instant::now(), 0.);
        assert_eq!(s.listed(), 3);
        // The next act has nothing to do with this run.
        s.step(doing("Another"));
        assert_eq!((s.run.len(), s.listed()), (1, 0));
        s.end(end("Done", At::Seen, None), Instant::now(), 0.);
        assert_eq!(s.listed(), 0, "one step has nothing to tell beside its end");
        s.step(doing("One"));
        s.step(doing("Two"));
        s.clear();
        s.end(end("Volume at 30%", At::Seen, None), Instant::now(), 0.);
        assert_eq!(s.listed(), 0);
    }
    #[test]
    fn whoever_reads_further_down_keeps_their_place() {
        let mut i = Island::default();
        for n in 0..9 {
            i.steps.step(doing(&format!("Step {n}")))
        }
        i.scroll_steps(-2.);
        assert_eq!(i.steps.first(), 2);
        i.steps.step(doing("Step 9"));
        assert_eq!(i.steps.first(), 3);
        i.scroll_steps(-50.);
        assert_eq!(i.steps.first(), 9 - LIST);
        i.scroll_steps(50.);
        assert_eq!(i.steps.first(), 0);
        i.steps.step(doing("Step 10"));
        assert_eq!(i.steps.first(), 0);
    }
    #[test]
    fn nothing_decides_a_question_in_its_first_moments() {
        let mut s = Steps::default();
        s.ask("Delete it?".into(), None, may(), ago(SETTLE - 0.2), 30.);
        assert!(!s.settled());
        s.ask("Delete it?".into(), None, may(), ago(SETTLE + 0.01), 30.);
        assert!(s.settled());
        // The time that is left is seen to run out, and ends.
        assert!(s.next().is_some_and(|n| n > 0. && n <= 30. / PARTS + 0.01));
        s.span = Span::new(ago(31.), 30.);
        assert_eq!((s.span.left(), s.next()), (0., None));
    }
    #[test]
    fn every_answer_can_be_pressed_where_it_is_drawn() {
        for style in [
            NotchStyle::HardwareNotch,
            NotchStyle::FloatingPill,
            NotchStyle::MinimalHairline,
        ] {
            for (ask, count, tail) in [
                (may(), 2, None),
                (which(2), 2, Some(Control::Dismiss)),
                (which(7), ANSWERS, Some(Control::Dismiss)),
            ] {
                let mut i = Island {
                    style,
                    state: State::Steps,
                    ..Default::default()
                };
                let asks = "Delete the playlist “Road Trip” from Apple Music?";
                i.steps.ask(asks.into(), None, ask, ago(1.), 30.);
                settle(&mut i);
                let found = controls(&i);
                let answers = (0..count).map(Control::Answer);
                let want: Vec<_> = answers.chain(tail).collect();
                assert!(
                    want.iter().all(|k| found.contains(k)),
                    "{style:?} {found:?}"
                );
                assert_eq!(found.len(), want.len(), "{style:?} {found:?}");
                // In reach of a finger as well as of a pointer.
                let ask = i.steps.ask.as_ref().unwrap();
                assert!(i.answers(ask).all(|(_, b)| b.2 >= 24. && b.3 >= 24.));
            }
        }
    }
    #[test]
    fn the_stop_is_at_the_end_of_the_line_from_first_to_last() {
        let mut i = Island::default();
        i.steps.step(doing("Opening Apple Music"));
        settle(&mut i);
        assert!(controls(&i).contains(&Control::StopRun));
        i.steps.step(Step {
            mark: At::Seen,
            ..doing("Opened Apple Music")
        });
        i.steps.step(doing("Searching for the album"));
        settle(&mut i);
        assert!(controls(&i).contains(&Control::StopRun));
        assert!(controls(&i).contains(&Control::Steps));
        // A question in the middle of it leaves the stop where it is.
        i.steps.ask("Add it?".into(), None, may(), ago(1.), 30.);
        i.state = State::Steps;
        settle(&mut i);
        assert!(controls(&i).contains(&Control::StopRun));
        i.steps
            .end(end("Added", At::Seen, Some(Key::Undo)), ago(0.), 10.);
        i.state = State::Rest;
        settle(&mut i);
        let found = controls(&i);
        assert!(!found.contains(&Control::StopRun) && found.contains(&Control::Undo));
        i.steps.fold();
        settle(&mut i);
        assert!(controls(&i).contains(&Control::Undo));
        i.steps.clear();
        settle(&mut i);
        assert!(!controls(&i).contains(&Control::Undo));
    }
    /// The figures of a job change where they stand, and the line keeps the
    /// width they had.
    #[test]
    fn a_job_with_files_changes_its_figures_in_place() {
        let mut i = Island::default();
        let job = |far: &str| Step {
            far: far.into(),
            ..doing("Copying 3 items to Backup")
        };
        i.steps.pass_on(true);
        i.steps.job(
            job("9%, 210 MB/s, 14 minutes left"),
            vec![doing("Deleting")],
        );
        settle(&mut i);
        let wide = i.surface_size().0;
        assert_eq!(i.steps.listed(), 1);
        let found = controls(&i);
        assert!(found.contains(&Control::StopRun) && found.contains(&Control::Steps));
        i.steps.job(job("99%"), vec![]);
        assert!(i.steps.was.is_none(), "nothing takes the place of anything");
        settle(&mut i);
        assert_eq!((i.surface_size().0, i.steps.listed()), (wide, 0));
        assert!(i.steps.words().ends_with("99%"));
        // What comes next is no part of it.
        i.steps.pass_on(false);
        i.steps.step(doing("Opening Music"));
        assert_eq!((i.steps.run.len(), i.steps.files), (1, false));
    }
    /// The sign can be pressed wherever it stands, but takes the line from
    /// nobody, and a line about files needs no sign of them beside it.
    #[test]
    fn the_sign_of_files_leads_to_them() {
        let mut i = Island {
            errand: Some(Errand::Files(Some(45))),
            ..Default::default()
        };
        i.readout.time = "9:41 AM".into();
        i.readout.date = "Thu 17".into();
        i.readout.temp = "72°F".into();
        settle(&mut i);
        assert!(controls(&i).contains(&Control::Jobs));
        let wide = i.surface_size().0;
        i.errand = Some(Errand::Files(None));
        settle(&mut i);
        assert!(controls(&i).contains(&Control::Jobs) && i.surface_size().0 < wide);
        i.steps.step(doing("Opening Music"));
        settle(&mut i);
        assert!(!controls(&i).contains(&Control::Jobs));
        assert_eq!(i.activities().1, Some(Activity::Errand));
        i.steps.pass_on(true);
        i.steps.job(doing("Copying"), vec![]);
        assert_eq!(i.activities(), (Some(Activity::Deed), None));
        // One that waits for an answer goes before a timer, and one that is
        // at work after it.
        i.steps.clear();
        i.readout.countdown = Some(Countdown {
            id: 1,
            seconds: 5,
            total: 9,
        });
        let (errand, timer) = (Some(Activity::Errand), Some(Activity::Timer));
        assert_eq!(i.activities(), (timer, errand));
        i.errand = Some(Errand::FilesAsk);
        assert_eq!(i.activities(), (errand, timer));
    }
    #[test]
    fn it_rests_once_it_has_been_said_and_leaves_nothing_behind() {
        let mut i = Island::default();
        i.update(1., true);
        let before = i.surface_size();
        let undo = Some(Key::Undo);
        i.steps
            .end(end("Discord closed", At::Seen, undo), ago(0.), 10.);
        settle(&mut i);
        assert!(!i.update(1. / 60., false), "a line that says so moves");
        i.steps.fold();
        settle(&mut i);
        assert!(!i.update(1. / 60., false), "the way back moves");
        i.steps.clear();
        settle(&mut i);
        assert!(!i.update(1. / 60., false));
        assert_eq!(i.surface_size(), before);
        assert!(i.steps.said.says.is_empty() && i.steps.run.is_empty());
    }
    #[test]
    fn only_the_light_moves_in_a_run_and_not_where_motion_is_off() {
        let mut i = Island::default();
        i.steps.step(doing("Opening Apple Music"));
        settle(&mut i);
        assert!(i.update(1. / 60., false) && i.ambient_ear_only);
        i.micro = false;
        settle(&mut i);
        assert!(!i.update(1. / 60., false));
        i.micro = true;
        i.update(1., true);
        assert!(!i.update(1. / 60., true));
    }
    /// The patch that is drawn for the light in the words gives the frame a
    /// whole drawing would.
    #[test]
    fn the_light_in_the_words_is_drawn_as_a_whole_frame_would() {
        for (scale, material, style) in [
            (1., Material::PitchObsidian, NotchStyle::HardwareNotch),
            (1.5, Material::DarkLiquidGlass, NotchStyle::FloatingPill),
            (2., Material::LightLiquidGlass, NotchStyle::HardwareNotch),
        ] {
            let size = |n: f32| (n * scale) as i32;
            let (r, bounds) = headless(size(500.), size(266.)).unwrap();
            let look = Look {
                material,
                ..Default::default()
            };
            let p = Palette::of(look, true);
            let mut i = Island {
                style,
                ..Default::default()
            };
            i.steps.step(doing("Opening Apple Music"));
            settle(&mut i);
            i.needs_measure = false;
            assert!(i.update(1. / 60., false) && i.ambient_ear_only);
            let patch = i.ear_patch().unwrap();
            let (mut whole, mut parts) = (None, None);
            r.frame_with_overlay(
                &mut parts,
                bounds,
                scale,
                patch,
                |c| i.draw_ear_base(c, p),
                |c| i.draw_ear_overlay(c, p),
            )
            .unwrap();
            for _ in 0..40 {
                i.update(1. / 20., false);
                r.frame(&mut whole, bounds, scale, |c| i.draw(c, p))
                    .unwrap();
                r.patch_overlay(&mut parts, bounds, scale, |c| i.draw_ear_overlay(c, p))
                    .unwrap();
                let pixels = |c: &Option<Cache>| c.as_ref().unwrap().pixels().to_vec();
                assert!(pixels(&whole) == pixels(&parts), "{scale} {material:?}");
            }
        }
    }
    #[test]
    fn a_line_never_leaves_the_notch() {
        let long = "Added the album “A very long name that goes on and on and on” to the \
                    playlist “Another very long name that goes on” in Apple Music";
        let mut i = Island::default();
        i.steps.end(
            end(
                long,
                At::Unseen,
                Some(Key::Offer("Open the playlist".into())),
            ),
            ago(0.),
            0.,
        );
        settle(&mut i);
        let (w, h) = i.surface_size();
        assert!(w <= 480. && h <= 60., "{w} {h}");
        i.steps.ask(long.repeat(3), None, may(), ago(1.), 30.);
        i.state = State::Steps;
        settle(&mut i);
        let (w, h) = i.surface_size();
        assert!(w <= SHEET.1 && h <= 160., "{w} {h}");
        assert_eq!(i.steps.said.rows.len(), ROWS);
    }
}
