//! What Windows says of the drive that a path is on.
use super::*;
use windows::Win32::{
    Storage::FileSystem::*,
    System::{Ioctl::*, IO::DeviceIoControl},
};

/// The letter of the drive a path is on, or nothing for a share.
fn letter(path: &Path) -> Option<char> {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            Some(char::from(letter).to_ascii_uppercase())
        }
        _ => None,
    }
}
fn root(letter: char) -> HSTRING {
    format!(r"{letter}:\").into()
}
const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;
const DISC: u32 = 5;
const MEMORY: u32 = 6;
/// Whether a path is on a drive of this PC, one that answers soon. Not one of
/// the network's, nor one that is not there.
pub fn is_near(path: &Path) -> bool {
    letter(path).is_some_and(|letter| {
        let kind = unsafe { GetDriveTypeW(&root(letter)) };
        [REMOVABLE, FIXED, DISC, MEMORY].contains(&kind)
    })
}
/// Whether a path is on a drive that wants its password first. Windows asks
/// for that when Explorer opens it.
pub fn is_locked(path: &Path) -> bool {
    const LOCKED: i32 = 0x8031_0000_u32 as i32; // FVE_E_LOCKED_VOLUME
    letter(path).is_some_and(|letter| {
        let asked = unsafe { GetVolumeInformationW(&root(letter), None, None, None, None, None) };
        asked.is_err_and(|e| e.code().0 == LOCKED)
    })
}
/// Whether a path is on a drive that is there each time this PC starts. A
/// program anywhere else can be gone while every folder still asks for it.
pub fn is_built_in(path: &Path) -> bool {
    let Some(at) = letter(path) else {
        return false;
    };
    let fixed = unsafe { GetDriveTypeW(&root(at)) } == FIXED && !is_stand_in(at);
    let windows = letter(&windows_folder()) == Some(at);
    fixed && (windows || hangs_on(at).is_some_and(|(bus, removable)| !removable && stays(bus)))
}
/// A letter for a folder, as `subst` makes one. It goes with the session.
fn is_stand_in(letter: char) -> bool {
    let name = HSTRING::from(format!("{letter}:"));
    let mut target = [0u16; 600];
    let len = unsafe { QueryDosDeviceW(&name, Some(&mut target)) } as usize;
    String::from_utf16_lossy(&target[..len.min(target.len())]).starts_with(r"\??\")
}
/// A stick or a case on a cable says that it is fixed, and so does a file
/// that was mounted as a drive.
fn stays(bus: STORAGE_BUS_TYPE) -> bool {
    let come_and_go = [
        BusTypeUnknown,
        BusTypeUsb,
        BusType1394,
        BusTypeSd,
        BusTypeiScsi,
        BusTypeVirtual,
        BusTypeFileBackedVirtual,
    ];
    !come_and_go.contains(&bus)
}
/// What the disk behind a letter hangs on, and whether it can be taken out.
fn hangs_on(letter: char) -> Option<(STORAGE_BUS_TYPE, bool)> {
    let name = HSTRING::from(format!(r"\\.\{letter}:"));
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    let ask = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    // Names of the maker follow the part that is read here.
    let mut told = [0u64; 128];
    unsafe {
        // No right to read or write anything on it is asked for.
        let none = FILE_FLAGS_AND_ATTRIBUTES(0);
        let disk = Process(CreateFileW(&name, 0, share, None, OPEN_EXISTING, none, None).ok()?);
        let mut len = 0;
        DeviceIoControl(
            disk.0,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const ask).cast()),
            size_of_val(&ask) as u32,
            Some(told.as_mut_ptr().cast()),
            size_of_val(&told) as u32,
            Some(&mut len),
            None,
        )
        .ok()?;
        let whole =
            len as usize >= std::mem::offset_of!(STORAGE_DEVICE_DESCRIPTOR, RawPropertiesLength);
        let device = &*told.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>();
        whole.then_some((device.BusType, device.RemovableMedia))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_drive_of_this_pc_is_near() {
        let temp = std::env::temp_dir();
        assert!(is_near(&temp) && !is_locked(&temp));
        assert!(is_near(&Path::new(r"\\?\").join(&temp)));
        for far in [r"\\nas\films", r"\\?\UNC\nas\films", r"plans", r"\plans"] {
            let far = Path::new(far);
            assert!(!is_near(far) && !is_locked(far) && !is_built_in(far));
        }
    }
    #[test]
    fn the_drive_windows_is_on_stays() {
        assert!(is_built_in(&windows_folder()));
        let at = letter(&windows_folder()).unwrap();
        assert!(!is_stand_in(at));
        // It answers without an administrator's rights.
        assert!(hangs_on(at).is_some());
        for bus in [
            BusTypeNvme,
            BusTypeSata,
            BusTypeRAID,
            BusTypeMmc,
            BusTypeSpaces,
        ] {
            assert!(stays(bus));
        }
        for bus in [
            BusTypeUsb,
            BusTypeSd,
            BusTypeFileBackedVirtual,
            BusTypeUnknown,
        ] {
            assert!(!stays(bus));
        }
    }
    /// A letter that this test makes and takes away again.
    #[test]
    #[ignore = "This PC has one more drive letter for a moment"]
    fn a_letter_for_a_folder_does_not_stay() {
        let taken = unsafe { GetLogicalDrives() };
        // From the end, where a person's own drives are not.
        let free = ('E'..='Z')
            .rev()
            .find(|c| taken & 1 << (*c as u32 - 65) == 0);
        let letter = free.unwrap();
        let (name, folder) = (
            HSTRING::from(format!("{letter}:")),
            HSTRING::from(std::env::temp_dir().as_path()),
        );
        let remove = DDD_REMOVE_DEFINITION | DDD_EXACT_MATCH_ON_REMOVE;
        unsafe { DefineDosDeviceW(DDD_NO_BROADCAST_SYSTEM, &name, &folder).unwrap() };
        let path = PathBuf::from(format!(r"{letter}:\sable.exe"));
        let (near, stand_in, stays) = (is_near(&path), is_stand_in(letter), is_built_in(&path));
        unsafe { DefineDosDeviceW(remove | DDD_NO_BROADCAST_SYSTEM, &name, &folder).unwrap() };
        assert!(near && stand_in && !stays);
        assert!(!is_near(&path));
    }
}
