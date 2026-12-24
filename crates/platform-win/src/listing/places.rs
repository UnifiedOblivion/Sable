//! The drives there are and the folders everyone has.
use super::*;
use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{Storage::FileSystem::*, System::Com::CoTaskMemFree, UI::Shell::*},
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
    let used = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| used & 1 << i != 0)
        .map(|i| (b'A' + i) as char)
        .filter(|letter| !kept_out(Path::new(&format!("{letter}:\\"))))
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
/// The letters of drives that Sable leaves alone in everything it does.
pub fn left_alone() -> Vec<char> {
    waits::may();
    let used = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| used & 1 << i != 0)
        .map(|i| (b'A' + i) as char)
        .filter(|letter| kept_out(Path::new(&format!("{letter}:\\"))))
        .collect()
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
    /// Where it is now: a user can move it, and OneDrive often has.
    pub fn path(self) -> Option<PathBuf> {
        waits::may();
        let id = match self {
            Self::Desktop => &FOLDERID_Desktop,
            Self::Downloads => &FOLDERID_Downloads,
            Self::Documents => &FOLDERID_Documents,
            Self::Pictures => &FOLDERID_Pictures,
            Self::Music => &FOLDERID_Music,
            Self::Videos => &FOLDERID_Videos,
            Self::Profile => &FOLDERID_Profile,
        };
        unsafe {
            let name = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()?;
            let path = std::ffi::OsString::from_wide(name.as_wide());
            CoTaskMemFree(Some(name.0.cast()));
            Some(PathBuf::from(path)).filter(|p| !kept_out(p))
        }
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
