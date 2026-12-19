//! Optional T3 Code v2 observer. Read only the local projection: a thread's
//! title, project folder, model and status, and the same for its sub-agents.
//! When the owner asks to see what agents are doing, also the name of the
//! step a working thread is on. Never messages, prompts, results, command
//! inputs, searches, provider credentials or approval contents. No T3 config
//! writes.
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
 WHERE a.thread_id=t.thread_id AND a.status='pending' ORDER BY a.created_at DESC LIMIT 1),
 substr(p.workspace_root,1,260),
 substr(CASE WHEN json_valid(t.payload_json) THEN json_extract(t.payload_json,'$.worktreePath') END,1,260),
 substr(CASE WHEN json_valid(t.payload_json)
  AND json_extract(t.payload_json,'$.lineage.relationshipToParent')='subagent'
  THEN json_extract(t.payload_json,'$.lineage.parentThreadId') END,1,512),
 (SELECT substr(o.title,1,120) FROM orchestration_v2_projection_threads o
 WHERE o.thread_id=CASE WHEN json_valid(t.payload_json) THEN json_extract(t.payload_json,'$.lineage.parentThreadId') END)
FROM candidates c JOIN orchestration_v2_projection_runs r ON r.rowid=c.k
JOIN orchestration_v2_projection_threads t ON t.thread_id=r.thread_id
JOIN projection_projects p ON t.project_id=p.project_id
WHERE t.archived_at IS NULL AND t.deleted_at IS NULL AND p.deleted_at IS NULL
ORDER BY CASE WHEN r.status='queued' THEN 1 WHEN r.completed_at IS NULL THEN 0 ELSE 2 END,
 r.ordinal DESC LIMIT 256";

// The sub-agents of every run still in progress: the ones at work, and the
// ones that ended in the last few seconds so their result is seen. Only the
// label, model and status are read, never a prompt, progress note or result.
const SUBAGENTS: &CStr = c"
SELECT substr(s.thread_id,1,512),substr(s.subagent_id,1,512),substr(coalesce(s.child_thread_id,''),1,512),
 substr(CASE WHEN json_valid(s.payload_json) THEN json_extract(s.payload_json,'$.title') END,1,96),
 substr(CASE WHEN json_valid(s.payload_json) THEN json_extract(s.payload_json,'$.model') END,1,100),
 s.status,strftime('%s',s.started_at),strftime('%s',coalesce(s.completed_at,s.updated_at))
FROM orchestration_v2_projection_runs r
JOIN orchestration_v2_projection_subagents s ON s.thread_id=r.thread_id AND s.run_id=r.run_id
WHERE r.status IN ('queued','preparing','starting','running','waiting')
 AND (s.completed_at IS NULL OR s.completed_at >= strftime('%Y-%m-%dT%H:%M:%S','now','-20 seconds'))
ORDER BY s.started_at LIMIT 512";

// The newest step of every run at work, when the owner has asked to see what
// agents are doing: the kind of step, a tool's name, the file it touches, and
// the short description an agent gave a command. Never the command, a search,
// a message or any output. The unary plus keeps the scan on the thread's own
// order, so it stops at the first row.
const ACTIVITY: &CStr = c"
SELECT substr(r.thread_id,1,512),substr(i.type,1,32),
 substr(CASE WHEN json_valid(i.payload_json) THEN json_extract(i.payload_json,'$.toolName') END,1,96),
 substr(CASE WHEN json_valid(i.payload_json) THEN coalesce(
  json_extract(i.payload_json,'$.fileName'),json_extract(i.payload_json,'$.input.file_path'),
  json_extract(i.payload_json,'$.input.path'),json_extract(i.payload_json,'$.input.Path')) END,1,260),
 substr(CASE WHEN json_valid(i.payload_json) THEN coalesce(
  json_extract(i.payload_json,'$.operation'),json_extract(i.payload_json,'$.description')) END,1,96)
FROM orchestration_v2_projection_runs r
JOIN orchestration_v2_projection_turn_items i ON i.rowid=(
 SELECT x.rowid FROM orchestration_v2_projection_turn_items x
 WHERE x.thread_id=r.thread_id
 AND +x.type IN ('reasoning','assistant_message','command_execution','dynamic_tool','file_change',
  'file_search','web_search','todo_list','compaction','subagent')
 ORDER BY x.ordinal DESC LIMIT 1)
WHERE r.status IN ('preparing','starting','running') LIMIT 256";

const THREAD: usize = 13;
const SUBAGENT: usize = 8;
const STEP: usize = 5;

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A thread's row, and the thread that delegated it when it is a sub-agent.
fn session(cols: [&str; THREAD], now: u64) -> Option<(Session, String)> {
    let [id, title, project, provider, model, status, start, end, request, root, worktree, parent, parent_title] =
        cols;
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
    // The folder the agent works in. A thread in a worktree keeps its
    // project's folder and names the worktree beside it.
    let path = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    let leaf = |s: &str| {
        Path::new(s.trim_end_matches(['\\', '/']))
            .file_name()
            .and_then(|n| n.to_str())
            .map(String::from)
            .unwrap_or_default()
    };
    let row = Session {
        id: format!("t3:{id}"),
        host: AgentHost::T3Code,
        harness,
        state,
        started_at,
        updated_at,
        title: clean(title),
        project: if root.trim().is_empty() {
            clean(project)
        } else {
            path(root)
        },
        worktree: Some(leaf(&path(worktree)))
            .filter(|w| !w.is_empty() && !leaf(root).eq_ignore_ascii_case(w))
            .unwrap_or_default(),
        parent_title: if parent.is_empty() {
            String::new()
        } else {
            clean(parent_title)
        },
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
    (row.expires() > now).then(|| (row, parent.to_owned()))
}

/// A sub-agent of a run, with the thread that owns it and the thread it runs
/// in when it has one. A sub-agent that stopped without a result is left out.
fn child(cols: [&str; SUBAGENT]) -> Option<(String, Child, String)> {
    let [thread, id, own, title, model, status, start, end] = cols;
    let state = match status {
        "completed" => Status::Completed,
        "failed" => Status::Error,
        "waiting" => Status::Waiting,
        "idle" | "cancelled" | "interrupted" | "rolled_back" => return None,
        _ => Status::Working,
    };
    let started_at = start.parse().ok()?;
    let title = clean(title);
    Some((
        format!("t3:{thread}"),
        Child {
            id: format!("t3:{}", if own.is_empty() { id } else { own }),
            title: if title.is_empty() {
                "Sub-agent".into()
            } else {
                title
            },
            model: clean(model),
            state,
            started_at,
            updated_at: end.parse().unwrap_or(started_at),
        },
        own.to_owned(),
    ))
}

/// Put every sub-agent under the thread that started it. A delegated thread
/// has a row of its own: it moves under its parent's row when that row is
/// shown, with its own sub-agents after it. One that waits for an answer keeps
/// its row, so the request is still counted and can be opened.
fn nest(mut rows: Vec<(Session, String)>, kids: Vec<(String, Child, String)>) -> Vec<Session> {
    for (owner, kid, own) in kids {
        if !own.is_empty() && rows.iter().any(|(r, _)| r.id == format!("t3:{own}")) {
            continue;
        }
        if let Some((row, _)) = rows.iter_mut().find(|(r, _)| r.id == owner) {
            if !row.children.iter().any(|c| c.id == kid.id) {
                row.children.push(kid)
            }
        }
    }
    let mut at = 0;
    while at < rows.len() {
        let (row, parent) = &rows[at];
        let parent = format!("t3:{parent}");
        let nested = !rows[at].1.is_empty()
            && row.state != Status::Waiting
            && rows.iter().any(|(r, p)| r.id == parent && p.is_empty());
        if !nested {
            at += 1;
            continue;
        }
        let (row, _) = rows.remove(at);
        let (owner, _) = rows.iter_mut().find(|(r, _)| r.id == parent).unwrap();
        owner.children.push(Child {
            id: row.id,
            title: row.title,
            model: row.model,
            state: row.state,
            started_at: row.started_at,
            updated_at: row.updated_at,
        });
        owner.children.extend(row.children);
    }
    rows.into_iter()
        .map(|(mut row, _)| {
            row.children.truncate(MAX_CHILDREN);
            row
        })
        .collect()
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
// Copy only the bounded columns above, with no SQL strings from the user.
unsafe fn columns<const N: usize>(
    count: i32,
    values: *mut *mut c_char,
) -> Option<[&'static str; N]> {
    if count as usize != N || values.is_null() {
        return None;
    }
    Some(std::array::from_fn(|i| {
        let p = *values.add(i);
        if p.is_null() {
            ""
        } else {
            CStr::from_ptr(p).to_str().unwrap_or_default()
        }
    }))
}
unsafe extern "C" fn collect(
    context: *mut c_void,
    count: i32,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    let Some(cols) = columns::<THREAD>(count, values) else {
        return 1;
    };
    let rows = &mut *context.cast::<Vec<(Session, String)>>();
    if let Some(row) = session(cols, seconds()) {
        if !rows.iter().any(|(s, _)| s.id == row.0.id) {
            rows.push(row);
        }
    }
    0
}
unsafe extern "C" fn collect_children(
    context: *mut c_void,
    count: i32,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    let Some(cols) = columns::<SUBAGENT>(count, values) else {
        return 1;
    };
    let kids = &mut *context.cast::<Vec<(String, Child, String)>>();
    kids.extend(child(cols));
    0
}
unsafe extern "C" fn collect_steps(
    context: *mut c_void,
    count: i32,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    let Some([thread, kind, tool, subject, note]) = columns::<STEP>(count, values) else {
        return 1;
    };
    let rows = &mut *context.cast::<Vec<(Session, String)>>();
    let id = format!("t3:{thread}");
    if let Some((row, _)) = rows
        .iter_mut()
        .find(|(r, _)| r.id == id && r.state == Status::Working)
    {
        row.activity = activity(kind, tool, subject, note)
    }
    0
}

#[cfg(test)]
fn read(path: &Path, steps: bool) -> io::Result<Vec<Session>> {
    safe(path)?;
    read_verified(path, steps)
}

fn read_verified(path: &Path, steps: bool) -> io::Result<Vec<Session>> {
    let name = CString::new(path.to_str().ok_or_else(invalid)?).map_err(|_| invalid())?;
    let mut rows = Vec::<(Session, String)>::new();
    let mut kids = Vec::<(String, Child, String)>::new();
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
        // A T3 Code build without the sub-agent table still shows its threads.
        if rc == 0
            && !rows.is_empty()
            && sqlite3_exec(
                db,
                SUBAGENTS.as_ptr(),
                Some(collect_children),
                ptr::from_mut(&mut kids).cast(),
                ptr::null_mut(),
            ) != 0
        {
            kids.clear()
        }
        // Nor does a build whose steps are kept another way lose anything else.
        if steps && rc == 0 && rows.iter().any(|(r, _)| r.state == Status::Working) {
            sqlite3_exec(
                db,
                ACTIVITY.as_ptr(),
                Some(collect_steps),
                ptr::from_mut(&mut rows).cast(),
                ptr::null_mut(),
            );
        }
        if !db.is_null() {
            sqlite3_close(db);
        }
        rc
    };
    match rc {
        0 => Ok(nest(rows, kids)),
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

/// What tells one state of the database from the next without opening it.
/// Every commit rewrites the head of the write-ahead index, and moves the
/// log's time. Nothing here is read from a thread or a run.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Mark {
    head: [u8; 48],
    files: [(u64, Option<std::time::SystemTime>); 2],
}
fn safe_leaf(path: &Path) -> io::Result<Option<fs::Metadata>> {
    use std::os::windows::fs::MetadataExt;
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 => Err(invalid()),
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn mark(dir: &Path) -> Option<Mark> {
    use std::io::Read;
    safe(dir).ok()?;
    let mut head = [0; 48];
    let index = dir.join("statev2.sqlite-shm");
    safe_leaf(&index).ok()??;
    fs::File::open(index).ok()?.read_exact(&mut head).ok()?;
    let file = |name: &str| {
        let data = safe_leaf(&dir.join(name)).ok()??;
        Some((data.len(), data.modified().ok()))
    };
    Some(Mark {
        head,
        files: [file("statev2.sqlite")?, file("statev2.sqlite-wal")?],
    })
}
/// The last full read: what the database looked like, whether steps were
/// read, and when. An unchanged database is not opened again until `STALE`
/// has passed, which is when a finished row may be due to leave the list.
type Seen = Option<(Mark, bool, std::time::Instant)>;
const STALE: [std::time::Duration; 2] = [
    std::time::Duration::from_secs(5),
    std::time::Duration::from_secs(15),
];
fn unchanged(seen: &Seen, now: Option<Mark>, steps: bool, idle: bool) -> bool {
    match (seen, now) {
        (Some((then, read, at)), Some(now)) => {
            *then == now && *read == steps && at.elapsed() < STALE[usize::from(idle)]
        }
        _ => false,
    }
}

fn sample(steps: bool) -> io::Result<Snapshot> {
    let Some(dir) = location() else {
        return Err(invalid());
    };
    safe(&dir)?;
    // Require the existing sidecars so even SQLite's WAL bookkeeping need
    // not create these files in a closed or uninitialised installation.
    for name in ["statev2.sqlite", "statev2.sqlite-wal", "statev2.sqlite-shm"] {
        match safe_leaf(&dir.join(name))? {
            Some(m) if m.file_type().is_file() => (),
            _ => {
                return Ok(Snapshot {
                    status: "Waiting for T3 Code v2",
                    ..Default::default()
                });
            }
        }
    }
    Ok(Snapshot {
        rows: read_verified(&dir.join("statev2.sqlite"), steps)?,
        status: "Connected · Read-only",
    })
}

pub struct Observer {
    snapshot: Arc<Mutex<Snapshot>>,
    steps: Arc<std::sync::atomic::AtomicBool>,
    _watch: Watch,
}
impl Observer {
    /// Whether to read the step each working thread is on. Off by default.
    pub fn follow_steps(&self, on: bool) {
        self.steps.store(on, std::sync::atomic::Ordering::Relaxed)
    }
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
        let steps = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let follow = steps.clone();
        let cancel = Process(unsafe { CreateEventW(None, true, false, None) }?);
        let raw = cancel.0 .0 as usize;
        let join = std::thread::Builder::new()
            .name("T3 activity".into())
            .spawn(move || {
                let mut misses = 0;
                let (mut seen, mut idle): (Seen, bool) = (None, false);
                loop {
                    let steps = follow.load(std::sync::atomic::Ordering::Relaxed);
                    // Taken before the read, so a commit during it is read next.
                    let now = location().and_then(|dir| mark(&dir));
                    if unchanged(&seen, now, steps, idle) {
                        let wait = if idle { 3000 } else { 1200 };
                        if unsafe { WaitForSingleObject(HANDLE(raw as _), wait) } != WAIT_TIMEOUT {
                            break;
                        }
                        continue;
                    }
                    seen = None;
                    let sample = match sample(steps) {
                        Ok(s) => {
                            misses = 0;
                            seen = now.map(|m| (m, steps, std::time::Instant::now()));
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
                        idle = next.rows.is_empty();
                        if idle {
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
            steps,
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
            let (row, parent) = session(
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
                    r"C:\Work\sable",
                    r"C:\Work\trees\sable\notch-rim\",
                    "",
                    "",
                ],
                1000,
            )
            .unwrap();
            assert!(parent.is_empty() && row.parent_title.is_empty());
            assert_eq!(
                (row.project_name(), row.worktree.as_str()),
                ("sable", "notch-rim")
            );
            assert_eq!(row.heading(), "A title");
            assert_eq!(row.provider, name);
            assert_eq!(row.model, "vendor/new-model");
            assert_eq!(row.state, expected);
            assert!(row.observed() && row.request().is_none());
        }
    }

    #[test]
    fn an_unchanged_database_is_not_opened_again_until_it_may_be_stale() {
        let root = std::env::temp_dir().join(unique().unwrap());
        safe(&root).unwrap();
        fs::create_dir(&root).unwrap();
        assert!(mark(&root).is_none());
        let shm = root.join("statev2.sqlite-shm");
        fs::write(&shm, [7; 136]).unwrap();
        fs::write(root.join("statev2.sqlite"), [1; 64]).unwrap();
        // A short index is no mark at all, so the database is read in full.
        assert!(mark(&root).is_none());
        fs::write(root.join("statev2.sqlite-wal"), [2; 64]).unwrap();
        let first = mark(&root).unwrap();
        assert_eq!(mark(&root), Some(first));
        let now = std::time::Instant::now();
        let seen = Some((first, true, now));
        assert!(unchanged(&seen, Some(first), true, false));
        // Asking for steps, a missing mark and a first read all read in full.
        assert!(!unchanged(&seen, Some(first), false, false));
        assert!(!unchanged(&seen, None, true, false));
        assert!(!unchanged(&None, Some(first), true, false));
        // A commit rewrites the head of the index even when no size moves.
        let mut bytes = [7; 136];
        bytes[8] = 8;
        fs::write(&shm, bytes).unwrap();
        let next = mark(&root).unwrap();
        assert_ne!(next.head, first.head);
        assert!(!unchanged(&seen, Some(next), true, false));
        // Rows on show are read again within five seconds, an empty list
        // within fifteen.
        let old = Some((first, true, now - std::time::Duration::from_secs(6)));
        assert!(!unchanged(&old, Some(first), true, false));
        assert!(unchanged(&old, Some(first), true, true));
        let older = Some((first, true, now - std::time::Duration::from_secs(16)));
        assert!(!unchanged(&older, Some(first), true, true));
        fs::remove_dir_all(root).unwrap();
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
            CREATE TABLE projection_projects(project_id,title,deleted_at,workspace_root);
            INSERT INTO projection_projects VALUES(1,'Project',NULL,'C:\\Work\\project');
            CREATE TABLE orchestration_v2_projection_threads(thread_id,title,project_id,archived_at,deleted_at,payload_json);
            INSERT INTO orchestration_v2_projection_threads VALUES('a','First',1,NULL,NULL,'{\"worktreePath\":null}'),('b','Second',1,NULL,NULL,'not json'),('c','Archived',1,1,NULL,NULL),('d','Deleted',1,NULL,1,NULL),
                ('e','Delegate',1,NULL,NULL,'{\"worktreePath\":\"C:\\\\Work\\\\trees\\\\side\",\"lineage\":{\"parentThreadId\":\"b\",\"relationshipToParent\":\"subagent\"}}'),
                ('f','Orphan',1,NULL,NULL,'{\"lineage\":{\"parentThreadId\":\"c\",\"relationshipToParent\":\"subagent\"}}');
            CREATE TABLE orchestration_v2_projection_runtime_requests(runtime_request_id,thread_id,status,created_at);
            INSERT INTO orchestration_v2_projection_runtime_requests VALUES('question','a','pending',1);
            CREATE TABLE orchestration_v2_projection_runs(run_id,thread_id,ordinal,status,provider,provider_instance_id,payload_json,requested_at,completed_at);
            INSERT INTO orchestration_v2_projection_runs VALUES
                ('a1','a',1,'running','codex','codex','{\"modelSelection\":{\"model\":\"sample-1\"}}',datetime('now'),NULL),
                ('a2','a',2,'queued','other','other','{}',datetime('now'),NULL),
                ('b1','b',1,'running','custom','new-vendor','{\"modelSelection\":{\"model\":\"sample-2\"}}',datetime('now'),NULL),
                ('c1','c',1,'running','c','c','{}',datetime('now'),NULL),
                ('d1','d',1,'running','d','d','{}',datetime('now'),NULL),
                ('e1','e',1,'running','codex','codex','{\"modelSelection\":{\"model\":\"sample-3\"}}',datetime('now'),NULL),
                ('f1','f',1,'running','codex','codex','{}',datetime('now'),NULL);
            CREATE TABLE orchestration_v2_projection_subagents(subagent_id,thread_id,run_id,child_thread_id,status,started_at,completed_at,updated_at,payload_json);
            INSERT INTO orchestration_v2_projection_subagents VALUES
                ('n1','b','b1','sub:1','running',datetime('now','-90 seconds'),NULL,datetime('now'),'{\"title\":\"Find the\\n draw sizes\",\"model\":\"small\",\"prompt\":\"private\",\"result\":\"private\"}'),
                ('n2','b','b1','e','running',datetime('now','-60 seconds'),NULL,datetime('now'),'{\"title\":\"Delegate\"}'),
                ('n3','b','b1','sub:3','completed',datetime('now','-300 seconds'),strftime('%Y-%m-%dT%H:%M:%fZ','now','-120 seconds'),datetime('now'),'{\"title\":\"Long finished\"}'),
                ('n4','b','b1','sub:4','interrupted',datetime('now'),NULL,datetime('now'),'{\"title\":\"Stopped\"}'),
                ('n5','e','e1',NULL,'running',datetime('now','-30 seconds'),NULL,datetime('now'),'{}'),
                ('n6','b','b0','sub:6','running',datetime('now'),NULL,datetime('now'),'{\"title\":\"From an earlier run\"}');
        ");
        // No step is read until asked, and a build without the table reads on.
        assert!(read(&path, true)
            .unwrap()
            .iter()
            .all(|r| r.activity.is_empty()));
        execute(c"
            CREATE TABLE orchestration_v2_projection_turn_items(turn_item_id,thread_id,run_id,ordinal,type,status,payload_json);
            INSERT INTO orchestration_v2_projection_turn_items VALUES
                ('i1','b','b1',1,'command_execution','completed','{\"input\":\"private --flag\"}'),
                ('i2','b','b1',2,'dynamic_tool','running','{\"toolName\":\"Read\",\"input\":{\"file_path\":\"C:\\\\Work\\\\private\\\\notes.md\"}}'),
                ('i3','b','b1',3,'checkpoint','completed','{}'),
                ('i4','f','f1',1,'command_execution','running','{\"input\":\"private --flag\",\"description\":\"Run the tests\"}'),
                ('i5','f','f1',2,'user_message','completed','{\"text\":\"private\"}'),
                ('i6','a','a1',1,'file_change','completed','{\"fileName\":\"C:/Work/private/lib.rs\",\"operation\":\"edit\"}');
        ");
        assert!(read(&path, false)
            .unwrap()
            .iter()
            .all(|r| r.activity.is_empty()));
        let rows = read(&path, true).unwrap();
        let step = |title: &str| {
            rows.iter()
                .find(|r| r.title == title)
                .map(|r| r.activity.as_str())
        };
        // The newest step that says what the agent does, by the file's own
        // name. A thread that waits for an answer shows none.
        assert_eq!(step("Second"), Some("Reading notes.md"));
        assert_eq!(step("Orphan"), Some("Run the tests"));
        assert_eq!(step("First"), Some(""));
        assert_eq!(rows.len(), 3);
        let first = rows.iter().find(|r| r.title == "First").unwrap();
        assert_eq!(first.model, "sample-1");
        assert_eq!(first.state, Status::Waiting);
        assert!(first.request().is_none() && first.children.is_empty());
        assert_eq!(
            (first.project_name(), first.worktree.as_str()),
            ("project", "")
        );
        let second = rows.iter().find(|r| r.title == "Second").unwrap();
        assert_eq!(second.model, "sample-2");
        assert_eq!(second.provider, "new-vendor");
        // A delegated thread moves under its parent with its own sub-agent
        // after it. Only labels are read, and only for work still in progress.
        let kids: Vec<_> = second
            .children
            .iter()
            .map(|c| (c.title.as_str(), c.model.as_str(), c.state))
            .collect();
        assert_eq!(
            kids,
            [
                ("Find the draw sizes", "small", Status::Working),
                ("Delegate", "sample-3", Status::Working),
                ("Sub-agent", "", Status::Working),
            ]
        );
        assert!(!format!("{rows:?}").contains("private"));
        // Its parent is archived, so this one keeps a row and names the parent.
        let orphan = rows.iter().find(|r| r.title == "Orphan").unwrap();
        assert_eq!(orphan.parent_title, "Archived");
        // A delegate that waits for an answer keeps its own row.
        execute(c"INSERT INTO orchestration_v2_projection_runtime_requests VALUES('ask','e','pending',2);");
        let rows = read(&path, true).unwrap();
        let waiting = rows.iter().find(|r| r.title == "Delegate").unwrap();
        assert_eq!(
            (
                waiting.state,
                waiting.parent_title.as_str(),
                waiting.worktree.as_str()
            ),
            (Status::Waiting, "Second", "side")
        );
        let second = rows.iter().find(|r| r.title == "Second").unwrap();
        assert_eq!(second.children.len(), 1);
        // Without the sub-agent table the threads still read.
        execute(c"UPDATE orchestration_v2_projection_runtime_requests SET status='resolved' WHERE thread_id='e';
            ALTER TABLE orchestration_v2_projection_subagents RENAME TO moved;");
        assert_eq!(read(&path, true).unwrap().len(), 3);
        execute(c"ALTER TABLE moved RENAME TO orchestration_v2_projection_subagents;
            UPDATE orchestration_v2_projection_runs SET status='completed',completed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE thread_id IN ('e','f');");
        execute(c"UPDATE orchestration_v2_projection_runtime_requests SET status='resolved';
            UPDATE orchestration_v2_projection_runs SET status='completed',completed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE thread_id='b';");
        let rows = read(&path, true).unwrap();
        assert!(rows
            .iter()
            .any(|r| r.title == "First" && r.state == Status::Working));
        assert!(rows
            .iter()
            .any(|r| r.title == "Second" && r.state == Status::Completed));
        execute(c"DROP TABLE orchestration_v2_projection_threads;");
        assert!(read(&path, true).is_err());
        assert_eq!(unsafe { sqlite3_close(db) }, 0);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn missing_database_is_never_created() {
        let path = std::env::current_dir()
            .unwrap()
            .join(format!("{}.sqlite", unique().unwrap()));
        assert!(read(&path, true).is_err());
        assert!(!path.exists());
    }

    #[test]
    #[ignore = "requires a running T3 Code v2 instance"]
    fn local_t3_metadata_only() {
        let start = std::time::Instant::now();
        let snap = sample(true).unwrap();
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
        // The check that stands in for a read while nothing has changed.
        let dir = location().unwrap();
        let start = std::time::Instant::now();
        for _ in 0..100 {
            assert!(mark(&dir).is_some());
        }
        println!("one unchanged check takes {:?}", start.elapsed() / 100);
    }
}
