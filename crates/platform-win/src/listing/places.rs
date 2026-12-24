//! The drives there are and the folders everyone has.
use super::*;
use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::E_FAIL,
        Storage::FileSystem::*,
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::*,
    },
};

/// Somewhere to be that is no folder on a drive. It goes by a path all the
/// same, as the shell's own names do, so whatever remembers where a person
/// was remembers these too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The pinned folders, what was used last, and the drives.
    Home,
    /// The drives.
    Pc,
    Bin,
}
impl Place {
    pub const ALL: [Self; 3] = [Self::Home, Self::Pc, Self::Bin];
    fn name(self) -> &'static str {
        match self {
            Self::Home => "shell:Home",
            Self::Pc => "shell:MyComputerFolder",
            Self::Bin => "shell:RecycleBinFolder",
        }
    }
    pub fn path(self) -> PathBuf {
        self.name().into()
    }
    pub fn of(path: &Path) -> Option<Self> {
        let text = path.as_os_str().to_str()?;
        let is = |p: &Self| p.name().eq_ignore_ascii_case(text);
        Self::ALL.into_iter().find(is)
    }
    /// The one that somebody types by a name of the shell's.
    pub(super) fn typed(text: &str) -> Option<Self> {
        const CLASSES: [(&str, Place); 4] = [
            ("{20D04FE0-3AEA-1069-A2D8-08002B30309D}", Place::Pc),
            ("{645FF040-5081-101B-9F08-00AA002F954E}", Place::Bin),
            ("{F874310E-B6B7-47DC-BC84-B9E6B38F5903}", Place::Home),
            ("{679F85CB-0220-4080-B29B-5540CC05AAB6}", Place::Home),
        ];
        let class = text.trim_end_matches('\\').rsplit("::").next()?;
        let mut classes = CLASSES.into_iter();
        Self::of(Path::new(text)).or_else(|| {
            let same = classes.find(|c| c.0.eq_ignore_ascii_case(class));
            same.map(|c| c.1)
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Disc,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub root: PathBuf,
    pub letter: char,
    /// The name the user gave it, or what Windows calls such a drive. None
    /// while it has not answered.
    pub label: String,
    pub kind: DriveKind,
    /// Bytes free and bytes in all. None while it has not answered.
    pub room: Option<(u64, u64)>,
    /// A person takes it out: a stick, a card, a disc, a disk on a cable.
    pub comes_out: bool,
}
/// The drives by letter, without asking any of them. A dead one costs no
/// more than a good one.
pub fn drives() -> Vec<Drive> {
    waits::may();
    // One that has just come may be one of those that are left alone.
    crate::apart::look_again();
    let used = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| used & 1 << i != 0)
        .map(|i| (b'A' + i) as char)
        .filter(|letter| !crate::apart::is(*letter))
        .filter_map(|letter| {
            let root = format!("{letter}:\\");
            let kind = match unsafe { GetDriveTypeW(&HSTRING::from(&root)) } {
                2 => DriveKind::Removable,
                // A drive kept in memory is as steady as a fixed one.
                3 | 6 => DriveKind::Fixed,
                4 => DriveKind::Network,
                5 => DriveKind::Disc,
                _ => return None,
            };
            Some(Drive {
                root: root.into(),
                letter,
                label: String::new(),
                kind,
                room: None,
                comes_out: matches!(kind, DriveKind::Removable | DriveKind::Disc),
            })
        })
        .collect()
}
/// Whether what lies there is on another PC. Windows says what a letter stands
/// for, and nobody asks the drive.
pub fn is_far(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(at)) = path.components().next() else {
        return false;
    };
    match at.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let root = HSTRING::from(format!("{}:\\", letter as char));
            !kept_out(path) && unsafe { GetDriveTypeW(&root) } == 4
        }
        _ => false,
    }
}
impl Drive {
    /// Ask the drive for its name and its room. This may take as long as a
    /// dead server does, so each drive is asked on a thread of its own.
    pub fn ask(mut self) -> Self {
        waits::may();
        if kept_out(&self.root) {
            return self;
        }
        let root = HSTRING::from(self.root.as_path());
        let mut name = [0u16; 64];
        unsafe {
            if GetVolumeInformationW(&root, Some(&mut name), None, None, None, None).is_ok() {
                let len = name.iter().position(|u| *u == 0).unwrap_or(0);
                self.label = String::from_utf16_lossy(&name[..len])
            }
            // One without a name goes by its type, in the words and in the
            // language of Windows: Local Disk.
            if self.label.trim().is_empty() {
                let mut info = SHFILEINFOW::default();
                let size = size_of::<SHFILEINFOW>() as u32;
                SHGetFileInfoW(
                    &root,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    Some(&mut info),
                    size,
                    SHGFI_TYPENAME,
                );
                let len = info.szTypeName.iter().position(|u| *u == 0).unwrap_or(0);
                self.label = String::from_utf16_lossy(&info.szTypeName[..len])
            }
        }
        self.room = room(&self.root);
        if self.kind == DriveKind::Fixed {
            self.comes_out = super::eject::comes_out(&self.root)
        }
        self
    }
}
/// Bytes this user may still write where a folder is, and bytes in all.
pub fn room(folder: &Path) -> Option<(u64, u64)> {
    waits::may();
    if kept_out(folder) || Place::of(folder).is_some() {
        return None;
    }
    let name = verbatim(folder);
    let (mut free, mut all) = (0, 0);
    unsafe {
        GetDiskFreeSpaceExW(PCWSTR(name.as_ptr()), Some(&mut free), Some(&mut all), None).ok()?
    }
    Some((free, all))
}
/// A folder Windows gives every user, and what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Home {
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
    Profile,
}
impl Home {
    pub const PINNED: [Self; 6] = [
        Self::Desktop,
        Self::Downloads,
        Self::Documents,
        Self::Pictures,
        Self::Music,
        Self::Videos,
    ];
    fn id(self) -> &'static GUID {
        match self {
            Self::Desktop => &FOLDERID_Desktop,
            Self::Downloads => &FOLDERID_Downloads,
            Self::Documents => &FOLDERID_Documents,
            Self::Pictures => &FOLDERID_Pictures,
            Self::Music => &FOLDERID_Music,
            Self::Videos => &FOLDERID_Videos,
            Self::Profile => &FOLDERID_Profile,
        }
    }
    /// Where it is now: a user can move it, and OneDrive often has.
    pub fn path(self) -> Option<PathBuf> {
        waits::may();
        unsafe {
            let name = SHGetKnownFolderPath(self.id(), KF_FLAG_DONT_VERIFY, None).ok()?;
            let path = std::ffi::OsString::from_wide(name.as_wide());
            CoTaskMemFree(Some(name.0.cast()));
            Some(PathBuf::from(path)).filter(|p| !kept_out(p))
        }
    }
}
/// What Windows calls its own folders and places, in its language: Dokumente,
/// Dieser PC, Papierkorb. What it does not say is empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Called {
    homes: Vec<(Home, String)>,
    pc: String,
    bin: String,
    /// The type of a folder.
    folder: String,
}
impl Called {
    /// Ask Windows. The folders themselves are not opened: one may lie on a
    /// server that sleeps.
    pub fn ask() -> Self {
        waits::may();
        let place = |id: &GUID| unsafe {
            let item: IShellItem = SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None).ok()?;
            Some(taken(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?))
        };
        let homes = Home::PINNED.into_iter();
        Self {
            homes: homes.filter_map(|h| Some((h, named(h.id())?))).collect(),
            pc: place(&FOLDERID_ComputerFolder).unwrap_or_default(),
            bin: place(&FOLDERID_RecycleBinFolder).unwrap_or_default(),
            folder: folder_type(),
        }
    }
    /// The same made by hand, for tests and pictures.
    pub fn sample(homes: &[(Home, &str)], pc: &str, bin: &str, folder: &str) -> Self {
        Self {
            homes: homes.iter().map(|h| (h.0, h.1.into())).collect(),
            pc: pc.into(),
            bin: bin.into(),
            folder: folder.into(),
        }
    }
    pub fn home(&self, home: Home) -> Option<&str> {
        let mut all = self.homes.iter();
        all.find(|h| h.0 == home).map(|h| &*h.1)
    }
    /// The start page is Sable's own, and so is its name.
    pub fn place(&self, place: Place) -> Option<&str> {
        let name = match place {
            Place::Home => return None,
            Place::Pc => &self.pc,
            Place::Bin => &self.bin,
        };
        Some(&**name).filter(|n| !n.is_empty())
    }
    pub fn folder(&self) -> Option<&str> {
        Some(&*self.folder).filter(|n| !n.is_empty())
    }
}
fn taken(text: PWSTR) -> String {
    unsafe {
        let own = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        own
    }
}
/// The name Windows has for a folder it gives everyone, out of the list of
/// them and not out of the folder.
fn named(id: &GUID) -> Option<String> {
    unsafe {
        let all: IKnownFolderManager =
            CoCreateInstance(&KnownFolderManager, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut is = KNOWNFOLDER_DEFINITION::default();
        all.GetFolder(id).ok()?.GetFolderDefinition(&mut is).ok()?;
        let mut out = [0u16; 260];
        let read = match is.pszLocalizedName {
            name if name.is_null() => Err(E_FAIL.into()),
            name => SHLoadIndirectString(name, &mut out, None),
        };
        // All of it is handed over, whether it is wanted or not.
        for text in [
            is.pszName,
            is.pszDescription,
            is.pszRelativePath,
            is.pszParsingName,
            is.pszTooltip,
            is.pszLocalizedName,
            is.pszIcon,
            is.pszSecurity,
        ] {
            CoTaskMemFree(Some(text.0.cast()))
        }
        read.ok()?;
        let len = out.iter().position(|u| *u == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&out[..len])).filter(|n| !n.is_empty())
    }
}
fn folder_type() -> String {
    let mut info = SHFILEINFOW::default();
    unsafe {
        SHGetFileInfoW(
            w!("folder"),
            FILE_ATTRIBUTE_DIRECTORY,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_USEFILEATTRIBUTES | SHGFI_TYPENAME,
        );
    }
    let len = info.szTypeName.iter().position(|u| *u == 0).unwrap_or(0);
    String::from_utf16_lossy(&info.szTypeName[..len])
}

/// Whatever the language of this PC is, the names are those that Explorer
/// writes, and the folders were not opened for them.
#[test]
fn its_own_folders_are_called_as_windows_calls_them() {
    use windows::Win32::System::Com::*;
    std::thread::spawn(|| unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        let from = std::time::Instant::now();
        let called = Called::ask();
        println!("{:?}: {called:?}", from.elapsed());
        let item: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).unwrap();
        let shown = taken(item.GetDisplayName(SIGDN_NORMALDISPLAY).unwrap());
        assert_eq!(called.home(Home::Desktop), Some(&*shown));
        let mut homes = Home::PINNED.into_iter();
        assert!(homes.all(|h| called.home(h).is_some_and(|n| !n.starts_with('@'))));
        assert!(called.place(Place::Pc).is_some() && called.place(Place::Bin).is_some());
        assert_eq!(called.place(Place::Home), None);
        assert_eq!(called.folder(), Some(&*kind(ANY_FOLDER, 16).words));
        assert_eq!(Called::default().folder(), None)
    })
    .join()
    .unwrap()
}
#[test]
fn a_share_is_far_and_a_drive_of_this_pc_is_not() {
    for (path, far) in [
        (r"\\server\share", true),
        (r"\\server\share\a\b.txt", true),
        (r"\\?\UNC\server\share\a", true),
        (r"C:\", false),
        (r"\\?\C:\a", false),
        (r"D:\a", false),
        ("shell:::{645ff040-5081-101b-9f08-00aa002f954e}", false),
        ("", false),
    ] {
        assert_eq!(is_far(Path::new(path)), far, "{path}")
    }
}
#[test]
fn places_are_found_and_drive_d_is_not_asked() {
    let all = drives();
    assert!(all.iter().any(|d| d.kind == DriveKind::Fixed));
    assert!(all.iter().all(|d| d.letter != 'D'));
    let system = all.into_iter().find(|d| d.letter == 'C').unwrap().ask();
    let (free, whole) = system.room.unwrap();
    assert!(!system.label.contains('\0'));
    assert!(free > 0 && whole > free);
    assert_eq!(room(Path::new(r"D:\")), None);
    assert!(Home::Profile.path().unwrap().is_absolute());
    assert!(Home::Downloads.path().is_some());
    assert!(!system.comes_out);
    for place in Place::ALL {
        assert_eq!(Place::of(&place.path()), Some(place));
        assert_eq!(room(&place.path()), None)
    }
    let bin = "shell:::{645ff040-5081-101b-9f08-00aa002f954e}";
    assert_eq!(Place::typed(bin), Some(Place::Bin));
    assert_eq!(Place::typed("shell:downloads"), None);
    assert_eq!(Place::of(Path::new(r"C:\shell")), None)
}
