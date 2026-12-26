//! Reading a folder. The native call with a buffer under 64 KiB is twice as
//! fast as any other way and stays so at a million files.
use super::{entries::*, *};
use std::{
    ffi::c_void,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{
    core::PCWSTR,
    Win32::{Storage::FileSystem::*, System::IO::IO_STATUS_BLOCK},
};

windows_core::link!("ntdll.dll" "system" fn NtQueryDirectoryFileEx(
    file: HANDLE, event: HANDLE, apc: *const c_void, context: *const c_void,
    status: *mut IO_STATUS_BLOCK, buffer: *mut c_void, length: u32,
    class: u32, flags: u32, name: *const Text) -> i32);

#[repr(C)]
struct Text {
    length: u16,
    room: u16,
    buffer: *const u16,
}
/// 48 KiB. From 64 KiB up the same call takes twice as long.
const BUFFER: usize = 48 * 1024 / 8;
/// Every field, with the number the drive knows a file by. Where a drive has
/// no such answer, the plain one.
const WITH_IDS: (u32, usize) = (60, 88);
const PLAIN: (u32, usize) = (1, 64);
const NO_MORE_FILES: i32 = 0x8000_0006u32 as i32;
const NO_SUCH_FILE: i32 = 0xc000_000fu32 as i32;

/// Why a folder cannot be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It is not there. The nearest folder above it that is.
    Gone(PathBuf),
    /// Windows does not let this user look.
    Refused,
    /// Its drive or its server does not answer.
    Away,
    /// The server wants a name and a password.
    SignIn,
    /// A drive that is locked until its password is given.
    Locked,
    /// It is a file.
    NotFolder,
    /// A drive Sable leaves alone.
    KeptOut,
    Other(u32),
}
impl Trouble {
    pub(crate) fn of(code: u32, path: &Path) -> Self {
        match code {
            2 | 3 | 15 | 123 | 161 => match nearest(path) {
                Some(above) => Self::Gone(above),
                // Not even the root of the drive is there.
                None => Self::Away,
            },
            5 | 1314 => Self::Refused,
            21 | 31 | 51 | 53 | 54 | 55 | 59 | 64 | 67 | 121 | 433 | 1117 | 1167 | 1222 | 1231
            | 1232 | 1236 => Self::Away,
            86 | 1219 | 1326 | 1327 | 1330 | 1331 | 1907 => Self::SignIn,
            267 => Self::NotFolder,
            // FVE_E_LOCKED_VOLUME, whole and as the low half.
            0x8031_0000 => Self::Locked,
            other => Self::Other(other),
        }
    }
    fn last(path: &Path) -> Self {
        Self::of(unsafe { GetLastError() }.0, path)
    }
}
/// The nearest folder above a path that is there.
pub fn nearest(path: &Path) -> Option<PathBuf> {
    waits::may();
    path.ancestors()
        .skip(1)
        .find(|p| !p.as_os_str().is_empty() && !kept_out(p) && is_folder(p))
        .map(Path::to_owned)
}
/// Never one on a drive that Sable leaves alone.
pub fn is_folder(path: &Path) -> bool {
    waits::may();
    if out_of_reach(path) {
        return false;
    }
    let name = verbatim(path);
    let found = unsafe { GetFileAttributesW(PCWSTR(name.as_ptr())) };
    found != INVALID_FILE_ATTRIBUTES && found & 0x10 != 0
}
/// One file as its folder has it, also while a program has it open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    /// In the letters of the drive, and never the short form of a name.
    pub name: std::ffi::OsString,
    pub size: u64,
    /// When it was last written, as Windows counts: 100 ns since 1601.
    pub time: i64,
    pub attributes: u32,
}
/// What is known of one file. None where it is not there, or is on a drive
/// Sable leaves alone.
pub fn fact(path: &Path) -> Option<Fact> {
    waits::may();
    if kept_out(path) || path.file_name().is_none() {
        return None;
    }
    let name = verbatim(path);
    let mut found = WIN32_FIND_DATAW::default();
    unsafe {
        let open = FindFirstFileW(PCWSTR(name.as_ptr()), &mut found).ok()?;
        let _ = FindClose(open);
    }
    let two = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let end = found.cFileName.iter().position(|u| *u == 0);
    let written = found.ftLastWriteTime;
    Some(Fact {
        name: std::ffi::OsString::from_wide(&found.cFileName[..end.unwrap_or(260)]),
        size: two(found.nFileSizeHigh, found.nFileSizeLow),
        time: two(written.dwHighDateTime, written.dwLowDateTime) as i64,
        attributes: found.dwFileAttributes,
    })
}
/// What tells a file from another one that has its name later. Two of them are
/// the same only where nothing at all has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    volume: u32,
    /// The number the drive knows it by. Not every drive has them.
    number: Option<(u64, [u8; 16])>,
    folder: bool,
    created: u64,
    /// Of a file. That of a folder changes with what is in it.
    written: u64,
    size: u64,
}
/// Which file it is that lies there now, or which link: what that leads to is
/// not asked. None where nobody can tell: a folder on a drive without lasting
/// numbers has nothing else that is its own.
pub fn identity(path: &Path) -> Option<Identity> {
    waits::may();
    if out_of_reach(path) {
        return None;
    }
    let name = verbatim(path);
    let how = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;
    let (mut is, mut id) = (
        BY_HANDLE_FILE_INFORMATION::default(),
        FILE_ID_INFO::default(),
    );
    let mut drive = [0u16; 16];
    let (known, lasts) = unsafe {
        let file = CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            how,
            None,
        );
        let file = Open(file.ok()?);
        GetFileInformationByHandle(file.0, &mut is).ok()?;
        let (to, size) = ((&raw mut id).cast(), size_of::<FILE_ID_INFO>() as u32);
        let known = GetFileInformationByHandleEx(file.0, FileIdInfo, to, size).is_ok();
        let _ = GetVolumeInformationByHandleW(file.0, None, None, None, None, Some(&mut drive[..]));
        let end = drive.iter().position(|u| *u == 0).unwrap_or(16);
        let kind = String::from_utf16_lossy(&drive[..end]);
        (known, matches!(&*kind, "NTFS" | "ReFS"))
    };
    let two = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let time = |t: FILETIME| two(t.dwHighDateTime, t.dwLowDateTime);
    let folder = is.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let number = (known && lasts).then_some((id.VolumeSerialNumber, id.FileId.Identifier));
    if folder && number.is_none() {
        return None;
    }
    let of_file = |n: u64| if folder { 0 } else { n };
    Some(Identity {
        volume: is.dwVolumeSerialNumber,
        number,
        folder,
        created: time(is.ftCreationTime),
        written: of_file(time(is.ftLastWriteTime)),
        size: of_file(two(is.nFileSizeHigh, is.nFileSizeLow)),
    })
}
/// Whether a path is on a drive that Sable leaves alone.
pub fn kept_out(path: &Path) -> bool {
    crate::apart::holds(path)
}
/// The same, and whether a link on the way leads to one. For whoever is about
/// to open it: what is behind a link would be asked before anybody could see
/// where it is.
pub fn out_of_reach(path: &Path) -> bool {
    kept_out(path) || crate::apart::is_behind_a_link(path)
}
/// A path as Windows takes it at any length and with any name in it, with the
/// nought at its end.
pub fn verbatim(path: &Path) -> Vec<u16> {
    // This form takes backslashes only.
    let name: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .map(|u| if u == 47 { 92 } else { u })
        .collect();
    let front = if name.starts_with(&[92, 92, 63, 92]) || name.starts_with(&[92, 92, 46, 92]) {
        ("", 0)
    } else if name.starts_with(&[92, 92]) {
        (r"\\?\UNC\", 2)
    } else {
        (r"\\?\", 0)
    };
    let mut long: Vec<u16> = front.0.encode_utf16().collect();
    long.extend(&name[front.1..]);
    // A drive by itself would mean the folder the process is in.
    if long.last() == Some(&58) {
        long.push(92)
    }
    long.push(0);
    long
}
/// Where a folder is on its drive. The change journal speaks of folders by
/// these numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Whereabouts {
    pub volume: u64,
    pub id: u64,
}
pub(crate) struct Open(pub HANDLE);
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub(super) fn open(path: &Path) -> std::result::Result<Open, Trouble> {
    open_named(path).map(|(folder, _)| folder)
}
/// The same, with the name Windows has for it once every link on the way is
/// followed. Nothing where a drive has no such answer.
pub(super) fn open_named(path: &Path) -> std::result::Result<(Open, Vec<u16>), Trouble> {
    waits::may();
    if out_of_reach(path) {
        return Err(Trouble::KeptOut);
    }
    let folder = open_as(path, FILE_FLAG_BACKUP_SEMANTICS)?;
    let real = real_name(&folder);
    // A link on another drive may lead to one that is left alone.
    if kept_out(Path::new(&std::ffi::OsString::from_wide(&real))) {
        return Err(Trouble::KeptOut);
    }
    Ok((folder, real))
}
/// A folder below one that is read already, for whoever goes through all of
/// them. None where it is not what its own folder said it is: it has become a
/// link, or its content lies in a cloud now. `real` is the name it has if no
/// folder on the way has become a link either.
pub(super) fn open_below(
    path: &Path,
    real: Option<&[u16]>,
) -> std::result::Result<Option<Open>, Trouble> {
    waits::may();
    let reach = match real {
        Some(_) => kept_out(path),
        None => out_of_reach(path),
    };
    if reach {
        return Err(Trouble::KeptOut);
    }
    // The link itself is opened and not what is behind it, and nothing comes
    // down from a cloud for it.
    let how = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;
    let folder = open_as(path, how)?;
    let mut is = FILE_ATTRIBUTE_TAG_INFO::default();
    let known = unsafe {
        GetFileInformationByHandleEx(
            folder.0,
            FileAttributeTagInfo,
            (&raw mut is).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    let marks = Found {
        size: 0,
        time: 0,
        born: 0,
        attributes: is.FileAttributes,
        id: 0,
        tag: is.ReparseTag,
    };
    if known.is_ok() && marks.flags() & (LINK | AWAY) != 0 {
        return Ok(None);
    }
    let Some(real) = real else {
        return Ok(Some(folder));
    };
    match real_name(&folder) {
        name if name == real => Ok(Some(folder)),
        name if name.is_empty() => Err(Trouble::last(path)),
        _ => Ok(None),
    }
}
fn real_name(folder: &Open) -> Vec<u16> {
    let mut name = [0u16; 8];
    let len = unsafe { GetFinalPathNameByHandleW(folder.0, &mut name, FILE_NAME_NORMALIZED) };
    if len == 0 {
        return vec![];
    }
    let mut full = vec![0u16; len as usize + 1];
    let len = unsafe { GetFinalPathNameByHandleW(folder.0, &mut full, FILE_NAME_NORMALIZED) };
    full.truncate(len as usize);
    full
}
fn open_as(path: &Path, how: FILE_FLAGS_AND_ATTRIBUTES) -> std::result::Result<Open, Trouble> {
    let name = verbatim(path);
    let handle = unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            how,
            None,
        )
    };
    let Ok(handle) = handle else {
        return Err(Trouble::last(path));
    };
    let handle = Open(handle);
    let mut basic = FILE_BASIC_INFO::default();
    let known = unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileBasicInfo,
            (&raw mut basic).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if known.is_ok() && basic.FileAttributes & 0x10 == 0 {
        return Err(Trouble::NotFolder);
    }
    Ok(handle)
}
pub(super) fn whereabouts(folder: &Open) -> Option<Whereabouts> {
    let mut info = FILE_ID_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            folder.0,
            FileIdInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
        .ok()?;
    }
    let id = info.FileId.Identifier;
    Some(Whereabouts {
        volume: info.VolumeSerialNumber,
        id: u64::from_le_bytes(id[..8].try_into().ok()?),
    })
}
/// What a drive is known by, whatever its letter is today: the number Windows
/// has given it, and the one it carries itself. A share has only the second.
/// Nothing where the drive does not answer.
pub fn numbers(root: &Path) -> Option<(u128, u64)> {
    let folder = open(root).ok()?;
    let carried = whereabouts(&folder).map(|w| w.volume).or_else(|| {
        let mut short = 0;
        let read = unsafe {
            GetVolumeInformationByHandleW(folder.0, None, Some(&mut short), None, None, None)
        };
        read.ok().map(|()| short.into())
    })?;
    let (root, mut volume) = (verbatim(root), [0u16; 64]);
    let given =
        unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut volume) }.is_ok();
    let given = given.then(|| crate::apart::number_in(&String::from_utf16_lossy(&volume)));
    Some((given.flatten().unwrap_or(0), carried))
}
fn at<T: Copy>(b: &[u64], byte: usize) -> T {
    assert!(byte + size_of::<T>() <= size_of_val(b));
    // SAFETY: the bytes are inside the buffer, and `T` is a plain number.
    unsafe {
        b.as_ptr()
            .cast::<u8>()
            .add(byte)
            .cast::<T>()
            .read_unaligned()
    }
}
/// Hand over every entry of one full buffer, the folder's own two left out.
fn records(b: &[u64], end: usize, (class, name): (u32, usize), f: &mut dyn FnMut(&[u16], Found)) {
    let end = end.min(size_of_val(b));
    let mut p = 0;
    while p + name <= end {
        let (next, len): (u32, u32) = (at(b, p), at(b, p + 60));
        if p + name + len as usize > end {
            break;
        }
        // SAFETY: the name lies in the buffer, as was just looked at, and
        // records begin at every eighth byte.
        let text = unsafe {
            std::slice::from_raw_parts(
                b.as_ptr().cast::<u8>().add(p + name).cast::<u16>(),
                len as usize / 2,
            )
        };
        if text != [46] && text != [46, 46] {
            let ids = class == WITH_IDS.0;
            f(
                text,
                Found {
                    size: at(b, p + 40),
                    time: known_time(at(b, p + 24)),
                    born: known_time(at(b, p + 8)),
                    attributes: at(b, p + 56),
                    tag: if ids { at(b, p + 68) } else { 0 },
                    id: if ids { at(b, p + 72) } else { 0 },
                },
            )
        }
        if next == 0 {
            break;
        }
        p += next as usize;
    }
}
/// Every entry of an open folder, or those that match a pattern.
pub(super) fn each(
    path: &Path,
    folder: &Open,
    pattern: Option<&[u16]>,
    f: &mut dyn FnMut(&[u16], Found),
    go_on: &mut dyn FnMut() -> bool,
) -> std::result::Result<(), Trouble> {
    let mut buffer = vec![0u64; BUFFER];
    let text = pattern.map(|p| Text {
        length: p.len() as u16 * 2,
        room: p.len() as u16 * 2,
        buffer: p.as_ptr(),
    });
    let mut form = WITH_IDS;
    let mut any = false;
    loop {
        let mut status = IO_STATUS_BLOCK::default();
        let code = unsafe {
            NtQueryDirectoryFileEx(
                folder.0,
                HANDLE::default(),
                std::ptr::null(),
                std::ptr::null(),
                &mut status,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer[..]) as u32,
                form.0,
                0,
                text.as_ref().map_or(std::ptr::null(), |t| t as *const _),
            )
        };
        if code == NO_MORE_FILES || code == NO_SUCH_FILE {
            return Ok(());
        }
        if code != 0 {
            // A server or an old file system may not know the long form.
            if !any && form == WITH_IDS {
                form = PLAIN;
                continue;
            }
            return Err(Trouble::of(
                unsafe { RtlNtStatusToDosError(NTSTATUS(code)) },
                path,
            ));
        }
        any = true;
        records(&buffer, status.Information, form, f);
        if !go_on() {
            return Ok(());
        }
    }
}
/// Read a whole folder. `stop` ends it early, and `sofar` sees what has been
/// found.
pub fn read(
    path: &Path,
    stop: &AtomicBool,
    mut sofar: impl FnMut(&Listing),
) -> std::result::Result<(Listing, Option<Whereabouts>), Trouble> {
    let folder = open(path)?;
    let list = std::cell::RefCell::new(Listing::default());
    each(
        path,
        &folder,
        None,
        &mut |name, found| list.borrow_mut().push(name, found),
        &mut || {
            sofar(&list.borrow());
            !stop.load(Ordering::Relaxed)
        },
    )?;
    let mut list = list.into_inner();
    list.trim();
    Ok((list, whereabouts(&folder)))
}
/// Folders in `path` whose names begin with `start`, in Windows' order. The
/// drive goes straight to them, however many files lie beside them.
pub fn folders_from(path: &Path, start: &str, most: usize) -> Vec<String> {
    let mut pattern: Vec<u16> = start.encode_utf16().collect();
    if pattern.iter().any(|u| [42, 63, 34, 60, 62].contains(u)) {
        return vec![];
    }
    pattern.push(42);
    let mut list = Listing::default();
    if let Ok(folder) = open(path) {
        let _ = each(
            path,
            &folder,
            Some(&pattern),
            &mut |name, found| {
                if found.attributes & 0x10 != 0 && found.attributes & 4 == 0 {
                    list.push(name, found)
                }
            },
            &mut || true,
        );
    }
    by_name(&list)
        .into_iter()
        .take(most)
        .map(|i| list.shown(i as usize).into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Scratch, *};

    fn all(path: &Path) -> std::result::Result<Listing, Trouble> {
        read(path, &AtomicBool::new(false), |_| ()).map(|(list, _)| list)
    }
    #[test]
    fn a_folder_is_read_whole_with_what_windows_knows_of_each_file() {
        let dir = Scratch::new("read");
        std::fs::create_dir(dir.join("inner")).unwrap();
        dir.file("a.txt", 12);
        dir.file("🦫 日本.md", 3);
        // More than one buffer.
        for i in 0..1500 {
            dir.file(&format!("a file with quite a long name {i}.dat"), 0);
        }
        let (list, at) = read(&dir, &AtomicBool::new(false), |_| ()).unwrap();
        assert_eq!(list.len(), 1503);
        let a = list.find(b"a.txt").unwrap();
        assert_eq!((list.size(a), list.is(a, FOLDER)), (12, false));
        assert!(list.time(a) > 0 && list.id(a) != 0);
        let inner = list.find(b"inner").unwrap();
        assert!(list.is(inner, FOLDER));
        assert!(list.find("🦫 日本.md".as_bytes()).is_some());
        assert_ne!(at.unwrap().id, 0);
        assert_eq!(folders_from(&dir, "in", 9), ["inner"]);
        assert!(folders_from(&dir, "a", 9).is_empty())
    }
    /// A program that knows no date writes the first one Windows can count,
    /// or one a few hours beside it in its own zone.
    #[test]
    fn a_date_that_is_not_there_is_none() {
        use std::time::{Duration, UNIX_EPOCH};
        const TO_1970: u64 = 11_644_473_600;
        let dir = Scratch::new("dates");
        let day = 86_400;
        for (name, after) in [("first", 1), ("zone", 13 * 3600), ("real", 400 * day)] {
            let path = dir.file(name, 1);
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(UNIX_EPOCH - Duration::from_secs(TO_1970 - after))
                .unwrap()
        }
        let list = all(&dir).unwrap();
        let time = |n: &str| list.time(list.find(n.as_bytes()).unwrap());
        assert_eq!((time("first"), time("zone")), (0, 0));
        assert_eq!(Moment::of(time("real")).year, 1602);
        let facts = |n: &str| crate::insides::facts(&dir.join(n)).unwrap().time;
        assert_eq!((facts("first"), facts("zone")), (0, 0));
        assert_eq!(facts("real"), time("real"))
    }
    #[test]
    fn names_past_every_old_limit_are_read() {
        let dir = Scratch::new("long");
        let mut deep = verbatim_path(&dir);
        while deep.as_os_str().len() < 420 {
            deep.push("a folder with a name of some length");
            std::fs::create_dir(&deep).unwrap()
        }
        std::fs::write(deep.join("ends in a space "), b"1").unwrap();
        std::fs::write(deep.join("报告 🦫.txt"), b"1").unwrap();
        // By the plain form of the path, as a person would type it.
        let plain = dir.join(deep.strip_prefix(verbatim_path(&dir)).unwrap());
        let list = all(&plain).unwrap();
        assert!(list.find(b"ends in a space ").is_some() && list.len() == 2);
        std::fs::remove_dir_all(verbatim_path(&dir)).unwrap()
    }
    fn verbatim_path(p: &Path) -> PathBuf {
        let mut long = verbatim(p);
        long.pop();
        std::ffi::OsString::from_wide(&long).into()
    }
    #[test]
    fn trouble_says_what_is_so() {
        let dir = Scratch::new("trouble");
        let file = dir.file("file.txt", 1);
        assert_eq!(all(&file).unwrap_err(), Trouble::NotFolder);
        let gone = dir.join("not here").join("nor this");
        assert_eq!(all(&gone).unwrap_err(), Trouble::Gone(dir.to_path_buf()));
        // A letter no drive has, and the drive that is left alone.
        let used = unsafe { GetLogicalDrives() };
        if let Some(free) = (4..26).rev().find(|i| used & 1 << i == 0) {
            let root = PathBuf::from(format!("{}:\\some", (b'A' + free as u8) as char));
            assert_eq!(all(&root).unwrap_err(), Trouble::Away)
        }
        for d in [r"D:\", r"d:\some", r"\\?\D:\some"] {
            assert_eq!(all(Path::new(d)).unwrap_err(), Trouble::KeptOut)
        }
    }
    #[test]
    fn a_reading_can_be_ended() {
        let dir = Scratch::new("stop");
        for i in 0..900 {
            dir.file(&format!("a file with quite a long name {i}"), 0);
        }
        let mut calls = 0;
        let stop = AtomicBool::new(false);
        let (list, _) = read(&dir, &stop, |_| {
            calls += 1;
            stop.store(true, Ordering::Relaxed)
        })
        .unwrap();
        assert!(calls == 1 && list.len() < 900)
    }
}
