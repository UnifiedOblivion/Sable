//! Which folders may be touched at all.
//!
//! The layer asks the guard for every folder it opens, before by the text and
//! again by the place it really led to. Nothing in this crate can change a
//! file without a `Folder`, and only the layer makes one, so nothing gets
//! round this file.
use crate::{names::*, sys::VolumeId};
use std::{
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering::*},
        RwLock,
    },
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{Foundation::*, Storage::FileSystem::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Will {
    Read,
    /// Something in it will be renamed or go. Nothing new comes.
    Take,
    /// Something new comes.
    Change,
}
/// Why the guard said no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// Not a full path, or one with `..` in it.
    Path,
    /// A drive that Sable leaves alone, whatever is asked.
    Drive,
    /// Outside the one folder a test may touch.
    Outside,
    /// The user has said "never change this drive".
    Never,
    /// A process that is not the program itself changes nothing of the user's.
    Unarmed,
}

#[derive(Debug)]
pub struct Guard(Kind);
#[derive(Debug)]
enum Kind {
    /// One folder a test has just made, in both of its forms.
    Only {
        dos: PathBuf,
        guid: PathBuf,
        #[cfg(test)]
        drives: RwLock<Vec<Pretended>>,
    },
    /// The user's files, but for the drives that may never be changed.
    Owner {
        never: RwLock<Vec<VolumeId>>,
        /// How often that list was set.
        told: AtomicU64,
    },
}
/// A folder of a test that stands for a drive, and whether Sable leaves that
/// alone. The longest path that fits is the drive something is on.
#[cfg(test)]
#[derive(Clone, Debug)]
pub struct Pretended {
    pub at: PathBuf,
    pub alone: Option<Alone>,
}
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alone {
    /// It is not even read.
    Whole,
    /// It is only never changed.
    Changes,
}

/// What goes with an open folder, and with the files that are opened in it: by
/// this the guard is asked again before every single step. The user can put a
/// drive into the list while a job holds its folders open, and from then on
/// nothing more may happen there.
#[derive(Debug)]
pub struct Pass {
    /// That of the drive itself. It says as much as the paths do, and it is
    /// asked for every step of every file.
    letter: Option<char>,
    place: PathBuf,
    dos: PathBuf,
    volume: VolumeId,
    /// For which `told` the list was looked through last, twice that number,
    /// and one more when this drive was in it.
    never: AtomicU64,
}
impl Pass {
    /// `letter` when that of `dos` is the one of the drive, and not of another
    /// one in which it is mounted.
    pub fn new(place: &Path, dos: &Path, volume: VolumeId, letter: bool) -> Self {
        let own = platform_win::apart::letter_of(dos);
        Self {
            letter: own.filter(|_| letter),
            place: place.into(),
            dos: dos.into(),
            volume,
            never: AtomicU64::new(0),
        }
    }
}

/// Folder and drive of an open handle, by letter and by volume.
pub(crate) fn resolved(handle: HANDLE, form: GETFINALPATHNAMEBYHANDLE_FLAGS) -> Option<PathBuf> {
    let mut text = vec![0u16; 512];
    loop {
        let n = unsafe { GetFinalPathNameByHandleW(handle, &mut text, form) } as usize;
        if n == 0 {
            return None;
        }
        if n < text.len() {
            use std::{ffi::OsString, os::windows::ffi::OsStringExt};
            return Some(PathBuf::from(OsString::from_wide(&text[..n])));
        }
        text.resize(n + 1, 0);
    }
}
/// `D:` is a drive that fails, on the PC where this is built and tested. No
/// test and no debug build ever touches it. In a release only the list counts
/// that the user has made.
fn drive_d(path: &Path) -> bool {
    if !cfg!(any(test, debug_assertions)) {
        return false;
    }
    let text = path.as_os_str().to_string_lossy();
    let text = text
        .strip_prefix(r"\\?\")
        .or(text.strip_prefix(r"\\.\"))
        .unwrap_or(&text);
    let mut at = text.chars();
    matches!(at.next(), Some('d' | 'D')) && at.next() == Some(':')
}
/// Whether Sable leaves this drive alone, by the list in Settings. The engine
/// is told those it knows by their numbers, and one can be listed by its letter
/// alone, as `D:` is in the settings of a Sable before the list.
fn left_alone(path: &Path) -> bool {
    drive_d(path) || platform_win::apart::holds(path)
}
/// What of `path` lies below `base`, or nothing when it is not inside.
fn below<'a>(path: &'a Path, base: &Path) -> Option<Vec<Component<'a>>> {
    let mut path = path.components();
    for want in base.components() {
        let got = path.next()?;
        if fold(&wide(got.as_os_str())) != fold(&wide(want.as_os_str())) {
            return None;
        }
    }
    Some(path.collect())
}
fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0)
}
fn open_to_look(path: &Path) -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::FromRawHandle;
    unsafe {
        let handle = CreateFileW(
            PCWSTR(HSTRING::from(path.as_os_str()).as_ptr()),
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
        .ok()?;
        Some(std::os::windows::io::OwnedHandle::from_raw_handle(handle.0))
    }
}

impl Guard {
    /// Everything inside `dir` and nothing else. `dir` has to be a folder
    /// below the system's temporary folder, reached through no link.
    pub fn only(dir: &Path) -> Result<Self, No> {
        use std::os::windows::io::AsRawHandle;
        let both = |path: &Path| -> Result<(PathBuf, PathBuf), No> {
            if drive_d(path) {
                return Err(No::Drive);
            }
            let path = verbatim(path).ok_or(No::Path)?;
            // Every part on the way, before anything is opened through it.
            if path.ancestors().any(is_link) {
                return Err(No::Outside);
            }
            let handle = open_to_look(&path).ok_or(No::Path)?;
            let handle = HANDLE(handle.as_raw_handle());
            let dos = resolved(handle, FILE_NAME_NORMALIZED).ok_or(No::Path)?;
            let guid = resolved(handle, VOLUME_NAME_GUID).ok_or(No::Path)?;
            if drive_d(&dos) {
                return Err(No::Drive);
            }
            Ok((dos, guid))
        };
        let (temp, _) = both(&std::env::temp_dir())?;
        let (dos, guid) = both(dir)?;
        match below(&dos, &temp) {
            Some(rest) if !rest.is_empty() && dos.is_dir() => Ok(Self(Kind::Only {
                dos,
                guid,
                #[cfg(test)]
                drives: RwLock::default(),
            })),
            _ => Err(No::Outside),
        }
    }
    /// The user's own files. Changes nothing in a process that was not armed,
    /// so a test that took this one by mistake could only read.
    pub fn owner(never: Vec<VolumeId>) -> Self {
        Self(Kind::Owner {
            never: RwLock::new(never),
            told: AtomicU64::new(1),
        })
    }
    /// The user has changed the list of drives that are never changed. It holds
    /// from the next step of every job.
    pub fn set_never(&self, drives: Vec<VolumeId>) {
        if let Kind::Owner { never, told } = &self.0 {
            *never.write().unwrap() = drives;
            told.fetch_add(1, Release);
        }
    }
    /// Whether the next step may still be done on the drive of an open folder
    /// or file. Asked so often that it has to cost nothing: no path is looked
    /// at, and no disk, as long as nothing has changed.
    pub fn still(&self, pass: &Pass, changes: bool) -> bool {
        #[cfg(test)]
        if self.is_pretended_alone(&pass.dos, changes) {
            return false;
        }
        let alone = match pass.letter {
            Some(letter) => platform_win::apart::is(letter),
            None => left_alone(&pass.dos) || left_alone(&pass.place),
        };
        !alone && !(changes && self.is_never(pass))
    }
    fn is_never(&self, pass: &Pass) -> bool {
        let Kind::Owner { never, told } = &self.0 else {
            return false;
        };
        let told = told.load(Acquire);
        let known = pass.never.load(Relaxed);
        if known >> 1 == told {
            return known & 1 == 1;
        }
        let is = |v: &VolumeId| v.either(&pass.volume);
        let is = never.read().unwrap().iter().any(is);
        pass.never.store(told << 1 | u64::from(is), Relaxed);
        is
    }
    /// The drives of a test. They count like the real ones.
    #[cfg(test)]
    pub fn pretend(&self, all: Vec<Pretended>) {
        if let Kind::Only { drives, .. } = &self.0 {
            *drives.write().unwrap() = all
        }
    }
    #[cfg(test)]
    fn is_pretended_alone(&self, path: &Path, changes: bool) -> bool {
        let Kind::Only { dos, guid, drives } = &self.0 else {
            return false;
        };
        let drives = drives.read().unwrap();
        if drives.is_empty() {
            return false;
        }
        let rest = below(path, dos).or_else(|| below(path, guid));
        let Some(rest) = rest else { return false };
        let path = plain(&rest.into_iter().fold(dos.clone(), |at, part| at.join(part)));
        let on = drives.iter().filter(|d| path.starts_with(&d.at));
        let on = on.max_by_key(|d| d.at.as_os_str().len());
        match on.and_then(|d| d.alone) {
            Some(Alone::Whole) => true,
            Some(Alone::Changes) => changes,
            None => false,
        }
    }
    /// By the text, before anything is opened.
    pub fn before(&self, path: &Path, will: Will) -> Result<(), No> {
        if path.as_os_str().is_empty() {
            return Err(No::Path);
        }
        if left_alone(path) {
            return Err(No::Drive);
        }
        let path = verbatim(path).ok_or(No::Path)?;
        #[cfg(test)]
        if self.is_pretended_alone(&path, will != Will::Read) {
            return Err(No::Drive);
        }
        match &self.0 {
            Kind::Only { dos, guid, .. } => inside(&path, dos, guid, 0),
            Kind::Owner { .. } if will != Will::Read && !platform_win::hardware::armed() => {
                Err(No::Unarmed)
            }
            Kind::Owner { .. } => Ok(()),
        }
    }
    /// By the place it led to.
    pub fn after(&self, place: &Path, dos: &Path, volume: &VolumeId, will: Will) -> Result<(), No> {
        if left_alone(dos) || left_alone(place) {
            return Err(No::Drive);
        }
        #[cfg(test)]
        if self.is_pretended_alone(dos, will != Will::Read) {
            return Err(No::Drive);
        }
        match &self.0 {
            Kind::Only { dos: d, guid, .. } => (below(place, guid).is_some()
                || below(dos, d).is_some())
            .then_some(())
            .ok_or(No::Outside),
            Kind::Owner { never, .. }
                if will != Will::Read && never.read().unwrap().iter().any(|v| v.either(volume)) =>
            {
                Err(No::Never)
            }
            Kind::Owner { .. } => Ok(()),
        }
    }
    /// Something that lies in the Recycle Bin. A test may touch only what
    /// came there out of its own folder, and Windows' own note beside it says
    /// where that was.
    pub fn bin(&self, place: &Path) -> Result<(), No> {
        if left_alone(place) {
            return Err(No::Drive);
        }
        #[cfg(test)]
        if self.is_pretended_alone(place, false) {
            return Err(No::Drive);
        }
        let Kind::Only { dos, guid, .. } = &self.0 else {
            return Ok(());
        };
        let from = crate::bin::came_from(place).ok_or(No::Outside)?;
        inside(&verbatim(&from).ok_or(No::Path)?, dos, guid, 0)
    }
}
/// Below the one folder, part by part. A link on the way is read and never
/// followed unless it stays inside.
fn inside(path: &Path, dos: &Path, guid: &Path, deep: u32) -> Result<(), No> {
    let rest = below(path, dos)
        .or_else(|| below(path, guid))
        .ok_or(No::Outside)?;
    let mut at = dos.to_owned();
    for (i, part) in rest.iter().enumerate() {
        at.push(part);
        if is_link(&at) {
            if deep > 8 {
                return Err(No::Outside);
            }
            let to = std::fs::read_link(&at).map_err(|_| No::Outside)?;
            let to = if to.is_absolute() {
                to
            } else {
                return Err(No::Outside);
            };
            if drive_d(&to) {
                return Err(No::Drive);
            }
            let mut to = verbatim(&to).ok_or(No::Path)?;
            to.extend(&rest[i + 1..]);
            return inside(&to, dos, guid, deep + 1);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::Room;
    const V: VolumeId = VolumeId { guid: 7, serial: 9 };

    #[test]
    fn only_a_folder_below_temp_can_be_the_one() {
        for bad in [
            "",
            r"C:\",
            r"D:\",
            r"D:\x",
            "temp",
            r"C:\Users",
            r"C:\Windows\Temp",
            r"\\?\D:\x",
            r"C:\no\such",
        ] {
            assert!(Guard::only(Path::new(bad)).is_err(), "{bad}");
        }
        assert_eq!(Guard::only(&std::env::temp_dir()).unwrap_err(), No::Outside);
        let up = std::env::temp_dir().join("x").join("..").join("..");
        assert_eq!(Guard::only(&up).unwrap_err(), No::Path);
        let room = Room::new("guard-only");
        assert!(Guard::only(room.path()).is_ok());
        // A file is not a folder.
        std::fs::write(room.path().join("f"), b"").unwrap();
        assert!(Guard::only(&room.path().join("f")).is_err());
    }
    #[test]
    fn nothing_outside_the_one_folder_passes() {
        let room = Room::new("guard-in");
        let guard = Guard::only(room.path()).unwrap();
        let ask = |p: &Path| guard.before(p, Will::Read);
        assert_eq!(ask(room.path()), Ok(()));
        assert_eq!(ask(&room.path().join("a/b/not there")), Ok(()));
        // Its name in other letters is the same folder.
        assert_eq!(
            ask(Path::new(&room.path().to_string_lossy().to_uppercase())),
            Ok(())
        );
        let beside = PathBuf::from(format!("{}x", room.path().display()));
        assert_eq!(ask(&beside), Err(No::Outside));
        assert_eq!(ask(room.path().parent().unwrap()), Err(No::Outside));
        assert_eq!(ask(&room.path().join("..")), Err(No::Path));
        for (path, no) in [
            ("", No::Path),
            ("a", No::Path),
            (r"C:\", No::Outside),
            (r"D:\", No::Drive),
            (r"d:\x", No::Drive),
            (r"\\?\D:\x", No::Drive),
            (r"\\.\D:", No::Drive),
            (r"\\server\share", No::Outside),
            (r"C:\Users", No::Outside),
        ] {
            assert_eq!(ask(Path::new(path)), Err(no), "{path}");
        }
        // The place counts as well, whatever the text said.
        let out = Path::new(r"\\?\C:\Users");
        assert_eq!(guard.after(out, out, &V, Will::Read), Err(No::Outside));
        let d = Path::new(r"\\?\D:\x");
        assert_eq!(guard.after(room.path(), d, &V, Will::Read), Err(No::Drive));
    }
    #[test]
    fn a_link_that_leads_out_is_seen_before_it_is_followed() {
        let room = Room::new("guard-link");
        let at = |s: &str| room.path().join(s);
        std::fs::create_dir_all(at("real/deep")).unwrap();
        crate::lab::junction(&at("in"), &at("real"));
        crate::lab::junction(&at("out"), Path::new(r"C:\Users\Public"));
        // The drive is only named here. Nothing opens it.
        crate::lab::junction(&at("failing"), Path::new(r"D:\"));
        crate::lab::junction(&at("round"), &at("round"));
        let guard = Guard::only(room.path()).unwrap();
        let ask = |s: &str| guard.before(&at(s), Will::Change);
        assert_eq!(ask("in/deep/new"), Ok(()));
        assert_eq!(ask("out"), Err(No::Outside));
        assert_eq!(ask("out/x"), Err(No::Outside));
        assert_eq!(ask("failing"), Err(No::Drive));
        assert_eq!(ask("failing/x"), Err(No::Drive));
        assert_eq!(ask("round/x"), Err(No::Outside));
        assert!(Guard::only(&at("in")).is_err());
        assert!(Guard::only(&at("in/deep")).is_err());
    }
    #[test]
    fn the_owners_files_are_read_only_in_a_test() {
        let guard = Guard::owner(vec![V]);
        let users = Path::new(r"C:\Users");
        assert_eq!(guard.before(users, Will::Read), Ok(()));
        assert_eq!(guard.before(users, Will::Change), Err(No::Unarmed));
        assert_eq!(guard.before(users, Will::Take), Err(No::Unarmed));
        assert_eq!(guard.before(Path::new(r"D:\x"), Will::Read), Err(No::Drive));
        // Either half of a volume's identity is enough.
        for v in [
            VolumeId { guid: 7, serial: 0 },
            VolumeId { guid: 0, serial: 9 },
        ] {
            assert_eq!(
                guard.after(users, users, &v, Will::Change),
                Err(No::Never),
                "{v:?}"
            );
            assert_eq!(
                guard.after(users, users, &v, Will::Take),
                Err(No::Never),
                "{v:?}"
            );
            assert_eq!(guard.after(users, users, &v, Will::Read), Ok(()));
        }
        let other = VolumeId { guid: 1, serial: 2 };
        assert_eq!(guard.after(users, users, &other, Will::Change), Ok(()));
    }
    /// What is open is asked about again, and hears of a new list at once.
    #[test]
    fn a_list_holds_for_what_is_open() {
        let guard = Guard::owner(vec![]);
        let users = Path::new(r"C:\Users");
        let place = Path::new(r"\\?\Volume{0}\Users");
        let other = VolumeId { guid: 1, serial: 2 };
        // With a letter of its own, or mounted in a folder of another one.
        for letter in [true, false] {
            let pass = |v| Pass::new(place, users, v, letter);
            let (open, beside) = (pass(V), pass(other));
            for (list, may) in [(vec![], true), (vec![V], false), (vec![], true)] {
                guard.set_never(list);
                for _ in 0..2 {
                    assert_eq!(guard.still(&open, true), may);
                    // It may still be read, and the others may be changed.
                    assert!(guard.still(&open, false) && guard.still(&beside, true));
                }
            }
        }
        // Left alone altogether. Only its name is asked for, never the drive.
        let failing = Path::new(r"D:\x");
        for letter in [true, false] {
            let pass = Pass::new(failing, failing, other, letter);
            assert!(!guard.still(&pass, false) && !guard.still(&pass, true));
        }
    }
}
