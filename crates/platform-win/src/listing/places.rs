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
    /// The name the user gave it, or none.
    pub label: String,
    pub kind: DriveKind,
    /// Bytes free and bytes in all. None while it has not answered.
    pub room: Option<(u64, u64)>,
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
            })
        })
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
        }
        self.room = room(&self.root);
        self
    }
}
/// Bytes this user may still write where a folder is, and bytes in all.
pub fn room(folder: &Path) -> Option<(u64, u64)> {
    waits::may();
    if kept_out(folder) {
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
    assert!(free > 0 && whole > free);
    assert_eq!(room(Path::new(r"D:\")), None);
    assert!(Home::Profile.path().unwrap().is_absolute());
    assert!(Home::Downloads.path().is_some())
}
