//! Starting what a file belongs to. The shell may show windows of its own
//! and wait for a program, so each start has a thread to itself.
use super::*;
use std::path::{Path, PathBuf};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR},
    Win32::{
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

/// What came of opening a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    Started,
    /// It is a shortcut to a folder, or a folder itself.
    Folder(PathBuf),
    /// Windows' own number for what went wrong.
    Failed(u32),
}
/// Open a file with the program it belongs to. Where it has none, Windows
/// asks which to use.
pub fn open_file(path: &Path) -> Opened {
    waits::may();
    let _apartment = Apartment::enter();
    if kept_out(path) {
        return Opened::Failed(ERROR_ACCESS_DENIED.0);
    }
    if is_folder(path) {
        return Opened::Folder(path.into());
    }
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        if let Some(to) = target(path).filter(|to| !kept_out(to) && is_folder(to)) {
            return Opened::Folder(to);
        }
    }
    let folder = path.parent().unwrap_or(path);
    match start(PCWSTR::null(), path.as_os_str(), None, folder) {
        Err(code) if code == ERROR_NO_ASSOCIATION.0 => {
            match start(w!("openas"), path.as_os_str(), None, folder) {
                Ok(()) => Opened::Started,
                Err(code) => Opened::Failed(code),
            }
        }
        Err(code) => Opened::Failed(code),
        Ok(()) => Opened::Started,
    }
}
/// Start a program by its name, as the Run box would, in a folder.
pub fn start_in(program: &str, words: Option<&str>, folder: &Path) -> Opened {
    waits::may();
    let _apartment = Apartment::enter();
    match start(PCWSTR::null(), program.as_ref(), words, folder) {
        Ok(()) => Opened::Started,
        Err(code) => Opened::Failed(code),
    }
}
fn start(
    verb: PCWSTR,
    what: &std::ffi::OsStr,
    words: Option<&str>,
    folder: &Path,
) -> std::result::Result<(), u32> {
    let (what, folder) = (HSTRING::from(what), HSTRING::from(folder));
    let words = words.map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // It has started when the call returns, and this thread may end.
        fMask: SEE_MASK_NOASYNC,
        lpVerb: verb,
        lpFile: PCWSTR(what.as_ptr()),
        lpParameters: words
            .as_ref()
            .map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr())),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| {
        let code = e.code().0 as u32;
        // An error of Windows' own comes wrapped.
        if code >> 16 == 0x8007 {
            code & 0xffff
        } else {
            code
        }
    })
}
/// Where a shortcut leads.
pub(super) fn target(shortcut: &Path) -> Option<PathBuf> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(shortcut), STGM_READ).ok()?;
        let mut path = [0u16; 1024];
        link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
        let len = path.iter().position(|u| *u == 0)?;
        (len > 0).then(|| {
            <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&path[..len])
                .into()
        })
    }
}

#[test]
fn a_shortcut_to_a_folder_is_followed() {
    let dir = tests::Scratch::new("open");
    let inner = dir.join("inner");
    std::fs::create_dir(&inner).unwrap();
    let shortcut = dir.join("to inner.lnk");
    {
        let _apartment = Apartment::enter();
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(inner.as_path())).unwrap();
            let file: IPersistFile = link.cast().unwrap();
            file.Save(&HSTRING::from(shortcut.as_path()), true).unwrap()
        }
    }
    let same = |a: &Path, b: &Path| a.canonicalize().unwrap() == b.canonicalize().unwrap();
    let Opened::Folder(to) = open_file(&shortcut) else {
        panic!("the shortcut was not followed")
    };
    assert!(same(&to, &inner));
    assert_eq!(open_file(&inner), Opened::Folder(inner.clone()))
}
