//! What all windows know together: how each folder is looked at, the types
//! of files met so far, the pinned folders and the drives.
use crate::{words, Columns};
use platform_win::listing::{Drive, Home, Kind, Sort};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// How a folder is looked at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub sort: Sort,
    pub columns: Columns,
}
/// The folders that are looked at in a way of their own.
#[derive(Default)]
pub struct Views {
    all: HashMap<String, (View, u64)>,
    used: u64,
}
/// This many are remembered. Then the ones not seen for longest go.
const KEPT: usize = 500;
fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}
impl Views {
    /// A folder has the view it was given, or that of the nearest one above.
    pub fn of(&mut self, path: &Path) -> View {
        self.used += 1;
        for above in path.ancestors() {
            if let Some((view, used)) = self.all.get_mut(&key(above)) {
                *used = self.used;
                return view.clone();
            }
        }
        View::default()
    }
    pub fn set(&mut self, path: &Path, view: View) {
        self.used += 1;
        self.all.insert(key(path), (view, self.used));
        if self.all.len() > KEPT {
            let mut age: Vec<u64> = self.all.values().map(|v| v.1).collect();
            age.sort_unstable();
            let old = age[self.all.len() - KEPT * 3 / 4];
            self.all.retain(|_, v| v.1 > old)
        }
    }
    /// Every one, the one seen last at the end, to write it down.
    pub fn each(&self) -> Vec<(&str, &View)> {
        let mut all: Vec<_> = self.all.iter().collect();
        all.sort_by_key(|(_, v)| v.1);
        all.into_iter().map(|(k, v)| (k.as_str(), &v.0)).collect()
    }
}
/// A folder at the side.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub home: Home,
    pub path: PathBuf,
}
/// Types by their ending and the size of their icon in pixels.
#[derive(Default)]
pub struct Known(HashMap<u32, HashMap<Box<str>, Kind>>);
impl Known {
    pub fn of(&self, ending: &str, px: u32) -> Option<&Kind> {
        self.0.get(&px)?.get(ending)
    }
    pub fn add(&mut self, px: u32, kinds: Vec<(Box<str>, Kind)>) {
        let all = self.0.entry(px).or_default();
        if all.len() > 4096 {
            all.clear()
        }
        all.extend(kinds)
    }
    pub fn forget(&mut self) {
        self.0.clear()
    }
}
#[derive(Default)]
pub struct Shared {
    pub views: Views,
    pub kinds: Known,
    pub pins: Vec<Pin>,
    pub profile: Option<PathBuf>,
    pub drives: Vec<Drive>,
    /// Show files that are marked as hidden.
    pub hidden: bool,
    /// The day is written before the month, and hours run to 24.
    pub day_first: bool,
    pub whole_day: bool,
}
impl Shared {
    /// What a folder is called: its own name, or that of the place it is.
    pub fn name_of(&self, path: &Path) -> String {
        if let Some(pin) = self.pins.iter().find(|p| p.path == path) {
            return words::home(pin.home).into();
        }
        if self.profile.as_deref() == Some(path) {
            return words::home(Home::Profile).into();
        }
        match path.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => self.drive_name(path),
        }
    }
    fn drive_name(&self, root: &Path) -> String {
        if let Some(d) = self.drives.iter().find(|d| d.root == root) {
            return words::drive(&d.label, d.letter);
        }
        let name = root.to_string_lossy();
        name.trim_end_matches('\\').into()
    }
}

#[test]
fn a_view_is_inherited_until_a_folder_has_its_own() {
    use platform_win::listing::By;
    let mut views = Views::default();
    let by = |by| View {
        sort: Sort { by, down: true },
        ..Default::default()
    };
    views.set(Path::new(r"C:\Photos"), by(By::Modified));
    views.set(Path::new(r"C:\Photos\Raw"), by(By::Size));
    assert_eq!(views.of(Path::new(r"c:\photos\2026")), by(By::Modified));
    assert_eq!(views.of(Path::new(r"C:\Photos\Raw\May")), by(By::Size));
    assert_eq!(views.of(Path::new(r"C:\Music")), View::default());
    for i in 0..600 {
        views.set(Path::new(&format!(r"C:\many\{i}")), by(By::Kind));
        views.of(Path::new(r"C:\Photos"));
    }
    // The one in use has outlived those nobody looks at.
    assert!(views.each().len() <= KEPT);
    assert_eq!(views.of(Path::new(r"C:\Photos")), by(By::Modified))
}
#[test]
fn a_folder_has_the_name_of_its_place() {
    let shared = Shared {
        pins: vec![Pin {
            home: Home::Downloads,
            path: r"C:\Users\one\Stuff".into(),
        }],
        profile: Some(r"C:\Users\one".into()),
        ..Default::default()
    };
    let name = |p: &str| shared.name_of(Path::new(p));
    assert_eq!(name(r"C:\Users\one\Stuff"), "Downloads");
    assert_eq!(name(r"C:\Users\one"), "Home");
    assert_eq!(name(r"C:\Users"), "Users");
    assert_eq!(name(r"C:\"), "C:");
    assert_eq!(name(r"\\server\share\"), r"\\server\share")
}
