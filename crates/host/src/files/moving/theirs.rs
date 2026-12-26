//! Files that another program has let go here, for as long as a job needs them.
//!
//! That program is kept waiting until the job is over, for many remove their
//! files with the answer, whatever it says. A job that needs somebody is not
//! over by itself, so the program is let go once no window is there any more in
//! which that could be said. From then on its files may go at any moment, and
//! nobody is offered to try again what cannot work.
use super::*;
use std::io::ErrorKind;

/// So long after a program had its answer it is looked whether its files are
/// still there. Those that remove them do it at once. Later on that is seen
/// before they are tried again.
const LOOKS: [f64; 3] = [0.5, 2., 10.];

/// What is done once that is known.
pub(super) enum Then {
    Nothing,
    /// Try again: all of it, or this one of its list.
    Again(By, Option<u32>),
    /// Show in this window what was not done, and why.
    Tell(isize),
}
/// What was seen of the files a job still needs.
pub struct Seen {
    number: u128,
    /// Those that are gone, by their place in the list of what was not done.
    gone: HashSet<u32>,
    /// None is left.
    all: bool,
    then: Then,
}
/// When it is looked for the files of a program that was let go.
#[derive(Clone, Copy)]
pub(super) struct Looks {
    since: f64,
    done: usize,
}
impl Looks {
    pub fn from(since: f64) -> Self {
        Self { since, done: 0 }
    }
    fn next(self) -> Option<f64> {
        Some(self.since + LOOKS.get(self.done)?)
    }
}

/// Whether a file can still be read, as far as anybody can say. It is gone
/// only where its drive is there without it: what went with a drive comes back
/// with it.
fn is_there(path: &Path, tops: &mut HashMap<PathBuf, bool>) -> bool {
    if listing::out_of_reach(path) {
        return true;
    }
    let is_gone = |path: &Path| {
        let long = fileops::names::verbatim(path).unwrap_or_else(|| path.into());
        std::fs::symlink_metadata(long).is_err_and(|e| e.kind() == ErrorKind::NotFound)
    };
    if !is_gone(path) {
        return true;
    }
    let top = path.ancestors().last().unwrap_or(path);
    *tops.entry(top.into()).or_insert_with_key(|t| is_gone(t))
}

impl Mine {
    /// Its last look is still to come.
    pub(super) fn next_look(&self) -> Option<f64> {
        self.looks.and_then(Looks::next)
    }
}
impl Moving {
    /// Let go of the programs that wait for something nobody is asked for any
    /// more. They hear that nothing was done, so none of them removes a file
    /// that was not copied.
    fn free(&mut self, windows: &[isize]) {
        for job in &self.jobs.board.jobs {
            // These come to their end by themselves. One that stands behind
            // another job may do so for as long as that one asks something.
            if matches!(job.state, State::Looks | State::Works(_) | State::Leaves) {
                continue;
            }
            let Some(mine) = self.mine.get_mut(&job.number) else {
                continue;
            };
            let Some(kept) = &mine.kept else { continue };
            // One that goes on beside it only has its files kept, which any
            // window can bring to an end.
            let seen = match kept.stands_still() {
                true => windows.contains(&mine.by.window),
                false => !windows.is_empty(),
            };
            if !seen || job.stopping {
                mine.let_go(false)
            }
        }
    }
    /// The process ends. What is under way goes on in the next one and needs
    /// its files, so no program may think that it is done.
    pub fn leave(&mut self) {
        self.clip.leave();
        self.mine.values_mut().for_each(|m| m.let_go(false));
        drops::are_told()
    }
}
impl Manager {
    pub(super) fn free_programs(&mut self) {
        let windows: Vec<isize> = self.windows.iter().map(|w| w.hwnd.0 as isize).collect();
        if let Some(moving) = &mut self.moving {
            moving.free(&windows)
        }
    }
    /// Somebody wants it tried again: all of it, or one file of its list.
    pub(super) fn again(&mut self, by: By, number: u128, one: Option<u32>) {
        self.look_first(number, Then::Again(by, one))
    }
    /// See whether the files are still there that a job needs, before
    /// something is done about it. Only those of another program go without a
    /// word.
    pub(super) fn look_first(&mut self, number: u128, then: Then) {
        let Some(moving) = &self.moving else { return };
        let (Some(job), Some(mine)) = (moving.jobs.board.job(number), moving.mine.get(&number))
        else {
            return;
        };
        let listed = matches!(job.state, State::Over(Over::Done(_)));
        let needs: Vec<(u32, PathBuf)> = match &mine.ask {
            _ if !mine.brought => vec![],
            _ if listed => {
                let left = asks::troubles(job).into_iter();
                let left = left.filter(|t| t.why.is_some_and(asks::may_go_on));
                left.map(|t| (t.id, t.path.to_owned())).collect()
            }
            // What is moved is where it was no more once it has arrived.
            Some(Ask::Move(..)) if !job.is_over() => vec![],
            // All of them, for nothing was done or nobody knows what was.
            Some(Ask::Copy(from, ..) | Ask::Move(from, _) | Ask::Recycle(from)) => {
                (0..).zip(from.iter().cloned()).collect()
            }
            _ => vec![],
        };
        // One is enough where nobody asks for a certain file.
        let each = listed && !matches!(then, Then::Nothing);
        if needs.is_empty() {
            return self.is_seen(Seen {
                number,
                gone: HashSet::new(),
                all: false,
                then,
            });
        }
        let post = self.post.clone();
        work::away("theirs", move || {
            let (mut gone, mut tops, many) = (HashSet::new(), HashMap::new(), needs.len());
            for (id, path) in needs {
                if !is_there(&path, &mut tops) {
                    gone.insert(id);
                } else if !each {
                    break;
                }
            }
            let all = gone.len() == many;
            if !listed {
                gone.clear()
            }
            post.send(News::Seen(Seen {
                number,
                gone,
                all,
                then,
            }))
        })
    }
    /// It is known by now which of them are there.
    pub fn is_seen(&mut self, seen: Seen) {
        let Seen {
            number,
            gone,
            all,
            then,
        } = seen;
        let Some(mine) = self.moving.as_mut().and_then(|m| m.mine.get_mut(&number)) else {
            return;
        };
        mine.taken = all;
        mine.gone.clone_from(&gone);
        match then {
            Then::Again(by, one) if all || one.is_some_and(|id| gone.contains(&id)) => {
                if one.is_some() {
                    // Its row says so.
                    self.open_told(number, HWND(by.window as _))
                }
            }
            Then::Again(by, one) => self.goes_again(by, number, one),
            Then::Tell(window) => self.open_told(number, HWND(window as _)),
            Then::Nothing => {}
        }
        self.line_up(true)
    }
    fn goes_again(&mut self, by: By, number: u128, one: Option<u32>) {
        let Some(moving) = &self.moving else { return };
        let Some(job) = moving.jobs.board.job(number) else {
            return;
        };
        if job.is_halted() {
            return moving.jobs.again(number);
        }
        // It may have gone on meanwhile, or this one was pressed twice.
        let handled = moving.mine.get(&number).map(|m| &m.handled);
        let is_done = |id: u32| handled.is_some_and(|h| h.contains(&id));
        if !job.is_over() || one.is_some_and(is_done) {
            return;
        }
        self.try_again(by, number, one);
        match one {
            Some(id) => self.is_handled(HWND(by.window as _), number, id),
            None => self.put_away(number),
        }
    }
    /// It is time to look for the files of programs that were let go.
    pub(super) fn look_late(&mut self, at: f64) {
        let Some(moving) = &mut self.moving else {
            return;
        };
        let mut due = vec![];
        for (number, mine) in &mut moving.mine {
            let is_due = |l: &&mut Looks| l.next().is_some_and(|t| t <= at);
            if let Some(looks) = mine.looks.as_mut().filter(is_due) {
                looks.done += 1;
                due.push(*number)
            }
            if mine.taken || mine.next_look().is_none() {
                mine.looks = None
            }
        }
        for number in due {
            self.look_first(number, Then::Nothing)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file is gone where its drive is there without it. One whose drive is
    /// not there may come back.
    #[test]
    fn a_file_that_went_with_its_drive_is_not_taken_away() {
        let here = std::env::current_exe().unwrap();
        let mut tops = HashMap::new();
        assert!(is_there(&here, &mut tops) && tops.is_empty());
        assert!(!is_there(&here.with_file_name("no such file"), &mut tops));
        assert!(!is_there(
            &here.with_file_name("no such folder").join("a"),
            &mut tops
        ));
        let volume = Path::new(r"\\?\Volume{00000000-0000-0000-0000-00000000abcd}\a.txt");
        assert!(is_there(volume, &mut tops))
    }
}
