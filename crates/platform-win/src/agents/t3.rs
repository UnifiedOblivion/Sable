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
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        length: i32,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> i32;
    fn sqlite3_bind_text(
        statement: *mut c_void,
        at: i32,
        text: *const c_char,
        length: i32,
        free: *const c_void,
    ) -> i32;
    fn sqlite3_step(statement: *mut c_void) -> i32;
    fn sqlite3_column_text(statement: *mut c_void, column: i32) -> *mut c_char;
    fn sqlite3_finalize(statement: *mut c_void) -> i32;
}

// Every statement here is asked about once a second for as long as agents
// work, against a file that can hold many gigabytes, so each must reach its
// rows by an index T3 keeps. `the_sample_is_read_by_index` holds them to it.
// The two halves of a union never share a row, as their states differ, and
// UNION ALL says so: a plain UNION sorts both by row and reads whole tables.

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
 UNION ALL
 SELECT rowid AS k FROM orchestration_v2_projection_runs
 WHERE rowid > coalesce((SELECT max(rowid) FROM orchestration_v2_projection_runs),0)-128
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
 WHERE o.thread_id=CASE WHEN json_valid(t.payload_json) THEN json_extract(t.payload_json,'$.lineage.parentThreadId') END),
 CASE WHEN r.status='running' AND json_valid(t.payload_json)
  THEN json_extract(t.payload_json,'$.blockedOnThreadWait')=1 END
FROM candidates c JOIN orchestration_v2_projection_runs r ON r.rowid=c.k
JOIN orchestration_v2_projection_threads t ON t.thread_id=r.thread_id
JOIN projection_projects p ON t.project_id=p.project_id
WHERE t.archived_at IS NULL AND t.deleted_at IS NULL AND p.deleted_at IS NULL
ORDER BY CASE WHEN r.status='queued' THEN 1 WHEN r.completed_at IS NULL THEN 0 ELSE 2 END,
 r.ordinal DESC,r.rowid LIMIT 256";

// All active sub-agents (even when their parent run already finished or
// `run_id` is NULL for nested provider-native helpers) plus recently finished
// ones so completion/failure status propagates to the owning session. The last
// column only keeps the owners in the order their sub-agents were made.
const SUBAGENTS: &CStr = c"
WITH sub_hits AS (
 SELECT rowid AS k FROM orchestration_v2_projection_subagents
 WHERE status NOT IN ('completed','failed','idle','cancelled','interrupted','rolled_back')
 UNION ALL
 SELECT rowid AS k FROM orchestration_v2_projection_subagents
 WHERE rowid > coalesce((SELECT max(rowid) FROM orchestration_v2_projection_subagents),0)-256
 AND status IN ('completed','failed')
 AND coalesce(completed_at,updated_at) >= strftime('%Y-%m-%dT%H:%M:%S','now','-15 minutes')
)
SELECT substr(s.thread_id,1,512),
 substr(coalesce(
  CASE WHEN json_valid(pt.payload_json)
   AND json_extract(pt.payload_json,'$.lineage.relationshipToParent')='subagent'
   THEN coalesce(json_extract(pt.payload_json,'$.lineage.rootThreadId'),
                 json_extract(pt.payload_json,'$.lineage.parentThreadId')) END,
  s.thread_id),1,512),
 substr(s.subagent_id,1,512),substr(coalesce(s.child_thread_id,''),1,512),
 substr(CASE WHEN json_valid(s.payload_json) THEN json_extract(s.payload_json,'$.title') END,1,96),
 substr(CASE WHEN json_valid(s.payload_json) THEN json_extract(s.payload_json,'$.model') END,1,100),
 s.status,strftime('%s',s.started_at),strftime('%s',coalesce(s.completed_at,s.updated_at)),
 CASE WHEN s.run_id IS NULL THEN '1'
  WHEN EXISTS (SELECT 1 FROM orchestration_v2_projection_runs r
   WHERE r.thread_id=s.thread_id AND r.run_id=s.run_id) THEN '1'
  ELSE '0' END,s.rowid
FROM sub_hits h
JOIN orchestration_v2_projection_subagents s ON s.rowid=h.k
LEFT JOIN orchestration_v2_projection_threads pt ON pt.thread_id=s.thread_id
ORDER BY s.started_at,s.rowid LIMIT 512";

// Owner threads whose own run finished outside the 15-minute QUERY window but
// still have an active or recently finished sub-agent. Asked with the owners
// SUBAGENTS has just named, as a JSON list.
const SUBAGENT_OWNERS: &CStr = c"
WITH latest AS (
 SELECT (SELECT r2.rowid FROM orchestration_v2_projection_runs r2
  WHERE r2.thread_id=o.value
   AND r2.status IN ('queued','preparing','starting','running','waiting','completed','failed')
  ORDER BY r2.ordinal DESC LIMIT 1) AS k
 FROM json_each(?1) o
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
 WHERE o.thread_id=CASE WHEN json_valid(t.payload_json) THEN json_extract(t.payload_json,'$.lineage.parentThreadId') END),
 CASE WHEN r.status='running' AND json_valid(t.payload_json)
  THEN json_extract(t.payload_json,'$.blockedOnThreadWait')=1 END
FROM latest l JOIN orchestration_v2_projection_runs r ON r.rowid=l.k
JOIN orchestration_v2_projection_threads t ON t.thread_id=r.thread_id
JOIN projection_projects p ON t.project_id=p.project_id
WHERE t.archived_at IS NULL AND t.deleted_at IS NULL AND p.deleted_at IS NULL
LIMIT 256";

// The newest step of every run at work, when the owner has asked to see what
// agents are doing: the kind of step, a tool's name, the file it touches, and
// the short description an agent gave a command. Never the command, a search,
// a message or any output. The unary plus keeps the scan on the thread's own
// order, so it stops at the first row. The states are named twice because
// SQLite takes T3's partial index only for the very list it was made with.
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
 AND (x.run_id=r.run_id OR x.run_id IS NULL)
 AND +x.type IN ('reasoning','assistant_message','command_execution','dynamic_tool','file_change',
  'file_search','web_search','todo_list','compaction','subagent')
 ORDER BY x.ordinal DESC LIMIT 1)
WHERE r.status IN ('queued','preparing','starting','running','waiting')
 AND r.status NOT IN ('queued','waiting') ORDER BY r.rowid LIMIT 256";

// A running turn can be blocked in a wait tool. Check only its newest item,
// by the thread's ordinal index. Even with step labels off, this returns just
// the thread id, never arguments, descriptions, results or other activity.
const CHILD_WAITS: &CStr = c"
SELECT substr(r.thread_id,1,512)
FROM orchestration_v2_projection_runs r
JOIN orchestration_v2_projection_turn_items i ON i.rowid=(
 SELECT x.rowid FROM orchestration_v2_projection_turn_items x
 WHERE x.thread_id=r.thread_id ORDER BY x.ordinal DESC LIMIT 1)
WHERE r.status IN ('queued','preparing','starting','running','waiting')
 AND +r.status='running' AND i.run_id=r.run_id
 AND i.type IN ('dynamic_tool','subagent') AND i.status IN ('running','in_progress')
 AND CASE WHEN json_valid(i.payload_json) THEN json_extract(i.payload_json,'$.toolName') END
 IN ('wait_agent','t3_thread_wait','mcp__t3_code_direct__t3_thread_wait','mcp__t3_code__t3_thread_wait',
     'mcp__t3-code__t3_thread_wait','t3-code-direct.t3_thread_wait')
LIMIT 256";

// Older providers can omit the T3 thread id from their hooks. Match the
// native session id of an active run, never a folder name or model. Older
// T3 versions without this optional table still report their sessions.
const NATIVE_HOOKS: &CStr = c"
SELECT p.driver, CASE WHEN json_valid(p.payload_json)
 THEN substr(json_extract(p.payload_json,'$.nativeThreadRef.nativeId'),1,121) END
FROM orchestration_v2_projection_runs r
JOIN orchestration_v2_projection_provider_threads p
 ON p.provider_thread_id=r.provider_thread_id AND p.thread_id=r.thread_id
JOIN orchestration_v2_projection_threads t ON t.thread_id=r.thread_id
WHERE t.deleted_at IS NULL AND t.archived_at IS NULL
 AND r.status IN ('queued','preparing','starting','running','waiting')
 AND p.driver IN ('codex','claudeAgent','claude')
ORDER BY r.rowid LIMIT 256";

const THREAD: usize = 14;
const SUBAGENT: usize = 11;
const STEP: usize = 5;

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A thread's row, and the thread that delegated it when it is a sub-agent.
fn session(cols: [&str; THREAD]) -> Option<(Session, String)> {
    let [id, title, project, provider, model, status, start, end, request, root, worktree, parent, parent_title, blocked] =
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
        main_state: Some(if blocked == "1" {
            Status::Waiting
        } else {
            state
        }),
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
    Some((row, parent.to_owned()))
}

struct KidRecord {
    owner: String,
    root_owner: String,
    child: Child,
    own_thread: String,
}
/// The sub-agents read, and the threads that own them, each with the row its
/// sub-agent stands in.
#[derive(Default)]
struct Kids {
    list: Vec<KidRecord>,
    owners: Vec<(i64, String)>,
}
impl Kids {
    /// Every owner once, as the JSON list SUBAGENT_OWNERS takes.
    fn owners(&mut self) -> String {
        self.owners.sort_unstable();
        let mut names = Vec::<&str>::new();
        for (_, name) in &self.owners {
            if !names.contains(&name.as_str()) {
                names.push(name)
            }
        }
        serde_json::to_string(&names).unwrap_or_default()
    }
}

/// A sub-agent of a run, with the thread that owns it, the root thread when
/// nested, and the thread it runs in when it has one.
fn child(cols: [&str; SUBAGENT], now: u64) -> Option<KidRecord> {
    let [thread, root_owner, id, own, title, model, status, start, end, valid, _] = cols;
    if valid != "1" {
        return None;
    }
    let state = match status {
        "completed" | "succeeded" => Status::Completed,
        "failed" | "error" => Status::Error,
        "waiting" | "waiting_for_approval" | "waiting_for_input" => Status::Waiting,
        "running" | "starting" | "preparing" | "queued" | "pending" | "in_progress" | "active" => {
            Status::Working
        }
        _ => return None,
    };
    let end_ts = end.parse().ok();
    let started_at = start.parse().ok().or(end_ts).unwrap_or(now);
    let updated_at = end_ts.unwrap_or(started_at);
    let title = clean(title);
    Some(KidRecord {
        owner: format!("t3:{thread}"),
        root_owner: format!("t3:{root_owner}"),
        child: Child {
            id: format!("t3:{}", if own.is_empty() { id } else { own }),
            title: if title.is_empty() {
                "Sub-agent".into()
            } else {
                title
            },
            model: clean(model),
            state,
            started_at,
            updated_at,
            activity: String::new(),
        },
        own_thread: own.to_owned(),
    })
}

fn push_child(children: &mut Vec<Child>, kid: Child) {
    if let Some(existing) = children.iter_mut().find(|c| c.id == kid.id) {
        let replace = match (existing.state, kid.state) {
            (Status::Completed | Status::Error, Status::Working | Status::Waiting) => true,
            (Status::Working, Status::Waiting) => true,
            (a, b) if a == b => kid.updated_at > existing.updated_at,
            _ => false,
        };
        if replace {
            *existing = kid;
        }
    } else {
        children.push(kid);
    }
}

/// Put every sub-agent under the thread that started it and derive each
/// session's effective status when sub-agents outlive the main orchestrator
/// turn. Delegated threads waiting for an answer keep their own row so the
/// request stays counted and directly openable.
fn nest(
    mut rows: Vec<(Session, String)>,
    kids: Vec<KidRecord>,
    now: u64,
    steps: bool,
) -> Vec<Session> {
    for rec in kids {
        if !rec.own_thread.is_empty()
            && rows
                .iter()
                .any(|(r, _)| r.id.strip_prefix("t3:") == Some(rec.own_thread.as_str()))
        {
            continue;
        }
        let idx = rows
            .iter()
            .position(|(r, _)| r.id == rec.owner)
            .or_else(|| rows.iter().position(|(r, _)| r.id == rec.root_owner));
        let Some((row, _)) = idx.map(|i| &mut rows[i]) else {
            continue;
        };
        let active = matches!(rec.child.state, Status::Working | Status::Waiting);
        let owner_active = matches!(row.state, Status::Working | Status::Waiting);
        let keep = active
            || now.saturating_sub(rec.child.updated_at) <= 20
            || (!owner_active && rec.child.updated_at > row.updated_at);
        if keep {
            push_child(&mut row.children, rec.child);
        }
    }
    // A delegate asking for approval stays independently openable. If it
    // is the last active child, don't turn its blocked parent back into a
    // worker just because the delegate is now outside the parent's list.
    let mut separate: std::collections::HashSet<_> = rows
        .iter()
        .filter(|(r, parent)| r.state == Status::Waiting && !parent.is_empty())
        .map(|(_, parent)| format!("t3:{parent}"))
        .collect();
    let passive = |r: &Session| r.main_state == Some(Status::Waiting) && r.attention_key.is_empty();
    // Nest delegated threads beneath their parent (including grandchildren,
    // bounded to 4 levels so cycles cannot loop).
    for _ in 0..4 {
        let mut moved_any = false;
        let mut at = 0;
        while at < rows.len() {
            let (row, parent) = &rows[at];
            if parent.is_empty() || row.state == Status::Waiting {
                at += 1;
                continue;
            }
            let Some(owner_idx) = rows
                .iter()
                .position(|(r, _)| r.id.strip_prefix("t3:") == Some(parent.as_str()))
            else {
                at += 1;
                continue;
            };
            if owner_idx == at {
                at += 1;
                continue;
            }
            // Wait until this row's own children are settled beneath it if it
            // has delegated children still sitting in `rows`.
            let my_thread = row.id.strip_prefix("t3:").map(str::to_owned);
            if let Some(my_thread) = my_thread {
                if rows
                    .iter()
                    .any(|(r, p)| !p.is_empty() && r.state != Status::Waiting && *p == my_thread)
                {
                    at += 1;
                    continue;
                }
            }
            let (row, _) = rows.remove(at);
            let owner_idx = if owner_idx > at {
                owner_idx - 1
            } else {
                owner_idx
            };
            let (owner, _) = &mut rows[owner_idx];
            let active = matches!(row.state, Status::Working | Status::Waiting);
            let owner_active = matches!(owner.state, Status::Working | Status::Waiting);
            let has_active_descendant = row
                .children
                .iter()
                .any(|c| matches!(c.state, Status::Working | Status::Waiting));
            let keep_self = active
                || now.saturating_sub(row.updated_at) <= 20
                || (!owner_active && row.updated_at > owner.updated_at);
            // The flat list can carry a delegate's own light or its active
            // descendants alone when that delegate is blocked on them.
            let blocked = passive(&row) && separate.contains(&row.id);
            if blocked {
                separate.insert(owner.id.clone());
            }
            if keep_self && !blocked && row.main_signal().is_some() {
                push_child(
                    &mut owner.children,
                    Child {
                        id: row.id,
                        title: row.title,
                        model: row.model,
                        state: row.state,
                        started_at: row.started_at,
                        updated_at: row.updated_at,
                        activity: row.activity,
                    },
                );
            }
            if keep_self || has_active_descendant {
                for grand in row.children {
                    push_child(&mut owner.children, grand);
                }
            }
            moved_any = true;
        }
        if !moved_any {
            break;
        }
    }
    rows.into_iter()
        .filter_map(|(mut row, _)| {
            let own_state = row.state;
            let own_updated = row.updated_at;
            let active_count = row
                .children
                .iter()
                .filter(|c| matches!(c.state, Status::Working | Status::Waiting))
                .count();
            let waiting_child = row.children.iter().any(|c| c.state == Status::Waiting);
            // A real pending request always wins. Without one, a waiting
            // run with live children needs no intervention from the user.
            if passive(&row) && active_count == 0 && separate.contains(&row.id) {
                return None;
            }
            let through_children = passive(&row) && active_count > 0;
            if through_children {
                row.activity.clear();
                row.detail.clone_from(&row.model);
            } else {
                row.main_state = Some(own_state);
            }
            if own_state == Status::Waiting && !through_children {
                row.state = Status::Waiting;
            } else if active_count > 0 {
                if waiting_child {
                    row.state = Status::Waiting;
                    row.detail = "Answer in T3 Code".into();
                    row.activity.clear();
                } else {
                    row.state = Status::Working;
                    if !matches!(own_state, Status::Working | Status::Waiting) {
                        if let Some(min_start) = row
                            .children
                            .iter()
                            .filter(|c| matches!(c.state, Status::Working | Status::Waiting))
                            .map(|c| c.started_at)
                            .min()
                        {
                            row.started_at = min_start;
                        }
                        if steps && row.activity.is_empty() {
                            if active_count == 1 {
                                let step = row
                                    .children
                                    .iter()
                                    .find(|c| c.state == Status::Working && !c.activity.is_empty())
                                    .map(|c| c.activity.clone());
                                row.activity = step.unwrap_or_else(|| "Running a sub-agent".into());
                            } else {
                                row.activity = format!("Running {active_count} sub-agents");
                            }
                        }
                        if row.detail.is_empty() || row.detail == "Completed" {
                            row.detail = if !row.model.is_empty() {
                                row.model.clone()
                            } else {
                                "Running a sub-agent".into()
                            };
                        }
                    }
                }
                if let Some(max_upd) = row.children.iter().map(|c| c.updated_at).max() {
                    row.updated_at = row.updated_at.max(max_upd);
                }
            } else {
                // Main turn is finished/errored and all children are terminal.
                // Propagate the latest post-parent completion or failure time.
                let mut latest_post: Option<u64> = None;
                let mut post_error = false;
                for c in &row.children {
                    if c.updated_at > own_updated {
                        latest_post =
                            Some(latest_post.map_or(c.updated_at, |t| t.max(c.updated_at)));
                        if c.state == Status::Error {
                            post_error = true;
                        }
                    }
                }
                if let Some(ts) = latest_post {
                    row.updated_at = ts;
                    if own_state == Status::Completed && post_error {
                        row.state = Status::Error;
                    }
                }
                // Keep only recently finished children on completed rows so old
                // helpers don't crowd the list.
                row.children
                    .retain(|c| now.saturating_sub(c.updated_at) <= 20);
            }
            // Prioritize active children before truncating to MAX_CHILDREN
            // while keeping each delegated thread followed by its own sub-agents.
            row.children.sort_by_key(|c| match c.state {
                Status::Waiting => 0,
                Status::Working => 1,
                Status::Error => 2,
                Status::Completed => 3,
            });
            row.children.truncate(MAX_CHILDREN);
            (row.expires() > now).then_some(row)
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub rows: Vec<Session>,
    pub status: &'static str,
    pub native_hooks: Vec<String>,
}

pub fn open_thread(s: &Session) -> bool {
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
    let url = format!("t3code://threads/{}/{}", env.trim(), launch::query(thread));
    crate::shell::handled(crate::shell::open(&url, "", "", false))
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
    if let Some(row) = session(cols) {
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
    let kids = &mut *context.cast::<Kids>();
    if cols[9] == "1" {
        kids.owners
            .push((cols[10].parse().unwrap_or(0), cols[1].to_owned()))
    }
    kids.list.extend(child(cols, seconds()));
    0
}
/// Ask SUBAGENT_OWNERS about `owners` and hand its rows to `collect`.
unsafe fn read_owners(db: *mut c_void, owners: &str, rows: &mut Vec<(Session, String)>) {
    const ROW: i32 = 100;
    let mut ask = ptr::null_mut();
    if sqlite3_prepare_v2(db, SUBAGENT_OWNERS.as_ptr(), -1, &mut ask, ptr::null_mut()) != 0 {
        return;
    }
    // `owners` outlives the statement, so SQLite may read it in place.
    let text = owners.as_ptr().cast();
    if sqlite3_bind_text(ask, 1, text, owners.len() as i32, ptr::null()) == 0 {
        while sqlite3_step(ask) == ROW {
            let mut values: [_; THREAD] =
                std::array::from_fn(|i| sqlite3_column_text(ask, i as i32));
            let to = ptr::from_mut(rows).cast();
            collect(to, THREAD as i32, values.as_mut_ptr(), ptr::null_mut());
        }
    }
    sqlite3_finalize(ask);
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

unsafe extern "C" fn collect_waits(
    context: *mut c_void,
    count: i32,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    let Some([thread]) = columns::<1>(count, values) else {
        return 1;
    };
    let rows = &mut *context.cast::<Vec<(Session, String)>>();
    if let Some((row, _)) = rows
        .iter_mut()
        .find(|(r, _)| r.state == Status::Working && r.id.strip_prefix("t3:") == Some(thread))
    {
        row.main_state = Some(Status::Waiting);
    }
    0
}

unsafe extern "C" fn collect_native_hooks(
    context: *mut c_void,
    count: i32,
    values: *mut *mut c_char,
    _: *mut *mut c_char,
) -> i32 {
    let Some([driver, id]) = columns::<2>(count, values) else {
        return 1;
    };
    if valid_id(id) {
        let harness = if driver == "codex" {
            AgentHarness::Codex
        } else {
            AgentHarness::Claude
        };
        (*context.cast::<Vec<String>>()).push(format!("{}-{id}", harness.slug()));
    }
    0
}

#[cfg(test)]
fn read(path: &Path, steps: bool) -> io::Result<Vec<Session>> {
    safe(path)?;
    Ok(read_verified(path, steps)?.rows)
}

fn read_verified(path: &Path, steps: bool) -> io::Result<Snapshot> {
    let name = CString::new(path.to_str().ok_or_else(invalid)?).map_err(|_| invalid())?;
    let mut rows = Vec::<(Session, String)>::new();
    let mut native_hooks = Vec::<String>::new();
    let mut kids = Kids::default();
    let mut db = ptr::null_mut();
    // SQLITE_OPEN_READONLY. No CREATE, no busy retries, no long-lived read
    // transaction or lock across samples. Never use immutable=1 on a live WAL.
    //
    // The connection is opened for each look and closed after it, a few
    // milliseconds in all, half of them spent reading T3's list of tables.
    // Kept open it would save that half, and for as long as agents work it
    // would stop T3 from moving or replacing the file and from emptying its
    // log on the way out: SQLite does that only for the last to leave. For
    // the same reason the file is never mapped, which would stop T3 from
    // making it shorter. A larger page cache would not help: a commit by
    // anyone else empties it.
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
        // Always query sub-agents even if `rows` is empty, because a sub-agent
        // can outlive its parent run past the 15-minute QUERY window.
        if rc == 0 {
            if sqlite3_exec(
                db,
                SUBAGENTS.as_ptr(),
                Some(collect_children),
                ptr::from_mut(&mut kids).cast(),
                ptr::null_mut(),
            ) != 0
            {
                kids.list.clear()
            } else if kids.list.iter().any(|k| {
                !rows
                    .iter()
                    .any(|(r, _)| r.id == k.owner || r.id == k.root_owner)
            }) {
                read_owners(db, &kids.owners(), &mut rows)
            }
        }
        let has_children = kids
            .list
            .iter()
            .any(|k| matches!(k.child.state, Status::Working | Status::Waiting))
            || rows.iter().any(|(r, p)| {
                !p.is_empty() && matches!(r.state, Status::Working | Status::Waiting)
            });
        if rc == 0 && has_children {
            sqlite3_exec(
                db,
                CHILD_WAITS.as_ptr(),
                Some(collect_waits),
                ptr::from_mut(&mut rows).cast(),
                ptr::null_mut(),
            );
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
        if rc == 0
            && rows
                .iter()
                .any(|(s, _)| matches!(s.state, Status::Working | Status::Waiting))
        {
            let result = sqlite3_exec(
                db,
                NATIVE_HOOKS.as_ptr(),
                Some(collect_native_hooks),
                ptr::from_mut(&mut native_hooks).cast(),
                ptr::null_mut(),
            );
            if result != 0 {
                native_hooks.clear();
            }
        }
        if !db.is_null() {
            sqlite3_close(db);
        }
        rc
    };
    match rc {
        0 => Ok(Snapshot {
            rows: nest(rows, kids.list, seconds(), steps),
            status: "Connected · Read-only",
            native_hooks,
        }),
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
    let leaf = |path: &Path| safe_leaf(path).ok()?.filter(|m| m.is_file());
    let index = dir.join("statev2.sqlite-shm");
    leaf(&index)?;
    fs::File::open(index).ok()?.read_exact(&mut head).ok()?;
    let file = |name: &str| {
        let data = leaf(&dir.join(name))?;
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

/// Read the database in full. `marked` says that `mark` has just looked at
/// the folder and all three files, and found each a plain one in its place.
fn sample(steps: bool, marked: bool) -> io::Result<Snapshot> {
    let Some(dir) = location() else {
        return Err(invalid());
    };
    if !marked {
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
    }
    read_verified(&dir.join("statev2.sqlite"), steps)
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
                    let sample = match sample(steps, now.is_some()) {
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
            let (row, parent) = session([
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
                "",
            ])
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
        // A live helper is not proof that its parent stopped working.
        assert_eq!(second.main_signal(), Some(Status::Working));
        assert_eq!(second.agent_count(Status::Working), 4);
        let main = |steps| {
            read(&path, steps)
                .unwrap()
                .into_iter()
                .find(|r| r.title == "Second")
                .unwrap()
        };
        execute(c"UPDATE orchestration_v2_projection_threads SET payload_json='{\"blockedOnThreadWait\":true}' WHERE thread_id='b';");
        assert_eq!(main(false).main_signal(), None);
        execute(c"UPDATE orchestration_v2_projection_threads SET payload_json='{}' WHERE thread_id='b';
            INSERT INTO orchestration_v2_projection_turn_items VALUES
            ('wait','b','b1',4,'dynamic_tool','running','{\"toolName\":\"mcp__t3_code_direct__t3_thread_wait\",\"input\":\"private\"}');");
        for steps in [false, true] {
            let blocked = main(steps);
            assert_eq!(blocked.state, Status::Working);
            assert_eq!(blocked.main_signal(), None);
            assert!(blocked.activity.is_empty() && blocked.attention_key.is_empty());
            assert_eq!(blocked.agent_count(Status::Working), 3);
            assert_eq!(blocked.agent_count(Status::Waiting), 0);
            assert!(!format!("{blocked:?}").contains("private"));
        }
        execute(c"UPDATE orchestration_v2_projection_turn_items SET payload_json='{\"toolName\":\"mcp__t3-code__t3_thread_wait\"}' WHERE turn_item_id='wait';");
        assert_eq!(main(false).main_signal(), None);
        execute(c"UPDATE orchestration_v2_projection_turn_items SET payload_json='{\"toolName\":\"t3-code-direct.t3_thread_wait\"}' WHERE turn_item_id='wait';");
        assert_eq!(main(true).main_signal(), None);
        execute(c"INSERT INTO orchestration_v2_projection_runtime_requests VALUES('real','b','pending',3);");
        assert_eq!(main(false).main_signal(), Some(Status::Waiting));
        execute(c"UPDATE orchestration_v2_projection_runtime_requests SET status='resolved' WHERE thread_id='b';
            UPDATE orchestration_v2_projection_turn_items SET status='completed' WHERE turn_item_id='wait';");
        assert_eq!(main(false).main_signal(), Some(Status::Working));
        execute(c"UPDATE orchestration_v2_projection_turn_items SET status='running',run_id='b0' WHERE turn_item_id='wait';");
        assert_eq!(main(false).main_signal(), Some(Status::Working));
        execute(c"UPDATE orchestration_v2_projection_turn_items SET run_id='b1' WHERE turn_item_id='wait';
            INSERT INTO orchestration_v2_projection_turn_items VALUES
            ('resume','b','b1',5,'reasoning','running','{}');");
        assert_eq!(main(true).main_signal(), Some(Status::Working));
        execute(c"UPDATE orchestration_v2_projection_runs SET status='waiting' WHERE run_id='b1';");
        assert_eq!(main(false).main_signal(), None);
        execute(c"UPDATE orchestration_v2_projection_runs SET status='running' WHERE run_id='b1';");
        execute(
            c"INSERT INTO orchestration_v2_projection_turn_items VALUES
            ('nested','e','e1',1,'dynamic_tool','running','{\"toolName\":\"wait_agent\"}');",
        );
        assert_eq!(main(false).agent_count(Status::Working), 3);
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
        // Thread b's own run completed, but its subagent n1 is still running:
        // Sable must keep showing Second as Working until n1 finishes.
        let rows = read(&path, true).unwrap();
        assert!(rows
            .iter()
            .any(|r| r.title == "First" && r.state == Status::Working));
        assert!(rows
            .iter()
            .any(|r| r.title == "Second" && r.state == Status::Working && !r.children.is_empty()));
        // Once the remaining subagents complete, Second transitions to Completed.
        execute(c"UPDATE orchestration_v2_projection_subagents SET status='completed',completed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE subagent_id IN ('n1','n5');");
        let rows = read(&path, true).unwrap();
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
    fn an_approval_on_its_own_row_does_not_wake_blocked_ancestors() {
        let session = |name: &str| Session {
            id: format!("t3:{name}"),
            host: AgentHost::T3Code,
            main_state: Some(Status::Waiting),
            state: Status::Working,
            ..Default::default()
        };
        let evaluate = |asking| {
            let mut child = session("kid");
            if asking {
                child.state = Status::Waiting;
                child.attention_key = "question".into();
            } else {
                child.main_state = Some(Status::Working);
            }
            nest(
                vec![
                    (session("root"), String::new()),
                    (session("middle"), "root".into()),
                    (child, "middle".into()),
                ],
                vec![],
                seconds(),
                false,
            )
        };
        for asking in [false, true, false] {
            let rows = evaluate(asking);
            assert_eq!(rows.len(), 1);
            let row = &rows[0];
            assert_eq!(row.agent_count(Status::Working), usize::from(!asking));
            assert_eq!(row.agent_count(Status::Waiting), usize::from(asking));
            if asking {
                assert_eq!(row.id, "t3:kid");
                assert_eq!(row.attention_key, "question");
            } else {
                assert_eq!(row.id, "t3:root");
                assert_eq!(row.main_signal(), None);
                assert_eq!(row.children[0].id, "t3:kid");
            }
        }
    }
    #[test]
    fn subagents_outliving_completed_parent_drive_working_error_and_completion() {
        let root = std::env::temp_dir().join(unique().unwrap());
        safe(&root).unwrap();
        fs::create_dir(&root).unwrap();
        let path = root.join("subagents.sqlite");
        let name = CString::new(path.to_str().unwrap()).unwrap();
        let mut db = ptr::null_mut();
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
            INSERT INTO projection_projects VALUES(1,'Sable',NULL,'C:\\Work\\sable');
            CREATE TABLE orchestration_v2_projection_threads(thread_id,title,project_id,archived_at,deleted_at,payload_json);
            INSERT INTO orchestration_v2_projection_threads VALUES
                ('old_parent','Old Orchestrator',1,NULL,NULL,'{}'),
                ('nested_holder','Nested',1,NULL,NULL,'{\"lineage\":{\"rootThreadId\":\"old_parent\",\"parentThreadId\":\"old_parent\",\"relationshipToParent\":\"subagent\"}}'),
                ('root_gc','Grandparent',1,NULL,NULL,'{}'),
                ('mid_gc','Child',1,NULL,NULL,'{\"lineage\":{\"parentThreadId\":\"root_gc\",\"relationshipToParent\":\"subagent\"}}'),
                ('leaf_gc','Grandchild',1,NULL,NULL,'{\"lineage\":{\"parentThreadId\":\"mid_gc\",\"relationshipToParent\":\"subagent\"}}');
            CREATE TABLE orchestration_v2_projection_runtime_requests(runtime_request_id,thread_id,status,created_at);
            CREATE TABLE orchestration_v2_projection_runs(run_id,thread_id,ordinal,status,provider,provider_instance_id,payload_json,requested_at,completed_at);
            INSERT INTO orchestration_v2_projection_runs VALUES
                ('op1','old_parent',1,'completed','antigravity_3','antigravity_3','{\"modelSelection\":{\"model\":\"gemini-4-neon\"}}',datetime('now','-45 minutes'),strftime('%Y-%m-%dT%H:%M:%fZ','now','-40 minutes')),
                ('rg1','root_gc',1,'completed','codex','codex','{\"modelSelection\":{\"model\":\"gpt-6\"}}',datetime('now','-10 minutes'),strftime('%Y-%m-%dT%H:%M:%fZ','now','-8 minutes')),
                ('mg1','mid_gc',1,'completed','codex','codex','{\"modelSelection\":{\"model\":\"gpt-6\"}}',datetime('now','-9 minutes'),strftime('%Y-%m-%dT%H:%M:%fZ','now','-7 minutes')),
                ('lg1','leaf_gc',1,'running','codex','codex','{\"modelSelection\":{\"model\":\"gpt-6\"}}',datetime('now','-30 seconds'),NULL);
            CREATE TABLE orchestration_v2_projection_subagents(subagent_id,thread_id,run_id,child_thread_id,status,started_at,completed_at,updated_at,payload_json);
            INSERT INTO orchestration_v2_projection_subagents VALUES
                ('s1','old_parent','op1','sub:native1','running',datetime('now','-25 seconds'),NULL,datetime('now'),'{\"title\":\"Audit notch\",\"model\":\"claude-sonnet\"}'),
                ('s2','nested_holder',NULL,'sub:native2','running',datetime('now','-15 seconds'),NULL,datetime('now'),'{\"title\":\"Nested helper\",\"model\":\"haiku\"}');
        ");
        let rows = read(&path, true).unwrap();
        let old = rows
            .iter()
            .find(|r| r.title == "Old Orchestrator")
            .expect("old parent loaded via SUBAGENT_OWNERS");
        assert_eq!(old.state, Status::Working);
        assert_eq!(old.main_state, Some(Status::Completed));
        assert_eq!(old.main_signal(), None);
        assert_eq!(old.agent_count(Status::Working), 2);
        assert_eq!(old.provider_label(), "Antigravity");
        assert_eq!(old.children.len(), 2);
        assert_eq!(old.activity, "Running 2 sub-agents");
        assert!(old.any_working());

        let gc = rows
            .iter()
            .find(|r| r.title == "Grandparent")
            .expect("grandparent promoted by grandchild");
        assert_eq!(gc.state, Status::Working);
        assert_eq!(gc.main_state, Some(Status::Completed));
        assert_eq!(
            gc.active_children(),
            1,
            "completed intermediate delegate must not inflate working count"
        );
        assert_eq!(gc.activity, "Running a sub-agent");
        assert!(gc
            .children
            .iter()
            .any(|c| c.title == "Grandchild" && c.state == Status::Working));

        // When both native subagents complete cleanly, Old Orchestrator shows
        // Completed with a fresh completion timestamp for the Notch badge.
        execute(c"UPDATE orchestration_v2_projection_subagents SET status='completed',completed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now');");
        let rows = read(&path, true).unwrap();
        let old = rows.iter().find(|r| r.title == "Old Orchestrator").unwrap();
        assert_eq!(old.state, Status::Completed);
        assert!(old.badge(seconds()));

        // If a post-parent subagent fails, the parent surfaces Error.
        execute(c"UPDATE orchestration_v2_projection_subagents SET status='failed',completed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE subagent_id='s2';");
        let rows = read(&path, true).unwrap();
        let old = rows.iter().find(|r| r.title == "Old Orchestrator").unwrap();
        assert_eq!(old.state, Status::Error);

        assert_eq!(unsafe { sqlite3_close(db) }, 0);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }

    /// A look must cost the same in a profile years old as in a new one. A
    /// table read from end to end once a second was most of what the observer
    /// cost: nine thousand small reads a second beside a 15 GB file.
    #[test]
    fn the_sample_is_read_by_index() {
        use windows::Win32::System::Threading::{GetProcessIoCounters, IO_COUNTERS};
        unsafe extern "C" fn plan(
            context: *mut c_void,
            count: i32,
            values: *mut *mut c_char,
            _: *mut *mut c_char,
        ) -> i32 {
            let step = CStr::from_ptr(*values.add(count as usize - 1));
            (*context.cast::<Vec<String>>()).push(step.to_string_lossy().into_owned());
            0
        }
        let root = std::env::temp_dir().join(unique().unwrap());
        fs::create_dir(&root).unwrap();
        let path = root.join("sample.sqlite");
        let name = CString::new(path.to_str().unwrap()).unwrap();
        let mut db = ptr::null_mut();
        let run = |db, sql: &CStr| unsafe {
            sqlite3_exec(db, sql.as_ptr(), None, ptr::null_mut(), ptr::null_mut())
        };
        unsafe {
            assert_eq!(sqlite3_open_v2(name.as_ptr(), &mut db, 6, ptr::null()), 0);
            let sample = CString::new(include_str!("t3-sample.sql")).unwrap();
            assert_eq!(run(db, &sample), 0);
            for sql in [
                QUERY,
                SUBAGENTS,
                SUBAGENT_OWNERS,
                ACTIVITY,
                CHILD_WAITS,
                NATIVE_HOOKS,
            ] {
                let sql = sql.to_str().unwrap();
                let sql = &sql[sql.find("WITH").or(sql.find("SELECT")).unwrap()..];
                let ask = CString::new(format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
                let mut steps = Vec::<String>::new();
                let to = ptr::from_mut(&mut steps).cast();
                assert_eq!(
                    sqlite3_exec(db, ask.as_ptr(), Some(plan), to, ptr::null_mut()),
                    0
                );
                assert!(steps.len() > 3);
                // `c`, `h`, `l` and `o` are the short lists made on the way.
                for step in steps.iter().filter(|s| s.starts_with("SCAN")) {
                    assert!(
                        step.contains("USING COVERING INDEX")
                            || matches!(step.split(' ').nth(1), Some("c" | "h" | "l" | "o")),
                        "{step} in {sql}"
                    );
                }
            }
            let reads = || {
                let mut io = IO_COUNTERS::default();
                GetProcessIoCounters(GetCurrentProcess(), &mut io).unwrap();
                io.ReadOperationCount
            };
            let before = reads();
            let snap = read_verified(&path, true).unwrap();
            let took = reads() - before;
            let rows = snap.rows;
            assert_eq!(snap.native_hooks.len(), 5);
            assert!(snap
                .native_hooks
                .contains(&"codex-native-thread-1".to_string()));
            assert_eq!(rows.len(), 5);
            assert!(rows.iter().all(|r| r.activity == "Run the sample"));
            assert_eq!(rows.iter().map(|r| r.children.len()).sum::<usize>(), 5);
            assert!(took < 900, "{took} reads for one look");
            assert_eq!(sqlite3_close(db), 0);
        }
        fs::remove_dir_all(root).unwrap();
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
        let snap = sample(true, false).unwrap();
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
