use crate::preferences::{Preferences, SearchScopePreset};
use std::{
    collections::VecDeque,
    ffi::{c_void, OsStr, OsString},
    fs,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
    },
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::{GetLastError, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, HANDLE},
        Storage::FileSystem::*,
    },
};
#[path = "everything.rs"]
mod everything;
pub use everything::running;

mod nt {
    use super::*;

    pub const STATUS_SUCCESS: i32 = 0;
    const FILE_LIST_DIRECTORY_ACCESS: u32 = 0x0000_0001;
    const SYNCHRONIZE_ACCESS: u32 = 0x0010_0000;
    const FILE_SHARE_ALL: u32 = FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0;
    const FILE_DIRECTORY_FILE: u32 = 0x0000_0001;
    const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x0000_0020;
    const FILE_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const OBJ_CASE_INSENSITIVE: u32 = 0x0000_0040;
    const FILE_DIRECTORY_INFORMATION_CLASS: u32 = 1;

    #[repr(C)]
    pub struct UnicodeString {
        pub length: u16,
        pub maximum_length: u16,
        pub buffer: *const u16,
    }

    #[repr(C)]
    pub struct ObjectAttributes {
        pub length: u32,
        pub root_directory: HANDLE,
        pub object_name: *const UnicodeString,
        pub attributes: u32,
        pub security_descriptor: *const c_void,
        pub security_quality_of_service: *const c_void,
    }

    #[repr(C)]
    pub struct IoStatusBlock {
        pub status: isize,
        pub information: usize,
    }

    #[repr(C)]
    pub struct FileDirectoryInformation {
        pub next_entry_offset: u32,
        pub file_index: u32,
        pub creation_time: i64,
        pub last_access_time: i64,
        pub last_write_time: i64,
        pub change_time: i64,
        pub end_of_file: i64,
        pub allocation_size: i64,
        pub file_attributes: u32,
        pub file_name_length: u32,
        // The variable-length UTF-16 name follows this fixed header.
    }

    const DIR_INFO_HEADER: usize = std::mem::size_of::<FileDirectoryInformation>();
    const _: () = assert!(DIR_INFO_HEADER == 64);

    /// Even the last record can end on a two-byte boundary. Borrow only the
    /// fixed header, and take each name from the actual backing buffer.
    pub fn records(
        data: &[u64],
        returned: usize,
    ) -> impl Iterator<Item = (&FileDirectoryInformation, &[u16])> {
        let mut pos = 0;
        let end = returned.min(std::mem::size_of_val(data));
        std::iter::from_fn(move || {
            let remaining = end.checked_sub(pos)?;
            if remaining < DIR_INFO_HEADER {
                return None;
            }
            // SAFETY: the buffer starts aligned, every advance is checked below,
            // all 64 bytes are in bounds, and the header has integer fields only.
            let ptr = data.as_ptr().wrapping_add(pos / 8);
            let header = unsafe { &*ptr.cast::<FileDirectoryInformation>() };
            let next = header.next_entry_offset as usize;
            let len = header.file_name_length as usize;
            let record = if next == 0 { remaining } else { next };
            if !next.is_multiple_of(8)
                || record > remaining
                || len < 2
                || !len.is_multiple_of(2)
                || len > record.checked_sub(DIR_INFO_HEADER)?
            {
                return None;
            }
            // SAFETY: record covers the whole name, which starts aligned after
            // the header. The data is initialized even between NT entries.
            let name = unsafe {
                std::slice::from_raw_parts(ptr.add(DIR_INFO_HEADER / 8).cast::<u16>(), len / 2)
            };
            pos += record;
            Some((header, name))
        })
    }
    #[test]
    fn short_last_name_and_bad_offsets() {
        let mut words = [0u64; 9];
        words[7] = 2 << 32;
        words[8] = 65;
        assert_eq!(records(&words, 66).next().unwrap().1, &[65]);
        assert_eq!(records(&words, 65).count(), 0);
        for off in [4, 64, 65, 128] {
            words[0] = off;
            assert_eq!(records(&words, 66).count(), 0);
        }
    }

    windows_core::link!(
        "ntdll.dll" "system" fn NtOpenFile(
            file_handle: *mut HANDLE,
            desired_access: u32,
            object_attributes: *const ObjectAttributes,
            io_status_block: *mut IoStatusBlock,
            share_access: u32,
            open_options: u32
        ) -> i32
    );
    windows_core::link!(
        "ntdll.dll" "system" fn NtQueryDirectoryFile(
            file_handle: HANDLE,
            event: HANDLE,
            apc_routine: *const c_void,
            apc_context: *const c_void,
            io_status_block: *mut IoStatusBlock,
            file_information: *mut c_void,
            length: u32,
            file_information_class: u32,
            return_single_entry: u8,
            file_name: *const UnicodeString,
            restart_scan: u8
        ) -> i32
    );
    windows_core::link!(
        "ntdll.dll" "system" fn NtClose(handle: HANDLE) -> i32
    );

    pub struct DirHandle(HANDLE);
    // Read-only kernel directory handles are process-global; after enumeration
    // completes on one thread, sharing a handle solely as RootDirectory for
    // relative NtOpenFile calls is thread-safe in the Windows kernel.
    unsafe impl Send for DirHandle {}
    unsafe impl Sync for DirHandle {}
    impl Drop for DirHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() && !self.0 .0.is_null() {
                unsafe {
                    let _ = NtClose(self.0);
                }
            }
        }
    }

    pub fn encode_nt_path(path: &Path, out: &mut Vec<u16>) -> bool {
        out.clear();
        let mut comps = path.components();
        let Some(Component::Prefix(prefix)) = comps.next() else {
            return false;
        };
        let Prefix::Disk(drive) = prefix.kind() else {
            return false;
        };
        if !matches!(comps.next(), Some(Component::RootDir)) {
            return false;
        }
        out.extend_from_slice(&[
            b'\\' as u16,
            b'?' as u16,
            b'?' as u16,
            b'\\' as u16,
            drive as u16,
            b':' as u16,
            b'\\' as u16,
        ]);
        for comp in comps {
            match comp {
                Component::Normal(seg) => {
                    if out.last().copied() != Some(b'\\' as u16) {
                        out.push(b'\\' as u16);
                    }
                    out.extend(seg.encode_wide());
                }
                Component::CurDir => {}
                _ => return false,
            }
        }
        out.len() <= 32767
    }

    pub fn open_dir_full(path: &Path, scratch: &mut Vec<u16>) -> Option<DirHandle> {
        if !encode_nt_path(path, scratch) {
            return None;
        }
        open_dir_raw(HANDLE::default(), scratch, OBJ_CASE_INSENSITIVE)
    }

    pub fn open_dir_relative(parent: &DirHandle, name_u16: &[u16]) -> Option<DirHandle> {
        if name_u16.is_empty() || name_u16.len() > 32767 {
            return None;
        }
        // Child names come verbatim from NtQueryDirectoryFile, so exact-case
        // lookup avoids redundant kernel case folding while staying exact on
        // case-sensitive directories too.
        open_dir_raw(parent.0, name_u16, 0)
    }

    fn open_dir_raw(root_directory: HANDLE, name: &[u16], attributes: u32) -> Option<DirHandle> {
        let byte_len = u16::try_from(name.len().checked_mul(2)?).ok()?;
        let us = UnicodeString {
            length: byte_len,
            maximum_length: byte_len,
            buffer: name.as_ptr(),
        };
        let oa = ObjectAttributes {
            length: std::mem::size_of::<ObjectAttributes>() as u32,
            root_directory,
            object_name: &us,
            attributes,
            security_descriptor: std::ptr::null(),
            security_quality_of_service: std::ptr::null(),
        };
        let mut iosb = IoStatusBlock {
            status: 0,
            information: 0,
        };
        let mut handle = HANDLE::default();
        let status = unsafe {
            NtOpenFile(
                &mut handle,
                FILE_LIST_DIRECTORY_ACCESS | SYNCHRONIZE_ACCESS,
                &oa,
                &mut iosb,
                FILE_SHARE_ALL,
                FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_REPARSE_POINT,
            )
        };
        if status == STATUS_SUCCESS && !handle.is_invalid() && !handle.0.is_null() {
            Some(DirHandle(handle))
        } else {
            None
        }
    }

    pub fn query_dir(handle: &DirHandle, buf: &mut [u64]) -> Option<usize> {
        let mut iosb = IoStatusBlock {
            status: 0,
            information: 0,
        };
        let buf_bytes = std::mem::size_of_val(buf);
        let status = unsafe {
            NtQueryDirectoryFile(
                handle.0,
                HANDLE::default(),
                std::ptr::null(),
                std::ptr::null(),
                &mut iosb,
                buf.as_mut_ptr().cast(),
                buf_bytes as u32,
                FILE_DIRECTORY_INFORMATION_CLASS,
                0,
                std::ptr::null(),
                0,
            )
        };
        if status == STATUS_SUCCESS && iosb.information > 0 {
            Some(iosb.information.min(buf_bytes))
        } else {
            None
        }
    }
}

/// A whole path on a drive with a letter, with no step back up in it.
pub fn whole(path: &Path) -> bool {
    matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        && path.is_absolute()
        && !path.components().any(|p| p == Component::ParentDir)
}
/// The same, on a drive that Sable does not leave alone.
pub fn allowed(path: &Path) -> bool {
    whole(path) && !crate::apart::holds(path)
}

fn check_local_prefix(wide: &mut WideBuf) -> bool {
    let attrs = wide.with_pcwstr(|p| unsafe { GetFileAttributesW(p) });
    if attrs != INVALID_FILE_ATTRIBUTES {
        return (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) == 0;
    }
    let err = unsafe { GetLastError() };
    if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        return false;
    }
    let p = PathBuf::from(OsString::from_wide(wide.without_verbatim()));
    fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
}

struct WideBuf {
    stack: [u16; 320],
    heap: Vec<u16>,
    len: usize,
}
impl WideBuf {
    fn new_verbatim() -> Self {
        let mut b = Self {
            stack: [0; 320],
            heap: Vec::new(),
            len: 0,
        };
        b.push_slice(&[b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16]);
        b
    }
    #[inline]
    fn push(&mut self, u: u16) {
        if self.heap.is_empty() {
            if self.len + 1 < self.stack.len() {
                self.stack[self.len] = u;
                self.len += 1;
                return;
            }
            self.heap.reserve(self.len + 128);
            self.heap.extend_from_slice(&self.stack[..self.len]);
        }
        self.heap.push(u);
        self.len += 1;
    }
    #[inline]
    fn push_slice(&mut self, s: &[u16]) {
        for &u in s {
            self.push(u);
        }
    }
    #[inline]
    fn last(&self) -> Option<u16> {
        if self.len == 0 {
            None
        } else if self.heap.is_empty() {
            Some(self.stack[self.len - 1])
        } else {
            self.heap.last().copied()
        }
    }
    #[inline]
    fn with_pcwstr<R>(&mut self, f: impl FnOnce(PCWSTR) -> R) -> R {
        if self.heap.is_empty() {
            self.stack[self.len] = 0;
            f(PCWSTR(self.stack.as_ptr()))
        } else {
            self.heap.push(0);
            let r = f(PCWSTR(self.heap.as_ptr()));
            self.heap.pop();
            r
        }
    }
    fn without_verbatim(&self) -> &[u16] {
        let full = if self.heap.is_empty() {
            &self.stack[..self.len]
        } else {
            &self.heap[..self.len]
        };
        full.get(4..).unwrap_or(full)
    }
}

pub fn local(path: &Path) -> bool {
    allowed(path) && direct(path)
}
/// Whether a whole path is there, and no part of it is a link.
pub fn direct(path: &Path) -> bool {
    let mut wide = WideBuf::new_verbatim();
    let mut comps = path.components();
    let Some(Component::Prefix(prefix)) = comps.next() else {
        return false;
    };
    let Prefix::Disk(drive) = prefix.kind() else {
        return false;
    };
    if !matches!(comps.next(), Some(Component::RootDir)) {
        return false;
    }
    wide.push_slice(&[drive as u16, b':' as u16, b'\\' as u16]);
    if !check_local_prefix(&mut wide) {
        return false;
    }
    for comp in comps {
        match comp {
            Component::Normal(seg) => {
                if wide.last() != Some(b'\\' as u16) {
                    wide.push(b'\\' as u16);
                }
                for u in seg.encode_wide() {
                    wide.push(u);
                }
                if !check_local_prefix(&mut wide) {
                    return false;
                }
            }
            Component::CurDir => {}
            _ => return false,
        }
    }
    true
}

#[inline]
fn filetime_to_unix_ms(ft: i64) -> Option<u64> {
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    u64::try_from(ft)
        .ok()?
        .checked_sub(EPOCH_DIFF_100NS)
        .map(|ticks| ticks / 10_000)
}

fn stat_local_file(path: &Path) -> Option<(u64, Option<u64>)> {
    let mut wide = WideBuf::new_verbatim();
    let mut comps = path.components();
    let Component::Prefix(prefix) = comps.next()? else {
        return None;
    };
    let Prefix::Disk(drive) = prefix.kind() else {
        return None;
    };
    if !matches!(comps.next(), Some(Component::RootDir)) {
        return None;
    }
    wide.push_slice(&[drive as u16, b':' as u16, b'\\' as u16]);
    for comp in comps {
        match comp {
            Component::Normal(seg) => {
                if wide.last() != Some(b'\\' as u16) {
                    wide.push(b'\\' as u16);
                }
                for u in seg.encode_wide() {
                    wide.push(u);
                }
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    let ok = wide.with_pcwstr(|p| unsafe {
        GetFileAttributesExW(p, GetFileExInfoStandard, (&raw mut data).cast())
    });
    if ok.is_ok() {
        if data.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY.0 | FILE_ATTRIBUTE_REPARSE_POINT.0)
            != 0
        {
            return None;
        }
        let bytes = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
        let ft = ((data.ftLastWriteTime.dwHighDateTime as i64) << 32)
            | (data.ftLastWriteTime.dwLowDateTime as u64 as i64);
        return Some((bytes, filetime_to_unix_ms(ft)));
    }
    let err = unsafe { GetLastError() };
    if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return None;
    }
    Some((
        meta.len(),
        meta.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|t| t.as_millis() as u64),
    ))
}
pub fn drives() -> Vec<PathBuf> {
    let bits = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|&b| bits & (1 << (b - b'A')) != 0 && !crate::apart::is(b.into()))
        .map(|b| PathBuf::from(format!("{}:\\", b as char)))
        .filter(|p| unsafe { GetDriveTypeW(&HSTRING::from(p.as_os_str())) == 3 })
        .collect()
}
/// Whether a path is the root of an allowed drive, written `X:\`. The one
/// form a per-drive shell call is ever given: never empty, and never a drive
/// that is left alone.
pub fn drive_root(path: &Path) -> bool {
    allowed(path) && path.parent().is_none() && path.as_os_str().len() == 3
}
/// Free and total bytes of one drive.
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pub root: PathBuf,
    pub free: u64,
    pub total: u64,
}
impl Space {
    /// The drive letter with its colon, such as `C:`.
    pub fn label(&self) -> String {
        self.root.to_string_lossy().trim_end_matches('\\').into()
    }
    pub fn used(&self) -> f32 {
        if self.total == 0 {
            return 0.;
        }
        (1. - self.free as f64 / self.total as f64).clamp(0., 1.) as f32
    }
}
/// A size as people read it: `412 GB`, `1.8 TB`.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1
    }
    if value >= 100. || unit == 0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
/// The space of one allowed drive root. Anything else is not asked about.
pub fn space_of(root: &Path) -> Option<Space> {
    if !drive_root(root) {
        return None;
    }
    let (mut free, mut total) = (0u64, 0u64);
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(root.as_os_str()),
            None,
            Some(&mut total),
            Some(&mut free),
        )
        .ok()?
    }
    Some(Space {
        root: root.into(),
        free,
        total,
    })
}
/// Free space of every allowed fixed drive. One read each, on request.
pub fn space() -> Vec<Space> {
    drives().iter().filter_map(|d| space_of(d)).collect()
}
#[test]
fn space_skips_the_excluded_drive() {
    for root in [
        r"D:\",
        r"d:\",
        r"D:",
        "",
        r"C:",
        r"C:\Users",
        r"\\?\D:\",
        r"\\server\share\",
    ] {
        assert!(!drive_root(Path::new(root)), "{root}");
        assert_eq!(space_of(Path::new(root)), None, "{root}")
    }
    assert!(drive_root(Path::new(r"C:\")));
    let all = space();
    assert!(!all.is_empty());
    for s in &all {
        assert!(drive_root(&s.root) && !s.label().eq_ignore_ascii_case("D:"));
        assert!(s.total > 0 && s.free <= s.total && (0. ..=1.).contains(&s.used()));
    }
    assert!(drives().iter().all(|d| drive_root(d)));
    assert_eq!(size(0), "0 B");
    assert_eq!(size(1536), "1.5 KB");
    assert_eq!(size(412 * 1024 * 1024 * 1024), "412 GB");
    assert_eq!(size(1932735283200), "1.8 TB");
}
pub fn folders() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|p| p.starts_with(r"C:\Users") && p.components().count() == 4)
    else {
        return vec![];
    };
    [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Projects",
        "Music",
        "Videos",
    ]
    .map(|s| home.join(s))
    .into()
}
pub fn roots(p: &Preferences) -> Vec<PathBuf> {
    use SearchScopePreset::*;
    match p.search_scope {
        Quick => folders().into_iter().take(3).collect(),
        Standard => folders(),
        Deep => p
            .search_roots
            .iter()
            .filter(|r| allowed(r))
            .cloned()
            .collect(),
    }
}
#[derive(Debug, Clone)]
pub struct Match {
    pub path: PathBuf,
    pub breadcrumb: String,
    pub bytes: u64,
    pub modified_ms: Option<u64>,
}
fn excluded(p: &Preferences, path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| p.excluded_dirs.iter().any(|d| name.eq_ignore_ascii_case(d)))
}
fn breadcrumb_for_dir(root: &Path, dir: &Path) -> String {
    let base = root.parent().unwrap_or(root);
    let mut out = String::new();
    for seg in dir.strip_prefix(base).unwrap_or(dir).iter() {
        if !out.is_empty() {
            out.push_str("  ›  ");
        }
        out.push_str(&seg.to_string_lossy());
    }
    if out.is_empty() {
        root.display().to_string()
    } else {
        out
    }
}

// Keep the index in the file worker only. A new query reuses completed
// directories, even if its predecessor was interrupted or reached the hit cap.
pub const HIT_LIMIT: usize = 128;
const CACHE_BYTES: usize = 96 * 1024 * 1024;
pub const CACHE_TTL: Duration = Duration::from_secs(60);
/// The aligned buffer of each worker, 48 KiB. From 64 KiB on Windows takes
/// twice as long over a large folder: 25 ms against 13 ms for 39,000 names,
/// measured with the folder in memory. Up to 63 KiB is fast, so this keeps
/// clear of the edge.
const DIR_BUF_WORDS: usize = 6144;
const SHALLOW3_QUEUE_CAP: usize = 2048;
const DEEP_QUEUE_CAP: usize = 4096;
/// Folders this near a root are read before any below them, and what they
/// hold is listed first. The root itself is 1.
const NEAR: usize = 3;
const MAX_OPEN_DEPTH: usize = 48;
const MAX_SHARED_PARENT_HANDLES: usize = 64;
const SLAB_FLUSH_BYTES: usize = 1024 * 1024; // 1 MiB contiguous ASCII slabs

fn worker_count() -> usize {
    let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
    (cpus * 3 / 4).clamp(4, 12)
}

fn same_root(a: &Path, b: &Path) -> bool {
    a.file_name()
        .map(|n| b.file_name().is_some_and(|m| n.eq_ignore_ascii_case(m)))
        .unwrap_or(b.file_name().is_none())
        && {
            let mut ca = a.components();
            let mut cb = b.components();
            loop {
                match (ca.next(), cb.next()) {
                    (Some(x), Some(y)) => {
                        if !x.as_os_str().eq_ignore_ascii_case(y.as_os_str()) {
                            break false;
                        }
                    }
                    (None, None) => break true,
                    _ => break false,
                }
            }
        }
}

fn is_strict_ancestor(ancestor: &Path, descendant: &Path) -> bool {
    let mut ca = ancestor.components();
    let mut cb = descendant.components();
    loop {
        match (ca.next(), cb.next()) {
            (Some(x), Some(y)) => {
                if !x.as_os_str().eq_ignore_ascii_case(y.as_os_str()) {
                    return false;
                }
            }
            (None, Some(_)) => return true,
            _ => return false,
        }
    }
}

#[inline]
fn ascii_lower_u16(u: u16) -> u16 {
    if u.wrapping_sub(b'A' as u16) < 26 {
        u + 32
    } else {
        u
    }
}

#[inline]
fn u16_eq_ignore_ascii_case_lower(name: &[u16], lower_target: &[u16]) -> bool {
    name.len() == lower_target.len()
        && name
            .iter()
            .zip(lower_target.iter())
            .all(|(&a, &b)| ascii_lower_u16(a) == b)
}

fn push_u16_component(path: &mut PathBuf, name_u16: &[u16]) {
    if name_u16.len() <= 260 {
        let mut buf = [0u8; 260];
        let mut ascii = true;
        for (dst, &u) in buf.iter_mut().zip(name_u16.iter()) {
            if u < 0x80 {
                *dst = u as u8;
            } else {
                ascii = false;
                break;
            }
        }
        if ascii {
            // SAFETY: every byte in buf[..name_u16.len()] was verified < 0x80.
            let s = unsafe { std::str::from_utf8_unchecked(&buf[..name_u16.len()]) };
            path.push(s);
            return;
        }
    }
    path.push(OsString::from_wide(name_u16));
}

fn join_u16_component(base: &Path, name_u16: &[u16]) -> PathBuf {
    let mut path = base.to_path_buf();
    push_u16_component(&mut path, name_u16);
    path
}

fn fold_unicode(names: &str) -> Box<str> {
    let mut out = String::with_capacity(names.len());
    for ch in names.chars() {
        if ch.is_ascii() {
            out.push(ch.to_ascii_lowercase());
        } else {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out.into_boxed_str()
}

// Lower score = rarer in typical filenames so SIMD filters reject faster.
fn byte_freq_rank(b: u8) -> u8 {
    match b {
        b'_' | b'-' | b'.' | b' ' | b'0'..=b'9' => 250,
        b'e' | b't' | b'a' | b'i' | b'o' | b'n' | b's' | b'r' => 200,
        b'l' | b'c' | b'd' | b'u' | b'p' | b'm' | b'h' | b'g' => 120,
        b'f' | b'b' | b'y' | b'w' | b'k' | b'v' => 60,
        b'x' | b'z' | b'j' | b'q' => 10,
        _ => 30,
    }
}

struct AsciiMatcher {
    needle: Box<[u8]>,
    off1: usize,
    b1: u8,
    m1: u8,
    off2: usize,
    b2: u8,
    m2: u8,
    avx2: bool,
}
impl AsciiMatcher {
    fn new(needle: &[u8]) -> Self {
        let n = needle.len();
        let mut off1 = 0usize;
        let mut off2 = n - 1;
        if n >= 3 {
            let mut best1 = (u8::MAX, 0usize);
            for (i, &b) in needle.iter().enumerate() {
                let rank = byte_freq_rank(b);
                if rank < best1.0 {
                    best1 = (rank, i);
                }
            }
            off1 = best1.1;
            let mut best2 = (u8::MAX, 0usize);
            for (i, &b) in needle.iter().enumerate() {
                if i == off1 {
                    continue;
                }
                let rank = byte_freq_rank(b);
                if rank < best2.0 {
                    best2 = (rank, i);
                }
            }
            off2 = best2.1;
        }
        let b1 = needle[off1];
        let b2 = needle[off2];
        #[cfg(target_arch = "x86_64")]
        let avx2 = std::is_x86_feature_detected!("avx2");
        #[cfg(not(target_arch = "x86_64"))]
        let avx2 = false;
        Self {
            needle: needle.into(),
            off1,
            b1,
            m1: if b1.is_ascii_lowercase() { 0x20 } else { 0 },
            off2,
            b2,
            m2: if b2.is_ascii_lowercase() { 0x20 } else { 0 },
            avx2,
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn find_ci_avx2(&self, haystack: &[u8], start: usize) -> Option<usize> {
        use std::arch::x86_64::*;
        let n = self.needle.len();
        let limit = haystack.len() - (n - 1);
        let ptr = haystack.as_ptr();
        let v1 = _mm256_set1_epi8(self.b1 as i8);
        let vm1 = _mm256_set1_epi8(self.m1 as i8);
        let v2 = _mm256_set1_epi8(self.b2 as i8);
        let vm2 = _mm256_set1_epi8(self.m2 as i8);
        let mut i = start;
        loop {
            let a = _mm256_or_si256(_mm256_loadu_si256(ptr.add(i + self.off1).cast()), vm1);
            let eq = if n == 1 {
                _mm256_cmpeq_epi8(a, v1)
            } else {
                let b = _mm256_or_si256(_mm256_loadu_si256(ptr.add(i + self.off2).cast()), vm2);
                _mm256_and_si256(_mm256_cmpeq_epi8(a, v1), _mm256_cmpeq_epi8(b, v2))
            };
            let mut mask = _mm256_movemask_epi8(eq) as u32;
            while mask != 0 {
                let pos = i + mask.trailing_zeros() as usize;
                if n <= 2 || haystack[pos..pos + n].eq_ignore_ascii_case(&self.needle) {
                    return Some(pos);
                }
                mask &= mask - 1;
            }
            if i + 32 == limit {
                return None;
            }
            i = (i + 32).min(limit - 32);
        }
    }

    /// Case-insensitive substring search over a guaranteed-ASCII haystack.
    #[inline]
    fn find_ci(&self, haystack: &[u8], start: usize) -> Option<usize> {
        let n = self.needle.len();
        if start + n > haystack.len() {
            return None;
        }
        let limit = haystack.len() - (n - 1);

        // Only pay AVX2 entry/vzeroupper on larger buffers when called per-block.
        #[cfg(target_arch = "x86_64")]
        if self.avx2 && limit - start >= 256 {
            // SAFETY: AVX2 was detected at runtime and limit - start >= 256 ensures
            // every 32-byte load at i + off1 and i + off2 stays within haystack.
            return unsafe { self.find_ci_avx2(haystack, start) };
        }

        let mut i = start;

        #[cfg(target_arch = "x86_64")]
        if limit - i >= 16 {
            // SAFETY: SSE2 is guaranteed on x86_64 and every 16-byte load at
            // i + off1 and i + off2 is strictly within haystack.
            unsafe {
                use std::arch::x86_64::*;
                let ptr = haystack.as_ptr();
                let v1 = _mm_set1_epi8(self.b1 as i8);
                let vm1 = _mm_set1_epi8(self.m1 as i8);
                let v2 = _mm_set1_epi8(self.b2 as i8);
                let vm2 = _mm_set1_epi8(self.m2 as i8);
                loop {
                    let a = _mm_or_si128(_mm_loadu_si128(ptr.add(i + self.off1).cast()), vm1);
                    let eq = if n == 1 {
                        _mm_cmpeq_epi8(a, v1)
                    } else {
                        let b = _mm_or_si128(_mm_loadu_si128(ptr.add(i + self.off2).cast()), vm2);
                        _mm_and_si128(_mm_cmpeq_epi8(a, v1), _mm_cmpeq_epi8(b, v2))
                    };
                    let mut mask = _mm_movemask_epi8(eq) as u32;
                    while mask != 0 {
                        let pos = i + mask.trailing_zeros() as usize;
                        if n <= 2 || haystack[pos..pos + n].eq_ignore_ascii_case(&self.needle) {
                            return Some(pos);
                        }
                        mask &= mask - 1;
                    }
                    if i + 16 == limit {
                        return None;
                    }
                    i = (i + 16).min(limit - 16);
                }
            }
        }

        while i < limit {
            if (haystack[i + self.off1] | self.m1) == self.b1
                && (haystack[i + self.off2] | self.m2) == self.b2
                && (n <= 2 || haystack[i..i + n].eq_ignore_ascii_case(&self.needle))
            {
                return Some(i);
            }
            i += 1;
        }
        None
    }
}

struct Matcher {
    term: String,
    ascii: Option<AsciiMatcher>,
}
impl Matcher {
    fn new(term: String) -> Self {
        let ascii = term.is_ascii().then(|| AsciiMatcher::new(term.as_bytes()));
        Self { term, ascii }
    }
    #[inline]
    fn matches_ascii(&self, name: &[u8]) -> bool {
        self.ascii
            .as_ref()
            .is_some_and(|m| m.find_ci(name, 0).is_some())
    }
    #[inline]
    fn matches_str(&self, name: &str) -> bool {
        if name.is_ascii() {
            self.matches_ascii(name.as_bytes())
        } else {
            name.to_lowercase().contains(&self.term)
        }
    }
}

#[derive(Clone)]
struct Folder {
    root: usize,
    path: PathBuf,
    depth: usize,
    recheck: bool,
}

// Compact per-directory descriptor inside a contiguous ASCII slab (12 bytes/dir).
struct SlabDir {
    names_end: u32,
    path_end: u32,
    root: u32,
}

// Contiguous arena of NUL-separated ASCII filenames and encoded directory paths.
// Eliminates per-directory heap allocations during cold enumeration and lets
// warm AVX2 scans stream linearly across memory with minimal pointer chasing.
struct AsciiSlab {
    names: Box<[u8]>,
    paths: Box<[u8]>,
    dirs: Box<[SlabDir]>,
}
impl AsciiSlab {
    #[inline]
    fn dir_path(&self, dir_idx: usize) -> &Path {
        let start = if dir_idx == 0 {
            0
        } else {
            self.dirs[dir_idx - 1].path_end as usize
        };
        let end = self.dirs[dir_idx].path_end as usize;
        // SAFETY: slice bytes were copied verbatim from Path::as_os_str().as_encoded_bytes().
        Path::new(unsafe { OsStr::from_encoded_bytes_unchecked(&self.paths[start..end]) })
    }

    #[inline]
    fn dir_names_range(&self, dir_idx: usize) -> (usize, usize) {
        let start = if dir_idx == 0 {
            0
        } else {
            self.dirs[dir_idx - 1].names_end as usize
        };
        (start, self.dirs[dir_idx].names_end as usize)
    }

    #[cold]
    #[inline(never)]
    fn emit_from_pos<F: FnMut(Vec<Match>)>(
        &self,
        q: &Query<'_, F>,
        ascii: &AsciiMatcher,
        pos: usize,
    ) -> usize {
        let dir_idx = self.dirs.partition_point(|d| (d.names_end as usize) <= pos);
        if dir_idx >= self.dirs.len() {
            return self.names.len();
        }
        let (dir_start, dir_end) = self.dir_names_range(dir_idx);
        let dir = self.dir_path(dir_idx);
        // Recheck the path before using any cached name in this directory.
        if !local(dir) {
            return dir_end;
        }
        let root = self.dirs[dir_idx].root as usize;
        let bytes = &self.names[..dir_end];
        let n = ascii.needle.len();
        let mut breadcrumb: Option<String> = None;
        let mut cur_pos = pos;
        loop {
            if q.stopped() {
                return self.names.len();
            }
            let name_start = bytes[dir_start..cur_pos]
                .iter()
                .rposition(|&b| b == 0)
                .map_or(dir_start, |p| dir_start + p + 1);
            let name_end = bytes[cur_pos + n..dir_end]
                .iter()
                .position(|&b| b == 0)
                .map_or(dir_end, |p| cur_pos + n + p);
            // SAFETY: AsciiSlab.names stores only verified ASCII bytes (< 0x80).
            let name = unsafe { std::str::from_utf8_unchecked(&bytes[name_start..name_end]) };
            let path = dir.join(name);
            if let Some((fbytes, modified_ms)) = stat_local_file(&path) {
                let crumb =
                    breadcrumb.get_or_insert_with(|| breadcrumb_for_dir(&q.roots[root], dir));
                q.add(Match {
                    path,
                    breadcrumb: crumb.clone(),
                    bytes: fbytes,
                    modified_ms,
                });
            }
            let next_start = name_end + 1;
            if next_start >= dir_end {
                break;
            }
            let Some(next) = ascii.find_ci(&self.names[..dir_end], next_start) else {
                break;
            };
            cur_pos = next;
        }
        dir_end
    }

    fn lookup_scalar<F: FnMut(Vec<Match>)>(&self, q: &Query<'_, F>, ascii: &AsciiMatcher) {
        let mut start = 0usize;
        while start < self.names.len() {
            if q.stopped() {
                return;
            }
            let Some(pos) = ascii.find_ci(&self.names, start) else {
                return;
            };
            start = self.emit_from_pos(q, ascii, pos);
        }
    }
}

struct AsciiSlabBuilder {
    names: Vec<u8>,
    paths: Vec<u8>,
    dirs: Vec<SlabDir>,
}
impl AsciiSlabBuilder {
    fn new() -> Self {
        Self {
            names: Vec::new(),
            paths: Vec::new(),
            dirs: Vec::new(),
        }
    }
    fn push_dir(&mut self, root: usize, dir: &Path, names_buf: &[u8], out: &mut Vec<AsciiSlab>) {
        let path_bytes = dir.as_os_str().as_encoded_bytes();
        if !self.dirs.is_empty()
            && (self.names.len() + names_buf.len() > SLAB_FLUSH_BYTES
                || self.paths.len() + path_bytes.len() > SLAB_FLUSH_BYTES)
        {
            self.flush(out);
        }
        self.names.extend_from_slice(names_buf);
        self.paths.extend_from_slice(path_bytes);
        self.dirs.push(SlabDir {
            names_end: self.names.len() as u32,
            path_end: self.paths.len() as u32,
            root: root as u32,
        });
    }
    fn flush(&mut self, out: &mut Vec<AsciiSlab>) {
        if self.dirs.is_empty() {
            return;
        }
        out.push(AsciiSlab {
            names: std::mem::take(&mut self.names).into_boxed_slice(),
            paths: std::mem::take(&mut self.paths).into_boxed_slice(),
            dirs: std::mem::take(&mut self.dirs).into_boxed_slice(),
        });
    }
}

struct UnicodeListing {
    root: usize,
    dir: Box<Path>,
    names: Box<str>,
    lowercase: Box<str>,
}
impl UnicodeListing {
    fn lookup<F: FnMut(Vec<Match>)>(&self, q: &Query<'_, F>) {
        if !self.lowercase.contains(&q.matcher.term) {
            return;
        }
        // Recheck the path before using a cached name. An intervening
        // directory may have been replaced with a junction.
        if !local(&self.dir) {
            return;
        }
        let mut breadcrumb: Option<String> = None;
        for name in self.names.split_terminator('\0') {
            if q.stopped() {
                return;
            }
            if q.matcher.matches_str(name) {
                let path = self.dir.join(name);
                if let Some((bytes, modified_ms)) = stat_local_file(&path) {
                    let crumb = breadcrumb
                        .get_or_insert_with(|| breadcrumb_for_dir(&q.roots[self.root], &self.dir));
                    q.add(Match {
                        path,
                        breadcrumb: crumb.clone(),
                        bytes,
                        modified_ms,
                    });
                }
            }
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn lookup_ascii_slabs_avx2<F: FnMut(Vec<Match>)>(
    slabs: &[AsciiSlab],
    q: &Query<'_, F>,
    ascii: &AsciiMatcher,
) {
    use std::arch::x86_64::*;
    let n = ascii.needle.len();
    let off1 = ascii.off1;
    let off2 = ascii.off2;
    let v1 = _mm256_set1_epi8(ascii.b1 as i8);
    let vm1 = _mm256_set1_epi8(ascii.m1 as i8);
    let v2 = _mm256_set1_epi8(ascii.b2 as i8);
    let vm2 = _mm256_set1_epi8(ascii.m2 as i8);
    let v1_16 = _mm256_castsi256_si128(v1);
    let vm1_16 = _mm256_castsi256_si128(vm1);
    let v2_16 = _mm256_castsi256_si128(v2);
    let vm2_16 = _mm256_castsi256_si128(vm2);

    for slab in slabs {
        if q.stopped() {
            return;
        }
        let bytes = &slab.names;
        if bytes.len() < n {
            continue;
        }
        let limit = bytes.len() - (n - 1);
        let ptr = bytes.as_ptr();
        let mut start = 0usize;
        while start < limit {
            let mut hit = None;
            let rem = limit - start;
            if rem >= 32 {
                let mut i = start;
                loop {
                    let a = _mm256_or_si256(_mm256_loadu_si256(ptr.add(i + off1).cast()), vm1);
                    let eq = if n == 1 {
                        _mm256_cmpeq_epi8(a, v1)
                    } else {
                        let b = _mm256_or_si256(_mm256_loadu_si256(ptr.add(i + off2).cast()), vm2);
                        _mm256_and_si256(_mm256_cmpeq_epi8(a, v1), _mm256_cmpeq_epi8(b, v2))
                    };
                    let mut mask = _mm256_movemask_epi8(eq) as u32;
                    while mask != 0 {
                        let pos = i + mask.trailing_zeros() as usize;
                        if n <= 2 || bytes[pos..pos + n].eq_ignore_ascii_case(&ascii.needle) {
                            hit = Some(pos);
                            break;
                        }
                        mask &= mask - 1;
                    }
                    if hit.is_some() || i + 32 == limit {
                        break;
                    }
                    i = (i + 32).min(limit - 32);
                }
            } else if rem >= 16 {
                let mut i = start;
                loop {
                    let a = _mm_or_si128(_mm_loadu_si128(ptr.add(i + off1).cast()), vm1_16);
                    let eq = if n == 1 {
                        _mm_cmpeq_epi8(a, v1_16)
                    } else {
                        let b = _mm_or_si128(_mm_loadu_si128(ptr.add(i + off2).cast()), vm2_16);
                        _mm_and_si128(_mm_cmpeq_epi8(a, v1_16), _mm_cmpeq_epi8(b, v2_16))
                    };
                    let mut mask = _mm_movemask_epi8(eq) as u32;
                    while mask != 0 {
                        let pos = i + mask.trailing_zeros() as usize;
                        if n <= 2 || bytes[pos..pos + n].eq_ignore_ascii_case(&ascii.needle) {
                            hit = Some(pos);
                            break;
                        }
                        mask &= mask - 1;
                    }
                    if hit.is_some() || i + 16 == limit {
                        break;
                    }
                    i = (i + 16).min(limit - 16);
                }
            } else {
                for i in start..limit {
                    if (bytes[i + off1] | ascii.m1) == ascii.b1
                        && (bytes[i + off2] | ascii.m2) == ascii.b2
                        && (n <= 2 || bytes[i..i + n].eq_ignore_ascii_case(&ascii.needle))
                    {
                        hit = Some(i);
                        break;
                    }
                }
            }
            let Some(pos) = hit else {
                break;
            };
            if q.stopped() {
                return;
            }
            start = slab.emit_from_pos(q, ascii, pos);
            if q.stopped() {
                return;
            }
        }
    }
}

/// Answer from the kept listings, those near a root first. Each thread kept
/// what it read, so the listings of either kind are in no order.
fn lookup_all_cached<F: FnMut(Vec<Match>)>(walk: &Walk, q: &Query<'_, F>) {
    for kept in &walk.kept {
        lookup_cached(kept, q)
    }
}
fn lookup_cached<F: FnMut(Vec<Match>)>(kept: &Listings, q: &Query<'_, F>) {
    if let Some(ref ascii) = q.matcher.ascii {
        #[cfg(target_arch = "x86_64")]
        if ascii.avx2 {
            // SAFETY: AVX2 was detected at runtime in AsciiMatcher::new.
            unsafe { lookup_ascii_slabs_avx2(&kept.ascii, q, ascii) };
        } else {
            for slab in &kept.ascii {
                if q.stopped() {
                    return;
                }
                slab.lookup_scalar(q, ascii);
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        for slab in &kept.ascii {
            if q.stopped() {
                return;
            }
            slab.lookup_scalar(q, ascii);
        }
    }
    for listing in &kept.unicode {
        if q.stopped() {
            break;
        }
        listing.lookup(q);
    }
}

struct Batch<F> {
    rows: Vec<Match>,
    /// Found below the near folders while one of those was still being
    /// read. They wait, so that they neither come first nor use up the
    /// limit.
    held: Vec<Match>,
    /// Nothing near is left to read.
    open: bool,
    count: usize,
    last: Instant,
    send: F,
}
struct Query<'a, F> {
    max_depth: usize,
    roots: &'a [PathBuf],
    matcher: Matcher,
    excluded_len_mask: u64,
    excluded_has_long: bool,
    excluded_u16: Vec<Box<[u16]>>,
    nested_roots: Vec<(Box<[u16]>, usize)>,
    cancelled: &'a (dyn Fn() -> bool + Sync),
    full: AtomicBool,
    batch: Mutex<Batch<F>>,
}
impl<'a, F: FnMut(Vec<Match>)> Query<'a, F> {
    fn new(
        prefs: &Preferences,
        roots: &'a [PathBuf],
        term: String,
        cancelled: &'a (dyn Fn() -> bool + Sync),
        send: F,
    ) -> Self {
        let mut excluded_len_mask = 0u64;
        let mut excluded_has_long = false;
        let mut excluded_u16 = Vec::with_capacity(prefs.excluded_dirs.len());
        for dir in &prefs.excluded_dirs {
            let wide: Box<[u16]> = dir.encode_utf16().map(ascii_lower_u16).collect();
            if wide.len() < 64 {
                excluded_len_mask |= 1u64 << wide.len();
            } else {
                excluded_has_long = true;
            }
            excluded_u16.push(wide);
        }
        let mut nested_roots = Vec::new();
        for (j, child) in roots.iter().enumerate() {
            if roots
                .iter()
                .enumerate()
                .any(|(i, parent)| i != j && is_strict_ancestor(parent, child))
            {
                if let Some(name) = child.file_name() {
                    let wide: Box<[u16]> = name.encode_wide().map(ascii_lower_u16).collect();
                    nested_roots.push((wide, j));
                }
            }
        }
        Self {
            max_depth: usize::from(prefs.max_depth),
            roots,
            matcher: Matcher::new(term),
            excluded_len_mask,
            excluded_has_long,
            excluded_u16,
            nested_roots,
            cancelled,
            full: AtomicBool::new(false),
            batch: Mutex::new(Batch {
                rows: vec![],
                held: vec![],
                open: false,
                count: 0,
                last: Instant::now(),
                send,
            }),
        }
    }
    #[inline]
    fn stopped(&self) -> bool {
        self.full.load(Ordering::Acquire) || (self.cancelled)()
    }
    #[inline]
    fn is_excluded_u16(&self, name: &[u16]) -> bool {
        let len = name.len();
        if len < 64 {
            if (self.excluded_len_mask & (1u64 << len)) == 0 {
                return false;
            }
        } else if !self.excluded_has_long {
            return false;
        }
        self.excluded_u16
            .iter()
            .any(|ex| u16_eq_ignore_ascii_case_lower(name, ex))
    }
    #[inline]
    fn is_nested_root(&self, parent_dir: &Path, name: &[u16]) -> bool {
        if self.nested_roots.is_empty() {
            return false;
        }
        for (target_name, root_idx) in &self.nested_roots {
            if u16_eq_ignore_ascii_case_lower(name, target_name) {
                let candidate = join_u16_component(parent_dir, name);
                if same_root(&self.roots[*root_idx], &candidate) {
                    return true;
                }
            }
        }
        false
    }
    fn add(&self, row: Match) {
        self.put(&mut self.batch.lock().unwrap(), row)
    }
    /// Add a row found in a folder this deep, in its turn.
    fn add_at(&self, depth: usize, row: Match) {
        let mut b = self.batch.lock().unwrap();
        if depth <= NEAR || b.open {
            self.put(&mut b, row)
        } else if b.held.len() < HIT_LIMIT {
            b.held.push(row)
        }
    }
    /// Every near folder has been read: what was found below them may follow.
    fn open(&self) {
        let mut b = self.batch.lock().unwrap();
        b.open = true;
        for row in std::mem::take(&mut b.held) {
            self.put(&mut b, row)
        }
    }
    fn put(&self, b: &mut Batch<F>, row: Match) {
        if self.stopped() {
            return;
        }
        b.rows.push(row);
        b.count += 1;
        if b.count >= HIT_LIMIT {
            self.full.store(true, Ordering::Release);
        }
        // Stream the visible page immediately, then amortize UI work.
        if b.count <= 10 || b.rows.len() >= 12 || b.last.elapsed() >= Duration::from_millis(35) {
            let rows = std::mem::take(&mut b.rows);
            (b.send)(rows);
            b.last = Instant::now();
        }
    }
    /// Send what is left. Whether it looked everywhere and found nothing.
    fn finish(self) -> bool {
        self.open();
        let mut b = self.batch.into_inner().unwrap();
        let cancelled = (self.cancelled)();
        if !b.rows.is_empty() && !cancelled {
            (b.send)(b.rows)
        }
        b.count == 0 && !cancelled
    }
}

#[inline]
fn try_reserve_budget(used: &AtomicUsize, cost: usize, budget: usize) -> bool {
    let mut cur = used.load(Ordering::Relaxed);
    loop {
        if cost > budget.saturating_sub(cur) {
            return false;
        }
        match used.compare_exchange_weak(cur, cur + cost, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return true,
            Err(actual) => cur = actual,
        }
    }
}

struct WorkItem {
    folder: Folder,
    parent: Option<(Arc<nt::DirHandle>, Box<[u16]>)>,
    streaming: bool,
}

#[derive(Default)]
struct SharedQueue {
    depth1: VecDeque<WorkItem>,
    depth2: VecDeque<WorkItem>,
    depth3: VecDeque<WorkItem>,
    deep: VecDeque<WorkItem>,
    active: usize,
    /// How many of the active ones are near folders.
    near: usize,
    done: bool,
}
impl SharedQueue {
    fn len(&self) -> usize {
        self.depth1.len() + self.depth2.len() + self.depth3.len() + self.deep.len()
    }
    fn is_empty(&self) -> bool {
        self.depth1.is_empty()
            && self.depth2.is_empty()
            && self.depth3.is_empty()
            && self.deep.is_empty()
    }
    fn has_shallow(&self) -> bool {
        !self.depth1.is_empty() || !self.depth2.is_empty() || !self.depth3.is_empty()
    }
    fn pop(&mut self) -> Option<WorkItem> {
        self.depth1
            .pop_front()
            .or_else(|| self.depth2.pop_front())
            .or_else(|| self.depth3.pop_front())
            .or_else(|| self.deep.pop_front())
    }
    fn push_folder(&mut self, folder: Folder) {
        let depth = folder.depth;
        let item = WorkItem {
            folder,
            parent: None,
            streaming: false,
        };
        if depth <= 1 {
            self.depth1.push_back(item);
        } else if depth == 2 {
            self.depth2.push_back(item);
        } else if depth == 3 {
            self.depth3.push_back(item);
        } else {
            self.deep.push_back(item);
        }
    }
}

struct WorkerScratch {
    // Reuse a single aligned buffer, including any padding NT leaves untouched.
    dir_buf: Vec<u64>,
    names_buf: Vec<u8>,
    nt_path: Vec<u16>,
}
impl WorkerScratch {
    fn new() -> Self {
        Self {
            dir_buf: vec![0; DIR_BUF_WORDS],
            names_buf: Vec::with_capacity(4096),
            nt_path: Vec::with_capacity(512),
        }
    }
}

/// The names read in some folders, kept to answer the next query.
#[derive(Default)]
struct Listings {
    ascii: Vec<AsciiSlab>,
    unicode: Vec<UnicodeListing>,
}

struct WorkerOutput {
    /// One for the near folders and one for those below them, as `kept`.
    slab_builders: [AsciiSlabBuilder; 2],
    kept: [Listings; 2],
    spill: Vec<Folder>,
    unvisited: Vec<Folder>,
}
impl WorkerOutput {
    fn new() -> Self {
        Self {
            slab_builders: [AsciiSlabBuilder::new(), AsciiSlabBuilder::new()],
            kept: Default::default(),
            spill: Vec::new(),
            unvisited: Vec::new(),
        }
    }
    fn finish(mut self) -> Self {
        for (builder, kept) in self.slab_builders.iter_mut().zip(&mut self.kept) {
            builder.flush(&mut kept.ascii)
        }
        self
    }
}

struct DfsFrame {
    handle: nt::DirHandle,
    children_u16: Vec<u16>, // length-prefixed UTF-16 child names
    cursor: usize,
    root: usize,
    depth: usize,
    streaming: bool,
}

/// Borrow the path while walking a directory. Its root, depth and cache
/// decision must be identical when reading the buffer and when committing it.
#[derive(Clone, Copy)]
struct ScanDir<'a> {
    path: &'a Path,
    root: usize,
    depth: usize,
    want_cache: bool,
}

enum ReadOutcome {
    Interrupted,
    Complete { all_ascii: bool },
}

fn emit_matched_in_raw<F: FnMut(Vec<Match>)>(
    q: &Query<'_, F>,
    raw: &[u64],
    bytes_read: usize,
    dir: ScanDir<'_>,
    breadcrumb: &mut Option<String>,
) -> bool {
    let ScanDir {
        path: dir_path,
        root,
        depth,
        ..
    } = dir;
    let mut tmp = String::with_capacity(256);
    for (entry, name_u16) in nt::records(raw, bytes_read) {
        if (entry.file_attributes & (FILE_ATTRIBUTE_DIRECTORY.0 | FILE_ATTRIBUTE_REPARSE_POINT.0))
            == 0
        {
            tmp.clear();
            let mut valid = true;
            let mut is_ascii = true;
            for &u in name_u16 {
                if u < 0x80 {
                    tmp.push(u as u8 as char);
                } else {
                    is_ascii = false;
                    break;
                }
            }
            if !is_ascii {
                tmp.clear();
                for decoded in char::decode_utf16(name_u16.iter().copied()) {
                    let Ok(ch) = decoded else {
                        valid = false;
                        break;
                    };
                    tmp.push(ch);
                }
            }
            if valid {
                let matched = if is_ascii {
                    q.matcher.matches_ascii(tmp.as_bytes())
                } else {
                    q.matcher.matches_str(&tmp)
                };
                if matched {
                    let crumb = breadcrumb
                        .get_or_insert_with(|| breadcrumb_for_dir(&q.roots[root], dir_path));
                    let row = Match {
                        path: dir_path.join(&tmp),
                        breadcrumb: crumb.clone(),
                        bytes: entry.end_of_file.max(0) as u64,
                        modified_ms: filetime_to_unix_ms(entry.last_write_time),
                    };
                    q.add_at(depth, row);
                    if q.stopped() {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn read_dir_handle<F: FnMut(Vec<Match>)>(
    q: &Query<'_, F>,
    handle: &nt::DirHandle,
    dir: ScanDir<'_>,
    scratch: &mut WorkerScratch,
    children_u16: &mut Vec<u16>,
) -> ReadOutcome {
    let ScanDir {
        path: dir_path,
        root,
        depth,
        want_cache,
    } = dir;
    scratch.names_buf.clear();
    children_u16.clear();
    let allow_descend = q.max_depth == 0 || depth < q.max_depth;
    let mut all_ascii = true;
    let mut breadcrumb: Option<String> = None;

    while let Some(bytes_read) = {
        if q.stopped() {
            return ReadOutcome::Interrupted;
        }
        nt::query_dir(handle, &mut scratch.dir_buf)
    } {
        let buf_names_start = scratch.names_buf.len();
        let mut buf_all_ascii = true;
        for (entry, name_u16) in nt::records(&scratch.dir_buf, bytes_read) {
            let attrs = entry.file_attributes;
            if (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) == 0 {
                let is_dot = name_u16 == [b'.' as u16] || name_u16 == [b'.' as u16, b'.' as u16];
                if !is_dot {
                    if (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0 {
                        if allow_descend
                            && !q.is_excluded_u16(name_u16)
                            && !q.is_nested_root(dir_path, name_u16)
                            && name_u16.len() <= u16::MAX as usize
                        {
                            children_u16.push(name_u16.len() as u16);
                            children_u16.extend_from_slice(name_u16);
                        }
                    } else {
                        let start = scratch.names_buf.len();
                        let n = name_u16.len();
                        scratch.names_buf.reserve(n + 1);
                        let dst = scratch.names_buf.spare_capacity_mut();
                        let mut entry_ascii = true;
                        for i in 0..n {
                            let u = name_u16[i];
                            if u < 0x80 {
                                dst[i].write(u as u8);
                            } else {
                                entry_ascii = false;
                                break;
                            }
                        }
                        let valid = if entry_ascii {
                            // SAFETY: we initialized dst[0..n] with ASCII bytes < 0x80.
                            unsafe { scratch.names_buf.set_len(start + n) };
                            true
                        } else {
                            let mut ok = true;
                            let mut utf8 = [0u8; 4];
                            for decoded in char::decode_utf16(name_u16.iter().copied()) {
                                let Ok(ch) = decoded else {
                                    ok = false;
                                    break;
                                };
                                scratch
                                    .names_buf
                                    .extend_from_slice(ch.encode_utf8(&mut utf8).as_bytes());
                            }
                            if !ok {
                                scratch.names_buf.truncate(start);
                            } else {
                                all_ascii = false;
                                buf_all_ascii = false;
                            }
                            ok
                        };
                        if valid {
                            if want_cache {
                                scratch.names_buf.push(0);
                            } else {
                                let end = scratch.names_buf.len();
                                let matched = if entry_ascii {
                                    q.matcher.matches_ascii(&scratch.names_buf[start..end])
                                } else {
                                    // SAFETY: bytes in start..end were encoded by char::encode_utf8.
                                    let name_str = unsafe {
                                        std::str::from_utf8_unchecked(
                                            &scratch.names_buf[start..end],
                                        )
                                    };
                                    q.matcher.matches_str(name_str)
                                };
                                if matched {
                                    // SAFETY: bytes in start..end are valid ASCII or char::encode_utf8.
                                    let name_str = unsafe {
                                        std::str::from_utf8_unchecked(
                                            &scratch.names_buf[start..end],
                                        )
                                    };
                                    let crumb = breadcrumb.get_or_insert_with(|| {
                                        breadcrumb_for_dir(&q.roots[root], dir_path)
                                    });
                                    let row = Match {
                                        path: dir_path.join(name_str),
                                        breadcrumb: crumb.clone(),
                                        bytes: entry.end_of_file.max(0) as u64,
                                        modified_ms: filetime_to_unix_ms(entry.last_write_time),
                                    };
                                    q.add_at(depth, row);
                                    if q.stopped() {
                                        return ReadOutcome::Interrupted;
                                    }
                                }
                                scratch.names_buf.truncate(start);
                            }
                        }
                    }
                }
            }
        }

        if want_cache && scratch.names_buf.len() > buf_names_start {
            let need_emit = if buf_all_ascii {
                q.matcher.ascii.as_ref().is_some_and(|m| {
                    m.find_ci(&scratch.names_buf[buf_names_start..], 0)
                        .is_some()
                })
            } else {
                // Non-ASCII names in this buffer: check folded or match entries directly.
                true
            };
            if need_emit
                && !emit_matched_in_raw(q, &scratch.dir_buf, bytes_read, dir, &mut breadcrumb)
            {
                return ReadOutcome::Interrupted;
            }
        }
    }

    ReadOutcome::Complete { all_ascii }
}

fn commit_directory(
    scan: ScanDir<'_>,
    all_ascii: bool,
    names_buf: &[u8],
    used_bytes: &AtomicUsize,
    budget: usize,
    out: &mut WorkerOutput,
) -> bool {
    let ScanDir {
        path: dir,
        root,
        depth,
        want_cache,
    } = scan;
    if !want_cache {
        out.spill.push(Folder {
            root,
            path: dir.to_path_buf(),
            depth,
            recheck: false,
        });
        return true; // switch subtree to streaming
    }
    if names_buf.is_empty() {
        return false;
    }
    let far = usize::from(depth > NEAR);
    if all_ascii {
        let cost = std::mem::size_of::<SlabDir>()
            + dir.as_os_str().as_encoded_bytes().len()
            + names_buf.len();
        if try_reserve_budget(used_bytes, cost, budget) {
            out.slab_builders[far].push_dir(root, dir, names_buf, &mut out.kept[far].ascii);
            false
        } else {
            used_bytes.store(budget, Ordering::Relaxed);
            out.spill.push(Folder {
                root,
                path: dir.to_path_buf(),
                depth,
                recheck: false,
            });
            true
        }
    } else {
        // SAFETY: names_buf only receives ASCII bytes (< 0x80), NUL delimiters, and
        // char::encode_utf8 output.
        let names_str = unsafe { std::str::from_utf8_unchecked(names_buf) };
        let lowercase = fold_unicode(names_str);
        let cost = std::mem::size_of::<UnicodeListing>() * 2
            + dir.as_os_str().len()
            + names_str.len()
            + lowercase.len();
        if try_reserve_budget(used_bytes, cost, budget) {
            out.kept[far].unicode.push(UnicodeListing {
                root,
                dir: Box::<Path>::from(dir),
                names: Box::<str>::from(names_str),
                lowercase,
            });
            false
        } else {
            used_bytes.store(budget, Ordering::Relaxed);
            out.spill.push(Folder {
                root,
                path: dir.to_path_buf(),
                depth,
                recheck: false,
            });
            true
        }
    }
}

fn drain_stack_unvisited(stack: &mut Vec<DfsFrame>, cur_path: &Path, out: &mut WorkerOutput) {
    // Reconstruct each frame's base path from bottom to top cleanly.
    let n = stack.len();
    if n == 0 {
        return;
    }
    let mut paths = Vec::with_capacity(n);
    let mut p = cur_path.to_path_buf();
    for i in (0..n).rev() {
        paths.push(p.clone());
        if i > 0 {
            p.pop();
        }
    }
    paths.reverse();
    for (frame, base) in stack.drain(..).zip(paths) {
        if frame.streaming {
            continue;
        }
        let mut cursor = frame.cursor;
        while cursor < frame.children_u16.len() {
            let len = frame.children_u16[cursor] as usize;
            let name = &frame.children_u16[cursor + 1..cursor + 1 + len];
            cursor += 1 + len;
            out.unvisited.push(Folder {
                root: frame.root,
                path: join_u16_component(&base, name),
                depth: frame.depth + 1,
                recheck: false,
            });
        }
    }
}

fn open_work_item(item: &WorkItem, nt_path: &mut Vec<u16>) -> Option<nt::DirHandle> {
    if item.folder.recheck && !local(&item.folder.path) {
        return None;
    }
    if let Some((ref parent_h, ref name_u16)) = item.parent {
        if !item.folder.recheck {
            return nt::open_dir_relative(parent_h, name_u16);
        }
    }
    nt::open_dir_full(&item.folder.path, nt_path)
}

fn build_child_items(
    base_dir: &Path,
    children_u16: &[u16],
    root: usize,
    child_depth: usize,
    parent_handle: Option<Arc<nt::DirHandle>>,
    streaming: bool,
) -> Vec<WorkItem> {
    let mut items = Vec::new();
    let mut cursor = 0usize;
    while cursor < children_u16.len() {
        let len = children_u16[cursor] as usize;
        let name = &children_u16[cursor + 1..cursor + 1 + len];
        cursor += 1 + len;
        let parent = parent_handle
            .as_ref()
            .map(|h| (Arc::clone(h), Box::<[u16]>::from(name)));
        items.push(WorkItem {
            folder: Folder {
                root,
                path: join_u16_component(base_dir, name),
                depth: child_depth,
                recheck: false,
            },
            parent,
            streaming,
        });
    }
    items
}

#[derive(Default)]
struct Walk {
    todo: VecDeque<Folder>,
    /// What the near folders hold, then what those below them do.
    kept: [Listings; 2],
    // Once the budget is exhausted keep only the frontier. These subtrees
    // are streamed again next time, never omitted from a deep query.
    spill: Vec<Folder>,
    bytes: usize,
    /// Terms that a whole search found nowhere. Past the budget each one
    /// costs a walk of the disk, so it is made once while the listings last.
    nowhere: Vec<String>,
}
impl Walk {
    #[cfg(test)]
    fn cached_dirs(&self) -> usize {
        self.kept
            .iter()
            .map(|k| k.ascii.iter().map(|s| s.dirs.len()).sum::<usize>() + k.unicode.len())
            .sum()
    }
    fn new(p: &Preferences, roots: &[PathBuf]) -> Self {
        let mut todo = VecDeque::new();
        for (i, root) in roots.iter().enumerate() {
            if local(root) && !root.ancestors().any(|a| excluded(p, a)) {
                todo.push_back(Folder {
                    path: root.clone(),
                    root: i,
                    depth: 1,
                    recheck: false,
                })
            }
        }
        Self {
            todo,
            ..Default::default()
        }
    }

    fn seed_single_chain<F: FnMut(Vec<Match>)>(
        queue: &mut SharedQueue,
        q: &Query<'_, F>,
        used_bytes: &AtomicUsize,
        budget: usize,
        scratch: &mut WorkerScratch,
        out: &mut WorkerOutput,
    ) {
        let mut children_u16 = Vec::new();
        while !q.stopped() && queue.len() == 1 {
            let Some(item) = queue.pop() else {
                return;
            };
            if item.folder.depth > NEAR {
                q.open()
            }
            let Some(handle) = open_work_item(&item, &mut scratch.nt_path) else {
                continue;
            };
            let want_cache = !item.streaming && used_bytes.load(Ordering::Relaxed) < budget;
            let scan = ScanDir {
                path: &item.folder.path,
                root: item.folder.root,
                depth: item.folder.depth,
                want_cache,
            };
            match read_dir_handle(q, &handle, scan, scratch, &mut children_u16) {
                ReadOutcome::Interrupted => {
                    if !item.streaming {
                        out.unvisited.push(item.folder);
                    }
                    return;
                }
                ReadOutcome::Complete { all_ascii } => {
                    let streaming = if item.streaming {
                        true
                    } else {
                        commit_directory(
                            scan,
                            all_ascii,
                            &scratch.names_buf,
                            used_bytes,
                            budget,
                            out,
                        )
                    };
                    if !children_u16.is_empty() {
                        let next_depth = item.folder.depth + 1;
                        let parent_h = (!streaming && next_depth <= 3).then(|| Arc::new(handle));
                        let items = build_child_items(
                            &item.folder.path,
                            &children_u16,
                            item.folder.root,
                            next_depth,
                            parent_h,
                            streaming,
                        );
                        if next_depth <= 2 {
                            queue.depth2.extend(items);
                        } else if next_depth == 3 {
                            queue.depth3.extend(items);
                        } else {
                            queue.deep.extend(items);
                        }
                    }
                }
            }
        }
    }

    fn worker<F: FnMut(Vec<Match>)>(
        queue: &Mutex<SharedQueue>,
        cvar: &Condvar,
        waiting: &AtomicUsize,
        shared_parents: &AtomicUsize,
        used_bytes: &AtomicUsize,
        q: &Query<'_, F>,
        budget: usize,
    ) -> WorkerOutput {
        let mut scratch = WorkerScratch::new();
        let mut out = WorkerOutput::new();
        let mut stack: Vec<DfsFrame> = Vec::with_capacity(32);
        let mut cur_path = PathBuf::with_capacity(512);
        let mut children_u16 = Vec::new();

        loop {
            let item = {
                let mut g = queue.lock().unwrap();
                loop {
                    if q.stopped() {
                        g.done = true;
                        cvar.notify_all();
                        return out.finish();
                    }
                    if let Some(it) = g.pop() {
                        g.active += 1;
                        g.near += usize::from(it.folder.depth <= NEAR);
                        break it;
                    }
                    if g.active == 0 {
                        g.done = true;
                        cvar.notify_all();
                        return out.finish();
                    }
                    waiting.fetch_add(1, Ordering::Relaxed);
                    g = cvar.wait(g).unwrap();
                    waiting.fetch_sub(1, Ordering::Relaxed);
                }
            };

            let mut exited_early = false;
            let near = item.folder.depth <= NEAR;
            if let Some(handle) = open_work_item(&item, &mut scratch.nt_path) {
                let want_cache = !item.streaming && used_bytes.load(Ordering::Relaxed) < budget;
                let scan = ScanDir {
                    path: &item.folder.path,
                    root: item.folder.root,
                    depth: item.folder.depth,
                    want_cache,
                };
                match read_dir_handle(q, &handle, scan, &mut scratch, &mut children_u16) {
                    ReadOutcome::Interrupted => {
                        if !item.streaming {
                            out.unvisited.push(item.folder);
                        }
                        exited_early = true;
                    }
                    ReadOutcome::Complete { all_ascii } => {
                        let streaming = if item.streaming {
                            true
                        } else {
                            commit_directory(
                                scan,
                                all_ascii,
                                &scratch.names_buf,
                                used_bytes,
                                budget,
                                &mut out,
                            )
                        };
                        if !children_u16.is_empty() {
                            if item.folder.depth == 1 && !streaming {
                                // Keep root handle open so depth-2 dirs open relatively,
                                // and push depth-2 dirs to shallow queue in root order.
                                let arc_h = (shared_parents.fetch_add(1, Ordering::Relaxed)
                                    < MAX_SHARED_PARENT_HANDLES)
                                    .then(|| Arc::new(handle));
                                let items = build_child_items(
                                    &item.folder.path,
                                    &children_u16,
                                    item.folder.root,
                                    2,
                                    arc_h,
                                    false,
                                );
                                let mut g = queue.lock().unwrap();
                                g.depth2.extend(items);
                                cvar.notify_all();
                            } else if item.folder.depth == 2 && !streaming {
                                // Breadth-first through depth 3 (bounded) so shallow
                                // matches across all roots arrive before deep dives.
                                let (push_shallow, push_deep) = {
                                    let g = queue.lock().unwrap();
                                    if g.depth3.len() < SHALLOW3_QUEUE_CAP {
                                        (true, false)
                                    } else if g.has_shallow() && g.deep.len() < DEEP_QUEUE_CAP {
                                        (false, true)
                                    } else {
                                        (false, false)
                                    }
                                };
                                if push_shallow || push_deep {
                                    let arc_h = (push_shallow
                                        && shared_parents.fetch_add(1, Ordering::Relaxed)
                                            < MAX_SHARED_PARENT_HANDLES)
                                        .then(|| Arc::new(handle));
                                    let items = build_child_items(
                                        &item.folder.path,
                                        &children_u16,
                                        item.folder.root,
                                        3,
                                        arc_h,
                                        false,
                                    );
                                    let mut g = queue.lock().unwrap();
                                    if push_shallow {
                                        g.depth3.extend(items);
                                    } else {
                                        g.deep.extend(items);
                                    }
                                    cvar.notify_all();
                                } else {
                                    cur_path.clear();
                                    cur_path.push(&item.folder.path);
                                    stack.push(DfsFrame {
                                        handle,
                                        children_u16: std::mem::take(&mut children_u16),
                                        cursor: 0,
                                        root: item.folder.root,
                                        depth: item.folder.depth,
                                        streaming,
                                    });
                                }
                            } else if item.folder.depth == 3 && !streaming {
                                let defer_deep = {
                                    let g = queue.lock().unwrap();
                                    g.has_shallow() && g.deep.len() < DEEP_QUEUE_CAP
                                };
                                if defer_deep {
                                    let items = build_child_items(
                                        &item.folder.path,
                                        &children_u16,
                                        item.folder.root,
                                        4,
                                        None,
                                        false,
                                    );
                                    drop(handle);
                                    let mut g = queue.lock().unwrap();
                                    g.deep.extend(items);
                                    cvar.notify_all();
                                } else {
                                    cur_path.clear();
                                    cur_path.push(&item.folder.path);
                                    stack.push(DfsFrame {
                                        handle,
                                        children_u16: std::mem::take(&mut children_u16),
                                        cursor: 0,
                                        root: item.folder.root,
                                        depth: item.folder.depth,
                                        streaming,
                                    });
                                }
                            } else {
                                cur_path.clear();
                                cur_path.push(&item.folder.path);
                                stack.push(DfsFrame {
                                    handle,
                                    children_u16: std::mem::take(&mut children_u16),
                                    cursor: 0,
                                    root: item.folder.root,
                                    depth: item.folder.depth,
                                    streaming,
                                });
                            }
                        }
                    }
                }
            }

            if near {
                let last = {
                    let mut g = queue.lock().unwrap();
                    g.near -= 1;
                    g.near == 0 && !g.has_shallow()
                };
                if last {
                    q.open()
                }
            }

            // Local relative-handle DFS for deep subtrees (zero lock on hot path).
            while !exited_early && !stack.is_empty() {
                if q.stopped() {
                    drain_stack_unvisited(&mut stack, &cur_path, &mut out);
                    exited_early = true;
                    break;
                }
                if stack.last().unwrap().cursor >= stack.last().unwrap().children_u16.len() {
                    stack.pop();
                    if !stack.is_empty() {
                        cur_path.pop();
                    }
                    continue;
                }
                // Donate shallowest unvisited children if another worker is idle.
                if waiting.load(Ordering::Relaxed) > 0 {
                    let bottom = &mut stack[0];
                    if bottom.cursor < bottom.children_u16.len() {
                        let mut rem = 0usize;
                        let mut pos = bottom.cursor;
                        while pos < bottom.children_u16.len() {
                            let len = bottom.children_u16[pos] as usize;
                            pos += 1 + len;
                            rem += 1;
                        }
                        if rem >= 2 {
                            let donate = rem / 2;
                            let mut base = cur_path.clone();
                            for _ in 1..stack.len() {
                                base.pop();
                            }
                            let bottom = &mut stack[0];
                            let mut donated = Vec::with_capacity(donate);
                            for _ in 0..donate {
                                let len = bottom.children_u16[bottom.cursor] as usize;
                                let name = &bottom.children_u16
                                    [bottom.cursor + 1..bottom.cursor + 1 + len];
                                bottom.cursor += 1 + len;
                                donated.push(WorkItem {
                                    folder: Folder {
                                        root: bottom.root,
                                        path: join_u16_component(&base, name),
                                        depth: bottom.depth + 1,
                                        recheck: false,
                                    },
                                    parent: None,
                                    streaming: bottom.streaming,
                                });
                            }
                            let mut g = queue.lock().unwrap();
                            g.deep.extend(donated);
                            cvar.notify_all();
                            continue;
                        }
                    }
                }

                let stack_len = stack.len();
                let top = stack.last_mut().unwrap();
                let len = top.children_u16[top.cursor] as usize;
                let name_start = top.cursor + 1;
                top.cursor = name_start + len;
                let child_root = top.root;
                let child_depth = top.depth + 1;
                let parent_streaming = top.streaming;
                let name_slice = &top.children_u16[name_start..name_start + len];
                push_u16_component(&mut cur_path, name_slice);

                let maybe_handle = if stack_len < MAX_OPEN_DEPTH {
                    nt::open_dir_relative(&top.handle, name_slice)
                } else {
                    nt::open_dir_full(&cur_path, &mut scratch.nt_path)
                };
                let Some(child_handle) = maybe_handle else {
                    cur_path.pop();
                    continue;
                };

                let want_cache = !parent_streaming && used_bytes.load(Ordering::Relaxed) < budget;
                let scan = ScanDir {
                    path: &cur_path,
                    root: child_root,
                    depth: child_depth,
                    want_cache,
                };
                match read_dir_handle(q, &child_handle, scan, &mut scratch, &mut children_u16) {
                    ReadOutcome::Interrupted => {
                        if !parent_streaming {
                            out.unvisited.push(Folder {
                                root: child_root,
                                path: cur_path.clone(),
                                depth: child_depth,
                                recheck: false,
                            });
                        }
                        cur_path.pop();
                        drain_stack_unvisited(&mut stack, &cur_path, &mut out);
                        exited_early = true;
                        break;
                    }
                    ReadOutcome::Complete { all_ascii } => {
                        let child_streaming = if parent_streaming {
                            true
                        } else {
                            commit_directory(
                                scan,
                                all_ascii,
                                &scratch.names_buf,
                                used_bytes,
                                budget,
                                &mut out,
                            )
                        };
                        if !children_u16.is_empty() {
                            stack.push(DfsFrame {
                                handle: child_handle,
                                children_u16: std::mem::take(&mut children_u16),
                                cursor: 0,
                                root: child_root,
                                depth: child_depth,
                                streaming: child_streaming,
                            });
                        } else {
                            drop(child_handle);
                            cur_path.pop();
                        }
                    }
                }
            }

            {
                let mut g = queue.lock().unwrap();
                g.active -= 1;
                if exited_early || q.stopped() {
                    g.done = true;
                    cvar.notify_all();
                    return out.finish();
                }
                if g.active == 0 && g.is_empty() {
                    g.done = true;
                    cvar.notify_all();
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Index {
    walk: Walk,
    scope: Option<(Vec<PathBuf>, u8, Vec<String>)>,
    built: Option<Instant>,
}
impl Index {
    pub fn search(
        &mut self,
        p: &Preferences,
        query: &str,
        cancelled: impl Fn() -> bool + Sync,
        send: impl FnMut(Vec<Match>) + Send,
    ) {
        self.search_bounded(p, query, cancelled, send, CACHE_BYTES)
    }
    fn search_bounded(
        &mut self,
        p: &Preferences,
        query: &str,
        cancelled: impl Fn() -> bool + Sync,
        send: impl FnMut(Vec<Match>) + Send,
        budget: usize,
    ) {
        let mut roots: Vec<PathBuf> = vec![];
        for root in self::roots(p) {
            if !roots.iter().any(|r| same_root(r, &root)) {
                roots.push(root)
            }
        }
        if query.is_empty() || query.contains('\0') || roots.is_empty() || cancelled() {
            return;
        }
        let term = query.to_lowercase();
        let q = Query::new(p, &roots, term, &cancelled, send);
        if p.everything && everything::running() {
            if let Some(paths) = everything::query(&roots, &q.matcher.term) {
                for path in paths {
                    if q.stopped() {
                        break;
                    }
                    if let Some((_, root)) = roots
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| path.starts_with(r))
                        .max_by_key(|(_, r)| r.as_os_str().len())
                    {
                        let depth = path.components().count() - root.components().count();
                        if (p.max_depth == 0 || depth <= p.max_depth as usize)
                            && !path.ancestors().skip(1).any(|a| excluded(p, a))
                            && path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .is_some_and(|n| q.matcher.matches_str(n))
                            && local(&path)
                        {
                            if let Some((bytes, modified_ms)) = stat_local_file(&path) {
                                let parent = path.parent().unwrap_or(root);
                                q.add(Match {
                                    breadcrumb: breadcrumb_for_dir(root, parent),
                                    path,
                                    bytes,
                                    modified_ms,
                                });
                            }
                        }
                    }
                }
                q.finish();
                return;
            }
        }
        let fresh = self.built.is_some_and(|t| t.elapsed() < CACHE_TTL)
            && self
                .scope
                .as_ref()
                .is_some_and(|(r, d, x)| *r == roots && *d == p.max_depth && *x == p.excluded_dirs);
        if !fresh {
            self.walk = Walk::new(p, &roots);
            self.built = Some(Instant::now());
            self.scope = Some((roots.clone(), p.max_depth, p.excluded_dirs.clone()));
        } else if self.walk.nowhere.iter().any(|t| q.matcher.term.contains(t)) {
            // Every name with this term in it has the shorter one in it too.
            return;
        } else {
            lookup_all_cached(&self.walk, &q);
            self.walk.todo.extend(self.walk.spill.drain(..));
            for folder in &mut self.walk.todo {
                folder.recheck = true;
            }
        }
        if !q.stopped() && !self.walk.todo.is_empty() {
            let mut sq = SharedQueue::default();
            for folder in self.walk.todo.drain(..) {
                sq.push_folder(folder);
            }
            let used_bytes = AtomicUsize::new(self.walk.bytes);
            let mut seed_out = WorkerOutput::new();
            if sq.len() == 1 {
                // Descend single-child chains on the caller thread and only
                // spawn workers once independent branches exist.
                let mut scratch = WorkerScratch::new();
                Walk::seed_single_chain(
                    &mut sq,
                    &q,
                    &used_bytes,
                    budget,
                    &mut scratch,
                    &mut seed_out,
                );
            }

            if !sq.has_shallow() {
                q.open()
            }

            let mut outputs = vec![seed_out.finish()];
            if !q.stopped() && !sq.is_empty() {
                let max_workers = worker_count();
                let threads = if (q.max_depth == 1)
                    || (q.max_depth == 2 && sq.depth1.is_empty())
                    || (q.max_depth == 3 && sq.depth1.is_empty() && sq.depth2.is_empty())
                {
                    sq.len().min(max_workers)
                } else {
                    max_workers
                };
                let queue = Mutex::new(sq);
                let cvar = Condvar::new();
                let waiting = AtomicUsize::new(0);
                let shared_parents = AtomicUsize::new(0);
                if threads <= 1 {
                    outputs.push(Walk::worker(
                        &queue,
                        &cvar,
                        &waiting,
                        &shared_parents,
                        &used_bytes,
                        &q,
                        budget,
                    ));
                } else {
                    std::thread::scope(|scope| {
                        let mut handles = Vec::with_capacity(threads - 1);
                        for _ in 0..threads - 1 {
                            handles.push(scope.spawn(|| {
                                Walk::worker(
                                    &queue,
                                    &cvar,
                                    &waiting,
                                    &shared_parents,
                                    &used_bytes,
                                    &q,
                                    budget,
                                )
                            }));
                        }
                        outputs.push(Walk::worker(
                            &queue,
                            &cvar,
                            &waiting,
                            &shared_parents,
                            &used_bytes,
                            &q,
                            budget,
                        ));
                        for h in handles {
                            if let Ok(out) = h.join() {
                                outputs.push(out);
                            }
                        }
                    });
                }
                sq = queue.into_inner().unwrap();
            }

            self.walk.bytes = used_bytes.load(Ordering::Relaxed).min(budget);
            // Return any remaining non-streaming directories to todo in
            // priority order (depth 1 -> depth 2 -> depth 3 -> deep), dropping
            // all open directory handles before search returns.
            for item in sq
                .depth1
                .into_iter()
                .chain(sq.depth2)
                .chain(sq.depth3)
                .chain(sq.deep)
            {
                if !item.streaming {
                    self.walk.todo.push_back(item.folder);
                }
            }
            for out in outputs {
                for (all, kept) in self.walk.kept.iter_mut().zip(out.kept) {
                    all.ascii.extend(kept.ascii);
                    all.unicode.extend(kept.unicode);
                }
                self.walk.spill.extend(out.spill);
                for folder in out.unvisited {
                    if folder.depth <= 1 {
                        self.walk.todo.push_front(folder);
                    } else {
                        self.walk.todo.push_back(folder);
                    }
                }
            }
        }
        let term = q.matcher.term.clone();
        if q.finish() {
            self.walk.nowhere.push(term)
        }
    }
}
#[test]
fn native_queries_resume_and_never_hide_uncached_tails() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("proof-phase1/resume-scope");
    fs::create_dir_all(&root).unwrap();
    for i in 0..150 {
        let folder = root.join(format!("Batch{:02}", i / 10));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("Draft-{i:03}.txt")), b"draft").unwrap();
    }
    fs::write(root.join("Batch14/Résumé.txt"), b"last").unwrap();
    let mut p = Preferences {
        search_scope: SearchScopePreset::Deep,
        search_roots: vec![root.clone(), root.clone(), root.join("batch14")],
        max_depth: 0,
        ..Default::default()
    };
    let mut index = Index::default();
    let collect = |index: &mut Index, p: &Preferences, term: &str, cap| {
        let mut rows = Vec::new();
        index.search_bounded(p, term, || false, |batch| rows.extend(batch), cap);
        rows
    };
    let cancel = AtomicBool::new(false);
    index.search(
        &p,
        "draft",
        || cancel.load(Ordering::Relaxed),
        |_| cancel.store(true, Ordering::Relaxed),
    );
    assert!(cancel.load(Ordering::Relaxed));
    assert!(!index.walk.todo.is_empty());
    let hits = collect(&mut index, &p, "dRaFt", CACHE_BYTES);
    assert_eq!(hits.len(), HIT_LIMIT);
    assert!(index.walk.cached_dirs() > 0);
    let hits = collect(&mut index, &p, "RÉsumé", CACHE_BYTES);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bytes, 4);
    assert!(hits[0].modified_ms.is_some());
    assert!(index.walk.todo.is_empty());
    assert!(index.walk.spill.is_empty());
    assert_eq!(index.walk.cached_dirs(), 15);
    fs::write(root.join("Batch14/Résumé.txt"), b"changed").unwrap();
    let hits = collect(&mut index, &p, "résumé", CACHE_BYTES);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].bytes, 7);
    assert_eq!(collect(&mut index, &p, "draft-14", CACHE_BYTES).len(), 10);
    p.excluded_dirs.push("Batch14".into());
    assert!(collect(&mut index, &p, "résumé", CACHE_BYTES).is_empty());
    p.search_roots = vec![root];
    p.excluded_dirs.pop();
    assert_eq!(collect(&mut index, &p, "draft-08", 1).len(), 10);
    assert!(!index.walk.spill.is_empty());
    assert_eq!(index.walk.cached_dirs(), 0);
    assert_eq!(collect(&mut index, &p, "draft-08", 1).len(), 10);
    p.max_depth = 1;
    assert!(collect(&mut index, &p, "draft", CACHE_BYTES).is_empty());
}

#[test]
fn depth_exclusions_and_drive() {
    for path in [
        r"D:\",
        r"d:\docs",
        r"\\?\D:\",
        r"C:\..\other",
        r"\\network\share",
    ] {
        assert!(!allowed(Path::new(path)))
    }
    assert!(roots(&Preferences::default())
        .iter()
        .all(|r| r.starts_with(r"C:\Users")));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("proof-phase1/scope-test");
    for path in [
        "root.txt",
        "a/b.txt",
        "a/b/c.txt",
        "a/.GIT/x.txt",
        "node_modules/t.txt",
    ] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"").unwrap();
    }
    for (max_depth, want) in [(1, 1), (2, 2), (0, 3)] {
        let p = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![root.clone(), "D:/".into()],
            max_depth,
            ..Default::default()
        };
        assert_eq!(roots(&p), std::slice::from_ref(&root));
        let mut results = vec![];
        Index::default().search(&p, "TXT", || false, |v| results.extend(v));
        assert_eq!(results.len(), want);
    }
}

#[cfg(test)]
mod focused_tests {
    use super::*;
    use std::collections::BTreeMap;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("proof-phase1")
            .join("sable-neon-tests")
            .join(tag);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn reference_walk(
        p: &Preferences,
        roots: &[PathBuf],
        term: &str,
    ) -> BTreeMap<PathBuf, (String, u64, Option<u64>)> {
        let mut out = BTreeMap::new();
        fn visit(
            p: &Preferences,
            roots: &[PathBuf],
            root_idx: usize,
            dir: &Path,
            depth: usize,
            term: &str,
            out: &mut BTreeMap<PathBuf, (String, u64, Option<u64>)>,
        ) {
            let Ok(items) = fs::read_dir(dir) else {
                return;
            };
            for item in items.flatten() {
                let Ok(meta) = item.metadata() else {
                    continue;
                };
                if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                    continue;
                }
                if meta.is_dir() {
                    if p.max_depth != 0 && depth >= usize::from(p.max_depth) {
                        continue;
                    }
                    let path = item.path();
                    if !excluded(p, &path) && !roots.iter().any(|r| same_root(r, &path)) {
                        visit(p, roots, root_idx, &path, depth + 1, term, out);
                    }
                } else {
                    let name = item.file_name();
                    let Some(name) = name.to_str() else {
                        continue;
                    };
                    if name.to_lowercase().contains(term) {
                        let path = item.path();
                        let root = &roots[root_idx];
                        let parent = path.parent().unwrap_or(root);
                        let base = root.parent().unwrap_or(root);
                        let crumb = parent
                            .strip_prefix(base)
                            .unwrap_or(parent)
                            .iter()
                            .map(|s| s.to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("  ›  ");
                        let crumb = if crumb.is_empty() {
                            root.display().to_string()
                        } else {
                            crumb
                        };
                        let modified_ms = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|t| t.as_millis() as u64);
                        out.insert(path, (crumb, meta.len(), modified_ms));
                    }
                }
            }
        }
        for (i, root) in roots.iter().enumerate() {
            if local(root) && !root.ancestors().any(|a| excluded(p, a)) {
                visit(p, roots, i, root, 1, term, &mut out);
            }
        }
        out
    }

    fn collect_sorted(
        index: &mut Index,
        p: &Preferences,
        query: &str,
        budget: usize,
    ) -> Vec<Match> {
        let mut rows = Vec::new();
        index.search_bounded(p, query, || false, |batch| rows.extend(batch), budget);
        rows.sort_by(|a, b| a.path.cmp(&b.path));
        rows
    }

    #[test]
    fn exact_parity_path_spelling_metadata_and_warm_dedup() {
        let root = temp_root("parity");
        let files_to_create = [
            ("Top-Draft.txt", b"top".as_slice()),
            ("draft-draft.txt", b"double-match-in-one-name"),
            ("SubA/nested/deep/Cargo.toml", b"[package]"),
            ("SubA/nested/deep/extra/leaf/note-DRAFT.md", b"deep-draft"),
            ("SubB/Café/Résumé-Draft.txt", b"unicode-content"),
            ("SubB/node_modules/Draft-excluded.txt", b"skip"),
            ("SubB/.Git/Draft-excluded2.txt", b"skip"),
            ("SubC/Target/Draft-excluded3.txt", b"skip"),
        ];
        for (rel, body) in files_to_create {
            let full = root.join(rel);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(&full, body).unwrap();
        }
        // Use forward slashes in the root spelling to verify path spelling parity.
        let slash_root = PathBuf::from(root.to_string_lossy().replace('\\', "/"));
        let p = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![slash_root.clone()],
            max_depth: 0,
            everything: false,
            ..Default::default()
        };

        let mut index = Index::default();
        for query in ["draft", "CARGO.TOML", "résumé", "TXT"] {
            let want = reference_walk(&p, std::slice::from_ref(&slash_root), &query.to_lowercase());
            // First query may be cold or warm; also compare a brand-new cold Index.
            for idx in [&mut index, &mut Index::default()] {
                let got = collect_sorted(idx, &p, query, CACHE_BYTES);
                assert_eq!(got.len(), want.len(), "count mismatch for {query}");
                for row in &got {
                    let (w_crumb, w_bytes, w_mod) = want
                        .get(&row.path)
                        .unwrap_or_else(|| panic!("unexpected path {:?} for {query}", row.path));
                    assert_eq!(&row.breadcrumb, w_crumb, "breadcrumb for {:?}", row.path);
                    assert_eq!(row.bytes, *w_bytes, "bytes for {:?}", row.path);
                    assert_eq!(row.modified_ms, *w_mod, "modified_ms for {:?}", row.path);
                }
            }
        }
        // Explicitly verify draft-draft.txt appears once on warm lookup too.
        let warm_double = collect_sorted(&mut index, &p, "draft", CACHE_BYTES);
        assert_eq!(
            warm_double
                .iter()
                .filter(|m| m.path.file_name().is_some_and(|n| n == "draft-draft.txt"))
                .count(),
            1
        );
        // Deleting a cached file immediately removes it from warm results.
        fs::remove_file(root.join("draft-draft.txt")).unwrap();
        let after_del = collect_sorted(&mut index, &p, "draft-draft", CACHE_BYTES);
        assert!(after_del.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn junction_never_traversed_cold_warm_or_resumed() {
        let base = temp_root("junctions");
        let scope = base.join("scope");
        let outside = base.join("outside");
        let keep = scope.join("real");
        fs::create_dir_all(&keep).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(keep.join("local-secret.txt"), b"ok").unwrap();
        fs::write(outside.join("outside-secret.txt"), b"escape").unwrap();

        let link = scope.join("link-out");
        let status = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                link.to_str().unwrap(),
                outside.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "mklink /J failed: {:?}",
            String::from_utf8_lossy(&status.stderr)
        );
        assert!(!local(&link));
        assert!(!local(&link.join("outside-secret.txt")));
        assert!(local(&keep));
        assert!(local(&keep.join("local-secret.txt")));

        let p = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![scope.clone()],
            max_depth: 0,
            everything: false,
            ..Default::default()
        };
        let mut index = Index::default();
        let cold = collect_sorted(&mut index, &p, "secret", CACHE_BYTES);
        assert_eq!(cold.len(), 1);
        assert_eq!(cold[0].path, keep.join("local-secret.txt"));

        // Replace cached local directory `real` with a junction to `outside`.
        fs::remove_dir_all(&keep).unwrap();
        let swap = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                keep.to_str().unwrap(),
                outside.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(swap.status.success());
        assert!(!local(&keep));
        // Warm lookup must recheck local(&self.dir) and return nothing.
        let warm = collect_sorted(&mut index, &p, "secret", CACHE_BYTES);
        assert!(warm.is_empty());

        // Also test resumed walk (recheck = true) when a queued directory is swapped with a junction.
        let scope2 = base.join("scope2");
        let queued = scope2.join("z_queued");
        let first_dir = scope2.join("a_first");
        fs::create_dir_all(&queued).unwrap();
        fs::create_dir_all(&first_dir).unwrap();
        fs::write(first_dir.join("trigger.txt"), b"1").unwrap();
        fs::write(queued.join("inside-queued.txt"), b"2").unwrap();
        let p2 = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![scope2.clone()],
            max_depth: 0,
            everything: false,
            ..Default::default()
        };
        let mut idx2 = Index::default();
        // Force a queued folder via tight budget spill, then swap it with a junction before resume.
        let _ = collect_sorted(&mut idx2, &p2, "__miss__", 1);
        assert!(!idx2.walk.spill.is_empty());
        fs::remove_dir_all(&queued).unwrap();
        let swap2 = std::process::Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                queued.to_str().unwrap(),
                outside.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(swap2.status.success());
        let resumed = collect_sorted(&mut idx2, &p2, "secret", 1);
        assert!(resumed.is_empty());

        // Cleanup junctions cleanly before remove_dir_all.
        let _ = fs::remove_dir(&link);
        let _ = fs::remove_dir(&keep);
        let _ = fs::remove_dir(&queued);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn deep_dfs_cancel_resume_budget_and_ttl_refresh() {
        let root = temp_root("deep-resume");
        // Build 6-level tree so workers enter deep relative-handle DFS & work-stealing.
        let mut expected = 0usize;
        for a in 0..6 {
            for b in 0..4 {
                for c in 0..3 {
                    let dir = root
                        .join(format!("a{a}"))
                        .join(format!("b{b}"))
                        .join(format!("c{c}"))
                        .join("d0")
                        .join("e0");
                    fs::create_dir_all(&dir).unwrap();
                    for f in 0..3 {
                        fs::write(dir.join(format!("deephit-{a}-{b}-{c}-{f}.dat")), b"x").unwrap();
                        expected += 1;
                    }
                }
            }
        }
        assert!(expected > HIT_LIMIT);

        let p = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![root.clone()],
            max_depth: 0,
            everything: false,
            ..Default::default()
        };

        // Cancel early during deep DFS, then resume with hit cap, then finish whole tree.
        let mut index = Index::default();
        let stop = AtomicBool::new(false);
        index.search(
            &p,
            "deephit",
            || stop.load(Ordering::Relaxed),
            |_| stop.store(true, Ordering::Relaxed),
        );
        assert!(stop.load(Ordering::Relaxed));
        assert!(!index.walk.todo.is_empty());

        let capped = collect_sorted(&mut index, &p, "deephit", CACHE_BYTES);
        assert_eq!(capped.len(), HIT_LIMIT);

        // Now complete the walk with a miss query and check every single file is searchable.
        assert!(collect_sorted(&mut index, &p, "__never_matches__", CACHE_BYTES).is_empty());
        assert!(index.walk.todo.is_empty());
        assert!(index.walk.spill.is_empty());
        let mut found_total = 0usize;
        for a in 0..6 {
            let sub = collect_sorted(&mut index, &p, &format!("deephit-{a}-"), CACHE_BYTES);
            assert_eq!(sub.len(), 36);
            found_total += sub.len();
        }
        assert_eq!(found_total, expected);

        // Tight budget must never exceed bound and must never lose files on repeat.
        let mut tight = Index::default();
        let tight_cap = 2048usize;
        assert!(collect_sorted(&mut tight, &p, "__miss__", tight_cap).is_empty());
        assert!(tight.walk.bytes <= tight_cap);
        assert!(!tight.walk.spill.is_empty());
        assert_eq!(
            collect_sorted(&mut tight, &p, "deephit-5-", tight_cap).len(),
            36
        );

        // A name found nowhere is not walked for again while the listings
        // last, nor is a longer one that holds it. A search that was stopped
        // has not found that out.
        let late = tight.walk.spill[0].path.join("Late__MISS__.dat");
        fs::write(late, b"new").unwrap();
        assert_eq!(collect_sorted(&mut tight, &p, "late_", tight_cap).len(), 1);
        assert!(collect_sorted(&mut tight, &p, "late__miss__", tight_cap).is_empty());
        let asked = AtomicUsize::new(0);
        let stopped = || asked.fetch_add(1, Ordering::Relaxed) > 3;
        tight.search_bounded(&p, "deephit-4-", stopped, |_| {}, tight_cap);
        assert_eq!(
            collect_sorted(&mut tight, &p, "deephit-4-", tight_cap).len(),
            36
        );
        tight.built = Some(Instant::now() - CACHE_TTL - Duration::from_secs(1));
        assert_eq!(
            collect_sorted(&mut tight, &p, "late__miss__", tight_cap).len(),
            1
        );

        // Force TTL expiration and confirm newly added file is picked up on refresh.
        fs::write(root.join("fresh-after-ttl.dat"), b"new").unwrap();
        assert!(collect_sorted(&mut index, &p, "fresh-after-ttl", CACHE_BYTES).is_empty());
        index.built = Some(Instant::now() - CACHE_TTL - Duration::from_secs(1));
        assert_eq!(
            collect_sorted(&mut index, &p, "fresh-after-ttl", CACHE_BYTES).len(),
            1
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn shallow_priority_finds_root_and_shallow_matches_first() {
        let root = temp_root("priority");
        // Put a deep non-matching trap in folder `00_trap` and matches at depth 1 & 2.
        let mut trap = root.join("00_trap");
        for lvl in 0..8 {
            trap = trap.join(format!("lvl{lvl}"));
            fs::create_dir_all(&trap).unwrap();
            for i in 0..5 {
                fs::write(trap.join(format!("noise-{lvl}-{i}.txt")), b"").unwrap();
            }
        }
        fs::write(root.join("top-needle.txt"), b"1").unwrap();
        for k in 0..12 {
            let d = root.join(format!("zz_proj_{k:02}"));
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join(format!("shallow-needle-{k:02}.txt")), b"2").unwrap();
        }
        let deep_target = trap.join("deep-needle.txt");
        fs::write(&deep_target, b"3").unwrap();

        let p = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![root.clone()],
            max_depth: 0,
            everything: false,
            ..Default::default()
        };
        // The first query reads the folders and the second answers from what
        // the first one kept. Several threads share both, so ask often: a
        // folder one of them is slow over may not lose its place.
        for _ in 0..40 {
            let mut index = Index::default();
            for source in ["read", "kept"] {
                let mut order = Vec::new();
                index.search(&p, "needle", || false, |batch| order.extend(batch));
                assert_eq!(order.len(), 14);
                // Root file (depth 1) must be emitted first, and all shallow
                // depth-2 files must arrive before the depth-9 deep match.
                assert_eq!(order[0].path, root.join("top-needle.txt"), "{source}");
                assert_eq!(order.last().unwrap().path, deep_target, "{source}");
            }
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ascii_matcher_boundaries_and_handle_leak_check() {
        for needle in [
            "a",
            "ab",
            "z9",
            "_x_",
            "cargo.toml",
            "__sable_no_match_01__",
        ] {
            let m = AsciiMatcher::new(needle.as_bytes());
            for len in [
                0usize, 1, 2, 15, 16, 17, 31, 32, 33, 47, 48, 49, 63, 64, 65, 97,
            ] {
                let hay = vec![b'q'; len];
                assert_eq!(m.find_ci(&hay, 0), None, "miss len={len} needle={needle}");
                if len >= needle.len() {
                    for pos in [0, len / 2, len - needle.len()] {
                        if pos + needle.len() <= len {
                            let mut h = vec![b'q'; len];
                            for (i, &b) in needle.as_bytes().iter().enumerate() {
                                h[pos + i] = if i % 2 == 0 {
                                    b.to_ascii_uppercase()
                                } else {
                                    b
                                };
                            }
                            assert_eq!(
                                m.find_ci(&h, 0),
                                Some(pos),
                                "hit len={len} pos={pos} needle={needle}"
                            );
                        }
                    }
                }
            }
        }
        // Verify non-letter characters don't falsely fold with 0x20.
        let m_bracket = AsciiMatcher::new(b"[test]");
        assert_eq!(m_bracket.find_ci(b"{TEST}", 0), None);
        assert_eq!(m_bracket.find_ci(b"[TEST]", 0), Some(0));

        // Verify zero handle leaks across full, cancelled, and tight-budget scans.
        let root = temp_root("handles");
        for i in 0..20 {
            let d = root.join(format!("d{i:02}")).join("sub");
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join(format!("file-{i:02}.txt")), b"hi").unwrap();
        }
        let p = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![root.clone()],
            max_depth: 0,
            everything: false,
            ..Default::default()
        };
        let handle_count = || -> u32 {
            let mut n = 0u32;
            unsafe {
                let proc = windows::Win32::System::Threading::GetCurrentProcess();
                windows::Win32::System::Threading::GetProcessHandleCount(proc, &mut n).unwrap();
            }
            n
        };
        // Warm once so thread runtime / CRT handles stabilize.
        let _ = collect_sorted(&mut Index::default(), &p, "file", CACHE_BYTES);
        // Other tests open handles of their own meanwhile, some for seconds.
        // A leak is one that shows on every attempt.
        let mut growth: Vec<u32> = vec![];
        while growth.len() < 60 && !growth.iter().any(|g| *g <= 4) {
            if !growth.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let before = handle_count();
            for _ in 0..8 {
                let mut idx = Index::default();
                let _ = collect_sorted(&mut idx, &p, "__miss__", CACHE_BYTES);
                let _ = collect_sorted(&mut idx, &p, "file", CACHE_BYTES);
                let stop = AtomicBool::new(false);
                let mut idx2 = Index::default();
                idx2.search(
                    &p,
                    "file",
                    || stop.load(Ordering::Relaxed),
                    |_| stop.store(true, Ordering::Relaxed),
                );
                let _ = collect_sorted(&mut Index::default(), &p, "file", 1);
            }
            growth.push(handle_count().saturating_sub(before));
        }
        assert!(
            growth.iter().any(|g| *g <= 4),
            "handle count grew: {growth:?}"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
