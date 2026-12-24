//! Dictation history: each take as it was heard and as it was written,
//! when, for how long and where it went, with its recording where Settings
//! keeps one.
//!
//! It has a folder of its own beside the Shelf, because the Shelf holds its
//! newest 256 records and a history has to reach back as far as it is kept.
//! `index.jsonl` gains one line for each take, edit and delete, and a
//! recording is `<id>/audio.wav`. Nothing is held in memory at rest: the
//! Settings page asks for a list, and a worker reads the file to answer.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};

pub const PAGE: usize = 13;
const INDEX: &str = "index.jsonl";
const AUDIO: &str = "audio.wav";
/// Entries the page is sent at first, and with each "Show older".
pub const ROWS: usize = 200;
/// Added to the note of a take that reached its app and was then
/// transcribed again.
const AGAIN: &str = "Transcribed again: this text is newer than what the app received.";
/// The most entries one page lists.
const MOST: usize = 20 * ROWS;
const DAY: u64 = 86_400_000;
/// The largest recording read back for a retry or playback: an hour.
const LONGEST: u64 = 44 + 3600 * 16_000 * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Typed into the app it was meant for.
    Inserted,
    /// Left on the clipboard: the setting asks for that, or the app could
    /// not take it. `note` says which.
    Copied,
    /// No text, or text that reached neither the app nor the clipboard.
    Failed,
    /// Failed, then transcribed again from its recording.
    Recovered,
    /// A transcript the Shelf held before this history began. How it was
    /// delivered was not recorded.
    Saved,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Take {
    pub id: u64,
    /// When it was spoken, in milliseconds since 1970.
    pub at: u64,
    #[serde(default)]
    pub dur_ms: u32,
    pub status: Status,
    /// Why it was copied and not inserted, or what went wrong.
    #[serde(default)]
    pub note: String,
    /// What the speech model heard, before any cleanup.
    #[serde(default)]
    pub raw: String,
    /// The text as it was written.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub style: String,
    #[serde(default)]
    pub engine: String,
    /// The program it was dictated into.
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub words: u64,
    /// Its transcript on the Shelf, deleted with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shelf: Option<u64>,
    /// Bytes of its recording on disk. Zero when there is none.
    #[serde(default)]
    pub audio: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Line {
    Add { t: Take },
    Edit { t: Take },
    Del { id: u64 },
}

/// Which entries the page lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Show {
    #[default]
    All,
    Failed,
    Recorded,
}
/// What a delete takes: the recordings alone, or the entries with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    Audio,
    All,
}
/// How old an entry has to be for a delete to take it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Older {
    All,
    Week,
    TwoWeeks,
    Month,
}
impl Older {
    const EACH: [(Self, &'static str); 4] = [
        (Self::All, "All"),
        (Self::Week, "Week"),
        (Self::TwoWeeks, "TwoWeeks"),
        (Self::Month, "Month"),
    ];
    /// Entries made before this moment are taken. None takes every one.
    fn before(self, now: u64) -> Option<u64> {
        let days = match self {
            Self::All => return None,
            Self::Week => 7,
            Self::TwoWeeks => 14,
            Self::Month => 30,
        };
        Some(now.saturating_sub(days * DAY))
    }
}
/// What a delete removed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub entries: usize,
    pub recordings: usize,
    pub bytes: u64,
    /// The Shelf transcripts of the entries that went.
    pub shelf: Vec<u64>,
}

/// One writer at a time, on whichever thread: a take arriving while a
/// delete rewrites the index waits, and is not lost.
static WRITING: Mutex<()> = Mutex::new(());
static LAST: AtomicU64 = AtomicU64::new(0);
fn next_id() -> u64 {
    let now = artifacts::now_ms();
    let mut last = LAST.load(Ordering::SeqCst);
    loop {
        let id = now.max(last + 1);
        match LAST.compare_exchange(last, id, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return id,
            Err(seen) => last = seen,
        }
    }
}
fn audio_file(root: &Path, id: u64) -> PathBuf {
    root.join(id.to_string()).join(AUDIO)
}
fn writing() -> std::sync::MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}
/// Add a line to the index. The caller holds `WRITING`.
fn append(root: &Path, line: &Line) -> io::Result<()> {
    fs::create_dir_all(root)?;
    artifacts::append_line(&root.join(INDEX), serde_json::to_string(line)?)
}
/// The takes an index holds, oldest first, and the lines it could not
/// read. Those are kept as they are when the index is written again: a
/// line from a newer Sable is not this one's to drop. One a crash cut
/// short is, or its words would outlive every delete.
fn replay(text: &str) -> (Vec<Take>, Vec<&str>) {
    let (mut takes, mut other): (Vec<Take>, Vec<&str>) = (vec![], vec![]);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        // Before 0.8 the line after one cut short was written onto its end.
        // That one is whole. Inside a text the quotes would be escaped.
        let tail = line.rfind(r#"{"op":"#).filter(|at| *at > 0);
        let line = tail
            .map(|at| &line[at..])
            .filter(|tail| serde_json::from_str::<Line>(tail).is_ok())
            .unwrap_or(line);
        match serde_json::from_str::<Line>(line) {
            Ok(Line::Add { t }) => {
                takes.retain(|x| x.id != t.id);
                takes.push(t)
            }
            Ok(Line::Edit { t }) => {
                if let Some(old) = takes.iter_mut().find(|x| x.id == t.id) {
                    *old = t
                }
            }
            Ok(Line::Del { id }) => takes.retain(|x| x.id != id),
            Err(_) if artifacts::whole(line.as_bytes()) => other.push(line),
            Err(_) => {}
        }
    }
    takes.sort_by_key(|t| t.id);
    (takes, other)
}
fn read(root: &Path) -> io::Result<String> {
    match storage::read(&root.join(INDEX)) {
        // A crash can cut a line inside a letter. Only that line is lost.
        Ok(text) => Ok(String::from_utf8_lossy(&text).into_owned()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}
/// Every take, oldest first.
pub fn load(root: &Path) -> io::Result<Vec<Take>> {
    Ok(replay(&read(root)?).0)
}
/// The recordings no entry speaks for, by the id of their folder.
fn orphans(root: &Path, takes: &[Take]) -> Vec<u64> {
    let folders = fs::read_dir(root).into_iter().flatten().flatten();
    folders
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u64>().ok())
        .filter(|id| !takes.iter().any(|t| t.id == *id && t.audio > 0))
        .filter(|id| audio_file(root, *id).is_file())
        .collect()
}
/// Where the index is damaged or gone, give each recording that lost its
/// entry a new one, as a take that failed: it can be heard, transcribed
/// again and deleted. True when there was one. A line of a newer Sable may
/// be the entry of any of them, so with one of those none is touched.
fn rescue(root: &Path, text: &str, takes: &mut Vec<Take>, other: &[&str]) -> bool {
    let line = |l: &str| l.trim().is_empty() || artifacts::whole(l.as_bytes());
    let damaged = text.trim().is_empty() || !text.lines().all(line);
    if !damaged || !other.is_empty() {
        return false;
    }
    let before = takes.len();
    for id in orphans(root, takes) {
        let bytes = fs::metadata(audio_file(root, id)).map_or(0, |m| m.len());
        // An entry that let go of its recording, and a file with no sound.
        if bytes <= 44 || takes.iter().any(|t| t.id == id) {
            continue;
        }
        takes.push(Take {
            id,
            // It is named after the moment it was written.
            at: id,
            // Sixteen thousand samples a second, two bytes each.
            dur_ms: ((bytes - 44) / 32).min(u32::MAX.into()) as u32,
            status: Status::Failed,
            note: String::new(),
            raw: String::new(),
            text: String::new(),
            style: String::new(),
            engine: String::new(),
            app: String::new(),
            words: 0,
            shelf: None,
            audio: bytes,
        })
    }
    takes.sort_by_key(|t| t.id);
    takes.len() > before
}
fn rewrite(root: &Path, takes: &[Take], other: &[&str]) -> io::Result<()> {
    let mut out = Vec::new();
    for t in takes {
        serde_json::to_writer(&mut out, &Line::Add { t: t.clone() })?;
        out.push(b'\n')
    }
    for line in other {
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n')
    }
    storage::save(&root.join(INDEX), &out)
}

/// Keep a take. Its recording is written first, so an entry never claims
/// one that is not there, and a recording whose entry cannot be written
/// does not stay behind.
pub fn add(root: &Path, mut take: Take, wav: Option<&[u8]>) -> io::Result<Take> {
    let _held = writing();
    take.id = next_id();
    take.audio = 0;
    let folder = root.join(take.id.to_string());
    if let Some(wav) = wav.filter(|w| w.len() > 44) {
        fs::create_dir_all(&folder)?;
        if fs::write(folder.join(AUDIO), wav).is_ok() {
            take.audio = wav.len() as u64
        } else {
            let _ = fs::remove_dir_all(&folder);
        }
    }
    if let Err(e) = append(root, &Line::Add { t: take.clone() }) {
        if take.audio > 0 {
            let _ = fs::remove_dir_all(&folder);
        }
        return Err(e);
    }
    Ok(take)
}
#[cfg(test)]
pub fn edit(root: &Path, take: &Take) -> io::Result<()> {
    let _held = writing();
    append(root, &Line::Edit { t: take.clone() })
}
/// Change one entry as the index holds it now, not as a page last saw it:
/// a delete that ran meanwhile is not undone. False when the entry is gone.
pub fn amend(root: &Path, id: u64, change: impl FnOnce(&Path, &mut Take)) -> io::Result<bool> {
    let _held = writing();
    let Some(mut take) = replay(&read(root)?).0.into_iter().find(|t| t.id == id) else {
        return Ok(false);
    };
    change(root, &mut take);
    append(root, &Line::Edit { t: take })?;
    Ok(true)
}
/// A take's recording, when it is the size its entry says and no longer
/// than Sable records.
pub fn recording(root: &Path, take: &Take) -> Option<Vec<u8>> {
    let file = audio_file(root, take.id);
    if take.audio == 0 || take.audio > LONGEST || !files::local(&file) {
        return None;
    }
    fs::read(&file)
        .ok()
        .filter(|wav| wav.len() as u64 == take.audio)
}
/// Delete a take's recording. None when the file would not go, held open
/// by another program: the entry then still says it has one, so a later
/// delete tries again.
fn drop_recording(root: &Path, take: &mut Take) -> Option<u64> {
    // The folder holds nothing but the recording.
    let folder = root.join(take.id.to_string());
    let _ = fs::remove_dir_all(&folder);
    if folder.join(AUDIO).exists() {
        return None;
    }
    Some(std::mem::take(&mut take.audio))
}

/// Delete entries, or only their recordings: one by id, or all those made
/// before a moment. The index is written again without them.
pub fn remove(
    root: &Path,
    what: What,
    before: Option<u64>,
    only: Option<u64>,
) -> io::Result<Removed> {
    let _held = writing();
    let text = read(root)?;
    let (mut takes, other) = replay(&text);
    // The damage goes when the index is written again, and with it the only
    // sign that a recording was somebody's.
    rescue(root, &text, &mut takes, &other);
    let hit = |t: &Take| only.is_none_or(|id| t.id == id) && before.is_none_or(|at| t.at < at);
    let mut out = Removed::default();
    // Entries whose recording would not go stay, with it, to be tried again.
    let mut stuck = vec![];
    for t in takes.iter_mut().filter(|t| hit(t)) {
        if t.audio > 0 {
            match drop_recording(root, t) {
                Some(bytes) => {
                    out.recordings += 1;
                    out.bytes += bytes
                }
                None => {
                    stuck.push(t.id);
                    continue;
                }
            }
        }
        if what == What::All {
            out.entries += 1;
            out.shelf.extend(t.shelf)
        }
    }
    if what == What::All {
        takes.retain(|t| !hit(t) || stuck.contains(&t.id))
    }
    if out.entries + out.recordings > 0 {
        rewrite(root, &takes, &other)?
    }
    Ok(out)
}
/// Delete the recordings kept longer than Settings asks.
pub fn expire(root: &Path, keep: preferences::KeepFor, now: u64) -> io::Result<Removed> {
    let Some(days) = keep.days() else {
        return Ok(Removed::default());
    };
    let before = now.saturating_sub(days * DAY);
    // Most days nothing is due, and the index is left alone.
    if !load(root)?.iter().any(|t| t.audio > 0 && t.at < before) {
        return Ok(Removed::default());
    }
    remove(root, What::Audio, Some(before), None)
}
/// Make the index and the folder agree again after a crash or a full disk:
/// an entry whose recording is gone stops claiming one, and a recording no
/// entry owns is deleted, so nothing spoken stays where no delete reaches.
/// Where the index is damaged or gone, it is given an entry instead: it may
/// be all that is left of what was said.
pub fn reconcile(root: &Path) -> io::Result<()> {
    let _held = writing();
    let text = read(root)?;
    let (mut takes, other) = replay(&text);
    let mut changed = rescue(root, &text, &mut takes, &other);
    for t in takes.iter_mut().filter(|t| t.audio > 0) {
        if !audio_file(root, t.id).is_file() {
            t.audio = 0;
            changed = true
        }
    }
    // A line this Sable cannot read may own a folder: then none is touched.
    if other.is_empty() {
        for id in orphans(root, &takes) {
            let _ = fs::remove_dir_all(root.join(id.to_string()));
        }
    }
    if changed {
        rewrite(root, &takes, &other)?
    }
    Ok(())
}

/// What each choice in the Delete sheet would take, and what is kept now.
fn counts(takes: &[Take], now: u64) -> Value {
    let mut out = serde_json::Map::new();
    for (older, name) in Older::EACH {
        let before = older.before(now);
        let due = takes.iter().filter(|t| before.is_none_or(|at| t.at < at));
        let (mut entries, mut recordings, mut bytes) = (0u64, 0u64, 0u64);
        for t in due {
            entries += 1;
            recordings += (t.audio > 0) as u64;
            bytes += t.audio
        }
        out.insert(
            name.into(),
            json!({"entries":entries,"recordings":recordings,"bytes":bytes}),
        );
    }
    Value::Object(out)
}
/// The page's list: the newest `limit` entries that match, newest first.
pub fn list(takes: &[Take], query: &str, show: Show, limit: usize, now: u64) -> (Vec<Take>, Value) {
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    let matches = |t: &&Take| {
        let kind = match show {
            Show::All => true,
            Show::Failed => t.status == Status::Failed,
            Show::Recorded => t.audio > 0,
        };
        kind && (terms.is_empty() || {
            let body = format!("{} {} {} {}", t.text, t.raw, t.app, t.note).to_lowercase();
            terms.iter().all(|term| body.contains(term))
        })
    };
    let matching = takes.iter().filter(matches).count();
    let rows: Vec<Take> = takes
        .iter()
        .rev()
        .filter(matches)
        .take(limit)
        .cloned()
        .collect();
    let failed = takes.iter().filter(|t| t.status == Status::Failed).count();
    let page = json!({
        "total": takes.len(),
        "failed": failed,
        "matching": matching,
        // Past the most a page lists, older entries are found by searching.
        "more": matching > rows.len() && rows.len() < MOST,
        "counts": counts(takes, now),
    });
    (rows, page)
}

/// The history as the shell holds it: where it is, and what the open page
/// was last sent, so an action on a row uses the text the person saw.
#[derive(Default)]
pub struct Dictations {
    root: Option<PathBuf>,
    pub rows: Vec<Take>,
    pub generation: u64,
    query: String,
    show: Show,
    limit: usize,
    /// The entry being transcribed again.
    retrying: Option<u64>,
    /// The entry playing, and the switch that stops it.
    playing: Option<(u64, Arc<AtomicBool>)>,
    /// When recordings past their time were last looked for.
    expired: Option<Instant>,
}

/// A Shelf transcript from before the history began, as an entry of it.
fn earlier_take(a: &artifacts::Artifact, text: String) -> Take {
    Take {
        id: 0,
        at: a.at,
        dur_ms: a.dur_ms,
        status: Status::Saved,
        note: if a.source_key.is_some() {
            "Imported from another app’s history. The raw text was not kept."
        } else {
            "Kept on the Shelf before Dictation history began. The raw text was not kept."
        }
        .into(),
        words: words(&text),
        raw: String::new(),
        text: text.trim().to_owned(),
        style: String::new(),
        engine: String::new(),
        app: String::new(),
        shelf: Some(a.id),
        audio: 0,
    }
}

fn words(text: &str) -> u64 {
    text.split_whitespace()
        .filter(|word| word.contains(char::is_alphanumeric))
        .count() as u64
}

impl App {
    /// Use `dir` for the history, and let go of recordings past their time.
    pub fn open_dictations(&mut self, dir: &Path) {
        if !artifacts::allowed(dir) {
            return;
        }
        self.dictations.root = Some(dir.to_owned());
        let root = dir.to_owned();
        // The first time, the history starts with the transcripts the Shelf
        // already holds, so it is not empty for someone who has dictated.
        let earlier: Vec<(artifacts::Artifact, PathBuf)> = match &self.bar.shelf.store {
            Some(store)
                if self.bar.writable
                    && self.bar.prefs.keep_dictations
                    && !dir.join(INDEX).exists() =>
            {
                let mut rows: Vec<_> = store
                    .rows()
                    .filter(|a| a.kind == artifacts::Kind::Transcript)
                    .map(|a| {
                        (
                            a.clone(),
                            store.root().join(a.id.to_string()).join("text.txt"),
                        )
                    })
                    .collect();
                rows.reverse();
                rows
            }
            _ => vec![],
        };
        self.bar.shelf.spawn(move |_| {
            // First of all, while an index that is gone can be told from one
            // that never held these recordings.
            let _ = reconcile(&root);
            for (a, file) in earlier {
                let text = fs::read_to_string(&file)
                    .ok()
                    .filter(|t| t.len() <= 256 * 1024 && files::local(&file))
                    .unwrap_or_else(|| a.text.to_string());
                let _ = add(&root, earlier_take(&a, text), None);
            }
        });
        self.expire_dictations()
    }
    /// Let go of recordings past the time Settings keeps them. It runs at
    /// start, each hour, when the setting changes and after each take, so a
    /// PC that stays on for weeks does not keep them longer than was asked.
    pub fn expire_dictations(&mut self) {
        let Some(root) = self.dictations.root.clone() else {
            return;
        };
        self.dictations.expired = Some(Instant::now());
        let keep = self.bar.prefs.dictation_audio_keep;
        if !self.bar.writable || keep.days().is_none() {
            return;
        }
        self.bar.shelf.spawn(move |tx| {
            if expire(&root, keep, artifacts::now_ms()).is_ok_and(|gone| gone.recordings > 0) {
                let _ = tx.send(shelf::Ready::TakesChanged(String::new()));
            }
        });
    }
    /// Called each minute: an hour after the last pass, another is due.
    pub fn scheduled_dictations(&mut self) {
        if self
            .dictations
            .expired
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(3600))
        {
            self.expire_dictations()
        }
    }
    fn engine_label(&self) -> String {
        let p = &self.bar.prefs;
        if p.voice_mode == VoiceMode::Local {
            "On this PC".into()
        } else {
            p.voice_stt_model.clone()
        }
    }
    /// Keep a take in the history, off this thread: a recording is a file
    /// of a megabyte or two.
    pub fn keep_take(&mut self, mut take: Take, wav: Option<Vec<u8>>) {
        let Some(root) = self.dictations.root.clone() else {
            return;
        };
        // Recordings age out whether or not this take is kept.
        self.expire_dictations();
        if !self.bar.writable || !self.bar.prefs.keep_dictations {
            return;
        }
        // The setting as it is now decides, not as it was when the key was
        // pressed: a recording switched off during a long take is not kept.
        use preferences::DictationAudio as Audio;
        let wav = wav.filter(|_| match self.bar.prefs.dictation_audio {
            Audio::Off => false,
            Audio::Failed => take.status == Status::Failed,
            Audio::All => true,
        });
        take.at = artifacts::now_ms().saturating_sub(take.dur_ms as u64);
        take.engine = self.engine_label();
        self.bar.shelf.spawn(move |tx| {
            if add(&root, take, wav.as_deref()).is_ok() {
                let _ = tx.send(shelf::Ready::TakesChanged(String::new()));
            }
        });
    }
    /// A finished dictation, as it reached the app or the clipboard.
    #[allow(clippy::too_many_arguments)]
    pub fn keep_dictated(
        &mut self,
        raw: String,
        text: &str,
        style: String,
        dur_ms: u32,
        outcome: Option<insert::InsertOutcome>,
        app: String,
        shelf: Option<u64>,
        wav: Option<Vec<u8>>,
    ) {
        use insert::{CopyReason, InsertOutcome};
        let (status, note) = match outcome {
            Some(InsertOutcome::Inserted) => (Status::Inserted, ""),
            Some(InsertOutcome::Copied(CopyReason::ClipboardBusy)) => (
                Status::Failed,
                "The clipboard was busy, so the text was neither inserted nor copied.",
            ),
            Some(InsertOutcome::Copied(CopyReason::CopyOnly)) | None => (Status::Copied, ""),
            Some(InsertOutcome::Copied(reason)) => (
                Status::Copied,
                match reason {
                    CopyReason::ElevatedApp => {
                        "The app runs as administrator, so the text was copied instead."
                    }
                    CopyReason::FocusChanged => {
                        "The window changed before the text was ready, so it was copied instead."
                    }
                    CopyReason::NoTarget => {
                        "No text field was in focus, so the text was copied instead."
                    }
                    _ => "Keys were still held, so the text was copied instead.",
                },
            ),
        };
        let take = Take {
            id: 0,
            at: 0,
            dur_ms,
            status,
            note: note.into(),
            words: words(text),
            raw,
            text: text.trim().to_owned(),
            style,
            engine: String::new(),
            app,
            shelf,
            audio: 0,
        };
        self.keep_take(take, wav)
    }
    /// A dictation that came to nothing.
    pub fn keep_failed(&mut self, message: String, dur_ms: u32, app: String, wav: Option<Vec<u8>>) {
        let take = Take {
            id: 0,
            at: 0,
            dur_ms,
            status: Status::Failed,
            note: message,
            raw: String::new(),
            text: String::new(),
            style: String::new(),
            engine: String::new(),
            app,
            words: 0,
            shelf: None,
            audio: 0,
        };
        self.keep_take(take, wav)
    }

    fn dictations_showing(&self) -> bool {
        self.ui.visible() && self.ui.tab == PAGE
    }
    /// The page asks for its list, or for a longer or narrower one.
    pub fn list_dictations(&mut self, query: String, show: Show, limit: usize) {
        let d = &mut self.dictations;
        d.query = query.chars().take(128).collect();
        d.show = show;
        d.limit = limit.clamp(ROWS, MOST);
        self.request_dictations()
    }
    /// Read the history again for the open page.
    pub fn request_dictations(&mut self) {
        let d = &mut self.dictations;
        d.generation = d.generation.wrapping_add(1);
        if !self.dictations_showing() {
            self.dictations.rows.clear();
            return;
        }
        let d = &self.dictations;
        let Some(root) = d.root.clone() else {
            self.ui.send(
                json!({"dictations":{"rows":[],"total":0,"failed":0,"matching":0,"more":false,
                "message":"Dictation history is unavailable right now."}}),
            );
            return;
        };
        let (token, query, show, limit) =
            (d.generation, d.query.clone(), d.show, d.limit.max(ROWS));
        let keep = self.bar.prefs.dictation_audio_keep;
        self.bar.shelf.spawn(move |tx| {
            // A shorter window chosen on this page takes effect as it is read.
            let _ = expire(&root, keep, artifacts::now_ms());
            let takes = load(&root).unwrap_or_default();
            let (rows, page) = list(&takes, &query, show, limit, artifacts::now_ms());
            let _ = tx.send(shelf::Ready::Takes { token, rows, page });
        });
    }
    /// A worker's list, for the page that asked.
    pub fn show_dictations(&mut self, token: u64, rows: Vec<Take>, mut page: Value) {
        if !self.dictations_showing() || token != self.dictations.generation {
            return;
        }
        page["rows"] = json!(rows);
        page["retrying"] = json!(self.dictations.retrying);
        page["playing"] = json!(self.dictations.playing.as_ref().map(|p| p.0));
        self.dictations.rows = rows;
        self.ui.send(json!({ "dictations": page }));
    }
    fn say_dictations(&mut self, message: &str) {
        if self.dictations_showing() {
            let d = &self.dictations;
            self.ui.send(
                json!({"dictations":{"message":message,"retrying":d.retrying,
                "playing":d.playing.as_ref().map(|p|p.0)}}),
            );
        }
    }
    /// The history changed on disk: tell the open page, and read it again.
    pub fn dictations_changed(&mut self, message: &str) {
        if !message.is_empty() {
            self.say_dictations(message)
        }
        self.request_dictations()
    }
    pub fn stop_playback(&mut self) {
        if let Some((_, stop)) = self.dictations.playing.take() {
            stop.store(true, Ordering::Release)
        }
    }
    /// Leaving the page: nothing of it stays in memory, and nothing plays on.
    pub fn close_dictations(&mut self) {
        self.stop_playback();
        self.dictations.rows.clear();
        self.dictations.generation = self.dictations.generation.wrapping_add(1);
    }

    pub fn dictation_action(&mut self, id: u64, action: &str) {
        if !self.dictations_showing() || !self.bar.writable {
            return;
        }
        let (Some(root), Some(take)) = (
            self.dictations.root.clone(),
            self.dictations.rows.iter().find(|t| t.id == id).cloned(),
        ) else {
            return self.say_dictations("That entry is no longer here.");
        };
        match action {
            "copy" | "copy_raw" => {
                let text = if action == "copy" {
                    &take.text
                } else {
                    &take.raw
                };
                let said = if text.is_empty() {
                    "Nothing to copy."
                } else if clipboard::text(self.search.hwnd(), text).is_err() {
                    "Clipboard busy. Try again."
                } else if action == "copy" {
                    "Text copied."
                } else {
                    "Raw text copied."
                };
                self.say_dictations(said)
            }
            "delete" | "delete_audio" => {
                if self.dictations.playing.as_ref().is_some_and(|p| p.0 == id) {
                    self.stop_playback()
                }
                if self.dictations.retrying == Some(id) {
                    return self.say_dictations("Wait for the retry to finish.");
                }
                let what = if action == "delete" {
                    What::All
                } else {
                    What::Audio
                };
                self.bar.shelf.spawn(move |tx| {
                    let _ = tx.send(match remove(&root, what, None, Some(id)) {
                        Ok(removed) => shelf::Ready::TakesRemoved(removed, what),
                        Err(_) => shelf::Ready::TakesChanged("Couldn’t update the history.".into()),
                    });
                });
            }
            "retry" => {
                if self.dictations.retrying.is_some() {
                    return self.say_dictations("Another retry is running.");
                }
                if self.voice_engine.is_active() {
                    return self.say_dictations("Finish the current recording first.");
                }
                if take.audio == 0 {
                    return self.say_dictations("This entry has no recording to retry.");
                }
                let mut config = self.voice_config();
                config.cleanup_style = self.bar.prefs.voice_cleanup_style;
                config.edit_target = None;
                self.dictations.retrying = Some(id);
                self.say_dictations("");
                self.bar.shelf.spawn(move |tx| {
                    let result = recording(&root, &take)
                        .ok_or_else(|| "This recording can no longer be read.".to_owned())
                        .and_then(|wav| {
                            voice::pipeline::retranscribe(
                                wav,
                                &config,
                                &Arc::new(AtomicBool::new(false)),
                            )
                        });
                    let _ = tx.send(shelf::Ready::Retried { id, result });
                });
            }
            "play" => {
                self.stop_playback();
                if take.audio == 0 {
                    return self.say_dictations("This entry has no recording.");
                }
                let stop = Arc::new(AtomicBool::new(false));
                self.dictations.playing = Some((id, stop.clone()));
                self.say_dictations("");
                let volume = self.bar.prefs.speech_volume.max(20);
                self.bar.shelf.spawn(move |tx| {
                    let played = recording(&root, &take)
                        .and_then(|wav| voice::mic::decode_wav(&wav))
                        .ok_or_else(|| "This recording can no longer be read.".to_owned())
                        .and_then(|samples| {
                            // Stopped while the file was read: say nothing.
                            if stop.load(Ordering::Acquire) {
                                return Ok(());
                            }
                            voice::tts::play_recording(
                                &samples,
                                voice::mic::TARGET_RATE,
                                volume,
                                &stop,
                            )
                        });
                    let _ = tx.send(shelf::Ready::Played {
                        stop,
                        failed: played.err(),
                    });
                });
            }
            "stop" => {
                self.stop_playback();
                self.say_dictations("")
            }
            _ => {}
        }
    }
    /// The Delete sheet: recordings or entries, all or those past an age.
    pub fn purge_dictations(&mut self, what: What, older: Older) {
        if !self.dictations_showing() || !self.bar.writable {
            return;
        }
        let Some(root) = self.dictations.root.clone() else {
            return;
        };
        if self.dictations.retrying.is_some() {
            return self.say_dictations("Wait for the retry to finish.");
        }
        self.stop_playback();
        self.bar.shelf.spawn(move |tx| {
            let before = older.before(artifacts::now_ms());
            let _ = tx.send(match remove(&root, what, before, None) {
                Ok(removed) => shelf::Ready::TakesRemoved(removed, what),
                Err(_) => shelf::Ready::TakesChanged("Couldn’t update the history.".into()),
            });
        });
    }
    /// A delete finished: its Shelf transcripts go too, and the page hears
    /// what was removed.
    pub fn dictations_removed(&mut self, removed: Removed, what: What) {
        let mut gone = false;
        if let Some(store) = self.bar.shelf.store.as_mut() {
            for id in &removed.shelf {
                gone |= matches!(store.forget(*id), Ok(true))
            }
        }
        if gone {
            self.bar.shelf.drop_preview();
            self.shelf_changed()
        }
        let plural =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let said = match (what, removed.entries, removed.recordings) {
            (What::All, 0, _) | (What::Audio, _, 0) => "Nothing to delete.".to_owned(),
            (What::All, n, _) => format!("Deleted {}.", plural(n, "dictation", "dictations")),
            (What::Audio, _, n) => format!("Deleted {}.", plural(n, "recording", "recordings")),
        };
        self.dictations_changed(&said)
    }
    /// A retry came back. A text takes the entry out of Failed, and its
    /// recording goes unless Settings keeps every take's.
    pub fn dictation_retried(
        &mut self,
        id: u64,
        result: std::result::Result<(String, String), String>,
    ) {
        self.dictations.retrying = None;
        let Some(root) = self.dictations.root.clone() else {
            return;
        };
        match result {
            Err(message) => self.dictations_changed(&message),
            Ok((raw, text)) => {
                let keep_audio = self.bar.prefs.dictation_audio == preferences::DictationAudio::All;
                self.bar.shelf.spawn(move |tx| {
                    // The entry is changed as the index holds it now: the
                    // page may have moved on, and a delete may have run.
                    let saved = amend(&root, id, |root, take| {
                        if take.status == Status::Failed {
                            take.status = Status::Recovered;
                            take.note.clear();
                        } else if !take.note.contains(AGAIN) {
                            // It reached its app once, and still says so:
                            // the note tells that this text is the newer.
                            if !take.note.is_empty() {
                                take.note.push(' ')
                            }
                            take.note.push_str(AGAIN)
                        }
                        take.words = words(&text);
                        take.raw = raw;
                        take.text = text.trim().to_owned();
                        if !keep_audio {
                            drop_recording(root, take);
                        }
                    });
                    let _ = tx.send(shelf::Ready::TakesChanged(
                        match saved {
                            Ok(true) => "Transcribed. The text is ready to copy.",
                            Ok(false) => "That entry was deleted before the text came back.",
                            Err(_) => "Couldn’t save the retried text.",
                        }
                        .into(),
                    ));
                });
            }
        }
    }
    /// A playback ended. Only the one still playing changes what the page
    /// shows: one stopped earlier, ending late, leaves a newer one alone.
    pub fn dictation_played(&mut self, stop: Arc<AtomicBool>, failed: Option<String>) {
        if !self
            .dictations
            .playing
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(&p.1, &stop))
        {
            return;
        }
        self.dictations.playing = None;
        self.say_dictations(failed.as_deref().unwrap_or(""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sable-dictations-{name}-{}-{}",
            std::process::id(),
            artifacts::now_ms()
        ));
        assert!(artifacts::allowed(&dir));
        dir
    }
    fn take(at: u64, status: Status, text: &str) -> Take {
        Take {
            id: 0,
            at,
            dur_ms: 4200,
            status,
            note: String::new(),
            raw: format!("um {text}"),
            text: text.into(),
            style: "Clean".into(),
            engine: "fixture".into(),
            app: "notepad.exe".into(),
            words: words(text),
            shelf: None,
            audio: 0,
        }
    }
    fn wav(seconds: usize) -> Vec<u8> {
        voice::mic::encode_wav(&vec![1200; 16_000 * seconds], voice::mic::TARGET_RATE)
    }

    #[test]
    fn takes_survive_a_restart_with_their_text_recording_and_edits() {
        let root = folder("restart");
        let now = artifacts::now_ms();
        let first = add(
            &root,
            take(now - 9000, Status::Inserted, "First take."),
            None,
        )
        .unwrap();
        let sound = wav(1);
        let mut failed = add(&root, take(now - 5000, Status::Failed, ""), Some(&sound)).unwrap();
        assert!(first.id < failed.id && failed.audio == sound.len() as u64 && first.audio == 0);
        assert_eq!(recording(&root, &failed).as_deref(), Some(sound.as_slice()));
        assert!(recording(&root, &first).is_none());

        // A retry gives the failed take its text and lets the recording go.
        failed.status = Status::Recovered;
        failed.text = "Second take.".into();
        drop_recording(&root, &mut failed);
        edit(&root, &failed).unwrap();
        let takes = load(&root).unwrap();
        assert_eq!(takes, vec![first.clone(), failed.clone()]);
        assert!(!root.join(failed.id.to_string()).exists());

        // A line this version cannot read stays in the file through a rewrite.
        let odd = r#"{"op":"add","t":{"id":1,"at":1,"status":"FromTheFuture"}}"#;
        let mut index = fs::OpenOptions::new()
            .append(true)
            .open(root.join(INDEX))
            .unwrap();
        writeln!(index, "{odd}").unwrap();
        // Power went in the middle of the next one, inside a letter.
        index
            .write_all(b"{\"op\":\"add\",\"t\":{\"text\":\"Secret Z\xc3")
            .unwrap();
        drop(index);
        assert_eq!(load(&root).unwrap().len(), 2);
        // A take kept after that is a line of its own.
        let third = add(&root, take(now, Status::Inserted, "Third take."), None).unwrap();
        assert_eq!(load(&root).unwrap().len(), 3);
        let removed = remove(&root, What::All, None, Some(first.id)).unwrap();
        assert_eq!((removed.entries, removed.recordings), (1, 0));
        assert_eq!(load(&root).unwrap(), vec![failed, third]);
        // The words of the one cut short went with the rewrite.
        let text = fs::read_to_string(root.join(INDEX)).unwrap();
        assert!(text.contains(odd) && !text.contains("Secret"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_delete_takes_only_what_was_chosen() {
        let root = folder("delete");
        let now = artifacts::now_ms();
        let sound = wav(1);
        let days = |n: u64| now - n * DAY - 1000;
        let mut old = take(days(40), Status::Inserted, "Forty days old.");
        old.shelf = Some(77);
        let old = add(&root, old, Some(&sound)).unwrap();
        let mid = add(
            &root,
            take(days(10), Status::Copied, "Ten days old."),
            Some(&sound),
        )
        .unwrap();
        let new = add(
            &root,
            take(days(0), Status::Inserted, "From today."),
            Some(&sound),
        )
        .unwrap();

        let page = list(&load(&root).unwrap(), "", Show::All, ROWS, now).1;
        let bytes = sound.len() as u64;
        assert_eq!(
            page["counts"]["All"],
            json!({"entries":3,"recordings":3,"bytes":3*bytes})
        );
        assert_eq!(
            page["counts"]["Week"],
            json!({"entries":2,"recordings":2,"bytes":2*bytes})
        );
        assert_eq!(
            page["counts"]["TwoWeeks"],
            json!({"entries":1,"recordings":1,"bytes":bytes})
        );
        assert_eq!(
            page["counts"]["Month"],
            json!({"entries":1,"recordings":1,"bytes":bytes})
        );

        // Recordings older than two weeks: one file goes, every entry stays.
        let removed = remove(&root, What::Audio, Older::TwoWeeks.before(now), None).unwrap();
        assert_eq!(
            (removed.entries, removed.recordings, removed.bytes),
            (0, 1, bytes)
        );
        assert!(removed.shelf.is_empty());
        let takes = load(&root).unwrap();
        assert_eq!(
            takes.iter().map(|t| t.audio).collect::<Vec<_>>(),
            [0, bytes, bytes]
        );
        assert!(!audio_file(&root, old.id).exists() && audio_file(&root, mid.id).exists());

        // The retention window does the same on its own, and Forever keeps all.
        assert_eq!(
            expire(&root, preferences::KeepFor::Forever, now).unwrap(),
            Removed::default()
        );
        assert_eq!(
            expire(&root, preferences::KeepFor::Month, now).unwrap(),
            Removed::default()
        );
        assert_eq!(
            expire(&root, preferences::KeepFor::Week, now)
                .unwrap()
                .recordings,
            1
        );
        assert!(!audio_file(&root, mid.id).exists() && audio_file(&root, new.id).exists());

        // Entries older than a month: the entry and its Shelf transcript.
        let removed = remove(&root, What::All, Older::Month.before(now), None).unwrap();
        assert_eq!((removed.entries, removed.shelf.as_slice()), (1, &[77][..]));
        // Everything.
        let removed = remove(&root, What::All, None, None).unwrap();
        assert_eq!((removed.entries, removed.recordings), (2, 1));
        assert!(load(&root).unwrap().is_empty() && !audio_file(&root, new.id).exists());
        assert_eq!(
            remove(&root, What::All, None, None).unwrap(),
            Removed::default()
        );
        fs::remove_dir_all(root).unwrap();
    }

    /// However the index is damaged, every recording is still there after a
    /// start, has an entry, and can be deleted.
    #[test]
    fn a_damaged_index_costs_no_recording() {
        let sound = wav(2);
        let cut = |bytes: &mut Vec<u8>| bytes.truncate(bytes.len() - 40);
        let zeros = |bytes: &mut Vec<u8>, from: usize| bytes[from..].fill(0);
        type Harm = Box<dyn Fn(&mut Vec<u8>)>;
        let harms: [(&str, Harm); 7] = [
            ("last line cut", Box::new(cut)),
            (
                "second half zeros",
                Box::new(move |b| zeros(b, b.len() / 2)),
            ),
            ("all zeros", Box::new(move |b| zeros(b, 0))),
            ("a bad byte", Box::new(|b| b[20] = 0xff)),
            ("empty", Box::new(|b| b.clear())),
            (
                "two lines glued by 0.7.0",
                Box::new(|b| {
                    let end = b.iter().position(|c| *c == b'\n').unwrap();
                    b.drain(end - 30..=end);
                }),
            ),
            ("whole", Box::new(|_| ())),
        ];
        for (n, (name, harm)) in harms.iter().enumerate() {
            let root = folder(&format!("harm-{n}"));
            let now = artifacts::now_ms();
            let texts = ["One \"{\\\"op\\\":\" quoted.", "Two.", "Three."];
            let ids = texts.map(|text| {
                let one = take(now, Status::Inserted, text);
                let id = add(&root, one, Some(&sound)).unwrap().id;
                if text == texts[0] {
                    add(&root, take(5, Status::Inserted, "Old."), None).unwrap();
                }
                id
            });
            let index = root.join(INDEX);
            let mut bytes = fs::read(&index).unwrap();
            harm(&mut bytes);
            fs::write(&index, bytes).unwrap();
            // A delete may write the index again before anything else does.
            if n % 2 == 1 {
                remove(&root, What::All, Some(10), None).unwrap();
            }
            for start in 0..2 {
                reconcile(&root).unwrap();
                let mut takes = load(&root).unwrap();
                takes.retain(|t| t.at > 5);
                assert_eq!(
                    takes.iter().map(|t| t.id).collect::<Vec<_>>(),
                    ids,
                    "{name}, start {start}"
                );
                for t in &takes {
                    assert_eq!(recording(&root, t).as_ref(), Some(&sound), "{name}");
                    // One that lost its words can be transcribed again.
                    assert!(!t.text.is_empty() || t.status == Status::Failed);
                    assert!(t.text.is_empty() || texts.contains(&t.text.as_str()));
                    assert!(!t.text.is_empty() || t.dur_ms == 2000, "{}", t.dur_ms)
                }
                let read = takes.iter().filter(|t| !t.text.is_empty()).count();
                let most = [2, 2, 0, 2, 0, 2, 3][n];
                assert!(read <= most && (n == 1 || read == most), "{name}: {read}")
            }
            // Gone altogether.
            fs::remove_file(&index).unwrap();
            reconcile(&root).unwrap();
            assert_eq!(load(&root).unwrap().len(), 3, "{name}");
            let gone = remove(&root, What::All, None, None).unwrap();
            assert_eq!((gone.entries, gone.recordings), (3, 3), "{name}");
            reconcile(&root).unwrap();
            assert!(load(&root).unwrap().is_empty());
            fs::remove_dir_all(root).unwrap()
        }
    }

    #[test]
    fn the_index_and_the_folder_agree_again_after_a_fault() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = folder("fault");
        let now = artifacts::now_ms();
        let sound = wav(1);
        let bytes = sound.len() as u64;
        let kept = add(&root, take(now - 3000, Status::Failed, ""), Some(&sound)).unwrap();
        let lost = add(
            &root,
            take(now - 2000, Status::Inserted, "Its file is gone."),
            Some(&sound),
        )
        .unwrap();
        // A recording whose entry was never written, a folder that is not a
        // recording, and an entry whose recording went missing.
        let orphan = root.join("12345");
        fs::create_dir_all(&orphan).unwrap();
        fs::write(orphan.join(AUDIO), &sound).unwrap();
        fs::create_dir_all(root.join("notes")).unwrap();
        fs::remove_dir_all(root.join(lost.id.to_string())).unwrap();
        reconcile(&root).unwrap();
        assert!(!orphan.exists() && root.join("notes").exists());
        assert_eq!(
            load(&root)
                .unwrap()
                .iter()
                .map(|t| t.audio)
                .collect::<Vec<_>>(),
            [bytes, 0]
        );

        // A retry's text lands on the entry as it is now: the recording
        // deleted while it ran does not come back, and a deleted entry stays so.
        remove(&root, What::Audio, None, Some(kept.id)).unwrap();
        assert!(amend(&root, kept.id, |_, t| t.text = "Recovered.".into()).unwrap());
        let takes = load(&root).unwrap();
        assert_eq!((takes[0].text.as_str(), takes[0].audio), ("Recovered.", 0));
        assert!(!amend(&root, 99, |_, _| ()).unwrap());

        // A recording another program holds open stays, with its entry, and
        // is not counted as deleted. It goes once it is let go.
        let held = add(&root, take(now, Status::Inserted, "Held."), Some(&sound)).unwrap();
        let file = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(audio_file(&root, held.id))
            .unwrap();
        let removed = remove(&root, What::All, None, None).unwrap();
        assert_eq!((removed.entries, removed.recordings), (2, 0));
        assert_eq!(
            load(&root)
                .unwrap()
                .iter()
                .map(|t| (t.id, t.audio))
                .collect::<Vec<_>>(),
            [(held.id, bytes)]
        );
        drop(file);
        let removed = remove(&root, What::All, None, None).unwrap();
        assert_eq!((removed.entries, removed.recordings), (1, 1));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_list_is_newest_first_filtered_and_paged() {
        let now = artifacts::now_ms();
        let mut takes: Vec<Take> = (0..450u64)
            .map(|i| {
                let mut t = take(
                    now - (450 - i) * 60_000,
                    Status::Inserted,
                    &format!("Take number {i}."),
                );
                t.id = i + 1;
                t
            })
            .collect();
        takes[10].status = Status::Failed;
        takes[10].text.clear();
        takes[10].note = "The provider was offline.".into();
        takes[20].audio = 64_000;
        let (rows, page) = list(&takes, "", Show::All, ROWS, now);
        assert_eq!((rows.len(), rows[0].id, rows[199].id), (200, 450, 251));
        assert_eq!(
            (page["total"].as_u64(), page["more"].as_bool()),
            (Some(450), Some(true))
        );
        let (rows, page) = list(&takes, "", Show::All, 3 * ROWS, now);
        assert_eq!((rows.len(), page["more"].as_bool()), (450, Some(false)));
        let (rows, page) = list(&takes, "  NUMBER 44. ", Show::All, ROWS, now);
        assert_eq!(
            rows.iter().map(|t| t.id).collect::<Vec<_>>(),
            [445, 345, 245, 145, 45]
        );
        assert_eq!(page["matching"], 5);
        assert_eq!(list(&takes, "offline", Show::All, ROWS, now).0[0].id, 11);
        assert_eq!(list(&takes, "", Show::Failed, ROWS, now).0.len(), 1);
        assert_eq!(list(&takes, "", Show::Recorded, ROWS, now).0[0].id, 21);
        assert_eq!(page["failed"], 1);
    }

    #[test]
    fn a_recording_changed_on_disk_is_not_read_back() {
        let root = folder("tamper");
        let sound = wav(1);
        let kept = add(
            &root,
            take(artifacts::now_ms(), Status::Failed, ""),
            Some(&sound),
        )
        .unwrap();
        fs::write(audio_file(&root, kept.id), &sound[..sound.len() - 2]).unwrap();
        assert!(recording(&root, &kept).is_none());
        let mut huge = kept.clone();
        huge.audio = LONGEST + 1;
        assert!(recording(&root, &huge).is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
