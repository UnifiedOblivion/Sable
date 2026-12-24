//! How Ask ends an app, looks for something in one and keeps what the person
//! asked to have kept: the parts of `acts` that existed before it.
use super::*;
use crate::acts::{already, not};
use discovery::{Application, Ending, ProcessKey};
use std::{collections::HashSet, path::Path};
use voice::{
    acts::{Act, Offer, Outcome, Stop},
    apps::{
        effective_exe_stem, exe_stem, labels, matches_app, matches_inventory_app, named, norm_path,
        squirrel_identity,
    },
    desktop::app_key as key,
};
use windows::Win32::UI::Accessibility::*;

/// The app the person is asked about before it is ended by force. What was
/// shown to them is what is ended.
pub struct Forced {
    label: String,
    targets: Vec<ProcessKey>,
    had_elevated: bool,
}
/// The windows of the app of that name, or how many such apps have some.
fn app_windows(apps: &[Application], name: &str) -> std::result::Result<Vec<(usize, u32)>, usize> {
    let mut all: Vec<Vec<(usize, u32)>> = named(apps, name)
        .iter()
        .map(|app| {
            let mut windows: Vec<_> = app
                .iter()
                .flat_map(|a| a.windows.iter().copied())
                .filter(|&(raw, pid)| discovery::window_ok(raw, pid))
                .collect();
            windows.sort_unstable();
            windows.dedup();
            windows
        })
        .filter(|windows| !windows.is_empty())
        .collect();
    match all.len() {
        0 | 1 => Ok(all.pop().unwrap_or_default()),
        n => Err(n),
    }
}

#[derive(Debug, PartialEq)]
enum QuitResolution {
    Ready {
        label: String,
        targets: Vec<ProcessKey>,
        had_elevated: bool,
    },
    /// There is nothing to end, or not without a word more.
    Immediate(Outcome),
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
    let no = |says: &str| QuitResolution::Immediate(not(says));
    let protected_msg = "Sable can’t quit protected Windows system processes or itself";
    if voice::desktop::current_window(name) {
        let Some(t) = target else {
            return no("I couldn’t identify the active app. Focus it and try again");
        };
        if discovery::is_protected_process(&t.process) {
            return no(protected_msg);
        }
        if t.elevated {
            return no("Windows won’t let Sable quit an app running as administrator");
        }
        // Require the exact captured `(pid, birth)` process to still be alive so
        // a recycled PID or an app that already exited during transcription is
        // never confused with another process.
        let gone = || QuitResolution::Immediate(already("That app is no longer running"));
        let Some(anchor) = procs.iter().find(|p| p.pid == t.pid && p.birth == t.birth) else {
            return gone();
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
            return gone();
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
            return no(&format!(
                "Windows won’t let Sable quit {label} because it’s running as administrator"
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
        return no("Say which app you want to quit");
    }
    if matches!(q.as_str(), "sable" | "explorer") {
        return no(protected_msg);
    }
    // A name that was given to one of several apps leads to that one alone.
    let mut just_one = false;
    let inv_matches: Vec<&discovery::Application> = match voice::apps::one(apps, name) {
        Ok(Some(app)) if key(&app[0].name) != q => {
            just_one = true;
            app
        }
        _ => apps
            .iter()
            .filter(|a| matches_inventory_app(name, a))
            .collect(),
    };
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
            return no(protected_msg);
        }
        return match inv_matches.first() {
            Some(app) => QuitResolution::Immediate(already(&format!("{} isn’t running", app.name))),
            None => no(&format!("I found no app named {name} on this PC")),
        };
    }

    if distinct_process_groups(&matched_normal) > 1 {
        let answers = labels(&named(apps, name));
        return if answers.len() > 1 && !just_one {
            QuitResolution::Immediate(Outcome::Which {
                asks: format!("Which {name}?"),
                answers,
            })
        } else {
            no(&format!(
                "More than one app matched “{name}”. Say the full name"
            ))
        };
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
        return no(&format!(
            "Windows won’t let Sable quit {label} because it’s running as administrator"
        ));
    }
    QuitResolution::Ready {
        label,
        targets,
        had_elevated,
    }
}

fn done(says: String) -> Outcome {
    Outcome::Done { says, undo: None }
}
/// What a forced end came to, from the processes that were looked at again.
fn say_forced(label: &str, report: discovery::QuitReport, had_elevated: bool) -> Outcome {
    let discovery::QuitReport {
        exited,
        still_running,
        denied,
        ..
    } = report;
    if report.matched == 0 {
        already(&format!("{label} isn’t running any more"))
    } else if still_running + denied == 0 && !had_elevated {
        done(format!("{label} is closed"))
    } else if exited == 0 {
        not(&format!("Windows refused to quit {label}"))
    } else if still_running == 0 {
        done(format!(
            "{label} is closed, except administrator processes protected by Windows"
        ))
    } else {
        Outcome::Unseen {
            says: format!("Most of {label} is closed. {still_running} of its processes still run"),
        }
    }
}
/// How asking an app to end came out. Only one that is gone is told as done.
fn say_ending(label: &str, ending: Ending, had_elevated: bool) -> Outcome {
    let unseen = |says: String| Outcome::Unseen { says };
    let force = |says: String| Outcome::Not {
        says,
        offer: Some(Offer {
            label: "Force quit".into(),
            act: Box::new(Act::Quit {
                app: Some(label.to_owned()),
                force: true,
            }),
        }),
    };
    match ending {
        Ending::Gone if had_elevated => done(format!(
            "{label} is closed, except administrator processes protected by Windows"
        )),
        Ending::Gone => done(format!("{label} is closed")),
        // What it asks nobody can tell from outside. It need not be to save.
        Ending::Asks(Some(_)) => not(&format!(
            "{label} is asking you something, so I left it open"
        )),
        Ending::Asks(None) => not(&format!(
            "{label} says it can’t quit right now, so I left it running"
        )),
        Ending::Stays(_) => not(&format!("{label} is still open. It may be waiting for you")),
        Ending::Silent => force(format!("{label} isn’t responding")),
        Ending::Unasked => force(format!("{label} has no window to close")),
        Ending::Runs => unseen(format!("Asked {label} to quit. It’s still running")),
        Ending::Behind => unseen(format!(
            "Closed {label}’s windows, but part of it still runs. It may be finishing work"
        )),
        Ending::Hid => unseen(format!("{label} is hidden, not closed. It’s still running")),
        Ending::Denied => not(&format!("Windows refused to quit {label}")),
        Ending::Stopped => Outcome::Stopped,
        Ending::Unarmed => not(crate::acts::OFF),
    }
}
/// The window that waits for the person comes to the front.
fn bring_forward(ending: Ending) {
    if let Ending::Asks(Some((raw, pid))) | Ending::Stays((raw, pid)) = ending {
        discovery::focus_window(raw, pid);
    }
}
/// Look once more a few seconds after an app has ended. Some start again by
/// themselves. The answer has been given by then and waits for nothing.
pub fn came_back((label, ended): &Ended) -> Option<String> {
    std::thread::sleep(Duration::from_secs(3));
    runs_again(ended, &discovery::user_processes())
        .then(|| format!("{label} started again on its own"))
}
fn runs_again(ended: &[ProcessKey], now: &[discovery::RunningProcess]) -> bool {
    // While something of it still runs, a new process may be its own doing.
    let ran = |p: &discovery::RunningProcess| ended.iter().any(|t| (t.0, t.1) == (p.pid, p.birth));
    let same = |p: &discovery::RunningProcess| {
        let squirrel = squirrel_identity("", "", &p.executable);
        ended.iter().any(|t| {
            norm_path(&t.2) == norm_path(&p.executable)
                || squirrel.is_some() && squirrel_identity("", "", &t.2) == squirrel
        })
    };
    !now.iter().any(ran) && now.iter().any(|p| p.birth != 0 && same(p))
}
/// Closing and quitting happen on a thread of their own: they read every
/// process and wait for the app. This is what they need to know.
pub struct Leaving<'a> {
    pub apps: &'a [Application],
    /// The app as it was said, or "this app".
    pub name: &'a str,
    /// The window in front as Ask began.
    pub front: Option<insert::WindowIdentity>,
    pub stop: &'a Stop,
}
/// What an app is called, and its processes that have ended. It may start
/// again by itself, and it can be opened again.
pub type Ended = (String, Vec<ProcessKey>);
type Left = (Outcome, Option<Ended>);
/// A window with its process, and the name of its app.
type ToClose = ((usize, u32), String);
impl Leaving<'_> {
    fn resolve(&self) -> QuitResolution {
        let running = discovery::user_processes();
        resolve_quit_app(self.apps, &running, self.name, self.front.as_ref())
    }
    pub fn quit(&self) -> Left {
        match self.resolve() {
            QuitResolution::Immediate(said) => (said, None),
            QuitResolution::Ready {
                label,
                targets,
                had_elevated,
            } => self.end(label, targets, had_elevated),
        }
    }
    fn end(&self, label: String, targets: Vec<ProcessKey>, had_elevated: bool) -> Left {
        // Windows holds the window of a Store app in a process of its own.
        let framed: Vec<_> = app_windows(self.apps, self.name)
            .unwrap_or_default()
            .into_iter()
            .filter(|w| !targets.iter().any(|t| t.0 == w.1) && discovery::framed_window(*w))
            .collect();
        let ending = discovery::quit_app(&targets, &framed, self.stop.flag());
        bring_forward(ending);
        let said = say_ending(&label, ending, had_elevated);
        (said, (ending == Ending::Gone).then_some((label, targets)))
    }
    /// What the person is asked before an app is ended by force. What they
    /// see is what is ended after their yes, and nothing that starts since.
    pub fn force(&self) -> std::result::Result<(String, Forced), Outcome> {
        match self.resolve() {
            QuitResolution::Immediate(said) => Err(said),
            QuitResolution::Ready {
                label,
                targets,
                had_elevated,
            } => {
                let asks = format!("Force quit {label}? Unsaved work in it is lost");
                let forced = Forced {
                    label,
                    targets,
                    had_elevated,
                };
                Ok((asks, forced))
            }
        }
    }
    /// "Close Discord", or the one window in front.
    pub fn close(&self) -> Left {
        let only = voice::desktop::current_window(self.name);
        match self.window_to_close() {
            Err(why) => (why, None),
            Ok(Some((window, label))) if only => self.close_window(window, &label),
            Ok(Some((window, label))) => self.close_app(window, label),
            // In the tray, or not running at all.
            Ok(None) => self.quit(),
        }
    }
    /// "Close this window", and nothing beyond it.
    fn close_window(&self, window: (usize, u32), label: &str) -> Left {
        let ending = discovery::close_and_look(window, self.stop.flag());
        bring_forward(ending);
        let said = match ending {
            Ending::Gone | Ending::Hid => done("The window is closed".into()),
            _ => say_ending(label, ending, false),
        };
        (said, None)
    }
    /// An app that then only sits in the tray goes too.
    fn close_app(&self, window: (usize, u32), label: String) -> Left {
        let mut ended = vec![];
        let closing = discovery::close_app(
            window,
            || {
                if let QuitResolution::Ready { targets, .. } = self.resolve() {
                    ended = targets
                }
                ended.clone()
            },
            self.stop.flag(),
        );
        match closing {
            discovery::Closing::App => {
                let said = done(format!("{label} is closed"));
                (said, Some((label, ended)))
            }
            discovery::Closing::Window => (done(format!("Closed one {label} window")), None),
            discovery::Closing::Left(ending) => {
                bring_forward(ending);
                (say_ending(&label, ending, false), None)
            }
        }
    }
    /// The window "close" means and what its app is called. Nothing where the
    /// app has none open, or why it can't be told.
    fn window_to_close(&self) -> std::result::Result<Option<ToClose>, Outcome> {
        let gone = || not("That window is no longer available");
        let (window, label) = if voice::desktop::current_window(self.name) {
            let w = self.front.as_ref().ok_or_else(|| {
                not("I couldn’t identify one window. Focus it and say “close this window”")
            })?;
            let same =
                insert::WindowIdentity::inspect(HWND(w.hwnd as _)).is_some_and(|c| c.matches(w));
            if !same {
                return Err(gone());
            }
            ((w.hwnd as usize, w.pid), exe_stem(&w.process).to_owned())
        } else {
            let label = named(self.apps, self.name)
                .first()
                .map_or(self.name.to_owned(), |app| app[0].name.clone());
            let windows = app_windows(self.apps, self.name).map_err(|_| Outcome::Which {
                asks: format!("Which {}?", self.name),
                answers: labels(&named(self.apps, self.name)),
            })?;
            let front = self.front.as_ref().map(|w| (w.hwnd as usize, w.pid));
            let window = match windows.as_slice() {
                [] => return Ok(None),
                [one] => *one,
                many => front
                    .filter(|w| many.contains(w))
                    .ok_or_else(|| Outcome::Not {
                        says: format!(
                            "{} windows of {label} are open, and I can’t tell which one you mean",
                            many.len()
                        ),
                        offer: Some(Offer {
                            label: format!("Quit {label}"),
                            act: Box::new(Act::Quit {
                                app: Some(self.name.to_owned()),
                                force: false,
                            }),
                        }),
                    })?,
            };
            (window, label)
        };
        match insert::WindowIdentity::inspect(HWND(window.0 as _)).filter(|c| c.pid == window.1) {
            Some(c) if c.elevated => {
                Err(not("Windows won’t let Sable close an administrator window"))
            }
            Some(_) if discovery::window_ok(window.0, window.1) => Ok(Some((window, label))),
            _ => Err(gone()),
        }
    }
}
impl Forced {
    /// An app that never was, for a test with a stand-in for the PC.
    #[cfg(test)]
    pub fn sample(label: &str) -> Self {
        Self {
            label: label.into(),
            targets: vec![],
            had_elevated: false,
        }
    }
    #[cfg(test)]
    pub fn label(&self) -> &str {
        &self.label
    }
    /// After the yes, and only what was shown then.
    pub fn end(self) -> Left {
        let report = discovery::terminate_verified_processes(&self.targets);
        let gone = report.matched > 0 && report.still_running + report.denied == 0;
        let said = say_forced(&self.label, report, self.had_elevated);
        (said, gone.then_some((self.label, self.targets)))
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
    /// An app that was ended runs again: say it on the Notch, where the
    /// answer that it is closed may still stand.
    pub fn finish_quits(&mut self) {
        let mut at = 0;
        while at < self.quits.len() {
            if !self.quits[at].is_finished() {
                at += 1;
                continue;
            }
            if let Some(Some(again)) = self.quits.remove(at).join() {
                self.notice(again)
            }
        }
    }
    /// One of Sable's own settings in the person's words, with what it was
    /// before and what it is now for the way back.
    pub fn spoken_setting(
        &mut self,
        change: voice::spoken_settings::Change,
    ) -> (Outcome, Option<(serde_json::Value, serde_json::Value)>) {
        use voice::spoken_settings::Change::*;
        let (patch, summary) = match change {
            Show(tab) => {
                let said = match self.show_settings_tab(Some(tab)) {
                    Ok(_) => done("Sable’s settings are open".into()),
                    Err(_) => not("Couldn’t open Settings"),
                };
                return (said, None);
            }
            Explain(s) => return (not(&s), None),
            AppStyle(query, rule) => {
                match style_patch(&self.bar.prefs, &self.bar.inventory.apps, &query, rule) {
                    Some(patch) => patch,
                    None => {
                        let says = "I couldn’t match one installed app. Use Styles by app in Voice settings";
                        return (not(says), None);
                    }
                }
            }
            Apply(patch, summary) => (patch, summary),
            // The journal of Ask knows what these are about.
            Undo => return (not("Nothing to undo"), None),
        };
        self.patch_spoken(patch, summary)
    }
    pub fn patch_spoken(
        &mut self,
        patch: serde_json::Value,
        summary: String,
    ) -> (Outcome, Option<(serde_json::Value, serde_json::Value)>) {
        let current = serde_json::to_value(&self.bar.prefs).unwrap_or_default();
        let Some(changes) = patch.as_object() else {
            return (not("Unknown setting"), None);
        };
        if holds(&current, &patch) {
            return (already(&format!("Already set. {summary}")), None);
        }
        let prior = changes.keys().map(|k| (k.clone(), current[k].clone()));
        let prior = serde_json::Value::Object(prior.collect());
        self.ui.dirty = true;
        if self.patch_settings(patch.clone()).is_err()
            || !holds(
                &serde_json::to_value(&self.bar.prefs).unwrap_or_default(),
                &patch,
            )
        {
            return (not("Sable couldn’t apply that setting"), None);
        }
        let saved = storage::data_dir()
            .and_then(|dir| storage::read(&dir.join("state.json")).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .and_then(|saved| Preferences::read(&saved).ok())
            .and_then(|saved| serde_json::to_value(saved).ok())
            .is_some_and(|v| holds(&v, &patch));
        let said = if saved {
            done(summary)
        } else {
            Outcome::Unseen {
                says: "Applied for now. Couldn’t verify the saved setting".into(),
            }
        };
        (said, Some((prior, patch)))
    }
    /// A note, a reminder or an alarm, with its number for the way back.
    pub fn save_entry(
        &mut self,
        body: String,
        due: Option<u64>,
        alarm: bool,
    ) -> (Outcome, Option<u64>) {
        let Some(due) = due else {
            let says = "Say a time like “in 15 minutes” or “at 7:30 PM”";
            return (not(says), None);
        };
        if !self.notebook.edit(0, body, due, alarm, false) {
            return (not("Couldn’t save that entry"), None);
        }
        self.ui.dirty = true;
        let says = if alarm {
            "Alarm set. Keep Sable running"
        } else if due != 0 {
            "Reminder saved. Keep Sable running"
        } else {
            "Saved in Notes & Alerts"
        };
        (done(says.into()), self.newest_entry())
    }
    /// The number of the entry that was just made.
    pub fn newest_entry(&self) -> Option<u64> {
        self.notebook.entries.iter().map(|n| n.id).max()
    }
}
/// Whether every setting of a change has the value it was given.
pub fn holds(settings: &serde_json::Value, patch: &serde_json::Value) -> bool {
    patch
        .as_object()
        .is_some_and(|changes| changes.iter().all(|(k, v)| settings.get(k) == Some(v)))
}

/// Brings the window forward and fills its Find box.
pub fn find_in(h: HWND, text: &str) -> Outcome {
    let filled = unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
        find_in_app(h, text)
    };
    if filled {
        done("Filled the app’s Find box".into())
    } else {
        not("I couldn’t find the app’s Find box, so I typed nothing")
    }
}
// Only fill an explicitly identified Find field. Never type into an arbitrary
// application when Ctrl+F was intercepted or the foreground changed.
unsafe fn find_in_app(h: HWND, query: &str) -> bool {
    let fallback = false;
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
            return true;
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

/// Photos of something, shown in their folder, or a playlist of songs in the
/// Music folder. Nothing where the folder cannot be read.
pub fn media_files(pictures: bool, q: &str, stop: &Stop) -> Option<Outcome> {
    use std::os::windows::fs::MetadataExt;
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
        return Some(not("Say a filename, a folder or an artist to look for"));
    }
    let mut dirs = vec![root.clone()];
    let mut matches = vec![];
    let mut seen = 0;
    'scan: while let Some(dir) = dirs.pop() {
        let Ok(list) = dir.read_dir() else { continue };
        for file in list.flatten() {
            seen += 1;
            if stop.stopped() {
                return Some(Outcome::Stopped);
            }
            if started.elapsed() > Duration::from_secs(14) {
                return Some(not("The library took too long to search"));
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
        return Some(not(&format!(
            "I didn’t find {q} in the filenames, folders or tags I checked in {}",
            if pictures { "Pictures" } else { "Music" }
        )));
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
                "{} matching {photos}. Showing {} in its folder",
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
                "Created a playlist with {} local tracks in Music",
                matches.len()
            ),
        )
    };
    let item = discovery::Application {
        target: target.to_string_lossy().into_owned(),
        ..Default::default()
    };
    Some(done(if item.reveal() {
        report
    } else {
        format!("Look for it here: {}", target.display())
    }))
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
/// The entries of a PC as Windows lists them: a Store app up to three times,
/// Windows' own tools as shortcuts with something behind the program.
#[cfg(test)]
fn listed() -> Vec<Application> {
    let store = |name: &str, aumid: &str| Application {
        id: format!("msix:{aumid}"),
        name: name.into(),
        target: aumid.into(),
        aumid: aumid.to_lowercase(),
        source: "MSIX",
        ..Default::default()
    };
    let file = |name: &str, path: &str, args: &str, source: &'static str| Application {
        id: format!("exe:{}\0{args}", norm_path(path)),
        name: name.into(),
        target: path.into(),
        executable: norm_path(path),
        args: args.into(),
        source,
        ..Default::default()
    };
    let packages = r"C:\Program Files\WindowsApps";
    let doors = r"C:\Users\me\AppData\Local\Microsoft\WindowsApps";
    vec![
        store("Apple Music", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"),
        file(
            "AppleMusic",
            &format!(
                r"{packages}\AppleInc.AppleMusicWin_1.1795.15106.0_x64__nzyj5cx40ttqa\AppleMusic.exe"
            ),
            "",
            "App Paths",
        ),
        file(
            "AppleMusic",
            &format!(r"{doors}\AppleMusic.exe"),
            "",
            "Alias",
        ),
        store(
            "Windows Terminal",
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
        ),
        file(
            "wt",
            &format!(r"{packages}\Microsoft.WindowsTerminal_1.25.3551.0_x64__8wekyb3d8bbwe\wt.exe"),
            "",
            "App Paths",
        ),
        file("wt", &format!(r"{doors}\wt.exe"), "", "Alias"),
        store(
            "Microsoft Store",
            "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
        ),
        file(
            "MicrosoftStore",
            &format!(r"{doors}\MicrosoftStore.exe"),
            "",
            "Alias",
        ),
        file(
            "Task Manager",
            r"C:\Windows\System32\taskmgr.exe",
            "/7",
            "Start Menu",
        ),
        file(
            "Discord",
            r"C:\Apps\Discord\Discord.exe",
            "--start",
            "Start Menu",
        ),
        file("Discord", r"C:\Apps\Discord\Discord.exe", "", "Start Menu"),
        file("File Explorer", r"C:\Windows\explorer.exe", "", "Windows"),
        file(
            "Windows Software Development Kit",
            r"C:\Windows\explorer.exe",
            r"C:\Kits",
            "Start Menu",
        ),
        // Two apps that share a name and nothing else.
        store("Spotify", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
        file(
            "Spotify",
            r"C:\Users\me\AppData\Roaming\Spotify\Spotify.exe",
            "",
            "Start Menu",
        ),
        file("Notes", r"C:\Python\python.exe", "notes.py", "Start Menu"),
        file("Notes", r"C:\Python\python.exe", "sheet.py", "Start Menu"),
        // The real Python, and the door that opens its page in the Store.
        file("python", r"C:\Python\python.exe", "", "App Paths"),
        file("python", &format!(r"{doors}\python.exe"), "", "Alias"),
        file("Downloads", r"C:\Users\me\Downloads", "", "Folder"),
        file("Steam", r"C:\Steam\steam.exe", "", "Start Menu"),
        Application {
            id: "steam:7".into(),
            name: "Moon".into(),
            target: "steam://rungameid/7".into(),
            executable: r"c:\steam\steamapps\common\moon\launch.exe".into(),
            source: "Steam",
            ..Default::default()
        },
    ]
}
#[test]
fn one_app_is_one_app_however_often_it_is_listed() {
    let mut apps = listed();
    for (said, source, target) in [
        (
            "Apple Music",
            "MSIX",
            "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App",
        ),
        (
            "windows terminal",
            "MSIX",
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
        ),
        (
            "Terminal",
            "MSIX",
            "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
        ),
        (
            "Microsoft Store",
            "MSIX",
            "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
        ),
        (
            "Task Manager",
            "Start Menu",
            r"C:\Windows\System32\taskmgr.exe",
        ),
        ("File Explorer", "Windows", r"C:\Windows\explorer.exe"),
        ("Python", "App Paths", r"C:\Python\python.exe"),
        ("Downloads", "Folder", r"C:\Users\me\Downloads"),
        ("Moon", "Steam", "steam://rungameid/7"),
    ] {
        let found = meant(&apps, said).unwrap();
        assert_eq!((found.source, found.target.as_str()), (source, target));
        // Minimize and Close count the same way.
        assert_eq!(named(&apps, said).len(), 1, "{said}");
    }
    // The plain shortcut goes before the one that hands something over.
    assert_eq!(meant(&apps, "Discord").unwrap().args, "");
    // Every name in the list opens, but for the two that mean two apps.
    for a in &apps {
        let two = matches!(a.name.as_str(), "Spotify" | "Notes");
        assert_eq!(meant(&apps, &a.name).err(), two.then_some(2), "{}", a.name);
    }
    // One of the two is open already: that is the one meant.
    let i = apps.iter().position(|a| a.name == "Spotify").unwrap();
    apps[i + 1].windows = vec![(10, 20)];
    assert_eq!(meant(&apps, "Spotify").unwrap().source, "Start Menu");
    apps[i].windows = vec![(11, 21)];
    assert_eq!(meant(&apps, "Spotify").err(), Some(2));
}
/// The entry a name opens, or how many apps it fits.
#[cfg(test)]
fn meant(apps: &[Application], said: &str) -> std::result::Result<Application, usize> {
    use voice::apps::{one, Among, Apps, Found};
    match Apps::new(apps.to_vec(), &[]).find(said, Among::Installed) {
        Found::One(name) => Ok(one(apps, &name).unwrap().unwrap()[0].clone()),
        Found::Several(names) => Err(names.len()),
        Found::None => Err(0),
    }
}
#[test]
fn packages_are_known_by_their_folders() {
    use voice::apps::package_family;
    let of = |path| package_family("", path);
    let music = Some("appleinc.applemusicwin_nzyj5cx40ttqa".to_owned());
    assert_eq!(
        of(
            r"C:\Program Files\WindowsApps\AppleInc.AppleMusicWin_1.1795.15106.0_x64__nzyj5cx40ttqa\AMPLibraryAgent.exe"
        ),
        music
    );
    assert_eq!(
        of(
            r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\AppleInc.AppleMusicWin_nzyj5cx40ttqa\AppleMusic.exe"
        ),
        music
    );
    assert_eq!(
        of(r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\wt.exe"),
        None
    );
    assert_eq!(of(r"C:\Apps\Discord.exe"), None);
    assert_eq!(
        package_family("Name_hash!App", ""),
        Some("name_hash".into())
    );
}
#[test]
fn an_app_that_starts_again_is_noticed() {
    let running = |pid, birth, exe: &str| discovery::RunningProcess {
        pid,
        birth,
        executable: exe.into(),
        aumid: String::new(),
        name: String::new(),
        elevated: false,
    };
    let ended = [(10, 100, r"C:\Apps\Chat\app-1.0\Chat.exe".to_owned())];
    let again = |p| runs_again(&ended, &[p]);
    assert!(again(running(11, 200, r"c:\apps\chat\app-1.0\chat.exe")));
    // Updated meanwhile, it runs from another folder.
    assert!(again(running(11, 200, r"C:\Apps\Chat\app-1.1\Chat.exe")));
    assert!(again(running(10, 200, r"C:\Apps\Chat\app-1.0\Chat.exe")));
    assert!(!again(running(10, 100, r"C:\Apps\Chat\app-1.0\Chat.exe")));
    assert!(!again(running(11, 200, r"C:\Apps\Other\Chat.exe")));
    // One of its processes stays: what is new may come from that.
    let chat = r"C:\Apps\Chat\app-1.0\Chat.exe";
    let both = [running(10, 100, chat), running(11, 200, chat)];
    assert!(!runs_again(&ended, &both));
    // Only an app that is gone is said to have quit.
    for ending in [
        Ending::Asks(None),
        Ending::Stays((1, 2)),
        Ending::Silent,
        Ending::Unasked,
        Ending::Runs,
        Ending::Behind,
        Ending::Denied,
        Ending::Stopped,
        Ending::Unarmed,
    ] {
        let said = say_ending("Chat", ending, false);
        assert!(!matches!(said, Outcome::Done { .. }), "{said:?}");
    }
    let gone = say_ending("Chat", Ending::Gone, false);
    assert_eq!(gone, done("Chat is closed".into()));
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
    assert_eq!(meant(&apps, "Discord").unwrap().id, "b");
    assert_eq!(named(&apps, "Discord").len(), 1);
    // Known app keys expose "discord", never "update".
    let keys = voice::apps::known_app_keys(&apps);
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
            QuitResolution::Immediate(said) => {
                assert!(words(&said).contains("protected"), "{protected}")
            }
            other => panic!("unexpected for {protected}: {other:?}"),
        }
    }
    // Elevated-only app returns a clear administrator message.
    match resolve_quit_app(&[], &procs, "AdminTool", None) {
        QuitResolution::Immediate(said) => assert!(words(&said).contains("administrator")),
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
        QuitResolution::Immediate(said) => assert!(words(&said).contains("More than one app")),
        other => panic!("unexpected {other:?}"),
    }
    // Installed but not running app says it isn't running.
    match resolve_quit_app(&[discord_app], &[], "Discord", None) {
        QuitResolution::Immediate(said) => assert_eq!(said, already("Discord isn’t running")),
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
        QuitResolution::Immediate(said) => assert!(words(&said).contains("no longer running")),
        other => panic!("unexpected {other:?}"),
    }
    // Two unrelated apps sharing the same exe stem in different folders are ambiguous.
    let dup_stem_procs = vec![
        proc(60, "Launcher", r"C:\AppA\launcher.exe", false),
        proc(61, "Launcher", r"C:\AppB\launcher.exe", false),
    ];
    match resolve_quit_app(&[], &dup_stem_procs, "launcher", None) {
        QuitResolution::Immediate(said) => assert!(words(&said).contains("More than one app")),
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
        QuitResolution::Immediate(said) => assert_eq!(said, already("MyTool isn’t running")),
        other => panic!("unexpected {other:?}"),
    }
    let ended = |matched, exited, still_running, denied, elevated| {
        let report = discovery::QuitReport {
            matched,
            exited,
            denied,
            still_running,
        };
        say_forced("App", report, elevated)
    };
    // Only what was seen to end is told as done.
    assert!(matches!(ended(0, 0, 0, 0, false), Outcome::Already { .. }));
    assert_eq!(ended(2, 2, 0, 0, false), done("App is closed".into()));
    assert!(matches!(ended(3, 2, 1, 0, false), Outcome::Unseen { .. }));
    assert!(matches!(ended(1, 0, 0, 1, false), Outcome::Not { .. }));
    assert!(words(&ended(1, 1, 0, 0, true)).contains("administrator"));
}
#[cfg(test)]
fn words(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Done { says, .. }
        | Outcome::Already { says }
        | Outcome::Unseen { says }
        | Outcome::Not { says, .. } => says,
        other => panic!("unexpected {other:?}"),
    }
}
