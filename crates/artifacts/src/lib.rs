//! What the shell keeps: screenshots, recognised text, clips, transcripts,
//! notes and files put on the Shelf. One store, one index.
//!
//! The store is a folder. `index.jsonl` gains one line for each record
//! added, changed or deleted, and is rewritten without its dead lines when
//! the store is opened. Each record owns `<id>\`, where its payload lives:
//! `shot.png`, `thumb.png`, `text.txt`.
//!
//! Nothing here watches the folder, waits on a timer or starts a thread. A
//! worker that makes a record writes it through a `Writer` and tells the
//! thread that holds the `Store`, which then remembers it.
//!
//! A drive that Sable leaves alone is never touched: a store rooted there does
//! not open, and a file kept there is not taken. The record of one that was
//! taken earlier waits in the index until the drive may be used again.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, OnceLock,
    },
};

pub mod import;

/// Records held in memory: the newest ones.
pub const KEEP: usize = 256;
/// Bytes of a record's text kept in the index. The whole text is in
/// `text.txt`.
pub const SNIPPET: usize = 280;
/// Characters of a title.
pub const TITLE: usize = 96;
const INDEX: &str = "index.jsonl";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Shot,
    Text,
    Clip,
    Transcript,
    Note,
    File,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub id: u64,
    pub kind: Kind,
    /// When it was made, in milliseconds since 1970.
    pub at: u64,
    pub title: Box<str>,
    /// The start of its text. Empty for a picture nothing was read from.
    #[serde(default)]
    pub text: Box<str>,
    /// Its payload, or the file it stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
    #[serde(default)]
    pub dur_ms: u32,
    /// The record this one was made from: the shot a text was read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
    #[serde(default)]
    pub pinned: bool,
    /// Stable external origin key for idempotent read-only imports (e.g.
    /// `screencut:<id>` or `vellum:<id>`). Omitted for native records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_key: Option<Box<str>>,
    /// Files that lie on the Shelf as one, for this record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry: Option<Carry>,
}
/// Files that are carried together. The record names the first of them, and
/// [`CARRIED`] in its folder all: a list as long as that has no place in the
/// index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carry {
    pub files: u32,
    /// They were cut, so whoever takes them is to move them.
    #[serde(default)]
    pub cut: bool,
}
pub const CARRIED: &str = "files.bin";
/// A record before it has an id.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub kind: Option<Kind>,
    pub at: Option<u64>,
    pub title: String,
    pub text: String,
    pub file: Option<PathBuf>,
    pub w: u32,
    pub h: u32,
    pub dur_ms: u32,
    pub parent: Option<u64>,
    pub source_key: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Line {
    Add { a: Artifact },
    Edit { a: Artifact },
    Del { id: u64 },
}
/// How a file is replaced whole: written beside itself, then renamed.
pub type Save = fn(&Path, &[u8]) -> io::Result<()>;

/// Says whether the drive with this letter is left alone.
pub type Apart = fn(char) -> bool;
static APART: OnceLock<Apart> = OnceLock::new();
/// The program knows which drives it leaves alone, and says so before any
/// store is opened. Until then it is `D:`.
pub fn leave_alone(which: Apart) {
    let _ = APART.set(which);
}
/// The letter of a whole path on a lettered drive, with no step back up.
fn letter(path: &Path) -> Option<char> {
    let Some(Component::Prefix(p)) = path.components().next() else {
        return None;
    };
    let Prefix::Disk(letter) = p.kind() else {
        return None;
    };
    let whole = path.is_absolute() && !path.components().any(|p| p == Component::ParentDir);
    whole.then(|| char::from(letter).to_ascii_uppercase())
}
/// Whether a path may be read or written: a whole one, on a drive that is not
/// left alone.
pub fn allowed(path: &Path) -> bool {
    let apart = |l| APART.get().map_or(l == 'D', |apart| apart(l));
    letter(path).is_some_and(|l| !apart(l))
}
fn refused(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("{what} is refused"))
}
/// The whole index. Another program can hold it for a moment, a virus
/// scanner or a backup, and a Shelf that did not wait would stay shut until
/// the next start.
fn read_index(index: &Path) -> io::Result<Vec<u8>> {
    const HELD: [i32; 3] = [5, 32, 33];
    for _ in 0..20 {
        match fs::read(index) {
            Err(e) if e.raw_os_error().is_some_and(|code| HELD.contains(&code)) => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            done => return done,
        }
    }
    fs::read(index)
}
/// Add a line to an index of lines, in one write at the end of the file.
pub fn append_line(index: &Path, mut line: String) -> io::Result<()> {
    line.push('\n');
    let mut file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(index)?;
    // A line the disk had no room for ends nowhere, and would take this one
    // with it.
    let mut last = *b"\n";
    if file.seek(SeekFrom::End(-1)).is_ok() {
        file.read_exact(&mut last)?
    }
    if last != *b"\n" {
        line.insert(0, '\n')
    }
    file.write_all(line.as_bytes())
}
/// Whether a line of an index is whole, though this build cannot use it: a
/// newer one wrote it. Anything else was cut short by a crash.
pub fn whole(line: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Map<_, serde_json::Value>>(line).is_ok()
}
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
/// The start of a text, cut at a character and never longer than `bytes`.
pub fn snippet(text: &str, bytes: usize) -> &str {
    let text = text.trim();
    &text[..text.floor_char_boundary(bytes.min(text.len()))]
}
/// A title from a text: its first line with anything in it.
pub fn title_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty());
    line.unwrap_or("").chars().take(TITLE).collect()
}
/// The last id given out by this process. Two records made in the same
/// millisecond, on any threads, still get two ids.
static LAST: AtomicU64 = AtomicU64::new(0);
fn next_id() -> u64 {
    let now = now_ms();
    let mut last = LAST.load(Ordering::SeqCst);
    loop {
        let id = now.max(last + 1);
        match LAST.compare_exchange(last, id, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return id,
            Err(seen) => last = seen,
        }
    }
}

/// The part of a store a worker thread uses: it makes a record's folder and
/// adds its line to the index. It remembers nothing.
#[derive(Clone, Debug)]
pub struct Writer {
    root: PathBuf,
}
impl Writer {
    /// Read the entire capture history without compacting or writing to the
    /// live index. The Shelf itself only keeps the newest KEEP entries.
    pub fn captures(&self) -> io::Result<Vec<Artifact>> {
        if !allowed(&self.root) {
            return Err(refused("A store on this drive"));
        }
        let text = match read_index(&self.root.join(INDEX)) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let (live, _, _) = replay(&text);
        Ok(live
            .into_iter()
            .filter(|a| {
                matches!(a.kind, Kind::Shot | Kind::Clip) && a.file.as_deref().is_some_and(allowed)
            })
            .collect())
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn dir(&self, id: u64) -> PathBuf {
        self.root.join(id.to_string())
    }
    /// An id no record has, and its empty folder. The folder is the claim:
    /// it is made with a call that fails if it exists, so two processes
    /// that pick the same millisecond do not share one.
    pub fn reserve(&self) -> io::Result<(u64, PathBuf)> {
        fs::create_dir_all(&self.root)?;
        loop {
            let id = next_id();
            let dir = self.dir(id);
            match fs::create_dir(&dir) {
                Ok(()) => return Ok((id, dir)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
    fn append(&self, line: &Line) -> io::Result<()> {
        append_line(&self.root.join(INDEX), serde_json::to_string(line)?)
    }
    /// Add a finished record's line to the index.
    pub fn commit(&self, a: &Artifact) -> io::Result<()> {
        if a.file.as_deref().is_some_and(|f| !allowed(f)) {
            return Err(refused("A file on this drive"));
        }
        self.append(&Line::Add { a: a.clone() })
    }
    /// Make a record from a draft: its folder, then its line.
    pub fn add(&self, draft: Draft) -> io::Result<Artifact> {
        if draft.file.as_deref().is_some_and(|f| !allowed(f)) {
            return Err(refused("A file on this drive"));
        }
        let (id, _) = self.reserve()?;
        let a = Artifact {
            id,
            kind: draft.kind.unwrap_or(Kind::Note),
            at: draft.at.unwrap_or_else(now_ms),
            title: draft.title.chars().take(TITLE).collect::<String>().into(),
            text: snippet(&draft.text, SNIPPET).into(),
            file: draft.file,
            w: draft.w,
            h: draft.h,
            dur_ms: draft.dur_ms,
            parent: draft.parent,
            pinned: false,
            source_key: draft.source_key.map(Into::into),
            carry: None,
        };
        self.commit(&a)?;
        Ok(a)
    }
    /// Keep a text: the whole of it in `text.txt`, its start in the index.
    pub fn text(&self, text: &str, parent: Option<u64>) -> io::Result<Artifact> {
        let (id, dir) = self.reserve()?;
        let file = dir.join("text.txt");
        fs::write(&file, text)?;
        let a = Artifact {
            id,
            kind: Kind::Text,
            at: now_ms(),
            title: title_of(text).into(),
            text: snippet(text, SNIPPET).into(),
            file: Some(file),
            w: 0,
            h: 0,
            dur_ms: 0,
            parent,
            pinned: false,
            source_key: None,
            carry: None,
        };
        self.commit(&a)?;
        Ok(a)
    }
    /// Keep a voice transcript: full text in `text.txt`, snippet in the index.
    pub fn transcript(&self, text: &str, dur_ms: u32) -> io::Result<Artifact> {
        let (id, dir) = self.reserve()?;
        let file = dir.join("text.txt");
        fs::write(&file, text)?;
        let a = Artifact {
            id,
            kind: Kind::Transcript,
            at: now_ms(),
            title: title_of(text).into(),
            text: snippet(text, SNIPPET).into(),
            file: Some(file),
            w: 0,
            h: 0,
            dur_ms,
            parent: None,
            pinned: false,
            source_key: None,
            carry: None,
        };
        self.commit(&a)?;
        Ok(a)
    }
    /// Keep an assistant note: full text in `text.txt`, snippet in the index.
    pub fn note(&self, title: &str, body: &str) -> io::Result<Artifact> {
        self.answer(title, body, None)
    }
    pub fn answer(&self, title: &str, body: &str, parent: Option<u64>) -> io::Result<Artifact> {
        let (id, dir) = self.reserve()?;
        let file = dir.join("text.txt");
        fs::write(&file, body)?;
        let clean = title.trim();
        // The Shelf header stays short. Only long turns need a full question alongside the answer.
        if clean.chars().count() > TITLE {
            fs::write(dir.join("question.txt"), clean)?;
        }
        let heading = if clean.is_empty() {
            title_of(body)
        } else {
            clean.chars().take(TITLE).collect()
        };
        let a = Artifact {
            id,
            kind: Kind::Note,
            at: now_ms(),
            title: heading.into(),
            text: snippet(body, SNIPPET).into(),
            file: Some(file),
            w: 0,
            h: 0,
            dur_ms: 0,
            parent,
            pinned: false,
            source_key: None,
            carry: None,
        };
        self.commit(&a)?;
        Ok(a)
    }
}

/// The records, as the thread that owns them sees them.
pub struct Store {
    writer: Writer,
    /// The newest records, oldest first.
    rows: VecDeque<Artifact>,
    /// Records in the index, in memory or not.
    total: usize,
    /// Stable external origin keys across the whole index, for idempotent import.
    source_keys: Arc<HashSet<Box<str>>>,
}
/// Updates and duplicates overwrite a previous id only. A full scan of the
/// history for every Add made sign-in quadratic for a long-lived profile.
fn replay(text: &[u8]) -> (Vec<Artifact>, Vec<&[u8]>, usize) {
    let mut live = BTreeMap::new();
    let mut newer = Vec::new();
    let mut lines = 0;
    let split = text.split(|b| *b == b'\n').map(<[u8]>::trim_ascii);
    for line in split.filter(|l| !l.is_empty()) {
        lines += 1;
        match serde_json::from_slice::<Line>(line) {
            Ok(Line::Add { a }) => {
                live.insert(a.id, a);
            }
            Ok(Line::Edit { a }) => {
                if let Some(old) = live.get_mut(&a.id) {
                    *old = a;
                }
            }
            Ok(Line::Del { id }) => {
                live.remove(&id);
            }
            Err(_) if whole(line) => newer.push(line),
            Err(_) => {}
        }
    }
    (live.into_values().collect(), newer, lines)
}
impl Store {
    /// Open the store in `root`, reading its index and rewriting it without
    /// the lines that no longer count. A root that may not be used is
    /// refused before the disk is touched.
    pub fn open(root: &Path, save: Save) -> io::Result<Self> {
        Self::open_with(root, save, read_index)
    }
    /// Let the shell use its longer, shared startup retry budget on this
    /// read, without reading and discarding the entire index first.
    pub fn open_with(
        root: &Path,
        save: Save,
        read: fn(&Path) -> io::Result<Vec<u8>>,
    ) -> io::Result<Self> {
        if !allowed(root) {
            return Err(refused("A store on this drive"));
        }
        fs::create_dir_all(root)?;
        let index = root.join(INDEX);
        let text = match read(&index) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        let (mut live, newer, lines) = replay(&text);
        // A record whose file is nowhere it could ever be is not kept.
        live.retain(|a| a.file.as_deref().is_none_or(|f| letter(f).is_some()));
        let may = |a: &Artifact| a.file.as_deref().is_none_or(allowed);
        let (mut live, waits): (Vec<_>, Vec<_>) = live.into_iter().partition(may);
        if lines != live.len() + waits.len() + newer.len() {
            let mut out = Vec::with_capacity(text.len());
            for a in live.iter().chain(&waits) {
                serde_json::to_writer(&mut out, &Line::Add { a: a.clone() })?;
                out.push(b'\n')
            }
            for line in newer {
                out.extend_from_slice(line);
                out.push(b'\n')
            }
            save(&index, &out)?
        }
        let last = |of: &[Artifact]| of.last().map_or(0, |a| a.id);
        LAST.fetch_max(last(&live).max(last(&waits)), Ordering::SeqCst);
        let all = live.iter().chain(&waits);
        let source_keys: HashSet<Box<str>> = all.filter_map(|a| a.source_key.clone()).collect();
        let total = live.len();
        let rows = live.split_off(total.saturating_sub(KEEP)).into();
        Ok(Self {
            writer: Writer { root: root.into() },
            rows,
            total,
            source_keys: Arc::new(source_keys),
        })
    }
    /// A store of these records alone, kept nowhere, to draw a picture with.
    pub fn sample(rows: impl IntoIterator<Item = Artifact>) -> Self {
        let mut store = Self {
            writer: Writer {
                root: PathBuf::new(),
            },
            rows: VecDeque::new(),
            total: 0,
            source_keys: Arc::default(),
        };
        rows.into_iter().for_each(|a| store.insert(a));
        store
    }
    /// Whether an external import key is already recorded in this store.
    pub fn has_source_key(&self, key: &str) -> bool {
        self.source_keys.contains(key)
    }
    pub fn root(&self) -> &Path {
        &self.writer.root
    }
    /// A handle a worker thread can add records with.
    pub fn writer(&self) -> Writer {
        self.writer.clone()
    }
    /// Records in memory.
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    /// Records in the index.
    pub fn total(&self) -> usize {
        self.total
    }
    /// The records in memory, newest first.
    pub fn rows(&self) -> impl DoubleEndedIterator<Item = &Artifact> + ExactSizeIterator {
        self.rows.iter().rev()
    }
    pub fn get(&self, id: u64) -> Option<&Artifact> {
        self.rows.iter().find(|a| a.id == id)
    }
    /// The newest record made from `id`, of one kind.
    pub fn child(&self, id: u64, kind: Kind) -> Option<&Artifact> {
        self.rows().find(|a| a.parent == Some(id) && a.kind == kind)
    }
    /// Remember a record a `Writer` has already put in the index.
    pub fn insert(&mut self, a: Artifact) {
        if self.rows.iter().any(|x| x.id == a.id) {
            return;
        }
        if let Some(key) = &a.source_key {
            Arc::make_mut(&mut self.source_keys).insert(key.clone());
        }
        let at = self.rows.partition_point(|x| x.id < a.id);
        self.rows.insert(at, a);
        self.total += 1;
        while self.rows.len() > KEEP {
            self.rows.pop_front();
        }
    }
    /// Make a record and remember it.
    pub fn add(&mut self, draft: Draft) -> io::Result<Artifact> {
        let a = self.writer.add(draft)?;
        self.insert(a.clone());
        Ok(a)
    }
    /// Put a file on the Shelf. The file stays where it is: the record
    /// points at it. A file on a drive that may not be read is refused.
    pub fn add_file(&mut self, path: &Path) -> io::Result<Artifact> {
        if !allowed(path) {
            return Err(refused("A file on this drive"));
        }
        let name = path.file_name().unwrap_or(path.as_os_str());
        self.add(Draft {
            kind: Some(Kind::File),
            title: name.to_string_lossy().into_owned(),
            file: Some(path.into()),
            ..Default::default()
        })
    }
    /// Change a record. False if it is not in memory.
    pub fn edit(&mut self, id: u64, change: impl FnOnce(&mut Artifact)) -> io::Result<bool> {
        let Some(at) = self.rows.iter().position(|a| a.id == id) else {
            return Ok(false);
        };
        let mut a = self.rows[at].clone();
        change(&mut a);
        a.id = id;
        if a.file.as_deref().is_some_and(|f| !allowed(f)) {
            return Err(refused("A file on this drive"));
        }
        self.writer.append(&Line::Edit { a: a.clone() })?;
        self.rows[at] = a;
        Ok(true)
    }
    /// Delete a record and the folder it owns. A file it only points at is
    /// left alone. False if it is not in memory.
    pub fn delete(&mut self, id: u64) -> io::Result<bool> {
        let Some(at) = self.rows.iter().position(|a| a.id == id) else {
            return Ok(false);
        };
        self.writer.append(&Line::Del { id })?;
        if let Some(removed) = self.rows.remove(at) {
            if let Some(key) = removed.source_key {
                Arc::make_mut(&mut self.source_keys).remove(&key);
            }
        }
        self.total -= 1;
        // The folder is named by the id alone, inside the store.
        let _ = fs::remove_dir_all(self.writer.dir(id));
        Ok(true)
    }
    /// Delete a record by its id whether or not it is one of those in
    /// memory: Dictation history deletes a take's transcript however old it
    /// is. False if the store has no folder for it.
    pub fn forget(&mut self, id: u64) -> io::Result<bool> {
        if self.delete(id)? {
            return Ok(true);
        }
        let dir = self.writer.dir(id);
        if !dir.is_dir() {
            return Ok(false);
        }
        self.writer.append(&Line::Del { id })?;
        self.total = self.total.saturating_sub(1);
        let _ = fs::remove_dir_all(dir);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn save(path: &Path, data: &[u8]) -> io::Result<()> {
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, data)?;
        fs::rename(tmp, path)
    }
    /// A fresh folder under the workspace's `target`, on the system drive.
    fn root(name: &str) -> PathBuf {
        // Built without `..`, which `allowed` does not take.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap()
            .join("target")
            .join("artifacts-tests")
            .join(format!("{name}-{}", std::process::id()));
        assert!(allowed(&dir));
        let _ = fs::remove_dir_all(&dir);
        dir
    }
    fn lines(root: &Path) -> Vec<String> {
        fs::read_to_string(root.join(INDEX))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    fn note(title: &str) -> Draft {
        Draft {
            kind: Some(Kind::Note),
            title: title.into(),
            ..Default::default()
        }
    }
    #[test]
    fn captures_read_past_the_shelf_without_rewriting() {
        let root = root("capture-history");
        let mut store = Store::open(&root, save).unwrap();
        let mut first = store
            .add(Draft {
                kind: Some(Kind::Shot),
                file: Some(root.join("older.png")),
                ..Default::default()
            })
            .unwrap();
        let mut log = fs::read(root.join(INDEX)).unwrap();
        let mut add = |op: Line| {
            serde_json::to_writer(&mut log, &op).unwrap();
            log.push(b'\n');
        };
        first.title = "Edited".into();
        add(Line::Edit { a: first.clone() });
        for n in 1..=KEEP as u64 + 2 {
            let mut other = first.clone();
            other.id += n;
            other.kind = if n == 1 { Kind::Clip } else { Kind::Text };
            add(Line::Add { a: other });
        }
        add(Line::Del { id: first.id + 1 });
        // A late edit never resurrects a deleted record.
        let mut late = first.clone();
        late.id += 1;
        add(Line::Edit { a: late });
        log.extend_from_slice(b"{\"op\":\"unfinished");
        fs::write(root.join(INDEX), &log).unwrap();
        assert_eq!(store.writer().captures().unwrap(), [first.clone()]);
        assert_eq!(fs::read(root.join(INDEX)).unwrap(), log);
        let reloaded = Store::open(&root, save).unwrap();
        assert!(reloaded.get(first.id).is_none());
        assert_eq!(reloaded.writer().captures().unwrap(), [first]);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore = "Measures the same local index at several history sizes"]
    fn bench_history_open() {
        let root = root("history-speed");
        let mut store = Store::open(&root, save).unwrap();
        let mut row = store.add(note("test record")).unwrap();
        for count in [256, 5_000, 20_000] {
            let mut bytes = Vec::new();
            for id in 1..=count {
                row.id = id;
                serde_json::to_writer(&mut bytes, &Line::Add { a: row.clone() }).unwrap();
                bytes.push(b'\n');
            }
            fs::write(root.join(INDEX), bytes).unwrap();
            let mut samples = [0; 5];
            for time in &mut samples {
                let start = std::time::Instant::now();
                let reopened = Store::open(&root, save).unwrap();
                *time = start.elapsed().as_micros();
                assert_eq!(reopened.total(), count as usize);
            }
            samples.sort_unstable();
            eprintln!("{count} records, median {} us ({samples:?})", samples[2]);
        }
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn records_survive_a_reload() {
        let root = root("reload");
        let mut store = Store::open(&root, save).unwrap();
        assert!(store.is_empty());
        let shot = store
            .add(Draft {
                kind: Some(Kind::Shot),
                title: "Screenshot".into(),
                w: 5120,
                h: 1440,
                ..Default::default()
            })
            .unwrap();
        let text = store
            .writer()
            .text("Été à Zürich\nsecond line", Some(shot.id))
            .unwrap();
        store.insert(text.clone());
        let file = store
            .add_file(Path::new(r"C:\Windows\explorer.exe"))
            .unwrap();
        assert_eq!((file.kind, &*file.title), (Kind::File, "explorer.exe"));
        assert!(text.id > shot.id && file.id > text.id);
        assert_eq!(&*text.title, "Été à Zürich");
        assert_eq!(
            fs::read_to_string(text.file.as_ref().unwrap()).unwrap(),
            "Été à Zürich\nsecond line"
        );
        assert_eq!(store.child(shot.id, Kind::Text).unwrap().id, text.id);
        let before: Vec<Artifact> = store.rows().cloned().collect();
        assert_eq!(before[0].id, file.id);
        drop(store);
        let again = Store::open(&root, save).unwrap();
        assert_eq!(again.rows().cloned().collect::<Vec<_>>(), before);
        assert_eq!((again.len(), again.total()), (3, 3));
        assert_eq!(again.get(text.id).unwrap().parent, Some(shot.id));
        // Every line is one record: nothing was rewritten.
        assert_eq!(lines(&root).len(), 3);
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn opening_drops_dead_lines() {
        let root = root("compact");
        let mut store = Store::open(&root, save).unwrap();
        let ids: Vec<u64> = (0..5)
            .map(|i| store.add(note(&format!("Note {i}"))).unwrap().id)
            .collect();
        assert!(store.edit(ids[1], |a| a.pinned = true).unwrap());
        assert!(store.edit(ids[1], |a| a.title = "Renamed".into()).unwrap());
        assert!(store.delete(ids[3]).unwrap());
        assert!(!store.delete(ids[3]).unwrap());
        assert!(!store.edit(99, |_| {}).unwrap());
        assert!(!root.join(ids[3].to_string()).exists());
        assert!(root.join(ids[2].to_string()).is_dir());
        // Five adds, two edits, one delete.
        assert_eq!(lines(&root).len(), 8);
        // A line a crash cut short.
        fs::OpenOptions::new()
            .append(true)
            .open(root.join(INDEX))
            .unwrap()
            .write_all(b"{\"op\":\"add\",\"a\":{\"id\":7,\"ki")
            .unwrap();
        let kept: Vec<Artifact> = store.rows().cloned().collect();
        drop(store);
        let again = Store::open(&root, save).unwrap();
        assert_eq!(again.rows().cloned().collect::<Vec<_>>(), kept);
        assert_eq!(again.len(), 4);
        let a = again.get(ids[1]).unwrap();
        assert!(a.pinned && &*a.title == "Renamed");
        let written = lines(&root);
        assert_eq!(written.len(), 4);
        assert!(written.iter().all(|l| l.starts_with(r#"{"op":"add""#)));
        // Nothing is left of the rewrite but the index.
        assert!(!root.join("index.tmp").exists());
        // A second opening finds nothing to rewrite.
        let stamp = fs::metadata(root.join(INDEX)).unwrap().modified().unwrap();
        drop(again);
        Store::open(&root, save).unwrap();
        assert_eq!(
            fs::metadata(root.join(INDEX)).unwrap().modified().unwrap(),
            stamp
        );
        let _ = fs::remove_dir_all(&root);
    }
    /// A virus scanner has the index as Sable starts. The Shelf waits for it.
    #[test]
    fn a_held_index_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = root("held");
        let mut store = Store::open(&root, save).unwrap();
        store.add(note("Kept")).unwrap();
        drop(store);
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.join(INDEX))
            .unwrap();
        std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                drop(held)
            });
            assert_eq!(Store::open(&root, save).unwrap().len(), 1);
        });
        let _ = fs::remove_dir_all(&root);
    }
    /// Power goes, or the disk fills, in the middle of a line. What was
    /// whole is still there, and so is what comes after.
    #[test]
    fn a_line_cut_anywhere_costs_only_itself() {
        let root = root("cut");
        let mut store = Store::open(&root, save).unwrap();
        let first = store.add(note("Zürich")).unwrap().id;
        let whole = fs::read(root.join(INDEX)).unwrap();
        let letter = whole.iter().position(|b| *b == 0xc3).unwrap();
        // The disk took a part of the next line, up to half a letter.
        fs::OpenOptions::new()
            .append(true)
            .open(root.join(INDEX))
            .unwrap()
            .write_all(&whole[..=letter])
            .unwrap();
        // The same session goes on, and its next record is a line of its own.
        let second = store.add(note("After")).unwrap().id;
        drop(store);
        let again = Store::open(&root, save).unwrap();
        let ids: Vec<u64> = again.rows().rev().map(|a| a.id).collect();
        assert_eq!(ids, [first, second]);
        assert_eq!(lines(&root).len(), 2);
        // Zeros at the end, as a file system can leave after a power cut.
        fs::OpenOptions::new()
            .append(true)
            .open(root.join(INDEX))
            .unwrap()
            .write_all(&[0; 300])
            .unwrap();
        drop(again);
        assert_eq!(Store::open(&root, save).unwrap().len(), 2);
        let _ = fs::remove_dir_all(&root);
    }
    /// A record of a kind this build does not know is not shown, and is not
    /// thrown away either: the newer build that made it may come back.
    #[test]
    fn records_of_a_newer_build_are_kept() {
        let root = root("newer");
        let mut store = Store::open(&root, save).unwrap();
        let id = store.add(note("Known")).unwrap().id;
        let newer = [
            r#"{"op":"add","a":{"id":9,"kind":"Sketch","at":9,"title":"From later"}}"#,
            r#"{"op":"move","id":9,"to":4}"#,
        ];
        fs::OpenOptions::new()
            .append(true)
            .open(root.join(INDEX))
            .unwrap()
            .write_all(format!("{}\n", newer.join("\n")).as_bytes())
            .unwrap();
        // Something to rewrite the index for.
        store.edit(id, |a| a.pinned = true).unwrap();
        drop(store);
        for _ in 0..2 {
            let store = Store::open(&root, save).unwrap();
            assert_eq!((store.len(), store.total()), (1, 1));
            let kept = lines(&root);
            assert_eq!(kept.len(), 3);
            assert!(newer.iter().all(|l| kept.iter().any(|k| k == l)));
        }
        let _ = fs::remove_dir_all(&root);
    }
    /// The failing drive is refused by name, before anything is read: these
    /// calls never reach the disk.
    #[test]
    fn the_excluded_drive_is_refused() {
        for path in [
            r"D:\",
            r"d:\Sable\artifacts",
            r"\\?\D:\store",
            r"C:\Users\..\D",
            r"\\server\share\store",
            "relative",
            "",
        ] {
            assert!(!allowed(Path::new(path)), "{path}");
            let e = Store::open(Path::new(path), save).err().unwrap();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{path}")
        }
        assert!(allowed(Path::new(
            r"C:\Users\me\AppData\Local\Sable\artifacts"
        )));
        let root = root("refuse");
        let mut store = Store::open(&root, save).unwrap();
        for path in [r"D:\Photos\cat.png", r"d:\x", r"\\?\D:\y.txt", r"C:\a\..\b"] {
            let e = store.add_file(Path::new(path)).err().unwrap();
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{path}");
            let draft = Draft {
                kind: Some(Kind::File),
                file: Some(path.into()),
                ..Default::default()
            };
            assert!(store.writer().add(draft).is_err(), "{path}")
        }
        let id = store.add(note("Kept")).unwrap().id;
        assert!(store
            .edit(id, |a| a.file = Some(r"D:\moved.txt".into()))
            .is_err());
        assert!(store.get(id).unwrap().file.is_none());
        assert_eq!((store.len(), lines(&root).len()), (1, 1));
        // A file that was taken before its drive was left alone. Its record is
        // not loaded, and stays in the index for the day it may be again, also
        // when that is written anew. One on a server never was.
        fs::OpenOptions::new()
            .append(true)
            .open(root.join(INDEX))
            .unwrap()
            .write_all(
                br#"{"op":"add","a":{"id":5,"kind":"File","at":5,"title":"x","file":"D:\\x.png"}}
{"op":"add","a":{"id":6,"kind":"File","at":6,"title":"x","file":"\\\\server\\x.png"}}
"#,
            )
            .unwrap();
        drop(store);
        for _ in 0..2 {
            let again = Store::open(&root, save).unwrap();
            assert_eq!((again.len(), again.total()), (1, 1));
            let kept = lines(&root);
            let of = |text: &str| kept.iter().filter(|l| l.contains(text)).count();
            assert_eq!((kept.len(), of("D:"), of("server")), (2, 1, 0))
        }
        let _ = fs::remove_dir_all(&root);
    }
    /// Ids are the time in milliseconds, and never repeat: not within one
    /// millisecond, not across threads, and not where a folder of that name
    /// is already there.
    #[test]
    fn ids_do_not_collide() {
        let root = root("ids");
        let store = Store::open(&root, save).unwrap();
        let start = now_ms();
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let w = store.writer();
                std::thread::spawn(move || {
                    (0..40)
                        .map(|_| w.reserve().unwrap().0)
                        .collect::<Vec<u64>>()
                })
            })
            .collect();
        let mut ids: Vec<u64> = threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect();
        ids.sort_unstable();
        let count = ids.len();
        ids.dedup();
        assert_eq!((count, ids.len()), (160, 160));
        assert!(ids[0] >= start && ids.iter().all(|id| root.join(id.to_string()).is_dir()));
        // Another process has taken the next ids: the claim moves past them.
        let w = store.writer();
        let taken = LAST.load(Ordering::SeqCst).max(now_ms()) + 1;
        for id in taken..taken + 3 {
            fs::create_dir(root.join(id.to_string())).unwrap()
        }
        LAST.fetch_max(taken - 1, Ordering::SeqCst);
        let (id, dir) = w.reserve().unwrap();
        assert!(id >= taken + 3 && dir.is_dir());
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn memory_holds_the_newest() {
        let root = root("cap");
        let mut store = Store::open(&root, save).unwrap();
        let long = "word ".repeat(400);
        let mut ids = vec![];
        for i in 0..KEEP + 44 {
            let mut d = note(&format!("Note {i}"));
            d.text = long.clone();
            ids.push(store.add(d).unwrap().id)
        }
        assert_eq!((store.len(), store.total()), (KEEP, KEEP + 44));
        assert_eq!(store.rows().next().unwrap().id, *ids.last().unwrap());
        assert!(store.get(ids[43]).is_none() && store.get(ids[44]).is_some());
        assert!(store.rows().all(|a| a.text.len() <= SNIPPET));
        // What 256 records hold, strings included.
        let bytes: usize = store
            .rows()
            .map(|a| size_of::<Artifact>() + a.title.len() + a.text.len())
            .sum();
        assert!(bytes < 160 * 1024, "{bytes}");
        drop(store);
        let mut again = Store::open(&root, save).unwrap();
        assert_eq!((again.len(), again.total()), (KEEP, KEEP + 44));
        // The older records are still in the index.
        assert_eq!(lines(&root).len(), KEEP + 44);
        // A record out of memory and one in it are forgotten alike, once.
        let (old, new) = (ids[0], *ids.last().unwrap());
        assert!(again.get(old).is_none() && again.get(new).is_some());
        assert!(again.forget(old).unwrap() && again.forget(new).unwrap());
        assert!(!again.forget(old).unwrap() && !again.forget(new).unwrap());
        assert_eq!((again.len(), again.total()), (KEEP - 1, KEEP + 42));
        assert!(!again.writer().dir(old).exists() && !again.writer().dir(new).exists());
        drop(again);
        let again = Store::open(&root, save).unwrap();
        assert_eq!((again.len(), again.total()), (KEEP, KEEP + 42));
        assert!(again.rows().all(|a| a.id != old && a.id != new));
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn titles_and_snippets() {
        assert_eq!(title_of("\n  \n  First line  \nsecond"), "First line");
        assert_eq!(title_of(""), "");
        assert_eq!(title_of(&"é".repeat(300)).chars().count(), TITLE);
        assert_eq!(snippet("  héllo  ", 3), "hé");
        assert_eq!(snippet("abc", 99), "abc");
        let a = Artifact {
            id: 1,
            kind: Kind::Shot,
            at: 2,
            title: "t".into(),
            text: "".into(),
            file: None,
            w: 3,
            h: 4,
            dur_ms: 0,
            parent: None,
            pinned: false,
            source_key: None,
            carry: None,
        };
        assert_eq!(
            serde_json::to_string(&Line::Add { a }).unwrap(),
            r#"{"op":"add","a":{"id":1,"kind":"Shot","at":2,"title":"t","text":"","w":3,"h":4,"dur_ms":0,"pinned":false}}"#
        );
    }
}
