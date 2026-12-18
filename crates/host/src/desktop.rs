//! Execute bounded, literal Ask commands against local Windows inventory.
use super::*;
use std::{path::Path, sync::mpsc::Sender};
use voice::desktop::Command;
use windows::Win32::UI::Accessibility::*;

use voice::desktop::app_key as key;
fn matches_app(query: &str, name: &str, exe: &str) -> bool {
    let q = key(query);
    !q.is_empty()
        && (q == key(name)
            || Path::new(exe)
                .file_stem()
                .is_some_and(|f| key(&f.to_string_lossy()) == q))
}
fn window(
    apps: &[discovery::Application],
    name: &str,
    target: Option<&insert::WindowIdentity>,
) -> Option<HWND> {
    let current = voice::desktop::current_window(name);
    let mut candidates = apps
        .iter()
        .filter(|a| current || matches_app(name, &a.name, &a.executable))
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
    if current || candidates.len() != 1 {
        return None;
    }
    Some(HWND(candidates[0].0 as _))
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
        .filter(|a| matches_app(query, &a.name, &a.executable))
        .filter_map(|a| {
            let path = Path::new(&a.executable);
            if !path.extension()?.eq_ignore_ascii_case("exe") {
                return None;
            }
            Some(path.file_stem()?.to_str()?.to_lowercase())
        });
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
    pub fn desktop_command(&mut self, cmd: Command, reply: Sender<String>) {
        use Command::*;
        if !self.bar.writable || !hardware::armed() || !self.bar.prefs.desktop_actions {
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
                let mut apps = self.bar.inventory.apps.iter().filter(|a| {
                    (a.source == "MSIX" || (a.can_elevate() && a.args.trim().is_empty()))
                        && matches_app(&name, &a.name, &a.executable)
                });
                match (apps.next(), apps.next()) {
                    (Some(app), None) if app.invoke(false, "") => format!("Opened {}.", app.name),
                    (Some(_), Some(_)) => {
                        "Several apps matched. Use the full name in Search.".into()
                    }
                    _ => format!("Couldn’t open {name}. Check its name in Search."),
                }
            }
            Close(ref name) | Minimize(ref name) | Find(ref name, _) => {
                if let Some(h) = window(&self.bar.inventory.apps, name, self.voice_target.as_ref())
                {
                    unsafe {
                        match cmd {
                            Close(_) => {
                                if PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() {
                                    "Asked Windows to close the window."
                                } else {
                                    "Windows refused to close the window."
                                }
                            }
                            Minimize(_) => {
                                if ShowWindowAsync(h, SW_MINIMIZE).as_bool() {
                                    "Minimized the window."
                                } else {
                                    "Windows couldn’t minimize this window."
                                }
                            }
                            Find(_, q) => {
                                if IsIconic(h).as_bool() {
                                    let _ = ShowWindowAsync(h, SW_RESTORE);
                                }
                                let _ = SetForegroundWindow(h);
                                let raw = h.0 as isize;
                                std::thread::spawn(move || {
                                    let _ = reply.send(find_in_app(raw, &q).into());
                                });
                                return;
                            }
                            _ => unreachable!(),
                        }
                    }
                    .into()
                } else {
                    "I couldn’t identify one window. Focus it and say “this window”.".into()
                }
            }
            Volume(name, n, relative) => {
                let hw = hardware::Hardware {
                    sessions: hardware::sessions(),
                    ..Default::default()
                };
                let mut matches = hw
                    .sessions
                    .iter()
                    .filter(|s| matches_app(&name, &s.name, &s.exe));
                if let Some(s) = matches
                    .next()
                    .filter(|s| matches.all(|other| other.exe == s.exe))
                {
                    let level =
                        (if relative { s.volume as i32 + n } else { n }).clamp(0, 100) as u32;
                    let ok = hw
                        .sessions
                        .iter()
                        .filter(|other| {
                            other.exe == s.exe && (other.pid == s.pid || !s.exe.is_empty())
                        })
                        .all(|s| {
                            hardware::apply(&hardware::Action::AppVolume { pid: s.pid, level }, &hw)
                        });
                    if ok {
                        format!("{} volume is now {level}%.", s.name)
                    } else {
                        "The audio session changed. Try again.".into()
                    }
                } else {
                    format!("Start playing audio in {name} and try again.")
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
            .and_then(|dir| std::fs::read(dir.join("state.json")).ok())
            .and_then(|bytes| serde_json::from_slice::<Preferences>(&bytes).ok())
            .and_then(|saved| serde_json::to_value(saved).ok())
            .is_some_and(|v| check(&v, &patch))
        {
            return "Applied for this session. Couldn’t verify the saved setting.".into();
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
                    "The library took too long to search. Try a smaller folder in Explorer.".into(),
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
        (
            first.clone(),
            format!(
                "{} matching photos. Selected {} in Explorer.",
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
        format!("Check {} in Explorer.", target.display())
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
