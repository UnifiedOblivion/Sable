//! Ask at work, on the Notch: each step of a run, what came of an act, and
//! what the person has to be asked.
//!
//! What acts hands over a [`Line`] or an [`Outcome`] and hears in
//! [`App::chose`] what the person chose. Here is where it is shown, for how
//! long, and what a key, a click or the time makes of it. Nothing in here
//! changes anything on the PC.
use super::*;
use crate::access::Say;
use island::grip::Grip;
use island::steps::{Answer, Ask, At, End, Face, Key, Span, Step, Steps};
use island::Control;
use render::Glyph;
use serde::Serialize;
use std::{sync::Arc, time::Instant};
use voice::acts::{self, Act, Line, Of, Outcome, Power, Web};
use voice::tts::Cue;

/// Seconds a finished act has the line, seconds it can be taken back, and
/// seconds a question waits before the answer is no.
const TOLD: f64 = 2.;
const BACK: f32 = 10.;
const WAIT: f32 = 30.;
/// Seconds the pointer can keep a line there, all in all: one that was left
/// lying on the Notch keeps nothing for good.
const HELD: f64 = 30.;
/// Seconds a list of steps stays open once the pointer has gone.
const AWAY: f64 = 4.;
/// Seconds after which a step nobody ends is no longer shown. Every act has a
/// limit of its own far below this.
const LOST: f64 = 180.;
/// The acts that Settings lists, the newest first.
pub const KEPT: usize = 50;
pub const ESCAPE: i32 = 0x51c;

/// What the person chose, or the time chose for them.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// To the question whose target the host holds under this number.
    Yes(u64),
    No(u64),
    /// One of the answers, counted from nought, or none of them.
    Which(Option<usize>),
    Undo(acts::Undo),
    Offer(Act),
    Stop,
}
/// What left this PC for an act.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sent {
    #[default]
    Nothing,
    /// What was said, as sound and only to be written down.
    Voice,
    /// What was said or typed, for a model to choose the act.
    Words,
    /// That, and the short list of the controls of one window.
    Controls,
    /// That, and a picture of one window.
    Picture,
}
/// How an act ended, as Settings lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Done,
    Unseen,
    Failed,
    Stopped,
    Declined,
}
/// One act that was asked for, and what came of it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Record {
    /// In milliseconds since 1970.
    pub at: u64,
    pub says: String,
    pub how: How,
    pub sent: Sent,
    /// The words that were searched for went to Apple as well, which is no
    /// model and gets nothing else.
    pub apple: bool,
}
/// What an answer is to.
enum Asked {
    May(u64),
    Which,
    /// To a run that waits for it. The first answer of a `may` is its yes.
    Run {
        may: bool,
        reply: std::sync::mpsc::Sender<Option<usize>>,
    },
}
#[derive(Default)]
pub struct Deeds {
    /// The display whose Notch has the line. Without one the line is in the
    /// Side Notch, or nowhere.
    on: Option<usize>,
    /// The line where no display has a Notch.
    pub apart: Steps,
    /// The Side Notch was opened for it.
    called: bool,
    asked: Option<Asked>,
    /// What had left this PC when the question was put.
    sent: Sent,
    /// The same of what went to Apple's search, until it is on the list.
    pub apple: bool,
    undo: Option<acts::Undo>,
    offer: Option<voice::task::Instead>,
    pub told: told::Told,
    /// Jobs that change files, which use the line while Ask does not.
    pub files: files::Work,
    /// The line round the window Sable has its hands in.
    hands: hands::Hands,
    /// Seconds the words still have where they can be read, and when that was
    /// last counted.
    words: f64,
    at: f64,
    /// Seconds the pointer has kept the line, and seconds it has been gone.
    held: f64,
    away: f64,
    /// The app the line is about, while its picture is on its way.
    app: String,
    /// How much of the time that is left was last drawn.
    parts: u32,
    /// Esc is Ask's as long as there is something to stop or to answer.
    escape: bool,
    pub records: std::collections::VecDeque<Record>,
    /// What was last chosen, where no acts are joined.
    #[cfg(test)]
    pub chosen: Option<Chosen>,
    /// The newest record is of a run that was stopped here, before what acts
    /// said so.
    stopped: bool,
    /// The request that was stopped. What was still under way for it can tell
    /// a little later what came of it.
    cut: Option<u64>,
}

fn at(at: acts::At) -> At {
    match at {
        acts::At::Doing => At::Doing,
        acts::At::Seen => At::Seen,
        acts::At::Unseen => At::Unseen,
        acts::At::Failed => At::Failed,
    }
}
/// The app an act is about, by the name it was given.
fn app_of(act: &Act) -> Option<&str> {
    match act {
        Act::Open { app } | Act::Look { app, .. } => Some(app),
        Act::Close { app } | Act::Quit { app, .. } | Act::Place { app, .. } => app.as_deref(),
        Act::Find { app, .. } => app.as_deref(),
        Act::Media { player, .. } | Act::Music { player, .. } => player.as_deref(),
        Act::Web { browser, .. } => browser.as_deref(),
        Act::Level { of, .. } | Act::Mute { of, .. } => match of {
            Of::App(app) => Some(app),
            _ => None,
        },
        _ => None,
    }
}
/// The sign of an act that has no app, or one without a picture.
fn sign_of(act: &Act) -> Option<Glyph> {
    Some(match act {
        Act::Level { of, .. } | Act::Mute { of, .. } => match of {
            Of::Microphone => Glyph::Mic,
            Of::Screen => Glyph::Sun,
            _ => Glyph::Volume,
        },
        Act::Media { .. } | Act::Music { .. } => Glyph::Music,
        Act::Setting { .. } | Act::Page { .. } | Act::Sable { .. } => Glyph::Sliders,
        Act::Power { kind } => match kind {
            Power::Lock => Glyph::Lock,
            Power::ScreenOff => Glyph::DisplayOff,
            Power::Sleep => Glyph::Moon,
            Power::Restart => Glyph::Restart,
            Power::ShutDown => Glyph::Power,
            Power::SignOut => Glyph::SignOut,
            Power::EmptyBin => Glyph::Trash,
        },
        Act::Link { .. } => Glyph::External,
        Act::Web { what, .. } => match what {
            Web::Search { .. } => Glyph::Search,
            _ => Glyph::External,
        },
        Act::Find { .. } | Act::Photos { .. } => Glyph::Search,
        Act::Note { .. } | Act::Notebook => Glyph::Memo,
        Act::Remind { .. } | Act::Alarm { .. } => Glyph::Alarm,
        Act::Timer { .. } | Act::StopTimer => Glyph::Timer,
        Act::Open { .. } | Act::Close { .. } | Act::Quit { .. } | Act::Place { .. } => {
            Glyph::Window
        }
        _ => return None,
    })
}
/// Whether Sable may take a key from every other app. A test never does.
fn armed(app: &App) -> bool {
    app.items.live && app.bar.writable
}

impl App {
    /// The display whose Notch has the line, as long as there is one.
    fn deed_home(&self) -> Option<usize> {
        let has = |s: &usize| {
            let screen = self.screens.get(*s);
            screen.is_some_and(|s| s.connected && s.notch_wanted && s.notch.is_some())
        };
        self.deeds.on.filter(has)
    }
    fn deed_island(&self) -> Option<&Island> {
        self.deed_home().map(|s| self.screens[s].island())
    }
    /// The line of Ask where it stands in the Side Notch, for want of a Notch.
    pub fn deed_beside(&self) -> Option<&Steps> {
        let beside = self.deed_home().is_none() && self.deeds.apart.shows();
        beside.then_some(&self.deeds.apart)
    }
    /// The Side Notch stands open for something the person has to read or to
    /// answer. What went as asked only lights its tab.
    pub fn deed_calls(&self) -> bool {
        self.deed_beside().is_some_and(|s| {
            let news = s.speaks() && matches!(s.mark(), At::Failed | At::Unseen);
            s.asks() || news || s.grip() != Grip::Free
        })
    }
    /// A button of Ask's row in the Side Notch, by its place.
    pub fn deed_pick(&mut self, k: usize) {
        let steps = self.deed_steps();
        // The last of several names is none of them.
        let none = matches!(&steps.ask, Some(Ask::Which(answers)) if k >= answers.len());
        let control = match steps.key() {
            _ if steps.asks() && none => Control::Dismiss,
            _ if steps.asks() => Control::Answer(k),
            _ if steps.running() => Control::StopRun,
            Some(Key::Undo) => Control::Undo,
            Some(Key::Offer(_)) => Control::Offer,
            None => return,
        };
        self.deed_press(control)
    }
    /// The line of Ask, wherever it is.
    pub fn deed_steps(&self) -> &Steps {
        self.deed_island().map_or(&self.deeds.apart, |n| &n.steps)
    }
    fn deed_steps_mut(&mut self) -> &mut Steps {
        match self.deed_home() {
            Some(s) => &mut self.screens[s].island_mut().steps,
            None => &mut self.deeds.apart,
        }
    }
    /// It is drawn again.
    fn deed_dirty(&mut self) {
        match self.deed_home() {
            Some(s) => self.screens[s].notch_surface_mut().dirty = true,
            None => self.side.dirty = true,
        }
    }
    /// Set the state of the Notch that has the line. The one the handlers
    /// speak of stays as it was.
    fn deed_state(&mut self, state: State) {
        if let Some(s) = self.deed_home() {
            let at = std::mem::replace(&mut self.notch_at, s);
            self.island_state(state);
            self.notch_at = at
        }
    }
    /// The display for the next line: the one that has the line now, else the
    /// one that listened, else the one the pointer is on.
    fn deed_place(&self) -> Option<usize> {
        let has = |s: &usize| {
            let screen = self.screens.get(*s);
            screen.is_some_and(|s| s.connected && s.notch_wanted && s.notch.is_some())
        };
        let now = self.deed_home().filter(|_| self.deed_steps().shows());
        now.or_else(|| self.listener())
            .into_iter()
            .chain([self.notice_screen()])
            .chain(0..self.screens.len())
            .find(has)
    }
    /// Make the Notch ready to say it. False where nothing can show it.
    fn deed_ready(&mut self) -> bool {
        self.files_give_way();
        let to = self.deed_place();
        self.deed_ready_on(to)
    }
    fn deed_ready_on(&mut self, to: Option<usize>) -> bool {
        if self.deeds.on != to {
            self.deed_steps_mut().clear();
            self.deeds.on = to
        }
        // The time before the line was there does not count.
        self.deeds.at = now();
        self.deeds.held = 0.;
        self.deeds.away = 0.;
        let Some(s) = to else {
            // Behind a full-screen app nobody sees the Side Notch either.
            return self.bar.prefs.side_notch && !self.side_notch.away;
        };
        if self.bar.shelf.notice_on.is_some_and(|on| on.0 == s) {
            self.end_notice()
        }
        let recording = self.voice_engine.is_recording();
        let island = self.screens[s].island_mut();
        // The question has been heard. What thinks about it now says so here.
        if island.state == State::Active && !island.recording && !recording {
            island.hover.target = None;
            island.state = State::Rest
        }
        true
    }
    /// The line has changed: show it, and see that Esc is Ask's only while
    /// there is something for it to stop.
    fn deed_shown(&mut self) {
        let steps = self.deed_steps();
        let (asks, runs) = (steps.asks(), steps.running());
        // Nothing about files is so urgent that Esc is taken from an app.
        let escape = (asks || runs) && !steps.files;
        // A list stays open for as long as it has something in it.
        let lists = steps.speaks() && steps.listed() > 0;
        self.deeds.parts = steps.parts();
        if let Some(s) = self.deed_home() {
            let state = self.screens[s].island().state;
            let to = match state {
                State::Steps if asks || lists => State::Steps,
                State::Steps => State::Rest,
                State::Rest | State::Glance | State::Expanded if asks => State::Steps,
                other => other,
            };
            if to != state {
                self.deed_state(to)
            }
            // Behind a full-screen app the Notch comes out to say it.
            let _ = self.reveal(s);
        } else {
            self.sync_side();
            let calls = self.deed_calls() && !self.side_notch.away;
            if calls != std::mem::replace(&mut self.deeds.called, calls) {
                if calls {
                    self.side_close_at = None;
                    self.open_side_page(SideView::Live)
                } else if !self.side_notch.pinned && self.side_notch.over.is_none() {
                    self.side_close_at = Some(now() + 0.45)
                }
            }
        }
        self.deed_dirty();
        self.deed_escape(escape);
        self.deed_hands_shown()
    }
    fn deed_escape(&mut self, on: bool) {
        if self.deeds.escape == on || !armed(self) {
            return;
        }
        unsafe {
            if on {
                // Another app may have it. The Notch has the stop all the same.
                self.deeds.escape =
                    RegisterHotKey(None, ESCAPE, MOD_NOREPEAT, VK_ESCAPE.0 as u32).is_ok()
            } else {
                self.deeds.escape = false;
                let _ = UnregisterHotKey(None, ESCAPE);
            }
        }
    }
    /// The picture of an app as the Dock has it, by the name that was said.
    fn deed_picture(&mut self, name: &str) -> Option<Arc<Image>> {
        let key = voice::desktop::app_key(name);
        let apps = &self.bar.inventory.apps;
        let app = apps
            .iter()
            .find(|a| !key.is_empty() && voice::desktop::app_key(&a.name) == key)?;
        let cache = self.bar.icons.as_mut()?;
        cache.request(app, true);
        cache.images.get(&app.id).cloned()
    }
    fn deed_face(&mut self, name: Option<&str>, sign: Option<Glyph>) -> Option<Face> {
        self.deeds.app.clear();
        let Some(name) = name else {
            return sign.map(Face::Glyph);
        };
        let picture = self.deed_picture(name);
        if picture.is_none() {
            self.deeds.app = name.into()
        }
        picture.map(Face::Image)
    }
    /// Pictures have been read. The line may have waited for one.
    pub fn deed_pictures(&mut self) {
        if self.deeds.app.is_empty() || !self.deed_steps().shows() {
            return;
        }
        let name = self.deeds.app.clone();
        if let Some(picture) = self.deed_picture(&name) {
            self.deeds.app.clear();
            self.deed_steps_mut().picture(Face::Image(picture));
            self.deed_dirty()
        }
    }
    fn deed_record(&mut self, says: &str, how: How, sent: Sent) {
        let at = artifacts::now_ms();
        self.deeds.records.push_front(Record {
            at,
            says: says.into(),
            how,
            sent,
            apple: std::mem::take(&mut self.deeds.apple),
        });
        self.deeds.records.truncate(KEPT);
        self.deeds.stopped = false;
        self.ui.dirty = true
    }
    /// Words of an act went to Apple's search. Where its request was stopped
    /// it is on the list already.
    pub fn deed_asked_apple(&mut self, request: u64) {
        let cut = self.deeds.cut == Some(request);
        match self.deeds.records.front_mut() {
            Some(record) if cut && record.how == How::Stopped => {
                record.apple = true;
                self.ui.dirty = true
            }
            _ => self.deeds.apple = true,
        }
    }

    // ---- What acts tells the person ----

    /// A step of a run began, or came to an end.
    pub fn deed_line(&mut self, line: Line) {
        let mark = at(line.at);
        self.deed_step(line, mark, true)
    }
    /// What an act does now, in the place of what it did until now.
    pub fn deed_now(&mut self, line: Line) {
        self.deed_step(line, At::Doing, false)
    }
    /// A Windows question temporarily takes the place of the setting
    /// being changed. A result that has arrived meanwhile takes priority.
    pub(super) fn restore_prompt_step(&mut self, text: &str, step: Step) {
        let steps = self.deed_steps_mut();
        if steps.running()
            && !steps.asks()
            && steps
                .run
                .last()
                .is_some_and(|s| s.mark == At::Doing && s.says == text)
        {
            steps.step_instead(step);
            self.deed_shown();
        }
    }
    /// With `keep` the step before it stays on the list.
    fn deed_step(&mut self, line: Line, mark: At, keep: bool) {
        let face = self.deed_face(line.app.as_deref(), None);
        self.deed_ready();
        let said = match mark.word() {
            "" => line.says.clone(),
            word => format!("{}. {word}", line.says.trim_end_matches('.')),
        };
        (self.deeds.asked, self.deeds.undo, self.deeds.offer) = (None, None, None);
        self.deeds.words = LOST;
        let step = Step {
            says: line.says,
            face,
            mark,
            ..Default::default()
        };
        let steps = self.deed_steps_mut();
        if keep {
            steps.step(step)
        } else {
            steps.step_instead(step)
        }
        self.deed_shown();
        // What was seen to is said with the step that follows it.
        if mark != At::Seen {
            self.announce_as(&said, Say::Step)
        }
    }
    /// What came of an act or of a run. False where the person has to be
    /// asked and nothing can show the question: then the answer is no.
    pub fn deed_outcome(&mut self, act: &Act, outcome: Outcome, sent: Sent) -> bool {
        // What runs on the line from here on is Ask's own.
        self.files_give_way();
        let (mark, how) = match &outcome {
            Outcome::Done { .. } | Outcome::Already { .. } => (At::Seen, How::Done),
            Outcome::Unseen { .. } => (At::Unseen, How::Unseen),
            Outcome::Not { .. } => (At::Failed, How::Failed),
            _ => (At::Left, How::Stopped),
        };
        self.deeds.sent = sent;
        match outcome {
            Outcome::Done { says, undo } => {
                self.deeds.undo = undo;
                self.deed_end(act, says, mark, undo.map(|_| Key::Undo));
            }
            Outcome::Already { says } | Outcome::Unseen { says } => {
                self.deed_end(act, says, mark, None);
            }
            Outcome::Not { says, offer } => {
                let key = offer.as_ref().map(|o| Key::Offer(o.label.clone()));
                self.deed_end(act, says, mark, key);
                self.deeds.offer = offer.map(voice::task::Instead::Act)
            }
            // The person stopped it here, and has been told. What had been
            // sent by then is known only now.
            Outcome::Stopped if !self.deed_steps().running() => {
                if std::mem::take(&mut self.deeds.stopped) {
                    if let Some(record) = self.deeds.records.front_mut() {
                        record.sent = sent
                    }
                }
                return true;
            }
            Outcome::Stopped => self.deed_stopped(None),
            // An answer is shown as every other answer is.
            Outcome::Read { .. } | Outcome::Listed(_) => {
                self.deed_steps_mut().clear();
                self.deed_shown();
                return true;
            }
            Outcome::Which { asks, answers } => {
                let face = self.deed_face(app_of(act), None);
                let answers = answers.into_iter().take(island::steps::ANSWERS);
                let answers = answers.map(|name| {
                    let face = self.deed_picture(&name).map(Face::Image);
                    Answer { name, face }
                });
                let ask = Ask::Which(answers.collect());
                return self.deed_ask(asks, face, ask, Asked::Which);
            }
            Outcome::Confirm {
                asks,
                yes,
                no,
                held,
            } => {
                let face = self.deed_face(app_of(act), sign_of(act));
                let asked = Asked::May(held);
                return self.deed_ask(asks, face, Ask::May { no, yes }, asked);
            }
        }
        let says = self.deed_steps().words();
        self.deed_record(&says, how, sent);
        self.deeds.sent = Sent::Nothing;
        true
    }
    fn deed_end(&mut self, act: &Act, says: String, mark: At, key: Option<Key>) {
        self.files_give_way();
        let mut face = self.deed_face(app_of(act), sign_of(act));
        if face.is_none() && self.deed_steps().running() {
            face = self.deed_steps().face().cloned()
        }
        self.deed_ready();
        let back = if key.is_some() { BACK } else { 0. };
        // What went as asked is read at a glance. Anything else is news.
        self.deeds.words = match (&key, mark) {
            (Some(Key::Offer(_)), _) => BACK as f64,
            (_, At::Seen) if !says.contains(". ") => TOLD,
            _ => island::notice::seconds(&says) + 1.,
        };
        (self.deeds.asked, self.deeds.offer) = (None, None);
        let end = End {
            says,
            face,
            mark,
            key,
            ..Default::default()
        };
        self.deed_steps_mut().end(end, Instant::now(), back);
        self.deed_shown();
        let said = self.deed_said();
        match mark {
            At::Seen => self.cue(Cue::Done),
            At::Unseen | At::Failed => self.cue(Cue::NotDone),
            At::Doing | At::Left => {}
        }
        let good = mark == At::Seen;
        self.announce_as(&said, Say::End(good))
    }
    /// The end on the line as it is spoken, with what can be done about it.
    fn deed_said(&self) -> String {
        let steps = self.deed_steps();
        let said = steps.words();
        let name = match steps.key() {
            Some(Key::Undo) => "Undo",
            Some(Key::Offer(name)) => name,
            None => return said,
        };
        format!("{}. {name}: {}", said.trim_end_matches('.'), self.way_in())
    }
    /// Something that happens by itself, long after it was asked for. What can
    /// still be done about it stands there for as long as there is time.
    pub fn deed_news(&mut self, says: &str, offer: Option<(acts::Offer, f32)>) {
        let act = match &offer {
            Some((offer, _)) => (*offer.act).clone(),
            None => Act::Power {
                kind: Power::ShutDown,
            },
        };
        let key = |o: &(acts::Offer, f32)| Key::Offer(o.0.label.clone());
        self.deed_end(&act, says.into(), At::Unseen, offer.as_ref().map(key));
        if let Some((offer, seconds)) = offer {
            let steps = self.deed_steps_mut();
            steps.offer(offer.label.clone(), Instant::now(), seconds);
            self.deeds.words = seconds as f64;
            self.deeds.offer = Some(voice::task::Instead::Act(offer));
            self.deed_shown()
        }
    }
    /// The run was stopped: say how far it came. That nothing changed is only
    /// said where it is known. What was handed to an app a moment ago is done
    /// all the same.
    fn deed_stopped(&mut self, waited: Option<String>) {
        let steps = self.deed_steps();
        if !steps.running() {
            return;
        }
        let of = |mark| steps.run.iter().filter(|s| s.mark == mark).count();
        let done = match of(At::Seen) {
            0 => String::new(),
            1 => "1 step completed.".to_owned(),
            n => format!("{n} steps completed."),
        };
        let under_way = of(At::Doing) > 0 && !self.acts.only_reads();
        let next = match waited {
            // It got no further than its question, and says what was before.
            Some(before) if of(At::Unseen) == 0 => match before.as_str() {
                "" => done,
                before => format!("{done} {before}."),
            },
            _ if of(At::Unseen) > 0 || under_way => {
                let other = if done.is_empty() { "A" } else { "Another" };
                format!("{done} {other} step may have run.")
            }
            _ => done,
        };
        let next = match next.trim() {
            "" => "Nothing changed.",
            next => next,
        };
        let says = format!("Stopped. {next}");
        self.deeds.cut = Some(self.acts.request());
        self.deed_end(&Act::Undo, says, At::Left, None)
    }
    /// Whether the person stopped this request.
    pub fn deed_cut_off(&self, request: u64) -> bool {
        self.deeds.cut == Some(request)
    }
    /// What the stopped act had done by then, now that it is known. Letters in
    /// a field stay there, and the person has to know of them.
    pub fn deed_left(&mut self, what: &str) {
        let steps = self.deed_steps();
        let free = steps.files || !steps.running() && !steps.asks();
        if !free || self.deeds.cut != Some(self.acts.request()) {
            return;
        }
        let what = what.trim_end_matches('.');
        self.deed_end(&Act::Undo, format!("Stopped. {what}"), At::Left, None);
        let says = self.deed_steps().words();
        if let Some(record) = self.deeds.records.front_mut() {
            if record.how == How::Stopped {
                record.says = says
            }
        }
    }
    /// The run ends here and now: it is off the screen at once, whatever the
    /// step still needs.
    fn deed_cut(&mut self, waited: Option<String>) {
        self.deed_stopped(waited);
        let says = self.deed_steps().words();
        let sent = std::mem::take(&mut self.deeds.sent);
        self.deed_record(&says, How::Stopped, sent);
        self.deeds.stopped = true
    }
    fn deed_ask(&mut self, asks: String, face: Option<Face>, ask: Ask, asked: Asked) -> bool {
        (self.deeds.undo, self.deeds.offer) = (None, None);
        // The keys are the person's before they are asked anything.
        if let Some(line) = self.deed_line_of() {
            line.asks()
        }
        if !self.deed_ready() {
            return false;
        }
        self.deeds.asked = Some(asked);
        let names = match &ask {
            Ask::May { .. } => String::new(),
            Ask::Which(answers) => {
                let names: Vec<_> = answers.iter().map(|a| a.name.as_str()).collect();
                format!("{}. ", names.join(", "))
            }
        };
        let said = format!("{asks} {names}{}", self.way_in());
        self.deed_steps_mut()
            .ask(asks, face, ask, Instant::now(), WAIT);
        self.deed_shown();
        self.cue(Cue::Asks);
        self.announce_as(&said, Say::Ask);
        true
    }
    /// The microphone is open for an answer in words, or no longer is.
    // Nothing listens for a yes or a no yet.
    #[allow(dead_code)]
    pub fn deed_hears(&mut self, open: bool) {
        self.deed_steps_mut().hear(open);
        self.deed_shown()
    }

    // ---- What the person chooses ----

    /// The one place where a choice reaches what acts.
    fn chose(&mut self, chosen: Chosen) {
        // A test of the Notch alone looks at what was chosen.
        #[cfg(test)]
        if !self.acts.stands_in() {
            self.deeds.chosen = Some(chosen);
            return;
        }
        self.chosen(chosen)
    }
    /// End the run. The Ask key, the Notch and Esc all come here. False
    /// where there is none.
    pub fn deed_stop(&mut self) -> bool {
        // Before all else: no key is sent from here on.
        self.deed_hands_off();
        // A job with files is ended by its own button and nothing else.
        if !self.deed_steps().running() || self.deed_steps().files {
            return false;
        }
        let waited = self.acts.waits(self.deed_steps().asks());
        if let Some(Asked::May(held)) = self.deeds.asked.take() {
            self.chose(Chosen::No(held))
        }
        self.deeds.told = Default::default();
        // The run and the hands it has look at this before all they do.
        self.voice_engine.cancel();
        self.clear_active_voice_notch();
        self.chose(Chosen::Stop);
        self.deed_cut(waited);
        true
    }
    /// The Ask key while a run is under way. While a question waits it is the
    /// way to answer that in words.
    pub fn deed_key(&mut self) -> bool {
        !self.deed_steps().asks() && self.deed_stop()
    }
    /// Answer the question. `None` is no, and none of them.
    pub fn deed_answer(&mut self, which: Option<usize>) {
        if !self.deed_steps().asks() {
            return;
        }
        if self.deed_steps().files {
            return match which {
                Some(i) => self.files_answer(i),
                None => self.files_later(),
            };
        }
        let Some(asked) = self.deeds.asked.take() else {
            return;
        };
        let chosen = match (asked, which) {
            (Asked::Run { may, reply }, which) => {
                self.deed_steps_mut().answered();
                self.deeds.words = LOST;
                self.deed_shown();
                return self.deed_reply(may, reply, which);
            }
            (Asked::May(held), Some(1)) => Chosen::Yes(held),
            (Asked::May(held), _) => {
                let asks = self.deed_steps().words();
                let sent = std::mem::take(&mut self.deeds.sent);
                self.deed_record(&asks, How::Declined, sent);
                Chosen::No(held)
            }
            (Asked::Which, which) => Chosen::Which(which),
        };
        self.deed_steps_mut().answered();
        self.deeds.words = LOST;
        self.deed_shown();
        self.chose(chosen)
    }
    /// Esc is no to a question, and the stop of a run.
    pub fn deed_escaped(&mut self) {
        if self
            .deed_home()
            .is_some_and(|s| self.keyed(access::Place::Notch(s)))
        {
            self.keys_leave(true)
        }
        if self.deed_steps().files {
            self.files_later()
        } else if self.deed_steps().asks() {
            self.deed_answer(None)
        } else {
            self.deed_stop();
        }
    }
    /// Something of Ask's was pressed.
    pub fn deed_press(&mut self, k: Control) {
        if k == Control::Jobs {
            return self.files_open();
        }
        if self.deed_steps().files && k != Control::Steps {
            return self.files_press(k);
        }
        match k {
            Control::Steps => {
                let open = self.deed_island().is_some_and(|n| n.state == State::Steps);
                let list = self.deed_steps().listed() > 0;
                self.deeds.away = 0.;
                self.deed_state(if open || !list {
                    State::Rest
                } else {
                    State::Steps
                })
            }
            Control::StopRun => {
                self.deed_stop();
            }
            // What was already on its way when the question came was meant
            // for something else.
            Control::Answer(i) if self.deed_steps().settled() => self.deed_answer(Some(i)),
            Control::Dismiss => self.deed_answer(None),
            Control::Undo => {
                if let Some(undo) = self.deeds.undo.take() {
                    self.deed_steps_mut().clear();
                    self.deed_shown();
                    self.chose(Chosen::Undo(undo))
                }
            }
            Control::Offer => {
                use voice::task::Instead;
                let Some(offer) = self.deeds.offer.take() else {
                    return;
                };
                self.deed_steps_mut().clear();
                self.deed_shown();
                match offer {
                    Instead::Act(offer) => self.chose(Chosen::Offer(*offer.act)),
                    Instead::Stronger { words, model } => {
                        self.ask_with(words, Some(model));
                    }
                }
            }
            _ => {}
        }
    }
    /// The answer a digit stands for while the keyboard is on them.
    pub fn deed_digit(&self, key: VIRTUAL_KEY) -> Option<usize> {
        let i = match key.0 {
            n @ 0x31..=0x39 => n - 0x31,
            n @ 0x61..=0x69 => n - 0x61,
            _ => return None,
        } as usize;
        let steps = self.deed_steps();
        match &steps.ask {
            Some(Ask::Which(answers)) if steps.asks() && i < answers.len() => Some(i),
            _ => None,
        }
    }

    // ---- What the time does ----

    /// Count what is left, for as long as it can be seen.
    pub fn deed_tick(&mut self, t: f64) {
        self.deed_heard();
        self.deed_pass(t);
        self.files_tick(t)
    }
    fn deed_pass(&mut self, t: f64) {
        let dt = (t - std::mem::replace(&mut self.deeds.at, t)).max(0.);
        if self.deeds.on.is_some() && self.deed_home().is_none() {
            // Its Notch has gone. A question nobody can see is a no.
            let gone = self.deeds.on.take().and_then(|s| self.screens.get_mut(s));
            if let Some((_, island)) = gone.and_then(|s| s.notch.as_mut()) {
                island.steps.clear();
                if island.state == State::Steps {
                    island.state = State::Rest
                }
            }
            match self.deeds.asked.take() {
                Some(Asked::May(held)) => self.chose(Chosen::No(held)),
                Some(Asked::Which) => self.chose(Chosen::Which(None)),
                Some(Asked::Run { may, reply }) => self.deed_reply(may, reply, None),
                None => {}
            }
            self.deed_escape(false)
        }
        self.deed_later();
        if !self.deed_steps().shows() {
            return;
        }
        let (seen, over) = match self.deed_home().map(|s| (s, &self.screens[s])) {
            Some((s, screen)) => {
                let island = screen.island();
                (
                    screen.notch_surface().shown
                        && matches!(island.state, State::Rest | State::Steps),
                    island.hover.target.is_some() || self.keyed(access::Place::Notch(s)),
                )
            }
            None => (
                !self.side_notch.away,
                self.side_notch.open
                    && (self.side_notch.over.is_some() || self.keyed(access::Place::Side)),
            ),
        };
        let steps = self.deed_steps();
        if steps.asks() {
            let files = steps.files;
            if files && self.files_waited(dt, seen, over) {
                return;
            }
            let steps = self.deed_steps();
            if !files && steps.span.gone() >= steps.span.long {
                // A run says itself what it makes of that.
                let run = matches!(self.deeds.asked, Some(Asked::Run { .. }));
                self.deed_answer(None);
                if !run && !self.deed_steps().running() {
                    // What came before the question may well have been done.
                    let says = "No response, so Sable didn’t do that.";
                    self.deed_end(&Act::Undo, says.into(), At::Left, None)
                }
                return;
            }
            // It stepped aside for something else, which is over.
            let state = self.deed_island().map(|n| n.state);
            if matches!(state, Some(State::Rest | State::Glance)) {
                return self.deed_shown();
            }
        } else {
            self.deed_wait(dt, seen, over)
        }
        let parts = self.deed_steps().parts();
        if parts != std::mem::replace(&mut self.deeds.parts, parts) {
            if self.deed_beside().is_some() {
                self.sync_side()
            }
            self.deed_dirty()
        }
    }
    /// The words go once they have been read, and the way back once its time
    /// is up. The pointer on them keeps both.
    fn deed_wait(&mut self, dt: f64, seen: bool, over: bool) {
        let d = &mut self.deeds;
        let keeps = over && d.held < HELD;
        if over {
            d.held += dt;
            d.away = 0.
        } else {
            d.away += dt
        }
        if seen && !keeps {
            d.words -= dt
        }
        let (words, away) = (d.words, d.away);
        let open = self.deed_island().is_some_and(|n| n.state == State::Steps);
        let steps = self.deed_steps_mut();
        let span = &mut steps.span;
        match (keeps, span.at) {
            (true, Some(_)) => {
                *span = Span {
                    at: None,
                    gone: span.gone(),
                    ..*span
                }
            }
            (false, None) => span.at = Some(Instant::now()),
            _ => {}
        }
        let gone = steps.key() == Some(&Key::Undo) && steps.span.gone() >= steps.span.long;
        let speaks = steps.speaks();
        if gone && !speaks || words <= 0. && speaks {
            if gone {
                steps.clear()
            } else {
                steps.fold()
            }
            if !steps.shows() {
                (self.deeds.undo, self.deeds.offer) = (None, None)
            }
            return self.deed_shown();
        }
        // A list that was opened to look at closes behind the reader.
        if open && !over && away > AWAY {
            self.deed_state(State::Rest)
        }
    }
    /// Seconds from now until the line has to change by itself.
    pub fn deed_due(&self) -> Option<f64> {
        let both = self.deed_line_due().into_iter().chain(self.files_due());
        both.reduce(f64::min)
    }
    fn deed_line_due(&self) -> Option<f64> {
        let steps = self.deed_steps();
        if !steps.shows() {
            return None;
        }
        let left = steps.next().map(f64::from);
        if steps.asks() && steps.files {
            return self.files_question_due();
        }
        if steps.asks() {
            let end = (steps.span.long - steps.span.gone()).max(0.);
            return Some(left.unwrap_or(f64::MAX).min(end as f64 + 0.01));
        }
        let open = self.deed_island().is_some_and(|n| n.state == State::Steps);
        let words = steps.speaks().then_some(self.deeds.words.max(0.) + 0.01);
        let list = open.then_some((AWAY - self.deeds.away).max(0.) + 0.05);
        // While the pointer keeps it, that is what ends the wait.
        let keeps = steps.span.at.is_none() && steps.span.long > 0.;
        let held = keeps.then_some((HELD - self.deeds.held).max(0.) + 0.05);
        [left.filter(|_| !keeps), words, list, held]
            .into_iter()
            .flatten()
            .reduce(f64::min)
    }
}

pub mod files;
mod hands;
mod told;

#[cfg(test)]
mod tests;
