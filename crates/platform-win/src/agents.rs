//! Local, event-driven agent transport. Reading a snapshot never installs integrations.
use crate::{files, preferences::*, storage, Process};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Write;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{Threading::*, IO::*},
        UI::WindowsAndMessaging::*,
    },
};
pub mod hooks;
pub mod launch;
pub mod t3;

const CODEX_RECHECK_SECS: u64 = 10;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Status {
    Waiting,
    #[default]
    Working,
    Error,
    Completed,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Session {
    pub id: String,
    pub harness: AgentHarness,
    pub host: AgentHost,
    // Integrated terminals report the editor as their owning window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_app: Option<String>,
    pub project: String,
    pub state: Status,
    pub detail: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dispatch_key: Option<u64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source_thread: String,
    #[serde(skip)]
    pub attention_key: String,
    pub started_at: u64,
    pub updated_at: u64,
    pub pending_prompt: Option<String>,
    pub approval_id: Option<String>,
    pub pid: Option<u32>,
    /// Codex backend PID and Windows creation time. The window to focus
    /// (pid/hwnd) may belong to a completely different process.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codex_owner: Option<(u32, u64)>,
    pub hwnd: Option<isize>,
    /// The worktree folder a thread runs in, when it is not the project folder.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub worktree: String,
    /// Sub-agents this session started that are still at work or just ended.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Child>,
    /// The thread that delegated this one, when that thread has no row of its own.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub parent_title: String,
    /// Which Sable executable wrote the record. See [`stamp`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub via: String,
    /// The agent whose request the session waits on: "main" or a sub-agent's id.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub asker: String,
    /// What a working agent is doing now, in a few words. See [`activity`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub activity: String,
    /// The main agent's own state when sub-agents extend the session's lifetime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_state: Option<Status>,
}
/// Names a step of an agent's work in a few words: the kind of step, the
/// tool when it is one, and the file it touches. Only the file's own name is
/// kept from a path. A command's text, a search and a prompt are never shown;
/// a command is named by the short description its agent gave it, if any.
pub fn activity(kind: &str, tool: &str, subject: &str, note: &str) -> String {
    let file = Path::new(subject.trim().trim_end_matches(['\\', '/']))
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let file: String = file.chars().filter(|c| !c.is_control()).take(40).collect();
    let on = |verb: &str, bare: &str| {
        if file.is_empty() {
            bare.to_owned()
        } else {
            format!("{verb} {file}")
        }
    };
    // Tools arrive as `Read`, `mcp__server__tool`, `server.tool` or `Run tool`.
    let name = tool.trim().trim_start_matches("Run ");
    let (server, leaf) = match name.strip_prefix("mcp__").and_then(|n| n.split_once("__")) {
        Some(parts) => parts,
        None => name.rsplit_once('.').unwrap_or(("", name)),
    };
    let lower = leaf.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    match kind {
        "reasoning" => "Thinking".into(),
        "assistant_message" => "Writing a reply".into(),
        "todo_list" => "Planning".into(),
        "compaction" => "Tidying its context".into(),
        "subagent" => "Running a sub-agent".into(),
        "web_search" => "Searching the web".into(),
        "file_search" => "Searching files".into(),
        "file_change" => match note {
            "create" | "add" => on("Writing", "Writing a file"),
            "delete" | "remove" => on("Removing", "Removing a file"),
            _ => on("Editing", "Editing files"),
        },
        "command_execution" => {
            let note: String = note
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .collect();
            let note = note.trim();
            if note.is_empty() || note.chars().count() > 44 {
                "Running a command".into()
            } else {
                note.to_owned()
            }
        }
        _ if leaf.is_empty() => String::new(),
        _ if matches!(leaf, "Bash" | "PowerShell" | "shell") => "Running a command".into(),
        _ if matches!(leaf, "Read" | "NotebookRead") => on("Reading", "Reading files"),
        _ if matches!(leaf, "Edit" | "MultiEdit" | "NotebookEdit" | "apply_patch") => {
            on("Editing", "Editing files")
        }
        _ if leaf == "Write" => on("Writing", "Writing a file"),
        _ if matches!(leaf, "Grep" | "Glob" | "ToolSearch") => "Searching the code".into(),
        _ if matches!(leaf, "Agent" | "Task" | "delegate_task" | "spawn_agent") => {
            "Starting a sub-agent".into()
        }
        _ if matches!(leaf, "AskUserQuestion" | "ask_question") => "Asking a question".into(),
        _ if leaf == "Skill" => "Loading a skill".into(),
        _ if has(&["view_image", "screenshot"]) => "Looking at an image".into(),
        _ if has(&["web_search", "websearch", "webfetch", "web_fetch", "scrape"]) => {
            "Searching the web".into()
        }
        _ if !server.is_empty() => {
            let server: String = server
                .rsplit('.')
                .next()
                .unwrap_or(server)
                .chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
                .take(24)
                .collect();
            format!("Using {server}")
        }
        _ => {
            let tool: String = leaf
                .chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
                .take(28)
                .collect();
            if tool.is_empty() {
                String::new()
            } else {
                format!("Using {tool}")
            }
        }
    }
}
/// A sub-agent of a session: a helper the session's own agent started.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Child {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    pub state: Status,
    pub started_at: u64,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub activity: String,
}
/// The most sub-agents one session keeps.
pub const MAX_CHILDREN: usize = 24;
/// Names this executable in the records it writes. Hooks keep the path of the
/// copy that installed them, so a record with another stamp means the hooks
/// call a different Sable than the one showing the row.
pub fn stamp() -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    if let Ok(exe) = std::env::current_exe() {
        exe.to_string_lossy().to_lowercase().hash(&mut hash)
    }
    env!("CARGO_PKG_VERSION").hash(&mut hash);
    format!("{:016x}", hash.finish())
}
impl AgentHarness {
    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode",
            Self::Kiro => "Kiro",
            Self::Cursor => "Cursor",
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Kiro => "kiro",
            Self::Cursor => "cursor",
        }
    }
}
impl Session {
    // Correlate launch and hook without saving a prompt excerpt. This is
    // only an identity hint, never authority to approve a request.
    pub(super) fn prompt_key(&self, prompt: &str) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        self.id.hash(&mut hasher);
        prompt.trim().hash(&mut hasher);
        hasher.finish()
    }
    pub fn observed(&self) -> bool {
        self.host == AgentHost::T3Code && self.id.starts_with("t3:")
    }
    pub fn heading(&self) -> &str {
        if !self.title.is_empty() {
            &self.title
        } else if !self.observed()
            && (matches!(self.host, AgentHost::T3Code | AgentHost::Orca)
                || self.window_app.is_some())
        {
            self.host_name()
        } else if !self.provider.is_empty() {
            &self.provider
        } else {
            self.harness.label()
        }
    }
    pub fn host_name(&self) -> &'static str {
        match self.host {
            AgentHost::T3Code => "T3 Code",
            AgentHost::WindowsTerminal => "Terminal",
            AgentHost::Orca => "Orca",
            AgentHost::DesktopApp if self.window_app.as_deref() == Some("VSCode") => "VS Code",
            AgentHost::DesktopApp if self.window_app.as_deref() == Some("ChatGPT") => "ChatGPT",
            AgentHost::DesktopApp => self.harness.label(),
        }
    }
    pub fn project_name(&self) -> &str {
        Path::new(&self.project)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&self.project)
    }
    pub fn provider_label(&self) -> &str {
        if !self.observed() && matches!(self.host, AgentHost::T3Code | AgentHost::Orca) {
            return self.host_name();
        }
        if self.host != AgentHost::T3Code || self.provider.is_empty() {
            return self.harness.label();
        }
        let lower = self.provider.to_ascii_lowercase();
        if lower == "claudeagent" || lower == "claude" || lower.starts_with("claude") {
            "Claude Code"
        } else if lower == "codex" || lower.starts_with("codex") {
            "Codex"
        } else if lower.starts_with("antigravity") {
            "Antigravity"
        } else if lower == "opencode" || lower.starts_with("opencode") {
            "OpenCode"
        } else if lower == "cursor" || lower.starts_with("cursor") {
            "Cursor"
        } else if lower == "kiro" || lower.starts_with("kiro") {
            "Kiro"
        } else {
            &self.provider
        }
    }
    pub fn active_children(&self) -> usize {
        self.children
            .iter()
            .filter(|c| matches!(c.state, Status::Working | Status::Waiting))
            .count()
    }
    pub fn any_working(&self) -> bool {
        self.state == Status::Working || self.children.iter().any(|c| c.state == Status::Working)
    }
    fn codex_hook(&self) -> bool {
        self.state == Status::Working
            && self.harness == AgentHarness::Codex
            && !self.observed()
            && (self.codex_owner.is_some()
                || self.id.starts_with("codex-")
                || self.main_state == Some(Status::Working) && self.id.len() == 36)
    }
    /// A host can exit without another file change. Only working Codex
    /// hooks need a recheck. Keep the expiry separate from this wake-up.
    pub fn next_check(&self, now: u64) -> u64 {
        if self.codex_hook() {
            self.expires().min(now.saturating_add(CODEX_RECHECK_SECS))
        } else if self.state == Status::Completed && self.badge(now) {
            self.updated_at.saturating_add(6)
        } else {
            self.expires()
        }
    }
    pub fn expires(&self) -> u64 {
        if self.observed() && matches!(self.state, Status::Working | Status::Waiting) {
            return u64::MAX;
        }
        self.updated_at.saturating_add(match self.state {
            Status::Completed => 300,
            Status::Error => 900,
            Status::Waiting => 600,
            Status::Working => 86400,
        })
    }
    pub fn badge(&self, now: u64) -> bool {
        self.state != Status::Completed || now.saturating_sub(self.updated_at) < 6
    }
    pub fn request(&self) -> Option<&str> {
        self.approval_id
            .as_deref()
            .filter(|id| self.state == Status::Waiting && valid_id(id))
    }
}
pub fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn unique() -> io::Result<String> {
    let id = unsafe { windows::Win32::System::Com::CoCreateGuid() }?;
    Ok(format!("{id:?}"))
}
fn valid_id(s: &str) -> bool {
    let reserved = ["CON", "AUX", "NUL", "PRN"];
    !s.is_empty()
        && s.len() <= 120
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !reserved.iter().any(|name| s.eq_ignore_ascii_case(name))
        && !(s.len() == 4
            && (s[..3].eq_ignore_ascii_case("COM") || s[..3].eq_ignore_ascii_case("LPT"))
            && s.as_bytes()[3].is_ascii_digit())
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "Invalid agent path or record")
}
/// Check every existing ancestor *before* entering it, including on writes to new folders.
fn safe(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    if !files::allowed(path) {
        return Err(invalid());
    }
    for p in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(p) {
            Ok(m) if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 => {
                return Err(invalid())
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => (),
        }
    }
    Ok(())
}
fn bounded(path: &Path) -> io::Result<Vec<u8>> {
    safe(path)?;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err(invalid());
    }
    Ok(bytes)
}
// A different file per writer, never follow a pre-existing temporary link.
fn write_atomic(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    safe(path)?;
    let parent = path.parent().ok_or_else(invalid)?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!("{}.tmp", unique()?));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if replace {
            fs::rename(&tmp, path)
        } else {
            unsafe {
                MoveFileW(
                    &HSTRING::from(tmp.as_os_str()),
                    &HSTRING::from(path.as_os_str()),
                )
            }
            .map_err(io::Error::from)
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

/// The hook records as last read, by session. Every record is replaced whole
/// by a new file, so one whose stamp has not moved says what it said before.
#[derive(Default)]
pub struct Records {
    files: std::collections::HashMap<String, (Stamp, Option<std::sync::Arc<Session>>)>,
    legacy_codex: Option<(u64, Option<u64>)>,
}
impl Records {
    fn exited(&mut self, s: &Session, now: u64) -> bool {
        if !s.codex_hook() {
            return false;
        }
        if let Some((pid, birth)) = s.codex_owner {
            let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
            let process = match unsafe { OpenProcess(access, false, pid) } {
                Ok(p) => Process(p),
                Err(e) => return e.code() == ERROR_INVALID_PARAMETER.to_hresult(),
            };
            return unsafe { WaitForSingleObject(process.0, 0) == WAIT_OBJECT_0 }
                || crate::times(process.0).is_ok_and(|(actual, _)| actual != birth);
        }
        // One inventory for all pre-upgrade hooks. Never use an inventory
        // from before the event, even for two events in the same second.
        if now <= s.updated_at {
            return false;
        }
        let recent = self
            .legacy_codex
            .filter(|(at, _)| *at > s.updated_at && *at <= now && now - at < CODEX_RECHECK_SECS);
        let (_, oldest) = recent.unwrap_or_else(|| {
            let census = (now, crate::discovery::oldest_codex_start());
            self.legacy_codex = Some(census);
            census
        });
        oldest.is_some_and(|first| first > s.updated_at)
    }
}
/// What the folder's list says of a file: written, created and its length.
#[derive(Clone, Copy, PartialEq)]
struct Stamp(u64, u64, u64);
impl Stamp {
    /// None for a link, which is never followed.
    fn of(m: &fs::Metadata) -> Option<Self> {
        use std::os::windows::fs::MetadataExt;
        (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
            .then(|| Self(m.last_write_time(), m.creation_time(), m.file_size()))
    }
    /// Old enough to be trusted. Windows writes file times by its clock's
    /// ticks, so two records in one tick could carry the same stamp.
    fn settled(self) -> bool {
        const EPOCH: u64 = 11_644_473_600;
        self.0 / 10_000_000 + 2 < seconds() + EPOCH
    }
}

#[derive(Clone)]
pub struct Store(PathBuf);
impl Store {
    pub fn local() -> io::Result<Self> {
        Self::at(storage::data_dir().ok_or_else(invalid)?.join("agents"))
    }
    pub fn at(root: PathBuf) -> io::Result<Self> {
        safe(&root)?;
        Ok(Self(root))
    }
    fn folder(&self, name: &str) -> io::Result<PathBuf> {
        let p = self.0.join(name);
        safe(&p)?;
        fs::create_dir_all(&p)?;
        Ok(p)
    }
    fn record(&self, dir: &str, id: &str) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(invalid());
        }
        let p = self.folder(dir)?.join(format!("{id}.json"));
        safe(&p)?;
        Ok(p)
    }
    pub fn save(&self, s: &Session) -> io::Result<()> {
        write_atomic(
            &self.record("sessions", &s.id)?,
            &serde_json::to_vec(s)?,
            true,
        )
    }
    pub fn get(&self, id: &str) -> io::Result<Session> {
        let s: Session = serde_json::from_slice(&bounded(&self.record("sessions", id)?)?)?;
        if s.id != id {
            return Err(invalid());
        }
        Ok(s)
    }
    /// Serialize concurrent read-modify-write hook updates for one session.
    pub(super) fn lock_session(&self, id: &str) -> io::Result<Process> {
        let path = self.record("locks", id)?;
        unsafe {
            let h = CreateFileW(
                &HSTRING::from(path.as_os_str()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )?;
            let guard = Process(h);
            let mut ov = OVERLAPPED::default();
            LockFileEx(guard.0, LOCKFILE_EXCLUSIVE_LOCK, Some(0), 1, 0, &mut ov)?;
            Ok(guard)
        }
    }
    pub fn snapshot(&self, now: u64) -> io::Result<Vec<Session>> {
        self.snapshot_with(&mut Records::default(), now)
    }
    /// The same rows, reading only the files that changed since `records`
    /// was last used. A profile gathers a file for every session it has
    /// seen, and opening each one took tens of milliseconds.
    pub fn snapshot_with(&self, records: &mut Records, now: u64) -> io::Result<Vec<Session>> {
        let mut rows = Vec::new();
        let last = std::mem::take(&mut records.files);
        for file in fs::read_dir(self.folder("sessions")?)?.flatten() {
            let path = file.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|v| v.to_str())
                .filter(|s| valid_id(s))
            else {
                continue;
            };
            // The folder's own list carries this. No file is opened for it.
            let Some(stamp) = file.metadata().ok().and_then(|m| Stamp::of(&m)) else {
                continue;
            };
            let seen = match last.get(id) {
                Some(seen) if seen.0 == stamp => seen.clone(),
                _ => {
                    let Ok(bytes) = bounded(&path) else { continue };
                    let read = serde_json::from_slice::<Session>(&bytes).ok();
                    (stamp, read.filter(|s| s.id == id).map(std::sync::Arc::new))
                }
            };
            if stamp.settled() {
                records.files.insert(id.to_owned(), seen.clone());
            }
            let Some(s) = seen.1 else { continue };
            if s.updated_at > now + 60 || s.expires() <= now {
                continue;
            }
            let mut s = Session::clone(&s);
            if let Some(key) = s.request() {
                if let Ok(bytes) = bounded(&self.record("decisions", key)?) {
                    if let Some(yes) = decision(&bytes) {
                        s.resolved(yes)
                    }
                }
            }
            if records.exited(&s, now) {
                // A different event replaces the file and invalidates this
                // cache entry. Do not rewrite or remove the hook's record.
                if let Some(entry) = records.files.get_mut(id) {
                    entry.1 = None;
                }
                continue;
            }
            rows.push(s);
        }
        rows.sort_by_key(|s| (s.state, std::cmp::Reverse(s.updated_at)));
        Ok(rows)
    }
    pub fn decide(&self, s: &Session, yes: bool) -> io::Result<()> {
        let key = s.request().ok_or_else(invalid)?;
        let current = self.get(&s.id)?;
        if current != *s || current.expires() <= seconds() {
            return Err(invalid());
        }
        let dest = self.record("decisions", key)?;
        // A second click must never replace the first decision.
        write_atomic(
            &dest,
            if yes {
                br#"{"decision":"approve"}"#
            } else {
                br#"{"decision":"deny"}"#
            },
            false,
        )
    }
    // Scope cancellation to the local store. Independent profiles and test
    // fixtures must never signal a live monitor in another profile.
    fn event_name(&self) -> HSTRING {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        self.0.hash(&mut hash);
        HSTRING::from(format!(r"Local\Sable.Agents.{:016x}", hash.finish()))
    }
    pub fn watch(&self, thread: u32, message: u32) -> io::Result<Watch> {
        self.watch_with_approvals(thread, message, true)
    }
    pub fn watch_with_approvals(
        &self,
        thread: u32,
        message: u32,
        approvals: bool,
    ) -> io::Result<Watch> {
        let dir = directory(&self.folder("sessions")?)?;
        // A named event is also the hook's positive opt-in for waiting on
        // a decision. Notification-only monitors have a private cancel event.
        let cancel = if approvals {
            unsafe { CreateEventW(None, true, false, &self.event_name()) }?
        } else {
            unsafe { CreateEventW(None, true, false, None) }?
        };
        let event = Process(cancel);
        // A hook still waiting keeps the event the last monitor ended with,
        // and that one is set. It would end this monitor as it starts.
        unsafe { ResetEvent(cancel)? }
        let raw = cancel.0 as usize;
        let handle = dir;
        let join = std::thread::Builder::new()
            .name("agent changes".into())
            .spawn(move || {
                use std::os::windows::io::AsRawHandle;
                let _ = changes(
                    HANDLE(handle.as_raw_handle()),
                    Some(HANDLE(raw as _)),
                    INFINITE,
                    || unsafe {
                        PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)).is_err()
                    },
                );
            })?;
        Ok(Watch(event, Some(join)))
    }
    /// Whether hooks leave out the step an agent is on. Sable sets this from
    /// its own setting, so a hook needs no preferences of its own.
    pub fn quiet(&self) -> bool {
        self.0.join("quiet").is_file()
    }
    pub fn set_quiet(&self, quiet: bool) -> io::Result<()> {
        let mark = self.0.join("quiet");
        safe(&mark)?;
        if quiet == mark.is_file() {
            Ok(())
        } else if quiet {
            fs::write(mark, b"")
        } else {
            fs::remove_file(mark)
        }
    }
}
impl Session {
    pub fn resolved(&mut self, yes: bool) {
        self.state = if yes { Status::Working } else { Status::Error };
        self.detail = if yes { "Approved" } else { "Denied" }.into();
        self.pending_prompt = None;
        self.approval_id = None;
        self.asker.clear();
    }
}
fn decision(bytes: &[u8]) -> Option<bool> {
    match serde_json::from_slice::<Value>(bytes).ok()?["decision"].as_str()? {
        "approve" => Some(true),
        "deny" => Some(false),
        _ => None,
    }
}
pub struct Watch(Process, Option<std::thread::JoinHandle<()>>);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0 .0);
        }
        if let Some(j) = self.1.take() {
            let _ = j.join();
        }
    }
}
fn directory(path: &Path) -> io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::FromRawHandle;
    unsafe {
        let h = CreateFileW(
            &HSTRING::from(path.as_os_str()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            None,
        )?;
        Ok(std::os::windows::io::OwnedHandle::from_raw_handle(h.0))
    }
}
// Arm before checking the snapshot to cover both initial races and bursts of renames.
// Drain cancelled IO before releasing the stack-resident buffer or OVERLAPPED.
fn changes(
    dir: HANDLE,
    stop: Option<HANDLE>,
    timeout: u32,
    mut check: impl FnMut() -> bool,
) -> io::Result<()> {
    let start = std::time::Instant::now();
    unsafe {
        let ready = Process(CreateEventW(None, true, false, None)?);
        let mut buffer = [0u32; 4096];
        loop {
            let mut op = OVERLAPPED {
                hEvent: ready.0,
                ..Default::default()
            };
            ResetEvent(ready.0)?;
            ReadDirectoryChangesW(
                dir,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                None,
                Some(&mut op),
                None,
            )?;
            let handles = [stop.unwrap_or_default(), ready.0];
            let wait = if timeout == INFINITE {
                INFINITE
            } else {
                timeout.saturating_sub(start.elapsed().as_millis() as u32)
            };
            let done = check()
                || if stop.is_some() {
                    WaitForMultipleObjects(&handles, false, wait) != WAIT_EVENT(1)
                } else {
                    WaitForSingleObject(ready.0, wait) != WAIT_OBJECT_0
                };
            if done {
                let _ = CancelIoEx(dir, Some(&op));
            }
            let r = GetOverlappedResult(dir, &op, &mut 0, true);
            if done {
                return Ok(());
            }
            if let Err(e) = r {
                if e.code() != ERROR_NOTIFY_ENUM_DIR.to_hresult() {
                    return Err(e.into());
                }
            }
        }
    }
}

pub fn focus(s: &Session, apps: &[crate::discovery::Application]) -> bool {
    if let Some(h) = s.hwnd {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(HWND(h as _), Some(&mut pid));
        }
        if pid != 0
            && s.pid.is_none_or(|p| p == pid)
            && crate::discovery::focus_window(h as usize, pid)
        {
            return true;
        }
    }
    apps.iter()
        .filter(|app| s.matches(&app.name))
        .flat_map(|a| &a.windows)
        .filter(|(h, pid)| crate::discovery::window_ok(*h, *pid))
        .max_by_key(|(_, pid)| Some(*pid) == s.pid)
        .is_some_and(|(h, pid)| crate::discovery::focus_window(*h, *pid))
}
impl Session {
    pub fn matches(&self, name: &str) -> bool {
        let any = |names: &[&str]| names.iter().any(|n| name.eq_ignore_ascii_case(n));
        let starts = |s: &str| {
            name.get(..s.len())
                .is_some_and(|p| p.eq_ignore_ascii_case(s))
        };
        match self.host {
            AgentHost::T3Code => starts("t3 code") || starts("t3code"),
            AgentHost::WindowsTerminal => any(&[
                "terminal",
                "windows terminal",
                "windows terminal preview",
                "windowsterminal",
            ]),
            AgentHost::Orca => any(&["orca"]),
            AgentHost::DesktopApp if self.window_app.as_deref() == Some("ChatGPT") => {
                any(&["chatgpt"])
            }
            AgentHost::DesktopApp if self.window_app.as_deref() == Some("VSCode") => any(&[
                "visual studio code",
                "vs code",
                "code",
                "visual studio code insiders",
            ]),
            AgentHost::DesktopApp => starts(self.harness.slug()),
        }
    }
}

impl Session {
    /// The light beside the main agent's name. The session can still be
    /// working on behalf of its children while the main agent is at rest.
    /// A passive wait has no light and must never ask the user for an answer.
    pub fn main_signal(&self) -> Option<Status> {
        if self.state == Status::Working && self.children.iter().any(|c| c.state == Status::Working)
        {
            match self.main_state {
                Some(Status::Completed | Status::Waiting) => return None,
                Some(Status::Error) => return Some(Status::Error),
                _ => {}
            }
        }
        Some(self.state)
    }

    /// Count agents, not sessions. An unanswered child request can also be
    /// reflected on the session that opens it, but is only one request.
    pub fn agent_count(&self, state: Status) -> usize {
        let children = self.children.iter().filter(|c| c.state == state).count();
        let forwarded = state == Status::Waiting
            && children > 0
            && self.attention_key.is_empty()
            && self.asker != "main"
            && (self.approval_id.is_none() || !self.asker.is_empty());
        children + usize::from(!forwarded && self.main_signal() == Some(state))
    }
}
