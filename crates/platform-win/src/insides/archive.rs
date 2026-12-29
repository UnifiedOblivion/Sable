//! A ZIP's central directory. The names are for display only. No file in
//! the archive is opened, even to check the sizes it claims.
use super::{open, Path};
use std::io::{self, BufReader, Read, Seek, SeekFrom};

const SHOW: usize = 2_000;
const NAME: usize = 1_024;
const DIRECTORY: u32 = 8 << 20;
const END: usize = 22;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    /// The first 2,000 entries, in directory order.
    pub entries: Vec<Member>,
    /// All the entries, including folders.
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Relative to the root, with a slash between parts and none at the end.
    pub path: String,
    pub folder: bool,
    /// The size before compression.
    pub size: u64,
}

/// A single-volume ZIP with stored or deflated files and UTF-8 names.
/// Nothing on cancellation, or where the directory cannot be read in full.
pub fn archive(path: &Path, go_on: &dyn Fn() -> bool) -> Option<Archive> {
    if !go_on() || !path.extension()?.to_str()?.eq_ignore_ascii_case("zip") {
        return None;
    }
    let (mut file, size) = open(path).ok()?;
    directory(&mut file, size, go_on)
}

struct Directory {
    offset: u32,
    bytes: u32,
    count: u16,
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}
fn long(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// A signature can occur in the comment too. The comment must end at EOF,
/// and the directory just where the end record begins.
fn footer(end: &[u8], at: u64, comment: usize) -> Option<Directory> {
    if !end.starts_with(b"PK\x05\x06") || usize::from(word(end, 20)?) != comment {
        return None;
    }
    let count = word(end, 10)?;
    let bytes = long(end, 12)?;
    let offset = long(end, 16)?;
    // No split volumes or ZIP64. Each entry needs a header and a name.
    if long(end, 4)? != 0
        || word(end, 8)? != count
        || count == u16::MAX
        || offset == u32::MAX
        || bytes > DIRECTORY
        || bytes < u32::from(count) * 47
        || u64::from(offset) + u64::from(bytes) != at
        || (count == 0 && at != 0)
    {
        return None;
    }
    Some(Directory {
        offset,
        bytes,
        count,
    })
}

fn locate(file: &mut (impl Read + Seek), size: u64, go_on: &dyn Fn() -> bool) -> Option<Directory> {
    // Try the usual case with no comment before reading a longer tail.
    let most = (END + usize::from(u16::MAX)) as u64;
    for length in [END as u64, size.min(most)] {
        let start = size.checked_sub(length)?;
        if !go_on() {
            return None;
        }
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut tail = vec![0; length as usize];
        file.read_exact(&mut tail).ok()?;
        for (i, end) in tail.windows(END).enumerate() {
            if let Some(dir) = footer(end, start + i as u64, tail.len() - i - END) {
                return Some(dir);
            }
        }
    }
    None
}

fn directory(
    file: &mut (impl Read + Seek),
    size: u64,
    go_on: &dyn Fn() -> bool,
) -> Option<Archive> {
    let dir = locate(file, size, go_on)?;
    if !go_on() {
        return None;
    }
    file.seek(SeekFrom::Start(u64::from(dir.offset))).ok()?;
    let mut input = BufReader::new(file).take(u64::from(dir.bytes));
    let mut entries = Vec::with_capacity(SHOW.min(usize::from(dir.count)));
    let mut spans = Vec::with_capacity(usize::from(dir.count));
    let mut name = [0; NAME];
    for _ in 0..dir.count {
        if !go_on() {
            return None;
        }
        let mut header = [0; 46];
        input.read_exact(&mut header).ok()?;
        let flags = word(&header, 8)?;
        let method = word(&header, 10)?;
        let packed = long(&header, 20)?;
        let size = long(&header, 24)?;
        let length = word(&header, 28)?;
        // Only the deflate options, a data descriptor and UTF-8 are allowed.
        if !header.starts_with(b"PK\x01\x02")
            || word(&header, 6)? > 20
            || flags & !0x080e != 0
            || !matches!(method, 0 | 8)
            || (method == 0 && packed != size)
            || (packed == 0 && size != 0)
            || size == u32::MAX
            || word(&header, 34)? != 0
        {
            return None;
        }
        // Even without local extra fields, each header, name and payload
        // must fit before the directory. Never seek to an entry's offset.
        let start = long(&header, 42)?;
        let descriptor = if flags & 8 != 0 { 12 } else { 0 };
        let end = start
            .checked_add(30 + u32::from(length) + descriptor)?
            .checked_add(packed)?;
        if end > dir.offset {
            return None;
        }
        spans.push((start, end));

        let bytes = name.get_mut(..usize::from(length))?;
        input.read_exact(bytes).ok()?;
        let raw = std::str::from_utf8(bytes).ok()?;
        let folder = raw.ends_with(['/', '\\'])
            || header[38] & 0x10 != 0
            || (header[5] == 3 && header[41] & 0xf0 == 0x40);
        if folder && size != 0 {
            return None;
        }
        let path = relative(raw)?;
        if entries.len() < SHOW {
            entries.push(Member {
                path,
                folder,
                size: u64::from(size),
            });
        }
        let skip = u64::from(word(&header, 30)?) + u64::from(word(&header, 32)?);
        if skip != 0 && io::copy(&mut input.by_ref().take(skip), &mut io::sink()).ok()? != skip {
            return None;
        }
    }
    if input.limit() != 0 || !go_on() {
        return None;
    }
    // Members may be listed in a different order than they were written.
    spans.sort_unstable();
    if spans.windows(2).any(|pair| pair[0].1 > pair[1].0) || !go_on() {
        return None;
    }
    Some(Archive {
        entries,
        total: u64::from(dir.count),
    })
}

fn relative(name: &str) -> Option<String> {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    if name.starts_with(['/', '\\']) || name.contains(':') || name.chars().any(hidden) {
        return None;
    }
    let mut path = String::with_capacity(name.len());
    for part in name.split(['/', '\\']) {
        if matches!(part, "" | ".") {
            continue;
        }
        if part == ".." || part.ends_with(['.', ' ']) || part.trim().is_empty() {
            return None;
        }
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(part);
    }
    (!path.is_empty()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, io::Cursor};

    // Windows headers, with a stored empty entry or a streamed, deflated "hello".
    fn zip(items: &[(&str, u16)]) -> Vec<u8> {
        let mut bytes = vec![];
        let mut dir = vec![];
        for &(name, method) in items {
            let mut h = [0; 46];
            h[..4].copy_from_slice(b"PK\x01\x02");
            h[4] = 20;
            h[6] = 20;
            h[9] = 8;
            h[10..12].copy_from_slice(&method.to_le_bytes());
            if method == 8 {
                h[8] = 8;
                h[16..20].copy_from_slice(&0x3610_a686u32.to_le_bytes());
                h[20] = 7;
                h[24] = 5;
            }
            h[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            let start = bytes.len();
            h[42..].copy_from_slice(&(start as u32).to_le_bytes());
            bytes.extend_from_slice(b"PK\x03\x04");
            bytes.extend_from_slice(&h[6..32]);
            bytes.extend_from_slice(name.as_bytes());
            if method == 8 {
                // A stream puts the CRC and lengths after the data.
                bytes[start + 14..start + 26].fill(0);
                bytes.extend_from_slice(b"\xcb\x48\xcd\xc9\xc9\x07\x00");
                bytes.extend_from_slice(b"PK\x07\x08");
                bytes.extend_from_slice(&h[16..28]);
            }
            // An extra field and a comment, in the directory alone.
            h[30] = 4;
            h[32] = 3;
            dir.extend_from_slice(&h);
            dir.extend_from_slice(name.as_bytes());
            dir.extend_from_slice(b"\xfe\xca\0\0abc");
        }
        let offset = bytes.len() as u32;
        bytes.extend_from_slice(&dir);
        bytes.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        let count = (items.len() as u16).to_le_bytes();
        bytes.extend_from_slice(&count);
        bytes.extend_from_slice(&count);
        bytes.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&offset.to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes
    }

    #[test]
    fn without_a_comment_nothing_before_the_directory_is_read() {
        struct Tail(Cursor<Vec<u8>>, u64);
        impl Seek for Tail {
            fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
                self.0.seek(to)
            }
        }
        impl Read for Tail {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                assert!(self.0.position() >= self.1);
                self.0.read(buf)
            }
        }
        let bytes = zip(&[("one", 8)]);
        let start = first(&bytes) as u64;
        let size = bytes.len() as u64;
        let mut tail = Tail(Cursor::new(bytes), start);
        let found = directory(&mut tail, size, &|| true).unwrap();
        assert_eq!(found.entries[0].size, 5);
    }

    fn preview(bytes: &[u8]) -> Option<Archive> {
        directory(&mut Cursor::new(bytes), bytes.len() as u64, &|| true)
    }
    fn first(bytes: &[u8]) -> usize {
        long(bytes, bytes.len() - END + 16).unwrap() as usize
    }
    fn last(bytes: &[u8]) -> usize {
        bytes.windows(4).rposition(|b| b == b"PK\x01\x02").unwrap()
    }

    #[test]
    fn windows_folders_and_full_utf8_names_keep_directory_order() {
        let mut bytes = zip(&[
            ("Notes\\", 0),
            ("Notes\\./日記.txt", 8),
            ("More/", 0),
            ("Empty", 0),
        ]);
        let attr = last(&bytes) + 38;
        bytes[attr] = 0x10;
        let found = preview(&bytes).unwrap();
        assert_eq!(found.total, 4);
        let rows: Vec<_> = found
            .entries
            .iter()
            .map(|m| (m.path.as_str(), m.folder, m.size))
            .collect();
        assert_eq!(
            rows,
            [
                ("Notes", true, 0),
                ("Notes/日記.txt", false, 5),
                ("More", true, 0),
                ("Empty", true, 0),
            ]
        );
        assert_eq!(preview(&zip(&[])).unwrap().total, 0);
    }

    #[test]
    fn a_false_end_in_the_comment_is_not_an_empty_zip() {
        let mut bytes = zip(&[("one", 0)]);
        let n = bytes.len();
        bytes[n - 2..].copy_from_slice(&u16::MAX.to_le_bytes());
        bytes.resize(n + usize::from(u16::MAX) - END, b'!');
        bytes.extend_from_slice(&zip(&[]));
        assert_eq!(preview(&bytes).unwrap().total, 1);
        bytes.push(0);
        assert!(preview(&bytes).is_none());
    }

    #[test]
    fn a_short_or_inconsistent_directory_is_never_returned_in_part() {
        let bytes = zip(&[("one", 0), ("two", 8)]);
        for end in 0..bytes.len() {
            assert!(preview(&bytes[..end]).is_none(), "{end}");
        }
        let end = bytes.len() - END;
        let a = first(&bytes);
        let b = last(&bytes);
        for (at, value) in [
            (end + 4, 1),
            (end + 8, 1),
            (end + 10, 7),
            (end + 12, 0),
            (end + 16, 0),
            (a, 0),
            (a + 6, 45),
            (a + 8, 1),
            (a + 10, 99),
            (a + 28, 0),
            (a + 34, 1),
            (b + 30, 255),
            (b + 32, 255),
            (b + 42, 0),
            (b + 46, 255),
        ] {
            let mut bad = bytes.clone();
            bad[at] = value;
            assert!(preview(&bad).is_none(), "at {at}");
        }
        for at in [end + 8, end + 12, end + 16, b + 20, b + 24, b + 42] {
            let mut bad = bytes.clone();
            bad[at..at + 4].fill(255);
            assert!(preview(&bad).is_none(), "at {at}");
        }
    }

    #[test]
    fn unsafe_or_unreadable_names_are_not_shown_as_safe_ones() {
        for name in [
            "",
            ".",
            "./",
            "/root",
            r"\root",
            r"\\server\share",
            "C:/file",
            "C:file",
            "a:stream",
            "../file",
            r"safe\..\file",
            "a/.. /b",
            "a/ /b",
            "a\0b",
            "a\nb",
            "a\u{2028}b",
            "bill\u{202e}fdp.exe",
            "a\u{2066}b",
        ] {
            assert!(preview(&zip(&[(name, 0)])).is_none(), "{name:?}");
        }
        assert_eq!(relative(r"./a//b\\c").as_deref(), Some("a/b/c"));
    }

    #[test]
    fn the_limit_counts_folders_and_the_rest_is_still_checked() {
        let mut names = vec![("file", 0); SHOW + 1];
        names[0] = ("folder/", 0);
        names[SHOW - 1] = ("last shown", 8);
        let mut bytes = zip(&names);
        let found = preview(&bytes).unwrap();
        assert_eq!(found.total, (SHOW + 1) as u64);
        assert_eq!(found.entries.len(), SHOW);
        assert!(found.entries[0].folder);
        assert_eq!(found.entries[SHOW - 1].path, "last shown");
        let calls = Cell::new(0);
        let go_on = || {
            calls.set(calls.get() + 1);
            calls.get() < 15
        };
        assert!(directory(&mut Cursor::new(&bytes), bytes.len() as u64, &go_on).is_none());
        assert_eq!(calls.get(), 15);
        let bad = last(&bytes);
        bytes[bad] = 0;
        assert!(preview(&bytes).is_none());
    }

    #[test]
    fn excessive_names_and_directory_sizes_are_refused() {
        assert!(preview(&zip(&[(&"x".repeat(NAME), 0)])).is_some());
        assert!(preview(&zip(&[(&"x".repeat(NAME + 1), 0)])).is_none());
        let mut bytes = zip(&[("x", 0)]);
        let offset = first(&bytes) as u64;
        let end = bytes.len() - END;
        bytes[end + 12..end + 16].copy_from_slice(&(DIRECTORY + 1).to_le_bytes());
        assert!(footer(&bytes[end..], offset + u64::from(DIRECTORY + 1), 0).is_none());
    }
}
