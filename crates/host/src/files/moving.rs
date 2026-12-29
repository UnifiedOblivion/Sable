//! Files that are changed from a window of Files. What a menu, a key or a drop
//! wants done is asked of the one worker, through [`jobs`], and what comes of
//! it goes back to the window that asked: the new files are chosen there, and
//! the line at its foot says how far it is.
//!
//! No file is changed here, and none is looked at on this thread.
use super::*;
use crate::files::jobs::{
    self, words as said_as, Answer, Ask, Clash, Ear, End, Ended, Job, JobId, Jobs, Kind, Name,
    Note, Over, Question, Report, Said, State, Trouble,
};
use ::files::{
    ledger::Pick,
    menu::{Can, Change, Refusal},
    Step,
};
use platform_win::listing::Binned;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::{OsStr, OsString},
};

mod along;
mod asks;
pub mod clip;
pub mod drag;
mod drops;
mod front;
mod line;
mod so;
mod spool;
mod takes;
#[cfg(test)]
mod tests;
mod theirs;
mod told;
mod ways;
pub use along::Ways;
pub use asks::Found;
use spool::Spool;
pub use theirs::Seen;

/// So many jobs that are done are known by their files, so that a step back
/// can choose what it brought. A larger one is taken back all the same.
const DID: usize = 20;
const NAMED: usize = 5000;
/// What came up this soon after it was asked for comes up over whatever was
/// done since.
const SOON: f64 = 1.5;

/// The changes that are under way, for all windows.
pub struct Moving {
    pub jobs: Jobs,
    /// Hears when a worker starts for somebody else.
    _ear: Option<Ear>,
    mine: HashMap<u128, Mine>,
    /// Steps back and forward that have no number yet.
    steps: VecDeque<By>,
    did: VecDeque<(JobId, Did)>,
    /// Who holds a file: which question that was asked for, and the answers.
    asked_who: HashMap<u128, (u128, u32)>,
    who: HashMap<(u128, u32), Vec<(u32, String)>>,
    /// When the lines were last made.
    lined: f64,
    pub clip: clip::Clip,
    /// What other programs are asked for, and is not here yet.
    takes: Vec<takes::Take>,
    pub drags: drag::Drags,
    told: told::Told,
    /// Somebody wants to see this job before any other, until something new is
    /// done.
    first: Option<u128>,
    /// By window: which of those that wait to be read comes next.
    next: HashMap<isize, u128>,
}
/// Who asked for something: the window, and how much had been done there.
#[derive(Clone, Copy, Debug, Default)]
struct By {
    window: isize,
    acts: u64,
}
/// What a window knows of a job beside what the job says itself.
#[derive(Default)]
struct Mine {
    by: By,
    since: f64,
    /// When it had its last word.
    over: Option<f64>,
    /// The request whose "Show that job" button led here.
    return_to: Option<u128>,
    /// To ask for once more what was not done.
    ask: Option<Ask>,
    /// The number the window knows new names by.
    rename: Option<u64>,
    /// What it makes gets its name from the user.
    new: bool,
    /// How it is answered without asking anybody.
    own: Own,
    /// Its questions were shown, or are waiting at the foot.
    shown: bool,
    /// What of its trouble was dealt with, by the place in its list.
    handled: HashSet<u32>,
    /// Its files were cut, and the clipboard had this number then.
    cut: Option<u32>,
    /// Its files lie in the spool.
    spooled: bool,
    /// They are shortcuts of ours.
    links: bool,
    /// They come out of the bin: where each lies there, and where it was.
    binned: Vec<Binned>,
    /// Another program has let them go here, and keeps them until this goes.
    kept: Option<Arc<drops::Kept>>,
    /// They are those of another program, which may have removed them once it
    /// had its answer.
    brought: bool,
    /// It has: none of those that are still needed is there. And which of its
    /// list are not.
    taken: bool,
    gone: HashSet<u32>,
    looks: Option<theirs::Looks>,
}
impl Mine {
    /// The program that has its files need not keep them any longer.
    fn let_go(&mut self, well: bool) {
        if let Some(kept) = self.kept.take().filter(|_| !well) {
            kept.failed();
            self.looks = Some(theirs::Looks::from(now()))
        }
    }
}
/// Questions that were answered before they came.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Own {
    #[default]
    None,
    /// It was pressed for twice.
    Forever,
    /// A new name was looked at before. Where it is taken by now, the file
    /// keeps its own, and the box says so.
    Name,
    /// What has the name stays, and this one gets a number.
    Both,
}
impl Own {
    fn answer(self, clash: &Clash) -> Option<Answer> {
        match (self, clash) {
            (Self::Forever, Clash::Forever) => Some(Answer::Yes),
            (Self::Name, Clash::Taken(..) | Clash::Twin) => Some(Answer::Skip),
            (Self::Both, Clash::Taken(..) | Clash::Twin) => Some(Answer::Both),
            _ => None,
        }
    }
}
/// The files of a job that is done: where they were, and where they are.
#[derive(Clone, Debug, Default, PartialEq)]
struct Did {
    was: Vec<PathBuf>,
    came: Vec<PathBuf>,
    /// They are still where they were as well.
    stays: bool,
    /// It was taken back, and whoever stood in one of them has gone back too.
    undone: bool,
}

/// The files of each folder.
fn by_folder(all: &[PathBuf]) -> Vec<(PathBuf, Vec<OsString>)> {
    let mut out: Vec<(PathBuf, Vec<OsString>)> = vec![];
    for path in all {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            continue;
        };
        match out.iter_mut().find(|f| f.0 == folder) {
            Some(f) => f.1.push(name.into()),
            None => out.push((folder.into(), vec![name.into()])),
        }
    }
    out
}
/// What a report says beside "done", by file.
type Rest<'a> = HashMap<Vec<u16>, &'a Ended>;
fn rest(report: &Report) -> Rest<'_> {
    report.rest.iter().map(|(p, e)| (jobs::key(p), e)).collect()
}
impl Did {
    /// The places files have left, and those they are at now.
    fn moved(&self, back: bool) -> (&[PathBuf], &[PathBuf]) {
        match back {
            true => (&self.came, &self.was),
            // What was copied is still where it was.
            false if self.stays => (&[], &self.came),
            false => (&self.was, &self.came),
        }
    }
    fn of(ask: &Ask, report: &Report, binned: &[Binned]) -> Self {
        let rest = rest(report);
        // The name a file has now, or none where nothing was done with it.
        let name = |from: &Path, name: OsString| {
            let Some(e) = (!rest.is_empty())
                .then(|| rest.get(&jobs::key(from)))
                .flatten()
            else {
                return Some(name);
            };
            let named = e.notes.iter().find_map(|n| match n {
                Note::Named(name) => Some(name.os()),
                _ => None,
            });
            (e.end == End::Done).then(|| named.unwrap_or(name))
        };
        let own = |from: &Path| from.file_name().map(OsString::from);
        let mut did = Self {
            stays: matches!(ask, Ask::Copy(..)),
            ..Default::default()
        };
        let mut add = |from: &Path, to: Option<PathBuf>| {
            did.was.push(from.into());
            did.came.extend(to)
        };
        match ask {
            Ask::Copy(from, to, _) | Ask::Move(from, to) => {
                for from in from {
                    if let Some(name) = own(from).and_then(|n| name(from, n)) {
                        add(from, Some(to.join(name)))
                    }
                }
            }
            Ask::Rename(pairs) => {
                for (from, new) in pairs {
                    if let Some(name) = name(from, new.os()) {
                        add(from, Some(from.with_file_name(name)))
                    }
                }
            }
            // There is only one, and it is told by the name it has got.
            Ask::NewFolder(at, new) => {
                let told = report.rest.first().map(|r| r.0.as_path());
                let made = at.join(new.os());
                if let Some(name) = name(told.unwrap_or(&made), new.os()) {
                    did.came.push(at.join(name))
                }
            }
            Ask::Recycle(what) | Ask::Delete(what) => {
                for from in what {
                    if name(from, OsString::new()).is_some() {
                        add(from, None)
                    }
                }
            }
            // What was not done is told by either place, and what has another
            // name now by that one.
            Ask::Restore(_) => {
                let is_named = |e: &Ended| e.notes.iter().any(|n| matches!(n, Note::Named(_)));
                let mut named: Vec<&Path> = report
                    .rest
                    .iter()
                    .filter(|(_, e)| e.end == End::Done && is_named(e))
                    .map(|(path, _)| path.as_path())
                    .collect();
                // Where the old folder is a link by now, it is known by its
                // name alone.
                let elsewhere = |n: &Note| match n {
                    Note::Elsewhere(at) => Some(at.clone()),
                    _ => None,
                };
                let notes = report.rest.iter().flat_map(|r| &r.1.notes);
                let mut elsewhere: Vec<PathBuf> = notes.filter_map(elsewhere).collect();
                for b in binned {
                    let Some(old) = own(&b.from) else { continue };
                    let done = |at: &Path| name(at, old.clone()).is_some();
                    if !done(&b.place) || !done(&b.from) {
                        continue;
                    }
                    let is_it = |at: &PathBuf| {
                        let plain = at.with_file_name(&old);
                        *at == plain || is_numbered(&plain, at)
                    };
                    let new = named.iter().position(|new| is_numbered(&b.from, new));
                    let came = if let Some(i) = new {
                        named.remove(i).into()
                    } else if let Some(i) = elsewhere.iter().position(is_it) {
                        elsewhere.remove(i)
                    } else {
                        b.from.clone()
                    };
                    add(&in_bin(Some(&old)), Some(came))
                }
            }
            Ask::EmptyBin(_) => add(&in_bin(Some("*".as_ref())), None),
        }
        did
    }
}
/// The second one is the first with a number, because its name was taken.
fn is_numbered(old: &Path, new: &Path) -> bool {
    let (Some(name), Some(other)) = (Name::of(old), Name::of(new)) else {
        return false;
    };
    let is = |n| [false, true].iter().any(|dir| name.again(n, *dir) == other);
    old.parent().map(jobs::key) == new.parent().map(jobs::key) && (2..100).any(is)
}
/// The place that shows the bins of all drives has files by their old names.
fn in_bin(name: Option<&OsStr>) -> PathBuf {
    Place::Bin.path().join(name.unwrap_or_default())
}
fn refusal(why: &Trouble) -> Refusal {
    match why {
        Trouble::Taken => Refusal::Taken,
        Trouble::Busy(_) => Refusal::Busy,
        Trouble::Denied | Trouble::Never => Refusal::Denied,
        Trouble::Missing | Trouble::Gone | Trouble::Changed => Refusal::Missing,
        Trouble::BadName | Trouble::Name => Refusal::Name,
        _ => Refusal::Other,
    }
}
/// The files a job was to do something with, and that are there no more.
fn missing(over: &Over) -> Vec<PathBuf> {
    let left = |e: &Ended| matches!(e.end, End::Failed(Trouble::Missing));
    match over {
        Over::Done(report) => {
            let all = report.rest.iter().filter(|r| left(&r.1));
            all.map(|r| r.0.clone()).collect()
        }
        Over::Refused(why) => {
            let all = why.iter().filter(|w| matches!(w.1, Trouble::Missing));
            all.map(|w| w.0.clone()).collect()
        }
        Over::Dropped | Over::Nobody(_) => vec![],
    }
}
/// The files that have not got the names they were given.
fn not_renamed(pairs: &[(PathBuf, Name)], over: &Over) -> Vec<(PathBuf, Refusal)> {
    let all = |why| pairs.iter().map(|p| (p.0.clone(), why)).collect();
    let report = match over {
        Over::Done(report) => report,
        Over::Refused(why) => {
            return all(why.first().map_or(Refusal::Other, |w| refusal(&w.1)));
        }
        Over::Dropped | Over::Nobody(_) => return all(Refusal::Other),
    };
    let rest = rest(report);
    let lost = |p: &(PathBuf, Name)| {
        let why = match &rest.get(&jobs::key(&p.0))?.end {
            End::Done | End::Nothing => return None,
            // That is what a name that was taken is answered with.
            End::Skipped => Refusal::Taken,
            End::Cancelled => Refusal::Other,
            End::Failed(why) => refusal(why),
        };
        Some((p.0.clone(), why))
    };
    pairs.iter().filter_map(lost).collect()
}
fn answer(pick: Pick) -> Answer {
    match pick {
        Pick::Both => Answer::Both,
        Pick::Replace => Answer::Replace,
        Pick::Skip => Answer::Skip,
        Pick::Yes => Answer::Yes,
        Pick::Again => Answer::Again,
    }
}

impl Moving {
    pub fn new(jobs: Jobs, ear: Option<Ear>, post: Post) -> Self {
        Self {
            jobs,
            _ear: ear,
            mine: HashMap::new(),
            steps: VecDeque::new(),
            did: VecDeque::new(),
            asked_who: HashMap::new(),
            who: HashMap::new(),
            lined: 0.,
            clip: clip::Clip::new(post),
            takes: vec![],
            drags: Default::default(),
            told: Default::default(),
            first: None,
            next: HashMap::new(),
        }
    }
    /// Nothing that only this process knows of is still to be done.
    pub fn may_go(&self) -> bool {
        let open = |j: &Job| j.own && !j.begun && !j.is_over();
        let waits = self.takes.iter().any(|t| !t.is_lost()) || self.drags.is_busy();
        // Another program keeps files for as long as we do not say otherwise.
        let kept = self.mine.values().any(|m| m.kept.is_some());
        !waits && !kept && !self.jobs.board.jobs.iter().any(open)
    }
    fn begin(&mut self, ask: Ask, mine: Mine) -> u128 {
        let number = self.jobs.ask(ask.clone());
        if let Some(b) = mine.binned.first() {
            self.jobs.board.is_about(number, b.from.clone())
        }
        if mine.links {
            self.jobs.board.has_links(number)
        }
        self.first = None;
        let mine = Mine {
            ask: Some(ask),
            brought: mine.brought || mine.kept.is_some(),
            ..mine
        };
        self.mine.insert(number, mine);
        number
    }
    /// It was dealt with, and leaves the board.
    fn forget(&mut self, number: u128) {
        self.jobs.seen(number);
        self.mine.remove(&number);
        self.who.retain(|k, _| k.0 != number)
    }
    /// What was asked for is known by its files for a while.
    fn remember(&mut self, id: JobId, did: Did) {
        if did.was.len().max(did.came.len()) <= NAMED {
            self.did.push_back((id, did));
            if self.did.len() > DID {
                self.did.pop_front();
            }
        }
    }
    /// The answers to all that a job asks, where nobody has to be asked.
    fn own_answers(&self, number: u128, all: &[Question]) -> Vec<(u32, Answer)> {
        let own = self.mine.get(&number).map_or(Own::None, |m| m.own);
        let may = |q: &Question| own.answer(&q.clash).filter(|a| q.answers.contains(a));
        all.iter().filter_map(|q| Some((q.id, may(q)?))).collect()
    }
}

impl Manager {
    /// Have the changes made by the worker of this Sable.
    pub fn join_moving(&mut self, data: &Path) {
        let (post, joins) = (self.post.clone(), self.post.clone());
        let jobs = Jobs::of_sable(data, move || post.send(News::Jobs));
        let ear = said(Ear::new(move || joins.send(News::Worker)));
        jobs.look();
        let home = jobs.home().to_owned();
        work::away("spool", move || Spool::beside(&home).clean(&home));
        self.moving = Some(Moving::new(jobs, ear, self.post.clone()))
    }
    /// What a window can offer now.
    pub fn can(&self) -> Can {
        let can = self.menus.can();
        if self.moving.is_none() {
            return can;
        }
        Can {
            copy: true,
            change: true,
            rename: true,
            paste: Self::can_paste(),
            bin: true,
            ..can
        }
    }
    fn by(&self, hwnd: HWND) -> By {
        let acts = self.at(hwnd).map(|i| self.windows[i].files.acts());
        By {
            window: hwnd.0 as isize,
            acts: acts.unwrap_or(0),
        }
    }
    /// Ask for a change on behalf of a window.
    fn begin(&mut self, by: By, ask: Ask, mine: Mine) {
        let mine = Mine {
            by,
            since: now(),
            ..mine
        };
        if let Some(moving) = &mut self.moving {
            moving.begin(ask, mine);
        }
    }
    /// What a menu or a key wants done with files.
    pub fn change(&mut self, hwnd: HWND, what: Change) {
        if self.moving.is_none() {
            return self.menus.hands.change(hwnd, what);
        }
        let by = self.by(hwnd);
        let own = |own| Mine {
            own,
            ..Default::default()
        };
        match what {
            Change::Cut(files) => self.give(hwnd, files, true),
            Change::Copy(files) => self.give(hwnd, files, false),
            Change::Paste(to) => self.paste(hwnd, to),
            Change::Rename(number, names) => self.give_names(by, number, names),
            Change::Recycle(files) => self.remove(by, Ask::Recycle(files), Mine::default()),
            Change::Delete(files) => self.remove(by, Ask::Delete(files), own(Own::Forever)),
            Change::NewFolder(at) => {
                let name = Name::text(said_as::NEW_FOLDER).expect("a name of our own");
                let mine = Mine {
                    new: true,
                    ..Default::default()
                };
                self.begin(by, Ask::NewFolder(at, name), mine)
            }
            Change::Restore(binned) => self.restore(by, binned),
            // It asks before anything goes.
            Change::EmptyBin => self.begin(by, Ask::EmptyBin(None), Mine::default()),
        }
    }
    fn remove(&mut self, by: By, ask: Ask, mine: Mine) {
        if self.moving.as_ref().is_some_and(|m| !m.goes_already(&ask)) {
            self.begin(by, ask, mine)
        }
    }
    /// Out of the bin, each to where it was.
    fn restore(&mut self, by: By, binned: Vec<Binned>) {
        let places = binned.iter().map(|b| b.place.clone()).collect();
        let mine = Mine {
            binned,
            ..Default::default()
        };
        self.begin(by, Ask::Restore(places), mine)
    }
    fn give_names(&mut self, by: By, number: u64, names: Vec<(PathBuf, String)>) {
        let mut refused = vec![];
        let mut pairs = vec![];
        for (from, new) in names {
            match Name::text(&new) {
                Ok(name) => pairs.push((from, name)),
                Err(_) => refused.push((from, Refusal::Name)),
            }
        }
        if !refused.is_empty() {
            // All of them or none: a chain of names would break.
            let rest = pairs.into_iter().map(|p| (p.0, Refusal::Other));
            refused.extend(rest);
            return self.post.send(News::Renamed(number, refused));
        }
        let mine = Mine {
            rename: Some(number),
            own: Own::Name,
            ..Default::default()
        };
        self.begin(by, Ask::Rename(pairs), mine)
    }
    /// One change back, or forward again.
    pub fn step(&mut self, hwnd: HWND, redo: bool) {
        let by = self.by(hwnd);
        let Some(moving) = &mut self.moving else {
            return;
        };
        if moving.jobs.step(redo) {
            moving.first = None;
            moving.steps.push_back(by)
        } else {
            self.note(hwnd, said_as::BUSY.into())
        }
    }
    /// One line at the foot, until the next thing is done.
    pub fn note(&mut self, hwnd: HWND, text: String) {
        if let Some(i) = self.at(hwnd) {
            self.windows[i].files.note = Some(text);
            self.windows[i].dirty = true
        }
    }

    /// The worker has said something.
    pub fn take_jobs(&mut self) {
        let Some(moving) = &mut self.moving else {
            return;
        };
        for said in moving.jobs.take_up(now()) {
            self.hear_job(said)
        }
        self.show_asks();
        self.line_up(true);
        self.serve_all()
    }
    fn hear_job(&mut self, said: Said) {
        match said {
            Said::Job(number) => self.job_is(number),
            Said::Over(number) => self.job_over(number),
            Said::Turns => self.know_turns(),
            Said::NoTurn { redo } => {
                let by = self.moving.as_mut().map(|m| std::mem::take(&mut m.steps));
                let text = match redo {
                    true => said_as::NO_REDO,
                    false => said_as::NO_UNDO,
                };
                if let Some(by) = by.and_then(|mut by| by.pop_front()) {
                    self.note(HWND(by.window as _), text.into())
                }
            }
            Said::Holders(number, who) => self.know_holders(number, who.unwrap_or_default()),
            // Nobody has asked for these here.
            Said::OnDrive(..) => {}
            Said::Lost(files) => self.are_lost(files),
            Said::Strange(count) => self.are_strange(count),
            Said::Drives { known } => self.drives_known(known),
            // Their lines are made anew after this.
            Said::Leaving => {}
        }
    }
    /// See that a job is known here, whoever asked for it.
    fn know(&mut self, number: u128) -> Option<&mut Mine> {
        let moving = self.moving.as_mut()?;
        let job = moving.jobs.board.job(number)?;
        let turned = job.own && matches!(job.kind, Some(Kind::Undo | Kind::Redo));
        if !moving.mine.contains_key(&number) {
            let by = turned.then(|| moving.steps.pop_front()).flatten();
            let mine = Mine {
                by: by.unwrap_or_default(),
                since: now(),
                ..Default::default()
            };
            moving.mine.insert(number, mine);
        }
        moving.mine.get_mut(&number)
    }
    /// A job looks different.
    fn job_is(&mut self, number: u128) {
        self.know(number);
        self.free_programs();
        let Some(moving) = &mut self.moving else {
            return;
        };
        let Some(job) = moving.jobs.board.job(number) else {
            return;
        };
        let all = job.questions().to_vec();
        if all.is_empty() {
            for w in &mut self.windows {
                w.files.now = now();
                w.dirty |= w.files.unsay_asked(number)
            }
            return;
        }
        let own = moving.own_answers(number, &all);
        if own.len() == all.len() {
            moving.jobs.answer(number, own)
        } else if let Some(mine) = moving.mine.get_mut(&number) {
            mine.shown = false
        }
    }
    /// A job has had its last word.
    fn job_over(&mut self, number: u128) {
        self.know(number);
        for w in &mut self.windows {
            w.files.now = now();
            w.dirty |= w.files.unsay_asked(number)
        }
        let Some(moving) = &mut self.moving else {
            return;
        };
        // A single one has its box, which says why. Of many the line says it.
        let mine = moving.mine.get(&number);
        let boxed = mine.is_some_and(|m| {
            let one = matches!(&m.ask, Some(Ask::Rename(pairs)) if pairs.len() == 1);
            one && m.rename.is_some()
        });
        if !boxed && mine.is_some_and(|m| m.own == Own::Name) {
            // Nobody has left these out: that is how a name that was taken
            // meanwhile is answered here.
            moving.jobs.correct(number, |report| {
                let mut all = report.rest.iter_mut().map(|r| &mut r.1);
                all.by_ref()
                    .filter(|e| e.end == End::Skipped)
                    .for_each(|e| e.end = End::Failed(Trouble::Taken))
            })
        }
        if moving.went_before(number) {
            return moving.forget(number);
        }
        let (Some(job), Some(mine)) = (moving.jobs.board.job(number), moving.mine.get_mut(&number))
        else {
            return;
        };
        mine.over = Some(now());
        let State::Over(over) = &job.state else {
            return;
        };
        // Somebody may have called it off, or left files out.
        let is_whole = |over: &Over| match over {
            Over::Done(report) => report.rest.iter().all(|r| r.1.well()),
            _ => false,
        };
        mine.let_go(is_whole(over));
        let (by, new, rename) = (mine.by, mine.new, mine.rename);
        let refused = matches!(over, Over::Refused(_) | Over::Nobody(_));
        let cut = mine.cut.take();
        // What can still be tried again stays there.
        let spooled = mine.ask.clone().filter(|_| mine.spooled && !refused);
        let names = match (&mine.ask, rename) {
            (Some(Ask::Rename(pairs)), Some(n)) => Some((n, not_renamed(pairs, over))),
            _ => None,
        };
        let missing = missing(over);
        let left = names.as_ref().is_some_and(|n| !n.1.is_empty());
        let (kind, trouble) = (job.kind, job.has_trouble() || left);
        if moving.first == Some(number) {
            // Wait for the blocker to finish before offering Retry. A warning
            // from cancelling it stays on the board, reachable through More.
            if let Some(waiting) = mine
                .return_to
                .take()
                .filter(|n| moving.jobs.board.job(*n).is_some())
            {
                moving.first = Some(waiting)
            } else if !trouble {
                moving.first = None
            }
        }
        let (mut settled, mut led, mut after_all) = (None, None, vec![]);
        if let Over::Done(report) = over {
            let turned = matches!(kind, Some(Kind::Undo | Kind::Redo));
            if turned {
                let of = job.about.of;
                let back = kind == Some(Kind::Undo);
                let known = moving.did.iter_mut().find(|d| Some(d.0) == of);
                settled = known.map(|(_, did)| {
                    did.undone = back;
                    (did.clone(), back)
                })
            } else if let Some(ask) = job.moved_one() {
                let (id, did) = (report.id, Did::of(&ask, report, &[]));
                led = Some(did.clone());
                moving.remember(id, did)
            } else if let Some(ask) = &mine.ask {
                let (id, did) = (report.id, Did::of(ask, report, &mine.binned));
                after_all = moving.has_worked(number, &did);
                settled = Some((did.clone(), false));
                moving.remember(id, did)
            }
        }
        // Whoever gave a name or made a folder sees it there. Nothing has to
        // be said about it.
        let plain = matches!(kind, Some(Kind::Rename | Kind::NewFolder));
        if boxed || plain && !trouble {
            moving.forget(number)
        }
        after_all.into_iter().for_each(|n| self.put_away(n));
        if !missing.is_empty() {
            // The line says so. A list of what was found learns it only here.
            for w in &mut self.windows {
                w.files.settled(&missing, &[], None)
            }
        }
        if let Some((n, refused)) = names {
            self.post.send(match boxed {
                true => News::Renamed(n, refused),
                false => News::NamesBack(n, refused),
            })
        }
        self.settle_take(cut, spooled, settled.as_ref().map(|s| &s.0));
        if let Some((did, back)) = settled {
            self.settle(by, &did, back, new);
            self.take_along(&did, back)
        }
        if let Some(did) = led {
            self.tell_found(&did, false, None);
            self.take_along(&did, false)
        }
    }
    /// Choose what a job has brought, and read the folders it was about.
    fn settle(&mut self, by: By, did: &Did, back: bool, new: bool) {
        self.tell_found(did, back, Some(by));
        let (gone, here) = did.moved(back);
        let (gone, here) = (by_folder(gone), by_folder(here));
        for (folder, _) in gone.iter().chain(&here) {
            self.is_new(folder)
        }
        if let Some(i) = self.at(HWND(by.window as _)) {
            let f = &mut self.windows[i].files;
            for (folder, _) in &gone {
                f.taken(folder, by.acts)
            }
            for (folder, names) in here {
                f.brought(&folder, names, by.acts, new)
            }
            self.windows[i].dirty = true
        }
        self.look_again()
    }
    /// What a search has found is watched by nobody, wherever it is shown. It
    /// hears of the files themselves, each by its whole path.
    fn tell_found(&mut self, did: &Did, back: bool, by: Option<By>) {
        let (gone, here) = did.moved(back);
        for w in &mut self.windows {
            let own = by.filter(|by| HWND(by.window as _) == w.hwnd);
            w.files.now = now();
            w.files.settled(gone, here, own.map(|by| by.acts));
            w.dirty = true
        }
    }
    /// What a step back is about, for the menus.
    fn know_turns(&mut self) {
        let Some(moving) = &self.moving else { return };
        let board = &moving.jobs.board;
        let named = |redo| board.turn(redo).as_ref().map(said_as::turn);
        let turns = Some([named(false), named(true)]);
        for w in &mut self.windows {
            w.files.turns = turns.clone()
        }
        for number in board.turned_since() {
            self.put_away(number)
        }
        self.turned_elsewhere();
        self.line_up(true)
    }

    /// Something was pressed in the line about a job, or below its sheet.
    pub fn step_of_job(&mut self, hwnd: HWND, number: u128, step: Step) {
        if step == Step::More {
            if let Some(moving) = &mut self.moving {
                let next = moving.next.get(&(hwnd.0 as isize)).copied();
                moving.first = next.or(moving.first)
            }
            return self.line_up(true);
        }
        if self.step_of_take(number) || self.step_of_told(hwnd, number, step) {
            return;
        }
        let by = self.by(hwnd);
        let Some(moving) = &mut self.moving else {
            return;
        };
        match step {
            Step::Cancel => {
                moving.jobs.cancel(number);
                self.free_programs()
            }
            Step::Turn => {
                let board = &moving.jobs.board;
                let turn = board.job(number).and_then(|j| board.turn_of(j));
                if let Some(turn) = turn {
                    let new = moving.jobs.turn(&turn);
                    let mine = Mine {
                        by,
                        since: now(),
                        ..Default::default()
                    };
                    moving.first = None;
                    moving.mine.insert(new, mine);
                    moving.forget(number)
                }
            }
            Step::Decide => return self.open_asks(number, hwnd),
            Step::See => {
                let then = theirs::Then::Tell(hwnd.0 as isize);
                return self.look_first(number, then);
            }
            Step::Again => self.again(by, number, None),
            Step::Holder(i) => self.go_to_holder(hwnd, number, None, i),
            Step::Close => self.put_away(number),
            Step::Other => {
                let job = moving.jobs.board.job(number);
                let other = job.and_then(|j| asks::in_the_way(j, &moving.jobs.board));
                moving.first = other.map(|j| j.number);
                if let Some(mine) = moving.first.and_then(|n| moving.mine.get_mut(&n)) {
                    mine.return_to = Some(number);
                }
                for w in &mut self.windows {
                    w.files.unsay(Some(number));
                    w.dirty = true
                }
            }
            Step::Way => self.go_on(hwnd, number),
            Step::More => {}
        }
        self.line_up(true)
    }
    /// The same about one row of a sheet.
    pub fn step_of_row(&mut self, hwnd: HWND, number: u128, id: u32, step: Step) {
        if self.row_of_told(hwnd, number, id) {
            return;
        }
        match step {
            Step::Holder(i) => self.go_to_holder(hwnd, number, Some(id), i),
            Step::Again => {
                let by = self.by(hwnd);
                self.again(by, number, Some(id))
            }
            _ => {}
        }
    }
    pub fn answered(&mut self, hwnd: HWND, number: u128, picks: Vec<(u32, Pick)>) {
        if self.drives_are_said(hwnd, number, &picks) {
            return;
        }
        let by = self.by(hwnd);
        let Some(moving) = &mut self.moving else {
            return;
        };
        if let Some(mine) = moving.mine.get_mut(&number) {
            // The answers are the last that was done about it.
            mine.by = by
        }
        let Some(job) = moving.jobs.board.job(number) else {
            return;
        };
        let all = job.questions().to_vec();
        let mut answers = moving.own_answers(number, &all);
        let picks = picks.into_iter().map(|(id, pick)| (id, answer(pick)));
        // A yes counts for the question that was shown, and no other.
        let known = |a: &(u32, Answer)| {
            let mut asked = all.iter().filter(|q| q.id == a.0);
            asked.any(|q| q.answers.contains(&a.1))
        };
        answers.extend(picks.filter(known));
        moving.jobs.answer(number, answers);
        self.line_up(true)
    }
    /// It was read, and goes.
    fn put_away(&mut self, number: u128) {
        for w in &mut self.windows {
            w.files.now = now();
            w.files.unsay(Some(number));
            w.dirty = true
        }
        if let Some(moving) = &mut self.moving {
            moving.forget(number)
        }
    }
    /// Ask once more for what was not done: all of it, or one file of the
    /// list.
    fn try_again(&mut self, by: By, number: u128, one: Option<u32>) {
        let Some(moving) = &self.moving else { return };
        let (Some(job), Some(mine)) = (moving.jobs.board.job(number), moving.mine.get(&number))
        else {
            return;
        };
        let Some(ask) = &mine.ask else { return };
        let (own, brought, links) = (mine.own, mine.brought, mine.links);
        // Where nothing at all was done, all of it is asked for again.
        let nothing = matches!(job.state, State::Over(Over::Refused(_) | Over::Nobody(_)));
        let binned = &mine.binned;
        if nothing {
            let (ask, new) = (ask.clone(), mine.new);
            let mine = Mine {
                own,
                new,
                brought,
                links,
                binned: binned.clone(),
                ..Default::default()
            };
            return self.begin(by, ask, mine);
        }
        let left: Vec<PathBuf> = asks::troubles(job)
            .into_iter()
            .filter(|t| one.map_or(!mine.handled.contains(&t.id), |id| t.id == id))
            .filter(|t| t.why.is_some_and(asks::may_go_on))
            .map(|t| t.path.to_owned())
            .collect();
        if !binned.is_empty() {
            let left: HashSet<_> = left.iter().map(|p| jobs::key(p)).collect();
            let is = |p: &PathBuf| left.contains(&jobs::key(p));
            let left = binned.iter().filter(|b| is(&b.from) || is(&b.place));
            let left: Vec<Binned> = left.cloned().collect();
            if !left.is_empty() {
                self.restore(by, left)
            }
            return;
        }
        for ask in once_more(ask, &left) {
            let mine = Mine {
                own,
                brought,
                links,
                ..Default::default()
            };
            self.begin(by, ask, mine)
        }
    }
    /// A window is gone. What it was asked and has not answered comes back in
    /// the next one.
    pub fn window_went(&mut self, hwnd: HWND) {
        if let Some(moving) = &mut self.moving {
            let mine = moving.mine.values_mut();
            for m in mine.filter(|m| m.by.window == hwnd.0 as isize) {
                (m.by, m.shown) = (By::default(), false)
            }
            if self.windows.is_empty() {
                moving.clip.listen(false)
            }
        }
        self.free_programs()
    }
}
/// The same change for some of its files. What lay in a folder goes where that
/// folder went.
fn once_more(ask: &Ask, left: &[PathBuf]) -> Vec<Ask> {
    if left.is_empty() {
        return vec![];
    }
    let (from, to) = match ask {
        Ask::Copy(from, to, _) | Ask::Move(from, to) => (from, to),
        Ask::Recycle(_) => return vec![Ask::Recycle(left.into())],
        Ask::Delete(_) => return vec![Ask::Delete(left.into())],
        Ask::Rename(pairs) => {
            let left: HashSet<_> = left.iter().map(|p| jobs::key(p)).collect();
            let mut pairs = pairs.clone();
            pairs.retain(|p| left.contains(&jobs::key(&p.0)));
            let some = (!pairs.is_empty()).then_some(Ask::Rename(pairs));
            return some.into_iter().collect();
        }
        Ask::NewFolder(..) | Ask::Restore(_) | Ask::EmptyBin(_) => return vec![ask.clone()],
    };
    let roots: Vec<(Vec<u16>, &PathBuf)> = from.iter().map(|f| (jobs::key(f), f)).collect();
    let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = vec![];
    for path in left {
        // Up to the one that was named, and from there as deep again.
        let mut above = path.ancestors();
        let root = above.find(|a| {
            let key = jobs::key(a);
            roots.iter().any(|r| r.0 == key)
        });
        let deep = root
            .and_then(Path::parent)
            .and_then(|r| path.parent()?.strip_prefix(r).ok());
        let to = match deep {
            Some(deep) if !deep.as_os_str().is_empty() => to.join(deep),
            _ => to.clone(),
        };
        match groups.iter_mut().find(|g| g.0 == to) {
            Some(g) => g.1.push(path.clone()),
            None => groups.push((to, vec![path.clone()])),
        }
    }
    let ask = |(to, from)| match ask {
        Ask::Copy(_, _, both) => Ask::Copy(from, to, *both),
        _ => Ask::Move(from, to),
    };
    groups.into_iter().map(ask).collect()
}
