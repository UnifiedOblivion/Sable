//! Optional T3 Code v2 observer. Read only the local projection, never messages,
//! command inputs, provider credentials or approval contents. No T3 config writes.
use super::*;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    ptr,
    sync::{Arc, Mutex},
};

type Callback = unsafe extern "C" fn(*mut c_void, i32, *mut *mut c_char, *mut *mut c_char) -> i32;

#[link(name = "winsqlite3")]
extern "C" {
    fn sqlite3_open_v2(
        file: *const c_char,
        db: *mut *mut c_void,
        flags: i32,
        vfs: *const c_char,
    ) -> i32;
    fn sqlite3_close(db: *mut c_void) -> i32;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: Option<Callback>,
        context: *mut c_void,
        error: *mut *mut c_char,
    ) -> i32;
}

// The active branch uses T3's partial recovery index. Bound the history branch
// by rowid even when a profile holds years of runs. A queued follow-up must
// never mask a running turn or its unresolved question.
const QUERY: &CStr = c"
PRAGMA query_only=ON;
PRAGMA trusted_schema=OFF;
PRAGMA temp_store=MEMORY;
WITH candidates AS (
 SELECT rowid AS k FROM orchestration_v2_projection_runs
 WHERE status IN ('queued','preparing','starting','running','waiting')
 UNION
 SELECT rowid AS k FROM orchestration_v2_projection_runs
 WHERE rowid > (SELECT max(rowid)-128 FROM orchestration_v2_projection_runs)
 AND status IN ('completed','failed')
 AND completed_at >= strftime('%Y-%m-%dT%H:%M:%S','now','-15 minutes')
)
SELECT substr(t.thread_id,1,512),substr(t.title,1,120),substr(p.title,1,96),
 substr(coalesce(r.provider_instance_id,r.provider),1,100),
 substr(CASE WHEN json_valid(r.payload_json) THEN json_extract(r.payload_json,'$.modelSelection.model') END,1,100),
 r.status,strftime('%s',r.requested_at),strftime('%s',r.completed_at),
 (SELECT substr(a.runtime_request_id,1,180) FROM orchestration_v2_projection_runtime_requests a
 WHERE a.thread_id=t.thread_id AND a.status='pending' ORDER BY a.created_at DESC LIMIT 1)
FROM candidates c JOIN orchestration_v2_projection_runs r ON r.rowid=c.k
JOIN orchestration_v2_projection_threads t ON t.thread_id=r.thread_id
JOIN projection_projects p ON t.project_id=p.project_id
WHERE t.archived_at IS NULL AND t.deleted_at IS NULL AND p.deleted_at IS NULL
ORDER BY CASE WHEN r.status='queued' THEN 1 WHEN r.completed_at IS NULL THEN 0 ELSE 2 END,
 r.ordinal DESC LIMIT 256";

fn session(cols: [&str; 9], now: u64) -> Option<Session> {
    let [id, title, project, provider, model, status, start, end, request] = cols;
    if id.is_empty() {
        return None;
    }
    let started_at = start.parse().ok()?;
    let updated_at = end.parse().unwrap_or(started_at);
    let state = match status {
        "completed" => Status::Completed,
        "failed" => Status::Error,
        "waiting" => Status::Waiting,
        _ if !request.is_empty() => Status::Waiting,
        "running" | "preparing" | "starting" | "queued" => Status::Working,
        _ => return None,
    };
    let harness = match provider {
        "claudeAgent" | "claude" => AgentHarness::Claude,
        "cursor" => AgentHarness::Cursor,
        "kiro" => AgentHarness::Kiro,
        "opencode" => AgentHarness::OpenCode,
        // The native and web views use T3's own brand and the actual provider
        // ID for every observed thread, including arbitrary custom instances.
        _ => AgentHarness::Codex,
    };
    let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let row = Session {
        id: format!("t3:{id}"),
        host: AgentHost::T3Code,
        harness,
        state,
        started_at,
        updated_at,
        title: clean(title),
        project: clean(project),
        model: clean(model),
        provider: clean(provider),
        attention_key: request.into(),
        detail: if state == Status::Waiting {
            "Answer in T3 Code".into()
        } else {
            clean(model)
        },
        ..Default::default()
    };
    (row.expires() > now).then_some(row)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub rows: Vec<Session>,
    pub status: &'static str,
}

pub fn open_thread(s: &Session) -> bool {
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let Some(thread) = s.id.strip_prefix("t3:") else {
        return false;
    };
    let Some(dir) = location() else {
        return false;
    };
    let Ok(bytes) = bounded(&dir.join("environment-id")) else {
        return false;
    };
    let Ok(env) = std::str::from_utf8(&bytes) else {
        return false;
    };
    if !valid_id(env.trim())
        || thread.is_empty()
        || thread.len() > 512
        || matches!(thread, "." | "..")
    {
        return false;
    }
    let url = HSTRING::from(format!(
        "t3code://threads/{}/{}",
        env.trim(),
        launch::query(thread)
    ));
    unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &url,
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as isize
            > 32
    }
}

// sqlite3_exec borrows the column data for exactly one synchronous callback.
// Copy only the nine bounded columns above, with no SQL strings from the user.
unsafe extern "C" fn collect(
    context: *mut c_void,
    count: i32,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    if count != 9 || values.is_null() {
        return 1;
    }
    let rows = &mut *context.cast::<Vec<Session>>();
    let cols = std::array::from_fn(|i| {
        let p = *values.add(i);
        if p.is_null() {
            ""
        } else {
            CStr::from_ptr(p).to_str().unwrap_or_default()
        }
    });
    if let Some(row) = session(cols, seconds()) {
        if !rows.iter().any(|s| s.id == row.id) {
            rows.push(row);
        }
    }
    0
}

fn read(path: &Path) -> io::Result<Vec<Session>> {
    safe(path)?;
    let name = CString::new(path.to_str().ok_or_else(invalid)?).map_err(|_| invalid())?;
    let mut rows = Vec::<Session>::new();
    let mut db = ptr::null_mut();
    // SQLITE_OPEN_READONLY. No CREATE, no busy retries, no long-lived read
    // transaction or lock across samples. Never use immutable=1 on a live WAL.
    let rc = unsafe {
        let open = sqlite3_open_v2(name.as_ptr(), &mut db, 1, ptr::null());
        let rc = if open == 0 {
            sqlite3_exec(
                db,
                QUERY.as_ptr(),
                Some(collect),
                ptr::from_mut(&mut rows).cast(),
                ptr::null_mut(),
            )
        } else {
            open
        };
        if !db.is_null() {
            sqlite3_close(db);
        }
        rc
    };
    match rc {
        0 => Ok(rows),
        5 | 6 => Err(io::ErrorKind::WouldBlock.into()),
        _ => Err(io::Error::other("T3 Code activity format unavailable")),
    }
}

fn location() -> Option<PathBuf> {
    let base = std::env::var_os("T3CODE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|s| PathBuf::from(s).join(".t3")))?;
    let dir = base.join("userdata");
    files::allowed(&dir).then_some(dir)
}

fn sample() -> io::Result<Snapshot> {
    let Some(dir) = location() else {
        return Err(invalid());
    };
    // Require the existing sidecars so even SQLite's WAL bookkeeping need
    // not create these files in a closed or uninitialised installation.
    for name in ["statev2.sqlite", "statev2.sqlite-wal", "statev2.sqlite-shm"] {
        let path = dir.join(name);
        safe(&path)?;
        if !path.is_file() {
            return Ok(Snapshot {
                status: "Waiting for T3 Code v2",
                ..Default::default()
            });
        }
    }
    Ok(Snapshot {
        rows: read(&dir.join("statev2.sqlite"))?,
        status: "Connected · Read-only",
    })
}

pub struct Observer {
    snapshot: Arc<Mutex<Snapshot>>,
    _watch: Watch,
}
impl Observer {
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn start(thread: u32, message: u32) -> io::Result<Self> {
        let snapshot = Arc::new(Mutex::new(Snapshot {
            status: "Connecting…",
            ..Default::default()
        }));
        let dest = snapshot.clone();
        let cancel = Process(unsafe { CreateEventW(None, true, false, None) }?);
        let raw = cancel.0 .0 as usize;
        let join = std::thread::Builder::new()
            .name("T3 activity".into())
            .spawn(move || {
                let mut misses = 0;
                loop {
                    let sample = match sample() {
                        Ok(s) => {
                            misses = 0;
                            Some(s)
                        }
                        Err(_) if misses < 2 => {
                            misses += 1;
                            None
                        }
                        Err(_) => Some(Snapshot {
                            status: "Unavailable · Check T3 Code version",
                            ..Default::default()
                        }),
                    };
                    let mut wait = 1200;
                    if let Some(next) = sample {
                        if next.rows.is_empty() {
                            wait = 3000;
                        }
                        let mut current = dest.lock().unwrap_or_else(|e| e.into_inner());
                        if *current != next {
                            *current = next;
                            drop(current);
                            if unsafe { PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)) }
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    if unsafe { WaitForSingleObject(HANDLE(raw as _), wait) } != WAIT_TIMEOUT {
                        break;
                    }
                }
            })?;
        Ok(Self {
            snapshot,
            _watch: Watch(cancel, Some(join)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observations_never_authorize_a_tool_or_hide_custom_models() {
        for (name, status, pending, expected) in [
            ("codex", "running", "", Status::Working),
            ("claudeAgent", "running", "question", Status::Waiting),
            ("antigravity_3", "waiting", "", Status::Waiting),
            ("opencode", "failed", "", Status::Error),
            ("custom", "completed", "", Status::Completed),
        ] {
            let row = session(
                [
                    "thread",
                    "A\n title",
                    "Sable",
                    name,
                    "vendor/new-model",
                    status,
                    "1",
                    "999",
                    pending,
                ],
                1000,
            )
            .unwrap();
            assert_eq!(row.heading(), "A title");
            assert_eq!(row.provider, name);
            assert_eq!(row.model, "vendor/new-model");
            assert_eq!(row.state, expected);
            assert!(row.observed() && row.request().is_none());
        }
    }

    #[test]
    fn simultaneous_runs_are_grouped_by_thread_and_rechecked_without_writes() {
        let root = std::env::temp_dir().join(unique().unwrap());
        safe(&root).unwrap();
        fs::create_dir(&root).unwrap();
        let path = root.join("sample.sqlite");
        let name = CString::new(path.to_str().unwrap()).unwrap();
        let mut db = ptr::null_mut();
        // Create only this fresh fixture. The release observer opens read-only.
        assert_eq!(
            unsafe { sqlite3_open_v2(name.as_ptr(), &mut db, 6, ptr::null()) },
            0
        );
        let execute = |sql: &CStr| {
            assert_eq!(
                unsafe { sqlite3_exec(db, sql.as_ptr(), None, ptr::null_mut(), ptr::null_mut()) },
                0
            )
        };
        execute(c"
            PRAGMA journal_mode=WAL;
            CREATE TABLE projection_projects(project_id,title,deleted_at);
            INSERT INTO projection_projects VALUES(1,'Project',NULL);
            CREATE TABLE orchestration_v2_projection_threads(thread_id,title,project_id,archived_at,deleted_at);
            INSERT INTO orchestration_v2_projection_threads VALUES('a','First',1,NULL,NULL),('b','Second',1,NULL,NULL),('c','Archived',1,1,NULL),('d','Deleted',1,NULL,1);
            CREATE TABLE orchestration_v2_projection_runtime_requests(runtime_request_id,thread_id,status,created_at);
            INSERT INTO orchestration_v2_projection_runtime_requests VALUES('question','a','pending',1);
            CREATE TABLE orchestration_v2_projection_runs(thread_id,ordinal,status,provider,provider_instance_id,payload_json,requested_at,completed_at);
            INSERT INTO orchestration_v2_projection_runs VALUES
                ('a',1,'running','codex','codex','{\"modelSelection\":{\"model\":\"sample-1\"}}',datetime('now'),NULL),
                ('a',2,'queued','other','other','{}',datetime('now'),NULL),
                ('b',1,'running','custom','new-vendor','{\"modelSelection\":{\"model\":\"sample-2\"}}',datetime('now'),NULL),
                ('c',1,'running','c','c','{}',datetime('now'),NULL),
                ('d',1,'running','d','d','{}',datetime('now'),NULL);
        ");
        let rows = read(&path).unwrap();
        assert_eq!(rows.len(), 2);
        let first = rows.iter().find(|r| r.title == "First").unwrap();
        assert_eq!(first.model, "sample-1");
        assert_eq!(first.state, Status::Waiting);
        assert!(first.request().is_none());
        let second = rows.iter().find(|r| r.title == "Second").unwrap();
        assert_eq!(second.model, "sample-2");
        assert_eq!(second.provider, "new-vendor");
        execute(c"UPDATE orchestration_v2_projection_runtime_requests SET status='resolved';
            UPDATE orchestration_v2_projection_runs SET status='completed',completed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE thread_id='b';");
        let rows = read(&path).unwrap();
        assert!(rows
            .iter()
            .any(|r| r.title == "First" && r.state == Status::Working));
        assert!(rows
            .iter()
            .any(|r| r.title == "Second" && r.state == Status::Completed));
        execute(c"DROP TABLE orchestration_v2_projection_threads;");
        assert!(read(&path).is_err());
        assert_eq!(unsafe { sqlite3_close(db) }, 0);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn missing_database_is_never_created() {
        let path = std::env::current_dir()
            .unwrap()
            .join(format!("{}.sqlite", unique().unwrap()));
        assert!(read(&path).is_err());
        assert!(!path.exists());
    }

    #[test]
    #[ignore = "requires a running T3 Code v2 instance"]
    fn local_t3_metadata_only() {
        let start = std::time::Instant::now();
        let snap = sample().unwrap();
        assert_eq!(snap.status, "Connected · Read-only");
        assert!(snap
            .rows
            .iter()
            .all(|s| s.observed() && s.request().is_none()));
        println!(
            "{} local threads read in {:?}",
            snap.rows.len(),
            start.elapsed()
        );
    }
}
