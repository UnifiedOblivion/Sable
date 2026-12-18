//! Explicit Settings actions only. No config file is opened by detection or monitoring.
use super::*;
use serde_json::json;
use std::os::windows::io::AsRawHandle;

pub fn target(h: AgentHarness) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
    let path = match h {
        AgentHarness::Claude => std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".claude"))
            .join("settings.json"),
        AgentHarness::Codex => std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"))
            .join("hooks.json"),
        AgentHarness::OpenCode => std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join(r"opencode\plugins\sable.js"),
        AgentHarness::Kiro => home.join(r".kiro\hooks\sable.json"),
        AgentHarness::Cursor => home.join(r".cursor\hooks.json"),
    };
    // The destination often does not exist until the first enable action.
    // setup() validates all existing ancestors before creating it.
    files::allowed(&path).then_some(path)
}
// Never open a harness's config to populate Settings. Remember explicit actions
// under Sable's own data directory, scoped to the path used when enabled.
pub fn installed() -> Vec<AgentHarness> {
    let Ok(store) = Store::local() else {
        return Vec::new();
    };
    let records: Vec<(AgentHarness, PathBuf)> = bounded(&store.0.join("installed.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    records
        .into_iter()
        .filter_map(|(h, p)| {
            (target(h).as_ref() == Some(&p) && safe(&p).is_ok() && p.is_file()).then_some(h)
        })
        .collect()
}
pub fn configure(h: AgentHarness, enable: bool) -> io::Result<PathBuf> {
    let path = target(h).ok_or_else(invalid)?;
    let mut enabled = installed();
    enabled.retain(|a| *a != h);
    if enable {
        enabled.push(h)
    }
    let records: Vec<_> = enabled.into_iter().map(|a| (a, target(a))).collect();
    let store = Store::local()?;
    change(&path, h, &std::env::current_exe()?, enable)?;
    write_atomic(
        &store.0.join("installed.json"),
        &serde_json::to_vec(&records)?,
        true,
    )
    .map_err(|_| io::Error::other("Hook file changed, but Sable could not save setup status."))?;
    Ok(path)
}
/// Explicit Refresh only. Recheck integrations this profile actually set up,
/// without reading every provider's configuration during discovery.
pub fn verified() -> Vec<AgentHarness> {
    let Ok(exe) = std::env::current_exe() else {
        return vec![];
    };
    installed()
        .into_iter()
        .filter(|&h| target(h).is_some_and(|p| setup(&p, h, &exe, true, true).is_ok()))
        .collect()
}
fn change(path: &Path, h: AgentHarness, exe: &Path, enable: bool) -> io::Result<()> {
    setup(path, h, exe, enable, false)
}
fn setup(path: &Path, h: AgentHarness, exe: &Path, enable: bool, check: bool) -> io::Result<()> {
    safe(path)?;
    if !files::allowed(exe)
        || !exe
            .to_string_lossy()
            .chars()
            .all(|c| !matches!(c, '"' | '%' | '$' | '!' | '\x60' | '\n' | '\r'))
    {
        return Err(invalid());
    }
    let old = match bounded(path) {
        Ok(data) => Some(String::from_utf8(data).map_err(|_| invalid())?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if !enable && old.is_none() {
        return Ok(());
    }
    let command = format!(
        r#""{}" --agent-hook {}"#,
        exe.display().to_string().replace('\\', "/"),
        h.slug()
    );
    let unchanged = || -> io::Result<()> {
        match bounded(path) {
            Ok(current) if old.as_deref().map(str::as_bytes) == Some(current.as_slice()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound && old.is_none() => Ok(()),
            _ => Err(io::Error::other(
                "The hooks changed during setup. Refresh and retry.",
            )),
        }
    };
    let new = match h {
        AgentHarness::Claude | AgentHarness::Codex => {
            merge(old.as_deref().unwrap_or("{}"), &command, enable)?
        }
        AgentHarness::Kiro | AgentHarness::OpenCode => {
            let owned = if h == AgentHarness::Kiro {
                let hooks=["UserPromptSubmit","Stop"].map(|event|json!({"name":format!("Sable-{event}"),"trigger":event,"action":{"type":"command","command":command},"timeout":10,"enabled":true}));
                serde_json::to_string_pretty(&json!({"version":"v1","hooks":hooks}))?
            } else {
                r#"// Sable live sessions
import { spawn } from 'node:child_process'
export const Sable = async ({ directory }) => ({
  async event({ event }) {
    const p = event.properties
    const id = p.sessionID ?? p.info?.id
    if (!id || !['session.status','session.idle','session.error','permission.asked'].includes(event.type)) return
    const state = event.type === 'session.error' ? 'Error' : event.type === 'permission.asked' ? 'Waiting' :
      event.type === 'session.idle' || p.status?.type === 'idle' ? 'Completed' : 'Working'
    await new Promise(resolve => {
      const child = spawn(EXE, ['--agent-hook','opencode'], {windowsHide:true, stdio:['pipe','ignore','ignore']})
      child.on('error',resolve).on('close',resolve)
      child.stdin.on('error',resolve).end(JSON.stringify({session_id:id,cwd:directory,state,detail:event.type}))
    })
  }
})
"#.replace("EXE",&serde_json::to_string(exe)?)
            };
            if old.as_ref().is_some_and(|s| s != &owned) {
                return Err(io::Error::other(
                    "The integration file has local edits. Left it intact.",
                ));
            }
            if !enable {
                unchanged()?;
                return fs::remove_file(path);
            }
            owned
        }
        AgentHarness::Cursor => {
            let original = old.as_deref().unwrap_or(r#"{"version":1}"#);
            let value: Value = serde_json::from_str(original.trim_start_matches('\u{feff}'))?;
            if value["version"] != 1 {
                return Err(io::Error::other(
                    "Expected a Cursor version 1 hook file. Existing file unchanged.",
                ));
            }
            merge(original, &command, enable)?
        }
    };
    if old.as_ref() != Some(&new) {
        if check {
            return Err(invalid());
        }
        unchanged()?;
        write_atomic(path, new.as_bytes(), old.is_some())?
    }
    if bounded(path)? != new.as_bytes() {
        return Err(io::Error::other(
            "Could not verify the saved hooks. Refresh and retry.",
        ));
    }
    Ok(())
}

// Splice only our entries. Re-encoding the full user document would change other
// tools' number literals, escapes, whitespace and key order.
fn value_end(s: &str, at: usize) -> io::Result<usize> {
    let mut stream =
        serde_json::Deserializer::from_str(&s[at..]).into_iter::<serde::de::IgnoredAny>();
    stream.next().ok_or_else(invalid)??;
    Ok(at + stream.byte_offset())
}
fn skip(s: &str, at: usize) -> usize {
    s.len() - s[at..].trim_start().len()
}
fn field(s: &str, start: usize, key: &str) -> io::Result<Option<(usize, usize, usize)>> {
    if s.as_bytes()[start] != b'{' {
        return Err(invalid());
    }
    let mut i = skip(s, start + 1);
    while s.as_bytes()[i] != b'}' {
        let end = value_end(s, i)?;
        let name: String = serde_json::from_str(&s[i..end])?;
        let val = skip(s, skip(s, end) + 1);
        let end = value_end(s, val)?;
        if name == key {
            return Ok(Some((i, val, end)));
        }
        i = skip(s, end);
        if s.as_bytes()[i] == b',' {
            i = skip(s, i + 1)
        }
    }
    Ok(None)
}
fn insert(s: &mut String, start: usize, entry: &str) {
    let comma = if matches!(s.as_bytes()[skip(s, start + 1)], b'}' | b']') {
        ""
    } else {
        ","
    };
    s.insert_str(start + 1, &format!("{entry}{comma}"))
}
fn remove(s: &mut String, mut start: usize, mut end: usize) {
    let next = skip(s, end);
    if s.as_bytes()[next] == b',' {
        end = next + 1
    } else if s[..start].trim_end().ends_with(',') {
        start = s[..start].trim_end().len() - 1
    }
    s.replace_range(start..end, "")
}
// Only an exact Sable-generated group can be migrated. A shell wrapper,
// custom matcher, another harness or a changed timeout belongs to the user.
fn same_installation(item: &Value, group: &Value, cmd: &str) -> bool {
    if item == group {
        return true;
    }
    let cursor = group.get("command").is_some();
    let Some(old) = (if cursor {
        item["command"].as_str()
    } else {
        item["hooks"][0]["command"].as_str()
    }) else {
        return false;
    };
    let split = |s: &str| {
        s.strip_prefix('"')
            .and_then(|s| s.split_once("\" --agent-hook "))
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
    };
    let (Some((exe, h)), Some((new, next))) = (split(old), split(cmd)) else {
        return false;
    };
    let owned = |p: &str| {
        !p.contains('"')
            && Path::new(p).is_absolute()
            && Path::new(p)
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("sable.exe"))
    };
    if h != next || !owned(&exe) || !owned(&new) {
        return false;
    }
    let mut expected = group.clone();
    if cursor {
        expected["command"] = old.into();
    } else {
        expected["hooks"][0]["command"] = old.into();
    }
    &expected == item
}
fn merge(original: &str, cmd: &str, enable: bool) -> io::Result<String> {
    let raw = original.trim_start_matches('\u{feff}');
    let _: Value = serde_json::from_str(raw)?;
    let root = skip(raw, 0);
    let mut s = raw.to_owned();
    if field(&s, root, "hooks")?.is_none() {
        if !enable {
            return Ok(original.into());
        }
        insert(&mut s, root, r#""hooks":{}"#);
    }
    let (_, hooks, _) = field(&s, root, "hooks")?.ok_or_else(invalid)?;
    let cursor = cmd.ends_with(" --agent-hook cursor");
    let events = if cursor {
        ["beforeSubmitPrompt", "stop", "sessionEnd"]
    } else {
        ["UserPromptSubmit", "PermissionRequest", "Stop"]
    };
    for event in events {
        let group = if cursor {
            json!({"command":cmd})
        } else {
            json!({"hooks":[{"type":"command","command":cmd,"timeout":if event=="PermissionRequest"{310}else{10}}]})
        };
        let Some((key, arr, end)) = field(&s, hooks, event)? else {
            if enable {
                insert(&mut s, hooks, &format!(r#""{event}":[{group}]"#))
            }
            continue;
        };
        let items: Vec<Value> = serde_json::from_str(&s[arr..end])?;
        if let Some(pos) = items.iter().position(|v| same_installation(v, &group, cmd)) {
            if enable && items[pos] == group {
                continue;
            }
            if items.len() == 1 && !enable {
                remove(&mut s, key, end)
            } else {
                let mut start = skip(&s, arr + 1);
                for _ in 0..pos {
                    start = skip(&s, skip(&s, value_end(&s, start)?) + 1)
                }
                let stop = value_end(&s, start)?;
                if enable {
                    s.replace_range(start..stop, &group.to_string())
                } else {
                    remove(&mut s, start, stop)
                }
            }
        } else if enable {
            insert(&mut s, arr, &group.to_string())
        }
    }
    if !enable && s != raw && s[hooks..].starts_with("{}") {
        let (k, _, e) = field(&s, root, "hooks")?.ok_or_else(invalid)?;
        remove(&mut s, k, e)
    }
    if original.len() != raw.len() {
        s.insert(0, '\u{feff}')
    }
    Ok(s)
}

pub fn run(name: &str) -> io::Result<()> {
    let h = *AgentHarness::ALL
        .iter()
        .find(|h| h.slug().eq_ignore_ascii_case(name))
        .ok_or_else(invalid)?;
    let v: Value = serde_json::from_reader(io::stdin().lock().take(1024 * 1024))?;
    let mut v = v;
    if let Ok(thread) = std::env::var("T3CODE_THREAD_ID") {
        if v.is_object() && !thread.is_empty() && thread.len() <= 512 {
            v["t3_thread"] = thread.into();
        }
    }
    let store = Store::local()?;
    let live = unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &store.event_name()) }
        .ok()
        .map(Process);
    if let Some(answer) = ingest(&store, h, &v, live.as_ref().map(|p| p.0))? {
        println!(
            "{}",
            json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":if answer{"allow"}else{"deny"}}}})
        )
    }
    Ok(())
}
fn ingest(
    store: &Store,
    h: AgentHarness,
    v: &Value,
    live: Option<HANDLE>,
) -> io::Result<Option<bool>> {
    let event = v["hook_event_name"]
        .as_str()
        .or(v["trigger"].as_str())
        .unwrap_or_default();
    let key = v["session_id"]
        .as_str()
        .or(v["conversation_id"].as_str())
        .or(v["sessionId"].as_str())
        .or(v["id"].as_str())
        .ok_or_else(invalid)?;
    if !valid_id(key) {
        return Err(invalid());
    }
    let now = seconds();
    let hook_id = format!("{}-{key}", h.slug());
    let mut id = std::env::var("SABLE_DISPATCH_ID").unwrap_or_else(|_| hook_id.clone());
    if !valid_id(&id) {
        return Err(invalid());
    }
    // Desktop apps and long-running hosts can deliver hooks from a process
    // that predates dispatch. Correlate only one exact, recent project + prompt.
    if id == hook_id {
        let binding = store.0.join("bindings").join(format!("{hook_id}.json"));
        if let Some(saved) = bounded(&binding)
            .ok()
            .and_then(|b| serde_json::from_slice::<String>(&b).ok())
            .filter(|key| {
                store
                    .get(key)
                    .is_ok_and(|s| s.harness == h && s.expires() > now)
            })
        {
            id = saved;
        } else if let (Some(cwd), Some(prompt)) = (v["cwd"].as_str(), v["prompt"].as_str()) {
            let rows = store.snapshot(now)?;
            let mut candidates = rows.iter().filter(|s| {
                s.harness == h
                    && s.state == Status::Working
                    && s.id.len() == 36
                    && now.saturating_sub(s.started_at) < 300
                    && s.dispatch_key == Some(s.prompt_key(prompt))
                    && s.project
                        .replace('/', "\\")
                        .eq_ignore_ascii_case(&cwd.replace('/', "\\"))
            });
            if let Some(row) = candidates.next().filter(|_| candidates.next().is_none()) {
                id = row.id.clone();
                write_atomic(&binding, &serde_json::to_vec(&id)?, true)?;
            }
        }
    }
    let mut s = store.get(&id).unwrap_or_else(|_| Session {
        id,
        harness: h,
        host: if std::env::var("TERM_PROGRAM").as_deref() == Ok("vscode") {
            AgentHost::DesktopApp
        } else if std::env::var_os("WT_SESSION").is_some() {
            AgentHost::WindowsTerminal
        } else {
            AgentHost::DesktopApp
        },
        ..Default::default()
    });
    if s.harness != h {
        return Err(invalid());
    }
    if let Some(model) = v["model"].as_str().or(v["model_id"].as_str()) {
        s.model = model
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect();
    }
    if s.started_at == 0 || matches!(event, "UserPromptSubmit" | "beforeSubmitPrompt") {
        s.started_at = now
    }
    s.updated_at = now;
    if let Some(p) = v["cwd"]
        .as_str()
        .or(v["project"].as_str())
        .or(v["workspace_roots"][0].as_str())
    {
        s.project = p.to_owned()
    }
    if let Ok(host) = serde_json::from_value(v["host"].clone()) {
        s.host = host
    }
    if let Some(thread) = v["t3_thread"].as_str() {
        s.host = AgentHost::T3Code;
        s.source_thread = format!("t3:{thread}");
    }
    if v["host"] == "VSCode"
        || (s.host == AgentHost::DesktopApp
            && std::env::var("TERM_PROGRAM").as_deref() == Ok("vscode")
            && v["host"].is_null())
    {
        s.host = AgentHost::DesktopApp;
        s.window_app = Some("VSCode".to_owned());
    }
    s.pid = v["pid"].as_u64().and_then(|p| p.try_into().ok()).or(s.pid);
    s.hwnd = v["hwnd"].as_i64().map(|p| p as isize).or(s.hwnd);
    s.state = match event {
        "PermissionRequest" => Status::Waiting,
        "stop" if v["status"] == "error" => Status::Error,
        "sessionEnd" if s.state == Status::Error => Status::Error,
        "Stop" | "SessionEnd" | "AgentStop" | "agentStop" | "stop" | "sessionEnd" => {
            Status::Completed
        }
        "StopFailure" | "Error" => Status::Error,
        _ => serde_json::from_value(v["state"].clone()).unwrap_or_default(),
    };
    let prompt = v["pending_prompt"]
        .as_str()
        .or(v["tool_input"]["command"].as_str())
        .map(String::from)
        .unwrap_or_else(|| {
            format!(
                "{} {}",
                v["tool_name"].as_str().unwrap_or("Tool"),
                v["tool_input"]
            )
        });
    s.detail = match s.state {
        Status::Working if !s.model.is_empty() => s.model.clone(),
        Status::Working => "In progress".into(),
        Status::Waiting => "Review in host".into(),
        Status::Completed => "Completed".into(),
        Status::Error => "Check the host app".into(),
    };
    // Never reuse a tool-call id (or a decision from a previous approval).
    let interactive = event == "PermissionRequest"
        && s.host != AgentHost::T3Code
        && live.is_some()
        && v["interactive"] != false
        && matches!(h, AgentHarness::Claude | AgentHarness::Codex)
        && !prompt.is_empty()
        && prompt.len() <= 1000
        && !prompt.contains('\0');
    s.pending_prompt = interactive.then_some(prompt);
    s.approval_id = if interactive { Some(unique()?) } else { None };
    store.save(&s)?;
    let Some(key) = s.request() else {
        return Ok(None);
    };
    let path = store.record("decisions", key)?;
    let dir = directory(path.parent().ok_or_else(invalid)?)?;
    let mut answer = None;
    changes(HANDLE(dir.as_raw_handle()), live, 300000, || {
        answer = bounded(&path).ok().and_then(|data| decision(&data));
        answer.is_some()
    })?;
    if store.get(&s.id)?.request() != Some(key) {
        return Ok(None);
    }
    if let Some(yes) = answer {
        s.resolved(yes)
    } else {
        s.approval_id = None;
        s.pending_prompt = None;
        s.detail = "Review in host".into()
    }
    s.updated_at = seconds();
    store.save(&s)?;
    if answer.is_some() {
        let _ = fs::remove_file(path);
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("target")
            .join(unique().unwrap());
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn cursor_hooks_roundtrip_and_live_events() {
        let dir = temp();
        let path = dir.join("hooks.json");
        let exe = dir.join("sable.exe");
        let original = r#"{"version":1,"hooks":{"stop":[{"command":"another-program"}]}}"#;
        fs::write(&path, original).unwrap();
        change(&path, AgentHarness::Cursor, &exe, true).unwrap();
        change(&path, AgentHarness::Cursor, &exe, true).unwrap();
        assert_eq!(
            fs::read_to_string(&path)
                .unwrap()
                .matches("--agent-hook cursor")
                .count(),
            3
        );
        change(&path, AgentHarness::Cursor, &exe, false).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let store = Store::at(dir.clone()).unwrap();
        for (event, state) in [
            ("beforeSubmitPrompt", Status::Working),
            ("stop", Status::Error),
            ("sessionEnd", Status::Error),
        ] {
            let data = json!({"conversation_id":"hello","hook_event_name":event,"status":"error","workspace_roots":["C:/project"]});
            ingest(&store, AgentHarness::Cursor, &data, None).unwrap();
            let row = store.get("cursor-hello").unwrap();
            assert_eq!(row.project, "C:/project");
            assert_eq!(row.state, state);
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn migrate_sable_binary_without_touching_other_commands() {
        let first = merge("{}", r#""C:/first/sable.exe" --agent-hook codex"#, true).unwrap();
        let second = merge(&first, r#""C:/second/sable.exe" --agent-hook codex"#, true).unwrap();
        assert!(!second.contains("first"));
        assert_eq!(second.matches("second").count(), 3);
        assert_eq!(
            merge(&second, r#""C:/third/sable.exe" --agent-hook codex"#, false).unwrap(),
            "{}"
        );
        let other = first.replace("sable.exe", "other.exe");
        assert_eq!(
            merge(&other, r#""C:/second/sable.exe" --agent-hook codex"#, false).unwrap(),
            other
        );
    }
    #[test]
    fn opt_in_only_and_reversible() {
        let dir = temp();
        let exe = dir.join("Sable preview.exe");
        for h in [AgentHarness::Claude, AgentHarness::Codex] {
            for doc in [
                "{\r\n  \"x\": 1.00, \"nested\":{\"hooks\":null}\r\n}",
                r#"{ "hooks" : { "Stop" : [ {"other":123} ], "extra": [] }, "raw":"\u0021" }"#,
            ] {
                let path = dir.join("settings.json");
                fs::write(&path, doc).unwrap();
                change(&path, h, &exe, true).unwrap();
                let first = fs::read(&path).unwrap();
                change(&path, h, &exe, true).unwrap();
                assert_eq!(first, fs::read(&path).unwrap());
                change(&path, h, &exe, false).unwrap();
                assert_eq!(doc, fs::read_to_string(path).unwrap());
            }
            assert!(change(Path::new("D:/danger"), h, &exe, true).is_err());
        }
        for h in [AgentHarness::Kiro, AgentHarness::OpenCode] {
            let path = dir.join(h.slug());
            change(&path, h, &exe, true).unwrap();
            let owned = fs::read(&path).unwrap();
            change(&path, h, &exe, true).unwrap();
            assert_eq!(fs::read(&path).unwrap(), owned);
            fs::write(&path, "custom edits").unwrap();
            assert!(change(&path, h, &exe, false).is_err());
            assert!(change(&path, h, &exe, true).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "custom edits");
            fs::write(&path, owned).unwrap();
            change(&path, h, &exe, false).unwrap();
            assert!(!path.exists());
        }
        assert_eq!(
            merge(r#"{"hooks":{}}"#, "x", false).unwrap(),
            r#"{"hooks":{}}"#
        );
        assert!(merge("{bad", "x", true).is_err());
        assert!(merge(r#"{"hooks":false}"#, "x", true).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn watch_is_event_driven_and_cancels() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let message = WM_APP + 99;
        let thread = unsafe { GetCurrentThreadId() };
        let mut msg = MSG::default();
        let mut take =
            || unsafe { PeekMessageW(&mut msg, None, message, message, PM_REMOVE).as_bool() };
        let _ = take();
        for _ in 0..4 {
            let watch = store.watch(thread, message).unwrap();
            let mut receive = || {
                let start = std::time::Instant::now();
                while !take() {
                    assert!(start.elapsed().as_secs() < 3);
                    std::thread::sleep(std::time::Duration::from_millis(4));
                }
            };
            receive();
            store
                .save(&Session {
                    id: "atomic".into(),
                    updated_at: seconds(),
                    ..Default::default()
                })
                .unwrap();
            receive();
            drop(watch);
            while take() {}
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn roundtrip() {
        for allow in [false, true] {
            check_reply(allow);
        }
    }
    fn check_reply(allow: bool) {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let data = json!({"session_id":"test","hook_event_name":"PermissionRequest","tool_input":{"command":"cargo test"},"cwd":"C:/Project"});
        let stop = Process(unsafe { CreateEventW(None, true, false, None).unwrap() });
        let handle = stop.0 .0 as usize;
        let remote = store.clone();
        store.folder("sessions").unwrap();
        let join = std::thread::spawn(move || {
            ingest(
                &remote,
                AgentHarness::Claude,
                &data,
                Some(HANDLE(handle as _)),
            )
            .unwrap()
        });
        let files = directory(&store.folder("sessions").unwrap()).unwrap();
        changes(HANDLE(files.as_raw_handle()), None, 4000, || {
            store.get("claude-test").is_ok()
        })
        .unwrap();
        drop(files);
        let row = store.snapshot(seconds()).unwrap().pop().unwrap();
        assert_eq!(row.pending_prompt.as_deref(), Some("cargo test"));
        store.decide(&row, allow).unwrap();
        assert_eq!(join.join().unwrap(), Some(allow));
        assert!(store.decide(&row, false).is_err());
        assert_eq!(
            store.get(&row.id).unwrap().state,
            if allow {
                Status::Working
            } else {
                Status::Error
            }
        );
        assert!(store.get("../escape").is_err());
        assert!(store.snapshot(seconds() + 86401).unwrap().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
