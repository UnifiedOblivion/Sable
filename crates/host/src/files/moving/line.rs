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

/// What a job has to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Has {
    /// It goes on, or will by itself.
    Works,
    /// It went well, which is said for a moment.
    Done,
    /// Somebody has to decide or to read something, whenever that is.
    Calls,
}
fn has(job: &Job, mine: &Mine, at: f64) -> Option<Has> {
    match &job.state {
        State::Asks(_) => Some(Has::Calls),
        _ if job.has_trouble() => Some(Has::Calls),
        State::Over(_) => (at < mine.over? + SAID).then_some(Has::Done),
        _ => (at >= mine.since + QUIET).then_some(Has::Works),
    }
}
/// One of the lines that want to stand at the foot of a window.
struct Wants {
    has: Has,
    /// Somebody has asked for just this one.
    first: bool,
    /// It was asked for in this window.
    own: bool,
    /// It has its turn, and does not wait for another one.
    moves: bool,
    since: f64,
    doing: Doing,
}
/// What stands at the foot: the job that goes on, and before it what was done
/// last or calls for somebody. Of the others only their number is seen, and
/// the second value is the one that comes next.
///
/// A job that goes on gives its place to nobody, so its Cancel stays where it
/// is. And nothing that calls takes the place of what was done after it: it
/// has time, and comes when that was said.
fn foot(mut all: Vec<Wants>) -> ([Option<Doing>; 2], Option<u128>) {
    all.sort_by(|a, b| a.since.total_cmp(&b.since));
    let (runs, mut ends): (Vec<_>, Vec<_>) = all.into_iter().partition(|w| w.has == Has::Works);
    let runs = runs.into_iter().max_by_key(|w| (w.first, w.moves, w.own));
    let runs = runs.map(|w| w.doing);
    let shown = (0..ends.len()).max_by_key(|i| (ends[*i].first, ends[*i].own));
    let Some(shown) = shown else {
        return ([runs, None], None);
    };
    let calls = |i: &usize| ends[*i].has == Has::Calls;
    let others = (0..shown).rev().chain((shown + 1..ends.len()).rev());
    let others: Vec<usize> = others.filter(calls).collect();
    let next = others.first().map(|i| ends[*i].doing.number);
    let mut end = ends.swap_remove(shown).doing;
    if next.is_some() {
        end.steps
            .insert(0, (Step::More, said_as::more(others.len())))
    }
    match runs {
        Some(_) => ([runs, Some(end)], next),
        None => ([Some(end), None], next),
    }
}
/// The button that takes a job back, or does it again.
fn turn(moving: &Moving, job: &Job) -> Option<(Step, String)> {
    let turn = moving.jobs.board.turn_of(job)?;
    let name = if turn.redo {
        said_as::REDO
    } else {
        said_as::UNDO
    };
    Some((Step::Turn, name.into()))
}
fn line(moving: &Moving, job: &Job, at: f64) -> Doing {
    let mut d = Doing {
        number: job.number,
        what: said_as::doing(job),
        ..Default::default()
    };
    let mut step = |step: Step, name: &str| d.steps.push((step, name.into()));
    let mine = moving.mine.get(&job.number);
    let taken = mine.is_some_and(|m| m.taken);
    match &job.state {
        State::Asks(all) => {
            d.what = said_as::waits(all);
            d.loud = true;
            step(Step::Decide, said_as::DECIDE)
        }
        State::Halted(_) | State::Alone => {
            let taken = taken && !job.stopping;
            if !taken {
                step(Step::Again, said_as::AGAIN)
            }
            if !job.stopping {
                step(Step::Cancel, said_as::CANCEL)
            }
            d.what = match taken {
                true => said_as::taken(job, None),
                false => format!("{}. {}", d.what, said_as::how_far(job, at)),
            };
            d.loud = true
        }
        // A step back brings all of it or nothing, so what is said is about
        // all of it.
        State::Over(Over::Refused(why)) if job.is_turn() => {
            d.what = said_as::over(job);
            if why.len() > 1 {
                step(Step::See, said_as::SEE)
            }
            if let Some(way) = ways::on(moving, job) {
                step(Step::Way, way.name())
            }
            step(Step::Close, said_as::CLOSE);
            d.brief = Some((Step::See, said_as::SEE.into()));
            d.loud = true
        }
        State::Over(over) if job.has_trouble() => {
            let left = asks::troubles(job);
            let asked = mine.is_some_and(|m| m.ask.is_some()) && !taken;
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
                    d.what = match (one.why, &one.half) {
                        (Some(why), _) => said_as::failed(job, one.path, why),
                        // It was called off. What became of the others is told
                        // before what there is of this one.
                        (None, Some(half)) => format!("{}. {half}", said_as::over(job)),
                        (None, None) => format!("“{}”: {}", said_as::name(one.path), one.said),
                    };
                    // That the others are done, for one of many or in a folder.
                    let some = |over: &Over| matches!(over, Over::Done(r) if r.done > 0);
                    let is_all =
                        job.about.count == 1 && jobs::key(one.path) == jobs::key(&job.about.first);
                    let is_told = one.why.is_none() && one.half.is_some();
                    if !is_all && !is_told && some(over) {
                        d.far = said_as::over(job)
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
            if taken {
                let one = (left.len() == 1).then(|| left[0].path);
                d.what = said_as::taken(job, one)
            }
            // Where nothing failed, what is done is taken back as after any
            // other end.
            if left.iter().all(|l| l.why.is_none()) {
                d.steps.extend(turn(moving, job))
            }
            d.steps.push((Step::Close, said_as::CLOSE.into()));
            // The sheet has all of them for each file.
            let named = left.iter().any(|l| !l.path.as_os_str().is_empty());
            d.brief = named.then(|| (Step::See, said_as::SEE.into()));
            d.loud = true
        }
        State::Over(_) => {
            d.what = said_as::over(job);
            d.steps.extend(turn(moving, job))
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
            (j.is_over() && has(j, mine, at).is_none()).then_some(j.number)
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
        let mut all: Vec<Vec<Wants>> = self.windows.iter().map(|_| vec![]).collect();
        let Some(moving) = &self.moving else { return };
        for job in &moving.jobs.board.jobs {
            let Some(mine) = moving.mine.get(&job.number) else {
                continue;
            };
            let Some(has) = has(job, mine, at) else {
                continue;
            };
            let first = moving.first == Some(job.number);
            // What Sable itself asked for is shown there, for as long as it
            // runs and wants nothing.
            if !job.own && has != Has::Calls && !first && self.keeper.is_some() {
                continue;
            }
            if asks::is_asked_elsewhere(job) {
                continue;
            }
            let Some(i) = self.window_of(job.number) else {
                continue;
            };
            all[i].push(Wants {
                has,
                first,
                own: mine.by.window == self.windows[i].hwnd.0 as isize,
                moves: matches!(job.state, State::Works(_)),
                since: mine.since,
                doing: line(moving, job, at),
            })
        }
        let front = self.windows.iter().position(|w| w.files.active);
        let front = front.unwrap_or(0);
        for take in &moving.takes {
            let has = match take.is_lost() {
                true => Has::Calls,
                false if at < take.since + QUIET => continue,
                false => Has::Works,
            };
            let i = self.at(HWND(take.by.window as _)).unwrap_or(front);
            let Some(all) = all.get_mut(i) else { continue };
            all.push(Wants {
                has,
                first: moving.first == Some(take.number),
                own: true,
                moves: true,
                since: take.since,
                doing: take.line(),
            })
        }
        // What is about no job is said in the window in use. It is from before
        // all of them.
        if let (Some(doing), Some(all)) = (moving.told.line(), all.get_mut(front)) {
            all.push(Wants {
                has: Has::Calls,
                first: moving.first == Some(doing.number),
                own: true,
                moves: false,
                since: f64::MIN,
                doing,
            })
        }
        let mut next = HashMap::new();
        for (w, all) in self.windows.iter_mut().zip(all) {
            let ([doing, also], call) = foot(all);
            next.extend(call.map(|n| (w.hwnd.0 as isize, n)));
            w.files.now = at;
            w.dirty |= w.files.set_doing(doing);
            w.dirty |= w.files.set_also(also)
        }
        if let Some(moving) = &mut self.moving {
            moving.next = next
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
        let looks = moving.mine.values().filter_map(Mine::next_look);
        all.chain(takes).chain(looks).min_by(f64::total_cmp)
    }
    /// The time came for that, and for folders a job has brought files into.
    pub fn moving_late(&mut self, at: f64) {
        if self.next_line().is_some_and(|t| t <= at) {
            self.look_late(at);
            self.line_up(false)
        }
    }
}
