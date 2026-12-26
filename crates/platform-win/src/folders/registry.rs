//! The registry behind one layer, for whoever takes folders over.
//!
//! One wrong value among the user's classes, and no folder on the PC opens,
//! also after Sable is gone. So every write goes through a [`Pen`], and there
//! are two ways to get one: for a key below `Software\SableTest`, which every
//! test makes for itself and removes, and for the real classes, in a program
//! that was started for nothing else. A pen writes only the few keys that a
//! take-over is made of, wherever its root is.
use crate::Process;
#[cfg(test)]
use std::cell::{Cell, RefCell};
use std::path::Path;
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        System::{Registry::*, Threading::CreateEventW},
    },
};

/// What starts the program that may write the real classes. Each is all that
/// such a process does.
pub const SWITCHES: [&str; 3] = ["--take-folders", "--give-back", "--hold-folders"];
/// Names a root below `Software\SableTest`, for a run that is to be looked at
/// and not to be believed.
pub const TEST_ROOT: &str = "SABLE_FOLDERS_ROOT";

/// The name of one value, its type and its bytes. The unnamed one is "".
pub type Value = (String, u32, Vec<u8>);
/// A key with all that is in it, in the order of the names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub values: Vec<Value>,
    pub keys: Vec<(String, Node)>,
}
impl Node {
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.values.iter().find(|v| v.0.eq_ignore_ascii_case(name))
    }
    pub fn key(&self, name: &str) -> Option<&Node> {
        let found = self
            .keys
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))?;
        Some(&found.1)
    }
    /// A value as text. Nothing where it is not there, or is no text.
    pub fn text(&self, name: &str) -> Option<String> {
        self.value(name)
            .filter(|v| [REG_SZ.0, REG_EXPAND_SZ.0].contains(&v.1))
            .map(|v| words(&v.2))
    }
    pub fn number(&self, name: &str) -> Option<u32> {
        let value = self.value(name).filter(|v| v.1 == REG_DWORD.0)?;
        Some(u32::from_le_bytes(value.2.get(..4)?.try_into().ok()?))
    }
    pub fn with(mut self, value: Value) -> Self {
        self.values.push(value);
        self.values.sort();
        self
    }
    pub fn holding(mut self, name: &str, key: Node) -> Self {
        self.keys.push((name.into(), key));
        self.keys.sort_by(|a, b| a.0.cmp(&b.0));
        self
    }
    /// The same to Windows, which does not tell `Open` from `open`.
    pub fn same(&self, other: &Self) -> bool {
        self.within(&[other]) && other.within(&[self])
    }
    /// Whether all that is in here is in one of those as well.
    pub fn within(&self, all: &[&Self]) -> bool {
        let known = |v: &Value| {
            let same = |node: &&Self| node.value(&v.0).is_some_and(|w| (w.1, &w.2) == (v.1, &v.2));
            all.iter().any(same)
        };
        self.values.iter().all(known)
            && self.keys.iter().all(|(name, key)| {
                let there: Vec<_> = all.iter().filter_map(|node| node.key(name)).collect();
                !there.is_empty() && key.within(&there)
            })
    }
}
/// A text as the registry keeps it.
pub fn string(name: &str, text: &str) -> Value {
    let bytes = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
    (name.into(), REG_SZ.0, bytes.collect())
}
pub fn number(name: &str, n: u32) -> Value {
    (name.into(), REG_DWORD.0, n.to_le_bytes().to_vec())
}
pub fn list(name: &str, all: &[String]) -> Value {
    let wide = all.iter().flat_map(|s| s.encode_utf16().chain([0]));
    let bytes = wide.chain([0]).flat_map(u16::to_le_bytes);
    (name.into(), REG_MULTI_SZ.0, bytes.collect())
}
fn wide(data: &[u8]) -> Vec<u16> {
    let pairs = data.as_chunks::<2>().0;
    pairs.iter().map(|b| u16::from_le_bytes(*b)).collect()
}
fn words(data: &[u8]) -> String {
    let wide = wide(data);
    let end = wide.iter().position(|u| *u == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
pub fn listed(value: &Value) -> Vec<String> {
    let wide = wide(&value.2);
    let all = wide.split(|u| *u == 0).filter(|part| !part.is_empty());
    all.map(String::from_utf16_lossy).collect()
}

/// Why something was not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// This process may not write there.
    Refused,
    /// Windows said no, with this code.
    Windows(u32),
    /// In a test: the process has ended here.
    #[cfg(test)]
    Cut,
}
pub type Step<T = ()> = Result<T, Fault>;
fn done(code: WIN32_ERROR) -> Step {
    code.is_ok().then_some(()).ok_or(Fault::Windows(code.0))
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
fn open(root: HKEY, path: &str, rights: REG_SAM_FLAGS) -> Step<Key> {
    let mut key = HKEY::default();
    done(unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, rights, &mut key) })?;
    Ok(Key(key))
}
fn value_of(key: &Key, name: &str) -> Option<Value> {
    let (mut kind, mut size) = (REG_NONE, 0);
    let wide = HSTRING::from(name);
    let ask = |kind: &mut REG_VALUE_TYPE, to, size: &mut u32| {
        done(unsafe { RegQueryValueExW(key.0, &wide, None, Some(kind), to, Some(size)) }).ok()
    };
    ask(&mut kind, None, &mut size)?;
    let mut data = vec![0u8; size as usize];
    ask(&mut kind, Some(data.as_mut_ptr()), &mut size)?;
    data.truncate(size as usize);
    Some((name.into(), kind.0, data))
}
/// All that is under a key, or nothing where it is not there.
pub fn read(root: HKEY, path: &str) -> Option<Node> {
    let key = open(root, path, KEY_READ).ok()?;
    let mut node = Node::default();
    // No name of a value is longer than this, and none of a key than 255.
    let mut name = vec![0u16; 16384];
    unsafe {
        for i in 0.. {
            let mut len = name.len() as u32;
            let to = PWSTR(name.as_mut_ptr());
            let r = RegEnumValueW(key.0, i, Some(to), &mut len, None, None, None, None);
            if r.is_err() {
                break;
            }
            let name = String::from_utf16_lossy(&name[..len as usize]);
            node.values.extend(value_of(&key, &name))
        }
        for i in 0.. {
            let mut len = name.len() as u32;
            let to = PWSTR(name.as_mut_ptr());
            if RegEnumKeyExW(key.0, i, Some(to), &mut len, None, None, None, None).is_err() {
                break;
            }
            let name = String::from_utf16_lossy(&name[..len as usize]);
            if let Some(child) = read(key.0, &name) {
                node.keys.push((name, child))
            }
        }
    }
    node.values.sort();
    node.keys.sort_by(|a, b| a.0.cmp(&b.0));
    Some(node)
}
/// Whether a class of any kind has this key for the whole PC.
pub fn machine_has(at: &str) -> bool {
    let path = format!(r"Software\Classes\{at}");
    open(HKEY_LOCAL_MACHINE, &path, KEY_READ).is_ok()
}

/// Where a take-over happens: below it are `Classes`, which are the user's,
/// and `Sable`, which is Sable's own. Anybody may read there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root(String);
const REAL: &str = "Software";
impl Root {
    pub fn real() -> Self {
        Self(REAL.into())
    }
    /// A key of a test's own. The name is one word, so that it can lead
    /// nowhere else.
    pub fn test(name: &str) -> Option<Self> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        let fine = !name.is_empty() && name.len() < 80 && name.chars().all(plain);
        fine.then(|| Self(format!(r"Software\SableTest\{name}")))
    }
    /// The one this run was given, or the real one. Nothing where it was given
    /// one that is none: such a run must not go on with the real classes.
    pub fn of_this_run() -> Option<Self> {
        let tested = cfg!(test) || cfg!(debug_assertions);
        Self::given(tested, std::env::var(TEST_ROOT))
    }
    /// Only a build for tests is given one. Any program can set this for the
    /// user, and Sable would then say that all is given back.
    fn given(tested: bool, name: Result<String, std::env::VarError>) -> Option<Self> {
        match name {
            Ok(name) if tested => Self::test(&name),
            Err(std::env::VarError::NotUnicode(_)) if tested => None,
            _ => Some(Self::real()),
        }
    }
    pub fn is_real(&self) -> bool {
        self.0 == REAL
    }
    /// Its place below the user's part of the registry.
    pub fn path(&self, at: &str) -> String {
        format!(r"{}\{at}", self.0)
    }
    pub fn read(&self, at: &str) -> Option<Node> {
        read(HKEY_CURRENT_USER, &self.path(at))
    }
    fn value(&self, at: &str, name: &str) -> Option<Value> {
        let key = open(HKEY_CURRENT_USER, &self.path(at), KEY_READ).ok()?;
        value_of(&key, name)
    }
    pub fn has(&self, at: &str) -> bool {
        open(HKEY_CURRENT_USER, &self.path(at), KEY_READ).is_ok()
    }
    /// Hear of the next change of this key, or of anything below it. Where it
    /// is not there, of the next key that is made or removed where it would
    /// be. Windows tells of it, and until then nothing runs.
    pub fn hear(&self, at: &str) -> Step<Ear> {
        let whole = self.path(at);
        // It may come or go between two of these steps.
        for _ in 0..8 {
            let (mut place, mut missing) = (&whole[..], None);
            let key = loop {
                match open(HKEY_CURRENT_USER, place, KEY_NOTIFY) {
                    Ok(key) => break key,
                    Err(Fault::Windows(code)) if code == ERROR_FILE_NOT_FOUND.0 => {
                        missing = Some(place);
                        place = place.rsplit_once('\\').ok_or(Fault::Windows(code))?.0
                    }
                    Err(fault) => return Err(fault),
                }
            };
            let event = unsafe { CreateEventW(None, false, false, None) };
            let event = Process(event.map_err(|_| Fault::Windows(unsafe { GetLastError() }.0))?);
            let what = match missing {
                None => REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                Some(_) => REG_NOTIFY_CHANGE_NAME,
            };
            let (below, to) = (missing.is_none(), Some(event.0));
            match done(unsafe { RegNotifyChangeKeyValue(key.0, below, what, to, true) }) {
                Err(Fault::Windows(code)) if code == ERROR_KEY_DELETED.0 => continue,
                heard => heard?,
            }
            if missing.is_some_and(|m| open(HKEY_CURRENT_USER, m, KEY_NOTIFY).is_ok()) {
                continue;
            }
            return Ok(Ear { _key: key, event });
        }
        Err(Fault::Windows(ERROR_KEY_DELETED.0))
    }
    /// The right to write there. For the real classes only in a Sable that
    /// was started by its own switch, and never in a build for tests.
    pub fn pen(&self) -> Step<Pen> {
        let exe = std::env::current_exe().unwrap_or_default();
        let first = std::env::args().nth(1).unwrap_or_default();
        let tested = cfg!(test) || cfg!(debug_assertions);
        if self.is_real() && !may_write(&exe, &first, tested) {
            return Err(Fault::Refused);
        }
        Ok(Pen {
            root: self.clone(),
            #[cfg(test)]
            trial: Trial::default(),
        })
    }
}
fn may_write(exe: &Path, first: &str, tested: bool) -> bool {
    !tested
        && SWITCHES.contains(&first)
        && exe
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("sable.exe"))
}

/// Hears of one change of a key, and of no other after that.
pub struct Ear {
    /// Windows forgets it with the key.
    _key: Key,
    event: Process,
}
impl Ear {
    /// Set once it has changed.
    pub fn event(&self) -> HANDLE {
        self.event.0
    }
}

/// Where a verb is made, or taken apart, before Windows can meet half of it.
pub const ASIDE: &str = "SableSetAside";
/// The class behind Win+E and the taskbar's File Explorer button.
pub const WIN_E: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
pub const THIS_PC: &str = r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub const BIN: &str = r"CLSID\{645FF040-5081-101B-9F08-00AA002F954E}";
const CLASSES: [&str; 5] = ["Directory", "Drive", WIN_E, THIS_PC, BIN];
const VERBS: [&str; 4] = ["open", "explore", "opennewwindow", ASIDE];

/// How a take-over that goes wrong is played.
#[cfg(test)]
#[derive(Clone, Copy)]
pub enum Stop {
    /// After so many writes the process is gone.
    After(u32),
    /// Only this write fails.
    At(u32),
}
#[cfg(test)]
#[derive(Default)]
struct Trial {
    writes: Cell<u32>,
    stop: Cell<Option<Stop>>,
    /// Called after every write, to look at what Windows makes of it.
    after: RefCell<Option<Box<dyn Fn()>>>,
    /// Every place written to, and "" for each time all of it was put on the
    /// disk. That takes a disk its time, and only one test waits for it.
    log: RefCell<Vec<String>>,
    flushes: Cell<bool>,
}
/// Writes in one root, one step at a time: each is there in full or not at
/// all.
pub struct Pen {
    root: Root,
    #[cfg(test)]
    trial: Trial,
}
impl std::ops::Deref for Pen {
    type Target = Root;
    fn deref(&self) -> &Root {
        &self.root
    }
}
impl Pen {
    /// Whether everything in this key is a take-over's: one of the verbs it
    /// writes, or what Sable keeps for the way back.
    fn owns(at: &str) -> bool {
        let at = at.to_ascii_lowercase();
        let below = |top: &str| {
            let top = top.to_ascii_lowercase();
            at == top || at.strip_prefix(&top).is_some_and(|r| r.starts_with('\\'))
        };
        let verbs = |class: &&str| {
            VERBS
                .iter()
                .any(|verb| below(&format!(r"Classes\{class}\shell\{verb}")))
        };
        below(r"Sable\Before") || below(r"Sable\Resting") || CLASSES.iter().any(verbs)
    }
    /// Whether this key holds verbs, others' as well. All that is written in
    /// it is which of them a double click means.
    fn is_shell(at: &str) -> bool {
        let shell = |class: &&str| at.eq_ignore_ascii_case(&format!(r"Classes\{class}\shell"));
        CLASSES.iter().any(shell)
    }
    /// Whether this key is one of those above. It is made where it is missing,
    /// and goes again when nothing is in it.
    fn is_above(at: &str) -> bool {
        let class = |class: &&str| at.eq_ignore_ascii_case(&format!(r"Classes\{class}"));
        ["Sable", r"Classes\CLSID"]
            .iter()
            .any(|top| at.eq_ignore_ascii_case(top))
            || CLASSES.iter().any(class)
            || Self::is_shell(at)
    }
    fn write(&self, at: &str, allowed: bool, how: impl FnOnce(&HSTRING) -> WIN32_ERROR) -> Step {
        if !allowed {
            return Err(Fault::Refused);
        }
        #[cfg(test)]
        self.trial.before(at)?;
        done(how(&HSTRING::from(self.root.path(at))))?;
        #[cfg(test)]
        if let Some(look) = &*self.trial.after.borrow() {
            look()
        }
        Ok(())
    }
    /// Make a key, and the ones above it, each by itself.
    pub fn create(&self, at: &str) -> Step {
        let mine = |at: &str| Self::owns(at) || Self::is_above(at);
        if self.has(at) {
            return Ok(());
        }
        if let Some((above, _)) = at.rsplit_once('\\').filter(|(a, _)| mine(a)) {
            self.create(above)?
        }
        self.write(at, mine(at), |path| unsafe {
            let mut key = HKEY::default();
            let kind = REG_OPTION_NON_VOLATILE;
            let made = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path,
                None,
                None,
                kind,
                KEY_READ,
                None,
                &mut key,
                None,
            );
            if made.is_ok() {
                drop(Key(key))
            }
            made
        })
    }
    /// Set one value, where it is not so already.
    pub fn set(&self, at: &str, value: &Value) -> Step {
        if self.value(at, &value.0).as_ref() == Some(value) {
            return Ok(());
        }
        self.write(at, Self::holds(at, &value.0), |path| unsafe {
            let data = Some(value.2.as_ptr().cast());
            let size = value.2.len() as u32;
            let name = HSTRING::from(&value.0);
            RegSetKeyValueW(HKEY_CURRENT_USER, path, &name, value.1, data, size)
        })
    }
    /// Take one value away, where it is there.
    pub fn unset(&self, at: &str, name: &str) -> Step {
        if self.value(at, name).is_none() {
            return Ok(());
        }
        self.write(at, Self::holds(at, name), |path| unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, path, &HSTRING::from(name))
        })
    }
    fn holds(at: &str, name: &str) -> bool {
        Self::owns(at) || Self::is_shell(at) && name.is_empty()
    }
    /// A value as it is to be, or none.
    pub fn turn(&self, at: &str, name: &str, to: Option<&Value>) -> Step {
        match to {
            Some(value) => self.set(at, value),
            None => self.unset(at, name),
        }
    }
    /// Give a key another name beside its own. One step for Windows, however
    /// much is in it. It fails where that name is taken.
    pub fn rename(&self, at: &str, name: &str) -> Step {
        let Some((above, _)) = at.rsplit_once('\\') else {
            return Err(Fault::Refused);
        };
        let both = Self::owns(at) && Self::owns(&format!(r"{above}\{name}"));
        self.write(at, both, |path| unsafe {
            RegRenameKey(HKEY_CURRENT_USER, path, &HSTRING::from(name))
        })
    }
    /// Remove a key that was made here, once nothing is in it any more.
    pub fn prune(&self, at: &str) -> Step {
        if self.read(at) != Some(Node::default()) {
            return Ok(());
        }
        self.write(at, Self::is_above(at), |path| unsafe {
            RegDeleteKeyW(HKEY_CURRENT_USER, path)
        })
    }
    /// Remove a key with all that is in it, from the inside out.
    pub fn clear(&self, at: &str) -> Step {
        if !Self::owns(at) {
            return Err(Fault::Refused);
        }
        let Some(node) = self.read(at) else {
            return Ok(());
        };
        for (name, _) in &node.keys {
            self.clear(&format!(r"{at}\{name}"))?
        }
        self.write(at, true, |path| unsafe {
            RegDeleteKeyW(HKEY_CURRENT_USER, path)
        })
    }
    /// Write all of this below a key. The unnamed value comes last.
    pub fn put(&self, at: &str, node: &Node) -> Step {
        self.create(at)?;
        for value in node.values.iter().filter(|v| !v.0.is_empty()) {
            self.set(at, value)?
        }
        for (name, key) in &node.keys {
            self.put(&format!(r"{at}\{name}"), key)?
        }
        node.value("").map_or(Ok(()), |value| self.set(at, value))
    }
    /// Everything so far is on the disk after this, before what comes next.
    pub fn flush(&self, at: &str) -> Step {
        #[cfg(test)]
        {
            self.trial.log.borrow_mut().push(String::new());
            if !self.trial.flushes.get() {
                return Ok(());
            }
        }
        let key = match open(HKEY_CURRENT_USER, &self.root.path(at), KEY_READ) {
            Ok(key) => key,
            // There is nothing of it left to be written.
            Err(Fault::Windows(code)) if code == ERROR_FILE_NOT_FOUND.0 => return Ok(()),
            Err(fault) => return Err(fault),
        };
        done(unsafe { RegFlushKey(key.0) })
    }
}
#[cfg(test)]
impl Trial {
    fn before(&self, at: &str) -> Step {
        self.log.borrow_mut().push(at.into());
        let n = self.writes.replace(self.writes.get() + 1);
        match self.stop.get() {
            Some(Stop::After(left)) if n >= left => Err(Fault::Cut),
            Some(Stop::At(this)) if n == this => Err(Fault::Windows(ERROR_ACCESS_DENIED.0)),
            _ => Ok(()),
        }
    }
}
#[cfg(test)]
impl Pen {
    /// Counts from zero again.
    pub fn stop(&self, stop: Option<Stop>) {
        self.trial.stop.set(stop);
        self.trial.writes.set(0);
        self.trial.log.borrow_mut().clear()
    }
    pub fn log(&self) -> Vec<String> {
        self.trial.log.borrow().clone()
    }
    pub fn flushes(&self) {
        self.trial.flushes.set(true)
    }
    pub fn writes(&self) -> u32 {
        self.trial.writes.get()
    }
    pub fn after(&self, look: Option<Box<dyn Fn()>>) {
        *self.trial.after.borrow_mut() = look
    }
}

/// A root of one test's own, gone when the test is.
#[cfg(test)]
pub struct Own(pub Pen);
#[cfg(test)]
impl Default for Own {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
impl Own {
    pub fn new() -> Self {
        let id = windows::core::GUID::new().unwrap().to_u128();
        Self(Root::test(&format!("{id:032x}")).unwrap().pen().unwrap())
    }
    /// Write a class as another program would, or an earlier Sable.
    pub fn put(&self, at: &str, node: &Node) {
        let key = self.0.path(at);
        for value in &node.values {
            let (name, data) = (HSTRING::from(&value.0), value.2.as_ptr().cast());
            let size = value.2.len() as u32;
            let key = HSTRING::from(&key);
            let r = unsafe {
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, value.1, Some(data), size)
            };
            r.ok().unwrap()
        }
        if node.values.is_empty() {
            let mut made = HKEY::default();
            unsafe { RegCreateKeyW(HKEY_CURRENT_USER, &HSTRING::from(&key), &mut made) }
                .ok()
                .unwrap();
            drop(Key(made))
        }
        for (name, key) in &node.keys {
            self.put(&format!(r"{at}\{name}"), key)
        }
    }
    pub fn remove(&self, at: &str) {
        let key = HSTRING::from(self.0.path(at));
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &key);
        }
    }
}
#[cfg(test)]
impl Drop for Own {
    fn drop(&mut self) {
        assert!(!self.0.is_real());
        let own = HSTRING::from(&self.0.root.0);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &own);
            // The last one out takes the key above along. It stays while
            // another test has a key in it.
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, windows::core::w!(r"Software\SableTest"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The rule that keeps every test and every trial away from the folders
    /// of whoever runs them.
    #[test]
    fn nobody_writes_the_real_classes_from_a_test() {
        assert_eq!(Root::real().pen().err(), Some(Fault::Refused));
        let sable = Path::new(r"C:\Users\x\AppData\Local\Programs\Sable\sable.exe");
        for switch in SWITCHES {
            assert!(may_write(sable, switch, false));
            // Not in a test, nor in any build made for one.
            assert!(!may_write(sable, switch, true));
            // The program that runs a test, whatever it was started with.
            let test = Path::new(r"C:\x\target\debug\deps\sable-0a1b2c.exe");
            assert!(!may_write(test, switch, false));
        }
        // Not as the shell, and not as part of some other work.
        for other in ["", "--open", "--files", "--give-backs", "give-back"] {
            assert!(!may_write(sable, other, false), "{other}");
        }
    }
    /// Set for the user, it would have made the uninstaller believe that
    /// folders were given back.
    #[test]
    fn a_sable_that_people_use_is_given_no_other_root() {
        use std::env::VarError;
        let odd = || VarError::NotUnicode(std::ffi::OsString::new());
        for name in [
            Ok("ab-12".to_string()),
            Err(VarError::NotPresent),
            Err(odd()),
        ] {
            assert_eq!(Root::given(false, name.clone()), Some(Root::real()));
            let real = name == Err(VarError::NotPresent);
            let tested = Root::given(true, name);
            assert_eq!(tested.is_some_and(|root| root.is_real()), real);
        }
    }
    #[test]
    fn a_name_for_a_test_leads_nowhere_else() {
        for bad in ["", r"..\Classes", r"a\b", "a/b", "Classes ", "a.b", "é"] {
            assert_eq!(Root::test(bad), None, "{bad}");
        }
        let root = Root::test("ab-12").unwrap();
        assert!(!root.is_real());
        assert_eq!(root.path("Classes"), r"Software\SableTest\ab-12\Classes");
        assert_eq!(Root::real().path("Classes"), r"Software\Classes");
    }
    /// Even with the right to write, there is only so much to write.
    #[test]
    fn a_pen_writes_what_a_take_over_is_made_of_and_nothing_else() {
        let own = Own::new();
        for at in [
            r"Classes\Directory\shell\open\command",
            r"Classes\drive\Shell\Explore",
            r"Classes\CLSID\{52205FD8-5DFB-447D-801A-D0B52F2E83E1}\shell\opennewwindow",
            r"Sable\Before\00\was",
        ] {
            assert!(Pen::owns(at), "{at}");
        }
        // Where others have entries too, only the choice among them is
        // written, and only an empty key is ever removed.
        let shell = r"Classes\Directory\shell";
        own.put(
            shell,
            &Node::default().holding("cmd", Node::default().with(string("", "x"))),
        );
        own.0.set(shell, &string("", "open")).unwrap();
        assert_eq!(own.0.set(shell, &string("a", "")), Err(Fault::Refused));
        assert_eq!(own.0.clear(shell), Err(Fault::Refused));
        for at in [shell, r"Classes\Directory"] {
            own.0.prune(at).unwrap();
            assert!(own.0.has(at));
        }
        own.0.create(r"Classes\Drive\shell").unwrap();
        for at in [r"Classes\Drive\shell", r"Classes\Drive"] {
            own.0.prune(at).unwrap();
            assert!(!own.0.has(at));
        }
        for at in [
            "",
            "Classes",
            r"Classes\Folder\shell\open",
            r"Classes\Directory\shell\OpenInFilePilot",
            r"Classes\Directory\shell\openinrival\command",
            r"Classes\Directory\shellex",
            r"Classes\Directory\Background\shell\open",
            r"Classes\Directoryx",
            r"Classes\CLSID\{11dbb47c-a525-400b-9e80-a54615a090c0}",
            r"Classes\.txt",
            r"Sable\Other",
            r"Microsoft\Windows\CurrentVersion\Run",
        ] {
            assert!(!Pen::owns(at) && !Pen::is_above(at), "{at}");
            if !own.0.has(at) {
                assert_eq!(own.0.create(at).err(), Some(Fault::Refused), "{at}");
            }
            assert_eq!(own.0.set(at, &string("", "x")), Err(Fault::Refused), "{at}");
            assert_eq!(own.0.clear(at), Err(Fault::Refused), "{at}");
        }
        for at in ["Sable", r"Classes\CLSID"] {
            assert_eq!(own.0.set(at, &string("", "x")), Err(Fault::Refused), "{at}");
            assert_eq!(own.0.clear(at), Err(Fault::Refused), "{at}");
        }
        // Nor by giving a key a name of someone else's.
        own.0.create(r"Classes\Directory\shell\open").unwrap();
        assert_eq!(
            own.0.rename(r"Classes\Directory\shell\open", "cmd"),
            Err(Fault::Refused)
        );
    }
    #[test]
    fn a_key_comes_back_as_it_was_written() {
        let own = Own::new();
        let node = Node::default()
            .with(string("", "日本語 \"%1\""))
            .with(("Icon".into(), REG_EXPAND_SZ.0, string("", "%x%").2))
            .with(number("n", 7))
            .with(list("l", &["a".into(), "b c".into()]))
            .with(("raw".into(), REG_BINARY.0, vec![1, 0, 255]))
            .with(("none".into(), REG_NONE.0, vec![]))
            .holding("command", Node::default().with(string("", "")))
            .holding("empty", Node::default());
        let at = r"Classes\Directory\shell\open";
        own.0.put(at, &node).unwrap();
        let back = own.0.read(at).unwrap();
        assert_eq!(back, node);
        assert_eq!(back.text("").unwrap(), "日本語 \"%1\"");
        assert_eq!(back.number("N"), Some(7));
        assert_eq!(listed(back.value("l").unwrap()), ["a", "b c"]);
        // What is there already is no write.
        let before = own.0.writes();
        own.0.put(at, &node).unwrap();
        assert_eq!(own.0.writes(), before);
        own.0
            .rename(at, ASIDE)
            .and_then(|_| own.0.clear(&format!(r"Classes\Directory\shell\{ASIDE}")))
            .unwrap();
        assert_eq!(
            own.0.read(r"Classes\Directory\shell"),
            Some(Node::default())
        );
    }
    /// A name that is taken stays whose it is.
    #[test]
    fn a_key_takes_a_name_only_when_it_is_free() {
        let own = Own::new();
        let shell = r"Classes\Drive\shell";
        let (open, explore) = (format!(r"{shell}\open"), format!(r"{shell}\explore"));
        own.0
            .put(&open, &Node::default().with(string("", "a")))
            .unwrap();
        own.0
            .put(&explore, &Node::default().with(string("", "b")))
            .unwrap();
        assert!(matches!(
            own.0.rename(&open, "explore"),
            Err(Fault::Windows(_))
        ));
        assert_eq!(own.0.read(&open).unwrap().text("").unwrap(), "a");
        assert_eq!(own.0.read(&explore).unwrap().text("").unwrap(), "b");
    }
    #[test]
    fn keys_are_compared_as_windows_does() {
        let one = Node::default()
            .with(string("Icon", "x"))
            .holding("Command", Node::default().with(string("", "a")));
        let two = Node::default()
            .with(string("icon", "x"))
            .holding("command", Node::default().with(string("", "a")));
        assert_ne!(one, two);
        assert!(one.same(&two));
        let more = two.clone().with(string("b", ""));
        assert!(!one.same(&more) && one.within(&[&more]) && !more.within(&[&one]));
        // Each part may come from another one.
        let other = Node::default().with(string("b", ""));
        assert!(more.within(&[&one, &other]));
    }
}
