//! What all windows know together: how each folder is looked at, the types
//! of files met so far, the pinned folders, the drives and what was used last.
use crate::{words, Choices, Columns, Shape};
use platform_win::listing::{By, Called, Drive, DriveKind, Home, Kind, Place, Sort, Used};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// How a folder is looked at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub sort: Sort,
    pub columns: Columns,
    pub shape: Shape,
}
impl View {
    /// The bin, until it has a view of its own: what went last is on top.
    pub fn bin() -> Self {
        Self {
            sort: Sort {
                by: By::Modified,
                down: true,
                group: None,
            },
            columns: Columns::bin(),
            shape: Shape::Details,
        }
    }
}
/// The folders that are looked at in a way of their own.
#[derive(Default)]
pub struct Views {
    all: HashMap<String, (View, u64)>,
    used: u64,
    /// How all others are looked at.
    plain: View,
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
        match Place::of(path) {
            Some(Place::Bin) => View::bin(),
            _ => self.plain.clone(),
        }
    }
    /// Whether a folder is looked at as all are that nobody has changed.
    pub(crate) fn is_plain(&self, path: &Path) -> bool {
        let mut above = path.ancestors();
        Place::of(path).is_none() && !above.any(|a| self.all.contains_key(&key(a)))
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
    /// What it is for, where Windows gives everyone one.
    pub home: Option<Home>,
    pub path: PathBuf,
}
/// Types by their ending and the size of their icon in pixels.
#[derive(Default)]
pub struct Known(HashMap<u32, HashMap<Box<str>, Kind>>);
impl Known {
    pub fn of(&self, ending: &str, px: u32) -> Option<&Kind> {
        self.0.get(&px)?.get(ending)
    }
    /// What a type is called, whatever size its icon was wanted in.
    pub fn words(&self, ending: &str) -> Option<&str> {
        let mut all = self.0.values();
        all.find_map(|k| k.get(ending)).map(|k| &*k.words)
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
    /// Types that nobody on this PC makes pictures of.
    pub bare: HashSet<Box<str>>,
    pub pins: Vec<Pin>,
    /// What Windows calls its own folders and places, once it was asked.
    pub called: Called,
    pub profile: Option<PathBuf>,
    pub drives: Vec<Drive>,
    /// Drives that Windows is asked to let go at this moment.
    pub ejecting: Vec<PathBuf>,
    /// The folders and files used last. None where Windows is told to keep
    /// no list of them.
    pub used: Vec<Used>,
    /// Files that were cut and are not pasted yet.
    pub cut: crate::Cut,
    /// What the user has chosen for all windows. Changed by
    /// [`Shared::choose`].
    pub choices: Choices,
    /// Filters explicitly assigned to Alt+1 through Alt+9 in Settings.
    pub saved_filters: Vec<String>,
    /// The day is written before the month, and hours run to 24.
    pub day_first: bool,
    pub whole_day: bool,
}
impl Shared {
    /// From here on this holds in all windows, once each has been told by
    /// [`crate::Files::take_choices`].
    pub fn choose(&mut self, choices: Choices) {
        self.choices = choices;
        self.views.plain = View {
            shape: choices.shape,
            sort: Sort {
                group: choices.group,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    /// Whether what lies there is on another PC.
    pub fn is_far(&self, path: &Path) -> bool {
        use std::path::{Component, Prefix};
        let Some(Component::Prefix(at)) = path.components().next() else {
            return false;
        };
        match at.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => self.drives.iter().any(|d| {
                d.kind == DriveKind::Network && d.letter.eq_ignore_ascii_case(&(letter as char))
            }),
            _ => false,
        }
    }
    /// How many folders there may be gone through at once. A server and what
    /// can be pulled out get one hand, and so does a drive nobody knows yet.
    pub fn hands(&self, path: &Path) -> usize {
        let on = |d: &&Drive| path.starts_with(&d.root);
        match self.drives.iter().find(on) {
            Some(d) if d.kind == DriveKind::Fixed && !d.comes_out => 4,
            _ => 1,
        }
    }
    /// Files there are looked into without being asked.
    pub fn may_look(&self, path: &Path) -> bool {
        self.choices.network || !self.is_far(path)
    }
    /// What a folder is called: its own name, or that of the place it is.
    pub fn name_of(&self, path: &Path) -> String {
        let mut pins = self.pins.iter().filter(|p| p.path == path);
        if let Some(home) = pins.find_map(|p| p.home) {
            let name = self.called.home(home);
            return name.unwrap_or(words::home(home)).into();
        }
        if let Some(place) = Place::of(path) {
            return self.place(place).into();
        }
        match path.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => self.drive_name(path),
        }
    }
    /// A place that is no folder.
    pub fn place(&self, place: Place) -> &str {
        self.called.place(place).unwrap_or(words::place(place))
    }
    /// The place somebody writes by its name, as Windows has it here or as
    /// Sable does.
    pub fn place_called(&self, text: &str) -> Option<Place> {
        let text = text.trim().to_lowercase();
        let named = |p: &Place| {
            let names = [self.place(*p), words::place(*p)];
            names.iter().any(|n| n.to_lowercase() == text)
        };
        Place::ALL.into_iter().find(named)
    }
    /// The pinned folder or the drive that stands at the side by this name. One
    /// that Windows gives everyone is known by Sable's own word as well.
    pub fn folder_called(&self, text: &str) -> Option<PathBuf> {
        let text = text.trim().to_lowercase();
        let is = |name: &str| name.to_lowercase() == text;
        let pinned = |p: &&Pin| {
            let own = p.home.map(words::home);
            is(&self.name_of(&p.path)) || own.is_some_and(is)
        };
        let drive = |d: &&Drive| is(&words::drive(&d.label, d.letter));
        let pin = self.pins.iter().find(pinned).map(|p| p.path.clone());
        pin.or_else(|| self.drives.iter().find(drive).map(|d| d.root.clone()))
    }
    /// What Windows itself goes by for a folder it gives everyone, for the case
    /// that nobody has pinned it, and what starts its Control Panel. That one is
    /// known by its English name alone.
    pub fn own_name(&self, text: &str) -> Option<&'static str> {
        let text = text.trim().to_lowercase();
        if text == "control panel" {
            return Some("control");
        }
        let is = |home: &Home| {
            let names = [self.called.home(*home), Some(words::home(*home))];
            names.iter().flatten().any(|n| n.to_lowercase() == text)
        };
        Some(match Home::PINNED.into_iter().find(is)? {
            Home::Desktop => "shell:Desktop",
            Home::Downloads => "shell:Downloads",
            Home::Documents => "shell:Personal",
            Home::Pictures => "shell:My Pictures",
            Home::Music => "shell:My Music",
            Home::Videos => "shell:My Video",
            Home::Profile => return None,
        })
    }
    /// The type of a folder, in the words Windows has for the other types.
    pub fn folder(&self) -> &str {
        self.called.folder().unwrap_or(words::FOLDER)
    }
    fn drive_name(&self, root: &Path) -> String {
        if let Some(d) = self.drives.iter().find(|d| d.root == root) {
            return words::drive(&d.label, d.letter);
        }
        let name = root.to_string_lossy();
        name.trim_end_matches('\\').into()
    }
    /// Where programs are started and names begin that are typed in a place:
    /// no folder lies in one, so there it is the user's own.
    pub fn base(&self, here: &Path) -> PathBuf {
        let own = Place::of(here).and(self.profile.as_deref());
        own.unwrap_or(here).into()
    }
}
/// The top folder of a drive with a letter: This PC lies above it.
pub fn is_root(path: &Path) -> bool {
    path.parent().is_none() && path.as_os_str().len() == 3
}

#[test]
fn a_view_is_inherited_until_a_folder_has_its_own() {
    use platform_win::listing::By;
    let mut views = Views::default();
    let by = |by| View {
        sort: Sort {
            by,
            down: true,
            group: None,
        },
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
fn a_folder_nobody_changed_looks_as_is_chosen_for_all() {
    let mut shared = Shared::default();
    let own = View {
        shape: Shape::Icons(256),
        ..Default::default()
    };
    shared.views.set(Path::new(r"C:\Photos"), own.clone());
    shared.choose(Choices {
        shape: Shape::Icons(96),
        group: Some(By::Kind),
        ..Default::default()
    });
    let mut looks = |p: &str| {
        let view = shared.views.of(Path::new(p));
        (view.shape, view.sort.group)
    };
    let chosen = (Shape::Icons(96), Some(By::Kind));
    assert_eq!(looks(r"C:\Music"), chosen);
    assert_eq!(looks(r"C:\Photos\May"), (own.shape, None));
    // The bin has an order of its own.
    assert_eq!(shared.views.of(&Place::Bin.path()), View::bin());
    assert!(shared.views.is_plain(Path::new(r"C:\Music")));
    assert!(!shared.views.is_plain(Path::new(r"C:\Photos\May")));
    assert!(!shared.views.is_plain(&Place::Bin.path()))
}
#[test]
fn what_lies_on_another_pc_is_known_by_its_path() {
    let drive = |letter: char, kind| Drive {
        root: format!("{letter}:\\").into(),
        letter,
        label: String::new(),
        kind,
        room: None,
        comes_out: false,
    };
    let mut shared = Shared {
        drives: vec![drive('C', DriveKind::Fixed), drive('N', DriveKind::Network)],
        ..Default::default()
    };
    for (path, far) in [
        (r"C:\a", false),
        (r"n:\a", true),
        (r"\\server\share\a", true),
        (r"\\?\UNC\server\share\a", true),
        ("shell:Home", false),
        ("", false),
    ] {
        assert_eq!(shared.is_far(Path::new(path)), far, "{path}");
        assert!(shared.may_look(Path::new(path)))
    }
    let hands = [r"C:\a", r"N:\a", r"\\server\share\a", r"E:\a"];
    let hands = hands.map(|path| shared.hands(Path::new(path)));
    assert_eq!(hands, [4, 1, 1, 1]);
    shared.drives[0].comes_out = true;
    assert_eq!(shared.hands(Path::new(r"C:\a")), 1);
    shared.choices.network = false;
    assert!(shared.may_look(Path::new(r"C:\a")));
    assert!(!shared.may_look(Path::new(r"\\server\share\a")))
}
#[test]
fn a_folder_has_the_name_of_its_place() {
    let shared = Shared {
        pins: vec![
            Pin {
                home: Some(Home::Downloads),
                path: r"C:\Users\one\Stuff".into(),
            },
            Pin {
                home: None,
                path: r"C:\Work".into(),
            },
        ],
        profile: Some(r"C:\Users\one".into()),
        ..Default::default()
    };
    let name = |p: &str| shared.name_of(Path::new(p));
    assert_eq!(name(r"C:\Users\one\Stuff"), "Downloads");
    assert_eq!(name(r"C:\Work"), "Work");
    assert_eq!(name(r"C:\Users\one"), "one");
    for place in Place::ALL {
        assert_eq!(shared.name_of(&place.path()), words::place(place));
        assert_eq!(shared.base(&place.path()), Path::new(r"C:\Users\one"));
        assert!(!is_root(&place.path()))
    }
    let german = Shared {
        called: Called::sample(
            &[(Home::Downloads, "Meine Downloads")],
            "Dieser PC",
            "Papierkorb",
            "Dateiordner",
        ),
        pins: shared.pins.clone(),
        ..Default::default()
    };
    let name = |p: &str| german.name_of(Path::new(p));
    assert_eq!(name(r"C:\Users\one\Stuff"), "Meine Downloads");
    assert_eq!(german.name_of(&Place::Pc.path()), "Dieser PC");
    assert_eq!(german.folder(), "Dateiordner");
    // It is found by either name.
    for typed in ["papierkorb ", "Recycle Bin"] {
        assert_eq!(german.place_called(typed), Some(Place::Bin))
    }
    assert_eq!(german.place_called("dieser"), None);
    let name = |p: &str| shared.name_of(Path::new(p));
    assert!(is_root(Path::new(r"C:\")) && !is_root(Path::new(r"\\a\b\")));
    assert_eq!(name(r"C:\Users"), "Users");
    assert_eq!(name(r"C:\"), "C:");
    assert_eq!(name(r"\\server\share\"), r"\\server\share")
}
