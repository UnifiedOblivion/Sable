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
/// Start a program in a folder, by its whole path: the shell looks for a bare
/// name in that folder first. Or show a page of the web.
pub fn start_in(program: &std::ffi::OsStr, words: Option<&str>, folder: &Path) -> Opened {
    waits::may();
    let _apartment = Apartment::enter();
    match start(PCWSTR::null(), program, words, folder) {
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
/// What stands in a shortcut. Nothing it names is looked for.
fn read_shortcut(shortcut: &Path) -> Option<IShellLinkW> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(shortcut), STGM_READ).ok()?;
        Some(link)
    }
}
fn path_in(text: &[u16]) -> Option<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    let len = text.iter().position(|u| *u == 0)?;
    (len > 0).then(|| OsString::from_wide(&text[..len]).into())
}
/// Where a shortcut leads.
pub(super) fn target(shortcut: &Path) -> Option<PathBuf> {
    let (link, mut path) = (read_shortcut(shortcut)?, [0u16; 1024]);
    unsafe { link.GetPath(&mut path, std::ptr::null_mut(), 0) }.ok()?;
    path_in(&path)
}
/// Whether Windows would ask a drive that Sable leaves alone for the icon of
/// this one. A shortcut has the icon of what it leads to, or of a file it
/// names, and so may a folder. What cannot be read counts as one that does:
/// the icon of its type is as good.
pub fn is_icon_apart(path: &Path) -> bool {
    if !path.is_absolute() || !crate::apart::is_any() {
        return false;
    }
    if out_of_reach(path) {
        return true;
    }
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    match &*ending.to_lowercase() {
        "lnk" => read_shortcut(path).is_none_or(|link| {
            let (mut to, mut icon, mut index) = ([0u16; 1024], [0u16; 1024], 0);
            unsafe {
                let _ = link.GetPath(&mut to, std::ptr::null_mut(), 0);
                let _ = link.GetIconLocation(&mut icon, &mut index);
            }
            let icon = path_in(&icon).map(|p| typed::expanded(&p.to_string_lossy()).into());
            let mut all = path_in(&to).into_iter().chain(icon);
            all.any(|p: PathBuf| out_of_reach(&p))
        }),
        "url" | "website" | "appref-ms" | "library-ms" => is_drive_named_in(path),
        // The other endings are those of files that bring their own.
        _ if is_folder(path) => is_drive_named_in(&path.join("desktop.ini")),
        _ => false,
    }
}
fn is_drive_named_in(file: &Path) -> bool {
    use std::io::Read;
    // Such a file is a few lines long.
    let Ok((file, _)) = crate::pictures::open(file) else {
        return false;
    };
    let mut text = vec![];
    let read = file.take(64 << 10).read_to_end(&mut text);
    read.is_err() || crate::apart::is_named_in_bytes(&text)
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
