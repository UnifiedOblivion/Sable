//! What someone wants to see. The take-over track owns this file, with the
//! encoding for its pipe. Until that is merged it holds the same words.
use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

/// A place that is not a folder on a drive.
#[expect(dead_code, reason = "the pipe of the take-over track asks for these")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    ThisPc,
    Bin,
}
#[expect(dead_code, reason = "the pipe of the take-over track asks for these")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Folder(PathBuf),
    /// A folder with some of what is in it chosen.
    Select {
        folder: PathBuf,
        names: Vec<OsString>,
    },
    Place(Place),
    Home,
}

/// The part of a raw command line after the role's own flag. Windows hands a
/// folder over as `"C:\"`, where the last quote reads as an escaped one to
/// every parser of arguments, so the line is taken as it is.
pub fn read_command_line(raw: &OsStr) -> Option<Ask> {
    let mut rest: Vec<u16> = raw.encode_wide().collect();
    let space = |u: &u16| *u == 32 || *u == 9;
    while rest.last().is_some_and(space) {
        rest.pop();
    }
    let from = rest.iter().position(|u| !space(u))?;
    let mut path = &rest[from..];
    if path.first() == Some(&34) {
        path = &path[1..];
        let end = path.iter().position(|u| *u == 34).unwrap_or(path.len());
        path = &path[..end]
    }
    if path.is_empty() {
        return Some(Ask::Home);
    }
    Some(Ask::Folder(OsString::from_wide(path).into()))
}

#[test]
fn a_folder_is_read_as_windows_hands_it_over() {
    let read = |s: &str| read_command_line(OsStr::new(s));
    let folder = |s: &str| Some(Ask::Folder(PathBuf::from(s)));
    assert_eq!(read(r#" "C:\Program Files""#), folder(r"C:\Program Files"));
    assert_eq!(read(r#""C:\""#), folder(r"C:\"));
    assert_eq!(read(r"C:\Some folder "), folder(r"C:\Some folder"));
    assert_eq!(read(r#""""#), Some(Ask::Home));
    assert_eq!(read("  "), None);
}
