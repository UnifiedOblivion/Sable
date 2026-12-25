//! Whether what a job says of its files is still so, and is news to whoever
//! asked. The engine only knows what it has met.
use super::*;

impl Moving {
    /// The same files are on their way there already: the key was pressed twice.
    pub(super) fn goes_already(&self, ask: &Ask) -> bool {
        let same = |j: &Job| {
            let mine = self.mine.get(&j.number);
            mine.is_some_and(|m| m.ask.as_ref() == Some(ask))
        };
        let mut jobs = self.jobs.board.jobs.iter();
        jobs.any(|j| j.own && j.is_at_work() && !j.stopping && same(j))
    }
    /// Jobs that could not do what this one has done now. What they say was to
    /// be read is so no more. Steps back are known by what they were about.
    pub(super) fn has_worked(&self, number: u128, did: &Did) -> Vec<u128> {
        let jobs = &self.jobs.board.jobs;
        let ask = |j: &Job| self.mine.get(&j.number)?.ask.as_ref();
        let Some(job) = jobs.iter().find(|j| j.number == number) else {
            return vec![];
        };
        let other = |j: &&Job| j.number != number && j.is_over() && j.has_trouble();
        let mut others = jobs.iter().filter(other).peekable();
        if others.peek().is_none() {
            return vec![];
        }
        let done: HashSet<_> = did
            .was
            .iter()
            .chain(&did.came)
            .map(|p| jobs::key(p))
            .collect();
        let left: HashSet<_> = job.not_done().map(jobs::key).collect();
        // By itself, or with the folder it is in.
        let is_done = |path: &Path| {
            let mut above = path.ancestors().map(jobs::key);
            !left.contains(&jobs::key(path)) && above.any(|a| done.contains(&a))
        };
        let goes = |j: &Job| matches!(j.kind, Some(Kind::Recycle | Kind::Delete));
        let to = |j: &Job| j.about.to.as_deref().map(jobs::key);
        let after_all = |j: &&Job| {
            let same = j.kind == job.kind && to(j) == to(job) || goes(j) && goes(job);
            // As a whole it was refused without the name of a file.
            let all = !job.has_trouble() && ask(j).is_some() && ask(j) == ask(job);
            let mut files = asks::troubles(j).into_iter().peekable();
            all || same && files.peek().is_some() && files.all(|f| is_done(f.path))
        };
        others.filter(after_all).map(|j| j.number).collect()
    }
    /// Files that were asked to go once more after they had gone are no longer
    /// part of a job. True where it was about nothing else.
    pub(super) fn went_before(&mut self, number: u128) -> bool {
        let board = &self.jobs.board;
        let Some(State::Over(Over::Done(report))) = board.job(number).map(|j| &j.state) else {
            return false;
        };
        let mine = self.mine.get_mut(&number).and_then(|m| m.ask.as_mut());
        let Some(Ask::Recycle(files) | Ask::Delete(files)) = mine else {
            return false;
        };
        let missing = |e: &Ended| e.end == End::Failed(Trouble::Missing);
        if !report.rest.iter().any(|r| missing(&r.1)) {
            return false;
        }
        let went = |d: &&(JobId, Did)| !d.1.stays && d.1.came.is_empty() && !board.is_undone(d.0);
        let went: HashSet<Vec<u16>> = self
            .did
            .iter()
            .filter(went)
            .flat_map(|d| d.1.was.iter().map(|p| jobs::key(p)))
            .collect();
        // By itself, or with the folder it was in.
        let is_gone = |path: &Path| path.ancestors().any(|a| went.contains(&jobs::key(a)));
        let twice = |r: &(PathBuf, Ended)| missing(&r.1) && is_gone(&r.0);
        let gone = report.rest.iter().filter(|r| twice(r));
        let gone: HashSet<Vec<u16>> = gone.map(|r| jobs::key(&r.0)).collect();
        files.retain(|f| !gone.contains(&jobs::key(f)));
        self.jobs
            .correct(number, |report| report.rest.retain(|r| !twice(r)));
        let State::Over(Over::Done(report)) = &self.jobs.board.job(number).unwrap().state else {
            return false;
        };
        report.done == 0 && report.rest.is_empty()
    }
}
