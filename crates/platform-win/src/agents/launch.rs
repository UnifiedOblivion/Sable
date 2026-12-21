use super::*;
use std::{
    env,
    io::Write,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

fn registered_program(command: &str) -> Option<&str> {
    let s = command.trim();
    if let Some(quoted) = s.strip_prefix('"') {
        return quoted.split_once('"').map(|(path, _)| path);
    }
    let end = s.to_ascii_lowercase().find(".exe")? + 4;
    s[end..]
        .chars()
        .next()
        .is_none_or(char::is_whitespace)
        .then_some(&s[..end])
}
#[test]
fn recognizes_windows_protocol_paths() {
    assert_eq!(
        registered_program(r#""C:\Program Files\Claude\Claude.exe" --url "%1""#),
        Some(r"C:\Program Files\Claude\Claude.exe")
    );
    assert_eq!(registered_program(r"C:\app.exe %1"), Some(r"C:\app.exe"));
    assert_eq!(registered_program(r"C:\app.exe.bak %1"), None);
}
#[test]
#[ignore = "Read-only inventory of installed apps"]
fn inspect_installed_apps() {
    let inventory = Inventory::detect();
    for tool in inventory.tools {
        println!(
            "{} CLI={} desktop={} hook_target={}",
            tool.name,
            tool.cli.is_some(),
            tool.desktop.is_some(),
            tool.config.is_some()
        );
    }
}
// Only hand a prompt to a recognized, local desktop protocol handler.
fn handler(h: AgentHarness) -> Option<PathBuf> {
    let key = format!(r"{}\shell\open\command", h.slug());
    let command = crate::discovery::reg(HKEY_CLASSES_ROOT, &key, "")?;
    let program = registered_program(&command)?;
    let path = PathBuf::from(program);
    let expected = format!("{}.exe", h.slug());
    (path.file_name()?.eq_ignore_ascii_case(&expected) && executable(&path)).then_some(path)
}

pub(super) fn query(text: &str) -> String {
    let mut encoded = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            encoded.push(char::from(b))
        } else {
            use std::fmt::Write;
            write!(encoded, "%{b:02X}").unwrap();
        }
    }
    encoded
}

#[derive(Default, Debug, Clone, Serialize)]
pub struct Inventory {
    pub tools: Vec<Tool>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Tool {
    pub name: String,
    pub cli: Option<PathBuf>,
    pub desktop: Option<PathBuf>,
    pub config: Option<PathBuf>,
}
fn executable(p: &Path) -> bool {
    // WindowsApps uses execution-alias reparse points. Only accept those at the
    // final component of the standard alias directory.
    files::allowed(p)
        && (files::local(p)
            || p.parent()
                .is_some_and(|dir| dir.ends_with("Microsoft/WindowsApps") && files::local(dir)))
        && p.is_file()
}
/// Resolve only the standalone installer's version redirect. The resolved
/// executable must still be a plain local file inside the releases directory.
fn standalone_codex() -> Option<PathBuf> {
    let root = PathBuf::from(env::var_os("USERPROFILE")?).join(r".codex\packages\standalone");
    if !files::local(&root) {
        return None;
    }
    let resolved = std::fs::canonicalize(root.join(r"current\bin\codex.exe")).ok()?;
    let exe = PathBuf::from(resolved.to_str()?.strip_prefix(r"\\?\")?);
    (exe.starts_with(root.join("releases"))
        && exe.ends_with(r"bin\codex.exe")
        && files::local(&exe)
        && exe.is_file())
    .then_some(exe)
}
/// Current-user package registration is independent of desktop URL handlers.
fn packaged_desktop(h: AgentHarness) -> Option<PathBuf> {
    use windows::{
        core::{HSTRING, PWSTR},
        Win32::Storage::Packaging::Appx::*,
    };
    let family = match h {
        AgentHarness::Claude => "Claude_pzs8sxrjxfjjc",
        AgentHarness::Codex => "OpenAI.Codex_2p2nqsd0c76g0",
        _ => return None,
    };
    let mut names = [PWSTR::null(); 16];
    let mut chars = [0u16; 4096];
    let (mut count, mut capacity) = (names.len() as u32, chars.len() as u32);
    unsafe {
        GetPackagesByPackageFamily(
            &HSTRING::from(family),
            &mut count,
            Some(names.as_mut_ptr()),
            &mut capacity,
            Some(PWSTR(chars.as_mut_ptr())),
        )
        .ok()
        .ok()?;
        names.iter().take(count as usize).find_map(|name| {
            if name.is_null() {
                return None;
            }
            let mut path = [0u16; 1024];
            let mut n = path.len() as u32;
            GetPackagePathByFullName(
                windows::core::PCWSTR(name.0),
                &mut n,
                Some(PWSTR(path.as_mut_ptr())),
            )
            .ok()
            .ok()?;
            let root = PathBuf::from(
                String::from_utf16(&path[..path.iter().position(|v| *v == 0)?]).ok()?,
            );
            let file = root.join("app").join(format!("{}.exe", h.slug()));
            executable(&file).then_some(file)
        })
    }
}
impl Inventory {
    pub fn detect() -> Self {
        let mut paths =
            env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
        for (root, key) in [
            (HKEY_CURRENT_USER, "Environment"),
            (
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
            ),
        ] {
            if let Some(s) = crate::discovery::reg(root, key, "Path") {
                paths.extend(env::split_paths(&s))
            }
        }
        for (var, dirs) in [
            (
                "USERPROFILE",
                &[
                    ".local/bin",
                    ".bun/bin",
                    ".cargo/bin",
                    ".t3/bin",
                    ".kiro/bin",
                    ".cursor/bin",
                    ".opencode/bin",
                ][..],
            ),
            ("APPDATA", &["npm"]),
            (
                "LOCALAPPDATA",
                &[
                    "Microsoft/WindowsApps",
                    "Programs/OpenAI/Codex/bin",
                    "Programs/t3code",
                    "Programs/T3 Code",
                    "Programs/T3 Code (Nightly)",
                    "Programs/t3code-nightly",
                    "Programs/OpenAI/Codex",
                    "Programs/Orca",
                    "Programs/cursor/resources/app/bin",
                    "Programs/Kiro/bin",
                    "Programs/Claude",
                    "Programs/Cursor",
                    "Programs/Kiro",
                    "Programs/OpenCode",
                ],
            ),
            (
                "ProgramFiles",
                &["Cursor", "Kiro", "Orca", "Claude", "OpenCode"],
            ),
        ] {
            if let Some(root) = env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| files::allowed(p))
            {
                paths.extend(dirs.iter().map(|d| root.join(d)))
            }
        }
        // `PATH` already merges HKLM and HKCU Path entries; deduplicate
        // case-insensitively before walking each directory for reparse points.
        let mut seen = std::collections::HashSet::with_capacity(paths.len());
        paths.retain(|dir| {
            let key = dir
                .to_string_lossy()
                .trim_end_matches(['\\', '/'])
                .to_ascii_lowercase();
            !key.is_empty() && seen.insert(key) && files::local(dir)
        });
        let find = |names: &[&str]| {
            names.iter().find_map(|name| {
                let registered = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
                    .into_iter()
                    .filter_map(|root| {
                        crate::discovery::reg(
                            root,
                            &format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}"),
                            "",
                        )
                        .map(PathBuf::from)
                    });
                paths
                    .iter()
                    .map(|p| p.join(name))
                    // These PATH directories already passed the full ancestor
                    // check. Registry paths still need that check before I/O.
                    .filter(|p| std::fs::symlink_metadata(p).is_ok())
                    .chain(registered)
                    .find(|p| executable(p))
            })
        };
        let mut tools = vec![];
        for &h in AgentHarness::ALL {
            let (commands, apps): (&[&str], &[&str]) = match h {
                AgentHarness::Claude => (&["claude.exe", "claude.cmd"], &["Claude.exe"]),
                AgentHarness::Codex => (&["codex.exe", "codex.cmd"], &["Codex.exe"]),
                AgentHarness::OpenCode => (&["opencode.exe", "opencode.cmd"], &["OpenCode.exe"]),
                AgentHarness::Kiro => (&["kiro-cli.exe", "kiro.exe", "kiro.cmd"], &["Kiro.exe"]),
                AgentHarness::Cursor => (
                    &["cursor-agent.exe", "cursor-agent.cmd", "cursor-agent.bat"],
                    &["Cursor.exe"],
                ),
            };
            let registered = handler(h);
            let desktop = registered
                .or_else(|| packaged_desktop(h))
                .or_else(|| {
                    let name = apps[0];
                    ["LOCALAPPDATA", "ProgramFiles"]
                        .into_iter()
                        .filter_map(env::var_os)
                        .map(PathBuf::from)
                        .flat_map(|p| [p.join("Programs"), p])
                        .map(|p| p.join(h.slug()).join(name))
                        .find(|p| executable(p))
                })
                .or_else(|| (h == AgentHarness::Cursor).then(|| find(apps)).flatten());
            let cli = find(commands)
                .or_else(|| {
                    if h == AgentHarness::Codex {
                        standalone_codex()
                    } else {
                        None
                    }
                })
                .filter(|x| {
                    desktop.as_ref().is_none_or(|y| {
                        !x.to_string_lossy()
                            .eq_ignore_ascii_case(&y.to_string_lossy())
                    })
                });
            tools.push(Tool {
                name: format!("{h:?}"),
                cli,
                desktop,
                config: hooks::target(h),
            });
        }
        for (name, commands, apps) in [
            (
                "T3Code",
                &["t3.exe", "t3.cmd", "t3code.exe"][..],
                &["T3 Code.exe", "T3 Code (Nightly).exe"][..],
            ),
            ("WindowsTerminal", &["wt.exe"], &["WindowsTerminal.exe"]),
            ("Orca", &["orca.exe", "orca.cmd"], &["Orca.exe"]),
        ] {
            tools.push(Tool {
                name: name.into(),
                cli: find(commands),
                desktop: find(apps),
                config: None,
            })
        }
        Self { tools }
    }
    fn tool(&self, name: &str) -> Option<&Tool> {
        self.tools.iter().find(|t| t.name == name)
    }
    fn cli(&self, name: &str) -> io::Result<&Path> {
        self.tool(name)
            .and_then(|t| t.cli.as_deref())
            .filter(|p| executable(p))
            .ok_or_else(|| {
                io::Error::other(format!("{name} CLI not found. Refresh installed tools."))
            })
    }
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub project: PathBuf,
    pub harness: AgentHarness,
    pub host: AgentHost,
    pub prompt: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub provider: String,
}
impl Task {
    fn desktop_link(&self) -> Option<String> {
        if self.host != AgentHost::DesktopApp {
            return None;
        }
        let folder = query(self.project.to_str()?);
        let prompt = query(&self.prompt);
        Some(match self.harness {
            AgentHarness::Claude => format!("claude://code/new?folder={folder}&q={prompt}"),
            AgentHarness::Codex => format!("codex://threads/new?path={folder}&prompt={prompt}"),
            // Cursor's draft URL only accepts text. Keep the intended project visible in it.
            AgentHarness::Cursor => format!(
                "cursor://anysphere.cursor-deeplink/prompt?text=Project%3A%20{folder}%0A{prompt}"
            ),
            _ => return None,
        })
    }
    fn validate(&self) -> io::Result<()> {
        if !files::local(&self.project)
            || !self.project.is_dir()
            || self.prompt.trim().is_empty()
            || self.prompt.len() > 8192
            || self.prompt.contains('\0')
        {
            return Err(io::Error::other(
                "Enter a task and an existing local project on an allowed drive.",
            ));
        }
        Ok(())
    }
    fn command(&self, inventory: &Inventory, id: &str, observed: bool) -> io::Result<Command> {
        self.validate()?;
        let h = self.harness;
        let mut cmd = match self.host {
            AgentHost::T3Code => {
                let custom = !self.provider.is_empty() || !self.model.is_empty();
                if custom
                    && [&self.provider, &self.model].iter().any(|s| {
                        s.is_empty()
                            || s.starts_with('-')
                            || !s
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"-_.:/".contains(&b))
                    })
                {
                    return Err(io::Error::other(
                        "Enter the configured T3 provider and model IDs.",
                    ));
                }
                let mut cmd = Command::new(inventory.cli("T3Code")?);
                // Only fixed arguments and validated identifiers cross a .cmd shim.
                cmd.args(["thread", "start", "--title", "Sable task"]);
                if custom {
                    cmd.args(["--provider", &self.provider, "--model", &self.model]);
                }
                // With a connected observer T3 owns the row from the start.
                // Avoid a duplicate placeholder and a CLI waiting for every turn.
                if !observed {
                    cmd.arg("--wait");
                }
                cmd.args(["--json", ".", "-"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW.0);
                cmd
            }
            AgentHost::Orca => {
                let path = inventory.cli("Orca")?;
                if path
                    .extension()
                    .is_none_or(|e| !e.eq_ignore_ascii_case("exe"))
                {
                    return Err(io::Error::other(
                        "Install the native Orca CLI to pass a task safely.",
                    ));
                }
                let mut cmd = Command::new(path);
                cmd.args([
                    "agent",
                    "launch",
                    "--agent",
                    h.slug(),
                    "--worktree",
                    &format!("path:{}", self.project.display()),
                    "--focus",
                    "--prompt",
                    &self.prompt,
                ])
                .creation_flags(CREATE_NO_WINDOW.0);
                cmd
            }
            AgentHost::WindowsTerminal | AgentHost::DesktopApp => {
                let name = format!("{h:?}");
                let cli = inventory.cli(&name)?;
                if cli
                    .extension()
                    .is_none_or(|e| !e.eq_ignore_ascii_case("exe"))
                {
                    return Err(io::Error::other(
                        "A native harness executable is required for safe prompt arguments.",
                    ));
                }
                let terminal = self.host == AgentHost::WindowsTerminal;
                let mut cmd = if terminal {
                    if [self.project.as_path(), cli]
                        .iter()
                        .any(|p| p.to_string_lossy().contains(';'))
                    {
                        return Err(io::Error::other(
                            "Terminal paths cannot contain semicolons.",
                        ));
                    }
                    let mut c = Command::new(inventory.cli("WindowsTerminal")?);
                    c.args(["new-tab", "--inheritEnvironment", "-d"])
                        .arg(&self.project)
                        .arg(cli);
                    c
                } else {
                    let mut c = Command::new(cli);
                    c.creation_flags(CREATE_NEW_CONSOLE.0);
                    c
                };
                match h {
                    AgentHarness::OpenCode => {
                        cmd.arg("--prompt");
                    }
                    AgentHarness::Kiro => {
                        cmd.arg("chat");
                    }
                    _ => {}
                }
                if self.prompt.starts_with('-') {
                    return Err(io::Error::other(
                        "Start the task with text instead of a CLI option.",
                    ));
                }
                if terminal {
                    cmd.arg(self.prompt.replace(';', r"\;"));
                } else {
                    cmd.arg(&self.prompt);
                }
                cmd
            }
        };
        cmd.current_dir(&self.project).env("SABLE_DISPATCH_ID", id);
        Ok(cmd)
    }
    pub fn dispatch(
        &self,
        inventory: &Inventory,
        store: Store,
        t3_connected: bool,
    ) -> io::Result<()> {
        let id = unique()?;
        let observed = t3_connected && self.host == AgentHost::T3Code;
        self.validate()?;
        let link = self
            .desktop_link()
            .filter(|_| handler(self.harness).is_some());
        let command = if link.is_none() {
            Some(self.command(inventory, &id, observed)?)
        } else {
            None
        };
        let now = seconds();
        let mut row = Session {
            id,
            harness: self.harness,
            host: self.host,
            project: self.project.to_string_lossy().into_owned(),
            state: Status::Working,
            detail: if self.host == AgentHost::T3Code {
                String::from("Starting in T3 Code")
            } else {
                String::from("Starting task")
            },
            provider: if self.host == AgentHost::T3Code {
                self.provider.clone()
            } else {
                String::new()
            },
            model: if self.host == AgentHost::T3Code {
                self.model.clone()
            } else {
                String::new()
            },
            started_at: now,
            updated_at: now,
            via: stamp(),
            ..Default::default()
        };
        if !observed {
            if self.host != AgentHost::T3Code {
                row.dispatch_key = Some(row.prompt_key(&self.prompt));
            }
            store.save(&row)?;
        }
        if let Some(url) = link {
            let result = unsafe {
                windows::Win32::UI::Shell::ShellExecuteW(
                    None,
                    windows::core::w!("open"),
                    &HSTRING::from(url),
                    None,
                    &HSTRING::from(self.project.as_os_str()),
                    SW_SHOWNORMAL,
                )
            };
            if result.0 as isize > 32 {
                return Ok(());
            }
            row.state = Status::Error;
            row.detail = "The desktop app could not open the draft.".into();
            store.save(&row)?;
            return Err(io::Error::other(row.detail));
        }
        let mut child = match command.ok_or_else(invalid)?.spawn() {
            Ok(child) => child,
            Err(e) => {
                row.state = Status::Error;
                row.detail = e.to_string();
                store.save(&row)?;
                return Err(e);
            }
        };
        if let Some(mut input) = child.stdin.take() {
            if let Err(err) = input.write_all(self.prompt.as_bytes()) {
                row.state = Status::Error;
                row.detail = err.to_string();
                store.save(&row)?;
                return Err(err);
            }
        }
        std::thread::spawn(move || {
            let Ok(status) = child.wait() else { return };
            if observed {
                if !status.success() {
                    row.state = Status::Error;
                    row.updated_at = seconds();
                    row.detail = "Check the T3 project and model".into();
                    let _ = store.save(&row);
                }
                return;
            }
            // Terminal and Orca return when the tab opens. Only the harness can
            // report completion for these hosts.
            if status.success() && matches!(row.host, AgentHost::WindowsTerminal | AgentHost::Orca)
            {
                return;
            }
            let Ok(mut latest) = store.get(&row.id) else {
                return;
            };
            if latest.state != Status::Working {
                return;
            }
            latest.updated_at = seconds();
            if status.success() {
                latest.state = Status::Completed;
            } else if row.host == AgentHost::T3Code && status.code() == Some(2) {
                latest.state = Status::Waiting;
                latest.detail = "Answer in T3 Code".into();
            } else {
                latest.state = Status::Error;
                latest.detail = format!("{} exited with {status}", row.host_name());
            }
            let _ = store.save(&latest);
        });
        Ok(())
    }
}
#[test]
fn refuses_unsafe_projects_and_keeps_prompts_out_of_cmd() {
    let mut task = Task {
        project: "D:/project".into(),
        prompt: "hello & calc".into(),
        host: AgentHost::T3Code,
        harness: AgentHarness::Claude,
        provider: "claude".into(),
        model: "sonnet".into(),
    };
    let inventory = Inventory {
        tools: vec![Tool {
            name: "T3Code".into(),
            cli: Some(env::current_exe().unwrap()),
            desktop: None,
            config: None,
        }],
    };
    assert!(task.command(&inventory, "test", false).is_err());
    task.project = env::current_dir().unwrap();
    assert!(task
        .command(&inventory, "test", false)
        .unwrap()
        .get_args()
        .all(|arg| arg != task.prompt.as_str()));
    task.provider = "a&b".into();
    assert!(task.command(&inventory, "test", false).is_err());
    task.provider.clear();
    assert!(task.command(&inventory, "test", true).is_err());
    task.model.clear();
    let cmd = task.command(&inventory, "test", true).unwrap();
    assert_eq!(
        cmd.get_args().collect::<Vec<_>>(),
        [
            "thread",
            "start",
            "--title",
            "Sable task",
            "--json",
            ".",
            "-"
        ]
    );
    task.host = AgentHost::DesktopApp;
    task.harness = AgentHarness::Codex;
    let url = task.desktop_link().unwrap();
    assert!(url.starts_with("codex://threads/new?path="));
    assert!(url.ends_with("&prompt=hello%20%26%20calc"));
    assert_eq!(query("a\n/ü?"), "a%0A%2F%C3%BC%3F");
}
