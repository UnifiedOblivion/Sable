//! What a job asks, and what was not done: both on the one sheet over the
//! files. What tells two files apart is read by a worker.
use super::*;
use ::files::{
    ledger,
    ledger::{Act, Acts, Row, Sayings},
};
use platform_win::listing::Listing;
use std::rc::Rc;

/// With more files than this several threads read what is known of them.
const FEW: usize = 200;
const READERS: usize = 8;

/// The files that questions are about, as their folders have them.
pub struct Found {
    window: isize,
    number: u128,
    list: Arc<Listing>,
    paths: Vec<PathBuf>,
    /// By the question: the file that comes and the one that is there.
    two: HashMap<u32, [u32; 2]>,
    /// The true name of what is there.
    there: HashMap<u32, String>,
}

/// A file of a job that did not simply go well.
pub struct Left<'a> {
    /// Its place in the list.
    pub id: u32,
    pub path: &'a Path,
    /// Why it was not done. None where it was, with a word to be said.
    pub why: Option<&'a Trouble>,
    pub said: String,
    /// A part of it is there under a name of ours, and where, in a sentence of
    /// its own.
    pub half: Option<String>,
}
pub fn troubles(job: &Job) -> Vec<Left<'_>> {
    let State::Over(over) = &job.state else {
        return vec![];
    };
    match over {
        Over::Done(_) => job
            .told()
            .map(|(i, (path, e))| Left {
                id: i as u32,
                path,
                why: match &e.end {
                    End::Failed(why) => Some(why),
                    _ => None,
                },
                said: said_as::ended(job, path, e),
                half: said_as::half_left(job, path, e),
            })
            .collect(),
        Over::Refused(why) => why
            .iter()
            .enumerate()
            .map(|(i, (path, why))| Left {
                id: i as u32,
                path,
                why: Some(why),
                said: said_as::trouble(why),
                half: None,
            })
            .collect(),
        Over::Dropped | Over::Nobody(_) => vec![],
    }
}
/// It may go well when it is tried once more.
pub fn may_go_on(why: &Trouble) -> bool {
    matches!(
        why,
        Trouble::Busy(_)
            | Trouble::Denied
            | Trouble::Full
            | Trouble::Gone
            | Trouble::Changed
            | Trouble::Taken
            | Trouble::Folder
            | Trouble::NotEmpty
            | Trouble::Differs
            | Trouble::Left
            | Trouble::Other(_)
            | Trouble::Broken(..)
            | Trouble::Journal(_)
            | Trouble::Needed
            | Trouble::Unknown
            | Trouble::Unconfirmed
            | Trouble::InJob(_)
    )
}
/// The job that needs what this one could not have, or that Windows is at work
/// for before it, while that is not over.
pub fn in_the_way<'a>(job: &Job, board: &'a jobs::Board) -> Option<&'a Job> {
    let open = |n: u128| board.job(n).filter(|j| !j.is_over());
    if let State::WaitsForWindows(behind) = job.state {
        return behind.and_then(open);
    }
    troubles(job).iter().find_map(|t| match t.why? {
        Trouble::InJob(n) => open(*n),
        _ => None,
    })
}
/// The page of the Dock that empties the bin asks this itself, and Sable says
/// what becomes of it as soon as somebody has said yes there.
pub fn is_asked_elsewhere(job: &Job) -> bool {
    let bin = |q: &Question| matches!(q.clash, Clash::EmptyBin(..));
    !job.own && !job.begun && job.questions().iter().any(bin)
}
/// The programs that have a file open, with a name to go by.
pub fn holders(why: Option<&Trouble>) -> Vec<(u32, String)> {
    match why {
        Some(Trouble::Busy(who)) => who.iter().map(|h| (h.process, h.name.clone())).collect(),
        _ => vec![],
    }
}
fn pick(answer: Answer) -> ledger::Pick {
    match answer {
        Answer::Both => ledger::Pick::Both,
        Answer::Replace => ledger::Pick::Replace,
        Answer::Skip => ledger::Pick::Skip,
        Answer::Yes => ledger::Pick::Yes,
        Answer::Again => ledger::Pick::Again,
    }
}
/// Rows with the same buttons share them. Most sheets have one kind.
#[derive(Default)]
struct Kinds(Vec<Acts>);
impl Kinds {
    fn of(&mut self, acts: Vec<(Act, String)>) -> Acts {
        if let Some(same) = self.0.iter().find(|a| ***a == *acts) {
            return same.clone();
        }
        let acts: Acts = Rc::from(acts);
        self.0.push(acts.clone());
        acts
    }
}
fn go_to(who: &[(u32, String)]) -> Option<(Act, String)> {
    let first = who.first()?;
    Some((Act::Step(Step::Holder(0)), said_as::go_to(&first.1)))
}

/// Look at the two files of each question. Waits for the drives.
fn find(window: isize, number: u128, asked: Vec<(u32, PathBuf, PathBuf)>) -> Found {
    let look = |some: &[(u32, PathBuf, PathBuf)]| -> Vec<_> {
        let fact = listing::fact;
        some.iter().map(|q| (fact(&q.1), fact(&q.2))).collect()
    };
    let part = match asked.len() {
        n if n > FEW => n.div_ceil(READERS),
        n => n.max(1),
    };
    let facts: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = asked
            .chunks(part)
            .map(|c| s.spawn(move || look(c)))
            .collect();
        let all = all.into_iter().zip(asked.chunks(part));
        let found = |(t, c): (std::thread::ScopedJoinHandle<Vec<_>>, &[_])| {
            t.join()
                .unwrap_or_else(|_| c.iter().map(|_| (None, None)).collect())
        };
        all.flat_map(found).collect()
    });
    let (mut two, mut there, mut paths, mut lines) =
        (HashMap::new(), HashMap::new(), vec![], vec![]);
    for ((id, from, to), found) in asked.into_iter().zip(facts) {
        let (Some(comes), Some(is)) = found else {
            continue;
        };
        let at = lines.len() as u32;
        two.insert(id, [at, at + 1]);
        there.insert(id, said_as::plain(is.name.to_string_lossy().into_owned()));
        for (path, fact) in [(from, comes), (to, is)] {
            let name = fact.name.to_string_lossy().into_owned();
            lines.push((name, fact.size, fact.time, fact.attributes));
            paths.push(path)
        }
    }
    let lines = lines.iter().map(|l| (l.0.as_str(), l.1, l.2, l.3));
    Found {
        window,
        number,
        list: Arc::new(Listing::sample(lines)),
        paths,
        two,
        there,
    }
}

impl Manager {
    /// The window a job is shown in: the one that asked for it, and otherwise
    /// the one in use.
    pub(super) fn window_of(&self, number: u128) -> Option<usize> {
        let mine = self.moving.as_ref()?.mine.get(&number);
        let own = mine.and_then(|m| self.at(HWND(m.by.window as _)));
        own.or_else(|| self.windows.iter().position(|w| w.files.active))
            .or((!self.windows.is_empty()).then_some(0))
    }
    /// Bring up the sheets of jobs that have come to a question. Where
    /// somebody is at something else by now, the line at the foot says it.
    pub fn show_asks(&mut self) {
        let Some(moving) = &self.moving else { return };
        let new = |j: &&Job| moving.mine.get(&j.number).is_some_and(|m| !m.shown);
        let new: Vec<u128> = moving
            .jobs
            .board
            .asking()
            .filter(|j| new(j) && !is_asked_elsewhere(j))
            .map(|j| j.number)
            .collect();
        for number in new {
            let Some(i) = self.window_of(number) else {
                return;
            };
            let w = &self.windows[i];
            if w.waits.is_some() {
                // It is not there yet, and is asked again when it is.
                continue;
            }
            let hwnd = w.hwnd;
            let (acts, busy) = (w.files.acts(), w.files.is_written_in());
            let sheet = w.files.ledger().is_some_and(|l| l.say.number != number);
            let Some(mine) = self.moving.as_mut().and_then(|m| m.mine.get_mut(&number)) else {
                continue;
            };
            mine.shown = true;
            let own = mine.by.window == hwnd.0 as isize;
            let still = match own {
                true => acts == mine.by.acts || now() - mine.since < SOON,
                // One that was opened just now, and nobody has done anything.
                false => acts == 0,
            };
            if still && !busy && !sheet && !frame::minimized(hwnd) {
                self.open_asks(number, hwnd)
            }
        }
    }
    /// Look at what a job asks, and then show it.
    pub(super) fn open_asks(&mut self, number: u128, hwnd: HWND) {
        let Some(moving) = &mut self.moving else {
            return;
        };
        let Some(job) = moving.jobs.board.job(number) else {
            return;
        };
        let all = job.questions().to_vec();
        let taken = |q: &Question| match (&q.clash, &q.to) {
            (Clash::Taken(..), Some(to)) => Some((q.id, q.from.clone(), to.clone())),
            _ => None,
        };
        let asked: Vec<_> = all.iter().filter_map(taken).collect();
        for q in all
            .iter()
            .filter(|q| matches!(q.clash, Clash::Stuck(32 | 33)))
        {
            if !moving.who.contains_key(&(number, q.id)) {
                let n = moving.jobs.holders(q.from.clone());
                moving.asked_who.insert(n, (number, q.id));
            }
        }
        let (post, window) = (self.post.clone(), hwnd.0 as isize);
        work::away("look", move || {
            post.send(News::Found(Box::new(find(window, number, asked))))
        })
    }
    /// The files of a sheet are known: show it.
    pub fn found(&mut self, found: Found) {
        let Some(i) = self.at(HWND(found.window as _)) else {
            return;
        };
        let Some(moving) = &self.moving else { return };
        let Some(job) = moving.jobs.board.job(found.number) else {
            return;
        };
        let own = moving.own_answers(found.number, job.questions());
        let open = |q: &&Question| !own.iter().any(|a| a.0 == q.id);
        let all: Vec<Question> = job.questions().iter().filter(open).cloned().collect();
        if all.is_empty() {
            return;
        }
        let mut kinds = Kinds::default();
        let row = |q: &Question| {
            let there = found.there.get(&q.id);
            // One that comes from elsewhere is known by the name it comes with.
            let to = q.to.as_deref().unwrap_or(&q.from);
            let goes = matches!(q.clash, Clash::NoBin);
            let own = match goes || to.parent() == q.from.parent() {
                true => to,
                false => &q.from,
            };
            let bin = matches!(q.clash, Clash::EmptyBin(..));
            let name = match q.clash {
                Clash::EmptyBin(..) => said_as::BIN.into(),
                Clash::Asks(count) if count > 1 => ::files::words::items(count as usize),
                _ => said_as::name(own),
            };
            // A short name, or other letters: the person has to know which
            // file that is.
            let other = there.filter(|t| **t != name).map(String::as_str);
            let mut acts: Vec<_> = q
                .answers
                .iter()
                // About the bin that is what Cancel says.
                .filter(|a| !bin || **a != Answer::Skip)
                .map(|a| {
                    (
                        Act::Pick(pick(*a)),
                        said_as::answer(&q.clash, *a).to_owned(),
                    )
                })
                .collect();
            let who = moving.who.get(&(found.number, q.id));
            acts.extend(who.and_then(|w| go_to(w)));
            Row {
                id: q.id,
                more: said_as::asks(q, other),
                name,
                acts: kinds.of(acts),
                two: found.two.get(&q.id).copied(),
            }
        };
        let say = Sayings {
            number: found.number,
            title: said_as::title(&all),
            rows: all.iter().map(row).collect(),
            list: found.list,
            paths: found.paths,
            asks: true,
            begun: job.begun,
            steps: vec![],
        };
        self.say(i, say)
    }
    pub(super) fn say(&mut self, i: usize, say: Sayings) {
        let w = &mut self.windows[i];
        w.files.now = now();
        w.files.say(say);
        w.dirty = true;
        let hwnd = w.hwnd;
        self.serve(hwnd)
    }
    /// Show what a job has not done, and why.
    pub(super) fn open_told(&mut self, number: u128, hwnd: HWND) {
        let Some(i) = self.at(hwnd) else { return };
        let Some(moving) = &self.moving else { return };
        let (Some(job), Some(mine)) = (moving.jobs.board.job(number), moving.mine.get(&number))
        else {
            return;
        };
        let can_ask = mine.ask.is_some();
        let mut kinds = Kinds::default();
        let mut again = 0;
        let rows: Vec<Row> = troubles(job)
            .into_iter()
            .filter(|t| !mine.handled.contains(&t.id))
            .map(|t| {
                let mut acts: Vec<_> = go_to(&holders(t.why)).into_iter().collect();
                let gone = mine.taken || mine.gone.contains(&t.id);
                if can_ask && !gone && t.why.is_some_and(may_go_on) {
                    again += 1;
                    acts.push((Act::Step(Step::Again), said_as::AGAIN.into()))
                }
                Row {
                    id: t.id,
                    name: said_as::name(t.path),
                    more: match gone {
                        true => said_as::TAKEN_ONE.into(),
                        false => t.said,
                    },
                    acts: kinds.of(acts),
                    two: None,
                }
            })
            .collect();
        if rows.is_empty() {
            return self.put_away(number);
        }
        let all = (again > 1).then(|| (Step::Again, said_as::AGAIN_ALL.to_owned()));
        let other = in_the_way(job, &moving.jobs.board);
        let other = other.map(|_| (Step::Other, said_as::OTHER.to_owned()));
        let say = Sayings {
            number,
            title: said_as::over(job),
            rows,
            asks: false,
            begun: true,
            steps: other.into_iter().chain(all).collect(),
            ..Default::default()
        };
        self.say(i, say)
    }
    /// A row of the sheet was dealt with. The others stay.
    pub(super) fn is_handled(&mut self, hwnd: HWND, number: u128, id: u32) {
        let mine = self.moving.as_mut().and_then(|m| m.mine.get_mut(&number));
        if let Some(mine) = mine {
            mine.handled.insert(id);
            self.open_told(number, hwnd)
        }
    }
    /// The worker says who has a file open.
    pub(super) fn know_holders(&mut self, asked: u128, who: Vec<(u32, String)>) {
        let Some(moving) = &mut self.moving else {
            return;
        };
        let Some(of) = moving.asked_who.remove(&asked) else {
            return;
        };
        let news = !who.is_empty();
        moving.who.insert(of, who);
        let shows = |w: &Win| w.files.ledger().is_some_and(|l| l.say.number == of.0);
        let shown = self.windows.iter().find(|w| shows(w)).map(|w| w.hwnd);
        if let Some(hwnd) = shown.filter(|_| news) {
            self.open_asks(of.0, hwnd)
        }
    }
}
