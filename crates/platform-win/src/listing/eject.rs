//! Taking a drive out. Windows is asked whether it may go, and when it may
//! not, the programs that hold it are named.
use super::*;
use std::{path::Path, time::Duration};
use windows::{
    core::{Owned, GUID, HSTRING, PCWSTR},
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Storage::FileSystem::*,
        System::{
            Ioctl::*,
            SystemInformation::GetSystemWindowsDirectoryW,
            Threading::*,
            IO::{DeviceIoControl, IO_STATUS_BLOCK},
        },
    },
};

windows_core::link!("ntdll.dll" "system" fn NtQueryInformationFile(
    file: HANDLE, status: *mut IO_STATUS_BLOCK, out: *mut std::ffi::c_void,
    length: u32, class: u32) -> i32);

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ejected {
    /// It can be pulled out.
    Done,
    /// Somebody has a file on it open. The names of the programs, where
    /// Windows tells them.
    Held(Vec<String>),
    Failed(u32),
}
/// The volume of a drive such as `E:\`, to ask it something.
fn volume(root: &Path, access: u32) -> std::result::Result<Owned<HANDLE>, u32> {
    waits::may();
    let text = root.to_string_lossy();
    let letter = text.chars().next().filter(char::is_ascii_alphabetic);
    let Some(letter) = letter.filter(|_| !kept_out(root) && text.len() == 3) else {
        return Err(ERROR_INVALID_DRIVE.0);
    };
    unsafe {
        CreateFileW(
            &HSTRING::from(format!(r"\\.\{letter}:")),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .map(|h| Owned::new(h))
        .map_err(|e| e.code().0 as u32 & 0xffff)
    }
}
fn ask<T: Default>(volume: HANDLE, code: u32) -> std::result::Result<T, u32> {
    let mut out = T::default();
    let mut len = 0;
    unsafe {
        DeviceIoControl(
            volume,
            code,
            None,
            0,
            Some((&raw mut out).cast()),
            size_of::<T>() as u32,
            Some(&mut len),
            None,
        )
        .map(|_| out)
        .map_err(|e| e.code().0 as u32 & 0xffff)
    }
}
/// Whether a person pulls this drive out, though Windows may call it fixed:
/// a disk on a cable is.
pub(super) fn comes_out(root: &Path) -> bool {
    let info = volume(root, 0)
        .and_then(|v| ask::<STORAGE_HOTPLUG_INFO>(*v, IOCTL_STORAGE_GET_HOTPLUG_INFO));
    info.is_ok_and(|i| i.MediaHotplug || i.DeviceHotplug)
}
/// The programs that have something on a drive open, as far as Windows tells
/// this user.
pub fn holders(root: &Path) -> Vec<String> {
    let Ok(volume) = volume(root, FILE_READ_ATTRIBUTES.0) else {
        return vec![];
    };
    // FileProcessIdsUsingFileInformation: how many, and their numbers.
    let mut out = vec![0usize; 4096];
    let mut status = IO_STATUS_BLOCK::default();
    let code = unsafe {
        NtQueryInformationFile(
            *volume,
            &mut status,
            out.as_mut_ptr().cast(),
            size_of_val(&out[..]) as u32,
            47,
        )
    };
    if code != 0 {
        return vec![];
    }
    let n = out[0] & 0xffff_ffff;
    let mut names: Vec<String> = out[1..]
        .iter()
        .take(n)
        .filter(|id| **id > 4 && **id != std::process::id() as usize)
        .filter_map(|id| program(*id as u32))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}
/// What a running program calls itself, or the name of its file.
pub fn program(id: u32) -> Option<String> {
    unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?);
        let mut name = vec![0u16; 1024];
        let mut len = name.len() as u32;
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(name.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
        let path = String::from_utf16_lossy(&name[..len as usize]);
        let file = Path::new(&path).file_stem()?.to_string_lossy().into_owned();
        Some(described(&path).unwrap_or(file))
    }
}
/// The words a program's file has for it, such as `Notepad`.
fn described(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    if kept_out(Path::new(&path.to_string_lossy())) {
        return None;
    }
    unsafe {
        let len = GetFileVersionInfoSizeW(&path, None);
        let mut data = vec![0u8; len as usize];
        GetFileVersionInfoW(&path, None, len, data.as_mut_ptr().cast()).ok()?;
        let value = |block: &str| {
            let (mut at, mut len) = (std::ptr::null_mut(), 0);
            let found = VerQueryValueW(
                data.as_ptr().cast(),
                &HSTRING::from(block),
                &mut at,
                &mut len,
            );
            (found.as_bool() && len > 0).then_some((at, len as usize))
        };
        let (at, _) = value(r"\VarFileInfo\Translation")?;
        let [language, page] = at.cast::<[u16; 2]>().read_unaligned();
        let block = format!(r"\StringFileInfo\{language:04x}{page:04x}\FileDescription");
        let (at, len) = value(&block)?;
        let words = std::slice::from_raw_parts(at.cast::<u16>(), len);
        let words = String::from_utf16_lossy(words);
        let words = words.trim_end_matches('\0').trim();
        (!words.is_empty()).then(|| words.to_owned())
    }
}

/// The device behind a drive, by the number both have.
fn device(number: u32) -> Option<u32> {
    unsafe {
        let class: GUID = GUID_DEVINTERFACE_DISK;
        let flags = DIGCF_PRESENT | DIGCF_DEVICEINTERFACE;
        let all = Owned::new(SetupDiGetClassDevsW(Some(&class), None, None, flags).ok()?);
        for i in 0.. {
            let mut one = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            SetupDiEnumDeviceInterfaces(*all, None, &class, i, &mut one).ok()?;
            let mut room = vec![0u32; 512];
            let detail = room
                .as_mut_ptr()
                .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut info = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            let found = SetupDiGetDeviceInterfaceDetailW(
                *all,
                &one,
                Some(detail),
                size_of_val(&room[..]) as u32,
                None,
                Some(&mut info),
            );
            if found.is_err() {
                continue;
            }
            let path = PCWSTR((&raw const (*detail).DevicePath).cast());
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
            let none = FILE_FLAGS_AND_ATTRIBUTES(0);
            // Without any right a disk that sleeps goes on to sleep.
            let Ok(disk) = CreateFileW(path, 0, share, None, OPEN_EXISTING, none, None) else {
                continue;
            };
            let disk = Owned::new(disk);
            let same = ask::<STORAGE_DEVICE_NUMBER>(*disk, IOCTL_STORAGE_GET_DEVICE_NUMBER);
            if same.is_ok_and(|n| n.DeviceNumber == number) {
                return Some(info.DevInst);
            }
        }
        None
    }
}
/// Take a drive out: a disc from its tray, and any other with the whole
/// device it is on. This waits for everybody who is asked, so it runs on a
/// thread of its own. Whoever calls has let go of the drive before.
pub fn eject(root: &Path) -> Ejected {
    waits::may();
    match try_eject(root) {
        Ok(true) => Ejected::Done,
        Ok(false) => Ejected::Held(holders(root)),
        Err(code) => Ejected::Failed(code),
    }
}
/// False when somebody holds it.
fn try_eject(root: &Path) -> std::result::Result<bool, u32> {
    let kind = drives().into_iter().find(|d| d.root == root);
    let Some(kind) = kind.map(|d| d.kind) else {
        return Err(ERROR_INVALID_DRIVE.0);
    };
    // The drive Windows runs from is never asked, whatever it is on.
    let mut own = [0u16; 260];
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut own)) } as usize;
    let own = String::from_utf16_lossy(&own[..len.min(own.len())]);
    if own.is_empty() || Path::new(&own).starts_with(root) {
        return Err(ERROR_NOT_SUPPORTED.0);
    }
    let (of, hot) = {
        let volume = volume(root, 0)?;
        (
            ask::<STORAGE_DEVICE_NUMBER>(*volume, IOCTL_STORAGE_GET_DEVICE_NUMBER),
            ask::<STORAGE_HOTPLUG_INFO>(*volume, IOCTL_STORAGE_GET_HOTPLUG_INFO),
        )
    };
    let hot = hot.is_ok_and(|h| h.DeviceHotplug);
    if kind == DriveKind::Disc || (kind == DriveKind::Removable && !hot) {
        // The disc or the card comes out, and what reads it stays.
        return media(root);
    }
    if !hot {
        return Err(ERROR_NOT_SUPPORTED.0);
    }
    let disk = of.ok().and_then(|n| device(n.DeviceNumber));
    let disk = disk.ok_or(ERROR_DEV_NOT_EXIST.0)?;
    unsafe {
        // The disk is a part of what was plugged in.
        let mut whole = 0;
        if CM_Get_Parent(&mut whole, disk, 0) != CR_SUCCESS {
            return Err(ERROR_DEV_NOT_EXIST.0);
        }
        let mut veto = PNP_VETO_TYPE::default();
        let mut name = [0u16; 260];
        // With somewhere to write the reason to, Windows shows no window.
        let done = CM_Request_Device_EjectW(whole, Some(&mut veto), Some(&mut name), 0);
        match done {
            CR_SUCCESS if veto.0 == 0 => Ok(true),
            CR_SUCCESS | CR_REMOVE_VETOED => Ok(false),
            other => Err(CM_MapCrToWin32Err(other, ERROR_GEN_FAILURE.0)),
        }
    }
}
fn media(root: &Path) -> std::result::Result<bool, u32> {
    let volume = volume(root, GENERIC_READ.0 | GENERIC_WRITE.0)
        .or_else(|_| self::volume(root, GENERIC_READ.0))?;
    let tell = |code: u32| unsafe {
        DeviceIoControl(*volume, code, None, 0, None, 0, None, None)
            .map_err(|e| e.code().0 as u32 & 0xffff)
    };
    // Nobody can have it to themselves while a file on it is open. It is
    // asked for a moment longer, for whoever is just closing one.
    let end = std::time::Instant::now() + Duration::from_millis(1200);
    while let Err(code) = tell(FSCTL_LOCK_VOLUME) {
        if code != ERROR_ACCESS_DENIED.0 && code != ERROR_SHARING_VIOLATION.0 {
            return Err(code);
        }
        if std::time::Instant::now() > end {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(100))
    }
    tell(FSCTL_DISMOUNT_VOLUME)?;
    tell(IOCTL_STORAGE_EJECT_MEDIA)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Scratch, *};

    /// Holds a file for as long as somebody reads from it.
    #[test]
    #[ignore = "Started by the test below"]
    fn a_program_that_holds_a_file() {
        if let Some(file) = std::env::var_os("SABLE_HOLDS") {
            let _held = std::fs::File::open(file).unwrap();
            println!("holds it");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
    }
    /// Another process holds a file on the drive the test runs on. It is this
    /// program once more, and has only the name of its file.
    #[test]
    fn whoever_holds_a_drive_is_named() {
        use std::io::{BufRead, BufReader};
        let dir = Scratch::new("holds");
        let file = dir.file("held.txt", 5);
        let root = file.ancestors().last().unwrap();
        let own = std::env::current_exe().unwrap();
        // Under a name that no other process has.
        let other = dir.join("holds a file.exe");
        std::fs::copy(&own, &other).unwrap();
        let name = "listing::eject::tests::a_program_that_holds_a_file";
        let mut child = std::process::Command::new(&other)
            .args([name, "--exact", "--ignored", "--nocapture"])
            .env("SABLE_HOLDS", &file)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let said = BufReader::new(child.stdout.take().unwrap());
        assert!(said.lines().any(|l| l.unwrap().contains("holds it")));
        assert!(holders(root).contains(&"holds a file".to_owned()));
        drop(child.stdin.take());
        child.wait().unwrap();
        assert!(!holders(root).contains(&"holds a file".to_owned()));
        assert_eq!(holders(Path::new(r"D:\")), Vec::<String>::new());
    }
    #[test]
    fn a_drive_that_stays_is_not_asked_to_go() {
        let system = drives().into_iter().find(|d| d.letter == 'C').unwrap();
        assert!(!comes_out(&system.root));
        assert_eq!(eject(&system.root), Ejected::Failed(ERROR_NOT_SUPPORTED.0));
        for none in [r"D:\", r"\\server\share", r"C:\Windows"] {
            assert_eq!(
                eject(Path::new(none)),
                Ejected::Failed(ERROR_INVALID_DRIVE.0)
            )
        }
    }
}
