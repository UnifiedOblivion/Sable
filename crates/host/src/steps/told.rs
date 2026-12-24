//! A run as the voice pipeline tells of it: its lines, its questions and its
//! end, set on the line of Ask. The answers go back to the run that waits.
use super::*;
use std::sync::mpsc::Sender;
use voice::pipeline::Consenting;
use voice::task::{Ended, Instead};

/// A name for the stronger model that fits on a button.
const STRONGER: &str = "Try stronger";

/// What is known of a run while it is told.
#[derive(Default)]
pub struct Told {
    lines: Vec<Line>,
    /// The person said no to the last question. The line that follows says
    /// so, and is no failure.
    no: bool,
    /// The lines that said so.
    declined: usize,
    /// What had been done of the act they said no to.
    pub before: Option<String>,
    /// How many acts were done, and how all of them are taken back.
    did: usize,
    back: Option<acts::Undo>,
    /// What had left this PC where it was understood here.
    known: Option<Sent>,
    /// What came of acts that were given up, while the line was in use.
    late: Vec<String>,
    /// The end is on the line. What is spoken after it opens nothing.
    pub ended: bool,
    /// What to offer once the answer on the card has been read, and how many
    /// acts had been done by then.
    later: Option<(Instead, usize)>,
}
impl Told {
    /// Something is to be offered as soon as the line is free.
    pub fn waits(&self) -> bool {
        self.later.is_some()
    }
}

impl App {
    /// What leaves this PC for a run of any kind.
    fn deed_leaves(&self) -> Sent {
        match self.bar.prefs.voice_mode {
            VoiceMode::Local => Sent::Nothing,
            _ => self.deeds.told.known.unwrap_or(Sent::Words),
        }
    }
    /// The words were understood on this PC, so no model hears of the run.
    pub fn deed_known(&mut self, spoken: bool) {
        self.deeds.told.known = Some(if spoken { Sent::Voice } else { Sent::Nothing })
    }
    fn deed_begins(&mut self) {
        if self.deeds.sent == Sent::Nothing {
            self.deeds.sent = self.deed_leaves()
        }
        self.deeds.told.ended = false;
        self.deeds.told.later = None
    }
    /// All lines of the run, each time one of them changes.
    pub fn deed_run(&mut self, lines: Vec<Line>) {
        self.deed_begins();
        let known = std::mem::take(&mut self.deeds.told.lines);
        let same = lines.iter().zip(&known).take_while(|(a, b)| a == b).count();
        for (i, line) in lines.iter().enumerate().skip(same) {
            let doing = |l: &Line| l.at == acts::At::Doing;
            if line.at == acts::At::Failed && std::mem::take(&mut self.deeds.told.no) {
                self.deeds.told.declined += 1;
                self.deed_step(line.clone(), At::Left, true)
            } else {
                // A step that only served the next one has no line of its own.
                let served = doing(line) && known.get(i).is_some_and(doing);
                self.deed_step(line.clone(), at(line.at), !served)
            }
        }
        self.deeds.told.lines = lines
    }
    /// An act of the run came back from what carried it out. Told before the
    /// outcome goes on to the run.
    pub fn deed_did(&mut self, act: &Act, outcome: &Outcome) {
        self.deed_begins();
        // The person stopped it, and it was done all the same.
        if let Outcome::Done { says, .. } | Outcome::Unseen { says } = outcome {
            self.deed_left(says)
        }
        let sent = self.deeds.sent;
        let told = &mut self.deeds.told;
        match (act, outcome) {
            // What a window says has been read, and goes to the model. With a
            // model on this PC none of it leaves.
            (Act::Look { picture, .. }, Outcome::Read { .. } | Outcome::Listed(_))
                if sent != Sent::Nothing =>
            {
                if *picture {
                    self.deeds.sent = Sent::Picture
                } else if sent != Sent::Picture {
                    self.deeds.sent = Sent::Controls
                }
            }
            // The way back is for the run. One change takes back all that was
            // asked for with it, so there is none where an act has no way.
            (_, Outcome::Done { undo, .. }) => {
                told.did += 1;
                told.back = undo.filter(|_| told.did == 1 || told.back.is_some())
            }
            (_, Outcome::Unseen { .. }) => {
                told.did += 1;
                told.back = None
            }
            _ => {}
        }
    }
    /// An act came to its end after its run had given it up, and has said that
    /// nobody knows what came of it. Now somebody does.
    pub fn deed_late(&mut self, act: &Act, outcome: &Outcome) {
        let (says, mark, how, back) = match outcome {
            Outcome::Done { says, undo } => (says, At::Seen, How::Done, *undo),
            Outcome::Already { says } => (says, At::Seen, How::Done, None),
            Outcome::Unseen { says } => (says, At::Unseen, How::Unseen, None),
            Outcome::Not { says, .. } => (says, At::Failed, How::Failed, None),
            _ => return,
        };
        let says = format!("Took a bit longer. {}", says.trim_end_matches('.'));
        let steps = self.deed_steps();
        if !steps.files && (steps.running() || steps.asks()) {
            // The run goes on without it, or another one does. That says it
            // with its own end.
            self.deeds.told.late.push(says);
            return;
        }
        self.deeds.undo = back;
        self.deed_end(act, says.clone(), mark, back.map(|_| Key::Undo));
        self.deed_record(&says, how, Sent::Nothing)
    }
    /// A run asks. The first answer of a `may` is its yes.
    pub fn deed_question(
        &mut self,
        asks: String,
        answers: Vec<String>,
        may: bool,
        reply: Sender<Option<usize>>,
    ) {
        self.deed_begins();
        self.acts.asks_for(&answers);
        let ask = if may {
            let mut answers = answers.into_iter();
            let yes = answers.next().unwrap_or_default();
            let no = answers.next().unwrap_or_default();
            Ask::May { no, yes }
        } else {
            let answers = answers.into_iter().map(|name| {
                let face = self.deed_picture(&name).map(Face::Image);
                Answer { name, face }
            });
            Ask::Which(answers.collect())
        };
        // Where nothing can show it the sender is gone, which is a no.
        self.deed_ask(asks, None, ask, Asked::Run { may, reply });
    }
    /// The answer to a run, by its place on the Notch.
    pub(super) fn deed_reply(
        &mut self,
        may: bool,
        reply: Sender<Option<usize>>,
        which: Option<usize>,
    ) {
        // The safe answer stands first here, and the yes does there.
        let n = which.map(|i| if may { usize::from(i != 1) } else { i });
        self.deeds.told.no = if may { n != Some(0) } else { n.is_none() };
        if !may {
            self.acts.chose(n)
        }
        // It thinks again, and says so as it did before it asked.
        if !self.deed_steps().running() && self.voice_engine.is_active() {
            self.deed_state(State::Active)
        }
        let _ = reply.send(n);
    }
    /// The run is over, and this is what came of it.
    pub fn deed_ran(&mut self, says: String, how: Ended) {
        self.deed_begins();
        let told = std::mem::take(&mut self.deeds.told);
        let failed = |l: &&Line| l.at == acts::At::Failed;
        let (mark, how) = match how {
            Ended::Done => (At::Seen, How::Done),
            Ended::Unseen => (At::Unseen, How::Unseen),
            Ended::Stopped => (At::Left, How::Stopped),
            Ended::Declined => (At::Left, How::Declined),
            // All that is missing was said no to.
            Ended::Failed
                if told.declined > 0
                    && told.lines.iter().filter(failed).count() == told.declined =>
            {
                (At::Left, How::Declined)
            }
            Ended::Failed => (At::Failed, How::Failed),
        };
        // One sentence stands there as a line does, without its full stop.
        let mut says = says;
        // A no is to what was asked. What had been done by then stays.
        if let Some(before) = told.before.filter(|_| how == How::Declined) {
            says = format!("{} Already done: {before}.", says.trim_end())
        }
        for late in &told.late {
            says = format!("{} {late}.", says.trim_end())
        }
        if says.ends_with('.') && !says.contains(". ") {
            says.pop();
        }
        self.deeds.undo = told.back.filter(|_| mark == At::Seen);
        let key = self.deeds.undo.map(|_| Key::Undo);
        self.deed_end(&Act::Undo, says, mark, key);
        self.deeds.told.ended = true;
        let says = self.deed_steps().words();
        let sent = std::mem::take(&mut self.deeds.sent);
        self.deed_record(&says, how, sent)
    }
    /// What can be tried where a run did not get there. An offer only.
    pub fn deed_instead(&mut self, instead: Instead) {
        if !self.deeds.told.ended || self.deed_steps().files {
            // The answer is on the card, and is read first. So is what the
            // line says of a file by now.
            self.deeds.told.later = Some((instead, self.deeds.told.did));
            return;
        }
        let name = match &instead {
            Instead::Act(offer) => offer.label.clone(),
            Instead::Stronger { .. } => STRONGER.to_owned(),
        };
        let said = format!(
            "{}. {name}: {}",
            self.deed_steps().words().trim_end_matches('.'),
            self.way_in()
        );
        self.deed_steps_mut().offer(name, Instant::now(), BACK);
        self.deeds.words = self.deeds.words.max(BACK as f64);
        self.deeds.offer = Some(instead);
        self.deed_shown();
        self.announce_as(&said, Say::End(false))
    }
    /// The card has gone, and there is something else to try.
    pub(super) fn deed_later(&mut self) {
        if self.deeds.told.later.is_none()
            || self.voice_engine.is_active()
            || self.reply_until.is_some()
            || self.listener().is_some()
            || self.deed_steps().shows()
        {
            return;
        }
        if let Some((instead, did)) = self.deeds.told.later.take() {
            let says = match did {
                0 => "Nothing changed on this PC".to_owned(),
                1 => "1 step completed".to_owned(),
                n => format!("{n} steps completed"),
            };
            self.deed_end(&Act::Undo, says, At::Left, None);
            self.deeds.told.ended = true;
            self.deed_instead(instead)
        }
    }
    /// The person allowed it or did not, and is not asked again.
    pub fn deed_consented(&mut self, what: Consenting, yes: bool) {
        use platform_win::preferences::Consent;
        let mut p = self.bar.prefs.clone();
        let kept = if yes {
            Consent::Allowed
        } else {
            Consent::Refused
        };
        match what {
            Consenting::Acts => p.ask_model_acts = kept,
            Consenting::InsideApps => p.ask_inside_apps = kept,
        }
        // Where it cannot be saved the person is asked once more next time.
        let _ = self.change_preferences(p);
    }
    /// An answer comes instead of the end of a run: it has the Notch.
    pub fn deed_gives_way(&mut self) {
        let told = std::mem::take(&mut self.deeds.told);
        if !told.lines.is_empty() || self.deed_steps().running() {
            self.deed_steps_mut().clear();
            self.deed_shown();
            self.deed_state(State::Active)
        }
        self.deeds.sent = Sent::Nothing
    }
    /// The run broke off. False where there was none, and the reason is told
    /// as it is for any other request.
    pub fn deed_broke(&mut self, why: &str) -> bool {
        if self.deeds.told.lines.is_empty() || !self.deed_steps().running() {
            return false;
        }
        self.deed_ran(why.to_owned(), Ended::Failed);
        true
    }
    /// The pipeline has nothing more to say.
    pub fn deed_over(&mut self) {
        self.deeds.told = Told {
            later: self.deeds.told.later.take(),
            ..Default::default()
        };
        self.deeds.sent = Sent::Nothing
    }
    /// Something else took the place of the run: it was cancelled where it
    /// was, and tells nothing of itself any more.
    pub fn deed_dropped(&mut self) {
        let waited = self.acts.waits(self.deed_steps().asks());
        self.acts.dropped();
        let told = std::mem::take(&mut self.deeds.told);
        let waits = matches!(self.deeds.asked, Some(Asked::Run { .. }));
        if waits {
            self.deeds.asked = None
        }
        let held = self.deed_steps().grip() != Grip::Free;
        self.deed_hands_off();
        if self.deed_steps().running() && (held || !told.lines.is_empty()) {
            self.deed_cut(waited)
        } else if waits {
            self.deed_steps_mut().clear();
            self.deed_shown()
        }
        self.deeds.sent = Sent::Nothing
    }
}

#[cfg(test)]
mod tests;
