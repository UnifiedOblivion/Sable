use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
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

    fn state(&self) -> Option<Vec<u8>> {
        match self {
            Self::Portable(dir) => state_of(dir).ok().flatten(),
            Self::Standard => read_state_in(Path::new(&std::env::var_os("LOCALAPPDATA")?)),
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

/// The right to write a data folder, held while the handle is, or nothing
/// while another Sable has it. Each keeps the whole of the settings in
/// memory, so of two the last to save undoes what the other was told.
pub fn claim(dir: &Path) -> Option<std::os::windows::io::OwnedHandle> {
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
        (!taken).then_some(handle)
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
/// Try again while another program holds the file: a virus scanner, a backup
/// or a sync has it for a moment, and it is not gone.
fn patiently<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const HELD: [i32; 3] = [5, 32, 33];
    for _ in 0..20 {
        match attempt() {
            Err(e) if e.raw_os_error().is_some_and(|code| HELD.contains(&code)) => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            done => return done,
        }
    }
    attempt()
}
/// The whole of a small file of Sable's own.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    patiently(|| fs::read(path))
}
/// What each state file held when it was last read or saved, or nothing for
/// one that was there and could not be read at the start. That one is not
/// saved over until Sable starts again: what this session holds are
/// defaults, not the user's choices.
type Known = Vec<(PathBuf, Option<Vec<u8>>)>;
static KNOWN: std::sync::Mutex<Known> = std::sync::Mutex::new(vec![]);
fn known() -> std::sync::MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}
/// The saved state of one profile, or nothing for a new one. A copy of the
/// last whole one is kept beside it. It stands in for a file that is cut
/// short or was edited by hand into something else, and that file is set
/// aside, not lost.
fn state_of(dir: &Path) -> io::Result<Option<Vec<u8>>> {
    let path = dir.join("state.json");
    let backup = dir.join("state.backup.json");
    let whole = |bytes: &[u8]| {
        serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(bytes).is_ok()
    };
    let bytes = match patiently(|| fs::read(&path)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            let mut known = known();
            let Some((_, last)) = known.iter().find(|k| k.0 == path) else {
                known.push((path, None));
                return Err(e);
            };
            return last.clone().map(Some).ok_or(e);
        }
    };
    {
        let mut known = known();
        match known.iter_mut().find(|k| k.0 == path) {
            Some((_, Some(last))) => last.clone_from(&bytes),
            Some(_) => {}
            None => known.push((path.clone(), Some(bytes.clone()))),
        }
    }
    let kept = fs::read(&backup).ok();
    if whole(&bytes) {
        if kept.as_ref() != Some(&bytes) {
            let _ = save(&backup, &bytes);
        }
        return Ok(Some(bytes));
    }
    let _ = save(&dir.join("state.damaged.json"), &bytes);
    let Some(kept) = kept.filter(|k| whole(k)) else {
        return Ok(Some(bytes));
    };
    let _ = save(&path, &kept);
    Ok(Some(kept))
}
/// Read `state.json` from `%LOCALAPPDATA%\Sable`, falling back once to
/// `%LOCALAPPDATA%\ObsidianShell\state.json` (and copying it into `Sable`)
/// if the legacy file exists and `Sable\state.json` does not yet exist.
/// Strictly refuses `D:`.
pub fn read_state_in(local_app_data: &Path) -> Option<Vec<u8>> {
    let dir = data_dir_in(local_app_data)?;
    // One that cannot be read is not one that does not exist: an old
    // profile must never be copied over it.
    if let Some(bytes) = state_of(&dir).ok()? {
        return Some(bytes);
    }
    let primary = dir.join("state.json");
    let legacy = legacy_data_dir_in(local_app_data)?.join("state.json");
    let bytes = fs::read(&legacy).ok()?;
    let _ = save(&primary, &bytes);
    Some(bytes)
}
pub fn read_state() -> Option<Vec<u8>> {
    profile().as_ref().ok()?.state()
}
/// One set of settings laid over another, name by name. What a newer Sable
/// keeps in the file, and this one has no name for, stays in it.
pub fn over(kept: &[u8], new: &[u8]) -> Vec<u8> {
    type Names = serde_json::Map<String, serde_json::Value>;
    let mut state: Names = serde_json::from_slice(kept).unwrap_or_default();
    state.extend(serde_json::from_slice::<Names>(new).unwrap_or_default());
    serde_json::to_vec(&state).unwrap_or_default()
}
pub fn save(path: &Path, data: &[u8]) -> io::Result<()> {
    if known().iter().any(|k| k.0 == path && k.1.is_none()) {
        return Err(io::Error::other("it could not be read at the start"));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let done = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        patiently(|| fs::rename(&tmp, path))
    })();
    if done.is_err() {
        // Half a file on a full disk only takes more of it.
        let _ = fs::remove_file(&tmp);
    } else if let Some((_, last)) = known().iter_mut().find(|k| k.0 == path) {
        *last = Some(data.to_vec())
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
#[derive(Default, Debug, PartialEq)]
pub struct Pins(pub Vec<DockItem>);
impl Pins {
    pub fn restore(bytes: &[u8], apps: &mut Vec<Application>) -> Self {
        #[derive(serde::Deserialize)]
        struct State {
            dock_pins: Vec<serde_json::Value>,
        }
        let mut pins = Self::default();
        if let Ok(state) = serde_json::from_slice::<State>(bytes) {
            // Each item is read on its own: one a newer build wrote, of a
            // kind this build does not know, is skipped and the rest stay.
            for mut pin in state
                .dock_pins
                .into_iter()
                .filter_map(|v| serde_json::from_value::<DockItem>(v).ok())
            {
                if pins.0.len() == MAX_PINS {
                    break;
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
        Self(
            apps.iter()
                .filter(|a| crate::taskbar::eligible(a))
                .take(5)
                .map(|a| DockItem::app(&a.id, None))
                .collect(),
        )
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
        let n = (1..)
            .find(|n| self.position(&format!("spacer:{n}")).is_none())
            .unwrap_or(1);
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
    pub fn write(&self, path: &Path, search: &[u8]) -> io::Result<()> {
        let mut state: serde_json::Value = serde_json::from_slice(search)?;
        state["dock_pins"] = serde_json::to_value(&self.0)?;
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
    let mut pins = Pins(keep.clone());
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
    assert!(profile.state().is_none());
    let state = data.join("state.json");
    save(&state, b"portable settings").unwrap();
    assert_eq!(
        Profile::detect(&exe).unwrap().state().unwrap(),
        b"portable settings"
    );
    // What is not a state file is set aside before anything replaces it.
    assert_eq!(
        fs::read(data.join("state.damaged.json")).unwrap(),
        b"portable settings"
    );
    fs::remove_dir_all(root).unwrap();
}

/// The settings outlive a program that holds the file, a file cut short and
/// a disk with no room. None of these may end in defaults saved over them.
#[test]
fn a_state_file_in_trouble_is_never_replaced_by_defaults() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    let sable = root.join("Sable");
    let state = sable.join("state.json");
    let mine = br#"{"dock_pins":[{"id":"Mine"}],"fades":false}"#;
    save(
        &root.join("ObsidianShell").join("state.json"),
        br#"{"fades":true}"#,
    )
    .unwrap();
    save(&state, mine).unwrap();
    let hold = || {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&state)
            .unwrap()
    };
    // Held for a moment at the start, it is waited for.
    let held = hold();
    std::thread::scope(|threads| {
        threads.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(60));
            drop(held)
        });
        assert_eq!(read_state_in(&root).unwrap(), mine);
    });
    // Held for longer later on, what was saved last is known.
    save(&state, br#"{"fades":true,"later":1}"#).unwrap();
    let held = hold();
    assert_eq!(
        read_state_in(&root).unwrap(),
        br#"{"fades":true,"later":1}"#
    );
    drop(held);
    save(&state, mine).unwrap();
    assert_eq!(read_state_in(&root).unwrap(), mine);
    // Held for longer at the start: no settings this time, and nothing in
    // their place until the next start, not from the old profile either.
    let other = root.join("Other");
    let theirs = other.join("Sable").join("state.json");
    save(&other.join("ObsidianShell").join("state.json"), b"{}").unwrap();
    save(&theirs, mine).unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&theirs)
        .unwrap();
    assert!(read_state_in(&other).is_none());
    drop(held);
    assert_eq!(read_state_in(&other).unwrap(), mine);
    assert!(save(&theirs, b"{}").is_err());
    assert_eq!(fs::read(&theirs).unwrap(), mine);
    // Cut short, the last whole one stands in and the broken one is kept.
    for broken in [&mine[..20], b"", b"[1]", &[0; 40]] {
        fs::write(&state, broken).unwrap();
        assert_eq!(read_state_in(&root).unwrap(), mine);
        assert_eq!(fs::read(&state).unwrap(), mine);
        assert_eq!(fs::read(sable.join("state.damaged.json")).unwrap(), broken);
    }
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
    let first = claim(&root).unwrap();
    let same = PathBuf::from(root.to_string_lossy().to_uppercase());
    assert!(claim(&root).is_none() && claim(&same).is_none());
    assert!(claim(&root.join("Data")).is_some());
    drop(first);
    assert!(claim(&same).is_some());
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
