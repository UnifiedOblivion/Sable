use crate::preferences::{Preferences, SearchScopePreset};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
    time::{Duration, Instant},
};
use windows::{core::HSTRING, Win32::Storage::FileSystem::*};
#[path = "everything.rs"]
mod everything;
pub use everything::running;

pub fn allowed(path: &Path) -> bool {
    matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(b) if !b.eq_ignore_ascii_case(&b'D')))
        && path.is_absolute()
        && !path.components().any(|p| p == Component::ParentDir)
}
pub fn local(path: &Path) -> bool {
    allowed(path)
        && path
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(|p| {
                fs::symlink_metadata(p)
                    .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
            })
}
pub fn drives() -> Vec<PathBuf> {
    let bits = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|&b| b != b'D' && bits & (1 << (b - b'A')) != 0)
        .map(|b| PathBuf::from(format!("{}:\\", b as char)))
        .filter(|p| unsafe { GetDriveTypeW(&HSTRING::from(p.as_os_str())) == 3 })
        .collect()
}
/// Whether a path is the root of an allowed drive, written `X:\`. The one
/// form a per-drive shell call is ever given: never empty, never `D:`.
pub fn drive_root(path: &Path) -> bool {
    allowed(path) && path.parent().is_none() && path.as_os_str().len() == 3
}
/// Free and total bytes of one drive.
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pub root: PathBuf,
    pub free: u64,
    pub total: u64,
}
impl Space {
    /// The drive letter with its colon, such as `C:`.
    pub fn label(&self) -> String {
        self.root.to_string_lossy().trim_end_matches('\\').into()
    }
    pub fn used(&self) -> f32 {
        if self.total == 0 {
            return 0.;
        }
        (1. - self.free as f64 / self.total as f64).clamp(0., 1.) as f32
    }
}
/// A size as people read it: `412 GB`, `1.8 TB`.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1
    }
    if value >= 100. || unit == 0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
/// The space of one allowed drive root. Anything else is not asked about.
pub fn space_of(root: &Path) -> Option<Space> {
    if !drive_root(root) {
        return None;
    }
    let (mut free, mut total) = (0u64, 0u64);
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(root.as_os_str()),
            None,
            Some(&mut total),
            Some(&mut free),
        )
        .ok()?
    }
    Some(Space {
        root: root.into(),
        free,
        total,
    })
}
/// Free space of every allowed fixed drive. One read each, on request.
pub fn space() -> Vec<Space> {
    drives().iter().filter_map(|d| space_of(d)).collect()
}
#[test]
fn space_skips_the_excluded_drive() {
    for root in [
        r"D:\",
        r"d:\",
        r"D:",
        "",
        r"C:",
        r"C:\Users",
        r"\\?\D:\",
        r"\\server\share\",
    ] {
        assert!(!drive_root(Path::new(root)), "{root}");
        assert_eq!(space_of(Path::new(root)), None, "{root}")
    }
    assert!(drive_root(Path::new(r"C:\")));
    let all = space();
    assert!(!all.is_empty());
    for s in &all {
        assert!(drive_root(&s.root) && !s.label().eq_ignore_ascii_case("D:"));
        assert!(s.total > 0 && s.free <= s.total && (0. ..=1.).contains(&s.used()));
    }
    assert!(drives().iter().all(|d| drive_root(d)));
    assert_eq!(size(0), "0 B");
    assert_eq!(size(1536), "1.5 KB");
    assert_eq!(size(412 * 1024 * 1024 * 1024), "412 GB");
    assert_eq!(size(1932735283200), "1.8 TB");
}
pub fn folders() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|p| p.starts_with(r"C:\Users") && p.components().count() == 4)
    else {
        return vec![];
    };
    [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Projects",
        "Music",
        "Videos",
    ]
    .map(|s| home.join(s))
    .into()
}
pub fn roots(p: &Preferences) -> Vec<PathBuf> {
    use SearchScopePreset::*;
    match p.search_scope {
        Quick => folders().into_iter().take(3).collect(),
        Standard => folders(),
        Deep => p
            .search_roots
            .iter()
            .filter(|r| allowed(r))
            .cloned()
            .collect(),
    }
}
#[derive(Debug, Clone)]
pub struct Match {
    pub path: PathBuf,
    pub breadcrumb: String,
}
fn excluded(p: &Preferences, path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| p.excluded_dirs.iter().any(|d| name.eq_ignore_ascii_case(d)))
}
fn result(root: &Path, path: &Path) -> Match {
    let parent = path.parent().unwrap_or(root);
    let base = root.parent().unwrap_or(root);
    let breadcrumb = parent
        .strip_prefix(base)
        .unwrap_or(parent)
        .iter()
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>()
        .join("  ›  ");
    Match {
        path: path.into(),
        breadcrumb: if breadcrumb.is_empty() {
            root.display().to_string()
        } else {
            breadcrumb
        },
    }
}
fn walk(p: &Preferences, root: &Path, mut visit: impl FnMut(&Path) -> bool) -> bool {
    if !local(root) || root.ancestors().any(|a| excluded(p, a)) {
        return true;
    }
    let mut pending = vec![(root.to_owned(), 1usize)];
    while let Some((dir, depth)) = pending.pop() {
        let Ok(items) = fs::read_dir(dir) else {
            continue;
        };
        for item in items.flatten() {
            let Ok(meta) = item.metadata() else { continue };
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                continue;
            }
            let path = item.path();
            if meta.is_dir() {
                if !excluded(p, &path) && (p.max_depth == 0 || depth < usize::from(p.max_depth)) {
                    pending.push((path, depth + 1))
                }
            } else if !visit(&path) {
                return false;
            }
        }
    }
    true
}
// The worker owns a bounded, short-lived filename cache. Overflow keeps streaming
// from disk for this query instead of silently truncating a deep scope.
#[derive(Default)]
pub struct Index {
    entries: Vec<(usize, PathBuf)>,
    scope: Option<(Vec<PathBuf>, u8, Vec<String>)>,
    built: Option<Instant>,
}
impl Index {
    pub fn search(
        &mut self,
        p: &Preferences,
        query: &str,
        mut cancelled: impl FnMut() -> bool,
        mut send: impl FnMut(Vec<Match>),
    ) {
        let roots = roots(p);
        if !self
            .scope
            .as_ref()
            .is_some_and(|(r, d, x)| *r == roots && *d == p.max_depth && *x == p.excluded_dirs)
        {
            *self = Self::default()
        }
        let query = query.to_lowercase();
        if query.is_empty() || roots.is_empty() {
            return;
        }
        let mut batch = vec![];
        let mut count = 0;
        let mut found = |root: &Path, path: &Path| {
            if cancelled() {
                return false;
            }
            if path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().to_lowercase().contains(&query))
            {
                batch.push(result(root, path));
                count += 1;
                if count == 1 || batch.len() >= 12 {
                    send(std::mem::take(&mut batch))
                }
            }
            count < 128
        };
        if p.everything && everything::running() {
            if let Some(paths) = everything::query(&roots, &query) {
                for path in paths {
                    if let Some(root) = roots.iter().find(|r| path.starts_with(r)) {
                        let depth = path.components().count() - root.components().count();
                        if (p.max_depth == 0 || depth <= p.max_depth as usize)
                            && !path.ancestors().skip(1).any(|a| excluded(p, a))
                            && local(&path)
                            && path.is_file()
                            && !found(root, &path)
                        {
                            break;
                        }
                    }
                }
                if !batch.is_empty() {
                    send(batch)
                }
                return;
            }
        }
        if self
            .built
            .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
        {
            for (i, path) in &self.entries {
                if !found(&roots[*i], path) {
                    break;
                }
            }
        } else {
            *self = Self::default();
            let mut bytes = 0;
            let complete = roots.iter().enumerate().all(|(i, root)| {
                walk(p, root, |path| {
                    bytes += path.as_os_str().len() + 32;
                    if bytes < 6 * 1024 * 1024 {
                        self.entries.push((i, path.into()))
                    }
                    found(root, path)
                })
            });
            if complete && bytes < 6 * 1024 * 1024 {
                self.scope = Some((roots, p.max_depth, p.excluded_dirs.clone()));
                self.built = Some(Instant::now())
            } else {
                self.entries = vec![]
            }
        }
        if !batch.is_empty() {
            send(batch)
        }
    }
}
#[test]
fn depth_exclusions_and_drive() {
    for path in [
        r"D:\",
        r"d:\docs",
        r"\\?\D:\",
        r"C:\..\other",
        r"\\network\share",
    ] {
        assert!(!allowed(Path::new(path)))
    }
    assert!(roots(&Preferences::default())
        .iter()
        .all(|r| r.starts_with(r"C:\Users")));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("proof-phase1/scope-test");
    for path in [
        "root.txt",
        "a/b.txt",
        "a/b/c.txt",
        "a/.GIT/x.txt",
        "node_modules/t.txt",
    ] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"").unwrap();
    }
    for (max_depth, want) in [(1, 1), (2, 2), (0, 3)] {
        let p = Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots: vec![root.clone(), "D:/".into()],
            max_depth,
            ..Default::default()
        };
        assert_eq!(roots(&p), std::slice::from_ref(&root));
        let mut results = vec![];
        Index::default().search(&p, "TXT", || false, |v| results.extend(v));
        assert_eq!(results.len(), want);
    }
}
