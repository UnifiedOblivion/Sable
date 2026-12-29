//! What Files is asked to show: from Windows' command line, and between two
//! processes of Sable.
use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

/// A place that Files shows and that is no folder on a disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    ThisPc,
    Bin,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Folder(PathBuf),
    /// A folder with these in it selected.
    Select {
        folder: PathBuf,
        names: Vec<OsString>,
    },
    Place(Place),
    /// Nothing in particular: Win+E, and the taskbar's folder button.
    Home,
}

// ---- Windows' command line ----

/// What is File Explorer's to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Explorers {
    /// A text that says nothing to Sable.
    Text,
    /// It is known what that is, and Sable leaves it alone or cannot open it.
    Known(Ask),
}
/// What Windows wants opened, from the whole command line of this process, or
/// that only File Explorer can show it: that is decided here, before there is
/// anything of Sable's to be seen.
///
/// The line is read as it is. The usual way of taking one apart has `\"` for a
/// quote, and Windows writes a drive as `"C:\"`.
pub fn read_command_line(raw: &OsStr) -> Result<Ask, Explorers> {
    let ask = read(&asked(raw)).ok_or(Explorers::Text)?;
    found(ask, &Disk).map_err(Explorers::Known)
}
/// The part of a command line that comes after the switch, without its
/// quotes. Empty where nothing in particular was asked for.
pub fn asked(raw: &OsStr) -> OsString {
    let line: Vec<u16> = raw.encode_wide().collect();
    let quote = u16::from(b'"');
    let space = |u: &u16| b" \t".map(u16::from).contains(u);
    let skip = |line: &[u16]| line.iter().take_while(|u| space(u)).count();
    // The program, in quotes or not, and then the switch.
    let program = match line.first() {
        Some(first) if *first == quote => {
            let end = line[1..].iter().position(|u| *u == quote);
            end.map_or(line.len(), |end| end + 2)
        }
        _ => line.iter().position(space).unwrap_or(line.len()),
    };
    let rest = &line[program..];
    let rest = &rest[skip(rest)..];
    let switch = rest.iter().position(space).unwrap_or(rest.len());
    let rest = &rest[switch..];
    let mut rest = &rest[skip(rest)..];
    if rest.first() == Some(&quote) {
        // Up to the last quote, for a path may end in a `\` before it.
        rest = &rest[1..];
        let end = rest.iter().rposition(|u| *u == quote);
        rest = &rest[..end.unwrap_or(rest.len())]
    } else {
        let end = rest.iter().rposition(|u| !space(u)).map_or(0, |at| at + 1);
        rest = &rest[..end]
    }
    OsString::from_wide(rest)
}

pub const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// Win+E's own class, Home and Quick access.
const HOMES: [&str; 3] = [
    "::{52205FD8-5DFB-447D-801A-D0B52F2E83E1}",
    "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}",
    "::{679F85CB-0220-4080-B29B-5540CC05AAB6}",
];
/// What a text of Windows' stands for, by the text alone.
fn read(text: &OsStr) -> Option<Ask> {
    let wide: Vec<u16> = text.encode_wide().collect();
    if wide.is_empty() {
        return Some(Ask::Home);
    }
    let shown = text.to_string_lossy();
    if let Some((rest, chosen)) = switched(&shown) {
        return Some(match read(rest.as_ref())? {
            Ask::Folder(path) if chosen => match (path.parent(), path.file_name()) {
                (Some(folder), Some(name)) => Ask::Select {
                    folder: folder.into(),
                    names: vec![name.into()],
                },
                _ => Ask::Folder(path),
            },
            ask => ask,
        });
    }
    if let Some(link) = platform_win::listing::of_link(&shown) {
        return path(&link.as_os_str().encode_wide().collect::<Vec<_>>()).map(Ask::Folder);
    }
    let shell = shown
        .get(..6)
        .filter(|start| start.eq_ignore_ascii_case("shell:"))
        .map(|_| &shown[6..]);
    let class = shell.unwrap_or(&shown);
    if class.starts_with("::") {
        let is = |id: &str| class.trim_end_matches('\\').eq_ignore_ascii_case(id);
        return match () {
            _ if is(THIS_PC) => Some(Ask::Place(Place::ThisPc)),
            _ if is(BIN) => Some(Ask::Place(Place::Bin)),
            _ if HOMES.iter().any(|id| is(id)) => Some(Ask::Home),
            _ => None,
        };
    }
    if let Some(name) = shell {
        let is = |known: &str| name.eq_ignore_ascii_case(known);
        return match () {
            _ if is("MyComputerFolder") => Some(Ask::Place(Place::ThisPc)),
            _ if is("RecycleBinFolder") => Some(Ask::Place(Place::Bin)),
            _ => None,
        };
    }
    path(&wide).map(Ask::Folder)
}
/// What stands behind Explorer's own switches, and whether it is to be shown
/// where it lies. Some programs write `/select,"C:\a.txt"` to whoever opens
/// folders, as they would to Explorer. Nothing where there are none.
fn switched(text: &str) -> Option<(&str, bool)> {
    let (mut rest, mut chosen) = (text, false);
    while let Some(after) = rest.strip_prefix('/') {
        let (switch, after) = after.split_once(',').unwrap_or((after, ""));
        match switch.trim().to_ascii_lowercase().as_str() {
            "select" => chosen = true,
            "e" | "n" | "root" | "separate" => {}
            _ => return None,
        }
        rest = after.trim_start()
    }
    (rest.len() < text.len()).then(|| (rest.trim().trim_matches('"'), chosen))
}
/// A path from its root, in the one way of writing it that is used here.
fn path(wide: &[u16]) -> Option<PathBuf> {
    let (slash, colon) = (u16::from(b'\\'), u16::from(b':'));
    let turned = |u: &u16| if *u == u16::from(b'/') { slash } else { *u };
    let mut wide: Vec<u16> = wide.iter().map(turned).collect();
    let starts = |wide: &[u16], text: &str| {
        let mut chars = text.encode_utf16();
        wide.len() >= text.len()
            && wide
                .iter()
                .take(text.len())
                .all(|u| Some(*u) == chars.next())
    };
    // As Windows gives a drive to a program that takes its line apart, and
    // that program gives it on.
    if let [_, second, third] = wide[..] {
        if second == colon && third == u16::from(b'"') {
            wide[2] = slash
        }
    }
    // A device, and no server that is called by a dot.
    if starts(&wide, r"\\.\") {
        return None;
    }
    let exact = starts(&wide, r"\\?\");
    let (root, rest) = if exact {
        let unc = String::from_utf16_lossy(wide.get(4..8)?).eq_ignore_ascii_case(r"UNC\");
        wide.split_at(if unc { 8 } else { 4 })
    } else if starts(&wide, r"\\") {
        wide.split_at(2)
    } else {
        wide.split_at(0)
    };
    let of_drive = root.is_empty() || root.len() == 4;
    let bad = |u: &u16| *u < 32 || r#""<>|?*"#.encode_utf16().any(|b| b == *u);
    if rest.iter().any(bad) {
        return None;
    }
    let mut parts: Vec<&[u16]> = vec![];
    for part in rest.split(|u| *u == slash) {
        match part {
            [] => {}
            // Only Windows' own paths have these, and never more than names.
            [dot] if *dot == u16::from(b'.') && !exact => {}
            [a, b] if *a == u16::from(b'.') && *b == *a && !exact => {
                let least = if of_drive { 1 } else { 2 };
                if parts.len() <= least {
                    return None;
                }
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    // A drive has a letter and a colon. A colon anywhere else names a stream,
    // which is no folder.
    let colons = |parts: &[&[u16]]| parts.iter().any(|part| part.contains(&colon));
    if of_drive {
        let (drive, names) = parts.split_first()?;
        let letter = drive.first().and_then(|u| char::from_u32(u32::from(*u)));
        let fine = drive.len() == 2 && drive[1] == colon;
        if !fine || !letter?.is_ascii_alphabetic() || colons(names) {
            return None;
        }
    } else if parts.len() < 2 || colons(&parts) {
        // A server by itself has shares and no files.
        return None;
    }
    let mut whole = root.to_vec();
    whole.extend(parts.join(&slash));
    if of_drive && parts.len() == 1 {
        whole.push(slash)
    }
    Some(OsString::from_wide(&whole).into())
}
/// A path that Windows takes letter by letter: without this it leaves out a
/// dot or a space at the end of a name.
fn exact(path: &Path) -> PathBuf {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let text = path.to_string_lossy();
    let (start, from) = match () {
        _ if text.starts_with(r"\\?\") => return path.into(),
        _ if text.starts_with(r"\\") => (r"\\?\UNC\", 2),
        _ => (r"\\?\", 0),
    };
    let mut whole = OsString::from(start);
    whole.push(OsString::from_wide(&wide[from..]));
    whole.into()
}

/// What is asked of the disk before a window opens.
trait Look {
    /// A drive in this PC. A share is asked nothing here: one that has gone
    /// takes its time to say so, and nobody is told anything meanwhile.
    fn is_near(&self, path: &Path) -> bool;
    fn is_folder(&self, path: &Path) -> bool;
    fn is_file(&self, path: &Path) -> bool;
    /// A drive that wants its password first.
    fn is_locked(&self, path: &Path) -> bool;
    /// A link on the way leads to a drive that Sable leaves alone.
    fn leads_out(&self, path: &Path) -> bool;
}
struct Disk;
impl Look for Disk {
    fn is_near(&self, path: &Path) -> bool {
        platform_win::folders::is_near(path)
    }
    fn is_folder(&self, path: &Path) -> bool {
        exact(path).is_dir()
    }
    fn is_file(&self, path: &Path) -> bool {
        exact(path).is_file()
    }
    fn is_locked(&self, path: &Path) -> bool {
        platform_win::folders::is_locked(path)
    }
    fn leads_out(&self, path: &Path) -> bool {
        platform_win::listing::out_of_reach(&exact(path))
    }
}
/// The path as it is, in the plain way where Windows reads that the same.
fn meant(path: PathBuf) -> PathBuf {
    let ends = b". ".map(u16::from);
    let cut = path.as_os_str().encode_wide().collect::<Vec<_>>();
    let cut = cut
        .split(|u| *u == u16::from(b'\\'))
        .any(|name| name.last().is_some_and(|u| ends.contains(u)));
    if cut {
        exact(&path)
    } else {
        path
    }
}
/// The folder that was meant, where the disk can tell. What Explorer is to
/// open comes back as it was asked for.
fn found(ask: Ask, disk: &dyn Look) -> Result<Ask, Ask> {
    let path = match ask {
        Ask::Folder(path) => path,
        // The same is asked about the folder around it.
        Ask::Select { folder, names } => {
            let around = found(Ask::Folder(folder.clone()), disk);
            return match around {
                Ok(Ask::Folder(folder)) => Ok(Ask::Select { folder, names }),
                Ok(ask) => Ok(ask),
                Err(_) => Err(Ask::Select { folder, names }),
            };
        }
        ask => return Ok(ask),
    };
    // Explorer opens what Sable leaves alone, and the drive is asked nothing
    // before that, not even whether it is locked.
    if platform_win::listing::kept_out(&path) {
        return Err(Ask::Folder(path));
    }
    if !disk.is_near(&path) {
        return Ok(Ask::Folder(meant(path)));
    }
    if disk.is_locked(&path) || disk.leads_out(&path) {
        return Err(Ask::Folder(path));
    }
    if disk.is_folder(&path) {
        return Ok(Ask::Folder(meant(path)));
    }
    // Windows gives a name that ends in a dot without it.
    let mut dotted = path.clone().into_os_string();
    dotted.push(".");
    let dotted = PathBuf::from(dotted);
    if path.parent().is_some() && !disk.leads_out(&dotted) && disk.is_folder(&dotted) {
        return Ok(Ask::Folder(exact(&dotted)));
    }
    if disk.is_file(&path) {
        if let (Some(folder), Some(name)) = (path.parent(), path.file_name()) {
            return Ok(Ask::Select {
                folder: meant(folder.into()),
                names: vec![name.into()],
            });
        }
    }
    // It has gone. The window says so, and offers the next step.
    Ok(Ask::Folder(meant(path)))
}

// ---- Between two processes ----

/// The newest way of writing these that this program knows.
pub const VERSION: u16 = 1;
/// No message is longer. A path has 64 KB at the most.
pub const LIMIT: usize = 1 << 20;
/// The length, the version and the number that stand before each.
const HEAD: usize = 4 + 2 + 16;

impl Ask {
    /// As it goes through a pipe. The number makes it one of a kind: whoever
    /// gets it twice does it once.
    pub fn frame(&self, number: u128) -> Vec<u8> {
        let mut to = vec![];
        let write = |to: &mut Vec<u8>, text: &OsStr| {
            let wide: Vec<u16> = text.encode_wide().collect();
            to.extend((wide.len() as u32).to_le_bytes());
            to.extend(wide.iter().flat_map(|u| u.to_le_bytes()))
        };
        match self {
            Ask::Folder(path) => {
                to.push(1);
                write(&mut to, path.as_os_str())
            }
            Ask::Select { folder, names } => {
                to.push(2);
                write(&mut to, folder.as_os_str());
                for name in names {
                    // What does not fit is not selected. Its folder opens.
                    if to.len() + name.len() * 2 + 4 + HEAD > LIMIT {
                        break;
                    }
                    write(&mut to, name)
                }
            }
            Ask::Place(Place::ThisPc) => to.push(3),
            Ask::Place(Place::Bin) => to.push(4),
            Ask::Home => to.push(5),
        }
        frame(number, &to)
    }
    /// Nothing where it is of a kind that this program does not know, or not
    /// whole.
    fn parse(mut from: &[u8]) -> Option<Self> {
        fn text(from: &mut &[u8]) -> Option<OsString> {
            let (len, rest) = from.split_at_checked(4)?;
            let len = u32::from_le_bytes(len.try_into().ok()?) as usize;
            let (text, rest) = rest.split_at_checked(len.checked_mul(2)?)?;
            *from = rest;
            let wide: Vec<u16> = text
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .collect();
            Some(OsString::from_wide(&wide))
        }
        let (kind, rest) = from.split_first()?;
        from = rest;
        // Another program can have written it, so it is read as a stranger's.
        let folder = |from: &mut &[u8]| {
            let text: Vec<u16> = text(from)?.encode_wide().collect();
            path(&text)
        };
        let ask = match kind {
            1 => Ask::Folder(folder(&mut from)?),
            2 => {
                let folder = folder(&mut from)?;
                let mut names = vec![];
                while !from.is_empty() {
                    let name = text(&mut from)?;
                    let bad = |u: u16| r"\/:".encode_utf16().any(|b| b == u) || u == 0;
                    if name.is_empty() || name.encode_wide().any(bad) {
                        return None;
                    }
                    names.push(name)
                }
                Ask::Select { folder, names }
            }
            3 => Ask::Place(Place::ThisPc),
            4 => Ask::Place(Place::Bin),
            5 => Ask::Home,
            _ => return None,
        };
        from.is_empty().then_some(ask)
    }
}
/// What the other side says to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It is there and understands. Nothing is done until it hears `Go`.
    Ready,
    /// From the one who asks: it is still there, and leaves it to the other
    /// for so many milliseconds. After that nothing may be shown any more.
    Go(u32),
    /// This window shows it.
    Shown(isize),
    /// It cannot be shown here. Whoever asked has to go on.
    No,
    /// From the one who asks: it has heard of the window, and opens nothing
    /// else. A window that nobody has heard of goes again.
    Heard,
}
impl Answer {
    pub fn frame(self, number: u128) -> Vec<u8> {
        let mut to = vec![match self {
            Answer::Ready => 1,
            Answer::Go(_) => 2,
            Answer::Shown(_) => 3,
            Answer::No => 4,
            Answer::Heard => 5,
        }];
        match self {
            Answer::Go(left) => to.extend(left.to_le_bytes()),
            Answer::Shown(window) => to.extend((window as i64).to_le_bytes()),
            _ => {}
        }
        frame(number, &to)
    }
    fn parse(from: &[u8]) -> Option<Self> {
        match from {
            [1] => Some(Answer::Ready),
            [2, left @ ..] => Some(Answer::Go(u32::from_le_bytes(left.try_into().ok()?))),
            [3, window @ ..] => {
                let window = i64::from_le_bytes(window.try_into().ok()?);
                Some(Answer::Shown(window as isize))
            }
            [4] => Some(Answer::No),
            [5] => Some(Answer::Heard),
            _ => None,
        }
    }
}
pub fn frame(number: u128, body: &[u8]) -> Vec<u8> {
    let mut all = Vec::with_capacity(HEAD + body.len());
    all.extend(((HEAD + body.len()) as u32).to_le_bytes());
    all.extend(VERSION.to_le_bytes());
    all.extend(number.to_le_bytes());
    all.extend(body);
    all
}
type Read<'a> = &'a mut dyn FnMut(&mut [u8]) -> io::Result<()>;
/// One message from wherever bytes come. Its number comes with it even where
/// the rest is of a version that this program does not know.
pub fn unframe<T>(read: Read, parse: fn(&[u8]) -> Option<T>) -> io::Result<(u128, Option<T>)> {
    let mut head = [0; HEAD];
    read(&mut head)?;
    let len = u32::from_le_bytes(head[..4].try_into().expect("four bytes")) as usize;
    if !(HEAD..=LIMIT).contains(&len) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; len - HEAD];
    read(&mut body)?;
    let version = u16::from_le_bytes([head[4], head[5]]);
    let number = u128::from_le_bytes(head[6..].try_into().expect("sixteen bytes"));
    let known = version == VERSION;
    Ok((number, known.then(|| parse(&body)).flatten()))
}
pub fn next_ask(read: Read) -> io::Result<(u128, Option<Ask>)> {
    unframe(read, Ask::parse)
}
pub fn next_answer(read: Read) -> io::Result<(u128, Option<Answer>)> {
    unframe(read, Answer::parse)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SABLE: &str = r#""C:\Program Files\Sable\sable.exe" --open"#;
    fn line(rest: &str) -> OsString {
        format!("{SABLE} {rest}").into()
    }
    fn read_line(rest: &str) -> Option<Ask> {
        read(&asked(&line(rest)))
    }
    fn folder(path: &str) -> Option<Ask> {
        Some(Ask::Folder(path.into()))
    }
    /// As Windows writes it into `"…\sable.exe" --open "%1"`.
    #[test]
    fn a_line_of_windows_is_read_as_it_is() {
        for (path, is) in [
            (r"C:\Work\Plans", r"C:\Work\Plans"),
            // `\"` is no quote here.
            (r"C:\", r"C:\"),
            (r"C:\Work\", r"C:\Work"),
            (r"C:\a b\ c  d", r"C:\a b\ c  d"),
            (r"C:\100%\%1 & co", r"C:\100%\%1 & co"),
            (r"C:\日本語\עברית 👩‍👩‍👧", r"C:\日本語\עברית 👩‍👩‍👧"),
            (r"C:\space at the end ", r"C:\space at the end "),
            (r"\\nas\films", r"\\nas\films"),
            (r"\\nas\films\a\", r"\\nas\films\a"),
            (r"\\?\C:\a\b.", r"\\?\C:\a\b."),
            (r"\\?\UNC\nas\films", r"\\?\UNC\nas\films"),
            (r"C:/Work/Plans", r"C:\Work\Plans"),
            (r"C:\Work\.\Plans\..\Other", r"C:\Work\Other"),
            // From someone who took it apart on the way.
            (r#"C:""#, r"C:\"),
            ("C:", r"C:\"),
        ] {
            assert_eq!(read_line(&format!("\"{path}\"")), folder(is), "{path}");
        }
        // Without quotes, and with a program without them.
        assert_eq!(read_line(r"C:\a b  "), folder(r"C:\a b"));
        let bare = OsString::from(r"C:\Sable\sable.exe --open C:\a b");
        assert_eq!(read(&asked(&bare)), folder(r"C:\a b"));
        // Win+E names nothing.
        for nothing in [SABLE.into(), line(""), line("\"\""), line("  ")] {
            assert_eq!(read(&asked(&nothing)), Some(Ask::Home), "{nothing:?}");
        }
        let long = format!(r"C:\{}", vec!["x".repeat(200); 40].join(r"\"));
        assert_eq!(read_line(&format!("\"{long}\"")), folder(&long));
        // Half of a pair of letters, as any name may have it on NTFS.
        let mut odd = line(r"");
        odd.push(OsString::from_wide(&[34, 67, 58, 92, 0xd800, 34]));
        let is = OsString::from_wide(&[67, 58, 92, 0xd800]);
        assert_eq!(read(&asked(&odd)), Some(Ask::Folder(is.into())));
    }
    #[test]
    fn places_are_known_by_every_name_of_theirs() {
        for (text, is) in [
            ("shell:MyComputerFolder", Ask::Place(Place::ThisPc)),
            (
                "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
                Ask::Place(Place::ThisPc),
            ),
            (
                "SHELL:::{645ff040-5081-101b-9f08-00aa002f954e}",
                Ask::Place(Place::Bin),
            ),
            ("shell:recyclebinfolder", Ask::Place(Place::Bin)),
            ("::{52205FD8-5DFB-447D-801A-D0B52F2E83E1}", Ask::Home),
            ("shell:::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}", Ask::Home),
        ] {
            assert_eq!(read_line(&format!("\"{text}\"")), Some(is), "{text}");
        }
    }
    /// Some programs give a manager what they would give to Explorer.
    #[test]
    fn what_was_written_for_explorer_is_read() {
        let shown = |folder: &str, name: &str| {
            Some(Ask::Select {
                folder: folder.into(),
                names: vec![name.into()],
            })
        };
        for (text, is) in [
            (r#"/select,"C:\a b\c.txt""#, shown(r"C:\a b", "c.txt")),
            (r"/select,C:\a, b\c.txt", shown(r"C:\a, b", "c.txt")),
            (r"/e, /Select, C:\a", shown(r"C:\", "a")),
            (r"/select,file:///C:/a/b%2Cc", shown(r"C:\a", "b,c")),
            (r"/select,C:\", folder(r"C:\")),
            (r"/root,C:\a", folder(r"C:\a")),
            (r#"/n,/e,"C:\a b""#, folder(r"C:\a b")),
            (&format!("/e,{THIS_PC}"), Some(Ask::Place(Place::ThisPc))),
            ("/e", Some(Ask::Home)),
            ("/select,", Some(Ask::Home)),
            ("file:///C:/Work/My%20plans", folder(r"C:\Work\My plans")),
            ("file://nas/films", folder(r"\\nas\films")),
            // Explorer has to say what these are.
            ("/select,shell:Fonts", None),
            (r"/idlist,:1234:5678,C:\a", None),
            (r"/select,..\a", None),
            ("file:///Work", None),
            ("file:///C:/a%0Ab", None),
        ] {
            assert_eq!(read_line(text), is, "{text}");
            assert_eq!(read_line(&format!("\"{text}\"")), is, "{text} in quotes");
        }
    }
    /// What only File Explorer can show, and what is no path at all.
    #[test]
    fn the_rest_is_left_to_explorer() {
        for text in [
            // Control Panel, the Network page, a phone, a library, a search.
            "::{26EE0668-A00A-44D7-9371-BEB064C98683}",
            "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
            r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\\?\usb#vid_04e8",
            r"::{031E4825-7B94-4DC3-B131-E946B44C8DD5}\Documents.library-ms",
            "shell:Fonts",
            "shell:AppsFolder",
            "search-ms:displayname=plans",
            "ms-settings:printers",
            // A server by itself has no files.
            r"\\nas",
            r"\\nas\",
            r"\\.\PhysicalDrive0",
            r"\\.\pipe\x",
            r"\\?\Volume{1}",
            r"\\?\",
            r"Work\Plans",
            r"\Work",
            r"..\Plans",
            r"C:\..\..\x",
            r"C:Work",
            r"1:\Work",
            r"C:\Work\a.txt:stream",
            r"C:\Work\*",
            r"C:\Work\a|b",
            r#"C:\a" /x "b"#,
            "C:\\a\tb",
            "https://example.com/",
        ] {
            assert_eq!(read_line(&format!("\"{text}\"")), None, "{text}");
        }
    }
    /// A disk with a few things on it, that counts how often it is asked.
    struct Fake {
        near: bool,
        locked: bool,
        excluded: Option<&'static str>,
        folders: Vec<&'static str>,
        files: Vec<&'static str>,
        asked: std::cell::Cell<u32>,
    }
    impl Fake {
        fn new(folders: &[&'static str], files: &[&'static str]) -> Self {
            Self {
                near: true,
                locked: false,
                excluded: None,
                folders: folders.into(),
                files: files.into(),
                asked: Default::default(),
            }
        }
        fn has(&self, all: &[&str], path: &Path) -> bool {
            self.asked.set(self.asked.get() + 1);
            all.iter().any(|p| path.as_os_str() == *p)
        }
    }
    impl Look for Fake {
        fn is_near(&self, _: &Path) -> bool {
            self.near
        }
        fn is_folder(&self, path: &Path) -> bool {
            self.has(&self.folders, path)
        }
        fn is_file(&self, path: &Path) -> bool {
            self.has(&self.files, path)
        }
        fn is_locked(&self, _: &Path) -> bool {
            self.locked
        }
        fn leads_out(&self, path: &Path) -> bool {
            self.excluded.is_some_and(|link| path == Path::new(link))
        }
    }
    #[test]
    fn a_link_to_an_excluded_drive_is_never_probed() {
        let path = r"C:\Work\link";
        let mut disk = Fake::new(&[path], &[]);
        disk.excluded = Some(path);
        for ask in [
            Ask::Folder(path.into()),
            Ask::Select {
                folder: path.into(),
                names: vec!["a.txt".into()],
            },
        ] {
            assert_eq!(found(ask.clone(), &disk), Err(ask));
        }
        assert_eq!(disk.asked.get(), 0);

        // Windows can omit a trailing dot. A link under that other name
        // must not be followed when trying to recover the original path.
        let dotted = r"C:\Work\link.";
        let mut disk = Fake::new(&[dotted], &[path]);
        disk.excluded = Some(dotted);
        assert!(matches!(
            found(Ask::Folder(path.into()), &disk),
            Ok(Ask::Select { .. })
        ));
        assert_eq!(disk.asked.get(), 2);
    }
    #[test]
    fn a_folder_whose_name_windows_cuts_is_found() {
        let ask = |path: &str, disk: &Fake| found(Ask::Folder(path.into()), disk).ok();
        let disk = Fake::new(
            &[r"C:\x\plain", r"C:\x\dot.", r"C:\x\both", r"C:\x\both."],
            &[r"C:\x\a.txt"],
        );
        assert_eq!(ask(r"C:\x\plain", &disk), folder(r"C:\x\plain"));
        assert_eq!(ask(r"C:\x\dot", &disk), folder(r"\\?\C:\x\dot."));
        assert_eq!(ask(r"C:\x\both", &disk), folder(r"C:\x\both"));
        let spaced = Fake::new(&[r"C:\x\end "], &[]);
        assert_eq!(ask(r"C:\x\end ", &spaced), folder(r"\\?\C:\x\end "));
        // A file is shown where it lies.
        let shown = Ask::Select {
            folder: r"C:\x".into(),
            names: vec!["a.txt".into()],
        };
        assert_eq!(ask(r"C:\x\a.txt", &disk), Some(shown));
        // So is one that was named with its folder, which is looked for too.
        let named = |folder: &str| Ask::Select {
            folder: folder.into(),
            names: vec!["a.txt".into()],
        };
        let dotted = Some(named(r"\\?\C:\x\dot."));
        assert_eq!(found(named(r"C:\x\dot"), &disk).ok(), dotted);
        // One that has gone is asked for all the same.
        assert_eq!(ask(r"C:\x\gone", &disk), folder(r"C:\x\gone"));
        // A share is not asked, for it may take a minute to answer.
        let mut far = Fake::new(&[], &[]);
        far.near = false;
        assert_eq!(ask(r"\\nas\films", &far), folder(r"\\nas\films"));
        assert_eq!(far.asked.get(), 0);
        // Windows asks for the password of a drive. Explorer is given what was
        // asked for, and no other folder.
        let explorers = |asked: Ask, disk: &Fake| {
            assert_eq!(found(asked.clone(), disk), Err(asked));
        };
        let mut locked = Fake::new(&[r"E:\"], &[]);
        locked.locked = true;
        explorers(Ask::Folder(r"E:\".into()), &locked);
        explorers(named(r"E:\"), &locked);
        assert_eq!(found(Ask::Home, &locked), Ok(Ask::Home));
        // One that Sable leaves alone goes there as well, and nobody has asked
        // it for anything on the way.
        let apart = Fake::new(&[r"D:\", r"D:\plans"], &[r"D:\a.txt"]);
        for path in [r"D:\", r"D:\plans", r"d:\a.txt", r"\\?\D:\plans"] {
            explorers(Ask::Folder(path.into()), &apart)
        }
        explorers(named(r"D:\"), &apart);
        assert_eq!(apart.asked.get(), 0);
    }
    /// Windows leaves out a dot at the end of any name on the way, and that is
    /// another folder.
    #[test]
    fn a_dot_anywhere_in_a_path_is_kept() {
        let ask = |path: &str, disk: &Fake| found(Ask::Folder(path.into()), disk).ok();
        let disk = Fake::new(
            &[r"C:\x\dot.\sub"],
            &[r"C:\x\dot.\a.txt", r"C:\x\end \a.txt"],
        );
        assert_eq!(ask(r"C:\x\dot.\sub", &disk), folder(r"\\?\C:\x\dot.\sub"));
        let shown = |folder: &str| {
            Some(Ask::Select {
                folder: folder.into(),
                names: vec!["a.txt".into()],
            })
        };
        assert_eq!(ask(r"C:\x\dot.\a.txt", &disk), shown(r"\\?\C:\x\dot."));
        assert_eq!(ask(r"C:\x\end \a.txt", &disk), shown(r"\\?\C:\x\end "));
        // One that has gone, and one that nobody asks the disk about.
        assert_eq!(ask(r"C:\x\dot.\gone", &disk), folder(r"\\?\C:\x\dot.\gone"));
        let mut far = Fake::new(&[], &[]);
        far.near = false;
        assert_eq!(
            ask(r"\\nas\films\dot.\sub", &far),
            folder(r"\\?\UNC\nas\films\dot.\sub")
        );
        // It stays so on its way to the Sable that runs.
        let there = Ask::Folder(r"\\?\C:\x\dot.\sub".into());
        assert_eq!(back(&there.frame(1)).unwrap().1, Some(there));
        // On a real disk, with both of them.
        let id = platform_win::agents::unique().unwrap();
        let dir = std::env::temp_dir().join(format!("sable-ask-{id}"));
        let (dotted, plain) = (exact(&dir.join(r"dot.\sub")), dir.join(r"dot\sub"));
        std::fs::create_dir_all(&dotted).unwrap();
        std::fs::create_dir_all(&plain).unwrap();
        let ask =
            |path: &str| read_command_line(&line(&format!("\"{}\"", dir.join(path).display())));
        let both = [ask(r"dot.\sub"), ask(r"dot\sub")];
        std::fs::remove_dir_all(exact(&dir)).unwrap();
        assert_eq!(both, [Ok(Ask::Folder(dotted)), Ok(Ask::Folder(plain))]);
    }
    /// Names that Windows' own programs cannot make, on a real disk.
    #[test]
    fn a_real_folder_with_a_dot_at_the_end_is_found() {
        let id = platform_win::agents::unique().unwrap();
        let dir = std::env::temp_dir().join(format!("sable-ask-{id}"));
        let made = exact(&dir.join("dot."));
        std::fs::create_dir_all(&made).unwrap();
        std::fs::write(dir.join("a.txt"), "").unwrap();
        let ask =
            |name: &str| read_command_line(&line(&format!("\"{}\"", dir.join(name).display())));
        assert_eq!(ask("dot"), Ok(Ask::Folder(made.clone())));
        assert_eq!(ask("dot."), Ok(Ask::Folder(made.clone())));
        assert_eq!(
            ask("a.txt"),
            Ok(Ask::Select {
                folder: dir.clone(),
                names: vec!["a.txt".into()]
            })
        );
        assert_eq!(ask("gone"), Ok(Ask::Folder(dir.join("gone"))));
        std::fs::remove_dir(&made).unwrap();
        std::fs::remove_file(dir.join("a.txt")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    fn back(all: &[u8]) -> io::Result<(u128, Option<Ask>)> {
        let mut at = 0;
        next_ask(&mut |to| {
            let from = all.get(at..at + to.len());
            to.copy_from_slice(from.ok_or(io::ErrorKind::UnexpectedEof)?);
            at += to.len();
            Ok(())
        })
    }
    #[test]
    fn a_message_comes_back_as_it_was() {
        let odd = OsString::from_wide(&[0xd800, 97]);
        for ask in [
            Ask::Folder(r"\\?\C:\日本語\dot.".into()),
            Ask::Folder(r"C:\".into()),
            Ask::Select {
                folder: r"\\nas\films".into(),
                names: vec!["a.txt".into(), odd],
            },
            Ask::Place(Place::ThisPc),
            Ask::Place(Place::Bin),
            Ask::Home,
        ] {
            assert_eq!(back(&ask.frame(7)).unwrap(), (7, Some(ask)));
        }
        let all = [
            Answer::Ready,
            Answer::Go(750),
            Answer::Shown(-5),
            Answer::No,
        ];
        for answer in all {
            let all = answer.frame(9);
            let mut at = 0;
            let read = next_answer(&mut |to| {
                to.copy_from_slice(&all[at..at + to.len()]);
                at += to.len();
                Ok(())
            });
            assert_eq!(read.unwrap(), (9, Some(answer)));
        }
    }
    #[test]
    fn a_message_that_is_none_is_refused() {
        let good = Ask::Folder(r"C:\a".into()).frame(7);
        for end in 0..good.len() {
            assert!(back(&good[..end]).is_err(), "{end}");
        }
        let with = |at: usize, bytes: &[u8]| {
            let mut bad = good.clone();
            bad[at..at + bytes.len()].copy_from_slice(bytes);
            back(&bad)
        };
        assert!(with(0, &(LIMIT as u32 + 1).to_le_bytes()).is_err());
        assert!(with(0, &3u32.to_le_bytes()).is_err());
        // A newer version, and a kind of a newer version: the number is known.
        assert_eq!(with(4, &9u16.to_le_bytes()).unwrap(), (7, None));
        assert_eq!(with(HEAD, &[200]).unwrap(), (7, None));
        // A length inside that leads out of it.
        assert_eq!(with(HEAD + 1, &u32::MAX.to_le_bytes()).unwrap(), (7, None));
        // A path or a name that is none.
        let bad = |ask: Ask| back(&ask.frame(1)).unwrap().1;
        assert_eq!(bad(Ask::Folder(r"a\b".into())), None);
        for name in ["", r"..\x", "a/b", "a:b"] {
            let ask = Ask::Select {
                folder: r"C:\a".into(),
                names: vec![name.into()],
            };
            assert_eq!(bad(ask), None, "{name}");
        }
    }
    /// However much is selected, it goes through, and the folder opens.
    #[test]
    fn a_selection_that_is_too_long_is_cut() {
        let ask = Ask::Select {
            folder: r"C:\a".into(),
            names: vec!["x".repeat(200).into(); 5000],
        };
        let all = ask.frame(1);
        assert!(all.len() <= LIMIT);
        let Some(Ask::Select { folder, names }) = back(&all).unwrap().1 else {
            panic!("it does not come through")
        };
        assert_eq!(folder, Path::new(r"C:\a"));
        assert!(names.len() > 2000 && names.len() < 5000);
    }
}
