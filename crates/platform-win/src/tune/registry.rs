//! Settings that are values in the registry, with the message that makes
//! Windows look at them again.
use super::*;
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::Registry::*,
        UI::{
            Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST},
            WindowsAndMessaging::*,
        },
    },
};

/// Absent. Not the same as the default, and put back by removing it.
pub const ABSENT: &str = "-";

/// A path of the table: a letter for the start, the rest as it is.
fn place(path: &str) -> Option<(HKEY, String, String)> {
    let (root, rest) = path.split_once('\\')?;
    let (key, name) = rest.rsplit_once('\\')?;
    const VERSION: &str = r"Software\Microsoft\Windows\CurrentVersion";
    let under = |prefix: &str| format!(r"{prefix}\{key}");
    Some(match root {
        "A" => (
            HKEY_CURRENT_USER,
            under(&format!(r"{VERSION}\Explorer\Advanced")),
            name.into(),
        ),
        "C" => (HKEY_CURRENT_USER, under(VERSION), name.into()),
        "M" => (HKEY_CURRENT_USER, under(r"Software\Microsoft"), name.into()),
        "U" => (HKEY_CURRENT_USER, key.into(), name.into()),
        "L" => (HKEY_LOCAL_MACHINE, key.into(), name.into()),
        _ => return None,
    })
}
/// `A\TaskbarAl` has no key of its own between the start and the name.
fn split(path: &str) -> Option<(HKEY, String, String)> {
    match path.matches('\\').count() {
        1 => {
            let (root, name) = path.split_once('\\')?;
            let (hive, key, _) = place(&format!(r"{root}\\{name}"))?;
            Some((hive, key.trim_end_matches('\\').into(), name.into()))
        }
        _ => place(path),
    }
}
/// The kind and the bytes of a value, or nothing when it is absent.
pub fn raw(path: &str) -> Res<Option<(u32, Vec<u8>)>> {
    let (hive, key, name) = split(path).ok_or(Fault::Page)?;
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let (mut kind, mut size) = (REG_VALUE_TYPE::default(), 0u32);
    let flags = RRF_RT_ANY | RRF_NOEXPAND;
    let code = unsafe {
        RegGetValueW(
            hive,
            &key,
            &name,
            flags,
            Some(&mut kind),
            None,
            Some(&mut size),
        )
    };
    if code == ERROR_FILE_NOT_FOUND || code == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    if code != ERROR_SUCCESS {
        return Err(code.into());
    }
    // It can grow between the two calls. Then this one fails, and says so.
    let mut bytes = vec![0u8; size as usize];
    unsafe {
        RegGetValueW(
            hive,
            &key,
            &name,
            flags,
            Some(&mut kind),
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()?;
    bytes.truncate(size as usize);
    Ok(Some((kind.0, bytes)))
}
pub fn number(path: &str) -> Option<u32> {
    let (_, bytes) = raw(path).ok()??;
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}
pub fn text(path: &str) -> Option<String> {
    let (kind, bytes) = raw(path).ok()??;
    (kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0).then(|| words(&bytes))
}
fn words(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}
/// Whether this process may write there: the armed session anywhere a row
/// names, a test only below its own key.
fn writable(path: &str) -> Res<()> {
    #[cfg(test)]
    if path.starts_with(tests::MINE) {
        return Ok(());
    }
    let _ = path;
    may()
}
pub fn set_raw(path: &str, value: Option<(u32, &[u8])>) -> Res<()> {
    writable(path)?;
    let (hive, key, name) = split(path).ok_or(Fault::Page)?;
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let code = unsafe {
        match value {
            Some((kind, bytes)) => RegSetKeyValueW(
                hive,
                &key,
                &name,
                kind,
                Some(bytes.as_ptr().cast()),
                bytes.len() as u32,
            ),
            None => match RegDeleteKeyValueW(hive, &key, &name) {
                ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => ERROR_SUCCESS,
                code => code,
            },
        }
    };
    Ok(code.ok()?)
}
pub fn set_number(path: &str, n: u32) -> Res<()> {
    set_raw(path, Some((REG_DWORD.0, &n.to_le_bytes())))
}
pub fn set_text(path: &str, text: &str) -> Res<()> {
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    set_raw(path, Some((REG_SZ.0, &bytes)))
}
/// The key itself, for reading its names.
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}
/// `path` ends in a backslash here: it is a key.
fn key(path: &str) -> Option<Key> {
    let (hive, key, _) = split(path)?;
    let mut h = HKEY::default();
    unsafe { RegOpenKeyExW(hive, &HSTRING::from(key), None, KEY_READ, &mut h) }
        .is_ok()
        .then_some(Key(h))
}
pub fn exists(path: &str) -> bool {
    key(path).is_some()
}
/// The names below a key. A key name has at most 255 characters.
pub fn keys(path: &str) -> Vec<String> {
    let Some(key) = key(path) else { return vec![] };
    (0..)
        .map_while(|i| {
            let (mut name, mut n) = ([0u16; 256], 256);
            let buffer = Some(PWSTR(name.as_mut_ptr()));
            unsafe { RegEnumKeyExW(key.0, i, buffer, &mut n, None, None, None, None) }
                .is_ok()
                .then(|| String::from_utf16_lossy(&name[..n as usize]))
        })
        .collect()
}
/// The names of the values in a key.
pub fn names(path: &str) -> Vec<String> {
    let Some(key) = key(path) else { return vec![] };
    (0..)
        .map_while(|i| {
            let mut name = vec![0u16; 16384];
            let mut n = name.len() as u32;
            let buffer = Some(PWSTR(name.as_mut_ptr()));
            unsafe { RegEnumValueW(key.0, i, buffer, &mut n, None, None, None, None) }
                .is_ok()
                .then(|| String::from_utf16_lossy(&name[..n as usize]))
        })
        .collect()
}

/// Tell the windows of this PC that something changed. On a thread of its
/// own: a window that hangs would hold up the answer to the person.
pub fn tell(area: char) {
    if area == 'n' || may().is_err() {
        return;
    }
    if area == 'a' {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
        return;
    }
    std::thread::spawn(move || {
        let name: PCWSTR = match area {
            'i' => w!("ImmersiveColorSet"),
            't' => w!("TraySettings"),
            'l' => w!("intl"),
            _ => return,
        };
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(name.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                200,
                None,
            );
        }
    });
}

/// How the values of a row stand for what they mean.
#[derive(Clone, Copy)]
pub struct Map(pub &'static str);
impl Map {
    /// `bit2`: a switch that is this bit of a number. The others are not its
    /// business and stay as they are.
    fn bit(self) -> Option<u32> {
        self.0.strip_prefix("bit")?.parse().ok()
    }
    pub fn text(self, want: &Value) -> Option<String> {
        // `*60`: what a person says times this.
        if let Some(by) = self.0.strip_prefix('*') {
            let by: i64 = by.parse().ok()?;
            return match want {
                Value::To(n) => Some((i64::from(*n) * by).to_string()),
                Value::Minutes(n) => Some((i64::from(*n) * by).to_string()),
                _ => None,
            };
        }
        let nth = |n: usize| self.0.split('/').nth(n).map(str::to_owned);
        match want {
            Value::On(on) => nth(usize::from(!on)),
            Value::Pick(n) => nth(usize::from(*n)),
            Value::To(n) if self.0.is_empty() => Some(n.to_string()),
            _ => None,
        }
    }
    pub fn value(self, kind: Kind, state: &str) -> Option<Value> {
        if let Some(bit) = self.bit() {
            return Some(Value::On(state.parse::<u32>().ok()? & bit != 0));
        }
        let by = self.0.strip_prefix('*').and_then(|by| by.parse().ok());
        let at = || self.0.split('/').position(|v| v == state);
        Some(match kind {
            Kind::Switch | Kind::Awhile => match at() {
                Some(0) => Value::On(true),
                Some(_) => Value::On(false),
                // Another number than the table knows is still "on" where
                // off is zero.
                None if self.0.ends_with("/0") => Value::On(state.parse::<u32>().ok()? != 0),
                None => return None,
            },
            Kind::Pick(_) => Value::Pick(at()? as u8),
            Kind::Minutes { .. } => {
                let n: u32 = state.parse().ok()?;
                // Less than a minute is still not "never".
                let by: u32 = by.unwrap_or(1);
                Value::Minutes(if n == 0 { 0 } else { (n / by).max(1) })
            }
            _ => Value::To((state.parse::<i64>().ok()? / i64::from(by.unwrap_or(1u32))) as i32),
        })
    }
}

/// One value, or several that belong together, of numbers or of text.
pub struct Reg {
    pub paths: Vec<&'static str>,
    pub map: Map,
    pub default: &'static str,
    pub tell: char,
    pub kind: Kind,
    pub words: bool,
}
impl Reg {
    /// `PATH&PATH:MAP:DEFAULT:TELL`.
    pub fn of(spec: &'static str, kind: Kind, words: bool) -> Option<Self> {
        // The path has no colon, and the rest has always three.
        let mut parts = spec.rsplitn(4, ':');
        let tell = parts.next()?.chars().next()?;
        let (default, map) = (parts.next()?, parts.next()?);
        Some(Self {
            paths: parts.next()?.split('&').collect(),
            map: Map(map),
            default,
            tell,
            kind,
            words,
        })
    }
    fn one(&self, path: &str) -> Res<String> {
        Ok(match raw(path)? {
            None => ABSENT.into(),
            Some((kind, bytes)) if self.words && (kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0) => {
                words(&bytes)
            }
            Some((kind, bytes)) if !self.words && kind == REG_DWORD.0 => {
                let n = bytes.as_slice().try_into().map_err(|_| Fault::Page)?;
                u32::from_le_bytes(n).to_string()
            }
            // Something this table does not know. Not to be written over.
            Some(_) => return Err(Fault::Page),
        })
    }
}
impl Door for Reg {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let all: Res<Vec<_>> = self.paths.iter().map(|p| self.one(p)).collect();
        Ok(all?.join("\n"))
    }
    fn write(&self, state: &str) -> Res<()> {
        let mut done = Ok(());
        for (path, value) in self.paths.iter().zip(state.split('\n')) {
            done = match value {
                ABSENT => set_raw(path, None),
                _ if self.words => set_text(path, value),
                _ => value
                    .parse()
                    .map_err(|_| Fault::Page)
                    .and_then(|n| set_number(path, n)),
            };
            if done.is_err() {
                break;
            }
        }
        tell(self.tell);
        done
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        if let (Some(bit), Value::On(on)) = (self.map.bit(), want) {
            let one = |now: &str| {
                let value = if now == ABSENT { self.default } else { now };
                let n: u32 = value.parse().map_err(|_| Fault::Page)?;
                Ok(match (n & bit != 0) == *on {
                    true => now.to_owned(),
                    false => (n ^ bit).to_string(),
                })
            };
            let all: Res<Vec<_>> = now.split('\n').map(one).collect();
            return Ok(all?.join("\n"));
        }
        let to = self.map.text(want).ok_or(Fault::Page)?;
        // What it is by itself already is not written down as well.
        let now: Vec<_> = now.split('\n').collect();
        let same = |n: &&str| **n == *to || (**n == *ABSENT && self.default == to);
        if now.iter().all(same) {
            return Ok(now.join("\n"));
        }
        Ok(vec![to; self.paths.len()].join("\n"))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let first = state.split('\n').next()?;
        let value = if first == ABSENT { self.default } else { first };
        self.map.value(self.kind, value)
    }
    /// A child does one of these only for a row that is marked for it, and
    /// only with a value of its map, or the absence that was there before.
    fn allowed(&self, state: &str) -> bool {
        self.paths.len() == 1
            && (state == ABSENT || self.map.0.split('/').any(|v| !v.is_empty() && v == state))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// Everything below this may be written by a test, and nothing else.
    pub const MINE: &str = r"U\Software\Sable-test";
    /// A key of this test's own, removed when it goes.
    pub struct Own(pub String);
    impl Own {
        pub fn new(name: &str) -> Self {
            Self(format!(r"{MINE}-{}-{name}", std::process::id()))
        }
        /// A path below it, for as long as the test runs.
        pub fn path(&self, name: &str) -> &'static str {
            format!(r"{}\{name}", self.0).leak()
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            assert!(self.0.starts_with(MINE));
            let key = HSTRING::from(&self.0[2..]);
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) };
        }
    }
    fn reg(path: &'static str, kind: Kind, map: &'static str, default: &'static str) -> Reg {
        Reg {
            paths: vec![path],
            map: Map(map),
            default,
            tell: 'n',
            kind,
            words: false,
        }
    }

    #[test]
    fn the_letters_of_the_table_lead_where_they_say() {
        let at = |p| split(p).map(|(_, key, name)| (key, name)).unwrap();
        let advanced = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
        assert_eq!(at(r"A\TaskbarAl"), (advanced.into(), "TaskbarAl".into()));
        let below = at(r"A\TaskbarDeveloperSettings\TaskbarEndTask");
        assert_eq!(below.0, format!(r"{advanced}\TaskbarDeveloperSettings"));
        assert_eq!(
            at(r"U\Control Panel\Keyboard\X"),
            (r"Control Panel\Keyboard".into(), "X".into())
        );
        assert!(split(r"Z\a\b").is_none() && split("no path").is_none());
    }
    #[test]
    fn absent_is_not_the_default_and_comes_back_as_absent() {
        let own = Own::new("absent");
        let path = own.path("Switch");
        let door = reg(path, Kind::Switch, "1/0", "1");
        let was = door.read(None).unwrap();
        assert_eq!(was, ABSENT);
        assert_eq!(door.means(&was), Some(Value::On(true)));
        // Already so by default: the state stays as it is, still absent.
        assert_eq!(door.aim(&Value::On(true), &was).unwrap(), ABSENT);
        let to = door.aim(&Value::On(false), &was).unwrap();
        door.write(&to).unwrap();
        assert_eq!(number(path), Some(0));
        door.write(&was).unwrap();
        assert_eq!(raw(path).unwrap(), None, "a default was written instead");
        // Twice does no harm.
        door.write(&was).unwrap();
    }
    #[test]
    fn a_value_of_another_kind_is_left_alone() {
        let own = Own::new("kind");
        let path = own.path("Text");
        set_text(path, "hello").unwrap();
        assert!(reg(path, Kind::Switch, "1/0", "1").read(None).is_err());
        assert_eq!(text(path).as_deref(), Some("hello"));
    }
    #[test]
    fn several_values_go_and_come_back_together() {
        let own = Own::new("several");
        let (a, b) = (own.path("A"), own.path("B"));
        let mut door = reg(a, Kind::Switch, "1/0", "1");
        door.paths.push(b);
        set_number(b, 1).unwrap();
        let was = door.read(None).unwrap();
        assert_eq!(was, "-\n1");
        door.write(&door.aim(&Value::On(false), &was).unwrap())
            .unwrap();
        assert_eq!((number(a), number(b)), (Some(0), Some(0)));
        door.write(&was).unwrap();
        assert_eq!((raw(a).unwrap(), number(b)), (None, Some(1)));
    }
    #[test]
    fn a_test_writes_nowhere_else() {
        assert!(!hardware::armed());
        for path in [
            r"A\TaskbarAl",
            r"U\Software\Other\Value",
            r"L\SOFTWARE\Sable-test\Value",
        ] {
            assert_eq!(set_number(path, 1), Err(Fault::Unarmed), "{path}");
            assert_eq!(set_raw(path, None), Err(Fault::Unarmed), "{path}");
        }
    }
    #[test]
    fn numbers_mean_what_the_table_says() {
        let minutes = Kind::Minutes { step: 5 };
        let map = Map("*60");
        assert_eq!(map.text(&Value::Minutes(10)).unwrap(), "600");
        assert_eq!(map.value(minutes, "600"), Some(Value::Minutes(10)));
        assert_eq!(map.value(minutes, "0"), Some(Value::Minutes(0)));
        // Half a minute is not never.
        assert_eq!(map.value(minutes, "30"), Some(Value::Minutes(1)));
        // Pointer trails of any length are trails.
        assert_eq!(Map("5/0").value(Kind::Switch, "7"), Some(Value::On(true)));
        // Num Lock is one bit of a number in which Windows keeps others.
        let door = Reg {
            words: true,
            ..reg("", Kind::Switch, "bit2", "0")
        };
        for (now, on, other) in [
            ("0", false, "2"),
            ("2", true, "0"),
            ("2147483648", false, "2147483650"),
            ("2147483650", true, "2147483648"),
            (ABSENT, false, "2"),
        ] {
            assert_eq!(door.means(now), Some(Value::On(on)), "{now}");
            assert_eq!(door.aim(&Value::On(!on), now).unwrap(), other, "{now}");
            assert_eq!(door.aim(&Value::On(on), now).unwrap(), now);
        }
        // Inverted, where the value says "disallow".
        let map = Map("0/1");
        assert_eq!(map.text(&Value::On(true)).unwrap(), "0");
        assert_eq!(map.value(Kind::Switch, "1"), Some(Value::On(false)));
        let pick = Kind::Pick("home/this pc/downloads");
        assert_eq!(Map("2/1/3").value(pick, "1"), Some(Value::Pick(1)));
        assert_eq!(Map("2/1/3").value(pick, "9"), None);
    }
}
