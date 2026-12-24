//! What Windows writes down about the Recycle Bin, read and never written.
use crate::{names::*, sys::*};
use std::{
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf},
};
use windows::{
    core::HSTRING,
    Win32::{
        System::Registry::*,
        UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO},
    },
};

/// Whether a path is one item of a bin, and not something inside of it:
/// `<drive>\$Recycle.Bin\<user>\$R…`.
pub fn item(place: &Path) -> bool {
    let parts: Vec<_> = place
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    matches!(&parts[..], [bin, user, item] if bin == "$recycle.bin" && user.starts_with("s-1-") && item.starts_with("$r"))
}
/// Where something in the bin was, from the note Windows keeps beside it.
pub fn came_from(place: &Path) -> Option<PathBuf> {
    if !item(place) {
        return None;
    }
    let mut note = wide(place.file_name()?);
    note[1] = u16::from(b'I');
    let note = std::fs::read(place.with_file_name(std::ffi::OsString::from_wide(&note))).ok()?;
    note_says(&note)
}
/// The name of the note about something with this name in a bin: `$R…` has
/// `$I…`. Nothing for all else that lies there.
pub fn note_of(name: &Name) -> Option<Name> {
    let mut note = name.units().to_vec();
    let is = matches!(note[..], [0x24, 0x52 | 0x72, _, ..]);
    note[1..].iter_mut().take(1).for_each(|u| *u = b'I'.into());
    Name::known(&note).filter(|_| is)
}
/// No note is longer than a path can be.
pub const LONGEST: usize = 1 << 17;
/// A note as Windows writes it.
#[cfg(test)]
pub fn note(from: &Path) -> Vec<u8> {
    let path: Vec<u16> = wide(from.as_os_str()).into_iter().chain([0]).collect();
    let head = [2u64.to_le_bytes(), [0; 8], [0; 8]].concat();
    let text = path.iter().flat_map(|u| u.to_le_bytes());
    let units = (path.len() as u32).to_le_bytes();
    head.into_iter().chain(units).chain(text).collect()
}
/// The note: a version, the size, when, and the path. The first version had
/// room for 260 units, the second says how many there are.
pub fn note_says(note: &[u8]) -> Option<PathBuf> {
    let version = u64::from_le_bytes(note.get(..8)?.try_into().ok()?);
    let text = match version {
        1 => note.get(24..)?,
        2 => {
            let units = u32::from_le_bytes(note.get(24..28)?.try_into().ok()?) as usize;
            note.get(28..28 + units.checked_mul(2)?)?
        }
        _ => return None,
    };
    let units: Vec<u16> = text
        .as_chunks()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let end = units.iter().position(|c| *c == 0).unwrap_or(units.len());
    Some(std::ffi::OsString::from_wide(&units[..end]).into())
}

fn number(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
        .is_ok()
        .then_some(value)
    }
}
/// How much the bin of a drive may still take. `root` is `X:\`, never empty:
/// an empty one would ask every drive.
pub fn room(root: &Path, volume: &Volume) -> BinRoom {
    let none = BinRoom { on: false, free: 0 };
    if !volume.bin || root.as_os_str().len() != 3 {
        return none;
    }
    let policy = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    if number(policy, "NoRecycleFiles").is_some_and(|n| n != 0) {
        return none;
    }
    let guid = windows::core::GUID::from_u128(volume.id.guid);
    let key = format!(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{{{guid:?}}}"
    );
    if number(&key, "NukeOnDelete").is_some_and(|n| n != 0) {
        return none;
    }
    // Windows writes the size down when it first makes the bin. Before that
    // nobody knows it, and what is not known is not promised.
    let Some(most) = number(&key, "MaxCapacity") else {
        return none;
    };
    let _own = crate::shell::apartment();
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    if unsafe { SHQueryRecycleBinW(&HSTRING::from(root.as_os_str()), &mut info) }.is_err() {
        return none;
    }
    BinRoom {
        on: true,
        free: (u64::from(most) << 20).saturating_sub(info.i64Size.max(0) as u64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_item_of_a_bin_is_one() {
        let user = "S-1-5-21-1-2-3-1001";
        let at = |s: &str| PathBuf::from(format!(r"\\?\Volume{{0}}\{s}"));
        assert!(item(&at(&format!(r"$Recycle.Bin\{user}\$RABC.txt"))));
        assert!(item(&at(&format!(r"$RECYCLE.BIN\{user}\$RABC"))));
        for no in [
            format!(r"$Recycle.Bin\{user}\$IABC.txt"),
            format!(r"$Recycle.Bin\{user}\$RABC\inner"),
            format!(r"x\$Recycle.Bin\{user}\$RABC"),
            format!(r"$Recycle.Bin\{user}"),
            r"a\b\$RABC".into(),
        ] {
            assert!(!item(&at(&no)), "{no}");
        }
    }
    #[test]
    fn the_note_is_read_in_both_versions() {
        let text: Vec<u8> = "C:\\a\\é.txt\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let head = |v: u64| [v.to_le_bytes(), [0; 8], [0; 8]].concat();
        let mut one = [head(1), text.clone()].concat();
        one.resize(544, 0);
        let two = [head(2), 11u32.to_le_bytes().to_vec(), text].concat();
        assert_eq!(note_says(&one), Some(r"C:\a\é.txt".into()));
        assert_eq!(note_says(&two), Some(r"C:\a\é.txt".into()));
        assert_eq!(note_says(&two[..40]), None);
        assert_eq!(note_says(&head(3)), None);
        assert_eq!(note_says(b""), None);
        assert_eq!(note(Path::new(r"C:\a\é.txt")), two);
    }
    #[test]
    fn what_lies_in_a_bin_has_a_note() {
        let note = |s: &str| note_of(&Name::text(s).unwrap()).map(|n| n.to_string());
        assert_eq!(note("$RABC123.txt").as_deref(), Some("$IABC123.txt"));
        assert_eq!(note("$RABC123").as_deref(), Some("$IABC123"));
        for no in ["$IABC123.txt", "desktop.ini", "$R", "R", "$", "x$RABC"] {
            assert_eq!(note(no), None, "{no}")
        }
    }
}
