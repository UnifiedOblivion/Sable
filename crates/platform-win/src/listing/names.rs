//! What Windows starts by its name alone, and addresses of the web: both may
//! be typed where a path is expected.
use super::*;
use std::path::{Path, PathBuf};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Storage::FileSystem::{GetFileAttributesW, FILE_ATTRIBUTE_DIRECTORY},
        System::{
            Registry::{
                RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_NOEXPAND,
                RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
            },
            SystemInformation::GetWindowsDirectoryW,
        },
    },
};

/// Nobody writes these endings, in the order Windows tries them. A script is
/// none of them, with its ending or without: the command prompt runs it, and
/// looks for all that it calls in the open folder first.
const UNWRITTEN: [&str; 2] = ["com", "exe"];
/// These start as well, for whoever does write them.
const WRITTEN: [&str; 2] = ["msc", "cpl"];

/// The program that starts by this name from anywhere: one of Windows itself,
/// one in a folder that Windows looks for programs in, or one that has said
/// where it is. A name and no more: no path and no words after it.
///
/// It is a whole path, for the shell would look for a bare name in the folder
/// that is open too, and nobody who writes `notepad` means what somebody has
/// left under that name among the downloads.
pub fn program_called(name: &str) -> Option<PathBuf> {
    waits::may();
    let mut windows = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(Some(&mut windows)) } as usize;
    let windows = PathBuf::from(String::from_utf16_lossy(windows.get(..n)?));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders = [windows.join("System32"), windows]
        .into_iter()
        .chain(std::env::split_paths(&path));
    find(name.trim(), folders, |name| {
        let all = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];
        all.into_iter().find_map(|root| told(root, name))
    })
}
fn find(
    name: &str,
    folders: impl Iterator<Item = PathBuf>,
    told: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let never = |c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c);
    if name.is_empty() || name.len() > 200 || name.contains(never) {
        return None;
    }
    let ending = Path::new(name).extension().unwrap_or_default();
    let mut endings = UNWRITTEN.iter().chain(&WRITTEN);
    let names: Vec<String> = if endings.any(|e| ending.eq_ignore_ascii_case(e)) {
        vec![name.into()]
    } else {
        UNWRITTEN.iter().map(|e| format!("{name}.{e}")).collect()
    };
    // One that is not whole would mean the folder this process stands in.
    let folders = folders.filter(|f| f.is_absolute() && !out_of_reach(f));
    let here = |f: PathBuf| names.iter().map(|n| f.join(n)).find(|p| is_file(p));
    let starts = |p: &Path| {
        let ending = p.extension().unwrap_or_default();
        UNWRITTEN.iter().any(|e| ending.eq_ignore_ascii_case(e))
    };
    let there = |n: &String| told(n).filter(|p| p.is_absolute() && starts(p) && is_file(p));
    { folders }
        .find_map(here)
        .or_else(|| names.iter().find_map(there))
}
/// Those that were installed for one user are links that no program can open,
/// and only start. They are files all the same.
fn is_file(path: &Path) -> bool {
    if out_of_reach(path) {
        return false;
    }
    let name = verbatim(path);
    let found = unsafe { GetFileAttributesW(PCWSTR(name.as_ptr())) };
    found != u32::MAX && found & FILE_ATTRIBUTE_DIRECTORY.0 == 0
}
/// Where a program has said that it is.
fn told(root: HKEY, name: &str) -> Option<PathBuf> {
    let mut to = [0u16; 1024];
    let mut size = size_of_val(&to) as u32;
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}");
    let found = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            PCWSTR::null(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            None,
            Some(to.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    found.ok().ok()?;
    let end = to.iter().position(|u| *u == 0)?;
    let text = typed::expanded(&String::from_utf16_lossy(&to[..end]));
    Some(text.trim().trim_matches('"').into()).filter(|p: &PathBuf| !p.as_os_str().is_empty())
}
/// The address of a page, as the browser is to have it. Only `http` and
/// `https`: any other kind starts whatever program has asked for it.
pub fn page_called(text: &str) -> Option<String> {
    let text = text.trim();
    let never = |c: char| c.is_whitespace() || c.is_control() || r#""<>\^`{|}"#.contains(c);
    if text.len() > 2048 || text.contains(never) {
        return None;
    }
    let is_host = |rest: &str| {
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        host.starts_with(|c: char| c.is_alphanumeric() || c == '[')
    };
    if let Some((kind, rest)) = text.split_once("://") {
        let is = ["http", "https"]
            .iter()
            .any(|k| kind.eq_ignore_ascii_case(k));
        return (is && is_host(rest)).then(|| text.into());
    }
    let (www, rest) = text.split_at_checked(4)?;
    let is = www.eq_ignore_ascii_case("www.") && is_host(rest) && rest.contains('.');
    is.then(|| format!("https://{text}"))
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Scratch, *};

    #[test]
    fn a_program_is_found_by_its_name_and_never_in_the_open_folder() {
        let windows = PathBuf::from(std::env::var_os("WINDIR").unwrap());
        let same = |a: &Path, b: &Path| a.as_os_str().eq_ignore_ascii_case(b);
        for (name, at) in [
            ("cmd", r"System32\cmd.exe"),
            (" Notepad ", r"System32\notepad.exe"),
            ("control", r"System32\control.exe"),
            ("services.msc", r"System32\services.msc"),
            ("regedit.exe", "regedit.exe"),
        ] {
            let found = program_called(name).expect(name);
            assert!(same(&found, &windows.join(at)), "{found:?}")
        }
        for name in [
            "",
            ".",
            "no such program here",
            r"System32\cmd",
            "cmd /k dir",
            "cmd.exe /k dir",
            "powershell -c calc",
            "notepad a.txt",
            "cmd&calc",
            r"C:\Windows\System32\cmd.exe",
            "\"cmd\"",
            "System32",
        ] {
            assert_eq!(program_called(name), None, "{name}")
        }
        // Only the folders that are named are looked in, in their order, and
        // one that is not whole is none.
        let dir = Scratch::new("programs");
        let files = [
            "one/tool.cmd",
            "one/tool.exe",
            "one/script.bat",
            "two/other.exe",
        ];
        for at in files {
            std::fs::create_dir_all(dir.join(at).parent().unwrap()).unwrap();
            dir.file(at, 1);
        }
        std::fs::create_dir(dir.join("one/other.exe")).unwrap();
        let folders = || {
            let all = [".".into(), "".into(), dir.join("one"), dir.join("two")];
            all.into_iter()
        };
        let find = |name: &str| find(name, folders(), |_| None);
        assert_eq!(find("tool"), Some(dir.join("one").join("tool.exe")));
        assert_eq!(find("other"), Some(dir.join("two").join("other.exe")));
        for name in ["Cargo.toml", "tool.cmd", "script", "script.bat"] {
            assert_eq!(find(name), None, "{name}")
        }
        // Where a program has said that it is counts last, and only when it
        // is there.
        let told = |at: &'static str| {
            let at = dir.join(at);
            super::find("mine", folders(), move |n| {
                (n == "mine.exe").then(|| at.clone())
            })
        };
        assert_eq!(told("one/tool.exe"), Some(dir.join("one/tool.exe")));
        assert_eq!(told("one/gone.exe"), None);
        assert_eq!(told("one/script.bat"), None);
        assert_eq!(
            super::find("mine", folders(), |_| Some("tool.exe".into())),
            None
        )
    }
    #[test]
    fn an_address_of_the_web_is_known_by_its_beginning() {
        for (text, page) in [
            (" https://example.com ", "https://example.com"),
            ("HTTP://example.com/a?b=c#d", "HTTP://example.com/a?b=c#d"),
            ("http://[::1]:8080/", "http://[::1]:8080/"),
            ("www.example.com/a", "https://www.example.com/a"),
        ] {
            assert_eq!(page_called(text).as_deref(), Some(page))
        }
        for text in [
            "example.com",
            "www.",
            "www.example",
            "https://",
            "https:///a",
            "https://example.com/a b",
            "https://example.com/\" --flag",
            "file:///C:/Windows",
            "ms-settings:about",
            "javascript://example.com",
            "mailto:one@example.com",
            r"https://example.com\a",
        ] {
            assert_eq!(page_called(text), None, "{text}")
        }
    }
}
