//! Planning, the journal and carrying out, together. One for each worker, and
//! one worker at a time: whoever makes an `Engine` holds the lock.
use crate::{
    guard::Will,
    job::*,
    journal::{both, Journal, KEPT},
    names::*,
    plan::*,
    run::*,
    sys::*,
    talk::Report,
    undo,
    wire::wire,
};
use std::{
    collections::HashMap,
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

pub struct Engine {
    pub sys: Arc<dyn Sys>,
    journal: Mutex<Journal>,
    /// Jobs that wait for the user: what is known beyond the journal, and
    /// what was asked.
    waiting: Mutex<HashMap<JobId, (Sofar, Vec<Question>)>>,
}
impl Engine {
    pub fn open(sys: Arc<dyn Sys>, home: &Path) -> Res<Self> {
        let journal = Journal::open(sys.clone(), home)?;
        sys.never(journal.never.clone().unwrap_or_default());
        Ok(Self {
            sys,
            journal: Mutex::new(journal),
            waiting: Mutex::default(),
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
    /// Write the plan down. From here on the job is looked after, whatever
    /// happens. What was asked for and is not in it comes back at once.
    pub fn begin(&self, draft: Draft) -> Result<(JobId, Vec<(PathBuf, Ended)>), Trouble> {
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
        let (id, plan, ended) = draft.ready();
        if !plan.items.is_empty() {
            self.journal
                .lock()
                .unwrap()
                .begin(id, &plan)
                .map_err(|f| Trouble::Journal(f.code))?;
        }
        Ok((id, ended))
    }
    /// Carry a job on from where it is. `resumed` when it was found in the
    /// journal and this process did not begin it.
    pub fn run(&self, id: JobId, watch: &dyn Watch, resumed: bool) -> Outcome {
        if self.never().is_none() {
            return Outcome::Halted(Trouble::Unconfirmed);
        }
        let sofar = self.waiting.lock().unwrap().remove(&id).map(|w| w.0);
        // After a stop in the middle the disk has to be asked again.
        let Some(run) = Run::new(&*self.sys, &self.journal, watch, id, sofar, resumed) else {
            // Nothing was left to do.
            return Outcome::Settled(vec![]);
        };
        let (outcome, sofar) = run.go();
        if let Outcome::Waiting(questions) = &outcome {
            self.waiting
                .lock()
                .unwrap()
                .insert(id, (sofar, questions.clone()));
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
        let questions = match self.waiting.lock().unwrap().get(&id) {
            Some((_, questions)) => questions.clone(),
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
                    _ => Change::Again,
                },
                Answer::Both | Answer::Replace => {
                    let Some(to) = &item.to else { continue };
                    let place = &job.plan.folders[to.folder as usize];
                    let at = reach(&*self.sys, place, Will::Read).ok_or(Trouble::Gone)??;
                    let there = |name: &Name| match self.sys.open(&at, name, How::Look) {
                        Ok(f) => Ok(Some((f.look, self.sys.name(&f)?))),
                        Err(f) if f.why() == Why::Missing => Ok(None),
                        Err(f) => Err(f),
                    };
                    match (answer, there(&to.name)?, &q.clash) {
                        (Answer::Both, ..) => {
                            let free = (2..)
                                .map(|k| to.name.again(k, item.folder))
                                .find(|n| !matches!(there(n), Ok(Some(_))));
                            Change::Name(free.expect("some number is free"))
                        }
                        // Yes was said to this file, not to one that came since.
                        (_, Some((l, name)), Clash::Taken(size, written, _, undo))
                            if l.stamp.size == *size && l.written == *written =>
                        {
                            let old = Old {
                                stamp: l.stamp,
                                goes: if *undo { Goes::Bin } else { Goes::Aside },
                            };
                            Change::Replace(old, Some(name).filter(|n| *n != to.name))
                        }
                        _ => Change::Again,
                    }
                }
            };
            changes.push((*n, change));
        }
        self.journal
            .lock()
            .unwrap()
            .put(id, &[Record::Answered(changes)])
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
        let journal = self.journal.lock().unwrap();
        let job = journal.job(id)?;
        let ends = job.settled.as_ref()?;
        let shown = |i: &Item| {
            i.from
                .as_ref()
                .or(i.to.as_ref())
                .map(|a| job.plan.folders[a.folder as usize].shown.join(a.name.os()))
        };
        let plain = |e: &Ended| e.end == End::Done && e.notes.is_empty();
        let rest = job
            .plan
            .items
            .iter()
            .zip(ends)
            .filter(|(_, e)| !plain(e))
            .map(|(i, e)| (shown(i).unwrap_or_default(), e.clone()))
            .collect();
        Some(Report {
            id,
            kind: job.plan.kind,
            done: ends.iter().filter(|e| plain(e)).count() as u32,
            rest,
        })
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
            let undone = last_about(&journal.jobs, j.id).is_some_and(|l| l.plan.kind == Kind::Undo);
            // A folder that was there before, or that had to stay, is nothing
            // to take back.
            let changed = |n: usize, e: &Ended| match j.plan.items[n].act {
                Act::Folder => j.state[n].made.is_some(),
                Act::Empty => !e.notes.iter().any(|n| matches!(n, Note::Stays(_))),
                _ => true,
            };
            let done = |n: usize| {
                j.settled
                    .as_ref()
                    .is_some_and(|e| e[n].end == End::Done && changed(n, &e[n]))
            };
            let first = j
                .plan
                .items
                .iter()
                .find_map(|i| i.from.as_ref().or(i.to.as_ref()));
            Past {
                id: j.id,
                kind: j.plan.kind,
                time: j.plan.time,
                what: first
                    .map(|a| j.plan.folders[a.folder as usize].shown.join(a.name.os()))
                    .unwrap_or_default(),
                count: j.plan.items.len() as u32,
                undone,
                can: (0..j.plan.items.len()).any(done) && j.plan.items.iter().all(back),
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
    fn turn(&self, number: u128, id: JobId, kind: Kind) -> Result<Draft, Vec<(PathBuf, Trouble)>> {
        let last = {
            let journal = self.journal.lock().unwrap();
            let last = last_about(&journal.jobs, id).cloned();
            last.filter(|l| {
                (l.plan.kind == Kind::Undo) == (kind == Kind::Redo) && l.settled.is_some()
            })
        };
        match last {
            Some(last) => undo::turned(&*self.sys, number, &last, kind, id),
            None => Err(vec![(PathBuf::new(), Trouble::Missing)]),
        }
    }
}
/// The last settled job that did this one, or took it back.
fn last_about(jobs: &[Job], id: JobId) -> Option<&Job> {
    jobs.iter()
        .rev()
        .find(|j| j.settled.is_some() && (j.id == id || j.plan.of == Some(id)))
}
