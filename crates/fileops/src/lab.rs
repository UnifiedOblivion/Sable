//! Tests stand here between the engine and Windows.
//!
//! `Room` is the one folder a test may touch. `Lab` is `Real` with a guard for
//! that room, and answers for what this PC does not have or must not be asked
//! for: a second drive, a stick, a full disk, a bin that is not the owner's.
use crate::{guard::*, names::*, real::Real, sys::*};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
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
impl Room {
    pub fn new(what: &str) -> Self {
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
    /// The call with this number fails with this code.
    pub fail: Option<(u64, u32)>,
    /// Every call of this kind on a path that contains this fails, beginning
    /// with the call of the number in `from`.
    pub always: Vec<(Call, String, u32)>,
    pub from: u64,
    /// Copies and renames of Windows' engine are its own. What goes to the bin
    /// and comes out of it is still as `bin` says.
    pub windows: bool,
    /// Folders of the room where only an administrator may write.
    pub protected: Vec<PathBuf>,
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
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            bin: BinIs::Pretend(1 << 30),
            stop: None,
            kill: false,
            fail: None,
            always: vec![],
            from: 0,
            windows: false,
            protected: vec![],
            volumes: vec![],
            never: vec![],
            space: None,
            hook: None,
            quick: true,
            threads: 1,
            links: true,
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
    pub flush: Option<Flush>,
    pub ok: bool,
}
pub struct Lab {
    real: Real,
    pub room: PathBuf,
    rules: Rules,
    count: AtomicU64,
    dead: AtomicBool,
    log: Mutex<Vec<Line>>,
    pub waited: AtomicU64,
    never: Mutex<Vec<VolumeId>>,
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
    }
}
impl Lab {
    pub fn new(room: &Path, rules: Rules) -> Arc<Self> {
        tell_of_crashes();
        Arc::new(Self {
            real: Real::new(Guard::only(room).unwrap()),
            room: room.to_owned(),
            rules,
            count: AtomicU64::new(0),
            dead: AtomicBool::new(false),
            log: Mutex::default(),
            waited: AtomicU64::new(0),
            never: Mutex::default(),
        })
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
        match self.rules.stop {
            Some(Stop::Before(at)) if at == n => return Err(Fault::new(call, self.die())),
            Some(Stop::Middle(at)) if at == n => {
                half();
                return Err(Fault::new(call, self.die()));
            }
            _ => {}
        }
        let text = line.at.to_string_lossy();
        let always = self
            .rules
            .always
            .iter()
            .find(|a| a.0 == call && n >= self.rules.from && text.contains(&a.1))
            .map(|a| a.2);
        let code = self.rules.fail.filter(|f| f.0 == n).map(|f| f.1).or(always);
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
    fn line(call: Call, at: &Path, id: u128) -> Line {
        Line {
            n: 0,
            call,
            at: at.to_owned(),
            to: None,
            id,
            flush: None,
            ok: false,
        }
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
                    let was = std::fs::read_to_string(e.path()).unwrap();
                    let place = e.path().with_file_name(format!("$R{rest}"));
                    if std::fs::symlink_metadata(&place).is_ok() {
                        out.insert(was, place);
                    }
                }
            }
        }
        out
    }
    fn order(&self, order: &Order) -> Res<Arrived> {
        let fault = |code| Fault::new(Call::Shell, code);
        let io = |e: std::io::Error| fault(e.raw_os_error().unwrap_or(1) as u32);
        match order {
            Order::Recycle { at, name } => {
                let from = at.dos.join(name.os());
                // Windows waits for nobody: what somebody holds stays.
                let file = self
                    .real
                    .open(at, name, How::Remove)
                    .map_err(|f| fault(f.code))?;
                let bin = self.bin_of(&from);
                std::fs::create_dir_all(&bin).map_err(io)?;
                let n = self.real.random() as u32;
                let end = Path::new(&name.os())
                    .extension()
                    .map(|e| format!(".{}", e.to_string_lossy()))
                    .unwrap_or_default();
                std::fs::write(
                    bin.join(format!("$I{n:08x}{end}")),
                    plain(&from).to_string_lossy().as_bytes(),
                )
                .map_err(io)?;
                let home = self.real.folder(&bin, Will::Change)?;
                let new = Name::text(&format!("$R{n:08x}{end}")).unwrap();
                self.real
                    .rename(&file, &home, &new)
                    .map_err(|f| fault(f.code))?;
                Ok(Arrived::Binned(Binned {
                    stamp: file.stamp(),
                    place: home.place.join(new.os()),
                }))
            }
            Order::Restore { bin, to } => {
                let home = self.real.folder(bin.parent().unwrap(), Will::Change)?;
                let name = Name::of(bin).unwrap();
                self.land(&home, &name, to.0, to.1)
            }
            Order::Rename {
                from: (a, an),
                to: (b, bn),
            } => {
                if a.volume.id != b.volume.id {
                    return Err(fault(17));
                }
                self.land(a, an, b, bn)
            }
            Order::Copy {
                from: (a, an),
                to: (b, bn),
            } => {
                let mut new = (*bn).clone();
                for n in 2.. {
                    match self.real.copy((a, an), (b, &new), &|_| true) {
                        Err(f) if f.why() == Why::Taken => new = bn.again(n, false),
                        r => {
                            r?;
                            self.poorer(b, &new)?;
                            break;
                        }
                    }
                }
                Ok(Arrived::Named(new))
            }
        }
    }
    /// What a stick or a server cannot hold is lost, and its times are rough.
    fn poorer(&self, at: &Folder, name: &Name) -> Res<()> {
        if at.volume.streams() {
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
    fn land(&self, a: &Folder, an: &Name, b: &Folder, bn: &Name) -> Res<Arrived> {
        let file = self.real.open(a, an, How::Rename)?;
        let mut new = bn.clone();
        for n in 2.. {
            match self.real.rename(&file, b, &new) {
                Err(f) if f.why() == Why::Taken => new = bn.again(n, false),
                r => return r.map(|()| Arrived::Named(new)),
            }
        }
        unreachable!()
    }
}
impl Sys for Lab {
    fn folder(&self, at: &Path, will: Will) -> Res<Folder> {
        self.go(
            Self::line(Call::Folder, at, 0),
            || (),
            || {
                let mut folder = self.real.folder(at, will)?;
                self.pretend(&mut folder);
                let never = will != Will::Read
                    && self
                        .rules
                        .never
                        .iter()
                        .chain(&*self.never.lock().unwrap())
                        .any(|v| v.either(&folder.volume.id));
                if never {
                    return Err(Fault::new(Call::Folder, REFUSED));
                }
                let dos = plain(&folder.dos);
                if will == Will::Change && self.rules.protected.iter().any(|p| dos.starts_with(p)) {
                    return Err(Fault::new(Call::Folder, 5));
                }
                Ok(folder)
            },
        )
    }
    fn open(&self, at: &Folder, name: &Name, how: How) -> Res<File> {
        self.go(
            Self::line(Call::Open, &at.dos.join(name.os()), 0),
            || (),
            || self.real.open(at, name, how),
        )
    }
    fn open_stream(&self, at: &Folder, name: &Name, stream: &Stream, how: How) -> Res<File> {
        self.go(
            Self::line(Call::Open, &at.dos.join(name.os()), 0),
            || (),
            || self.real.open_stream(at, name, stream, how),
        )
    }
    fn look(&self, file: &File) -> Res<Look> {
        self.go(
            Self::line(Call::Look, &file.at, file.look.stamp.id),
            || (),
            || self.real.look(file),
        )
    }
    fn name(&self, file: &File) -> Res<Name> {
        self.go(
            Self::line(Call::Look, &file.at, file.look.stamp.id),
            || (),
            || self.real.name(file),
        )
    }
    fn list(&self, at: &Folder) -> Res<Vec<Entry>> {
        self.go(
            Self::line(Call::List, &at.dos, at.stamp.id),
            || (),
            || {
                let mut all = self.real.list(at)?;
                // A real bin is hidden from its drive's list too.
                all.retain(|e| e.name.to_string() != "$Recycle.Bin");
                Ok(all)
            },
        )
    }
    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Res<usize> {
        self.go(
            Self::line(Call::Read, &file.at, file.look.stamp.id),
            || (),
            || self.real.read(file, at, into),
        )
    }
    fn write(&self, file: &File, at: u64, from: &[u8]) -> Res<()> {
        let half = || {
            let _ = self.real.write(file, at, &from[..from.len() / 2]);
        };
        self.go(
            Self::line(Call::Write, &file.at, file.look.stamp.id),
            half,
            || self.real.write(file, at, from),
        )
    }
    fn reserve(&self, file: &File, size: u64) -> Res<()> {
        self.go(
            Self::line(Call::Reserve, &file.at, file.look.stamp.id),
            || (),
            || self.real.reserve(file, size),
        )
    }
    fn flush(&self, file: &File, how: Flush) -> Res<()> {
        let line = Line {
            flush: Some(how),
            ..Self::line(Call::Flush, &file.at, file.look.stamp.id)
        };
        self.go(
            line,
            || (),
            || {
                if self.rules.quick {
                    may_flush(file)
                } else {
                    self.real.flush(file, how)
                }
            },
        )
    }
    fn flush_folder(&self, at: &Folder) -> Res<()> {
        let line = Line {
            flush: Some(Flush::Disk),
            ..Self::line(Call::Flush, &at.dos, at.stamp.id)
        };
        assert!(at.change, "a folder opened to read cannot be flushed");
        self.go(
            line,
            || (),
            || {
                if self.rules.quick {
                    Ok(())
                } else {
                    self.real.flush_folder(at)
                }
            },
        )
    }
    fn streams(&self, file: &File) -> Res<Vec<Stream>> {
        self.go(
            Self::line(Call::Streams, &file.at, file.look.stamp.id),
            || (),
            || self.real.streams(file),
        )
    }
    fn copy(&self, from: (&Folder, &Name), to: (&Folder, &Name), told: Told) -> Res<()> {
        let (a, b) = (from.0.dos.join(from.1.os()), to.0.dos.join(to.1.os()));
        let line = Line {
            to: Some(b.clone()),
            ..Self::line(Call::Copy, &a, 0)
        };
        let half = || {
            // Full size and half of the content, as a copy that was cut is.
            let all = std::fs::read(&a).unwrap_or_default();
            let mut part = all[..all.len() / 2].to_vec();
            part.resize(all.len(), 0);
            let _ = std::fs::write(&b, part);
        };
        self.go(line, half, || {
            self.real.copy(from, to, told)?;
            self.poorer(to.0, to.1)
        })
    }
    fn make_folder(&self, at: &Folder, name: &Name) -> Res<()> {
        self.go(
            Self::line(Call::MakeFolder, &at.dos.join(name.os()), 0),
            || (),
            || self.real.make_folder(at, name),
        )
    }
    fn link_data(&self, link: &File) -> Res<Vec<u8>> {
        self.go(
            Self::line(Call::LinkData, &link.at, link.look.stamp.id),
            || (),
            || self.real.link_data(link),
        )
    }
    fn make_link(&self, at: &Folder, name: &Name, directory: bool, data: &[u8]) -> Res<()> {
        self.go(
            Self::line(Call::MakeLink, &at.dos.join(name.os()), 0),
            || (),
            || self.real.make_link(at, name, directory, data),
        )
    }
    fn dress(&self, file: &File, dress: Dress) -> Res<()> {
        self.go(
            Self::line(Call::Dress, &file.at, file.look.stamp.id),
            || (),
            || self.real.dress(file, dress),
        )
    }
    fn rename(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        let line = Line {
            to: Some(to.dos.join(name.os())),
            ..Self::line(Call::Rename, &file.at, file.look.stamp.id)
        };
        self.go(
            line,
            || (),
            || {
                if file.look.stamp.volume != to.volume.id {
                    return Err(Fault::new(Call::Rename, 17));
                }
                self.real.rename(file, to, name)
            },
        )
    }
    fn swap(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        let line = Line {
            to: Some(to.dos.join(name.os())),
            ..Self::line(Call::Swap, &file.at, file.look.stamp.id)
        };
        self.go(line, || (), || self.real.swap(file, to, name))
    }
    fn remove(&self, file: File) -> Res<()> {
        self.go(
            Self::line(Call::Remove, &file.at, file.look.stamp.id),
            || (),
            || self.real.remove(file),
        )
    }
    fn by_id(&self, near: &Folder, id: u128) -> Res<Option<Found>> {
        self.go(
            Self::line(Call::ById, &near.dos, id),
            || (),
            || {
                let mut found = self.real.by_id(near, id)?;
                if let Some(f) = &mut found {
                    f.bin |=
                        f.at.place
                            .parent()
                            .is_some_and(|p| p.ends_with("S-1-5-21-0-0-0-1"));
                }
                Ok(found)
            },
        )
    }
    fn never(&self, drives: Vec<VolumeId>) {
        *self.never.lock().unwrap() = drives
    }
    fn may_link(&self) -> bool {
        self.rules.links
    }
    fn shell(&self, orders: &[Order], _asking: bool, told: Told) -> Vec<Res<Arrived>> {
        let real = self.rules.bin == BinIs::Real;
        let at = match &orders[0] {
            Order::Copy { to, .. } | Order::Restore { to, .. } => to.0.dos.join(to.1.os()),
            Order::Rename {
                from: (at, name), ..
            }
            | Order::Recycle { at, name } => at.dos.join(name.os()),
        };
        let own = self.rules.windows
            && orders
                .iter()
                .all(|o| matches!(o, Order::Copy { .. } | Order::Rename { .. }));
        let all = |orders: &[Order]| -> Vec<Res<Arrived>> {
            if orders.is_empty() {
                vec![]
            } else if real || own {
                // Never with the question for an administrator.
                let said = self.real.shell(orders, false, told);
                for (order, r) in orders.iter().zip(&said) {
                    if let (Order::Copy { to: (at, _), .. }, Ok(Arrived::Named(name))) = (order, r)
                    {
                        if !at.volume.streams() {
                            self.poorer(at, name).unwrap()
                        }
                    }
                }
                said
            } else if self.rules.bin == BinIs::Off
                && matches!(orders.first(), Some(Order::Recycle { .. }))
            {
                orders
                    .iter()
                    .map(|_| Err(Fault::new(Call::Shell, NO_BIN)))
                    .collect()
            } else {
                orders.iter().map(|o| self.order(o)).collect()
            }
        };
        let half = || {
            all(&orders[..orders.len() / 2]);
        };
        let mut said = vec![];
        let r = self.go(Self::line(Call::Shell, &at, 0), half, || {
            said = all(orders);
            Ok(())
        });
        match r {
            Ok(()) => said,
            Err(f) => orders.iter().map(|_| Err(f)).collect(),
        }
    }
    fn space(&self, at: &Folder) -> Res<u64> {
        self.go(
            Self::line(Call::Space, &at.dos, 0),
            || (),
            || match self.rules.space {
                Some(free) => Ok(free),
                None => self.real.space(at),
            },
        )
    }
    fn bin(&self, at: &Folder) -> Res<BinRoom> {
        self.go(
            Self::line(Call::Bin, &at.dos, 0),
            || (),
            || match self.rules.bin {
                BinIs::Real => self.real.bin(at),
                BinIs::Pretend(free) if at.volume.bin => Ok(BinRoom { on: true, free }),
                _ => Ok(BinRoom { on: false, free: 0 }),
            },
        )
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
}
