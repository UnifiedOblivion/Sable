//! Whether somebody is still at the jobs that are under way.
//!
//! A window of Files starts another worker when its own has died. Once the
//! window is closed there is only the shell, and a worker that dies tells
//! nobody. So where one has said nothing for a while, though it should be at
//! work, the shell looks whether it is there, and starts another one. That
//! one goes on with what is on record. One that dies again and again is not
//! started for ever: then the person hears that nobody goes on with it, and
//! can have it tried once more.
use super::*;
use std::sync::atomic::AtomicU8;

/// Seconds without a word before the shell looks, and between two looks.
const SILENT: f64 = 2.;
/// Seconds another one has to come up.
const COMES_UP: f64 = 12.;
/// It is started so often in so many seconds.
const TIMES: usize = 3;
const WITHIN: f64 = 600.;

/// What a look has found.
const THERE: u8 = 1;
const NOBODY: u8 = 2;

#[derive(Default)]
pub(super) struct Alive {
    /// Nothing is looked for before this.
    next: f64,
    looks: bool,
    found: Arc<AtomicU8>,
    /// When another one was started.
    started: Vec<f64>,
    /// There is none, and the next has not said a word yet.
    is_gone: bool,
}
#[cfg(test)]
impl Alive {
    pub(super) fn has_started(&mut self, at: &[f64]) {
        self.started = at.into()
    }
}
impl Work {
    /// Nobody goes on with this one just now, so nothing is said to go on.
    pub(super) fn is_left(&self, job: &Job) -> bool {
        self.alive.is_gone && self.others_at_work().any(|j| j.number == job.number)
    }
    fn others_at_work(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().flat_map(|j| j.board.others_at_work())
    }
    /// A worker has said something.
    pub(super) fn is_alive(&mut self, t: f64) {
        self.alive.next = t + SILENT;
        self.alive.is_gone = false
    }
    pub(super) fn look_alive(&mut self, t: f64) {
        if self.others_at_work().next().is_none() {
            self.alive.is_gone = false;
            self.alive.next = t + SILENT;
            return;
        }
        let ring = self.ring();
        let (Some(jobs), alive) = (&mut self.jobs, &mut self.alive) else {
            return;
        };
        match alive.found.swap(0, SeqCst) {
            THERE => (alive.looks, alive.next) = (false, t + SILENT),
            NOBODY => {
                if let Some(On::Goes(_)) = self.on {
                    // How far it is was true a moment ago.
                    self.on = None
                }
                alive.looks = false;
                alive.started.retain(|at| t < at + WITHIN);
                if alive.started.len() < TIMES {
                    alive.started.push(t);
                    (alive.is_gone, alive.next) = (true, t + COMES_UP);
                    // Starts one, and hears what it says.
                    jobs.join()
                } else {
                    alive.is_gone = false;
                    jobs.board.is_left()
                }
            }
            _ if alive.looks || t < alive.next => {}
            _ => {
                alive.looks = true;
                let found = alive.found.clone();
                jobs.is_worked(move |is| {
                    found.store(if is { THERE } else { NOBODY }, SeqCst);
                    ring()
                })
            }
        }
    }
    /// When it is looked for, in case nobody says a word until then.
    pub(super) fn next_look(&self) -> Option<f64> {
        let waits = !self.alive.looks && self.others_at_work().next().is_some();
        waits.then_some(self.alive.next)
    }
}
