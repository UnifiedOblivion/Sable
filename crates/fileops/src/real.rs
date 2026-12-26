//! `Sys` as Windows does it. No decision is made here: each call does the one
//! thing its name says, or fails with Windows' own number.
use crate::{bin, guard::*, names::*, shell::Shell, sys::*};
use platform_win::turn::Turn;
use std::{
    any::Any,
    cell::Cell,
    collections::HashMap,
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
        Storage::FileSystem::*,
        System::{
            Ioctl::{FSCTL_GET_REPARSE_POINT, FSCTL_SET_REPARSE_POINT},
            RestartManager::*,
            SystemInformation::GetSystemTimePreciseAsFileTime,
            IO::{DeviceIoControl, OVERLAPPED},
        },
    },
};

pub struct Real {
    pub(crate) guard: Arc<Guard>,
    volumes: Mutex<HashMap<PathBuf, Arc<Volume>>>,
    /// A folder's handle remembers how far it was read.
    listing: Mutex<()>,
    shell: Shell,
}
impl Real {
    /// There is no other way to make one, so nothing runs without a guard.
    pub fn new(guard: Guard) -> Self {
        Self {
            guard: Arc::new(guard),
            volumes: Default::default(),
            listing: Default::default(),
            shell: Default::default(),
        }
    }
    /// The first thing in every step on something that is open: its drive may
    /// be in the list by now. A handle would not notice.
    pub(crate) fn still(&self, call: Call, pass: &Option<Arc<Pass>>, changes: bool) -> Res<()> {
        let may = |pass: &Arc<Pass>| self.guard.still(pass, changes);
        let may = pass.as_ref().is_none_or(may);
        may.then_some(()).ok_or(Fault::new(call, REFUSED))
    }
    /// The same for all that these orders read and change, to be asked again
    /// and again while Windows is at work on them.
    pub(crate) fn still_all(&self, orders: &[Order]) -> Still {
        let mut all: Vec<(Arc<Pass>, bool)> = vec![];
        let mut take = |at: &Folder, changes: bool| {
            let Some(pass) = &at.pass else { return };
            let is = |(p, c): &(Arc<Pass>, bool)| Arc::ptr_eq(p, pass) && *c == changes;
            if !all.iter().any(is) {
                all.push((pass.clone(), changes))
            }
        };
        for order in orders {
            match order {
                Order::Copy { from, to } => {
                    take(from.0, false);
                    take(to.0, true)
                }
                Order::Rename { from, to } => {
                    take(from.0, true);
                    take(to.0, true)
                }
                Order::Recycle { at, .. } => take(at, true),
                // Its bin is on the same drive.
                Order::Restore { to, .. } => take(to.0, true),
            }
        }
        let guard = self.guard.clone();
        Arc::new(move || {
            all.iter()
                .all(|(pass, changes)| guard.still(pass, *changes))
        })
    }
    fn volume(&self, handle: HANDLE, place: &Path, dos: &Path) -> Res<Arc<Volume>> {
        let serial = id_info(handle).map(|i| i.VolumeSerialNumber);
        self.volume_with(handle, place, dos, serial)
    }
    /// A reader has one name for every card that is put into it. A drive that
    /// has no long serial number is asked for its short one each time.
    fn volume_with(
        &self,
        handle: HANDLE,
        place: &Path,
        dos: &Path,
        serial: Option<u64>,
    ) -> Res<Arc<Volume>> {
        let root: PathBuf = place.components().take(2).collect();
        let mut known = self.volumes.lock().unwrap();
        let same = |serial: &u64| {
            let v = known.get(&root);
            v.filter(|v| v.id.serial == *serial).cloned()
        };
        if let Some(v) = serial.as_ref().and_then(same) {
            return Ok(v);
        }
        let (mut short, mut flags, mut fs) = (0u32, 0u32, [0u16; 32]);
        unsafe {
            GetVolumeInformationByHandleW(
                handle,
                None,
                Some(&mut short),
                None,
                Some(&mut flags),
                Some(&mut fs),
            )
        }
        .map_err(|e| from(Call::Folder, &e))?;
        let serial = serial.unwrap_or(short.into());
        if let Some(v) = same(&serial) {
            return Ok(v);
        }
        let fs = String::from_utf16_lossy(&fs);
        let fs = match fs.trim_end_matches('\0') {
            "NTFS" => Fs::Ntfs,
            "ReFS" => Fs::Refs,
            "exFAT" => Fs::ExFat,
            "FAT" | "FAT32" => Fs::Fat,
            _ => Fs::Other,
        };
        let slashed = |p: &Path| HSTRING::from(p.join("").as_os_str());
        // 2 is removable, 3 fixed, 6 a RAM disk.
        let kind = unsafe { GetDriveTypeW(&slashed(&root)) };
        let local = matches!(kind, 2 | 3 | 6) && !matches!(fs, Fs::Other);
        let mut sector = 0;
        let _ = unsafe { GetDiskFreeSpaceW(&slashed(&root), None, Some(&mut sector), None, None) };
        let v = Arc::new(Volume {
            id: identity(&root, serial),
            fs,
            local,
            bin: kind == 3 && matches!(fs, Fs::Ntfs | Fs::Refs) && has_letter(place, dos),
            sector: sector.max(4096),
            read_only: flags & 0x8_0000 != 0,
            streams: flags & 0x4_0000 != 0,
            encrypts: flags & 0x2_0000 != 0,
        });
        known.insert(root, v.clone());
        Ok(v)
    }
    fn raw_open(
        &self,
        call: Call,
        path: &Path,
        access: u32,
        share: FILE_SHARE_MODE,
        new: bool,
        flags: FILE_FLAGS_AND_ATTRIBUTES,
    ) -> Res<OwnedHandle> {
        unsafe {
            CreateFileW(
                PCWSTR(HSTRING::from(path.as_os_str()).as_ptr()),
                access | SYNCHRONIZE.0,
                share,
                None,
                if new { CREATE_NEW } else { OPEN_EXISTING },
                FILE_FLAG_BACKUP_SEMANTICS | flags,
                None,
            )
            .map(|h| OwnedHandle::from_raw_handle(h.0))
            .map_err(|e| from(call, &e))
        }
    }
    fn open_at(&self, at: &Folder, path: PathBuf, how: How, stream: bool) -> Res<File> {
        self.still(Call::Open, &at.pass, how.changes())?;
        let everyone = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let (read, all) = (GENERIC_READ.0, GENERIC_READ.0 | GENERIC_WRITE.0);
        let look = FILE_READ_ATTRIBUTES.0;
        // Where Windows cannot remove a read-only file, the mark goes first.
        let marks = if at.volume.lasting_ids() {
            0
        } else {
            FILE_WRITE_ATTRIBUTES.0
        };
        let (access, share) = match how {
            How::Look => (look, everyone),
            How::Read => (read, FILE_SHARE_READ),
            How::ReadAnyway => (read, everyone),
            // The file itself is held already, with the right to remove it.
            How::Take if stream => (read, FILE_SHARE_READ | FILE_SHARE_DELETE),
            How::Take => (read | DELETE.0 | marks, FILE_SHARE_READ),
            How::Rename => (DELETE.0 | look, everyone),
            How::Remove => (DELETE.0 | look | marks, FILE_SHARE_READ | FILE_SHARE_DELETE),
            How::New | How::Ours if stream => (all, everyone),
            How::Ours | How::New => (all | DELETE.0, FILE_SHARE_READ),
            How::Dress => (look | FILE_WRITE_ATTRIBUTES.0, everyone),
            How::Disk => (read, everyone),
        };
        let flags = if how == How::Disk {
            FILE_FLAG_NO_BUFFERING | FILE_FLAG_SEQUENTIAL_SCAN
        } else {
            FILE_FLAGS_AND_ATTRIBUTES(0)
        };
        let open = |link: FILE_FLAGS_AND_ATTRIBUTES| {
            self.raw_open(
                Call::Open,
                &path,
                access,
                share,
                how == How::New,
                flags | link,
            )
        };
        let mut handle = open(FILE_FLAG_OPEN_REPARSE_POINT)?;
        let mut look = look_at(HANDLE(handle.as_raw_handle()), &at.volume, Call::Open)?;
        let reads = matches!(how, How::Read | How::ReadAnyway | How::Take | How::Disk);
        // Deduplicated content is only there when it is opened the plain way.
        // It must be the same file: a link may have taken its place.
        if reads && look.tag != 0 && !look.link() {
            drop(handle);
            handle = open(FILE_FLAGS_AND_ATTRIBUTES(0))?;
            let again = look_at(HANDLE(handle.as_raw_handle()), &at.volume, Call::Open)?;
            if again.stamp.id != look.stamp.id {
                return Err(Fault::new(Call::Open, ERROR_FILE_NOT_FOUND.0));
            }
            look = Look {
                tag: look.tag,
                attrs: look.attrs,
                ..again
            };
        }
        Ok(File {
            handle,
            look,
            at: path,
            pass: at.pass.clone(),
        })
    }
}
fn letter(dos: &Path) -> Option<String> {
    let text = plain(dos).to_string_lossy().into_owned();
    (text.as_bytes().get(1) == Some(&b':')).then(|| format!("{}\\", &text[..2]))
}
/// Whether the letter of this path is the one of its drive. A drive that is
/// mounted in a folder shows that of another one, whose bin is not its own.
fn has_letter(place: &Path, dos: &Path) -> bool {
    let below = |p: &Path| p.components().skip(2).collect::<PathBuf>();
    letter(dos).is_some() && below(place) == below(dos)
}
fn guid_of(root: &Path) -> Option<u128> {
    let text = root.to_string_lossy();
    let hex: String = text.split_once('{')?.1.split_once('}')?.0.replace('-', "");
    u128::from_str_radix(&hex, 16).ok()
}
/// Which drive or share this is, by the root of a place on it. A share has no
/// GUID, and all those of one disk have one serial number, so its path stands
/// in for the GUID. One share by two names is then two drives, and that is the
/// safe way round.
pub(crate) fn identity(root: &Path, serial: u64) -> VolumeId {
    let by_path = || {
        let path = fold(&wide(root.as_os_str()));
        path.iter()
            .flat_map(|u| u.to_le_bytes())
            .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |h: u128, b| {
                (h ^ u128::from(b)).wrapping_mul(0x0100_0000_0000_0000_0000_013b)
            })
    };
    VolumeId {
        guid: guid_of(root).unwrap_or_else(by_path),
        serial,
    }
}
/// The name of an open file in the letters of the disk. `guid` is false where
/// a drive has none: on a server. That may not know the letters either, and
/// then it is the name by which the file was opened.
pub(crate) fn name_of(file: &File, guid: bool) -> Res<Name> {
    guid.then(|| resolved(file.raw(), VOLUME_NAME_GUID))
        .flatten()
        .or_else(|| resolved(file.raw(), FILE_NAME_NORMALIZED))
        .or_else(|| resolved(file.raw(), FILE_NAME_OPENED))
        .and_then(|p| Name::of(&p))
        .ok_or(Fault::new(Call::Look, ERROR_INVALID_NAME.0))
}
/// `CopyFile2` with the flags this Windows knows. Before 22H2 it refuses the
/// one for holes, and then they are filled with zeros.
pub(crate) fn with_flags(copy: impl Fn(COPYFILE_FLAGS) -> Res<()>) -> Res<()> {
    match copy(COPY_FILE_FAIL_IF_EXISTS | COPY_FILE_ENABLE_SPARSE_COPY) {
        Err(f) if f.code == ERROR_INVALID_PARAMETER.0 => copy(COPY_FILE_FAIL_IF_EXISTS),
        r => r,
    }
}
pub(crate) fn from(call: Call, e: &windows::core::Error) -> Fault {
    Fault::new(call, e.code().0 as u32)
}
fn nt(call: Call, status: i32) -> Res<()> {
    windows_core::link!("ntdll.dll" "system" fn RtlNtStatusToDosError(status: i32) -> u32);
    if status >= 0 {
        Ok(())
    } else {
        Err(Fault::new(call, unsafe { RtlNtStatusToDosError(status) }))
    }
}
fn id_info(handle: HANDLE) -> Option<FILE_ID_INFO> {
    let mut info = FILE_ID_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    }
    .ok()
    .map(|()| info)
}
fn time(t: FILETIME) -> u64 {
    u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
}
fn look_at(handle: HANDLE, volume: &Volume, call: Call) -> Res<Look> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(handle, &mut info) }.map_err(|e| from(call, &e))?;
    let attrs = info.dwFileAttributes;
    let mut tag = 0;
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        let mut t = FILE_ATTRIBUTE_TAG_INFO::default();
        unsafe {
            GetFileInformationByHandleEx(
                handle,
                FileAttributeTagInfo,
                (&raw mut t).cast(),
                size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
            )
        }
        .map_err(|e| from(call, &e))?;
        tag = t.ReparseTag;
    }
    let id = if volume.lasting_ids() {
        let id = id_info(handle).ok_or(Fault::new(call, ERROR_INVALID_FUNCTION.0))?;
        u128::from_le_bytes(id.FileId.Identifier)
    } else {
        0
    };
    let written = time(info.ftLastWriteTime);
    let dir = attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let size = u64::from(info.nFileSizeHigh) << 32 | u64::from(info.nFileSizeLow);
    let mut more = FILE_STANDARD_INFO::default();
    let holes = attrs & FILE_ATTRIBUTE_SPARSE_FILE.0 != 0
        && unsafe {
            GetFileInformationByHandleEx(
                handle,
                FileStandardInfo,
                (&raw mut more).cast(),
                size_of::<FILE_STANDARD_INFO>() as u32,
            )
        }
        .is_ok();
    Ok(Look {
        room: if holes {
            more.AllocationSize as u64
        } else {
            size
        },
        stamp: Stamp {
            volume: volume.id,
            id,
            size: if dir { 0 } else { size },
            written: if dir { 0 } else { written },
            hash: None,
        },
        attrs,
        tag,
        links: info.nNumberOfLinks,
        created: time(info.ftCreationTime),
        written,
    })
}
/// A rename as one block of memory, the way Windows wants it.
fn rename_to(file: &File, to: &Path, flags: Option<u32>) -> Res<()> {
    let name = wide(to.as_os_str());
    let head = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    let bytes = head + (name.len() + 1) * 2;
    let mut block = vec![0u64; bytes.div_ceil(8)];
    unsafe {
        let info = block.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        if let Some(flags) = flags {
            (*info).Anonymous.Flags = flags;
        }
        (*info).FileNameLength = (name.len() * 2) as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            block.as_mut_ptr().cast::<u8>().add(head).cast(),
            name.len(),
        );
        let class = if flags.is_some() {
            FileRenameInfoEx
        } else {
            FileRenameInfo
        };
        SetFileInformationByHandle(file.raw(), class, block.as_ptr().cast(), bytes as u32)
    }
    .map_err(|e| {
        from(
            if flags.is_some() {
                Call::Swap
            } else {
                Call::Rename
            },
            &e,
        )
    })
}
const CHANGED_NOW: Fault = Fault {
    call: Call::Remove,
    code: CHANGED,
    target: false,
};
/// What the attributes of a copy can be set to.
const KEPT: u32 = 0x1 | 0x2 | 0x4 | 0x20 | 0x2000;

impl Sys for Real {
    fn folder(&self, at: &Path, will: Will) -> Res<Folder> {
        let no = |_| Fault::new(Call::Folder, REFUSED);
        self.guard.before(at, will).map_err(no)?;
        let path = verbatim(at).ok_or(no(No::Path))?;
        let add = if will == Will::Change {
            FILE_ADD_FILE.0 | FILE_ADD_SUBDIRECTORY.0
        } else {
            0
        };
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let handle = self.raw_open(
            Call::Folder,
            &path,
            FILE_LIST_DIRECTORY.0 | FILE_READ_ATTRIBUTES.0 | add,
            share,
            false,
            FILE_FLAGS_AND_ATTRIBUTES(0),
        )?;
        let raw = HANDLE(handle.as_raw_handle());
        let gone = Fault::new(Call::Folder, ERROR_PATH_NOT_FOUND.0);
        let dos = resolved(raw, FILE_NAME_NORMALIZED);
        let guid = resolved(raw, VOLUME_NAME_GUID);
        // A server has no volume GUID, and a drive may have no letter.
        let place = guid.or(dos.clone()).ok_or(gone)?;
        let dos = dos.unwrap_or_else(|| place.clone());
        let volume = self.volume(raw, &place, &dos)?;
        self.guard
            .after(&place, &dos, &volume.id, will)
            .map_err(no)?;
        let look = look_at(raw, &volume, Call::Folder)?;
        if !look.directory() {
            return Err(Fault::new(Call::Folder, ERROR_DIRECTORY.0));
        }
        let mut cased = FILE_CASE_SENSITIVE_INFO::default();
        let _ = unsafe {
            GetFileInformationByHandleEx(
                raw,
                FileCaseSensitiveInfo,
                (&raw mut cased).cast(),
                size_of::<FILE_CASE_SENSITIVE_INFO>() as u32,
            )
        };
        let pass = Pass::new(&place, &dos, volume.id, has_letter(&place, &dos));
        Ok(Folder {
            handle,
            pass: Some(Arc::new(pass)),
            place,
            dos,
            volume,
            stamp: look.stamp,
            cased: cased.Flags & 1 != 0,
            change: will == Will::Change,
        })
    }
    fn open(&self, at: &Folder, name: &Name, how: How) -> Res<File> {
        self.open_at(at, at.place.join(name.os()), how, false)
    }
    fn open_stream(&self, at: &Folder, name: &Name, stream: &Stream, how: How) -> Res<File> {
        if stream.main() {
            return self.open(at, name, how);
        }
        if stream.name.first() != Some(&0x3a)
            || stream.name.iter().any(|c| matches!(*c, 0 | 0x2f | 0x5c))
        {
            return Err(Fault::new(Call::Open, ERROR_INVALID_NAME.0));
        }
        let mut path = at.place.join(name.os()).into_os_string();
        path.push(OsString::from_wide(&stream.name));
        self.open_at(at, path.into(), how, true)
    }
    fn name(&self, file: &File) -> Res<Name> {
        self.still(Call::Look, &file.pass, false)?;
        name_of(file, true)
    }
    fn look(&self, file: &File) -> Res<Look> {
        self.still(Call::Look, &file.pass, false)?;
        // Only the volume's kind and identity are needed, and both are in what
        // was seen when it was opened.
        let volume = Volume {
            id: file.look.stamp.volume,
            fs: if file.look.stamp.id != 0 {
                Fs::Ntfs
            } else {
                Fs::Fat
            },
            local: true,
            bin: false,
            sector: 0,
            read_only: false,
            streams: false,
            encrypts: false,
        };
        look_at(file.raw(), &volume, Call::Look)
    }
    fn list(&self, at: &Folder) -> Res<Vec<Entry>> {
        self.still(Call::List, &at.pass, false)?;
        let _one = self.listing.lock().unwrap();
        let mut out = vec![];
        let mut block = vec![0u64; 8192];
        let size = (block.len() * 8) as u32;
        let mut full = true;
        let mut first = true;
        loop {
            let class = match (full, first) {
                (true, true) => FileIdExtdDirectoryRestartInfo,
                (true, false) => FileIdExtdDirectoryInfo,
                (false, true) => FileIdBothDirectoryRestartInfo,
                (false, false) => FileIdBothDirectoryInfo,
            };
            if let Err(e) = unsafe {
                GetFileInformationByHandleEx(at.raw(), class, block.as_mut_ptr().cast(), size)
            } {
                let fault = from(Call::List, &e);
                match fault.code {
                    18 => return Ok(out),
                    // An empty root of a stick has nothing in it, not even `.`.
                    2 if first => return Ok(out),
                    // Older kinds of drive know only the older form.
                    1 | 50 | 87 | 124 if full && first => {
                        full = false;
                        continue;
                    }
                    _ => return Err(fault),
                }
            }
            first = false;
            let base = block.as_ptr().cast::<u8>();
            let mut from = 0usize;
            loop {
                // Safety: Windows filled the block with a chain of records.
                let (next, name, look) = unsafe {
                    if full {
                        let e = base
                            .add(from)
                            .cast::<FILE_ID_EXTD_DIR_INFO>()
                            .read_unaligned();
                        let text =
                            base.add(from + std::mem::offset_of!(FILE_ID_EXTD_DIR_INFO, FileName));
                        let tag = if e.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                            e.ReparsePointTag
                        } else {
                            0
                        };
                        let id = u128::from_le_bytes(e.FileId.Identifier);
                        (
                            e.NextEntryOffset,
                            units(text, e.FileNameLength),
                            listed(
                                at,
                                id,
                                e.FileAttributes,
                                tag,
                                e.EndOfFile,
                                e.LastWriteTime,
                                e.CreationTime,
                            ),
                        )
                    } else {
                        let e = base
                            .add(from)
                            .cast::<FILE_ID_BOTH_DIR_INFO>()
                            .read_unaligned();
                        let text =
                            base.add(from + std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName));
                        let tag = if e.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                            e.EaSize
                        } else {
                            0
                        };
                        (
                            e.NextEntryOffset,
                            units(text, e.FileNameLength),
                            listed(
                                at,
                                e.FileId as u128,
                                e.FileAttributes,
                                tag,
                                e.EndOfFile,
                                e.LastWriteTime,
                                e.CreationTime,
                            ),
                        )
                    }
                };
                if name != [0x2e] && name != [0x2e, 0x2e] {
                    // One that cannot be named cannot be left out in silence.
                    let name =
                        Name::known(&name).ok_or(Fault::new(Call::List, ERROR_INVALID_NAME.0))?;
                    out.push(Entry { name, look });
                }
                if next == 0 {
                    break;
                }
                from += next as usize;
            }
        }
    }
    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Res<usize> {
        self.still(Call::Read, &file.pass, false)?;
        let mut done = 0;
        let mut place = OVERLAPPED::default();
        place.Anonymous.Anonymous.Offset = at as u32;
        place.Anonymous.Anonymous.OffsetHigh = (at >> 32) as u32;
        match unsafe { ReadFile(file.raw(), Some(into), Some(&mut done), Some(&mut place)) } {
            Ok(()) => Ok(done as usize),
            Err(e) if e.code() == ERROR_HANDLE_EOF.to_hresult() => Ok(0),
            Err(e) => Err(from(Call::Read, &e)),
        }
    }
    fn write(&self, file: &File, at: u64, from_: &[u8]) -> Res<()> {
        self.still(Call::Write, &file.pass, true)?;
        let mut done = 0;
        let mut place = OVERLAPPED::default();
        place.Anonymous.Anonymous.Offset = at as u32;
        place.Anonymous.Anonymous.OffsetHigh = (at >> 32) as u32;
        unsafe { WriteFile(file.raw(), Some(from_), Some(&mut done), Some(&mut place)) }
            .map_err(|e| from(Call::Write, &e))?;
        if done as usize == from_.len() {
            Ok(())
        } else {
            Err(Fault::new(Call::Write, ERROR_DISK_FULL.0))
        }
    }
    fn reserve(&self, file: &File, size: u64) -> Res<()> {
        self.still(Call::Reserve, &file.pass, true)?;
        let end = FILE_END_OF_FILE_INFO {
            EndOfFile: size as i64,
        };
        unsafe {
            SetFileInformationByHandle(
                file.raw(),
                FileEndOfFileInfo,
                (&raw const end).cast(),
                size_of::<FILE_END_OF_FILE_INFO>() as u32,
            )
        }
        .map_err(|e| from(Call::Reserve, &e))
    }
    fn flush(&self, file: &File, how: Flush) -> Res<()> {
        windows_core::link!("ntdll.dll" "system" fn NtFlushBuffersFileEx(file: *mut core::ffi::c_void, flags: u32, parameters: *const core::ffi::c_void, size: u32, status: *mut [usize; 2]) -> i32);
        self.still(Call::Flush, &file.pass, true)?;
        match how {
            Flush::Disk => {
                unsafe { FlushFileBuffers(file.raw()) }.map_err(|e| from(Call::Flush, &e))
            }
            Flush::Later => {
                let mut status = [0usize; 2];
                // 2 is FLUSH_FLAGS_NO_SYNC: written out, without waiting for
                // the disk's own memory to be emptied.
                nt(Call::Flush, unsafe {
                    NtFlushBuffersFileEx(file.raw().0, 2, std::ptr::null(), 0, &mut status)
                })
            }
        }
    }
    fn flush_folder(&self, at: &Folder) -> Res<()> {
        self.still(Call::Flush, &at.pass, true)?;
        // Windows' own driver for FAT does nothing at all for a folder, unless
        // it is the root: that one is the whole drive.
        let root = (at.volume.local && !at.volume.lasting_ids())
            .then(|| at.place.components().take(2).collect::<PathBuf>())
            .and_then(|root| self.folder(&root, Will::Change).ok())
            .filter(|root| root.volume.id == at.volume.id);
        let at = root.as_ref().unwrap_or(at);
        match unsafe { FlushFileBuffers(at.raw()) }.map_err(|e| from(Call::Flush, &e)) {
            // Sticks and servers may not know this for a folder. Nothing is
            // promised about names there, and a source waits for the flush of
            // its own file.
            Err(f) if !at.volume.lasting_ids() && matches!(f.code, 1 | 5 | 6 | 50 | 87) => Ok(()),
            r => r,
        }
    }
    fn streams(&self, file: &File) -> Res<Vec<Stream>> {
        self.still(Call::Streams, &file.pass, false)?;
        let mut block = vec![0u64; 512];
        loop {
            let size = (block.len() * 8) as u32;
            match unsafe {
                GetFileInformationByHandleEx(
                    file.raw(),
                    FileStreamInfo,
                    block.as_mut_ptr().cast(),
                    size,
                )
            } {
                Ok(()) => break,
                Err(e) => match from(Call::Streams, &e) {
                    // Nothing at all, as on a folder without any.
                    f if f.code == 38 => return Ok(vec![]),
                    f if matches!(f.code, 122 | 234) && block.len() < 1 << 20 => {
                        block.resize(block.len() * 4, 0)
                    }
                    // The drive does not have them: there is the file itself.
                    f if matches!(f.code, 1 | 50 | 87 | 124) => {
                        let main = Stream {
                            name: "::$DATA".encode_utf16().collect(),
                            size: file.look.stamp.size,
                        };
                        return Ok(if file.look.directory() {
                            vec![]
                        } else {
                            vec![main]
                        });
                    }
                    f => return Err(f),
                },
            }
        }
        let base = block.as_ptr().cast::<u8>();
        let (mut at, mut out) = (0usize, vec![]);
        loop {
            // Safety: Windows filled the block with a chain of records.
            let e = unsafe { base.add(at).cast::<FILE_STREAM_INFO>().read_unaligned() };
            let name = unsafe {
                units(
                    base.add(at + std::mem::offset_of!(FILE_STREAM_INFO, StreamName)),
                    e.StreamNameLength,
                )
            };
            if !name.is_empty() {
                out.push(Stream {
                    name,
                    size: e.StreamSize as u64,
                });
            }
            if e.NextEntryOffset == 0 {
                return Ok(out);
            }
            at += e.NextEntryOffset as usize;
        }
    }
    fn copy(&self, (a, an): (&Folder, &Name), (b, bn): (&Folder, &Name), told: Told) -> Res<()> {
        /// Asked after every piece.
        struct Asked<'a> {
            /// Whether the drives may still be touched.
            still: &'a dyn Fn() -> bool,
            told: Told<'a>,
            refused: Cell<bool>,
            /// Which of the two could not even be opened. For all that comes
            /// after that Windows says that it was writing, also when it could
            /// not read, so then nobody knows. Measured.
            failed: Cell<Call>,
        }
        unsafe extern "system" fn step(
            message: *const COPYFILE2_MESSAGE,
            context: *const core::ffi::c_void,
        ) -> COPYFILE2_MESSAGE_ACTION {
            let m = &*message;
            let asked = &*context.cast::<Asked>();
            let done = match m.Type {
                COPYFILE2_CALLBACK_CHUNK_FINISHED => m.Info.ChunkFinished.uliTotalBytesTransferred,
                COPYFILE2_CALLBACK_CHUNK_STARTED => return COPYFILE2_PROGRESS_CONTINUE,
                COPYFILE2_CALLBACK_STREAM_STARTED => 0,
                COPYFILE2_CALLBACK_ERROR => {
                    asked.failed.set(match m.Info.Error.CopyPhase {
                        COPYFILE2_PHASE_PREPARE_SOURCE => Call::Read,
                        COPYFILE2_PHASE_PREPARE_DEST => Call::Write,
                        _ => Call::Copy,
                    });
                    return COPYFILE2_PROGRESS_CONTINUE;
                }
                _ => return COPYFILE2_PROGRESS_CONTINUE,
            };
            // Told in any case: there is a file by now.
            let goes_on = (asked.told)(done);
            if !(asked.still)() {
                // To remove what is written would be a change of the drive like
                // any other, so half of it stays. Only a pause leaves it there:
                // after "stop" Windows removes it, whatever is written about
                // that. Measured.
                asked.refused.set(true);
                COPYFILE2_PROGRESS_PAUSE
            } else if goes_on {
                COPYFILE2_PROGRESS_CONTINUE
            } else {
                COPYFILE2_PROGRESS_CANCEL
            }
        }
        let still = || {
            let from = self.still(Call::Copy, &a.pass, false);
            from.and_then(|()| self.still(Call::Copy, &b.pass, true))
        };
        still()?;
        let asked = Asked {
            still: &|| still().is_ok(),
            told,
            refused: Cell::new(false),
            failed: Cell::new(Call::Copy),
        };
        let path = |f: &Folder, n: &Name| HSTRING::from(f.place.join(n.os()).as_os_str());
        with_flags(|flags| {
            let with = COPYFILE2_EXTENDED_PARAMETERS {
                dwSize: size_of::<COPYFILE2_EXTENDED_PARAMETERS>() as u32,
                dwCopyFlags: flags,
                pProgressRoutine: Some(step),
                pvCallbackContext: (&raw const asked).cast_mut().cast(),
                ..Default::default()
            };
            let r = unsafe { CopyFile2(&path(a, an), &path(b, bn), Some(&with)) };
            r.map_err(|e| match asked.refused.get() {
                true => Fault::new(Call::Copy, REFUSED),
                false => from(asked.failed.get(), &e),
            })
        })
    }
    fn make_folder(&self, at: &Folder, name: &Name) -> Res<()> {
        self.still(Call::MakeFolder, &at.pass, true)?;
        let path = HSTRING::from(at.place.join(name.os()).as_os_str());
        unsafe { CreateDirectoryW(&path, None) }.map_err(|e| from(Call::MakeFolder, &e))
    }
    fn link_data(&self, link: &File) -> Res<Vec<u8>> {
        self.still(Call::LinkData, &link.pass, false)?;
        let mut data = vec![0u8; 16 * 1024];
        let mut size = 0;
        unsafe {
            DeviceIoControl(
                link.raw(),
                FSCTL_GET_REPARSE_POINT,
                None,
                0,
                Some(data.as_mut_ptr().cast()),
                data.len() as u32,
                Some(&mut size),
                None,
            )
        }
        .map_err(|e| from(Call::LinkData, &e))?;
        data.truncate(size as usize);
        Ok(data)
    }
    fn make_link(&self, at: &Folder, name: &Name, directory: bool, data: &[u8]) -> Res<()> {
        self.still(Call::MakeLink, &at.pass, true)?;
        let path = at.place.join(name.os());
        let symbolic = data.starts_with(&0xa000_000cu32.to_le_bytes());
        if symbolic {
            // Windows lets a developer make one only through this call.
            let target = crate::links::target(data)
                .ok_or(Fault::new(Call::MakeLink, ERROR_INVALID_REPARSE_DATA.0))?;
            let flags = SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE
                | SYMBOLIC_LINK_FLAGS(u32::from(directory));
            let (path, target) = (HSTRING::from(path.as_os_str()), HSTRING::from_wide(&target));
            return if unsafe { CreateSymbolicLinkW(&path, &target, flags) } {
                Ok(())
            } else {
                Err(from(Call::MakeLink, &windows::core::Error::from_thread()))
            };
        }
        if directory {
            unsafe { CreateDirectoryW(&HSTRING::from(path.as_os_str()), None) }
                .map_err(|e| from(Call::MakeLink, &e))?;
        }
        let access = GENERIC_READ.0 | GENERIC_WRITE.0 | DELETE.0;
        let handle = self.raw_open(
            Call::MakeLink,
            &path,
            access,
            FILE_SHARE_READ,
            !directory,
            FILE_FLAG_OPEN_REPARSE_POINT,
        )?;
        let file = File {
            look: Look::default(),
            at: path,
            handle,
            // To the end of this one step.
            pass: None,
        };
        unsafe {
            DeviceIoControl(
                file.raw(),
                FSCTL_SET_REPARSE_POINT,
                Some(data.as_ptr().cast()),
                data.len() as u32,
                None,
                0,
                None,
                None,
            )
        }
        .map_err(|e| {
            // What was made for it is empty and ours.
            let _ = self.remove(file, None);
            from(Call::MakeLink, &e)
        })
    }
    fn dress(&self, file: &File, dress: Dress) -> Res<()> {
        self.still(Call::Dress, &file.pass, true)?;
        let info = FILE_BASIC_INFO {
            CreationTime: dress.created.unwrap_or(0) as i64,
            LastWriteTime: dress.written.unwrap_or(0) as i64,
            FileAttributes: dress.attrs.map_or(0, |a| {
                if a & KEPT == 0 {
                    FILE_ATTRIBUTE_NORMAL.0
                } else {
                    a & KEPT
                }
            }),
            ..Default::default()
        };
        unsafe {
            SetFileInformationByHandle(
                file.raw(),
                FileBasicInfo,
                (&raw const info).cast(),
                size_of::<FILE_BASIC_INFO>() as u32,
            )
        }
        .map_err(|e| from(Call::Dress, &e))
    }
    fn rename(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        self.still(Call::Rename, &file.pass, true)?;
        self.still(Call::Rename, &to.pass, true)?;
        rename_to(file, &to.place.join(name.os()), None)
    }
    fn swap(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        self.still(Call::Swap, &to.pass, true)?;
        // Replace what is there, whoever still has the old one open.
        rename_to(file, &to.place.join(name.os()), Some(1 | 2))
    }
    fn remove(&self, file: File, known: Option<&[Stream]>) -> Res<()> {
        self.still(Call::Remove, &file.pass, true)?;
        // From here on it is one step, that is done or is taken back.
        let file = File { pass: None, ..file };
        let flags = [
            FILE_DISPOSITION_FLAG_DELETE,
            FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
            FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        ];
        let set = |flags| {
            let full = FILE_DISPOSITION_INFO_EX { Flags: flags };
            unsafe {
                SetFileInformationByHandle(
                    file.raw(),
                    FileDispositionInfoEx,
                    (&raw const full).cast(),
                    size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
                )
            }
            .map_err(|e| from(Call::Remove, &e))
        };
        // It is marked, and goes when the handle is closed. Until then nobody
        // can open it any more, so what it has now is all it will ever have.
        let known_all = || match known {
            Some(known) => self
                .streams(&file)
                .and_then(|now| same_streams(&now, known).then_some(()).ok_or(CHANGED_NOW)),
            None => Ok(()),
        };
        let all = FILE_DISPOSITION_INFO_EX_FLAGS(flags.iter().fold(0, |all, f| all | f.0));
        let fault = match set(all) {
            Ok(()) => {
                return known_all()
                    .or_else(|f| set(FILE_DISPOSITION_FLAG_DO_NOT_DELETE).and(Err(f)))
            }
            Err(fault) => fault,
        };
        if !matches!(fault.code, 1 | 50 | 87 | 124) {
            return Err(fault);
        }
        // An older kind of drive. Those that have streams know the way above.
        known_all()?;
        let marks = |attrs| {
            self.dress(
                &file,
                Dress {
                    attrs: Some(attrs),
                    written: None,
                    created: None,
                },
            )
        };
        if file.look.read_only() {
            marks(file.look.attrs & !READ_ONLY)?;
        }
        let old = FILE_DISPOSITION_INFO { DeleteFile: true };
        unsafe {
            SetFileInformationByHandle(
                file.raw(),
                FileDispositionInfo,
                (&raw const old).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        }
        .map_err(|e| {
            // It stays, so it stays as it was.
            if file.look.read_only() {
                let _ = marks(file.look.attrs);
            }
            from(Call::Remove, &e)
        })
    }
    fn by_id(&self, near: &Folder, id: u128) -> Res<Option<Found>> {
        if id == 0 {
            return Ok(None);
        }
        self.still(Call::ById, &near.pass, false)?;
        let mut which: FILE_ID_DESCRIPTOR = unsafe { zeroed() };
        which.dwSize = size_of::<FILE_ID_DESCRIPTOR>() as u32;
        which.Type = ExtendedFileIdType;
        which.Anonymous.ExtendedFileId = FILE_ID_128 {
            Identifier: id.to_le_bytes(),
        };
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
        let handle = match unsafe {
            OpenFileById(
                near.raw(),
                &which,
                FILE_READ_ATTRIBUTES.0,
                share,
                None,
                flags,
            )
        } {
            Ok(h) => unsafe { OwnedHandle::from_raw_handle(h.0) },
            Err(e) => {
                let fault = from(Call::ById, &e);
                // NTFS says "invalid parameter" for an ID nobody has.
                return if matches!(fault.code, 2 | 3 | 87) {
                    Ok(None)
                } else {
                    Err(fault)
                };
            }
        };
        let raw = HANDLE(handle.as_raw_handle());
        let Some(mut place) = resolved(raw, VOLUME_NAME_GUID) else {
            return Ok(None);
        };
        let look = look_at(raw, &near.volume, Call::ById)?;
        if look.links > 1 && !bin::item(&place) {
            // One file under several names: the one in the bin is meant.
            if let Some(other) = link_names(&place).into_iter().find(|p| bin::item(p)) {
                place = other
            }
        }
        let bin = bin::item(&place);
        let seen = if bin {
            self.guard.bin(&place)
        } else {
            self.guard
                .after(&place, &place, &near.volume.id, Will::Read)
        };
        let at = Binned {
            stamp: look.stamp,
            place,
        };
        match seen {
            Ok(()) => Ok(Some(Found { at, bin })),
            // It came into the list since its folder was opened. "Nobody has
            // it" would be told as a file that is lost.
            Err(No::Drive) => Err(Fault::new(Call::ById, REFUSED)),
            Err(_) => Ok(None),
        }
    }
    fn never(&self, drives: Vec<VolumeId>) {
        // Those that go by their letter are in Sable's own list alone. This is
        // said when that has changed, and a job that waited for it goes on now.
        platform_win::apart::look_again();
        self.guard.set_never(drives)
    }
    fn may_link(&self) -> bool {
        use windows::Win32::System::Registry::*;
        let (mut on, mut size) = (0u32, 4u32);
        let key = windows::core::w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock");
        let name = windows::core::w!("AllowDevelopmentWithoutDevLicense");
        let read = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key,
                name,
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut on).cast()),
                Some(&mut size),
            )
        };
        read.is_ok() && on != 0
    }
    fn turn(&self, may: May) -> Option<Box<dyn Any>> {
        // The same thread can take it again, as `shell` does for each order.
        let turn = Turn::take(|| may(true))?;
        may(false).then(|| Box::new(turn) as Box<dyn Any>)
    }
    fn shell(
        &self,
        orders: &[Order],
        asking: bool,
        told: ToldOfAll,
        may: May,
    ) -> Vec<Res<Arrived>> {
        let refuse = |o: &Order| match o {
            Order::Restore { bin, .. } => self.guard.bin(bin).is_err(),
            _ => false,
        };
        let still = self.still_all(orders);
        if orders.iter().any(refuse) || !still() {
            return orders
                .iter()
                .map(|_| Err(Fault::new(Call::Shell, REFUSED)))
                .collect();
        }
        self.shell.run(
            orders,
            asking,
            told,
            may,
            still,
            &|at: &Folder, path: &Path| {
                // What the bin's own report says is there, by handle.
                let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
                let path = verbatim(path)?;
                let handle = self
                    .raw_open(
                        Call::Shell,
                        &path,
                        FILE_READ_ATTRIBUTES.0,
                        share,
                        false,
                        FILE_FLAG_OPEN_REPARSE_POINT,
                    )
                    .ok()?;
                let raw = HANDLE(handle.as_raw_handle());
                let place = resolved(raw, VOLUME_NAME_GUID)?;
                let stamp = look_at(raw, &at.volume, Call::Shell).ok()?.stamp;
                // Windows shows one of its names. The one it told of is meant.
                let place = if bin::item(&place) {
                    place
                } else {
                    at.place
                        .components()
                        .take(2)
                        .chain(path.components().skip(2))
                        .collect()
                };
                Some(Binned { stamp, place })
            },
        )
    }
    fn space(&self, at: &Folder) -> Res<u64> {
        self.still(Call::Space, &at.pass, false)?;
        let mut free = 0;
        let path = HSTRING::from(at.place.join("").as_os_str());
        unsafe { GetDiskFreeSpaceExW(&path, Some(&mut free), None, None) }
            .map_err(|e| from(Call::Space, &e))?;
        Ok(free)
    }
    fn bin(&self, at: &Folder) -> Res<BinRoom> {
        self.still(Call::Bin, &at.pass, false)?;
        Ok(match letter(&at.dos) {
            Some(root) => bin::room(Path::new(&root), &at.volume),
            None => BinRoom { on: false, free: 0 },
        })
    }
    fn bins(&self, drive: Option<&Path>) -> Vec<PathBuf> {
        let Some(user) = platform_win::pipe::user_id() else {
            return vec![];
        };
        let roots = match drive {
            Some(path) => letter(path).into_iter().map(PathBuf::from).collect(),
            None => platform_win::recycle::roots(),
        };
        let bin = |root: PathBuf| root.join("$Recycle.Bin").join(&user);
        roots.into_iter().map(bin).collect()
    }
    fn holders(&self, at: &Folder, name: &Name) -> Vec<Holder> {
        let path = HSTRING::from(plain(&at.dos.join(name.os())).as_os_str());
        let (mut session, mut key) = (0u32, [0u16; 64]);
        let mut out = vec![];
        if self.still(Call::Open, &at.pass, false).is_err() {
            return out;
        }
        unsafe {
            if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())).is_err() {
                return out;
            }
            if RmRegisterResources(session, Some(&[PCWSTR(path.as_ptr())]), None, None).is_ok() {
                let mut list = vec![RM_PROCESS_INFO::default(); 16];
                let (mut need, mut have, mut why) = (0, list.len() as u32, 0);
                if RmGetList(
                    session,
                    &mut need,
                    &mut have,
                    Some(list.as_mut_ptr()),
                    &mut why,
                )
                .is_ok()
                {
                    for p in &list[..have as usize] {
                        let text = String::from_utf16_lossy(&p.strAppName);
                        out.push(Holder {
                            process: p.Process.dwProcessId,
                            name: text.split('\0').next().unwrap_or_default().into(),
                        });
                    }
                }
            }
            let _ = RmEndSession(session);
        }
        out
    }
    fn wait(&self, ms: u32) {
        std::thread::sleep(std::time::Duration::from_millis(ms.into()))
    }
    fn now(&self) -> u64 {
        time(unsafe { GetSystemTimePreciseAsFileTime() })
    }
    fn random(&self) -> u128 {
        let mut out = [0u8; 16];
        let ok = unsafe { BCryptGenRandom(None, &mut out, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        assert!(ok.is_ok(), "Windows has no random numbers");
        u128::from_le_bytes(out)
    }
    fn threads(&self) -> usize {
        4
    }
}
/// Safety: `at` starts a run of `bytes` bytes that Windows wrote.
unsafe fn units(at: *const u8, bytes: u32) -> Vec<u16> {
    (0..bytes as usize / 2)
        .map(|i| at.cast::<u16>().add(i).read_unaligned())
        .collect()
}
fn listed(
    at: &Folder,
    id: u128,
    attrs: u32,
    tag: u32,
    size: i64,
    written: i64,
    created: i64,
) -> Look {
    let dir = attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    Look {
        stamp: Stamp {
            volume: at.volume.id,
            id: if at.volume.lasting_ids() { id } else { 0 },
            size: if dir { 0 } else { size as u64 },
            written: if dir { 0 } else { written as u64 },
            hash: None,
        },
        attrs,
        tag,
        links: 0,
        created: created as u64,
        written: written as u64,
        room: size as u64,
    }
}
/// Every name of a file that has several, as places on its volume.
fn link_names(place: &Path) -> Vec<PathBuf> {
    let root: PathBuf = place.components().take(1).collect();
    let mut out = vec![];
    let mut text = vec![0u16; 1024];
    let mut n = text.len() as u32;
    let start = HSTRING::from(place.as_os_str());
    unsafe {
        let Ok(find) = FindFirstFileNameW(&start, 0, &mut n, PWSTR(text.as_mut_ptr())) else {
            return out;
        };
        loop {
            let end = text.iter().position(|c| *c == 0).unwrap_or(0);
            let mut full = root.clone().into_os_string();
            full.push(OsString::from_wide(&text[..end]));
            out.push(full.into());
            n = text.len() as u32;
            if FindNextFileNameW(find, &mut n, PWSTR(text.as_mut_ptr())).is_err() {
                break;
            }
        }
        let _ = FindClose(find);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::Room;

    /// The drive of the room stands for a reader: another card is in it, and
    /// the last one is still remembered. `None` is what a stick says about its
    /// long serial number.
    #[test]
    fn another_card_in_the_same_reader() {
        let room = Room::new("card");
        let sys = Real::new(Guard::only(room.path()).unwrap());
        let at = sys.folder(room.path(), Will::Read).unwrap();
        let ask = |serial| {
            sys.volume_with(at.raw(), &at.place, &at.dos, serial)
                .unwrap()
        };
        let long = at.volume.id.serial;
        assert_eq!(ask(Some(long)).id, at.volume.id);
        let now = ask(None);
        assert_eq!(now.id.serial, long & 0xffff_ffff, "the short one");
        for v in sys.volumes.lock().unwrap().values_mut() {
            let mut last = (**v).clone();
            last.id.serial = 7;
            *v = Arc::new(last)
        }
        assert_eq!(ask(None).id, now.id);
        // Asked twice, it is the one that is remembered.
        assert!(Arc::ptr_eq(&ask(None), &ask(None)));
    }
    #[test]
    fn a_drive_that_is_mounted_in_a_folder_has_no_letter() {
        let has = |place: &str, dos: &str| has_letter(Path::new(place), Path::new(dos));
        let drive = r"\\?\Volume{0a}\";
        assert!(has(&format!(r"{drive}x\y"), r"\\?\C:\x\y") && has(drive, r"\\?\C:\"));
        for (rest, dos) in [
            ("x", r"\\?\C:\mnt\x"),
            ("", r"\\?\C:\mnt"),
            (r"x\y", r"\\?\UNC\server\share\x\y"),
            ("x", drive),
        ] {
            assert!(!has(&format!("{drive}{rest}"), dos), "{dos}")
        }
    }
}
