//! What a report comes to. It lists folders and what lies in them alike, and a
//! folder says "not empty" of itself where only a file in it was left.
use super::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Sum {
    /// So many are done. The engine counts folders too, and what is in them.
    pub done: usize,
    /// So many are not, by why. A folder does not count beside what was left
    /// in it.
    pub failed: usize,
    pub skipped: usize,
    pub cancelled: usize,
    /// All of it is done.
    pub whole: bool,
    /// So many entries of the report are not done, whatever they are.
    pub not: usize,
    /// And there is no folder of which only a part is done.
    pub each: bool,
    /// The folders that only stand there because something in them was left, by
    /// their place in the report.
    only_stay: HashSet<usize>,
}
fn has(e: &Ended, why: impl Fn(&Note) -> bool) -> bool {
    e.notes.iter().any(why)
}
/// It is still there, or was never brought.
fn is_left(e: &Ended) -> bool {
    e.end != End::Done || has(e, |n| matches!(n, Note::Stays(_)))
}
/// A folder that could not go because it had something in it.
fn is_not_empty(e: &Ended) -> bool {
    e.end == End::Failed(Trouble::NotEmpty)
        || e.end == End::Done && has(e, |n| *n == Note::Stays(Trouble::NotEmpty))
}
impl Sum {
    pub fn of(report: &Report) -> Self {
        let mut above: HashSet<&Path> = HashSet::new();
        for (path, _) in report.rest.iter().filter(|r| is_left(&r.1)) {
            for folder in path.ancestors().skip(1) {
                // All that is above this one is in there as well.
                if !above.insert(folder) {
                    break;
                }
            }
        }
        let mut sum = Self {
            done: report.done as usize,
            whole: true,
            ..Default::default()
        };
        for (i, (path, e)) in report.rest.iter().enumerate() {
            let holds = above.contains(&**path);
            if holds && is_not_empty(e) {
                sum.only_stay.insert(i);
                sum.whole = false;
                continue;
            }
            if e.end == End::Done {
                // Those with only another name are counted by the engine.
                sum.done += usize::from(!e.well());
                continue;
            }
            (sum.whole, sum.not) = (false, sum.not + 1);
            match e.end {
                _ if holds => {}
                End::Failed(_) => sum.failed += 1,
                End::Skipped => sum.skipped += 1,
                End::Cancelled => sum.cancelled += 1,
                End::Done | End::Nothing => {}
            }
        }
        sum.each = sum.only_stay.is_empty();
        sum
    }
    /// It is no more than what is said of the files in it.
    pub fn only_stays(&self, i: usize) -> bool {
        self.only_stay.contains(&i)
    }
}
