//! One part of a path, and what may be in it.
//!
//! A `Name` never holds a separator, a stream or `..`, so a `Folder` and a
//! `Name` together can only mean something inside that folder. Names are kept
//! as Windows keeps them, in 16-bit units, because not every name on a disk
//! is text.
use std::{
    ffi::{OsStr, OsString},
    fmt,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(Vec<u16>);

/// Why a name cannot be given to a new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    Empty,
    TooLong,
    /// Holds a character Windows keeps for itself.
    Letter,
    /// `CON`, `NUL`, `COM1` and their like, with or without an ending.
    Reserved,
    /// Ends in a dot or a space, which most programs cannot open.
    End,
}

impl Name {
    /// A name that is on a disk already. Only what could lead out of its
    /// folder is refused.
    pub fn known(units: &[u16]) -> Option<Self> {
        let bad = |c: &u16| matches!(*c, 0 | 0x2f | 0x3a | 0x5c);
        let dots = units == [0x2e] || units == [0x2e, 0x2e];
        (!units.is_empty() && !dots && units.len() <= 255 && !units.iter().any(bad))
            .then(|| Self(units.to_vec()))
    }
    /// A name for something new, from the user or from another program.
    pub fn new(units: &[u16]) -> Result<Self, Bad> {
        if units.is_empty() {
            return Err(Bad::Empty);
        }
        if units.len() > 255 {
            return Err(Bad::TooLong);
        }
        let bad = |c: &u16| {
            *c < 32
                || matches!(
                    *c,
                    0x22 | 0x2a | 0x2f | 0x3a | 0x3c | 0x3e | 0x3f | 0x5c | 0x7c
                )
        };
        if units.iter().any(bad) {
            return Err(Bad::Letter);
        }
        if matches!(units.last(), Some(0x2e | 0x20)) {
            return Err(Bad::End);
        }
        if reserved(units) {
            return Err(Bad::Reserved);
        }
        Ok(Self(units.to_vec()))
    }
    pub fn text(text: &str) -> Result<Self, Bad> {
        Self::new(&text.encode_utf16().collect::<Vec<_>>())
    }
    pub fn of(path: &Path) -> Option<Self> {
        Self::known(&path.file_name()?.encode_wide().collect::<Vec<_>>())
    }
    pub fn units(&self) -> &[u16] {
        &self.0
    }
    pub fn os(&self) -> OsString {
        OsString::from_wide(&self.0)
    }
    /// The same for two names that one folder takes for one.
    pub fn fold(&self) -> Vec<u16> {
        fold(&self.0)
    }
    /// Windows' own engine takes `twin.` and `twin ` for `twin`, and drops a
    /// space in front. For a whole path there is `shell_reads_another`.
    pub fn shell_gets_wrong(&self) -> bool {
        matches!(self.0.last(), Some(0x2e | 0x20)) || self.0.first() == Some(&0x20)
    }
    /// A file that has just the name of a device, as `NUL`. Windows' own engine
    /// does not find it. With an ending it does (measured on Windows 11).
    pub fn is_a_device(&self) -> bool {
        !self.0.contains(&0x2e) && reserved(&self.0)
    }
    /// `name (2).txt`. The ending stays at the end, and the whole stays within
    /// what a folder takes. A folder has no ending.
    pub fn again(&self, n: u32, folder: bool) -> Self {
        let dot = self.0.iter().rposition(|c| *c == 0x2e).filter(|at| *at > 0);
        // An ending longer than any real one is part of the name.
        let dot = dot.filter(|at| !folder && self.0.len() - at <= 64);
        let (stem, end) = self.0.split_at(dot.unwrap_or(self.0.len()));
        let mark: Vec<u16> = format!(" ({n})").encode_utf16().collect();
        let mut keep = stem.len().min(255 - mark.len() - end.len());
        // Never the half of a character.
        if keep < stem.len() && keep > 0 && (0xd800..0xdc00).contains(&stem[keep - 1]) {
            keep -= 1;
        }
        Self([&stem[..keep], &mark, end].concat())
    }
}
impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", String::from_utf16_lossy(&self.0))
    }
}
impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf16_lossy(&self.0))
    }
}

fn reserved(units: &[u16]) -> bool {
    let stem = units.split(|c| *c == 0x2e).next().unwrap_or(units);
    let stem = String::from_utf16_lossy(stem)
        .trim_end_matches(' ')
        .to_uppercase();
    let numbered = |s: &str| {
        s.strip_prefix("COM")
            .or_else(|| s.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
    };
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered(&stem)
}

pub fn fold(units: &[u16]) -> Vec<u16> {
    windows_core::link!("ntdll.dll" "system" fn RtlUpcaseUnicodeChar(c: u16) -> u16);
    units
        .iter()
        .map(|c| match *c {
            0x61..=0x7a => *c - 32,
            0..=0x7f => *c,
            other => unsafe { RtlUpcaseUnicodeChar(other) },
        })
        .collect()
}
/// Windows' own engine would take this path for another one. It drops the dots
/// and spaces at the end of every part on the way, and not only of the name:
/// `twin.\f.txt` is `twin\f.txt` to it. Whatever goes to it is asked here.
pub fn shell_reads_another(path: &Path) -> bool {
    let end = |c: Component| match c {
        Component::Normal(p) => matches!(wide(p).last(), Some(0x2e | 0x20)),
        _ => false,
    };
    path.components().any(end) || Name::of(path).is_some_and(|n| n.shell_gets_wrong())
}
/// The same place, in whatever letters.
pub fn same_path(a: &Path, b: &Path) -> bool {
    fold(&wide(a.as_os_str())) == fold(&wide(b.as_os_str()))
}
pub fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().collect()
}
/// The form of a path that Windows takes as it stands: no dot dropped, no
/// limit at 260. Only a full path has one.
pub fn verbatim(path: &Path) -> Option<PathBuf> {
    let text = wide(path.as_os_str());
    let head =
        |s: &str| text.len() >= s.len() && s.encode_utf16().eq(text[..s.len()].iter().copied());
    let parts_fit = |rest: &[u16]| {
        rest.split(|c| *c == 0x5c || *c == 0x2f)
            .all(|p| p != [0x2e] && p != [0x2e, 0x2e])
    };
    let put = |head: &str, rest: &[u16]| {
        let rest: Vec<u16> = rest
            .iter()
            .map(|c| if *c == 0x2f { 0x5c } else { *c })
            .collect();
        PathBuf::from(OsString::from_wide(
            &[head.encode_utf16().collect::<Vec<_>>(), rest].concat(),
        ))
    };
    if head(r"\\?\") {
        return parts_fit(&text[4..]).then(|| path.to_owned());
    }
    if head(r"\\.\") || !parts_fit(&text) {
        return None;
    }
    if head(r"\\") {
        return Some(put(r"\\?\UNC\", &text[2..]));
    }
    let letter = |c: u16| (0x41..=0x5a).contains(&(c & !0x20));
    (text.len() >= 3 && letter(text[0]) && text[1] == 0x3a && matches!(text[2], 0x5c | 0x2f))
        .then(|| put(r"\\?\", &text))
}
/// The form people know. In its own units: a name need not be text.
pub fn plain(path: &Path) -> PathBuf {
    let all = wide(path.as_os_str());
    let after = |head: &str| {
        let head: Vec<u16> = head.encode_utf16().collect();
        all.strip_prefix(&head[..])
    };
    let of = |units: &[u16]| PathBuf::from(OsString::from_wide(units));
    match (after(r"\\?\UNC\"), after(r"\\?\")) {
        (Some(rest), _) => of(&[&[0x5c, 0x5c], rest].concat()),
        (None, Some(rest)) if rest.get(1) == Some(&0x3a) => of(rest),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    #[test]
    fn a_name_never_leads_out() {
        for bad in ["", ".", "..", r"a\b", "a/b", "a:b", "a\0b", r"..\x"] {
            assert_eq!(Name::known(&units(bad)), None, "{bad:?}");
            assert!(Name::text(bad).is_err(), "{bad:?}");
        }
        for fine in ["twin.", "twin ", " lead", "CON", "nul.txt", "...", "日本語"] {
            assert!(Name::known(&units(fine)).is_some(), "{fine:?}");
        }
    }
    #[test]
    fn a_new_name_is_one_every_program_can_open() {
        for (name, why) in [
            ("twin.", Bad::End),
            ("twin ", Bad::End),
            ("NUL.txt", Bad::Reserved),
            ("com1", Bad::Reserved),
            ("COM¹", Bad::Reserved),
            ("con .x", Bad::Reserved),
            ("a?b", Bad::Letter),
            ("a\tb", Bad::Letter),
        ] {
            assert_eq!(Name::text(name), Err(why), "{name:?}");
        }
        assert_eq!(Name::text(&"x".repeat(256)), Err(Bad::TooLong));
        for fine in ["console.txt", "COM10", ".gitignore", "é", "x (2).txt"] {
            assert!(Name::text(fine).is_ok(), "{fine:?}");
        }
    }
    #[test]
    fn both_are_kept_under_a_name_that_fits() {
        let again = |s: &str, folder| Name::known(&units(s)).unwrap().again(2, folder).to_string();
        assert_eq!(again("report.txt", false), "report (2).txt");
        assert_eq!(again("v1.2", true), "v1.2 (2)");
        assert_eq!(again(".gitignore", false), ".gitignore (2)");
        assert_eq!(again("none", false), "none (2)");
        let long = "x".repeat(251) + ".txt";
        assert_eq!(again(&long, false).len(), 255);
        assert!(again(&long, false).ends_with(" (2).txt"));
        // A sentence is no ending, and nothing of it is lost.
        let said = "Minutes. ".to_owned() + &"who pays for the roof ".repeat(4) + "and when";
        assert_eq!(again(&said, false), said.clone() + " (2)");
        let pair = "😀".repeat(125) + ".txt";
        assert!(!again(&pair, false).contains('\u{fffd}'));
    }
    #[test]
    fn one_folder_takes_both_for_one() {
        let fold = |s: &str| Name::known(&units(s)).unwrap().fold();
        assert_eq!(fold("readme.TXT"), fold("README.txt"));
        assert_eq!(fold("éclair"), fold("ÉCLAIR"));
        assert_ne!(fold("e\u{301}"), fold("é"));
    }
    #[test]
    fn a_path_that_windows_reads_as_another() {
        let other = |s: &str| shell_reads_another(Path::new(s));
        for bad in [
            r"\\?\C:\a\twin.\f",
            r"C:\twin \a\f",
            r"C:\a\f.",
            r"C:\a\ f",
            r"\\s\t\x.\f",
        ] {
            assert!(other(bad), "{bad:?}");
        }
        for fine in [
            r"C:\",
            r"C:\a\ b\f",
            r"C:\a.b\c.txt",
            r"\\?\UNC\s\t\f",
            r"C:\.a\f",
        ] {
            assert!(!other(fine), "{fine:?}");
        }
    }
    #[test]
    fn a_path_is_taken_as_it_stands() {
        let v = |s: &str| verbatim(Path::new(s)).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(v(r"C:\a\twin."), Some(r"\\?\C:\a\twin.".into()));
        assert_eq!(v(r"C:/a/b"), Some(r"\\?\C:\a\b".into()));
        assert_eq!(
            v(r"\\server\share\x"),
            Some(r"\\?\UNC\server\share\x".into())
        );
        for bad in [
            "",
            "a",
            r"\a",
            r"C:a",
            r"C:\a\..\b",
            r"\\?\C:\a\..\b",
            r"\\.\C:",
            r"C:\.\a",
        ] {
            assert_eq!(v(bad), None, "{bad:?}");
        }
        assert_eq!(plain(Path::new(r"\\?\C:\a")), Path::new(r"C:\a"));
        assert_eq!(plain(Path::new(r"\\?\UNC\s\t")), Path::new(r"\\s\t"));
    }
}
