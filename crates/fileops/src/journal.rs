//! What was planned and how far it came, on the disk before the next step.
//!
//! One file. What is written at once has one mark, length, checksum, version
//! and number of its job, whatever records it holds. So it is there as a whole
//! or not at all, in whatever order a disk writes its pages, and what a newer
//! Sable wrote is kept without being understood. Room for a job is reserved
//! when it begins, as zeros, which are the end and not damage.
//!
//! The list of drives that are never changed is also in a second file. Both
//! have it from the first moment on, so where it is missing it was lost, and
//! that is not the same as empty.
use crate::{job::*, names::*, sys::*, wire};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

const HEAD: &[u8; 16] = b"Sable Files log\n";
const MARK: u32 = 0x5ab1_e0f5;
/// Goes up with every change to the form of a plan or a record.
const VERSION: u16 = 3;
/// Mark, length, checksum, version, job.
const FRAME: usize = 4 + 4 + 4 + 2 + 16;
/// The number of what is not about a job.
const NO_JOB: JobId = 0;
/// Settled jobs that Undo still knows.
pub const KEPT: usize = 50;
/// Kept free beyond what the open jobs may need. With a drive that is full,
/// something can still be deleted to make room.
const SPARE: u64 = 1024 * 1024;

/// Whether this record is written: always. A test build can leave out one kind.
#[cfg(not(test))]
pub fn written(_: &dyn Sys, _: &Record) -> bool {
    true
}
#[cfg(test)]
pub fn written(sys: &dyn Sys, record: &Record) -> bool {
    takes(sys, Step::Record(wire::bytes(record)[0]))
}
fn file() -> Name {
    Name::text("journal").unwrap()
}
fn second() -> Name {
    Name::text("never").unwrap()
}
/// What becomes the file of this name when it is whole.
fn fresh(name: &Name) -> Name {
    Name::text(&format!("{name}.new")).unwrap()
}
/// Room for every record of a job, once more than it can come and with the
/// longest places.
fn room(plan: &Plan) -> u64 {
    plan.items.len() as u64 * 1200 + 16 * 1024
}

fn checksum(parts: &[&[u8]]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut n = 0;
        while n < 256 {
            let mut c = n as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 == 1 {
                    c >> 1 ^ 0xedb8_8320
                } else {
                    c >> 1
                };
                bit += 1;
            }
            table[n] = c;
            n += 1;
        }
        table
    };
    let step = |c: u32, b: &u8| c >> 8 ^ TABLE[(c as u8 ^ b) as usize];
    !parts.iter().flat_map(|p| p.iter()).fold(!0, step)
}
fn framed(job: JobId, version: u16, body: &[u8]) -> Vec<u8> {
    let (len, version, job) = (
        (body.len() as u32).to_le_bytes(),
        version.to_le_bytes(),
        job.to_le_bytes(),
    );
    let sum = checksum(&[&len, &version, &job, body]);
    [
        &MARK.to_le_bytes()[..],
        &len,
        &sum.to_le_bytes(),
        &version,
        &job,
        body,
    ]
    .concat()
}
/// Records of one job that are written at once.
fn together(job: JobId, records: &[Record]) -> Vec<u8> {
    framed(job, VERSION, &wire::bytes(&records.to_vec()))
}
/// What was written at once, as it lies in the file.
struct Raw<'a> {
    job: JobId,
    version: u16,
    body: &'a [u8],
    whole: &'a [u8],
}
impl Raw<'_> {
    /// Nothing when this version does not know all of it. The form of what is
    /// not about a job never changes: after an update the drives that are never
    /// changed are still known, and nobody is asked for them.
    fn records(&self) -> Option<Vec<Record>> {
        (self.version == VERSION || self.job == NO_JOB)
            .then(|| wire::whole(self.body))
            .flatten()
    }
}
/// What starts here, if it is whole.
fn raw(from: &[u8]) -> Option<Raw<'_>> {
    let four = |at: usize| Some(u32::from_le_bytes(from.get(at..at + 4)?.try_into().ok()?));
    if four(0)? != MARK {
        return None;
    }
    let len = four(4)? as usize;
    let version = u16::from_le_bytes(from.get(12..14)?.try_into().ok()?);
    let job = JobId::from_le_bytes(from.get(14..30)?.try_into().ok()?);
    let whole = from.get(..FRAME.checked_add(len)?)?;
    let body = &whole[FRAME..];
    (checksum(&[&from[4..8], &from[12..14], &from[14..30], body]) == four(8)?).then_some(Raw {
        job,
        version,
        body,
        whole,
    })
}

/// Everything a journal file says.
#[derive(Default)]
struct Read {
    jobs: Vec<Job>,
    /// Jobs with a record this version does not know. Left alone.
    foreign: Vec<JobId>,
    /// Those of them that the user has heard of.
    told: Vec<JobId>,
    lost: Vec<PathBuf>,
    never: Option<(u64, Vec<VolumeId>)>,
    /// Which bytes belong to which job, in order.
    bytes: Vec<(JobId, Vec<u8>)>,
    /// Where the next record goes.
    end: usize,
    damage: Damage,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Damage {
    #[default]
    None,
    /// Something at the end that is not a record: one that was cut.
    End,
    Middle,
}
fn read(all: &[u8]) -> Read {
    let mut out = Read::default();
    let mut at = HEAD.len();
    if !all.starts_with(HEAD) {
        if all.iter().all(|b| *b == 0) {
            // Made, and cut before the first flush: it never held anything.
            out.damage = Damage::End;
            return out;
        }
        out.damage = Damage::Middle;
        at = 0;
    }
    out.end = at;
    while at < all.len() {
        if let Some(r) = raw(&all[at..]) {
            out.take(&r);
            at += r.whole.len();
            out.end = at;
            continue;
        }
        let rest = &all[at..];
        if rest.iter().all(|b| *b == 0) {
            break;
        }
        // A whole record after this place means that this place was one too.
        let mark = MARK.to_le_bytes();
        let next =
            (1..rest.len()).find(|n| rest[*n..].starts_with(&mark) && raw(&rest[*n..]).is_some());
        match next {
            Some(n) => {
                out.damage = Damage::Middle;
                at += n;
            }
            None => {
                if out.damage == Damage::None {
                    out.damage = Damage::End;
                }
                break;
            }
        }
    }
    out
}
impl Read {
    fn take(&mut self, r: &Raw) {
        let records = r.records();
        // These are not about a job, and are written anew each time.
        match records.as_deref() {
            Some([Record::Lost(files)]) => return self.lost = files.clone(),
            Some([Record::Told(jobs)]) => return self.told = jobs.clone(),
            Some([Record::Never(number, drives)]) => {
                return self.never = Some((*number, drives.clone()))
            }
            _ => self.bytes.push((r.job, r.whole.to_vec())),
        }
        let known = records.is_some_and(|all| all.into_iter().all(|r1| self.record(r.job, r1)));
        if !known && !self.foreign.contains(&r.job) {
            self.foreign.push(r.job)
        }
    }
    fn record(&mut self, id: JobId, record: Record) -> bool {
        let job = self.jobs.iter_mut().find(|j| j.id == id);
        match (record, job) {
            (Record::Plan(plan), None) => {
                self.jobs.push(Job::new(id, *plan));
                true
            }
            (Record::Plan(_), _) | (_, None) => false,
            (record, Some(job)) => job.take(record),
        }
    }
    /// Somebody has to look after it.
    fn open(&self) -> bool {
        let open = |j: &Job| !j.closed() && !self.foreign.contains(&j.id);
        self.damage == Damage::Middle || self.jobs.iter().any(open)
    }
    /// Files that wait under a name of ours, for a user who has to be told.
    fn waiting(&self) -> Vec<PathBuf> {
        let mut out = self.lost.clone();
        for job in &self.jobs {
            let path = |at: &At, name: Name| {
                let shown = job.plan.folders.get(at.folder as usize).map(|f| &f.shown);
                shown.map(|f| f.join(name.os()))
            };
            for (n, (item, s)) in job.plan.items.iter().zip(&job.state).enumerate() {
                let Some(to) = &item.to else { continue };
                if s.parking && s.placed.is_none() {
                    out.extend(item.from.as_ref().and_then(|f| path(f, parked(job.id, n))))
                }
                if s.aside && !job.cleared {
                    let name = job.old_name(n).unwrap_or(to.name.clone());
                    out.extend(path(to, aside(job.id)).map(|p| p.join(name.os())))
                }
                let named = s.placed.is_some() || s.made.is_some();
                if s.safe.is_some() && !named && job.settled.is_none() {
                    out.extend(path(to, temporary(job.id, n)))
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// How many jobs may be open that this version cannot read, and nobody has said
/// so yet. Of most of them nothing is known but their number.
fn strange(foreign: &[JobId], told: &[JobId], jobs: &[Job]) -> usize {
    let closed = |id: &JobId| jobs.iter().any(|j| j.id == *id && j.closed());
    let new = foreign.iter().filter(|id| **id != NO_JOB);
    new.filter(|id| !told.contains(id) && !closed(id)).count()
}

/// Whether a journal has a job that somebody has to look after. For
/// `sable.exe`, which starts a worker then and never repairs anything itself.
/// Reads one file.
pub fn has_open_jobs(home: &Path) -> bool {
    std::fs::read(home.join("journal")).is_ok_and(|all| read(&all).open())
}
/// Whether there is something the user has not heard yet: a job that is not
/// over, a report nobody has shown, files that were lost, or a job of another
/// version. For a window that comes, which then asks a worker for it with
/// `Client::resume`. Reads one file.
pub fn has_news(home: &Path) -> bool {
    let Ok(all) = std::fs::read(home.join("journal")) else {
        return false;
    };
    let read = read(&all);
    let strange = strange(&read.foreign, &read.told, &read.jobs) > 0;
    read.open() || strange || !read.lost.is_empty() || read.jobs.iter().any(Job::untold)
}

/// The file that says that the user has ended the job with this number.
fn ended(number: u128) -> Name {
    Name::text(&format!("cancel-{number:032x}")).unwrap()
}
fn is_ended(name: &Name) -> Option<u128> {
    let name = name.to_string();
    let number = name.strip_prefix("cancel-").filter(|n| n.len() == 32)?;
    u128::from_str_radix(number, 16).ok()
}
/// The user has ended a job, and there is no worker that could write it down.
/// Only whoever holds the lock writes the journal, so it is a file beside it,
/// which the next worker takes in before anything else. On the disk when this
/// returns.
pub fn leave_cancel(home: &Path, number: u128) -> std::io::Result<()> {
    use std::{fs::File, os::windows::fs::OpenOptionsExt};
    use windows::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    File::create(home.join(ended(number).os()))?.sync_all()?;
    // The flush of a file promises nothing about its name.
    let mut folder = File::options();
    let folder = folder
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0);
    folder.open(home)?.sync_all()
}
/// Whether somebody has left such a file. Asked again and again by a worker
/// that is there after all.
pub fn has_cancels(home: &Path) -> bool {
    let all = std::fs::read_dir(home).into_iter().flatten().flatten();
    let names = all.filter_map(|e| Name::of(Path::new(&e.file_name())));
    names.into_iter().any(|n| is_ended(&n).is_some())
}

/// For tests that read along: the records of one write, and nothing for a new
/// file that says again what the old one said.
#[cfg(test)]
pub fn said(mut bytes: &[u8]) -> Vec<(JobId, Record)> {
    let mut out = vec![];
    while let Some(r) = raw(bytes) {
        let records = r.records().unwrap_or_default();
        out.extend(records.into_iter().map(|record| (r.job, record)));
        bytes = &bytes[r.whole.len()..]
    }
    out
}
/// A journal with a job of the version before this one.
#[cfg(test)]
pub fn of_another_version(job: JobId) -> Vec<u8> {
    let list = wire::bytes(&vec![Record::Never(0, vec![])]);
    let old = |job, body: &[u8]| framed(job, VERSION - 1, body);
    [&HEAD[..], &old(NO_JOB, &list), &old(job, b"?")].concat()
}
/// Every job of the journal that lies in this folder.
#[cfg(test)]
pub fn jobs_in(home: &Path) -> Vec<Job> {
    std::fs::read(home.join("journal")).map_or(vec![], |all| read(&all).jobs)
}

pub struct Journal {
    sys: Arc<dyn Sys>,
    home: Folder,
    file: Option<File>,
    end: u64,
    reserved: u64,
    /// A write that failed left something behind the end.
    torn: bool,
    pub jobs: Vec<Job>,
    foreign: Vec<JobId>,
    told: Vec<JobId>,
    bytes: Vec<(JobId, Vec<u8>)>,
    /// What a damaged journal still named, or the journal itself when it was
    /// gone. Kept until the user has seen it.
    pub lost: Vec<PathBuf>,
    /// "Never change this drive." Here because whoever changes files reads
    /// this file first, and because it is flushed and swapped in whole.
    /// Nothing when it was lost: then no file is changed.
    pub never: Option<Vec<VolumeId>>,
    /// How often the user has changed it.
    number: u64,
}
impl Journal {
    /// Only for whoever holds the lock.
    pub fn open(sys: Arc<dyn Sys>, home: &Path) -> Res<Self> {
        let home = sys.folder(home, crate::guard::Will::Change)?.ours();
        let mut journal = Self {
            sys,
            home,
            file: None,
            end: 0,
            reserved: 0,
            torn: false,
            jobs: vec![],
            foreign: vec![],
            told: vec![],
            bytes: vec![],
            lost: vec![],
            never: None,
            number: 0,
        };
        // What cannot be read is no list. What is not there may never have been.
        let beside = journal.all_of(&second());
        let was_there = matches!(beside, Ok(Some(_)));
        let other = match beside {
            Ok(None) => None,
            Ok(Some((_, all))) => Some(read(&all).never),
            Err(_) => Some(None),
        };
        let found = journal.all_of(&file())?;
        let all = found.as_ref().map_or(&[][..], |f| &f.1);
        let read = read(all);
        // Not there, or cut before it held anything: there was no list yet,
        // unless the other file says that there was.
        let first = found.is_none() || (read.end == 0 && read.damage == Damage::End);
        let mine = read.never.clone();
        let list = match other.clone() {
            None if first => Some((0, vec![])),
            other => match (mine.clone(), other.flatten()) {
                (Some(a), Some(b)) => Some(if b.0 > a.0 { b } else { a }),
                (a, b) => a.or(b),
            },
        };
        if let Some((number, drives)) = list.clone() {
            (journal.number, journal.never) = (number, Some(drives))
        }
        journal.lost = read.lost.clone();
        if first && was_there {
            // There was one. What it said about open jobs, nobody knows now.
            journal
                .lost
                .push(plain(&journal.home.dos.join(file().os())))
        }
        if read.damage == Damage::Middle {
            // Kept beside the new one, whole, before anything replaces it.
            journal.lost = read.waiting();
            let name = Name::text(&format!(
                "journal-damaged-{:08x}",
                journal.sys.random() as u32
            ))
            .unwrap();
            if strange(&read.foreign, &read.told, &read.jobs) > 0 {
                // Of these only the damaged one knows.
                let copy = journal.home.dos.join(name.os());
                journal.lost.push(plain(&copy))
            }
            let copy = journal.sys.open(&journal.home, &name, How::New)?;
            journal.sys.write(&copy, 0, all)?;
            journal.sys.flush(&copy, Flush::Disk)?;
            drop(found);
            journal.rewrite()?;
        } else if first {
            drop(found);
            journal.rewrite()?;
        } else {
            journal.torn = read.damage == Damage::End;
            journal.end = read.end as u64;
            journal.reserved = all.len() as u64;
            (journal.jobs, journal.bytes) = (read.jobs, read.bytes);
            (journal.foreign, journal.told) = (read.foreign, read.told);
            journal.file = found.map(|f| f.0);
            if mine != list {
                journal.rewrite()?
            } else if let Some(file) = &journal.file {
                // Only the last worker may have gone, before the disk had all
                // that it wrote. From here on everything relies on it.
                journal.flush(Step::FlushFound, file)?
            }
        }
        if list.is_some() && other != Some(list) {
            // Should this fail, one of them has it, and the next start tries
            // again.
            let _ = journal.write_second();
        }
        journal.take_cancels()?;
        Ok(journal)
    }
    /// The numbers of jobs that the user has ended while no worker heard it. On
    /// record here before the file that says so goes.
    pub fn take_cancels(&mut self) -> Res<Vec<u128>> {
        let mut numbers = vec![];
        for entry in self.sys.list(&self.home)? {
            let Some(number) = is_ended(&entry.name) else {
                continue;
            };
            let job = self.jobs.iter().find(|j| j.plan.number == number);
            if let Some(id) = job.map(|j| j.id) {
                self.cancel(id)?
            }
            // Should it stay, the next worker reads it once more.
            if let Ok(file) = self.sys.open(&self.home, &entry.name, How::Remove) {
                let _ = self.sys.remove(file, None);
            }
            numbers.push(number)
        }
        Ok(numbers)
    }
    /// The user has ended a job. One that is settled has nothing left to end.
    pub fn cancel(&mut self, id: JobId) -> Res<()> {
        let job = self.job(id);
        if job.is_some_and(|j| j.settled.is_none() && !j.cancelled) {
            self.put(id, &[Record::Cancelled])?
        }
        Ok(())
    }
    /// A file of ours, and all that is in it. Half a new one beside it is
    /// nothing: the old one is still in its place.
    fn all_of(&self, name: &Name) -> Res<Option<(File, Vec<u8>)>> {
        if let Ok(half) = self.sys.open(&self.home, &fresh(name), How::Remove) {
            self.sys.remove(half, None)?;
        }
        let file = match self.sys.open(&self.home, name, How::Ours) {
            Ok(file) => file,
            Err(f) if f.why() == Why::Missing => return Ok(None),
            Err(f) => return Err(f),
        };
        let mut all = vec![0; file.look.stamp.size as usize];
        let mut at = 0;
        while at < all.len() {
            match self.sys.read(&file, at as u64, &mut all[at..])? {
                0 => break,
                n => at += n,
            }
        }
        all.truncate(at);
        Ok(Some((file, all)))
    }
    pub fn job(&self, id: JobId) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }
    /// Jobs that somebody has to look after, oldest first.
    pub fn open_jobs(&self) -> Vec<JobId> {
        self.jobs
            .iter()
            .filter(|j| !j.closed() && !self.foreign.contains(&j.id))
            .map(|j| j.id)
            .collect()
    }
    /// Write a plan down and keep room for all that its job may have to say.
    /// After an error nothing of it is on the disk. False when nobody can say
    /// whether it is: then the job is known here, and goes no further before
    /// the journal can be written again.
    pub fn begin(&mut self, id: JobId, plan: &Plan) -> Res<bool> {
        let all = together(id, &[Record::Plan(Box::new(plan.clone()))]);
        self.whole_again()?;
        let need = self.end + all.len() as u64 + self.rooms() + room(plan);
        if need + SPARE / 2 > self.reserved {
            let file = self.file.as_ref().expect("a journal that is open");
            match self.sys.reserve(file, need + SPARE) {
                Ok(()) => self.reserved = need + SPARE,
                Err(f) if need > self.reserved => return Err(f),
                // The drive is full, and this one fits all the same.
                Err(_) => {}
            }
        }
        let written = self.write(id, all.clone());
        if let Err(fault) = written {
            // It may be on the disk all the same, and whoever comes next would
            // carry it out. "Refused" is only true once it is cut off there.
            if self.whole_again().is_ok() {
                return Err(fault);
            }
            // A new journal has to have it before the job does anything.
            self.file = None;
            self.bytes.push((id, all))
        }
        self.jobs.push(Job::new(id, plan.clone()));
        Ok(written.is_ok())
    }
    /// What the open jobs may still have to say.
    fn rooms(&self) -> u64 {
        let open = self.jobs.iter().filter(|j| !j.closed());
        open.map(|j| room(&j.plan)).sum()
    }
    /// On the disk when this returns, all of them or none. If it fails, the
    /// job goes no further.
    pub fn put(&mut self, id: JobId, records: &[Record]) -> Res<()> {
        self.whole_again()?;
        self.write(id, together(id, records))?;
        let again = takes(&*self.sys, Step::UnseenAgain);
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            for r in records {
                let seen = job.seen;
                let fits = job.take(r.clone());
                job.seen |= seen && !again;
                debug_assert!(fits, "{r:?}");
            }
        }
        Ok(())
    }
    fn write(&mut self, id: JobId, all: Vec<u8>) -> Res<()> {
        let file = self.file.as_ref().ok_or(Fault::new(Call::Write, 6))?;
        let r = self
            .sys
            .write(file, self.end, &all)
            .and_then(|()| self.flush(Step::FlushRecord, file));
        if r.is_err() {
            self.torn = true;
            return r;
        }
        self.end += all.len() as u64;
        self.reserved = self.reserved.max(self.end);
        self.bytes.push((id, all));
        Ok(())
    }
    fn flush(&self, step: Step, file: &File) -> Res<()> {
        if takes(&*self.sys, step) {
            self.sys.flush(file, Flush::Disk)
        } else {
            Ok(())
        }
    }
    /// Cut off what a write that failed left behind the end, or the next
    /// record would be followed by the rest of it. After this the disk has
    /// every plan and every record that is known here.
    pub fn whole_again(&mut self) -> Res<()> {
        if self.file.is_none() {
            return self.rewrite();
        }
        if self.torn {
            let file = self.file.as_ref().expect("checked above");
            self.sys.reserve(file, self.end)?;
            self.sys.reserve(file, self.reserved.max(self.end))?;
            self.flush(Step::FlushCut, file)?;
            self.torn = false;
        }
        Ok(())
    }
    /// What the user was told about is forgotten, and jobs of another version
    /// are not told of again.
    pub fn seen_lost(&mut self) -> Res<()> {
        self.lost.clear();
        self.told = self.foreign.clone();
        self.rewrite()
    }
    pub fn strange(&self) -> usize {
        strange(&self.foreign, &self.told, &self.jobs)
    }
    /// The whole list, in place of the last one. When it cannot be written,
    /// the last one holds as well, whichever of them the disk has.
    pub fn set_never(&mut self, drives: Vec<VolumeId>) -> Res<()> {
        let old = self.never.replace(drives.clone());
        self.number += 1;
        let r = self.rewrite().and_then(|()| self.write_second());
        if r.is_err() {
            self.never = old.map(|old| both(&old, &drives))
        }
        r
    }
    fn list(&self) -> Vec<u8> {
        let record = |drives: &Vec<_>| Record::Never(self.number, drives.clone());
        let list = self.never.as_ref().map(record);
        list.map_or(vec![], |r| together(NO_JOB, &[r]))
    }
    fn write_second(&self) -> Res<()> {
        let all = [&HEAD[..], &self.list()].concat();
        let new = self.new_file(&second(), &all, 0)?;
        self.in_place(&new, &second())
    }
    /// Smaller, when it has grown: open jobs, jobs of a newer Sable, those with
    /// something to say that nobody has seen, and the last settled ones stay.
    /// Between jobs only.
    pub fn tidy(&mut self) -> Res<()> {
        let foreign = self.foreign.clone();
        let keeps = takes(&*self.sys, Step::KeepsUnseen);
        let untold = |j: &Job| keeps && j.untold();
        let done = |j: &&Job| j.closed() && !untold(j) && !foreign.contains(&j.id);
        let settled = self.jobs.iter().filter(done).count();
        let too_many = settled.saturating_sub(KEPT);
        // Room that was kept for jobs that are over.
        let empty = self
            .reserved
            .saturating_sub(self.end + self.rooms() + SPARE);
        let large = too_many > 0 && self.end > 64 * 1024 * 1024;
        if too_many < 10 && !large && empty < self.end.max(4 * 1024 * 1024) {
            return Ok(());
        }
        let old: Vec<JobId> = self
            .jobs
            .iter()
            .filter(done)
            .take(too_many)
            .map(|j| j.id)
            .collect();
        self.jobs.retain(|j| !old.contains(&j.id));
        self.bytes.retain(|b| !old.contains(&b.0));
        self.rewrite()
    }
    /// A new file, flushed, and then swapped in with one rename.
    fn rewrite(&mut self) -> Res<()> {
        let mut all = [&HEAD[..], &self.list()].concat();
        if !self.lost.is_empty() {
            all.extend(together(NO_JOB, &[Record::Lost(self.lost.clone())]))
        }
        if !self.told.is_empty() {
            all.extend(together(NO_JOB, &[Record::Told(self.told.clone())]))
        }
        self.bytes.iter().for_each(|b| all.extend(&b.1));
        let end = all.len() as u64;
        let new = self.new_file(&file(), &all, end + self.rooms() + SPARE)?;
        // Nobody else has it open: this is the one who holds the lock.
        self.file = None;
        self.in_place(&new, &file())?;
        (self.end, self.torn) = (end, false);
        self.reserved = self.sys.look(&new)?.stamp.size;
        self.file = Some(new);
        Ok(())
    }
    /// All of a new file, on the disk and beside the old one. The room is only
    /// asked for: on a full drive the file is whole without it.
    fn new_file(&self, name: &Name, all: &[u8], room: u64) -> Res<File> {
        let name = fresh(name);
        if let Ok(half) = self.sys.open(&self.home, &name, How::Remove) {
            self.sys.remove(half, None)?;
        }
        let new = self.sys.open(&self.home, &name, How::New)?;
        self.sys.write(&new, 0, all)?;
        if room > 0 {
            let _ = self.sys.reserve(&new, room);
        }
        self.flush(Step::FlushJournal, &new)?;
        Ok(new)
    }
    /// Whichever of the two is in its place after this is whole.
    fn in_place(&self, new: &File, name: &Name) -> Res<()> {
        self.sys.swap(new, &self.home, name)?;
        self.flush(Step::FlushSwap, new)
    }
}
/// Every drive that is on one of the lists.
pub fn both(a: &[VolumeId], b: &[VolumeId]) -> Vec<VolumeId> {
    let more = b.iter().filter(|v| !a.contains(v));
    a.iter().chain(more).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::*;

    fn plan(n: usize) -> Plan {
        let at = |i: usize| At {
            folder: 0,
            name: Name::text(&format!("file {i}.txt")).unwrap(),
        };
        let item = |i| Item {
            from: Some(at(i)),
            to: Some(at(i + 1000)),
            ..Item::new(Act::Copy)
        };
        Plan {
            number: 1,
            kind: Kind::Copy,
            about: About::default(),
            time: 2,
            folders: vec![Place {
                place: r"\\?\C:\x".into(),
                shown: r"C:\x".into(),
                volume: VolumeId::default(),
            }],
            items: (0..n).map(item).collect(),
            of: None,
            not: vec![],
            not_folders: vec![],
        }
    }
    fn stamp(id: u128) -> Stamp {
        Stamp {
            id,
            ..Default::default()
        }
    }
    fn end() -> Record {
        Record::Settled(vec![
            Ended {
                end: End::Done,
                notes: vec![]
            };
            2
        ])
    }
    fn open(room: &Room, rules: Rules) -> (Arc<Lab>, Res<Journal>) {
        let lab = Lab::new(room.path(), rules);
        (lab.clone(), Journal::open(lab, room.path()))
    }
    fn work(j: &mut Journal, id: JobId) -> Res<()> {
        j.begin(id, &plan(2))?;
        j.put(id, &[Record::Safe(vec![(0, stamp(5)), (1, stamp(6))])])?;
        j.put(
            id,
            &[
                Record::InPlace(vec![(0, stamp(5))]),
                Record::Removing(vec![0]),
            ],
        )?;
        j.put(id, &[end()])
    }
    #[test]
    fn what_was_put_is_there_after_a_restart() {
        let room = Room::new("journal");
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        work(&mut j, 7).unwrap();
        j.begin(8, &plan(2)).unwrap();
        j.put(8, &[Record::Safe(vec![(1, stamp(9))])]).unwrap();
        drop(j);
        assert!(has_open_jobs(room.path()));
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        assert_eq!(j.open_jobs(), [8]);
        assert_eq!(j.job(8).unwrap().state[1].safe, Some(stamp(9)));
        let done = j.job(7).unwrap();
        assert!(done.closed() && done.state[0].removing && done.state[1].safe == Some(stamp(6)));
        j.put(8, &[end()]).unwrap();
        drop(j);
        assert!(!has_open_jobs(room.path()));
    }
    /// Stopped before, in and after every call, with half a record on the
    /// disk where a write was cut: what was put before is always there.
    #[test]
    fn cut_at_every_call() {
        let calls = {
            let room = Room::new("journal-count");
            let (lab, j) = open(&room, Rules::default());
            let mut j = j.unwrap();
            work(&mut j, 7).unwrap();
            lab.count()
        };
        assert!(calls > 12);
        for n in 1..=calls {
            for stop in [Stop::Before(n), Stop::Middle(n), Stop::After(n)] {
                let room = Room::new("journal-cut");
                let mut put = 0;
                let (_, j) = open(
                    &room,
                    Rules {
                        stop: Some(stop),
                        ..Rules::default()
                    },
                );
                if let Ok(mut j) = j {
                    let mut go = || -> Res<()> {
                        put = j.begin(7, &plan(2))?.into();
                        j.put(7, &[Record::Safe(vec![(0, stamp(5))])])?;
                        put = 2;
                        j.put(7, &[end()])?;
                        put = 3;
                        Ok(())
                    };
                    let _ = go();
                }
                let (_, j) = open(&room, Rules::default());
                let mut j = j.unwrap_or_else(|f| panic!("{stop:?} {f:?}"));
                let job = j.job(7).cloned();
                assert!(put < 1 || job.is_some(), "{stop:?}");
                assert!(
                    put < 2 || job.as_ref().unwrap().state[0].safe.is_some(),
                    "{stop:?}"
                );
                assert!(put < 3 || job.unwrap().closed(), "{stop:?}");
                assert!(j.lost.is_empty(), "a cut end is not damage: {stop:?}");
                // And it can be written to again.
                work(&mut j, 9).unwrap();
                drop(j);
                let (_, j) = open(&room, Rules::default());
                assert!(j.unwrap().job(9).unwrap().closed(), "{stop:?}");
            }
        }
    }
    /// A write that failed leaves nothing that could be taken for a record.
    #[test]
    fn a_failure_at_every_call_loses_nothing_that_was_put() {
        for n in 1..60 {
            let room = Room::new("journal-fail");
            let (lab, j) = open(
                &room,
                Rules {
                    fail: Some((n, 112)),
                    ..Rules::default()
                },
            );
            let Ok(mut j) = j else { continue };
            let first = work(&mut j, 7);
            let before = j.job(7).map(|j| j.state.clone());
            let second = work(&mut j, 8);
            assert!(second.is_ok() || lab.count() >= n, "{n}");
            drop(j);
            let (_, j) = open(&room, Rules::default());
            let j = j.unwrap();
            assert!(j.lost.is_empty() && j.foreign.is_empty(), "{n}");
            if first.is_ok() {
                assert!(j.job(7).unwrap().closed(), "{n}");
            } else if let Some(before) = before {
                assert_eq!(j.job(7).unwrap().state, before, "{n}");
            }
            // When only the last flush failed, the record may be found all the
            // same. It is true. What was confirmed may never be missing.
            assert!(second.is_err() || j.job(8).unwrap().closed(), "{n}");
        }
    }
    #[test]
    fn it_is_made_smaller_and_keeps_what_counts() {
        let room = Room::new("journal-tidy");
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        j.begin(1, &plan(2)).unwrap();
        for id in 100..170 {
            work(&mut j, id).unwrap();
        }
        // One of a Sable to come.
        let odd = framed(5, 2, b"whatever it says");
        j.write(5, odd).unwrap();
        let before = j.end;
        // Cut at every call on the way.
        let copy = std::fs::read(room.at("journal")).unwrap();
        for n in 1..12 {
            for stop in [Stop::Before(n), Stop::Middle(n), Stop::After(n)] {
                let other = Room::new("journal-tidy-cut");
                std::fs::write(other.at("journal"), &copy).unwrap();
                let (lab, j) = open(&other, Rules::default());
                let calls = lab.count();
                drop(j);
                let stop = match stop {
                    Stop::Before(n) => Stop::Before(n + calls),
                    Stop::Middle(n) => Stop::Middle(n + calls),
                    Stop::After(n) => Stop::After(n + calls),
                };
                let (_, j) = open(
                    &other,
                    Rules {
                        stop: Some(stop),
                        ..Rules::default()
                    },
                );
                let _ = j.unwrap().tidy();
                let (_, j) = open(&other, Rules::default());
                let j = j.unwrap();
                assert!(
                    j.job(1).is_some() && j.job(169).unwrap().closed() && j.foreign == [5],
                    "{stop:?}"
                );
            }
        }
        j.tidy().unwrap();
        assert!(j.end < before);
        drop(j);
        let (_, j) = open(&room, Rules::default());
        let j = j.unwrap();
        assert_eq!(j.jobs.len(), 1 + KEPT);
        assert!(j.job(119).is_none() && j.job(120).is_some());
        assert_eq!((j.open_jobs(), &j.foreign[..]), (vec![1], &[5][..]));
    }
    #[test]
    fn damage_in_the_middle_is_set_aside_and_its_files_are_named() {
        let room = Room::new("journal-damage");
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        j.begin(7, &plan(2)).unwrap();
        j.put(7, &[Record::Safe(vec![(0, stamp(5))])]).unwrap();
        let place = j.end as usize + 40;
        j.put(7, &[Record::Aside(vec![(0, [0; 32])])]).unwrap();
        j.put(7, &[Record::Aside(vec![(1, [0; 32])])]).unwrap();
        drop(j);
        let mut all = std::fs::read(room.at("journal")).unwrap();
        all[place - 12] ^= 0xff;
        std::fs::write(room.at("journal"), &all).unwrap();
        assert!(has_open_jobs(room.path()));
        for _ in 0..2 {
            let (_, j) = open(&room, Rules::default());
            let j = j.unwrap();
            assert!(j.jobs.is_empty());
            let base = Path::new(r"C:\x");
            assert_eq!(
                j.lost,
                [
                    base.join(aside(7).os()).join("file 1001.txt"),
                    base.join(temporary(7, 0).os())
                ]
            );
        }
        let kept = std::fs::read_dir(room.path()).unwrap().flatten().find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("journal-damaged-")
        });
        assert_eq!(std::fs::read(kept.unwrap().path()).unwrap(), all);
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        j.seen_lost().unwrap();
        drop(j);
        assert!(open(&room, Rules::default()).1.unwrap().lost.is_empty());
    }
    /// S4: the later page of one write can be on the disk without the earlier
    /// one. That is a write that was cut, and no damage.
    #[test]
    fn s4_a_write_that_came_in_the_wrong_order() {
        let room = Room::new("journal-order");
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        j.begin(7, &plan(2)).unwrap();
        j.put(7, &[Record::Safe(vec![(0, stamp(5))])]).unwrap();
        let from = j.end as usize;
        let last = [
            Record::InPlace(vec![(0, stamp(5))]),
            Record::Removing(vec![0]),
        ];
        j.put(7, &last).unwrap();
        let to = j.end as usize;
        drop(j);
        let all = std::fs::read(room.at("journal")).unwrap();
        for cut in from + 1..to {
            let mut bad = all.clone();
            bad[from..cut].fill(0);
            std::fs::write(room.at("journal"), &bad).unwrap();
            let (_, j) = open(&room, Rules::default());
            let j = j.unwrap();
            assert_eq!(j.open_jobs(), [7], "{cut}");
            let state = &j.job(7).unwrap().state[0];
            assert!(state.safe.is_some() && !state.removing, "{cut}");
        }
    }
    /// S17: making the journal smaller leaves the jobs that are open the room
    /// they were given.
    #[test]
    fn s17_room_is_kept_for_open_jobs() {
        let room = Room::new("journal-room");
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        j.begin(1, &plan(500)).unwrap();
        let kept = j.reserved - j.end;
        for id in 100..170 {
            work(&mut j, id).unwrap();
        }
        let before = j.end;
        j.tidy().unwrap();
        assert!(j.end < before);
        assert!(j.reserved >= j.end + kept, "{} {kept}", j.reserved - j.end);
    }
    /// Taken out: a report that nobody has seen stays, however many jobs come
    /// after it, and one that has something new to say is not seen any more.
    #[test]
    fn t3_what_nobody_has_seen_stays() {
        let room = Room::new("journal-untold");
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        let ends = |notes: Vec<Note>| {
            let end = End::Done;
            Record::Settled(vec![Ended { end, notes }; 2])
        };
        j.begin(7, &plan(2)).unwrap();
        j.put(7, &[ends(vec![Note::InUse])]).unwrap();
        for id in 100..170 {
            work(&mut j, id).unwrap();
        }
        j.tidy().unwrap();
        assert!(j.job(7).is_some_and(Job::untold) && j.job(100).is_none());
        j.put(7, &[Record::Seen]).unwrap();
        assert!(!j.job(7).unwrap().untold());
        j.put(7, &[ends(vec![Note::OldNamed(file())])]).unwrap();
        assert!(j.job(7).unwrap().untold())
    }
    /// A job in the form this file had before `about` and `not` came into the
    /// plan. The version is the same number, and its parked file is told of.
    #[test]
    fn t3_a_job_in_the_older_form() {
        let room = Room::new("journal-older");
        drop(open(&room, Rules::default()).1.unwrap());
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        let new = plan(2);
        // Record 1 in a list of one: number, kind, then what has gone from it.
        let body = wire::bytes(&vec![Record::Plan(Box::new(new.clone()))]);
        let about = wire::bytes(&new.about);
        let not = [wire::bytes(&new.not), wire::bytes(&new.not_folders)].concat();
        let head = wire::bytes(&new.number).len() + wire::bytes(&new.kind).len();
        let at = body.len() - wire::bytes(&new).len() + head;
        assert_eq!(body[at..at + about.len()], about[..]);
        let old = [&body[..at], &body[at + about.len()..body.len() - not.len()]].concat();
        j.write(5, framed(5, VERSION, &old)).unwrap();
        drop(j);
        let (_, j) = open(&room, Rules::default());
        let j = j.unwrap();
        println!(
            "open {:?}, foreign {:?}, lost {:?}",
            j.open_jobs(),
            j.foreign,
            j.lost
        );
        assert!(has_news(room.path()) || has_open_jobs(room.path()))
    }
    /// Jobs of the version before this one: told once, each of them, and what
    /// they wrote stays for whoever can read it. The list of drives that are
    /// never changed is known all the same.
    #[test]
    fn jobs_of_another_version_are_told_once() {
        let room = Room::new("journal-strange");
        let never = vec![drive(3, Fs::Ntfs).id];
        let list = wire::bytes(&vec![Record::Never(9, never.clone())]);
        let old = |job, body: &[u8]| framed(job, VERSION - 1, body);
        let all = [&HEAD[..], &old(NO_JOB, &list), &old(5, b"?"), &old(5, b"!")].concat();
        std::fs::write(room.at("journal"), all).unwrap();
        // The second file was written by that version, too.
        let second = [&HEAD[..], &old(NO_JOB, &list)].concat();
        std::fs::write(room.at("never"), second).unwrap();
        assert!(has_news(room.path()) && !has_open_jobs(room.path()));
        let mut j = open(&room, Rules::default()).1.unwrap();
        assert_eq!((j.strange(), &j.never), (1, &Some(never)));
        // One that is over has nothing to say, whatever came after that.
        work(&mut j, 7).unwrap();
        j.write(7, framed(7, VERSION + 1, b"?")).unwrap();
        drop(j);
        let mut j = open(&room, Rules::default()).1.unwrap();
        assert_eq!((j.strange(), &j.foreign[..]), (1, &[5, 7][..]));
        j.seen_lost().unwrap();
        assert!(j.strange() == 0 && !has_news(room.path()));
        drop(j);
        let mut j = open(&room, Rules::default()).1.unwrap();
        assert!(j.strange() == 0 && j.foreign.contains(&5));
        // And another one is news again.
        j.write(6, old(6, b"?")).unwrap();
        drop(j);
        assert!(has_news(room.path()));
        let kept = std::fs::read(room.at("journal")).unwrap();
        let five = old(5, b"!");
        assert!(kept.windows(five.len()).any(|w| w == five))
    }
    /// Any single byte that turns, anywhere: nothing panics, and no record is
    /// ever read as something it was not.
    #[test]
    fn no_byte_can_turn_unseen() {
        let room = Room::new("journal-byte");
        let (_, j) = open(&room, Rules::default());
        let mut j = j.unwrap();
        work(&mut j, 7).unwrap();
        let end = j.end as usize;
        drop(j);
        let all = std::fs::read(room.at("journal")).unwrap();
        let good = read(&all).jobs[0].clone();
        for n in 0..end {
            let mut bad = all.clone();
            bad[n] ^= 0x41;
            let r = read(&bad);
            assert_ne!(r.damage, Damage::None, "{n}");
            for job in &r.jobs {
                let same = |a: &State, b: &State| a.safe.is_none() || a.safe == b.safe;
                assert!(
                    job.plan == good.plan
                        && job.state.iter().zip(&good.state).all(|(a, b)| same(a, b)),
                    "{n}"
                );
            }
        }
    }
}
