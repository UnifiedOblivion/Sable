//! What the worker has to say that is about no job of today: files that a
//! damaged record still named, jobs of another version of Sable, and a list of
//! drives that nobody can read any more. Each has a line at the foot until
//! somebody has dealt with it.
use super::*;
use ::files::{
    ledger::{Act, Acts, Row, Sayings},
    Doing,
};

/// The numbers of the lines. A job has one that Windows made up, which is never
/// this small.
const LOST: u128 = 1;
const DRIVES: u128 = 2;
const STRANGE: u128 = 3;

#[derive(Default)]
pub struct Told {
    lost: Vec<PathBuf>,
    /// So many jobs only another version can read.
    strange: usize,
    /// The list of drives has to be said again.
    unknown: bool,
    /// The drives that were asked about, in the order of the sheet.
    asked: Vec<PathBuf>,
}
impl Told {
    /// Goes before the line of any job: nothing is changed before the drives
    /// are known, and what was lost may be a file somebody needs.
    pub fn line(&self) -> Option<Doing> {
        let (number, what, steps) = if self.unknown {
            let steps = vec![(Step::See, said_as::CHOOSE.into())];
            (DRIVES, said_as::DRIVES.into(), steps)
        } else if !self.lost.is_empty() {
            let steps = vec![
                (Step::See, said_as::SEE.into()),
                (Step::Close, said_as::CLOSE.into()),
            ];
            (LOST, said_as::lost(self.lost.len()), steps)
        } else if self.strange > 0 {
            let steps = vec![(Step::Close, said_as::CLOSE.into())];
            (STRANGE, said_as::strange(self.strange), steps)
        } else {
            return None;
        };
        Some(Doing {
            number,
            what,
            steps,
            loud: true,
            ..Default::default()
        })
    }
}

impl Manager {
    pub(super) fn are_lost(&mut self, files: Vec<PathBuf>) {
        if let Some(moving) = &mut self.moving {
            moving.told.lost = files
        }
    }
    pub(super) fn are_strange(&mut self, count: u32) {
        if let Some(moving) = &mut self.moving {
            moving.told.strange = count as usize
        }
    }
    pub(super) fn drives_known(&mut self, known: bool) {
        if let Some(moving) = &mut self.moving {
            moving.told.unknown = !known
        }
    }
    /// Windows has told of its drives. A job that waits for one is tried at
    /// once, without anybody having to say so.
    pub fn try_for_drives(&mut self) {
        let waits = |j: &Job| matches!(j.state, State::Halted(Trouble::Gone)) && !j.stopping;
        if let Some(moving) = &self.moving {
            if moving.jobs.board.jobs.iter().any(waits) {
                moving.jobs.again()
            }
        }
    }
    /// Something was pressed in one of these lines, or below its sheet. False
    /// where the number is that of a job.
    pub(super) fn step_of_told(&mut self, hwnd: HWND, number: u128, step: Step) -> bool {
        match (number, step) {
            (LOST, Step::See) => self.show_lost(hwnd),
            (LOST | STRANGE, Step::Close) => {
                for w in &mut self.windows {
                    w.files.unsay(Some(number));
                    w.dirty = true
                }
                if let Some(moving) = &mut self.moving {
                    match number {
                        LOST => moving.told.lost.clear(),
                        _ => moving.told.strange = 0,
                    }
                    // The worker forgets both with one word.
                    if moving.told.lost.is_empty() && moving.told.strange == 0 {
                        moving.jobs.seen_lost()
                    }
                }
                self.line_up(true)
            }
            (DRIVES, Step::See) => self.ask_drives(hwnd),
            (LOST | DRIVES | STRANGE, _) => {}
            _ => return false,
        }
        true
    }
    /// Go to one of the files.
    pub(super) fn row_of_told(&mut self, hwnd: HWND, number: u128, id: u32) -> bool {
        if number != LOST {
            return false;
        }
        let lost = self.moving.as_ref().map(|m| &m.told.lost);
        let path = lost.and_then(|l| l.get(id as usize)).cloned();
        let (Some(path), Some(i)) = (path, self.at(hwnd)) else {
            return true;
        };
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            let w = &mut self.windows[i];
            w.files.now = now();
            w.files.unsay(Some(LOST));
            w.files.show(folder, vec![name.into()]);
            w.dirty = true;
            self.serve(hwnd)
        }
        true
    }
    fn show_lost(&mut self, hwnd: HWND) {
        let (Some(i), Some(moving)) = (self.at(hwnd), &self.moving) else {
            return;
        };
        let home = moving.jobs.home();
        let go: Acts = [(Act::Step(Step::See), said_as::WHERE.to_owned())].into();
        let lost = &moving.told.lost;
        let row = |(n, path): (usize, &PathBuf)| Row {
            id: n as u32,
            name: said_as::name(path),
            more: match path.starts_with(home) {
                true => said_as::LOST_RECORD.into(),
                false => said_as::LOST.into(),
            },
            acts: go.clone(),
            two: None,
        };
        let say = Sayings {
            number: LOST,
            title: said_as::lost(lost.len()),
            rows: lost.iter().enumerate().map(row).collect(),
            begun: true,
            ..Default::default()
        };
        self.say(i, say)
    }
    /// One row for each drive there is: whether it may be changed.
    fn ask_drives(&mut self, hwnd: HWND) {
        let (Some(i), Some(moving)) = (self.at(hwnd), &mut self.moving) else {
            return;
        };
        let either: Acts = [
            (Act::Pick(Pick::Skip), said_as::MAY.to_owned()),
            (Act::Pick(Pick::Yes), said_as::NEVER.to_owned()),
        ]
        .into();
        let shared = self.shared.borrow();
        let row = |(n, drive): (usize, &listing::Drive)| Row {
            id: n as u32,
            name: ::files::words::drive(&drive.label, drive.letter),
            more: String::new(),
            acts: either.clone(),
            two: None,
        };
        let rows: Vec<Row> = shared.drives.iter().enumerate().map(row).collect();
        moving.told.asked = shared.drives.iter().map(|d| d.root.clone()).collect();
        drop(shared);
        if rows.is_empty() {
            return;
        }
        let say = Sayings {
            number: DRIVES,
            title: said_as::WHICH.into(),
            rows,
            asks: true,
            // It can wait, and nothing ends when the sheet is put away.
            begun: true,
            ..Default::default()
        };
        self.say(i, say)
    }
    /// The answers to that. False where the number is that of a job.
    pub(super) fn drives_are_said(
        &mut self,
        hwnd: HWND,
        number: u128,
        picks: &[(u32, Pick)],
    ) -> bool {
        let Some(moving) = self.moving.as_ref().filter(|_| number == DRIVES) else {
            return false;
        };
        let never = picks.iter().filter(|p| p.1 == Pick::Yes);
        let top = |p: &(u32, Pick)| moving.told.asked.get(p.0 as usize).cloned();
        let (post, window) = (self.post.clone(), hwnd.0 as isize);
        moving.jobs.never(never.filter_map(top).collect(), move || {
            post.send(News::Note(window, said_as::NO_DRIVE))
        });
        true
    }
}
