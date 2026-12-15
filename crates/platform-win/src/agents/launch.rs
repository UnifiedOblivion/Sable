use super::*;
use std::{
    env,
    io::Write,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

// Only hand a prompt to a recognized, local desktop protocol handler.
fn handler(h: AgentHarness) -> Option<PathBuf> {
    let key = format!(r"{}\shell\open\command", h.slug());
    let command = crate::discovery::reg(HKEY_CLASSES_ROOT, &key, "")?;
    let program = command.split('"').next()?.trim().trim_end_matches(" %1");
    let path = PathBuf::from(program);
    let expected = format!("{}.exe", h.slug());
    (path.file_name()?.eq_ignore_ascii_case(&expected) && executable(&path)).then_some(path)
}

fn query(text: &str) -> String {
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
        paths.retain(|dir| files::local(dir));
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
                AgentHarness::Cursor => {
                    (&["cursor-agent.exe", "cursor-agent.cmd"], &["Cursor.exe"])
                }
            };
            let registered = handler(h);
            let desktop = registered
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
            let cli = find(commands).filter(|x| {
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
                &["t3.exe", "t3.cmd"][..],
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
    fn command(&self, inventory: &Inventory, id: &str) -> io::Result<Command> {
        self.validate()?;
        let h = self.harness;
        let mut cmd = match self.host {
            AgentHost::T3Code => {
                let provider = if self.provider.is_empty() {
                    h.slug()
                } else {
                    &self.provider
                };
                if [provider, &self.model].iter().any(|s| {
                    s.is_empty()
                        || s.starts_with('-')
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.:/".contains(&b))
                }) {
                    return Err(io::Error::other(
                        "Enter the configured T3 provider and model IDs.",
                    ));
                }
                let mut cmd = Command::new(inventory.cli("T3Code")?);
                // Only fixed arguments and validated identifiers cross a .cmd shim.
                cmd.args([
                    "thread",
                    "start",
                    "--provider",
                    provider,
                    "--model",
                    &self.model,
                    "--wait",
                    "--json",
                    ".",
                    "-",
                ])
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
    pub fn dispatch(&self, inventory: &Inventory, store: Store) -> io::Result<()> {
        let id = unique()?;
        self.validate()?;
        let link = self
            .desktop_link()
            .filter(|_| handler(self.harness).is_some());
        let command = if link.is_none() {
            Some(self.command(inventory, &id)?)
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
            detail: self.prompt.trim().chars().take(180).collect(),
            started_at: now,
            updated_at: now,
            ..Default::default()
        };
        store.save(&row)?;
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
    assert!(task.command(&inventory, "test").is_err());
    task.project = env::current_dir().unwrap();
    assert!(task
        .command(&inventory, "test")
        .unwrap()
        .get_args()
        .all(|arg| arg != task.prompt.as_str()));
    task.provider = "a&b".into();
    assert!(task.command(&inventory, "test").is_err());
    task.host = AgentHost::DesktopApp;
    task.harness = AgentHarness::Codex;
    let url = task.desktop_link().unwrap();
    assert!(url.starts_with("codex://threads/new?path="));
    assert!(url.ends_with("&prompt=hello%20%26%20calc"));
    assert_eq!(query("a\n/ü?"), "a%0A%2F%C3%BC%3F");
}
