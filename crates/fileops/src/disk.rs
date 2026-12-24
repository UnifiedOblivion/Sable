//! A disk that keeps only what was flushed.
//!
//! Every change is really made, and written down here with all it takes to
//! undo it, until a flush says that it is on the disk. When the power goes,
//! chance decides which of the others were: in any order, and what was written
//! page by page. Only what cannot be without another one goes with it: a name
//! in a folder that was never made, or the second name of a file whose first
//! was never given.
//!
//! That is more than most disks forget. NTFS keeps its names in order, and
//! whoever is safe here is safe there.
use crate::{guard::*, names::*, real::Real, sys::*};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering::*},
        Mutex,
    },
};
use windows::Win32::Storage::FileSystem::VOLUME_NAME_GUID;

/// Chance that can be had again: the same seed throws the same.
#[derive(Clone, Debug)]
pub struct Dice(pub u64);
impl Dice {
    /// From a small number, as a test counts them.
    pub fn seed(n: u64) -> Self {
        Self(n.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    /// A number below this one.
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        // The low bits of this are hardly thrown at all.
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 24) % n
    }
    pub fn of<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len() as u64) as usize]
    }
    /// One of these many ones that nobody has thrown yet.
    pub fn fresh() -> Self {
        Self(windows::core::GUID::new().unwrap().to_u128() as u64 | 1)
    }
}

/// A name in a folder, which is known by its ID: it may be renamed meanwhile.
#[derive(Clone, Debug)]
struct Spot {
    folder: u128,
    name: Name,
}
impl Spot {
    fn same(&self, other: &Self) -> bool {
        self.folder == other.folder && self.name.fold() == other.name.fold()
    }
}
#[derive(Clone, Debug)]
enum What {
    /// A file, a folder or a link that was not there.
    Made(Spot),
    Named(Spot, Spot),
    /// Removed. It lies in the grave until that is on the disk.
    Gone(Spot, PathBuf),
    /// Named over another one, which lies in the grave. One step, as Windows
    /// does it.
    Swapped(Spot, Spot, PathBuf),
    /// A stream that the file did not have.
    Stream(String),
    /// A page of a stream, and what was there before.
    Page(String, u64, u64, Vec<u8>),
    /// A stream got another length. With what was cut off.
    Size(String, u64, u64, Vec<u8>),
    Dress(Dress),
}
#[derive(Clone, Debug)]
struct Did {
    volume: VolumeId,
    file: u128,
    what: What,
    /// On its way. A later flush of the same disk waits for it.
    sent: bool,
}
impl Did {
    fn spots(&self) -> Vec<&Spot> {
        match &self.what {
            What::Made(a) | What::Gone(a, _) => vec![a],
            What::Named(a, b) | What::Swapped(a, b, _) => vec![a, b],
            _ => vec![],
        }
    }
    fn is_name(&self) -> bool {
        !self.spots().is_empty()
    }
    /// The stream it is the content of.
    fn stream(&self) -> Option<&str> {
        match &self.what {
            What::Page(s, ..) | What::Size(s, ..) => Some(s),
            _ => None,
        }
    }
    /// This cannot have reached the disk when `first` has not.
    fn needs(&self, first: &Self) -> bool {
        let (mine, its) = (self.spots(), first.spots());
        let made = matches!(first.what, What::Made(_))
            && (self.file == first.file || mine.iter().any(|s| s.folder == first.file));
        let same = first.is_name() && self.is_name() && self.file == first.file;
        let taken = mine.iter().any(|m| its.iter().any(|i| m.same(i)));
        // A folder is removed when it is empty.
        let emptied =
            matches!(self.what, What::Gone(..)) && its.iter().any(|i| i.folder == self.file);
        let within = match (&first.what, &self.what) {
            (What::Stream(a), What::Page(b, ..) | What::Size(b, ..)) => {
                self.file == first.file && a == b
            }
            _ => false,
        };
        made || same || taken || emptied || within
    }
}

/// Where something was.
pub struct Before(Spot, u128);

/// Every drive of a room, and what each of them has not written down yet.
pub struct Disk {
    real: Real,
    room: PathBuf,
    page: u64,
    /// It does nothing that it was not asked for, whatever NTFS does with it:
    /// the flush of a file says nothing about other names, that of a folder
    /// nothing about what is in files, and to read from the disk itself writes
    /// nothing out. Then nothing stands on a favour.
    harsh: bool,
    count: AtomicU64,
    did: Mutex<Vec<Did>>,
    dice: Mutex<Dice>,
}
/// Where the removed things lie. Nobody looks below `home`.
const GRAVE: &str = "grave";
/// The place of an open file, and the stream when it is one.
fn place(file: &File) -> (PathBuf, String) {
    let full = resolved(file.raw(), VOLUME_NAME_GUID).expect("it is open");
    let name = full.file_name().unwrap().to_string_lossy().into_owned();
    match name.split_once(':') {
        Some((file, stream)) => (
            full.with_file_name(file),
            stream.trim_end_matches(":$DATA").to_owned(),
        ),
        None => (full, String::new()),
    }
}
fn stream_of(path: &Path, stream: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    if !stream.is_empty() {
        path.push(":");
        path.push(stream)
    }
    path.into()
}
/// Remove what is there, read-only or not. A folder that somebody else has put
/// something into stays.
#[allow(clippy::permissions_set_readonly_false)]
fn gone(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    let mut p = meta.permissions();
    p.set_readonly(false);
    let _ = fs::set_permissions(path, p);
    let _ = fs::remove_file(path).or_else(|_| fs::remove_dir(path));
}
/// Change what is in a file, and nothing that anybody could see of it from
/// outside: a page that never came does not change the time.
fn quietly(real: &Real, path: &Path, stream: &str, f: impl FnOnce(&mut fs::File)) {
    let meta = fs::symlink_metadata(path).unwrap();
    let only = meta.permissions().readonly();
    let set = |only| {
        let mut p = meta.permissions();
        p.set_readonly(only);
        fs::set_permissions(path, p).unwrap()
    };
    if only {
        set(false)
    }
    {
        let mut open = fs::OpenOptions::new();
        let mut file = open
            .read(true)
            .write(true)
            .open(stream_of(path, stream))
            .unwrap();
        f(&mut file)
    }
    if only {
        set(true)
    }
    use std::os::windows::fs::MetadataExt;
    let home = real.folder(path.parent().unwrap(), Will::Change).unwrap();
    let file = real
        .open(&home, &Name::of(path).unwrap(), How::Dress)
        .unwrap();
    let dress = Dress {
        attrs: None,
        written: Some(meta.last_write_time()),
        created: None,
    };
    real.dress(&file, dress).unwrap()
}

impl Disk {
    pub fn new(room: &Path, seed: u64, harsh: bool) -> Self {
        Self {
            harsh,
            real: Real::new(Guard::only(room).unwrap()),
            room: room.to_owned(),
            // Smaller than any real one, so that a few letters have several.
            page: *Dice::seed(seed).of(&[2, 7, 64, 512]),
            count: AtomicU64::new(0),
            did: Mutex::default(),
            dice: Mutex::new(Dice::seed(!seed)),
        }
    }
    fn put(&self, volume: VolumeId, file: u128, what: What) {
        self.did.lock().unwrap().push(Did {
            volume,
            file,
            what,
            sent: false,
        })
    }
    /// Where this is, and what it is.
    fn spot(&self, path: &Path) -> (Spot, Look) {
        let home = self
            .real
            .folder(path.parent().unwrap(), Will::Read)
            .unwrap();
        let file = self
            .real
            .open(&home, &Name::of(path).unwrap(), How::Look)
            .unwrap_or_else(|f| panic!("{}: {f:?}", path.display()));
        let spot = Spot {
            folder: home.stamp.id,
            name: Name::of(path).unwrap(),
        };
        (spot, file.look)
    }
    fn grave(&self) -> PathBuf {
        let all = self.room.join("home").join(GRAVE);
        fs::create_dir_all(&all).unwrap();
        all.join(self.count.fetch_add(1, SeqCst).to_string())
    }
    /// Whether something that is found by its ID was removed.
    pub fn is_gone(&self, place: &Path) -> bool {
        place.parent().is_some_and(|p| p.ends_with(GRAVE))
    }
    fn at(&self, folder: u128) -> Option<PathBuf> {
        let near = self.real.folder(&self.room, Will::Read).unwrap();
        let found = self.real.by_id(&near, folder).unwrap()?;
        Some(found.at.place)
    }
    fn path(&self, spot: &Spot) -> PathBuf {
        let folder = self.at(spot.folder).expect("its folder is there");
        folder.join(spot.name.os())
    }

    // --- what is done ----------------------------------------------------

    /// A stream was opened that was not there before.
    pub fn new_stream(&self, file: &File) {
        let (path, stream) = place(file);
        let id = self.spot(&path).1.stamp.id;
        self.put(file.look.stamp.volume, id, What::Stream(stream))
    }
    /// Something new is here, with all that is in it.
    pub fn made(&self, volume: VolumeId, path: &Path) {
        let (spot, look) = self.spot(path);
        let id = look.stamp.id;
        self.put(volume, id, What::Made(spot));
        if look.link() {
            return;
        }
        if look.folder() {
            for e in fs::read_dir(path).unwrap().flatten() {
                self.made(volume, &e.path())
            }
        }
        let home = self
            .real
            .folder(path.parent().unwrap(), Will::Read)
            .unwrap();
        let file = self
            .real
            .open(&home, &Name::of(path).unwrap(), How::Look)
            .unwrap();
        for s in self.real.streams(&file).unwrap() {
            let name = String::from_utf16_lossy(&s.name);
            let name = name.trim_start_matches(':').trim_end_matches(":$DATA");
            let name = if s.main() { "" } else { name };
            self.put(volume, id, What::Size(name.into(), 0, s.size, vec![]));
            self.pages(volume, id, name, 0, s.size, |_, _| vec![])
        }
    }
    fn pages(
        &self,
        volume: VolumeId,
        id: u128,
        stream: &str,
        from: u64,
        len: u64,
        was: impl Fn(u64, u64) -> Vec<u8>,
    ) {
        // Enough of them for every way to lose some, and no more.
        let page = self.page.max(len / 12);
        let mut at = from;
        while at < from + len {
            let end = (at / page + 1) * page;
            let n = end.min(from + len) - at;
            self.put(volume, id, What::Page(stream.into(), at, n, was(at, n)));
            at += n
        }
    }
    pub fn write(&self, file: &File, at: u64, from: &[u8]) -> Res<()> {
        let (path, stream) = place(file);
        let volume = file.look.stamp.volume;
        let id = self.spot(&path).1.stamp.id;
        let len = from.len() as u64;
        let mut old = vec![0; from.len()];
        let mut had = 0;
        while had < old.len() {
            match self.real.read(file, at + had as u64, &mut old[had..])? {
                0 => break,
                n => had += n,
            }
        }
        old.truncate(had);
        self.real.write(file, at, from)?;
        if (had as u64) < len {
            let was = at + had as u64;
            self.put(
                volume,
                id,
                What::Size(stream.clone(), was, at + len, vec![]),
            );
        }
        self.pages(volume, id, &stream, at, len, |a, n| {
            let from = ((a - at) as usize).min(old.len());
            old[from..((a - at + n) as usize).min(old.len())].to_vec()
        });
        Ok(())
    }
    pub fn reserve(&self, file: &File, size: u64) -> Res<()> {
        let (path, stream) = place(file);
        let (_, look) = self.spot(&path);
        let was = self.real.look(file)?.stamp.size;
        let mut cut = vec![0; was.saturating_sub(size) as usize];
        if !cut.is_empty() {
            self.real.read(file, size, &mut cut)?;
        }
        self.real.reserve(file, size)?;
        let what = What::Size(stream, was, size, cut);
        self.put(file.look.stamp.volume, look.stamp.id, what);
        Ok(())
    }
    pub fn dress(&self, file: &File, dress: Dress) -> Res<()> {
        let look = self.spot(&place(file).0).1;
        self.real.dress(file, dress)?;
        let was = Dress {
            attrs: dress.attrs.map(|_| look.attrs),
            written: dress.written.map(|_| look.written),
            created: dress.created.map(|_| look.created),
        };
        self.put(file.look.stamp.volume, look.stamp.id, What::Dress(was));
        Ok(())
    }
    /// Where something is that is about to get another name.
    pub fn before(&self, path: &Path) -> Before {
        let (spot, look) = self.spot(path);
        Before(spot, look.stamp.id)
    }
    pub fn moved(&self, volume: VolumeId, was: Before, to: &Path) {
        self.put(volume, was.1, What::Named(was.0, self.spot(to).0))
    }
    pub fn rename(&self, volume: VolumeId, file: &File, to: &Folder, name: &Name) -> Res<()> {
        let was = self.before(&place(file).0);
        self.real.rename(file, to, name)?;
        self.moved(volume, was, &to.place.join(name.os()));
        Ok(())
    }
    pub fn swap(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        let target = to.place.join(name.os());
        if !target.exists() {
            return self.rename(file.look.stamp.volume, file, to, name);
        }
        let (from, look) = self.spot(&place(file).0);
        let grave = self.grave();
        fs::rename(&target, &grave).unwrap();
        if let Err(f) = self.real.rename(file, to, name) {
            fs::rename(&grave, &target).unwrap();
            return Err(f);
        }
        let what = What::Swapped(from, self.spot(&target).0, grave);
        self.put(file.look.stamp.volume, look.stamp.id, what);
        Ok(())
    }
    /// Out of everybody's sight, by the handle that would have removed it.
    pub fn remove(&self, file: File, known: Option<&[Stream]>) -> Res<()> {
        let now = self.real.streams(&file)?;
        if known.is_some_and(|k| !same_streams(k, &now)) {
            return Err(Fault::new(Call::Remove, CHANGED));
        }
        let (path, _) = place(&file);
        let (spot, look) = self.spot(&path);
        if look.folder() && fs::read_dir(&path).unwrap().next().is_some() {
            return Err(Fault::new(Call::Remove, 145));
        }
        let grave = self.grave();
        let home = self
            .real
            .folder(grave.parent().unwrap(), Will::Change)
            .unwrap();
        self.real.rename(&file, &home, &Name::of(&grave).unwrap())?;
        let what = What::Gone(spot, grave);
        self.put(file.look.stamp.volume, look.stamp.id, what);
        Ok(())
    }

    // --- what is on the disk ---------------------------------------------

    /// What is left in the memory of the disk after this was said to be on it.
    fn keep(&self, on_it: impl Fn(&Did) -> bool) {
        let mut did = self.did.lock().unwrap();
        let mut now: Vec<bool> = did.iter().map(on_it).collect();
        // A name is not on the disk without what had to happen before it: the
        // folder it is in, and the last one of that name being away.
        for n in (0..did.len()).rev().filter(|n| did[*n].is_name()) {
            for m in 0..n {
                now[m] |= now[n] && did[m].is_name() && did[n].needs(&did[m])
            }
        }
        let mut now = now.into_iter();
        let (now, later): (Vec<_>, Vec<_>) = did.drain(..).partition(|_| now.next().unwrap());
        *did = later;
        drop(did);
        now.iter().for_each(|d| self.bury(d))
    }
    fn bury(&self, did: &Did) {
        let (What::Gone(_, grave) | What::Swapped(_, _, grave)) = &did.what else {
            return;
        };
        gone(grave)
    }
    /// A file was flushed. NTFS writes its names down in one row, so all of
    /// the drive's are there with it. A stick has only this file's. And nobody
    /// says that the other streams of the file are written as well.
    pub fn flushed(&self, file: &File, how: Flush, lasting: bool) {
        let (path, stream) = place(file);
        let (id, volume) = (self.spot(&path).1.stamp.id, file.look.stamp.volume);
        if how == Flush::Later {
            return self.sent(id, &stream);
        }
        let names = lasting && !self.harsh;
        self.keep(|d| {
            let mine = d.file == id && d.stream().is_none_or(|s| s == stream);
            d.volume == volume && (mine || d.sent || (names && d.is_name()))
        })
    }
    fn sent(&self, id: u128, stream: &str) {
        let mut did = self.did.lock().unwrap();
        let mine = did
            .iter_mut()
            .filter(|d| d.file == id && !d.is_name() && d.stream().is_none_or(|s| s == stream));
        mine.for_each(|d| d.sent = true)
    }
    /// Reading from the disk itself writes out what is in memory of it first.
    pub fn read_past(&self, file: &File) {
        if self.harsh {
            return;
        }
        let (path, stream) = place(file);
        self.sent(self.spot(&path).1.stamp.id, &stream)
    }
    /// Names, and what was sent before. Nobody has asked for what is in files.
    pub fn flushed_names(&self, volume: VolumeId) {
        self.keep(|d| {
            let sent = d.sent && !self.harsh;
            d.volume == volume && (sent || d.is_name() || matches!(d.what, What::Dress(_)))
        })
    }
    /// The power goes, for all drives or for one that was pulled out. Nobody
    /// may have anything open any more.
    pub fn lose(&self, which: Option<VolumeId>) {
        let mut dice = self.dice.lock().unwrap();
        let mut all = self.did.lock().unwrap();
        let (did, rest): (Vec<_>, Vec<_>) = all
            .drain(..)
            .partition(|d| which.is_none_or(|v| v == d.volume));
        *all = rest;
        drop(all);
        // Everything, nothing, or some of it.
        let odds = [0, 1, 4, 7, 8];
        let (names, pages) = (*dice.of(&odds), *dice.of(&odds));
        let mut lost = vec![];
        // Only these take others with them.
        let mut first: Vec<&Did> = vec![];
        for d in &did {
            let odds = if d.is_name() { names } else { pages };
            let gone = dice.below(8) < odds || first.iter().any(|f| d.needs(f));
            if gone && (d.is_name() || matches!(d.what, What::Stream(_))) {
                first.push(d)
            }
            lost.push(gone)
        }
        // Later pages that did come lie over what was there before.
        let mut over: Vec<(u128, &str, u64, u64)> = vec![];
        for (d, lost) in did.iter().zip(&lost).rev() {
            match (&d.what, lost) {
                (_, true) => self.take_back(d, &over),
                (What::Page(s, at, n, _), false) => over.push((d.file, s, *at, *n)),
                (_, false) => {}
            }
        }
        did.iter()
            .zip(&lost)
            .filter(|(_, l)| !**l)
            .for_each(|(d, _)| self.bury(d))
    }
    fn take_back(&self, d: &Did, over: &[(u128, &str, u64, u64)]) {
        // Bytes back where nothing newer lies.
        let put = |file: &mut fs::File, stream: &str, at: u64, was: &[u8]| {
            let end = file.metadata().unwrap().len();
            let mut is = vec![0; was.len().min(end.saturating_sub(at) as usize)];
            file.seek(SeekFrom::Start(at)).unwrap();
            file.read_exact(&mut is).unwrap();
            for (n, b) in is.iter_mut().enumerate() {
                let at = at + n as u64;
                let newer = |o: &(u128, &str, u64, u64)| {
                    o.0 == d.file && o.1 == stream && (o.2..o.2 + o.3).contains(&at)
                };
                if !over.iter().any(newer) {
                    *b = was[n]
                }
            }
            file.seek(SeekFrom::Start(at)).unwrap();
            file.write_all(&is).unwrap()
        };
        match &d.what {
            What::Made(spot) => gone(&self.path(spot)),
            What::Named(from, to) => fs::rename(self.path(to), self.path(from)).unwrap(),
            What::Gone(spot, grave) => fs::rename(grave, self.path(spot)).unwrap(),
            What::Swapped(from, to, grave) => {
                fs::rename(self.path(to), self.path(from)).unwrap();
                fs::rename(grave, self.path(to)).unwrap()
            }
            What::Stream(stream) => {
                let Some(path) = self.at(d.file) else { return };
                let _ = fs::remove_file(stream_of(&path, stream));
            }
            What::Page(stream, at, n, was) => {
                let Some(path) = self.at(d.file) else { return };
                quietly(&self.real, &path, stream, |f| {
                    let mut was = was.clone();
                    was.resize(*n as usize, 0);
                    put(f, stream, *at, &was)
                })
            }
            What::Size(stream, was, now, cut) => {
                let Some(path) = self.at(d.file) else { return };
                quietly(&self.real, &path, stream, |f| {
                    let is = f.metadata().unwrap().len();
                    if was < now && is > *was {
                        f.set_len(*was).unwrap()
                    } else if was > now {
                        f.set_len(is.max(*was)).unwrap();
                        put(f, stream, *now, cut)
                    }
                })
            }
            What::Dress(dress) => {
                let Some(path) = self.at(d.file) else { return };
                let home = self
                    .real
                    .folder(path.parent().unwrap(), Will::Change)
                    .unwrap();
                let name = Name::of(&path).unwrap();
                let file = self.real.open(&home, &name, How::Dress).unwrap();
                self.real.dress(&file, *dress).unwrap()
            }
        }
    }
}

/// One wrong byte in a file or a stream, which nobody can see from outside.
pub fn spoil(room: &Path, path: &Path, stream: &str, dice: &mut Dice) -> bool {
    let real = Real::new(Guard::only(room).unwrap());
    let mut did = false;
    if fs::metadata(stream_of(path, stream)).is_ok_and(|m| m.is_file() || !stream.is_empty()) {
        quietly(&real, path, stream, |f| {
            let mut all = vec![];
            f.read_to_end(&mut all).unwrap();
            if !all.is_empty() {
                let at = dice.below(all.len() as u64) as usize;
                f.seek(SeekFrom::Start(at as u64)).unwrap();
                f.write_all(&[all[at] ^ 0x15]).unwrap();
                did = true
            }
        })
    }
    did
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::*;

    fn name(s: &str) -> Name {
        Name::text(s).unwrap()
    }
    /// What there is of a few files after the power went, over many throws.
    fn throws(f: impl Fn(&Lab, &Folder), see: impl Fn(&Room) -> String) -> Vec<String> {
        let mut out = std::collections::BTreeSet::new();
        for seed in 0..150 {
            let room = Room::new("disk");
            fs::write(room.at("old"), "old").unwrap();
            let lab = Lab::new(
                room.path(),
                Rules {
                    power: Some(seed),
                    ..Rules::default()
                },
            );
            f(&lab, &lab.folder(room.path(), Will::Change).unwrap());
            lab.lose();
            out.insert(see(&room));
        }
        out.into_iter().collect()
    }
    fn text(room: &Room, name: &str) -> String {
        match fs::read(room.at(name)) {
            Ok(b) => String::from_utf8_lossy(&b).replace('\0', "0"),
            Err(_) => "-".into(),
        }
    }
    /// Without a flush everything can go, in parts and in any order.
    #[test]
    fn what_was_not_flushed_can_go() {
        let seen = throws(
            |lab, at| {
                let file = lab.open(at, &name("new"), How::New).unwrap();
                lab.write(&file, 0, b"abcd").unwrap();
                let old = lab.open(at, &name("old"), How::Rename).unwrap();
                lab.rename(&old, at, &name("older")).unwrap();
            },
            |r| format!("{} {} {}", text(r, "new"), text(r, "old"), text(r, "older")),
        );
        for want in [
            "- old -",
            "abcd - old",
            "abcd old -",
            "00cd - old",
            "- - old",
        ] {
            assert!(seen.iter().any(|s| s == want), "{want}: {seen:#?}");
        }
    }
    /// A flush of the file keeps its content and, on NTFS, every name.
    #[test]
    fn what_was_flushed_stays() {
        let seen = throws(
            |lab, at| {
                let file = lab.open(at, &name("new"), How::New).unwrap();
                lab.write(&file, 0, b"abcd").unwrap();
                let old = lab.open(at, &name("old"), How::Remove).unwrap();
                lab.remove(old, None).unwrap();
                lab.flush(&file, Flush::Disk).unwrap();
                lab.write(&file, 0, b"efgh").unwrap();
            },
            |r| format!("{} {}", text(r, "new"), text(r, "old")),
        );
        assert!(seen.contains(&"abcd -".into()) && seen.contains(&"efgh -".into()));
        assert!(seen.contains(&"abgh -".into()), "{seen:#?}");
        assert!(seen.iter().all(|s| s.ends_with(" -") && !s.contains('0')));
    }
    /// Sent is not there yet. It is when somebody waits for the same disk.
    #[test]
    fn what_was_sent_waits_for_a_flush() {
        for wait in [false, true] {
            let seen = throws(
                |lab, at| {
                    let file = lab.open(at, &name("new"), How::New).unwrap();
                    lab.write(&file, 0, b"abcd").unwrap();
                    lab.flush(&file, Flush::Later).unwrap();
                    let other = lab.open(at, &name("old"), How::Ours).unwrap();
                    if wait {
                        lab.flush(&other, Flush::Disk).unwrap()
                    }
                },
                |r| text(r, "new"),
            );
            assert_eq!(seen == ["abcd"], wait, "{seen:#?}")
        }
    }
    /// A file comes back with its ID, and a chain of names goes back in order.
    #[test]
    fn what_goes_back_is_as_it_was() {
        let seen = throws(
            |lab, at| {
                let id = |n: &str| lab.open(at, &name(n), How::Look).unwrap().stamp().id;
                let was = id("old");
                let old = lab.open(at, &name("old"), How::Rename).unwrap();
                lab.rename(&old, at, &name("b")).unwrap();
                let new = lab.open(at, &name("old"), How::New).unwrap();
                lab.rename(&new, at, &name("c")).unwrap();
                drop(old);
                assert_eq!(id("b"), was);
                lab.remove(lab.open(at, &name("b"), How::Remove).unwrap(), None)
                    .unwrap();
                assert!(lab.by_id(at, was).unwrap().is_none());
            },
            |r| {
                let there = |n| fs::exists(r.at(n)).unwrap();
                let all = ["old", "b", "c"].map(|n| (n, there(n)));
                let names: Vec<_> = all.iter().filter(|a| a.1).map(|a| a.0).collect();
                names.join(" ")
            },
        );
        for want in ["old", "b", "old b", "b c", "c", ""] {
            assert!(seen.iter().any(|s| s == want), "{want:?}: {seen:#?}");
        }
        // The second one went on from a name that the first had given up.
        assert!(!seen.iter().any(|s| s.starts_with("old") && s.contains('c')));
    }
}
