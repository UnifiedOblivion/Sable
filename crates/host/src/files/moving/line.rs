//! What stands at the foot of a window about the jobs: one of them, and the
//! one that somebody has to know of first.
use super::*;
use ::files::Doing;

/// A job that is over sooner than this has nothing to say while it runs.
const QUIET: f64 = 0.4;
/// How long it is said that one went well, with the step that takes it back.
const SAID: f64 = 10.;
/// The figures of a job that runs change no more often than this.
const FIGURES: f64 = 0.1;
/// And this often while nothing new is heard: what is left goes down.
const TICK: f64 = 1.;

/// How much a job wants to be seen. More goes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Done,
    Works,
    /// Somebody has to decide or to read something.
    Calls,
    /// Somebody has asked for just this one.
    First,
}
fn rank(job: &Job, mine: &Mine, at: f64) -> Option<Rank> {
    match &job.state {
        State::Asks(_) => Some(Rank::Calls),
        _ if job.has_trouble() => Some(Rank::Calls),
        State::Over(_) => (at < mine.over? + SAID).then_some(Rank::Done),
        _ => (at >= mine.since + QUIET).then_some(Rank::Works),
    }
}
fn line(moving: &Moving, job: &Job, at: f64) -> Doing {
    let mut d = Doing {
        number: job.number,
        what: said_as::doing(job),
        ..Default::default()
    };
    let mut step = |step: Step, name: &str| d.steps.push((step, name.into()));
    match &job.state {
        State::Asks(all) => {
            d.what = said_as::waits(all);
            d.loud = true;
            step(Step::Decide, said_as::DECIDE)
        }
        State::Halted(_) | State::Alone => {
            step(Step::Again, said_as::AGAIN);
            if !job.stopping {
                step(Step::Cancel, said_as::CANCEL)
            }
            d.what = format!("{}. {}", d.what, said_as::how_far(job, at));
            d.loud = true
        }
        State::Over(_) if job.has_trouble() => {
            let left = asks::troubles(job);
            let mine = moving.mine.get(&job.number);
            let asked = mine.is_some_and(|m| m.ask.is_some());
            if asks::in_the_way(job, &moving.jobs.board).is_some() {
                step(Step::Other, said_as::OTHER)
            }
            match &left[..] {
                [one] => {
                    let who = asks::holders(one.why);
                    if let Some((_, name)) = who.first() {
                        step(Step::Holder(0), &said_as::go_to(name))
                    }
                    if asked && one.why.is_some_and(asks::may_go_on) {
                        step(Step::Again, said_as::AGAIN)
                    }
                    d.what = match one.why {
                        Some(why) => said_as::failed(one.path, why),
                        None => format!("“{}”: {}", said_as::name(one.path), one.said),
                    }
                }
                [] => {
                    if asked {
                        step(Step::Again, said_as::AGAIN)
                    }
                    d.what = said_as::over(job)
                }
                _ => {
                    step(Step::See, said_as::SEE);
                    d.what = said_as::over(job)
                }
            }
            d.steps.push((Step::Close, said_as::CLOSE.into()));
            d.loud = true
        }
        State::Over(_) => {
            d.what = said_as::over(job);
            if let Some(turn) = moving.jobs.board.turn_of(job) {
                let name = if turn.redo {
                    said_as::REDO
                } else {
                    said_as::UNDO
                };
                d.steps.push((Step::Turn, name.into()))
            }
        }
        _ => {
            let other = asks::in_the_way(job, &moving.jobs.board);
            if other.is_some() {
                step(Step::Other, said_as::OTHER)
            }
            if !job.stopping {
                step(Step::Cancel, said_as::CANCEL)
            }
            d.far = match other.filter(|_| !job.stopping) {
                Some(other) => said_as::behind(other),
                None => said_as::how_far(job, at),
            };
            d.share = job.share()
        }
    }
    d
}

impl Manager {
    /// Set the lines of all windows. With `news` something was heard, and
    /// then it is done at once unless it was just now.
    pub fn line_up(&mut self, news: bool) {
        let at = now();
        let Some(moving) = &mut self.moving else {
            return;
        };
        // Those that were said long enough leave the board.
        let board = &moving.jobs.board;
        let over = |j: &Job| {
            let mine = moving.mine.get(&j.number)?;
            (j.is_over() && rank(j, mine, at).is_none()).then_some(j.number)
        };
        let over: Vec<u128> = board.jobs.iter().filter_map(over).collect();
        over.into_iter().for_each(|n| moving.forget(n));
        let runs = |j: &Job| matches!(j.state, State::Works(_)) && !j.stopping;
        let mut jobs = moving.jobs.board.jobs.iter();
        let only_figures = news && jobs.len() > 0 && moving.takes.is_empty() && jobs.all(runs);
        if only_figures && at < moving.lined + FIGURES {
            return;
        }
        moving.lined = at;
        let mut best: Vec<Option<(Rank, bool, Doing)>> = vec![None; self.windows.len()];
        let board = &moving.jobs.board;
        let is_there = |n: &u128| board.job(*n).is_some_and(|j| !j.is_over());
        moving.first = moving.first.filter(is_there);
        let Some(moving) = &self.moving else { return };
        for job in &moving.jobs.board.jobs {
            let Some(mine) = moving.mine.get(&job.number) else {
                continue;
            };
            let Some(rank) = rank(job, mine, at) else {
                continue;
            };
            let rank = match moving.first == Some(job.number) {
                true => Rank::First,
                false => rank,
            };
            // What Sable itself asked for is shown there, for as long as it
            // runs and wants nothing.
            if !job.own && rank < Rank::Calls && self.keeper.is_some() {
                continue;
            }
            if asks::is_asked_elsewhere(job) {
                continue;
            }
            let Some(i) = self.window_of(job.number) else {
                continue;
            };
            let own = mine.by.window == self.windows[i].hwnd.0 as isize;
            let new = (rank, own);
            // Of two the one that began later.
            if best[i].as_ref().is_none_or(|b| (b.0, b.1) <= new) {
                best[i] = Some((rank, own, line(moving, job, at)))
            }
        }
        for take in &moving.takes {
            let rank = match take.is_lost() {
                true => Rank::Calls,
                false if at < take.since + QUIET => continue,
                false => Rank::Works,
            };
            let i = self.at(HWND(take.by.window as _)).or_else(|| {
                let front = self.windows.iter().position(|w| w.files.active);
                front.or((!self.windows.is_empty()).then_some(0))
            });
            let Some(i) = i else { continue };
            if best[i].as_ref().is_none_or(|b| (b.0, b.1) <= (rank, true)) {
                best[i] = Some((rank, true, take.line()))
            }
        }
        // What is about no job is said in the window in use.
        let told = moving.told.line();
        let front = self.windows.iter().position(|w| w.files.active);
        let front = front.unwrap_or(0);
        for (i, (w, best)) in self.windows.iter_mut().zip(best).enumerate() {
            let told = told.clone().filter(|_| i == front);
            w.files.now = at;
            w.dirty |= w.files.set_doing(told.or(best.map(|b| b.2)))
        }
    }
    /// When a line looks otherwise although nothing is heard.
    pub fn next_line(&self) -> Option<f64> {
        let moving = self.moving.as_ref()?;
        if self.windows.is_empty() {
            return None;
        }
        let of = |job: &Job| {
            let mine = moving.mine.get(&job.number)?;
            match &job.state {
                State::Asks(_) => None,
                _ if job.has_trouble() => None,
                State::Over(_) => Some(mine.over? + SAID),
                _ if moving.lined < mine.since + QUIET => Some(mine.since + QUIET),
                _ => Some(moving.lined + TICK),
            }
        };
        let all = moving.jobs.board.jobs.iter().filter_map(of);
        // Nobody rings while something comes from another program.
        let takes = moving.takes.iter().filter(|t| !t.is_lost()).map(|t| {
            let first = t.since + QUIET;
            match moving.lined < first {
                true => first,
                false => moving.lined + 2. * FIGURES,
            }
        });
        all.chain(takes).min_by(f64::total_cmp)
    }
    /// The time came for that, and for folders a job has brought files into.
    pub fn moving_late(&mut self, at: f64) {
        if self.next_line().is_some_and(|t| t <= at) {
            self.line_up(false)
        }
    }
}
