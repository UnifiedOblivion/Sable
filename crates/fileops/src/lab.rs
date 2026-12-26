//! Tests stand here between the engine and Windows.
//!
//! `Room` is the one folder a test may touch. `Lab` is `Real` with a guard for
//! that room, and answers for what this PC does not have or must not be asked
//! for: a second drive, a stick, a full disk, a bin that is not the owner's,
//! a power cut, a drive that is pulled out, a copy that is not one.
use crate::{
    bin,
    disk::*,
    guard::*,
    names::*,
    real::{name_of, Real},
    shell::InARow,
    sys::*,
};
use std::{
    any::Any,
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        Arc, Mutex,
    },
};

/// A folder below the system's temporary folder, gone when this is dropped.
pub struct Room(PathBuf);
const MARK: &str = "sable-fileops-";
/// In the letters of the disk: some systems give it as `RUNNER~1`, and the
/// engine answers with the long name.
fn temp() -> PathBuf {
    plain(&std::fs::canonicalize(std::env::temp_dir()).unwrap())
}
/// Whether a process with this number runs, or may.
fn runs(process: u32) -> bool {
    use windows::Win32::{Foundation::*, System::Threading::*};
    match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process) } {
        Ok(p) => {
            let ended = unsafe { WaitForSingleObject(p, 0) } == WAIT_OBJECT_0;
            let _ = unsafe { CloseHandle(p) };
            !ended
        }
        // Nobody has this number.
        Err(e) => e.code() != ERROR_INVALID_PARAMETER.to_hresult(),
    }
}
/// Rooms of runs that were ended early: older than an hour, and their process
/// is gone. What a link in one of them leads to stays.
fn clear_old_rooms() {
    for e in std::fs::read_dir(temp()).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = e.metadata() else { continue };
        if !name.starts_with(MARK) || !meta.is_dir() {
            continue;
        }
        let age = meta.created().ok().and_then(|c| c.elapsed().ok());
        let old = age.is_some_and(|a| a > std::time::Duration::from_secs(3600));
        let process = name.rsplit('-').nth(1).and_then(|p| p.parse().ok());
        if old && process.is_some_and(|p| !runs(p)) {
            let _ = std::fs::remove_dir_all(verbatim(&e.path()).unwrap());
        }
    }
}
impl Room {
    pub fn new(what: &str) -> Self {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(clear_old_rooms);
        // One of a process that was killed may still be there.
        let n = windows::core::GUID::new().unwrap().to_u128() as u32;
        let name = format!("{MARK}{what}-{}-{n:08x}", std::process::id());
        let path = temp().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    /// The room of another process, which removes it when it is done.
    pub fn of_another(path: &Path) -> std::mem::ManuallyDrop<Self> {
        let name = path.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with(MARK) && path.parent() == Some(&temp()));
        std::mem::ManuallyDrop::new(Self(path.to_owned()))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn at(&self, rest: &str) -> PathBuf {
        self.0.join(rest)
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        let name = self.0.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(MARK) && self.0.parent() == Some(&temp()));
        let _ = std::fs::remove_dir_all(verbatim(&self.0).unwrap());
    }
}
/// A junction, made without anything opening its target.
pub fn junction(at: &Path, to: &Path) {
    let real: Vec<u16> = format!(r"\??\{}", to.display()).encode_utf16().collect();
    let shown: Vec<u16> = wide(to.as_os_str());
    let (r, s) = (real.len() * 2, shown.len() * 2);
    let mut data = 0xa000_0003u32.to_le_bytes().to_vec();
    for n in [8 + r + 2 + s + 2, 0, 0, r, r + 2, s] {
        data.extend((n as u16).to_le_bytes())
    }
    for u in real.iter().chain(&[0]).chain(&shown).chain(&[0]) {
        data.extend(u.to_le_bytes())
    }
    let sys = Real::new(Guard::only(at.parent().unwrap()).unwrap());
    let home = sys.folder(at.parent().unwrap(), Will::Change).unwrap();
    sys.make_link(&home, &Name::of(at).unwrap(), true, &data)
        .unwrap();
}

/// Where a process ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Before(u64),
    /// Half of what the call would have done is done: half a file copied, half
    /// a record written, half of the orders carried out.
    Middle(u64),
    After(u64),
}
/// The bin of a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinIs {
    /// The owner's, for the few tests that ask what Windows really does.
    Real,
    /// A folder in the room that behaves like one and holds this much.
    Pretend(u64),
    Off,
}
/// Looks at every call before it is made, by number, kind and path.
pub type Hook = Box<dyn Fn(u64, Call, &Path) + Send + Sync>;
/// What a test wants to be different from Windows.
pub struct Rules {
    pub bin: BinIs,
    pub stop: Option<Stop>,
    /// End the process itself there, instead of answering nothing any more.
    pub kill: bool,
    /// The disks remember only what was flushed, and `Lab::lose` is the power
    /// that goes. The number decides what they still had in their memory.
    pub power: Option<u64>,
    /// And they keep no more than what a flush was really about.
    pub harsh: bool,
    /// The disks of a process that was killed: what it had not flushed is still
    /// in their memory. In place of new ones.
    pub memory: Option<Arc<Disk>>,
    /// Flushing a folder does nothing on a drive without lasting IDs.
    pub deaf: bool,
    /// The drive that is pulled out before the call with this number. It stays
    /// away until `Lab::put_back`.
    pub pull: Option<(u64, VolumeId)>,
    /// The drive that the user puts into the list of those that Sable leaves
    /// alone, before the call with this number. By its folder in the room, or
    /// none for the one the room is on. Until `Lab::off_the_list`.
    pub list: Option<(u64, Option<PathBuf>)>,
    /// It is only never changed. That is all the engine knows of a server.
    pub may_read: bool,
    /// The call with this number writes one wrong byte, if it writes any. The
    /// second number decides which.
    pub spoil: Option<(u64, u64)>,
    /// No file can grow any more.
    pub full: bool,
    /// Windows' engine does what it is asked, and says nothing about it.
    pub mute: bool,
    /// Attributes and a reparse tag that files below these seem to have: an
    /// encrypted one, or one that a cloud keeps.
    pub marks: Vec<(PathBuf, u32, u32)>,
    /// A short name, as sticks and older drives give them, and whose it is.
    pub short: Option<(&'static str, &'static str)>,
    /// The step the engine leaves out.
    pub without: Option<Step>,
    /// The call with this number fails with this code.
    pub fail: Option<(u64, u32)>,
    /// Every call of this kind on a path that contains this fails, beginning
    /// with the call of the number in `from`. A copy also when it goes to such
    /// a path.
    pub always: Vec<(Call, String, u32)>,
    pub from: u64,
    /// Every single order for Windows' engine about a path that contains this
    /// fails.
    pub orders: Vec<(String, u32)>,
    /// Copies and renames of Windows' engine are its own. What goes to the bin
    /// and comes out of it is still as `bin` says.
    pub windows: bool,
    /// Folders of the room where only an administrator may write.
    pub protected: Vec<PathBuf>,
    /// Folders inside of those where everybody may write, as below `C:\`.
    pub open: Vec<PathBuf>,
    /// Folders of the room that stand for other volumes.
    pub volumes: Vec<(PathBuf, Volume)>,
    pub never: Vec<VolumeId>,
    pub space: Option<u64>,
    pub hook: Option<Hook>,
    /// Flushes are written down and not carried out. For tests that ask for
    /// the right order a million times, not for the disk.
    pub quick: bool,
    pub threads: usize,
    pub links: bool,
    /// How often this job gets its turn in Windows' engine. After that somebody
    /// else has it, and does not let go before `Lab::give_turns`.
    pub turns: Option<u64>,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            bin: BinIs::Pretend(1 << 30),
            stop: None,
            kill: false,
            power: None,
            harsh: false,
            memory: None,
            deaf: false,
            pull: None,
            list: None,
            may_read: false,
            spoil: None,
            full: false,
            mute: false,
            marks: vec![],
            short: None,
            without: None,
            fail: None,
            always: vec![],
            from: 0,
            orders: vec![],
            windows: false,
            protected: vec![],
            open: vec![],
            volumes: vec![],
            never: vec![],
            space: None,
            hook: None,
            quick: true,
            threads: 1,
            links: true,
            turns: None,
        }
    }
}
/// One call, as it was made.
#[derive(Clone, Debug)]
pub struct Line {
    pub n: u64,
    pub call: Call,
    pub at: PathBuf,
    pub to: Option<PathBuf>,
    /// The file the call was about.
    pub id: u128,
    pub volume: Option<VolumeId>,
    pub flush: Option<Flush>,
    /// It was the flush of a folder, for all names of its drive.
    pub folder: bool,
    /// What was written to the journal.
    pub said: Vec<u8>,
    /// What Windows' engine was asked for: from where, and where to. To the
    /// bin is nowhere.
    pub orders: Vec<(Option<PathBuf>, Option<PathBuf>, bool)>,
    pub ok: bool,
}
impl Line {
    fn on(self, volume: VolumeId) -> Self {
        Self {
            volume: Some(volume),
            ..self
        }
    }
}
pub struct Lab {
    real: Real,
    pub room: PathBuf,
    rules: Rules,
    count: AtomicU64,
    dead: AtomicBool,
    log: Mutex<Vec<Line>>,
    pub waited: AtomicU64,
    /// How many single orders have failed, as `Rules::orders` says.
    pub bad_orders: AtomicU64,
    never: Mutex<Vec<VolumeId>>,
    pub disk: Option<Arc<Disk>>,
    /// Drives that are pulled out just now.
    away: Mutex<Vec<VolumeId>>,
    /// The drive that is left alone just now, as in `Rules::list`.
    listed: Mutex<Option<Option<PathBuf>>>,
    /// The drive the room itself is on.
    own: VolumeId,
    /// Turns that are left.
    turns: AtomicU64,
    /// The job has its turn, for more than one order.
    inside: Arc<AtomicBool>,
}
/// The turn of a job, with the real one where the engine is the real one.
struct Inside(Arc<AtomicBool>, #[allow(dead_code)] Option<Box<dyn Any>>);
impl Drop for Inside {
    fn drop(&mut self) {
        self.0.store(false, SeqCst)
    }
}
/// What a flush would say about the rights of this handle: it takes one that
/// may write.
fn may_flush(file: &File) -> Res<()> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};
    windows_core::link!("ntdll.dll" "system" fn NtQueryInformationFile(file: *mut c_void, status: *mut [usize; 2], into: *mut u32, size: u32, class: i32) -> i32);
    let (mut status, mut rights) = ([0; 2], 0);
    // 8 is FileAccessInformation.
    let r = unsafe {
        NtQueryInformationFile(file.handle.as_raw_handle(), &mut status, &mut rights, 4, 8)
    };
    assert_eq!(r, 0);
    // Writing, or adding at the end.
    if rights & 6 != 0 {
        Ok(())
    } else {
        Err(Fault::new(Call::Flush, 5))
    }
}
/// Say where a crash was, which ends a process without a word otherwise.
fn tell_of_crashes() {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::HMODULE,
            System::{Diagnostics::Debug::*, LibraryLoader::*},
        },
    };
    type Tell = unsafe extern "system" fn(*const *const Record) -> i32;
    windows_core::link!("kernel32.dll" "system" fn SetUnhandledExceptionFilter(tell: Tell) -> *const core::ffi::c_void);
    #[repr(C)]
    struct Record {
        code: u32,
        flags: u32,
        next: *const Record,
        at: *const core::ffi::c_void,
    }
    unsafe extern "system" fn tell(what: *const *const Record) -> i32 {
        let record = &**what;
        let place = |at: *const core::ffi::c_void| {
            let mut module = HMODULE::default();
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if GetModuleHandleExW(flags, PCWSTR(at.cast()), &mut module).is_err() {
                return format!("{at:p}, where nothing is loaded");
            }
            let mut name = [0u16; 260];
            let n = GetModuleFileNameW(Some(module), &mut name) as usize;
            let name = String::from_utf16_lossy(&name[..n]);
            format!(
                "{} + {:#x}",
                name.rsplit('\\').next().unwrap_or_default(),
                at as usize - module.0 as usize
            )
        };
        let mut frames = [std::ptr::null_mut(); 40];
        let n = RtlCaptureStackBackTrace(0, &mut frames, None) as usize;
        eprintln!(
            "crashed with {:#x} ({}, {:p}) at {}",
            record.code,
            record.flags,
            record.next,
            place(record.at)
        );
        frames[..n]
            .iter()
            .for_each(|f| eprintln!("  {}", place(*f)));
        0
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        SetUnhandledExceptionFilter(tell);
    })
}
/// Another drive for a folder of the room, of this kind.
pub fn drive(n: u8, fs: Fs) -> Volume {
    Volume {
        id: VolumeId {
            guid: n.into(),
            serial: u64::from(n) << 8,
        },
        fs,
        local: true,
        bin: matches!(fs, Fs::Ntfs | Fs::Refs),
        sector: 4096,
        read_only: false,
        streams: matches!(fs, Fs::Ntfs | Fs::Refs),
        encrypts: fs == Fs::Ntfs,
    }
}
/// A path as Windows' own engine reads it: the dots and spaces at the end of
/// a part are not there, so another file may be meant.
fn as_windows_reads(path: &Path) -> PathBuf {
    let part = |c: Component| match c {
        Component::Normal(p) => {
            let units = wide(p);
            let end = units.iter().rposition(|u| !matches!(*u, 0x2e | 0x20));
            use std::os::windows::ffi::OsStringExt;
            PathBuf::from(std::ffi::OsString::from_wide(
                &units[..end.map_or(0, |e| e + 1)],
            ))
        }
        c => PathBuf::from(c.as_os_str()),
    };
    plain(path).components().map(part).collect()
}
/// An order for the log: from, to, and whether a copy stays behind.
fn told_of(order: &Order) -> (Option<PathBuf>, Option<PathBuf>, bool) {
    let at = |p: &(&Folder, &Name)| Some(p.0.dos.join(p.1.os()));
    match order {
        Order::Copy { from, to } => (at(from), at(to), true),
        Order::Rename { from, to } => (at(from), at(to), false),
        Order::Recycle { at: f, name } => (at(&(*f, *name)), None, false),
        Order::Restore { to, .. } => (None, at(to), false),
    }
}
/// What a call says about a drive that is no longer there. One that goes by a
/// path does not find it, and one that has a handle is told.
fn no_drive(call: Call) -> u32 {
    match call {
        Call::Folder
        | Call::Open
        | Call::Copy
        | Call::MakeFolder
        | Call::MakeLink
        | Call::Shell
        | Call::Space
        | Call::Bin => 3,
        _ => 1167,
    }
}
impl Lab {
    pub fn new(room: &Path, rules: Rules) -> Arc<Self> {
        tell_of_crashes();
        let real = Real::new(Guard::only(room).unwrap());
        let lab = Self {
            own: real.folder(room, Will::Read).unwrap().volume.id,
            real,
            room: room.to_owned(),
            disk: rules.memory.clone().or_else(|| {
                let new = |seed| Arc::new(Disk::new(room, seed, rules.harsh));
                rules.power.map(new)
            }),
            turns: AtomicU64::new(rules.turns.unwrap_or(u64::MAX)),
            inside: Arc::default(),
            rules,
            count: AtomicU64::new(0),
            dead: AtomicBool::new(false),
            log: Mutex::default(),
            waited: AtomicU64::new(0),
            bad_orders: AtomicU64::new(0),
            never: Mutex::default(),
            away: Mutex::default(),
            listed: Mutex::default(),
        };
        lab.tell_guard();
        Arc::new(lab)
    }
    /// How many calls were made so far.
    pub fn count(&self) -> u64 {
        self.count.load(SeqCst)
    }
    /// Whether every drive of the room has them.
    pub fn lasting_ids(&self) -> bool {
        self.rules.volumes.iter().all(|v| v.1.lasting_ids())
    }
    pub fn stopped(&self) -> bool {
        self.dead.load(SeqCst)
    }
    pub fn log(&self) -> Vec<Line> {
        self.log.lock().unwrap().clone()
    }
    /// Whoever had the turn has let go, and nobody takes it any more.
    pub fn give_turns(&self) {
        self.turns.store(u64::MAX, SeqCst)
    }
    /// Wait for the turn, as with the real one, and use it up.
    fn has_turn(&self, may: May) -> bool {
        while self.turns.load(SeqCst) == 0 {
            if !may(true) {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(1))
        }
        self.turns.fetch_sub(1, SeqCst);
        true
    }
    /// The power is gone. Everything this lab had open has to be closed.
    pub fn lose(&self) {
        self.forget(None)
    }
    /// This drive is no longer there, from the next call on.
    pub fn pull_out(&self, volume: VolumeId) {
        self.away.lock().unwrap().push(volume)
    }
    /// The drive that was pulled out is there again, without what it had not
    /// written yet.
    pub fn put_back(&self) {
        let all = std::mem::take(&mut *self.away.lock().unwrap());
        all.into_iter().for_each(|v| self.forget(Some(v)))
    }
    /// The user puts a drive into the list, as in `Rules::list`.
    pub fn list_it(&self, drive: Option<PathBuf>) {
        *self.listed.lock().unwrap() = Some(drive);
        self.tell_guard()
    }
    /// The user has taken the drive off the list again.
    pub fn off_the_list(&self) {
        *self.listed.lock().unwrap() = None;
        self.tell_guard()
    }
    /// The guard hears which drives of the room are left alone, and asks for
    /// them itself, as it does for the real ones.
    fn tell_guard(&self) {
        let listed = self.listed.lock().unwrap().clone();
        let mut never = self.never.lock().unwrap().clone();
        never.extend(&self.rules.never);
        if listed.is_none() && never.is_empty() {
            return self.real.guard.pretend(vec![]);
        }
        let alone = |at: Option<&PathBuf>, id: VolumeId| {
            let listed = listed.as_ref().is_some_and(|d| d.as_ref() == at);
            if listed && !self.rules.may_read {
                return Some(Alone::Whole);
            }
            let never = never.iter().any(|v| v.either(&id));
            (listed || never).then_some(Alone::Changes)
        };
        let volumes = self.rules.volumes.iter();
        let mut all: Vec<_> = volumes
            .map(|(at, v)| Pretended {
                at: at.clone(),
                alone: alone(Some(at), v.id),
            })
            .collect();
        all.push(Pretended {
            at: self.room.clone(),
            alone: alone(None, self.own),
        });
        // Sable's own folder is on none of them.
        all.push(Pretended {
            at: self.room.join("home"),
            alone: None,
        });
        self.real.guard.pretend(all)
    }
    /// For what the lab does by itself. `real` asks before all that it does.
    fn still(&self, call: Call, file: &File) -> Res<()> {
        self.real.still(call, &file.pass, true)
    }
    fn forget(&self, which: Option<VolumeId>) {
        let Some(disk) = &self.disk else { return };
        // Another PC has what it was told, whatever becomes of this one.
        for v in self.rules.volumes.iter().filter(|v| !v.1.local) {
            disk.flushed_names(v.1.id)
        }
        disk.lose(which)
    }
    fn die(&self) -> u32 {
        if self.rules.kill {
            unsafe {
                use windows::Win32::System::Threading::*;
                let _ = TerminateProcess(GetCurrentProcess(), 9);
            }
        }
        self.dead.store(true, SeqCst);
        STOPPED
    }
    fn go<T>(&self, line: Line, half: impl FnOnce(), run: impl FnOnce() -> Res<T>) -> Res<T> {
        let call = line.call;
        if self.stopped() {
            return Err(Fault::new(call, STOPPED));
        }
        let n = self.count.fetch_add(1, SeqCst) + 1;
        if let Some(hook) = &self.rules.hook {
            hook(n, call, &line.at)
        }
        if let Some((at, volume)) = self.rules.pull {
            if at == n {
                self.pull_out(volume)
            }
        }
        if let Some((_, drive)) = self.rules.list.as_ref().filter(|l| l.0 == n) {
            self.list_it(drive.clone())
        }
        let away = line.volume.is_some_and(|v| self.pulled(v));
        match self.rules.stop {
            Some(Stop::Before(at)) if at == n => return Err(Fault::new(call, self.die())),
            Some(Stop::Middle(at)) if at == n => {
                if !away {
                    half()
                }
                return Err(Fault::new(call, self.die()));
            }
            _ => {}
        }
        let text = line.at.to_string_lossy();
        // A copy can fail on either of its two drives.
        let to = line.to.as_ref().filter(|_| call == Call::Copy);
        let to = to.map(|to| to.to_string_lossy()).unwrap_or_default();
        let always = self
            .rules
            .always
            .iter()
            .find(|a| {
                a.0 == call && n >= self.rules.from && (text.contains(&a.1) || to.contains(&a.1))
            })
            .map(|a| a.2);
        let code = self
            .rules
            .fail
            .filter(|f| f.0 == n)
            .map(|f| f.1)
            .or(always)
            .or(away.then(|| no_drive(call)));
        let r = match code {
            Some(code) => Err(Fault::new(call, code)),
            None => run(),
        };
        self.log.lock().unwrap().push(Line {
            n,
            ok: r.is_ok(),
            ..line
        });
        if self.rules.stop == Some(Stop::After(n)) {
            return Err(Fault::new(call, self.die()));
        }
        r
    }
    fn pulled(&self, volume: VolumeId) -> bool {
        self.away.lock().unwrap().contains(&volume)
    }
    fn line(call: Call, at: &Path, id: u128) -> Line {
        Line {
            n: 0,
            call,
            at: at.to_owned(),
            to: None,
            id,
            volume: None,
            flush: None,
            folder: false,
            said: vec![],
            orders: vec![],
            ok: false,
        }
    }
    fn about(call: Call, file: &File) -> Line {
        Self::line(call, &file.at, file.look.stamp.id).on(file.look.stamp.volume)
    }
    fn below(call: Call, at: &Folder, name: &Name) -> Line {
        Self::line(call, &at.dos.join(name.os()), 0).on(at.volume.id)
    }
    /// The one of two drives that is away, if one is.
    fn worse(&self, a: &Folder, b: &Folder) -> VolumeId {
        *[a.volume.id, b.volume.id]
            .iter()
            .find(|v| self.pulled(**v))
            .unwrap_or(&b.volume.id)
    }
    fn pretend(&self, folder: &mut Folder) {
        let dos = plain(&folder.dos);
        let inside = |v: &&(PathBuf, Volume)| dos.starts_with(&v.0);
        if let Some((_, v)) = self
            .rules
            .volumes
            .iter()
            .filter(inside)
            .max_by_key(|v| v.0.as_os_str().len())
        {
            folder.volume = Arc::new(v.clone());
            folder.stamp = Stamp {
                volume: v.id,
                id: if v.lasting_ids() { folder.stamp.id } else { 0 },
                ..folder.stamp
            };
            // Servers do not say whether they tell letters apart.
            folder.cased &= v.local;
        }
    }
    /// What this PC cannot make: a file that is encrypted or in a cloud.
    fn marked(&self, at: &Path, look: &mut Look) {
        let Some(name) = at.file_name() else { return };
        for (path, attrs, tag) in &self.rules.marks {
            if path.file_name() == Some(name) && at.to_string_lossy().contains(MARK) {
                look.attrs |= attrs;
                look.tag |= tag
            }
        }
    }
    /// The bin of a pretended drive, or of the room.
    fn bin_of(&self, at: &Path) -> PathBuf {
        let at = plain(at);
        let base = self
            .rules
            .volumes
            .iter()
            .map(|v| &v.0)
            .filter(|v| at.starts_with(v))
            .max_by_key(|v| v.as_os_str().len());
        base.unwrap_or(&self.room)
            .join("$Recycle.Bin")
            .join("S-1-5-21-0-0-0-1")
    }
    /// What lies in the pretended bins: name, where it was, and its place.
    pub fn in_bin(&self) -> BTreeMap<String, PathBuf> {
        let mut out = BTreeMap::new();
        for base in self.rules.volumes.iter().map(|v| &v.0).chain([&self.room]) {
            let Ok(list) = std::fs::read_dir(self.bin_of(&base.join("x"))) else {
                continue;
            };
            for e in list.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Some(rest) = name.strip_prefix("$I") {
                    let was = bin::note_says(&std::fs::read(e.path()).unwrap()).unwrap();
                    let place = e.path().with_file_name(format!("$R{rest}"));
                    if std::fs::symlink_metadata(&place).is_ok() {
                        out.insert(was.to_string_lossy().into_owned(), place);
                    }
                }
            }
        }
        out
    }

    // --- the same with and without a disk that forgets -------------------

    fn does_write(&self, file: &File, at: u64, from: &[u8]) -> Res<()> {
        self.still(Call::Write, file)?;
        let mut bad;
        let mut from = from;
        if let Some((_, seed)) = self.spoils().filter(|_| !from.is_empty()) {
            bad = from.to_vec();
            bad[seed as usize % from.len()] ^= 0x15;
            from = &bad;
        }
        if self.rules.full && at + from.len() as u64 > self.real.look(file)?.stamp.size {
            return Err(Fault::new(Call::Write, 112));
        }
        match &self.disk {
            Some(disk) => disk.write(file, at, from),
            None => self.real.write(file, at, from),
        }
    }
    fn does_rename(&self, volume: VolumeId, file: &File, to: &Folder, name: &Name) -> Res<()> {
        self.still(Call::Rename, file)?;
        match &self.disk {
            Some(disk) => disk.rename(volume, file, to, name),
            None => self.real.rename(file, to, name),
        }
    }
    /// The file that is really meant by this short name.
    fn long(&self, at: &Folder, name: &Name) -> Option<Name> {
        let (short, long) = self.rules.short?;
        let meant = name.to_string() == short && at.place.join(long).exists();
        Name::text(long).ok().filter(|_| meant)
    }
    /// Something new is there now.
    fn made(&self, volume: VolumeId, path: &Path) {
        if let Some(disk) = &self.disk {
            disk.made(volume, &verbatim(path).unwrap())
        }
    }
    /// This very call writes a wrong byte.
    fn spoils(&self) -> Option<(u64, u64)> {
        self.rules.spoil.filter(|s| s.0 == self.count())
    }
    fn spoil(&self, path: &Path) {
        let Some((_, seed)) = self.spoils() else {
            return;
        };
        let mut dice = Dice::seed(seed);
        let path = verbatim(path).unwrap();
        let side = dice.below(2) == 0 && spoil(&self.room, &path, "side", &mut dice);
        if !side {
            spoil(&self.room, &path, "", &mut dice);
        }
    }

    // --- Windows' engine -------------------------------------------------

    /// This order fails, as `Rules::orders` says, and is counted.
    fn bad(&self, order: &Order) -> Option<u32> {
        let (from, to, _) = told_of(order);
        let is = |at: &Option<PathBuf>, text: &str| {
            let at = at.as_ref();
            at.is_some_and(|at| at.to_string_lossy().contains(text))
        };
        let mut rules = self.rules.orders.iter();
        let rule = rules.find(|(text, _)| is(&from, text) || is(&to, text))?;
        self.bad_orders.fetch_add(1, SeqCst);
        Some(rule.1)
    }

    /// The file that Windows' engine takes for this one, and its folder.
    fn theirs(&self, at: &Folder, name: &Name) -> Res<(Folder, Name)> {
        let path = as_windows_reads(&at.dos.join(name.os()));
        let bad = Fault::new(Call::Shell, 123);
        let home = self.real.folder(path.parent().ok_or(bad)?, Will::Change)?;
        Ok((home, Name::of(&path).ok_or(bad)?))
    }
    fn order(&self, order: &Order) -> Res<Arrived> {
        let fault = |code| Fault::new(Call::Shell, code);
        let io = |e: std::io::Error| fault(e.raw_os_error().unwrap_or(1) as u32);
        match order {
            Order::Recycle { at, name } => {
                let volume = at.volume.id;
                let (from, name) = self.theirs(at, name)?;
                let path = from.dos.join(name.os());
                // Windows waits for nobody: what somebody holds stays.
                let file = self
                    .real
                    .open(&from, &name, How::Remove)
                    .map_err(|f| fault(f.code))?;
                let bin = self.bin_of(&path);
                std::fs::create_dir_all(&bin).map_err(io)?;
                let n = self.real.random() as u32;
                let end = Path::new(&name.os())
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy()))
                    .unwrap_or_default();
                let note = bin.join(format!("$I{n:08x}{end}"));
                std::fs::write(&note, bin::note(&plain(&path))).map_err(io)?;
                self.made(volume, &note);
                let home = self.real.folder(&bin, Will::Change)?;
                let new = Name::text(&format!("$R{n:08x}{end}")).unwrap();
                self.does_rename(volume, &file, &home, &new)
                    .map_err(|f| fault(f.code))?;
                let mut stamp = file.stamp();
                if !at.volume.lasting_ids() {
                    stamp.id = 0
                }
                stamp.volume = volume;
                Ok(Arrived::Binned(Binned {
                    stamp,
                    place: home.place.join(new.os()),
                }))
            }
            Order::Restore { bin, to } => {
                let home = self.real.folder(bin.parent().unwrap(), Will::Change)?;
                let name = Name::of(bin).unwrap();
                self.land(&home, &name, to)
            }
            Order::Rename { from, to } => {
                if from.0.volume.id != to.0.volume.id {
                    return Err(fault(17));
                }
                let (home, name) = self.theirs(from.0, from.1)?;
                self.land(&home, &name, to)
            }
            Order::Copy { from, to } => {
                let (a, an) = self.theirs(from.0, from.1)?;
                let (b, bn) = self.theirs(to.0, to.1)?;
                let mut new = bn.clone();
                for n in 2.. {
                    match self.real.copy((&a, &an), (&b, &new), &|_| true) {
                        Err(f) if f.why() == Why::Taken => new = bn.again(n, false),
                        r => {
                            r?;
                            break;
                        }
                    }
                }
                self.arrived(to.0, &new)?;
                Ok(Arrived::Named(new))
            }
        }
    }
    /// A copy has come: without what its drive cannot hold, and perhaps not
    /// the same.
    fn arrived(&self, at: &Folder, name: &Name) -> Res<()> {
        self.poorer(at, name)?;
        let path = at.dos.join(name.os());
        self.spoil(&path);
        self.made(at.volume.id, &path);
        Ok(())
    }
    /// What a stick or a server cannot hold is lost, and its times are rough.
    fn poorer(&self, at: &Folder, name: &Name) -> Res<()> {
        if at.volume.streams {
            return Ok(());
        }
        let file = self.real.open(at, name, How::Dress)?;
        for s in self.real.streams(&file)?.iter().filter(|s| !s.main()) {
            let mut path = at.dos.join(name.os()).into_os_string();
            path.push(String::from_utf16_lossy(&s.name));
            std::fs::remove_file(path).unwrap();
        }
        let two = 20_000_000;
        let written = file.look.written.div_ceil(two) * two;
        self.real.dress(
            &file,
            Dress {
                attrs: None,
                written: Some(written),
                created: None,
            },
        )
    }
    /// A rename that takes another name when the first is taken, as Windows'
    /// engine does with the flag it is always given.
    fn land(&self, a: &Folder, an: &Name, to: &(&Folder, &Name)) -> Res<Arrived> {
        let (b, bn) = self.theirs(to.0, to.1)?;
        let file = self.real.open(a, an, How::Rename)?;
        let mut new = bn.clone();
        for n in 2.. {
            match self.does_rename(to.0.volume.id, &file, &b, &new) {
                Err(f) if f.why() == Why::Taken => new = bn.again(n, false),
                r => return r.map(|()| Arrived::Named(new)),
            }
        }
        unreachable!()
    }
    /// The orders by Windows' own engine, with what it did written down.
    fn really(&self, orders: &[Order], told: ToldOfAll, may: May) -> Vec<Res<Arrived>> {
        let place = |f: &Folder, n: &Name| f.place.join(n.os());
        let was: Vec<_> = orders
            .iter()
            .map(|o| match (o, &self.disk) {
                (Order::Rename { from: (f, n), .. }, Some(disk)) => {
                    std::fs::symlink_metadata(place(f, n))
                        .is_ok()
                        .then(|| disk.before(&place(f, n)))
                }
                _ => None,
            })
            .collect();
        // Never with the question for an administrator.
        let said = self.real.shell(orders, false, told, may);
        for ((order, was), r) in orders.iter().zip(was).zip(&said) {
            let Ok(Arrived::Named(name)) = r else {
                continue;
            };
            match (order, was) {
                (Order::Copy { to, .. }, _) => self.arrived(to.0, name).unwrap(),
                (Order::Rename { to, .. }, Some(was)) => {
                    let disk = self.disk.as_ref().unwrap();
                    disk.moved(to.0.volume.id, was, &place(to.0, name))
                }
                _ => {}
            }
        }
        said
    }
}
impl Sys for Lab {
    fn without(&self, step: Step) -> bool {
        self.rules.without == Some(step)
    }
    fn folder(&self, at: &Path, will: Will) -> Res<Folder> {
        self.go(
            Self::line(Call::Folder, at, 0),
            || (),
            || {
                // The drives of the lab are folders of one, so its root cannot
                // say which of them is gone. A plan asks it after something was
                // not found.
                let root = at.components().count() <= 2;
                if root && !self.away.lock().unwrap().is_empty() {
                    return Err(Fault::new(Call::Folder, no_drive(Call::Folder)));
                }
                let mut folder = self.real.folder(at, will)?;
                self.pretend(&mut folder);
                if self.pulled(folder.volume.id) {
                    return Err(Fault::new(Call::Folder, no_drive(Call::Folder)));
                }
                let dos = plain(&folder.dos);
                let is_in = |all: &[PathBuf]| all.iter().any(|p| dos.starts_with(p));
                let shut = is_in(&self.rules.protected) && !is_in(&self.rules.open);
                if will == Will::Change && shut {
                    return Err(Fault::new(Call::Folder, 5));
                }
                Ok(folder)
            },
        )
    }
    /// Each drive of the lab answers for itself, by its folder of the room.
    fn is_there(&self, at: &Path, volume: &VolumeId) -> Res<bool> {
        let mut all = self.rules.volumes.iter();
        let home = all.find(|v| v.1.id == *volume).map(|v| v.0.clone());
        let root = || at.components().take(2).collect();
        let line = Self::line(Call::Folder, &home.unwrap_or_else(root), 0);
        self.go(line.on(*volume), || (), || Ok(true))
    }
    fn open(&self, at: &Folder, name: &Name, how: How) -> Res<File> {
        self.go(
            Self::below(Call::Open, at, name),
            || (),
            || {
                let long = self.long(at, name).filter(|_| how != How::New);
                let mut file = self.real.open(at, long.as_ref().unwrap_or(name), how)?;
                self.marked(&at.dos.join(name.os()), &mut file.look);
                match (how, &self.disk) {
                    (How::New, _) => self.made(at.volume.id, &at.dos.join(name.os())),
                    (How::Disk, Some(disk)) => disk.read_past(&file),
                    _ => {}
                }
                Ok(file)
            },
        )
    }
    fn open_stream(&self, at: &Folder, name: &Name, stream: &Stream, how: How) -> Res<File> {
        self.go(
            Self::below(Call::Open, at, name),
            || (),
            || {
                let file = self.real.open_stream(at, name, stream, how)?;
                match (how, &self.disk) {
                    (How::New, Some(disk)) => disk.new_stream(&file),
                    (How::Disk, Some(disk)) => disk.read_past(&file),
                    _ => {}
                }
                Ok(file)
            },
        )
    }
    fn look(&self, file: &File) -> Res<Look> {
        self.go(
            Self::about(Call::Look, file),
            || (),
            || {
                let mut look = self.real.look(file)?;
                self.marked(&file.at, &mut look);
                Ok(look)
            },
        )
    }
    fn name(&self, file: &File) -> Res<Name> {
        let volume = file.look.stamp.volume;
        let server = |v: &(PathBuf, Volume)| v.1.id == volume && !v.1.local;
        self.go(
            Self::about(Call::Look, file),
            || (),
            || {
                self.real.still(Call::Look, &file.pass, false)?;
                name_of(file, !self.rules.volumes.iter().any(server))
            },
        )
    }
    fn list(&self, at: &Folder) -> Res<Vec<Entry>> {
        self.go(
            Self::line(Call::List, &at.dos, at.stamp.id).on(at.volume.id),
            || (),
            || {
                let mut all = self.real.list(at)?;
                // A real bin is hidden from its drive's list too.
                all.retain(|e| e.name.to_string() != "$Recycle.Bin");
                for e in &mut all {
                    self.marked(&at.dos.join(e.name.os()), &mut e.look)
                }
                Ok(all)
            },
        )
    }
    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Res<usize> {
        self.go(
            Self::about(Call::Read, file),
            || (),
            || self.real.read(file, at, into),
        )
    }
    fn write(&self, file: &File, at: u64, from: &[u8]) -> Res<()> {
        let half = || {
            // A disk that forgets loses pages of it, wherever they are.
            let part = if self.disk.is_some() {
                from
            } else {
                &from[..from.len() / 2]
            };
            let _ = self.does_write(file, at, part);
        };
        let line = Line {
            said: if file.at.to_string_lossy().contains("journal") {
                from.to_vec()
            } else {
                vec![]
            },
            ..Self::about(Call::Write, file)
        };
        self.go(line, half, || self.does_write(file, at, from))
    }
    fn reserve(&self, file: &File, size: u64) -> Res<()> {
        self.go(
            Self::about(Call::Reserve, file),
            || (),
            || {
                self.still(Call::Reserve, file)?;
                if self.rules.full && size > self.real.look(file)?.stamp.size {
                    return Err(Fault::new(Call::Reserve, 112));
                }
                match &self.disk {
                    Some(disk) => disk.reserve(file, size),
                    None => self.real.reserve(file, size),
                }
            },
        )
    }
    fn flush(&self, file: &File, how: Flush) -> Res<()> {
        let line = Line {
            flush: Some(how),
            ..Self::about(Call::Flush, file)
        };
        self.go(
            line,
            || (),
            || {
                self.still(Call::Flush, file)?;
                if self.rules.quick {
                    may_flush(file)?
                } else {
                    self.real.flush(file, how)?
                }
                if let Some(disk) = &self.disk {
                    disk.flushed(file, how, file.look.stamp.id != 0)
                }
                Ok(())
            },
        )
    }
    fn flush_folder(&self, at: &Folder) -> Res<()> {
        let line = Line {
            flush: Some(Flush::Disk),
            folder: true,
            ..Self::line(Call::Flush, &at.dos, at.stamp.id).on(at.volume.id)
        };
        assert!(at.change, "a folder opened to read cannot be flushed");
        self.go(
            line,
            || (),
            || {
                self.real.still(Call::Flush, &at.pass, true)?;
                if !self.rules.quick {
                    self.real.flush_folder(at)?
                }
                if let Some(disk) = &self.disk {
                    if at.volume.lasting_ids() || !self.rules.deaf {
                        disk.flushed_names(at.volume.id)
                    }
                }
                Ok(())
            },
        )
    }
    fn streams(&self, file: &File) -> Res<Vec<Stream>> {
        self.go(
            Self::about(Call::Streams, file),
            || (),
            || self.real.streams(file),
        )
    }
    fn copy(&self, from: (&Folder, &Name), to: (&Folder, &Name), told: Told) -> Res<()> {
        let (a, b) = (from.0.dos.join(from.1.os()), to.0.dos.join(to.1.os()));
        let line = Line {
            to: Some(b.clone()),
            ..Self::line(Call::Copy, &a, 0).on(self.worse(from.0, to.0))
        };
        let half = || {
            // Full size and half of the content, as a copy that was cut is.
            let all = std::fs::read(&a).unwrap_or_default();
            let mut part = all[..all.len() / 2].to_vec();
            part.resize(all.len(), 0);
            let _ = std::fs::write(&b, part);
            self.made(to.0.volume.id, &b)
        };
        self.go(line, half, || {
            if self.rules.full {
                return Err(Fault::new(Call::Copy, 112));
            }
            self.real.copy(from, to, told)?;
            self.arrived(to.0, to.1)
        })
    }
    fn make_folder(&self, at: &Folder, name: &Name) -> Res<()> {
        self.go(
            Self::below(Call::MakeFolder, at, name),
            || (),
            || {
                self.real.make_folder(at, name)?;
                self.made(at.volume.id, &at.dos.join(name.os()));
                Ok(())
            },
        )
    }
    fn link_data(&self, link: &File) -> Res<Vec<u8>> {
        self.go(
            Self::about(Call::LinkData, link),
            || (),
            || self.real.link_data(link),
        )
    }
    fn make_link(&self, at: &Folder, name: &Name, directory: bool, data: &[u8]) -> Res<()> {
        self.go(
            Self::below(Call::MakeLink, at, name),
            || (),
            || {
                self.real.make_link(at, name, directory, data)?;
                self.made(at.volume.id, &at.dos.join(name.os()));
                Ok(())
            },
        )
    }
    fn dress(&self, file: &File, dress: Dress) -> Res<()> {
        self.go(
            Self::about(Call::Dress, file),
            || (),
            || {
                self.still(Call::Dress, file)?;
                match &self.disk {
                    Some(disk) => disk.dress(file, dress),
                    None => self.real.dress(file, dress),
                }
            },
        )
    }
    fn rename(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        let line = Line {
            to: Some(to.dos.join(name.os())),
            ..Self::about(Call::Rename, file)
        };
        self.go(
            line,
            || (),
            || {
                if file.look.stamp.volume != to.volume.id {
                    return Err(Fault::new(Call::Rename, 17));
                }
                if self.long(to, name).is_some() {
                    return Err(Fault::new(Call::Rename, 183));
                }
                self.does_rename(to.volume.id, file, to, name)
            },
        )
    }
    fn swap(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        let line = Line {
            to: Some(to.dos.join(name.os())),
            ..Self::about(Call::Swap, file)
        };
        self.go(
            line,
            || (),
            || {
                self.still(Call::Swap, file)?;
                match &self.disk {
                    Some(disk) => disk.swap(file, to, name),
                    None => self.real.swap(file, to, name),
                }
            },
        )
    }
    fn remove(&self, file: File, known: Option<&[Stream]>) -> Res<()> {
        self.go(
            Self::about(Call::Remove, &file),
            || (),
            || {
                self.still(Call::Remove, &file)?;
                match &self.disk {
                    Some(disk) => disk.remove(file, known),
                    None => self.real.remove(file, known),
                }
            },
        )
    }
    fn by_id(&self, near: &Folder, id: u128) -> Res<Option<Found>> {
        self.go(
            Self::line(Call::ById, &near.dos, id).on(near.volume.id),
            || (),
            || {
                let mut found = self.real.by_id(near, id)?;
                if let Some(f) = &mut found {
                    f.bin |=
                        f.at.place
                            .parent()
                            .is_some_and(|p| p.ends_with("S-1-5-21-0-0-0-1"));
                    if self.disk.as_ref().is_some_and(|d| d.is_gone(&f.at.place)) {
                        return Ok(None);
                    }
                }
                Ok(found)
            },
        )
    }
    fn never(&self, drives: Vec<VolumeId>) {
        *self.never.lock().unwrap() = drives;
        self.tell_guard()
    }
    fn may_link(&self) -> bool {
        self.rules.links
    }
    fn turn(&self, may: May) -> Option<Box<dyn Any>> {
        if !self.has_turn(may) {
            return None;
        }
        let real = self.rules.windows || self.rules.bin == BinIs::Real;
        let turn = if real {
            Some(self.real.turn(may)?)
        } else {
            may(false).then_some(None)?
        };
        self.inside.store(true, SeqCst);
        Some(Box::new(Inside(self.inside.clone(), turn)))
    }
    fn shell(
        &self,
        orders: &[Order],
        _asking: bool,
        told: ToldOfAll,
        may: May,
    ) -> Vec<Res<Arrived>> {
        let real = self.rules.bin == BinIs::Real;
        let (folder, name) = match &orders[0] {
            Order::Copy { to, .. } | Order::Restore { to, .. } => *to,
            Order::Rename { from, .. } => *from,
            Order::Recycle { at, name } => (*at, *name),
        };
        let volume = match &orders[0] {
            Order::Copy { from, to } => self.worse(from.0, to.0),
            _ => folder.volume.id,
        };
        let own = self.rules.windows
            && orders
                .iter()
                .all(|o| matches!(o, Order::Copy { .. } | Order::Rename { .. }));
        let copies = matches!(orders[0], Order::Copy { .. });
        let turn = copies || self.inside.load(SeqCst) || self.has_turn(may);
        // The real engine asks by itself, when its turn has come.
        if !turn || (!real && !own && !may(false)) {
            let not = |_| Err(Fault::new(Call::Shell, 1223));
            return orders.iter().map(not).collect();
        }
        let still = self.real.still_all(orders);
        let all = |orders: &[Order]| -> Vec<Res<Arrived>> {
            if orders.is_empty() {
                vec![]
            } else if !still() {
                let no = |_| Err(Fault::new(Call::Shell, REFUSED));
                orders.iter().map(no).collect()
            } else if real || own {
                self.really(orders, told, may)
            } else if self.rules.bin == BinIs::Off
                && matches!(orders.first(), Some(Order::Recycle { .. }))
            {
                orders
                    .iter()
                    .map(|_| Err(Fault::new(Call::Shell, NO_BIN)))
                    .collect()
            } else {
                let row = InARow::default();
                let one = |(n, o)| {
                    if row.over() {
                        return Err(Fault::new(Call::Shell, UNTRIED));
                    }
                    let said = match self.bad(o) {
                        Some(code) => Err(Fault::new(Call::Shell, code)),
                        None => self.order(o),
                    };
                    row.saw(said.as_ref().err().map(|f| f.code));
                    told(0, n as u32 + 1);
                    said
                };
                orders.iter().enumerate().map(one).collect()
            }
        };
        let half = || {
            all(&orders[..orders.len() / 2]);
        };
        let mut said = vec![];
        let line = Line {
            orders: orders.iter().map(told_of).collect(),
            ..Self::line(Call::Shell, &folder.dos.join(name.os()), 0).on(volume)
        };
        let r = self.go(line, half, || {
            said = all(orders);
            Ok(())
        });
        match r {
            Ok(()) if self.rules.mute => orders
                .iter()
                .map(|_| Err(Fault::new(Call::Shell, NO_ANSWER)))
                .collect(),
            Ok(()) => said,
            Err(f) => orders.iter().map(|_| Err(f)).collect(),
        }
    }
    fn space(&self, at: &Folder) -> Res<u64> {
        self.go(
            Self::line(Call::Space, &at.dos, 0).on(at.volume.id),
            || (),
            || {
                let free = self.real.space(at)?;
                Ok(match self.rules.space {
                    Some(free) => free,
                    None if self.rules.full => 0,
                    None => free,
                })
            },
        )
    }
    fn bin(&self, at: &Folder) -> Res<BinRoom> {
        self.go(
            Self::line(Call::Bin, &at.dos, 0).on(at.volume.id),
            || (),
            || {
                self.real.still(Call::Bin, &at.pass, false)?;
                match self.rules.bin {
                    BinIs::Real => self.real.bin(at),
                    BinIs::Pretend(free) if at.volume.bin => Ok(BinRoom { on: true, free }),
                    _ => Ok(BinRoom { on: false, free: 0 }),
                }
            },
        )
    }
    /// Never the owner's, whatever bin the test has.
    fn bins(&self, drive: Option<&Path>) -> Vec<PathBuf> {
        let local = self.rules.volumes.iter().filter(|v| v.1.local);
        let drives = local.map(|v| &v.0).chain([&self.room]);
        match drive {
            Some(path) => vec![self.bin_of(path)],
            None => drives.map(|d| self.bin_of(d)).collect(),
        }
    }
    fn holders(&self, at: &Folder, name: &Name) -> Vec<Holder> {
        // Windows takes a quarter of a second to say.
        if self.rules.quick {
            return vec![];
        }
        self.real.holders(at, name)
    }
    fn wait(&self, ms: u32) {
        self.waited.fetch_add(ms.into(), SeqCst);
        if self.rules.kill {
            self.real.wait(ms)
        }
    }
    fn now(&self) -> u64 {
        self.real.now()
    }
    fn random(&self) -> u128 {
        self.real.random()
    }
    fn threads(&self) -> usize {
        self.rules.threads
    }
}

mod tests {
    use super::*;
    /// The room's folder is the only one that may be removed whole.
    #[test]
    fn a_room_is_made_and_goes() {
        let room = Room::new("room");
        let path = room.path().to_owned();
        std::fs::write(room.at("f"), b"x").unwrap();
        let real = Real::new(Guard::only(&path).unwrap());
        assert!(real.folder(Path::new(r"C:\Users"), Will::Read).is_err());
        assert!(real.folder(&path, Will::Change).is_ok());
        drop(room);
        assert!(!path.exists());
    }
    /// The pretended engine of Windows takes one name for another, just as the
    /// real one does.
    #[test]
    fn a_path_as_windows_reads_it() {
        let read = |p: &str| as_windows_reads(Path::new(p)).display().to_string();
        assert_eq!(read(r"\\?\C:\a\twin.\f.txt "), r"C:\a\twin\f.txt");
        assert_eq!(read(r"C:\a\ b\.c"), r"C:\a\ b\.c");
    }
    /// Only a room of a run that has ended long ago, and only what is in it.
    #[test]
    fn old_rooms_go() {
        let other = Room::new("stays");
        std::fs::write(other.at("f"), b"x").unwrap();
        let mut ended = std::process::Command::new("cmd");
        let mut ended = ended.args(["/c", "exit"]).spawn().unwrap();
        ended.wait().unwrap();
        let ended = ended.id();
        let sys = Real::new(Guard::only(other.path()).unwrap());
        // Made in the guarded room, dressed there, and then put beside it.
        let make = |process: u32, hours: u64| {
            let name = Name::text(&format!("{MARK}old-{process}-{hours:08x}")).unwrap();
            let here = other.at(&name.to_string());
            std::fs::create_dir(&here).unwrap();
            junction(&here.join("way"), other.path());
            let home = sys.folder(other.path(), Will::Change).unwrap();
            let file = sys.open(&home, &name, How::Dress).unwrap();
            let created = Some(sys.now() - hours * 3600 * 10_000_000 - 1);
            let dress = Dress {
                attrs: None,
                written: None,
                created,
            };
            sys.dress(&file, dress).unwrap();
            drop(file);
            let there = temp().join(name.os());
            std::fs::rename(&here, &there).unwrap();
            Room(there)
        };
        let (old, new) = (make(ended, 2), make(ended, 0));
        let mine = make(std::process::id(), 3);
        clear_old_rooms();
        assert!(!old.path().exists());
        assert!(new.path().exists() && mine.path().exists());
        assert!(other.at("f").exists(), "it was only a way to it");
    }
    /// One that was pulled out stays away, by every way to it.
    #[test]
    fn a_drive_that_is_pulled_out() {
        let room = Room::new("pulled");
        std::fs::create_dir(room.at("b")).unwrap();
        std::fs::write(room.at("b/f"), b"x").unwrap();
        let b = drive(2, Fs::Ntfs);
        let rules = Rules {
            pull: Some((3, b.id)),
            volumes: vec![(room.at("b"), b)],
            ..Rules::default()
        };
        let lab = Lab::new(room.path(), rules);
        let name = Name::text("f").unwrap();
        let at = lab.folder(&room.at("b"), Will::Change).unwrap();
        let file = lab.open(&at, &name, How::Look).unwrap();
        for _ in 0..2 {
            assert_eq!(lab.look(&file).unwrap_err().why(), Why::Gone);
            assert_eq!(
                lab.open(&at, &name, How::Look).unwrap_err().why(),
                Why::Missing
            );
            assert!(lab.folder(&room.at("b"), Will::Read).is_err());
            assert!(lab.folder(room.path(), Will::Read).is_ok());
        }
        lab.put_back();
        assert!(lab.look(&file).is_ok() && lab.folder(&room.at("b"), Will::Read).is_ok());
    }
}
