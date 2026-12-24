//! Execute bounded, literal Ask commands against local Windows inventory.
use super::*;
use std::{collections::HashSet, path::Path, sync::mpsc::Sender};
use voice::{desktop::Command, pipeline::DesktopPrep};
use windows::Win32::UI::Accessibility::*;

use voice::desktop::app_key as key;

pub enum PendingDesktop {
    CloseWindow {
        hwnd: isize,
        pid: u32,
        birth: u64,
        process: String,
    },
    QuitApp {
        label: String,
        targets: Vec<(u32, u64, String)>,
        had_elevated: bool,
    },
}

fn norm_path(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .trim_start_matches(r"\\?\")
        .replace('/', r"\")
        .to_lowercase()
}

fn exe_stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}

fn effective_exe_stem(app: &discovery::Application) -> String {
    if let Some(sq) = discovery::squirrel_target(&app.target, &app.args) {
        return exe_stem(&sq).to_lowercase();
    }
    let path = Path::new(&app.executable);
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        exe_stem(&app.executable).to_lowercase()
    } else {
        String::new()
    }
}

pub(crate) fn known_app_keys(apps: &[discovery::Application]) -> HashSet<String> {
    let mut keys = HashSet::new();
    for a in apps {
        let name_key = key(&a.name);
        if !name_key.is_empty() {
            keys.insert(name_key);
        }
        let stem = effective_exe_stem(a);
        let stem_key = key(&stem);
        if !stem_key.is_empty() {
            keys.insert(stem_key);
        }
    }
    keys
}

fn matches_app(query: &str, name: &str, exe: &str) -> bool {
    let q = key(query);
    !q.is_empty() && (q == key(name) || key(exe_stem(exe)) == q)
}

fn matches_inventory_app(query: &str, app: &discovery::Application) -> bool {
    let q = key(query);
    if q.is_empty() {
        return false;
    }
    if q == key(&app.name) {
        return true;
    }
    let stem = effective_exe_stem(app);
    !stem.is_empty() && key(&stem) == q
}

fn can_voice_open(a: &discovery::Application) -> bool {
    a.source == "MSIX"
        || (a.can_elevate()
            && (a.args.trim().is_empty()
                || discovery::squirrel_target(&a.target, &a.args).is_some()))
}

/// Canonical `(install_root, exe_filename)` for a Squirrel application, whether
/// represented by its `Update.exe --processStart <exe>` shortcut or its running
/// `<install_root>\app-<ver>\<exe>` executable.
fn squirrel_identity(target: &str, args: &str, executable: &str) -> Option<(String, String)> {
    if let Some(sq) = discovery::squirrel_target(target, args) {
        let root = Path::new(target)
            .parent()
            .map(|p| norm_path(&p.to_string_lossy()))
            .filter(|s| !s.is_empty())?;
        return Some((root, sq.to_lowercase()));
    }
    let exe_path = Path::new(executable);
    let file = exe_path.file_name()?.to_str()?.to_lowercase();
    if !file.ends_with(".exe") {
        return None;
    }
    let version_dir = exe_path.parent()?;
    let version_name = version_dir.file_name()?.to_str()?.to_ascii_lowercase();
    let rest = version_name.strip_prefix("app-")?;
    if !rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    let root = version_dir
        .parent()
        .map(|p| norm_path(&p.to_string_lossy()))
        .filter(|s| !s.is_empty())?;
    Some((root, file))
}

fn launch_identity(a: &discovery::Application) -> String {
    if !a.aumid.is_empty() {
        format!("aumid:{}", a.aumid.to_lowercase())
    } else if let Some((root, exe)) = squirrel_identity(&a.target, &a.args, &a.executable) {
        format!("squirrel:{root}:{exe}")
    } else if !a.executable.is_empty() {
        format!("exe:{}", norm_path(&a.executable))
    } else {
        a.id.to_lowercase()
    }
}

fn open_candidates<'a>(
    apps: &'a [discovery::Application],
    name: &str,
) -> Vec<&'a discovery::Application> {
    let mut best: Vec<(String, &'a discovery::Application)> = Vec::new();
    for app in apps
        .iter()
        .filter(|a| can_voice_open(a) && matches_inventory_app(name, a))
    {
        let id = launch_identity(app);
        if let Some((_, existing)) = best.iter_mut().find(|(k, _)| k == &id) {
            if existing.windows.is_empty() && !app.windows.is_empty() {
                *existing = app;
            }
        } else {
            best.push((id, app));
        }
    }
    best.into_iter().map(|(_, a)| a).collect()
}

fn window(
    apps: &[discovery::Application],
    name: &str,
    target: Option<&insert::WindowIdentity>,
) -> Option<HWND> {
    if voice::desktop::current_window(name) {
        let w = target?;
        let h = HWND(w.hwnd as _);
        if discovery::window_ok(w.hwnd as usize, w.pid)
            && insert::WindowIdentity::inspect(h).is_some_and(|cur| cur.matches(w))
        {
            return Some(h);
        }
        return None;
    }
    let mut candidates = apps
        .iter()
        .filter(|a| matches_inventory_app(name, a))
        .flat_map(|a| a.windows.iter().copied())
        .filter(|&(raw, pid)| discovery::window_ok(raw, pid))
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.dedup();
    if let Some(w) = target {
        if candidates.contains(&(w.hwnd as usize, w.pid)) {
            return Some(HWND(w.hwnd as _));
        }
    }
    if candidates.len() != 1 {
        return None;
    }
    Some(HWND(candidates[0].0 as _))
}

#[derive(Debug, PartialEq, Eq)]
enum QuitResolution {
    Ready {
        label: String,
        targets: Vec<(u32, u64, String)>,
        had_elevated: bool,
    },
    Immediate(String),
}

fn process_exe_filename(executable: &str) -> String {
    Path::new(executable)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

/// Group matched processes by exact app identity: AUMID when packaged, Squirrel
/// `(root, exe)` when running from `app-<ver>`, or full normalized path when
/// unpackaged. Access-denied fallback records (filename-only, `birth == 0`)
/// join a unique full-path group with the same executable filename so a single
/// mixed-elevation app isn't falsely treated as two apps, while two unrelated
/// installs in different directories always remain distinct groups.
fn distinct_process_groups(matched: &[&discovery::RunningProcess]) -> usize {
    let mut concrete: HashSet<String> = HashSet::new();
    let mut concrete_by_file: std::collections::HashMap<String, HashSet<String>> =
        std::collections::HashMap::new();
    let mut fallbacks: HashSet<String> = HashSet::new();
    for p in matched {
        if !p.aumid.is_empty() {
            concrete.insert(format!("aumid:{}", p.aumid.to_lowercase()));
        } else if p.birth != 0 && (p.executable.contains('\\') || p.executable.contains('/')) {
            let group = if let Some((root, exe)) = squirrel_identity("", "", &p.executable) {
                format!("squirrel:{root}:{exe}")
            } else {
                format!("exe:{}", norm_path(&p.executable))
            };
            let file = process_exe_filename(&p.executable);
            concrete_by_file
                .entry(file)
                .or_default()
                .insert(group.clone());
            concrete.insert(group);
        } else {
            fallbacks.insert(process_exe_filename(&p.executable));
        }
    }
    let mut total = concrete.len();
    for file in fallbacks {
        match concrete_by_file.get(&file) {
            Some(groups) if groups.len() == 1 => {}
            _ => total += 1,
        }
    }
    total
}

fn resolve_quit_app(
    apps: &[discovery::Application],
    procs: &[discovery::RunningProcess],
    name: &str,
    target: Option<&insert::WindowIdentity>,
) -> QuitResolution {
    let protected_msg = "Sable can’t quit protected Windows system processes or itself.";
    if voice::desktop::current_window(name) {
        let Some(t) = target else {
            return QuitResolution::Immediate(
                "I couldn’t identify the active app. Focus it and try again.".into(),
            );
        };
        if discovery::is_protected_process(&t.process) {
            return QuitResolution::Immediate(protected_msg.into());
        }
        if t.elevated {
            return QuitResolution::Immediate(
                "Windows won’t let Sable quit an app running as administrator.".into(),
            );
        }
        // Require the exact captured `(pid, birth)` process to still be alive so
        // a recycled PID or an app that already exited during transcription is
        // never confused with another process.
        let Some(anchor) = procs.iter().find(|p| p.pid == t.pid && p.birth == t.birth) else {
            return QuitResolution::Immediate("That app is no longer running.".into());
        };
        let target_norm = norm_path(&anchor.executable);
        let target_aumid = anchor.aumid.to_lowercase();
        let target_file = process_exe_filename(&anchor.executable);
        let target_squirrel = squirrel_identity("", "", &anchor.executable);
        let matched: Vec<&discovery::RunningProcess> = procs
            .iter()
            .filter(|p| {
                !discovery::is_protected_process(&p.executable)
                    && ((p.pid == anchor.pid && p.birth == anchor.birth)
                        || (!target_aumid.is_empty() && p.aumid.to_lowercase() == target_aumid)
                        || (target_squirrel.is_some()
                            && squirrel_identity("", "", &p.executable) == target_squirrel)
                        || (!target_norm.is_empty()
                            && p.birth != 0
                            && norm_path(&p.executable) == target_norm)
                        || (!target_file.is_empty()
                            && p.birth == 0
                            && process_exe_filename(&p.executable) == target_file))
            })
            .collect();
        if matched.is_empty() {
            return QuitResolution::Immediate("That app is no longer running.".into());
        }
        let label = apps
            .iter()
            .find(|a| {
                (!target_aumid.is_empty() && a.aumid.eq_ignore_ascii_case(&target_aumid))
                    || (target_squirrel.is_some()
                        && squirrel_identity(&a.target, &a.args, &a.executable) == target_squirrel)
                    || (!target_norm.is_empty()
                        && a.args.trim().is_empty()
                        && norm_path(&a.executable) == target_norm)
            })
            .map(|a| a.name.clone())
            .or_else(|| {
                matched
                    .iter()
                    .find(|p| !p.name.is_empty())
                    .map(|p| p.name.clone())
            })
            .unwrap_or_else(|| exe_stem(&t.process).to_owned());
        let had_elevated = matched.iter().any(|p| p.elevated || p.birth == 0);
        let targets: Vec<(u32, u64, String)> = matched
            .iter()
            .filter(|p| !p.elevated && p.birth != 0)
            .map(|p| (p.pid, p.birth, p.executable.clone()))
            .collect();
        if targets.is_empty() {
            return QuitResolution::Immediate(format!(
                "Windows won’t let Sable quit {label} because it is running as administrator."
            ));
        }
        return QuitResolution::Ready {
            label,
            targets,
            had_elevated,
        };
    }

    let q = key(name);
    if q.is_empty() {
        return QuitResolution::Immediate("Say which app you want to quit.".into());
    }
    if matches!(q.as_str(), "sable" | "explorer") {
        return QuitResolution::Immediate(protected_msg.into());
    }
    let inv_matches: Vec<&discovery::Application> = apps
        .iter()
        .filter(|a| matches_inventory_app(name, a))
        .collect();
    let inv_aumids: HashSet<String> = inv_matches
        .iter()
        .filter(|a| !a.aumid.is_empty())
        .map(|a| a.aumid.to_lowercase())
        .collect();
    let inv_squirrels: HashSet<(String, String)> = inv_matches
        .iter()
        .filter_map(|a| squirrel_identity(&a.target, &a.args, &a.executable))
        .collect();
    // Only bind shortcuts to executables when the shortcut launches the app
    // directly with no extra arguments (never let a `python.exe my_tool.py`
    // shortcut match every unrelated `python.exe` process).
    let inv_exes: HashSet<String> = inv_matches
        .iter()
        .filter(|a| {
            a.args.trim().is_empty()
                && !a.executable.is_empty()
                && squirrel_identity(&a.target, &a.args, &a.executable).is_none()
        })
        .map(|a| norm_path(&a.executable))
        .collect();
    let inv_fallback_files: HashSet<String> = inv_exes
        .iter()
        .map(|p| process_exe_filename(p))
        .chain(inv_squirrels.iter().map(|(_, exe)| exe.clone()))
        .filter(|f| !f.is_empty())
        .collect();
    let inv_pids: HashSet<u32> = inv_matches
        .iter()
        .flat_map(|a| a.windows.iter().map(|&(_, pid)| pid))
        .collect();

    let mut matched_normal = Vec::new();
    let mut matched_protected = false;
    for p in procs {
        let direct = matches_app(name, &p.name, &p.executable);
        let p_norm = norm_path(&p.executable);
        let p_squirrel = squirrel_identity("", "", &p.executable);
        let via_inv = (!p.aumid.is_empty() && inv_aumids.contains(&p.aumid.to_lowercase()))
            || p_squirrel
                .as_ref()
                .is_some_and(|sq| inv_squirrels.contains(sq))
            || (p.birth != 0 && !p_norm.is_empty() && inv_exes.contains(&p_norm))
            || (p.birth == 0 && inv_fallback_files.contains(&process_exe_filename(&p.executable)))
            || inv_pids.contains(&p.pid);
        if direct || via_inv {
            if discovery::is_protected_process(&p.executable) {
                matched_protected = true;
            } else {
                matched_normal.push(p);
            }
        }
    }

    if matched_normal.is_empty() {
        if matched_protected {
            return QuitResolution::Immediate(protected_msg.into());
        }
        let label = inv_matches.first().map(|a| a.name.as_str()).unwrap_or(name);
        return QuitResolution::Immediate(format!("{label} isn’t running."));
    }

    if distinct_process_groups(&matched_normal) > 1 {
        return QuitResolution::Immediate(format!(
            "Several apps matched “{name}”. Say the full app name."
        ));
    }

    let label = inv_matches
        .first()
        .map(|a| a.name.clone())
        .or_else(|| {
            matched_normal
                .iter()
                .find(|p| !p.name.is_empty())
                .map(|p| p.name.clone())
        })
        .unwrap_or_else(|| name.to_owned());
    let had_elevated = matched_normal.iter().any(|p| p.elevated || p.birth == 0);
    let targets: Vec<(u32, u64, String)> = matched_normal
        .iter()
        .filter(|p| !p.elevated && p.birth != 0)
        .map(|p| (p.pid, p.birth, p.executable.clone()))
        .collect();
    if targets.is_empty() {
        return QuitResolution::Immediate(format!(
            "Windows won’t let Sable quit {label} because it is running as administrator."
        ));
    }
    QuitResolution::Ready {
        label,
        targets,
        had_elevated,
    }
}

fn format_quit_report(label: &str, report: discovery::QuitReport, had_elevated: bool) -> String {
    if report.matched == 0 {
        return format!("Couldn’t verify any running process for {label}.");
    }
    if report.still_running == 0 && report.denied == 0 && !had_elevated {
        format!("Quit {label}.")
    } else if report.still_running == 0 {
        if report.exited > 0 {
            format!("Quit {label}, except administrator processes Windows protected.")
        } else {
            format!("Windows refused to quit {label}.")
        }
    } else if report.exited > 0 {
        format!(
            "Closed most of {label}, but {} {} still running.",
            report.still_running,
            if report.still_running == 1 {
                "process is"
            } else {
                "processes are"
            }
        )
    } else {
        format!("Couldn’t quit {label}. It is still running.")
    }
}

fn style_patch(
    prefs: &Preferences,
    apps: &[discovery::Application],
    query: &str,
    rule: voice::spoken_settings::AppRule,
) -> Option<(serde_json::Value, String)> {
    use platform_win::preferences::AppWritingStyle;
    use voice::spoken_settings::AppRule;
    let mut stems = apps
        .iter()
        .filter(|a| matches_inventory_app(query, a))
        .map(effective_exe_stem)
        .filter(|s| !s.is_empty());
    let app = stems.next()?;
    if app == "sable" || app.is_empty() || app.len() > 96 || stems.any(|x| x != app) {
        return None;
    }
    let mut styles = prefs.app_writing_styles.clone();
    let mut defaults = prefs.default_style_apps.clone();
    styles.retain(|r| r.app != app);
    defaults.retain(|s| s != &app);
    let label = match rule {
        AppRule::Automatic => "Automatic",
        AppRule::Default => {
            defaults.push(app.clone());
            "the default style"
        }
        AppRule::Style(style) => {
            styles.push(AppWritingStyle {
                app: app.clone(),
                style,
            });
            style.label()
        }
    };
    if styles.len() > 256 || defaults.len() > 256 {
        return None;
    }
    Some((
        serde_json::json!({"app_writing_styles":styles,"default_style_apps":defaults}),
        format!("Writing style for {query} set to {label}."),
    ))
}

impl App {
    pub fn prepare_desktop_command(&mut self, cmd: Command, reply: Sender<DesktopPrep>) {
        self.pending_desktop = None;
        if !self.bar.writable || !hardware::armed() || !self.bar.prefs.desktop_actions {
            let _ = reply.send(DesktopPrep::Immediate(
                "Windows actions are disabled.".into(),
            ));
            return;
        }
        let prep = match cmd {
            Command::Close(ref name) => {
                if voice::desktop::current_window(name) {
                    let Some(w) = self.voice_target.as_ref() else {
                        let _ = reply.send(DesktopPrep::Immediate(
                            "I couldn’t identify one window. Focus it and say “close this window”."
                                .into(),
                        ));
                        return;
                    };
                    let h = HWND(w.hwnd as _);
                    let Some(cur) = insert::WindowIdentity::inspect(h).filter(|c| c.matches(w))
                    else {
                        let _ = reply.send(DesktopPrep::Immediate(
                            "That window is no longer available.".into(),
                        ));
                        return;
                    };
                    if !discovery::window_ok(w.hwnd as usize, w.pid) {
                        let _ = reply.send(DesktopPrep::Immediate(
                            "That window is no longer available.".into(),
                        ));
                        return;
                    }
                    if cur.elevated {
                        let _ = reply.send(DesktopPrep::Immediate(
                            "Windows won’t let Sable close an administrator window.".into(),
                        ));
                        return;
                    }
                    let title = discovery::window_facts(w.hwnd as usize, w.pid)
                        .map(|f| f.title)
                        .unwrap_or_default();
                    let app_name = exe_stem(&cur.process);
                    let preview = if title.trim().is_empty() {
                        app_name.to_owned()
                    } else if !app_name.is_empty() {
                        format!("{app_name} — {title}")
                    } else {
                        title
                    };
                    self.pending_desktop = Some(PendingDesktop::CloseWindow {
                        hwnd: cur.hwnd,
                        pid: cur.pid,
                        birth: cur.birth,
                        process: cur.process,
                    });
                    DesktopPrep::Confirm {
                        summary: "Close one window".into(),
                        preview,
                    }
                } else {
                    let matched_apps: Vec<&discovery::Application> = self
                        .bar
                        .inventory
                        .apps
                        .iter()
                        .filter(|a| matches_inventory_app(name, a))
                        .collect();
                    let mut candidates: Vec<(usize, u32)> = matched_apps
                        .iter()
                        .flat_map(|a| a.windows.iter().copied())
                        .filter(|&(raw, pid)| discovery::window_ok(raw, pid))
                        .collect();
                    candidates.sort_unstable();
                    candidates.dedup();
                    let chosen = if let Some(w) = self.voice_target.as_ref() {
                        if candidates.contains(&(w.hwnd as usize, w.pid)) {
                            Some((w.hwnd as usize, w.pid))
                        } else if candidates.len() == 1 {
                            Some(candidates[0])
                        } else {
                            None
                        }
                    } else if candidates.len() == 1 {
                        Some(candidates[0])
                    } else {
                        None
                    };
                    if let Some((raw, pid)) = chosen {
                        let Some(cur) = insert::WindowIdentity::inspect(HWND(raw as _))
                            .filter(|c| c.pid == pid)
                        else {
                            let _ = reply.send(DesktopPrep::Immediate(
                                "That window is no longer available.".into(),
                            ));
                            return;
                        };
                        if cur.elevated {
                            let _ = reply.send(DesktopPrep::Immediate(
                                "Windows won’t let Sable close an administrator window.".into(),
                            ));
                            return;
                        }
                        let title = discovery::window_facts(raw, pid)
                            .map(|f| f.title)
                            .unwrap_or_default();
                        let app_label = matched_apps
                            .first()
                            .map(|a| a.name.as_str())
                            .unwrap_or(name);
                        let preview = if title.trim().is_empty() {
                            app_label.to_owned()
                        } else {
                            format!("{app_label} — {title}")
                        };
                        self.pending_desktop = Some(PendingDesktop::CloseWindow {
                            hwnd: cur.hwnd,
                            pid: cur.pid,
                            birth: cur.birth,
                            process: cur.process,
                        });
                        DesktopPrep::Confirm {
                            summary: "Close one window".into(),
                            preview,
                        }
                    } else if candidates.len() > 1 {
                        let ids: HashSet<String> =
                            matched_apps.iter().map(|a| launch_identity(a)).collect();
                        if ids.len() <= 1 {
                            let app_label = matched_apps
                                .first()
                                .map(|a| a.name.as_str())
                                .unwrap_or(name);
                            DesktopPrep::Immediate(format!(
                                "Multiple windows are open for {app_label}. Focus one and say “close this window”, or say “quit {app_label}” to exit it completely."
                            ))
                        } else {
                            DesktopPrep::Immediate(
                                "Several apps matched. Focus one window and say “close this window”."
                                    .into(),
                            )
                        }
                    } else {
                        let procs = discovery::user_processes();
                        match resolve_quit_app(
                            &self.bar.inventory.apps,
                            &procs,
                            name,
                            self.voice_target.as_ref(),
                        ) {
                            QuitResolution::Ready { label, .. } => DesktopPrep::Immediate(format!(
                                "{label} has no open window. Say “quit {label}” to exit it completely."
                            )),
                            _ => DesktopPrep::Immediate(format!("No open window matched {name}.")),
                        }
                    }
                }
            }
            Command::Quit(ref name) => {
                let procs = discovery::user_processes();
                match resolve_quit_app(
                    &self.bar.inventory.apps,
                    &procs,
                    name,
                    self.voice_target.as_ref(),
                ) {
                    QuitResolution::Immediate(msg) => DesktopPrep::Immediate(msg),
                    QuitResolution::Ready {
                        label,
                        targets,
                        had_elevated,
                    } => {
                        let count = targets.len();
                        let mut preview = format!(
                            "{label} ({count} {}) — unsaved work may be lost",
                            if count == 1 { "process" } else { "processes" }
                        );
                        if had_elevated {
                            preview.push_str(" (administrator processes will be skipped)");
                        }
                        self.pending_desktop = Some(PendingDesktop::QuitApp {
                            label,
                            targets,
                            had_elevated,
                        });
                        DesktopPrep::Confirm {
                            summary: "Quit app completely".into(),
                            preview,
                        }
                    }
                }
            }
            _ => DesktopPrep::Immediate("No confirmation needed.".into()),
        };
        let _ = reply.send(prep);
    }

    pub fn desktop_command(&mut self, cmd: Command, reply: Sender<String>) {
        use Command::*;
        if !self.bar.writable || !hardware::armed() || !self.bar.prefs.desktop_actions {
            let _ = reply.send("Windows actions are disabled.".into());
            return;
        }
        let result = match cmd {
            Settings(change) => self.spoken_setting(change),
            Notebook => {
                if self.show_settings_tab(Some(10)).is_ok() {
                    "Opened Notes & Alerts.".into()
                } else {
                    "Couldn’t open Notes.".into()
                }
            }
            Note(body) => self.save_entry(body, Some(0), false),
            Reminder(body, when) => self.save_entry(body, notebook::due(&when), false),
            Alarm(when) => self.save_entry(format!("Alarm · {when}"), notebook::due(&when), true),
            Timer(when) => match notebook::duration(&when) {
                Some(ms) if self.notebook.start_timer(String::new(), ms) => {
                    self.ui.dirty = true;
                    "Timer started. Keep Sable running.".into()
                }
                Some(_) => "Couldn’t save the timer.".into(),
                None => {
                    "Use a duration from one second to 24 hours, like “set a timer for 20 minutes”."
                        .into()
                }
            },
            StopTimer => {
                let mut timers = self
                    .notebook
                    .entries
                    .iter()
                    .filter(|n| n.timer_ms > 0 && !n.done)
                    .map(|n| n.id);
                match (timers.next(), timers.next()) {
                    (None, _) => "No timer is running.".into(),
                    (_, Some(_)) => {
                        "Multiple timers are running. Choose one in Notes & Alerts.".into()
                    }
                    (Some(id), _) if self.notebook.stop_timer(id) => {
                        self.ui.dirty = true;
                        "Timer stopped.".into()
                    }
                    _ => "Couldn’t stop the timer.".into(),
                }
            }
            Open(name) => {
                let candidates = open_candidates(&self.bar.inventory.apps, &name);
                match candidates.as_slice() {
                    [app] if app.invoke(false, "") => format!("Opened {}.", app.name),
                    [_, _, ..] => "Several apps matched. Use the full name in Search.".into(),
                    _ => format!("Couldn’t open {name}. Check its name in Search."),
                }
            }
            Quit(_) => {
                let Some(PendingDesktop::QuitApp {
                    label,
                    targets,
                    had_elevated,
                }) = self.pending_desktop.take()
                else {
                    let _ = reply.send("Quit confirmation expired. Try again.".into());
                    return;
                };
                std::thread::spawn(move || {
                    let report = discovery::terminate_verified_processes(&targets);
                    let _ = reply.send(format_quit_report(&label, report, had_elevated));
                });
                return;
            }
            Close(_) => {
                let Some(PendingDesktop::CloseWindow {
                    hwnd,
                    pid,
                    birth,
                    process,
                }) = self.pending_desktop.take()
                else {
                    let _ = reply.send("Close confirmation expired. Try again.".into());
                    return;
                };
                let h = HWND(hwnd as _);
                let ok = discovery::window_ok(hwnd as usize, pid)
                    && insert::WindowIdentity::inspect(h).is_some_and(|cur| {
                        cur.pid == pid
                            && cur.birth == birth
                            && cur.process == process
                            && !cur.elevated
                    });
                if !ok {
                    "That window is no longer available.".into()
                } else if unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() } {
                    "Asked Windows to close the window.".into()
                } else {
                    "Windows refused to close the window.".into()
                }
            }
            Minimize(ref name) => {
                if voice::desktop::current_window(name) {
                    if let Some(w) = self.voice_target.as_ref() {
                        let h = HWND(w.hwnd as _);
                        match insert::WindowIdentity::inspect(h).filter(|c| c.matches(w)) {
                            Some(cur) if cur.elevated => {
                                "Windows won’t let Sable minimize an administrator window.".into()
                            }
                            Some(_) if discovery::window_ok(w.hwnd as usize, w.pid) => {
                                if unsafe { ShowWindowAsync(h, SW_MINIMIZE).as_bool() } {
                                    "Minimized the window.".into()
                                } else {
                                    "Windows couldn’t minimize this window.".into()
                                }
                            }
                            _ => "I couldn’t identify one window. Focus it and say “minimize this window”.".into(),
                        }
                    } else {
                        "I couldn’t identify one window. Focus it and say “minimize this window”."
                            .into()
                    }
                } else {
                    let matched: Vec<&discovery::Application> = self
                        .bar
                        .inventory
                        .apps
                        .iter()
                        .filter(|a| matches_inventory_app(name, a))
                        .collect();
                    let ids: HashSet<String> = matched.iter().map(|a| launch_identity(a)).collect();
                    if ids.len() > 1 {
                        "Several apps matched. Focus one window and say “minimize this window”."
                            .into()
                    } else {
                        let mut windows: Vec<(usize, u32)> = matched
                            .iter()
                            .flat_map(|a| a.windows.iter().copied())
                            .filter(|&(raw, pid)| discovery::window_ok(raw, pid))
                            .collect();
                        windows.sort_unstable();
                        windows.dedup();
                        if windows.is_empty() {
                            format!("No open window matched {name}.")
                        } else {
                            let mut minimized = 0usize;
                            let mut elevated = 0usize;
                            for (raw, pid) in windows {
                                let h = HWND(raw as _);
                                let Some(cur) =
                                    insert::WindowIdentity::inspect(h).filter(|c| c.pid == pid)
                                else {
                                    continue;
                                };
                                if cur.elevated {
                                    elevated += 1;
                                    continue;
                                }
                                if unsafe { ShowWindowAsync(h, SW_MINIMIZE).as_bool() } {
                                    minimized += 1;
                                }
                            }
                            let label = matched.first().map(|a| a.name.as_str()).unwrap_or(name);
                            if minimized > 0 {
                                if minimized == 1 {
                                    format!("Minimized {label}.")
                                } else {
                                    format!("Minimized {minimized} {label} windows.")
                                }
                            } else if elevated > 0 {
                                format!(
                                    "Windows won’t let Sable minimize {label} because it is running as administrator."
                                )
                            } else {
                                format!("Windows couldn’t minimize {label}.")
                            }
                        }
                    }
                }
            }
            Find(ref name, q) => {
                if let Some(h) = window(&self.bar.inventory.apps, name, self.voice_target.as_ref())
                {
                    unsafe {
                        if IsIconic(h).as_bool() {
                            let _ = ShowWindowAsync(h, SW_RESTORE);
                        }
                        let _ = SetForegroundWindow(h);
                    }
                    let raw = h.0 as isize;
                    std::thread::spawn(move || {
                        let _ = reply.send(unsafe { find_in_app(raw, &q) }.into());
                    });
                    return;
                } else {
                    "I couldn’t identify one window. Focus it and say “this window”.".into()
                }
            }
            Volume(name, n, relative) => {
                let hw = hardware::Hardware {
                    sessions: hardware::sessions(),
                    ..Default::default()
                };
                let inv_stems: HashSet<String> = self
                    .bar
                    .inventory
                    .apps
                    .iter()
                    .filter(|a| matches_inventory_app(&name, a))
                    .map(|a| key(&effective_exe_stem(a)))
                    .filter(|s| !s.is_empty())
                    .collect();
                let matched: Vec<&hardware::AudioSession> = hw
                    .sessions
                    .iter()
                    .filter(|s| {
                        matches_app(&name, &s.name, &s.exe)
                            || inv_stems.contains(&key(exe_stem(&s.exe)))
                    })
                    .collect();
                let groups: HashSet<String> = matched
                    .iter()
                    .map(|s| {
                        let stem = key(exe_stem(&s.exe));
                        if stem.is_empty() {
                            format!("pid:{}", s.pid)
                        } else {
                            stem
                        }
                    })
                    .collect();
                if matched.is_empty() {
                    format!("Start playing audio in {name} and try again.")
                } else if groups.len() > 1 {
                    format!("Several audio apps matched {name}. Say the full app name.")
                } else {
                    let label = matched[0].name.as_str();
                    let mut applied = 0usize;
                    let mut levels = Vec::with_capacity(matched.len());
                    for s in &matched {
                        let level =
                            (if relative { s.volume as i32 + n } else { n }).clamp(0, 100) as u32;
                        if hardware::apply(&hardware::Action::AppVolume { pid: s.pid, level }, &hw)
                        {
                            applied += 1;
                            levels.push(level);
                        }
                    }
                    if applied == matched.len() {
                        if let Some(&first) = levels.first() {
                            if levels.iter().all(|&l| l == first) {
                                format!("{label} volume is now {first}%.")
                            } else {
                                format!("Adjusted {label} volume.")
                            }
                        } else {
                            format!("Adjusted {label} volume.")
                        }
                    } else if applied > 0 {
                        format!("Adjusted {label} volume, though another app’s audio changed.")
                    } else {
                        "The app’s audio changed. Try again.".into()
                    }
                }
            }
            Photo(_) | Playlist(_) => {
                std::thread::spawn(move || {
                    let _ = reply.send(
                        media_files(cmd)
                            .unwrap_or_else(|| "Couldn’t access the local media folder.".into()),
                    );
                });
                return;
            }
        };
        let _ = reply.send(result);
    }
    fn spoken_setting(&mut self, change: voice::spoken_settings::Change) -> String {
        use voice::spoken_settings::Change::*;
        let current = serde_json::to_value(&self.bar.prefs).unwrap();
        let check = |value: &serde_json::Value, patch: &serde_json::Value| {
            patch
                .as_object()
                .is_some_and(|changes| changes.iter().all(|(k, v)| value.get(k) == Some(v)))
        };
        let (patch, summary, undo) = match change {
            Show(tab) => {
                return if self.show_settings_tab(Some(tab)).is_ok() {
                    "Opened Sable settings."
                } else {
                    "Couldn’t open Settings."
                }
                .into()
            }
            Explain(s) => return s,
            Undo => match &self.undo_setting {
                Some((prior, applied)) if check(&current, applied) => (
                    prior.clone(),
                    "Restored your previous setting.".to_owned(),
                    true,
                ),
                _ => return "There’s no unchanged voice adjustment to undo.".into(),
            },
            AppStyle(query, rule) => {
                let Some((patch, summary)) =
                    style_patch(&self.bar.prefs, &self.bar.inventory.apps, &query, rule)
                else {
                    return "I couldn't match one installed app. Use Styles by app in Voice settings.".into();
                };
                (patch, summary, false)
            }
            Apply(patch, summary) => (patch, summary, false),
        };
        if check(&current, &patch) {
            return format!("Already set. {summary}");
        }
        let Some(changes) = patch.as_object() else {
            return "Unknown setting.".into();
        };
        let prior = serde_json::Value::Object(
            changes
                .keys()
                .map(|k| (k.clone(), current[k].clone()))
                .collect(),
        );
        self.ui.dirty = true;
        if self.patch_settings(patch.clone()).is_err()
            || !check(&serde_json::to_value(&self.bar.prefs).unwrap(), &patch)
        {
            return "Sable couldn’t apply that setting.".into();
        }
        self.undo_setting = (!undo).then_some((prior, patch.clone()));
        if !storage::data_dir()
            .and_then(|dir| storage::read(&dir.join("state.json")).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .and_then(|saved| Preferences::read(&saved).ok())
            .and_then(|saved| serde_json::to_value(saved).ok())
            .is_some_and(|v| check(&v, &patch))
        {
            return "Applied for now. Couldn’t verify the saved setting.".into();
        }
        summary
    }
    fn save_entry(&mut self, body: String, due: Option<u64>, alarm: bool) -> String {
        let Some(due) = due else {
            return "Specify a time like “in 15 minutes” or “at 7:30 PM”.".into();
        };
        if !self.notebook.edit(0, body, due, alarm, false) {
            return "Couldn’t save that entry.".into();
        }
        self.ui.dirty = true;
        if alarm {
            "Alarm set. Keep Sable running."
        } else if due != 0 {
            "Reminder saved. Keep Sable running."
        } else {
            "Saved in Notes & Alerts."
        }
        .into()
    }
}

// Only fill an explicitly identified Find field. Never type into an arbitrary
// application when Ctrl+F was intercepted or the foreground changed.
unsafe fn find_in_app(raw: isize, query: &str) -> &'static str {
    let h = HWND(raw as _);
    let fallback = "I couldn’t verify a Find box. No search text was sent.";
    if query.len() > 400
        || query.contains(char::is_control)
        || CoInitializeEx(None, COINIT_MULTITHREADED).is_err()
    {
        return fallback;
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let _apt = Apartment;
    let Ok(a): Result<IUIAutomation> = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    else {
        return fallback;
    };
    // The box has the keyboard already, or nothing is written into it. With
    // this on, as it is by default, writing could move the focus.
    if let Ok(a) = windows::core::Interface::cast::<IUIAutomation2>(&a) {
        let _ = a.SetAutoSetFocus(false);
    }
    if GetForegroundWindow() != h
        || [VK_MENU, VK_SHIFT, VK_CONTROL, VK_LWIN, VK_RWIN]
            .iter()
            .any(|k| GetAsyncKeyState(k.0 as i32) < 0)
    {
        return fallback;
    }
    let inputs = [
        (VK_CONTROL, false),
        (VK_F, false),
        (VK_F, true),
        (VK_CONTROL, true),
    ]
    .map(|(vk, up)| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                ..Default::default()
            },
        },
    });
    if SendInput(&inputs, size_of::<INPUT>() as i32) != 4 {
        return fallback;
    }
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(45));
        if GetForegroundWindow() != h {
            return fallback;
        }
        let Ok(f) = a.GetFocusedElement() else {
            continue;
        };
        let name = f
            .CurrentName()
            .map(|n| n.to_string().to_lowercase())
            .unwrap_or_default();
        if f.CurrentControlType() != Ok(UIA_EditControlTypeId)
            || !f.CurrentIsPassword().is_ok_and(|v| !v.as_bool())
            || !(name.starts_with("find") || name.starts_with("search"))
        {
            continue;
        }
        let Ok(pattern) = f.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        else {
            continue;
        };
        if GetForegroundWindow() == h
            && f.CurrentHasKeyboardFocus().is_ok_and(|v| v.as_bool())
            && pattern.SetValue(&windows::core::BSTR::from(query)).is_ok()
        {
            return "Filled the app’s Find box.";
        }
    }
    fallback
}
fn media_matches(words: &[String], name: &str, tags: impl FnOnce() -> String) -> bool {
    let normalize = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let name = normalize(name);
    let tags = std::cell::LazyCell::new(|| normalize(&tags()));
    words
        .iter()
        .all(|word| name.contains(word) || tags.contains(word))
}
#[test]
fn media_uses_both_path_and_metadata_without_opening_known_matches() {
    assert!(media_matches(
        &["london".into()],
        "London/01.png",
        || panic!()
    ));
    assert!(media_matches(
        &["night".into(), "jazz".into()],
        "night.flac",
        || "Smooth Jazz".to_string()
    ));
    assert!(!media_matches(
        &["night".into(), "jazz".into()],
        "night.flac",
        String::new
    ));
}

fn media_files(cmd: Command) -> Option<String> {
    use std::os::windows::fs::MetadataExt;
    let pictures = matches!(cmd, Command::Photo(_));
    let q = match cmd {
        Command::Photo(q) | Command::Playlist(q) => q,
        _ => return None,
    };
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let _com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .is_ok()
        .then(|| Com);
    let root = discovery::media_folder(pictures)?;
    let started = std::time::Instant::now();
    let mut inspected = 0;
    if !files::allowed(&root) || root.symlink_metadata().ok()?.file_attributes() & 0x400 != 0 {
        return None;
    }
    let words = q
        .split_whitespace()
        .map(|s| {
            s.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|k| !k.is_empty() && !matches!(k.as_str(), "by" | "songs" | "music" | "photos"))
        .collect::<Vec<_>>();
    if words.is_empty() {
        return Some("Give a filename, folder, or artist to look for.".into());
    }
    let mut dirs = vec![root.clone()];
    let mut matches = vec![];
    let mut seen = 0;
    'scan: while let Some(dir) = dirs.pop() {
        let Ok(list) = dir.read_dir() else { continue };
        for file in list.flatten() {
            seen += 1;
            if started.elapsed() > Duration::from_secs(14) {
                return Some(
                    "The library took too long to search. Try searching a smaller folder.".into(),
                );
            }
            if seen > 25000 || matches.len() >= 500 {
                break 'scan;
            }
            let Ok(meta) = file.metadata() else { continue };
            // Skip reparse points, offline files and recall-on-access placeholders.
            if meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
                continue;
            }
            let path = file.path();
            if meta.is_dir() {
                dirs.push(path);
                continue;
            }
            let ext = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if if pictures {
                !matches!(ext.as_str(), "jpg" | "jpeg" | "heic" | "png" | "webp")
            } else {
                !matches!(ext.as_str(), "mp3" | "flac" | "wav" | "m4a" | "ogg" | "aac")
            } {
                continue;
            }
            let text = path.strip_prefix(&root).ok()?.to_string_lossy();
            if media_matches(&words, &text, || {
                if _com.is_none() || inspected >= 600 || started.elapsed() > Duration::from_secs(4)
                {
                    return String::new();
                }
                inspected += 1;
                discovery::media_tags(&path, pictures)
            }) {
                matches.push(path)
            }
        }
    }
    matches.sort();
    let Some(first) = matches.first() else {
        return Some(format!(
            "I didn’t find {q} in the filenames, folders or tags I checked in {}.",
            if pictures { "Pictures" } else { "Music" }
        ));
    };
    let (target, report) = if pictures {
        let photos = if matches.len() == 1 {
            "photo"
        } else {
            "photos"
        };
        (
            first.clone(),
            format!(
                "{} matching {photos}. Showing {} in its folder.",
                matches.len(),
                first.file_name()?.to_string_lossy()
            ),
        )
    } else {
        use std::io::Write;
        let playlist = root.join(format!("Sable-{}.m3u8", artifacts::now_ms()));
        let mut file = std::fs::File::create_new(&playlist).ok()?;
        writeln!(file, "#EXTM3U").ok()?;
        for path in &matches {
            writeln!(file, "{}", path.display()).ok()?;
        }
        (
            playlist,
            format!(
                "Created a playlist with {} local tracks in Music.",
                matches.len()
            ),
        )
    };
    let item = discovery::Application {
        target: target.to_string_lossy().into_owned(),
        ..Default::default()
    };
    Some(if item.reveal() {
        report
    } else {
        format!("Look for it here: {}", target.display())
    })
}
#[test]
fn spoken_app_style_respects_unique_executables_and_default() {
    let prefs = Preferences::default();
    use voice::spoken_settings::{parse, Change};
    let app = |exe: &str| discovery::Application {
        name: "Slack".into(),
        executable: exe.into(),
        ..Default::default()
    };
    let Some(Change::AppStyle(query, rule)) =
        parse("Set the writing style for Slack to formal.", &prefs)
    else {
        panic!()
    };
    assert!(style_patch(
        &prefs,
        &[app("slack.exe"), app("slackbeta.exe")],
        &query,
        rule.clone()
    )
    .is_none());
    let (patch, _) = style_patch(&prefs, &[app("Slack.exe")], &query, rule).unwrap();
    assert_eq!(patch["app_writing_styles"][0]["app"], "slack");
    assert_eq!(patch["app_writing_styles"][0]["style"], "Formal");
}
#[test]
fn names_are_exact() {
    assert!(matches_app(
        "VS Code",
        "Visual Studio Code",
        r"C:\Apps\Code.exe"
    ));
    assert!(!matches_app("Code", "Decoder", "decode.exe"));
    assert!(!matches_app("..", "Decoder", "decode.exe"));
}

#[test]
fn squirrel_open_dedup_and_style_resolution() {
    let prefs = Preferences::default();
    let discord = |id: &str, windows: Vec<(usize, u32)>| discovery::Application {
        id: id.into(),
        name: "Discord".into(),
        target: r"C:\Users\me\AppData\Local\Discord\Update.exe".into(),
        executable: r"c:\users\me\appdata\local\discord\update.exe".into(),
        args: "--processStart Discord.exe".into(),
        source: "Start Menu",
        windows,
        ..Default::default()
    };
    let apps = [
        discord("a", vec![]),
        discord("b", vec![(10, 20)]),
        // Running Squirrel process adopted directly from `app-1.0.9182\Discord.exe`
        // must deduplicate with the Start Menu `Update.exe` shortcut.
        discovery::Application {
            id: "running-discord".into(),
            name: "Discord".into(),
            target: r"C:\Users\me\AppData\Local\Discord\app-1.0.9182\Discord.exe".into(),
            executable: r"c:\users\me\appdata\local\discord\app-1.0.9182\discord.exe".into(),
            source: "Running",
            windows: vec![(11, 21)],
            ..Default::default()
        },
    ];
    // Duplicate Squirrel Start Menu shortcuts + adopted running binary deduplicate cleanly.
    let found = open_candidates(&apps, "Discord");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "b");
    assert_eq!(launch_identity(&apps[0]), launch_identity(&apps[2]));
    // Known app keys expose "discord", never "update".
    let keys = known_app_keys(&apps);
    assert!(keys.contains("discord"));
    assert!(!keys.contains("update"));
    // Writing style resolves the real Discord executable, not Update.exe.
    let (patch, _) = style_patch(
        &prefs,
        &apps,
        "Discord",
        voice::spoken_settings::AppRule::Style(CleanupStyle::Concise),
    )
    .unwrap();
    assert_eq!(patch["app_writing_styles"][0]["app"], "discord");
}

#[test]
fn quit_resolution_handles_multiprocess_tray_protected_elevated_and_ambiguous() {
    let proc = |pid: u32, name: &str, exe: &str, elevated: bool| discovery::RunningProcess {
        pid,
        birth: if elevated { 0 } else { 1000 + pid as u64 },
        executable: exe.into(),
        aumid: String::new(),
        name: name.into(),
        elevated,
    };
    let discord_app = discovery::Application {
        name: "Discord".into(),
        target: r"C:\Users\me\AppData\Local\Discord\Update.exe".into(),
        executable: r"c:\users\me\appdata\local\discord\update.exe".into(),
        args: "--processStart Discord.exe".into(),
        source: "Start Menu",
        ..Default::default()
    };
    let procs = vec![
        proc(
            10,
            "Discord",
            r"C:\Users\me\AppData\Local\Discord\app-1.0\Discord.exe",
            false,
        ),
        proc(
            11,
            "Discord",
            r"C:\Users\me\AppData\Local\Discord\app-1.0\Discord.exe",
            false,
        ),
        proc(20, "Windows Explorer", r"C:\Windows\explorer.exe", false),
        proc(30, "AdminTool", "AdminTool.exe", true),
        proc(40, "MixApp", r"C:\Apps\MixApp.exe", false),
        proc(41, "MixApp", "MixApp.exe", true),
        proc(50, "Launcher", r"C:\Apps\Alpha.exe", false),
        proc(51, "Launcher", r"C:\Apps\Beta.exe", false),
    ];
    // Multi-process tray app with zero windows resolves all verified PIDs.
    match resolve_quit_app(std::slice::from_ref(&discord_app), &procs, "Discord", None) {
        QuitResolution::Ready {
            label,
            targets,
            had_elevated,
        } => {
            assert_eq!(label, "Discord");
            assert_eq!(targets.len(), 2);
            assert!(!had_elevated);
        }
        other => panic!("unexpected {other:?}"),
    }
    // Protected system processes and Sable itself are refused immediately.
    for protected in ["explorer", "File Explorer", "Sable"] {
        match resolve_quit_app(&[], &procs, protected, None) {
            QuitResolution::Immediate(msg) => {
                assert!(msg.contains("protected"), "{protected}: {msg}")
            }
            other => panic!("unexpected for {protected}: {other:?}"),
        }
    }
    // Elevated-only app returns a clear administrator message.
    match resolve_quit_app(&[], &procs, "AdminTool", None) {
        QuitResolution::Immediate(msg) => assert!(msg.contains("administrator"), "{msg}"),
        other => panic!("unexpected {other:?}"),
    }
    // Mixed elevated + normal app targets normal PIDs and marks had_elevated.
    match resolve_quit_app(&[], &procs, "MixApp", None) {
        QuitResolution::Ready {
            targets,
            had_elevated,
            ..
        } => {
            assert_eq!(targets.len(), 1);
            assert!(had_elevated);
        }
        other => panic!("unexpected {other:?}"),
    }
    // Ambiguous apps sharing a display name refuse to guess.
    match resolve_quit_app(&[], &procs, "Launcher", None) {
        QuitResolution::Immediate(msg) => assert!(msg.contains("Several apps"), "{msg}"),
        other => panic!("unexpected {other:?}"),
    }
    // Installed but not running app says it isn't running.
    match resolve_quit_app(&[discord_app], &[], "Discord", None) {
        QuitResolution::Immediate(msg) => assert_eq!(msg, "Discord isn’t running."),
        other => panic!("unexpected {other:?}"),
    }
    // Current window resolves all processes sharing that executable.
    let focused = insert::WindowIdentity {
        hwnd: 99,
        pid: 10,
        birth: 1010,
        process: r"C:\Users\me\AppData\Local\Discord\app-1.0\Discord.exe".into(),
        elevated: false,
        focus_target: None,
    };
    match resolve_quit_app(&[], &procs, "this app", Some(&focused)) {
        QuitResolution::Ready { targets, .. } => assert_eq!(targets.len(), 2),
        other => panic!("unexpected {other:?}"),
    }
    // Recycled PID (different birth) must NOT target the replacement process.
    let stale_focus = insert::WindowIdentity {
        hwnd: 99,
        pid: 10,
        birth: 999999,
        process: r"C:\Users\me\AppData\Local\Discord\app-1.0\Discord.exe".into(),
        elevated: false,
        focus_target: None,
    };
    match resolve_quit_app(&[], &procs, "this app", Some(&stale_focus)) {
        QuitResolution::Immediate(msg) => assert!(msg.contains("no longer running"), "{msg}"),
        other => panic!("unexpected {other:?}"),
    }
    // Two unrelated apps sharing the same exe stem in different folders are ambiguous.
    let dup_stem_procs = vec![
        proc(60, "Launcher", r"C:\AppA\launcher.exe", false),
        proc(61, "Launcher", r"C:\AppB\launcher.exe", false),
    ];
    match resolve_quit_app(&[], &dup_stem_procs, "launcher", None) {
        QuitResolution::Immediate(msg) => assert!(msg.contains("Several apps"), "{msg}"),
        other => panic!("unexpected {other:?}"),
    }
    // A shortcut with arguments (e.g. `python.exe tool.py`) must not match unrelated `python.exe` processes.
    let script_app = discovery::Application {
        name: "MyTool".into(),
        target: r"C:\Python\python.exe".into(),
        executable: r"c:\python\python.exe".into(),
        args: "tool.py".into(),
        source: "Start Menu",
        ..Default::default()
    };
    let py_procs = vec![proc(70, "Python", r"C:\Python\python.exe", false)];
    match resolve_quit_app(std::slice::from_ref(&script_app), &py_procs, "MyTool", None) {
        QuitResolution::Immediate(msg) => assert_eq!(msg, "MyTool isn’t running."),
        other => panic!("unexpected {other:?}"),
    }
    // Zero-matched report never falsely reports success.
    assert!(
        format_quit_report("Discord", discovery::QuitReport::default(), false)
            .contains("Couldn’t verify")
    );
    // Quit reports summarize outcomes accurately.
    assert_eq!(
        format_quit_report(
            "Discord",
            discovery::QuitReport {
                matched: 2,
                exited: 2,
                denied: 0,
                still_running: 0,
            },
            false,
        ),
        "Quit Discord."
    );
    assert!(format_quit_report(
        "MixApp",
        discovery::QuitReport {
            matched: 1,
            exited: 1,
            denied: 0,
            still_running: 0,
        },
        true,
    )
    .contains("administrator"));
}
