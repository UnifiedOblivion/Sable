//! A folder in memory: every name end to end, and a column for each thing
//! that is known of a file. Nothing here owns a string of its own, so a
//! million files are a handful of blocks of some fifty bytes a file.
use super::Binned;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub const FOLDER: u8 = 1;
pub const HIDDEN: u8 = 2;
pub const SYSTEM: u8 = 4;
/// It leads somewhere else: a symbolic link or a junction.
pub const LINK: u8 = 8;
/// Its content is not on this PC. Reading it would fetch it.
pub const AWAY: u8 = 16;
/// A cloud keeps it, and it is on this PC as well.
pub const HERE: u8 = 32;
/// It is to stay on this PC, whatever room the cloud's program wants.
pub const ALWAYS: u8 = 64;
/// A folder that may have an icon of its own: Windows looks for one only
/// where the folder is marked as read-only or as one of its own.
pub const OWN_LOOK: u8 = 128;

#[derive(Clone, Debug)]
pub struct Listing {
    /// The names in UTF-8, with a lone half of a letter pair as three bytes,
    /// so any name Windows allows comes back as it was.
    names: Vec<u8>,
    /// Where each name begins, and where the last one ends.
    start: Vec<u32>,
    size: Vec<u64>,
    /// When it was last written, as Windows counts: 100 ns since 1601.
    time: Vec<i64>,
    /// The number the drive knows it by. Nought where it has none.
    id: Vec<u64>,
    kind: Vec<u16>,
    flags: Vec<u8>,
    /// Every extension once, in lower case. The first is none.
    kinds: Vec<Box<[u8]>>,
    known: HashMap<Box<[u8]>, u16>,
    last: (u64, u16),
    /// For each file, where this is the bin. Empty for every folder.
    pub(super) binned: Vec<Binned>,
    /// Where each file lies, where this is what a search has found. None for
    /// every folder that was read.
    within: Option<Box<Within>>,
}
/// Files of several folders, all of them below one. Each folder is written
/// down once, as the way to it from there.
#[derive(Clone, Debug, Default, PartialEq)]
struct Within {
    /// The folder of each file.
    of: Vec<u32>,
    ways: Vec<u8>,
    /// Where each way ends.
    end: Vec<u32>,
}
impl Within {
    fn way(&self, folder: u32) -> &[u8] {
        let to = self.end[folder as usize] as usize;
        let from = folder.checked_sub(1).map_or(0, |f| self.end[f as usize]);
        &self.ways[from as usize..to]
    }
}
impl Default for Listing {
    fn default() -> Self {
        Self {
            names: vec![],
            start: vec![0],
            size: vec![],
            time: vec![],
            id: vec![],
            kind: vec![],
            flags: vec![],
            kinds: vec![Box::default()],
            known: HashMap::new(),
            last: (0, 0),
            binned: vec![],
            within: None,
        }
    }
}

/// Append UTF-16 as UTF-8. Runs of plain letters go eight at a time.
pub(super) fn narrow(src: &[u16], out: &mut Vec<u8>) {
    out.reserve(src.len() * 3 + 16);
    let mut i = 0;
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::*;
        let high = _mm_set1_epi16(0xff80u16 as i16);
        while i + 8 <= src.len() {
            let v = _mm_loadu_si128(src.as_ptr().add(i).cast());
            let plain = _mm_cmpeq_epi16(_mm_and_si128(v, high), _mm_setzero_si128());
            if _mm_movemask_epi8(plain) != 0xffff {
                break;
            }
            // SAFETY: the reserve above leaves room for every unit and one
            // whole vector more.
            _mm_storel_epi64(
                out.as_mut_ptr().add(out.len()).cast(),
                _mm_packus_epi16(v, v),
            );
            out.set_len(out.len() + 8);
            i += 8;
        }
    }
    while i < src.len() {
        let mut c = src[i] as u32;
        i += 1;
        if (0xd800..0xdc00).contains(&c) {
            if let Some(&low) = src.get(i).filter(|l| (0xdc00..0xe000).contains(*l)) {
                c = 0x10000 + ((c - 0xd800) << 10) + (low as u32 - 0xdc00);
                i += 1;
            }
        }
        let tail = |shift: u32| 0x80 | (c >> shift & 63) as u8;
        match c {
            ..0x80 => out.push(c as u8),
            0x80..0x800 => out.extend([0xc0 | (c >> 6) as u8, tail(0)]),
            0x800..0x10000 => out.extend([0xe0 | (c >> 12) as u8, tail(6), tail(0)]),
            _ => out.extend([0xf0 | (c >> 18) as u8, tail(12), tail(6), tail(0)]),
        }
    }
}
/// A name in UTF-16, as Windows wants it.
pub fn widen(src: &[u8], out: &mut Vec<u16>) {
    out.clear();
    if src.is_ascii() {
        return out.extend(src.iter().map(|b| *b as u16));
    }
    let mut i = 0;
    while i < src.len() {
        let b = src[i] as u32;
        let more = |k: usize| (src[i + k] & 63) as u32;
        let (c, n) = match b {
            ..0x80 => (b, 1),
            0x80..0xe0 => ((b & 31) << 6 | more(1), 2),
            0xe0..0xf0 => ((b & 15) << 12 | more(1) << 6 | more(2), 3),
            _ => ((b & 7) << 18 | more(1) << 12 | more(2) << 6 | more(3), 4),
        };
        i += n;
        if c < 0x10000 {
            out.push(c as u16)
        } else {
            out.extend([
                0xd800 + ((c - 0x10000) >> 10) as u16,
                0xdc00 + ((c - 0x10000) & 1023) as u16,
            ])
        }
    }
}

/// What a cloud's program has said about a file, from its attributes alone.
/// Asking for more could fetch it.
fn cloud(attributes: u32, tag: u32) -> u8 {
    // It is fetched by opening it, by reading it, or comes from a tape.
    if attributes & 0x0044_1000 != 0 {
        return AWAY;
    }
    // Kept here for good, or free to go when there is no room.
    let (stays, may_go) = (attributes & 0x0008_0000 != 0, attributes & 0x0010_0000 != 0);
    // The sixteen tags of files that are kept in step with a cloud.
    let kept = attributes & 0x400 != 0 && tag & 0xffff_0fff == 0x9000_001a;
    match (kept || stays || may_go, stays) {
        (true, true) => HERE | ALWAYS,
        (true, false) => HERE,
        _ => 0,
    }
}

impl Listing {
    pub fn len(&self) -> usize {
        self.size.len()
    }
    pub fn is_empty(&self) -> bool {
        self.size.is_empty()
    }
    pub fn name(&self, i: usize) -> &[u8] {
        &self.names[self.start[i] as usize..self.start[i + 1] as usize]
    }
    /// A name to show or to read aloud. Half a letter pair becomes a box.
    pub fn shown(&self, i: usize) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(self.name(i))
    }
    /// A name as a part of a path.
    pub fn part(&self, i: usize) -> std::ffi::OsString {
        let mut wide = vec![];
        widen(self.name(i), &mut wide);
        std::os::windows::ffi::OsStringExt::from_wide(&wide)
    }
    pub fn size(&self, i: usize) -> u64 {
        self.size[i]
    }
    pub fn time(&self, i: usize) -> i64 {
        self.time[i]
    }
    pub fn id(&self, i: usize) -> u64 {
        self.id[i]
    }
    pub fn is(&self, i: usize, flag: u8) -> bool {
        self.flags[i] & flag != 0
    }
    /// The number of its extension in this listing. Folders have none.
    pub fn kind(&self, i: usize) -> u16 {
        self.kind[i]
    }
    /// The extension behind a number, in lower case and without the dot.
    pub fn extension(&self, kind: u16) -> &str {
        std::str::from_utf8(&self.kinds[kind as usize]).unwrap_or_default()
    }
    pub fn kinds(&self) -> usize {
        self.kinds.len()
    }
    /// All names, and where each begins, for a search through them.
    pub fn all_names(&self) -> (&[u8], &[u32]) {
        (&self.names, &self.start)
    }
    /// The entry with this name. Among what a search has found, only one that
    /// lies in the folder itself, and in none below it.
    pub fn find(&self, name: &[u8]) -> Option<usize> {
        self.find_at(b"", name)
    }
    /// The entry with this name in the folder that this way leads to.
    pub fn find_at(&self, way: &[u8], name: &[u8]) -> Option<usize> {
        (0..self.len()).find(|i| self.name(*i) == name && self.way(*i) == way)
    }

    /// What a search has found, before it has found anything.
    pub fn of_search() -> Self {
        Self {
            within: Some(Box::default()),
            ..Self::default()
        }
    }
    /// Its files lie in several folders.
    pub fn is_search(&self) -> bool {
        self.within.is_some()
    }
    /// The way to the folder an entry lies in, from the one that was looked
    /// through. Nothing where it is that folder itself, as in every listing
    /// that is one folder.
    pub fn way(&self, i: usize) -> &[u8] {
        self.within.as_ref().map_or(b"", |w| w.way(w.of[i]))
    }
    /// The number of the folder an entry lies in. Two entries lie in one
    /// folder where it is the same.
    pub fn folder(&self, i: usize) -> u32 {
        self.within.as_ref().map_or(0, |w| w.of[i])
    }
    /// The folder an entry lies in, by the path of the one that was read or
    /// looked through.
    pub fn folder_in(&self, top: &Path, i: usize) -> PathBuf {
        match self.way(i) {
            [] => top.into(),
            way => {
                let mut wide = vec![];
                widen(way, &mut wide);
                let way: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&wide);
                top.join(way)
            }
        }
    }
    /// The path of an entry. This is the one place that puts a folder and a
    /// name in it together: a name alone does not say which file is meant.
    pub fn path_in(&self, top: &Path, i: usize) -> PathBuf {
        self.folder_in(top, i).join(self.part(i))
    }
    /// One more folder of a search. Each is added once.
    pub(crate) fn add_folder(&mut self, way: &[u8]) -> u32 {
        let within = self.within.get_or_insert_default();
        within.ways.extend(way);
        within.end.push(within.ways.len() as u32);
        within.end.len() as u32 - 1
    }
    /// An entry of another listing, as one that lies in this folder.
    pub(crate) fn take(&mut self, other: &Self, i: usize, folder: u32) {
        let from = self.names.len();
        self.names.extend(other.name(i));
        let kind = match other.is(i, FOLDER) {
            true => 0,
            false => self.kind_of(from),
        };
        self.start.push(self.names.len() as u32);
        self.size.push(other.size[i]);
        self.time.push(other.time[i]);
        self.id.push(other.id[i]);
        self.kind.push(kind);
        self.flags.push(other.flags[i]);
        self.within.get_or_insert_default().of.push(folder)
    }
    /// Empty it, and keep the room for the next folder.
    pub(crate) fn clear(&mut self) {
        self.names.clear();
        self.start.truncate(1);
        self.size.clear();
        self.time.clear();
        self.id.clear();
        self.kind.clear();
        self.flags.clear()
    }
    fn kind_of(&mut self, from: usize) -> u16 {
        let name = &self.names[from..];
        let Some(dot) = name.iter().rposition(|b| *b == b'.') else {
            return 0;
        };
        let ext = &name[dot + 1..];
        if ext.is_empty() {
            return 0;
        }
        // Files of one type often follow each other, so the last answer is
        // tried first.
        let mut short = ext.len() as u64;
        let brief = ext.len() <= 7;
        if brief {
            for (i, b) in ext.iter().enumerate() {
                short |= (b.to_ascii_lowercase() as u64) << (8 + i * 8)
            }
            if short == self.last.0 {
                return self.last.1;
            }
        }
        let ext = ext.to_ascii_lowercase();
        let kind = match self.known.get(ext.as_slice()) {
            Some(kind) => *kind,
            // Names such as `a.b.123` make a type each. Past this many they
            // count as files without one.
            None if self.kinds.len() >= 4096 => 0,
            None => {
                let kind = self.kinds.len() as u16;
                self.kinds.push(ext.clone().into());
                self.known.insert(ext.into(), kind);
                kind
            }
        };
        if brief {
            self.last = (short, kind)
        }
        kind
    }
    pub(crate) fn push(&mut self, name: &[u16], e: Found) {
        let from = self.names.len();
        // Four gigabytes of names are more than a folder can hold.
        narrow(name, &mut self.names);
        let folder = e.attributes & 0x10 != 0;
        let kind = if folder { 0 } else { self.kind_of(from) };
        self.start.push(self.names.len() as u32);
        self.size.push(if folder { 0 } else { e.size });
        self.time.push(e.time);
        self.id.push(e.id);
        self.kind.push(kind);
        self.flags.push(e.flags())
    }
    /// Give back the room that was held for more.
    pub(crate) fn trim(&mut self) {
        self.names.shrink_to_fit();
        self.start.shrink_to_fit();
        self.size.shrink_to_fit();
        self.time.shrink_to_fit();
        self.id.shrink_to_fit();
        self.kind.shrink_to_fit();
        self.flags.shrink_to_fit();
        if let Some(w) = &mut self.within {
            w.of.shrink_to_fit();
            w.ways.shrink_to_fit();
            w.end.shrink_to_fit()
        }
    }
    /// What a search might have found, made by hand: each file with the way
    /// to its folder before it.
    pub fn sample_below<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str, u64, i64, u32)>,
    ) -> Self {
        let mut all = Self::of_search();
        let mut folders: HashMap<&str, u32> = HashMap::new();
        for (way, name, size, time, attributes) in files {
            let folder = match folders.get(way) {
                Some(folder) => *folder,
                None => all.add_folder(way.as_bytes()),
            };
            folders.insert(way, folder);
            let one = Self::sample([(name, size, time, attributes)]);
            all.take(&one, 0, folder)
        }
        all
    }
    /// A listing made by hand, for tests and pictures.
    pub fn sample<'a>(files: impl IntoIterator<Item = (&'a str, u64, i64, u32)>) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut list = Self::default();
        for (name, size, time, attributes) in files {
            let wide: Vec<u16> = name.encode_utf16().collect();
            // The same file in another sample is known again.
            let mut id = DefaultHasher::new();
            name.hash(&mut id);
            list.push(
                &wide,
                Found {
                    size,
                    time,
                    born: 0,
                    attributes,
                    id: id.finish(),
                    tag: 0,
                },
            )
        }
        list
    }
    /// A listing made by hand whose files have these numbers, for tests. Nought
    /// is a drive that gives none.
    pub fn numbered(mut self, ids: &[u64]) -> Self {
        assert_eq!(self.id.len(), ids.len());
        self.id = ids.to_vec();
        self
    }
    /// Where entries of `old` are in this one: by the number the drive knows
    /// them by, or by name where a program wrote a new file in place of the
    /// old one. A file that was renamed is still the same file.
    ///
    /// What a search has found goes by its folder and its name. A number is
    /// not enough there: one file may have a name in each of two folders.
    pub fn follow(&self, old: &Self, wanted: &[u32]) -> Vec<Option<u32>> {
        let mut found = vec![None; wanted.len()];
        if wanted.is_empty() {
            return found;
        }
        if self.is_search() || old.is_search() {
            self.follow_places(old, wanted, &mut found);
            return found;
        }
        // For each number the one that is wanted, how often the old list has
        // it, and how often this one. One file may have two names in a folder,
        // and then its number does not say which of the two is meant.
        let mut by_id: HashMap<u64, (usize, u32, u32), Plain> = HashMap::default();
        for (slot, i) in wanted.iter().enumerate() {
            let id = old.id[*i as usize];
            if id != 0 {
                by_id.insert(id, (slot, 0, 0));
            }
        }
        for id in &old.id {
            if let Some((_, was, _)) = by_id.get_mut(id) {
                *was += 1
            }
        }
        for (i, id) in self.id.iter().enumerate() {
            if let Some((slot, was, is)) = by_id.get_mut(id) {
                *is += 1;
                found[*slot] = (*was == 1 && *is == 1).then_some(i as u32)
            }
        }
        let mut by_name: HashMap<&[u8], usize> = HashMap::new();
        for (slot, i) in wanted.iter().enumerate() {
            if found[slot].is_none() {
                by_name.insert(old.name(*i as usize), slot);
            }
        }
        if !by_name.is_empty() {
            for i in 0..self.len() {
                if let Some(slot) = by_name.get(self.name(i)) {
                    found[*slot] = Some(i as u32)
                }
            }
        }
        found
    }
    fn follow_places(&self, old: &Self, wanted: &[u32], found: &mut [Option<u32>]) {
        let mut missing: HashMap<(&[u8], &[u8]), usize> = HashMap::new();
        for (slot, &i) in wanted.iter().enumerate() {
            let at = i as usize;
            let place = (old.way(at), old.name(at));
            // A search that goes on adds to what it has found, so nearly all
            // of them are where they were.
            if at < self.len() && (self.way(at), self.name(at)) == place {
                found[slot] = Some(i)
            } else {
                missing.insert(place, slot);
            }
        }
        if missing.is_empty() {
            return;
        }
        for i in 0..self.len() {
            if let Some(slot) = missing.get(&(self.way(i), self.name(i))) {
                found[*slot] = Some(i as u32)
            }
        }
    }
    /// Nothing in it differs from another reading of the same folder.
    pub fn same(&self, other: &Self) -> bool {
        self.names == other.names
            && self.within == other.within
            && self.start == other.start
            && self.size == other.size
            && self.time == other.time
            && self.flags == other.flags
    }
}
/// What is read of a file beside its name.
#[derive(Clone, Copy)]
pub(crate) struct Found {
    pub size: u64,
    pub time: i64,
    /// When it was made in this folder, or came here. Nought where nobody
    /// asks for it.
    pub born: i64,
    pub attributes: u32,
    pub id: u64,
    pub tag: u32,
}
impl Found {
    /// Its marks in a [`Listing`].
    pub fn flags(&self) -> u8 {
        let flag = |on: bool, bit: u8| if on { bit } else { 0 };
        let has = |bit: u32| self.attributes & bit != 0;
        flag(has(0x10), FOLDER)
            | flag(has(2), HIDDEN)
            | flag(has(4), SYSTEM)
            | flag(has(0x10) && has(5), OWN_LOOK)
            // The bit of a tag that says it stands for another name.
            | flag(has(0x400) && self.tag & 0x2000_0000 != 0, LINK)
            | cloud(self.attributes, self.tag)
    }
}
/// File numbers are spread well enough by one multiplication.
#[derive(Default)]
struct Plain(u64);
impl std::hash::Hasher for Plain {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64)
        }
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0 ^ v)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(23)
    }
}
impl std::hash::BuildHasher for Plain {
    type Hasher = Self;
    fn build_hasher(&self) -> Self {
        Self(0)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::by_name, *};

    fn found(attributes: u32, id: u64) -> Found {
        Found {
            size: 1,
            time: 2,
            born: 0,
            attributes,
            id,
            tag: 0,
        }
    }
    #[test]
    fn every_name_windows_allows_comes_back() {
        let mut list = Listing::default();
        let odd: Vec<Vec<u16>> = vec![
            "plain name with length.TXT".encode_utf16().collect(),
            "日本語の資料 12.txt".encode_utf16().collect(),
            "emoji 🦫 in the middle.md".encode_utf16().collect(),
            vec![0x41, 0xd800, 0x42],
            vec![0xdc00],
        ];
        for n in &odd {
            list.push(n, found(0, 0))
        }
        let mut back = vec![];
        for (i, n) in odd.iter().enumerate() {
            widen(list.name(i), &mut back);
            assert_eq!(&back, n)
        }
        assert_eq!(list.extension(list.kind(0)), "txt");
        assert_eq!(list.kind(0), list.kind(1));
        assert_eq!(list.kind(3), 0)
    }
    /// Windows' own numbers for what a cloud's program says of a file.
    #[test]
    fn the_state_of_a_cloud_file_comes_from_its_attributes() {
        const TAG: u32 = 0x9000_701a;
        for (attributes, tag, state) in [
            (0x20, 0, 0),
            // Another kind of link, and a number that means nothing here.
            (0x420, 0xa000_000c, LINK),
            (0x20, TAG, 0),
            (0x420, TAG, HERE),
            (0x0008_0420, TAG, HERE | ALWAYS),
            (0x0010_0020, 0, HERE),
            (0x0040_1620, TAG, AWAY),
            (0x0050_0420, TAG, AWAY),
            (0x0004_0410, TAG, AWAY | FOLDER),
            // Wanted here for good, and still on its way.
            (0x0048_0420, TAG, AWAY),
            (0x1000, 0, AWAY),
        ] {
            let mut list = Listing::default();
            list.push(
                &[65],
                Found {
                    tag,
                    ..found(attributes, 1)
                },
            );
            assert_eq!(list.flags[0], state, "{attributes:x}")
        }
    }
    /// Three files with one name, and one of them with the number of another:
    /// a file may have a name in each of two folders.
    #[test]
    fn what_a_search_has_found_goes_by_its_folder_and_its_name() {
        let top = Path::new(r"C:\top");
        let row = |way, name| (way, name, 1, 2, 0);
        let old = Listing::sample_below([
            row("", "same.txt"),
            row("a", "same.txt"),
            row(r"a\ä b", "same.txt"),
            row("a", "other.txt"),
        ]);
        let paths = |list: &Listing| -> Vec<PathBuf> {
            (0..list.len()).map(|i| list.path_in(top, i)).collect()
        };
        let wanted = [
            r"C:\top\same.txt",
            r"C:\top\a\same.txt",
            r"C:\top\a\ä b\same.txt",
            r"C:\top\a\other.txt",
        ];
        assert_eq!(paths(&old), wanted.map(PathBuf::from));
        assert_eq!(old.folder_in(top, 0), top);
        assert!(old.is_search() && old.id(0) == old.id(1));
        assert_eq!(
            (old.folder(1), old.folder(0)),
            (old.folder(3), old.folder(0))
        );
        assert_ne!(old.folder(1), old.folder(2));
        // By a name alone it is the one in the folder itself, or none.
        assert_eq!(old.find(b"same.txt"), Some(0));
        assert_eq!(old.find(b"other.txt"), None);
        assert_eq!(old.find_at(b"a", b"same.txt"), Some(1));
        // The search goes on, or another one finds them in another order.
        let more = Listing::sample_below([
            row("", "same.txt"),
            row("a", "same.txt"),
            row(r"a\ä b", "same.txt"),
            row("a", "other.txt"),
            row("b", "same.txt"),
        ]);
        let all = [0, 1, 2, 3];
        assert_eq!(more.follow(&old, &all), all.map(Some));
        let other = Listing::sample_below([
            row("b", "same.txt"),
            row(r"a\ä b", "same.txt"),
            row("", "same.txt"),
        ]);
        assert_eq!(other.follow(&old, &all), [Some(2), None, Some(1), None]);
        assert!(!other.same(&old) && !more.same(&old) && old.same(&old.clone()));
        // A folder is followed into a search of it.
        let folder = Listing::sample([("other.txt", 1, 2, 0), ("same.txt", 1, 2, 0)]);
        assert_eq!(old.follow(&folder, &[0, 1]), [None, Some(0)]);
        assert_eq!(folder.path_in(top, 1), old.path_in(top, 0));
        // Of one name, the order of the folders settles which comes first.
        assert_eq!(by_name(&other), [2, 1, 0])
    }
    #[test]
    fn a_file_is_followed_through_a_rename_and_a_rewrite() {
        let make = |files: &[(&str, u64)]| {
            let mut list = Listing::default();
            for (name, id) in files {
                let wide: Vec<u16> = name.encode_utf16().collect();
                list.push(&wide, found(0, *id))
            }
            list
        };
        let old = make(&[("a.txt", 1), ("b.txt", 2), ("c.txt", 3), ("d.txt", 4)]);
        // `a` was renamed, `b` saved anew by its program, `c` deleted.
        let new = make(&[("b.txt", 9), ("d.txt", 4), ("z.txt", 1)]);
        assert_eq!(
            new.follow(&old, &[0, 1, 2, 3]),
            [Some(2), Some(0), None, Some(1)]
        );
        assert!(
            !new.same(&old)
                && old.same(&make(&[
                    ("a.txt", 1),
                    ("b.txt", 2),
                    ("c.txt", 3),
                    ("d.txt", 4)
                ]))
        )
    }
}
