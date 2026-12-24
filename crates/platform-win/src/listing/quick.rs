//! What Windows remembers of this user: the folders they pinned, and those
//! and the files they used last. The shell keeps it, and says nothing where
//! the user has turned that off in Windows' settings.
use super::*;
use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, GUID, HSTRING},
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::FileSystem::GetLogicalDrives,
        System::{
            Com::{StructuredStorage::PropVariantToFileTime, *},
            SystemServices::SFGAO_FOLDER,
            Variant::PSTF_UTC,
        },
        UI::Shell::{
            PropertiesSystem::{IPropertyStore, GPS_FASTPROPERTIESONLY},
            *,
        },
    },
};

/// Something that was used a while ago.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Used {
    pub path: PathBuf,
    pub folder: bool,
    /// When, as Windows counts. Nought where it does not say.
    pub time: i64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quick {
    /// In the order the user gave them.
    pub pins: Vec<PathBuf>,
    /// The last one used first.
    pub used: Vec<Used>,
}
/// Quick access: the pinned folders, the frequent ones and the last files.
const QUICK: &str = "shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}";
/// System.Home.IsPinned.
const PINNED: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x30c8eef4_a832_41e2_ab32_e3c3ca28fd29),
    pid: 2,
};
/// System.Home.ItemPropertyMRUTime does not exist, so this is what the page
/// itself shows: System.DateAccessed.
const ACCESSED: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac),
    pid: 16,
};

/// What is pinned and what was used last. The shell is slow with the first
/// question of a process, and asks no drive but the ones that are there.
pub fn quick() -> Option<Quick> {
    waits::may();
    let _apartment = Apartment::enter();
    let drives = unsafe { GetLogicalDrives() };
    // A drive that was pulled out would only be asked in vain, and one that is
    // left alone is never asked at all.
    let there = |path: &Path| {
        let letter = path.to_string_lossy().bytes().next().unwrap_or(0);
        let drive = letter.to_ascii_uppercase().wrapping_sub(b'A');
        !kept_out(path) && drive < 26 && drives & 1 << drive != 0
    };
    unsafe {
        let page: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(QUICK), None).ok()?;
        let all: IEnumShellItems = page.BindToHandler(None, &BHID_EnumItems).ok()?;
        let mut quick = Quick::default();
        loop {
            let mut item = [None];
            if all.Next(&mut item, None).is_err() {
                break;
            }
            let [Some(item)] = item else { break };
            // Whatever has no path, or lies on a server, is left to the shell.
            let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else {
                continue;
            };
            let path = PathBuf::from(std::ffi::OsString::from_wide(name.as_wide()));
            CoTaskMemFree(Some(name.0.cast()));
            if !there(&path) {
                continue;
            }
            let folder = item
                .GetAttributes(SFGAO_FOLDER)
                .is_ok_and(|a| a.contains(SFGAO_FOLDER))
                // An archive is a folder to the shell, and a file here.
                && path.extension().is_none_or(|e| !is_archive(e));
            let more = item.cast::<IShellItem2>().ok();
            let is = |i: &IShellItem2| i.GetBool(&PINNED).is_ok_and(|b| b.as_bool());
            if folder && more.as_ref().is_some_and(is) {
                quick.pins.push(path);
                continue;
            }
            // A file is asked only for what the shell knows by itself. For
            // the rest it would load whoever reads files of that type, and
            // no code of other makers may run here.
            let known = |i: IShellItem2| i.GetPropertyStore(GPS_FASTPROPERTIESONLY).ok();
            let time = more.and_then(known).and_then(|store: IPropertyStore| {
                let value = store.GetValue(&ACCESSED).ok()?;
                PropVariantToFileTime(&value, PSTF_UTC).ok()
            });
            quick.used.push(Used {
                path,
                folder,
                time: time.map_or(0, |t| {
                    known_time(((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64)
                }),
            })
        }
        Some(quick)
    }
}
fn is_archive(ending: &std::ffi::OsStr) -> bool {
    let known = ["zip", "7z", "rar", "tar", "gz", "cab", "iso"];
    known.iter().any(|k| ending.eq_ignore_ascii_case(k))
}

/// Prints numbers and no names.
#[test]
#[ignore = "Asks Windows what this user has pinned and used. Run by name"]
fn what_windows_remembers() {
    for _ in 0..3 {
        let from = std::time::Instant::now();
        let quick = quick().expect("the shell answers");
        println!(
            "{:?}: {} pinned, {} used, {} of them folders, {} with a time",
            from.elapsed(),
            quick.pins.len(),
            quick.used.len(),
            quick.used.iter().filter(|u| u.folder).count(),
            quick.used.iter().filter(|u| u.time > 0).count(),
        );
        let all = quick.pins.iter().chain(quick.used.iter().map(|u| &u.path));
        assert!(all.into_iter().all(|p| p.is_absolute() && !kept_out(p)))
    }
}
