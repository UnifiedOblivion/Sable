//! What Ask does on this PC. Every act of the closed list comes through here,
//! from a person's own words or from a model, and goes by its class: at once,
//! at once with a way back, asked first, or never.
//!
//! The window thread hands an act out, keeps what can be taken back and
//! answers. What waits on Windows or on an app is done in `work` on a worker,
//! which looks at the stop, reads the state back and says what it saw.
use super::*;
use std::{
    cell::OnceCell,
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
        mpsc::Sender,
        Arc, Mutex, Once,
    },
    time::Instant,
};
use voice::{
    acts::{Act, Line, Offer, Outcome, Stop, Undo},
    apps::Apps,
    desktop::app_key,
    spoken_settings, task,
    understand::Last,
};
use work::{Held, Here, Way, Worked};

mod asks;
mod inside;
mod later;
mod notch;
mod pc;
mod players;
mod sounds;
mod timed;
mod work;

#[cfg(test)]
mod tests;

/// In a proof, in a test, and where the person has switched it off.
pub const OFF: &str = "Windows actions are off";
/// To a run that would go on where the person has taken the keyboard.
const YOURS: &str = "Sable paused for you. Say “go on” to continue";
/// "It" is the last thing done for so long. Later nobody means that.
const IT: Duration = Duration::from_secs(300);
/// How long Ask waits for the outcome of an act before it stops that.
const WAITS: Duration = match cfg!(test) {
    // Others may be building beside a test, and nobody waits for it.
    true => Duration::from_secs(60),
    false => Duration::from_secs(20),
};
/// How many changes can still be taken back.
const KEPT: usize = 40;

pub fn not(says: &str) -> Outcome {
    Outcome::Not {
        says: says.into(),
        offer: None,
    }
}
pub fn already(says: &str) -> Outcome {
    Outcome::Already { says: says.into() }
}
pub fn done(says: String) -> Outcome {
    Outcome::Done { says, undo: None }
}
pub fn unseen(says: String) -> Outcome {
    Outcome::Unseen { says }
}

/// Who asked for an act and hears what came of it.
pub enum To {
    /// A run that waits for it.
    Run(Sender<Outcome>),
    /// The person, by a button of the Notch.
    Notch,
}
/// A change that can still be taken back.
pub struct Made {
    /// They are taken back in the order of these, the last one first.
    number: u64,
    /// The request it belongs to. Two things said in one sentence are taken
    /// back together.
    request: u64,
    way: Way,
}
/// A question of the kind "which", until the act comes again with an answer.
struct Asked {
    answers: Vec<String>,
    /// The answers are values of this setting.
    values: Option<(&'static tune::Setting, tune::Value)>,
    /// What was asked about: as it was worked, and as it had come.
    of: [Act; 2],
    /// What each answer does, where the answer alone does not say it.
    picks: Vec<Pick>,
}
/// An act, and which one is meant where several things have the name in it.
type Pick = (Act, Option<usize>);
/// Lines that workers have for the Notch, each with its request.
type Telling = Arc<Mutex<Vec<(u64, Line)>>>;
#[derive(Default)]
pub struct Acts {
    /// Stands in for this PC in a test.
    pc: Option<Arc<dyn pc::Pc>>,
    /// Each with the request it belongs to.
    under_way: Vec<(live::Worker<Worked>, Act, To, u64)>,
    changes: Vec<Made>,
    /// What there is to say of a shutdown, once the line of Ask is free.
    news: Option<tune::News>,
    /// The last number given to a change or a question.
    count: u64,
    /// The request being served, and the last one that did something.
    request: u64,
    acted: Option<u64>,
    /// What the person has been shown and asked about. A new question takes
    /// the place of one that nobody answered.
    held: Option<(u64, Held, Act)>,
    asked: Option<Asked>,
    /// An answer that stands for another act: that one, and how it came. The
    /// next answer is given to how it came.
    picked: Option<[Act; 2]>,
    /// The player that a request has used last.
    player: Option<String>,
    telling: Telling,
    last: Option<(Instant, Last)>,
    /// The window that was read last, for the steps in it.
    viewed: Option<inside::Viewed>,
    /// What was written into fields, for the question before it is sent. "Send
    /// it" may be a request of its own, so it is kept as long as "it" is.
    wrote: Vec<inside::Wrote>,
    /// The request that the person's own hand ended. Nothing more is worked
    /// for that one.
    touched: Option<u64>,
    /// Ends what was begun by a button of the Notch and has no run.
    hand: Stop,
    /// Such an act, while the person is asked which of these is meant.
    choosing: Option<(Act, Vec<String>)>,
    /// The two hours that a time may be, until its act comes again.
    halves: Option<timed::Halves>,
}

impl Acts {
    fn number(&mut self) -> u64 {
        self.count += 1;
        self.count
    }
    /// What "it", "louder" and "the other one" are about.
    pub fn last(&self) -> Option<Last> {
        let (at, last) = self.last.as_ref()?;
        (at.elapsed() < IT).then(|| last.clone())
    }
    /// The talk went on to something else.
    pub fn moved_on(&mut self) {
        self.last = None;
        self.asked = None;
    }
    /// Something else takes the place of what was under way, and of what the
    /// person was asked for it.
    pub fn dropped(&mut self) {
        self.hand.stop();
        self.unheld();
        self.choosing = None;
        self.halves = None
    }
    /// The question that is open gets no answer any more. What it was to take
    /// back is still there to be taken back.
    fn unheld(&mut self) {
        if let Some((_, Held::Back(_, rest), _)) = self.held.take() {
            self.again(rest)
        }
    }
    /// Changes that were to be taken back and were not. The next "undo" means
    /// them again, where nothing else has been done since.
    fn again(&mut self, changes: Vec<Made>) {
        let last = changes.iter().map(|c| c.request).max();
        self.acted = self.acted.max(last);
        self.changes.extend(changes);
        self.changes.sort_by_key(|c| c.number)
    }
    /// Whether that question is still open.
    fn holds(&self, number: u64) -> bool {
        self.held.as_ref().is_some_and(|(n, ..)| *n == number)
    }
    /// Which request is being served.
    pub fn request(&self) -> u64 {
        self.request
    }
    /// Whether all that is under way only reads.
    pub fn only_reads(&self) -> bool {
        let reads = |act: &Act| matches!(act, Act::Look { .. });
        !self.under_way.is_empty() && self.under_way.iter().all(|(_, act, ..)| reads(act))
    }
    /// What was done of an act before its question came, in words, while that
    /// is open. Of what it asks about nothing has been done. `None` where that
    /// is not known.
    pub fn waits(&self, asks: bool) -> Option<String> {
        if !asks || !self.under_way.is_empty() {
            return None;
        }
        match self.held.as_ref().map(|(_, held, _)| held) {
            Some(Held::Rest(rest)) => Some(rest.before.clone().unwrap_or_default()),
            // The screen has changed already, and of several changes some
            // may have been taken back.
            Some(Held::Keep(..) | Held::Back(..)) => None,
            Some(Held::Force(_) | Held::Setting(..) | Held::Music(..)) | None => {
                Some(String::new())
            }
        }
    }
    /// Whether something stands in for this PC, in a test.
    #[cfg(test)]
    pub fn stands_in(&self) -> bool {
        self.pc.is_some()
    }
    /// The changes of one request, the last one first.
    fn of_request(&mut self, request: Option<u64>) -> Vec<Made> {
        let of_it = |c: &Made| Some(c.request) == request;
        let (taken, rest): (Vec<_>, _) = std::mem::take(&mut self.changes)
            .into_iter()
            .partition(of_it);
        self.changes = rest;
        if !taken.is_empty() && self.acted == request {
            self.acted = None
        }
        taken.into_iter().rev().collect()
    }
    /// "Undo last setting": that, whatever else was asked since.
    fn last_setting(&mut self) -> Vec<Made> {
        let setting = |c: &Made| matches!(c.way, Way::Own(..) | Way::Tune(_));
        let at = self.changes.iter().rposition(setting);
        at.map(|at| self.changes.remove(at)).into_iter().collect()
    }
    /// What an act stands for that has come back with an answer in it. An act
    /// has room for a name, and the answer can say more than that.
    fn pick(&mut self, act: Act) -> Pick {
        let Some(asked) = &self.asked else {
            return (act, None);
        };
        let is = |answer: &String| {
            let mut of = asked.of.iter();
            of.any(|of| task::choose(of.clone(), answer.clone()) == act)
        };
        let all = asked.answers.iter().zip(&asked.picks);
        let mut all = all.filter(|(answer, _)| is(answer));
        let (Some((_, (what, nth))), None) = (all.next(), all.next()) else {
            return (act, None);
        };
        self.picked = Some([what.clone(), act]);
        (what.clone(), *nth)
    }
    /// A value that was chosen where the question was not which setting.
    fn value_of(&mut self, act: &Act) -> Option<(&'static tune::Setting, tune::Value)> {
        let (Act::Setting { name, .. }, Some(asked)) = (act, &self.asked) else {
            return None;
        };
        if !asked.answers.contains(name) {
            return None;
        }
        let (s, value) = asked.values.clone()?;
        Some((
            s,
            match value {
                tune::Value::App(_, on) => tune::Value::App(name.clone(), on),
                tune::Value::Name(before) => tune::Value::Name(format!("{before}{name}")),
                other => other,
            },
        ))
    }
    fn remember(&mut self, act: &Act, app: Option<String>, outcome: &Outcome) {
        let mut last = Last::of(act);
        last.app = app.or(last.app);
        if let Outcome::Not { offer: Some(o), .. } = outcome {
            // What is left of the steps in a window waits for a "go on".
            last.rest = matches!(*o.act, Act::Work { .. }).then(|| (*o.act).clone());
        }
        // The ones that were not chosen are "the other one".
        if let (Some(asked), Some(app)) = (self.asked.take(), &last.app) {
            if asked.answers.contains(app) && asked.values.is_none() {
                last.others = asked.answers.into_iter().filter(|a| a != app).collect()
            }
        }
        self.last = Some((Instant::now(), last))
    }
}

/// The number of a screen change that went back by itself, what there is to
/// say of a shutdown, and the thread to tell of it.
static WENT_BACK: AtomicU64 = AtomicU64::new(0);
static SHUTS: Mutex<Option<tune::News>> = Mutex::new(None);
static WINDOWS: AtomicU32 = AtomicU32::new(0);
fn heard(news: tune::News) {
    match news {
        tune::News::Back(change) => WENT_BACK.store(change, SeqCst),
        news => *SHUTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(news),
    }
    unsafe {
        let _ = PostThreadMessageW(
            WINDOWS.load(SeqCst),
            native::VOICE_EVENT,
            WPARAM(0),
            LPARAM(0),
        );
    }
}
/// Once this process may change Windows: what a crash left half done is put
/// right, away from the thread that draws.
pub fn recover() {
    WINDOWS.store(unsafe { GetCurrentThreadId() }, SeqCst);
    tune::on_news(heard);
    std::thread::spawn(tune::recover);
}
/// The words of all settings are taken apart at the first question about one.
/// Done as Ask opens, it is over before the person has finished speaking.
fn warm() {
    static WARM: Once = Once::new();
    WARM.call_once(|| {
        std::thread::spawn(|| tune::find(""));
    })
}

impl App {
    /// Ask listens or was typed to.
    pub fn ask_opens(&mut self) {
        self.acts.request += 1;
        self.acts.halves = None;
        self.deeds.apple = false;
        if self.bar.prefs.desktop_actions {
            warm()
        }
    }
    fn may_act(&self) -> bool {
        // A stand-in is there to be changed. Nothing else is, until the
        // interactive session has been armed.
        let armed = hardware::armed() || cfg!(test) && self.acts.pc.is_some();
        armed && self.bar.writable && self.bar.prefs.desktop_actions
    }
    /// `inside` is for what works in the window of an app, with the line round
    /// it. Only this thread can make that line.
    fn here(&mut self, stop: Stop, inside: bool) -> Here {
        let pc = match self.acts.pc.clone() {
            Some(pc) => pc,
            None => Arc::new(pc::Windows {
                players: self.media.players.clone(),
                line: inside.then(|| self.deed_hold()),
            }),
        };
        self.acts.wrote.retain(|w| w.at.elapsed() < IT);
        let (telling, request) = (self.acts.telling.clone(), self.acts.request);
        let thread = unsafe { GetCurrentThreadId() };
        Here {
            pc,
            apps: self.bar.inventory.apps.clone(),
            front: self.voice_target.as_ref().map(pc::Seen::of),
            stop,
            time: WAITS,
            hides_taskbar: self.bar.prefs.hide_windows_taskbar,
            excluded: self.bar.prefs.screen_context_excluded_apps.clone(),
            viewed: self.acts.viewed.clone().filter(|_| inside),
            wrote: self.acts.wrote.clone(),
            player: self.acts.player.clone(),
            lookup: self.bar.prefs.ask_song_search,
            in_apps: self.bar.prefs.ask_inside_apps != Consent::Refused,
            nth: None,
            tell: Arc::new(move |line| {
                let mut all = telling.lock().unwrap_or_else(|e| e.into_inner());
                all.push((request, line));
                unsafe {
                    let _ = PostThreadMessageW(thread, native::VOICE_EVENT, WPARAM(0), LPARAM(0));
                }
            }),
            known: OnceCell::new(),
        }
    }
    fn begin_act(&mut self, act: Act, to: To, work: impl FnOnce() -> Worked + Send + 'static) {
        // What is started through the shell wants a thread of the one kind,
        // sound and players one of the other.
        let mode = match act {
            Act::Open { .. } | Act::Link { .. } | Act::Page { .. } => COINIT_APARTMENTTHREADED,
            _ => COINIT_MULTITHREADED,
        };
        let worker = live::worker(native::VOICE_EVENT, mode, work);
        let request = self.acts.request;
        self.acts.under_way.push((worker, act, to, request))
    }

    /// Do one act, or bring the question it needs first.
    pub fn act(&mut self, act: Act, stop: Stop, to: To) {
        if !self.may_act() {
            return self.answer_act(&act, not(OFF), to);
        }
        if stop.stopped() {
            return self.answer_act(&act, Outcome::Stopped, to);
        }
        let ways = match &act {
            Act::Undo => {
                let last = self.acts.acted;
                Some(self.acts.of_request(last))
            }
            Act::Sable { words }
                if spoken_settings::parse(words, &self.bar.prefs)
                    == Some(spoken_settings::Change::Undo) =>
            {
                Some(self.acts.last_setting())
            }
            _ => None,
        };
        if let Some(ways) = ways {
            return self.take_back(ways, stop, to);
        }
        if let Some(worked) = self.sables_own(&act) {
            let request = self.acts.request;
            return self.came(act, worked, to, request);
        }
        let inside = matches!(act, Act::Work { .. } | Act::Find { .. } | Act::Music { .. });
        if inside && self.acts.touched == Some(self.acts.request) {
            return self.answer_act(&act, not(YOURS), to);
        }
        let value = self.acts.value_of(&act);
        let (act, nth) = self.acts.pick(act);
        let mut here = self.here(stop, inside);
        here.nth = nth;
        let what = act.clone();
        self.begin_act(act, to, move || match value {
            Some((s, value)) => work::setting(&here, s, &value).unwrap_or_else(|no| *no),
            None => work::work(&here, &what),
        })
    }
    /// The answer to a `Confirm`: does what was held for it, or forgets it.
    pub fn held(&mut self, number: u64, yes: bool, stop: Stop, to: To) {
        let held = self.acts.held.take_if(|(n, ..)| *n == number);
        let Some((_, held, act)) = held else {
            // What was done before it stays done.
            let says = "That question closed, so Sable didn’t do that";
            return self.answer_act(&Act::Undo, not(says), to);
        };
        let may = self.may_act();
        let here = self.here(stop, held.inside());
        match held {
            held if yes && may => self.begin_act(act, to, move || work::agreed(&here, held)),
            Held::Keep(..) if may => self.begin_act(act, to, move || work::declined(&here, held)),
            held => {
                match held {
                    Held::Back(_, rest) => self.acts.again(rest),
                    Held::Rest(rest) => self.deeds.told.before = rest.before,
                    _ => {}
                }
                let outcome = if may { Outcome::Stopped } else { not(OFF) };
                self.answer_act(&act, outcome, to)
            }
        }
    }
    /// The button of the Notch: takes back this change and all that was
    /// changed for the same request.
    pub fn undo_change(&mut self, Undo(number): Undo) {
        let changes = &self.acts.changes;
        let request = changes.iter().find(|c| c.number == number);
        let request = request.map(|c| c.request);
        let ways = self.acts.of_request(request);
        self.take_back(ways, Stop::default(), To::Notch)
    }

    /// Take what the workers have done, once a pass.
    pub fn finish_acts(&mut self) {
        // No other change ever gets that number, so it can stay where it is.
        let gone = WENT_BACK.load(SeqCst);
        let asks = |(_, held, _): &(u64, Held, Act)| matches!(held, Held::Keep(n, _) if *n == gone);
        if self.acts.held.take_if(|h| asks(h)).is_some() {
            self.nobody_kept_it()
        }
        let news = SHUTS.lock().unwrap_or_else(|e| e.into_inner()).take();
        self.acts.news = news.or(self.acts.news.take());
        self.tell_news();
        self.tell_lines();
        let mut at = 0;
        while at < self.acts.under_way.len() {
            if !self.acts.under_way[at].0.is_finished() {
                at += 1;
                continue;
            }
            let (worker, act, to, request) = self.acts.under_way.remove(at);
            let worked = worker
                .join()
                .unwrap_or_else(|| unseen("Sable couldn’t verify the result".into()).into());
            self.came(act, worked, to, request)
        }
    }
    /// What an act is about to do, in the place of what it did until now. One
    /// that nobody waits for any more says nothing.
    fn tell_lines(&mut self) {
        let told = self.acts.telling.clone();
        let all = std::mem::take(&mut *told.lock().unwrap_or_else(|e| e.into_inner()));
        for (request, line) in all {
            if request == self.acts.request && self.deed_steps().running() {
                self.deed_now(line)
            }
        }
    }
    /// A shutdown that is close, or was slept through. It waits while the
    /// line of Ask has something that the person has to answer or can stop.
    fn tell_news(&mut self) {
        let Some(news) = self.acts.news else { return };
        if self.deed_steps().running() || self.deed_steps().asks() {
            return;
        }
        self.acts.news = None;
        let says = tune::news(news);
        let left = match &self.acts.pc {
            Some(pc) => pc.leaves_in(),
            None => tune::leaves_in(),
        };
        match (news, left) {
            // Sable changes nothing any more, and that goes for this as well.
            (tune::News::Leaves, Some(_)) if !self.may_act() => tune::stay_on(),
            (tune::News::Leaves, Some(left)) => {
                let stay = Act::Setting {
                    name: "shut_down_later".into(),
                    to: "never".into(),
                };
                let offer = Offer {
                    label: "Don’t".into(),
                    act: Box::new(stay),
                };
                self.deed_news(says, Some((offer, left.as_secs_f32())))
            }
            (tune::News::Missed, _) => self.deed_news(says, None),
            // Somebody has said no meanwhile.
            _ => {}
        }
    }
    /// An act is over: keep its way back, then answer. `request` is the one
    /// it was asked for with, which may not be the last one any more.
    fn came(&mut self, act: Act, worked: Worked, to: To, request: u64) {
        let Worked {
            mut outcome,
            mut back,
            held,
            values,
            app,
            ended,
            own,
            viewed,
            wrote,
            left,
            touched,
            still,
            picks,
            apple,
            ..
        } = worked;
        self.acts.again(still);
        if apple {
            self.deed_asked_apple(request)
        }
        if viewed.is_some() {
            self.acts.viewed = viewed
        }
        if let Some(wrote) = wrote {
            self.acts.wrote = wrote
        }
        if touched {
            self.acts.touched = Some(request)
        }
        if request != self.acts.request && matches!(outcome, Outcome::Confirm { .. }) {
            // Nobody asks it any more, and the question that is open now stays.
            if let Some(Held::Back(_, rest)) = held {
                self.acts.again(rest)
            }
            return;
        }
        if let Some((patch, says)) = own {
            let (came, change) = self.patch_spoken(patch, says);
            outcome = came;
            back = change.map(|(was, is)| Way::Own(was, is));
        }
        if let Some(ended) = ended {
            // Some apps start again by themselves.
            self.quits.push(items::spawn(native::VOICE_EVENT, move || {
                desktop::came_back(&ended)
            }))
        }
        if let Some(way) = back {
            let number = self.acts.number();
            self.acts.changes.push(Made {
                number,
                request,
                way,
            });
            if self.acts.changes.len() > KEPT {
                self.acts.changes.remove(0);
            }
            // One that was stopped half way has done something as well.
            self.acts.acted = self.acts.acted.max(Some(request));
            if let Outcome::Done { undo, .. } = &mut outcome {
                *undo = Some(Undo(number))
            }
        }
        match &mut outcome {
            Outcome::Confirm { held: number, .. } => {
                let Some(held) = held else {
                    return self.answer_act(&act, not("Sable can’t do that yet"), to);
                };
                *number = self.acts.number();
                self.acts.unheld();
                self.acts.held = Some((*number, held, act.clone()))
            }
            Outcome::Which { answers, .. } => {
                // There is room for so many. Whoever means another one says
                // more of its name.
                answers.truncate(island::steps::ANSWERS);
                let came = self.acts.picked.take().filter(|[is, _]| *is == act);
                let came = came.map_or(act.clone(), |[_, came]| came);
                self.acts.asked = Some(Asked {
                    answers: answers.clone(),
                    values,
                    of: [act.clone(), came],
                    picks,
                })
            }
            Outcome::Stopped => {}
            _ if act == Act::Undo => {}
            _ => {
                self.acts.acted = self.acts.acted.max(Some(request));
                let app = app.or_else(|| {
                    // "This window" goes by the name of its app from here on.
                    let front = matches!(
                        act,
                        Act::Close { app: None }
                            | Act::Quit { app: None, .. }
                            | Act::Place { app: None, .. }
                            | Act::Find { app: None, .. }
                    );
                    front.then(|| self.front_app()).flatten()
                });
                let plays = matches!(act, Act::Music { .. } | Act::Media { .. });
                if plays && app.is_some() && !matches!(outcome, Outcome::Not { .. }) {
                    self.acts.player = app.clone()
                }
                self.acts.remember(&act, app, &outcome)
            }
        }
        // Its run may have given it up by now. The person stopped it, and is
        // told how far it came, or it took too long, and nobody has told them
        // what came of it.
        let asks = matches!(outcome, Outcome::Confirm { .. } | Outcome::Which { .. });
        let heard = match to {
            To::Run(reply) => {
                let heard = reply.send(outcome.clone()).is_ok();
                if heard || self.deed_cut_off(request) {
                    self.deed_did(&act, &outcome)
                } else {
                    self.deed_late(&act, &outcome)
                }
                heard
            }
            To::Notch => {
                self.told_by_hand(&act, outcome);
                true
            }
        };
        if !heard && asks {
            self.acts.unheld();
            self.acts.asked = None
        }
        match left {
            Some(left) if heard || self.deed_cut_off(request) => self.deed_left(&left),
            Some(left) => self.deed_late(&act, &unseen(left)),
            None => {}
        }
    }
    /// The answer to what never got to a worker. The Notch's own line hears of
    /// it first, as the run goes on the moment it has its answer.
    fn answer_act(&mut self, act: &Act, outcome: Outcome, to: To) {
        match to {
            To::Run(reply) => {
                self.deed_did(act, &outcome);
                // A run that has gone meanwhile needs no answer.
                let _ = reply.send(outcome);
            }
            To::Notch => self.told_by_hand(act, outcome),
        }
    }

    // ---- What is Sable's own ----

    /// Acts on what Sable holds itself. They are over in a moment, and only
    /// this thread may touch it.
    fn sables_own(&mut self, act: &Act) -> Option<Worked> {
        let entry =
            |(outcome, id): (Outcome, Option<u64>)| Worked::from(outcome).with(id.map(Way::Entry));
        Some(match act {
            Act::Sable { words } => match spoken_settings::parse(words, &self.bar.prefs) {
                Some(change) => {
                    let (outcome, change) = self.spoken_setting(change);
                    let back = change.map(|(was, is)| Way::Own(was, is));
                    Worked::from(outcome).with(back)
                }
                None => not("Sable doesn’t have that setting").into(),
            },
            Act::Note { text } => {
                let says = "Saved in Notes & Alerts".into();
                entry(self.save_entry(text.clone(), 0, false, says))
            }
            Act::Remind { text, when } => entry(self.set_for(Some(text), when)),
            Act::Alarm { when } => entry(self.set_for(None, when)),
            Act::Timer { length } => match times::length(length) {
                Some(ms) if self.notebook.start_timer(String::new(), ms) => {
                    self.ui.dirty = true;
                    let says = done("Timer started. Keep Sable running".into());
                    entry((says, self.newest_entry()))
                }
                Some(_) => not("Couldn’t save the timer").into(),
                None => {
                    not("Say a time from one second to 24 hours, like “set a timer for 20 minutes”")
                        .into()
                }
            },
            Act::StopTimer => self.stop_the_timer(),
            Act::Notebook => match self.show_settings_tab(Some(10)) {
                Ok(_) => done("Notes & Alerts is open".into()),
                Err(_) => not("Couldn’t open Notes & Alerts"),
            }
            .into(),
            _ => return None,
        })
    }
    fn stop_the_timer(&mut self) -> Worked {
        let timers: Vec<_> = self
            .notebook
            .entries
            .iter()
            .filter(|n| n.timer_ms > 0 && !n.done)
            .map(|n| (n.id, n.body.clone(), n.timer_ms, n.due))
            .collect();
        match timers.as_slice() {
            [] => not("No timer is running").into(),
            [(id, body, all, due)] => {
                let left = due.saturating_sub(artifacts::now_ms());
                if !self.notebook.stop_timer(*id) {
                    return not("Couldn’t stop the timer").into();
                }
                self.ui.dirty = true;
                let back = Way::Timer(body.clone(), *all, left);
                Worked::from(done("Timer stopped".into())).with(Some(back))
            }
            _ => Outcome::Not {
                says: "Several timers are running. Choose one in Notes & Alerts".into(),
                offer: Some(Offer {
                    label: "Open".into(),
                    act: Box::new(Act::Notebook),
                }),
            }
            .into(),
        }
    }

    // ---- The way back ----

    fn take_back(&mut self, changes: Vec<Made>, stop: Stop, to: To) {
        let act = Act::Undo;
        if !self.may_act() {
            self.acts.again(changes);
            return self.answer_act(&act, not(OFF), to);
        }
        if changes.is_empty() {
            let says = match self.acts.acted {
                Some(_) => "That can’t be undone",
                None if self.acts.changes.is_empty() => "Nothing to undo",
                // Only what was asked last goes by "undo". The changes before
                // it still have their button in what was told of them.
                None => "Nothing left to undo from your last request",
            };
            return self.answer_act(&act, not(says), to);
        }
        let (mut all, mut others, mut still) = (vec![], vec![], vec![]);
        for made in changes {
            if let Way::Own(..) | Way::Entry(_) | Way::Timer(..) = made.way {
                let worked = self.own_back(&made.way);
                if !worked.is_over() {
                    still.push(made)
                }
                all.push(worked.outcome)
            } else {
                others.push(made)
            }
        }
        self.acts.again(still);
        if others.is_empty() {
            return self.answer_act(&act, work::together(all), to);
        }
        let here = self.here(stop, others.iter().any(|c| c.way.inside()));
        self.begin_act(act, to, move || work::all_back(&here, all, others))
    }
    fn own_back(&mut self, way: &Way) -> Worked {
        let over = |says: &str| Worked {
            over: true,
            ..not(says).into()
        };
        match way {
            Way::Own(was, is) => {
                let now = serde_json::to_value(&self.bar.prefs).unwrap_or_default();
                if !desktop::holds(&now, is) {
                    return work::theirs("That setting");
                }
                let says = "Restored your previous setting".into();
                self.patch_spoken(was.clone(), says).0.into()
            }
            Way::Entry(id) => {
                let there = self.notebook.entries.iter().any(|n| n.id == *id && !n.done);
                if !there {
                    return over("That’s already done");
                }
                self.ui.dirty = true;
                match self.notebook.edit(*id, String::new(), 0, false, true) {
                    true => done("Removed that entry".into()).into(),
                    false => not("Couldn’t remove that entry").into(),
                }
            }
            Way::Timer(body, all, left) => {
                self.ui.dirty = true;
                match self.notebook.run_timer(body.clone(), *all, *left) {
                    Some(_) => done("Timer resumed".into()).into(),
                    None => over("The timer already ended"),
                }
            }
            _ => not(OFF).into(),
        }
    }

    // ---- Names ----

    /// The apps of this PC as the reader of a request can name them.
    pub fn apps_now(&self) -> Arc<Apps> {
        if !self.bar.prefs.desktop_actions {
            return Default::default();
        }
        let running = discovery::user_process_stems();
        Arc::new(Apps::new(self.bar.inventory.apps.clone(), &running))
    }
    /// The app in front when Ask began, by its name.
    pub fn front_app(&self) -> Option<String> {
        let front = self.voice_target.as_ref()?;
        let window = (front.hwnd as usize, front.pid);
        let mut apps = self.bar.inventory.apps.iter();
        Some(match apps.find(|a| a.windows.contains(&window)) {
            Some(app) => app.name.clone(),
            None => voice::apps::exe_stem(&front.process).to_owned(),
        })
    }
    /// Apps somebody may name next, the likeliest first: the one in front,
    /// what the last act was about and what is open. Then, apart from those,
    /// what is on the Dock and the rest. For a speech model, where the person
    /// allows that.
    pub fn likely_names(&self) -> (Vec<String>, Vec<String>) {
        let apps = &self.bar.inventory.apps;
        // Folders, pages of the Control Panel and bare file names are no
        // apps that anyone calls.
        let called = |a: &&discovery::Application| {
            !matches!(a.source, "Folder" | "Control Panel" | "Alias" | "App Paths")
        };
        let name = |a: &discovery::Application| a.name.clone();
        let open = apps.iter().filter(|a| !a.windows.is_empty()).map(name);
        let pinned = |a: &&discovery::Application| self.bar.pins.position(&a.id).is_some();
        let on_dock = apps.iter().filter(pinned).map(name);
        let installed = apps.iter().filter(called).map(name);
        let last = self.acts.last().and_then(|l| l.app);
        let mut seen = std::collections::HashSet::new();
        let mut new = |name: &String| {
            let key = app_key(name);
            !key.is_empty() && seen.insert(key)
        };
        let front = self.front_app().into_iter();
        let in_use = front.chain(last).chain(open).filter(&mut new).collect();
        (in_use, on_dock.chain(installed).filter(new).collect())
    }
}
