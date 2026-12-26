//! A room for tests that change files, and the real worker in it.
//!
//! The room is a folder the test has just made below the system's temporary
//! one, and the engine's own guard lets nothing out of it. The worker is the
//! one of the program, on a thread of the test. Only the Recycle Bin is not
//! Windows': it is a folder of the room, so that nobody's own bin is touched.
use fileops::{guard::*, names::*, sys::*, work, Real};
use platform_win::listing;
use std::{
    any::Any,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        Arc, Mutex, PoisonError,
    },
    thread::JoinHandle,
    time::Duration,
};

const MARK: &str = "sable-files-room-";
/// How the bin of one person is called.
const PERSON: &str = "S-1-5-21-0-0-0-1";
/// The note Windows keeps about something in the bin: a version, the size, the
/// time and where it was.
fn note(was: &Path, size: u64) -> Vec<u8> {
    let path: Vec<u16> = wide(was.as_os_str()).into_iter().chain([0]).collect();
    let time = 133_000_000_000_000_000_u64;
    let head = [2, size, time].into_iter().flat_map(u64::to_le_bytes);
    let units = (path.len() as u32).to_le_bytes();
    let text = path.into_iter().flat_map(u16::to_le_bytes);
    head.chain(units).chain(text).collect()
}
/// In the letters of the disk, which is how the worker answers.
fn temp() -> PathBuf {
    plain(&std::fs::canonicalize(std::env::temp_dir()).unwrap())
}
/// What a test wants to be otherwise than on this PC.
#[derive(Default)]
pub struct Rules {
    /// Each file takes this many milliseconds more to copy.
    pub slow: AtomicU32,
    /// And in that time it cannot be broken off.
    pub firm: AtomicBool,
    /// The worker stays this many milliseconds longer with nothing to do. A
    /// very long question is not heard before all of it is there.
    pub stays: AtomicU32,
    /// There is no bin.
    pub no_bin: AtomicBool,
    /// Windows' engine is at work for somebody else.
    pub turn: AtomicBool,
    /// The drive below this folder was pulled out.
    pub gone: Mutex<Option<PathBuf>>,
    /// This folder of the room is another drive.
    pub other: Mutex<Option<PathBuf>>,
    /// Nobody may open this folder.
    pub closed: Mutex<Option<PathBuf>>,
    /// The file of this name cannot be copied, or none where that is `*`, and
    /// what Windows says of that.
    pub broken: Mutex<Option<(&'static str, u32)>>,
    /// These have the file open, whoever asks.
    pub held: Mutex<Vec<Holder>>,
    /// The worker is a process of its own, which can be ended by force.
    pub apart: AtomicBool,
    children: Mutex<Vec<Child>>,
    /// One that is started dies at once.
    pub dies: AtomicBool,
    /// So many were started.
    pub started: AtomicU32,
}
const PLACE: &str = "SABLE_FILES_ROOM";
const SLOW: &str = "SABLE_FILES_ROOM_SLOW";
/// The worker of a room as a process. A test starts it and nobody else.
#[test]
#[ignore = "Is started by other tests"]
fn worker_apart() {
    let Some(path) = std::env::var_os(PLACE) else {
        return;
    };
    let slow = std::env::var(SLOW).unwrap().parse().unwrap();
    let rules = Arc::new(Rules::default());
    rules.slow.store(slow, SeqCst);
    let (sys, home) = Room::pretend(Path::new(&path), &rules).unwrap();
    work::run(sys, &home, Duration::from_millis(400)).unwrap();
}
pub struct Room {
    path: PathBuf,
    pub rules: Arc<Rules>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}
impl Room {
    pub fn new(what: &str) -> Arc<Self> {
        let n = windows::core::GUID::new().unwrap().to_u128() as u32;
        let path = temp().join(format!("{MARK}{what}-{}-{n:08x}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        std::fs::create_dir(path.join("home")).unwrap();
        Arc::new(Self {
            path,
            rules: Arc::default(),
            workers: Mutex::default(),
        })
    }
    /// Where the journal is.
    pub fn home(&self) -> PathBuf {
        self.at("home")
    }
    pub fn at(&self, rest: &str) -> PathBuf {
        self.path.join(rest)
    }
    pub fn file(&self, rest: &str, text: &str) -> PathBuf {
        let path = self.at(rest);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
    pub fn folder(&self, rest: &str) -> PathBuf {
        let path = self.at(rest);
        std::fs::create_dir_all(&path).unwrap();
        path
    }
    pub fn read(&self, rest: &str) -> String {
        std::fs::read_to_string(self.at(rest)).unwrap()
    }
    /// The names in a folder, in their order.
    pub fn names(&self, rest: &str) -> Vec<String> {
        let all = std::fs::read_dir(self.at(rest)).unwrap().flatten();
        let mut all: Vec<_> = all
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }
    /// Where the files in the bin of the room were.
    pub fn in_bin(&self) -> Vec<PathBuf> {
        self.binned().into_iter().map(|b| b.from).collect()
    }
    /// The same, and where they lie now.
    pub fn binned(&self) -> Vec<listing::Binned> {
        let all = std::fs::read_dir(self.bin()).into_iter().flatten();
        let file = |e: std::fs::DirEntry| {
            let place = e.path();
            let note = fileops::bin::note_of(&Name::of(&place)?)?;
            let note = std::fs::read(place.with_file_name(note.os())).ok()?;
            let from = fileops::bin::note_says(&note)?;
            Some(listing::Binned { place, from })
        };
        let mut out: Vec<_> = all.flatten().filter_map(file).collect();
        out.sort_by(|a, b| a.from.cmp(&b.from));
        out
    }
    fn bin(&self) -> PathBuf {
        self.at("$Recycle.Bin").join(PERSON)
    }
    /// Be the worker until there was nothing to do for a moment. For
    /// [`Jobs::new`](super::Jobs::new).
    pub fn start(self: &Arc<Self>) -> impl Fn() -> std::io::Result<()> + Send + Sync + 'static {
        let room = self.clone();
        move || {
            room.rules.started.fetch_add(1, SeqCst);
            if room.rules.dies.load(SeqCst) {
                return Ok(());
            }
            if room.rules.apart.load(SeqCst) {
                return room.start_apart();
            }
            let (sys, home) = Self::pretend(&room.path, &room.rules)?;
            let idle = Duration::from_millis(400 + u64::from(room.rules.stays.load(SeqCst)));
            let worker = std::thread::spawn(move || {
                work::run(sys, &home, idle).unwrap();
            });
            let mut all = room.workers.lock().unwrap_or_else(PoisonError::into_inner);
            all.push(worker);
            Ok(())
        }
    }
    fn pretend(path: &Path, rules: &Arc<Rules>) -> std::io::Result<(Arc<Pretend>, PathBuf)> {
        let guard = Guard::only(path).map_err(|_| std::io::ErrorKind::NotFound)?;
        let sys = Arc::new(Pretend {
            real: Real::new(guard),
            bin: path.join("$Recycle.Bin").join(PERSON),
            rules: rules.clone(),
        });
        Ok((sys, path.join("home")))
    }
    fn start_apart(&self) -> std::io::Result<()> {
        // The name of the test without that of the program.
        let (_, module) = module_path!().split_once("::").unwrap();
        let worker = Command::new(std::env::current_exe()?)
            .args([&format!("{module}::worker_apart"), "--exact", "--ignored"])
            .env(PLACE, &self.path)
            .env(SLOW, self.rules.slow.load(SeqCst).to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        self.children().push(worker);
        Ok(())
    }
    fn children(&self) -> std::sync::MutexGuard<'_, Vec<Child>> {
        let children = self.rules.children.lock();
        children.unwrap_or_else(PoisonError::into_inner)
    }
    /// End the workers that are processes, as Windows does it when one falls.
    pub fn end_workers(&self) {
        for mut worker in self.children().drain(..) {
            let _ = worker.kill();
            worker.wait().unwrap();
        }
    }
    /// Wait until no worker is left, which takes a moment after the last job.
    pub fn is_quiet(&self) {
        for mut worker in self.children().drain(..) {
            worker.wait().unwrap();
        }
        loop {
            let next = self.workers.lock().unwrap().pop();
            match next {
                Some(worker) => worker.join().unwrap(),
                None => return,
            }
        }
    }
    /// Remove the room. Whoever still works in it is waited for.
    pub fn end(&self) {
        self.is_quiet();
        let name = self.path.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with(MARK) && self.path.parent() == Some(&temp()));
        let _ = std::fs::remove_dir_all(verbatim(&self.path).unwrap());
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(verbatim(&self.path).unwrap());
    }
}

struct Pretend {
    real: Real,
    bin: PathBuf,
    rules: Arc<Rules>,
}
impl Pretend {
    /// Wait while somebody else has the turn, for as long as the test wants
    /// it. False where `may` has ended that.
    fn has_turn(&self, may: May) -> bool {
        while self.rules.turn.load(SeqCst) {
            if !may(true) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20))
        }
        may(false)
    }
    /// What Windows says about a drive that was pulled out, also to somebody
    /// who had a folder of it open.
    fn there(&self, at: &Folder, call: Call) -> Res<()> {
        let gone = self.rules.gone.lock().unwrap();
        let is_gone = gone.as_ref().is_some_and(|g| plain(&at.dos).starts_with(g));
        match is_gone {
            true => Err(Fault::new(call, 1167)),
            false => Ok(()),
        }
    }
    fn order(&self, order: &Order) -> Res<Arrived> {
        let io = |e: std::io::Error| Fault::new(Call::Shell, e.raw_os_error().unwrap_or(1) as u32);
        match order {
            Order::Recycle { at, name } => {
                let file = self.real.open(at, name, How::Remove)?;
                std::fs::create_dir_all(&self.bin).map_err(io)?;
                let n = self.real.random() as u32;
                let was = plain(&at.dos.join(name.os()));
                let text = note(&was, file.stamp().size);
                std::fs::write(self.bin.join(format!("$I{n:08x}")), text).map_err(io)?;
                let home = self.real.folder(&self.bin, Will::Change)?;
                let new = Name::text(&format!("$R{n:08x}")).unwrap();
                self.real.rename(&file, &home, &new)?;
                Ok(Arrived::Binned(Binned {
                    stamp: file.stamp(),
                    place: home.place.join(new.os()),
                }))
            }
            Order::Restore { bin, to } => {
                let home = self.real.folder(bin.parent().unwrap(), Will::Change)?;
                let file = self
                    .real
                    .open(&home, &Name::of(bin).unwrap(), How::Rename)?;
                self.real.rename(&file, to.0, to.1)?;
                Ok(Arrived::Named(to.1.clone()))
            }
            // Everything else in a room is done by our own engine.
            _ => Err(Fault::new(Call::Shell, 50)),
        }
    }
}
impl Sys for Pretend {
    fn folder(&self, at: &Path, will: Will) -> Res<Folder> {
        let mut folder = self.real.folder(at, will)?;
        self.there(&folder, Call::Folder)?;
        let dos = plain(&folder.dos);
        if self.rules.closed.lock().unwrap().as_ref() == Some(&dos) {
            return Err(Fault::new(Call::Folder, 5));
        }
        let other = self.rules.other.lock().unwrap();
        if other.as_ref().is_some_and(|o| dos.starts_with(o)) {
            let id = VolumeId { guid: 2, serial: 2 };
            folder.volume = Arc::new(Volume {
                id,
                ..(*folder.volume).clone()
            });
            folder.stamp.volume = id
        }
        Ok(folder)
    }
    /// A drive of the room is a folder in it, so the root of the real one
    /// cannot answer for it. What is asked about does.
    fn is_there(&self, at: &Path, volume: &VolumeId) -> Res<bool> {
        match self.folder(at, Will::Read) {
            // This folder went, and not its drive.
            Err(f) if f.why() == Why::Missing => Ok(true),
            at => at.map(|at| at.volume.id == *volume),
        }
    }
    fn open(&self, at: &Folder, name: &Name, how: How) -> Res<File> {
        self.there(at, Call::Open)?;
        self.real.open(at, name, how)
    }
    fn open_stream(&self, at: &Folder, name: &Name, stream: &Stream, how: How) -> Res<File> {
        self.real.open_stream(at, name, stream, how)
    }
    fn look(&self, file: &File) -> Res<Look> {
        self.real.look(file)
    }
    fn name(&self, file: &File) -> Res<Name> {
        self.real.name(file)
    }
    fn list(&self, at: &Folder) -> Res<Vec<Entry>> {
        self.real.list(at)
    }
    fn read(&self, file: &File, at: u64, into: &mut [u8]) -> Res<usize> {
        self.real.read(file, at, into)
    }
    fn write(&self, file: &File, at: u64, from: &[u8]) -> Res<()> {
        self.real.write(file, at, from)
    }
    fn reserve(&self, file: &File, size: u64) -> Res<()> {
        self.real.reserve(file, size)
    }
    fn flush(&self, file: &File, how: Flush) -> Res<()> {
        self.real.flush(file, how)
    }
    fn flush_folder(&self, at: &Folder) -> Res<()> {
        self.real.flush_folder(at)
    }
    fn streams(&self, file: &File) -> Res<Vec<Stream>> {
        self.real.streams(file)
    }
    fn copy(&self, from: (&Folder, &Name), to: (&Folder, &Name), told: Told) -> Res<()> {
        let slow = self.rules.slow.load(SeqCst);
        for _ in 0..slow.div_ceil(5) {
            if !told(0) && !self.rules.firm.load(SeqCst) {
                return Err(Fault::new(Call::Copy, 1235));
            }
            std::thread::sleep(Duration::from_millis(5))
        }
        self.there(to.0, Call::Copy)?;
        let broken = *self.rules.broken.lock().unwrap();
        if let Some((_, code)) = broken.filter(|b| b.0 == "*" || from.1.os() == b.0) {
            return Err(Fault::new(Call::Copy, code));
        }
        self.real.copy(from, to, told)
    }
    fn make_folder(&self, at: &Folder, name: &Name) -> Res<()> {
        self.real.make_folder(at, name)
    }
    fn link_data(&self, link: &File) -> Res<Vec<u8>> {
        self.real.link_data(link)
    }
    fn make_link(&self, at: &Folder, name: &Name, directory: bool, data: &[u8]) -> Res<()> {
        self.real.make_link(at, name, directory, data)
    }
    fn dress(&self, file: &File, dress: Dress) -> Res<()> {
        self.real.dress(file, dress)
    }
    fn rename(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        self.real.rename(file, to, name)
    }
    fn swap(&self, file: &File, to: &Folder, name: &Name) -> Res<()> {
        self.real.swap(file, to, name)
    }
    fn remove(&self, file: File, known: Option<&[Stream]>) -> Res<()> {
        self.real.remove(file, known)
    }
    fn by_id(&self, near: &Folder, id: u128) -> Res<Option<Found>> {
        let mut found = self.real.by_id(near, id)?;
        if let Some(f) = &mut found {
            f.bin |= f.at.place.parent().is_some_and(|p| p.ends_with(PERSON))
        }
        Ok(found)
    }
    fn turn(&self, may: May) -> Option<Box<dyn Any>> {
        self.has_turn(may).then(|| Box::new(()) as Box<dyn Any>)
    }
    fn shell(
        &self,
        orders: &[Order],
        _asking: bool,
        told: ToldOfAll,
        may: May,
    ) -> Vec<Res<Arrived>> {
        if !self.has_turn(may) {
            let no = |_: &Order| Err(Fault::new(Call::Shell, 1223));
            return orders.iter().map(no).collect();
        }
        let one = |(n, order)| {
            let said = self.order(order);
            told(0, n as u32 + 1);
            said
        };
        orders.iter().enumerate().map(one).collect()
    }
    fn may_link(&self) -> bool {
        true
    }
    fn space(&self, at: &Folder) -> Res<u64> {
        self.real.space(at)
    }
    fn bin(&self, _: &Folder) -> Res<BinRoom> {
        let on = !self.rules.no_bin.load(SeqCst);
        Ok(BinRoom {
            on,
            free: if on { 1 << 30 } else { 0 },
        })
    }
    fn bins(&self, _: Option<&Path>) -> Vec<PathBuf> {
        vec![self.bin.clone()]
    }
    fn never(&self, drives: Vec<VolumeId>) {
        self.real.never(drives)
    }
    fn holders(&self, _: &Folder, _: &Name) -> Vec<Holder> {
        self.rules.held.lock().unwrap().clone()
    }
    fn wait(&self, ms: u32) {
        self.real.wait(ms)
    }
    fn now(&self) -> u64 {
        self.real.now()
    }
    fn random(&self) -> u128 {
        self.real.random()
    }
    fn threads(&self) -> usize {
        1
    }
}
