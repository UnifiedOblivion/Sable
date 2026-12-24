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
        Arc, Once,
    },
    time::Instant,
};
use voice::{
    acts::{Act, Offer, Outcome, Stop, Undo},
    apps::Apps,
    desktop::app_key,
    spoken_settings,
    understand::Last,
};
use work::{Held, Here, Way, Worked};

mod inside;
mod later;
mod notch;
mod pc;
mod sounds;
mod work;

#[cfg(test)]
mod tests;

/// In a proof, in a test, and where the person has switched it off.
pub const OFF: &str = "Windows actions are disabled";
/// To a run that would go on where the person has taken the keyboard.
const YOURS: &str = "The keyboard is yours. Say “go on” for the rest";
/// "It" is the last thing done for so long. Later nobody means that.
const IT: Duration = Duration::from_secs(300);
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
struct Change {
    #[cfg_attr(not(test), allow(dead_code))]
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
}
#[derive(Default)]
pub struct Acts {
    /// Stands in for this PC in a test.
    pc: Option<Arc<dyn pc::Pc>>,
    under_way: Vec<(live::Worker<Worked>, Act, To)>,
    changes: Vec<Change>,
    /// The last number given to a change or a question.
    count: u64,
    /// The request being served, and the last one that did something.
    request: u64,
    acted: Option<u64>,
    /// What the person has been shown and asked about. A new question takes
    /// the place of one that nobody answered.
    held: Option<(u64, Held, Act)>,
    asked: Option<Asked>,
    last: Option<(Instant, Last)>,
    /// The window that was read last, for the steps in it.
    viewed: Option<inside::Viewed>,
    /// The request that the person's own hand ended. Nothing more is worked
    /// for that one.
    touched: Option<u64>,
    /// Ends what was begun by a button of the Notch and has no run.
    hand: Stop,
    /// Such an act, while the person is asked which of these is meant.
    choosing: Option<(Act, Vec<String>)>,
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
        self.held = None;
        self.choosing = None
    }
    /// Whether that question is still open.
    fn holds(&self, number: u64) -> bool {
        self.held.as_ref().is_some_and(|(n, ..)| *n == number)
    }
    /// Whether something stands in for this PC, in a test.
    #[cfg(test)]
    pub fn stands_in(&self) -> bool {
        self.pc.is_some()
    }
    /// The changes of one request, the last one first.
    fn of_request(&mut self, request: Option<u64>) -> Vec<Way> {
        let of_it = |c: &Change| Some(c.request) == request;
        let (taken, rest): (Vec<_>, _) = std::mem::take(&mut self.changes)
            .into_iter()
            .partition(of_it);
        self.changes = rest;
        if !taken.is_empty() && self.acted == request {
            self.acted = None
        }
        taken.into_iter().rev().map(|c| c.way).collect()
    }
    /// "Undo last setting": that, whatever else was asked since.
    fn last_setting(&mut self) -> Vec<Way> {
        let setting = |c: &Change| matches!(c.way, Way::Own(..) | Way::Tune(_));
        let at = self.changes.iter().rposition(setting);
        at.map(|at| self.changes.remove(at).way)
            .into_iter()
            .collect()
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

/// The number of a screen change that went back by itself, and the thread to
/// tell of it.
static WENT_BACK: AtomicU64 = AtomicU64::new(0);
static WINDOWS: AtomicU32 = AtomicU32::new(0);
fn went_back(change: u64) {
    WENT_BACK.store(change, SeqCst);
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
    tune::on_return(went_back);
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
        Here {
            pc,
            apps: self.bar.inventory.apps.clone(),
            front: self.voice_target.as_ref().map(pc::Seen::of),
            stop,
            hides_taskbar: self.bar.prefs.hide_windows_taskbar,
            excluded: self.bar.prefs.screen_context_excluded_apps.clone(),
            viewed: self.acts.viewed.clone().filter(|_| inside),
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
        self.acts.under_way.push((worker, act, to))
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
            return self.came(act, worked, to);
        }
        let inside = matches!(act, Act::Work { .. });
        if inside && self.acts.touched == Some(self.acts.request) {
            return self.answer_act(&act, not(YOURS), to);
        }
        let value = self.acts.value_of(&act);
        let here = self.here(stop, inside);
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
            let says = "That question is no longer open, so nothing was done";
            return self.answer_act(&Act::Undo, not(says), to);
        };
        if !self.may_act() {
            return self.answer_act(&act, not(OFF), to);
        }
        let here = self.here(stop, held.inside());
        match held {
            held if yes => self.begin_act(act, to, move || work::agreed(&here, held)),
            Held::Keep(..) => self.begin_act(act, to, move || work::declined(&here, held)),
            _ => self.answer_act(&act, Outcome::Stopped, to),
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
        let mut at = 0;
        while at < self.acts.under_way.len() {
            if !self.acts.under_way[at].0.is_finished() {
                at += 1;
                continue;
            }
            let (worker, act, to) = self.acts.under_way.remove(at);
            let worked = worker
                .join()
                .unwrap_or_else(|| unseen("Sable can’t tell what came of it".into()).into());
            self.came(act, worked, to)
        }
    }
    /// An act is over: keep its way back, then answer.
    fn came(&mut self, act: Act, worked: Worked, to: To) {
        let Worked {
            mut outcome,
            mut back,
            held,
            values,
            app,
            ended,
            own,
            viewed,
            touched,
        } = worked;
        if viewed.is_some() {
            self.acts.viewed = viewed
        }
        if touched {
            self.acts.touched = Some(self.acts.request)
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
            self.acts.changes.push(Change {
                number,
                request: self.acts.request,
                way,
            });
            if self.acts.changes.len() > KEPT {
                self.acts.changes.remove(0);
            }
            // One that was stopped half way has done something as well.
            self.acts.acted = Some(self.acts.request);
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
                self.acts.held = Some((*number, held, act.clone()))
            }
            Outcome::Which { answers, .. } => {
                // There is room for so many. Whoever means another one says
                // more of its name.
                answers.truncate(island::steps::ANSWERS);
                self.acts.asked = Some(Asked {
                    answers: answers.clone(),
                    values,
                })
            }
            Outcome::Stopped => {}
            _ if act == Act::Undo => {}
            _ => {
                self.acts.acted = Some(self.acts.request);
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
                self.acts.remember(&act, app, &outcome)
            }
        }
        self.answer_act(&act, outcome, to)
    }
    /// Every outcome leaves here. The Notch's own line hears of it first, as
    /// the run goes on the moment it has its answer.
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
                None => not("Sable has no setting like that").into(),
            },
            Act::Note { text } => entry(self.save_entry(text.clone(), Some(0), false)),
            Act::Remind { text, when } => {
                entry(self.save_entry(text.clone(), notebook::due(when), false))
            }
            Act::Alarm { when } => {
                entry(self.save_entry(format!("Alarm · {when}"), notebook::due(when), true))
            }
            Act::Timer { length } => match notebook::duration(length) {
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
                Worked::from(done("The timer is stopped".into())).with(Some(back))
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

    fn take_back(&mut self, ways: Vec<Way>, stop: Stop, to: To) {
        let act = Act::Undo;
        if !self.may_act() {
            return self.answer_act(&act, not(OFF), to);
        }
        if ways.is_empty() {
            let says = match self.acts.acted {
                Some(_) => "That can’t be taken back",
                None => "There is nothing to take back",
            };
            return self.answer_act(&act, not(says), to);
        }
        let mut all = vec![];
        let mut others = vec![];
        for way in ways {
            match way {
                Way::Own(..) | Way::Entry(_) | Way::Timer(..) => all.push(self.own_back(way)),
                other => others.push(other),
            }
        }
        if others.is_empty() {
            return self.answer_act(&act, work::together(all), to);
        }
        let here = self.here(stop, others.iter().any(Way::inside));
        self.begin_act(act, to, move || work::all_back(&here, all, others))
    }
    fn own_back(&mut self, way: Way) -> Outcome {
        match way {
            Way::Own(was, is) => {
                let now = serde_json::to_value(&self.bar.prefs).unwrap_or_default();
                if !desktop::holds(&now, &is) {
                    return work::theirs("That setting");
                }
                let says = "Your previous setting is back".into();
                self.patch_spoken(was, says).0
            }
            Way::Entry(id) => {
                let there = self.notebook.entries.iter().any(|n| n.id == id && !n.done);
                if !there {
                    return not("It is over already");
                }
                self.ui.dirty = true;
                match self.notebook.edit(id, String::new(), 0, false, true) {
                    true => done("It is gone again".into()),
                    false => not("Couldn’t take that entry away"),
                }
            }
            Way::Timer(body, all, left) => {
                self.ui.dirty = true;
                match self.notebook.run_timer(body, all, left) {
                    Some(_) => done("The timer goes on".into()),
                    None => not("The timer is over"),
                }
            }
            _ => not(OFF),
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
