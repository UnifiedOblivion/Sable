//! What a person sees of a run until the Notch has a line of its own for it.
//! This is the one place the Notch's track takes over: each function here is
//! one of its `deed_…`, and everything it is told or has to answer comes
//! through them. Until then a question of yes and no stands on the card that
//! asks before a connector writes, and the rest is a reply or a notice.
use super::*;
use platform_win::preferences::Consent;
use std::sync::mpsc::{channel, Receiver, Sender};
use voice::{
    acts::Line,
    pipeline::Consenting,
    task::{Ended, Instead},
    tts::Cue,
};

/// Who waits for a yes or a no.
enum Waits {
    Run(Sender<Option<usize>>),
    Held(u64),
    Offer(Instead),
}
#[derive(Default)]
pub struct Shown {
    /// What the card says, and who hears it.
    question: Option<(Receiver<bool>, Waits)>,
    /// Names nobody could choose from: said with the end of the run.
    names: Option<String>,
    /// A run of acts is under way.
    pub runs: bool,
}

/// Seconds an offer or a question outside a run stays without an answer.
const WAIT: f64 = 30.;

impl Shown {
    /// The card on show is a question of Ask and none of a connector.
    pub fn asks(&self) -> bool {
        self.question.is_some()
    }
}
impl App {
    pub fn run_lines(&mut self, lines: Vec<Line>) {
        self.acts.notch.runs = true;
        let Some(line) = lines.last() else { return };
        self.island_mut().live_preview = Some(island::LivePreview {
            label: "Voice Ask".into(),
            text: line.says.clone(),
            streaming: true,
            ..Default::default()
        });
        self.mark_notches()
    }
    pub fn run_asks(
        &mut self,
        asks: String,
        answers: Vec<String>,
        may: bool,
        reply: Sender<Option<usize>>,
    ) {
        match (may, answers.first()) {
            (true, Some(yes)) => self.ask_yes_or_no(asks, yes.clone(), Waits::Run(reply)),
            // There is no card with names yet. No answer is given, and the
            // names are told, so that the person can say one.
            _ => self.acts.notch.names = Some(format!("{asks} {}", answers.join(", "))),
        }
    }
    fn ask_yes_or_no(&mut self, asks: String, yes: String, waits: Waits) {
        let (answer, answered) = channel();
        self.confirm_write(None, "Sable".into(), yes, asks, answer);
        // A run waits only so long for its answer. This one has nobody else
        // to count for it.
        let run = matches!(waits, Waits::Run(_));
        self.reply_until = (!run).then(|| now() + WAIT);
        self.acts.notch.question = Some((answered, waits))
    }
    /// The card was answered, or was taken down.
    pub fn card_answered(&mut self) {
        let Some((answered, waits)) = self.acts.notch.question.take() else {
            return;
        };
        let yes = answered.try_recv().ok();
        match waits {
            Waits::Run(reply) => {
                let _ = reply.send(yes.map(|yes| usize::from(!yes)));
            }
            Waits::Held(number) => self.held(number, yes == Some(true), Stop::default(), To::Notch),
            Waits::Offer(_) if yes != Some(true) => self.clear_active_voice_notch(),
            Waits::Offer(Instead::Act(offer)) => self.take_up(offer),
            Waits::Offer(Instead::Stronger { words, model }) => {
                self.ask_with(words, Some(model));
            }
        }
    }
    /// The screen went back by itself before anybody had answered.
    pub(super) fn nobody_kept_it(&mut self) {
        if self.acts.notch.question.is_some() {
            self.decide_write(false)
        }
    }
    /// The person allowed something for good, or refused it.
    pub fn consented(&mut self, what: Consenting, yes: bool) {
        let mut p = self.bar.prefs.clone();
        let kept = match yes {
            true => Consent::Allowed,
            false => Consent::Refused,
        };
        match what {
            Consenting::Acts => p.ask_model_acts = kept,
            Consenting::InsideApps => p.ask_inside_apps = kept,
        }
        if self.change_preferences(p).is_err() {
            self.notice("Couldn’t save your choice")
        }
    }
    /// A run is over. What went as asked is a glance, and anything else stays
    /// to be read.
    pub fn ran(&mut self, says: String, how: Ended) {
        let says = match self.acts.notch.names.take() {
            Some(names) if how == Ended::Declined => names,
            _ => says,
        };
        self.acts.notch.runs = false;
        if how == Ended::Done {
            self.clear_active_voice_notch();
            self.cue(Cue::Success);
            return self.notice(says.trim_end_matches('.'));
        }
        self.cue(Cue::Alert);
        self.say_on_card(says)
    }
    fn say_on_card(&mut self, says: String) {
        self.aim_notch();
        let keep = self.bar.prefs.reply_seconds as f64;
        let island = self.island_mut();
        island.asking = true;
        island.reply_question.clear();
        island.answer_status.clear();
        island.sources.clear();
        island.mood = avatar::Mood::Idle;
        island.spectrum = None;
        island.energy = None;
        island.live_preview = Some(island::LivePreview {
            label: "Assistant reply".into(),
            text: says,
            ..Default::default()
        });
        self.reply_until = Some(now() + keep);
        self.island_state(State::Active);
        self.mark_notches()
    }
    /// What can be tried instead. It is offered, and done only on a yes.
    pub fn offers(&mut self, instead: Instead) {
        let said = self.island().live_preview.as_ref();
        let said = said.map_or(String::new(), |lp| lp.text.clone());
        let yes = match &instead {
            Instead::Act(offer) => offer.label.clone(),
            Instead::Stronger { .. } => "Try a stronger model".into(),
        };
        self.ask_yes_or_no(said, yes, Waits::Offer(instead))
    }
    /// What came of a button on the Notch, where no run waits for it.
    pub(super) fn told_by_hand(&mut self, _act: &Act, outcome: Outcome) {
        match outcome {
            Outcome::Done { says, .. } | Outcome::Already { says } => {
                self.notice(says.trim_end_matches('.'))
            }
            Outcome::Read { text } => self.say_on_card(text),
            Outcome::Unseen { says } => self.say_on_card(says),
            Outcome::Not { says, offer } => {
                self.say_on_card(says);
                if let Some(offer) = offer {
                    self.offers(Instead::Act(offer))
                }
            }
            Outcome::Which { asks, answers } => {
                self.say_on_card(format!("{asks} {}", answers.join(", ")))
            }
            Outcome::Confirm {
                asks, yes, held, ..
            } => self.ask_yes_or_no(asks, yes, Waits::Held(held)),
            Outcome::Stopped => {}
        }
    }
    /// The Ask key while acts are under way: the run ends where it is, and
    /// says how far it came. False where there is none.
    pub fn stop_run(&mut self) -> bool {
        if !self.acts.notch.runs {
            return false;
        }
        self.voice_engine.stop_run();
        if self.acts.notch.question.is_some() {
            self.decide_write(false)
        }
        true
    }
}
