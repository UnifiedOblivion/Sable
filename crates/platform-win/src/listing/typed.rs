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
    /// One of the programs that open where they are called from.
    Program(&'static str),
    Trouble(Trouble),
}
/// The path that text means, without a look at whether it is there.
pub fn path_of(text: &str, here: &Path) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"').trim();
    if text.is_empty() {
        return None;
    }
    let text = expanded(text);
    let text = text.strip_prefix("file:///").unwrap_or(&text);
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
fn expanded(text: &str) -> String {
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
    for program in ["cmd", "wt", "powershell", "pwsh"] {
        if plain.eq_ignore_ascii_case(program) && !here.join(plain).exists() {
            return Typed::Program(program);
        }
    }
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
    if kept_out(&path) {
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
        _ => Typed::Trouble(Trouble::of(if code == 0 { 3 } else { code }, &path)),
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
            (r".\a\.\b", r"C:\Users\someone\Projects\a\b"),
        ] {
            assert_eq!(of(typed), PathBuf::from(path), "{typed}")
        }
        assert_eq!(
            of("%WINDIR%"),
            PathBuf::from(std::env::var("WINDIR").unwrap())
        );
        assert_eq!(of("~"), Home::Profile.path().unwrap());
        assert_eq!(path_of("  \"\" ", here), None)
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
        assert_eq!(follow_typed(" CMD ", &dir), Typed::Program("cmd"));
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
