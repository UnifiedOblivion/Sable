//! What a job is, and what is written down about it.
use crate::{names::*, sys::*, wire::wire};
use std::path::PathBuf;

/// A random number, and part of every name this job gives.
pub type JobId = u128;

wire! {
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Copy = 1,
    Move = 2,
    Rename = 3,
    NewFolder = 4,
    Recycle = 5,
    Delete = 6,
    Undo = 7,
    Redo = 8,
    /// Out of the bin, to where it was.
    Restore = 9,
    /// What was in the bin when the user said yes goes for good.
    EmptyBin = 10,
}
}
impl Kind {
    /// What is in a folder goes by name as well, and not because it has moved
    /// away. No such job goes on by itself after a cut.
    pub fn removes(self) -> bool {
        matches!(self, Self::Delete | Self::Recycle | Self::EmptyBin)
    }
}
wire! {
/// A folder a job works in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// By volume, so that it is found again whatever its letter is by then.
    pub place: PathBuf,
    /// As the user knows it.
    pub shown: PathBuf,
    pub volume: VolumeId,
}
}
wire! {
/// A name in one of the plan's folders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    pub folder: u32,
    pub name: Name,
}
}
wire! {
/// What is done with one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Make the folder `to`, dressed as `dress` says and with the streams of
    /// `from`, if there is one.
    Folder = 1,
    /// `to` becomes a copy of `from`.
    Copy = 2,
    /// The same, and when it is proven `from` goes. To another drive.
    Carry = 3,
    /// `from` gets the name `to`. On the same drive.
    Rename = 4,
    /// `from` goes to the bin.
    Recycle = 5,
    /// `from` goes for good.
    Delete = 6,
    /// The folder `from` goes, if there is nothing in it, and nothing on it
    /// that would be lost.
    Empty = 7,
    /// `from` is a copy of ours, and goes to the bin, whatever is in it by
    /// now. Without a bin it goes for good if `first` still has all of it, to
    /// the last byte of every stream. Otherwise the user is asked.
    Unmake = 8,
    /// `back` comes out of the bin to `to`.
    Restore = 9,
}
}
wire! {
/// Where an old file goes that gives way to a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    Bin = 1,
    /// Into `.sable-<job>` beside it, where there is no bin. It is gone when
    /// the job is settled, and the user has said yes to that.
    Aside = 2,
}
}
wire! {
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Old {
    pub stamp: Stamp,
    pub goes: Goes,
}
}
wire! {
/// Who writes the new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writer {
    Ours = 1,
    Windows = 2,
    /// Windows' engine, under the final name at once, with the question for an
    /// administrator. Never proven.
    Asking = 3,
}
}
wire! {
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub act: Act,
    pub writer: Writer,
    pub from: Option<At>,
    /// What `from` was when the plan was made.
    pub was: Option<Stamp>,
    pub to: Option<At>,
    /// What stands at `to` and gives way.
    pub old: Option<Old>,
    /// Comes out of the bin when this item is done: to `from`, or for
    /// `Restore` to `to`.
    pub back: Option<Binned>,
    /// The name of what gives way or comes back, where it is not the item's:
    /// `readme` that makes room for `README`.
    pub old_name: Option<Name>,
    /// The original of what `Unmake` removes, or of a folder that `Empty`
    /// does.
    pub first: Option<(At, Stamp)>,
    /// A link, copied as one.
    pub link: bool,
    /// `from` is a folder, taken as a whole.
    pub folder: bool,
    /// Attributes and times of a folder, for the one made after it. The day it
    /// was made only goes along when it moves, as with files.
    pub dress: Option<Dress>,
    /// Streams of `from` that the user has given up: the target cannot keep
    /// them.
    pub without: Vec<String>,
    /// The user has said yes to a copy that is not encrypted.
    pub open: bool,
    /// For `Undo` and `Redo`: the item of the first job that this turns round.
    pub origin: Option<u32>,
    /// What the user knows it as when it lies in the bin: where it was.
    pub known: Option<PathBuf>,
    /// The name that `to` was to have when it was asked for. Only of what the
    /// request names, and not of what lies in a folder.
    pub asked: Option<Name>,
    /// Bytes, for the progress.
    pub size: u64,
}
}
impl Item {
    pub fn new(act: Act) -> Self {
        Self {
            act,
            writer: Writer::Ours,
            from: None,
            was: None,
            to: None,
            old: None,
            back: None,
            old_name: None,
            first: None,
            link: false,
            folder: false,
            dress: None,
            without: vec![],
            open: false,
            origin: None,
            known: None,
            asked: None,
            size: 0,
        }
    }
    /// What it is about, for the user. What comes out of the bin is told by the
    /// place it comes to.
    pub fn path(&self, folders: &[Place]) -> PathBuf {
        let at = self.from.as_ref().or(self.to.as_ref());
        let shown = |a: &At| folders[a.folder as usize].shown.join(a.name.os());
        let known = self.known.clone().filter(|_| self.from.is_some());
        known.or_else(|| at.map(shown)).unwrap_or_default()
    }
    /// What would go with the source of a move for good, and nobody has said
    /// yes to that. The mark of the internet is only told about.
    pub fn loses(&self, target: &Volume, streams: &[Stream]) -> Vec<String> {
        if self.act != Act::Carry || self.link || target.streams {
            return vec![];
        }
        let more = streams.iter().filter(|s| !s.main() && !s.internet_mark());
        more.map(Stream::text)
            .filter(|s| !self.without.contains(s))
            .collect()
    }
}
wire! {
/// What a job is about, for somebody who did not ask for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// The first thing that was named, as the user knows it.
    pub first: PathBuf,
    /// How many were named. What lies in a folder is not counted.
    pub count: u32,
    /// The folder they go to, where they go to one.
    pub to: Option<PathBuf>,
}
}
wire! {
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The number the request came with. The same number is the same job.
    pub number: u128,
    pub kind: Kind,
    /// For `Undo` and `Redo` that of the first job.
    pub about: About,
    pub time: u64,
    pub folders: Vec<Place>,
    pub items: Vec<Item>,
    /// The job this one takes back, or does again.
    pub of: Option<JobId>,
    /// Asked for as well, and no item: nothing to do, not possible, or left
    /// out by the user. For the report, whoever writes it.
    pub not: Vec<(PathBuf, Ended)>,
    /// The places in `not` that are folders.
    pub not_folders: Vec<u32>,
}
}
impl Plan {
    /// The first thing it is about, for the user.
    pub fn what(&self) -> PathBuf {
        let first = self.items.first();
        first.map(|i| i.path(&self.folders)).unwrap_or_default()
    }
}
wire! {
/// Something only the user can decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clash {
    /// The name is taken by this. `undo` is false where replacing it cannot
    /// be taken back.
    Taken = 1 (size: u64, written: u64, folder: bool, undo: bool),
    /// Two sources of one job would get the same name.
    Twin = 2,
    /// It cannot go to the bin: only for good. For `Redo` of a Replace, and
    /// only there, it is the file at `to`, which gives way again.
    NoBin = 3,
    /// The target cannot keep these streams, and the source would go.
    Streams = 4 (names: Vec<String>),
    /// Something stands in the way that is not a name. The number is Windows'.
    Stuck = 5 (code: u32),
    /// The user asked for it to go for good.
    Forever = 6,
    /// The target cannot keep it encrypted: whoever has that drive can read
    /// the copy.
    Encryption = 7,
    /// So many things in the bin, of this size together, go for good. One
    /// question for all of them, and a yes to just these.
    EmptyBin = 8 (count: u32, size: u64),
    /// Windows will ask for an administrator, and whoever began the job may not
    /// be there any more: it was cut. One question for so many items of it.
    Asks = 9 (count: u32),
}
}
wire! {
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Answer {
    Both = 1,
    Replace = 2,
    Skip = 3,
    /// Do it, though it cannot be taken back.
    Yes = 4,
    /// Try once more.
    Again = 5,
}
}
impl Clash {
    /// What can be answered. `gone` when the old file is in the bin already:
    /// from there the only way is forward.
    pub fn answers(&self, gone: bool) -> &'static [Answer] {
        match self {
            Self::Taken(..) if gone => &[Answer::Both],
            Self::Taken(_, _, true, _) | Self::Twin => &[Answer::Both, Answer::Skip],
            Self::Taken(..) => &[Answer::Both, Answer::Replace, Answer::Skip],
            Self::Asks(_) if gone => &[Answer::Yes],
            Self::NoBin
            | Self::Streams(_)
            | Self::Forever
            | Self::Encryption
            | Self::Asks(_)
            | Self::EmptyBin(..) => &[Answer::Yes, Answer::Skip],
            Self::Stuck(_) if gone => &[Answer::Again, Answer::Both],
            Self::Stuck(_) => &[Answer::Again, Answer::Both, Answer::Skip],
        }
    }
}
wire! {
/// What an answer changed in the plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Name = 1 (name: Name),
    /// This file gives way, which has its name in these letters.
    Replace = 2 (old: Old, name: Name),
    Skip = 3,
    Again = 4,
    /// These streams may be lost.
    Without = 5 (names: Vec<String>),
    /// The copy may be one that everybody can read.
    Open = 6,
    /// What was to go to the bin goes for good.
    ForGood = 7,
}
}
wire! {
/// Why something was not done. What it was about stays where it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Somebody has it open.
    Busy = 1 (who: Vec<Holder>),
    Denied = 2,
    Full = 3,
    /// The drive is no longer there.
    Gone = 4,
    /// It is not the file any more that the user chose.
    Changed = 5,
    Missing = 6,
    Taken = 7,
    /// A folder into itself.
    Itself = 8,
    /// "Never change this drive", or outside of what may be touched.
    Never = 9,
    BadName = 10,
    /// The drive cannot hold a file of this size.
    TooLarge = 11,
    /// This user may not make such a link.
    Link = 12,
    /// Its folder could not be made.
    Folder = 13,
    NotEmpty = 14,
    /// Windows' engine would take the name for another one.
    Name = 15,
    /// The copy differs from what was read.
    Differs = 16,
    /// What was written so far, half of a file perhaps, is left under this
    /// name, because its source is gone.
    Half = 17 (name: Name),
    /// It is neither where it was nor where it was going.
    Lost = 18,
    /// The program ended before this one's turn, and deletes do not go on.
    Left = 19,
    /// Windows' number for anything else.
    Other = 20 (code: u32),
    /// The journal could not be written.
    Journal = 21 (code: u32),
    /// It is no longer in the bin.
    NotInBin = 22,
    /// The bin would not take it. It can only go for good, and that has to be
    /// asked for as such.
    NoBin = 23,
    /// On a stick or a server: more than one file could be it, so nothing was
    /// touched.
    Unclear = 24,
    /// It was to replace a file that this job was also to copy, and that copy
    /// has failed.
    Needed = 25,
    /// Windows' engine ended and did not say what it did with this one. It is
    /// still where it was.
    Unknown = 26,
    /// Something is written on it, beside its content, that would be lost.
    Streams = 27,
    /// The list of drives that are never changed cannot be read. Nothing at
    /// all is changed before the user has said it once more.
    Unconfirmed = 28,
    /// It is encrypted, and the copy would not be.
    Encryption = 29,
    /// Another job that is not over needs this file or this name: the one with
    /// this number. That one has to go on or be ended first.
    InJob = 30 (number: u128),
    /// Windows' note about it is not in the bin or says nothing, so nobody
    /// knows where it was.
    NoNote = 31,
    /// Its drive is there and could not read or write it. This is Windows'
    /// number for that.
    Broken = 32 (side: Side, code: u32),
    /// The drive fails like that for one file after the other. The job waits
    /// until the user has seen to it.
    Failing = 33,
}
}
wire! {
/// Where a file could not be read or written. A person looks at another drive
/// for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// On the drive it is on.
    Read = 1,
    /// On the drive it goes to, or while something of it was changed.
    Write = 2,
    /// Windows' engine does not say.
    Either = 3,
}
}
impl From<&Fault> for Side {
    fn from(f: &Fault) -> Self {
        match (f.code, f.call) {
            _ if f.target => Self::Write,
            // "Cannot write to the device", and the one a copy went to.
            (29 | 0x8027_0026, _) => Self::Write,
            (30 | 0x8027_0025, _) => Self::Read,
            (_, Call::Copy | Call::Shell) => Self::Either,
            (_, Call::Folder | Call::Open | Call::Look | Call::List | Call::Read)
            | (_, Call::Streams | Call::LinkData | Call::ById) => Self::Read,
            _ => Self::Write,
        }
    }
}
impl Trouble {
    /// Windows' number for it, for a question about what stands in the way.
    pub fn code(&self) -> u32 {
        match self {
            Self::Busy(_) => 32,
            Self::Full => 112,
            Self::Other(code) | Self::Broken(_, code) => *code,
            _ => 5,
        }
    }
}
/// That a drive has gone is never said by a number alone: a bad place on one
/// that is there has the same. Whoever looks and does not find it says so.
impl From<Fault> for Trouble {
    fn from(f: Fault) -> Self {
        match f.why() {
            Why::Other if f.code == NO_ANSWER => Self::Unknown,
            Why::Other if f.code == CHANGED => Self::Changed,
            Why::Other if f.code == UNTRIED => Self::Failing,
            Why::Missing => Self::Missing,
            Why::Taken => Self::Taken,
            Why::Busy => Self::Busy(vec![]),
            Why::Denied => Self::Denied,
            Why::Full => Self::Full,
            Why::Gone if f.code == AWAY => Self::Gone,
            Why::Gone | Why::Broken => Self::Broken(Side::from(&f), f.code),
            Why::NotEmpty => Self::NotEmpty,
            Why::Refused => Self::Never,
            Why::NoBin => Self::NoBin,
            Why::OtherDrive | Why::Cancelled | Why::Other => Self::Other(f.code),
        }
    }
}
wire! {
/// Said about something that was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// Somebody was writing to it, so the copy may be incomplete.
    InUse = 1,
    /// Changed since the job began. The newer content was taken.
    Newer = 2,
    /// The internet mark did not fit on the drive.
    Mark = 3,
    /// Other streams did not fit on the drive.
    Streams = 4,
    /// It went to the bin: it could not be proven, or its original changed.
    Binned = 5,
    /// The source stays, and why.
    Stays = 6 (why: Trouble),
    /// The old file came back under this name, because its own was taken.
    OldNamed = 7 (name: Name),
    /// The old file is still set aside, in the folder of this name.
    OldAside = 8 (name: Name),
    /// It has this name now, because the one it was to have was taken: the user
    /// kept both, or it was taken at the last moment. No trouble.
    Named = 9 (name: Name),
    /// Written by Windows' engine and not proven.
    Unproven = 10,
    /// The old file stays in the bin, and why.
    OldInBin = 11 (why: Trouble),
    /// Its content is kept elsewhere and has to be fetched first.
    Fetched = 12,
    /// The user has ended the job without this drive. What was written of it
    /// is still there, under this name.
    Left = 13 (name: Name),
    /// It has moved, and the drive would not take the day it was made.
    Day = 14,
    /// It came out of the bin, and not to the folder it was in: that is a link
    /// by now, or came back under another name itself. Here it is.
    Elsewhere = 15 (at: PathBuf),
}
}
wire! {
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Done = 1,
    /// Source and target are the same file. Or it was a folder for something
    /// that did not come out of the bin, and is gone again.
    Nothing = 2,
    Skipped = 3,
    Cancelled = 4,
    Failed = 5 (why: Trouble),
}
}
wire! {
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub end: End,
    pub notes: Vec<Note>,
}
}
impl Ended {
    /// It simply went well.
    pub fn plain(&self) -> bool {
        self.end == End::Done && self.notes.is_empty()
    }
    /// The same, and that it has another name or place now is worth a word and
    /// no trouble.
    pub fn well(&self) -> bool {
        let named = |n: &Note| matches!(n, Note::Named(_) | Note::Elsewhere(_));
        self.end == End::Done && self.notes.iter().all(named)
    }
}
wire! {
/// Written down and flushed before the next step. The numbers are the items'.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    Plan = 1 (plan: Box<Plan>),
    /// The temporary file is whole, on the disk, and has this stamp.
    Safe = 2 (items: Vec<(u32, Stamp)>),
    /// Read back from the disk and the same as its source.
    Proven = 3 (items: Vec<u32>),
    /// The old file goes to the bin. From here the only way is forward.
    ToBin = 4 (items: Vec<u32>),
    InBin = 5 (items: Vec<(u32, Binned)>),
    /// Gets a parked name, because its own is not free yet.
    Parking = 6 (items: Vec<u32>),
    /// The old file is set aside, and this is the hash of everything in it.
    Aside = 7 (items: Vec<(u32, [u8; 32])>),
    InPlace = 8 (items: Vec<(u32, Stamp)>),
    /// The source is about to be removed.
    Removing = 9 (items: Vec<u32>),
    /// Folders that were not there before.
    Made = 10 (items: Vec<(u32, Stamp)>),
    /// Written under its final name by Windows' engine, not proven.
    Direct = 11 (items: Vec<u32>),
    Waiting = 12 (items: Vec<(u32, Clash)>),
    Answered = 13 (items: Vec<(u32, Change)>),
    Cancelled = 14,
    /// The source had changed and was read again: this is its stamp now.
    Again = 15 (items: Vec<(u32, Stamp)>),
    Settled = 16 (items: Vec<Ended>),
    /// What was set aside is gone, or back, and no temporary file is left.
    Cleared = 17,
    /// What a damaged journal still named, for the user to look at.
    Lost = 18 (files: Vec<PathBuf>),
    /// The source of a move that could not be proven lies here.
    SourceBinned = 19 (items: Vec<(u32, Binned)>),
    /// Drives the user has said must never be changed. Not about a job. Of two
    /// lists the one with the higher number is the newer one.
    Never = 20 (number: u64, drives: Vec<VolumeId>),
    /// Something under the temporary name could not be removed just then.
    Stray = 21 (items: Vec<u32>),
    /// Everything there is to say about these so far.
    Noted = 22 (items: Vec<(u32, Vec<Note>)>),
    /// Nobody has the names of these folders, and they are about to be made.
    Making = 23 (items: Vec<u32>),
    /// The old file stands at its name. The drive has not kept its way to the
    /// bin, or somebody has put it back.
    NotGone = 24 (items: Vec<u32>),
    /// A window has shown its report to the user.
    Seen = 25,
    /// Jobs of another version that the user has heard of. Not about a job.
    Told = 26 (jobs: Vec<JobId>),
    /// A drive could not read or write these copies, and that is how they have
    /// ended. No later worker asks the drive for them once more by itself.
    Broken = 27 (items: Vec<(u32, Trouble)>),
    /// It waits because its drive fails for one file after the other, and all
    /// that was done is on the disk. Or it does not any more.
    Fails = 28 (is: bool),
}
}

/// What the records say about one item so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub safe: Option<Stamp>,
    pub proven: bool,
    pub to_bin: bool,
    /// The old file, or for `Recycle` and `Unmake` the item itself.
    pub bin: Option<Binned>,
    pub source: Option<Binned>,
    pub parking: bool,
    pub aside: bool,
    /// What the old file held when it was set aside. Only that may go for good.
    pub content: Option<[u8; 32]>,
    pub placed: Option<Stamp>,
    pub removing: bool,
    pub made: Option<Stamp>,
    pub direct: bool,
    pub waiting: Option<Clash>,
    pub skip: bool,
    pub again: Option<Stamp>,
    /// What was written of it may still lie under its temporary name.
    pub stray: bool,
    /// The name it was to have before the user chose another one, when the
    /// file that had it was on its way out: that one goes back to it.
    pub first: Option<Name>,
    pub notes: Vec<Note>,
    /// The name was free just before this job took it: a folder there is ours.
    pub making: bool,
    /// Its drive could not read or write it.
    pub broken: Option<Trouble>,
}
/// One job as the journal knows it.
#[derive(Clone, Debug)]
pub struct Job {
    pub id: JobId,
    pub plan: Plan,
    pub state: Vec<State>,
    pub cancelled: bool,
    pub settled: Option<Vec<Ended>>,
    pub cleared: bool,
    /// The user has seen how it ended.
    pub seen: bool,
    /// Its drive fails for one file after the other. No worker asks more of it
    /// before the user says so.
    pub fails: bool,
}
impl Job {
    pub fn new(id: JobId, plan: Plan) -> Self {
        Self {
            id,
            state: vec![State::default(); plan.items.len()],
            plan,
            cancelled: false,
            settled: None,
            cleared: false,
            seen: false,
            fails: false,
        }
    }
    /// Take in one record. False when it cannot be about this job.
    pub fn take(&mut self, record: Record) -> bool {
        let state = &mut self.state;
        let mut fits = true;
        macro_rules! each {
            ($items:expr, |$s:ident, $v:pat_param| $do:expr) => {
                for (n, $v) in $items {
                    match state.get_mut(n as usize) {
                        Some($s) => $do,
                        None => fits = false,
                    }
                }
            };
        }
        let alone = |items: Vec<u32>| items.into_iter().map(|n| (n, ()));
        match record {
            Record::Plan(_) | Record::Lost(_) | Record::Never(..) | Record::Told(_) => {
                return false
            }
            Record::Safe(i) => each!(i, |s, stamp| s.safe = Some(stamp)),
            Record::Proven(i) => each!(alone(i), |s, ()| s.proven = true),
            Record::ToBin(i) => each!(alone(i), |s, ()| s.to_bin = true),
            Record::InBin(i) => each!(i, |s, at| s.bin = Some(at)),
            Record::SourceBinned(i) => each!(i, |s, at| s.source = Some(at)),
            Record::Parking(i) => each!(alone(i), |s, ()| s.parking = true),
            Record::Aside(i) => each!(i, |s, hash| { (s.aside, s.content) = (true, Some(hash)) }),
            Record::InPlace(i) => each!(i, |s, stamp| s.placed = Some(stamp)),
            Record::Removing(i) => each!(alone(i), |s, ()| s.removing = true),
            Record::Made(i) => each!(i, |s, stamp| s.made = Some(stamp)),
            Record::Direct(i) => each!(alone(i), |s, ()| s.direct = true),
            Record::Stray(i) => each!(alone(i), |s, ()| s.stray = true),
            Record::Noted(i) => each!(i, |s, notes| s.notes = notes),
            Record::Making(i) => each!(alone(i), |s, ()| {
                // A retry creates a different directory. Until Safe records
                // its ID, a second repair must treat it like a first attempt.
                s.making = true;
                s.safe = None;
            }),
            Record::NotGone(i) => each!(alone(i), |s, ()| (s.to_bin, s.bin) = (false, None)),
            Record::Broken(i) => each!(i, |s, why| s.broken = Some(why)),
            Record::Waiting(i) => each!(i, |s, clash| s.waiting = Some(clash)),
            Record::Again(i) => each!(i, |s, stamp| {
                s.again = Some(stamp);
                // What was copied before is not a copy of this.
                (s.safe, s.proven) = (None, false);
            }),
            Record::Answered(i) => {
                for (n, change) in i {
                    let (Some(s), Some(item)) = (
                        state.get_mut(n as usize),
                        self.plan.items.get_mut(n as usize),
                    ) else {
                        fits = false;
                        continue;
                    };
                    s.waiting = None;
                    match change {
                        Change::Name(name) => {
                            let Some(to) = &mut item.to else { continue };
                            let first = std::mem::replace(&mut to.name, name);
                            match item.old {
                                // It stands where it stood.
                                Some(o) if o.goes == Goes::Bin && s.bin.is_none() => {
                                    (item.old, item.old_name) = (None, None)
                                }
                                // It is or was on its way, and may return.
                                Some(_) => {
                                    s.first.get_or_insert(first);
                                }
                                None => {}
                            }
                        }
                        // It is only offered while the last one that was to
                        // give way stands where it stood.
                        Change::Replace(old, name) => {
                            (item.old, item.old_name) = (Some(old), Some(name));
                            (s.to_bin, s.aside) = (false, false);
                            (s.bin, s.first) = (None, None)
                        }
                        Change::Skip => s.skip = true,
                        Change::Without(names) => item.without.extend(names),
                        Change::Open => item.open = true,
                        Change::ForGood => item.act = Act::Delete,
                        Change::Again => {}
                    }
                }
            }
            Record::Cancelled => self.cancelled = true,
            Record::Settled(ends) => {
                fits = ends.len() == self.plan.items.len();
                // Settled once more, it has something new to say.
                (self.settled, self.seen) = (Some(ends), false)
            }
            Record::Cleared => self.cleared = true,
            Record::Seen => self.seen = true,
            Record::Fails(is) => self.fails = is,
        }
        fits
    }
    /// Whether the user has to hear how it ended and has not. When all went
    /// well, nobody has to show it.
    pub fn untold(&self) -> bool {
        let ends = self.settled.iter().flatten();
        let news = !self.plan.not.is_empty() || !ends.into_iter().all(Ended::well);
        self.settled.is_some() && !self.seen && news
    }
    /// Nothing of it has to be looked after any more.
    pub fn closed(&self) -> bool {
        self.settled.is_some() && (self.cleared || !self.leaves_something())
    }
    /// It may have a folder of its own beside its targets, or a temporary
    /// file.
    pub fn leaves_something(&self) -> bool {
        let aside = |i: &Item| i.old.is_some_and(|o| o.goes == Goes::Aside);
        self.plan.items.iter().any(aside) || self.state.iter().any(|s| s.stray)
    }
    /// The name, in its own letters, of the file that gave way to this item.
    pub fn old_name(&self, n: usize) -> Option<Name> {
        let item = &self.plan.items[n];
        let to = || item.to.as_ref().map(|t| t.name.clone());
        item.old_name
            .clone()
            .or_else(|| self.state[n].first.clone())
            .or_else(to)
    }
    /// The stamp a source has to have, after the last time it was read.
    pub fn was(&self, n: usize) -> Option<Stamp> {
        self.state[n].again.or(self.plan.items[n].was)
    }
}

fn mark(job: JobId, n: Option<usize>, end: &str) -> Name {
    let n = n.map(|n| format!("-{n}")).unwrap_or_default();
    Name::text(&format!(".sable-{job:032x}{n}{end}")).expect("a name of plain letters")
}
/// The name an item is written under. Only ever something of ours.
pub fn temporary(job: JobId, n: usize) -> Name {
    mark(job, Some(n), ".tmp")
}
/// The name an item waits under while its own is not free. The one time a
/// file of the user's has a name of ours, and it is never removed.
pub fn parked(job: JobId, n: usize) -> Name {
    mark(job, Some(n), ".parked")
}
/// The folder an old file waits in where there is no bin.
pub fn aside(job: JobId) -> Name {
    mark(job, None, "")
}
