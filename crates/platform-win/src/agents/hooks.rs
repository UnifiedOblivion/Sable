//! Settings actions and a startup upgrade for Sable's own OpenCode plugin.
//! Detection and monitoring never open an agent's configuration.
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
        .filter(|&h| target(h).is_some_and(|p| setup(&p, h, &exe, Action::Verify).is_ok()))
        .collect()
}

// Only the interactive shell upgrades a setup this profile opted into. Never
// recreate a removed one, adopt another executable or overwrite user edits.
/// The file, when an older Sable's setup in it was brought up to date.
pub fn upgrade(h: AgentHarness) -> io::Result<Option<PathBuf>> {
    if !installed().contains(&h) {
        return Ok(None);
    }
    let path = target(h).ok_or_else(invalid)?;
    let changed = setup(&path, h, &std::env::current_exe()?, Action::Upgrade)?;
    Ok(changed.then_some(path))
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Enable,
    Remove,
    Verify,
    Upgrade,
}

fn change(path: &Path, h: AgentHarness, exe: &Path, enable: bool) -> io::Result<()> {
    let action = if enable {
        Action::Enable
    } else {
        Action::Remove
    };
    setup(path, h, exe, action).map(drop)
}
/// Whether the file changed.
fn setup(path: &Path, h: AgentHarness, exe: &Path, action: Action) -> io::Result<bool> {
    let enable = action != Action::Remove;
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
    if action == Action::Upgrade && !old.as_deref().is_some_and(|s| outdated(h, exe, s)) {
        return Ok(false);
    }
    if !enable && old.is_none() {
        return Ok(false);
    }
    let command = invocation(exe, h);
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
            let owned = written(h, exe)?;
            // A file another copy of Sable wrote is Sable's still, and gives
            // way to this copy. Anything else in it is the owner's.
            if old
                .as_ref()
                .is_some_and(|s| s != &owned && written_by(h, s).is_none())
            {
                return Err(io::Error::other(
                    "The integration file has local edits. Left it intact.",
                ));
            }
            if !enable {
                unchanged()?;
                return fs::remove_file(path).map(|_| true);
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
    let changed = old.as_ref() != Some(&new);
    if changed {
        if action == Action::Verify {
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
    Ok(changed)
}
/// How a hook calls one copy of Sable. Codex gives the line to PowerShell,
/// where a path in quotes is only text until `&` calls it, and where only a
/// pipe makes it wait for a program with windows, such as Sable.
const POWERSHELL: (&str, &str) = ("& ", " | Out-Default");
fn invocation(exe: &Path, h: AgentHarness) -> String {
    let line = quoted(exe, h);
    if h == AgentHarness::Codex {
        format!("{}{line}{}", POWERSHELL.0, POWERSHELL.1)
    } else {
        line
    }
}
fn quoted(exe: &Path, h: AgentHarness) -> String {
    format!(
        r#""{}" --agent-hook {}"#,
        exe.display().to_string().replace('\\', "/"),
        h.slug()
    )
}
/// Whether the file still holds, untouched, what an older Sable wrote there
/// for this copy, alone or beside this Sable's own.
fn outdated(h: AgentHarness, exe: &Path, text: &str) -> bool {
    match h {
        AgentHarness::OpenCode => legacy_opencode(exe).is_ok_and(|old| old == text),
        // Through 0.8.2 the line was bare, and PowerShell could not run it.
        AgentHarness::Codex => {
            let (bare, line) = (quoted(exe, h), invocation(exe, h));
            let file: Value =
                serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
            groups(&bare)
                .iter()
                .zip(groups(&line))
                .all(|((event, old), (_, new))| {
                    let ours: Vec<_> = file["hooks"][event]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|item| same_installation(item, &new, &line))
                        .collect();
                    ours.contains(&old) && ours.iter().all(|item| *item == old || **item == new)
                })
        }
        _ => false,
    }
}
/// The copy of Sable a whole-file integration calls, when Sable wrote that
/// file: the same text, around another copy's path.
fn written_by(h: AgentHarness, text: &str) -> Option<PathBuf> {
    let exe = if h == AgentHarness::Kiro {
        let value: Value = serde_json::from_str(text).ok()?;
        let command = value["hooks"][0]["action"]["command"].as_str()?;
        let (exe, _) = command.strip_prefix('"')?.split_once("\" --agent-hook ")?;
        PathBuf::from(exe)
    } else {
        let at = text.find("spawn(")? + 6;
        serde_json::Deserializer::from_str(&text[at..])
            .into_iter::<PathBuf>()
            .next()?
            .ok()?
    };
    (exe.is_absolute()
        && exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("sable.exe"))
        && (written(h, &exe).is_ok_and(|ours| ours == text)
            || h == AgentHarness::OpenCode && legacy_opencode(&exe).is_ok_and(|old| old == text)))
    .then_some(exe)
}
/// The whole file Sable keeps for Kiro's hooks or OpenCode's plugin.
fn written(h: AgentHarness, exe: &Path) -> io::Result<String> {
    let command = invocation(exe, h);
    Ok({
        if h == AgentHarness::Kiro {
            let hooks=["UserPromptSubmit","Stop"].map(|event|json!({"name":format!("Sable-{event}"),"trigger":event,"action":{"type":"command","command":command},"timeout":10,"enabled":true}));
            serde_json::to_string_pretty(&json!({"version":"v1","hooks":hooks}))?
        } else {
            include_str!("opencode.mjs").replace("EXE", &serde_json::to_string(exe)?)
        }
    })
}

// Frozen template through 0.5.2. Only a byte-for-byte match is ours.
fn legacy_opencode(exe: &Path) -> io::Result<String> {
    Ok(include_str!("opencode-v1.txt").replace("EXE", &serde_json::to_string(exe)?))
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
        let line = s
            .strip_prefix(POWERSHELL.0)
            .and_then(|s| s.strip_suffix(POWERSHELL.1));
        line.unwrap_or(s)
            .strip_prefix('"')
            .and_then(|s| s.split_once("\" --agent-hook "))
            .filter(|(_, h)| line.is_none() || *h == AgentHarness::Codex.slug())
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
    // This copy knows its own lines, whatever its file is called.
    if h != next || exe != new && (!owned(&exe) || !owned(&new)) {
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
/// What Sable adds to a hooks file: one group for each event it hears of.
fn groups(cmd: &str) -> Vec<(&'static str, Value)> {
    let cursor = cmd.ends_with(" --agent-hook cursor");
    // Claude Code also reports a tool as it starts, which names the step it
    // is on, a finished tool, which ends a wait that was answered in its own
    // window, and the sub-agents it starts and stops. Those four run in the
    // background and never hold the agent up.
    let events: &[&'static str] = if cursor {
        &["beforeSubmitPrompt", "stop", "sessionEnd"]
    } else if cmd.ends_with(" --agent-hook claude") {
        &[
            "UserPromptSubmit",
            "PermissionRequest",
            "Stop",
            "PreToolUse",
            "PostToolUse",
            "SubagentStart",
            "SubagentStop",
        ]
    } else {
        &["UserPromptSubmit", "PermissionRequest", "Stop"]
    };
    let group = |event: &str| {
        if cursor {
            json!({"command":cmd})
        } else if matches!(
            event,
            "PreToolUse" | "PostToolUse" | "SubagentStart" | "SubagentStop"
        ) {
            json!({"hooks":[{"type":"command","command":cmd,"timeout":10,"async":true}]})
        } else {
            json!({"hooks":[{"type":"command","command":cmd,"timeout":if event=="PermissionRequest"{310}else{10}}]})
        }
    };
    events.iter().map(|&event| (event, group(event))).collect()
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
    for (event, group) in groups(cmd) {
        // An older and a newer Sable can each have left a line. One stays when
        // enabled, none when removed.
        loop {
            let Some((key, arr, end)) = field(&s, hooks, event)? else {
                if enable {
                    insert(&mut s, hooks, &format!(r#""{event}":[{group}]"#))
                }
                break;
            };
            let items: Vec<Value> = serde_json::from_str(&s[arr..end])?;
            let mut ours = (0..items.len()).filter(|&i| same_installation(&items[i], &group, cmd));
            let Some(first) = ours.next() else {
                if enable {
                    insert(&mut s, arr, &group.to_string())
                }
                break;
            };
            let spare = ours.next();
            let keep = enable && spare.is_none();
            if keep && items[first] == group {
                break;
            }
            if items.len() == 1 && !enable {
                remove(&mut s, key, end);
                break;
            }
            let mut start = skip(&s, arr + 1);
            for _ in 0..spare.unwrap_or(first) {
                start = skip(&s, skip(&s, value_end(&s, start)?) + 1)
            }
            let stop = value_end(&s, start)?;
            if keep {
                s.replace_range(start..stop, &group.to_string());
                break;
            }
            remove(&mut s, start, stop)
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
    if let Some(answer) = ingest_from(&store, h, &v, live.as_ref().map(|p| p.0), || {
        Origin::of(crate::discovery::hook_parents())
    })? {
        println!(
            "{}",
            json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":if answer{"allow"}else{"deny"}}}})
        )
    }
    Ok(())
}
/// The complete request shown by Sable, before applying the hook's size limit.
pub fn permission_text(harness: AgentHarness, v: &Value) -> String {
    use std::fmt::Write;
    let prompt = v["pending_prompt"].as_str();
    let input = &v["tool_input"];
    let name = v["tool_name"].as_str().filter(|s| !s.trim().is_empty());
    if input.is_null() && name.is_none() {
        return prompt.unwrap_or_default().to_owned();
    }
    let name = name.unwrap_or("Tool");
    let mut text = name.to_owned();
    if let Some(prompt) = prompt {
        let _ = write!(text, "\n{prompt}");
    }
    if let Some(fields) = input.as_object().filter(|f| !f.is_empty()) {
        let shell = matches!(name, "Bash" | "PowerShell");
        let codex = harness == AgentHarness::Codex && shell;
        // Only ordinary shell commands have a complete short form.
        if prompt.is_none()
            && shell
            && fields.iter().all(|(key, value)| {
                value.is_null()
                    || match key.as_str() {
                        "command" | "description" => value.is_string(),
                        "timeout" => value.is_number(),
                        _ => false,
                    }
            })
        {
            if let Some(command) = input["command"].as_str() {
                if codex && !command.trim().is_empty() {
                    if let Some(reason) = input["description"].as_str().filter(|s| !s.is_empty()) {
                        return format!("{command}\n\n{reason}");
                    }
                }
                return command.to_owned();
            }
        }
        let mut entries: Vec<_> = fields.iter().filter(|(_, v)| !v.is_null()).collect();
        entries.sort_by_key(|(key, _)| match key.as_str() {
            "file_path" => 0,
            "old_string" => 1,
            "new_string" => 2,
            "command" if codex => 3,
            "description" if codex => 4,
            _ => 5,
        });
        for (key, value) in entries {
            if codex && key == "description" && input["command"].is_string() {
                text.push('\n');
            }
            // A plain name for the three fields of a file edit, unless the
            // tool has a field of that very name.
            let plain = match key.as_str() {
                "file_path" => "File",
                "old_string" => "Old",
                "new_string" => "New",
                _ => key.as_str(),
            };
            if plain != key && !fields.contains_key(plain) {
                let _ = write!(text, "\n{plain}:");
            } else if !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            {
                let _ = write!(text, "\n{key}:");
            } else {
                let _ = write!(text, "\n{}:", json!(key));
            }
            match value {
                // Align continuation lines under the field. Even a line
                // beginning with "New:" is then part of this value.
                Value::String(s) if s.contains(['\r', '\n']) => {
                    for line in s.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
                        let _ = write!(text, "\n    {line}");
                    }
                }
                Value::String(s) => {
                    let _ = write!(text, " {s}");
                }
                _ => {
                    let _ = write!(text, " {value}");
                }
            }
        }
    } else if !input.is_null() {
        let _ = write!(text, "\n{input}");
    } else if prompt.is_none() {
        return String::new();
    }
    text
}
#[derive(Default)]
struct Origin {
    codex: Option<(u32, u64)>,
    host: Option<AgentHost>,
    window: Option<&'static str>,
}
impl Origin {
    fn of(parents: impl Iterator<Item = (String, u32, u64)>) -> Self {
        let mut origin = Self::default();
        for (name, pid, birth) in parents {
            if crate::discovery::codex_exe(&name) {
                origin.codex.get_or_insert((pid, birth));
                continue;
            }
            let host = match name.as_str() {
                "t3 code.exe" | "t3 code (nightly).exe" | "t3code.exe" | "t3.exe" => {
                    AgentHost::T3Code
                }
                "orca.exe" => AgentHost::Orca,
                "windowsterminal.exe" => AgentHost::WindowsTerminal,
                "code.exe" | "code - insiders.exe" => {
                    origin.window = Some("VSCode");
                    AgentHost::DesktopApp
                }
                "chatgpt.exe" => {
                    origin.window = Some("ChatGPT");
                    AgentHost::DesktopApp
                }
                // A Sable dispatch already records its chosen host. Don't
                // attribute the task to an app that launched Sable itself.
                "sable.exe" => break,
                _ => continue,
            };
            origin.host = Some(host);
            break;
        }
        origin
    }
}
#[cfg(test)]
fn ingest(
    store: &Store,
    h: AgentHarness,
    v: &Value,
    live: Option<HANDLE>,
) -> io::Result<Option<bool>> {
    ingest_from(store, h, v, live, Origin::default)
}
fn ingest_from(
    store: &Store,
    h: AgentHarness,
    v: &Value,
    live: Option<HANDLE>,
    origin: impl FnOnce() -> Origin,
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
    let dispatch = std::env::var("SABLE_DISPATCH_ID").ok();
    let mut id = dispatch.clone().unwrap_or_else(|| hook_id.clone());
    if !valid_id(&id) {
        return Err(invalid());
    }
    let start = matches!(event, "UserPromptSubmit" | "beforeSubmitPrompt");
    let origin = std::cell::LazyCell::new(origin);
    let default_host = || {
        if std::env::var("TERM_PROGRAM").as_deref() != Ok("vscode")
            && std::env::var_os("WT_SESSION").is_some()
        {
            AgentHost::WindowsTerminal
        } else {
            AgentHost::DesktopApp
        }
    };
    let host = || {
        if v["t3_thread"].is_string() {
            Some(AgentHost::T3Code)
        } else if v["host"] == "VSCode" {
            Some(AgentHost::DesktopApp)
        } else {
            serde_json::from_value(v["host"].clone())
                .ok()
                .or(origin.host)
        }
    };
    let mut claimed = None;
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
            let from = host().unwrap_or_else(default_host);
            let matches = |s: &Session| {
                s.harness == h
                    && s.host == from
                    && s.state == Status::Working
                    && s.id.len() == 36
                    && now.saturating_sub(s.started_at) < 300
                    && s.dispatch_key == Some(s.prompt_key(prompt))
                    && s.project
                        .replace('/', "\\")
                        .eq_ignore_ascii_case(&cwd.replace('/', "\\"))
            };
            let mut candidates = rows.iter().filter(|s| matches(s));
            if let Some(row) = candidates.next().filter(|_| candidates.next().is_none()) {
                // Two live apps can submit the same prompt at once. Claim
                // only the still-unbound dispatch, under its own lock.
                let lock = store.lock_session(&row.id)?;
                if store.get(&row.id).is_ok_and(|s| matches(&s)) {
                    id = row.id.clone();
                    write_atomic(&binding, &serde_json::to_vec(&id)?, true)?;
                    claimed = Some(lock);
                }
            }
        }
    }
    let _lock = match claimed {
        Some(lock) => lock,
        None => store.lock_session(&id)?,
    };
    let saved = store.get(&id).ok();
    // The agent that asked or acted: a sub-agent's own id, or the main one.
    let actor = v["agent_id"].as_str().unwrap_or("main");
    // A tool is about to run. Only the name of the step is kept, for a
    // session that is at work, and never the command or the search itself.
    // T3 Code's own projection names the step for the threads it hosts.
    if event == "PreToolUse" {
        let Some(mut s) = saved.filter(|s| {
            let subagent_only = matches!(s.main_state, Some(Status::Completed | Status::Error))
                && s.active_children() > 0;
            s.harness == h
                && s.state == Status::Working
                && s.source_thread.is_empty()
                && v["t3_thread"].is_null()
                && (actor == "main" || subagent_only)
        }) else {
            return Ok(None);
        };
        let input = &v["tool_input"];
        let tool = v["tool_name"].as_str().unwrap_or_default();
        let step = if store.quiet() {
            String::new()
        } else if matches!(tool, "Bash" | "PowerShell") {
            activity(
                "command_execution",
                "",
                "",
                input["description"].as_str().unwrap_or_default(),
            )
        } else {
            activity(
                "dynamic_tool",
                tool,
                input["file_path"]
                    .as_str()
                    .or(input["notebook_path"].as_str())
                    .unwrap_or_default(),
                "",
            )
        };
        if s.activity != step {
            s.activity = step;
            s.updated_at = now;
            s.via = stamp();
            store.save(&s)?
        }
        return Ok(None);
    }
    // This arrives after every tool. It only matters to a session that waits
    // on the same agent, where it means the request was settled in the host.
    // A request under review in the Notch is settled there and nowhere
    // else: another tool finishing beside it must not take it off the row.
    if event == "PostToolUse"
        && !saved.as_ref().is_some_and(|s| {
            s.state == Status::Waiting
                && s.approval_id.is_none()
                && (s.asker.is_empty() || s.asker == actor)
        })
    {
        return Ok(None);
    }
    let before = saved.as_ref().map(|s| s.state);
    let mut s = saved.unwrap_or_else(|| Session {
        id,
        harness: h,
        host: default_host(),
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
    // T3 may forward the provider's own hooks without T3CODE_THREAD_ID.
    // Follow the launcher on a new turn, not every tool or status update.
    if before.is_none() || start || event == "PermissionRequest" {
        if start && dispatch.is_none() && s.dispatch_key.is_none() {
            // A conversation resumed directly may have last run in T3.
            s.host = default_host();
            s.source_thread.clear();
            s.window_app = None;
        }
        s.dispatch_key = None;
        if h == AgentHarness::Codex {
            s.codex_owner = origin.codex;
        }
        if let Some(host) = host() {
            s.host = host;
            s.window_app = origin.window.map(String::from);
            if host != AgentHost::T3Code {
                s.source_thread.clear();
            }
        }
    } else if let Ok(host) = serde_json::from_value(v["host"].clone()) {
        s.host = host;
    }
    if let Some(thread) = v["t3_thread"].as_str() {
        s.host = AgentHost::T3Code;
        s.source_thread = format!("t3:{thread}");
    }
    if v["host"] == "VSCode"
        || (s.host == AgentHost::DesktopApp
            && s.window_app.is_none()
            && std::env::var("TERM_PROGRAM").as_deref() == Ok("vscode")
            && v["host"].is_null())
    {
        s.host = AgentHost::DesktopApp;
        s.window_app = Some("VSCode".to_owned());
    }
    s.pid = v["pid"].as_u64().and_then(|p| p.try_into().ok()).or(s.pid);
    s.hwnd = v["hwnd"].as_i64().map(|p| p as isize).or(s.hwnd);
    let tool = v["tool_name"].as_str().unwrap_or_default();
    let agent = v["agent_id"].as_str().filter(|id| valid_id(id));
    match (event, agent) {
        ("SubagentStart", Some(agent)) => {
            if s.children.len() < MAX_CHILDREN && !s.children.iter().any(|c| c.id == agent) {
                let kind: String = v["agent_type"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(48)
                    .collect();
                s.children.push(Child {
                    id: agent.into(),
                    title: if kind.trim().is_empty() {
                        "Sub-agent".into()
                    } else {
                        kind
                    },
                    state: Status::Working,
                    started_at: now,
                    updated_at: now,
                    ..Default::default()
                })
            }
        }
        ("SubagentStop", Some(agent)) => s.children.retain(|c| c.id != agent),
        (
            "SubagentStart" | "SubagentStop" | "PermissionRequest" | "PostToolUse" | "Stop"
            | "AgentStop" | "agentStop" | "stop" | "StopFailure" | "Error",
            _,
        ) => {}
        ("UserPromptSubmit" | "beforeSubmitPrompt", _) => {
            // Keep genuinely active background helpers from an earlier turn;
            // drop finished or stale ones on a fresh prompt.
            s.children.retain(|c| {
                matches!(c.state, Status::Working | Status::Waiting)
                    && now.saturating_sub(c.started_at) < 3600
            });
        }
        // SessionEnd or any other terminal event ends the whole session.
        _ => s.children.clear(),
    }
    let active_kids = s.active_children();
    let child_waiting = before == Some(Status::Waiting) && active_kids > 0 && s.asker != "main";
    let preserve_waiting = (matches!(event, "SubagentStart" | "SubagentStop")
        && before == Some(Status::Waiting)
        && !(event == "SubagentStop" && agent.is_some_and(|a| s.asker == a)))
        || (matches!(
            event,
            "Stop" | "AgentStop" | "agentStop" | "stop" | "StopFailure" | "Error"
        ) && child_waiting);
    s.state = match event {
        "PermissionRequest" => Status::Waiting,
        "SessionEnd" | "sessionEnd" => {
            let final_state = if s.state == Status::Error || s.main_state == Some(Status::Error) {
                Status::Error
            } else {
                Status::Completed
            };
            s.main_state = Some(final_state);
            final_state
        }
        "Stop" | "AgentStop" | "agentStop" | "stop" => {
            let own = if event == "stop" && v["status"] == "error" {
                Status::Error
            } else {
                Status::Completed
            };
            s.main_state = Some(own);
            if active_kids > 0 {
                if preserve_waiting {
                    Status::Waiting
                } else {
                    Status::Working
                }
            } else {
                own
            }
        }
        "StopFailure" | "Error" => {
            s.main_state = Some(Status::Error);
            if preserve_waiting {
                Status::Waiting
            } else if active_kids > 0 {
                Status::Working
            } else {
                Status::Error
            }
        }
        "SubagentStart" => {
            if matches!(before, None | Some(Status::Completed | Status::Error)) {
                s.main_state = s.main_state.or(before).or(Some(Status::Completed));
                if s.started_at == 0 || matches!(before, Some(Status::Completed | Status::Error)) {
                    s.started_at = now;
                }
                Status::Working
            } else if preserve_waiting {
                Status::Waiting
            } else {
                before.unwrap_or(Status::Working)
            }
        }
        "SubagentStop" => {
            if preserve_waiting {
                Status::Waiting
            } else if active_kids > 0 {
                Status::Working
            } else if let Some(done @ (Status::Completed | Status::Error)) = s.main_state {
                done
            } else {
                before.unwrap_or(Status::Working)
            }
        }
        "PostToolUse" => Status::Working,
        "UserPromptSubmit" | "beforeSubmitPrompt" => {
            s.main_state = Some(Status::Working);
            Status::Working
        }
        _ => {
            let next = serde_json::from_value(v["state"].clone()).unwrap_or_default();
            s.main_state = Some(next);
            next
        }
    };
    s.asker = if s.state == Status::Waiting {
        if event == "PermissionRequest" {
            actor
                .chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect()
        } else {
            std::mem::take(&mut s.asker)
        }
    } else {
        String::new()
    };
    s.via = stamp();
    // The step belongs to the turn it was taken in.
    if s.state != Status::Working || matches!(event, "UserPromptSubmit" | "beforeSubmitPrompt") {
        s.activity.clear()
    } else if matches!(s.main_state, Some(Status::Completed | Status::Error)) && active_kids > 0 {
        if store.quiet() {
            s.activity.clear();
        } else if s.activity.is_empty()
            || s.activity == "Running a sub-agent"
            || s.activity.starts_with("Running ") && s.activity.ends_with(" sub-agents")
        {
            s.activity = if active_kids == 1 {
                "Running a sub-agent".into()
            } else {
                format!("Running {active_kids} sub-agents")
            };
        }
    }
    // A question or a plan is answered where it was asked. There is nothing
    // to approve or deny from here.
    let in_host = matches!(tool, "AskUserQuestion" | "ExitPlanMode");
    let prompt = if event == "PermissionRequest" {
        permission_text(h, v)
    } else {
        String::new()
    };
    if !preserve_waiting {
        s.detail = match s.state {
            Status::Working if !s.model.is_empty() => s.model.clone(),
            Status::Working => "In progress".into(),
            Status::Waiting if tool == "AskUserQuestion" => "Answer in host".into(),
            Status::Waiting if tool == "ExitPlanMode" => "Review the plan in host".into(),
            Status::Waiting
                if event == "PermissionRequest"
                    && (prompt.len() > 1000
                        || prompt.trim().is_empty()
                        || prompt.contains('\0')) =>
            {
                "Full request only in host".into()
            }
            Status::Waiting => "Review in host".into(),
            Status::Completed => "Completed".into(),
            Status::Error => "Check the host app".into(),
        };
        // Never reuse a tool-call id (or a decision from a previous approval).
        let interactive = event == "PermissionRequest"
            && !in_host
            && s.host != AgentHost::T3Code
            && live.is_some()
            && v["interactive"] != false
            && matches!(h, AgentHarness::Claude | AgentHarness::Codex)
            && !prompt.trim().is_empty()
            && prompt.len() <= 1000
            && !prompt.contains('\0');
        s.pending_prompt = interactive.then_some(prompt);
        s.approval_id = if interactive { Some(unique()?) } else { None };
    }
    store.save(&s)?;
    // Release the per-session lock before waiting on an approval decision so
    // background sub-agent or tool hooks never block on this wait.
    drop(_lock);
    let Some(key) = (event == "PermissionRequest")
        .then(|| s.request().map(str::to_owned))
        .flatten()
    else {
        return Ok(None);
    };
    let path = store.record("decisions", &key)?;
    let dir = directory(path.parent().ok_or_else(invalid)?)?;
    let mut answer = None;
    changes(HANDLE(dir.as_raw_handle()), live, 300000, || {
        answer = bounded(&path).ok().and_then(|data| decision(&data));
        answer.is_some()
    })?;
    let _lock = store.lock_session(&s.id)?;
    let mut latest = store.get(&s.id)?;
    if latest.request() != Some(key.as_str()) {
        return Ok(None);
    }
    if let Some(yes) = answer {
        latest.resolved(yes)
    } else {
        latest.approval_id = None;
        latest.pending_prompt = None;
        latest.detail = "Review in host".into()
    }
    latest.updated_at = seconds();
    store.save(&latest)?;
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
    fn opencode_upgrades_only_an_unchanged_install_for_this_copy() {
        let dir = temp();
        let file = dir.join("sable.js");
        let h = AgentHarness::OpenCode;
        let exe = dir.join("Folder with spaces").join("sable.exe");
        let upgrade = || setup(&file, h, &exe, Action::Upgrade).unwrap();
        upgrade();
        assert!(!file.exists());
        let legacy = legacy_opencode(&exe).unwrap();
        let other = legacy_opencode(&dir.join("sable.exe")).unwrap();
        let custom = format!("{legacy}// custom\n");
        for original in [&other, &custom] {
            fs::write(&file, original).unwrap();
            upgrade();
            assert_eq!(&fs::read_to_string(&file).unwrap(), original);
        }
        assert!(change(&file, h, &exe, true).is_err());
        assert!(change(&file, h, &exe, false).is_err());
        fs::write(&file, &legacy).unwrap();
        assert!(setup(&file, h, &exe, Action::Verify).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), legacy);
        upgrade();
        let plugin = fs::read_to_string(&file).unwrap();
        assert!(plugin.contains("async server(") && plugin.contains("event.subscribe("));
        assert_eq!(written_by(h, &plugin).unwrap(), exe);
        setup(&file, h, &exe, Action::Verify).unwrap();
        upgrade();
        assert_eq!(fs::read_to_string(&file).unwrap(), plugin);
        change(&file, h, &exe, false).unwrap();
        assert!(!file.exists());
        fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn codex_hooks_that_powershell_could_not_run_are_replaced() {
        let dir = temp();
        let file = dir.join("hooks.json");
        let h = AgentHarness::Codex;
        let exe = dir.join("Folder with spaces").join("sable.exe");
        let line = invocation(&exe, h);
        assert_eq!(line, format!("& {} | Out-Default", quoted(&exe, h)));
        for other in AgentHarness::ALL.iter().filter(|a| **a != h) {
            assert!(invocation(&exe, *other).starts_with('"'));
        }
        let upgrade = || setup(&file, h, &exe, Action::Upgrade).unwrap();
        upgrade();
        assert!(!file.exists());
        // The owner's own hooks stay as they are, before and after.
        let own = r#"{ "hooks" : { "Stop" : [ {"hooks":[{"type":"command","command":"node mine.mjs"}]} ] } }"#;
        let legacy = merge(own, &quoted(&exe, h), true).unwrap();
        let current = merge(own, &line, true).unwrap();
        let elsewhere = merge(own, &quoted(&dir.join("sable.exe"), h), true).unwrap();
        let edited = legacy.replacen(r#""timeout":310"#, r#""timeout":60"#, 1);
        let partly = {
            let mut v: Value = serde_json::from_str(&legacy).unwrap();
            v["hooks"].as_object_mut().unwrap().remove("Stop");
            v.to_string()
        };
        for text in [own, &current, &elsewhere, &edited, &partly] {
            fs::write(&file, text).unwrap();
            upgrade();
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
        fs::write(&file, &legacy).unwrap();
        assert!(setup(&file, h, &exe, Action::Verify).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), legacy);
        upgrade();
        assert_eq!(fs::read_to_string(&file).unwrap(), current);
        setup(&file, h, &exe, Action::Verify).unwrap();
        // Enable and Remove know both forms, from this copy and from another.
        for old in [&legacy, &elsewhere, &current] {
            assert_eq!(&merge(old, &line, true).unwrap(), &current);
            assert_eq!(merge(old, &line, false).unwrap(), own);
        }
        // Back to 0.8.2 and enabled there: its line lands beside the newer one.
        let both = {
            let mut v: Value = serde_json::from_str(&current).unwrap();
            let old: Value = serde_json::from_str(&legacy).unwrap();
            for event in ["UserPromptSubmit", "PermissionRequest", "Stop"] {
                let line = old["hooks"][event][0].clone();
                let lines = v["hooks"][event].as_array_mut().unwrap();
                lines.insert(0, line);
            }
            v.to_string()
        };
        assert_eq!(both.matches("--agent-hook").count(), 6);
        let one = merge(&both, &line, true).unwrap();
        assert_eq!(one.matches("--agent-hook").count(), 3);
        assert_eq!(one.matches("Out-Default").count(), 3);
        fs::write(&file, &both).unwrap();
        upgrade();
        assert_eq!(fs::read_to_string(&file).unwrap(), one);
        setup(&file, h, &exe, Action::Verify).unwrap();
        // Not when the newer line calls another copy.
        let other = invocation(&dir.join("sable.exe"), h);
        let shared = both.replace(&json!(line).to_string(), &json!(other).to_string());
        assert_ne!(shared, both);
        fs::write(&file, &shared).unwrap();
        upgrade();
        assert_eq!(fs::read_to_string(&file).unwrap(), shared);
        let none: Value = serde_json::from_str(&merge(&both, &line, false).unwrap()).unwrap();
        assert_eq!(none, serde_json::from_str::<Value>(own).unwrap());
        // A renamed copy knows its own older line too, and leaves another's.
        let renamed = dir.join("Sable preview.exe");
        let old = merge(own, &quoted(&renamed, h), true).unwrap();
        assert!(outdated(h, &renamed, &old));
        assert_eq!(merge(&old, &invocation(&renamed, h), false).unwrap(), own);
        assert_eq!(merge(&old, &line, false).unwrap(), old);
        // Only Codex's line is dressed for PowerShell. Another tool's is the owner's.
        let dressed = r#"& "C:/a/sable.exe" --agent-hook claude | Out-Default"#;
        let mine = format!(
            r#"{{"hooks":{{"Stop":[{{"hooks":[{{"type":"command","command":{},"timeout":10}}]}}]}}}}"#,
            json!(dressed)
        );
        let claude = r#""C:/b/sable.exe" --agent-hook claude"#;
        assert_eq!(merge(&mine, claude, false).unwrap(), mine);
        fs::remove_dir_all(&dir).unwrap();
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
            fs::write(&path, &owned).unwrap();
            change(&path, h, &exe, false).unwrap();
            assert!(!path.exists());
            // Sable moved: the file its old copy wrote gives way to the new
            // copy, on Enable and on Remove, and still not when it was edited.
            let (first, moved) = (
                dir.join("sable.exe"),
                Path::new(r"C:\Program Files\Sable\sable.exe"),
            );
            change(&path, h, &first, true).unwrap();
            let owned = fs::read_to_string(&path).unwrap();
            assert_eq!(written_by(h, &owned).unwrap(), first);
            change(&path, h, moved, true).unwrap();
            let next = fs::read_to_string(&path).unwrap();
            assert_ne!(next, owned);
            assert_eq!(written_by(h, &next).unwrap(), moved);
            fs::write(&path, next.replace("Sable", "Mine")).unwrap();
            assert!(change(&path, h, &exe, true).is_err());
            fs::write(&path, next.replace("sable.exe", "other.exe")).unwrap();
            assert!(change(&path, h, &exe, true).is_err());
            fs::write(&path, &next).unwrap();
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
    fn a_wait_ends_when_the_host_settles_it_and_sub_agents_are_followed() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let stop = Process(unsafe { CreateEventW(None, true, false, None).unwrap() });
        let live = Some(stop.0);
        let send = |event: &str, extra: Value| {
            let mut data = json!({"session_id":"s","hook_event_name":event,"cwd":"C:/Project"});
            for (k, v) in extra.as_object().unwrap() {
                data[k] = v.clone()
            }
            ingest(&store, AgentHarness::Claude, &data, live).unwrap()
        };
        let row = || store.get("claude-s").unwrap();
        // A tool that finishes while nothing waits writes nothing at all.
        send("PostToolUse", json!({"tool_name":"Read"}));
        assert!(store.get("claude-s").is_err());
        send("UserPromptSubmit", json!({}));
        let started = fs::metadata(dir.join("sessions/claude-s.json"))
            .unwrap()
            .modified()
            .unwrap();
        send("PostToolUse", json!({"tool_name":"Read"}));
        assert_eq!(
            fs::metadata(dir.join("sessions/claude-s.json"))
                .unwrap()
                .modified()
                .unwrap(),
            started
        );
        // A question is answered in the host: no Approve, and no hook left waiting.
        send(
            "PermissionRequest",
            json!({"pending_prompt": "x".repeat(1001)}),
        );
        assert_eq!(row().detail, "Full request only in host");
        assert!(row().request().is_none() && row().pending_prompt.is_none());
        send(
            "PermissionRequest",
            json!({"tool_name":"AskUserQuestion","tool_input":{"questions":[]}}),
        );
        let asked = row();
        assert_eq!(
            (asked.state, asked.detail.as_str()),
            (Status::Waiting, "Answer in host")
        );
        assert!(asked.request().is_none() && asked.pending_prompt.is_none());
        assert_eq!(
            (asked.asker.as_str(), asked.via.as_str()),
            ("main", stamp().as_str())
        );
        // Another agent's tool does not settle it. The asker's next tool does.
        send(
            "PostToolUse",
            json!({"tool_name":"Read","agent_id":"helper-1"}),
        );
        assert_eq!(row().state, Status::Waiting);
        send("PostToolUse", json!({"tool_name":"AskUserQuestion"}));
        assert_eq!((row().state, row().asker.as_str()), (Status::Working, ""));
        // Sub-agents come and go without touching a pending request.
        send(
            "SubagentStart",
            json!({"agent_id":"helper-1","agent_type":"Explore"}),
        );
        send(
            "SubagentStart",
            json!({"agent_id":"helper-1","agent_type":"Explore"}),
        );
        send(
            "SubagentStart",
            json!({"agent_id":"helper-2","agent_type":""}),
        );
        send(
            "SubagentStart",
            json!({"agent_id":"../escape","agent_type":"x"}),
        );
        send(
            "PermissionRequest",
            json!({"tool_name":"AskUserQuestion","agent_id":"helper-2"}),
        );
        let titles = |s: &Session| {
            s.children
                .iter()
                .map(|c| c.title.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(titles(&row()), ["Explore", "Sub-agent"]);
        send(
            "SubagentStop",
            json!({"agent_id":"helper-1","agent_type":"Explore"}),
        );
        assert_eq!(
            (row().state, titles(&row())),
            (Status::Waiting, vec!["Sub-agent".to_owned()])
        );
        send(
            "PostToolUse",
            json!({"tool_name":"Read","agent_id":"helper-2"}),
        );
        assert_eq!(row().state, Status::Working);
        send("Stop", json!({}));
        // helper-2 has not stopped yet: the session stays Working until its
        // background sub-agent finishes.
        assert_eq!(
            (row().state, row().main_state, titles(&row())),
            (
                Status::Working,
                Some(Status::Completed),
                vec!["Sub-agent".to_owned()]
            )
        );
        send("SubagentStop", json!({"agent_id":"helper-2"}));
        assert!(row().children.is_empty() && row().state == Status::Completed);
        // Claude Code gets the four background events. Other harnesses do not.
        let claude = merge("{}", r#""C:/a/sable.exe" --agent-hook claude"#, true).unwrap();
        let hooks: Value = serde_json::from_str(&claude).unwrap();
        for (event, background) in [
            ("UserPromptSubmit", false),
            ("PermissionRequest", false),
            ("Stop", false),
            ("PreToolUse", true),
            ("PostToolUse", true),
            ("SubagentStart", true),
            ("SubagentStop", true),
        ] {
            let hook = &hooks["hooks"][event][0]["hooks"][0];
            assert_eq!(hook["async"] == true, background, "{event}");
            assert!(hook["command"]
                .as_str()
                .unwrap()
                .ends_with("--agent-hook claude"));
        }
        let codex = merge("{}", r#""C:/a/sable.exe" --agent-hook codex"#, true).unwrap();
        assert!(!codex.contains("PostToolUse") && !codex.contains("async"));
        // An older setup with three events is completed and removed cleanly.
        let older = claude.replace(r#","async":true"#, "");
        let older: String = {
            let mut v: Value = serde_json::from_str(&older).unwrap();
            for event in ["PreToolUse", "PostToolUse", "SubagentStart", "SubagentStop"] {
                v["hooks"].as_object_mut().unwrap().remove(event);
            }
            v.to_string()
        };
        let cmd = r#""C:/b/sable.exe" --agent-hook claude"#;
        let repaired = merge(&older, cmd, true).unwrap();
        assert_eq!(repaired.matches("C:/b/sable.exe").count(), 7);
        assert!(!repaired.contains("C:/a/"));
        assert_eq!(merge(&repaired, cmd, false).unwrap(), "{}");
        assert_eq!(merge(&older, cmd, false).unwrap(), "{}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn background_subagents_survive_stop_and_preserve_approvals() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let stop = Process(unsafe { CreateEventW(None, true, false, None).unwrap() });
        let live = Some(stop.0);
        let send = |event: &str, extra: Value| {
            let mut data = json!({"session_id":"bg","hook_event_name":event,"cwd":"C:/Project"});
            for (k, v) in extra.as_object().unwrap() {
                data[k] = v.clone();
            }
            ingest(&store, AgentHarness::Claude, &data, live).unwrap()
        };
        let row = || store.get("claude-bg").unwrap();

        // Main turn finishes, then a background sub-agent starts on the
        // completed session and promotes it back to Working.
        send("UserPromptSubmit", json!({}));
        send("Stop", json!({}));
        assert_eq!(row().state, Status::Completed);
        send(
            "SubagentStart",
            json!({"agent_id":"worker-1","agent_type":"Research"}),
        );
        assert_eq!(
            (row().state, row().main_state, row().children.len()),
            (Status::Working, Some(Status::Completed), 1)
        );
        send(
            "PreToolUse",
            json!({"agent_id":"worker-1","tool_name":"Read","tool_input":{"file_path":"C:/Project/lib.rs"}}),
        );
        assert_eq!(row().activity, "Reading lib.rs");
        // Stopping the last sub-agent completes the session with a fresh badge timestamp.
        send("SubagentStop", json!({"agent_id":"worker-1"}));
        assert_eq!(row().state, Status::Completed);
        assert!(row().children.is_empty());
        assert!(row().badge(seconds()));

        // SubagentStart/Stop must never wipe an outstanding interactive approval.
        let mut waiting = row();
        waiting.state = Status::Waiting;
        waiting.main_state = Some(Status::Waiting);
        waiting.approval_id = Some("req-42".into());
        waiting.pending_prompt = Some("Run cargo test".into());
        store.save(&waiting).unwrap();
        send(
            "SubagentStart",
            json!({"agent_id":"worker-2","agent_type":"Audit"}),
        );
        assert_eq!(
            (
                row().state,
                row().approval_id.as_deref(),
                row().pending_prompt.as_deref()
            ),
            (Status::Waiting, Some("req-42"), Some("Run cargo test"))
        );
        send("SubagentStop", json!({"agent_id":"worker-2"}));
        assert_eq!(
            (
                row().state,
                row().approval_id.as_deref(),
                row().pending_prompt.as_deref()
            ),
            (Status::Waiting, Some("req-42"), Some("Run cargo test"))
        );

        // Parent Stop must not erase an active child's pending approval either.
        send(
            "SubagentStart",
            json!({"agent_id":"worker-2","agent_type":"Audit"}),
        );
        let mut child_wait = row();
        child_wait.state = Status::Waiting;
        child_wait.asker = "worker-2".into();
        child_wait.approval_id = Some("req-99".into());
        child_wait.pending_prompt = Some("Edit file".into());
        store.save(&child_wait).unwrap();
        send("Stop", json!({}));
        assert_eq!(
            (
                row().state,
                row().main_state,
                row().approval_id.as_deref(),
                row().pending_prompt.as_deref()
            ),
            (
                Status::Waiting,
                Some(Status::Completed),
                Some("req-99"),
                Some("Edit file")
            )
        );

        // SessionEnd ends the session and clears all children.
        send(
            "SubagentStart",
            json!({"agent_id":"worker-3","agent_type":"Audit"}),
        );
        send("SessionEnd", json!({}));
        assert_eq!(row().state, Status::Completed);
        assert!(row().children.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_working_session_names_its_step_and_nothing_more() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let send = |event: &str, extra: Value| {
            let mut data = json!({"session_id":"s","hook_event_name":event,"cwd":"C:/Project"});
            for (k, v) in extra.as_object().unwrap() {
                data[k] = v.clone()
            }
            ingest(&store, AgentHarness::Claude, &data, None).unwrap()
        };
        let step = || store.get("claude-s").unwrap().activity;
        // A tool before any prompt has no session to describe.
        send("PreToolUse", json!({"tool_name":"Read"}));
        assert!(store.get("claude-s").is_err());
        send("UserPromptSubmit", json!({}));
        send(
            "PreToolUse",
            json!({"tool_name":"Edit","tool_input":{"file_path":"C:/Project/private/lib.rs","old_string":"secret"}}),
        );
        assert_eq!(step(), "Editing lib.rs");
        send(
            "PreToolUse",
            json!({"tool_name":"Bash","tool_input":{"command":"deploy --token secret","description":"Run the tests"}}),
        );
        assert_eq!(step(), "Run the tests");
        send(
            "PreToolUse",
            json!({"tool_name":"Bash","tool_input":{"command":"deploy --token secret"}}),
        );
        assert_eq!(step(), "Running a command");
        send(
            "PreToolUse",
            json!({"tool_name":"mcp__github__search_issues","tool_input":{"query":"secret"}}),
        );
        assert_eq!(step(), "Using github");
        let saved = fs::read_to_string(dir.join("sessions/claude-s.json")).unwrap();
        assert!(!saved.contains("secret") && !saved.contains("private"));
        // A sub-agent's tool, and a thread T3 Code shows itself, change nothing.
        send(
            "PreToolUse",
            json!({"tool_name":"Read","agent_id":"helper","tool_input":{"file_path":"a.rs"}}),
        );
        send(
            "PreToolUse",
            json!({"tool_name":"Read","t3_thread":"t","tool_input":{"file_path":"b.rs"}}),
        );
        assert_eq!(step(), "Using github");
        // Switched off in Settings, the next tool clears it and none is kept.
        store.set_quiet(true).unwrap();
        send(
            "PreToolUse",
            json!({"tool_name":"Read","tool_input":{"file_path":"c.rs"}}),
        );
        assert_eq!(step(), "");
        store.set_quiet(false).unwrap();
        send(
            "PreToolUse",
            json!({"tool_name":"Read","tool_input":{"file_path":"c.rs"}}),
        );
        assert_eq!(step(), "Reading c.rs");
        // The step ends with the turn it belongs to.
        send("Stop", json!({}));
        assert_eq!(step(), "");
        send(
            "PreToolUse",
            json!({"tool_name":"Read","tool_input":{"file_path":"c.rs"}}),
        );
        assert_eq!(step(), "");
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
        // A hook that waits for an answer still holds the event the last
        // watch ended with.
        let mut _hook = None;
        for _ in 0..4 {
            let watch = store.watch(thread, message).unwrap();
            _hook = unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &store.event_name()) }
                .ok()
                .map(Process);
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
    fn a_stale_or_expired_review_cannot_answer() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let mut row = Session {
            id: "session".into(),
            approval_id: Some("first".into()),
            pending_prompt: Some("Run the tests".into()),
            state: Status::Waiting,
            updated_at: seconds(),
            ..Default::default()
        };
        store.save(&row).unwrap();
        let was = row.clone();
        row.pending_prompt = Some("Run another test".into());
        store.save(&row).unwrap();
        assert!(store.decide(&was, true).is_err());
        row.updated_at = seconds() - 601;
        store.save(&row).unwrap();
        assert!(store.decide(&row, true).is_err());
        assert!(!dir.join("decisions").exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn third_codex_command_includes_the_reason_in_the_size_limit() {
        for name in ["Bash", "PowerShell"] {
            let mut v = json!({"tool_name":name, "tool_input":{
                "command":"echo \"two words\"","description":"Run outside the sandbox?","timeout":100
            }});
            assert_eq!(
                permission_text(AgentHarness::Codex, &v),
                "echo \"two words\"\n\nRun outside the sandbox?"
            );
            assert_eq!(
                permission_text(AgentHarness::Claude, &v),
                "echo \"two words\""
            );
            v["tool_input"]["description"] = json!("x".repeat(990));
            assert!(permission_text(AgentHarness::Codex, &v).len() > 1000);
        }
    }
    #[test]
    fn third_empty_options_leave_plain_commands_alone() {
        let v = json!({"tool_name":"Bash", "pending_prompt":null, "tool_input":{
            "command":"echo \"two words\"","description":null,"timeout":null,"other":null
        }});
        assert_eq!(
            permission_text(AgentHarness::Codex, &v),
            "echo \"two words\""
        );
    }
    #[test]
    fn third_edit_keeps_lines_inside_their_fields_and_shows_the_old_text_first() {
        let v = json!({"tool_name":"Edit","tool_input":{
            "file_path":r"C:\Studio\draft.txt",
            "new_string":"new \"title\"",
            "old_string":"one\r\nNew: still old\rthree\n",
            "also":false,"empty":null,"change":{"keep":["a","b"]}
        }});
        assert_eq!(
            permission_text(AgentHarness::Claude, &v),
            concat!(
                "Edit\nFile: C:\\Studio\\draft.txt\n",
                "Old:\n    one\n    New: still old\n    three\n    \n",
                "New: new \"title\"\nalso: false\nchange: {\"keep\":[\"a\",\"b\"]}"
            )
        );
    }
    #[test]
    fn a_plain_label_never_doubles_a_field_of_that_name() {
        let v = json!({"tool_name":"Edit","tool_input":{"old_string":"a","Old":"b"}});
        assert_eq!(
            permission_text(AgentHarness::Claude, &v),
            "Edit\nold_string: a\nOld: b"
        );
    }
    #[test]
    fn second_permission_names_the_tool_and_includes_every_option() {
        let permission_text = |v: &Value| permission_text(AgentHarness::Claude, v);
        for name in ["Bash", "PowerShell"] {
            let mut v = json!({"tool_name":name, "tool_input":{"command":"cargo test","timeout":100,"description":"Check"}});
            assert_eq!(permission_text(&v), "cargo test");
            v["tool_input"]["dangerouslyDisableSandbox"] = json!(true);
            let text = permission_text(&v);
            assert!(text.starts_with(&format!("{name}\n")), "{text}");
            for key in [
                "timeout",
                "command",
                "description",
                "dangerouslyDisableSandbox",
            ] {
                assert!(text.contains(&format!("\n{key}: ")), "{text}");
            }
            assert!(text.contains("dangerouslyDisableSandbox: true"));
        }
        let mut v = json!({"tool_name":"mcp__service__restart", "tool_input":{"host":"production", "command":"restart"}});
        let text = permission_text(&v);
        assert!(
            text.starts_with("mcp__service__restart\n")
                && text.contains("host: ")
                && text.contains("production")
        );
        v["pending_prompt"] = json!("Check this");
        v["tool_input"]["options"] = json!({"targets":[1,2]});
        let full = permission_text(&v);
        assert!(
            full.contains("Check this")
                && full.contains("production")
                && full.contains(r#""targets":[1,2]"#)
        );
        v["tool_input"]["options"] = json!("x".repeat(1001));
        assert!(permission_text(&v).len() > 1000);
        assert_eq!(
            permission_text(&json!({"pending_prompt":"Run tests"})),
            "Run tests"
        );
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
        let data = json!({"session_id":"test","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"cargo test"},"cwd":"C:/Project"});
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
    #[test]
    fn the_launching_host_owns_the_hook_across_events() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        for (h, parents, host, label) in [
            (
                AgentHarness::Codex,
                "pwsh.exe,codex.exe,t3 code (nightly).exe",
                AgentHost::T3Code,
                "T3 Code",
            ),
            (
                AgentHarness::Claude,
                "cmd.exe,node.exe,t3 code.exe",
                AgentHost::T3Code,
                "T3 Code",
            ),
            (
                AgentHarness::Codex,
                "pwsh.exe,codex.exe,orca.exe,t3 code.exe",
                AgentHost::Orca,
                "Orca",
            ),
            (
                AgentHarness::Claude,
                "claude.exe,orca.exe",
                AgentHost::Orca,
                "Orca",
            ),
            (
                AgentHarness::Codex,
                "pwsh.exe,codex.exe,chatgpt.exe",
                AgentHost::DesktopApp,
                "ChatGPT",
            ),
        ] {
            let key = unique().unwrap();
            let mut data =
                json!({"session_id":key,"hook_event_name":"UserPromptSubmit","cwd":"C:/Work"});
            ingest_from(&store, h, &data, None, || {
                Origin::of(
                    parents
                        .split(',')
                        .enumerate()
                        .map(|(i, name)| (name.to_owned(), i as u32 + 1, 17)),
                )
            })
            .unwrap();
            let read = || store.get(&format!("{}-{key}", h.slug())).unwrap();
            let s = read();
            assert_eq!(s.host, host);
            assert_eq!(s.host_name(), label);
            assert!(s.matches(label));
            assert!(!s.matches(h.slug()));
            if h == AgentHarness::Codex {
                assert_eq!(s.codex_owner, Some((2, 17)));
            }
            if host != AgentHost::DesktopApp {
                assert_eq!(s.heading(), label);
            }
            data["hook_event_name"] = json!("Stop");
            ingest(&store, h, &data, None).unwrap();
            assert_eq!(read().host_name(), label);
            assert_eq!(read().state, Status::Completed);
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn one_dispatch_binds_only_once_and_only_to_its_host() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let now = seconds();
        let mut launch = Session {
            id: unique().unwrap(),
            harness: AgentHarness::Codex,
            host: AgentHost::DesktopApp,
            project: "C:/Work".into(),
            started_at: now,
            updated_at: now,
            ..Default::default()
        };
        launch.dispatch_key = Some(launch.prompt_key("same"));
        store.save(&launch).unwrap();
        let send = |key: &str, host| {
            let data = json!({"session_id":key,"hook_event_name":"UserPromptSubmit",
                "cwd":"C:/Work","prompt":"same"});
            ingest_from(&store, launch.harness, &data, None, || Origin {
                host: Some(host),
                ..Default::default()
            })
            .unwrap();
        };
        send("hosted", AgentHost::T3Code);
        send("orca", AgentHost::Orca);
        assert_eq!(store.get(&launch.id).unwrap(), launch);
        send("first", AgentHost::DesktopApp);
        assert!(store.get(&launch.id).unwrap().dispatch_key.is_none());
        assert!(store.get("codex-first").is_err());
        send("second", AgentHost::DesktopApp);
        assert!(store.get("codex-second").is_ok());
        let stop = json!({"session_id":"first","hook_event_name":"Stop"});
        ingest(&store, launch.harness, &stop, None).unwrap();
        assert_eq!(store.get(&launch.id).unwrap().state, Status::Completed);
        assert_eq!(store.get("codex-second").unwrap().state, Status::Working);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn resumed_direct_turn_clears_an_old_t3_binding() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let mut data =
            json!({"session_id":"resume","hook_event_name":"UserPromptSubmit","t3_thread":"old"});
        ingest(&store, AgentHarness::Codex, &data, None).unwrap();
        assert_eq!(store.get("codex-resume").unwrap().source_thread, "t3:old");
        data["t3_thread"] = Value::Null;
        ingest_from(&store, AgentHarness::Codex, &data, None, || Origin {
            codex: Some((18, 55)),
            ..Default::default()
        })
        .unwrap();
        let direct = store.get("codex-resume").unwrap();
        assert_ne!(direct.host, AgentHost::T3Code);
        assert!(direct.source_thread.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn exited_codex_hooks_do_not_count_as_working_after_restart() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        // Older than every Codex process on the desktop, but within the
        // old 24-hour expiry. No Stop was received. Pin the process census
        // so an elevated Codex on a test machine cannot affect the result.
        let now = seconds();
        for age in [10_979, 22_110, 52_025, 81_998] {
            store
                .save(&Session {
                    id: format!("codex-{age}"),
                    harness: AgentHarness::Codex,
                    host: AgentHost::DesktopApp,
                    project: "C:/Work".into(),
                    model: "sample".into(),
                    state: Status::Working,
                    main_state: Some(Status::Working),
                    started_at: now - age,
                    updated_at: now - age,
                    via: stamp(),
                    ..Default::default()
                })
                .unwrap();
        }
        let mut records = Records {
            legacy_codex: Some((now, Some(now - 30))),
            ..Default::default()
        };
        let rows = store.snapshot_with(&mut records, now).unwrap();
        assert_eq!(rows.iter().filter(|r| r.any_working()).count(), 0);
        assert!(!rows.iter().any(|r| r.badge(now)));
        // An inaccessible process or a host old enough to own the records
        // means we cannot rule out a quiet session.
        for first in [None, Some(now - 81_998)] {
            let mut records = Records {
                legacy_codex: Some((now, first)),
                ..Default::default()
            };
            assert_eq!(store.snapshot_with(&mut records, now).unwrap().len(), 4);
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn codex_owner_exit_rechecks_cached_hooks_without_a_stop() {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        // Simulate a quiet backend. Closing stdin ends it without a hook.
        let mut child = Command::new("cmd.exe")
            .args(["/d", "/q", "/c", "set /p value="])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .unwrap();
        let birth = crate::times(HANDLE(child.as_raw_handle())).unwrap().0;
        let at = seconds();
        let row = Session {
            id: "codex-quiet".into(),
            harness: AgentHarness::Codex,
            state: Status::Working,
            started_at: at,
            updated_at: at,
            codex_owner: Some((child.id(), birth)),
            ..Default::default()
        };
        store.save(&row).unwrap();
        let mut records = Records::default();
        let now = at + 23 * 3600;
        assert!(!records.exited(&row, now));
        let mut reused = row.clone();
        reused.codex_owner = Some((child.id(), birth - 1));
        assert!(records.exited(&reused, now));
        for state in [Status::Waiting, Status::Completed, Status::Error] {
            reused.state = state;
            assert!(!records.exited(&reused, now));
        }
        let file = store.record("sessions", &row.id).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(SystemTime::now() - std::time::Duration::from_secs(60))
            .unwrap();
        let live = store.snapshot_with(&mut records, now).unwrap();
        assert_eq!(live, std::slice::from_ref(&row));
        assert_eq!(records.files.len(), 1);
        let wake = row.next_check(now);
        assert!(wake > now && wake <= now + 10);
        child.wait().unwrap();
        assert!(store.snapshot_with(&mut records, wake).unwrap().is_empty());
        assert!(store.snapshot(wake).unwrap().is_empty());
        assert_eq!(store.get(&row.id).unwrap(), row);
        // A new prompt can reuse a session id after its old owner exited.
        let mut again = row;
        again.codex_owner = Some((
            std::process::id(),
            crate::times(unsafe { GetCurrentProcess() }).unwrap().0,
        ));
        store.save(&again).unwrap();
        assert_eq!(store.snapshot_with(&mut records, wake).unwrap(), [again]);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn only_records_that_changed_are_read_again() {
        let dir = temp();
        let store = Store::at(dir.clone()).unwrap();
        let now = seconds();
        let row = |id: &str, detail: &str| Session {
            id: id.into(),
            detail: detail.into(),
            updated_at: now,
            ..Default::default()
        };
        let file = |id: &str| store.record("sessions", id).unwrap();
        let age = |id: &str, by: u64| {
            let at = SystemTime::now() - std::time::Duration::from_secs(by);
            let f = fs::OpenOptions::new().write(true).open(file(id)).unwrap();
            f.set_modified(at).unwrap();
            at
        };
        let mut records = Records::default();
        for id in ["one", "two", "three"] {
            store.save(&row(id, "first")).unwrap();
        }
        fs::write(file("broken"), b"{").unwrap();
        // The rows are the same ones a full read gives, at every step.
        let mut same = |at: u64| {
            let rows = store.snapshot_with(&mut records, at).unwrap();
            assert_eq!(rows, store.snapshot(at).unwrap());
            (rows, records.files.len())
        };
        // Written this very second: read, and not yet trusted.
        assert_eq!((same(now).0.len(), same(now).1), (3, 0));
        for id in ["one", "two", "three", "broken"] {
            age(id, 60);
        }
        assert_eq!((same(now).0.len(), same(now).1), (3, 4));
        // A new record, a removed one and one that has expired.
        store.save(&row("one", "after")).unwrap();
        fs::remove_file(file("two")).unwrap();
        let (rows, kept) = same(now);
        assert!(rows.len() == 2 && rows.iter().any(|r| r.detail == "after"));
        assert_eq!(kept, 2, "only the settled files that are left");
        assert!(same(now + 86_401).0.is_empty());
        assert_eq!(same(now).0.len(), 2);
        // Proof that nothing is opened: the words change and the stamp does
        // not, which no writer of records can do.
        let stamp = age("one", 60);
        same(now);
        let words = fs::read_to_string(file("one")).unwrap();
        fs::write(file("one"), words.replace("after", "never")).unwrap();
        let f = fs::OpenOptions::new().write(true).open(file("one"));
        f.unwrap().set_modified(stamp).unwrap();
        let kept = store.snapshot_with(&mut records, now).unwrap();
        assert!(kept.iter().any(|r| r.detail == "after"));
        fs::remove_dir_all(dir).unwrap();
    }
}
