//! The one layer between this crate and Windows.
//!
//! Every call that reads, changes, names or removes something on a disk goes
//! through `Sys`, so a test can answer each call with a failure (T20), stop
//! before or after any of them (T3), change a file between two of them (T15),
//! and read what was called in which order (T21).
//!
//! Two shapes carry the safety rules:
//!
//! - A **`Folder`** is an open folder. Only `Sys::folder` makes one, and the
//!   guard is asked there about the place it really is. While it is held,
//!   nobody can rename or remove it, so a path below it stays what it was.
//! - A **`File`** is an open handle with what it was when it was opened.
//!   Renaming and removing take a `File`, never a path: what was checked and
//!   what is changed cannot be two things.
use crate::{guard::*, names::*, wire::wire};
use std::{
    any::Any,
    os::windows::io::{AsRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    sync::Arc,
};
use windows::Win32::Foundation::HANDLE;

pub type Res<T> = Result<T, Fault>;

/// Every kind of call, for the log and for the failures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Call {
    Folder,
    Open,
    Look,
    List,
    Read,
    Write,
    Reserve,
    Flush,
    Streams,
    Copy,
    MakeFolder,
    MakeLink,
    LinkData,
    Dress,
    Rename,
    Swap,
    Remove,
    ById,
    Shell,
    Space,
    Bin,
}
/// A call that failed: which one, and what Windows said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    pub call: Call,
    pub code: u32,
    /// It was about something this job has written, whatever was asked of it.
    pub target: bool,
}
/// What a failure means to the rules. The code stays beside it for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Missing,
    Taken,
    /// Somebody has it open.
    Busy,
    Denied,
    Full,
    /// The drive, or the way to it, may no longer be there. Windows says the
    /// same of a bad place on one that is, so somebody has to look.
    Gone,
    /// The drive is there, and cannot read or write this.
    Broken,
    NotEmpty,
    OtherDrive,
    Cancelled,
    /// The guard said no.
    Refused,
    /// The bin would not take it.
    NoBin,
    Other,
}
impl Why {
    /// Nothing can be done on this drive now, and nothing is wrong with the
    /// file: it was pulled out, or the user has put it into the list of those
    /// that Sable leaves alone.
    pub fn away(self) -> bool {
        matches!(self, Self::Gone | Self::Refused)
    }
}
/// Codes of our own, in the range Windows leaves to programs.
pub const REFUSED: u32 = 0xe000_0001;
pub const STOPPED: u32 = 0xe000_0002;
pub const NO_BIN: u32 = 0xe000_0003;
/// Windows' engine ended without a word about this one, and nobody had asked it
/// to stop. It may have been done.
pub const NO_ANSWER: u32 = 0xe000_0004;
/// Something else stands there than what was seen before.
pub const CHANGED: u32 = 0xe000_0005;
/// Somebody has looked, and the drive is not there.
pub const AWAY: u32 = 0xe000_0006;
/// Not begun, because the drive had failed for so many before this one.
pub const UNTRIED: u32 = 0xe000_0007;
/// So many files in a row may fail because their drive could not read or write
/// them. Then the job waits. Four are in hand at once and may lie in the same
/// bad place, so four say nothing about the rest, and twice as many do. Windows
/// can try for a minute before it gives one up: these cost minutes, and all of
/// a large job would cost days.
pub const IN_A_ROW: u32 = 8;

impl Fault {
    pub fn new(call: Call, code: u32) -> Self {
        // The Win32 codes that arrive dressed as an HRESULT.
        let code = if code & 0xffff_0000 == 0x8007_0000 {
            code & 0xffff
        } else {
            code
        };
        Self {
            call,
            code,
            target: false,
        }
    }
    /// It was about something this job has written.
    pub fn at_target(self) -> Self {
        Self {
            target: true,
            ..self
        }
    }
    /// The drive could not read or write it, or it is not there.
    pub fn is_the_drive(&self) -> bool {
        matches!(self.why(), Why::Gone | Why::Broken)
    }
    pub fn why(&self) -> Why {
        match self.code {
            2 | 3 | 53 | 67 | 1168 | 0x8027_0023 | 0x8027_0024 => Why::Missing,
            80 | 183 | 0x8027_0029..=0x8027_002c => Why::Taken,
            32 | 33 | 1224 | 0x8027_0027 | 0x8027_0028 => Why::Busy,
            5 | 19 | 1314 | 0x8027_0002 | 0x8027_0021 | 0x8027_0022 | 0x8027_003f => Why::Denied,
            39 | 112 | 1295 | 0x8027_000e | 0x8027_0032 | 0x8027_0033 => Why::Full,
            21 | 31 | 55 | 59 | 64 | 121 | 433 | 1006 | 1110 | 1117 | 1167 | 1617 | 0x8027_0025
            | 0x8027_0026 | AWAY => Why::Gone,
            23 | 27 | 29 | 30 | 483 | 1127 | 1392 | 1393 => Why::Broken,
            145 | 0x8027_003d => Why::NotEmpty,
            17 => Why::OtherDrive,
            995 | 1223 | 1235 | 0x8027_0000 | 0x8027_0001 | STOPPED => Why::Cancelled,
            REFUSED => Why::Refused,
            NO_BIN | 0x8027_0036..=0x8027_0038 | 0x8027_003a => Why::NoBin,
            _ => Why::Other,
        }
    }
}

wire! {
/// GUID and serial number together. Two volumes are the same only when both
/// are: a clone has the serial number of the first, and its files their IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct VolumeId {
    pub guid: u128,
    pub serial: u64,
}
}
impl VolumeId {
    /// Enough to leave a protected drive alone.
    pub fn either(&self, other: &Self) -> bool {
        (self.guid != 0 && self.guid == other.guid)
            || (self.serial != 0 && self.serial == other.serial)
    }
}
wire! {
/// What a file is, apart from its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub volume: VolumeId,
    /// Zero where IDs do not last: FAT, exFAT, network.
    pub id: u128,
    pub size: u64,
    /// Zero for a folder, whose time says only that something in it changed.
    pub written: u64,
    /// Taken only where there is no ID, and only when it counts.
    pub hash: Option<[u8; 32]>,
}
}
impl Stamp {
    /// The same file by ID, whatever was written to it.
    pub fn same_file(&self, other: &Self) -> bool {
        self.id != 0 && self.id == other.id && self.volume == other.volume
    }
    /// The same file, unchanged. Without an ID, size and time have to agree,
    /// and so does the hash where both have one.
    pub fn unchanged(&self, other: &Self) -> bool {
        if self.volume != other.volume || self.size != other.size || self.id != other.id {
            return false;
        }
        if self.id != 0 {
            return self.written == other.written;
        }
        // FAT keeps times to two seconds.
        self.written.abs_diff(other.written) <= 20_000_000
            && match (self.hash, other.hash) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fs {
    Ntfs,
    Refs,
    Fat,
    ExFat,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub id: VolumeId,
    pub fs: Fs,
    /// A fixed or a removable drive of this PC.
    pub local: bool,
    /// Windows keeps a bin on it.
    pub bin: bool,
    pub sector: u32,
    pub read_only: bool,
    /// It keeps more than one stream of a file.
    pub streams: bool,
    /// It can keep a file encrypted.
    pub encrypts: bool,
}
impl Volume {
    /// Many servers say that they are NTFS as well. Whether their IDs last,
    /// and what their flush promises, nobody knows.
    pub fn lasting_ids(&self) -> bool {
        self.local && matches!(self.fs, Fs::Ntfs | Fs::Refs)
    }
    /// Many flushes can share one wait for the disk.
    pub fn flush_later(&self) -> bool {
        self.local && self.fs == Fs::Ntfs
    }
    /// A file with holes takes only the room of what is in it.
    pub fn holes(&self) -> bool {
        self.lasting_ids()
    }
    /// The largest file it holds.
    pub fn largest(&self) -> u64 {
        if self.fs == Fs::Fat {
            u32::MAX as u64
        } else {
            u64::MAX
        }
    }
}

/// An open folder. See the top of this file.
#[derive(Debug)]
pub struct Folder {
    pub(crate) handle: OwnedHandle,
    /// By volume GUID, so that a letter that changes its drive means nothing.
    pub place: PathBuf,
    /// By letter or server, for Windows' engine and for the user.
    pub dos: PathBuf,
    pub volume: Arc<Volume>,
    pub stamp: Stamp,
    /// `readme` and `README` are two files here.
    pub cased: bool,
    /// Opened with the right to add to it, which flushing it needs as well.
    pub change: bool,
    /// Shown to the guard before every step in it. None for Sable's own.
    pub(crate) pass: Option<Arc<Pass>>,
}
impl Folder {
    /// Sable's own folder, where the journal is. No list holds for it: a job
    /// that has to stop could not even write that down.
    pub(crate) fn ours(self) -> Self {
        Self { pass: None, ..self }
    }
    pub(crate) fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }
    /// Whether this folder takes both for one name.
    pub fn key(&self, name: &Name) -> Vec<u16> {
        if self.cased {
            name.units().to_vec()
        } else {
            name.fold()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub stamp: Stamp,
    pub attrs: u32,
    pub tag: u32,
    pub links: u32,
    pub created: u64,
    pub written: u64,
    /// What the content takes on its drive: less than the size where the file
    /// has holes. Not known from a list.
    pub room: u64,
}
pub const READ_ONLY: u32 = 0x1;
pub const HIDDEN: u32 = 0x2;
const DIRECTORY: u32 = 0x10;
const REPARSE: u32 = 0x400;
const OFFLINE: u32 = 0x1000;
const ENCRYPTED: u32 = 0x4000;
const RECALL: u32 = 0x40_0000 | 0x4_0000;
impl Look {
    /// A symbolic link, junction or mounted folder: another name for something
    /// that is elsewhere. Cloud and deduplicated files are not.
    pub fn link(&self) -> bool {
        self.attrs & REPARSE != 0 && self.tag & 0x2000_0000 != 0
    }
    /// A folder to walk into. A link to one is not.
    pub fn folder(&self) -> bool {
        self.attrs & DIRECTORY != 0 && !self.link()
    }
    pub fn directory(&self) -> bool {
        self.attrs & DIRECTORY != 0
    }
    pub fn read_only(&self) -> bool {
        self.attrs & READ_ONLY != 0
    }
    pub fn encrypted(&self) -> bool {
        self.attrs & ENCRYPTED != 0
    }
    /// Reading it would fetch it from somewhere else.
    pub fn away(&self) -> bool {
        self.attrs & (OFFLINE | RECALL) != 0
    }
    /// The content is kept by a cloud provider, here or not.
    pub fn cloud(&self) -> bool {
        self.away() || (self.attrs & REPARSE != 0 && self.tag & 0xffff_0fff == 0x9000_001a)
    }
}
/// One line of a folder's list.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: Name,
    pub look: Look,
}

/// An open file, folder or link, and what it was when it was opened.
#[derive(Debug)]
pub struct File {
    pub(crate) handle: OwnedHandle,
    pub look: Look,
    /// Where it was opened, for the log of the tests. Never used to act.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) at: PathBuf,
    /// That of the folder it was opened in.
    pub(crate) pass: Option<Arc<Pass>>,
}
impl File {
    pub(crate) fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }
    pub fn stamp(&self) -> Stamp {
        self.look.stamp
    }
}
/// How a file is opened. Each says what others may do meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Its stamp and attributes. Keeps nobody out.
    Look,
    /// To copy it. Nobody can write to it meanwhile.
    Read,
    /// To copy one that somebody is writing to. Keeps nobody out.
    ReadAnyway,
    /// To copy it and then remove it. Nobody can write, rename or remove.
    Take,
    /// To rename something of the user's.
    Rename,
    /// To remove something. Nobody can write to it meanwhile.
    Remove,
    /// A file this job wrote: to flush it, rename it or take it back.
    Ours,
    /// To change dates and attributes only.
    Dress,
    /// A new file. It is not there yet, or this fails.
    New,
    /// Read past the memory of Windows, from the disk itself.
    Disk,
}
impl How {
    /// Whether it is opened to change something about it.
    pub fn changes(self) -> bool {
        !matches!(
            self,
            Self::Look | Self::Read | Self::ReadAnyway | Self::Disk
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flush {
    /// On the disk when this returns.
    Disk,
    /// Sent to the disk. A later `Disk` on the same volume waits for it.
    Later,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    /// `:name:$DATA`, as Windows writes it. The main one is `::$DATA`.
    pub name: Vec<u16>,
    pub size: u64,
}
impl Stream {
    pub fn main(&self) -> bool {
        self.name.starts_with(&[0x3a, 0x3a])
    }
    pub fn internet_mark(&self) -> bool {
        fold(&self.name) == fold(&":Zone.Identifier:$DATA".encode_utf16().collect::<Vec<_>>())
    }
    /// For the user.
    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.name)
    }
}
/// Neither has a stream that the other has not, or has it in another size.
pub fn same_streams(a: &[Stream], b: &[Stream]) -> bool {
    a.len() == b.len() && a.iter().all(|s| b.contains(s))
}
wire! {
/// What to put on a copy: attributes and times, as the first has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dress {
    pub attrs: Option<u32>,
    pub written: Option<u64>,
    pub created: Option<u64>,
}
}

/// One thing asked of Windows' own engine. `to` is a name in a folder.
pub enum Order<'a> {
    Copy {
        from: (&'a Folder, &'a Name),
        to: (&'a Folder, &'a Name),
    },
    /// On one volume only. From one drive to another it would copy and then
    /// remove, without the proof.
    Rename {
        from: (&'a Folder, &'a Name),
        to: (&'a Folder, &'a Name),
    },
    Recycle {
        at: &'a Folder,
        name: &'a Name,
    },
    /// Out of the bin, back to a name.
    Restore {
        bin: &'a Path,
        to: (&'a Folder, &'a Name),
    },
}
wire! {
/// Where in the bin something lies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binned {
    pub stamp: Stamp,
    pub place: PathBuf,
}
}
/// Something found by its ID, and whether it lies in the bin.
#[derive(Clone, Debug)]
pub struct Found {
    pub at: Binned,
    pub bin: bool,
}
/// What an order ended as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arrived {
    /// Under this name, which is another one than asked when that was taken.
    Named(Name),
    Binned(Binned),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BinRoom {
    /// Nothing is destroyed instead of being kept, and there is a bin at all.
    pub on: bool,
    /// What it may still take before it would have to drop something.
    pub free: u64,
}
wire! {
/// A program that has a file open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub process: u32,
    pub name: String,
}
}

/// What the safety of a job stands on: each flush, each proof, each record.
/// A test build can leave one out, to see that a test notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A new file is sent to the disk.
    FlushNew,
    /// And each of its other streams.
    FlushStreams,
    /// One wait for all that was sent.
    FlushSent,
    /// The new names, before a source goes.
    FlushNames,
    /// Each file on a stick once more, under its name.
    FlushOnStick,
    FlushMade,
    FlushStream,
    FlushAside,
    FlushParked,
    FlushRenamed,
    /// An old file that came back out of its folder.
    FlushBack,
    /// A file that came out of the bin.
    FlushRestored,
    /// What went to the bin, before it is written down where it lies.
    FlushBinned,
    /// What went from the bin for good, before the notes about it go.
    FlushEmptied,
    /// What Windows wrote into a protected folder, where anybody may.
    FlushDirect,
    /// What a new worker finds, before it writes down what it saw.
    FlushFirst,
    /// The folder for old files is gone, before nobody looks after it.
    FlushCleared,
    FlushEnd,
    /// The final file, before it is proven again.
    FlushAgain,
    FlushRecord,
    /// What was cut off the journal because it could not be flushed.
    FlushCut,
    /// The journal that a new worker finds, before anything relies on it.
    FlushFound,
    /// A new journal, before it takes the place of the last one.
    FlushJournal,
    /// The same one, in its place.
    FlushSwap,
    Proof,
    ProofOfStreams,
    ProofOfLinks,
    /// Of the streams of a folder.
    ProofOfFolder,
    ProofAgain,
    /// An old file that was set aside still is what the user gave up.
    ProofOfAside,
    /// The old files of a job fit into the bin together, and not only each.
    RoomInBin,
    /// What is renamed is the file that was chosen.
    SameFile,
    /// A temporary file from before is still the one on record.
    SameTemp,
    /// "Replace" was said to the file that was shown.
    SameOld,
    /// A lost drive is not given up while an old file is away from its place.
    StaysWithOld,
    /// What comes out of the bin comes back to the drive it was on.
    SameDrive,
    /// A folder in the bin goes for good as a whole or not at all.
    WholeFolder,
    /// A report with something new to say is one that nobody has seen.
    UnseenAgain,
    /// And one that nobody has seen stays when the journal is made smaller.
    KeepsUnseen,
    /// An old file goes and the new one gets its name in one turn.
    OneRound,
    /// The number is that of the `Record`.
    Record(u8),
}
/// Whether this step is taken: always.
#[cfg(not(test))]
pub fn takes(_: &dyn Sys, _: Step) -> bool {
    true
}
#[cfg(test)]
pub fn takes(sys: &dyn Sys, step: Step) -> bool {
    !sys.without(step)
}

/// Called with the bytes done so far. False stops the copy.
pub type Told<'a> = &'a (dyn Fn(u64) -> bool + Sync);
/// The same for many at once: the bytes, and how many of them have an answer.
pub type ToldOfAll<'a> = &'a (dyn Fn(u64, u32) -> bool + Sync);
/// Whether an order for Windows' engine may still be given. Asked with true
/// again and again while somebody else of Sable has the turn there, and with
/// false right before the order. No means that nothing of it is done.
pub type May<'a> = &'a dyn Fn(bool) -> bool;
/// Whether nothing of what these orders are about has come into the list of
/// drives that are left alone.
pub type Still = Arc<dyn Fn() -> bool + Send + Sync>;

/// Windows, or a test standing in for it. Each step asks the guard first, also
/// on what has been open for long: a drive that has come into the list of those
/// that are left alone is not touched by it, and it fails as `Refused`.
pub trait Sys: Send + Sync {
    /// The step that a test wants to see the engine without.
    #[cfg(test)]
    fn without(&self, _: Step) -> bool {
        false
    }
    /// Open a folder, following links on the way to it. The guard is asked.
    fn folder(&self, at: &Path, will: Will) -> Res<Folder>;
    /// Whether this volume is there: its root, opened anew. `at` is any path on
    /// it. No file is read for that.
    fn is_there(&self, at: &Path, volume: &VolumeId) -> Res<bool> {
        let root: PathBuf = at.components().take(2).collect();
        self.folder(&root, Will::Read)
            .map(|root| root.volume.id == *volume)
    }
    /// Open what has this name in the folder: a link itself, never its target.
    fn open(&self, at: &Folder, name: &Name, how: How) -> Res<File>;
    /// One stream of a file. `how` is `Read`, `Take`, `Disk` or `New`.
    fn open_stream(&self, at: &Folder, name: &Name, stream: &Stream, how: How) -> Res<File>;
    /// What the open file is now.
    fn look(&self, file: &File) -> Res<Look>;
    /// The name it was opened by, in the letters it has on the disk.
    fn name(&self, file: &File) -> Res<Name>;
    fn list(&self, at: &Folder) -> Res<Vec<Entry>>;
    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Res<usize>;
    fn write(&self, file: &File, at: u64, from: &[u8]) -> Res<()>;
    /// Make the file this long. New room reads as zeros and cannot run out.
    fn reserve(&self, file: &File, size: u64) -> Res<()>;
    fn flush(&self, file: &File, how: Flush) -> Res<()>;
    /// Everything named or removed in this folder, on the disk.
    fn flush_folder(&self, at: &Folder) -> Res<()>;
    fn streams(&self, file: &File) -> Res<Vec<Stream>>;
    /// Copy a whole file to a name that is free, or fail.
    fn copy(&self, from: (&Folder, &Name), to: (&Folder, &Name), told: Told) -> Res<()>;
    fn make_folder(&self, at: &Folder, name: &Name) -> Res<()>;
    /// What a link holds, and the making of one from it.
    fn link_data(&self, link: &File) -> Res<Vec<u8>>;
    fn make_link(&self, at: &Folder, name: &Name, directory: bool, data: &[u8]) -> Res<()>;
    fn dress(&self, file: &File, dress: Dress) -> Res<()>;
    /// Give the open file another name on the same volume. Never replaces
    /// another file. If the name is one of this same file, which has several
    /// then, Windows says yes, and the name it was opened by is gone.
    fn rename(&self, file: &File, to: &Folder, name: &Name) -> Res<()>;
    /// The one rename that replaces. Only for files of our own that are kept
    /// by writing a new one: the journal.
    fn swap(&self, file: &File, to: &Folder, name: &Name) -> Res<()>;
    /// Remove the open file or empty folder, read-only or not, and close it:
    /// only then is its name gone. With `known`, only if it has just these
    /// streams at a moment when nobody can add one any more: whoever holds a
    /// file keeps others from writing to it, and not from adding a stream.
    fn remove(&self, file: File, known: Option<&[Stream]>) -> Res<()>;
    /// Find a file by its ID on this folder's volume.
    fn by_id(&self, near: &Folder, id: u128) -> Res<Option<Found>>;
    /// The turn in Windows' engine, for all orders that this thread gives until
    /// it is let go. For steps that belong together: nobody else of Sable comes
    /// in between, and none of them waits. Nothing when `may` says no.
    fn turn(&self, may: May) -> Option<Box<dyn Any>>;
    /// Windows' engine. One result for each order, in order. With `asking` it
    /// may ask for an administrator, once for all of them. What was not given
    /// because `may` said no has ended as `Cancelled`.
    fn shell(&self, orders: &[Order], asking: bool, told: ToldOfAll, may: May)
        -> Vec<Res<Arrived>>;
    /// Whether Windows lets this user make symbolic links.
    fn may_link(&self) -> bool;
    /// Free bytes for this user.
    fn space(&self, at: &Folder) -> Res<u64>;
    fn bin(&self, at: &Folder) -> Res<BinRoom>;
    /// The folders in which Windows keeps what this user has thrown away: that
    /// of the drive of this path, or those of all fixed drives. Whether there
    /// is one yet is not said.
    fn bins(&self, drive: Option<&Path>) -> Vec<PathBuf>;
    /// Drives that are never changed from now on, whatever is asked.
    fn never(&self, drives: Vec<VolumeId>);
    /// Who has it open. Empty when Windows cannot say.
    fn holders(&self, at: &Folder, name: &Name) -> Vec<Holder>;
    fn wait(&self, ms: u32);
    /// Windows file time.
    fn now(&self) -> u64;
    fn random(&self) -> u128;
    /// How many files at once.
    fn threads(&self) -> usize;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_stamp_needs_the_volume_and_the_id() {
        let v = VolumeId { guid: 1, serial: 2 };
        let s = Stamp {
            volume: v,
            id: 5,
            size: 10,
            written: 100,
            hash: None,
        };
        assert!(s.unchanged(&s) && s.same_file(&s));
        // A clone under the same letter has the same serial and the same IDs.
        let clone = Stamp {
            volume: VolumeId { guid: 9, serial: 2 },
            ..s
        };
        assert!(!s.unchanged(&clone) && !s.same_file(&clone));
        assert!(v.either(&clone.volume));
        let edited = Stamp { written: 101, ..s };
        assert!(!s.unchanged(&edited) && s.same_file(&edited));
        assert!(!VolumeId::default().either(&VolumeId::default()));
    }
    #[test]
    fn without_an_id_time_is_rough_and_the_hash_decides() {
        let s = Stamp {
            size: 10,
            written: 100_000_000,
            ..Default::default()
        };
        let later = Stamp {
            written: 119_000_000,
            ..s
        };
        assert!(s.unchanged(&later) && !s.same_file(&later));
        assert!(!s.unchanged(&Stamp {
            written: 121_000_000,
            ..s
        }));
        let (a, b) = (
            Stamp {
                hash: Some([1; 32]),
                ..s
            },
            Stamp {
                hash: Some([2; 32]),
                ..s
            },
        );
        assert!(!a.unchanged(&b) && a.unchanged(&s));
    }
    #[test]
    fn a_failure_means_the_same_from_both_engines() {
        for (code, why) in [
            (0x8007_0020, Why::Busy),
            (32, Why::Busy),
            (0x8027_0027, Why::Busy),
            (112, Why::Full),
            (0x8027_0022, Why::Denied),
            (183, Why::Taken),
            (1617, Why::Gone),
            (23, Why::Broken),
            (0x8007_0570, Why::Broken),
            (87, Why::Other),
        ] {
            assert_eq!(Fault::new(Call::Copy, code).why(), why, "{code:#x}");
        }
    }
    #[test]
    fn a_link_is_another_name_and_a_cloud_file_is_not() {
        let look = |attrs, tag| Look {
            attrs,
            tag,
            ..Default::default()
        };
        assert!(look(0x400, 0xa000_000c).link());
        assert!(look(0x410, 0xa000_0003).link() && !look(0x410, 0xa000_0003).folder());
        assert!(!look(0x400, 0x9000_601a).link() && look(0x400, 0x9000_601a).cloud());
        assert!(!look(0x400, 0x8000_0013).link() && !look(0x400, 0x8000_0013).cloud());
        assert!(look(0x410, 0x9000_001a).folder());
    }
}
