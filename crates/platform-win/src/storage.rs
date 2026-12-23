use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub fn data_dir_in(local_app_data: &Path) -> Option<PathBuf> {
    Some(local_app_data.join("Sable")).filter(|p| crate::files::allowed(p))
}
pub fn legacy_data_dir_in(local_app_data: &Path) -> Option<PathBuf> {
    Some(local_app_data.join("ObsidianShell")).filter(|p| crate::files::allowed(p))
}
// Choose once per process. The updater replaces only sable.exe, so the marker
// survives a restart. Never redirect LOCALAPPDATA for apps launched by Sable.
enum Profile {
    Standard,
    Portable(PathBuf),
}

impl Profile {
    fn detect(exe: &Path) -> io::Result<Self> {
        let folder = exe.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if !crate::files::allowed(folder) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let marker = folder.join("sable.portable");
        match fs::symlink_metadata(&marker) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::Standard),
            Err(err) => return Err(err),
            Ok(meta) if meta.is_file() && crate::files::local(&marker) => {}
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
        let data = folder.join("Data");
        match fs::create_dir(&data) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
        if !crate::files::local(&data) || !data.is_dir() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self::Portable(data))
    }

    fn state(&self, again: bool) -> Option<Vec<u8>> {
        match self {
            Self::Portable(dir) => state_of(dir, again).ok().flatten(),
            Self::Standard => state_in(Path::new(&std::env::var_os("LOCALAPPDATA")?), again),
        }
    }
}

fn profile() -> &'static io::Result<Profile> {
    static PROFILE: std::sync::OnceLock<io::Result<Profile>> = std::sync::OnceLock::new();
    PROFILE.get_or_init(|| std::env::current_exe().and_then(|exe| Profile::detect(&exe)))
}

pub fn portable() -> bool {
    matches!(profile(), Ok(Profile::Portable(_)))
}

/// Detect an unwritable extraction before registering shortcuts or starting workers.
pub fn check_profile() -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;

    if let Profile::Portable(dir) = profile().as_ref().map_err(|err| err.kind())? {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
            .open(dir.join(format!(".write-check-{}", std::process::id())))?;
    }
    Ok(())
}

/// The name of the one Sable that writes a data folder, and whether it was
/// free. Each keeps the whole of the settings in memory, so of two the last
/// to save undoes what the other was told. The name is taken for as long as
/// anyone holds the handle, so one that goes on beside an older Sable keeps
/// its own too: when that one ends, the next to start still finds it taken.
/// Nothing when it may not even be asked for.
pub fn claim(dir: &Path) -> Option<(std::os::windows::io::OwnedHandle, bool)> {
    use std::os::windows::io::FromRawHandle;
    use windows::{
        core::HSTRING,
        Win32::{
            Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
            System::Threading::CreateMutexW,
        },
    };
    // The name may hold no separators, and must be the same in any version.
    let id = dir
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        });
    unsafe {
        // One that may not be opened belongs to a Sable run as administrator.
        let mutex = CreateMutexW(
            None,
            false,
            &HSTRING::from(format!("Local\\Sable-{id:016x}")),
        );
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = std::os::windows::io::OwnedHandle::from_raw_handle(mutex.ok()?.0);
        Some((handle, !taken))
    }
}

pub fn data_dir() -> Option<PathBuf> {
    match profile().as_ref().ok()? {
        Profile::Portable(dir) => Some(dir.clone()),
        Profile::Standard => data_dir_in(Path::new(&std::env::var_os("LOCALAPPDATA")?)),
    }
}

/// Decompress one bounded raw DEFLATE entry from a verified ZIP archive.
pub fn inflate_entry(bytes: &[u8], expected: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut result = Vec::new();
    flate2::read::DeflateDecoder::new(bytes)
        .take(expected as u64 + 1)
        .read_to_end(&mut result)?;
    if result.len() != expected {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(result)
}
/// The settings, and the copy of the last whole ones kept beside them.
const STATE: &str = "state.json";
const BACKUP: &str = "state.backup.json";
/// How long another program may hold a file before Sable goes on without it.
const MOMENT: Duration = Duration::from_millis(400);
/// The same for the settings as Sable starts. Nothing is on screen yet, and
/// a session without them is worth waiting to avoid.
const START: Duration = Duration::from_secs(3);
/// Try again while another program holds the file: a virus scanner, a backup
/// or a sync has it for a moment, and it is not gone.
fn patiently<T>(wait: Duration, mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const HELD: [i32; 3] = [5, 32, 33];
    let until = Instant::now() + wait;
    loop {
        match attempt() {
            Err(e)
                if e.raw_os_error().is_some_and(|code| HELD.contains(&code))
                    && Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(20))
            }
            done => return done,
        }
    }
}
/// The whole of a small file of Sable's own.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    patiently(MOMENT, || fs::read(path))
}
/// What is known of one state file.
struct Known {
    path: PathBuf,
    /// What it held when it was last read or saved. Nothing for one that is
    /// there and has not been read: the session goes by defaults then, not
    /// by the user's choices.
    last: Option<Vec<u8>>,
    /// It may not be saved over for now. It has not been read, or it is
    /// damaged and could not be set aside.
    locked: bool,
    /// The copy stood in for it, and the user has not been told.
    restored: bool,
}
static KNOWN: std::sync::Mutex<Vec<Known>> = std::sync::Mutex::new(vec![]);
fn known() -> std::sync::MutexGuard<'static, Vec<Known>> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}
fn note(path: &Path, last: Option<Vec<u8>>, locked: bool) {
    let mut all = known();
    match all.iter_mut().find(|k| k.path == path) {
        Some(k) => (k.last, k.locked) = (last, locked),
        None => all.push(Known {
            path: path.into(),
            last,
            locked,
            restored: false,
        }),
    }
}
fn last(path: &Path) -> Option<Vec<u8>> {
    known().iter().find(|k| k.path == path)?.last.clone()
}
fn locked(path: &Path) -> bool {
    known().iter().any(|k| k.path == path && k.locked)
}
fn whole(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(bytes).is_ok()
}
/// The saved state of one profile, or nothing for a new one. A copy of the
/// last whole one is kept beside it. It stands in for a file that is cut
/// short or was edited by hand into something else, and that file is set
/// aside, not lost. A locked one is only looked at `again` when asked to:
/// who reads it by the way gets what the session goes by.
fn state_of(dir: &Path, again: bool) -> io::Result<Option<Vec<u8>>> {
    let path = dir.join(STATE);
    let wait = match known().iter().find(|k| k.path == path) {
        _ if again => Duration::ZERO,
        Some(k) if k.locked => {
            return k
                .last
                .clone()
                .map(Some)
                .ok_or(io::ErrorKind::WouldBlock.into())
        }
        Some(_) => MOMENT,
        None => START,
    };
    let bytes = match patiently(wait, || fs::read(&path)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            known().retain(|k| k.path != path);
            return Ok(None);
        }
        Err(e) => {
            let last = last(&path);
            if last.is_none() {
                note(&path, None, true)
            }
            return last.map(Some).ok_or(e);
        }
    };
    let backup = dir.join(BACKUP);
    if whole(&bytes) {
        if fs::read(&backup).ok().as_ref() != Some(&bytes) {
            // Not waited for: the save that follows writes it too.
            let _ = write(&backup, &bytes, Duration::ZERO);
        }
        note(&path, Some(bytes.clone()), false);
        return Ok(Some(bytes));
    }
    let kept = match last(&path).filter(|k| whole(k)) {
        Some(kept) => Some(kept),
        None => match patiently(wait, || fs::read(&backup)) {
            Ok(kept) => Some(kept).filter(|k| whole(k)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            // Held, it is no reason to start over with defaults.
            Err(e) => {
                note(&path, None, true);
                return Err(e);
            }
        },
    };
    let wait = wait.min(MOMENT);
    let aside = write(&dir.join("state.damaged.json"), &bytes, wait).is_ok();
    let restored = aside && kept.is_some();
    let state = kept.unwrap_or(bytes);
    note(&path, Some(state.clone()), !aside);
    if restored {
        let _ = write(&path, &state, wait);
        if let Some(k) = known().iter_mut().find(|k| k.path == path) {
            k.restored = true
        }
    }
    Ok(Some(state))
}
/// Read `state.json` from `%LOCALAPPDATA%\Sable`, falling back once to
/// `%LOCALAPPDATA%\ObsidianShell\state.json` (and copying it into `Sable`)
/// if the legacy file exists and `Sable\state.json` does not yet exist.
/// Strictly refuses `D:`.
pub fn read_state_in(local_app_data: &Path) -> Option<Vec<u8>> {
    state_in(local_app_data, false)
}
fn state_in(local_app_data: &Path, again: bool) -> Option<Vec<u8>> {
    let dir = data_dir_in(local_app_data)?;
    // One that cannot be read is not one that does not exist: an old
    // profile must never be copied over it.
    if let Some(bytes) = state_of(&dir, again).ok()? {
        return Some(bytes);
    }
    let primary = dir.join(STATE);
    let legacy = legacy_data_dir_in(local_app_data)?.join(STATE);
    let wait = if again { Duration::ZERO } else { START };
    match patiently(wait, || fs::read(&legacy)) {
        Ok(bytes) => {
            let _ = save(&primary, &bytes);
            Some(bytes)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        // The settings are there, under the old name. Defaults saved now
        // would keep them from ever being taken over.
        Err(_) => {
            note(&primary, None, true);
            None
        }
    }
}
pub fn read_state() -> Option<Vec<u8>> {
    profile().as_ref().ok()?.state(false)
}
/// Whether the settings may not be saved for now, because their file could
/// not be read or, damaged, could not be set aside.
pub fn held() -> bool {
    data_dir().is_some_and(|dir| locked(&dir.join(STATE)))
}
/// Look at settings that are held once more, without waiting. True when they
/// can be read and saved again.
pub fn read_again() -> bool {
    if let Ok(profile) = profile() {
        profile.state(true);
    }
    !held()
}
/// Whether the copy has stood in for damaged settings since this was last
/// asked.
pub fn stood_in() -> bool {
    data_dir().is_some_and(|dir| restored(&dir.join(STATE)))
}
fn restored(path: &Path) -> bool {
    known()
        .iter_mut()
        .any(|k| k.path == path && std::mem::take(&mut k.restored))
}
/// One set of settings laid over another, name by name. What a newer Sable
/// keeps in the file, and this one has no name for, stays in it.
pub fn over(kept: &[u8], new: &[u8]) -> Vec<u8> {
    type Names = serde_json::Map<String, serde_json::Value>;
    let mut state: Names = serde_json::from_slice(kept).unwrap_or_default();
    state.extend(serde_json::from_slice::<Names>(new).unwrap_or_default());
    serde_json::to_vec(&state).unwrap_or_default()
}
/// Replace a file whole. Settings are also copied to the file that stands in
/// for them, so that one is never older than what was last saved.
pub fn save(path: &Path, data: &[u8]) -> io::Result<()> {
    let state = path.file_name().is_some_and(|name| name == STATE);
    if state && locked(path) {
        return Err(io::Error::other("the file can’t be read for now"));
    }
    write(path, data, MOMENT)?;
    if state {
        note(path, Some(data.into()), false);
        if whole(data) {
            let _ = write(&path.with_file_name(BACKUP), data, MOMENT);
        }
    }
    Ok(())
}
fn write(path: &Path, data: &[u8], wait: Duration) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let done = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        patiently(wait, || fs::rename(&tmp, path))
    })();
    if done.is_err() {
        // Half a file on a full disk only takes more of it.
        let _ = fs::remove_file(&tmp);
    }
    done
}
use crate::discovery::{self, Application};
/// The most items one Dock holds: apps, folders, shortcuts, spacers and
/// widgets together. The Dock sizes its spring arrays from this.
pub const MAX_PINS: usize = 24;
/// The built-in shortcuts a Dock can hold, by id.
pub const SHORTCUTS: [&str; 8] = [
    "shortcut:recycle-bin",
    "shortcut:this-pc",
    "shortcut:downloads",
    "shortcut:documents",
    "shortcut:desktop",
    "shortcut:control-panel",
    "shortcut:settings",
    "shortcut:show-desktop",
];
/// The widgets a Dock can hold, by id. The clock is a preference, not an
/// item: it keeps its own place at the Dock's trailing end.
pub const WIDGETS: [&str; 3] = ["widget:volume", "widget:media", "widget:system"];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ItemKind {
    #[default]
    App,
    Folder,
    Shortcut,
    Spacer,
    Widget,
}
impl ItemKind {
    fn is_app(&self) -> bool {
        *self == Self::App
    }
    /// An item that stands for an application or a folder on disk.
    pub fn launches(self) -> bool {
        matches!(self, Self::App | Self::Folder)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SpacerStyle {
    #[default]
    Gap,
    Divider,
}
/// One item of the Dock, in order. An app written by an older build has
/// only `id` and `path`, and is still written back as exactly that.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct DockItem {
    #[serde(default, skip_serializing_if = "ItemKind::is_app")]
    pub kind: ItemKind,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<SpacerStyle>,
}
impl DockItem {
    pub fn app(id: impl Into<String>, path: Option<PathBuf>) -> Self {
        Self {
            id: id.into(),
            path,
            ..Default::default()
        }
    }
    pub fn spacer(n: usize, style: SpacerStyle) -> Self {
        Self {
            kind: ItemKind::Spacer,
            id: format!("spacer:{n}"),
            path: None,
            style: Some(style),
        }
    }
    /// A built-in shortcut or widget, by its id.
    pub fn built_in(id: &str) -> Option<Self> {
        let kind = if SHORTCUTS.contains(&id) {
            ItemKind::Shortcut
        } else if WIDGETS.contains(&id) {
            ItemKind::Widget
        } else {
            return None;
        };
        Some(Self {
            kind,
            id: id.into(),
            ..Default::default()
        })
    }
    pub fn spacer_style(&self) -> SpacerStyle {
        self.style.unwrap_or_default()
    }
    /// Whether the id fits the kind. An app may not borrow a built-in's
    /// name, and a built-in must be one this build knows.
    fn valid(&self) -> bool {
        let reserved = ["shortcut:", "widget:", "spacer:"]
            .iter()
            .any(|p| self.id.starts_with(p));
        match self.kind {
            ItemKind::App | ItemKind::Folder => !self.id.is_empty() && !reserved,
            ItemKind::Shortcut => SHORTCUTS.contains(&self.id.as_str()),
            ItemKind::Widget => WIDGETS.contains(&self.id.as_str()),
            ItemKind::Spacer => self.id.strip_prefix("spacer:").is_some_and(|n| {
                !n.is_empty() && n.len() <= 4 && n.bytes().all(|b| b.is_ascii_digit())
            }),
        }
    }
}
/// An item of a newer Sable, as the file has it. It is not shown, and goes
/// back into the file behind the nearest item it stood behind.
#[derive(Debug, PartialEq)]
struct Newer {
    item: serde_json::Value,
    before: Vec<String>,
}
impl Newer {
    /// Whether an item is one: it has a name, and this build cannot read it
    /// or knows no built-in called that.
    fn is(item: &serde_json::Value) -> bool {
        let id = item["id"].as_str().unwrap_or_default();
        match serde_json::from_value::<DockItem>(item.clone()) {
            Err(_) => !id.is_empty(),
            Ok(pin) => match pin.kind {
                ItemKind::Shortcut => !pin.valid() && id.starts_with("shortcut:"),
                ItemKind::Widget => !pin.valid() && id.starts_with("widget:"),
                _ => false,
            },
        }
    }
}
#[derive(Default, Debug, PartialEq)]
pub struct Pins(pub Vec<DockItem>, Vec<Newer>);
impl From<Vec<DockItem>> for Pins {
    fn from(items: Vec<DockItem>) -> Self {
        Self(items, vec![])
    }
}
impl Pins {
    pub fn restore(bytes: &[u8], apps: &mut Vec<Application>) -> Self {
        #[derive(serde::Deserialize)]
        struct State {
            dock_pins: Vec<serde_json::Value>,
        }
        let mut pins = Self::default();
        if let Ok(state) = serde_json::from_slice::<State>(bytes) {
            // Each item is read on its own: one a newer build wrote, of a
            // kind this build does not know, is kept aside and the rest show.
            for item in state.dock_pins {
                if Newer::is(&item) {
                    if pins.1.len() < MAX_PINS {
                        let before = pins.0.iter().map(|p| p.id.clone()).collect();
                        pins.1.push(Newer { item, before })
                    }
                    continue;
                }
                let Ok(mut pin) = serde_json::from_value::<DockItem>(item) else {
                    continue;
                };
                if pins.0.len() == MAX_PINS {
                    continue;
                }
                if !pin.kind.launches() {
                    pin.path = None
                } else if let Some(path) = &pin.path {
                    if let Some(app) = discovery::dropped(path) {
                        pin.id = app.id.clone();
                        if !apps.iter().any(|a| a.id == pin.id) {
                            apps.push(app)
                        }
                    }
                }
                if pin.kind != ItemKind::Spacer {
                    pin.style = None
                }
                pins.insert(pins.0.len(), pin);
            }
        } else if bytes.is_empty() {
            pins.sync_taskbar(apps);
        } else {
            pins = Self::sample(apps);
        }
        pins
    }
    pub fn sample(apps: &[Application]) -> Self {
        apps.iter()
            .filter(|a| crate::taskbar::eligible(a))
            .take(5)
            .map(|a| DockItem::app(&a.id, None))
            .collect::<Vec<_>>()
            .into()
    }
    pub fn sync_taskbar(&mut self, apps: &mut Vec<Application>) {
        let mut order = crate::taskbar::pins(apps);
        if order.is_empty() {
            order = Self::sample(apps).0
        }
        self.replace_apps(order);
    }
    pub fn replace_apps(&mut self, mut order: Vec<DockItem>) {
        self.0.retain(|p| p.kind != ItemKind::App);
        order.truncate(MAX_PINS - self.0.len());
        order.append(&mut self.0);
        self.0 = order;
    }
    pub fn position(&self, id: &str) -> Option<usize> {
        self.0.iter().position(|p| p.id == id)
    }
    pub fn insert(&mut self, at: usize, pin: DockItem) -> bool {
        if !pin.valid() || self.0.len() >= MAX_PINS || self.position(&pin.id).is_some() {
            return false;
        }
        self.0.insert(at.min(self.0.len()), pin);
        true
    }
    /// A spacer no other spacer of this Dock is named as.
    pub fn new_spacer(&self, style: SpacerStyle) -> DockItem {
        let taken = |id: String| {
            self.position(&id).is_some() || self.1.iter().any(|newer| newer.item["id"] == id)
        };
        let n = (1..).find(|n| !taken(format!("spacer:{n}"))).unwrap_or(1);
        DockItem::spacer(n, style)
    }
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(i) = self.position(id) else {
            return false;
        };
        self.0.remove(i);
        true
    }
    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.0.len() || to >= self.0.len() {
            return false;
        }
        let item = self.0.remove(from);
        self.0.insert(to, item);
        true
    }
    /// Every item for the file, those of a newer Sable among them.
    fn all(&self) -> serde_json::Result<Vec<serde_json::Value>> {
        let place = |newer: &Newer| {
            let nearest = newer.before.iter().rev().find_map(|id| self.position(id));
            nearest.map_or(0, |i| i + 1)
        };
        let mut all = vec![];
        for i in 0..=self.0.len() {
            let here = self.1.iter().filter(|newer| place(newer) == i);
            all.extend(here.map(|newer| newer.item.clone()));
            if let Some(pin) = self.0.get(i) {
                all.push(serde_json::to_value(pin)?)
            }
        }
        Ok(all)
    }
    pub fn write(&self, path: &Path, search: &[u8]) -> io::Result<()> {
        let mut state: serde_json::Value = serde_json::from_slice(search)?;
        state["dock_pins"] = self.all()?.into();
        save(path, &serde_json::to_vec_pretty(&state)?)
    }
}
#[test]
fn taskbar_preserves_non_apps_and_respects_capacity() {
    let keep = vec![
        DockItem::spacer(1, SpacerStyle::Gap),
        DockItem::built_in("widget:volume").unwrap(),
        DockItem::built_in("shortcut:this-pc").unwrap(),
    ];
    let mut pins = Pins::from(keep.clone());
    pins.insert(0, DockItem::app("old", None));
    pins.replace_apps(
        (0..32)
            .rev()
            .map(|n| DockItem::app(n.to_string(), None))
            .collect(),
    );
    assert_eq!(pins.0.len(), MAX_PINS);
    assert_eq!(pins.position("31"), Some(0));
    assert_eq!(&pins.0[MAX_PINS - keep.len()..], keep);
}

#[test]
fn ordered_pin_roundtrip() {
    let mut apps: Vec<_> = (0..15)
        .map(|i| Application {
            id: i.to_string(),
            ..Default::default()
        })
        .collect();
    let mut pins = Pins::restore(b"{}", &mut apps);
    assert_eq!(pins.0.len(), 5);
    assert!(!pins.insert(0, pins.0[2].clone()));
    assert!(pins.reorder(2, 0));
    assert_eq!(pins.position("2"), Some(0));
    assert!(pins.remove("1"));
    assert!(!pins.remove("1"));
    let custom = DockItem::app("shared", Some(PathBuf::from("missing.lnk")));
    assert!(pins.insert(1, custom));
    for i in 5..15 {
        assert!(pins.insert(i, DockItem::app(i.to_string(), None)))
    }
    // The rest of the room goes to built-ins and spacers.
    for id in SHORTCUTS.iter().take(6) {
        assert!(pins.insert(usize::MAX, DockItem::built_in(id).unwrap()))
    }
    assert!(pins.insert(3, pins.new_spacer(SpacerStyle::Gap)));
    assert!(pins.insert(9, pins.new_spacer(SpacerStyle::Divider)));
    assert!(pins.insert(0, DockItem::built_in("widget:volume").unwrap()));
    assert_eq!(pins.0.len(), MAX_PINS);
    assert!(!pins.insert(MAX_PINS, DockItem::app("limit", None)));
    assert!(!pins.reorder(MAX_PINS, 0));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("pins-{}.json", std::process::id()));
    pins.write(&path, br#"{"aliases":{"x":"y"}}"#).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(Pins::restore(&bytes, &mut apps), pins);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["aliases"]["x"],
        "y"
    );
    assert!(Pins::restore(br#"{"dock_pins":[]}"#, &mut apps)
        .0
        .is_empty());
}
/// A file an apps-only build wrote loads whole, and is written back byte
/// for byte: an app item carries no `kind` and no `style`.
#[test]
fn legacy_pins_are_byte_compatible() {
    let legacy = br#"{
  "aliases": {
    "x": "y"
  },
  "dock_pins": [
    {
      "id": "Vivaldi"
    },
    {
      "id": "shared",
      "path": "missing.lnk"
    },
    {
      "id": "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"
    }
  ]
}"#;
    let mut apps = vec![];
    let pins = Pins::restore(legacy, &mut apps);
    assert_eq!(
        pins.0,
        [
            DockItem::app("Vivaldi", None),
            DockItem::app("shared", Some(PathBuf::from("missing.lnk"))),
            DockItem::app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", None),
        ]
    );
    assert!(pins.0.iter().all(|p| p.kind == ItemKind::App));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("legacy-pins-{}.json", std::process::id()));
    pins.write(&path, br#"{"aliases":{"x":"y"}}"#).unwrap();
    assert_eq!(fs::read(&path).unwrap(), legacy);
    let _ = fs::remove_file(&path);
    // The old struct, as an older build declares it, still reads a file
    // this build wrote with every new kind in it.
    #[derive(serde::Deserialize)]
    struct OldPin {
        id: String,
    }
    let mut mixed = Pins::restore(legacy, &mut apps);
    assert!(mixed.insert(1, DockItem::built_in("shortcut:recycle-bin").unwrap()));
    assert!(mixed.insert(2, mixed.new_spacer(SpacerStyle::Divider)));
    assert!(mixed.insert(9, DockItem::built_in("widget:system").unwrap()));
    let text = serde_json::to_string(&mixed.0).unwrap();
    assert_eq!(
        text,
        concat!(
            r#"[{"id":"Vivaldi"},{"kind":"Shortcut","id":"shortcut:recycle-bin"},"#,
            r#"{"kind":"Spacer","id":"spacer:1","style":"Divider"},"#,
            r#"{"id":"shared","path":"missing.lnk"},"#,
            r#"{"id":"Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"},"#,
            r#"{"kind":"Widget","id":"widget:system"}]"#
        )
    );
    let old: Vec<OldPin> = serde_json::from_str(&text).unwrap();
    assert_eq!(old.len(), 6);
    assert_eq!(old[0].id, "Vivaldi");
    let state = format!(r#"{{"dock_pins":{text}}}"#);
    assert_eq!(Pins::restore(state.as_bytes(), &mut apps), mixed);
}
/// What does not belong is dropped on load, one item at a time.
#[test]
fn dock_items_are_validated() {
    let mut apps = vec![];
    let state = br#"{"dock_pins":[
        {"id":"A"},
        {"kind":"Shortcut","id":"shortcut:format-disk"},
        {"kind":"Hologram","id":"future"},
        {"kind":"Widget","id":"widget:volume","path":"C:\\x","style":"Divider"},
        {"id":"widget:volume"},
        {"kind":"Spacer","id":"spacer:2"},
        {"kind":"Spacer","id":"spacer:2","style":"Divider"},
        {"kind":"Spacer","id":"gap"},
        {"kind":"Folder","id":"shortcut:this-pc"},
        {"id":""},
        {"kind":"Shortcut","id":"shortcut:this-pc","style":"Gap"},
        7
    ]}"#;
    let pins = Pins::restore(state, &mut apps);
    assert_eq!(
        pins.0,
        [
            DockItem::app("A", None),
            DockItem::built_in("widget:volume").unwrap(),
            DockItem {
                kind: ItemKind::Spacer,
                id: "spacer:2".into(),
                path: None,
                style: None,
            },
            DockItem::built_in("shortcut:this-pc").unwrap(),
        ]
    );
    assert_eq!(pins.0[2].spacer_style(), SpacerStyle::Gap);
    assert_eq!(pins.new_spacer(SpacerStyle::Gap).id, "spacer:1");
    assert!(DockItem::built_in("shortcut:recycle-bin").is_some());
    assert!(DockItem::built_in("widget:clock").is_none());
    assert!(DockItem::built_in("Vivaldi").is_none());
    // A file with more than the limit keeps the first items.
    let many: Vec<_> = (0..40)
        .map(|i| DockItem::app(i.to_string(), None))
        .collect();
    let state = format!(
        r#"{{"dock_pins":{}}}"#,
        serde_json::to_string(&many).unwrap()
    );
    let pins = Pins::restore(state.as_bytes(), &mut apps);
    assert_eq!(pins.0.len(), MAX_PINS);
    assert_eq!(pins.0[MAX_PINS - 1].id, (MAX_PINS - 1).to_string());
}
#[test]
fn portable_marker_is_exe_relative_and_data_errors_never_select_standard() {
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    assert!(crate::files::allowed(&root));
    fs::create_dir(&root).unwrap();
    let exe = root.join("sable.exe");
    assert!(matches!(Profile::detect(&exe), Ok(Profile::Standard)));
    let marker = root.join("sable.portable");
    fs::write(&marker, b"").unwrap();
    let data = root.join("Data");
    fs::write(&data, b"occupied").unwrap();
    assert!(Profile::detect(&exe).is_err());
    fs::remove_file(&data).unwrap();
    let profile = Profile::detect(&exe).unwrap();
    assert!(matches!(&profile, Profile::Portable(path) if path == &data));
    assert!(profile.state(false).is_none());
    let state = data.join("state.json");
    save(&state, b"portable settings").unwrap();
    assert_eq!(
        Profile::detect(&exe).unwrap().state(false).unwrap(),
        b"portable settings"
    );
    // What is not a state file is set aside before anything replaces it.
    assert_eq!(
        fs::read(data.join("state.damaged.json")).unwrap(),
        b"portable settings"
    );
    fs::remove_dir_all(root).unwrap();
}

/// Another program with the file open for itself alone.
#[cfg(test)]
fn hold(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}
/// Forget what is known of the files in a folder, as a new start does.
#[cfg(test)]
fn start(root: &Path) {
    known().retain(|k| !k.path.starts_with(root))
}
#[cfg(test)]
const MINE: &[u8] = br#"{"dock_pins":[{"id":"Mine"}],"fades":false}"#;

/// The settings outlive a program that holds the file and a disk with no
/// room. None of these may end in defaults saved over them.
#[test]
fn a_state_file_in_trouble_is_never_replaced_by_defaults() {
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    let sable = root.join("Sable");
    let state = sable.join("state.json");
    save(
        &root.join("ObsidianShell").join("state.json"),
        br#"{"fades":true}"#,
    )
    .unwrap();
    save(&state, MINE).unwrap();
    // Held for a second at the start, it is waited for.
    start(&root);
    let held = hold(&state);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            std::thread::sleep(Duration::from_secs(1));
            drop(held)
        });
        assert_eq!(read_state_in(&root).unwrap(), MINE);
    });
    assert!(!locked(&state));
    // Held for longer later on, what was saved last is known.
    save(&state, br#"{"fades":true,"later":1}"#).unwrap();
    let held = hold(&state);
    assert_eq!(
        read_state_in(&root).unwrap(),
        br#"{"fades":true,"later":1}"#
    );
    drop(held);
    save(&state, MINE).unwrap();
    // Held for longer at the start: no settings, not from the old profile
    // either, and nothing is saved in their place.
    start(&root);
    let held = hold(&state);
    assert!(read_state_in(&root).is_none());
    assert!(state_in(&root, true).is_none() && locked(&state));
    drop(held);
    // Free again, they are still not handed out by the way: the session
    // would have the user's pins with default preferences, and save both.
    assert!(read_state_in(&root).is_none());
    assert!(save(&state, b"{}").is_err());
    assert_eq!(fs::read(&state).unwrap(), MINE);
    // Asked for again, they are read whole and can be saved.
    assert_eq!(state_in(&root, true).unwrap(), MINE);
    assert_eq!(read_state_in(&root).unwrap(), MINE);
    save(&state, MINE).unwrap();
    // What cannot be saved leaves nothing half written behind.
    let folder = sable.join("taken");
    fs::create_dir_all(folder.join("inside")).unwrap();
    assert!(save(&folder, b"{}").is_err());
    assert!(fs::read_dir(&sable)
        .unwrap()
        .flatten()
        .all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
    fs::remove_dir_all(root).unwrap();
}
/// Settings cut short or edited into something else give way to the last ones
/// saved, not to those the session began with. The user hears of it once.
#[test]
fn damaged_settings_give_way_to_the_last_ones_saved() {
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    let sable = root.join("Sable");
    let state = sable.join("state.json");
    let damaged = sable.join("state.damaged.json");
    save(&state, br#"{"fades":true}"#).unwrap();
    start(&root);
    assert_eq!(read_state_in(&root).unwrap(), br#"{"fades":true}"#);
    save(&state, MINE).unwrap();
    for broken in [&MINE[..20], b"", b"[1]", &[0; 40]] {
        start(&root);
        fs::write(&state, broken).unwrap();
        assert_eq!(read_state_in(&root).unwrap(), MINE);
        assert_eq!(fs::read(&state).unwrap(), MINE);
        assert_eq!(fs::read(&damaged).unwrap(), broken);
        assert!(restored(&state) && !restored(&state));
    }
    // One that cannot be set aside is not saved over. The session goes by
    // the copy meanwhile.
    fs::remove_file(&damaged).unwrap();
    fs::create_dir(&damaged).unwrap();
    start(&root);
    fs::write(&state, b"[1]").unwrap();
    assert_eq!(read_state_in(&root).unwrap(), MINE);
    assert!(locked(&state) && !restored(&state));
    assert!(save(&state, MINE).is_err());
    assert_eq!(fs::read(&state).unwrap(), b"[1]");
    fs::remove_dir(&damaged).unwrap();
    assert_eq!(state_in(&root, true).unwrap(), MINE);
    assert!(!locked(&state) && restored(&state));
    assert_eq!(fs::read(&damaged).unwrap(), b"[1]");
    // A copy that is held is no reason to start over either.
    start(&root);
    fs::write(&state, b"[1]").unwrap();
    let held = hold(&sable.join(BACKUP));
    assert!(read_state_in(&root).is_none() && locked(&state));
    drop(held);
    assert_eq!(state_in(&root, true).unwrap(), MINE);
    fs::remove_dir_all(root).unwrap();
}
/// A virus scanner looks at a new file at once, the first settings among
/// them. What was saved is known from then on.
#[test]
fn the_first_settings_are_known_once_saved() {
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    let state = root.join("Sable").join("state.json");
    assert!(read_state_in(&root).is_none() && !locked(&state));
    save(&state, MINE).unwrap();
    let held = hold(&state);
    assert_eq!(read_state_in(&root).unwrap(), MINE);
    drop(held);
    save(&state, MINE).unwrap();
    fs::remove_dir_all(root).unwrap();
}
/// The settings of the app Sable grew out of are taken over once. Held just
/// then, they are asked for again, and no defaults take their place.
#[test]
fn a_held_old_profile_is_still_taken_over() {
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    let old = root.join("ObsidianShell").join("state.json");
    let state = root.join("Sable").join("state.json");
    save(&old, MINE).unwrap();
    let held = hold(&old);
    assert!(read_state_in(&root).is_none() && locked(&state));
    assert!(save(&state, b"{}").is_err() && !state.exists());
    drop(held);
    assert_eq!(state_in(&root, true).unwrap(), MINE);
    assert!(!locked(&state));
    assert_eq!(fs::read(&state).unwrap(), MINE);
    fs::remove_dir_all(root).unwrap();
}
/// What this build cannot show keeps its place in the file while the user
/// changes the Dock around it.
#[test]
fn dock_items_of_a_newer_sable_keep_their_place() {
    let read = |bytes: &[u8]| {
        let state: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        state["dock_pins"].clone()
    };
    let items = serde_json::json!([
        {"id":"first","kind":"Hologram","glow":{"hue":7}},
        {"id":"A"},
        {"id":"widget:moon","kind":"Widget","phase":3},
        {"id":"spacer:1","kind":"Spacer","style":"Wave"},
        {"id":"B"},
        {"id":"shortcut:attic","kind":"Shortcut"}
    ]);
    let state = serde_json::json!({ "dock_pins": items });
    let mut pins = Pins::restore(state.to_string().as_bytes(), &mut vec![]);
    let shown = [DockItem::app("A", None), DockItem::app("B", None)];
    assert_eq!(pins.0, shown);
    let path = std::env::temp_dir().join(crate::agents::unique().unwrap());
    pins.write(&path, b"{}").unwrap();
    assert_eq!(read(&fs::read(&path).unwrap()), items);
    // One added first, one taken off, and a spacer with a name of its own.
    assert!(pins.insert(0, DockItem::app("C", None)));
    assert!(pins.remove("B"));
    let spacer = pins.new_spacer(SpacerStyle::Gap);
    assert_eq!(spacer.id, "spacer:2");
    pins.write(&path, b"{}").unwrap();
    let ids: Vec<_> = read(&fs::read(&path).unwrap())
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect();
    let expected = [
        "first",
        "C",
        "A",
        "widget:moon",
        "spacer:1",
        "shortcut:attic",
    ];
    assert_eq!(ids, expected);
    fs::remove_file(path).unwrap();
}
#[test]
fn what_a_newer_sable_wrote_stays_in_the_file() {
    let kept = br#"{"newer":[1],"usage":{"old":1},"aliases":{}}"#;
    let new = br#"{"usage":{"app":2},"aliases":{"a":"b"}}"#;
    let read = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).unwrap();
    assert_eq!(
        read(&over(kept, new)),
        serde_json::json!({"newer":[1],"usage":{"app":2},"aliases":{"a":"b"}})
    );
    assert_eq!(read(&over(b"", new)), read(new));
    assert_eq!(read(&over(b"[1]", new)), read(new));
}
/// Two copies of Sable never write one folder, and a portable one beside an
/// installed one is no second copy.
#[test]
fn a_data_folder_has_one_writer() {
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    let free = |dir: &Path| claim(dir).unwrap().1;
    let first = claim(&root).unwrap();
    let same = PathBuf::from(root.to_string_lossy().to_uppercase());
    assert!(first.1 && !free(&root) && !free(&same));
    assert!(free(&root.join("Data")));
    // An update goes on beside an old copy that hangs. When that one ends at
    // last, the next to start finds the name taken all the same.
    let update = claim(&same).unwrap();
    drop(first);
    assert!(!update.1 && !free(&root));
    drop(update);
    assert!(free(&same));
}
#[test]
fn sable_data_dir_and_legacy_fallback() {
    assert!(data_dir_in(Path::new(r"D:\Users\me\AppData\Local")).is_none());
    assert!(data_dir_in(Path::new(r"d:\Local")).is_none());
    assert!(read_state_in(Path::new(r"D:\Local")).is_none());
    assert_eq!(
        data_dir_in(Path::new(r"C:\Users\me\AppData\Local")),
        Some(PathBuf::from(r"C:\Users\me\AppData\Local\Sable"))
    );

    let root = std::env::temp_dir().join(format!("sable-storage-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    // Neither directory exists yet.
    assert!(read_state_in(&root).is_none());

    // Legacy ObsidianShell state exists, Sable does not: reads legacy & copies once into Sable.
    let legacy_path = root.join("ObsidianShell").join("state.json");
    let sable_path = root.join("Sable").join("state.json");
    save(&legacy_path, br#"{"fades":false}"#).unwrap();
    assert!(!sable_path.exists());

    let migrated = read_state_in(&root).expect("should read legacy state");
    assert_eq!(migrated, br#"{"fades":false}"#);
    assert_eq!(fs::read(&sable_path).unwrap(), br#"{"fades":false}"#);

    // Once Sable\state.json exists, it always takes precedence over legacy.
    save(&sable_path, br#"{"fades":true}"#).unwrap();
    assert_eq!(read_state_in(&root).unwrap(), br#"{"fades":true}"#);

    let _ = fs::remove_dir_all(&root);
}
