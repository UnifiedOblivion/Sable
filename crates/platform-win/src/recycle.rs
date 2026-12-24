//! The Recycle Bin, one allowed drive at a time.
//!
//! Windows lets a caller ask about "every drive at once" by passing no
//! root. Some drives are left alone, a failing one above all, so nothing
//! here can pass no root: every call goes through `root()`, which hands
//! back the text of one allowed fixed drive or nothing at all.
use super::*;
use std::path::{Path, PathBuf};
use windows::{
    core::HSTRING,
    Win32::{
        Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_REPARSE_POINT},
        System::Com::*,
        UI::Shell::{Common::ITEMIDLIST, *},
    },
};

/// What the bin holds across the allowed drives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bin {
    pub items: u64,
    pub bytes: u64,
}
impl Bin {
    pub fn full(self) -> bool {
        self.items > 0
    }
    /// `Empty`, `1 item`, `24 items`.
    pub fn count(self) -> String {
        match self.items {
            0 => "Empty".into(),
            1 => "1 item".into(),
            n => format!("{n} items"),
        }
    }
}
/// The text of a drive root the bin may be asked about: an allowed, fixed
/// drive written `X:\`. One that is left alone, an empty path and anything
/// that is not a bare drive root give nothing, and the caller then makes no
/// call.
fn root(drive: &Path) -> Option<HSTRING> {
    if !files::drive_root(drive) {
        return None;
    }
    let text = HSTRING::from(drive.as_os_str());
    // 3 is a fixed drive. A removable or network root is not asked either.
    (!text.is_empty() && unsafe { GetDriveTypeW(&text) } == 3).then_some(text)
}
/// The drives whose bins are counted and emptied.
pub fn roots() -> Vec<PathBuf> {
    files::drives()
        .into_iter()
        .filter(|d| files::drive_root(d))
        .collect()
}
fn query_root(drive: &Path) -> Option<Bin> {
    let root = root(drive)?;
    let _own = Apartment::enter();
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    unsafe { SHQueryRecycleBinW(&root, &mut info).ok()? };
    Some(Bin {
        items: info.i64NumItems.max(0) as u64,
        bytes: info.i64Size.max(0) as u64,
    })
}
/// Count what the bin holds, drive by drive. Reading changes nothing.
pub fn query() -> Bin {
    roots()
        .iter()
        .filter_map(|d| query_root(d))
        .fold(Bin::default(), |a, b| Bin {
            items: a.items + b.items,
            bytes: a.bytes + b.bytes,
        })
}
fn empty_root(drive: &Path) -> bool {
    let Some(root) = root(drive).filter(|_| hardware::armed()) else {
        return false;
    };
    let _own = Apartment::enter();
    // No confirmation or progress window of its own: the Dock asked.
    unsafe { SHEmptyRecycleBinW(None, &root, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI).is_ok() }
}
/// Empty the bin of every allowed drive that holds something. Runs only in
/// an armed process: a proof or a test changes nothing.
pub fn empty() -> bool {
    if !hardware::armed() {
        return false;
    }
    let mut ok = true;
    for drive in roots() {
        // An empty bin reports an error when emptied, so it is left alone.
        if query_root(&drive).is_some_and(Bin::full) {
            ok &= empty_root(&drive)
        }
    }
    ok
}

/// Whether dropped paths may be offered to the bin at all. No disk is
/// read: this runs while the pointer is still moving.
pub fn offered(paths: &[PathBuf]) -> bool {
    !paths.is_empty()
        && paths
            .iter()
            .all(|p| files::allowed(p) && p.parent().is_some())
}
/// The most entries one dropped folder is checked through.
const WALK: usize = 50_000;
/// Whether one path may go to the bin: on an allowed drive, reached
/// through no link, and holding no link that could lead off it. A folder
/// too large to check within `WALK` entries is refused.
pub fn accepted(path: &Path) -> bool {
    if !files::local(path) || path.parent().is_none() {
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_dir() {
        return true;
    }
    let mut budget = WALK;
    let mut pending = vec![path.to_owned()];
    while let Some(dir) = pending.pop() {
        let Ok(items) = std::fs::read_dir(&dir) else {
            return false;
        };
        for item in items {
            use std::os::windows::fs::MetadataExt;
            let Ok(item) = item else { return false };
            let Ok(meta) = item.metadata() else {
                return false;
            };
            if budget == 0 || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                return false;
            }
            budget -= 1;
            if meta.is_dir() {
                pending.push(item.path())
            }
        }
    }
    true
}
struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) }
    }
}
/// Whether the user turned off "Display delete confirmation dialog".
fn no_confirm() -> bool {
    let mut state = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut state), SSF_NOCONFIRMRECYCLE, false) };
    // fNoConfirmRecycle is the third bit of the first field.
    let bits = state._bitfield1;
    bits & 4 != 0
}
/// Move paths to the Recycle Bin, as Explorer would: undoable, with the
/// warning Windows shows for a file too large for the bin, and with the
/// confirmation the user chose to keep. Call on a worker thread: it sets
/// up its own apartment. Every path must pass `accepted`, or nothing is
/// moved. Runs only in an armed process.
pub fn recycle(paths: &[PathBuf], owner: HWND) -> bool {
    if !hardware::armed() || paths.is_empty() || !paths.iter().all(|p| accepted(p)) {
        return false;
    }
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return false;
        }
        let done = (|| -> Result<bool> {
            let pidls: Vec<Pidl> = paths
                .iter()
                .map(|p| Pidl(ILCreateFromPathW(&HSTRING::from(p.as_os_str()))))
                .collect();
            if pidls.iter().any(|p| p.0.is_null()) {
                return Ok(false);
            }
            let raw: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| p.0.cast_const()).collect();
            let items = SHCreateShellItemArrayFromIDLists(&raw)?;
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            let mut flags =
                FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING | FOFX_ADDUNDORECORD;
            if no_confirm() {
                flags |= FOF_NOCONFIRMATION
            }
            op.SetOperationFlags(flags)?;
            if !owner.is_invalid() {
                op.SetOwnerWindow(owner)?
            }
            op.DeleteItems(&items)?;
            let _turn = turn::Turn::take(|| true);
            op.PerformOperations()?;
            Ok(!op.GetAnyOperationsAborted()?.as_bool())
        })()
        .unwrap_or(false);
        CoUninitialize();
        done
    }
}

/// Tells a window when the bin changes, through the shell's own change
/// messages. Nothing is polled and no drive is watched: the shell reports
/// what it did. The registration ends when this is dropped.
pub struct Watch(u32);
impl Watch {
    pub fn new(window: HWND, message: u32) -> Option<Self> {
        unsafe {
            let pidl = Pidl(SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, None).ok()?);
            let entry = SHChangeNotifyEntry {
                pidl: pidl.0,
                fRecursive: true.into(),
            };
            // Shell-level only: an interrupt-level watch would open the
            // bin's folder on every drive.
            let id = SHChangeNotifyRegister(
                window,
                SHCNRF_SOURCE(SHCNRF_ShellLevel.0 | SHCNRF_NewDelivery.0),
                (SHCNE_DISKEVENTS.0 | SHCNE_UPDATEIMAGE.0) as i32,
                message,
                1,
                &entry,
            );
            (id != 0).then_some(Self(id))
        }
    }
    /// Take one delivery of the message. Every delivery must be taken, or
    /// the shell keeps the memory it shared for it.
    pub fn take(wparam: WPARAM, lparam: LPARAM) -> u32 {
        unsafe {
            let mut event = 0i32;
            let mut pidls: *mut *mut ITEMIDLIST = std::ptr::null_mut();
            let lock = SHChangeNotification_Lock(
                HANDLE(wparam.0 as _),
                lparam.0 as u32,
                Some(&mut pidls),
                Some(&mut event),
            );
            if lock.is_invalid() {
                return 0;
            }
            let _ = SHChangeNotification_Unlock(lock);
            event as u32
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SHChangeNotifyDeregister(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The failing drive is never named to the shell: no root text exists
    /// for it, for an empty path, or for anything that is not a bare root.
    #[test]
    fn bin_never_names_the_excluded_drive() {
        for path in [
            r"D:\",
            r"d:\",
            "D:",
            "",
            r"\\?\D:\",
            r"D:\$Recycle.Bin",
            r"C:\Users",
            r"C:",
            r"\\server\share\",
            r"C:\..\D:\",
        ] {
            assert!(root(Path::new(path)).is_none(), "{path}");
            assert_eq!(query_root(Path::new(path)), None, "{path}");
            assert!(!empty_root(Path::new(path)), "{path}");
        }
        let roots = roots();
        assert!(!roots.is_empty());
        for drive in &roots {
            let text = root(drive).expect("an allowed fixed drive");
            let text = text.to_string();
            assert_eq!(text.len(), 3);
            assert!(text.ends_with(r":\") && !text.eq_ignore_ascii_case(r"D:\"));
            // A real read of an allowed drive answers.
            assert!(query_root(drive).is_some(), "{drive:?}");
        }
        // The total is the sum of the allowed drives and nothing else.
        let sum: u64 = roots
            .iter()
            .filter_map(|d| query_root(d))
            .map(|b| b.items)
            .sum();
        let total = query();
        // Another program may recycle a file between the two reads.
        assert!(total.items.abs_diff(sum) <= 8, "{total:?} {sum}");
        assert_eq!(Bin::default().count(), "Empty");
        assert_eq!(Bin { items: 1, bytes: 9 }.count(), "1 item");
        assert_eq!(
            Bin {
                items: 24,
                bytes: 9
            }
            .count(),
            "24 items"
        );
        assert!(!Bin::default().full() && Bin { items: 1, bytes: 0 }.full());
    }
    /// A count made on a thread with no apartment of its own, while other
    /// threads open and close theirs. The last apartment to close unloads
    /// the shell's libraries, and a count still running in one of them took
    /// the whole program down.
    #[test]
    fn a_count_outlives_the_apartments_of_other_threads() {
        let drive = roots().into_iter().next().expect("an allowed fixed drive");
        let until = std::time::Instant::now() + std::time::Duration::from_millis(2000);
        let more = || std::time::Instant::now() < until;
        std::thread::scope(|threads| {
            for _ in 0..3 {
                threads.spawn(|| {
                    while more() {
                        assert!(query_root(&drive).is_some());
                    }
                });
            }
            threads.spawn(|| {
                let path = HSTRING::from(std::env::current_exe().unwrap().as_os_str());
                while more() {
                    unsafe {
                        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
                        let item: Result<IShellItem> = SHCreateItemFromParsingName(&path, None);
                        drop(item);
                        CoUninitialize();
                    }
                }
            });
        });
    }
    /// A test process is never armed: emptying and deleting do nothing.
    #[test]
    fn unarmed_changes_nothing() {
        assert!(!hardware::armed());
        let before = query();
        assert!(!empty());
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("recycle-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        let file = dir.join("inner").join("kept.txt");
        std::fs::write(&file, b"kept").unwrap();
        let file = file.canonicalize().unwrap();
        let file = PathBuf::from(
            file.to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_string(),
        );
        assert!(accepted(&file));
        assert!(!recycle(std::slice::from_ref(&file), HWND::default()));
        assert!(file.exists());
        assert!(query().items.abs_diff(before.items) <= 8);
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn drops_are_checked() {
        let on = |s: &str| vec![PathBuf::from(s)];
        assert!(offered(&on(r"C:\Users\me\file.txt")));
        assert!(!offered(&[]));
        for path in [
            r"D:\file.txt",
            r"d:\folder",
            r"C:\",
            r"\\server\share\file",
            r"relative\file",
            r"C:\a\..\b",
        ] {
            assert!(!offered(&on(path)), "{path}");
            assert!(!accepted(Path::new(path)), "{path}");
        }
        // One bad path refuses the whole drop.
        assert!(!offered(&[
            PathBuf::from(r"C:\Users\me\file.txt"),
            PathBuf::from(r"D:\file.txt"),
        ]));
        assert!(!recycle(&on(r"D:\file.txt"), HWND::default()));
        // A path that is not there is not accepted.
        assert!(!accepted(Path::new(r"C:\no\such\obsidian\file.txt")));
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("recycle-check-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("a/b/c.txt"), b"").unwrap();
        let dir = dir.canonicalize().unwrap();
        let dir = PathBuf::from(
            dir.to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_string(),
        );
        assert!(accepted(&dir) && accepted(&dir.join("a/b/c.txt")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
