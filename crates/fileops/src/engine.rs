//! Planning, the journal and carrying out, together. One for each worker, and
//! one worker at a time: whoever makes an `Engine` holds the lock.
use crate::{
    guard::Will,
    job::*,
    journal::{both, written, Journal, KEPT},
    names::*,
    plan::*,
    prove,
    run::*,
    sys::*,
    taken::needed,
    talk::Report,
    undo,
    wire::wire,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

wire! {
/// A settled job, for a list of what can be taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub id: JobId,
    pub kind: Kind,
    pub time: u64,
    /// The first thing it was about, and how many there were.
    pub what: PathBuf,
    pub count: u32,
    /// It was taken back, so it can be done again.
    pub undone: bool,
    /// Whether `undo`, or `redo` when it was undone, may be tried. Whether it
    /// is possible is found out then.
    pub can: bool,
}
}

fn report(job: &Job) -> Option<Report> {
    let ends = job.settled.as_ref()?;
    // Nobody has asked for that folder, and it is not there.
    let none = |i: &Item, e: &Ended| i.act == Act::Folder && e.end == End::Nothing;
    let mut report = nothing_of(job.id, &job.plan);
    let (mut rest, mut folders) = (vec![], vec![]);
    for (item, end) in job.plan.items.iter().zip(ends) {
        if end.well() {
            report.done += 1;
            report.files += u32::from(!matches!(item.act, Act::Folder | Act::Empty))
        }
        if end.plain() || none(item, end) {
            continue;
        }
        if item.folder {
            folders.push(rest.len() as u32)
        }
        rest.push((item.path(&job.plan.folders), end.clone()))
    }
    let first = rest.len() as u32;
    folders.extend(report.folders.iter().map(|n| n + first));
    rest.append(&mut report.rest);
    Some(Report {
        rest,
        folders,
        ..report
    })
}
/// The report of a job of which nothing is done: all that did not even come
/// into the plan.
pub fn nothing_of(id: JobId, plan: &Plan) -> Report {
    Report {
        id,
        kind: plan.kind,
        done: 0,
        rest: plan.not.clone(),
        files: 0,
        folders: plan.not_folders.clone(),
    }
}

pub struct Engine {
    pub sys: Arc<dyn Sys>,
    journal: Mutex<Journal>,
    /// Jobs that wait for the user: what is known beyond the journal, and
    /// what was asked.
    waiting: Mutex<HashMap<JobId, (Sofar, Vec<Question>)>>,
    /// The same of jobs whose drive has trouble. All that was in hand came to
    /// its end, so whoever says "try again" goes on from there.
    paused: Mutex<HashMap<JobId, Sofar>>,
    /// Jobs whose files have left the bin, which nobody can take back any more,
    /// and the user has heard that. The step before them is the next one.
    spent: Mutex<HashSet<JobId>>,
}
impl Engine {
    pub fn open(sys: Arc<dyn Sys>, home: &Path) -> Res<Self> {
        let journal = Journal::open(sys.clone(), home)?;
        sys.never(journal.never.clone().unwrap_or_default());
        Ok(Self {
            sys,
            journal: Mutex::new(journal),
            waiting: Mutex::default(),
            paused: Mutex::default(),
            spent: Mutex::default(),
        })
    }
    /// Drives that the user has said must never be changed. Nothing when that
    /// list was lost: until it is set again, nothing at all is changed.
    pub fn never(&self) -> Option<Vec<VolumeId>> {
        self.journal.lock().unwrap().never.clone()
    }
    /// The whole list. It holds from the next folder that is opened, and on
    /// the disk when this returns. If it fails, the last one holds as well.
    pub fn set_never(&self, drives: Vec<VolumeId>) -> Res<()> {
        let mut journal = self.journal.lock().unwrap();
        let old = journal.never.clone().unwrap_or_default();
        self.sys.never(both(&old, &drives));
        journal.set_never(drives.clone())?;
        self.sys.never(drives);
        Ok(())
    }
    /// Look at everything. Changes nothing, and may take a while.
    pub fn plan(&self, number: u128, ask: &Ask) -> Draft {
        make(&*self.sys, number, ask)
    }
    /// The items of a plan that take away or give a name that an open job needs,
    /// also one that waits for its drive. [B34]
    fn needed(&self, draft: &mut Draft) -> Vec<(usize, Trouble)> {
        draft.name_folders();
        let journal = self.journal.lock().unwrap();
        let open = journal.open_jobs();
        let others = journal.jobs.iter().filter(|j| open.contains(&j.id));
        let all = needed(&draft.plan, others).into_iter();
        all.map(|(n, job)| (n, Trouble::InJob(job))).collect()
    }
    /// Write the plan down. From here on the job is looked after, whatever
    /// happens. What was asked for and is no item comes back in it at once.
    pub fn begin(&self, mut draft: Draft) -> Result<(JobId, Plan), Trouble> {
        if let Some(why) = draft.refused {
            return Err(why);
        }
        if self.never().is_none() {
            return Err(Trouble::Unconfirmed);
        }
        assert!(
            draft.questions.is_empty(),
            "a plan with open questions is not one yet"
        );
        let needed = self.needed(&mut draft);
        // Taken back is a job as a whole or not at all.
        if let (true, Some((_, why))) = (draft.plan.of.is_some(), needed.first()) {
            return Err(why.clone());
        }
        draft.leave_out_all(&*self.sys, needed);
        let (id, plan) = draft.ready();
        if !plan.items.is_empty() {
            self.journal
                .lock()
                .unwrap()
                .begin(id, &plan)
                .map_err(|f| Trouble::Journal(f.code))?;
        }
        Ok((id, plan))
    }
    /// Carry a job on from where it is. `resumed` when it was found in the
    /// journal and this process did not begin it.
    pub fn run(&self, id: JobId, watch: &dyn Watch, resumed: bool) -> Outcome {
        if self.never().is_none() {
            return Outcome::Halted(Trouble::Unconfirmed);
        }
        // "No flushed record, no step": its plan may not be on the disk yet.
        if let Err(f) = self.journal.lock().unwrap().whole_again() {
            return Outcome::Halted(Trouble::Journal(f.code));
        }
        // After a stop in the middle the disk has to be asked again. One that
        // was paused has not stopped in the middle of anything.
        let (sofar, resumed) = match self.paused.lock().unwrap().remove(&id) {
            Some(sofar) => (Some(sofar), false),
            None => {
                let waited = self.waiting.lock().unwrap().remove(&id);
                (waited.map(|w| w.0), resumed)
            }
        };
        let Some(run) = Run::new(&*self.sys, &self.journal, watch, id, sofar, resumed) else {
            // Nothing was left to do.
            return Outcome::Settled(vec![]);
        };
        let (outcome, sofar) = run.go();
        match (&outcome, sofar) {
            (Outcome::Waiting(questions), Some(sofar)) => {
                let it = (sofar, questions.clone());
                self.waiting.lock().unwrap().insert(id, it);
            }
            (Outcome::Halted(_), Some(sofar)) => {
                self.paused.lock().unwrap().insert(id, sofar);
            }
            _ => {}
        }
        if matches!(outcome, Outcome::Settled(_)) {
            // Room for the next ones. If it fails, the old one still holds.
            let _ = self.journal.lock().unwrap().tidy();
        }
        outcome
    }
    /// Take in answers to what `run` asked. Those that were not offered are
    /// left out. `run` goes on after this.
    pub fn answer(&self, id: JobId, answers: &[(u32, Answer)]) -> Result<(), Trouble> {
        self.take_in(id, answers, true)
    }
    /// The same for a user who has ended the job and said nothing to what was
    /// asked. They do not know of it, so the report says what came of it.
    pub fn answer_for_them(&self, id: JobId, answers: &[(u32, Answer)]) -> Result<(), Trouble> {
        self.take_in(id, answers, false)
    }
    fn take_in(&self, id: JobId, answers: &[(u32, Answer)], by_user: bool) -> Result<(), Trouble> {
        let (sofar, questions) = match self.waiting.lock().unwrap().get(&id) {
            Some(waits) => waits.clone(),
            None => return Ok(()),
        };
        let Some(job) = self.journal.lock().unwrap().job(id).cloned() else {
            return Ok(());
        };
        let mut changes = vec![];
        for (n, answer) in answers {
            let Some(q) = questions
                .iter()
                .find(|q| q.id == *n && q.answers.contains(answer))
            else {
                continue;
            };
            let item = &job.plan.items[*n as usize];
            let change = match answer {
                Answer::Skip => Change::Skip,
                Answer::Again => Change::Again,
                Answer::Yes => match &q.clash {
                    Clash::Streams(names) => Change::Without(names.clone()),
                    Clash::Encryption => Change::Open,
                    Clash::NoBin => Change::ForGood,
                    _ => Change::Again,
                },
                Answer::Both | Answer::Replace => {
                    let Some(to) = &item.to else { continue };
                    let place = &job.plan.folders[to.folder as usize];
                    let at = reach(&*self.sys, place, Will::Read)??;
                    let there = |name: &Name| match self.sys.open(&at, name, How::Look) {
                        Ok(f) => Ok(Some((f.look, self.sys.name(&f)?))),
                        Err(f) if f.why() == Why::Missing => Ok(None),
                        Err(f) => Err(f),
                    };
                    // One without a lasting number is known by its content.
                    let shown = sofar.shown(*n as usize);
                    let is_shown = |l: &Look| {
                        let now = || prove::shown(&*self.sys, &at, &to.name, l).ok();
                        shown.is_some_and(|s| {
                            l.stamp.unchanged(&s)
                                && (s.id != 0 || now().is_some_and(|n| n.hash == s.hash))
                        })
                    };
                    match (answer, there(&to.name)?, &q.clash) {
                        (Answer::Both, ..) => {
                            let free = (2..)
                                .map(|k| to.name.again(k, item.folder))
                                .find(|n| !matches!(there(n), Ok(Some(_))));
                            Change::Name(free.expect("some number is free"))
                        }
                        // Yes was said to this file, not to one that came since.
                        (_, Some((l, name)), Clash::Taken(.., undo))
                            if is_shown(&l) || !takes(&*self.sys, Step::SameOld) =>
                        {
                            let old = Old {
                                stamp: shown.filter(|_| l.stamp.id == 0).unwrap_or(l.stamp),
                                goes: if *undo { Goes::Bin } else { Goes::Aside },
                            };
                            Change::Replace(old, name)
                        }
                        _ => Change::Again,
                    }
                }
            };
            // One question for all that need an administrator.
            let asks = matches!(q.clash, Clash::Asks(_));
            let same = |s: &State| asks && s.waiting.as_ref() == Some(&q.clash);
            let all = job.state.iter().enumerate().filter(|(_, s)| same(s));
            let more = all.map(|(m, _)| m as u32).filter(|m| m != n);
            changes.extend(more.map(|m| (m, change.clone())));
            changes.push((*n, change));
        }
        let mut noted = vec![];
        if let Some((sofar, _)) = self.waiting.lock().unwrap().get_mut(&id) {
            for (n, change) in &changes {
                let Change::Name(name) = change else {
                    continue;
                };
                let at = *n as usize;
                let to_bin = job.plan.items[at].old.is_some_and(|o| o.goes == Goes::Bin);
                let mut untold = vec![];
                if !by_user {
                    untold.push(Note::Named(name.clone()));
                    if to_bin && job.state[at].to_bin {
                        untold.push(Note::OldInBin(Trouble::Taken))
                    }
                }
                noted.push((*n, sofar.renamed(at, untold)))
            }
        }
        let answered = Record::Answered(changes);
        if !written(&*self.sys, &answered) {
            return Ok(());
        }
        let mut records = vec![answered];
        if !noted.is_empty() {
            records.push(Record::Noted(noted))
        }
        self.journal
            .lock()
            .unwrap()
            .put(id, &records)
            .map_err(|f| Trouble::Journal(f.code))
    }
    /// Jobs that are not settled, oldest first.
    pub fn open_jobs(&self) -> Vec<JobId> {
        self.journal.lock().unwrap().open_jobs()
    }
    pub fn job(&self, id: JobId) -> Option<Job> {
        self.journal.lock().unwrap().job(id).cloned()
    }
    /// The job a request with this number became, if it came before.
    pub fn numbered(&self, number: u128) -> Option<JobId> {
        self.journal
            .lock()
            .unwrap()
            .jobs
            .iter()
            .find(|j| j.plan.number == number)
            .map(|j| j.id)
    }
    /// A settled job, with what went well only counted.
    pub fn report(&self, id: JobId) -> Option<Report> {
        report(self.journal.lock().unwrap().job(id)?)
    }
    /// How jobs ended that nobody has seen the end of, with their numbers. The
    /// oldest first.
    pub fn unseen(&self) -> Vec<(u128, Report)> {
        let journal = self.journal.lock().unwrap();
        let jobs = journal.jobs.iter().filter(|j| j.untold());
        jobs.filter_map(|j| Some((j.plan.number, report(j)?)))
            .collect()
    }
    pub fn was_seen(&self, id: JobId) -> bool {
        self.journal.lock().unwrap().job(id).is_some_and(|j| j.seen)
    }
    /// A window has shown this report. It is not told again, unless there is
    /// something new to say.
    pub fn seen(&self, id: JobId) -> Res<()> {
        let mut journal = self.journal.lock().unwrap();
        match journal.job(id) {
            Some(j) if j.settled.is_some() && !j.seen => journal.put(id, &[Record::Seen]),
            _ => Ok(()),
        }
    }
    /// The user has ended this job. On record when this returns, whatever
    /// becomes of whoever is at work on it.
    pub fn cancel(&self, id: JobId) -> Res<()> {
        self.journal.lock().unwrap().cancel(id)
    }
    /// The numbers of jobs that were ended where nobody could hear it.
    pub fn take_cancels(&self) -> Res<Vec<u128>> {
        self.journal.lock().unwrap().take_cancels()
    }
    /// Numbers of the open jobs that use the drive this path is on.
    pub fn on_drive(&self, path: &Path) -> Res<Vec<u128>> {
        let volume = self.sys.folder(path, Will::Read)?.volume.id;
        let journal = self.journal.lock().unwrap();
        let open = journal.open_jobs();
        let uses =
            |j: &&Job| open.contains(&j.id) && j.plan.folders.iter().any(|f| f.volume == volume);
        Ok(journal
            .jobs
            .iter()
            .filter(uses)
            .map(|j| j.plan.number)
            .collect())
    }
    #[cfg(test)]
    pub fn jobs(&self) -> Vec<Job> {
        self.journal.lock().unwrap().jobs.clone()
    }
    /// Files that a damaged journal still named.
    pub fn lost(&self) -> Vec<PathBuf> {
        self.journal.lock().unwrap().lost.clone()
    }
    /// So many jobs of another version may be open, and nobody has said so.
    pub fn strange(&self) -> usize {
        self.journal.lock().unwrap().strange()
    }
    pub fn seen_lost(&self) -> Res<()> {
        self.journal.lock().unwrap().seen_lost()
    }

    /// The last settled jobs, the newest first.
    pub fn past(&self) -> Vec<Past> {
        let journal = self.journal.lock().unwrap();
        let known =
            |j: &&Job| j.settled.is_some() && !matches!(j.plan.kind, Kind::Undo | Kind::Redo);
        let back = |i: &Item| {
            i.act != Act::Delete
                && i.writer != Writer::Asking
                && !i.old.is_some_and(|o| o.goes == Goes::Aside)
        };
        let past = |j: &Job| {
            let last: Vec<_> = undo::last(&journal.jobs, j).into_iter().flatten().collect();
            let undone = !last.is_empty() && last.iter().all(|l| undo::is_back(l.0));
            Past {
                id: j.id,
                kind: j.plan.kind,
                time: j.plan.time,
                what: j.plan.what(),
                count: j.plan.items.len() as u32,
                undone,
                can: !last.is_empty()
                    && !self.spent.lock().unwrap().contains(&j.id)
                    && j.plan.kind != Kind::EmptyBin
                    && j.plan.items.iter().all(back),
            }
        };
        journal
            .jobs
            .iter()
            .rev()
            .filter(known)
            .map(past)
            .take(KEPT)
            .collect()
    }
    /// The plan that takes a settled job back, or why nothing was changed.
    pub fn undo(&self, number: u128, id: JobId) -> Result<Draft, Vec<(PathBuf, Trouble)>> {
        self.turn(number, id, Kind::Undo)
    }
    /// The plan that does it again after `undo`.
    pub fn redo(&self, number: u128, id: JobId) -> Result<Draft, Vec<(PathBuf, Trouble)>> {
        self.turn(number, id, Kind::Redo)
    }
    /// Everything else that is in the way can go away again, and the same step
    /// can be tried once more. What has left the bin never comes back to it.
    fn turn(&self, number: u128, id: JobId, kind: Kind) -> Result<Draft, Vec<(PathBuf, Trouble)>> {
        let r = self.turned(number, id, kind);
        let gone = |bad: &Vec<(PathBuf, Trouble)>| bad.iter().any(|b| b.1 == Trouble::NotInBin);
        if r.as_ref().is_err_and(gone) {
            self.spent.lock().unwrap().insert(id);
        }
        r
    }
    fn turned(
        &self,
        number: u128,
        id: JobId,
        kind: Kind,
    ) -> Result<Draft, Vec<(PathBuf, Trouble)>> {
        // The disk is asked for each of its files, and nobody waits for that.
        let about: Vec<Job> = {
            let journal = self.journal.lock().unwrap();
            let jobs = journal.jobs.iter();
            jobs.filter(|j| j.id == id || j.plan.of == Some(id))
                .cloned()
                .collect()
        };
        let first = about.iter().find(|j| j.id == id);
        // Only a job that nobody knows any more has nothing to be named by.
        let what = first.map(|j| j.plan.what()).unwrap_or_default();
        let not = |why| Err(vec![(what, why)]);
        match first {
            // One that is halted, say, still has some of it in hand.
            _ if about.iter().any(|j| j.settled.is_none()) => not(Trouble::Busy(vec![])),
            // Not even a folder that had nothing in it.
            Some(first) if first.plan.kind == Kind::EmptyBin => not(Trouble::NotInBin),
            Some(first) => {
                let mut draft = undo::turned(&*self.sys, number, &about, first, kind)?;
                let bad = self.needed(&mut draft).into_iter();
                let bad: Vec<_> = bad.map(|(n, why)| (draft.path(n), why)).collect();
                if bad.is_empty() {
                    Ok(draft)
                } else {
                    Err(bad)
                }
            }
            None => not(Trouble::Missing),
        }
    }
}
