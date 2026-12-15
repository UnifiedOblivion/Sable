//! Explorer stores Taskband order separately from the shortcut directory.
//! Read the opaque PIDLs as data only. Never bind an untrusted namespace
//! or ask the shell to resolve a path from the registry.
use crate::{
    discovery::{self, Application},
    files,
    storage::DockItem,
};
use std::path::{Path, PathBuf};
use windows::{core::w, Win32::System::Registry::*};

fn favorites() -> Option<Vec<u8>> {
    let read = |data: Option<*mut std::ffi::c_void>, size: &mut u32| unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband"),
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            data,
            Some(size),
        )
        .ok()
        .ok()
    };
    let mut size = 0;
    read(None, &mut size)?;
    if size > 4 * 1024 * 1024 {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    read(Some(bytes.as_mut_ptr().cast()), &mut size)?;
    bytes.truncate(size as usize);
    Some(bytes)
}

fn records(mut bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut order = Vec::new();
    loop {
        let (&tag, rest) = bytes.split_first()?;
        if tag == 0xff {
            return Some(order);
        }
        let size = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let (pidl, tail) = rest[4..].split_at_checked(size)?;
        if !pidl.is_empty() {
            order.push(pidl)
        }
        bytes = tail;
    }
}

fn forbidden(bytes: &[u8]) -> bool {
    bytes
        .windows(3)
        .any(|w| matches!(w, [b'd' | b'D', b':', b'/' | b'\\']))
        || bytes
            .windows(5)
            .any(|w| matches!(w, [b'd' | b'D', 0, b':', 0, b'/' | b'\\']))
}

pub fn eligible(a: &Application) -> bool {
    a.source != "Folder"
        && !a.name.eq_ignore_ascii_case("Sable")
        && !forbidden(a.args.as_bytes())
        && ![&a.target, &a.executable].iter().any(|s| {
            Path::new(s.trim_matches('"'))
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("sable.exe"))
        })
        && [&a.target, &a.executable, &a.icon, &a.cwd]
            .into_iter()
            .chain(a.icon_location.iter().map(|(p, _)| p))
            .all(|s| {
                let path = Path::new(s.trim_matches('"'));
                let rooted = path.has_root()
                    || matches!(
                        path.components().next(),
                        Some(std::path::Component::Prefix(_))
                    );
                (!rooted || files::allowed(path)) && !forbidden(s.as_bytes())
            })
}

// A name can start on either byte boundary and can directly follow
// binary metadata. Prefer the longest matching filename (e.g. Code.lnk
// and Visual Studio Code.lnk) and only use links in the pinned folder.
fn resolve(pidl: &[u8], links: &[PathBuf], apps: &mut Vec<Application>) -> Option<DockItem> {
    if forbidden(pidl) {
        return None;
    }
    let text = [0, 1].map(|offset| {
        let units: Vec<_> = pidl[offset..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        String::from_utf16_lossy(&units).to_lowercase()
    });
    let matches = |name: &str| {
        let name = name.to_lowercase();
        !name.is_empty()
            && text
                .iter()
                .any(|s| s.split('\0').any(|part| part.ends_with(&name)))
    };
    let link = links
        .iter()
        .filter(|p| {
            files::allowed(p) && p.file_name().and_then(|n| n.to_str()).is_some_and(matches)
        })
        .max_by_key(|p| p.as_os_str().len());
    if let Some(path) = link {
        if let Some(item) = from_link(path, apps) {
            return Some(item);
        }
    }
    let a = apps
        .iter()
        .filter(|a| eligible(a))
        .find(|a| matches(&a.aumid) || matches(&a.executable))?;
    Some(DockItem::app(&a.id, None))
}

fn from_link(path: &Path, apps: &mut Vec<Application>) -> Option<DockItem> {
    if !files::local(path) {
        return None;
    }
    let app = discovery::dropped(path).filter(eligible)?;
    let id = app.id.clone();
    if !apps.iter().any(|a| a.id == id) {
        apps.push(app)
    }
    Some(DockItem::app(id, Some(path.to_owned())))
}

fn ordered(bytes: Option<&[u8]>, links: &[PathBuf], apps: &mut Vec<Application>) -> Vec<DockItem> {
    let mut result: Vec<_> = match bytes.and_then(records) {
        Some(pids) => pids
            .into_iter()
            .filter_map(|pid| resolve(pid, links, apps))
            .collect(),
        None => links.iter().filter_map(|p| from_link(p, apps)).collect(),
    };
    let mut seen = std::collections::HashSet::new();
    result.retain(|p| seen.insert(p.id.clone()));
    result
}

pub fn pins(apps: &mut Vec<Application>) -> Vec<DockItem> {
    let mut links: Vec<_> = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
        .filter(|p| files::local(p))
        .and_then(|p| std::fs::read_dir(p).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .collect();
    links.sort();
    ordered(favorites().as_deref(), &links, apps)
}

#[test]
fn taskband_order_binary_prefix_duplicates_and_unsafe_paths() {
    let mut apps: Vec<_> = ["one", "two", "three"]
        .into_iter()
        .map(|name| Application {
            aumid: format!("package!{name}"),
            id: name.into(),
            ..Default::default()
        })
        .collect();
    let mut bytes = Vec::new();
    for (tag, name) in [
        "package!three",
        "d:\\bad.lnk\0package!two",
        "package!one",
        "package!three",
    ]
    .iter()
    .enumerate()
    {
        let mut pidl = vec![0x44, 0xfc, 0, 42, 73];
        pidl.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        bytes.push(tag as u8);
        bytes.extend((pidl.len() as u32).to_le_bytes());
        bytes.extend(pidl);
    }
    bytes.push(255);
    let pins = ordered(Some(&bytes), &[], &mut apps);
    assert_eq!(
        pins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["three", "one"]
    );
    for end in 0..bytes.len() {
        assert!(records(&bytes[..end]).is_none())
    }
    assert!(records(&[0, 255, 255, 255, 255, 0]).is_none());
    assert!(forbidden(br"D:\Games\game.lnk"));
    for target in [r"d:\broken.exe", r"D:broken.exe", r"C:\Apps\sable.exe"] {
        assert!(!eligible(&Application {
            target: target.into(),
            ..Default::default()
        }));
    }
    assert!(!eligible(&Application {
        args: r#"--open "D:\file""#.into(),
        ..Default::default()
    }));
}
