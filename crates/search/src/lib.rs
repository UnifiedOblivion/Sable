mod catalog;
mod corpus;
pub mod date;
mod eval;
use arc_swap::ArcSwap;
use arrayvec::{ArrayString, ArrayVec};
pub use catalog::TOGGLES;
pub use corpus::*;
pub use eval::*;
use nucleo_matcher::{Matcher, Utf32Str};
use std::sync::Arc;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
type Key = ArrayString<192>;
pub fn fold(text: &str) -> Key {
    let mut key = Key::new();
    for ch in text
        .trim()
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
    {
        if ch.is_alphanumeric() && key.try_push(ch).is_err() {
            break;
        }
    }
    key
}
fn mask(s: &str) -> u64 {
    s.bytes().fold(0, |a, b| a | 1 << (b % 64))
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    App,
    Settings,
    Toggle,
    File,
    Command,
    /// A screenshot, the text read from one, or a recording.
    Capture,
    Transcript,
    Note,
}
impl Kind {
    /// Rows that come from the artifact store. They sit at the end of the
    /// catalog, newest first, and are replaced whenever the store changes.
    pub fn artifact(self) -> bool {
        matches!(self, Kind::Capture | Kind::Transcript | Kind::Note)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfType {
    Image,
    Recording,
    Text,
    Transcript,
    Note,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub bytes: u64,
    pub modified_ms: Option<u64>,
}
#[derive(Clone)]
pub struct Entry {
    pub file_info: Option<Box<FileInfo>>,
    pub id: u32,
    pub title: Box<str>,
    pub kind: Kind,
    pub target: Box<str>,
    pub alias: Box<str>,
    pub synonym: Box<str>,
    shelf_type: Option<ShelfType>,
    key: Box<str>,
    initials: Box<str>,
    words: u64,
    bits: u64,
}
impl Entry {
    fn identity(&self) -> String {
        format!(
            "{:?}:{}:{}",
            self.kind,
            self.target,
            if self.kind == Kind::Toggle {
                &self.title
            } else {
                ""
            }
        )
    }
    pub fn new(id: u32, title: &str, kind: Kind, alias: &str, target: &str, synonym: &str) -> Self {
        let mut initials = String::new();
        let mut words = 0;
        let mut prev = ' ';
        let mut pos = 0;
        for ch in title.nfkd().filter(|c| !is_combining_mark(*c)) {
            if ch.is_alphanumeric() {
                if !prev.is_alphanumeric() || (prev.is_lowercase() && ch.is_uppercase()) {
                    initials.extend(ch.to_lowercase());
                    if pos < 64 {
                        words |= 1 << pos
                    }
                }
                pos += ch.to_lowercase().map(char::len_utf8).sum::<usize>()
            }
            prev = ch;
        }
        let key = fold(title);
        Self {
            id,
            title: title.into(),
            kind,
            target: target.into(),
            alias: fold(alias).as_str().into(),
            synonym: fold(synonym).as_str().into(),
            file_info: None,
            shelf_type: None,
            bits: mask(&key),
            key: key.as_str().into(),
            initials: initials.into(),
            words,
        }
    }
}
#[derive(Clone)]
pub struct CatalogSnapshot {
    pub rows: Vec<Entry>,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub id: u32,
    pub score: i32,
}
#[derive(Default, Clone, Copy)]
pub struct Signals {
    pub visits: u32,
    pub age_days: u32,
    pub context: u8,
    pub learned: u8,
    pub penalty: u8,
}
impl Signals {
    pub fn boost(self) -> i32 {
        let frequency = if self.visits == 0 {
            0.
        } else {
            (self.visits as f32 * 8.).min(80.) * 2f32.powf(-(self.age_days as f32) / 10.)
        };
        frequency.round() as i32 + self.context.min(35) as i32 + self.learned.min(50) as i32
            - self.penalty as i32
    }
}
pub type Hits = ArrayVec<Hit, 8>;
#[derive(Default, Clone, Copy, serde::Deserialize, serde::Serialize)]
struct Usage {
    visits: u32,
    #[serde(default)]
    last: u64,
    #[serde(default)]
    hours: [u16; 6],
    day: u32,
    #[serde(default)]
    queries: [u64; 4],
    process: u64,
}
pub fn timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn fingerprint(key: &str) -> u64 {
    key.bytes().fold(0xcbf29ce484222325u64, |a, b| {
        (a ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

pub struct Search {
    aliases: std::collections::HashMap<String, String>,
    usage: std::collections::HashMap<u32, Usage>,
    /// Use of what the catalog does not hold now: an app on a drive that is
    /// away, or one a scan missed. It is saved again, not forgotten.
    absent: std::collections::HashMap<String, Usage>,
    context: u64,
    pub catalog: ArcSwap<CatalogSnapshot>,
    matcher: Matcher,
    hay: Vec<char>,
    needle: Vec<char>,
    pub generation: u64,
    pub hits: Vec<Hit>,
    files: Vec<Entry>,
    position: usize,
    selected: Option<u32>,
    manual: bool,
    /// The selected row was only put there because nothing had matched.
    fallback: bool,
    snapshot: Arc<CatalogSnapshot>,
    /// Rank rows of these kinds only. Set while Search picks something to
    /// pin, so a setting or a command cannot crowd an app out of the results.
    pub scope: Option<&'static [Kind]>,
    pub shelf_type: Option<ShelfType>,
}
/// What can be pinned to the Dock: apps, and the folders the catalog lists
/// as files.
pub const PINNABLE: &[Kind] = &[Kind::App, Kind::File];
fn insert(hits: &mut Hits, hit: Hit) {
    if hits.is_full() && hits[7].score >= hit.score {
        return;
    }
    let pos = hits.partition_point(|h| h.score >= hit.score);
    if hits.is_full() {
        hits.pop();
    }
    hits.insert(pos, hit)
}
fn one_edit(a: &str, b: &str) -> bool {
    if a.len().abs_diff(b.len()) > 4 {
        return false;
    }
    let mut x = a.chars();
    let mut y = b.chars();
    loop {
        let l = x.next();
        let r = y.next();
        if l != r {
            // Two neighbours typed in the wrong order are one slip too.
            let (mut p, mut q) = (x.clone(), y.clone());
            if l.is_some() && l == q.next() && r == p.next() && p.eq(q) {
                return true;
            }
            return x.clone().eq(y.clone())
                || l.into_iter().chain(x.clone()).eq(y.clone())
                || x.eq(r.into_iter().chain(y));
        }
        if l.is_none() {
            return false;
        }
    }
}
/// Whether each word of the query starts a word of the name, in any order:
/// `code visual` and `vis cod` both name Visual Studio Code. Keys hold no
/// spaces, so the words are folded one by one before this is asked.
fn words_match(key: &str, starts: u64, words: &[Key]) -> bool {
    words.iter().all(|word| {
        key.match_indices(word.as_str())
            .any(|(i, _)| i == 0 || (i < 64 && starts & (1 << i) != 0))
    })
}
fn subseq(a: &str, b: &str) -> bool {
    let mut it = a.bytes();
    b.bytes().all(|c| it.any(|v| v == c))
}
/// Whether the query is the name cut short, as `vscode` and `ntpd` are. Its
/// letters begin with a word, stay in order, and go on in another word only
/// at the start of it. In Screenshot borders the letters of `shore` stand in
/// order too, but nobody who types them means that.
fn shortens(key: &str, starts: u64, q: &str) -> bool {
    let starts = u128::from(starts) | 1;
    // Where the letter before this one can stand, for every way to read it.
    let mut at = 0u128;
    for (n, letter) in q.bytes().enumerate() {
        let (mut next, mut before, mut word) = (0, n == 0, false);
        for (i, b) in key.bytes().take(128).enumerate() {
            let start = starts & (1 << i) != 0;
            word &= !start;
            if b == letter && (word || start && before) {
                next |= 1 << i
            }
            let here = at & (1 << i) != 0;
            word |= here;
            before |= here
        }
        if next == 0 {
            return false;
        }
        at = next
    }
    true
}
impl Search {
    pub fn new(data: CatalogSnapshot) -> Self {
        let snapshot = Arc::new(data);
        Self {
            aliases: Default::default(),
            usage: Default::default(),
            absent: Default::default(),
            context: 0,
            catalog: ArcSwap::new(snapshot.clone()),
            snapshot,
            matcher: Matcher::default(),
            hay: Vec::with_capacity(192),
            needle: Vec::with_capacity(192),
            generation: 0,
            hits: Vec::with_capacity(8),
            files: vec![],
            position: 0,
            selected: None,
            manual: false,
            fallback: false,
            scope: None,
            shelf_type: None,
        }
    }
    pub fn entry(&self, id: u32) -> Option<&Entry> {
        if id as usize >= self.snapshot.rows.len() && !self.files.is_empty() {
            return self.files.get(id as usize - self.snapshot.rows.len());
        }
        self.snapshot
            .rows
            .get(id as usize)
            .filter(|e| e.id == id)
            .or_else(|| self.snapshot.rows.iter().find(|e| e.id == id))
    }

    pub fn visits(&self, id: u32) -> u32 {
        self.usage.get(&id).map_or(0, |u| u.visits)
    }
    pub fn save(&self) -> Vec<u8> {
        let mut usage = self.absent.clone();
        usage.extend(
            self.usage
                .iter()
                .filter_map(|(id, u)| self.entry(*id).map(|e| (e.identity(), *u))),
        );
        serde_json::to_vec_pretty(&serde_json::json!({"usage":usage,"aliases":self.aliases}))
            .unwrap_or_default()
    }
    pub fn restore(&mut self, bytes: &[u8]) {
        #[derive(serde::Deserialize, Default)]
        #[serde(default)]
        struct State {
            usage: std::collections::HashMap<String, serde_json::Value>,
            aliases: std::collections::HashMap<String, serde_json::Value>,
        }
        // One entry this build cannot read costs only itself.
        fn known<T: serde::de::DeserializeOwned>(
            all: std::collections::HashMap<String, serde_json::Value>,
        ) -> std::collections::HashMap<String, T> {
            all.into_iter()
                .filter_map(|(k, v)| Some((k, serde_json::from_value(v).ok()?)))
                .collect()
        }
        let state: State = serde_json::from_slice(bytes).unwrap_or_default();
        self.aliases = known(state.aliases);
        let mut usage = known::<Usage>(state.usage);
        self.usage.clear();
        let mut found = vec![];
        let mut data = self.catalog.load_full();
        for e in &mut Arc::make_mut(&mut data).rows {
            let key = e.identity();
            if let Some(alias) = self.aliases.get(&key) {
                e.alias = fold(alias).as_str().into()
            }
            if let Some(u) = usage.get(&key) {
                self.usage.insert(e.id, *u);
                found.push(key)
            }
        }
        for key in found {
            usage.remove(&key);
        }
        self.absent = usage;
        self.snapshot = data.clone();
        self.catalog.store(data);
    }
    pub fn alias(&mut self, id: u32, text: &str) {
        if let Some(e) = self.entry(id) {
            let key = e.identity();
            if fold(text).is_empty() {
                return;
            }
            self.aliases.insert(key, text.to_owned());
            self.restore(&self.save());
        }
    }
    pub fn set_context(&mut self, process: u64) {
        self.context = process
    }
    pub fn remember(&mut self, text: &str, day: u32) {
        if let Some(id) = self.enter() {
            self.record(id, text, day)
        }
    }
    /// Replace the artifact rows at the end of the catalog. `items` come
    /// newest first: a row's kind, its title, and the artifact's id, which
    /// becomes the row's target. The new snapshot is swapped in whole, so a
    /// query never sees half of it and ranks it without allocating.
    pub fn set_artifacts<'a>(&mut self, items: impl IntoIterator<Item = (Kind, &'a str, u64)>) {
        self.index_shelf(
            items
                .into_iter()
                .map(|(kind, title, id)| (kind, title, id, None, "")),
        )
    }
    /// Index only the local snippets already retained on the Shelf.
    pub fn index_shelf<'a>(
        &mut self,
        items: impl IntoIterator<Item = (Kind, &'a str, u64, Option<ShelfType>, &'a str)>,
    ) {
        let mut data = self.catalog.load_full();
        let rows = &mut Arc::make_mut(&mut data).rows;
        let keep = rows
            .iter()
            .position(|e| e.kind.artifact())
            .unwrap_or(rows.len());
        rows.truncate(keep);
        for (kind, title, id, media, body) in items {
            if kind.artifact() {
                let row = rows.len() as u32;
                let mut e = Entry::new(row, title, kind, "", &id.to_string(), "");
                e.shelf_type = media;
                e.synonym = body
                    .chars()
                    .take(2048)
                    .nfkd()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect::<String>()
                    .into();
                rows.push(e)
            }
        }
        // Results that pointed past the fixed rows no longer name the same
        // thing: file results are numbered after the catalog, and the old
        // artifact rows are gone.
        self.files.clear();
        self.hits.retain(|h| (h.id as usize) < keep);
        if self.selected.is_some_and(|id| id as usize >= keep) {
            self.selected = self.hits.first().map(|h| h.id)
        }
        self.position = self
            .hits
            .iter()
            .position(|h| Some(h.id) == self.selected)
            .unwrap_or(0);
        self.snapshot = data.clone();
        self.catalog.store(data);
    }
    pub fn record(&mut self, id: u32, text: &str, day: u32) {
        // A file or an artifact has no place of its own in the catalog: its
        // row number belongs to whatever is there next.
        if self
            .entry(id)
            .is_some_and(|e| e.kind != Kind::File && !e.kind.artifact())
        {
            let u = self.usage.entry(id).or_default();
            u.visits = u.visits.saturating_add(1);
            u.day = day;
            u.last = timestamp();
            let slot = (u.last / 14400 % 6) as usize;
            u.hours[slot] = u.hours[slot].saturating_add(1);
            u.process = self.context;
            let query = fingerprint(&fold(text));
            if !text.is_empty() && !u.queries.contains(&query) {
                u.queries.rotate_right(1);
                u.queries[0] = query
            }
        }
    }
    pub fn sections(
        &mut self,
        suggested: bool,
        recent: bool,
        controls: &[u32],
        day: u32,
    ) -> Vec<&'static str> {
        let mut rows = vec![];
        let mut names = vec![];
        let slot = (timestamp() / 14400 % 6) as usize;
        let mut choices: Vec<_> = self
            .snapshot
            .rows
            .iter()
            .filter(|e| matches!(e.kind, Kind::App | Kind::Command))
            .filter(|e| self.scope.is_none_or(|kinds| kinds.contains(&e.kind)))
            .collect();
        let mut add = |id, name| {
            rows.push(Hit { id, score: 0 });
            names.push(name)
        };
        if suggested {
            choices.sort_by_key(|e| {
                std::cmp::Reverse(self.usage.get(&e.id).map_or(0, |u| {
                    Signals {
                        age_days: day.saturating_sub(u.day),
                        visits: u.visits,
                        context: u.hours[slot].min(7) as u8 * 5,
                        ..Default::default()
                    }
                    .boost()
                }))
            });
            for e in choices.iter().take(2) {
                add(e.id, "SUGGESTED")
            }
        }
        if recent {
            choices.sort_by_key(|e| std::cmp::Reverse(self.last_opened(e.id)));
            for e in choices
                .iter()
                .filter(|e| self.last_opened(e.id) > 0)
                .take(5)
            {
                add(e.id, "RECENTLY OPENED")
            }
        }
        for id in controls {
            add(*id, "QUICK CONTROLS")
        }
        let mut apps: Vec<_> = self
            .snapshot
            .rows
            .iter()
            .filter(|e| e.kind == Kind::App)
            .collect();
        apps.sort_by_cached_key(|e| e.title.to_lowercase());
        for e in apps {
            add(e.id, "APPLICATIONS")
        }
        for e in &self.snapshot.rows {
            if e.kind == Kind::Command && self.scope.is_none() {
                add(e.id, "SUITE & WEB")
            }
            // Folders are listed while one is being picked to pin.
            if e.kind == Kind::File && self.scope.is_some_and(|kinds| kinds.contains(&Kind::File)) {
                add(e.id, "FOLDERS")
            }
        }
        self.hits = rows;
        self.position = 0;
        self.selected = self.hits.first().map(|h| h.id);
        names
    }
    pub fn last_opened(&self, id: u32) -> u64 {
        self.usage.get(&id).map_or(0, |u| u.last)
    }
    pub fn file_count(&self) -> usize {
        self.files.len()
    }
    pub fn add_file(&mut self, generation: u64, name: &str, path: &str, crumb: &str) {
        self.add_file_with_info(generation, name, path, crumb, None)
    }
    pub fn add_file_with_info(
        &mut self,
        generation: u64,
        name: &str,
        path: &str,
        crumb: &str,
        info: Option<FileInfo>,
    ) {
        if generation != self.generation
            || self.scope.is_some_and(|kinds| !kinds.contains(&Kind::File))
            || self.files.iter().any(|e| e.target.as_ref() == path)
        {
            return;
        }
        let id = (self.snapshot.rows.len() + self.files.len()) as u32;
        let mut e = Entry::new(id, name, Kind::File, "", path, "");
        e.synonym = crumb.into();
        e.file_info = info.map(Box::new);
        self.files.push(e);
        self.hits.push(Hit { id, score: 0 });
        self.selected.get_or_insert(id);
    }
    /// Put catalog rows after every other result, in this order, adding those
    /// that did not rank. The selection stays on the row it was on, and
    /// ranking is untouched. The one exception are these rows themselves:
    /// chosen only because nothing else had matched yet, they give way to
    /// the first real match.
    pub fn pin_last(&mut self, ids: &[u32]) {
        self.hits.retain(|h| !ids.contains(&h.id));
        let alone = self.hits.is_empty();
        self.hits.extend(ids.iter().map(|&id| Hit { id, score: 0 }));
        if self.fallback && !self.manual {
            self.selected = None
        }
        self.fallback = self.selected.is_none() && alone;
        self.selected = self.selected.or(self.hits.first().map(|h| h.id));
        self.find_selected()
    }
    /// Put a catalog row before every other result, and choose it unless the
    /// person has chosen another.
    pub fn pin_first(&mut self, id: u32) {
        self.hits.retain(|h| h.id != id);
        self.hits.insert(0, Hit { id, score: 0 });
        if !self.manual {
            (self.selected, self.fallback) = (Some(id), false)
        }
        self.find_selected()
    }
    fn find_selected(&mut self) {
        self.position = self
            .hits
            .iter()
            .position(|h| Some(h.id) == self.selected)
            .unwrap_or(0)
    }
    pub fn personalized(&mut self, text: &str, day: u32) {
        if self.usage.is_empty() {
            return self.query(text);
        }
        let key = fingerprint(&fold(text));
        let process = self.context;
        let usage = std::mem::take(&mut self.usage);
        self.rank(text, |id| match usage.get(&id) {
            None => Signals::default(),
            Some(u) => Signals {
                visits: u.visits,
                age_days: day.saturating_sub(u.day),
                context: if process != 0 && process == u.process {
                    35
                } else {
                    0
                },
                learned: if u.queries.contains(&key) { 50 } else { 0 },
                penalty: 0,
            },
        });
        self.usage = usage
    }
    pub fn query(&mut self, text: &str) {
        self.rank(text, |_| Signals::default())
    }
    /// Opening a category with no query browses the whole category, independent
    /// of the ranked result limit. Preserve newest-first Shelf order.
    pub fn browse(&mut self, kinds: &'static [Kind]) {
        self.scope = Some(kinds);
        self.generation = self
            .generation
            .checked_add(1)
            .expect("generation exhausted");
        self.snapshot = self.catalog.load_full();
        self.files.clear();
        self.hits.clear();
        let mut rows: Vec<_> = self
            .snapshot
            .rows
            .iter()
            .filter(|e| {
                kinds.contains(&e.kind) && self.shelf_type.is_none_or(|k| e.shelf_type == Some(k))
            })
            .collect();
        if !kinds.iter().any(|k| k.artifact()) {
            rows.sort_by_cached_key(|e| (e.kind as u8, e.title.to_lowercase()));
        }
        self.hits
            .extend(rows.into_iter().map(|e| Hit { id: e.id, score: 0 }));
        self.selected = self.hits.first().map(|h| h.id);
        self.position = 0;
        self.manual = false;
    }
    pub fn rank(&mut self, text: &str, signals: impl Fn(u32) -> Signals) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("generation exhausted");
        self.snapshot = self.catalog.load_full();
        let q = fold(text);
        let bits = mask(&q);
        let mut hits = Hits::new();
        let needle = Utf32Str::new(&q, &mut self.needle);
        let ascii = q.is_ascii();
        // More words than this name nothing a catalog holds.
        let words: ArrayVec<Key, 4> = text
            .split_whitespace()
            .take(4)
            .map(fold)
            .filter(|w| !w.is_empty())
            .collect();
        let mut strong = 0;
        let scope = self.scope;
        let filter = self.shelf_type;
        let outside = |e: &Entry| {
            scope.is_some_and(|kinds| !kinds.contains(&e.kind))
                || filter.is_some_and(|k| e.shelf_type != Some(k))
        };
        for e in &self.snapshot.rows {
            if outside(e) {
                continue;
            }
            let k = &*e.key;
            let base = if q.is_empty() {
                if hits.is_full() {
                    break;
                }
                1
            } else if *e.alias == *q {
                1500
            } else if k == q.as_str() {
                1250
            } else if e.kind.artifact() && scope.is_some() && e.synonym.contains(q.as_str()) {
                740
            } else if !e.kind.artifact() && *e.synonym == *q {
                1180
            } else if bits & !e.bits != 0 || k.len() < q.len() {
                continue;
            } else if k.starts_with(q.as_str()) {
                1020
            } else if let Some(i) = k.find(q.as_str()) {
                if i < 64 && e.words & (1 << i) != 0 {
                    940
                } else if *e.initials == *q {
                    890
                } else {
                    780
                }
            } else if *e.initials == *q {
                890
            } else if words.len() > 1 && words_match(k, e.words, &words) {
                760
            } else if e.kind.artifact() {
                // A name may be shortened. A dictation or a note is a whole
                // sentence, and nearly any letters stand in one in order. The
                // words have to be in it. Where they start is not known in a
                // language that puts no spaces, nor far into a long text. One
                // plain letter is no word to look for.
                let inside = |w: &Key| w.len() > 1 && k.contains(w.as_str());
                if words.len() < 2 || !words.iter().all(inside) {
                    continue;
                }
                610
            } else if hits.is_full() && hits[7].score >= 620 + 80 + 35 + 50 {
                // Even the maximum personalization boost cannot displace the last result.
                continue;
            } else {
                // ASCII cannot match a UTF-8 continuation byte. Only existence matters
                // for this fixed score, so avoid a second fuzzy scoring pass.
                let matched = if ascii {
                    let mut hay = k.bytes();
                    q.bytes().all(|b| hay.any(|v| v == b))
                } else {
                    subseq(k, &q)
                        && self
                            .matcher
                            .fuzzy_match(Utf32Str::new(k, &mut self.hay), needle)
                            .is_some()
                };
                if !matched || !shortens(k, e.words, &q) {
                    continue;
                }
                620
            };
            if base >= 780 {
                strong += 1
            }
            insert(
                &mut hits,
                Hit {
                    id: e.id,
                    score: base + signals(e.id).boost(),
                },
            );
        }
        if strong < 3 && q.chars().count() >= 4 {
            for e in &self.snapshot.rows {
                if !outside(e)
                    && (bits & !e.bits).count_ones() <= 4
                    && one_edit(&e.key, &q)
                    && !hits.iter().any(|h| h.id == e.id)
                {
                    insert(
                        &mut hits,
                        Hit {
                            id: e.id,
                            score: 510 + signals(e.id).boost(),
                        },
                    );
                }
            }
        }
        if !self.manual && !q.is_empty() {
            if let Some(i) = hits
                .iter()
                .position(|h| Some(h.id) == self.selected && hits[0].score - h.score < 35)
            {
                hits[..=i].rotate_right(1)
            }
        }
        self.manual = false;
        self.fallback = false;
        self.selected = hits.first().map(|h| h.id);
        self.files.clear();
        self.position = 0;
        self.hits.clear();
        self.hits.extend_from_slice(&hits);
    }
    pub fn navigate(&mut self, delta: isize) {
        if self.hits.is_empty() {
            return;
        }
        let i = self.index();
        self.position = (i as isize + delta).rem_euclid(self.hits.len() as isize) as usize;
        self.selected = Some(self.hits[self.position].id);
        self.manual = true
    }
    pub fn index(&self) -> usize {
        self.position
    }
    pub fn enter(&self) -> Option<u32> {
        self.selected
    }
    pub fn merge(&mut self, generation: u64, late: &[Hit]) {
        if generation != self.generation {
            return;
        }
        for h in late {
            if self.entry(h.id).is_some() && !self.hits.iter().any(|r| r.id == h.id) {
                self.hits.push(*h)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restored_by_identity() {
        let mut search = Search::new(CatalogSnapshot::live(vec![]));
        search.query("wifi");
        let id = search.enter().unwrap();
        search.remember("wifi", 7);
        search.alias(id, "router");
        let mut second = Search::new(CatalogSnapshot::live(vec![Entry::new(
            0,
            "Foo",
            Kind::App,
            "",
            "foo",
            "",
        )]));
        second.restore(&search.save());
        second.query("router");
        assert_eq!(second.enter(), Some(id + 1));
        assert_eq!(second.visits(id + 1), 1);
        second.restore(b"{bad");
        assert_eq!(second.visits(id + 1), 0)
    }
    /// A drive is away when Sable starts, and comes back later. What Search
    /// learned of its apps outlives the saves in between, and one damaged
    /// entry takes no other with it.
    #[test]
    fn use_of_an_absent_app_is_not_forgotten() {
        let foo = || Entry::new(0, "Foo", Kind::App, "", "foo", "");
        let catalog = |rows| Search::new(CatalogSnapshot::live(rows));
        let mut search = catalog(vec![foo()]);
        search.query("foo");
        search.remember("foo", 7);
        let mut saved: serde_json::Value = serde_json::from_slice(&search.save()).unwrap();
        saved["usage"]["App:bad:"] = "damaged".into();
        saved["aliases"]["App:bad:"] = 7.into();
        let mut away = catalog(vec![]);
        away.restore(&serde_json::to_vec(&saved).unwrap());
        away.restore(&away.save());
        let mut back = catalog(vec![foo()]);
        back.restore(&away.save());
        assert_eq!(back.visits(0), 1);
        // Counted once more, not twice.
        back.query("foo");
        back.remember("foo", 8);
        back.restore(&back.save());
        assert_eq!(back.visits(0), 2)
    }
    /// While Search picks an app to pin it ranks apps and folders only: no
    /// setting, toggle or command takes one of the eight places, however
    /// well it matches, and the home list holds nothing else either.
    #[test]
    fn pin_scope_ranks_apps_only() {
        let mut apps: Vec<_> = ["Wireless Display", "Settings Helper", "Blender"]
            .iter()
            .enumerate()
            .map(|(i, name)| Entry::new(i as u32, name, Kind::App, "", name, ""))
            .collect();
        // A folder is in the catalog as a file.
        apps.push(Entry::new(3, "Documents", Kind::File, "", "Documents", ""));
        let mut s = Search::new(CatalogSnapshot::live(apps));
        let kinds = |s: &Search| -> Vec<Kind> {
            s.hits.iter().map(|h| s.entry(h.id).unwrap().kind).collect()
        };
        let pinnable = |k: &Kind| PINNABLE.contains(k);
        // Unscoped, the built-in rows rank beside the apps.
        s.query("wi");
        assert!(!kinds(&s).iter().all(pinnable));
        s.scope = Some(PINNABLE);
        for q in ["wi", "set", "doc", "s", "wifi", "blutooth", "dark", "e", ""] {
            s.query(q);
            assert!(kinds(&s).iter().all(pinnable), "{q}");
        }
        s.query("doc");
        assert_eq!(kinds(&s), [Kind::File]);
        let title = |s: &Search| s.entry(s.enter().unwrap()).unwrap().title.to_string();
        s.query("wi");
        assert_eq!(title(&s), "Wireless Display");
        s.query("set");
        assert_eq!(title(&s), "Settings Helper");
        // A typo still finds the app, and only the app.
        s.query("blendr");
        assert_eq!(title(&s), "Blender");
        assert_eq!(s.hits.len(), 1);
        // A query only a setting answers finds nothing to pin.
        s.query("bluetooth");
        assert!(s.hits.is_empty() && s.enter().is_none());
        // The home list: applications, then folders, and nothing else.
        let names = s.sections(true, true, &[], 0);
        assert!(names
            .iter()
            .all(|n| ["SUGGESTED", "APPLICATIONS", "FOLDERS"].contains(n)));
        assert!(kinds(&s).iter().all(pinnable));
        assert_eq!(names.iter().filter(|n| **n == "APPLICATIONS").count(), 3);
        assert_eq!(names.iter().filter(|n| **n == "FOLDERS").count(), 1);
        // Leaving pin mode brings every kind back.
        s.scope = None;
        s.query("bluetooth");
        assert!(!s.hits.is_empty());
        assert!(s.sections(false, false, &[], 0).contains(&"SUITE & WEB"));
    }
    /// Artifact rows are found by title, rank after a fixed row that matches
    /// as well, keep newest first among themselves, and are replaced whole.
    #[test]
    fn artifacts_rank_after_the_fixed_rows() {
        let apps = ["Invoice Maker", "Blender"]
            .iter()
            .enumerate()
            .map(|(i, name)| Entry::new(i as u32, name, Kind::App, "", name, ""))
            .collect();
        let mut s = Search::new(CatalogSnapshot::live(apps));
        let fixed = s.snapshot.rows.len();
        let top = |s: &Search, n: usize| {
            let e = s.entry(s.hits[n].id).unwrap();
            (e.kind, e.target.to_string())
        };
        s.set_artifacts([
            (Kind::Capture, "Screenshot 10.32", 1700000000003),
            (Kind::Capture, "Screenshot 10.31", 1700000000002),
            (
                Kind::Capture,
                "Invoice 4821 is due on Friday",
                1700000000001,
            ),
            (Kind::Transcript, "Standup with the team", 9),
            (Kind::Note, "Blender shortcuts", 8),
            (Kind::Note, "会議は明日の午後", 10),
            // Not an artifact kind: left out.
            (Kind::File, "report.pdf", 7),
        ]);
        assert_eq!(s.snapshot.rows.len(), fixed + 6);
        // Every row's id is still its place, so a hit resolves in one step.
        assert!(s
            .snapshot
            .rows
            .iter()
            .enumerate()
            .all(|(i, e)| e.id as usize == i));
        s.query("standup");
        assert_eq!(top(&s, 0), (Kind::Transcript, "9".into()));
        // The same match on an app and on an artifact: the app is first.
        s.query("invoice");
        assert_eq!(top(&s, 0).0, Kind::App);
        assert_eq!(top(&s, 1), (Kind::Capture, "1700000000001".into()));
        s.query("blender");
        assert_eq!(top(&s, 0).0, Kind::App);
        assert_eq!(top(&s, 1), (Kind::Note, "8".into()));
        // A command that answers "screenshot" outranks pictures named so, a
        // setting that starts with the word comes before them too, and the
        // pictures keep newest first.
        s.query("screenshot");
        assert_eq!(top(&s, 0), (Kind::Command, "screen".into()));
        assert_eq!(top(&s, 1).0, Kind::Settings);
        assert_eq!(top(&s, 2), (Kind::Capture, "1700000000003".into()));
        assert_eq!(top(&s, 3), (Kind::Capture, "1700000000002".into()));
        // Letters that only happen to stand in a sentence find nothing: here
        // the i, the d and the f of three words.
        s.query("idf");
        assert!(s
            .hits
            .iter()
            .all(|h| !s.entry(h.id).unwrap().kind.artifact()));
        s.query("due friday");
        assert_eq!(top(&s, 0), (Kind::Capture, "1700000000001".into()));
        // Both words are in it, and no space says where the second starts.
        s.query("会議 明日");
        assert_eq!(top(&s, 0), (Kind::Note, "10".into()));
        // Two letters are no words.
        s.query("e m");
        assert!(s
            .hits
            .iter()
            .all(|h| s.entry(h.id).unwrap().target.as_ref() != "9"));
        s.query("4821");
        assert_eq!(top(&s, 0), (Kind::Capture, "1700000000001".into()));
        // Opening one is not remembered against its row number.
        let id = s.enter().unwrap();
        s.remember("4821", 3);
        assert_eq!(s.visits(id), 0);
        // The commands are the real captures now.
        for (q, title) in [
            ("capture", "Capture Region"),
            ("screen", "Capture Screen"),
            ("ocr", "Capture Text (OCR)"),
        ] {
            s.query(q);
            assert_eq!(s.entry(s.hits[0].id).unwrap().title.as_ref(), title);
        }
        // A new list replaces the old one, and what was selected in the old
        // one is let go.
        s.query("standup");
        s.set_artifacts([(Kind::Capture, "Receipt", 11)]);
        assert_eq!(s.snapshot.rows.len(), fixed + 1);
        assert!(s.hits.is_empty() && s.enter().is_none());
        s.query("standup");
        assert!(s.hits.is_empty());
        s.query("receipt");
        assert_eq!(top(&s, 0), (Kind::Capture, "11".into()));
        s.set_artifacts([]);
        assert_eq!(s.snapshot.rows.len(), fixed);
        assert!(!s.snapshot.rows.iter().any(|e| e.kind.artifact()));
        // Usage of the fixed rows survives all of it.
        s.query("blender");
        s.remember("blender", 4);
        let blender = s.enter().unwrap();
        s.set_artifacts([(Kind::Note, "Later", 12)]);
        assert_eq!(s.visits(blender), 1);
        s.restore(&s.save());
        assert_eq!(s.visits(blender), 1);
        assert_eq!(s.snapshot.rows.len(), fixed + 1);
    }
    #[test]
    fn folding() {
        assert_eq!(fold("Été ПРИВЕТ").as_str(), "eteпривет");
        assert!(one_edit("mañana", "manana"));
        assert!(!one_edit("abc", "ayz"));
        // Two letters in the wrong order, at either end or in the middle.
        for slip in ["dsiplay", "idsplay", "displya"] {
            assert!(one_edit("display", slip), "{slip}")
        }
        assert!(!one_edit("display", "dspilay") && !one_edit("abcd", "badc"));
        assert!(!one_edit("same", "same"))
    }
    /// The words of a query find a name in any order, below a name that
    /// holds the query as typed and above scattered letters.
    #[test]
    fn words_match_in_any_order() {
        let names = [
            "Visual Studio Code",
            "Studio One",
            "Code Studio Visualizer",
            "Recovered odes",
        ];
        let apps = names
            .iter()
            .enumerate()
            .map(|(i, name)| Entry::new(i as u32, name, Kind::App, "", name, ""))
            .collect();
        let mut s = Search::new(CatalogSnapshot::live(apps));
        let top = |s: &mut Search, q: &str| {
            s.query(q);
            s.enter().map(|id| s.entry(id).unwrap().title.to_string())
        };
        assert_eq!(top(&mut s, "code vis").as_deref(), Some(names[0]));
        assert_eq!(top(&mut s, "vis cod").as_deref(), Some(names[0]));
        // As typed it is a prefix, so that name comes first.
        assert_eq!(top(&mut s, "code stu").as_deref(), Some(names[2]));
        assert_eq!(top(&mut s, "studio ").as_deref(), Some(names[1]));
        // Every word must start one. "de" starts none here.
        s.query("visual de");
        assert!(s.hits.iter().all(|h| h.score < 760));
        // A slip of two neighbouring letters still finds a setting.
        s.query("dsiplay");
        assert_eq!(
            s.entry(s.enter().unwrap()).unwrap().title.as_ref(),
            "Display"
        );
    }
    /// A name cut short is found. Letters that only happen to stand in a name
    /// are not: they put a setting above the files that begin with the word.
    #[test]
    fn scattered_letters_are_no_match() {
        let names = [
            "Screenshot borders",
            "Visual Studio Code",
            "Notepad",
            "foobar2000",
            "Bluetooth settings",
            "Élan vital",
        ];
        let rows = names
            .iter()
            .enumerate()
            .map(|(i, name)| Entry::new(i as u32, name, Kind::Settings, "", name, ""))
            .collect();
        let mut s = Search::new(CatalogSnapshot::live(rows));
        let mut top = |q: &str| {
            s.query(q);
            s.enter().map(|id| s.entry(id).unwrap().title.to_string())
        };
        for (q, name) in [
            ("vscode", 1),
            ("vstudio", 1),
            ("ntpd", 2),
            ("fb2000", 3),
            ("btset", 4),
            ("scrbord", 0),
            ("elvit", 5),
        ] {
            assert_eq!(top(q).as_deref(), Some(names[name]), "{q}")
        }
        for q in ["shore", "sudoe", "tooting", "eebor"] {
            assert_eq!(top(q), None, "{q}")
        }
        // The file it was typed for leads.
        s.query("shore");
        s.add_file(s.generation, "shoreline.pdf", "c:/shoreline.pdf", "");
        let first = s.enter().and_then(|id| s.entry(id)).unwrap();
        assert_eq!(first.title.as_ref(), "shoreline.pdf");
    }
    /// Exact, then prefix, then the start of a word, then anywhere. Use
    /// lifts a name past the next tier only when it has been learned.
    #[test]
    fn tiers_hold_against_frequency() {
        let names = ["Notes", "Notebook", "Field Notes", "Keynotes"];
        let apps = names
            .iter()
            .rev()
            .enumerate()
            .map(|(i, name)| Entry::new(i as u32, name, Kind::App, "", name, ""))
            .collect();
        let mut s = Search::new(CatalogSnapshot::live(apps));
        let order = |s: &Search| -> Vec<String> {
            s.hits
                .iter()
                .filter_map(|h| s.entry(h.id))
                .filter(|e| e.kind == Kind::App)
                .map(|e| e.title.to_string())
                .collect()
        };
        s.query("notes");
        assert_eq!(order(&s), ["Notes", "Field Notes", "Keynotes"]);
        // Forty opens of the weakest match never pass the exact name.
        for _ in 0..40 {
            s.navigate(2);
            while s.entry(s.enter().unwrap()).unwrap().title.as_ref() != "Keynotes" {
                s.navigate(1)
            }
            s.remember("notes", 5);
            s.personalized("notes", 5);
        }
        assert_eq!(order(&s)[0], "Notes");
    }
    #[test]
    fn delayed_provider_and_snapshot() {
        let mut s = Search::new(CatalogSnapshot::synthetic());
        s.query("wifi");
        let g = s.generation;
        let bound = s.enter();
        let late = Hit { id: 5, score: 9000 };
        s.hits.truncate(1);
        s.merge(g - 1, &[late]);
        assert_eq!(s.hits.len(), 1);
        s.merge(g, &[late]);
        assert_eq!(s.hits.len(), 2);
        assert_eq!(s.enter(), bound);
        s.catalog
            .store(Arc::new(CatalogSnapshot { rows: Vec::new() }));
        assert_eq!(s.entry(bound.unwrap()).unwrap().title.as_ref(), "Wi-Fi");
        s.query("missing");
        s.merge(g, &[late]);
        assert_eq!(s.enter(), None);
    }
    #[test]
    fn pinned_last_row_keeps_the_selection() {
        let mut s = Search::new(CatalogSnapshot::synthetic());
        s.query("wifi");
        let (top, count) = (s.enter(), s.hits.len());
        let moved = s.hits[0].id;
        // A row that did not rank is added once and lands after the rest.
        let extra = (0..s.snapshot.rows.len() as u32)
            .find(|id| !s.hits.iter().any(|h| h.id == *id))
            .unwrap();
        s.pin_last(&[extra]);
        s.pin_last(&[extra]);
        assert_eq!(
            (s.hits.len(), s.hits.last().unwrap().id),
            (count + 1, extra)
        );
        assert_eq!((s.enter(), s.index()), (top, 0));
        // Moving the selected row moves the selection index with it.
        s.pin_last(&[moved]);
        assert_eq!((s.enter(), s.index()), (top, count));
        // With no result at all, the pinned row becomes the selection.
        s.query("zzqxjv");
        assert!(s.hits.is_empty() && s.enter().is_none());
        s.pin_last(&[extra]);
        assert_eq!((s.enter(), s.index()), (Some(extra), 0));
        // It gives way to the first file that arrives, and then stays put.
        for (name, chosen) in [("zzqxjv.txt", 0), ("zzqxjv 2.txt", 0)] {
            s.add_file(s.generation, name, name, "");
            s.pin_last(&[extra]);
            assert_eq!(s.index(), chosen);
            assert_ne!(s.enter(), Some(extra));
        }
        // Chosen by hand, it keeps the selection.
        s.query("zzqxjv");
        s.pin_last(&[extra]);
        s.navigate(0);
        s.add_file(s.generation, "zzqxjv.txt", "zzqxjv.txt", "");
        s.pin_last(&[extra]);
        assert_eq!((s.enter(), s.index()), (Some(extra), 1));
        // Two of them give way together, and keep their order.
        s.query("zzqxjv");
        s.pin_last(&[extra, moved]);
        assert_eq!((s.enter(), s.index()), (Some(extra), 0));
        s.add_file(s.generation, "zzqxjv.txt", "zzqxjv.txt", "");
        s.pin_last(&[extra, moved]);
        assert_eq!(s.index(), 0);
        assert_eq!((s.hits[1].id, s.hits[2].id), (extra, moved));
        assert_ne!(s.enter(), Some(extra));
        // With nothing to pin and nothing found there is nothing to choose.
        s.query("zzqxjv");
        s.pin_last(&[]);
        assert_eq!(s.enter(), None)
    }
    #[test]
    fn a_row_put_first_is_chosen_until_the_person_chooses() {
        let mut s = Search::new(CatalogSnapshot::synthetic());
        s.query("wifi");
        let (top, count) = (s.enter().unwrap(), s.hits.len());
        let extra = (0..s.snapshot.rows.len() as u32)
            .find(|id| !s.hits.iter().any(|h| h.id == *id))
            .unwrap();
        s.pin_first(extra);
        assert_eq!((s.enter(), s.index()), (Some(extra), 0));
        assert_eq!((s.hits.len(), s.hits[1].id), (count + 1, top));
        // Files that come later take nothing from it.
        s.add_file(s.generation, "wifi.txt", "wifi.txt", "");
        s.pin_first(extra);
        assert_eq!((s.enter(), s.index()), (Some(extra), 0));
        s.navigate(1);
        s.pin_first(extra);
        assert_eq!((s.enter(), s.index()), (Some(top), 1));
    }
    #[test]
    fn learns_query() {
        let mut s = Search::new(CatalogSnapshot::synthetic());
        s.set_context(7);
        s.query("co");
        s.navigate(1);
        let chosen = s.enter();
        s.remember("co", 10);
        s.personalized("co", 10);
        assert_eq!(chosen, s.enter());
    }
    #[test]
    fn decay() {
        assert_eq!(
            Signals {
                visits: 30,
                age_days: 10,
                context: 240,
                learned: 200,
                penalty: 1
            }
            .boost(),
            124
        )
    }
    #[test]
    fn stability() {
        let mut s = Search::new(CatalogSnapshot {
            rows: vec![
                Entry::new(4, "Alpha", Kind::App, "", "", ""),
                Entry::new(9, "Alps", Kind::App, "", "", ""),
            ],
        });
        s.query("a");
        s.rank("al", |id| Signals {
            context: if id == 9 { 34 } else { 0 },
            ..Default::default()
        });
        assert_eq!(s.enter(), Some(4));
        s.rank("alp", |id| Signals {
            context: if id == 9 { 35 } else { 0 },
            ..Default::default()
        });
        assert_eq!(s.enter(), Some(9));
    }
}

#[test]
fn full_catalog() {
    let mut s = Search::new(CatalogSnapshot::live(
        (0..251)
            .map(|i| Entry::new(i, "Editor", Kind::App, "", &i.to_string(), ""))
            .collect(),
    ));
    s.query("editor");
    s.remember("editor", 1);
    let sections = s.sections(true, true, &[], 1);
    assert_eq!(
        &sections[..3],
        ["SUGGESTED", "SUGGESTED", "RECENTLY OPENED"]
    );
    assert_eq!(
        sections.iter().filter(|v| **v == "APPLICATIONS").count(),
        251
    );
    s.navigate(3);
    assert_eq!(s.index(), 3);
    assert_eq!(s.sections(false, false, &[], 1)[0], "APPLICATIONS");
    s.query("missing");
    s.add_file(s.generation - 1, "a", "a", "root");
    assert!(s.hits.is_empty());
    s.add_file(s.generation, "a", "a", "root");
    assert_eq!(s.entry(s.enter().unwrap()).unwrap().title.as_ref(), "a");
}
