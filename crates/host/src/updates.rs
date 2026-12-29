//! GitHub stable releases. The settings page can request actions but can
//! never choose the download URL, hash, local path or executable arguments.
use super::{native, App};
use fileops::{guard::Guard, sys::Sys};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Write},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc, Arc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HANDLE, LPARAM, WAIT_OBJECT_0, WPARAM},
        Networking::WinHttp::*,
        Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE},
        Storage::FileSystem::MoveFileW,
        System::Threading::{
            GetCurrentThreadId, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
        },
        UI::WindowsAndMessaging::{PostQuitMessage, PostThreadMessageW},
    },
};

mod way;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "UnifiedOblivion/Sable";
const LIMIT: usize = 64 * 1024 * 1024;
const PARENT: &str = "SABLE_RESTART_PARENT";
type Outcome<T> = Result<T, &'static str>;
const NETWORK: &str = "Can’t reach GitHub. Check your connection and try again.";
const INVALID: &str = "GitHub didn’t provide a verifiable sable.exe for this release.";
/// On the Notch, when the restart waits for files. The page says more.
const WAITS: &str = "The update waits for your files";
/// Nobody seems to change files, and nothing could keep somebody from it.
const NO_TURN: &str = "Update didn’t start because Sable couldn’t check whether files are being changed. Your current version is unchanged. Try again.";
const MISMATCH: &str = "The download didn’t match the release. Your current version is unchanged.";

#[derive(Clone, Debug, PartialEq)]
struct Release {
    tag: String,
    notes: String,
    size: usize,
    digest: String,
}

fn version(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut result = [0; 3];
    for v in &mut result {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) || part.len() > 1 && part.starts_with('0') {
            return None;
        }
        *v = part.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}
fn parse(body: &[u8], current: &str) -> Outcome<Option<Release>> {
    let data: Value = serde_json::from_slice(body).map_err(|_| INVALID)?;
    if data["draft"] != false || data["prerelease"] != false {
        return Err(INVALID);
    }
    let tag = data["tag_name"].as_str().ok_or(INVALID)?;
    if version(tag).ok_or(INVALID)? <= version(current).ok_or(INVALID)? {
        return Ok(None);
    }
    let mut files = data["assets"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .filter(|a| a["name"] == "sable.exe");
    let asset = files.next().ok_or(INVALID)?;
    if files.next().is_some()
        || asset["state"] != "uploaded"
        || asset["browser_download_url"]
            != format!("https://github.com/{REPO}/releases/download/{tag}/sable.exe")
    {
        return Err(INVALID);
    }
    let size = asset["size"]
        .as_u64()
        .filter(|x| (512..=LIMIT as u64).contains(x))
        .ok_or(INVALID)? as usize;
    let digest = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(INVALID)?;
    let notes = data["body"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(3200)
        .collect();
    Ok(Some(Release {
        tag: tag.to_owned(),
        notes,
        size,
        digest: digest.to_ascii_lowercase(),
    }))
}

fn digest(data: &[u8]) -> Outcome<String> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }
        .ok()
        .map_err(|_| MISMATCH)?;
    Ok(out.iter().map(|x| format!("{x:02x}")).collect())
}
fn verify(release: &Release, data: &[u8]) -> Outcome<()> {
    if data.len() != release.size || !data.starts_with(b"MZ") || digest(data)? != release.digest {
        return Err(MISMATCH);
    }
    let pe = u32::from_le_bytes(data.get(60..64).ok_or(MISMATCH)?.try_into().unwrap()) as usize;
    let header = data.get(pe..).and_then(|s| s.get(..26)).ok_or(MISMATCH)?;
    let machine = u16::from_le_bytes([header[4], header[5]]);
    if &header[..4] != b"PE\0\0"
        || machine
            != if cfg!(target_arch = "aarch64") {
                0xaa64
            } else {
                0x8664
            }
        || header[22] & 2 == 0
        || header[23] & 0x20 != 0
        || header[24..26] != [0x0b, 0x02]
    {
        return Err("This update doesn’t match your Windows architecture.");
    }
    Ok(())
}

struct Internet(*mut std::ffi::c_void);
impl Internet {
    fn new(h: *mut std::ffi::c_void) -> Outcome<Self> {
        if h.is_null() {
            Err(NETWORK)
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn get(host: &str, path: &str, limit: usize, progress: impl Fn(usize)) -> Outcome<Vec<u8>> {
    unsafe {
        let session = Internet::new(WinHttpOpen(
            w!("Sable-Windows-Updater"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 6000, 6000, 10000, 20000).map_err(|_| NETWORK)?;
        let conn = Internet::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let req = Internet::new(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
        ))?;
        // GitHub redirects assets to its CDN. Never permit an HTTPS downgrade.
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy.to_ne_bytes()),
        )
        .map_err(|_| NETWORK)?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(|_| NETWORK)?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|_| NETWORK)?;
        let mut status = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut 4,
            std::ptr::null_mut(),
        )
        .map_err(|_| NETWORK)?;
        match status {
            200 => {}
            403 | 429 => return Err("GitHub has paused requests. Try again later."),
            404 if host == "api.github.com" => {
                return Err("GitHub has no accessible stable release. Check again later.")
            }
            404 => return Err("The release is unavailable. Check for updates again."),
            _ => return Err(NETWORK),
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 32768];
        loop {
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)
                .map_err(|_| NETWORK)?;
            if n == 0 {
                return Ok(data);
            }
            if data.len() + n as usize > limit {
                return Err(MISMATCH);
            }
            data.extend_from_slice(&buf[..n as usize]);
            progress(data.len());
        }
    }
}
fn latest(current: &str) -> Outcome<Option<Release>> {
    parse(
        &get(
            "api.github.com",
            &format!("/repos/{REPO}/releases/latest"),
            1024 * 1024,
            |_| {},
        )?,
        current,
    )
}
fn download(release: &Release, progress: impl Fn(usize)) -> Outcome<Vec<u8>> {
    let data = get(
        "github.com",
        &format!("/{REPO}/releases/download/{}/sable.exe", release.tag),
        release.size,
        progress,
    )?;
    verify(release, &data)?;
    Ok(data)
}

fn move_unused(from: &Path, to: &Path) -> io::Result<()> {
    unsafe {
        MoveFileW(
            &HSTRING::from(from.as_os_str()),
            &HSTRING::from(to.as_os_str()),
        )
    }
    .map_err(io::Error::other)
}
fn stage(exe: &Path, release: &Release, data: &[u8]) -> Outcome<PathBuf> {
    use std::os::windows::fs::OpenOptionsExt;
    if !platform_win::files::local(exe) {
        return Err("Move Sable to a writable local folder first.");
    }
    verify(release, data)?;
    let pending = exe.with_extension(format!("{}.pending", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&pending)
        .map_err(|_| "Can’t write beside Sable. Move it to a writable folder and try again.")?;
    let result = file.write_all(data).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(&pending);
        return Err("Unable to save the update. Check available disk space.");
    }
    Ok(pending)
}
/// Put a file in the place of another, in one step: there is always one of
/// the two under that name, also after a power cut. This is the way of Windows
/// that minds nobody who only looks at the file. Its older one fails for each
/// of them, and half the time beside a program that keeps looking. A virus
/// scanner may still hold the file for itself, for a moment.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    const TRIES: u32 = 20;
    let mut last = fs::rename(from, to);
    for _ in 1..TRIES {
        if last.is_ok() || !from.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        last = fs::rename(from, to)
    }
    last
}
/// Put the new version in place of the one that runs, and start it.
///
/// Every folder on this PC may ask for this program. The power can fail at
/// any moment, and if there was no `sable.exe` then, no folder would open. So
/// the old version is given a second name first, which also is what lets
/// Windows replace a program that runs. A disk that has no second names takes
/// two steps, and `make_room` lets nobody ask for this program meanwhile.
fn swap(
    exe: &Path,
    pending: &Path,
    make_room: impl FnOnce() -> bool,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Outcome<()> {
    let backup = exe.with_extension(format!("previous-{CURRENT}-{}.exe", std::process::id()));
    if fs::hard_link(exe, &backup).is_err() {
        if !make_room() {
            return Err("Windows couldn’t give your folders back for the update. Try again.");
        }
        return swap_in_two(exe, pending, &backup, launch);
    }
    if replace(pending, exe).is_err() {
        let _ = fs::remove_file(&backup);
        return Err("Windows blocked the update. Your version is unchanged.");
    }
    if launch(exe).is_err() {
        // The same way back.
        replace(&backup, exe).map_err(|_| RECOVERY)?;
        return Err("Couldn’t start the update. Your version was restored.");
    }
    clear_older(exe, &backup);
    Ok(())
}
const RECOVERY: &str =
    "Windows could not restore Sable. Open the previous version beside sable.exe.";
fn swap_in_two(
    exe: &Path,
    pending: &Path,
    backup: &Path,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> Outcome<()> {
    move_unused(exe, backup).map_err(|_| {
        "Windows couldn’t move the running app. Close any other copies and try again."
    })?;
    let recovery = RECOVERY;
    if move_unused(pending, exe).is_err() {
        move_unused(backup, exe).map_err(|_| recovery)?;
        return Err("Windows blocked the update. Your version was restored.");
    }
    if launch(exe).is_err() {
        move_unused(exe, pending)
            .and_then(|_| move_unused(backup, exe))
            .map_err(|_| recovery)?;
        return Err("Couldn’t start the update. Your version was restored.");
    }
    clear_older(exe, backup);
    Ok(())
}
/// On such a disk folders go back for the update, and the new version takes
/// them again when it starts. True where that is done, or there was nothing
/// to give back.
fn give_folders_back() -> bool {
    use crate::files::{held_here, take};
    !held_here() || take::carry_out(take::Wish::ForNow) == take::End::Done
}
/// Each update leaves the version it replaced beside Sable. Keep the last one
/// to go back to, and clear away those before it.
fn clear_older(exe: &Path, last: &Path) {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_stem().and_then(|s| s.to_str())) else {
        return;
    };
    let start = format!("{name}.previous-");
    for file in fs::read_dir(dir).into_iter().flatten().flatten() {
        let ours = file
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(&start) && n.ends_with(".exe"));
        if ours && file.path() != last {
            let _ = fs::remove_file(file.path());
        }
    }
}
// Check the actual file at the final path, holding it read-only through
// CreateProcess. Reject reparse points or any writer between staging and launch.
fn launch_verified(
    exe: &Path,
    release: &Release,
    spawn: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    use std::{io::Read, os::windows::fs::OpenOptionsExt};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(exe)?;
    if !platform_win::files::local(exe) || file.metadata()?.len() != release.size as u64 {
        return Err(io::Error::other(MISMATCH));
    }
    let mut bytes = Vec::with_capacity(release.size);
    (&file)
        .take(release.size as u64 + 1)
        .read_to_end(&mut bytes)?;
    verify(release, &bytes).map_err(io::Error::other)?;
    spawn(exe)
}
fn install(release: &Release, data: &[u8]) -> Outcome<()> {
    let exe = std::env::current_exe().map_err(|_| "Unable to find Sable.")?;
    let pending = stage(&exe, release, data)?;
    let result = swap(&exe, &pending, give_folders_back, |path| {
        launch_verified(path, release, |verified| {
            Command::new(verified)
                .env(PARENT, std::process::id().to_string())
                .spawn()
                .map(|_| ())
        })
    });
    if result.is_err() {
        let _ = fs::remove_file(pending);
        // They were given back for an update that did not come about.
        if crate::files::take::is_known() && crate::files::take::needs_again() {
            crate::files::take::carry_out(crate::files::take::Wish::Again);
        }
    }
    result
}
/// Wait before registering shortcuts, so the old shell can release them.
/// Returns the one this start of an update replaces, if it has not ended.
pub fn wait_for_previous() -> Option<OwnedHandle> {
    let pid = std::env::var(PARENT).ok()?.parse().ok()?;
    std::env::remove_var(PARENT);
    previous(pid, 15000)
}
fn previous(pid: u32, wait: u32) -> Option<OwnedHandle> {
    let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()? };
    let parent = unsafe { OwnedHandle::from_raw_handle(parent.0) };
    let alive = runs(&parent, wait);
    if alive {
        eprintln!("Previous Sable session is still closing");
    }
    alive.then_some(parent)
}
/// Whether a process still runs after this many milliseconds.
pub fn runs(process: &OwnedHandle, wait: u32) -> bool {
    unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), wait) != WAIT_OBJECT_0 }
}

enum Event {
    Latest(Outcome<Option<Release>>),
    Progress(usize),
    Downloaded(Outcome<Vec<u8>>),
    /// Files are being changed, and the restart comes after that.
    Waits,
    /// Nobody changes files any more. None where the user did not want to
    /// wait, or where nobody could make sure of that.
    Way(Option<way::Free>),
}
/// The restart that waits until nobody changes files.
struct Way {
    stop: Arc<AtomicBool>,
    /// It takes longer than a moment.
    waits: bool,
}
#[derive(Default)]
pub struct Updates {
    rx: Option<mpsc::Receiver<Event>>,
    checked: Option<Instant>,
    attempted: Option<Instant>,
    announced: Option<String>,
    manual: bool,
    at: Option<u64>,
    release: Option<Release>,
    bytes: Option<Vec<u8>>,
    error: Option<&'static str>,
    progress: usize,
    way: Option<Way>,
}
/// Runs on another thread and wakes this one with what it says.
fn away(work: impl FnOnce(&dyn Fn(Event)) + Send + 'static) -> Option<mpsc::Receiver<Event>> {
    let (tx, rx) = mpsc::channel();
    let id = unsafe { GetCurrentThreadId() };
    let notify = move |e| {
        if tx.send(e).is_ok() {
            unsafe {
                let _ = PostThreadMessageW(id, native::UPDATE_READY, WPARAM(0), LPARAM(0));
            }
        }
    };
    std::thread::Builder::new()
        .name("sable-update".into())
        .spawn(move || work(&notify))
        .ok()
        .map(|_| rx)
}
impl Updates {
    pub fn state(&self) -> Value {
        let waits = self.way.as_ref().is_some_and(|w| w.waits);
        let busy = self.rx.is_some() && self.way.is_none();
        json!({"current":CURRENT,"checked":self.at,"busy":busy,"error":self.error,
            "available":self.release.as_ref().map(|r|json!({"tag":r.tag,"size":r.size,"notes":r.notes})),
            "ready":self.bytes.is_some(),"progress":self.progress,"waits":waits})
    }
    /// Have whoever changes files make way, and hear when that is done.
    fn make_way(&mut self, sys: impl Sys + 'static, home: PathBuf) {
        let stop = Arc::<AtomicBool>::default();
        let stopped = stop.clone();
        self.error = None;
        self.rx = away(move |notify| {
            let free = way::clear(&sys, &home, &stopped, || notify(Event::Waits));
            notify(Event::Way(free))
        });
        match self.rx {
            Some(_) => self.way = Some(Way { stop, waits: false }),
            None => self.error = Some("Windows couldn’t start the update. Try again."),
        }
    }
    fn scheduled(&self) -> bool {
        // A failed background check can retry at the next hourly opportunity.
        // Opening Settings or pressing Check now can retry sooner.
        self.attempted
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(3600))
            && self
                .checked
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(43200))
    }
    fn failed(&mut self, message: &'static str) {
        // A login-time network failure should not inhibit a retry when the
        // user opens Settings. Never describe a failed check as current.
        if self.release.is_none() {
            self.at = None;
            self.checked = None;
        }
        self.error = self.manual.then_some(message);
    }
    /// How far an update on its way in has come, in hundredths.
    pub fn coming(&self) -> Option<u8> {
        let fetching = self.rx.is_some() && self.release.is_some() && self.way.is_none();
        fetching.then(|| self.progress.min(100) as u8)
    }
    fn start(&mut self, fetch: bool, manual: bool) {
        if self.rx.is_some()
            || self.bytes.is_some()
            || !manual
                && self
                    .checked
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(43200))
        {
            return;
        }
        let release = if fetch {
            let Some(release) = self.release.clone() else {
                return;
            };
            Some(release)
        } else {
            self.release = None;
            None
        };
        self.manual = manual;
        self.attempted = Some(Instant::now());
        self.error = None;
        self.progress = 0;
        self.rx = away(move |notify| {
            if let Some(r) = release {
                let last = std::cell::Cell::new(0);
                let payload = download(&r, |n| {
                    let percent = n * 100 / r.size;
                    if percent >= last.get() + 2 {
                        last.set(percent);
                        notify(Event::Progress(percent));
                    }
                });
                notify(Event::Downloaded(payload));
            } else {
                notify(Event::Latest(latest(CURRENT)));
            }
        });
        if self.rx.is_none() {
            self.failed("Couldn’t start the update check.")
        }
    }
}

impl App {
    pub fn scheduled_updates(&mut self) {
        if self.updates.scheduled() && !self.voice_engine.is_active() && !self.recorder.is_active()
        {
            self.automatic_updates();
        }
    }
    pub fn automatic_updates(&mut self) {
        if self.bar.writable && self.bar.prefs.check_updates && !cfg!(test) {
            self.updates.start(false, false);
        }
    }
    /// Somebody talks, records or edits just now, and would lose that.
    fn is_in_the_middle(&self) -> bool {
        self.voice_engine.is_active()
            || self.recorder.is_active()
            || self.recorder.saving > 0
            || self.editor.visible()
            || capture::overlay::is_open()
            || self.edit_review.is_some()
            || self.write_reply.is_some()
    }
    /// Put the new version in place and end. `free` says that nobody changes
    /// files meanwhile.
    fn restart_updated(&mut self, free: Option<way::Free>) {
        let u = &self.updates;
        let (Some(r), Some(bytes)) = (&u.release, &u.bytes) else {
            return;
        };
        let done = match self.is_in_the_middle() {
            true => Err("Finish recording or editing and close any capture before restarting."),
            false => install(r, bytes),
        };
        let had_to_stop = free.is_some();
        drop(free);
        match done {
            Ok(()) => unsafe { PostQuitMessage(0) },
            Err(e) => {
                self.updates.error = Some(e);
                if had_to_stop {
                    self.files_go_on()
                }
            }
        }
    }
    /// What had stopped for a restart that does not come goes on.
    fn files_go_on(&self) {
        if self.bar.writable {
            crate::files_work::repair()
        }
    }
    pub fn update_action(&mut self, action: &str) {
        if let (Some(way), "stay") = (&self.updates.way, action) {
            return way.stop.store(true, SeqCst);
        }
        if !self.bar.writable || self.updates.rx.is_some() {
            return;
        }
        match action {
            "notes" => {
                if let Some(r) = &self.updates.release {
                    let link = format!("https://github.com/{REPO}/releases/tag/{}", r.tag);
                    if !native::launch(&link, "") {
                        self.updates.error = Some("Windows couldn’t open the release page.")
                    }
                }
            }
            "check" => self.updates.start(false, true),
            "download" => self.updates.start(true, true),
            "discard" => {
                self.updates.bytes = None;
                self.updates.progress = 0;
                self.updates.error = None;
            }
            "install" => {
                if self.updates.bytes.is_none() {
                    return;
                }
                let sys = fileops::Real::new(Guard::owner(vec![]));
                self.install_update(sys, platform_win::storage::data_dir())
            }
            _ => return,
        }
        self.sync_errand();
        self.ui.dirty = true;
    }
    /// Restart into the new version, once nobody changes files. `data` is
    /// where Sable keeps its own.
    fn install_update(&mut self, sys: impl Sys + 'static, data: Option<PathBuf>) {
        // Without a place for its data nobody can change files. That nobody has
        // so far says nothing: the first may come up at any moment.
        let home = data.map(|d| fileops::work::home(&d));
        match home.filter(|_| !self.is_in_the_middle()) {
            Some(home) => self.updates.make_way(sys, home),
            None => self.restart_updated(None),
        }
    }
    pub fn update_ready(&mut self) {
        let u = &mut self.updates;
        while let Some(rx) = &u.rx {
            match rx.try_recv() {
                Ok(Event::Progress(n)) => {
                    u.progress = n;
                    self.ui.send(json!({"update":u.state()}));
                    continue;
                }
                Ok(Event::Waits) => {
                    if let Some(way) = &mut u.way {
                        way.waits = true
                    }
                    self.ui.send(json!({"update":u.state()}));
                    self.notice(WAITS);
                    return;
                }
                Ok(Event::Way(free)) => {
                    let way = u.way.take();
                    u.rx = None;
                    match free {
                        Some(free) => self.restart_updated(Some(free)),
                        None => {
                            // Whoever did not want to wait knows why.
                            if way.is_some_and(|w| !w.stop.load(SeqCst)) {
                                u.error = Some(NO_TURN)
                            }
                            self.files_go_on()
                        }
                    }
                    self.ui.dirty = true;
                    break;
                }
                Ok(Event::Latest(Ok(release))) => {
                    u.checked = Some(Instant::now());
                    u.release = release;
                    u.at = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_secs());
                    if let Some(r) = &u.release {
                        if !self.ui.visible()
                            && !self.voice_engine.is_active()
                            && u.announced.as_ref() != Some(&r.tag)
                        {
                            u.announced = Some(r.tag.clone());
                            let message = format!("Sable {} available in Settings", r.tag);
                            self.notice(message);
                        }
                    }
                }
                Ok(Event::Downloaded(Ok(bytes))) => {
                    u.bytes = Some(bytes);
                    u.progress = 100;
                }
                Ok(Event::Latest(Err(e)) | Event::Downloaded(Err(e))) => u.failed(e),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => u.failed(NETWORK),
            }
            self.updates.rx = None;
            self.ui.dirty = true;
            break;
        }
        self.sync_errand()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_restart_waits_for_the_last_recording_to_be_published() {
        let _com = crate::events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        app.recorder.saving = 1;
        assert!(app.is_in_the_middle());
        app.recorder.saving = 0;
        assert!(!app.is_in_the_middle());
    }
    /// An old copy that has ended is no reason to go on beside anyone.
    #[test]
    fn only_a_previous_copy_that_runs_is_reported() {
        let old = previous(std::process::id(), 20).unwrap();
        assert!(runs(&old, 0));
        let mut ended = Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        ended.wait().unwrap();
        // Its number is taken for as long as this handle to it is open.
        assert!(previous(ended.id(), 20).is_none());
    }
    /// Real Windows process handoff in a disposable folder. Only copies
    /// of this test program run, never the user's shell or a network asset.
    #[test]
    #[ignore = "Windows process restart smoke test"]
    fn running_binary_can_be_replaced() {
        const NAME: &str = "updates::tests::running_binary_can_be_replaced";
        const STEP: &str = "SABLE_TEST_UPDATE_STEP";
        let exe = std::env::current_exe().unwrap();
        let child = |path: &Path, next: &str| {
            let mut cmd = Command::new(path);
            cmd.args(["--ignored", "--exact", NAME]).env(STEP, next);
            cmd
        };
        if let Ok(step) = std::env::var(STEP) {
            if step == "new" {
                wait_for_previous();
                fs::write(exe.with_extension("ok"), b"started").unwrap();
                return;
            }
            assert_eq!(step, "old");
            let data = fs::read(&exe).unwrap();
            let release = Release {
                tag: "v1.0.0".into(),
                notes: String::new(),
                size: data.len(),
                digest: digest(&data).unwrap(),
            };
            let pending = stage(&exe, &release, &data).unwrap();
            // Nobody has to make room where files can have two names.
            let room = || panic!("it took two steps");
            swap(&exe, &pending, room, |path| {
                launch_verified(path, &release, |app| {
                    child(app, "new")
                        .env(PARENT, std::process::id().to_string())
                        .spawn()
                        .map(|_| ())
                })
            })
            .unwrap();
            return;
        }
        let dir = std::env::temp_dir().join(format!(
            "sable-handoff-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(platform_win::files::allowed(&dir));
        fs::create_dir(&dir).unwrap();
        let tmp = dir.join("sable.exe");
        fs::copy(&exe, &tmp).unwrap();
        let mut process = child(&tmp, "old")
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let previous = tmp.with_extension(format!("previous-{CURRENT}-{}.exe", process.id()));
        let stdout = process.stdout.take().unwrap();
        // A double click on a folder at any moment of it finds the program.
        let done = std::sync::atomic::AtomicBool::new(false);
        let (looks, missing) = std::thread::scope(|threads| {
            use std::sync::atomic::Ordering::SeqCst;
            let looks = threads.spawn(|| {
                let (mut looks, mut missing) = (0u32, 0u32);
                while !done.load(SeqCst) {
                    let there = fs::symlink_metadata(&tmp);
                    missing += u32::from(there.is_err());
                    looks += 1
                }
                (looks, missing)
            });
            let ended = process.wait();
            let mut said = String::new();
            let read = io::Read::read_to_string(&mut io::BufReader::new(stdout), &mut said);
            done.store(true, SeqCst);
            assert!(ended.unwrap().success() && read.is_ok(), "{said}");
            looks.join().unwrap()
        });
        println!("looked for {looks} times, missing {missing} times");
        assert!(looks > 1000 && missing == 0);
        assert_eq!(fs::read(tmp.with_extension("ok")).unwrap(), b"started");
        fs::remove_file(tmp.with_extension("ok")).unwrap();
        fs::remove_file(previous).unwrap();
        fs::remove_file(tmp).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn automatic_failure_allows_retry_and_manual_failures_are_visible() {
        let mut updates = Updates {
            at: Some(1),
            checked: Some(Instant::now()),
            ..Updates::default()
        };
        assert!(!updates.scheduled());
        updates.checked = Some(Instant::now() - Duration::from_secs(43_210));
        assert!(updates.scheduled());
        updates.failed(NETWORK);
        assert!(updates.error.is_none() && updates.checked.is_none() && updates.at.is_none());
        updates.attempted = Some(Instant::now());
        assert!(!updates.scheduled());
        updates.attempted = Some(Instant::now() - Duration::from_secs(3610));
        assert!(updates.scheduled());
        updates.manual = true;
        updates.failed(NETWORK);
        assert_eq!(updates.error, Some(NETWORK));
    }
    fn example() -> Value {
        json!({"tag_name":"v0.10.0","prerelease":false,"draft":false,"assets":[{
            "state":"uploaded","size":900,"name":"sable.exe","digest":format!("sha256:{}","c".repeat(64)),
            "browser_download_url":"https://github.com/UnifiedOblivion/Sable/releases/download/v0.10.0/sable.exe"
        }]})
    }
    #[test]
    fn releases_are_stable_new_and_pinned() {
        let data = example();
        let read = |v: &Value| parse(v.to_string().as_bytes(), "0.9.10");
        assert!(read(&data).unwrap().is_some());
        let mut both = data.clone();
        both["assets"].as_array_mut().unwrap().insert(
            0,
            json!({"name":"Sable-portable-x64.zip","state":"uploaded"}),
        );
        assert_eq!(read(&both), read(&data));
        assert_eq!(parse(data.to_string().as_bytes(), "0.10.0"), Ok(None));
        assert_eq!(parse(data.to_string().as_bytes(), "1.0.0"), Ok(None));
        for wrong in ["v0.10.1-rc1", "v0.010.1", "v1.0", "1.2.4/file", "1.0.3.5"] {
            assert!(version(wrong).is_none());
        }
        for key in ["draft", "prerelease"] {
            let mut d = data.clone();
            d[key] = true.into();
            assert!(read(&d).is_err());
        }
        for (key, value) in [
            (
                "browser_download_url",
                json!("https://other.invalid/sable.exe"),
            ),
            ("digest", Value::Null),
            ("size", json!(LIMIT + 1)),
            ("name", json!("other.exe")),
        ] {
            let mut d = data.clone();
            d["assets"][0][key] = value;
            assert!(read(&d).is_err());
        }
        let mut d = data.clone();
        d["assets"]
            .as_array_mut()
            .unwrap()
            .push(data["assets"][0].clone());
        assert!(read(&d).is_err());
    }
    #[test]
    fn verifies_bytes_and_reverts_on_launch_failure() {
        let dir = std::env::temp_dir().join(format!(
            "sable-update-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(platform_win::files::allowed(&dir));
        fs::create_dir(&dir).unwrap();
        let exe = dir.join("sable.exe");
        fs::write(&exe, b"previous").unwrap();
        let mut bytes = vec![0u8; 900];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 80;
        bytes[80..84].copy_from_slice(b"PE\0\0");
        bytes[84..86].copy_from_slice(if cfg!(target_arch = "aarch64") {
            &[0x64, 0xaa]
        } else {
            &[0x64, 0x86]
        });
        bytes[102] = 2;
        bytes[104] = 11;
        bytes[105] = 2;
        let mut r = parse(example().to_string().as_bytes(), "0.1.0")
            .unwrap()
            .unwrap();
        r.digest = digest(&bytes).unwrap();
        assert_eq!(
            digest(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        bytes[700] = 1;
        assert_eq!(stage(&exe, &r, &bytes), Err(MISMATCH));
        bytes[700] = 0;
        let pending = stage(&exe, &r, &bytes).unwrap();
        assert!(stage(&exe, &r, &bytes).is_err());
        // An earlier update left its version here, beside a file of the user's.
        let older = dir.join("sable.previous-0.0.1-1.exe");
        let theirs = dir.join("sable.previous-notes.txt");
        fs::write(&older, b"older").unwrap();
        fs::write(&theirs, b"notes").unwrap();
        let room = || true;
        let previous = exe.with_extension(format!("previous-{CURRENT}-{}.exe", std::process::id()));
        let fails = |_: &Path| Err(io::Error::other("simulated failure"));
        assert!(swap(&exe, &pending, room, fails).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"previous");
        assert!(!previous.exists());
        // The same on a disk where a file has one name.
        fs::write(&pending, &bytes).unwrap();
        assert!(swap_in_two(&exe, &pending, &previous, fails).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"previous");
        assert!(!previous.exists());
        // Nothing to put in its place: it is left as it is.
        fs::remove_file(&pending).unwrap();
        let never = |_: &Path| panic!("nothing was there to be launched");
        assert!(swap(&exe, &pending, room, never).is_err());
        assert!(swap_in_two(&exe, &pending, &previous, never).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"previous");
        assert!(!previous.exists());
        // Folders cannot be given back, so there is no moment without it.
        fs::write(&previous, b"in the way").unwrap();
        fs::write(&pending, &bytes).unwrap();
        assert!(swap(&exe, &pending, || false, never).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"previous");
        fs::remove_file(&previous).unwrap();
        // A virus scanner reads the program and lets nobody change it. It is
        // waited for.
        let hold = {
            use std::os::windows::fs::OpenOptionsExt;
            let mut how = fs::OpenOptions::new();
            how.read(true).share_mode(1).open(&exe).unwrap()
        };
        std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(Duration::from_millis(250));
                drop(hold)
            });
            replace(&pending, &exe).unwrap()
        });
        assert_eq!(fs::read(&exe).unwrap(), bytes);
        fs::write(&exe, b"previous").unwrap();
        bytes[700] = 1;
        fs::write(&pending, &bytes).unwrap();
        assert!(swap(&exe, &pending, room, |path| launch_verified(
            path,
            &r,
            |_| panic!("modified file launched")
        ))
        .is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"previous");
        assert!(older.exists());
        bytes[700] = 0;
        fs::write(&pending, &bytes).unwrap();
        swap(&exe, &pending, room, |path| {
            launch_verified(path, &r, |installed| {
                assert_eq!(fs::read(installed).unwrap(), bytes);
                assert!(fs::OpenOptions::new().write(true).open(installed).is_err());
                Ok(())
            })
        })
        .unwrap();
        assert_eq!(fs::read(&previous).unwrap(), b"previous");
        assert!(!older.exists());
        fs::remove_file(theirs).unwrap();
        fs::remove_file(previous).unwrap();
        fs::remove_file(exe).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    #[ignore = "Read-only check against the public Sable release. Never writes or executes the downloaded file."]
    fn verify_published_release() {
        let release = latest("0.0.0").unwrap().expect("published stable release");
        let bytes = download(&release, |_| {}).unwrap();
        println!("Verified {} ({} bytes)", release.tag, bytes.len());
    }
}
