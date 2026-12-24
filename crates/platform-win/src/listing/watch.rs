//! Hearing that a folder changed.
//!
//! NTFS and ReFS keep a journal of every change on the drive, and any user
//! may read whose folder each one was in. One reader serves every window
//! that shows the drive and holds nothing open but the drive itself: a
//! watched folder can be renamed, moved and deleted, and so can those above
//! it. Elsewhere Windows is asked about the folder, which holds it open, so
//! that watch ends the moment the user acts on it or its drive wants to go.
//!
//! What is heard is only that something changed. The folder is then read
//! again and compared, so nothing can be missed or half known.
use super::{read::Open, *};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::Duration,
};
use windows::{
    core::{Owned, PCWSTR},
    Win32::{
        Storage::FileSystem::*,
        System::{Ioctl::*, Threading::*, IO::*},
    },
};

/// Changes that come together are told together.
const GATHER: Duration = Duration::from_millis(60);
/// How long the reader rests after a look that found nothing for anyone,
/// while a window is in use and while none is. A busy drive changes a
/// hundred times a second, and none of it may be of interest.
const REST: (Duration, Duration) = (Duration::from_millis(250), Duration::from_millis(1000));

type Tell = Arc<dyn Fn() + Send + Sync>;
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}
/// Whether any window is in use. The reader looks less often while none is.
static IN_USE: AtomicBool = AtomicBool::new(true);
pub fn watch_closely(on: bool) {
    IN_USE.store(on, Ordering::Relaxed)
}

/// An event of Windows' that a waiting thread is woken by.
struct Bell(Owned<HANDLE>);
unsafe impl Send for Bell {}
unsafe impl Sync for Bell {}
impl Bell {
    fn new() -> Option<Self> {
        unsafe { CreateEventW(None, true, false, None).ok() }
            .map(|h| Self(unsafe { Owned::new(h) }))
    }
    fn ring(&self) {
        unsafe {
            let _ = SetEvent(*self.0);
        }
    }
    /// Rest, unless it rings.
    fn rests(&self, time: Duration) -> bool {
        unsafe { WaitForSingleObject(*self.0, time.as_millis() as u32) == WAIT_TIMEOUT }
    }
}
/// A folder is watched for as long as this lives.
pub struct Watch(Kind);
enum Kind {
    Journal { drive: Arc<Drive>, number: u64 },
    Folder(Arc<Bell>),
}
impl Drop for Watch {
    fn drop(&mut self) {
        match &self.0 {
            Kind::Folder(stop) => stop.ring(),
            Kind::Journal { drive, number } => {
                let mut all = held(&DRIVES);
                let mut folders = held(&drive.folders);
                folders.retain(|(n, ..)| n != number);
                if folders.is_empty() {
                    drive.stop.ring();
                    all.retain(|_, d| !Arc::ptr_eq(d, drive))
                }
            }
        }
    }
}
/// One drive's journal and who listens to it.
struct Drive {
    stop: Bell,
    folders: Mutex<Vec<(u64, u64, Tell)>>,
}
static DRIVES: Mutex<std::collections::BTreeMap<u64, Arc<Drive>>> =
    Mutex::new(std::collections::BTreeMap::new());

/// Watch a folder that was just read. `tell` is called on a thread of the
/// watch, after any change in it, and may not wait. None where the folder
/// cannot be watched. `since` is what [`written`] said before the folder was
/// read: what came between that and the watch is told of too.
pub fn watch(
    path: &Path,
    at: Option<Whereabouts>,
    since: Option<i64>,
    tell: impl Fn() + Send + Sync + 'static,
) -> Option<Watch> {
    waits::may();
    if kept_out(path) {
        return None;
    }
    let tell: Tell = Arc::new(tell);
    if let Some(watch) = at.and_then(|at| by_journal(path, at, tell.clone())) {
        if written(path) != since {
            tell()
        }
        return Some(watch);
    }
    by_folder(path, since, tell)
}
/// When a folder last had something come, go or change its name.
pub fn written(path: &Path) -> Option<i64> {
    waits::may();
    if kept_out(path) {
        return None;
    }
    let name = verbatim(path);
    let mut found = WIN32_FILE_ATTRIBUTE_DATA::default();
    unsafe {
        GetFileAttributesExW(
            PCWSTR(name.as_ptr()),
            GetFileExInfoStandard,
            (&raw mut found).cast(),
        )
        .ok()?
    }
    let t = found.ftLastWriteTime;
    Some((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64)
}
fn by_journal(path: &Path, at: Whereabouts, tell: Tell) -> Option<Watch> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut all = held(&DRIVES);
    // A watch ends on the thread of a window, which takes this lock. So a
    // drive is never waited for while it is held.
    let mut journal = None;
    if !all.contains_key(&at.volume) {
        drop(all);
        journal = Some(Journal::open(path)?);
        all = held(&DRIVES)
    }
    let drive = match all.get(&at.volume) {
        Some(drive) => drive.clone(),
        None => {
            let journal = journal?;
            let drive = Arc::new(Drive {
                stop: Bell::new()?,
                folders: Default::default(),
            });
            let reader = drive.clone();
            std::thread::Builder::new()
                .name("sable-files-journal".into())
                .stack_size(256 * 1024)
                .spawn(move || journal.follow(&reader))
                .ok()?;
            all.insert(at.volume, drive.clone());
            drive
        }
    };
    held(&drive.folders).push((number, at.id, tell));
    Some(Watch(Kind::Journal { drive, number }))
}

/// Ask a drive for something, and wait until it answers or the bell rings.
fn ask<I, O>(
    drive: &Open,
    code: u32,
    input: Option<&I>,
    out: &mut [O],
    done: &Bell,
    stop: Option<&Bell>,
) -> std::result::Result<usize, WIN32_ERROR> {
    let mut over = OVERLAPPED {
        hEvent: *done.0,
        ..Default::default()
    };
    let mut n = 0;
    unsafe {
        let asked = DeviceIoControl(
            drive.0,
            code,
            input.map(|i| (i as *const I).cast()),
            input.map_or(0, |_| size_of::<I>() as u32),
            Some(out.as_mut_ptr().cast()),
            size_of_val(out) as u32,
            None,
            Some(&mut over),
        );
        if asked.is_err() && GetLastError() != ERROR_IO_PENDING {
            return Err(GetLastError());
        }
        if let Some(stop) = stop {
            if WaitForMultipleObjects(&[*stop.0, *done.0], false, INFINITE) == WAIT_OBJECT_0 {
                let _ = CancelIoEx(drive.0, Some(&over));
            }
        }
        // The drive writes into `out` and `over` until this says it is done.
        match GetOverlappedResult(drive.0, &over, &mut n, true) {
            Ok(()) => Ok(n as usize),
            Err(_) => Err(GetLastError()),
        }
    }
}
struct Journal {
    drive: Open,
    done: Bell,
    id: u64,
    next: i64,
}
unsafe impl Send for Journal {}
impl Journal {
    fn open(path: &Path) -> Option<Self> {
        let name = verbatim(path);
        let mut root = [0u16; 300];
        unsafe {
            GetVolumePathNameW(PCWSTR(name.as_ptr()), &mut root).ok()?;
        }
        // With its last backslash the name is the drive's top folder, and
        // without it the drive.
        let mut volume = [0u16; 64];
        unsafe {
            GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut volume).ok()?;
        }
        let end = volume.iter().position(|u| *u == 0)?.checked_sub(1)?;
        volume[end] = 0;
        // Nothing but the right to pass through: more is an administrator's.
        let drive = Open(unsafe {
            CreateFileW(
                PCWSTR(volume.as_ptr()),
                FILE_TRAVERSE.0 | SYNCHRONIZE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                None,
            )
            .ok()?
        });
        let done = Bell::new()?;
        let mut state = [USN_JOURNAL_DATA_V0::default()];
        ask::<(), _>(
            &drive,
            FSCTL_QUERY_USN_JOURNAL,
            None,
            &mut state,
            &done,
            None,
        )
        .ok()?;
        let journal = Self {
            drive,
            done,
            id: state[0].UsnJournalID,
            next: state[0].NextUsn,
        };
        // Windows before 1709 has no such call for a plain user.
        let mut buffer = [0u64; 512];
        journal.read(&mut buffer, 0, None).ok()?;
        Some(journal)
    }
    fn read(
        &self,
        buffer: &mut [u64],
        wait: u64,
        stop: Option<&Bell>,
    ) -> std::result::Result<usize, WIN32_ERROR> {
        let what = USN_REASON_FILE_CREATE
            | USN_REASON_FILE_DELETE
            | USN_REASON_RENAME_OLD_NAME
            | USN_REASON_RENAME_NEW_NAME
            | USN_REASON_BASIC_INFO_CHANGE
            | USN_REASON_CLOSE;
        let input = READ_USN_JOURNAL_DATA_V1 {
            StartUsn: self.next,
            ReasonMask: what,
            ReturnOnlyOnClose: 0,
            Timeout: 0,
            BytesToWaitFor: wait,
            UsnJournalID: self.id,
            MinMajorVersion: 2,
            MaxMajorVersion: 3,
        };
        let mut again = 3;
        loop {
            let answer = ask(
                &self.drive,
                FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                Some(&input),
                buffer,
                &self.done,
                stop,
            );
            // On a busy drive Windows refuses a good buffer now and then, and
            // takes it the next time. Nothing is missed: the place to read
            // from is the same.
            if again > 0 && matches!(answer, Err(ERROR_INVALID_USER_BUFFER)) {
                again -= 1;
                continue;
            }
            return answer;
        }
    }
    /// Until nobody listens any more.
    fn follow(mut self, drive: &Drive) {
        let mut buffer = vec![0u64; 32 * 1024 / 8];
        let mut rest = GATHER;
        loop {
            // Sleep until the drive changes. Then take all there is: a busy
            // drive writes more in one rest than a buffer holds.
            let mut found = self.read(&mut buffer, 1, Some(&drive.stop));
            let mut seen: HashSet<u64> = HashSet::new();
            while let Ok(n) = found {
                if !drive.stop.rests(Duration::ZERO) {
                    return;
                }
                let before = self.next;
                if n >= 8 {
                    self.next = buffer[0] as i64;
                    let folders = held(&drive.folders);
                    records(&buffer, n, |own, parent| {
                        // In it, or the folder itself was moved or removed.
                        for (_, id, _) in folders.iter() {
                            if *id == parent || *id == own {
                                seen.insert(*id);
                            }
                        }
                    })
                }
                if self.next == before {
                    break;
                }
                found = self.read(&mut buffer, 0, None)
            }
            if !drive.stop.rests(Duration::ZERO) {
                return;
            }
            // Two windows may show the same folder.
            let mut hit: Vec<Tell> = held(&drive.folders)
                .iter()
                .filter(|(_, id, _)| seen.contains(id))
                .map(|(_, _, tell)| tell.clone())
                .collect();
            match found {
                Ok(_) => {}
                // It wrapped, or was made anew: anything may have changed.
                Err(_) => {
                    hit = held(&drive.folders).iter().map(|f| f.2.clone()).collect();
                    let mut state = [USN_JOURNAL_DATA_V0::default()];
                    let asked = ask::<(), _>(
                        &self.drive,
                        FSCTL_QUERY_USN_JOURNAL,
                        None,
                        &mut state,
                        &self.done,
                        None,
                    );
                    if asked.is_err() {
                        // The drive is going. Each window finds that out as
                        // it reads its folder again.
                        hit.iter().for_each(|tell| tell());
                        return;
                    }
                    self.id = state[0].UsnJournalID;
                    self.next = state[0].NextUsn
                }
            }
            if hit.is_empty() {
                let most = if IN_USE.load(Ordering::Relaxed) {
                    REST.0
                } else {
                    REST.1
                };
                rest = (rest * 2).min(most)
            } else {
                hit.iter().for_each(|tell| tell());
                rest = GATHER
            }
            if !drive.stop.rests(rest) {
                return;
            }
        }
    }
}
/// Hand over the number of each file that changed and that of its folder.
fn records(buffer: &[u64], end: usize, mut f: impl FnMut(u64, u64)) {
    let bytes =
        unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size_of_val(buffer)) };
    let bytes = &bytes[..end.min(bytes.len())];
    let long = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let mut p = 8;
    while p + 60 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[p..p + 4].try_into().unwrap()) as usize;
        // The third version has numbers of 16 bytes, and the second of 8.
        let parent = if bytes[p + 4] == 3 { p + 24 } else { p + 16 };
        f(long(p + 8), long(parent));
        if len < 8 {
            break;
        }
        p += len
    }
}

/// Ask Windows about one folder. Over a network only the older form works.
fn by_folder(path: &Path, since: Option<i64>, tell: Tell) -> Option<Watch> {
    let stop = Arc::new(Bell::new()?);
    let (path, bell) = (path.to_owned(), stop.clone());
    std::thread::Builder::new()
        .name("sable-files-watch".into())
        .stack_size(256 * 1024)
        .spawn(move || listen(path, since, &bell, &tell))
        .ok()?;
    Some(Watch(Kind::Folder(stop)))
}
fn listen(path: PathBuf, since: Option<i64>, stop: &Bell, tell: &Tell) -> Option<()> {
    let name = verbatim(&path);
    let folder = Open(unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            None,
        )
        .ok()?
    });
    let done = Bell::new()?;
    // Over 64 KiB no server takes it.
    let mut buffer = vec![0u64; 64 * 1024 / 8];
    let mut first = true;
    loop {
        let mut over = OVERLAPPED {
            hEvent: *done.0,
            ..Default::default()
        };
        let mut n = 0;
        let gone = unsafe {
            ReadDirectoryChangesW(
                folder.0,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer[..]) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                None,
                Some(&mut over),
                None,
            )
            .ok()?;
            // From here on nothing is missed.
            if std::mem::take(&mut first) && written(&path) != since {
                tell()
            }
            if WaitForMultipleObjects(&[*stop.0, *done.0], false, INFINITE) == WAIT_OBJECT_0 {
                let _ = CancelIoEx(folder.0, Some(&over));
            }
            GetOverlappedResult(folder.0, &over, &mut n, true).is_err()
        };
        if !stop.rests(Duration::ZERO) {
            return None;
        }
        // More than the buffer holds comes as nothing at all, and means the
        // same: read it again.
        tell();
        if gone || !stop.rests(GATHER) {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Scratch, *};
    use std::{
        sync::{atomic::AtomicUsize, mpsc},
        time::Instant,
    };

    fn wait_for(told: &mpsc::Receiver<()>) -> bool {
        told.recv_timeout(Duration::from_secs(5)).is_ok()
    }
    fn quiet(told: &mpsc::Receiver<()>) {
        while told.recv_timeout(Duration::from_millis(500)).is_ok() {}
    }
    fn whereabouts(dir: &Path) -> Option<Whereabouts> {
        read(dir, &AtomicBool::new(false), |_| ()).unwrap().1
    }
    static ALONE: Mutex<()> = Mutex::new(());

    #[test]
    fn both_ways_hear_of_every_kind_of_change() {
        let _alone = held(&ALONE);
        for journal in [true, false] {
            let dir = Scratch::new("watch");
            let other = Scratch::new("watch-other");
            let at = whereabouts(&dir).filter(|_| journal);
            let (send, told) = mpsc::channel();
            // A file that came after the folder was read, before the watch.
            let since = written(&dir);
            std::thread::sleep(Duration::from_millis(20));
            dir.file("early.txt", 1);
            let watch = watch(&dir, at, since, move || {
                let _ = send.send(());
            })
            .unwrap();
            assert_eq!(matches!(watch.0, Kind::Journal { .. }), journal);
            assert!(wait_for(&told), "came before the watch, journal {journal}");
            quiet(&told);
            let file = dir.file("one.txt", 1);
            assert!(wait_for(&told), "made, journal {journal}");
            quiet(&told);
            std::fs::write(&file, b"more than before").unwrap();
            assert!(wait_for(&told), "written, journal {journal}");
            quiet(&told);
            std::fs::rename(&file, dir.join("two.txt")).unwrap();
            assert!(wait_for(&told), "renamed, journal {journal}");
            quiet(&told);
            other.file("elsewhere.txt", 1);
            assert!(told.recv_timeout(Duration::from_millis(600)).is_err());
            std::fs::remove_file(dir.join("two.txt")).unwrap();
            assert!(wait_for(&told), "deleted, journal {journal}")
        }
    }
    #[test]
    fn a_watched_folder_and_those_above_it_can_be_moved() {
        let _alone = held(&ALONE);
        let dir = Scratch::new("watch-move");
        let inner = dir.join("above").join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let heard = count.clone();
        let _watch = watch(&inner, whereabouts(&inner), written(&inner), move || {
            heard.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        std::fs::rename(dir.join("above"), dir.join("moved")).unwrap();
        std::fs::rename(
            dir.join("moved").join("inner"),
            dir.join("moved").join("new"),
        )
        .unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while count.load(Ordering::Relaxed) == 0 {
            assert!(Instant::now() < end, "the folder's own move was not heard");
            std::thread::sleep(Duration::from_millis(10))
        }
    }
    #[test]
    fn the_last_window_takes_the_reader_with_it() {
        // Other tests may listen to the same drive at the same time.
        let _alone = held(&ALONE);
        let dir = Scratch::new("watch-end");
        let at = whereabouts(&dir).unwrap();
        let one = watch(&dir, Some(at), written(&dir), || ()).unwrap();
        let two = watch(&dir, Some(at), written(&dir), || ()).unwrap();
        let Kind::Journal { drive, .. } = &one.0 else {
            panic!("no journal on this drive")
        };
        let drive = Arc::downgrade(drive);
        drop(one);
        assert!(drive.strong_count() > 0);
        drop(two);
        let end = Instant::now() + Duration::from_secs(5);
        while drive.strong_count() > 0 {
            assert!(Instant::now() < end, "the reader is still there");
            std::thread::sleep(Duration::from_millis(5))
        }
    }
}
