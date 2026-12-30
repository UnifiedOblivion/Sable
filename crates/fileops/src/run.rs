//! Carrying a plan out, from its beginning or from wherever it was cut.
//!
//! Work goes in batches. Each step of a batch is done for all of its items,
//! then flushed, then written down and flushed, and only then comes the next
//! step. The order of the steps in `files` is the whole of the safety of a
//! copy; `safety.md` 4 to 6 has the reasons.
use crate::{
    bin,
    guard::Will,
    job::*,
    journal::{written, Journal},
    names::*,
    plan::{fits_bin, Question},
    prove, recover,
    sys::*,
    taken::{above, below, key},
    undo::bin_takes,
};
use std::{
    any::Any,
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering::*},
        Arc, Mutex,
    },
};

/// Files up to this size are written together.
const SMALL: u64 = 1 << 20;
const BATCH: usize = 256;
const BATCH_BYTES: u64 = 32 << 20;
/// Old files that give way at once: a name is missing only for a moment.
const AT_ONCE: usize = 100;
/// How long somebody else may hold a file before it is reported, and how long
/// one job waits for all such files together.
const PATIENCE: u32 = 2_000;
const PATIENCE_ALL: i32 = 20_000;

/// Whoever started the job. Called from several threads, often: it may not
/// wait for anything.
pub trait Watch: Sync {
    fn progress(&self, _: Progress) {}
    /// The user wants it to end. Asked between steps and while copying.
    fn stop(&self) -> bool {
        false
    }
    /// The program has to end. The job stops at its next safe place, stays
    /// open, and the next worker goes on with it. Asked as often as `stop`.
    fn leave(&self) -> bool {
        false
    }
    /// Windows' own engine is at work for somebody else of Sable, and this job
    /// comes after that. It may take as long as a question of Windows stays on
    /// the screen, and is said several times a second. Over with the next
    /// progress.
    fn waits(&self) {}
    /// That engine is at work for this job, until this is said with false.
    fn inside(&self, _: bool) {}
}
/// Who can still keep an order for Windows' engine from being given, while the
/// job waits for its turn and right before it.
#[derive(Clone, Copy, PartialEq)]
enum Must {
    /// The user, and the program when it has to end.
    No,
    /// Only the program. The user cannot any more, because an old file has made
    /// way, say. The next worker sees to it.
    Go,
    /// Nobody: it puts right what no record tells the next worker of.
    Now,
}
/// It was not done because the user did not want it.
fn is_cancelled(fault: &Fault) -> bool {
    fault.why() == Why::Cancelled
}
fn by_user(why: &Trouble) -> bool {
    matches!(why, Trouble::Other(code) if is_cancelled(&Fault::new(Call::Shell, *code)))
}
/// For a job nobody watches.
pub struct Unwatched;
impl Watch for Unwatched {}
crate::wire::wire! {
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Those that are over, and those of a batch that are written and wait for
    /// the others of it.
    pub items: u32,
    pub all_items: u32,
    /// Of what is written. What only gets another name, or goes, has none.
    pub bytes: u64,
    pub all_bytes: u64,
    /// Reading back what was written, before a source goes.
    pub checking: bool,
}
}
/// How far a job came.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Everything that will happen has happened, and is on the disk.
    Settled(Vec<Ended>),
    /// The rest is done. These wait for the user, and the job stays open.
    Waiting(Vec<Question>),
    /// It stays open until its drive, or the journal, can be used again.
    Halted(Trouble),
}
/// Why a job stops where it is.
enum Halt {
    /// "No flushed record, no step."
    Journal(Fault),
    /// What was named or removed on a drive cannot be flushed there, so
    /// nothing that depends on it may follow.
    Flush(Fault),
    Away,
    /// A drive that is there has failed for one file after the other. Every
    /// item is at a place from where it can go on.
    Failing,
    /// The program was asked to end.
    Leave,
}
type Go<T = ()> = Result<T, Halt>;

/// One of a plan's folders. An error of its own when its drive cannot be had
/// now: it is not there, and another drive under the same path is not it, or
/// Sable leaves it alone. A job waits for both, and never takes the one or the
/// other for something that is wrong with a file.
pub fn reach(sys: &dyn Sys, place: &Place, will: Will) -> Result<Res<Folder>, Trouble> {
    match sys.folder(&place.place, will) {
        Ok(f) if f.volume.id != place.volume => Err(Trouble::Gone),
        // A link has taken its place, or the place of one above.
        Ok(f) if !same_path(&f.place, &place.place) => Ok(Err(Fault::new(Call::Folder, 3))),
        Err(f) if f.why() == Why::Refused => Err(Trouble::Never),
        // The folder is gone or cannot be read, or the whole drive is not there.
        Err(f) if f.why() == Why::Missing || f.is_the_drive() => {
            match is_away(sys, &place.place, &place.volume) {
                Some(why) => Err(why),
                None => Ok(Err(f)),
            }
        }
        r => Ok(r),
    }
}
/// Why nothing at all can be had from this drive, if that is so. One look says
/// it: at its root, and not at a file.
fn is_away(sys: &dyn Sys, at: &Path, volume: &VolumeId) -> Option<Trouble> {
    away(sys.is_there(at, volume))
}
fn away(there: Res<bool>) -> Option<Trouble> {
    match there {
        Ok(true) => None,
        Ok(false) => Some(Trouble::Gone),
        // It is there, and not even its root can be read.
        Err(f) if f.why() == Why::Broken || matches!(f.code, 31 | 1117) => Some(Trouble::Failing),
        Err(f) if matches!(f.why(), Why::Missing | Why::Gone) => Some(Trouble::Gone),
        Err(_) => None,
    }
}
/// For what a plan could not read, before there is a job: a drive that went and
/// a bad place on one that is there give the same number. One look for each.
pub fn tell_apart<'a>(sys: &dyn Sys, all: impl IntoIterator<Item = (&'a Path, &'a mut Trouble)>) {
    let mut seen = HashMap::new();
    for (path, why) in all {
        let Some(path) = verbatim(path).filter(|_| matches!(why, Trouble::Broken(..))) else {
            continue;
        };
        let root: PathBuf = path.components().take(2).collect();
        let look = |root: &PathBuf| away(sys.folder(root, Will::Read).map(|_| true));
        if let Some(gone) = seen.entry(root).or_insert_with_key(look) {
            *why = gone.clone()
        }
    }
}

/// What is known of a job's items beyond the journal.
#[derive(Clone, Default)]
pub struct Sofar {
    ends: Vec<Option<End>>,
    notes: Vec<Vec<Note>>,
    /// Renames whose file is under its parked name now.
    parked: Vec<bool>,
    /// Copies whose source is gone: they are kept, whatever was said.
    keep: Vec<bool>,
    /// The disk would not say how far these had come. It has to, before
    /// anything is done about them.
    unseen: Vec<bool>,
    /// The old files of these are out of the bin again.
    back: Vec<bool>,
    /// What had the name when the user was asked about it.
    shown: Vec<Option<Stamp>>,
}
impl Sofar {
    fn new(count: usize) -> Self {
        Self {
            ends: vec![None; count],
            notes: vec![vec![]; count],
            parked: vec![false; count],
            keep: vec![false; count],
            unseen: vec![false; count],
            back: vec![false; count],
            shown: vec![None; count],
        }
    }
    pub fn shown(&self, n: usize) -> Option<Stamp> {
        *self.shown.get(n)?
    }
    /// An item gets another name, and this is to be said about it. What was
    /// said about the last one is over. Returns all there is by now.
    pub fn renamed(&mut self, n: usize, untold: Vec<Note>) -> Vec<Note> {
        let notes = &mut self.notes[n];
        notes.retain(|note| !matches!(note, Note::Named(_) | Note::OldInBin(Trouble::Taken)));
        notes.extend(untold);
        notes.clone()
    }
}

pub struct Run<'a> {
    sys: &'a dyn Sys,
    journal: &'a Mutex<Journal>,
    watch: &'a dyn Watch,
    job: Job,
    sofar: Sofar,
    pins: HashMap<(u32, Will), Arc<Folder>>,
    /// Milliseconds of waiting for others that are left. Four threads may take
    /// it a little below zero.
    patience: AtomicI32,
    bytes: AtomicU64,
    items: AtomicU32,
    /// Items of the running batch that are written, or gone, and not over yet.
    ahead: AtomicU32,
    /// Whose bytes are counted.
    counted: Vec<AtomicBool>,
    /// The job was found in the journal and not begun just now.
    resumed: bool,
    /// What a file was at the moment it was renamed.
    now: HashMap<usize, Stamp>,
    all_bytes: u64,
    /// Which items copy a file, by its folder and name.
    readers: HashMap<(u32, Vec<u16>), Vec<usize>>,
    /// Which item renames a file, by the same.
    movers: HashMap<(u32, Vec<u16>), usize>,
    /// Drives without which the job is closed, because the user has ended it.
    absent: HashMap<VolumeId, Trouble>,
    /// Items with something to say that is not on record yet.
    unsaid: BTreeSet<usize>,
    /// Items of which something lies under its temporary name, and that is not
    /// on record yet.
    begun: Mutex<BTreeSet<usize>>,
    /// It is this job's turn in Windows' engine, for a whole round.
    holds: Arc<AtomicBool>,
    row: Mutex<Row>,
    /// Copies that a drive could not read or write, not on record yet.
    unread: Vec<(u32, Trouble)>,
}
/// Files that failed one after the other because of their drive.
#[derive(Default)]
struct Row {
    count: u32,
    /// Those that were counted. Each fails once, wherever that is seen.
    seen: HashSet<usize>,
    /// There were too many. What goes well after that had begun before.
    over: bool,
}
/// The turn of a job in Windows' engine, for one round. Over when this goes.
struct Inside<'a> {
    turn: Option<Box<dyn Any>>,
    holds: Arc<AtomicBool>,
    watch: &'a dyn Watch,
}
impl Drop for Inside<'_> {
    fn drop(&mut self) {
        if self.turn.take().is_some() {
            self.holds.store(false, Relaxed);
            self.watch.inside(false)
        }
    }
}
/// Whether this is still that file, as far as the drive can tell.
fn is_it(now: &Look, was: &Stamp) -> bool {
    now.stamp.same_file(was) || (was.id == 0 && now.stamp.unchanged(was))
}
/// Whether a new worker may believe this note of an earlier one. Where
/// something lies now is looked at again.
fn lasts(note: &Note, item: &Item, state: &State) -> bool {
    match note {
        Note::InUse | Note::Newer | Note::Mark | Note::Named(_) | Note::OldNamed(_) => true,
        Note::Streams => item.act != Act::Folder,
        // About the old file of this item, that is seen again. About another
        // one that went by mistake, nothing else tells.
        // Its name went to somebody else, and the new file has another one.
        Note::OldInBin(Trouble::Taken) => true,
        Note::OldInBin(_) => state.bin.is_none() && item.back.is_none(),
        _ => false,
    }
}
/// The bytes that have to be written for this one.
fn to_write(item: &Item) -> u64 {
    if matches!(item.act, Act::Copy | Act::Carry) {
        item.size
    } else {
        0
    }
}
/// A drive that is gone: somebody has looked.
const GONE: Fault = Fault {
    call: Call::Folder,
    code: AWAY,
    target: false,
};
/// What Windows says of an order that the user has ended.
const ENDED: Fault = Fault {
    call: Call::Shell,
    code: 1223,
    target: false,
};

/// A source that is open, with every stream that has to go along.
struct Held {
    file: File,
    streams: Vec<(Stream, File)>,
    /// All that it had when it was opened. Others can add more meanwhile, and
    /// then it does not go.
    all: Vec<Stream>,
}
/// An old file that is to be set aside, still at its name.
struct Aside {
    n: usize,
    at: Arc<Folder>,
    name: Name,
    old: Old,
    /// The folder it waits in from then on.
    home: Arc<Folder>,
    /// Nothing while the job waits for its turn.
    file: Option<File>,
    /// The hash of everything in it.
    is: [u8; 32],
}
/// One new file on its way.
struct New {
    n: usize,
    held: Option<Held>,
    temp: File,
    stamp: Stamp,
    again: Option<Stamp>,
    /// It was written before and is on record.
    old_news: bool,
}

fn each<T: Send, R: Send>(threads: usize, items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    if threads <= 1 || items.len() < 2 {
        return items.into_iter().map(f).collect();
    }
    let count = items.len();
    let queue = Mutex::new(items.into_iter().enumerate());
    let done = Mutex::new((0..count).map(|_| None).collect::<Vec<Option<R>>>());
    std::thread::scope(|s| {
        for _ in 0..threads.min(count) {
            s.spawn(|| loop {
                let Some((n, item)) = queue.lock().unwrap().next() else {
                    return;
                };
                let r = f(item);
                done.lock().unwrap()[n] = Some(r);
            });
        }
    });
    done.into_inner()
        .unwrap()
        .into_iter()
        .map(|r| r.expect("every item was taken"))
        .collect()
}

impl<'a> Run<'a> {
    pub fn new(
        sys: &'a dyn Sys,
        journal: &'a Mutex<Journal>,
        watch: &'a dyn Watch,
        id: JobId,
        sofar: Option<Sofar>,
        resumed: bool,
    ) -> Option<Self> {
        let job = journal.lock().unwrap().job(id)?.clone();
        let count = job.plan.items.len();
        let said = |(item, state): (&Item, &State)| {
            let notes = state.notes.iter();
            notes.filter(|n| lasts(n, item, state)).cloned().collect()
        };
        let sofar = sofar
            .filter(|s| s.ends.len() == count)
            .unwrap_or_else(|| Sofar {
                notes: job.plan.items.iter().zip(&job.state).map(said).collect(),
                ..Sofar::new(count)
            });
        let mut readers: HashMap<_, Vec<usize>> = HashMap::new();
        let mut movers = HashMap::new();
        for (n, item) in job.plan.items.iter().enumerate() {
            let Some(from) = &item.from else { continue };
            let key = (from.folder, from.name.fold());
            match item.act {
                Act::Copy => readers.entry(key).or_default().push(n),
                Act::Rename => {
                    movers.insert(key, n);
                }
                _ => {}
            }
        }
        // What was over before a question was asked is over now.
        let over = |n: &usize| sofar.ends[*n].is_some();
        let bytes = (0..count)
            .filter(over)
            .map(|n| to_write(&job.plan.items[n]));
        Some(Self {
            readers,
            movers,
            now: HashMap::new(),
            all_bytes: job.plan.items.iter().map(to_write).sum(),
            bytes: AtomicU64::new(bytes.sum()),
            items: AtomicU32::new((0..count).filter(over).count() as u32),
            ahead: AtomicU32::new(0),
            counted: (0..count).map(|n| AtomicBool::new(over(&n))).collect(),
            sys,
            journal,
            watch,
            job,
            sofar,
            pins: HashMap::new(),
            patience: AtomicI32::new(PATIENCE_ALL),
            resumed,
            absent: HashMap::new(),
            unsaid: BTreeSet::new(),
            begun: Mutex::default(),
            holds: Arc::default(),
            row: Mutex::default(),
            unread: vec![],
        })
    }
    /// From wherever the job is to where it can come. With what is known of it,
    /// if it can go on from there as if it had never stopped.
    pub fn go(mut self) -> (Outcome, Option<Sofar>) {
        let halt = loop {
            break match self.all() {
                Ok(outcome) => return (outcome, Some(self.sofar)),
                Err(Halt::Failing) if self.drives_gone().is_empty() => match self.let_alone() {
                    Ok(true) => continue,
                    Ok(false) => return (Outcome::Halted(Trouble::Failing), Some(self.sofar)),
                    Err(halt) => halt,
                },
                Err(Halt::Away | Halt::Failing) => {
                    match self.name_begun().and_then(|()| self.give_up()) {
                        Ok(true) => continue,
                        Ok(false) => Halt::Away,
                        Err(halt) => halt,
                    }
                }
                Err(halt) => halt,
            };
        };
        let why = match halt {
            Halt::Journal(f) => Trouble::Journal(f.code),
            // Its files have their names, and it does not say that it keeps
            // them. The drive is there, so nobody has to look for it.
            Halt::Flush(f) if f.is_the_drive() => Trouble::Failing,
            Halt::Flush(f) => f.into(),
            // Whoever hears "gone" would look for a drive that is there.
            Halt::Away | Halt::Failing => match self.drives_gone().into_values().next() {
                Some(why) => why,
                None => Trouble::Gone,
            },
            Halt::Leave => Trouble::Left,
        };
        (Outcome::Halted(why), None)
    }
    /// A drive that is there fails for one file after the other, and nothing
    /// more is asked of it. True when the user has ended the job: then nothing
    /// is begun any more, so nothing has to wait. Else what is done goes to the
    /// disk, for it may take days until somebody has seen to that drive. Only
    /// then is it on record that it waits: no worker looks after it any more
    /// before the user says so.
    fn let_alone(&mut self) -> Go<bool> {
        self.row = Mutex::default();
        if self.job.cancelled || self.watch.stop() {
            return Ok(true);
        }
        self.put(vec![])?;
        self.flush_drives(Step::FlushEnd, 0..self.job.plan.items.len())?;
        self.put(vec![Record::Fails(true)])?;
        Ok(false)
    }
    /// What became of a file, for the question whether its drive fails for one
    /// after the other.
    fn saw<T>(&self, n: usize, said: &Result<T, Trouble>) {
        let mut row = self.row.lock().unwrap();
        match said {
            Ok(_) => row.count = 0,
            Err(Trouble::Broken(..)) if row.seen.insert(n) => row.count += 1,
            Err(_) => {}
        }
        row.over |= row.count >= IN_A_ROW
    }
    /// Nothing more is begun. What is in hand comes to its end, or what is good
    /// of it would have to be read once more.
    fn fails(&self) -> bool {
        self.row.lock().unwrap().over
    }
    /// The next step for files that are in hand already. What failed before it
    /// is not held against them, and is only said again when it is over: with
    /// what this returns, to `end_step`.
    fn begin_step(&self) -> bool {
        let mut row = self.row.lock().unwrap();
        row.count = 0;
        std::mem::take(&mut row.over)
    }
    fn end_step(&self, before: bool) {
        self.row.lock().unwrap().over |= before
    }
    /// Asked before every part of the work.
    fn goes_well(&self) -> Go {
        if self.fails() {
            return Err(Halt::Failing);
        }
        Ok(())
    }
    /// All parts are through. Files that were not begun wait for the user, and
    /// where every one was tried there is nothing to wait for.
    fn all_tried(&mut self) -> Go {
        const FILES: [Act; 7] = [
            Act::Copy,
            Act::Carry,
            Act::Rename,
            Act::Recycle,
            Act::Delete,
            Act::Unmake,
            Act::Restore,
        ];
        if !self.left(&FILES).is_empty() {
            self.goes_well()?
        }
        self.row = Mutex::default();
        Ok(())
    }
    fn all(&mut self) -> Go<Outcome> {
        if let Some(mut ends) = self.job.settled.clone() {
            // Only what was set aside is still to be seen to.
            self.sofar.ends = ends.iter().map(|e| Some(e.end.clone())).collect();
            self.asides_back()?;
            self.clear_aside(&mut ends)?;
            return Ok(Outcome::Settled(ends));
        }
        // On record before anything that may stop here, or it is forgotten.
        self.stopping()?;
        // From here on it can be cut like any other, and is looked after then.
        if self.job.fails {
            self.put(vec![Record::Fails(false)])?
        }
        if self.resumed || self.sofar.unseen.contains(&true) {
            self.look_again()?
        }
        // "Skip" is only offered while the old file stands at its name.
        for n in 0..self.job.state.len() {
            if self.job.state[n].skip
                && self.sofar.ends[n].is_none()
                && self.job.state[n].waiting.is_none()
                && !self.sofar.keep[n]
                && !self.gone(n)
            {
                self.take_back(n, End::Skipped)?;
            }
        }
        self.folders()?;
        // Those that were not made are missing for what goes into them.
        self.goes_well()?;
        self.renames()?;
        self.files()?;
        self.protected()?;
        self.recycle()?;
        self.delete()?;
        self.unmake()?;
        self.restore()?;
        self.all_tried()?;
        self.drive_went()?;
        // A folder's dates come last, so not while something still has to
        // come into it.
        if self.questions().is_empty() {
            self.dress_folders()?;
            self.empty()?;
            self.drive_went()?;
        }
        // Those of before a cut, and those whose round could not see to it.
        let all: Vec<usize> = (0..self.job.plan.items.len()).collect();
        self.old_files_back(&all)?;
        self.asides_back()?;
        self.binned_back(&all)?;
        // Nothing else to write down, so this is only what is to be said.
        self.put(vec![])?;
        self.share_bin()?;
        let questions = self.questions();
        if !questions.is_empty() {
            self.flush_drives(Step::FlushEnd, 0..self.job.plan.items.len())?;
            return Ok(Outcome::Waiting(questions));
        }
        self.settle().map(Outcome::Settled)
    }

    /// What was being written when its drive went away, or came into the list,
    /// stays there as it is. Nobody may even look for it, so the journal says
    /// where it is.
    fn name_begun(&mut self) -> Go {
        let begun = std::mem::take(self.begun.get_mut().unwrap());
        let begun = begun.into_iter().map(|n| n as u32).collect();
        self.put(vec![Record::Stray(begun)])
    }
    /// What came to nothing because its drive went away, or is left alone now,
    /// has not come to its end: the job waits for that drive.
    fn drive_went(&mut self) -> Go {
        let gone = |why: &Trouble| {
            matches!(why, Trouble::Gone | Trouble::Never)
                // Not there, as far as anybody could see, or not to be read.
                || matches!(why, Trouble::Missing | Trouble::Folder | Trouble::Broken(..))
        };
        let stays = |note: &Note| matches!(note, Note::Stays(why) if gone(why));
        let waits = |n: &usize| match &self.sofar.ends[*n] {
            Some(End::Failed(why)) => gone(why),
            Some(_) => self.sofar.notes[*n].iter().any(stays),
            None => false,
        };
        let all: Vec<_> = (0..self.job.plan.items.len()).filter(waits).collect();
        if all.is_empty() || !self.absent.is_empty() {
            return Ok(());
        }
        // A drive that is there and does not work is a trouble like any other.
        let drives = self.drives_gone();
        if all.iter().any(|n| self.is_on(*n, &drives)) {
            return Err(Halt::Away);
        }
        Ok(())
    }
    /// Whether this item comes from one of these drives or goes to one.
    fn is_on(&self, n: usize, drives: &HashMap<VolumeId, Trouble>) -> bool {
        self.why_not(n, drives).is_some()
    }
    fn why_not(&self, n: usize, drives: &HashMap<VolumeId, Trouble>) -> Option<Trouble> {
        let item = self.item(n);
        let folders = item.from.iter().chain(&item.to).map(|a| a.folder as usize);
        let mut why = folders.map(|f| drives.get(&self.job.plan.folders[f].volume));
        why.find_map(|w| w.cloned())
    }
    /// The user has ended it, and a drive of it is not there. That may never
    /// come back, so the job is closed without it. False while a file of the
    /// user's has a name of ours over there, or an old file has made way for
    /// one that is not at its name yet: those are looked after.
    fn give_up(&mut self) -> Go<bool> {
        if !self.job.cancelled && !self.watch.stop() {
            return Ok(false);
        }
        let gone = self.drives_gone();
        if gone.keys().all(|v| self.absent.contains_key(v)) {
            return Ok(false);
        }
        let all: Vec<usize> = (0..self.job.plan.items.len())
            .filter(|n| self.is_on(*n, &gone))
            .collect();
        let between = |n: &usize| {
            let s = &self.job.state[*n];
            let made_way = self.item(*n).old.is_some() && (s.to_bin || s.bin.is_some());
            s.placed.is_none() && (s.aside || s.parking || made_way)
        };
        if takes(self.sys, Step::StaysWithOld) && all.iter().any(between) {
            return Ok(false);
        }
        self.pins.retain(|_, f| !gone.contains_key(&f.volume.id));
        self.absent = gone;
        for n in all {
            if self.sofar.ends[n].is_none() {
                let end = self.without_drive(n)?;
                self.end(n, end)
            }
        }
        Ok(true)
    }
    /// How an item ends that cannot be seen any more: what is certain, and
    /// where something of it is left.
    fn without_drive(&mut self, n: usize) -> Go<End> {
        let (act, s) = (self.item(n).act, self.job.state[n].clone());
        let temp = temporary(self.job.id, n);
        let why = self.why_not(n, &self.absent).unwrap_or(Trouble::Gone);
        Ok(match act {
            Act::Carry if s.placed.is_some() => {
                if let Some(why) = self.source_left(n)? {
                    self.note(n, Note::Stays(why))
                }
                End::Done
            }
            _ if s.placed.is_some() || s.made.is_some() => End::Done,
            // For every other kind that is the old file, and not this one.
            Act::Recycle | Act::Unmake if s.bin.is_some() => End::Done,
            Act::Copy | Act::Carry if s.direct => End::Failed(why),
            // Where the source is out of reach, nobody can say that it is gone,
            // or that it is there: what is whole stays, and is told of.
            Act::Copy | Act::Carry
                if s.safe.is_some() && !self.comes_from_absent(n) && !self.source_there(n)? =>
            {
                End::Failed(Trouble::Half(temp))
            }
            Act::Copy | Act::Carry => {
                let whole = s.safe.is_some();
                if !self.is_absent(n) && !(whole && self.comes_from_absent(n)) {
                    self.drop_temp(n)?
                } else if whole || s.stray {
                    self.note(n, Note::Left(temp))
                }
                End::Cancelled
            }
            Act::Recycle | Act::Delete | Act::Unmake if s.removing || s.to_bin => End::Failed(why),
            // Those have no record before they are done.
            Act::Rename | Act::Restore => End::Failed(why),
            _ => End::Cancelled,
        })
    }
    /// The drive this item goes to is given up.
    fn is_absent(&self, n: usize) -> bool {
        self.is_given_up(self.item(n).to.as_ref())
    }
    fn comes_from_absent(&self, n: usize) -> bool {
        self.is_given_up(self.item(n).from.as_ref())
    }
    fn is_given_up(&self, at: Option<&At>) -> bool {
        at.is_some_and(|at| {
            let place = &self.job.plan.folders[at.folder as usize];
            self.absent.contains_key(&place.volume)
        })
    }

    // --- small things ----------------------------------------------------

    /// On record and on the disk, together with what there is to say by now.
    fn put(&mut self, mut records: Vec<Record>) -> Go {
        let unsaid = self.unsaid.iter();
        let noted = unsaid.map(|n| (*n as u32, self.sofar.notes[*n].clone()));
        records.insert(0, Record::Noted(noted.collect()));
        records.push(Record::Broken(self.unread.clone()));
        let has = |r: &Record| match r {
            Record::Safe(i) | Record::InPlace(i) | Record::Made(i) | Record::Again(i) => {
                !i.is_empty()
            }
            Record::Proven(i)
            | Record::ToBin(i)
            | Record::Parking(i)
            | Record::Removing(i)
            | Record::Stray(i)
            | Record::Making(i)
            | Record::NotGone(i)
            | Record::Direct(i) => !i.is_empty(),
            Record::Noted(i) => !i.is_empty(),
            Record::Aside(i) => !i.is_empty(),
            Record::InBin(i) | Record::SourceBinned(i) => !i.is_empty(),
            Record::Waiting(i) => !i.is_empty(),
            Record::Answered(i) => !i.is_empty(),
            Record::Broken(i) => !i.is_empty(),
            _ => true,
        };
        let has = |r: &Record| has(r) && written(self.sys, r);
        let records: Vec<_> = records.into_iter().filter(has).collect();
        if records.is_empty() {
            return Ok(());
        }
        self.journal
            .lock()
            .unwrap()
            .put(self.job.id, &records)
            .map_err(Halt::Journal)?;
        for r in records {
            self.job.take(r);
        }
        self.unsaid.clear();
        self.unread.clear();
        Ok(())
    }
    fn item(&self, n: usize) -> &Item {
        &self.job.plan.items[n]
    }
    fn from(&self, n: usize) -> At {
        self.item(n)
            .from
            .clone()
            .expect("this kind of item has a source")
    }
    fn to(&self, n: usize) -> At {
        self.item(n)
            .to
            .clone()
            .expect("this kind of item has a target")
    }
    fn end(&mut self, n: usize, end: End) {
        if self.sofar.ends[n].replace(end).is_none() {
            *self.items.get_mut() += 1;
            let ahead = self.ahead.get_mut();
            *ahead = ahead.saturating_sub(1)
        }
        self.count(n);
        self.tell(false)
    }
    /// All there was to write for this one is written, or never will be.
    fn count(&self, n: usize) {
        if !self.counted[n].swap(true, Relaxed) {
            self.bytes.fetch_add(to_write(self.item(n)), Relaxed);
        }
    }
    /// One more of a batch is done, as far as it goes without the others.
    fn is_ahead(&self, n: usize) {
        self.count(n);
        self.ahead.fetch_add(1, Relaxed);
        self.tell(false)
    }
    fn fail(&mut self, n: usize, why: impl Into<Trouble>) {
        let why = why.into();
        // It was not even tried, and is still to be done.
        if why == Trouble::Failing {
            return;
        }
        // Of one of before the drive was not asked just now.
        if self.job.state[n].broken.is_none() {
            self.saw(n, &Err::<(), _>(why.clone()))
        }
        // The user said stop, here or to Windows' question for an
        // administrator.
        self.end(
            n,
            if by_user(&why) {
                End::Cancelled
            } else {
                End::Failed(why)
            },
        )
    }
    fn note(&mut self, n: usize, note: Note) {
        if !self.sofar.notes[n].contains(&note) {
            self.sofar.notes[n].push(note);
            self.unsaid.insert(n);
        }
    }
    /// These are not so any more.
    fn unsay(&mut self, n: usize, what: impl Fn(&Note) -> bool) {
        let notes = &mut self.sofar.notes[n];
        let before = notes.len();
        notes.retain(|note| !what(note));
        if notes.len() < before {
            self.unsaid.insert(n);
        }
    }
    fn tell(&self, checking: bool) {
        self.watch.progress(Progress {
            items: self.items.load(Relaxed) + self.ahead.load(Relaxed),
            all_items: self.job.plan.items.len() as u32,
            bytes: self.bytes.load(Relaxed),
            all_bytes: self.all_bytes,
            checking,
        })
    }
    /// Items of these kinds that are still to be done.
    fn left(&self, acts: &[Act]) -> Vec<usize> {
        let open =
            |n: &usize| self.sofar.ends[*n].is_none() && self.job.state[*n].waiting.is_none();
        (0..self.job.plan.items.len())
            .filter(open)
            .filter(|n| acts.contains(&self.item(*n).act))
            .collect()
    }
    /// The old file is on its way out: this item only goes on.
    fn forward(&self, n: usize) -> bool {
        let s = &self.job.state[n];
        self.sofar.keep[n] || s.to_bin || s.aside || s.parking || s.placed.is_some()
    }
    /// Whether the user has ended it. Written down once.
    fn stopping(&mut self) -> Go<bool> {
        if !self.job.cancelled && self.watch.stop() {
            self.put(vec![Record::Cancelled])?;
        }
        self.leaving()?;
        Ok(self.job.cancelled)
    }
    /// Only where the program could be killed as well, and always before a
    /// step that was broken off for this is taken for one that failed.
    fn leaving(&self) -> Go {
        if self.leaves() {
            return Err(Halt::Leave);
        }
        Ok(())
    }
    /// The program has to end. Not in the middle of a round: names are missing
    /// there, and the next worker would have to wait for its turn first.
    fn leaves(&self) -> bool {
        !self.holds.load(Relaxed) && self.watch.leave()
    }
    /// A copy or a comparison goes on. Once an old file is on its way out it
    /// does so whatever the user says.
    fn goes_on(&self, n: usize) -> bool {
        (!self.watch.stop() || self.forward(n)) && !self.leaves()
    }
    /// One of the plan's folders, held open until the end or until `unpin`.
    fn folder(&mut self, n: u32, will: Will) -> Go<Res<Arc<Folder>>> {
        if let Some(f) = self.pins.get(&(n, will)) {
            return Ok(Ok(f.clone()));
        }
        let place = &self.job.plan.folders[n as usize];
        match self.absent.get(&place.volume) {
            Some(Trouble::Never) => return Ok(Err(Fault::new(Call::Folder, REFUSED))),
            Some(_) => return Ok(Err(GONE)),
            None => {}
        }
        let f = reach(self.sys, place, will).map_err(|_| Halt::Away)?;
        Ok(f.map(|f| {
            let f = Arc::new(f);
            self.pins.insert((n, will), f.clone());
            f
        }))
    }
    /// Drives of this job that it cannot have now, and why.
    fn drives_gone(&self) -> HashMap<VolumeId, Trouble> {
        let (mut seen, mut gone) = (HashSet::new(), HashMap::new());
        let changes = self.drives_changed();
        for p in &self.job.plan.folders {
            if !seen.insert(p.volume) {
                continue;
            }
            // One may be read and never changed.
            let will = if changes.contains(&p.volume) {
                Will::Take
            } else {
                Will::Read
            };
            if let Err(why) = reach(self.sys, p, will) {
                gone.insert(p.volume, why);
            }
        }
        gone
    }
    /// Drives on which this job gives or takes a name.
    fn drives_changed(&self) -> HashSet<VolumeId> {
        let of = |item: &'_ Item| {
            // A source that is only read stays as it was.
            let reads = matches!(item.act, Act::Copy | Act::Folder);
            let from = item.from.as_ref().filter(|_| !reads);
            [from, item.to.as_ref()].map(|at| at.map(|at| at.folder as usize))
        };
        let folders = self.job.plan.items.iter().flat_map(of).flatten();
        folders.map(|f| self.job.plan.folders[f].volume).collect()
    }
    /// "Not there" is also what Windows says when the whole drive is gone. An
    /// open folder can be found by its path as long as its drive is there.
    fn told(&self, fault: Fault, at: &Folder) -> Fault {
        if fault.why() != Why::Missing {
            return fault;
        }
        match self.sys.folder(&at.place, Will::Read) {
            Err(f) if f.why() == Why::Missing => GONE,
            // Or it is there, and this folder cannot be read any more.
            Err(f) if f.is_the_drive() => f,
            _ => fault,
        }
    }
    /// A folder that is held open can neither be renamed nor removed.
    fn unpin(&mut self) {
        self.pins.clear()
    }
    /// The folder, or the item has failed. It is not even tried, and still to be
    /// done, when the drive fails for one after the other.
    fn folder_for(&mut self, n: usize, at: u32, will: Will) -> Go<Option<Arc<Folder>>> {
        if self.fails() {
            return Ok(None);
        }
        match self.folder(at, will)? {
            Ok(f) => Ok(Some(f)),
            Err(f) => {
                self.fail(n, f);
                Ok(None)
            }
        }
    }
    /// Through Windows' own engine. For all but a copy that is one at a time in
    /// all of Sable: the user hears when this job waits for another one, for as
    /// long as that takes, and can end it up to the moment before the order is
    /// given. Then nothing is done, and each has ended as `Cancelled`.
    fn windows(
        &self,
        orders: &[Order],
        asking: bool,
        must: Must,
        told: ToldOfAll,
    ) -> Go<Vec<Res<Arrived>>> {
        let copies = matches!(orders.first(), Some(Order::Copy { .. }));
        // Whoever has said no need not wait for each of a hundred.
        if !self.may(false, must) {
            self.leaving()?;
            return Ok(orders.iter().map(|_| Err(ENDED)).collect());
        }
        let may = |waiting| {
            let may = self.may(waiting, must);
            if may && !waiting && !copies {
                self.watch.inside(true)
            }
            may
        };
        let r = self.sys.shell(orders, asking, told, &may);
        if !copies && !self.holds.load(Relaxed) {
            self.watch.inside(false)
        }
        if r.iter().any(|r| r.as_ref().is_err_and(is_cancelled)) {
            self.leaving()?
        }
        Ok(r)
    }
    /// Whether the job may go into Windows' engine, or wait for that.
    fn may(&self, waiting: bool, must: Must) -> bool {
        if waiting {
            self.watch.waits()
        }
        match must {
            Must::No => !self.watch.stop() && !self.leaves(),
            Must::Go => !self.leaves(),
            Must::Now => true,
        }
    }
    /// Wait until it is this job's turn in Windows' engine, and keep it for a
    /// whole round of steps that belong together: an old file goes, the new one
    /// gets its name. A name is missing in between, and that may not last as
    /// long as somebody else has a question of Windows on the screen. So
    /// whoever has to wait has not begun, and ends as if nothing had been.
    ///
    /// Nothing when the user has ended the job meanwhile. When it is not
    /// `needed`, or the job has its turn already, there is nothing to wait for.
    fn round(&self, needed: bool, must: Must) -> Go<Option<Inside<'a>>> {
        let mut inside = self.outside();
        if needed && !self.holds.load(Relaxed) && takes(self.sys, Step::OneRound) {
            if self.may(false, must) {
                inside.turn = self.sys.turn(&|waiting| self.may(waiting, must))
            }
            if inside.turn.is_none() {
                self.leaving()?;
                return Ok(None);
            }
            self.holds.store(true, Relaxed);
            self.watch.inside(true)
        }
        Ok(Some(inside))
    }
    /// For what does not need the turn.
    fn outside(&self) -> Inside<'a> {
        Inside {
            turn: None,
            holds: self.holds.clone(),
            watch: self.watch,
        }
    }
    /// The same for the copies of these items, one order for each. Windows says
    /// how far it is, and that is passed on.
    fn all_by_windows(
        &self,
        items: &[usize],
        orders: &[Order],
        asking: bool,
        must: Must,
        goes_on: &(dyn Fn() -> bool + Sync),
    ) -> Go<Vec<Res<Arrived>>> {
        let (bytes, ahead) = (self.bytes.load(Relaxed), self.ahead.load(Relaxed));
        let all: u64 = items.iter().map(|n| to_write(self.item(*n))).sum();
        let told = |done: u64, said: u32| {
            self.bytes.store(bytes + done.min(all), Relaxed);
            self.ahead.store(ahead + said, Relaxed);
            self.tell(false);
            goes_on()
        };
        let said = self.windows(orders, asking, must, &told);
        self.bytes.store(bytes, Relaxed);
        items.iter().for_each(|n| self.count(*n));
        self.ahead.store(ahead + items.len() as u32, Relaxed);
        said
    }
    /// Again and again while somebody has it open, for two seconds.
    fn patiently<T>(&self, mut f: impl FnMut() -> Res<T>) -> Res<T> {
        let mut waited = 0;
        loop {
            match f() {
                Err(fault)
                    if fault.why() == Why::Busy
                        && waited < PATIENCE
                        && self.patience.load(Relaxed) > 0 =>
                {
                    let step = 100;
                    self.sys.wait(step);
                    waited += step;
                    self.patience.fetch_sub(step as i32, Relaxed);
                }
                r => return r,
            }
        }
    }
    /// The trouble, with the name of who holds the file.
    fn who(&self, fault: Fault, at: &Folder, name: &Name) -> Trouble {
        match fault.why() {
            Why::Busy => Trouble::Busy(self.sys.holders(at, name)),
            _ => self.told(fault, at).into(),
        }
    }
    fn there(&self, at: &Folder, name: &Name) -> Res<Option<Look>> {
        let found = self.patiently(|| self.sys.open(at, name, How::Look));
        match found.map_err(|f| self.told(f, at)) {
            Ok(f) => Ok(Some(f.look)),
            Err(f) if f.why() == Why::Missing => Ok(None),
            Err(f) => Err(f),
        }
    }
    /// This has to be asked.
    fn wait_for(&mut self, n: usize, clash: Clash) -> Go {
        self.put(vec![Record::Waiting(vec![(n as u32, clash)])])
    }
    /// Something other than a name is in the way. When the drive is gone, that
    /// is nothing to ask about.
    fn stuck(&mut self, n: usize, fault: Fault, at: &Folder) -> Go {
        let fault = self.told(fault, at);
        self.unless_gone(&fault.into())?;
        self.saw(n, &Err::<(), _>(fault.into()));
        self.wait_for(n, Clash::Stuck(fault.code))
    }
    /// The job stops here when this trouble is that a drive went away. One look
    /// at each of them says so, for a drive that cannot read a file gives the
    /// same number.
    fn unless_gone(&self, why: &Trouble) -> Go {
        let away = matches!(
            why,
            Trouble::Gone | Trouble::Missing | Trouble::Never | Trouble::Broken(..)
        );
        let may_be = away && self.absent.is_empty();
        if may_be && !self.drives_gone().is_empty() {
            return Err(Halt::Away);
        }
        Ok(())
    }
    /// Somebody took the name meanwhile: ask, when the rest is done.
    fn late(&mut self, n: usize, at: &Folder, name: &Name) -> Go {
        let (there, room) = (self.there(at, name), self.sys.bin(at));
        if let Some(fault) = there.err().or(room.err()) {
            self.unless_gone(&fault.into())?
        }
        let there = there.ok().flatten().unwrap_or_default();
        // Yes will be for this very file.
        self.sofar.shown[n] = prove::shown(self.sys, at, name, &there).ok();
        let folder = there.directory() || self.item(n).folder;
        let room = room.unwrap_or(BinRoom { on: false, free: 0 });
        let undo = room.on && room.free >= there.stamp.size && fits_bin(&at.dos.join(name.os()));
        self.wait_for(
            n,
            Clash::Taken(there.stamp.size, there.written, folder, undo),
        )
    }
    /// Each of them was asked about by itself. Old files can go to the bin only
    /// if all of them fit, as in a plan.
    fn share_bin(&mut self) -> Go {
        let mut need: HashMap<VolumeId, (u64, Vec<(usize, Clash)>)> = HashMap::new();
        for n in 0..self.job.state.len() {
            let Some(Clash::Taken(size, written, false, true)) = self.job.state[n].waiting else {
                continue;
            };
            if let (None, Some(to)) = (&self.sofar.ends[n], &self.item(n).to) {
                let volume = self.job.plan.folders[to.folder as usize].volume;
                let all = need.entry(volume).or_default();
                all.0 += size;
                all.1.push((n, Clash::Taken(size, written, false, false)))
            }
        }
        for (_, (size, all)) in need {
            if all.len() < 2 || !takes(self.sys, Step::RoomInBin) {
                continue;
            }
            let folder = self.folder(self.to(all[0].0).folder, Will::Read)?;
            let room = folder.and_then(|at| self.sys.bin(&at));
            if !room.is_ok_and(|room| room.on && room.free >= size) {
                let all = all.into_iter().map(|(n, clash)| (n as u32, clash));
                self.put(vec![Record::Waiting(all.collect())])?
            }
        }
        Ok(())
    }
    /// The old file is in the bin or aside: there is no way back.
    fn gone(&self, n: usize) -> bool {
        let s = &self.job.state[n];
        // What was to be set aside may still be where it was.
        let left = || {
            let (Some(old), Some(to)) = (self.item(n).old, &self.item(n).to) else {
                return false;
            };
            let at = self
                .sys
                .folder(&self.job.plan.folders[to.folder as usize].place, Will::Read);
            !at.is_ok_and(|at| {
                self.there(&at, &self.first(n))
                    .is_ok_and(|l| l.is_some_and(|l| l.stamp.unchanged(&old.stamp)))
            })
        };
        s.bin.is_some() || self.sofar.parked[n] || (s.aside && left())
    }
    /// What stands at this name, by the name it has on the disk.
    fn own_name(&self, at: &At) -> Option<At> {
        let place = &self.job.plan.folders[at.folder as usize];
        let home = reach(self.sys, place, Will::Read).ok()?.ok()?;
        let file = self.sys.open(&home, &at.name, How::Look).ok()?;
        let name = self.sys.name(&file).ok()?;
        Some(At { name, ..*at })
    }
    fn questions(&self) -> Vec<Question> {
        let open = |n: &usize| self.sofar.ends[*n].is_none();
        // One question for all that need an administrator, at the first of them.
        let asks = |n: &usize| matches!(self.job.state[*n].waiting, Some(Clash::Asks(_)));
        let all = || (0..self.job.state.len()).filter(open);
        let first = all().find(asks);
        let shown = |at: &At| {
            self.job.plan.folders[at.folder as usize]
                .shown
                .join(at.name.os())
        };
        let ask = |n: usize| {
            let clash = self.job.state[n].waiting.clone()?;
            let item = self.item(n);
            // Windows' engine in a protected folder can add, and not replace.
            // And what may have its name already gets no other one.
            let can = |a: &&Answer| match a {
                Answer::Replace => item.writer != Writer::Asking,
                Answer::Both => !self.sofar.unseen[n],
                _ => true,
            };
            let own = item
                .to
                .as_ref()
                .filter(|_| matches!(clash, Clash::Taken(..)));
            let own = own.and_then(|at| self.own_name(at));
            let to = own.as_ref().or(item.to.as_ref()).map(shown);
            // The answer is for all of them.
            let gone = match clash {
                Clash::Asks(_) => all().filter(asks).any(|n| self.sofar.parked[n]),
                _ => self.gone(n),
            };
            Some(Question {
                id: n as u32,
                from: item
                    .from
                    .as_ref()
                    .map(shown)
                    .or(to.clone())
                    .unwrap_or_default(),
                to,
                answers: {
                    // What could not be recognized as the file that was shown
                    // would only be asked about again.
                    let known = self.sofar.shown[n].is_some();
                    let fits = |a: &&Answer| **a != Answer::Replace || known;
                    let all = clash.answers(gone).iter();
                    all.filter(can).filter(fits).copied().collect()
                },
                clash,
            })
        };
        all()
            .filter(|n| !asks(n) || first == Some(*n))
            .filter_map(ask)
            .collect()
    }

    // --- what was cut ----------------------------------------------------

    /// Look at every item that has no end, and bring it to a place from where
    /// the ordinary way goes on.
    fn look_again(&mut self) -> Go {
        // Only the last worker may have gone, and the disk still has to write
        // what it did. What is seen here goes on record.
        if self.resumed {
            self.flush_drives(Step::FlushFirst, 0..self.job.plan.items.len())?
        }
        let mut made = vec![];
        for n in 0..self.job.plan.items.len() {
            let unseen = std::mem::take(&mut self.sofar.unseen[n]);
            if self.sofar.ends[n].is_some() || !(self.resumed || unseen) {
                continue;
            }
            // What waited is looked at again: its name may be free by now.
            self.job.state[n].waiting = None;
            // Its drive could not read or write it, and nobody has asked for
            // it once more. What is whole of one that is gone goes on.
            if let Some(why) = self.job.state[n].broken.clone() {
                if !self.alone(n)? {
                    self.came_to_nothing(n, why)?;
                    continue;
                }
            }
            match self.item(n).act {
                Act::Copy | Act::Carry if self.item(n).writer == Writer::Asking => {
                    self.direct_again(n)?
                }
                Act::Copy | Act::Carry => self.file_again(n)?,
                Act::Rename => self.rename_again(n)?,
                Act::Recycle | Act::Delete | Act::Unmake => self.away_again(n)?,
                Act::Restore if self.job.state[n].placed.is_some() => self.end(n, End::Done),
                Act::Restore => {
                    let to = self.to(n);
                    let back = self
                        .item(n)
                        .back
                        .clone()
                        .expect("Restore has something in the bin");
                    match self.folder(to.folder, self.will(n))? {
                        Ok(f) => {
                            self.not_gone(n, &f)?;
                            if self
                                .there(&f, &to.name)
                                .ok()
                                .flatten()
                                .is_some_and(|l| l.stamp.same_file(&back.stamp))
                            {
                                self.put(vec![Record::InPlace(vec![(n as u32, back.stamp)])])?;
                                self.end(n, End::Done)
                            }
                        }
                        // This job has still to make it.
                        Err(f) if f.why() == Why::Missing => {}
                        Err(f) => self.fail(n, f),
                    }
                }
                // Nothing goes on that removes, once the user is not there.
                Act::Empty if self.job.plan.kind.removes() => {
                    let from = self.from(n);
                    let there = match self.folder(from.folder, Will::Take)? {
                        Ok(f) => self.there(&f, &from.name).map(|l| l.is_some()),
                        Err(f) if f.why() == Why::Missing => Ok(false),
                        Err(f) => Err(f),
                    };
                    self.unpin();
                    match there {
                        Ok(true) => self.fail(n, Trouble::Left),
                        Ok(false) => self.end(n, End::Done),
                        Err(f) => self.fail(n, f),
                    }
                }
                Act::Folder if self.job.state[n].making && self.job.state[n].made.is_none() => {
                    made.extend(self.folder_again(n)?.map(|stamp| (n as u32, stamp)))
                }
                Act::Folder | Act::Empty => {}
            }
        }
        self.put(vec![Record::Made(made)])?;
        self.unpin();
        if self.resumed {
            let all = self.would_ask();
            let one = |n: &usize| (*n as u32, Clash::Asks(all.len() as u32));
            self.put(vec![Record::Waiting(all.iter().map(one).collect())])?
        }
        Ok(())
    }
    /// What would have Windows ask for an administrator from here on. Whoever
    /// began the job may be gone by now, so somebody has to say yes first. A
    /// job that was ended asks only for what it cannot leave as it is.
    fn would_ask(&self) -> Vec<usize> {
        let goes_on = |n: usize| {
            let s = &self.job.state[n];
            s.waiting.is_none() && (self.forward(n) || !(self.job.cancelled || s.skip))
        };
        let asks = |n: &usize| self.item(*n).writer == Writer::Asking && goes_on(*n);
        let all = 0..self.job.state.len();
        all.filter(|n| self.sofar.ends[*n].is_none())
            .filter(asks)
            .collect()
    }
    /// The disk would not say how far this item had come. Where a file may be
    /// waiting under a name of ours, the user says when to look once more.
    fn not_seen(&mut self, n: usize, fault: Fault) -> Go {
        self.unless_gone(&fault.into())?;
        let s = &self.job.state[n];
        let (safe, skip) = (s.safe.is_some(), s.skip);
        if s.placed.is_some() {
            // The new file had arrived. What is not known is its source.
            self.note(n, Note::Stays(fault.into()));
            self.end(n, End::Done);
            return Ok(());
        }
        let copy = self.copies(n);
        // Whole or not, there may be no other.
        let alone = copy && !self.source_there(n)? && self.temp_there(n)?;
        if skip && alone {
            // Asked before, and the user will not wait. They hear where it is.
            self.fail(n, Trouble::Half(temporary(self.job.id, n)))
        } else if skip && copy {
            self.drop_temp(n)?;
            self.end(n, End::Skipped)
        } else if skip {
            self.fail(n, fault)
        } else if !copy || safe || alone || self.forward(n) {
            // A rename may have been done, with no record of that yet.
            self.sofar.unseen[n] = true;
            self.wait_for(n, Clash::Stuck(fault.code))?
        } else {
            self.came_to_nothing(n, fault.into())?
        }
        Ok(())
    }
    /// A file of the user's was to go, and the disk does not say whether it did
    /// or where it is. Neither is guessed: the user says when to look again.
    fn not_told(&mut self, n: usize, fault: Fault) -> Go {
        self.unless_gone(&fault.into())?;
        if self.job.state[n].skip {
            self.fail(n, fault);
            return Ok(());
        }
        self.sofar.unseen[n] = true;
        self.wait_for(n, Clash::Stuck(fault.code))
    }
    /// What the disk says about a new file, for the table in `recover`.
    fn file_again(&mut self, n: usize) -> Go {
        let (from, to) = (self.from(n), self.to(n));
        let known = recover::Known {
            carry: self.item(n).act == Act::Carry,
            forward: self.forward(n),
            cancelled: self.job.cancelled || self.job.state[n].skip,
        };
        let target = match self.folder(to.folder, Will::Change)? {
            Ok(f) => f,
            // Not made yet, or gone with all that was in it.
            Err(f) if f.why() == Why::Missing && self.job.state[n].safe.is_none() => return Ok(()),
            // It had arrived. Then somebody took the folder away, and nothing
            // can be proven any more.
            Err(f) if f.why() == Why::Missing && self.job.state[n].placed.is_some() => {
                let there = self
                    .folder(from.folder, Will::Read)?
                    .is_ok_and(|s| self.there(&s, &from.name).is_ok_and(|l| l.is_some()));
                if known.carry && there {
                    self.note(n, Note::Stays(Trouble::Missing))
                }
                self.end(n, End::Done);
                return Ok(());
            }
            Err(f) => return self.not_seen(n, f),
        };
        // It was in its place. A copy is done with that, wherever the user
        // has put it since.
        if self.job.state[n].placed.is_some() && !known.carry {
            self.find_old(n, &target)?;
            self.end(n, End::Done);
            return Ok(());
        }
        let was = self.job.was(n).unwrap_or_default();
        let source = match self.folder(
            from.folder,
            if known.carry { Will::Take } else { Will::Read },
        )? {
            Ok(f) => match self.there(&f, &from.name) {
                Ok(Some(l)) if l.stamp.unchanged(&was) => recover::Source::Same,
                // Most programs save a file as a new one. To copy, that is the
                // file the user sees there.
                Ok(Some(l)) if l.stamp.same_file(&was) || !(known.carry || l.folder()) => {
                    recover::Source::Newer
                }
                Ok(_) => recover::Source::Gone,
                Err(f) => return self.not_seen(n, f),
            },
            Err(f) if f.why() == Why::Missing => recover::Source::Gone,
            Err(f) => return self.not_seen(n, f),
        };
        let safe = self.job.state[n].safe;
        let temp_name = temporary(self.job.id, n);
        let temp = match self.temp_is(n, &target) {
            Ok(temp) => temp,
            Err(f) => return self.not_seen(n, f),
        };
        // Its number says that it is ours, or its content where it has none.
        let is_ours = |l: &Look, s: Stamp| match s.id {
            0 if l.stamp.unchanged(&s) => prove::is(self.sys, &target, &to.name, &s),
            0 => Ok(false),
            _ => Ok(l.stamp.unchanged(&s) || l.stamp.same_file(&s)),
        };
        // Where it went decides what may be answered from here on.
        if self.job.state[n].to_bin {
            self.not_gone(n, &target)?;
            self.find_old(n, &target)?
        }
        let old = self.item(n).old;
        let is_old = |l: &Look| old.is_some_and(|o| l.stamp.unchanged(&o.stamp));
        let at = match self.there(&target, &to.name) {
            Ok(None) => recover::Final::Free,
            // Without IDs it may look like ours. It never began to give way.
            Ok(Some(l)) if l.stamp.id == 0 && !known.forward && is_old(&l) => recover::Final::Old,
            // While the temporary file is there, this is not it.
            Ok(Some(l)) => {
                let ours = match safe.filter(|_| temp != recover::Temp::Whole) {
                    Some(s) => is_ours(&l, s),
                    None => Ok(false),
                };
                match ours {
                    Ok(true) => recover::Final::Ours,
                    Ok(false) if is_old(&l) => recover::Final::Old,
                    Ok(false) => recover::Final::Other,
                    Err(f) => return self.not_seen(n, f.at_target()),
                }
            }
            Err(f) => return self.not_seen(n, f),
        };
        match recover::new_file(known, temp, source, at) {
            recover::Step::Copy => {
                // The source is there. What was begun of it is not a file.
                match self.remove_temp(n, &target) {
                    Ok(true) => {
                        // Before reusing a name, make its removal durable.
                        // Otherwise a second power cut can bring the old ID
                        // back after the journal has recorded the new one.
                        if temp == recover::Temp::Half {
                            self.flush_names(&target)?;
                        }
                        if let (Some(_), Some(was)) = (safe, self.job.was(n)) {
                            self.put(vec![Record::Again(vec![(n as u32, was)])])?
                        }
                    }
                    Ok(false) => self.came_to_nothing(n, Trouble::Taken)?,
                    Err(f) => self.came_to_nothing(n, f.into())?,
                }
            }
            // The ordinary way goes on from a whole temporary file, sends the
            // old one out, and asks when somebody else has the name.
            recover::Step::Name | recover::Step::OldThenName | recover::Step::Ask => {}
            step @ (recover::Step::ProveThenRemove | recover::Step::Keep | recover::Step::Done) => {
                let stamp = safe.expect("ours is known by what is on record");
                if self.job.state[n].placed.is_none() {
                    self.put(vec![Record::InPlace(vec![(n as u32, stamp)])])?;
                }
                self.find_old(n, &target)?;
                if step == recover::Step::ProveThenRemove {
                    self.prove_again(n, &target)?;
                } else if step == recover::Step::Keep {
                    self.note(n, Note::Stays(Trouble::Changed));
                }
                self.end(n, End::Done);
            }
            recover::Step::TakeBack => {
                let end = if self.job.state[n].skip {
                    End::Skipped
                } else {
                    End::Cancelled
                };
                self.drop_temp(n)?;
                self.end(n, end)
            }
            recover::Step::LeaveHalf => self.fail(n, Trouble::Half(temp_name)),
            // It had arrived and its source has gone, as it should.
            recover::Step::Lost if self.job.state[n].placed.is_some() => self.end(n, End::Done),
            recover::Step::Lost if safe.is_none() => self.fail(n, Trouble::Missing),
            recover::Step::Lost | recover::Step::Unclear => self.fail(n, Trouble::Lost),
        }
        Ok(())
    }
    /// After a cut, the removal of a source is never simply carried on.
    fn prove_again(&mut self, n: usize, target: &Folder) -> Go {
        let (from, to) = (self.from(n), self.to(n));
        let Ok(source) = self.folder(from.folder, Will::Take)? else {
            return Ok(());
        };
        let sys = self.sys;
        let was = self.job.was(n).unwrap_or_default();
        let proven = || -> Result<(Held, File), Trouble> {
            let held = self
                .hold(&source, &from.name)
                .map_err(|f| self.who(f, &source, &from.name))?;
            if !held.file.stamp().unchanged(&was) {
                return Err(Trouble::Changed);
            }
            if !self.item(n).loses(&target.volume, &held.all).is_empty() {
                return Err(Trouble::Streams);
            }
            // Open elsewhere: then the folder's flush has to do, and the
            // content is read from the disk in any case. A stick has only the
            // flush of the file itself. Either way it stays open, so that
            // nobody removes it before its source has gone.
            let new = match self.ours(target, &to.name, None) {
                Ok(f) => {
                    self.flush(Step::FlushAgain, &f, Flush::Disk)?;
                    f
                }
                Err(_) if target.volume.lasting_ids() => {
                    let f = sys
                        .open(target, &to.name, How::Read)
                        .map_err(|f| self.who(f, target, &to.name))?;
                    if takes(sys, Step::FlushAgain) {
                        sys.flush_folder(target)?
                    }
                    f
                }
                Err(f) => return Err(self.who(f, target, &to.name)),
            };
            let same = !takes(sys, Step::ProofAgain) || self.proven(n, &held, target, &to.name)?;
            same.then_some((held, new)).ok_or(Trouble::Differs)
        };
        // Somebody has ended the job, before the cut or since. It has arrived,
        // and what it was made from stays as well.
        let proof = match self.job.cancelled || self.watch.stop() {
            true => Err(Trouble::Left),
            false => proven(),
        };
        match proof {
            Err(why) => {
                self.leaving()?;
                self.note(n, Note::Stays(why))
            }
            Ok((held, _new)) => {
                self.put(vec![
                    Record::Proven(vec![n as u32]),
                    Record::Removing(vec![n as u32]),
                ])?;
                // Asked last of all: to write that down takes the disk a while.
                if self.stopping()? {
                    self.note(n, Note::Stays(Trouble::Left))
                } else if let Err(f) = sys.remove(held.file, Some(&held.all)) {
                    self.note(n, Note::Stays(f.into()))
                }
            }
        }
        Ok(())
    }
    fn rename_again(&mut self, n: usize) -> Go {
        let (from, to) = (self.from(n), self.to(n));
        let was = self.item(n).was.unwrap_or_default();
        let s = &self.job.state[n];
        let known = recover::Known {
            carry: false,
            // That it was to be parked keeps nobody from ending it. When it has
            // that name, the disk says so.
            forward: self.sofar.keep[n] || s.to_bin || s.aside,
            cancelled: self.job.cancelled || s.skip,
        };
        // It had arrived. Where the user has put it since is their affair.
        if self.job.state[n].placed.is_some() {
            if let Some(near) = self.near(to.folder)? {
                self.find_old(n, &near)?
            }
            self.end(n, End::Done);
            return Ok(());
        }
        let target = match self.folder(to.folder, self.will(n))? {
            Ok(f) => f,
            Err(f) if f.why() == Why::Missing => return Ok(()),
            Err(f) => return self.not_seen(n, f),
        };
        let source = match self.folder(from.folder, Will::Take)? {
            Ok(f) => Some(f),
            Err(f) if f.why() == Why::Missing => None,
            Err(f) => return self.not_seen(n, f),
        };
        let sys = self.sys;
        let has = |f: Option<&Arc<Folder>>, name: &Name| -> Res<bool> {
            let Some(f) = f else { return Ok(false) };
            match self.there(f, name)? {
                Some(l) if was.id != 0 => Ok(l.stamp.same_file(&was)),
                Some(_) => prove::is(sys, f, name, &was),
                None => Ok(false),
            }
        };
        // A name that differs in case only is the same name to the drive.
        let case = from.folder == to.folder && target.key(&from.name) == target.key(&to.name);
        let at_to = if case {
            self.shown_as(&target, &to.name)
        } else {
            has(Some(&target), &to.name)
        };
        let found = at_to.and_then(|at_to| {
            Ok((
                has(source.as_ref(), &from.name)? && !(case && at_to),
                // Whatever was written into it since: only this job gives that
                // name, and only to this item.
                match &source {
                    Some(f) => self.there(f, &parked(self.job.id, n))?.is_some(),
                    None => false,
                },
                at_to,
            ))
        });
        let found = match found {
            Ok(found) => found,
            Err(f) => return self.not_seen(n, f),
        };
        let is = match found {
            (_, true, _) => recover::Where::Parked,
            (false, false, true) => recover::Where::To,
            (true, false, false) => recover::Where::From,
            (false, false, false) => recover::Where::Nowhere,
            _ => recover::Where::Twice,
        };
        if self.job.state[n].to_bin {
            self.not_gone(n, &target)?;
            self.find_old(n, &target)?
        }
        let old = self.item(n).old;
        let at = match self.there(&target, &to.name) {
            _ if case => recover::Final::Free,
            Ok(None) => recover::Final::Free,
            Ok(Some(l)) if l.stamp.same_file(&was) => recover::Final::Ours,
            Ok(Some(l)) if old.is_some_and(|o| l.stamp.unchanged(&o.stamp)) => recover::Final::Old,
            _ => recover::Final::Other,
        };
        self.sofar.parked[n] = is == recover::Where::Parked;
        match recover::rename(known, is, at) {
            recover::Step::Done => {
                self.put(vec![Record::InPlace(vec![(n as u32, was)])])?;
                self.find_old(n, &target)?;
                self.end(n, End::Done)
            }
            recover::Step::TakeBack => self.end(
                n,
                if self.job.state[n].skip {
                    End::Skipped
                } else {
                    End::Cancelled
                },
            ),
            recover::Step::Lost => self.fail(n, Trouble::Lost),
            recover::Step::Unclear => self.fail(n, Trouble::Unclear),
            _ => {}
        }
        Ok(())
    }
    /// Whether the name stands in the folder in just these letters.
    fn shown_as(&self, at: &Folder, name: &Name) -> Res<bool> {
        Ok(self.sys.list(at)?.iter().any(|e| e.name == *name))
    }
    /// What went is found and written down, so that it can come back. What is
    /// left is left.
    fn away_again(&mut self, n: usize) -> Go {
        let from = self.from(n);
        let was = self.item(n).was.unwrap_or_default();
        let begun = self.job.state[n].removing || self.job.state[n].to_bin;
        let seen = match self.folder(from.folder, Will::Take)? {
            Ok(f) => self.there(&f, &from.name).map(|l| (f, l)),
            // Its folder went after it.
            Err(f) if f.why() == Why::Missing && begun => {
                self.near(from.folder)?.map(|near| (near, None)).ok_or(f)
            }
            Err(f) => Err(f),
        };
        let (f, there) = match seen {
            Ok(seen) => seen,
            Err(f) if begun => return self.not_told(n, f),
            Err(f) => {
                self.fail(n, f);
                return Ok(());
            }
        };
        if there.is_some_and(|l| is_it(&l, &was)) {
            self.fail(n, Trouble::Left);
            return Ok(());
        }
        // It was not this job that took it from its name.
        if !begun {
            self.fail(n, Trouble::Missing);
            return Ok(());
        }
        if self.job.state[n].bin.is_none() {
            let found = match self.patiently(|| self.sys.by_id(&f, was.id)) {
                Ok(found) => found.filter(|f| f.at.stamp.same_file(&was)),
                Err(f) => return self.not_told(n, f),
            };
            match found {
                Some(f) if f.bin => self.put(vec![Record::InBin(vec![(n as u32, f.at)])])?,
                // Nor here: it is still there, under another name.
                Some(_) => {
                    self.fail(n, Trouble::Missing);
                    return Ok(());
                }
                None => {}
            }
        }
        if self.item(n).act == Act::Recycle && self.job.state[n].bin.is_none() {
            self.fail(n, Trouble::Lost)
        } else {
            self.say_if_alone(n);
            self.end(n, End::Done)
        }
        Ok(())
    }
    fn direct_again(&mut self, n: usize) -> Go {
        // Not begun.
        if !self.job.state[n].direct {
            return Ok(());
        }
        let (from, to) = (self.from(n), self.to(n));
        // It was compared, and its source was on its way to the bin.
        let removing = self.job.state[n].removing;
        let (a, b) = match (
            self.folder(from.folder, Will::Read)?,
            self.folder(to.folder, Will::Read)?,
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(f), _) | (_, Err(f)) if removing && f.why() != Why::Missing => {
                return self.not_told(n, f)
            }
            (Err(f), _) | (_, Err(f)) => {
                self.fail(n, f);
                return Ok(());
            }
        };
        let was = self.item(n).was.unwrap_or_default();
        // Or on its way back, for the reason below, when it was cut again.
        let mut back = None;
        if removing {
            back = match self.came_back(&a, &was) {
                Ok(back) => back,
                Err(f) => return self.not_told(n, f),
            }
        }
        if let Some(name) = back.clone().filter(|name| *name != from.name) {
            self.note(n, Note::OldNamed(name))
        }
        if removing && back.is_none() {
            let lies = match (self.job.state[n].source.clone(), self.in_bin(&a, &was)) {
                (Some(source), _) => Some(source),
                (None, Ok(found)) => found,
                (None, Err(f)) => return self.not_told(n, f),
            };
            // Nobody could flush it, so a power cut may have taken it all the
            // same. Then its source comes back.
            if let Some(bin) = &lies {
                if self.same_as_binned(bin, (&b, &to.name)) == Ok(false) {
                    self.wrong_one_back(n, &from, bin)?;
                    self.fail(n, Trouble::Differs);
                    return Ok(());
                }
            }
            let there = match self.there(&a, &from.name) {
                Err(f) if lies.is_none() => return self.not_told(n, f),
                there => there.ok().flatten(),
            };
            if lies.is_some() || !there.is_some_and(|l| is_it(&l, &was)) {
                let lies = lies.map(|at| (n as u32, at)).into_iter().collect();
                self.put(vec![Record::SourceBinned(lies)])?;
                self.note(n, Note::Unproven);
                self.note(n, Note::Binned);
                self.end(n, End::Done);
                return Ok(());
            }
        }
        let source = back.unwrap_or(from.name);
        match prove::same_tree(self.sys, (&a, &source), (&b, &to.name)) {
            Ok(true) => {
                self.note(n, Note::Unproven);
                if self.item(n).act == Act::Carry {
                    self.note(n, Note::Stays(Trouble::Left))
                }
                self.end(n, End::Done)
            }
            Ok(false) => self.fail(n, Trouble::Differs),
            Err(_) => self.fail(n, Trouble::Left),
        }
        Ok(())
    }
    /// Whether this is there and the same as what lies in the bin.
    fn same_as_binned(&self, bin: &Binned, (at, name): (&Folder, &Name)) -> Result<bool, Trouble> {
        if self.there(at, name)?.is_none() {
            return Ok(false);
        }
        let place = bin.place.parent().zip(Name::of(&bin.place));
        let (home, lies) = place.ok_or(Trouble::NotInBin)?;
        let home = self.sys.folder(home, Will::Read)?;
        prove::same_tree(self.sys, (&home, &lies), (at, name))
    }
    /// Any folder on the drive of this one, to ask that drive for an ID.
    fn near(&mut self, folder: u32) -> Go<Option<Arc<Folder>>> {
        let volume = self.job.plan.folders[folder as usize].volume;
        let count = self.job.plan.folders.len() as u32;
        for n in (folder..count).chain(0..folder) {
            if self.job.plan.folders[n as usize].volume == volume {
                if let Ok(f) = self.folder(n, Will::Read)? {
                    return Ok(Some(f));
                }
            }
        }
        let root: PathBuf = self.job.plan.folders[folder as usize]
            .place
            .components()
            .take(2)
            .collect();
        Ok(self
            .sys
            .folder(&root, Will::Read)
            .ok()
            .filter(|f| f.volume.id == volume)
            .map(Arc::new))
    }
    /// Where this file lies in the bin, if it does. A failure is not a no.
    fn in_bin(&self, near: &Folder, stamp: &Stamp) -> Res<Option<Binned>> {
        let found = self.patiently(|| self.sys.by_id(near, stamp.id))?;
        let lies = found.filter(|f| f.bin && f.at.stamp.same_file(stamp));
        Ok(lies.map(|f| f.at))
    }
    /// The name an old file has in its folder. Before a cut it may have come
    /// back under another one, with no time left to write that down.
    fn came_back(&self, at: &Folder, stamp: &Stamp) -> Res<Option<Name>> {
        let found = self.patiently(|| self.sys.by_id(at, stamp.id))?;
        let here = |f: &Found| f.at.place.parent().is_some_and(|p| same_path(p, &at.place));
        let back = found.filter(|f| here(f) && f.at.stamp.same_file(stamp));
        Ok(back.and_then(|f| Name::of(&f.at.place)))
    }
    /// The move to the bin is on record, and the drive has not kept it: the old
    /// file is at its name, and has to go there once more, or may stay. On
    /// record, because the next answer of the user depends on it.
    fn not_gone(&mut self, n: usize, at: &Folder) -> Go {
        let s = &self.job.state[n];
        let (Some(old), true, true) = (self.item(n).old, s.to_bin, s.placed.is_none()) else {
            return Ok(());
        };
        let there = self.there(at, &self.first(n)).ok().flatten();
        if there.is_some_and(|l| l.stamp.same_file(&old.stamp)) {
            self.put(vec![Record::NotGone(vec![n as u32])])?
        }
        Ok(())
    }
    /// Write down where the old file lies, if that was not done in time. When
    /// the disk does not say, only Undo is refused for that later.
    fn find_old(&mut self, n: usize, near: &Folder) -> Go {
        if let Some(old) = self.item(n).old {
            if old.goes == Goes::Bin && self.job.state[n].bin.is_none() {
                if let Ok(Some(at)) = self.in_bin(near, &old.stamp) {
                    self.put(vec![Record::InBin(vec![(n as u32, at)])])?
                }
            }
        }
        Ok(())
    }

    // --- folders ---------------------------------------------------------

    fn folders(&mut self) -> Go {
        let brought = self.brought();
        let new =
            |n: &usize| self.job.state[*n].made.is_none() && !self.is_in(&self.to(*n), &brought);
        let all: Vec<_> = self.left(&[Act::Folder]).into_iter().filter(new).collect();
        self.make(all)
    }
    /// All that lie in no other new one, then what lies in those, and so on: a
    /// folder has its own name before anything is made in it.
    fn make(&mut self, all: Vec<usize>) -> Go {
        let mut rest = all;
        while !rest.is_empty() && !self.stopping()? && !self.fails() {
            let above = |n: &usize| {
                let to = self.to(*n);
                let place = &self.job.plan.folders[to.folder as usize].place;
                (place.clone(), place.join(to.name.os()))
            };
            let new: HashSet<PathBuf> = rest.iter().map(|n| above(n).1).collect();
            let (inner, outer): (Vec<_>, Vec<_>) =
                rest.into_iter().partition(|n| new.contains(&above(n).0));
            for part in outer.chunks(1000) {
                self.make_these(part)?
            }
            rest = inner
        }
        Ok(())
    }
    /// Each is made under a name that only this job knows, its number goes on
    /// record, and then it gets its own name. So whatever has that name after a
    /// cut is ours only if it has this number.
    fn make_these(&mut self, all: &[usize]) -> Go {
        let mut free = vec![];
        let mut flushed = HashSet::new();
        for n in all.iter().copied() {
            let to = self.to(n);
            let above = match self.folder(to.folder, Will::Change)? {
                Ok(f) => f,
                Err(_) => {
                    self.fail(n, Trouble::Folder);
                    continue;
                }
            };
            match self.there(&above, &to.name) {
                Ok(None) => {
                    // Making retires the previous ID. Only do that after the
                    // old staging name is free. A replacement stays put.
                    if self.job.state[n].making && above.volume.lasting_ids() {
                        match self.there(&above, &temporary(self.job.id, n)) {
                            Ok(None) => {}
                            Ok(Some(_)) => {
                                self.fail(n, Trouble::Taken);
                                continue;
                            }
                            Err(f) => {
                                self.fail(n, f);
                                continue;
                            }
                        }
                        // Repair removed the old staging folders together.
                        // Flush once per drive so a cut cannot bring one
                        // back after Safe records its replacement's ID.
                        if flushed.insert(above.volume.id) {
                            self.flush_names(&above)?;
                        }
                    }
                    free.push((n, above, to.name))
                }
                // Another folder came first. It is used, and it is not ours.
                Ok(Some(l)) if l.folder() => {}
                Ok(Some(_)) => self.fail(n, Trouble::Taken),
                Err(f) => self.fail(n, f),
            }
        }
        let making = free.iter().map(|f| f.0 as u32).collect();
        self.put(vec![Record::Making(making)])?;
        let (mut new, mut made) = (vec![], vec![]);
        for (n, above, name) in free {
            if self.stopping()? || self.fails() {
                break;
            }
            if !above.volume.lasting_ids() {
                made.extend(self.make_plainly(n, &above, &name));
                continue;
            }
            let temp = temporary(self.job.id, n);
            let r = self.sys.make_folder(&above, &temp);
            // An existing directory was never ours to remove, even if it
            // appeared between the check above and the create.
            if r.as_ref().is_err_and(|f| f.why() == Why::Taken) {
                self.fail(n, Trouble::Taken);
                continue;
            }
            match r.and_then(|()| self.sys.open(&above, &temp, How::Rename)) {
                Ok(folder) => new.push((n, above, name, folder)),
                Err(f) => {
                    self.drop_folder(n, &above)?;
                    self.fail(n, f)
                }
            }
        }
        let safe = new.iter().map(|it| (it.0 as u32, it.3.stamp()));
        self.put(vec![Record::Safe(safe.collect())])?;
        for (n, above, name, folder) in new {
            let Err(f) = self.sys.rename(&folder, &above, &name) else {
                self.saw(n, &Ok(()));
                made.push((n as u32, folder.stamp()));
                continue;
            };
            drop(folder);
            self.drop_folder(n, &above)?;
            // Again another one came first.
            let is_folder = |l: Option<Look>| l.is_some_and(|l| l.folder());
            let used = f.why() == Why::Taken && self.there(&above, &name).is_ok_and(is_folder);
            if !used {
                self.fail(n, f)
            }
        }
        if !made.is_empty() {
            self.flush_all(Step::FlushMade)?;
        }
        self.put(vec![Record::Made(made)])
    }
    /// Where there are no lasting numbers, one on record would say nothing. And
    /// a stick can lose the new name of a folder and keep what was written in
    /// it since. So it has its own name from the start, and after a cut before
    /// the record of it, it is not taken for ours.
    fn make_plainly(&mut self, n: usize, above: &Folder, name: &Name) -> Option<(u32, Stamp)> {
        let r = self.sys.make_folder(above, name);
        let there = self.there(above, name);
        match (r, there) {
            (Ok(()), Ok(Some(l))) => {
                self.saw(n, &Ok(()));
                return Some((n as u32, l.stamp));
            }
            (Ok(()), Ok(None)) => self.fail(n, Trouble::Missing),
            // Another one came first.
            (Err(f), Ok(Some(l))) if f.why() == Why::Taken && l.folder() => {}
            (Err(f), _) | (_, Err(f)) => self.fail(n, f),
        }
        None
    }
    /// A new folder of ours that did not get its name goes. When it cannot go
    /// now, the job is looked after until it could.
    fn drop_folder(&mut self, n: usize, above: &Folder) -> Go {
        if let Err(f) = self.remove_temp(n, above) {
            self.unless_gone(&f.into())?;
            self.put(vec![Record::Stray(vec![n as u32])])?
        }
        Ok(())
    }
    /// After a cut: the folder that this item has made, if it has its name. One
    /// that only is to be made is no proof that whatever is there is ours, and
    /// without a number nobody can say. What has no name yet goes, and is made
    /// again.
    fn folder_again(&mut self, n: usize) -> Go<Option<Stamp>> {
        let (to, safe) = (self.to(n), self.job.state[n].safe);
        let above = match self.folder(to.folder, Will::Change)? {
            Ok(above) => above,
            Err(f) => {
                // The staging folder can still be there. As in drop_folder,
                // keep its identity for cleanup when the parent opens again.
                if f.why() != Why::Missing {
                    self.unless_gone(&f.into())?;
                    self.put(vec![Record::Stray(vec![n as u32])])?;
                }
                return Ok(None);
            }
        };
        let there = self.there(&above, &to.name).ok().flatten();
        let ours = there.filter(|l| l.folder() && safe.is_some_and(|s| l.stamp.same_file(&s)));
        if ours.is_none() {
            self.drop_folder(n, &above)?
        }
        Ok(ours.map(|l| l.stamp))
    }
    /// Streams, attributes and dates, when everything is inside.
    fn dress_folders(&mut self) -> Go {
        // On record by now if the last word was said while the job waited.
        self.stopping()?;
        for n in self.left(&[Act::Folder]).into_iter().rev() {
            self.goes_well()?;
            let (to, from) = (self.to(n), self.item(n).from.clone());
            let restores = self.job.plan.kind == Kind::Restore;
            if self.job.cancelled || restores {
                // One that this job made and put nothing into goes again.
                let back = match self.job.state[n].made {
                    None => self.job.cancelled,
                    Some(made) => {
                        self.unpin();
                        let source = from.clone().zip(self.item(n).was);
                        match self.take_folder(&to, &made, source, false)? {
                            Ok(true) => true,
                            // Somebody else's has its name. Without IDs nobody
                            // can say that, and it stays.
                            Ok(false) => made.id != 0,
                            // It went before a cut, or with the one above it.
                            Err(Trouble::Missing) => true,
                            Err(Trouble::NotEmpty) => false,
                            Err(why) => {
                                if restores {
                                    self.note(n, Note::Stays(why))
                                }
                                false
                            }
                        }
                    }
                };
                if back {
                    let end = if self.job.cancelled {
                        End::Cancelled
                    } else {
                        End::Nothing
                    };
                    self.end(n, end);
                    continue;
                }
            }
            if self.job.state[n].made.is_some() {
                let target = self.folder(to.folder, Will::Change)?;
                let source = match &from {
                    Some(from) => Some(self.folder(from.folder, Will::Read)?),
                    None => None,
                };
                let dress = self.item(n).dress;
                let source = match (source, &from) {
                    (Some(s), Some(from)) => s
                        .and_then(|s| Ok(self.there(&s, &from.name)?.map(|_| (s, &from.name))))
                        // A source that is gone has given its streams before.
                        .or_else(|f| (f.why() == Why::Missing).then_some(None).ok_or(f)),
                    _ => Ok(None),
                };
                let carried = source.and_then(|source| match (source, &target) {
                    (Some((s, name)), Ok(t)) => self.folder_streams((&s, name), (t, &to.name)),
                    (_, Err(f)) => Err(*f),
                    _ => Ok(()),
                });
                // A source that is to go looks for each of them, and stays.
                if let Err(f) = carried {
                    self.unless_gone(&f.into())?;
                    self.saw(n, &Err::<(), _>(f.into()));
                    self.note(n, Note::Streams)
                }
                let dressed = target.and_then(|t| self.dress_folder(&t, &to.name, dress));
                self.saw(n, &dressed.map_err(Trouble::from));
                if let Err(f) = dressed {
                    self.unless_gone(&f.into())?;
                    self.note(n, Note::Stays(f.into()));
                    let empty = (0..self.job.plan.items.len())
                        .find(|m| self.item(*m).act == Act::Empty && self.item(*m).from == from);
                    if let Some(m) = empty.filter(|m| self.sofar.ends[*m].is_none()) {
                        self.fail(m, f)
                    }
                }
            }
            self.end(n, End::Done)
        }
        Ok(())
    }
    fn dress_folder(&self, at: &Folder, name: &Name, dress: Option<Dress>) -> Res<()> {
        let Some(dress) = dress else {
            return Ok(());
        };
        let to = self.sys.open(at, name, How::Dress)?;
        self.sys.dress(&to, dress)
    }
    fn folder_streams(&self, (a, an): (&Folder, &Name), (b, bn): (&Folder, &Name)) -> Res<()> {
        let sys = self.sys;
        let from = sys.open(a, an, How::Look)?;
        for s in sys.streams(&from)?.iter().filter(|s| !s.main()) {
            if !b.volume.streams {
                return Err(Fault::new(Call::Streams, 50));
            }
            let read = sys.open_stream(a, an, s, How::Read)?;
            let write = match sys.open_stream(b, bn, s, How::New) {
                // From before a cut, and perhaps not on the disk.
                Err(f) if f.why() == Why::Taken => {
                    let there = sys.open_stream(b, bn, s, How::Ours)?;
                    if prove::same(sys, &read, &there, &|_| true)? {
                        self.flush(Step::FlushStream, &there, Flush::Disk)?;
                        continue;
                    }
                    // Half of it can be written over. What somebody else has
                    // put there cannot.
                    if !prove::is_part(sys, &there, &read)? {
                        return Err(f);
                    }
                    there
                }
                r => r?,
            };
            let (mut part, mut at) = (vec![0; 1 << 16], 0);
            loop {
                let n = sys.read(&read, at, &mut part)?;
                if n == 0 {
                    break;
                }
                sys.write(&write, at, &part[..n])?;
                at += n as u64;
            }
            self.flush(Step::FlushStream, &write, Flush::Disk)?;
            let back = sys.open_stream(b, bn, s, How::Disk)?;
            if takes(sys, Step::ProofOfFolder) && !prove::same(sys, &read, &back, &|_| true)? {
                return Err(Fault::new(Call::Read, 23));
            }
        }
        Ok(())
    }
    /// Folders whose content has moved away, or that a copy had made. Only
    /// when there is nothing in them.
    fn empty(&mut self) -> Go {
        // Asked for by name, or left over by what moved out of it.
        let delete = self.job.plan.kind.removes();
        let all = self.left(&[Act::Empty]);
        // Every plan lists the inner ones first.
        for n in all.iter().copied() {
            if self.job.cancelled || self.stopping()? {
                self.end(n, End::Cancelled);
                continue;
            }
            self.goes_well()?;
            self.empty_one(n, delete)?;
        }
        self.notes_go(&all)
    }
    fn empty_one(&mut self, n: usize, delete: bool) -> Go {
        self.unpin();
        let from = self.from(n);
        let was = self.item(n).was.unwrap_or_default();
        // What is written on it has to be somewhere else as well: on the
        // folder this job made from it, or on the one it was made from.
        let made = (0..self.job.plan.items.len()).find(|m| {
            let item = self.item(*m);
            item.act == Act::Folder && item.from == Some(from.clone())
        });
        let twin = made
            .and_then(|m| self.item(m).to.clone().zip(self.job.state[m].made))
            .or(self.item(n).first.clone());
        let r = if delete {
            self.folder(from.folder, Will::Take)?
                .and_then(|above| self.patiently(|| self.sys.open(&above, &from.name, How::Remove)))
                .map_err(Trouble::from)
                .and_then(|f| {
                    let same = f.look.folder() && (was.id == 0 || f.stamp().same_file(&was));
                    if same {
                        self.may_remove()?;
                        self.sys.remove(f, None)?
                    }
                    Ok(same)
                })
        } else {
            self.take_folder(&from, &was, twin, true)?
        };
        self.saw(n, &r);
        match r {
            Err(Trouble::Other(1235)) if self.stopping()? => self.end(n, End::Cancelled),
            Ok(true) => self.end(n, End::Done),
            Ok(false) => self.fail(n, Trouble::Changed),
            // Gone, or the folder it was in is.
            Err(Trouble::Missing) => self.end(n, End::Done),
            Err(why) if delete => self.fail(n, why),
            Err(why) => {
                self.note(n, Note::Stays(why));
                self.end(n, End::Done)
            }
        }
        Ok(())
    }
    /// Asked with the file open and checked, and nothing left to do but to
    /// remove it: a Cancel up to that moment still holds.
    fn may_remove(&self) -> Result<(), Trouble> {
        if self.watch.stop() {
            return Err(Trouble::Other(1235));
        }
        Ok(())
    }
    /// Remove a folder that has nothing in it, and nothing on it that is not
    /// also written on `twin`. False when another one has its name. With
    /// `asks` not after a Cancel, which is what takes back one of ours.
    fn take_folder(
        &mut self,
        at: &At,
        was: &Stamp,
        twin: Option<(At, Stamp)>,
        asks: bool,
    ) -> Go<Result<bool, Trouble>> {
        let twin = match twin {
            Some((other, stamp)) => self
                .folder(other.folder, Will::Read)?
                .ok()
                .map(|f| (f, other.name, stamp)),
            None => None,
        };
        let above = match self.folder(at.folder, Will::Take)? {
            Ok(f) => f,
            Err(f) => return Ok(Err(f.into())),
        };
        let sys = self.sys;
        let take = || -> Result<bool, Trouble> {
            let f = self.patiently(|| sys.open(&above, &at.name, How::Remove))?;
            if !f.look.folder() || (was.id != 0 && !f.stamp().same_file(was)) {
                return Ok(false);
            }
            let streams = sys.streams(&f)?;
            // Each is held, if it is the same on the other one.
            let hold = |s: &Stream| -> Option<File> {
                let (b, name, stamp) = twin.as_ref()?;
                let there = sys.open(b, name, How::Look).ok()?.stamp();
                let mine = sys.open_stream(&above, &at.name, s, How::Take).ok()?;
                let other = sys.open_stream(b, name, s, How::Disk).ok()?;
                let same = (stamp.id == 0 || there.same_file(stamp))
                    && prove::same(sys, &mine, &other, &|_| true) == Ok(true);
                same.then_some(mine)
            };
            let more = streams.iter().filter(|s| !s.main());
            let _held: Vec<File> = more
                .map(hold)
                .collect::<Option<_>>()
                .ok_or(Trouble::Streams)?;
            if asks {
                self.may_remove()?
            }
            sys.remove(f, Some(&streams))?;
            Ok(true)
        };
        Ok(take())
    }

    // --- new files -------------------------------------------------------

    fn files(&mut self) -> Go {
        let ours = |n: &usize| self.item(*n).writer != Writer::Asking;
        let all: Vec<_> = self
            .left(&[Act::Copy, Act::Carry])
            .into_iter()
            .filter(ours)
            .collect();
        let (mut batch, mut bytes) = (vec![], 0);
        let mut full = false;
        for n in self.copied_first(all) {
            if full && self.job.state[n].safe.is_none() {
                // It will not fit any better a moment later.
                self.fail(n, Trouble::Full);
                continue;
            }
            let size = self.item(n).size;
            if size > SMALL {
                if self.replaces_what(n).iter().any(|m| batch.contains(m)) {
                    full |= self.batch(std::mem::take(&mut batch))?;
                    bytes = 0
                }
                full |= self.batch(vec![n])?;
                continue;
            }
            batch.push(n);
            bytes += size;
            if batch.len() == BATCH || bytes >= BATCH_BYTES {
                full |= self.batch(std::mem::take(&mut batch))?;
                bytes = 0
            }
        }
        if full {
            // Those that were written before only need their names.
            batch.retain(|n| {
                let written = self.job.state[*n].safe.is_some();
                if !written {
                    self.fail(*n, Trouble::Full)
                }
                written
            })
        }
        if !batch.is_empty() {
            self.batch(batch)?;
        }
        Ok(())
    }
    /// The items that copy the file which this one replaces.
    fn replaces_what(&self, n: usize) -> &[usize] {
        let item = self.item(n);
        let (Some(_), Some(to)) = (item.old, &item.to) else {
            return &[];
        };
        let readers = self.readers.get(&(to.folder, to.name.fold()));
        readers.map_or(&[], Vec::as_slice)
    }
    /// The same items, and a file that one copies and another one replaces is
    /// copied first. Later, there would be another one under its name.
    fn copied_first(&self, all: Vec<usize>) -> Vec<usize> {
        fn put(run: &Run, n: usize, left: &mut HashSet<usize>, out: &mut Vec<usize>) {
            if left.remove(&n) {
                run.replaces_what(n)
                    .iter()
                    .for_each(|m| put(run, *m, left, out));
                out.push(n)
            }
        }
        let (mut left, mut out) = (all.iter().copied().collect(), vec![]);
        all.into_iter()
            .for_each(|n| put(self, n, &mut left, &mut out));
        out
    }
    /// The way of new files, all of a batch together. True when the disk is
    /// full.
    fn batch(&mut self, all: Vec<usize>) -> Go<bool> {
        self.goes_well()?;
        let mut todo = vec![];
        for n in all {
            if self.fails() {
                break;
            }
            if self.stopping()? && !self.forward(n) && self.take_back(n, End::Cancelled)? {
                continue;
            }
            let (from, to, carry) = (self.from(n), self.to(n), self.item(n).act == Act::Carry);
            // A whole temporary file does not need its source any more.
            let source =
                match self.folder(from.folder, if carry { Will::Take } else { Will::Read })? {
                    Ok(f) => Some(f),
                    Err(_) if self.job.state[n].safe.is_some() => None,
                    Err(f) => {
                        self.fail(n, f);
                        continue;
                    }
                };
            match self.folder(to.folder, Will::Change)? {
                Ok(target) => todo.push((n, source, target)),
                Err(_) => self.came_to_nothing(n, Trouble::Folder)?,
            }
        }
        // 1. Written under a temporary name, and sent to the disk.
        let mut new = self.write(todo.clone())?;
        let full = new.iter().any(|(_, r)| matches!(r, Err(Trouble::Full)));
        if self.stopping()? {
            for (n, r) in &mut new {
                if r.is_err() || self.forward(*n) {
                    continue;
                }
                if self.only_copy(*n)? {
                    self.keep(*n)?
                } else {
                    *r = Err(Trouble::Other(1235))
                }
            }
        }
        // 2. One wait for the disk, for all that was only sent.
        let targets: HashMap<usize, Arc<Folder>> =
            todo.iter().map(|t| (t.0, t.2.clone())).collect();
        let fresh = new
            .iter()
            .filter_map(|(_, r)| r.as_ref().ok())
            .filter(|w| !w.old_news);
        let last: HashMap<VolumeId, &New> = fresh.map(|w| (targets[&w.n].volume.id, w)).collect();
        let wait = |w: &New| self.flush(Step::FlushSent, &w.temp, Flush::Disk);
        let unsafe_on: HashMap<VolumeId, Fault> = last
            .into_iter()
            .filter_map(|(v, w)| wait(w).err().map(|f| (v, f)))
            .collect();
        let mut ready = vec![];
        for (n, r) in new {
            match r {
                Ok(w) => match unsafe_on.get(&targets[&n].volume.id) {
                    Some(fault) if !w.old_news => {
                        drop(w);
                        self.came_to_nothing(n, (*fault).into())?
                    }
                    _ => ready.push(w),
                },
                Err(Trouble::Streams) => self.ask_streams(n)?,
                Err(Trouble::Encryption) if !self.alone(n)? => {
                    self.drop_temp(n)?;
                    self.ask_late(n, Clash::Encryption)?
                }
                Err(why) => self.came_to_nothing(n, why)?,
            }
        }
        self.put(vec![
            Record::Again(
                ready
                    .iter()
                    .filter_map(|w| Some((w.n as u32, w.again?)))
                    .collect(),
            ),
            Record::Safe(
                ready
                    .iter()
                    .filter(|w| !w.old_news || w.again.is_some())
                    .map(|w| (w.n as u32, w.stamp))
                    .collect(),
            ),
        ])?;
        // From here on each is on record, or was seen to go.
        self.begun.get_mut().unwrap().clear();
        // 3. A source that is to go: read back from the disk and compared.
        let (carry, copy): (Vec<_>, Vec<_>) = ready
            .into_iter()
            .partition(|w| self.item(w.n).act == Act::Carry && w.held.is_some());
        self.tell(!carry.is_empty());
        let before = self.begin_step();
        let proofs = each(self.sys.threads(), carry, |w| {
            if self.fails() {
                return (w, Err(Trouble::Failing));
            }
            let held = w.held.as_ref().expect("a source to move is held");
            let r = self.proven(w.n, held, &targets[&w.n], &temporary(self.job.id, w.n));
            let r = r.map_err(Trouble::from);
            self.saw(w.n, &r);
            self.tell(true);
            (w, r)
        });
        self.end_step(before);
        self.leaving()?;
        let mut ready = copy;
        // A copy that is safe needs its source no more. Another item of this
        // job may be about to replace it.
        ready.iter_mut().for_each(|w| w.held = None);
        let mut proven = vec![];
        for (w, r) in proofs {
            let why = match r {
                Ok(true) => {
                    proven.push(w.n as u32);
                    ready.push(w);
                    continue;
                }
                Ok(false) => Trouble::Differs,
                Err(why) => why,
            };
            // The source was in our hand, so what was written of it can go.
            let n = w.n;
            drop(w);
            self.came_to_nothing(n, why)?
        }
        self.put(vec![Record::Proven(proven)])?;
        // One that is still to be copied, because the drive fails or because
        // the user is asked about it, is not replaced before that. Whatever was
        // to do so waits with it.
        let in_hand: HashSet<usize> = ready.iter().map(|w| w.n).collect();
        let untried = |m: &usize| {
            let state = &self.job.state[*m];
            let open = self.sofar.ends[*m].is_none() && state.placed.is_none();
            let asked = state.waiting.is_some() && state.safe.is_none();
            open && (self.fails() || asked) && !in_hand.contains(m)
        };
        ready.retain(|w| self.forward(w.n) || !self.replaces_what(w.n).iter().any(untried));
        // A file whose own copy has failed is not replaced: without a bin it
        // would be gone for good.
        let failed = |m: &usize| {
            matches!(self.sofar.ends[*m], Some(End::Failed(_) | End::Cancelled))
                && self.job.state[*m].placed.is_none()
        };
        let (kept, mut ready): (Vec<_>, Vec<_>) = ready
            .into_iter()
            .partition(|w| !self.forward(w.n) && self.replaces_what(w.n).iter().any(failed));
        for w in kept {
            let n = w.n;
            if self.only_copy(n)? {
                self.keep(n)?;
                ready.push(w);
                continue;
            }
            drop(w);
            self.came_to_nothing(n, Trouble::Needed)?
        }
        // 4. What stands at the name gives way, if the user said so.
        // Undo of a Replace needs its turn as well, for the old file.
        let part: Vec<usize> = ready.iter().map(|w| w.n).collect();
        let whole = part.iter().any(|n| self.item(*n).back.is_some());
        let (going, inside) = self.make_way(part.clone(), whole)?;
        ready.retain(|w| going.contains(&w.n));
        // 5. The name. It is never taken from anybody.
        let mut placed = vec![];
        for w in ready {
            let (to, target) = (self.to(w.n), &targets[&w.n]);
            match self.sys.rename(&w.temp, target, &to.name) {
                Ok(()) => placed.push(w),
                Err(f) if f.why() == Why::Taken => self.late(w.n, target, &to.name)?,
                Err(f) => self.stuck(w.n, f, target)?,
            }
        }
        // If this fails, the names are there and may not be on the disk, and
        // nothing that depends on them may follow.
        self.flush_all(Step::FlushNames)?;
        // A stick keeps no journal. The name lasts there when the file was
        // flushed once more under it, and without that a source stays.
        for w in &mut placed {
            if targets[&w.n].volume.lasting_ids() {
                continue;
            }
            match self.flush(Step::FlushOnStick, &w.temp, Flush::Disk) {
                Ok(()) => {}
                Err(f) => {
                    self.unless_gone(&f.into())?;
                    if w.held.take().is_some() {
                        self.note(w.n, Note::Stays(f.into()))
                    }
                }
            }
        }
        let gone: Vec<u32> = placed
            .iter()
            .filter(|w| w.held.is_some() && self.item(w.n).act == Act::Carry)
            .map(|w| w.n as u32)
            .collect();
        self.put(vec![
            Record::InPlace(placed.iter().map(|w| (w.n as u32, w.stamp)).collect()),
            Record::Removing(gone),
        ])?;
        // A move that went on without its source in hand, after a cut.
        let said = |n: usize| {
            let mut notes = self.sofar.notes[n].iter();
            notes.any(|n| matches!(n, Note::Stays(_)))
        };
        let loose: Vec<usize> = placed
            .iter()
            .filter(|w| w.held.is_none() && self.item(w.n).act == Act::Carry && !said(w.n))
            .map(|w| w.n)
            .collect();
        for n in loose {
            if let Some(why) = self.source_left(n)? {
                self.note(n, Note::Stays(why))
            }
        }
        // 6. Only now a source goes, through the handle it was read by.
        let ends = each(self.sys.threads(), placed, |w| {
            let carry = self.item(w.n).act == Act::Carry;
            let left = w.held.filter(|_| carry).and_then(|h| {
                // Asked before every single one: what has arrived stays, and
                // so does what it was made from.
                if self.watch.stop() {
                    return Some(Trouble::Left);
                }
                self.sys.remove(h.file, Some(&h.all)).err().map(Into::into)
            });
            (w.n, left)
        });
        for (n, left) in ends {
            if let Some(why) = left {
                if why != Trouble::Left {
                    self.saw(n, &Err::<(), _>(why.clone()));
                }
                self.note(n, Note::Stays(why))
            }
            self.end(n, End::Done)
        }
        self.names_back(&part, inside)?;
        Ok(full)
    }
    /// The file on record that has the temporary name, unless this run has
    /// begun to write another one there.
    fn safe_temp(&self, n: usize) -> Option<Stamp> {
        let begun = self.begun.lock().unwrap().contains(&n);
        self.job.state[n].safe.filter(|_| !begun)
    }
    /// What this item has under its temporary name. Somebody can have moved it
    /// away and put another file there: that one is not ours, and does not
    /// count. Before one is on record nobody else knows of that name.
    fn temp_is(&self, n: usize, at: &Folder) -> Res<recover::Temp> {
        let name = temporary(self.job.id, n);
        let (there, safe) = (self.there(at, &name)?, self.safe_temp(n));
        Ok(match (there, safe) {
            (None, _) => recover::Temp::None,
            (Some(_), None) => recover::Temp::Half,
            (Some(l), Some(s)) if l.stamp.unchanged(&s) => {
                // Without a number only the content says that it is this one.
                match prove::is(self.sys, at, &name, &s).map_err(Fault::at_target)? {
                    true => recover::Temp::Whole,
                    false => recover::Temp::None,
                }
            }
            (Some(l), Some(s)) if l.stamp.same_file(&s) => recover::Temp::Half,
            _ => recover::Temp::None,
        })
    }
    /// Remove a temporary file of this item, if there is one. False when
    /// somebody else's has that name: it stays, and the name is not free.
    fn remove_temp(&self, n: usize, at: &Folder) -> Res<bool> {
        let folder = self.item(n).act == Act::Folder;
        if folder && !at.volume.lasting_ids() {
            // make_plainly never creates a staging directory.
            return Ok(true);
        }
        let (name, safe) = (temporary(self.job.id, n), self.safe_temp(n));
        // Read before it goes, where only its content can tell.
        let how = match safe {
            Some(s) if s.id == 0 && s.hash.is_some() => How::Take,
            _ => How::Remove,
        };
        let file = match self.patiently(|| self.sys.open(at, &name, how)) {
            Ok(f) => f,
            Err(f) if f.why() == Why::Missing => return Ok(true),
            Err(f) => return Err(f.at_target()),
        };
        if folder && !file.look.folder() {
            return Ok(false);
        }
        let ours = match safe {
            Some(s) if s.id == 0 => {
                prove::is_still(self.sys, &file, &s).map_err(Fault::at_target)?
            }
            Some(s) => file.stamp().same_file(&s),
            None => true,
        };
        if ours {
            self.sys.remove(file, None)?
        }
        Ok(ours)
    }
    /// The same before something is written there.
    fn clear_temp(&self, n: usize, at: &Folder) -> Result<(), Trouble> {
        match self.remove_temp(n, at)? {
            true => Ok(()),
            false => Err(Trouble::Taken),
        }
    }
    /// What was written of this item goes. When it cannot go now, that is put
    /// on record, and the job is looked after until it could. When its drive
    /// cannot be had, the job waits.
    fn drop_temp(&mut self, n: usize) -> Go {
        if !self.copies(n) {
            return Ok(());
        }
        let gone = match self.folder(self.to(n).folder, Will::Change)? {
            Ok(at) => self.remove_temp(n, &at).map(drop),
            Err(f) if f.why() == Why::Missing => Ok(()),
            Err(f) => Err(f),
        };
        match gone {
            Ok(()) => {
                self.begun.get_mut().unwrap().remove(&n);
                Ok(())
            }
            Err(f) => {
                self.unless_gone(&f.into())?;
                self.put(vec![Record::Stray(vec![n as u32])])
            }
        }
    }
    fn copies(&self, n: usize) -> bool {
        matches!(self.item(n).act, Act::Copy | Act::Carry)
    }
    /// The file this item copies is at its name for certain.
    fn source_there(&mut self, n: usize) -> Go<bool> {
        let from = self.from(n);
        let was = self.job.was(n).unwrap_or_default();
        let source = self.folder(from.folder, Will::Read)?.ok();
        let there = source.and_then(|s| self.there(&s, &from.name).ok().flatten());
        // Saved anew since, it is another file, and still the one to copy.
        let copy = self.item(n).act == Act::Copy;
        let is = |l: Look| l.stamp.same_file(&was) || l.stamp.unchanged(&was);
        Ok(there.is_some_and(|l| is(l) || copy && !l.folder()))
    }
    /// Why a source that this job does not remove is still there, if it is.
    fn source_left(&mut self, n: usize) -> Go<Option<Trouble>> {
        let from = self.from(n);
        let was = self.job.was(n).unwrap_or_default();
        let there = match self.folder(from.folder, Will::Read)? {
            Ok(at) => self.there(&at, &from.name),
            Err(f) => Err(f),
        };
        Ok(match there {
            Ok(Some(l)) if l.stamp.same_file(&was) || l.stamp.unchanged(&was) => {
                Some(Trouble::Left)
            }
            Ok(_) => None,
            Err(f) if f.why() == Why::Missing => None,
            Err(f) => Some(f.into()),
        })
    }
    /// Something is under the temporary name, or nobody can say.
    fn temp_there(&mut self, n: usize) -> Go<bool> {
        if !self.copies(n) {
            return Ok(false);
        }
        let there = match self.folder(self.to(n).folder, Will::Change)? {
            Ok(at) => self.temp_is(n, &at),
            // Without a record, nothing says that there ever was one.
            Err(_) if self.job.state[n].safe.is_none() => Ok(recover::Temp::None),
            Err(f) if f.why() == Why::Missing => Ok(recover::Temp::None),
            Err(f) => Err(f),
        };
        Ok(!matches!(there, Ok(recover::Temp::None)))
    }
    /// The source is gone, and what was written of it, whole or not, is all
    /// there is.
    fn alone(&mut self, n: usize) -> Go<bool> {
        Ok(self.copies(n) && !self.source_there(n)? && self.temp_there(n)?)
    }
    /// The same, and it is whole and on the disk.
    fn only_copy(&mut self, n: usize) -> Go<bool> {
        Ok(self.job.state[n].safe.is_some() && self.alone(n)?)
    }
    /// Such a copy is kept whatever the user said, under a name that is free.
    fn keep(&mut self, n: usize) -> Go {
        self.sofar.keep[n] = true;
        let to = self.to(n);
        if let Ok(at) = self.folder(to.folder, Will::Change)? {
            if self.there(&at, &to.name).is_ok_and(|l| l.is_some()) {
                let name = self.free(&at, &to.name);
                self.note(n, Note::Named(name.clone()));
                self.put(vec![Record::Answered(vec![(n as u32, Change::Name(name))])])?;
            }
        }
        Ok(())
    }
    /// The user does not want it: what was written of it goes, the source is
    /// where it was. False when it is not.
    fn take_back(&mut self, n: usize, end: End) -> Go<bool> {
        if self.only_copy(n)? {
            self.keep(n)?;
            return Ok(false);
        }
        if self.alone(n)? {
            self.fail(n, Trouble::Half(temporary(self.job.id, n)));
            return Ok(true);
        }
        self.drop_temp(n)?;
        self.end(n, end);
        Ok(true)
    }
    /// It could not be done. The only copy stays, and is tried again when the
    /// user says so. What is not on record as whole stays as it is, and the
    /// user hears of it.
    fn came_to_nothing(&mut self, n: usize, why: Trouble) -> Go {
        // It was not tried. What is whole of it from before is still good.
        if why == Trouble::Failing {
            return Ok(());
        }
        self.unless_gone(&why)?;
        if self.alone(n)? {
            if self.job.state[n].skip || self.job.state[n].safe.is_none() {
                self.fail(n, Trouble::Half(temporary(self.job.id, n)));
                return Ok(());
            }
            self.sofar.unseen[n] = true;
            return self.wait_for(n, Clash::Stuck(why.code()));
        }
        self.drop_temp(n)?;
        // The drive is there: somebody has just looked.
        if matches!(why, Trouble::Broken(..)) && self.job.state[n].broken.is_none() {
            self.unread.push((n as u32, why.clone()))
        }
        self.fail(n, why);
        Ok(())
    }
    /// `name (2)` or the next that nobody has.
    fn free(&self, at: &Folder, name: &Name) -> Name {
        let free = |k: &u32| !matches!(self.there(at, &name.again(*k, false)), Ok(Some(_)));
        name.again((2..).find(free).expect("some number is free"), false)
    }
    /// Open a source that is to go, and all of its streams, so that nobody
    /// writes to it.
    fn hold(&self, at: &Folder, name: &Name) -> Res<Held> {
        let file = self.patiently(|| self.sys.open(at, name, How::Take))?;
        let all = self.sys.streams(&file)?;
        let more = all.iter().filter(|s| !s.main());
        let open = |s: &Stream| {
            let file = self.sys.open_stream(at, name, s, How::Take)?;
            Ok((s.clone(), file))
        };
        Ok(Held {
            streams: more.map(open).collect::<Res<_>>()?,
            file,
            all,
        })
    }
    /// The source has a stream now that the target cannot keep, and that the
    /// user has not heard of. Nothing is lost before they have.
    fn ask_streams(&mut self, n: usize) -> Go {
        let (from, to) = (self.from(n), self.to(n));
        let (a, b) = (
            self.folder(from.folder, Will::Read)?,
            self.folder(to.folder, Will::Read)?,
        );
        let names = a.and_then(|a| {
            let file = self.patiently(|| self.sys.open(&a, &from.name, How::Look))?;
            Ok(self.item(n).loses(&b?.volume, &self.sys.streams(&file)?))
        });
        match names {
            Ok(names) if names.is_empty() => self.came_to_nothing(n, Trouble::Changed),
            Ok(names) => self.ask_late(n, Clash::Streams(names)),
            Err(f) => self.came_to_nothing(n, f.into()),
        }
    }
    /// Ask about what would be lost, unless the user has ended the job.
    fn ask_late(&mut self, n: usize, clash: Clash) -> Go {
        if self.job.cancelled && !self.forward(n) && self.take_back(n, End::Cancelled)? {
            return Ok(());
        }
        self.wait_for(n, clash)
    }
    /// Write all of these. Four at a time where the engine is ours, in one
    /// queue where it is Windows'.
    #[allow(clippy::type_complexity)]
    fn write(
        &mut self,
        todo: Vec<(usize, Option<Arc<Folder>>, Arc<Folder>)>,
    ) -> Go<Vec<(usize, Result<New, Trouble>)>> {
        let many = todo.len() > 1;
        let (windows, ours): (Vec<_>, Vec<_>) = todo
            .into_iter()
            .partition(|t| self.item(t.0).writer == Writer::Windows && !self.item(t.0).link);
        let notes = Mutex::new(vec![]);
        *self.ahead.get_mut() = 0;
        let mut out = each(self.sys.threads(), ours, |(n, source, target)| {
            // Nothing is made of this: the job stops here right after.
            if self.watch.leave() {
                return (n, Err(Trouble::Other(1235)));
            }
            if self.fails() {
                return (n, Err(Trouble::Failing));
            }
            let before = self.bytes.load(Relaxed);
            let one = !many;
            let told = |done: u64| {
                self.has_begun(n);
                if one {
                    self.bytes.store(before + done, Relaxed);
                    self.tell(false);
                }
                self.goes_on(n)
            };
            let r = self.write_one(n, source.as_deref(), &target, many, &notes, |a, b| {
                self.sys.copy(a, b, &told)
            });
            if one {
                self.bytes.store(before, Relaxed)
            }
            self.saw(n, &r);
            self.is_ahead(n);
            (n, r)
        });
        // Windows' engine: hold the sources, give one order for all, and then
        // treat what came like our own.
        let mut held = vec![];
        let temps: HashMap<usize, Name> = windows
            .iter()
            .map(|w| (w.0, temporary(self.job.id, w.0)))
            .collect();
        for (n, source, target) in &windows {
            if self.fails() {
                out.push((*n, Err(Trouble::Failing)));
                continue;
            }
            let done = self.whole_already(*n, source.as_deref(), target);
            match (done, source) {
                (Some(r), _) => out.push((*n, r)),
                (None, Some(s)) => {
                    let from = self.from(*n);
                    let r = self.source(*n, s, target, &notes).and_then(|h| {
                        self.clear_temp(*n, target)?;
                        Ok(h)
                    });
                    match r {
                        Ok((h, again)) => held.push((*n, s, target, from, h, again)),
                        Err(why) => {
                            let r = Err(why);
                            self.saw(*n, &r);
                            out.push((*n, r))
                        }
                    }
                }
                (None, None) => out.push((*n, Err(Trouble::Missing))),
            }
        }
        if !held.is_empty() {
            let orders: Vec<_> = held
                .iter()
                .map(|(n, s, t, from, ..)| Order::Copy {
                    from: (s, &from.name),
                    to: (t, &temps[n]),
                })
                .collect();
            let watch = self.watch;
            let forward = held.iter().any(|h| self.forward(h.0));
            let goes_on = || (!watch.stop() || forward) && !watch.leave();
            let items: Vec<_> = held.iter().map(|h| h.0).collect();
            let must = if forward { Must::Go } else { Must::No };
            let said = self.all_by_windows(&items, &orders, false, must, &goes_on)?;
            drop(orders);
            // Where Windows was when it was told to stop.
            let refused = |r: &Res<_>| matches!(r, Err(f) if f.why() == Why::Refused);
            let stopped = said.iter().position(refused);
            let there = held.iter().zip(&said).enumerate();
            for (k, (h, r)) in there {
                if r.is_ok() || stopped == Some(k) {
                    self.has_begun(h.0)
                }
            }
            for ((n, _, target, _, h, again), said) in held.into_iter().zip(said) {
                let r = match said {
                    Ok(Arrived::Named(name)) if name == temps[&n] => {
                        self.finish(n, target, h, again, many, &notes)
                    }
                    Ok(_) => Err(Trouble::Taken),
                    Err(f) => Err(f.into()),
                };
                self.saw(n, &r);
                out.push((n, r));
            }
        }
        // What was said of an earlier try is not said of this one. Newer than
        // the plan it stays.
        for (n, _) in out
            .iter()
            .filter(|o| o.1.as_ref().is_ok_and(|w| !w.old_news))
        {
            self.unsay(*n, |note| {
                matches!(note, Note::InUse | Note::Mark | Note::Streams)
            })
        }
        for (n, note) in notes.into_inner().unwrap() {
            self.note(n, note)
        }
        out.sort_by_key(|o| o.0);
        Ok(out)
    }
    /// Something of this item lies under its temporary name from here on.
    fn has_begun(&self, n: usize) {
        self.begun.lock().unwrap().insert(n);
    }
    /// A file that this job wrote, open so that it can be flushed, or one of
    /// its streams. A read-only one loses its mark for this moment. The handle
    /// keeps its rights when the mark is back, and that is before anything is
    /// flushed.
    fn ours(&self, at: &Folder, name: &Name, stream: Option<&Stream>) -> Res<File> {
        let sys = self.sys;
        let open = || match stream {
            Some(s) => sys.open_stream(at, name, s, How::Ours),
            None => sys.open(at, name, How::Ours),
        };
        let fault = match open() {
            Err(f) if f.why() == Why::Denied => f,
            r => return r,
        };
        let mark = sys.open(at, name, How::Dress)?;
        let attrs = mark.look.attrs;
        if attrs & READ_ONLY == 0 {
            return Err(fault);
        }
        let dress = |attrs| Dress {
            attrs: Some(attrs),
            written: None,
            created: None,
        };
        sys.dress(&mark, dress(attrs & !READ_ONLY))?;
        let file = open();
        sys.dress(&mark, dress(attrs))?;
        file
    }
    /// A temporary file from before that is whole. A source that is to go is
    /// held again, and if it has changed since, this is not a copy of it.
    fn whole_already(
        &self,
        n: usize,
        source: Option<&Folder>,
        target: &Folder,
    ) -> Option<Result<New, Trouble>> {
        let safe = self.job.state[n].safe?;
        let name = temporary(self.job.id, n);
        let temp = match self.patiently(|| self.ours(target, &name, None)) {
            Ok(f) => f,
            Err(f) if f.why() == Why::Missing => return None,
            Err(f) => return Some(Err(self.who(f.at_target(), target, &name))),
        };
        if takes(self.sys, Step::SameTemp) {
            match prove::is_still(self.sys, &temp, &safe) {
                Ok(true) => {}
                Ok(false) => return None,
                Err(f) => return Some(Err(self.who(f.at_target(), target, &name))),
            }
        }
        let mut held = None;
        if self.item(n).act == Act::Carry {
            let from = self.from(n);
            match source.map(|s| self.hold(s, &from.name)) {
                Some(Ok(h)) if h.file.stamp().unchanged(&self.job.was(n)?) => {
                    if !self.item(n).loses(&target.volume, &h.all).is_empty() {
                        return Some(Err(Trouble::Streams));
                    }
                    held = Some(h)
                }
                Some(Ok(h)) if h.file.stamp().same_file(&self.job.was(n)?) => return None,
                // Another file has its name, so the source is gone.
                Some(Ok(_)) => {}
                Some(Err(f)) if f.why() != Why::Missing => {
                    return Some(Err(self.who(f, source?, &from.name)))
                }
                // It is gone. What was copied from it takes its name.
                _ => {}
            }
        }
        // Without a source there is nothing to prove it with, or to remove.
        Some(Ok(New {
            n,
            held,
            temp,
            stamp: safe,
            again: None,
            old_news: true,
        }))
    }
    /// The source, held, looked at just before it is read. With a new stamp
    /// when it has changed since the plan.
    fn source(
        &self,
        n: usize,
        at: &Folder,
        target: &Folder,
        notes: &Mutex<Vec<(usize, Note)>>,
    ) -> Result<(Held, Option<Stamp>), Trouble> {
        let item = self.item(n);
        let name = &self.from(n).name;
        let carry = item.act == Act::Carry;
        // Only a source that goes is held with its streams.
        let alone = |file| Held {
            file,
            streams: vec![],
            all: vec![],
        };
        let first = if carry {
            self.hold(at, name)
        } else {
            self.sys.open(at, name, How::Read).map(alone)
        };
        let held = match first {
            Err(f) if f.why() == Why::Busy && !carry => {
                // Somebody has it open for writing. It is copied all the same.
                let file = self
                    .patiently(|| self.sys.open(at, name, How::ReadAnyway))
                    .map_err(|f| self.who(f, at, name))?;
                notes.lock().unwrap().push((n, Note::InUse));
                alone(file)
            }
            r => r.map_err(|f| self.who(f, at, name))?,
        };
        let (was, is) = (self.job.was(n).unwrap_or_default(), held.file.stamp());
        if held.file.look.link() != item.link || held.file.look.folder() {
            return Err(Trouble::Changed);
        }
        if !item.loses(&target.volume, &held.all).is_empty() {
            return Err(Trouble::Streams);
        }
        if is.unchanged(&was) {
            return Ok((held, None));
        }
        // Another file has taken its name. To copy, that is the file the user
        // sees there. To move, it is not the one that was chosen.
        if carry && is.id != 0 && !is.same_file(&was) {
            return Err(Trouble::Changed);
        }
        notes.lock().unwrap().push((n, Note::Newer));
        Ok((held, Some(is)))
    }
    fn write_one(
        &self,
        n: usize,
        source: Option<&Folder>,
        target: &Folder,
        many: bool,
        notes: &Mutex<Vec<(usize, Note)>>,
        copy: impl Fn((&Folder, &Name), (&Folder, &Name)) -> Res<()>,
    ) -> Result<New, Trouble> {
        if let Some(done) = self.whole_already(n, source, target) {
            return done;
        }
        let source = source.ok_or(Trouble::Missing)?;
        let (from, temp) = (self.from(n), temporary(self.job.id, n));
        let (held, again) = self.source(n, source, target, notes)?;
        if self.item(n).link {
            let data = self.sys.link_data(&held.file)?;
            self.clear_temp(n, target)?;
            let made = self
                .sys
                .make_link(target, &temp, held.file.look.directory(), &data);
            made.map_err(|f| {
                if f.code == 1314 {
                    Trouble::Link
                } else {
                    f.into()
                }
            })?;
            self.has_begun(n);
            // Only what it leads to is in the data.
            let look = held.file.look;
            let dress = Dress {
                attrs: Some(look.attrs),
                written: Some(look.written),
                created: Some(look.created),
            };
            let new = self.sys.open(target, &temp, How::Dress);
            let new = new.map_err(Fault::at_target)?;
            self.sys.dress(&new, dress)?;
            return self.finish(n, target, held, again, many, notes);
        }
        let mut r = copy((source, &from.name), (target, &temp));
        if r.is_err_and(|f| f.why() == Why::Taken) {
            // Half of it from before. The source is in our hand.
            self.clear_temp(n, target)?;
            r = copy((source, &from.name), (target, &temp));
        }
        r?;
        self.finish(n, target, held, again, many, notes)
    }
    /// A temporary file that was just written: is it all there, what is to be
    /// said about it, and send it to the disk.
    fn finish(
        &self,
        n: usize,
        target: &Folder,
        held: Held,
        again: Option<Stamp>,
        many: bool,
        notes: &Mutex<Vec<(usize, Note)>>,
    ) -> Result<New, Trouble> {
        let (sys, name) = (self.sys, temporary(self.job.id, n));
        // A scanner may read it for a moment, as soon as it is there.
        let open = |stream: Option<&Stream>| {
            self.patiently(|| self.ours(target, &name, stream))
                .map_err(|f| self.who(f.at_target(), target, &name))
        };
        // What the drive says about the new one, and not about its source.
        let there = |f: Fault| Trouble::from(f.at_target());
        let temp = open(None)?;
        let note = |note| notes.lock().unwrap().push((n, note));
        if self.item(n).link {
            let (a, b) = (
                sys.link_data(&held.file)?,
                sys.link_data(&temp).map_err(there)?,
            );
            if takes(sys, Step::ProofOfLinks) && !crate::links::same(&a, &b) {
                return Err(Trouble::Differs);
            }
        } else {
            // Somebody wrote to it while it was read. If nobody did, the copy
            // should be this long.
            if sys.look(&held.file)?.stamp != held.file.stamp() {
                note(Note::InUse)
            } else if temp.look.stamp.size != held.file.look.stamp.size {
                return Err(Trouble::Differs);
            }
            // On the way it was lost, whatever was said of this drive. What
            // was written without it does not stay.
            if held.file.look.encrypted() && !temp.look.encrypted() && !self.item(n).open {
                return Err(Trouble::Encryption);
            }
            if !target.volume.streams {
                for s in sys.streams(&held.file)?.iter().filter(|s| !s.main()) {
                    note(if s.internet_mark() {
                        Note::Mark
                    } else {
                        Note::Streams
                    })
                }
            }
        }
        // A copy is new today, for Windows too. What moves is the same file.
        let day = Dress {
            attrs: None,
            written: None,
            created: Some(held.file.look.created),
        };
        if self.item(n).act == Act::Carry {
            match sys.dress(&temp, day) {
                Err(f) if f.why().away() || f.is_the_drive() => return Err(f.into()),
                Err(_) => note(Note::Day),
                Ok(()) => (),
            }
        }
        let how = if many && target.volume.flush_later() {
            Flush::Later
        } else {
            Flush::Disk
        };
        self.flush(Step::FlushNew, &temp, how)?;
        // The flush of a file says nothing about its other streams.
        if target.volume.streams {
            let all = sys.streams(&temp).map_err(there)?;
            for s in all.iter().filter(|s| !s.main()) {
                self.flush(Step::FlushStreams, &open(Some(s))?, how)?
            }
        }
        let mut stamp = temp.stamp();
        if stamp.id == 0 && !self.item(n).link {
            stamp.hash = Some(prove::hash(sys, &temp).map_err(there)?)
        }
        Ok(New {
            n,
            held: Some(held),
            temp,
            stamp,
            again,
            old_news: false,
        })
    }
    /// Read back from the disk itself, every stream, against the source we
    /// hold and will remove.
    fn proven(&self, n: usize, held: &Held, target: &Folder, name: &Name) -> Res<bool> {
        let (sys, link) = (self.sys, self.item(n).link);
        let there = Fault::at_target;
        if link {
            let back = sys.open(target, name, How::Look).map_err(there)?;
            let data = sys.link_data(&back).map_err(there)?;
            let same = crate::links::same(&sys.link_data(&held.file)?, &data);
            // A link is made anew, without anything that is written on it.
            return Ok((same && held.streams.is_empty()) || !takes(sys, Step::ProofOfLinks));
        }
        let told = |_: u64| self.goes_on(n) || (self.job.cancelled && !self.watch.leave());
        let back = sys.open(target, name, How::Disk).map_err(there)?;
        if takes(sys, Step::Proof) && !prove::same(sys, &held.file, &back, &told)? {
            return Ok(false);
        }
        if target.volume.streams && takes(sys, Step::ProofOfStreams) {
            for (s, file) in &held.streams {
                let back = match sys.open_stream(target, name, s, How::Disk) {
                    Err(f) if f.why() == Why::Missing => return Ok(false),
                    r => r.map_err(there)?,
                };
                if !prove::same(sys, file, &back, &told)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    // --- old files -------------------------------------------------------

    /// The item that is still to rename the file at the name this one wants.
    fn moves_away(&self, n: usize) -> Option<usize> {
        let to = self.item(n).to.as_ref()?;
        let m = *self.movers.get(&(to.folder, to.name.fold()))?;
        (m != n && self.sofar.ends[m].is_none() && !self.sofar.parked[m]).then_some(m)
    }
    /// See that the names of these items are free. What the user agreed to
    /// replace goes out, up to a hundred at once. The items that can go on, and
    /// this job's turn in Windows' engine for as long as names are missing. With
    /// `whole` that is also needed for what comes next.
    fn make_way(&mut self, all: Vec<usize>, whole: bool) -> Go<(Vec<usize>, Inside<'a>)> {
        let forward = |n: &usize| self.forward(*n) || self.sofar.parked[*n];
        let must = if all.iter().any(forward) {
            Must::Go
        } else {
            Must::No
        };
        let mut going = vec![];
        let (mut bin, mut aside) = (vec![], vec![]);
        for n in all.iter().copied() {
            let Some(old) = self.item(n).old else {
                going.push(n);
                continue;
            };
            let to = self.to(n);
            let Some(at) = self.folder_for(n, to.folder, Will::Change)? else {
                continue;
            };
            match self.there(&at, &to.name) {
                // Nothing is there any more, or it went before the cut.
                Ok(None) => {
                    self.find_old(n, &at)?;
                    going.push(n)
                }
                Ok(Some(l)) if l.stamp.unchanged(&old.stamp) && !self.gone_already(n) => {
                    // Another item is to move that file. It is not replaced,
                    // it leaves by itself, or both wait for the user.
                    match self.moves_away(n) {
                        Some(m) if all.contains(&m) => {
                            let same = Change::Name(to.name.clone());
                            self.put(vec![Record::Answered(vec![(n as u32, same)])])?;
                            going.push(n);
                            continue;
                        }
                        Some(_) => {
                            self.late(n, &at, &to.name)?;
                            continue;
                        }
                        None => {}
                    }
                    match old.goes {
                        Goes::Bin => bin.push((
                            n,
                            at,
                            At {
                                name: self.first(n),
                                ..to
                            },
                            old,
                        )),
                        Goes::Aside => aside.push((
                            n,
                            at,
                            At {
                                name: self.first(n),
                                ..to
                            },
                            old,
                        )),
                    }
                }
                // Not what the user said yes to.
                Ok(Some(_)) => self.late(n, &at, &to.name)?,
                Err(f) => self.stuck(n, f, &at)?,
            }
        }
        // That takes long for a large one, and nobody has to wait for it.
        let mut aside = self.ready_aside(aside, &mut going)?;
        let needed = whole || !bin.is_empty();
        if needed {
            // Nor may files of the user be held while this job waits.
            aside.iter_mut().for_each(|a| a.file = None)
        }
        let Some(inside) = self.round(needed, must)? else {
            self.stopping()?;
            let mut stay: Vec<_> = bin.iter().map(|b| b.0).collect();
            stay.extend(aside.iter().map(|a| a.n));
            if whole {
                stay.append(&mut going)
            }
            self.stay(stay, &mut going)?;
            return Ok((going, self.outside()));
        };
        // It may have waited for hours.
        let mut still = vec![];
        for (n, at, to, old) in bin {
            match self.there(&at, &to.name) {
                Ok(Some(l)) if l.stamp.unchanged(&old.stamp) => still.push((n, at, to, old)),
                Ok(None) => going.push(n),
                Ok(Some(_)) => self.late(n, &at, &to.name)?,
                Err(f) => self.stuck(n, f, &at)?,
            }
        }
        for part in still.chunks(AT_ONCE) {
            let mut stay = vec![];
            if self.stopping()? {
                stay.extend(part.iter().map(|p| p.0));
                self.stay(stay, &mut going)?;
                continue;
            }
            // Those behind it stand at their names, and are still to be done.
            if self.fails() {
                break;
            }
            self.put(vec![Record::ToBin(
                part.iter().map(|p| p.0 as u32).collect(),
            )])?;
            let all = part.iter();
            let all = all.map(|(_, at, to, old)| (at.as_ref(), &to.name, old.stamp));
            let mut said = self.all_to_bin(all.collect(), false, &|_, _| true)?;
            // Somebody may hold one for a moment.
            for (k, r) in said.iter_mut().enumerate() {
                if matches!(r, Err(f) if f.why() == Why::Busy) {
                    let (_, at, to, old) = &part[k];
                    *r = self.to_bin(at, &to.name, old.stamp, false)?;
                }
            }
            let (mut lie, mut back) = (vec![], vec![]);
            for ((n, at, to, old), r) in part.iter().zip(said) {
                match r {
                    // It waited for its turn, and the user has ended it.
                    Err(f) if is_cancelled(&f) => stay.push(*n),
                    Err(f) if f.code == UNTRIED => back.push(*n as u32),
                    Ok(Some(b)) if b.stamp.same_file(&old.stamp) => {
                        self.saw(*n, &Ok(()));
                        lie.push((*n as u32, b));
                        going.push(*n)
                    }
                    // Another file had the name by then. It comes back.
                    Ok(Some(b)) => {
                        self.wrong_one_back(*n, to, &b)?;
                        self.late(*n, at, &to.name)?
                    }
                    Ok(None) => {
                        self.note(*n, Note::OldInBin(Trouble::Lost));
                        self.late(*n, at, &to.name)?
                    }
                    // The bin does not take it. It can only be set aside, and
                    // that cannot be undone, so it is asked again.
                    Err(f) if f.why() == Why::NoBin => {
                        self.sofar.shown[*n] = Some(old.stamp);
                        self.wait_for(
                            *n,
                            Clash::Taken(old.stamp.size, old.stamp.written, false, false),
                        )?
                    }
                    Err(f) => self.stuck(*n, f, at)?,
                }
            }
            self.flush_drives(Step::FlushBinned, lie.iter().map(|l| l.0 as usize))?;
            back.extend(stay.iter().map(|n| *n as u32));
            self.put(vec![Record::InBin(lie), Record::NotGone(back)])?;
            self.stay(stay, &mut going)?
        }
        self.set_aside(aside, &mut going)?;
        Ok((going, inside))
    }
    /// What there is to do for old files without a bin while they still stand
    /// at their names: a folder for them, and what is in each. Those that the
    /// user has ended meanwhile, and are the only one left, are `going`.
    fn ready_aside(
        &mut self,
        mut all: Vec<(usize, Arc<Folder>, At, Old)>,
        going: &mut Vec<usize>,
    ) -> Go<Vec<Aside>> {
        let mut homes: HashMap<u32, Arc<Folder>> = HashMap::new();
        let name = aside_name(self.job.id);
        for (n, at, to, _) in &all {
            if homes.contains_key(&to.folder) {
                continue;
            }
            let made = match self.sys.make_folder(at, &name) {
                Err(f) if f.why() != Why::Taken => Err(f),
                _ => self.sys.folder(&at.place.join(name.os()), Will::Change),
            };
            match made {
                Ok(f) => {
                    homes.insert(to.folder, Arc::new(f));
                }
                Err(f) => self.stuck(*n, f, at)?,
            }
        }
        all.retain(|a| homes.contains_key(&a.2.folder));
        // Held from here on, and what is in it goes on record: this, and
        // nothing else, may go for good later.
        let mut out = vec![];
        for (n, at, to, old) in all {
            if self.stopping()? && !self.forward(n) {
                self.stay(vec![n], going)?;
                continue;
            }
            // It is read as a whole. Those behind it are still to be done.
            if self.fails() {
                break;
            }
            let told = |_: u64| self.goes_on(n);
            let r = self.hold(&at, &to.name).and_then(|h| {
                let same = prove::is_still(self.sys, &h.file, &old.stamp)?;
                let is = prove::hash_of_all(self.sys, &h.file, &h.streams, &told)?;
                Ok(same.then_some((h, is)))
            });
            match r {
                Ok(Some((h, is))) => {
                    self.saw(n, &Ok(()));
                    out.push(Aside {
                        n,
                        home: homes[&to.folder].clone(),
                        at,
                        name: to.name,
                        old,
                        file: Some(h.file),
                        is,
                    })
                }
                Ok(None) => self.late(n, &at, &to.name)?,
                // Broken off, and there is nothing yet to go on with.
                Err(f) if f.why() == Why::Cancelled && self.stopping()? => {
                    self.stay(vec![n], going)?
                }
                Err(f) => self.stuck(n, f, &at)?,
            }
        }
        Ok(out)
    }
    /// They give up their names.
    fn set_aside(&mut self, all: Vec<Aside>, going: &mut Vec<usize>) -> Go {
        let mut held = vec![];
        for mut a in all {
            // Let go while this job waited. If it is another one now, it stays,
            // and should it only look the same, its content will say so before
            // it goes for good.
            let file = match a.file.take() {
                Some(file) => Ok(file),
                None => self.hold(&a.at, &a.name).map(|h| h.file),
            };
            match file {
                Ok(f) if f.stamp().unchanged(&a.old.stamp) => held.push((a, f)),
                Ok(_) => self.late(a.n, &a.at, &a.name)?,
                Err(f) => self.stuck(a.n, f, &a.at)?,
            }
        }
        let is = held.iter().map(|(a, _)| (a.n as u32, a.is));
        self.put(vec![Record::Aside(is.collect())])?;
        for (a, f) in held {
            let goes = || -> Res<bool> {
                self.sys.rename(&f, &a.home, &a.name)?;
                if takes(self.sys, Step::FlushAside) {
                    self.sys.flush_folder(&a.at)?
                }
                // Somebody wrote to it at the last moment. That is not what the
                // user said yes to.
                if !self.sys.look(&f)?.stamp.unchanged(&a.old.stamp) {
                    self.sys.rename(&f, &a.at, &a.name)?;
                    return Ok(false);
                }
                Ok(true)
            };
            match goes() {
                Ok(true) => going.push(a.n),
                Ok(false) => self.late(a.n, &a.at, &a.name)?,
                Err(f) => self.stuck(a.n, f, &a.at)?,
            }
        }
        Ok(())
    }
    /// The user has ended the job, and the old files of these stand at their
    /// names. All that was written goes, but for what is the only one left.
    fn stay(&mut self, all: Vec<usize>, going: &mut Vec<usize>) -> Go {
        for n in all {
            if !self.take_back(n, End::Cancelled)? {
                going.push(n)
            }
        }
        Ok(())
    }
    /// The first old file has gone, so what stands there now is another one.
    fn gone_already(&self, n: usize) -> bool {
        self.job.state[n].bin.is_some()
    }
    /// Send this to the bin, as soon as nobody has it open. See below.
    fn to_bin(
        &self,
        at: &Folder,
        name: &Name,
        was: Stamp,
        asking: bool,
    ) -> Go<Res<Option<Binned>>> {
        let mut halt = None;
        let r = self.patiently(|| {
            let said = self.all_to_bin(vec![(at, name, was)], asking, &|_, _| true);
            said.map_or_else(
                |h| {
                    halt = Some(h);
                    Err(Fault::new(Call::Shell, STOPPED))
                },
                |mut said| said.pop().expect("one answer"),
            )
        });
        halt.map_or(Ok(r), Err)
    }
    /// Send these to the bin. Where each lies now, or nothing when it went and
    /// nobody can find it. The stamp is what each was before.
    fn all_to_bin(
        &self,
        all: Vec<(&Folder, &Name, Stamp)>,
        asking: bool,
        told: ToldOfAll,
    ) -> Go<Vec<Res<Option<Binned>>>> {
        let orders: Vec<_> = all
            .iter()
            .map(|(at, name, _)| Order::Recycle { at, name })
            .collect();
        let took = |((at, name, was), r): (&(&Folder, &Name, Stamp), Res<Arrived>)| match r {
            Ok(Arrived::Binned(b)) => Ok(Some(b)),
            Ok(_) => Ok(None),
            // Windows did not say, so the disk is asked.
            Err(f) if f.code == NO_ANSWER => match self.in_bin(at, was) {
                Ok(Some(b)) => Ok(Some(b)),
                _ if matches!(self.there(at, name), Ok(None)) => Ok(None),
                _ => Err(f),
            },
            Err(f) => Err(f),
        };
        let said = self.windows(&orders, asking, Must::No, told)?;
        Ok(all.iter().zip(said).map(took).collect())
    }
    /// Old files of items that did not come to an end go back to their names.
    fn asides_back(&mut self) -> Go {
        let mut back = false;
        for n in 0..self.job.state.len() {
            let s = &self.job.state[n];
            let failed = matches!(
                self.sofar.ends[n],
                Some(End::Failed(_) | End::Cancelled | End::Skipped)
            ) && s.placed.is_none();
            // The new file has another name, so this one keeps its own. And
            // once the user has said stop, nothing more goes for good.
            let stays = failed || s.first.is_some() || self.job.cancelled;
            if !s.aside || self.sofar.ends[n].is_none() {
                continue;
            }
            let (to, old) = (
                self.to(n),
                self.item(n).old.expect("only an old file is set aside"),
            );
            let first = self.first(n);
            let name = aside_name(self.job.id);
            let Ok(at) = self.folder(to.folder, Will::Change)? else {
                if stays {
                    self.note(n, Note::OldAside(name))
                }
                continue;
            };
            let sys = self.sys;
            let home = sys.folder(&at.place.join(name.os()), Will::Take);
            let file = home.and_then(|h| self.patiently(|| sys.open(&h, &first, How::Rename)));
            let file = match file {
                Ok(f) => f,
                Err(f) if f.why() == Why::Missing => {
                    let new = self.came_back(&at, &old.stamp).ok().flatten();
                    if let Some(new) = new.filter(|new| *new != first) {
                        self.note(n, Note::OldNamed(new))
                    }
                    continue;
                }
                Err(_) => {
                    self.note(n, Note::OldAside(name));
                    continue;
                }
            };
            // Only what the user has given up may go. Something else that was
            // written there comes back as well.
            if !stays && file.stamp().unchanged(&old.stamp) {
                continue;
            }
            back = true;
            match self.out_of_aside(&file, &at, &first) {
                Ok(new) if new != first => self.note(n, Note::OldNamed(new)),
                Ok(_) => {}
                Err(_) => self.note(n, Note::OldAside(name)),
            }
        }
        if back {
            self.flush_all(Step::FlushBack)?
        }
        Ok(())
    }
    /// The same for those in the bin. An item that came to nothing after its
    /// old file had gone, because its own source is no longer there, has
    /// replaced nothing.
    fn binned_back(&mut self, all: &[usize]) -> Go {
        for n in all.iter().copied() {
            if self.sofar.back[n] {
                continue;
            }
            let s = &self.job.state[n];
            let failed = matches!(
                self.sofar.ends[n],
                Some(End::Failed(_) | End::Cancelled | End::Skipped)
            ) && s.placed.is_none();
            let known = s.bin.is_some();
            let old = self.item(n).old.filter(|o| o.goes == Goes::Bin);
            let (Some(old), true) = (old, failed && (known || s.to_bin)) else {
                continue;
            };
            let at = At {
                name: self.first(n),
                ..self.to(n)
            };
            let place = s.bin.as_ref().map(|b| b.place.clone());
            let bin = Binned {
                stamp: old.stamp,
                place: place.unwrap_or_default(),
            };
            match self.out_of_bin(&at, &bin, Must::Go)? {
                // It was to go there, and nobody has ever seen it there.
                Err(Trouble::NotInBin) if !known => {}
                said => self.is_back(n, &at.name, said)?,
            }
        }
        Ok(())
    }
    /// Back to its name, or to `name (2)` when that is taken.
    fn out_of_aside(&self, file: &File, at: &Folder, first: &Name) -> Res<Name> {
        let mut new = first.clone();
        loop {
            match self.sys.rename(file, at, &new) {
                Err(f) if f.why() == Why::Taken => new = self.free(at, first),
                r => return r.map(|()| new),
            }
        }
    }
    /// The name of an item's old file, wherever that is now.
    fn first(&self, n: usize) -> Name {
        self.job.old_name(n).expect("only a target has an old file")
    }
    /// When the job is settled, what was set aside goes for good: the user
    /// has said yes to that.
    /// Temporary files that could not go before go as well. The job is looked
    /// after until somebody has seen that nothing of it is left, on a drive
    /// that has to come back for that as well.
    fn clear_aside(&mut self, ends: &mut [Ended]) -> Go {
        if self.job.cleared || !self.job.leaves_something() {
            return Ok(());
        }
        let name = aside_name(self.job.id);
        let mut homes = vec![];
        // A file of the user's that is in there still, and has to come out.
        let mut left = false;
        for n in 0..self.job.state.len() {
            // One that the user was told about is all there is of it.
            let told = matches!(ends[n].end, End::Failed(Trouble::Half(_)));
            if !self.job.state[n].stray || told {
                continue;
            }
            if self.is_absent(n) || (self.comes_from_absent(n) && self.temp_there(n)?) {
                left = true;
                continue;
            }
            if self.alone(n)? {
                ends[n].end = End::Failed(Trouble::Half(temporary(self.job.id, n)));
                continue;
            }
            let at = self.folder(self.to(n).folder, Will::Change)?;
            let gone = at.and_then(|at| self.remove_temp(n, &at));
            left |= gone.is_err_and(|f| f.why() != Why::Missing)
        }
        for n in 0..self.job.state.len() {
            let old = self.item(n).old.filter(|o| o.goes == Goes::Aside);
            let Some(old) = old else { continue };
            if self.is_absent(n) {
                left |= self.job.state[n].aside;
                continue;
            }
            let to = self.to(n);
            let home = self.folder(to.folder, Will::Change)?.and_then(|at| {
                if !homes.contains(&to.folder) {
                    homes.push(to.folder)
                }
                self.sys.folder(&at.place.join(name.os()), Will::Take)
            });
            let home = match home {
                Ok(f) => f,
                Err(f) => {
                    left |= f.why() != Why::Missing;
                    continue;
                }
            };
            let s = &self.job.state[n];
            if ends[n].end != End::Done || s.placed.is_none() || s.first.is_some() {
                left |= !matches!(self.there(&home, &self.first(n)), Ok(None));
                continue;
            }
            left |= !self.clear_one(n, &home, &old.stamp)?
        }
        for h in homes {
            let at = self.folder(h, Will::Change)?;
            let gone = at
                .and_then(|at| self.sys.open(&at, &name, How::Remove))
                .and_then(|f| self.sys.remove(f, None));
            // What somebody else put into it stays, and is not our concern.
            left |= gone.is_err_and(|f| !matches!(f.why(), Why::Missing | Why::NotEmpty));
        }
        let state = |n: &usize| self.job.state[*n].aside || self.job.state[*n].stray;
        let ours: Vec<_> = (0..self.job.state.len()).filter(state).collect();
        // The next start looks again. After this record nobody does, so what
        // went has to be gone on the disk as well.
        if left || self.flush_drives(Step::FlushCleared, ours).is_err() {
            return Ok(());
        }
        // One that came back after all was settled is told of as well.
        for (end, notes) in ends.iter_mut().zip(&self.sofar.notes) {
            let new = |n: &&Note| matches!(n, Note::OldNamed(_)) && !end.notes.contains(n);
            let new: Vec<_> = notes.iter().filter(new).cloned().collect();
            end.notes.extend(new)
        }
        let more = self.job.settled.as_deref() != Some(ends);
        let again = more.then(|| Record::Settled(ends.to_vec()));
        self.put(again.into_iter().chain([Record::Cleared]).collect())
    }
    /// One old file goes for good, if it is what the user gave up, to the last
    /// byte. If somebody has written to it since, or the user has said stop,
    /// it comes back. False when it is still in there.
    fn clear_one(&mut self, n: usize, home: &Folder, was: &Stamp) -> Go<bool> {
        let name = self.first(n);
        let held = match self.hold(home, &name) {
            Ok(held) => held,
            Err(f) => return Ok(f.why() == Why::Missing),
        };
        let told = |_: u64| !self.watch.stop() && !self.watch.leave();
        let is = prove::hash_of_all(self.sys, &held.file, &held.streams, &told).ok();
        let same = is.is_some() && is == self.job.state[n].content;
        let same = same || !takes(self.sys, Step::ProofOfAside);
        if !self.stopping()? && same && held.file.stamp().unchanged(was) {
            return Ok(self.sys.remove(held.file, Some(&held.all)).is_ok());
        }
        let at = self.folder(self.to(n).folder, Will::Change)?;
        let back = at.and_then(|at| self.out_of_aside(&held.file, &at, &name));
        if let Some(new) = back.iter().find(|new| **new != name) {
            self.note(n, Note::OldNamed(new.clone()))
        }
        Ok(back.is_ok())
    }

    // --- renames ---------------------------------------------------------

    fn renames(&mut self) -> Go {
        let all = self.left(&[Act::Rename]);
        for (group, chain) in self.in_order(all) {
            self.goes_well()?;
            self.group(group, chain)?
        }
        Ok(())
    }
    /// Each item after the one that gives up the name it wants, and a circle
    /// opened by parking one of its files: a chain. Items that have nothing to
    /// do with each other go in one group of up to a hundred.
    fn in_order(&self, all: Vec<usize>) -> Vec<(Vec<Turn>, bool)> {
        let mut key = HashMap::new();
        let mut owner = HashMap::new();
        for n in &all {
            let (from, to) = (self.from(*n), self.to(*n));
            let fold = |at: &At| (at.folder, at.name.fold());
            if !self.sofar.parked[*n] {
                owner.insert(fold(&from), *n);
            }
            key.insert(*n, fold(&to));
        }
        let (mut seen, mut out, mut alone) = (std::collections::HashSet::new(), vec![], vec![]);
        for first in all {
            if seen.contains(&first) {
                continue;
            }
            let (mut path, mut group) = (vec![first], vec![]);
            seen.insert(first);
            loop {
                let last = *path.last().expect("it begins with one");
                match owner.get(&key[&last]) {
                    Some(next) if *next == last => break,
                    Some(next) if path.contains(next) => {
                        group.push(Turn::Park(*next));
                        break;
                    }
                    // One that was seen is in an earlier group.
                    Some(next) if seen.insert(*next) => path.push(*next),
                    _ => break,
                }
            }
            group.extend(path.into_iter().rev().map(Turn::Go));
            if group.len() > 1 {
                // It may wait for a name that one of those gives up.
                out.push((std::mem::take(&mut alone), false));
                out.push((group, true));
                continue;
            }
            alone.extend(group);
            if alone.len() == AT_ONCE {
                out.push((std::mem::take(&mut alone), false))
            }
        }
        out.push((alone, false));
        out.retain(|g| !g.0.is_empty());
        out
    }
    /// One after the other. In a chain, a step that is refused takes the ones
    /// before it back, in reverse order.
    fn group(&mut self, group: Vec<Turn>, chain: bool) -> Go {
        let started = group
            .iter()
            .any(|t| matches!(t, Turn::Go(n) if self.forward(*n) || self.sofar.parked[*n]));
        if !started && self.stopping()? {
            for t in group {
                if let Turn::Go(n) = t {
                    self.end(n, End::Cancelled)
                }
            }
            return Ok(());
        }
        if group
            .iter()
            .any(|t| matches!(t, Turn::Go(n) if self.item(*n).folder))
        {
            self.unpin();
        }
        let go = |t: &Turn| matches!(t, Turn::Go(_)).then(|| t.item());
        let all: Vec<usize> = group.iter().filter_map(go).collect();
        // One that Windows' engine renames, after an old file has gone or while
        // another one of the chain has a name of ours. And for Undo of a
        // Replace, the old file comes back.
        let whole = all.iter().any(|n| {
            let item = self.item(*n);
            let windows = item.writer != Writer::Ours;
            item.back.is_some() || (windows && (chain || item.old.is_some()))
        });
        let (mut going, inside) = self.make_way(all.clone(), whole)?;
        // That may have taken long. None of these has another name yet.
        if !started && self.stopping()? {
            let (on, not) = going.into_iter().partition(|n| self.forward(*n));
            going = on;
            self.stay(not, &mut going)?
        }
        let mut done: Vec<Turn> = vec![];
        let mut refused = None;
        for turn in group.iter().copied() {
            let n = turn.item();
            if !going.contains(&n) {
                continue;
            }
            // A chain has begun, and is finished or taken back as a whole.
            if refused.is_some() || (!chain && self.fails()) {
                break;
            }
            match self.turn(turn)? {
                None => {
                    self.saw(n, &Ok(()));
                    done.push(turn)
                }
                Some(why) if chain => refused = Some((n, why)),
                Some(why) => self.refused(n, why)?,
            }
        }
        if let Some((bad, why)) = refused {
            let mut stay = vec![];
            for turn in done.drain(..).rev() {
                if !self.turn_back(turn)? {
                    stay.push(turn)
                }
            }
            for t in &group {
                if let Turn::Go(n) = t {
                    let there = stay.contains(t);
                    if going.contains(n) && self.job.state[*n].waiting.is_none() && !there {
                        let why = if *n == bad || by_user(&why) {
                            why.clone()
                        } else {
                            Trouble::Left
                        };
                        self.refused(*n, why)?
                    }
                }
            }
            // What could not go back has its new name, and that is said.
            done = stay
        }
        let placed: Vec<usize> = done
            .iter()
            .filter_map(|t| if let Turn::Go(n) = t { Some(*n) } else { None })
            .filter(|n| self.job.state[*n].waiting.is_none())
            .collect();
        self.flush_all(Step::FlushRenamed)?;
        // As it is now: somebody may have written to it since the plan.
        let stamp = |n: usize| {
            self.now
                .get(&n)
                .copied()
                .or(self.item(n).was)
                .unwrap_or_default()
        };
        let stamps = placed.iter().map(|n| (*n as u32, stamp(*n))).collect();
        self.put(vec![Record::InPlace(stamps)])?;
        placed.into_iter().for_each(|n| self.end(n, End::Done));
        self.names_back(&all, inside)
    }
    /// A rename came to nothing. A file under its parked name is never left
    /// there: it goes on when the user says so.
    fn refused(&mut self, n: usize, why: Trouble) -> Go {
        self.unless_gone(&why)?;
        if self.sofar.parked[n] && why != Trouble::Missing {
            return self.wait_for(n, Clash::Stuck(why.code()));
        }
        self.fail(n, why);
        Ok(())
    }
    /// One rename. Nothing when it went, or when it now waits for the user.
    fn turn(&mut self, turn: Turn) -> Go<Option<Trouble>> {
        let n = turn.item();
        let (from, to, was) = (
            self.from(n),
            self.to(n),
            self.item(n).was.unwrap_or_default(),
        );
        let (a, b) = match (
            self.folder(from.folder, Will::Take)?,
            self.folder(to.folder, Will::Change)?,
        ) {
            (Ok(a), Ok(b)) => (a, b),
            (Ok(a), Err(f)) if f.why() == Why::Denied && self.item(n).writer != Writer::Ours => {
                // Windows' engine can ask for what we may not do.
                match self.folder(to.folder, Will::Take)? {
                    Ok(b) => (a, b),
                    Err(f) => return Ok(Some(f.into())),
                }
            }
            (Ok(_), Err(f)) if f.why() == Why::Missing => return Ok(Some(Trouble::Folder)),
            (Err(f), _) | (_, Err(f)) => return Ok(Some(f.into())),
        };
        let hidden = parked(self.job.id, n);
        let now = if self.sofar.parked[n] {
            &hidden
        } else {
            &from.name
        };
        let park = turn == Turn::Park(n);
        let (place, new) = if park { (&a, &hidden) } else { (&b, &to.name) };
        if park {
            self.put(vec![Record::Parking(vec![n as u32])])?;
        }
        if self.item(n).writer != Writer::Ours {
            let must = if self.forward(n) { Must::Go } else { Must::No };
            let r = self.turn_windows(n, must, (&a, now), (place, new))?;
            if r.is_none() && self.job.state[n].waiting.is_none() {
                self.sofar.parked[n] = park
            }
            return Ok(r);
        }
        let file = match self.patiently(|| self.sys.open(&a, now, How::Rename)) {
            Ok(f) => f,
            Err(f) => return Ok(Some(self.who(f, &a, now))),
        };
        // Only this job gives a parked name, so that is the file, whatever was
        // written into it since.
        let same =
            self.sofar.parked[n] || file.stamp().same_file(&was) || file.stamp().unchanged(&was);
        let same = same || !takes(self.sys, Step::SameFile);
        if !same || file.look.folder() != self.item(n).folder {
            return Ok(Some(Trouble::Changed));
        }
        self.now.insert(n, file.stamp());
        match self.sys.rename(&file, place, new) {
            Ok(()) => {
                self.sofar.parked[n] = park;
                if park {
                    drop(file);
                    self.flush_all(Step::FlushParked)?;
                }
                Ok(None)
            }
            Err(f) if f.why() == Why::Taken => {
                self.late(n, &b, &to.name)?;
                Ok(None)
            }
            Err(f) if f.why().away() && !self.drives_gone().is_empty() => Err(Halt::Away),
            // It may be renamed, and is not: somebody has something in it open.
            Err(f) if f.why() == Why::Denied && self.item(n).folder => {
                Ok(Some(Trouble::Busy(vec![])))
            }
            Err(f) if self.gone(n) => {
                self.wait_for(n, Clash::Stuck(f.code))?;
                Ok(None)
            }
            Err(f) => Ok(Some(self.who(f, &a, now))),
        }
    }
    /// Through Windows' engine. A name that came back changed is a late clash,
    /// so the file gets its old name again and the user is asked.
    fn turn_windows(
        &mut self,
        n: usize,
        must: Must,
        from: (&Folder, &Name),
        to: (&Folder, &Name),
    ) -> Go<Option<Trouble>> {
        let asking = self.item(n).writer == Writer::Asking;
        let was = self.item(n).was.unwrap_or_default();
        let ours = *from.1 == parked(self.job.id, n);
        match self.there(from.0, from.1) {
            Ok(Some(l)) if ours || l.stamp.same_file(&was) || l.stamp.unchanged(&was) => {
                self.now.insert(n, l.stamp);
            }
            Ok(Some(_)) => return Ok(Some(Trouble::Changed)),
            Ok(None) => return Ok(Some(Trouble::Missing)),
            Err(f) => return Ok(Some(f.into())),
        }
        // A name that came back changed is put right in the same round.
        let Some(_inside) = self.round(true, must)? else {
            return Ok(Some(ENDED.into()));
        };
        let one = |order: Order, must| -> Go<Res<Arrived>> {
            let mut said = self.windows(&[order], asking, must, &|_, _| true)?;
            Ok(said.pop().expect("one answer"))
        };
        match one(Order::Rename { from, to }, must)? {
            Ok(Arrived::Named(name)) if name == *to.1 => Ok(None),
            Ok(Arrived::Named(name)) => {
                let back = Order::Rename {
                    from: (to.0, &name),
                    to: from,
                };
                // Under a name that nobody else knows.
                let back = one(back, Must::Now)?;
                let back = matches!(back, Ok(Arrived::Named(b)) if b == *from.1);
                if !back && *to.1 == self.to(n).name {
                    // It stays under the name that Windows gave it.
                    self.note(n, Note::Named(name.clone()));
                    self.put(vec![Record::Answered(vec![(n as u32, Change::Name(name))])])?;
                } else {
                    self.late(n, to.0, to.1)?
                }
                Ok(None)
            }
            Ok(_) => Ok(Some(Trouble::Lost)),
            // Windows did not say. It went when only the new name has it.
            Err(f) if f.code == NO_ANSWER && matches!(self.there(from.0, from.1), Ok(None)) => {
                let new = self.there(to.0, to.1).ok().flatten();
                let went = new.is_some_and(|l| l.stamp.same_file(&was) || l.stamp.unchanged(&was));
                Ok((!went).then_some(Trouble::Lost))
            }
            Err(f) => Ok(Some(self.who(f, from.0, from.1))),
        }
    }
    /// Take one rename back. False when the file stays where it is now.
    fn turn_back(&mut self, turn: Turn) -> Go<bool> {
        let n = turn.item();
        let went_on = turn == Turn::Park(n) && !self.sofar.parked[n];
        if self.job.state[n].waiting.is_some() || went_on {
            return Ok(true);
        }
        let (from, to, was) = (
            self.from(n),
            self.to(n),
            self.item(n).was.unwrap_or_default(),
        );
        let (Ok(a), Ok(b)) = (
            self.folder(from.folder, self.will(n))?,
            self.folder(to.folder, Will::Take)?,
        ) else {
            return Ok(false);
        };
        // A parked file that went on to its name goes back to where it began.
        let hidden = parked(self.job.id, n);
        let (at, name) = if turn == Turn::Park(n) {
            (&a, &hidden)
        } else {
            (&b, &to.name)
        };
        let back = if self.item(n).writer != Writer::Ours {
            self.turn_windows(n, Must::Go, (at, name), (&a, &from.name))?
                .is_none()
                && self.job.state[n].waiting.is_none()
        } else {
            let known = |s: Stamp| *name == hidden || s.same_file(&was) || s.unchanged(&was);
            self.patiently(|| self.sys.open(at, name, How::Rename))
                .is_ok_and(|f| known(f.stamp()) && self.sys.rename(&f, &a, &from.name).is_ok())
        };
        if back {
            self.sofar.parked[n] = false
        }
        Ok(back)
    }

    // --- away ------------------------------------------------------------

    /// A folder stays when something was to leave it before and is still in it:
    /// it would go along, and be reported as what stayed.
    fn recycle(&mut self) -> Go {
        let over =
            |n: &usize| self.sofar.ends[*n].is_some() || self.job.state[*n].waiting.is_some();
        let over: Vec<_> = (0..self.job.plan.items.len())
            .filter(|n| self.item(*n).act == Act::Recycle && over(n))
            .collect();
        let mut held = self.still_in(&over);
        for part in self.apart(self.left(&[Act::Recycle])) {
            self.unpin();
            if !self.stopping()? {
                for n in &part {
                    if self.item(*n).folder && held.contains(&self.key_of(&self.from(*n))) {
                        self.fail(*n, Trouble::NotEmpty)
                    }
                }
            }
            for asking in [false, true] {
                let part: Vec<_> = part
                    .iter()
                    .copied()
                    .filter(|n| (self.item(*n).writer == Writer::Asking) == asking)
                    .filter(|n| self.sofar.ends[*n].is_none())
                    .collect();
                if self.stopping()? {
                    part.into_iter().for_each(|n| self.end(n, End::Cancelled));
                    continue;
                }
                self.goes_well()?;
                self.recycle_part(part, asking)?;
            }
            held.extend(self.still_in(&part))
        }
        Ok(())
    }
    /// The folders in which one of these still is, however deep.
    fn still_in(&self, all: &[usize]) -> HashSet<Vec<u16>> {
        let gone =
            |end: &Option<End>| matches!(end, Some(End::Done | End::Failed(Trouble::Missing)));
        let stay = all.iter().filter(|n| !gone(&self.sofar.ends[**n]));
        let within: HashSet<_> = stay.map(|n| self.from(*n).folder).collect();
        within.into_iter().flat_map(|f| self.around(f)).collect()
    }
    /// The path of this folder, and of those it is in.
    fn around(&self, folder: u32) -> Vec<Vec<u16>> {
        let place = key(&self.job.plan.folders[folder as usize].place);
        let mut all: Vec<_> = above(&place).map(<[u16]>::to_vec).collect();
        all.push(place);
        all
    }
    /// As many as go to the bin at once. A folder goes after what this job has
    /// taken out of it, and nobody can move it while that is in hand.
    fn apart(&self, all: Vec<usize>) -> Vec<Vec<usize>> {
        let mut parts: Vec<Vec<usize>> = vec![];
        let (mut seen, mut open) = (HashSet::new(), HashSet::new());
        for n in all {
            let from = self.from(n);
            let full = parts.last().is_none_or(|part| part.len() == BATCH);
            if full || (self.item(n).folder && open.contains(&self.key_of(&from))) {
                parts.push(vec![]);
                seen.clear();
                open.clear()
            }
            if seen.insert(from.folder) {
                open.extend(self.around(from.folder))
            }
            parts.last_mut().expect("there is one by now").push(n)
        }
        parts
    }
    /// These go to the bin, by the name they have and if they are still what
    /// they were. What went by mistake, and an old file that has its name again
    /// after this, comes back in the same round. Copies of ours that the bin
    /// would not take are returned.
    fn recycle_part(&mut self, part: Vec<usize>, asking: bool) -> Go<Vec<usize>> {
        let (mut go, mut not) = (vec![], vec![]);
        let Some(inside) = self.round(!part.is_empty(), Must::No)? else {
            self.stopping()?;
            part.into_iter().for_each(|n| self.end(n, End::Cancelled));
            return Ok(not);
        };
        for n in part.iter().copied() {
            let (from, was) = (self.from(n), self.item(n).was.unwrap_or_default());
            let Some(at) = self.folder_for(n, from.folder, Will::Take)? else {
                continue;
            };
            match self.there(&at, &from.name) {
                Ok(Some(l)) if l.stamp.unchanged(&was) => go.push((n, at, from, was)),
                Ok(Some(_)) => self.fail(n, Trouble::Changed),
                Ok(None) => self.fail(n, Trouble::Missing),
                Err(f) => self.fail(n, f),
            }
        }
        if go.is_empty() {
            return Ok(not);
        }
        self.put(vec![Record::ToBin(go.iter().map(|g| g.0 as u32).collect())])?;
        let told = |_: u64, said: u32| {
            self.ahead.store(said, Relaxed);
            self.tell(false);
            true
        };
        let said = self.all_to_bin(
            go.iter()
                .map(|(_, at, from, was)| (at.as_ref(), &from.name, *was))
                .collect(),
            asking,
            &told,
        )?;
        let (mut lie, mut back) = (vec![], vec![]);
        for ((n, at, from, was), mut r) in go.into_iter().zip(said) {
            if matches!(&r, Err(f) if f.why() == Why::Busy) {
                r = self.to_bin(&at, &from.name, was, asking)?
            }
            match r {
                Ok(Some(b)) if b.stamp.same_file(&was) || was.id == 0 => {
                    self.saw(n, &Ok(()));
                    lie.push((n as u32, b));
                    self.end(n, End::Done)
                }
                // It is where it was, and still to be done.
                Err(f) if f.code == UNTRIED => back.push(n as u32),
                Ok(Some(b)) => {
                    self.wrong_one_back(n, &from, &b)?;
                    self.fail(n, Trouble::Changed)
                }
                Ok(None) => self.fail(n, Trouble::Lost),
                Err(f) if f.why() == Why::NoBin && self.item(n).act == Act::Unmake => not.push(n),
                Err(f) => {
                    let why = self.who(f, &at, &from.name);
                    self.fail(n, why)
                }
            }
        }
        self.flush_drives(Step::FlushBinned, lie.iter().map(|l| l.0 as usize))?;
        let went: Vec<_> = lie.iter().map(|l| l.0 as usize).collect();
        self.put(vec![Record::InBin(lie), Record::NotGone(back)])?;
        self.names_back(&part, inside)?;
        went.into_iter().for_each(|n| self.say_if_alone(n));
        Ok(not)
    }
    /// The turn for these, which go for good, if an old file comes back in the
    /// place of one. Nothing when the user has ended the job, and they with it.
    fn round_for_good(&mut self, all: &[usize]) -> Go<Option<Inside<'a>>> {
        let back = all.iter().any(|n| self.item(*n).back.is_some());
        let inside = self.round(back, Must::No)?;
        if inside.is_none() {
            self.stopping()?;
            all.iter().for_each(|n| self.end(*n, End::Cancelled))
        }
        Ok(inside)
    }
    /// For good. The user has said yes to that.
    fn delete(&mut self) -> Go {
        let all = self.left(&[Act::Delete]);
        for part in all.chunks(1000) {
            if self.stopping()? {
                part.iter().for_each(|n| self.end(*n, End::Cancelled));
                continue;
            }
            self.goes_well()?;
            let Some(inside) = self.round_for_good(part)? else {
                continue;
            };
            let mut go = vec![];
            for n in part {
                let from = self.from(*n);
                if let Some(at) = self.folder_for(*n, from.folder, Will::Take)? {
                    go.push((*n, at, from))
                }
            }
            self.put(vec![Record::Removing(
                go.iter().map(|g| g.0 as u32).collect(),
            )])?;
            *self.ahead.get_mut() = 0;
            let ends = each(self.sys.threads(), go, |(n, at, from)| {
                // What is left then, the next worker sees. Or it is still to be
                // done.
                if self.leaves() || self.fails() {
                    return (n, None);
                }
                let was = self.item(n).was.unwrap_or_default();
                // One without a lasting number is read before it goes.
                let how = match was.hash {
                    Some(_) => How::Take,
                    None => How::Remove,
                };
                let r = self
                    .patiently(|| self.sys.open(&at, &from.name, how))
                    .map_err(|f| self.who(f, &at, &from.name));
                let r = r.and_then(|f| {
                    // Checked and removed through one handle.
                    if !prove::is_still(self.sys, &f, &was)? {
                        return Err(Trouble::Changed);
                    }
                    // Asked before every single one: none of them comes back.
                    if self.watch.stop() {
                        return Ok(End::Cancelled);
                    }
                    self.sys.remove(f, None)?;
                    Ok(End::Done)
                });
                self.saw(n, &r);
                self.is_ahead(n);
                (n, Some(r.unwrap_or_else(End::Failed)))
            });
            for (n, end) in ends {
                if let Some(end) = end {
                    self.end(n, end)
                }
            }
            self.names_back(part, inside)?;
            self.stopping()?;
            self.notes_go(part)?
        }
        Ok(())
    }
    /// Windows' notes about what has just gone from the bin for good. Each goes
    /// when its file is gone on the disk as well: one that came back after a
    /// power cut could not be found in the bin without its note.
    fn notes_go(&mut self, all: &[usize]) -> Go {
        let done = |n: &usize| self.sofar.ends[*n] == Some(End::Done);
        let gone = |n: &usize| self.item(*n).known.is_some() && done(n);
        let all: Vec<_> = all.iter().copied().filter(gone).collect();
        if all.is_empty() {
            return Ok(());
        }
        self.flush_drives(Step::FlushEmptied, all.iter().copied())?;
        let mut go = vec![];
        for n in all {
            let from = self.from(n);
            let at = self.folder(from.folder, Will::Take)?.ok();
            go.extend(at.zip(bin::note_of(&from.name)).map(|it| (it, from.name)))
        }
        each(self.sys.threads(), go, |((at, note), name)| {
            if matches!(self.there(&at, &name), Ok(None)) {
                // One that stays is about nothing, and Windows shows none.
                let note = self.sys.open(&at, &note, How::Remove);
                let _ = note.and_then(|f| self.sys.remove(f, None));
            }
        });
        Ok(())
    }
    /// Copies of ours that are taken back: to the bin wherever there is one.
    fn unmake(&mut self) -> Go {
        let all = self.left(&[Act::Unmake]);
        let mut rooms = HashMap::new();
        for part in all.chunks(BATCH) {
            if self.stopping()? {
                part.iter().for_each(|n| self.end(*n, End::Cancelled));
                continue;
            }
            self.goes_well()?;
            let (mut bin, mut good) = (vec![], vec![]);
            for n in part.iter().copied() {
                let from = self.from(n);
                let Some(at) = self.folder_for(n, from.folder, Will::Take)? else {
                    continue;
                };
                let size = self.item(n).was.map_or(0, |w| w.size);
                let takes = bin_takes(self.sys, &mut rooms, &at, &from.name, size);
                (if takes { &mut bin } else { &mut good }).push(n)
            }
            // It may still say no to one of them.
            good.extend(self.recycle_part(bin, false)?);
            self.unmake_for_good(good)?
        }
        Ok(())
    }
    /// A copy lies in the bin, and its original is no longer the file that was
    /// copied. That is worth a word: the bin has the only one of its kind.
    fn say_if_alone(&mut self, n: usize) {
        let (item, bin) = (self.item(n), &self.job.state[n].bin);
        let (Act::Unmake, Some((old, stamp)), Some(bin)) = (item.act, &item.first, bin) else {
            return;
        };
        let place = &self.job.plan.folders[old.folder as usize];
        let is = |at: Folder| {
            let there = self.sys.open(&at, &old.name, How::Look).ok()?;
            let same = there.stamp().unchanged(stamp);
            // Without an ID, another file can have its size and time.
            let known = stamp.id != 0 || self.same_as_binned(bin, (&at, &old.name)) == Ok(true);
            Some(same && known)
        };
        let there = reach(self.sys, place, Will::Read).ok().and_then(Res::ok);
        if there.and_then(is) != Some(true) {
            self.note(n, Note::Binned)
        }
    }
    /// Without a bin a copy goes for good if its original still has all that
    /// is in it. Whatever else is in it may be nowhere else, so the user is
    /// asked.
    fn unmake_for_good(&mut self, all: Vec<usize>) -> Go {
        let mut go = vec![];
        for n in all {
            let from = self.from(n);
            let Some(at) = self.folder_for(n, from.folder, Will::Take)? else {
                continue;
            };
            let first = match self.item(n).first.clone() {
                Some((old, stamp)) => {
                    let home = self.folder(old.folder, Will::Read)?.ok();
                    home.map(|home| (home, old.name, stamp))
                }
                None => None,
            };
            go.push((n, at, from.name, first))
        }
        let looked = each(self.sys.threads(), go, |(n, at, name, first)| {
            if self.fails() {
                return (n, Err(Trouble::Failing));
            }
            let was = self.item(n).was.unwrap_or_default();
            let copy = self
                .hold(&at, &name)
                .map_err(|f| self.who(f, &at, &name))
                .and_then(|copy| {
                    let same = copy.file.stamp().unchanged(&was);
                    same.then_some(copy).ok_or(Trouble::Changed)
                });
            let r = copy.map(|copy| {
                let first = first.and_then(|(home, name, stamp)| {
                    let first = self.original(n, &copy, (&home, &name), &stamp);
                    let first = first.map_err(Trouble::from);
                    self.saw(n, &first);
                    first.ok().flatten()
                });
                (copy, first)
            });
            if r.is_err() {
                self.saw(n, &r)
            }
            (n, r)
        });
        // Broken off for this, a comparison says nothing.
        if self.stopping()? {
            looked.iter().for_each(|l| self.end(l.0, End::Cancelled));
            return Ok(());
        }
        let (mut good, mut ask) = (vec![], vec![]);
        for (n, r) in looked {
            match r {
                Ok((copy, Some(first))) => good.push((n, copy, first)),
                Ok((_, None)) => ask.push((n as u32, Clash::NoBin)),
                Err(why) => self.fail(n, why),
            }
        }
        self.put(vec![Record::Waiting(ask)])?;
        let all: Vec<usize> = good.iter().map(|g| g.0).collect();
        let Some(inside) = self.round_for_good(&all)? else {
            return Ok(());
        };
        let removing = all.iter().map(|n| *n as u32).collect();
        self.put(vec![Record::Removing(removing)])?;
        let before = self.begin_step();
        for (n, copy, _first) in good {
            if self.stopping()? {
                self.end(n, End::Cancelled);
                continue;
            }
            if self.fails() {
                break;
            }
            // Checked and removed through one handle.
            let r = self.sys.remove(copy.file, Some(&copy.all));
            let r = r.map_err(Trouble::from);
            self.saw(n, &r);
            self.end(n, r.map_or_else(End::Failed, |()| End::Done))
        }
        self.end_step(before);
        self.names_back(&all, inside)
    }
    /// The original of a copy, held, if all that the copy has is on it: its
    /// content and every stream, read from the disk itself.
    fn original(
        &self,
        n: usize,
        copy: &Held,
        (at, name): (&Folder, &Name),
        stamp: &Stamp,
    ) -> Res<Option<Vec<File>>> {
        let file = self.sys.open(at, name, How::Read)?;
        let keeps = at.volume.streams || copy.streams.is_empty();
        if !file.stamp().unchanged(stamp) || !keeps {
            return Ok(None);
        }
        let mut held = vec![file];
        for (s, _) in &copy.streams {
            held.push(self.sys.open_stream(at, name, s, How::Read)?)
        }
        Ok(self.proven(n, copy, at, name)?.then_some(held))
    }

    // --- out of the bin --------------------------------------------------

    /// Folders that come out of the bin in this job, by their paths.
    fn brought(&self) -> HashSet<Vec<u16>> {
        let all = self.left(&[Act::Restore]).into_iter();
        all.filter(|n| self.item(*n).folder)
            .map(|n| self.key_of(&self.to(n)))
            .collect()
    }
    fn key_of(&self, at: &At) -> Vec<u16> {
        let place = &self.job.plan.folders[at.folder as usize].place;
        below(&key(place), &at.name)
    }
    /// Whether this name is in one of these folders, however deep.
    fn is_in(&self, at: &At, folders: &HashSet<Vec<u16>>) -> bool {
        let inside = || {
            let place = key(&self.job.plan.folders[at.folder as usize].place);
            folders.contains(&place) || above(&place).any(|p| folders.contains(p))
        };
        !folders.is_empty() && inside()
    }
    /// How the folder is opened that this item goes to. Where only an
    /// administrator may write, Windows' engine asks for that.
    fn will(&self, n: usize) -> Will {
        if self.item(n).writer == Writer::Asking {
            Will::Take
        } else {
            Will::Change
        }
    }
    /// As many at once as Windows can do in one go. What goes into a folder
    /// that comes out of the bin itself waits for that one, and so do the
    /// folders that are made in it.
    fn restore(&mut self) -> Go {
        let (brought, mut new) = (self.brought(), HashSet::new());
        let mut part: Vec<usize> = vec![];
        for n in self.left(&[Act::Folder, Act::Restore]) {
            let to = self.to(n);
            let folder = self.item(n).act == Act::Folder;
            if folder && !self.is_in(&to, &brought) {
                continue;
            }
            let other = part.first().is_some_and(|m| self.will(*m) != self.will(n));
            if folder || other || part.len() == BATCH || self.is_in(&to, &new) {
                self.restore_part(std::mem::take(&mut part))?;
                new.clear()
            }
            if folder {
                self.make(vec![n])?;
                continue;
            }
            if self.item(n).folder {
                new.insert(self.key_of(&to));
            }
            part.push(n)
        }
        self.restore_part(part)
    }
    fn restore_part(&mut self, part: Vec<usize>) -> Go {
        let Some(will) = part.first().map(|n| self.will(*n)) else {
            return Ok(());
        };
        if self.stopping()? {
            part.into_iter().for_each(|n| self.end(n, End::Cancelled));
            return Ok(());
        }
        self.goes_well()?;
        let (mut items, mut all) = (vec![], vec![]);
        // What the user has agreed to replace goes first, and Windows brings
        // the other one in the same round.
        let whole = part.iter().any(|n| self.item(*n).old.is_some());
        let (going, inside) = self.make_way(part.clone(), whole)?;
        for n in going {
            let (to, back) = (self.to(n), self.item(n).back.clone());
            match self.folder(to.folder, will)? {
                Ok(at) => {
                    items.push(n);
                    let back = back.expect("Restore has something in the bin");
                    all.push((at, to.name, back))
                }
                Err(f) => self.fail(n, no_folder(f)),
            }
        }
        *self.ahead.get_mut() = 0;
        let told = |_: u64, said: u32| {
            self.ahead.store(said, Relaxed);
            self.tell(false);
            true
        };
        let asking = will == Will::Take;
        let mut said = self.all_out_of_bin(&all, asking, Must::No, &told)?;
        // The user has ended it before its turn had come. For these an old file
        // has made way, so they only go on.
        let ended = |k: &usize| said[*k].as_ref().is_err_and(by_user) && self.forward(items[*k]);
        let on: Vec<_> = (0..items.len()).filter(ended).collect();
        if !on.is_empty() {
            let all: Vec<_> = on.iter().map(|k| all[*k].clone()).collect();
            let again = self.all_out_of_bin(&all, asking, Must::Go, &told)?;
            on.into_iter().zip(again).for_each(|(k, r)| said[k] = r)
        }
        if said.iter().any(Result::is_ok) {
            self.flush_all(Step::FlushRestored)?
        }
        let mut placed = vec![];
        for ((n, (at, name, back)), r) in items.into_iter().zip(all).zip(said) {
            match r {
                Ok(new) => {
                    self.saw(n, &Ok(()));
                    if new != name {
                        self.note(n, Note::Named(new))
                    }
                    placed.push((n as u32, back.stamp))
                }
                // Undo gives the reason, and changes nothing else.
                Err(Trouble::Taken) if self.job.plan.kind == Kind::Restore => {
                    self.late(n, &at, &name)?
                }
                Err(why) => self.fail(n, why),
            }
        }
        let done: Vec<_> = placed.iter().map(|p| p.0 as usize).collect();
        self.put(vec![Record::InPlace(placed)])?;
        done.into_iter().for_each(|n| self.end(n, End::Done));
        self.names_back(&part, inside)
    }
    /// One thing comes back to a name, whatever the user says by now.
    fn out_of_bin(&mut self, to: &At, bin: &Binned, must: Must) -> Go<Result<Name, Trouble>> {
        let at = match self.folder(to.folder, Will::Change)? {
            Ok(f) => f,
            Err(f) => return Ok(Err(no_folder(f))),
        };
        let all = [(at, to.name.clone(), bin.clone())];
        let mut said = self.all_out_of_bin(&all, false, must, &|_, _| true)?;
        let said = said.pop().expect("one answer");
        if said.is_ok() {
            self.flush_all(Step::FlushRestored)?
        }
        Ok(said)
    }
    /// Where in the bin this lies: by its ID, wherever that is. Where IDs do
    /// not last, at the place it was seen at, if it still looks the same.
    fn place_in_bin(&self, near: &Folder, bin: &Binned) -> Res<Option<PathBuf>> {
        if bin.stamp.id != 0 {
            return Ok(self.in_bin(near, &bin.stamp)?.map(|b| b.place));
        }
        let Some((home, name)) = bin.place.parent().zip(Name::of(&bin.place)) else {
            return Ok(None);
        };
        let home = self.sys.folder(home, Will::Take);
        match home.and_then(|home| self.there(&home, &name)) {
            Ok(there) => Ok(there
                .filter(|l| is_it(l, &bin.stamp))
                .map(|_| bin.place.clone())),
            Err(f) if f.why() == Why::Missing => Ok(None),
            Err(f) => Err(f),
        }
    }
    /// What there is to do before this has its name again.
    fn way_back(&self, at: &Folder, name: &Name, bin: &Binned) -> Result<Back, Trouble> {
        let here = || {
            let there = self.there(at, name);
            there.is_ok_and(|l| l.is_some_and(|l| is_it(&l, &bin.stamp)))
        };
        let lasts = bin.stamp.id != 0;
        if lasts && here() {
            return Ok(Back::Here(name.clone()));
        }
        let Some(place) = self.place_in_bin(at, bin)? else {
            // It came back before a cut.
            let back = if lasts {
                self.came_back(at, &bin.stamp)?
            } else {
                here().then(|| name.clone())
            };
            return back.map(Back::Here).ok_or(Trouble::NotInBin);
        };
        match self.there(at, name)? {
            None => Ok(Back::From(place)),
            Some(_) => Err(Trouble::Taken),
        }
    }
    /// These come back to their names, as one order. The name each has then:
    /// another one when somebody took its own at the last moment.
    fn all_out_of_bin(
        &self,
        all: &[(Arc<Folder>, Name, Binned)],
        asking: bool,
        must: Must,
        told: ToldOfAll,
    ) -> Go<Vec<Result<Name, Trouble>>> {
        let ways: Vec<_> = all
            .iter()
            .map(|(at, name, bin)| self.way_back(at, name, bin))
            .collect();
        let mut orders = vec![];
        for ((at, name, _), way) in all.iter().zip(&ways) {
            if let Ok(Back::From(bin)) = way {
                let to = (at.as_ref(), name);
                orders.push(Order::Restore { bin, to })
            }
        }
        let mut said = vec![];
        if !orders.is_empty() {
            said = self.windows(&orders, asking, must, told)?
        }
        drop(orders);
        let mut said = said.into_iter();
        let mut out = vec![];
        for ((at, name, bin), way) in all.iter().zip(ways) {
            out.push(match way {
                Err(why) => Err(why),
                Ok(Back::Here(name)) => Ok(name),
                Ok(Back::From(_)) => {
                    let said = said.next().expect("one answer for each order");
                    self.has_come(said, at, name, bin)
                }
            })
        }
        Ok(out)
    }
    /// The name of what Windows has given back, seen there.
    fn has_come(
        &self,
        said: Res<Arrived>,
        at: &Folder,
        name: &Name,
        bin: &Binned,
    ) -> Result<Name, Trouble> {
        let name = match said {
            Ok(Arrived::Named(name)) => name,
            Ok(_) => return Err(Trouble::Lost),
            // Windows did not say, so it is looked for where it was to be.
            Err(f) if f.code == NO_ANSWER => name.clone(),
            Err(f) => return Err(f.into()),
        };
        // Windows has said that it came. Only another file, or none, says no.
        let there = self.there(at, &name);
        if there.is_ok_and(|l| !l.is_some_and(|l| is_it(&l, &bin.stamp))) {
            return Err(match self.place_in_bin(at, bin)? {
                Some(_) => Trouble::Unknown,
                None => Trouble::Lost,
            });
        }
        Ok(name)
    }
    /// Another file had the name when Windows came for it, and nobody said yes
    /// to that one. It gets its name again, or `name (2)`, or the user hears
    /// that it is in the bin.
    fn wrong_one_back(&mut self, n: usize, at: &At, bin: &Binned) -> Go {
        // On no record: only this knows that it is there.
        let mut back = self.out_of_bin(at, bin, Must::Now)?;
        if back == Err(Trouble::Taken) {
            if let Ok(folder) = self.folder(at.folder, Will::Change)? {
                let name = self.free(&folder, &at.name);
                back = self.out_of_bin(&At { name, ..*at }, bin, Must::Now)?
            }
        }
        match back {
            Ok(name) if name == at.name => return Ok(()),
            Ok(name) => self.note(n, Note::OldNamed(name)),
            Err(why) => self.note(n, Note::OldInBin(why)),
        }
        self.put(vec![])
    }
    /// Undoing a Replace: the new files have left, and the old ones return.
    fn old_files_back(&mut self, all: &[usize]) -> Go {
        let (mut items, mut old) = (vec![], vec![]);
        for n in all.iter().copied() {
            let item = self.item(n);
            let (Some(back), Some(mut from)) = (item.back.clone(), item.from.clone()) else {
                continue;
            };
            if self.sofar.back[n] || self.sofar.ends[n] != Some(End::Done) {
                continue;
            }
            from.name = item.old_name.clone().unwrap_or(from.name);
            match self.folder(from.folder, Will::Change)? {
                Ok(at) => {
                    items.push(n);
                    old.push((at, from.name, back))
                }
                Err(f) => self.is_back(n, &from.name, Err(no_folder(f)))?,
            }
        }
        let said = self.all_out_of_bin(&old, false, Must::Go, &|_, _| true)?;
        if said.iter().any(Result::is_ok) {
            self.flush_all(Step::FlushRestored)?
        }
        for ((n, (_, first, _)), said) in items.into_iter().zip(old).zip(said) {
            self.is_back(n, &first, said)?
        }
        Ok(())
    }
    /// What became of an old file on its way out of the bin. One that did not
    /// come in its round is tried once more at the end, and told of then. For a
    /// drive that cannot be had now the job waits.
    fn is_back(&mut self, n: usize, first: &Name, said: Result<Name, Trouble>) -> Go {
        self.sofar.back[n] = said.is_ok();
        match said {
            Ok(name) if name == *first => {}
            Ok(name) => self.note(n, Note::OldNamed(name)),
            Err(_) if self.holds.load(Relaxed) => {}
            // Also when so many before it have failed that it was not tried: it
            // lies there, and that is said.
            Err(why) => {
                self.unless_gone(&why)?;
                self.note(n, Note::OldInBin(why))
            }
        }
        Ok(())
    }
    /// The end of a round: whatever can have its name again has it before
    /// somebody else gets the turn.
    fn names_back(&mut self, all: &[usize], inside: Inside<'a>) -> Go {
        if inside.turn.is_some() {
            self.old_files_back(all)?;
            self.binned_back(all)?
        }
        Ok(())
    }

    // --- protected folders -----------------------------------------------

    /// Windows' engine writes the final name at once, with its question for an
    /// administrator. Nobody can flush there, so nothing is proven: it is
    /// compared, said, and the source of a move goes to the bin.
    fn protected(&mut self) -> Go {
        let asking = |n: &usize| self.item(*n).writer == Writer::Asking;
        let all: Vec<_> = self
            .left(&[Act::Copy, Act::Carry])
            .into_iter()
            .filter(asking)
            .collect();
        if all.is_empty() {
            return Ok(());
        }
        if self.stopping()? {
            all.into_iter().for_each(|n| self.end(n, End::Cancelled));
            return Ok(());
        }
        self.unpin();
        let mut go = vec![];
        for n in all {
            let (from, to) = (self.from(n), self.to(n));
            if let (Some(a), Some(b)) = (
                self.folder_for(n, from.folder, Will::Read)?,
                self.folder_for(n, to.folder, Will::Take)?,
            ) {
                go.push((n, a, from, b, to))
            }
        }
        self.put(vec![Record::Direct(
            go.iter().map(|g| g.0 as u32).collect(),
        )])?;
        let orders: Vec<_> = go
            .iter()
            .map(|(_, a, from, b, to)| Order::Copy {
                from: (a, &from.name),
                to: (b, &to.name),
            })
            .collect();
        let watch = self.watch;
        let said = if orders.is_empty() {
            vec![]
        } else {
            let items: Vec<_> = go.iter().map(|g| g.0).collect();
            self.ahead.store(0, Relaxed);
            self.all_by_windows(&items, &orders, true, Must::No, &|| !watch.stop())?
        };
        drop(orders);
        let mut away = vec![];
        for ((n, a, from, b, to), r) in go.into_iter().zip(said) {
            let name = match r {
                Ok(Arrived::Named(name)) => name,
                Ok(_) => {
                    self.fail(n, Trouble::Lost);
                    continue;
                }
                Err(f) => {
                    self.fail(n, f);
                    continue;
                }
            };
            self.note(n, Note::Unproven);
            if name != to.name {
                self.note(n, Note::Named(name.clone()))
            }
            match prove::same_tree(self.sys, (&a, &from.name), (&b, &name)) {
                Ok(true) => {
                    let stamp = self
                        .there(&b, &name)
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                        .stamp;
                    self.flush_drives(Step::FlushDirect, [n])?;
                    self.put(vec![
                        Record::Answered(vec![(n as u32, Change::Name(name))]),
                        Record::InPlace(vec![(n as u32, stamp)]),
                    ])?;
                    if self.item(n).act == Act::Carry {
                        away.push(n)
                    } else {
                        self.end(n, End::Done)
                    }
                }
                // A folder that was stopped half way. Its source is whole.
                Ok(false) if self.stopping()? => self.end(n, End::Cancelled),
                Ok(false) => self.fail(n, Trouble::Differs),
                Err(why) => self.fail(n, why),
            }
        }
        self.unpin();
        for n in away {
            let from = self.from(n);
            let at = match self.folder(from.folder, Will::Take)? {
                Ok(f) => f,
                Err(f) => {
                    self.note(n, Note::Stays(f.into()));
                    self.end(n, End::Done);
                    continue;
                }
            };
            self.put(vec![Record::Removing(vec![n as u32])])?;
            let was = self.item(n).was.unwrap_or_default();
            match self.to_bin(&at, &from.name, was, false)? {
                // It waited for its turn, and the user has ended it.
                Err(f) if is_cancelled(&f) => self.note(n, Note::Stays(Trouble::Left)),
                Ok(Some(b)) if b.stamp.same_file(&was) || was.id == 0 => {
                    self.note(n, Note::Binned);
                    self.flush_drives(Step::FlushBinned, [n])?;
                    self.put(vec![Record::SourceBinned(vec![(n as u32, b)])])?
                }
                Ok(Some(b)) => {
                    self.wrong_one_back(n, &from, &b)?;
                    self.note(n, Note::Stays(Trouble::Changed))
                }
                Ok(None) => self.note(n, Note::Stays(Trouble::Lost)),
                Err(f) => self.note(n, Note::Stays(f.into())),
            }
            self.end(n, End::Done)
        }
        Ok(())
    }

    // --- the end ---------------------------------------------------------

    fn flush(&self, step: Step, file: &File, how: Flush) -> Res<()> {
        if takes(self.sys, step) {
            self.sys.flush(file, how)
        } else {
            Ok(())
        }
    }
    /// Every name given and every file removed in the folders that are open.
    fn flush_all(&mut self, step: Step) -> Go {
        if !takes(self.sys, step) {
            return Ok(());
        }
        let mut volumes: HashMap<VolumeId, Arc<Folder>> = HashMap::new();
        for f in self.pins.values().filter(|f| f.change) {
            volumes.entry(f.volume.id).or_insert(f.clone());
        }
        volumes.into_values().try_for_each(|f| self.flush_names(&f))
    }
    fn flush_names(&self, on: &Folder) -> Go {
        match self.sys.flush_folder(on) {
            Ok(()) => Ok(()),
            Err(fault) if fault.why().away() && !self.drives_gone().is_empty() => Err(Halt::Away),
            Err(fault) => Err(Halt::Flush(fault)),
        }
    }
    /// The same on every drive that these items change something on, whether
    /// one of its folders is open or not.
    fn flush_drives(&self, step: Step, items: impl IntoIterator<Item = usize>) -> Go {
        if !takes(self.sys, step) {
            return Ok(());
        }
        let mut drives = vec![];
        for n in items {
            let item = self.item(n);
            // A source that is only read stays as it was.
            let reads = matches!(item.act, Act::Copy | Act::Folder);
            let from = item.from.iter().filter(|_| !reads);
            for at in from.chain(&item.to) {
                let drive = self.job.plan.folders[at.folder as usize].volume;
                if !drives.contains(&drive) && !self.absent.contains_key(&drive) {
                    drives.push(drive)
                }
            }
        }
        for drive in drives {
            if let Some(f) = self.open_on(drive)? {
                self.flush_names(&f)?
            }
        }
        Ok(())
    }
    /// A folder of the plan on this drive that we may change, because a flush
    /// needs that right. In a protected folder nobody has it, and what Windows
    /// did there is never called proven.
    fn open_on(&self, drive: VolumeId) -> Go<Option<Arc<Folder>>> {
        let mut open = self.pins.values();
        if let Some(f) = open.find(|f| f.change && f.volume.id == drive) {
            return Ok(Some(f.clone()));
        }
        let places = self.job.plan.folders.iter();
        for place in places.filter(|p| p.volume == drive) {
            if let Ok(f) = reach(self.sys, place, Will::Change).map_err(|_| Halt::Away)? {
                return Ok(Some(Arc::new(f)));
            }
        }
        Ok(None)
    }
    fn settle(&mut self) -> Go<Vec<Ended>> {
        // Nothing hides under a name of ours once this is over.
        for n in 0..self.job.state.len() {
            let s = &self.job.state[n];
            let over = s.placed.is_some() || self.sofar.ends[n] == Some(End::Done);
            if s.safe.is_none() || over || self.is_absent(n) || self.comes_from_absent(n) {
                continue;
            }
            if self.only_copy(n)? {
                self.sofar.ends[n] = Some(End::Failed(Trouble::Half(temporary(self.job.id, n))))
            } else {
                self.drop_temp(n)?
            }
        }
        self.flush_drives(Step::FlushEnd, 0..self.job.plan.items.len())?;
        // Whoever asked for it wants to find it.
        for (n, item) in self.job.plan.items.iter().enumerate() {
            let notes = &mut self.sofar.notes[n];
            let known = notes.iter().any(|n| matches!(n, Note::Named(_)));
            let done = self.sofar.ends[n] == Some(End::Done) && !known;
            if let (Some(to), Some(asked), true) = (&item.to, &item.asked, done) {
                notes.extend((to.name != *asked).then(|| Note::Named(to.name.clone())))
            }
            // What came out of the bin, and its folder leads elsewhere by now.
            let done = self.sofar.ends[n] == Some(End::Done) && item.act == Act::Restore;
            if let (Some(to), Some(was), true) = (&item.to, &item.known, done) {
                let shown = &self.job.plan.folders[to.folder as usize].shown;
                let name = notes.iter().find_map(|n| match n {
                    Note::Named(name) => Some(name),
                    _ => None,
                });
                let at = shown.join(name.unwrap_or(&to.name).os());
                let same = was.parent().is_some_and(|p| same_path(p, shown));
                notes.extend((!same).then_some(Note::Elsewhere(at)))
            }
        }
        let take = |(end, notes): (&Option<End>, &Vec<Note>)| Ended {
            end: end.clone().unwrap_or(End::Failed(Trouble::Left)),
            notes: notes.clone(),
        };
        let mut ends: Vec<_> = self
            .sofar
            .ends
            .iter()
            .zip(&self.sofar.notes)
            .map(take)
            .collect();
        self.put(vec![Record::Settled(ends.clone())])?;
        self.clear_aside(&mut ends)?;
        Ok(ends)
    }
}
fn aside_name(id: JobId) -> Name {
    aside(id)
}
/// Why nothing can come into a folder that could not be opened.
fn no_folder(fault: Fault) -> Trouble {
    match fault.why() {
        Why::Missing => Trouble::Folder,
        _ => fault.into(),
    }
}
/// How something comes back out of the bin.
enum Back {
    /// It has, under this name.
    Here(Name),
    /// It lies there.
    From(PathBuf),
}
/// One rename of a group.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    Park(usize),
    Go(usize),
}
impl Turn {
    fn item(self) -> usize {
        match self {
            Self::Park(n) | Self::Go(n) => n,
        }
    }
}
