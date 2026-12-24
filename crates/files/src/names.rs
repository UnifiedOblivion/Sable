//! What a file may be called. Whoever changes the file has the last word;
//! here it is said while the name is still being written.
use std::ops::Range;

/// Why a file cannot have a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    Empty,
    Long,
    /// `CON`, `NUL`, `COM1` and their like, with any ending.
    Kept,
    /// It holds a sign that stands for something else in a path.
    Sign,
    /// Another file here has it.
    Taken,
    /// Two of those that are renamed together would get it.
    Twice,
}
/// Signs that are in no name.
pub fn is_forbidden(c: char) -> bool {
    c.is_control() || "\\/:*?\"<>|".contains(c)
}
/// Windows gives no file a name that ends in a dot or a space, and a space in
/// front is hardly ever meant.
pub fn trimmed(name: &str) -> &str {
    name.trim_start_matches(' ').trim_end_matches([' ', '.'])
}
/// Where the ending begins, with its dot. All of the name for a folder, and
/// for a name that only begins with a dot.
pub fn ending_at(name: &str, folder: bool) -> usize {
    let dot = name.rfind('.').filter(|at| *at > 0 && !folder);
    dot.unwrap_or(name.len())
}
/// What each press of F2 marks: the name, its ending, all of it.
pub fn part(name: &str, folder: bool, step: u8) -> Range<usize> {
    let dot = ending_at(name, folder);
    match step % 3 {
        _ if dot + 1 >= name.len() => 0..name.len(),
        0 => 0..dot,
        1 => dot + 1..name.len(),
        _ => 0..name.len(),
    }
}
/// The capital of a letter, as a folder compares names: one for one.
fn capital(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    let mut all = c.to_uppercase();
    match (all.next(), all.next()) {
        // Windows makes a plain letter of no other one.
        (Some(one), None) if !one.is_ascii() => one,
        _ => c,
    }
}
/// The same for two names one folder takes for one.
pub fn fold(name: &str) -> String {
    name.chars().map(capital).collect()
}
/// The same without room of its own, for all names of a folder.
pub fn fold_into(name: &str, out: &mut String) {
    out.clear();
    out.extend(name.chars().map(capital))
}
/// One folder has no room for both.
pub fn same(a: &str, b: &str) -> bool {
    a.chars().map(capital).eq(b.chars().map(capital))
}
/// What is wrong with a name by itself.
pub fn wrong(name: &str) -> Option<Bad> {
    if name.is_empty() {
        return Some(Bad::Empty);
    }
    if name.contains(is_forbidden) {
        return Some(Bad::Sign);
    }
    if name.encode_utf16().count() > 255 {
        return Some(Bad::Long);
    }
    let stem = name.split('.').next().unwrap_or(name);
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    let port = |s: &str| {
        let n = s.strip_prefix("COM").or_else(|| s.strip_prefix("LPT"));
        n.is_some_and(|n| n.chars().count() == 1 && n.contains(|c| "0123456789¹²³".contains(c)))
    };
    let kept = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&&*stem) || port(&stem);
    kept.then_some(Bad::Kept)
}
/// The first free name of this kind: `name (2).txt`.
pub fn free(name: &str, folder: bool, is_taken: impl Fn(&str) -> bool) -> String {
    let (stem, ending) = name.split_at(ending_at(name, folder));
    (2..)
        .map(|n| {
            let mark = format!(" ({n}){ending}");
            let room = 255usize.saturating_sub(mark.encode_utf16().count());
            // One that fills all there is gives up its last letters.
            let mut used = 0;
            let fits = |c: &char| {
                used += c.len_utf16();
                used <= room
            };
            stem.chars().take_while(fits).collect::<String>() + &mark
        })
        .find(|n| !is_taken(n))
        .unwrap_or_default()
}

#[test]
fn what_windows_refuses_is_known_before() {
    for (name, is) in [
        ("notes.txt", None),
        ("", Some(Bad::Empty)),
        ("a/b", Some(Bad::Sign)),
        ("a\u{7}b", Some(Bad::Sign)),
        ("con", Some(Bad::Kept)),
        ("Nul .tar.gz", Some(Bad::Kept)),
        ("COM5.txt", Some(Bad::Kept)),
        ("COM10", None),
        ("LPT²", Some(Bad::Kept)),
        ("Console", None),
        ("Übersicht 日本語 🦫", None),
    ] {
        assert_eq!(wrong(name), is, "{name:?}")
    }
    assert_eq!(wrong(&"a".repeat(255)), None);
    assert_eq!(wrong(&"a".repeat(256)), Some(Bad::Long));
    // It is counted as Windows counts it.
    assert_eq!(wrong(&"🦫".repeat(128)), Some(Bad::Long));
    assert_eq!(trimmed("  a. b . "), "a. b")
}
#[test]
fn a_name_is_marked_without_its_ending() {
    let mark = |name: &str, folder, step| name[part(name, folder, step)].to_string();
    let all = |name, folder| [0, 1, 2, 3].map(|step| mark(name, folder, step));
    assert_eq!(all("a.b.txt", false), ["a.b", "txt", "a.b.txt", "a.b"]);
    assert_eq!(all("a.b", true), ["a.b"; 4]);
    assert_eq!(all(".gitignore", false), [".gitignore"; 4]);
    assert_eq!(all("LICENSE", false), ["LICENSE"; 4]);
    assert_eq!(all("odd.", false), ["odd."; 4])
}
#[test]
fn a_taken_name_has_a_free_one_beside_it() {
    let taken = ["a (2).txt", "a (3).txt"];
    let is = |n: &str| taken.contains(&n);
    assert_eq!(free("a.txt", false, is), "a (4).txt");
    assert_eq!(free("a.txt", true, is), "a.txt (2)");
    let long = free(&("🦫".repeat(126) + ".txt"), false, |_| false);
    assert_eq!((wrong(&long), long.ends_with(" (2).txt")), (None, true));
    assert_eq!(fold("äbc ß ı"), "ÄBC ß ı");
    assert!(same("Ärger.TXT", "äRGER.txt") && !same("strasse", "straße"));
    // The sign of Kelvin is no K to Windows.
    assert!(!same("300 \u{212a}", "300 k"))
}
