//! Strictly opt-in, 100% read-only importers for standalone `ScreenCut` and `Vellum` history.
//!
//! Safety guarantees:
//! - Never runs automatically on startup; only invoked by explicit user action.
//! - Never modifies, creates, renames, or deletes any file in standalone directories.
//! - Uses Windows 11 native `winsqlite3.dll` (`LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_SYSTEM32`)
//!   opened with `SQLITE_OPEN_READONLY | SQLITE_OPEN_URI` + `mode=ro&immutable=1` so SQLite never
//!   writes `-wal`/`-shm` or mutates the source database or its parent folder.
//! - Strictly refuses any `D:` drive path before touching disk (both root paths and entry metadata).
//! - Deduplicates via `Artifact::source_key` so re-running imports 0 duplicates.

use crate::{allowed, now_ms, snippet, title_of, Artifact, Kind, Store, SNIPPET, TITLE};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{c_char, c_int, c_void, CString},
    fs, io,
    path::{Path, PathBuf},
};
use windows::{
    core::{s, w},
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;
const SQLITE_OPEN_URI: c_int = 0x0000_0040;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceProbe {
    pub available: bool,
    pub path: Option<String>,
    pub total_entries: usize,
    pub importable_entries: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportSummary {
    pub imported: usize,
    pub skipped_existing: usize,
    pub refused_d_drive: usize,
    pub skipped_invalid: usize,
    pub imported_ids: Vec<u64>,
}

/// Default standalone ScreenCut captures directory (`%LOCALAPPDATA%\ScreenCut\captures`),
/// returned only if it resides on an allowed drive.
pub fn default_screencut_dir() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let path = base.join("ScreenCut").join("captures");
    allowed(&path).then_some(path)
}

/// Default standalone Vellum history DB (`%APPDATA%\Vellum\history.db`),
/// returned only if it resides on an allowed drive.
pub fn default_vellum_db() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    let path = base.join("Vellum").join("history.db");
    allowed(&path).then_some(path)
}

fn refused_d(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("{what} is refused"))
}

fn looks_disallowed_str(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return false;
    }
    !allowed(Path::new(t))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScreenCutMeta {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    w: u32,
    #[serde(default)]
    h: u32,
    #[serde(default)]
    ext: Option<String>,
    #[serde(default)]
    saved: Option<String>,
    #[serde(default)]
    saved_edited: Option<String>,
    #[serde(default)]
    video: bool,
    #[serde(default)]
    duration_ms: u32,
    #[serde(default)]
    edited: bool,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    ocr: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    at: Option<u64>,
}

fn screencut_meta_has_disallowed_path(meta: &ScreenCutMeta) -> bool {
    meta.saved.as_deref().is_some_and(looks_disallowed_str)
        || meta
            .saved_edited
            .as_deref()
            .is_some_and(looks_disallowed_str)
        || meta.path.as_deref().is_some_and(looks_disallowed_str)
}

fn entry_id_timestamp(id: &str) -> Option<u64> {
    let digits: String = id.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 10 {
        let v = digits.parse::<u64>().ok()?;
        return Some(if v < 10_000_000_000 { v * 1000 } else { v });
    }
    None
}

type Known = std::collections::HashSet<Box<str>>;

/// Capture only a shared snapshot of known import ids on the window thread.
/// Both the directory walk and the database scan run when the worker calls it.
pub fn probe_defaults(
    store: Option<&Store>,
) -> impl FnOnce() -> (SourceProbe, SourceProbe) + use<> {
    let keys = store.map(|s| s.source_keys.clone());
    move || {
        let sc = default_screencut_dir()
            .map(|d| count_screencut(&d, keys.as_deref()))
            .unwrap_or_default();
        let ve = default_vellum_db()
            .map(|p| count_vellum(&p, keys.as_deref()))
            .unwrap_or_default();
        (sc, ve)
    }
}

/// Read-only probe of a ScreenCut `captures` folder. Never touches disk if disallowed.
pub fn probe_screencut(captures_dir: &Path, store: Option<&Store>) -> SourceProbe {
    count_screencut(captures_dir, store.map(|s| s.source_keys.as_ref()))
}
fn count_screencut(captures_dir: &Path, known: Option<&Known>) -> SourceProbe {
    if !allowed(captures_dir) || !captures_dir.is_dir() {
        return SourceProbe::default();
    }
    let mut total = 0usize;
    let mut importable = 0usize;
    if let Ok(read) = fs::read_dir(captures_dir) {
        for entry in read.flatten() {
            let path = entry.path();
            if !path.is_dir() || !allowed(&path) {
                continue;
            }
            let meta_path = path.join("meta.json");
            let Ok(raw) = fs::read(&meta_path) else {
                continue;
            };
            let Ok(meta) = serde_json::from_slice::<ScreenCutMeta>(&raw) else {
                continue;
            };
            if screencut_meta_has_disallowed_path(&meta) {
                continue;
            }
            total += 1;
            let Some(id) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let key = format!("screencut:{id}");
            if known.is_none_or(|keys| !keys.contains(key.as_str())) {
                importable += 1;
            }
        }
    }
    SourceProbe {
        available: true,
        path: Some(captures_dir.display().to_string()),
        total_entries: total,
        importable_entries: importable,
    }
}

/// Read-only import from a ScreenCut `captures` directory into Sable's `Store`.
/// Copies payloads into Sable's store and never modifies the source directory.
pub fn import_screencut(store: &mut Store, captures_dir: &Path) -> io::Result<ImportSummary> {
    if !allowed(captures_dir) {
        return Err(refused_d("ScreenCut directory on this drive"));
    }
    if !captures_dir.is_dir() {
        return Ok(ImportSummary::default());
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(captures_dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut summary = ImportSummary::default();
    let writer = store.writer();

    for entry_dir in dirs {
        if !allowed(&entry_dir) {
            summary.refused_d_drive += 1;
            continue;
        }
        let Some(entry_id) = entry_dir.file_name().and_then(|s| s.to_str()) else {
            summary.skipped_invalid += 1;
            continue;
        };
        let meta_path = entry_dir.join("meta.json");
        let Ok(raw_meta) = fs::read(&meta_path) else {
            summary.skipped_invalid += 1;
            continue;
        };
        let Ok(meta) = serde_json::from_slice::<ScreenCutMeta>(&raw_meta) else {
            summary.skipped_invalid += 1;
            continue;
        };
        if screencut_meta_has_disallowed_path(&meta) {
            summary.refused_d_drive += 1;
            continue;
        }

        let source_key = format!("screencut:{entry_id}");
        if store.has_source_key(&source_key) {
            summary.skipped_existing += 1;
            continue;
        }

        let ext = meta
            .ext
            .as_deref()
            .unwrap_or("png")
            .trim_start_matches('.')
            .to_ascii_lowercase();
        let is_clip = meta.video || matches!(ext.as_str(), "mp4" | "webm" | "mkv");
        let is_text = meta
            .kind
            .as_deref()
            .is_some_and(|k| k.eq_ignore_ascii_case("text"))
            || (!is_clip
                && (meta.text.is_some()
                    || meta.ocr.is_some()
                    || entry_dir.join("text.txt").is_file())
                && !entry_dir.join(format!("original.{ext}")).is_file()
                && !entry_dir.join("original.png").is_file()
                && !entry_dir.join("shot.png").is_file());

        let at = meta
            .at
            .or_else(|| entry_id_timestamp(entry_id))
            .unwrap_or_else(now_ms);
        let default_title = meta
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("ScreenCut {entry_id}"));

        if is_clip {
            let candidates = [
                entry_dir.join(format!("original.{ext}")),
                entry_dir.join("clip.mp4"),
                entry_dir.join("recording.mp4"),
                entry_dir.join("original.mp4"),
            ];
            let Some(src) = candidates.into_iter().find(|p| p.is_file() && allowed(p)) else {
                summary.skipped_invalid += 1;
                continue;
            };
            let (id, dir) = writer.reserve()?;
            let dst = dir.join(format!(
                "clip.{}",
                src.extension().and_then(|e| e.to_str()).unwrap_or("mp4")
            ));
            if fs::copy(&src, &dst).is_err() {
                let _ = fs::remove_dir_all(&dir);
                summary.skipped_invalid += 1;
                continue;
            }
            let src_thumb = entry_dir.join("thumb.png");
            if src_thumb.is_file() && allowed(&src_thumb) {
                let _ = fs::copy(&src_thumb, dir.join("thumb.png"));
            }
            let a = Artifact {
                id,
                kind: Kind::Clip,
                at,
                title: default_title.chars().take(TITLE).collect::<String>().into(),
                text: "".into(),
                file: Some(dst),
                w: meta.w,
                h: meta.h,
                dur_ms: meta.duration_ms,
                parent: None,
                pinned: false,
                source_key: Some(source_key.into()),
                carry: None,
            };
            if writer.commit(&a).is_ok() {
                summary.imported += 1;
                summary.imported_ids.push(a.id);
                store.insert(a);
            } else {
                let _ = fs::remove_dir_all(&dir);
                summary.skipped_invalid += 1;
            }
        } else if is_text {
            let body = meta
                .text
                .or(meta.ocr)
                .or_else(|| fs::read_to_string(entry_dir.join("text.txt")).ok())
                .unwrap_or_default();
            let trimmed = body.trim();
            if trimmed.is_empty() {
                summary.skipped_invalid += 1;
                continue;
            }
            let (id, dir) = writer.reserve()?;
            let dst = dir.join("text.txt");
            if fs::write(&dst, trimmed).is_err() {
                let _ = fs::remove_dir_all(&dir);
                summary.skipped_invalid += 1;
                continue;
            }
            let heading = meta
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| title_of(trimmed));
            let a = Artifact {
                id,
                kind: Kind::Text,
                at,
                title: heading.chars().take(TITLE).collect::<String>().into(),
                text: snippet(trimmed, SNIPPET).into(),
                file: Some(dst),
                w: 0,
                h: 0,
                dur_ms: 0,
                parent: None,
                pinned: false,
                source_key: Some(source_key.into()),
                carry: None,
            };
            if writer.commit(&a).is_ok() {
                summary.imported += 1;
                summary.imported_ids.push(a.id);
                store.insert(a);
            } else {
                let _ = fs::remove_dir_all(&dir);
                summary.skipped_invalid += 1;
            }
        } else {
            let mut candidates = Vec::new();
            if meta.edited {
                candidates.push(entry_dir.join("edited.png"));
                candidates.push(entry_dir.join(format!("edited.{ext}")));
            }
            candidates.push(entry_dir.join(format!("original.{ext}")));
            candidates.push(entry_dir.join("original.png"));
            candidates.push(entry_dir.join("shot.png"));
            let Some(src) = candidates.into_iter().find(|p| p.is_file() && allowed(p)) else {
                summary.skipped_invalid += 1;
                continue;
            };
            let (id, dir) = writer.reserve()?;
            let dst = dir.join(format!(
                "shot.{}",
                src.extension().and_then(|e| e.to_str()).unwrap_or("png")
            ));
            if fs::copy(&src, &dst).is_err() {
                let _ = fs::remove_dir_all(&dir);
                summary.skipped_invalid += 1;
                continue;
            }
            let src_thumb = entry_dir.join("thumb.png");
            if src_thumb.is_file() && allowed(&src_thumb) {
                let _ = fs::copy(&src_thumb, dir.join("thumb.png"));
            } else {
                let _ = fs::copy(&src, dir.join("thumb.png"));
            }
            let ocr_text = meta.ocr.or(meta.text).unwrap_or_default();
            let a = Artifact {
                id,
                kind: Kind::Shot,
                at,
                title: default_title.chars().take(TITLE).collect::<String>().into(),
                text: snippet(&ocr_text, SNIPPET).into(),
                file: Some(dst),
                w: meta.w,
                h: meta.h,
                dur_ms: 0,
                parent: None,
                pinned: false,
                source_key: Some(source_key.into()),
                carry: None,
            };
            if writer.commit(&a).is_ok() {
                summary.imported += 1;
                summary.imported_ids.push(a.id);
                store.insert(a);
            } else {
                let _ = fs::remove_dir_all(&dir);
                summary.skipped_invalid += 1;
            }
        }
    }

    Ok(summary)
}

// ---- Dynamic Windows 11 native winsqlite3.dll bindings ----

type FnOpenV2 = unsafe extern "system" fn(
    filename: *const c_char,
    pp_db: *mut *mut c_void,
    flags: c_int,
    z_vfs: *const c_char,
) -> c_int;
type FnCloseV2 = unsafe extern "system" fn(db: *mut c_void) -> c_int;
type FnPrepareV2 = unsafe extern "system" fn(
    db: *mut c_void,
    z_sql: *const c_char,
    n_byte: c_int,
    pp_stmt: *mut *mut c_void,
    pz_tail: *mut *const c_char,
) -> c_int;
type FnStep = unsafe extern "system" fn(stmt: *mut c_void) -> c_int;
type FnColumnText = unsafe extern "system" fn(stmt: *mut c_void, i_col: c_int) -> *const u8;
type FnColumnBytes = unsafe extern "system" fn(stmt: *mut c_void, i_col: c_int) -> c_int;
type FnColumnInt64 = unsafe extern "system" fn(stmt: *mut c_void, i_col: c_int) -> i64;
type FnFinalize = unsafe extern "system" fn(stmt: *mut c_void) -> c_int;
type FnExec = unsafe extern "system" fn(
    db: *mut c_void,
    sql: *const c_char,
    cb: *const c_void,
    arg: *mut c_void,
    errmsg: *mut *mut c_char,
) -> c_int;
type FnFree = unsafe extern "system" fn(ptr: *mut c_void);

struct WinSqlite {
    module: HMODULE,
    open_v2: FnOpenV2,
    close_v2: FnCloseV2,
    prepare_v2: FnPrepareV2,
    step: FnStep,
    column_text: FnColumnText,
    column_bytes: FnColumnBytes,
    column_int64: FnColumnInt64,
    finalize: FnFinalize,
    exec: FnExec,
    free: FnFree,
}

impl Drop for WinSqlite {
    fn drop(&mut self) {
        if !self.module.is_invalid() {
            unsafe {
                let _ = FreeLibrary(self.module);
            }
        }
    }
}

impl WinSqlite {
    fn load() -> io::Result<Self> {
        unsafe {
            let module =
                LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                    .map_err(|e| io::Error::other(format!("winsqlite3.dll unavailable: {e}")))?;
            macro_rules! sym {
                ($name:expr, $ty:ty) => {{
                    let Some(p) = GetProcAddress(module, $name) else {
                        let _ = FreeLibrary(module);
                        return Err(io::Error::other("Missing winsqlite3 symbol"));
                    };
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(p)
                }};
            }
            let open_v2 = sym!(s!("sqlite3_open_v2"), FnOpenV2);
            let close_v2 = sym!(s!("sqlite3_close_v2"), FnCloseV2);
            let prepare_v2 = sym!(s!("sqlite3_prepare_v2"), FnPrepareV2);
            let step = sym!(s!("sqlite3_step"), FnStep);
            let column_text = sym!(s!("sqlite3_column_text"), FnColumnText);
            let column_bytes = sym!(s!("sqlite3_column_bytes"), FnColumnBytes);
            let column_int64 = sym!(s!("sqlite3_column_int64"), FnColumnInt64);
            let finalize = sym!(s!("sqlite3_finalize"), FnFinalize);
            let exec = sym!(s!("sqlite3_exec"), FnExec);
            let free = sym!(s!("sqlite3_free"), FnFree);
            Ok(Self {
                module,
                open_v2,
                close_v2,
                prepare_v2,
                step,
                column_text,
                column_bytes,
                column_int64,
                finalize,
                exec,
                free,
            })
        }
    }

    fn open_readonly(&self, path: &Path) -> io::Result<SqliteDb<'_>> {
        // `mode=ro&immutable=1` guarantees SQLite performs zero writes and never
        // creates `-wal` or `-shm` sidecar files in the source folder.
        let uri = sqlite_file_uri(path, true);
        let c_uri = CString::new(uri)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad path"))?;
        let mut raw: *mut c_void = std::ptr::null_mut();
        let rc = unsafe {
            (self.open_v2)(
                c_uri.as_ptr(),
                &mut raw,
                SQLITE_OPEN_READONLY | SQLITE_OPEN_URI,
                std::ptr::null(),
            )
        };
        if rc != SQLITE_OK || raw.is_null() {
            if !raw.is_null() {
                unsafe {
                    (self.close_v2)(raw);
                }
            }
            return Err(io::Error::other(format!("sqlite3_open_v2 failed ({rc})")));
        }
        let db = SqliteDb { lib: self, raw };
        let _ = db.exec("PRAGMA query_only = ON;");
        Ok(db)
    }

    fn open_readwrite_create(&self, path: &Path) -> io::Result<SqliteDb<'_>> {
        let path_str = path.to_string_lossy();
        let c_path = CString::new(path_str.as_ref())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad path"))?;
        let mut raw: *mut c_void = std::ptr::null_mut();
        let rc = unsafe {
            (self.open_v2)(
                c_path.as_ptr(),
                &mut raw,
                SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE,
                std::ptr::null(),
            )
        };
        if rc != SQLITE_OK || raw.is_null() {
            if !raw.is_null() {
                unsafe {
                    (self.close_v2)(raw);
                }
            }
            return Err(io::Error::other(format!("sqlite3_open_v2 failed ({rc})")));
        }
        Ok(SqliteDb { lib: self, raw })
    }
}

fn sqlite_file_uri(path: &Path, immutable: bool) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len() + 32);
    encoded.push_str("file:///");
    for b in raw.bytes() {
        match b {
            b'?' => encoded.push_str("%3F"),
            b'#' => encoded.push_str("%23"),
            b'%' => encoded.push_str("%25"),
            b' ' => encoded.push_str("%20"),
            // A byte of a longer letter is no letter by itself.
            0x80.. => encoded.push_str(&format!("%{b:02X}")),
            _ => encoded.push(b as char),
        }
    }
    if immutable {
        encoded.push_str("?mode=ro&immutable=1");
    } else {
        encoded.push_str("?mode=ro");
    }
    encoded
}

struct SqliteDb<'a> {
    lib: &'a WinSqlite,
    raw: *mut c_void,
}

impl Drop for SqliteDb<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                (self.lib.close_v2)(self.raw);
            }
        }
    }
}

impl<'a> SqliteDb<'a> {
    fn exec(&self, sql: &str) -> io::Result<()> {
        let c_sql = CString::new(sql)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad sql"))?;
        let mut errmsg: *mut c_char = std::ptr::null_mut();
        let rc = unsafe {
            (self.lib.exec)(
                self.raw,
                c_sql.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut errmsg,
            )
        };
        if !errmsg.is_null() {
            unsafe {
                (self.lib.free)(errmsg.cast());
            }
        }
        if rc != SQLITE_OK {
            return Err(io::Error::other(format!("sqlite3_exec failed ({rc})")));
        }
        Ok(())
    }

    fn prepare(&'a self, sql: &str) -> io::Result<SqliteStmt<'a>> {
        let c_sql = CString::new(sql)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad sql"))?;
        let mut stmt: *mut c_void = std::ptr::null_mut();
        let rc = unsafe {
            (self.lib.prepare_v2)(
                self.raw,
                c_sql.as_ptr(),
                -1,
                &mut stmt,
                std::ptr::null_mut(),
            )
        };
        if rc != SQLITE_OK || stmt.is_null() {
            return Err(io::Error::other(format!(
                "sqlite3_prepare_v2 failed ({rc})"
            )));
        }
        Ok(SqliteStmt {
            lib: self.lib,
            raw: stmt,
        })
    }
}

struct SqliteStmt<'a> {
    lib: &'a WinSqlite,
    raw: *mut c_void,
}

impl Drop for SqliteStmt<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                (self.lib.finalize)(self.raw);
            }
        }
    }
}

impl SqliteStmt<'_> {
    fn step(&self) -> c_int {
        unsafe { (self.lib.step)(self.raw) }
    }

    fn col_text(&self, col: c_int) -> String {
        unsafe {
            let ptr = (self.lib.column_text)(self.raw, col);
            if ptr.is_null() {
                return String::new();
            }
            let len = (self.lib.column_bytes)(self.raw, col).max(0) as usize;
            let slice = std::slice::from_raw_parts(ptr, len);
            String::from_utf8_lossy(slice).into_owned()
        }
    }

    fn col_i64(&self, col: c_int) -> i64 {
        unsafe { (self.lib.column_int64)(self.raw, col) }
    }
}

/// Read-only probe of a Vellum `history.db` SQLite database. Never writes or creates sidecars.
pub fn probe_vellum(db_path: &Path, store: Option<&Store>) -> SourceProbe {
    count_vellum(db_path, store.map(|s| s.source_keys.as_ref()))
}
fn count_vellum(db_path: &Path, known: Option<&Known>) -> SourceProbe {
    if !allowed(db_path) || !db_path.is_file() {
        return SourceProbe::default();
    }
    let Ok(lib) = WinSqlite::load() else {
        return SourceProbe::default();
    };
    let Ok(db) = lib.open_readonly(db_path) else {
        return SourceProbe::default();
    };
    let Ok(stmt) = db.prepare("SELECT id, text, raw, status, audio_path FROM entries") else {
        return SourceProbe::default();
    };
    let mut total = 0usize;
    let mut importable = 0usize;
    while stmt.step() == SQLITE_ROW {
        let id = stmt.col_text(0);
        let text = stmt.col_text(1);
        let raw = stmt.col_text(2);
        let status = stmt.col_text(3);
        let audio = stmt.col_text(4);
        if matches!(status.as_str(), "error" | "cancelled") {
            continue;
        }
        if text.trim().is_empty() && raw.trim().is_empty() {
            continue;
        }
        if !audio.trim().is_empty() && looks_disallowed_str(&audio) {
            continue;
        }
        total += 1;
        let key = format!("vellum:{id}");
        if known.is_none_or(|keys| !keys.contains(key.as_str())) {
            importable += 1;
        }
    }
    SourceProbe {
        available: true,
        path: Some(db_path.display().to_string()),
        total_entries: total,
        importable_entries: importable,
    }
}

/// Read-only import from a Vellum `history.db` SQLite database into Sable's `Store`.
/// Strictly read-only via Windows native `winsqlite3.dll`, refuses `D:`, and deduplicates.
pub fn import_vellum(store: &mut Store, db_path: &Path) -> io::Result<ImportSummary> {
    if !allowed(db_path) {
        return Err(refused_d("Vellum database on this drive"));
    }
    if !db_path.is_file() {
        return Ok(ImportSummary::default());
    }
    let lib = WinSqlite::load()?;
    let db = lib.open_readonly(db_path)?;
    let stmt = db.prepare(
        "SELECT id, created_at, mode, raw, text, duration_ms, status, audio_path FROM entries ORDER BY created_at ASC",
    )?;

    let mut summary = ImportSummary::default();
    let writer = store.writer();

    while stmt.step() == SQLITE_ROW {
        let id = stmt.col_text(0);
        let created_at = stmt.col_i64(1);
        let mode = stmt.col_text(2);
        let raw = stmt.col_text(3);
        let text = stmt.col_text(4);
        let duration_ms = stmt.col_i64(5).max(0) as u32;
        let status = stmt.col_text(6);
        let audio_path = stmt.col_text(7);

        if matches!(status.as_str(), "error" | "cancelled") {
            summary.skipped_invalid += 1;
            continue;
        }
        if !audio_path.trim().is_empty() && looks_disallowed_str(&audio_path) {
            summary.refused_d_drive += 1;
            continue;
        }
        let body = if !text.trim().is_empty() {
            text.trim()
        } else {
            raw.trim()
        };
        if id.trim().is_empty() || body.is_empty() {
            summary.skipped_invalid += 1;
            continue;
        }

        let source_key = format!("vellum:{id}");
        if store.has_source_key(&source_key) {
            summary.skipped_existing += 1;
            continue;
        }

        let kind = if matches!(
            mode.to_ascii_lowercase().as_str(),
            "ask" | "note" | "assistant" | "rewrite"
        ) {
            Kind::Note
        } else {
            Kind::Transcript
        };
        let at = if created_at > 0 {
            let v = created_at as u64;
            if v < 10_000_000_000 {
                v * 1000
            } else {
                v
            }
        } else {
            now_ms()
        };

        let (art_id, dir) = writer.reserve()?;
        let dst = dir.join("text.txt");
        if fs::write(&dst, body).is_err() {
            let _ = fs::remove_dir_all(&dir);
            summary.skipped_invalid += 1;
            continue;
        }
        let heading = title_of(body);
        let a = Artifact {
            id: art_id,
            kind,
            at,
            title: heading.chars().take(TITLE).collect::<String>().into(),
            text: snippet(body, SNIPPET).into(),
            file: Some(dst),
            w: 0,
            h: 0,
            dur_ms: duration_ms,
            parent: None,
            pinned: false,
            source_key: Some(source_key.into()),
            carry: None,
        };
        if writer.commit(&a).is_ok() {
            summary.imported += 1;
            summary.imported_ids.push(a.id);
            store.insert(a);
        } else {
            let _ = fs::remove_dir_all(&dir);
            summary.skipped_invalid += 1;
        }
    }

    Ok(summary)
}

/// Synthetic row descriptor used strictly by unit tests and `--phase2-proof` to create
/// isolated fixture `history.db` files on safe local paths.
#[derive(Clone, Debug)]
pub struct VellumFixtureRow<'a> {
    pub id: &'a str,
    pub created_at: i64,
    pub mode: &'a str,
    pub raw: &'a str,
    pub text: &'a str,
    pub duration_ms: i64,
    pub status: &'a str,
    pub audio_path: &'a str,
}

fn sql_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Create an isolated synthetic Vellum `history.db` fixture (never allowed on `D:`).
pub fn create_vellum_fixture_db(path: &Path, rows: &[VellumFixtureRow<'_>]) -> io::Result<()> {
    if !allowed(path) {
        return Err(refused_d("Fixture database on this drive"));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let _ = fs::remove_file(path);
    let lib = WinSqlite::load()?;
    let db = lib.open_readwrite_create(path)?;
    db.exec(
        "PRAGMA journal_mode = DELETE;\
         CREATE TABLE entries (\
            id TEXT PRIMARY KEY,\
            created_at INTEGER NOT NULL,\
            mode TEXT NOT NULL,\
            raw TEXT NOT NULL,\
            text TEXT NOT NULL,\
            app TEXT DEFAULT '',\
            process TEXT DEFAULT '',\
            style TEXT DEFAULT 'clean',\
            duration_ms INTEGER NOT NULL,\
            words INTEGER DEFAULT 0,\
            stt_model TEXT DEFAULT '',\
            stt_ms INTEGER DEFAULT 0,\
            llm_ms INTEGER DEFAULT 0,\
            total_ms INTEGER DEFAULT 0,\
            status TEXT NOT NULL,\
            error TEXT DEFAULT '',\
            audio_path TEXT DEFAULT '',\
            cost REAL DEFAULT 0\
         );",
    )?;
    for row in rows {
        let sql = format!(
            "INSERT INTO entries (id, created_at, mode, raw, text, duration_ms, status, audio_path) \
             VALUES ({}, {}, {}, {}, {}, {}, {}, {});",
            sql_quote(row.id),
            row.created_at,
            sql_quote(row.mode),
            sql_quote(row.raw),
            sql_quote(row.text),
            row.duration_ms,
            sql_quote(row.status),
            sql_quote(row.audio_path),
        );
        db.exec(&sql)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(path: &Path, data: &[u8]) -> io::Result<()> {
        fs::write(path, data)
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap()
            .join("target")
            .join("import-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn snapshot_tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        fn walk(base: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
            entries.sort_by_key(|e| e.path());
            for e in entries {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else {
                    let rel = p.strip_prefix(base).unwrap().to_path_buf();
                    out.push((rel, fs::read(&p).unwrap()));
                }
            }
        }
        walk(root, root, &mut files);
        files
    }

    #[test]
    fn screencut_import_is_readonly_idempotent_and_refuses_d_drive() {
        let base = temp_dir("screencut");
        let store_dir = base.join("store");
        let sc_dir = base.join("captures");
        fs::create_dir_all(&sc_dir).unwrap();

        // 1. Valid screenshot
        let s1 = sc_dir.join("1710000001000");
        fs::create_dir_all(&s1).unwrap();
        fs::write(s1.join("original.png"), b"\x89PNG\r\n\x1a\nshot-bytes").unwrap();
        fs::write(s1.join("thumb.png"), b"\x89PNG\r\n\x1a\nthumb-bytes").unwrap();
        fs::write(
            s1.join("meta.json"),
            r#"{"name":"Sprint review board","w":1280,"h":720,"ext":"png","video":false,"edited":false}"#,
        )
        .unwrap();

        // 2. Valid clip
        let s2 = sc_dir.join("1710000002000");
        fs::create_dir_all(&s2).unwrap();
        fs::write(s2.join("original.mp4"), b"\x00\x00\x00\x18ftypmp42moov").unwrap();
        fs::write(
            s2.join("meta.json"),
            r#"{"name":"Demo walkthrough","w":1920,"h":1080,"ext":"mp4","video":true,"durationMs":4200}"#,
        )
        .unwrap();

        // 3. Valid OCR text entry
        let s3 = sc_dir.join("1710000003000");
        fs::create_dir_all(&s3).unwrap();
        fs::write(
            s3.join("meta.json"),
            r#"{"name":"Invoice snippet","kind":"text","ocr":"Total due: 420.00"}"#,
        )
        .unwrap();

        // 4. Disallowed D: path entry (must be refused!)
        let s4 = sc_dir.join("1710000004000");
        fs::create_dir_all(&s4).unwrap();
        fs::write(s4.join("original.png"), b"\x89PNG\r\n\x1a\nforbidden").unwrap();
        fs::write(
            s4.join("meta.json"),
            r#"{"name":"Forbidden D shot","w":800,"h":600,"ext":"png","saved":"D:\\Captures\\bad.png"}"#,
        )
        .unwrap();

        let before_tree = snapshot_tree(&sc_dir);

        let mut store = Store::open(&store_dir, save).unwrap();
        // Root D: path refused before touching disk.
        assert_eq!(
            import_screencut(&mut store, Path::new(r"D:\ScreenCut\captures"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );

        let probe_before = probe_screencut(&sc_dir, Some(&store));
        assert!(probe_before.available);
        assert_eq!(probe_before.total_entries, 3);
        assert_eq!(probe_before.importable_entries, 3);

        let first = import_screencut(&mut store, &sc_dir).unwrap();
        assert_eq!(first.imported, 3);
        assert_eq!(first.skipped_existing, 0);
        assert_eq!(first.refused_d_drive, 1);
        assert_eq!(store.len(), 3);

        // Re-running imports 0 duplicates!
        let second = import_screencut(&mut store, &sc_dir).unwrap();
        assert_eq!(second.imported, 0);
        assert_eq!(second.skipped_existing, 3);
        assert_eq!(second.refused_d_drive, 1);
        assert_eq!(store.len(), 3);

        // Reopening store preserves source_key deduplication across restarts.
        drop(store);
        let mut reloaded = Store::open(&store_dir, save).unwrap();
        assert_eq!(reloaded.len(), 3);
        let third = import_screencut(&mut reloaded, &sc_dir).unwrap();
        assert_eq!(third.imported, 0);
        assert_eq!(third.skipped_existing, 3);

        // Source fixture tree is 100% unchanged byte-for-byte!
        assert_eq!(snapshot_tree(&sc_dir), before_tree);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn vellum_import_via_winsqlite3_is_readonly_idempotent_and_refuses_d_drive() {
        let base = temp_dir("vellum");
        let store_dir = base.join("store");
        // A folder as a Windows user name can make it.
        let vellum_dir = base.join("Jörg 山田 #1 50%");
        let db_path = vellum_dir.join("history.db");

        create_vellum_fixture_db(
            &db_path,
            &[
                VellumFixtureRow {
                    id: "vel-001",
                    created_at: 1_710_000_100_000,
                    mode: "dictate",
                    raw: "um ship phase 2c cleanly",
                    text: "Ship Phase 2C cleanly.",
                    duration_ms: 2100,
                    status: "ok",
                    audio_path: "",
                },
                VellumFixtureRow {
                    id: "vel-002",
                    created_at: 1_710_000_200_000,
                    mode: "ask",
                    raw: "what is winsqlite3",
                    text: "Windows ships native winsqlite3.dll inside System32.",
                    duration_ms: 1400,
                    status: "ok",
                    audio_path: "",
                },
                VellumFixtureRow {
                    id: "vel-bad-d",
                    created_at: 1_710_000_300_000,
                    mode: "dictate",
                    raw: "secret on D",
                    text: "Should be refused because of D: audio_path.",
                    duration_ms: 900,
                    status: "ok",
                    audio_path: r"D:\Vellum\audio\bad.wav",
                },
                VellumFixtureRow {
                    id: "vel-err",
                    created_at: 1_710_000_400_000,
                    mode: "dictate",
                    raw: "",
                    text: "",
                    duration_ms: 100,
                    status: "error",
                    audio_path: "",
                },
            ],
        )
        .unwrap();

        let before_tree = snapshot_tree(&vellum_dir);
        let mut store = Store::open(&store_dir, save).unwrap();

        // Root D: DB path refused before loading or opening SQLite.
        assert_eq!(
            import_vellum(&mut store, Path::new(r"D:\Vellum\history.db"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );

        let probe = probe_vellum(&db_path, Some(&store));
        assert!(probe.available);
        assert_eq!(probe.total_entries, 2);
        assert_eq!(probe.importable_entries, 2);

        let first = import_vellum(&mut store, &db_path).unwrap();
        assert_eq!(first.imported, 2);
        assert_eq!(first.skipped_existing, 0);
        assert_eq!(first.refused_d_drive, 1);
        assert_eq!(first.skipped_invalid, 1);
        assert_eq!(store.len(), 2);
        assert!(store
            .rows()
            .any(|a| a.kind == Kind::Transcript && a.text.contains("Phase 2C")));
        assert!(store
            .rows()
            .any(|a| a.kind == Kind::Note && a.text.contains("winsqlite3.dll")));

        // Re-running imports 0 duplicates.
        let second = import_vellum(&mut store, &db_path).unwrap();
        assert_eq!(second.imported, 0);
        assert_eq!(second.skipped_existing, 2);
        assert_eq!(second.refused_d_drive, 1);

        // Source DB and directory have ZERO changes and ZERO sidecar files (-wal / -shm)!
        assert_eq!(snapshot_tree(&vellum_dir), before_tree);
        let _ = fs::remove_dir_all(&base);
    }
}
