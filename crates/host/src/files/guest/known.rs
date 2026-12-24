//! Who adds something to a menu, by what Windows' registry and the packages
//! say. Nothing of theirs is loaded here.
use super::talk::{clean, Target, Who};
use platform_win::discovery::version_text;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{
    core::{GUID, HSTRING, PWSTR},
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::{
            Environment::ExpandEnvironmentStringsW,
            Registry::*,
            SystemInformation::{GetSystemDirectoryW, GetSystemWindowsDirectoryW},
        },
        UI::Shell::*,
    },
};

/// The two kinds of code Windows runs for a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The old one, which is given a menu and writes into it.
    Handler,
    /// The new one, which is asked for its words.
    Command,
}
#[derive(Clone, Debug)]
pub struct Extension {
    pub who: Who,
    pub kind: Kind,
}

// ---- The registry ----

fn keys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        // No name of a key is longer.
        let mut name = [0u16; 256];
        for i in 0.. {
            let mut len = name.len() as u32;
            let to = PWSTR(name.as_mut_ptr());
            if RegEnumKeyExW(key, i, Some(to), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]))
        }
        let _ = RegCloseKey(key);
    }
    out
}
/// The names of the values of a key.
fn values(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        let mut name = [0u16; 512];
        for i in 0.. {
            let mut len = name.len() as u32;
            let to = PWSTR(name.as_mut_ptr());
            if RegEnumValueW(key, i, Some(to), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]))
        }
        let _ = RegCloseKey(key);
    }
    out
}
/// A text of a key, with the names of folders in it written out.
fn text(root: HKEY, path: &str, name: &str) -> Option<String> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let mut out = vec![0u16; 2048];
    let mut size = out.len() as u32 * 2;
    unsafe {
        let to = Some(out.as_mut_ptr().cast());
        RegGetValueW(root, &path, &name, RRF_RT_REG_SZ, None, to, Some(&mut size))
            .ok()
            .ok()?
    }
    out.truncate(size as usize / 2);
    let text = String::from_utf16_lossy(&out);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.into())
}
fn class(path: &str, name: &str) -> Option<String> {
    text(HKEY_CLASSES_ROOT, path, name)
}
fn has(path: &str, name: &str) -> bool {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &path,
            &name,
            RRF_RT_ANY,
            None,
            None,
            None,
        )
    }
    .is_ok()
}
/// A class as the registry writes it.
pub fn guid(text: &str) -> Option<u128> {
    let hex: String = text
        .trim()
        .trim_matches(['{', '}'])
        .chars()
        .filter(|c| *c != '-')
        .collect();
    let good = hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    good.then(|| u128::from_str_radix(&hex, 16).ok()).flatten()
}
pub fn braces(class: u128) -> String {
    format!("{{{:?}}}", GUID::from_u128(class))
}

// ---- Windows itself, and all others ----

fn folder(of: unsafe fn(Option<&mut [u16]>) -> u32) -> PathBuf {
    let mut to = [0u16; 260];
    let n = unsafe { of(Some(&mut to)) } as usize;
    PathBuf::from(String::from_utf16_lossy(&to[..n.min(to.len())]))
}
fn below(path: &Path, folder: &Path) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    lower(path).starts_with(&format!(r"{}\", lower(folder)))
}
/// It came with Windows. What it adds is in Windows' whole menu.
fn is_of_windows(file: &Path) -> bool {
    static WINDOWS: OnceLock<PathBuf> = OnceLock::new();
    let windows = WINDOWS.get_or_init(|| folder(GetSystemWindowsDirectoryW));
    below(file, windows)
}
/// A file as the registry names it: in quotes or not, below a folder that is
/// only named, and with no folder at all where it is one of Windows'.
pub fn file(name: &str) -> PathBuf {
    let name = HSTRING::from(name.trim().trim_matches('"'));
    let mut to = [0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(&name, Some(&mut to)) } as usize;
    let name = match n.checked_sub(1).and_then(|n| to.get(..n)) {
        Some(whole) if n > 1 => String::from_utf16_lossy(whole),
        _ => name.to_string(),
    };
    let name = PathBuf::from(name);
    if name.is_absolute() {
        name
    } else {
        folder(GetSystemDirectoryW).join(name)
    }
}
/// How large a file is and when it was written.
pub fn stamp(file: &Path) -> (u64, u64) {
    use std::os::windows::fs::MetadataExt;
    std::fs::metadata(file).map_or((0, 0), |m| (m.file_size(), m.last_write_time()))
}
/// Whoever is behind a class of the registry. None for Windows itself, for
/// one that is not there, and for one that is no library.
fn behind(class_id: u128, key: &str) -> Option<Who> {
    let at = format!(r"CLSID\{}", braces(class_id));
    let server = format!(r"{at}\InprocServer32");
    let mut library = file(&class(&server, "")?);
    let name = library.file_name()?.to_string_lossy().to_lowercase();
    if name == "mscoree.dll" {
        // Windows' own library runs a program of somebody else's.
        let base = class(&server, "CodeBase");
        let base = base.or_else(|| {
            let version = keys(HKEY_CLASSES_ROOT, &server).pop()?;
            class(&format!(r"{server}\{version}"), "CodeBase")
        })?;
        library = base
            .trim_start_matches("file:///")
            .replace('/', r"\")
            .into()
    } else if is_of_windows(&library) || !library.exists() {
        return None;
    }
    // Parts of Windows that lie elsewhere all have its name.
    let product = version_text(&library, "ProductName").filter(|n| !n.contains("Windows®"));
    let named = product
        .or_else(|| version_text(&library, "FileDescription"))
        .or_else(|| class(&at, ""));
    Some(Who {
        class: class_id,
        name: clean(&named.unwrap_or_else(|| key.into())),
        stamp: stamp(&library),
        file: library,
    })
}
/// Classes that Windows was told not to load.
fn is_blocked(class: u128) -> bool {
    const AT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
    let all = [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER];
    all.iter()
        .flat_map(|root| values(*root, AT))
        .any(|name| guid(&name) == Some(class))
}

// ---- What there is for a thing ----

/// How the registry sorts what a menu is for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sorts {
    /// The keys below which anybody adds something, the closest first.
    pub classes: Vec<String>,
    /// The names packages have for the same.
    types: Vec<String>,
    /// The key a handler is told to look into.
    pub first: String,
}
fn ending(name: &std::ffi::OsStr) -> String {
    let end = Path::new(name).extension();
    end.map_or(String::new(), |e| {
        format!(".{}", e.to_string_lossy().to_lowercase())
    })
}
/// The class Windows opens files of a type with, the user's own choice first.
fn opened_by(ending: &str) -> Option<String> {
    let mut to = [0u16; 260];
    let mut n = to.len() as u32;
    unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_PROGID,
            &HSTRING::from(ending),
            None,
            Some(PWSTR(to.as_mut_ptr())),
            &mut n,
        )
    }
    .ok()
    .ok()?;
    let name = String::from_utf16_lossy(&to[..(n as usize).saturating_sub(1)]);
    (!name.is_empty()).then_some(name)
}
pub fn sorts(on: &Target) -> Sorts {
    let of = |classes: &[&str], types: &[&str]| Sorts {
        classes: classes.iter().map(|c| c.to_string()).collect(),
        types: types.iter().map(|t| t.to_string()).collect(),
        first: classes[0].into(),
    };
    let (folder, names, folders) = match on {
        Target::Space(_) => return of(&[r"Directory\Background"], &[r"directory\background"]),
        Target::Items {
            folder,
            names,
            folders,
        } => (folder, names, *folders as usize),
    };
    if folder.as_os_str().is_empty() {
        return of(&["Drive", "Folder"], &["drive"]);
    }
    const EVERY: &str = "AllFilesystemObjects";
    if folders >= names.len() {
        return of(&["Directory", "Folder", EVERY], &["directory"]);
    }
    if folders > 0 {
        return of(&[EVERY], &[]);
    }
    let mut all = of(&["*", EVERY], &["*"]);
    let first = names.first().map(|n| ending(n)).unwrap_or_default();
    if names.iter().any(|n| ending(n) != first) {
        return all;
    }
    if first.is_empty() {
        all.classes.insert(0, "Unknown".into());
        return all;
    }
    let by = opened_by(&first).unwrap_or_else(|| "Unknown".into());
    let mut own = vec![by.clone(), format!(r"SystemFileAssociations\{first}")];
    own.extend(class(&first, "PerceivedType").map(|p| format!(r"SystemFileAssociations\{p}")));
    own.push(first.clone());
    own.append(&mut all.classes);
    Sorts {
        classes: own,
        types: vec![first, "*".into()],
        first: by,
    }
}
/// The classes of code that stand below these keys, whoever made them.
fn classes_of(sorts: &Sorts) -> Vec<(u128, Kind, String)> {
    let mut out: Vec<(u128, Kind, String)> = vec![];
    let mut add = |id, kind, key: String| {
        if out.iter().all(|o| o.0 != id) {
            out.push((id, kind, key))
        }
    };
    for sort in &sorts.classes {
        let at = format!(r"{sort}\shellex\ContextMenuHandlers");
        for key in keys(HKEY_CLASSES_ROOT, &at) {
            let told = class(&format!(r"{at}\{key}"), "").and_then(|t| guid(&t));
            if let Some(id) = told.or_else(|| guid(&key)) {
                add(id, Kind::Handler, key)
            }
        }
        for key in keys(HKEY_CLASSES_ROOT, &format!(r"{sort}\shell")) {
            let told = class(&format!(r"{sort}\shell\{key}"), "ExplorerCommandHandler");
            if let Some(id) = told.and_then(|t| guid(&t)) {
                add(id, Kind::Command, key)
            }
        }
    }
    out
}
/// Everybody else who adds something to a menu for this.
pub fn extensions(sorts: &Sorts) -> Vec<Extension> {
    let found = classes_of(sorts).into_iter();
    let found = found.filter(|(id, ..)| !is_blocked(*id));
    let mut all: Vec<Extension> = found
        .filter_map(|(id, kind, key)| {
            let who = behind(id, &key)?;
            Some(Extension { who, kind })
        })
        .collect();
    for p in packages() {
        let is_for = p.types.iter().any(|t| sorts.types.contains(t));
        if is_for && all.iter().all(|e| e.who.class != p.who.class) && !is_blocked(p.who.class) {
            all.push(Extension {
                who: p.who.clone(),
                kind: Kind::Command,
            })
        }
    }
    all
}
/// Every class that Windows would load to make a menu for this, its own as
/// well. They are kept out while only the plain entries are asked for.
pub fn loaded_for(sorts: &Sorts) -> Vec<u128> {
    let mut all: Vec<u128> = classes_of(sorts).into_iter().map(|c| c.0).collect();
    all.extend(packages().iter().map(|p| p.who.class));
    all
}

// ---- Plain entries: a name and a command line ----

/// An entry that stands in the registry whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plain {
    pub verb: String,
    /// What it reads. One that opens others is only known by that.
    pub name: String,
}
/// What our own menu has already, by the names Windows has for it.
const OURS: [&str; 9] = [
    "open",
    "opennew",
    "opennewwindow",
    "opennewtab",
    "openas",
    "explore",
    "find",
    "runas",
    "runasuser",
];
/// Programs of Windows that run what others wrote.
const RUNNERS: [&str; 8] = [
    "cmd",
    "powershell",
    "rundll32",
    "regsvr32",
    "wscript",
    "cscript",
    "mshta",
    "explorer",
];
/// The program at the beginning of a command line.
fn program(line: &str) -> PathBuf {
    let line = line.trim();
    let quoted = line.strip_prefix('"').and_then(|l| l.split('"').next());
    let name = quoted.unwrap_or_else(|| {
        // Without quotes a name may have spaces in it, up to its ending.
        let end = line.to_lowercase().find(".exe").map(|i| i + 4);
        let end = end.filter(|e| line.is_char_boundary(*e));
        &line[..end.unwrap_or_else(|| line.find(' ').unwrap_or(line.len()))]
    });
    file(name)
}
/// The entries of others that need no code of theirs to be shown.
pub fn plain(sorts: &Sorts) -> Vec<Plain> {
    let mut out: Vec<Plain> = vec![];
    for sort in &sorts.classes {
        for verb in keys(HKEY_CLASSES_ROOT, &format!(r"{sort}\shell")) {
            let at = format!(r"{sort}\shell\{verb}");
            let ours = OURS.contains(&verb.to_lowercase().as_str());
            let hidden = ["LegacyDisable", "ProgrammaticAccessOnly", "Extended"];
            let hidden = hidden.iter().any(|v| has(&at, v));
            if ours || hidden || class(&at, "ExplorerCommandHandler").is_some() {
                continue;
            }
            let shown = class(&at, "MUIVerb").or_else(|| class(&at, ""));
            let line = class(&format!(r"{at}\command"), "");
            let opens = has(&at, "SubCommands") || has(&at, "ExtendedSubCommandsKey");
            if line.is_none() && !opens {
                continue;
            }
            // Windows' own entries take their words from its libraries.
            let of_windows = |shown: &str| {
                let from = shown.strip_prefix('@').and_then(|s| s.split(',').next());
                from.is_some_and(|f| is_of_windows(&file(f)))
            };
            let runs = line.map(|l| program(&l));
            let own = runs.is_some_and(|p| {
                let name = p.file_stem().unwrap_or_default().to_string_lossy();
                is_of_windows(&p) && !RUNNERS.contains(&&*name.to_lowercase())
            });
            if own || shown.as_deref().is_some_and(of_windows) {
                continue;
            }
            let name = shown.map_or_else(|| verb.clone(), |s| spoken(&s).unwrap_or(s));
            // The tests look at nothing of this one, not even its words.
            #[cfg(test)]
            if name.to_lowercase().contains("file pilot") {
                continue;
            }
            let plain = Plain { verb, name };
            if !out.contains(&plain) {
                out.push(plain)
            }
        }
    }
    out
}
/// A text that stands in a library, by the place the registry names.
fn spoken(name: &str) -> Option<String> {
    let mut to = [0u16; 512];
    unsafe { SHLoadIndirectString(&HSTRING::from(name), &mut to, None) }.ok()?;
    let end = to.iter().position(|u| *u == 0)?;
    Some(String::from_utf16_lossy(&to[..end]))
}

// ---- Packages ----

/// The name of a package, which mostly is only a place in its own words.
fn spoken_by(name: &str, package: &str, plain: &str) -> Option<String> {
    let Some(place) = name.strip_prefix("ms-resource:") else {
        return if name.starts_with('@') {
            spoken(name)
        } else {
            Some(name.into())
        };
    };
    let whole = if place.starts_with("//") {
        name.to_owned()
    } else if place.contains('/') {
        format!("ms-resource://{plain}/{}", place.trim_start_matches('/'))
    } else {
        format!("ms-resource://{plain}/resources/{place}")
    };
    spoken(&format!("@{{{package}?{whole}}}"))
}

struct Package {
    who: Who,
    types: Vec<String>,
}
/// Our own menu opens a terminal.
const TERMINAL: &str = "Microsoft.WindowsTerminal";
/// Everything that packages add. They are looked through once: a new one
/// is there the next time Files is started.
fn packages() -> &'static [Package] {
    static ALL: OnceLock<Vec<Package>> = OnceLock::new();
    ALL.get_or_init(|| {
        const AT: &str = r"Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
        let mut all: Vec<Package> = vec![];
        for name in keys(HKEY_CLASSES_ROOT, AT) {
            let at = format!(r"{AT}\{name}");
            let Some(root) = class(&at, "PackageRootFolder").map(PathBuf::from) else {
                continue;
            };
            let file = root.join("AppxManifest.xml");
            if name.starts_with(TERMINAL) {
                continue;
            }
            let Some(entries) = std::fs::read_to_string(&file).ok().map(|m| manifest(&m)) else {
                continue;
            };
            for (types, id) in entries {
                if let Some(p) = all.iter_mut().find(|p| p.who.class == id) {
                    p.types.extend(types);
                    continue;
                }
                let plain = name.split('_').next().unwrap_or(&name);
                let shown = class(&at, "DisplayName");
                let shown = shown.and_then(|n| spoken_by(&n, &name, plain));
                all.push(Package {
                    who: Who {
                        class: id,
                        name: clean(shown.as_deref().unwrap_or(plain)),
                        stamp: stamp(&file),
                        file: file.clone(),
                    },
                    types,
                })
            }
        }
        all
    })
}
/// The types and the class of each entry a package's manifest has for
/// Explorer's menu, one after the other.
fn manifest(text: &str) -> Vec<(Vec<String>, u128)> {
    let Some(from) = text.find("windows.fileExplorerContextMenus") else {
        return vec![];
    };
    let attribute = |tag: &str, name: &str| {
        let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        let rest = &tag[at..];
        Some(rest[..rest.find('"')?].to_owned())
    };
    let mut out: Vec<(Vec<String>, u128)> = vec![];
    let mut kind = None;
    for tag in text[from..].split('<').skip(1) {
        let name = tag
            .split([' ', '>', '/', '\r', '\n', '\t'])
            .next()
            .unwrap_or("");
        let name = name.split(':').next_back().unwrap_or(name);
        // A tag may be written over several lines.
        let tag = tag.replace(['\r', '\n', '\t'], " ");
        match name {
            "ItemType" => kind = attribute(&tag, "Type").map(|t| t.to_lowercase()),
            "Verb" => {
                let id = attribute(&tag, "Clsid").and_then(|c| guid(&c));
                if let (Some(kind), Some(id)) = (&kind, id) {
                    match out.iter_mut().find(|o| o.1 == id) {
                        Some(o) => o.0.push(kind.clone()),
                        None => out.push((vec![kind.clone()], id)),
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_is_read_in_every_way_it_is_written() {
        let id = 0x5ab1e000_0dd0_4e55_a0a0_000000000001;
        assert_eq!(guid("{5AB1E000-0DD0-4E55-A0A0-000000000001}"), Some(id));
        assert_eq!(guid("5ab1e000-0dd0-4e55-a0a0-000000000001"), Some(id));
        assert_eq!(guid(&braces(id)), Some(id));
        for bad in ["", "{}", "-{5AB1E000-0DD0-4E55-A0A0-000000000001}x", "Name"] {
            assert_eq!(guid(bad), None, "{bad}")
        }
    }
    #[test]
    fn the_program_of_a_command_line_is_found() {
        let own = folder(GetSystemDirectoryW);
        for (line, is) in [
            (r#""C:\Apps\One Two\a.exe" "%1""#, r"C:\Apps\One Two\a.exe"),
            (r"C:\Apps\One Two\a.exe %1", r"C:\Apps\One Two\a.exe"),
            (r"C:\Apps\a.bat %1", r"C:\Apps\a.bat"),
        ] {
            assert_eq!(program(line), Path::new(is))
        }
        assert_eq!(program("cmd /c rem"), own.join("cmd"));
        assert!(is_of_windows(&own.join("shell32.dll")));
        assert!(is_of_windows(&file(r"%SystemRoot%\explorer.exe")));
        assert!(!is_of_windows(Path::new(r"C:\Program Files\a.dll")))
    }
    #[test]
    fn things_are_sorted_as_the_registry_does() {
        let items = |names: &[&str], folders| Target::Items {
            folder: r"C:\one".into(),
            names: names.iter().map(|n| n.into()).collect(),
            folders,
        };
        let of = |on: &Target| sorts(on).classes;
        assert_eq!(
            of(&Target::one(Path::new(r"C:\"), true)),
            ["Drive", "Folder"]
        );
        assert_eq!(of(&items(&["a"], 1))[0], "Directory");
        assert_eq!(of(&items(&["a", "b.txt"], 1)), ["AllFilesystemObjects"]);
        assert_eq!(of(&items(&["a.txt", "b.png"], 0))[0], "*");
        let text = sorts(&items(&["a.txt", "b.TXT"], 0));
        assert!(text
            .classes
            .contains(&r"SystemFileAssociations\.txt".into()));
        assert!(text.classes.contains(&"*".into()));
        assert_eq!(text.types, [".txt", "*"]);
        let none = sorts(&items(&["a.no-such-type-here"], 0));
        assert_eq!(none.first, "Unknown");
        let space = sorts(&Target::Space(r"C:\one".into()));
        assert_eq!(space.classes, [r"Directory\Background"])
    }
    /// Who is installed on this PC. Only the registry is read.
    #[test]
    #[ignore = "Prints. Run by name, with --nocapture"]
    fn list_who_is_here() {
        for path in [r"C:\a.txt", r"C:\a.png", r"C:\a.exe"] {
            for e in extensions(&sorts(&Target::one(Path::new(path), false))) {
                let (id, who) = (braces(e.who.class), e.who);
                println!(
                    "{path} {:?} {id} {} {}",
                    e.kind,
                    who.name,
                    who.file.display()
                )
            }
        }
        for p in packages() {
            println!("{} {} {:?}", braces(p.who.class), p.who.name, p.types)
        }
    }
    #[test]
    fn a_manifest_gives_its_entries() {
        let text = r#"<Package><Extensions>
          <desktop4:Extension Category="windows.fileExplorerContextMenus">
            <desktop4:FileExplorerContextMenus>
              <desktop5:ItemType Type="Directory">
                <desktop5:Verb Id="A" Clsid="5AB1E000-0dd0-4e55-a0a0-000000000001" />
              </desktop5:ItemType>
              <desktop4:ItemType
                  Type="*">
                <desktop4:Verb Id="A"
                  Clsid="5ab1e000-0dd0-4e55-a0a0-000000000001"/>
                <desktop4:Verb Id="B" Clsid="not one"/>
              </desktop4:ItemType>
            </desktop4:FileExplorerContextMenus>
          </desktop4:Extension></Extensions></Package>"#;
        let id = 0x5ab1e000_0dd0_4e55_a0a0_000000000001;
        let is = vec![(vec!["directory".to_owned(), "*".to_owned()], id)];
        assert_eq!(manifest(text), is);
        assert!(manifest("<Package/>").is_empty())
    }
}
