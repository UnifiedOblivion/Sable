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
    /// The same without the folders that were made or emptied on the way.
    pub files: Files,
    /// The folders that only stand there because something in them was left, by
    /// their place in the report.
    only_stay: HashSet<usize>,
}
/// How many files there were, where a job says that of itself. Whether one of
/// them is a folder that went as a whole stands in no report: see
/// [`Job::files`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Files {
    pub done: usize,
    pub cancelled: usize,
    /// A folder was left with all that is in it, and nobody has counted that.
    dark: bool,
    /// Something was left that may be such a folder: it could not even be
    /// looked at. That is only so of what was named.
    unseen: bool,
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
/// Only a file is in the way like this.
fn is_of_a_file(why: &Trouble) -> bool {
    matches!(why, Trouble::Busy(_) | Trouble::TooLarge)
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
        let folders: HashSet<usize> = report.folders.iter().map(|n| *n as usize).collect();
        let mut sum = Self {
            done: report.done as usize,
            whole: true,
            ..Default::default()
        };
        let mut files = Files {
            done: report.files as usize,
            ..Default::default()
        };
        for (i, (path, e)) in report.rest.iter().enumerate() {
            let (holds, folder) = (above.contains(&**path), folders.contains(&i));
            if holds && is_not_empty(e) {
                sum.only_stay.insert(i);
                sum.whole = false;
                continue;
            }
            if e.end == End::Done {
                // Those with only another name are counted by the engine.
                let more = usize::from(!e.well());
                sum.done += more;
                files.done += if folder { 0 } else { more };
                continue;
            }
            (sum.whole, sum.not) = (false, sum.not + 1);
            match &e.end {
                _ if holds => {}
                End::Failed(why) => {
                    sum.failed += 1;
                    files.dark |= folder;
                    files.unseen |= !folder && !is_of_a_file(why)
                }
                End::Skipped => {
                    sum.skipped += 1;
                    files.dark |= folder
                }
                End::Cancelled => {
                    sum.cancelled += 1;
                    // What is in it would be here too.
                    files.cancelled += usize::from(!folder)
                }
                End::Done | End::Nothing => {}
            }
        }
        sum.each = sum.only_stay.is_empty();
        sum.files = files;
        sum
    }
    /// It is no more than what is said of the files in it.
    pub fn only_stays(&self, i: usize) -> bool {
        self.only_stay.contains(&i)
    }
}
impl Job {
    /// How many files it was, where that is known. A folder that only gets
    /// another place on its drive, or goes to the bin, goes as a whole and
    /// counts as one, so then nobody can say.
    pub(super) fn files(&self) -> Option<Files> {
        let each = match self.kind? {
            Kind::Copy | Kind::Delete => true,
            // To another drive, file by file.
            Kind::Move => self.writes && (self.together || self.about.count == 1),
            _ => false,
        };
        let files = self.sum.files;
        // Where one was named and something is done, that one was looked at.
        let known = !files.dark && (!files.unseen || self.about.count == 1);
        (each && known && files.done > 0).then_some(files)
    }
}
