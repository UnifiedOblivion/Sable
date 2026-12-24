//! Between the acts and the Notch. What came of an act is told by the
//! `deed_…` of `steps`, and what the person chooses there comes back here.
use super::*;
use crate::steps::{Chosen, Sent};
use voice::{
    acts::{At, Line},
    task,
};

impl App {
    /// What the person chose on the Notch, or the time for them.
    pub fn chosen(&mut self, chosen: Chosen) {
        match chosen {
            // A question goes with the turn that asked it. Its buttons can
            // still be on their way out.
            Chosen::Yes(held) | Chosen::No(held) if !self.acts.holds(held) => {}
            Chosen::Yes(held) => self.answer_held(held, true),
            Chosen::No(held) => self.answer_held(held, false),
            Chosen::Which(which) => {
                let Some((act, answers)) = self.acts.choosing.take() else {
                    return;
                };
                self.acts.chose(which);
                if let Some(name) = which.and_then(|i| answers.get(i)) {
                    self.by_hand(task::choose(act, name.clone()))
                }
            }
            Chosen::Undo(undo) => self.undo_change(undo),
            // It is a request of its own, whoever has thought of it first.
            Chosen::Offer(act) => {
                self.acts.request += 1;
                self.by_hand(act)
            }
            Chosen::Stop => self.acts.hand.stop(),
        }
    }
    fn answer_held(&mut self, held: u64, yes: bool) {
        self.acts.hand = Stop::default();
        self.held(held, yes, self.acts.hand.clone(), To::Notch)
    }
    /// An act that no run waits for. It has the line, and the stop at its
    /// end, for as long as it takes.
    fn by_hand(&mut self, act: Act) {
        self.acts.hand = Stop::default();
        self.deed_line(Line {
            says: task::doing(&act),
            app: task::app_of(&act).map(str::to_owned),
            at: At::Doing,
        });
        self.act(act, self.acts.hand.clone(), To::Notch)
    }
    pub(super) fn told_by_hand(&mut self, act: &Act, outcome: Outcome) {
        let mut asks = None;
        match &outcome {
            Outcome::Confirm { held, .. } => asks = Some(*held),
            Outcome::Which { answers, .. } => {
                self.acts.choosing = Some((act.clone(), answers.clone()))
            }
            _ => {}
        }
        // Where nothing can show a question its answer is no.
        if !self.deed_outcome(act, outcome, Sent::Nothing) {
            self.acts.choosing = None;
            if let Some(held) = asks {
                self.answer_held(held, false)
            }
        }
    }
    /// The screen went back by itself before anybody had answered.
    pub(super) fn nobody_kept_it(&mut self) {
        if self.deed_steps().asks() {
            self.deed_answer(None)
        }
    }
}
