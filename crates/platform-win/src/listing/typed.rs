//! A place as somebody types it: with quotes, slashes of either kind, names
//! of Windows' own such as `%APPDATA%` and `shell:downloads`, from here or
//! from the top.
use super::*;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf},
};
use windows::{
    core::HSTRING,
    Win32::{
        System::{Com::CoTaskMemFree, Environment::ExpandEnvironmentStringsW},
        UI::Shell::*,
    },
};

/// Where typed text leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    Folder(PathBuf),
    /// A file: its folder is shown with the file chosen.
    File(PathBuf, OsString),
    /// Nothing here has this name, and Windows starts this program by it. It is
    /// for whoever wrote the text to say that it may start.
    Program(PathBuf),
    /// The same for a page of the web, which opens in the browser.
    Page(String),
    Trouble(Trouble),
}
/// The path that text means, without a look at whether it is there.
pub fn path_of(text: &str, here: &Path) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"').trim();
    if text.is_empty() {
        return None;
    }
    let text = match of_link(text) {
        Some(path) => path.to_string_lossy().into_owned(),
        None => expanded(text),
    };
    if let Some(rest) = text.strip_prefix('~') {
        if rest.is_empty() || rest.starts_with(['\\', '/']) {
            return Some(
                Home::Profile
                    .path()?
                    .join(rest.trim_start_matches(['\\', '/'])),
            );
        }
    }
    let mut text = text.replace('/', "\\");
    // `C:` alone is the drive and not the folder some program left there.
    if text.len() == 2 && text.ends_with(':') {
        text.push('\\')
    }
    let path = PathBuf::from(&text);
    let mut out = PathBuf::new();
    let rooted = path.is_absolute() || text.starts_with(r"\\");
    let base = if rooted {
        path
    } else if text.starts_with('\\') {
        // From the top of this drive.
        here.ancestors().last()?.join(text.trim_start_matches('\\'))
    } else {
        here.join(path)
    };
    for part in base.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                // The top folder has none above it.
                if out.parent().is_some() {
                    out.pop();
                }
            }
            part => out.push(part),
        }
    }
    Some(out)
}
/// The path that a `file:` link names, by the text alone. Windows' own reader
/// of these takes the bytes of a longer letter one by one.
pub fn of_link(text: &str) -> Option<PathBuf> {
    let (kind, rest) = text.split_at_checked(5)?;
    if !kind.eq_ignore_ascii_case("file:") {
        return None;
    }
    let mut bytes = Vec::with_capacity(rest.len());
    let mut left = rest.as_bytes();
    while let Some((first, after)) = left.split_first() {
        let pair = after.get(..2).and_then(|two| std::str::from_utf8(two).ok());
        let byte = pair
            .filter(|two| *first == b'%' && two.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|two| u8::from_str_radix(two, 16).ok());
        bytes.push(byte.unwrap_or(*first));
        left = if byte.is_some() { &after[2..] } else { after };
    }
    let path = String::from_utf8(bytes).ok()?.replace('/', r"\");
    let bare = path.trim_start_matches('\\');
    let here = path
        .strip_prefix(r"\\")
        .and_then(|p| p.split_once('\\'))
        .filter(|(server, _)| server.eq_ignore_ascii_case("localhost"));
    let is_drive = |p: &str| p.as_bytes().get(1) == Some(&b':');
    Some(match here {
        Some((_, rest)) => rest.into(),
        None if is_drive(bare) => bare.into(),
        None if bare.is_empty() => return None,
        None => format!(r"\\{bare}").into(),
    })
}
pub(super) fn expanded(text: &str) -> String {
    if !text.contains('%') {
        return text.into();
    }
    let source = HSTRING::from(text);
    let mut out = vec![0u16; 1024];
    let mut len = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut out)) } as usize;
    if len > out.len() {
        out.resize(len, 0);
        len = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut out)) } as usize
    }
    String::from_utf16_lossy(&out[..len.saturating_sub(1).min(out.len())])
}
/// The folder that text is typed from. No folder lies in a place, so there
/// it is the user's own.
fn base(here: &Path) -> PathBuf {
    let own = Place::of(here).and_then(|_| Home::Profile.path());
    own.unwrap_or_else(|| here.into())
}
/// Follow typed text. `here` is the folder on screen.
pub fn follow_typed(text: &str, here: &Path) -> Typed {
    waits::may();
    let plain = text.trim();
    if let Some(place) = Place::typed(plain) {
        return Typed::Folder(place.path());
    }
    let here = &*base(here);
    let place = plain
        .get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("shell:"))
        || plain.starts_with("::{");
    let path = if place {
        named(plain)
    } else {
        path_of(plain, here)
    };
    let Some(path) = path else {
        return Typed::Trouble(Trouble::Gone(here.into()));
    };
    if out_of_reach(&path) {
        return Typed::Trouble(Trouble::KeptOut);
    }
    if is_folder(&path) {
        return Typed::Folder(path);
    }
    let code = unsafe { GetLastError() }.0;
    let name = verbatim(&path);
    let found = unsafe {
        windows::Win32::Storage::FileSystem::GetFileAttributesW(windows::core::PCWSTR(
            name.as_ptr(),
        ))
    };
    match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) if found != u32::MAX => Typed::File(folder.into(), name.into()),
        _ => match Trouble::of(if code == 0 { 3 } else { code }, &path) {
            Trouble::Gone(near) => {
                let page = page_called(plain).map(Typed::Page);
                let program = || program_called(plain).map(Typed::Program);
                let gone = Typed::Trouble(Trouble::Gone(near));
                page.or_else(program).unwrap_or(gone)
            }
            trouble => Typed::Trouble(trouble),
        },
    }
}
/// A place by the shell's own name for it, where that is a folder on a drive.
fn named(text: &str) -> Option<PathBuf> {
    let _apartment = Apartment::enter();
    unsafe {
        let mut item = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(text), None, &mut item, 0, None).ok()?;
        let name = SHGetNameFromIDList(item, SIGDN_FILESYSPATH);
        CoTaskMemFree(Some(item.cast()));
        let name = name.ok()?;
        let path = OsString::from_wide(name.as_wide());
        CoTaskMemFree(Some(name.0.cast()));
        Some(path.into())
    }
}
/// What typed text could go on to be: folders that begin as its last part
/// does. Each comes back as the whole text to take its place.
pub fn completions(text: &str, here: &Path, most: usize) -> Vec<String> {
    waits::may();
    let here = &*base(here);
    let text = text.trim_start().trim_start_matches('"');
    let cut = text.rfind(['\\', '/']).map_or(0, |i| i + 1);
    let (front, start) = text.split_at(cut);
    let folder = if front.is_empty() {
        if start.is_empty() || start.contains(['%', ':', '~']) {
            return vec![];
        }
        Some(here.to_owned())
    } else {
        path_of(front, here)
    };
    let Some(folder) = folder.filter(|f| !kept_out(f)) else {
        return vec![];
    };
    folders_from(&folder, start, most)
        .into_iter()
        .map(|name| format!("{front}{name}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Scratch, *};

    #[test]
    fn text_becomes_the_path_it_means() {
        let here = Path::new(r"C:\Users\someone\Projects");
        let of = |t: &str| path_of(t, here).unwrap();
        for (typed, path) in [
            (r#""C:\Program Files""#, r"C:\Program Files"),
            ("C:/Windows/System32/", r"C:\Windows\System32\"),
            ("C:", r"C:\"),
            (r"..\Other", r"C:\Users\someone\Other"),
            (r"..\..\..\..\..\..", r"C:\"),
            ("Sable", r"C:\Users\someone\Projects\Sable"),
            (r"\Windows", r"C:\Windows"),
            (r"\\server\share\a", r"\\server\share\a"),
            ("file:///C:/Windows", r"C:\Windows"),
            ("file:///C:/My%20plans/%C3%84rger", r"C:\My plans\Ärger"),
            (r"FILE://C:\100%25 & 5%", r"C:\100% & 5%"),
            ("file:C:/a", r"C:\a"),
            ("file://localhost/C:/a", r"C:\a"),
            ("file://nas/films/a", r"\\nas\films\a"),
            ("file://///nas/films/a", r"\\nas\films\a"),
            (r".\a\.\b", r"C:\Users\someone\Projects\a\b"),
        ] {
            assert_eq!(of(typed), PathBuf::from(path), "{typed}")
        }
        assert_eq!(
            of("%WINDIR%"),
            PathBuf::from(std::env::var("WINDIR").unwrap())
        );
        assert_eq!(of("~"), Home::Profile.path().unwrap());
        assert_eq!(path_of("  \"\" ", here), None);
        // No link to a file, or none that names one.
        for text in [
            "file",
            "https://example.com",
            "file://",
            "file:%FF",
            "filé:",
        ] {
            assert_eq!(of_link(text), None, "{text}")
        }
    }
    #[test]
    fn typed_text_is_followed_to_what_is_there() {
        let dir = Scratch::new("typed");
        std::fs::create_dir(dir.join("inner")).unwrap();
        std::fs::create_dir(dir.join("inside out")).unwrap();
        dir.file("a file.txt", 1);
        assert_eq!(
            follow_typed("inner", &dir),
            Typed::Folder(dir.join("inner"))
        );
        assert_eq!(
            follow_typed("a file.txt", &dir),
            Typed::File(dir.to_path_buf(), "a file.txt".into())
        );
        assert_eq!(
            follow_typed(r"inner\none\such", &dir),
            Typed::Trouble(Trouble::Gone(dir.join("inner")))
        );
        // A program and a page, where nothing here has that name. A file here
        // that only begins with it is neither, and is not started.
        dir.file("notepad.exe", 1);
        for name in [" CMD ", "notepad"] {
            let Typed::Program(at) = follow_typed(name, &dir) else {
                panic!("{name} was not found")
            };
            assert!(at.is_absolute() && !at.starts_with(&*dir), "{at:?}")
        }
        // With words after it, it is no name, and no shell gets to read them.
        for text in ["cmd /c calc", "notepad a file.txt", "calc & notepad"] {
            let to = follow_typed(text, &dir);
            assert!(matches!(to, Typed::Trouble(_)), "{text}: {to:?}")
        }
        std::fs::create_dir(dir.join("control")).unwrap();
        assert_eq!(
            follow_typed("control", &dir),
            Typed::Folder(dir.join("control"))
        );
        let file = Typed::File(dir.to_path_buf(), "notepad.exe".into());
        assert_eq!(follow_typed("notepad.exe", &dir), file);
        let page = "https://example.com/a?b";
        assert_eq!(follow_typed(page, &dir), Typed::Page(page.into()));
        assert_eq!(follow_typed(r"D:\", &dir), Typed::Trouble(Trouble::KeptOut));
        let Typed::Folder(windows) = follow_typed("shell:windows", &dir) else {
            panic!("the shell's own name was not followed")
        };
        assert!(windows
            .as_os_str()
            .eq_ignore_ascii_case(std::env::var_os("WINDIR").unwrap()));
        for (typed, place) in [
            ("shell:recyclebinfolder", Place::Bin),
            ("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", Place::Pc),
        ] {
            assert_eq!(follow_typed(typed, &dir), Typed::Folder(place.path()))
        }
        // From a place a name is one in the user's own folder.
        let from = follow_typed("no such folder here", &Place::Home.path());
        let own = Home::Profile.path().unwrap();
        assert_eq!(from, Typed::Trouble(Trouble::Gone(own)));
        assert_eq!(completions("in", &dir, 9), ["inner", "inside out"]);
        let front = format!("{}\\INN", dir.display());
        assert_eq!(
            completions(&front, Path::new(r"C:\"), 9),
            [format!("{}\\inner", dir.display())]
        );
        assert!(completions(r"D:\in", &dir, 9).is_empty())
    }
}
