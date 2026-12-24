//! Execute bounded, literal Ask commands against local Windows inventory.
use super::*;
use discovery::{Application, Ending, ProcessKey};
use std::{
    collections::HashSet,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::Instant,
};
use voice::{
    desktop::{Command, Media},
    pipeline::DesktopPrep,
};
use windows::Win32::UI::Accessibility::*;

use voice::desktop::app_key as key;

/// The app the person was asked about before it is ended by force. What was
/// shown to them is what is ended.
pub struct PendingDesktop {
    label: String,
    targets: Vec<ProcessKey>,
    had_elevated: bool,
}
/// The way back from the last change, open while nothing changed since.
pub enum Undo {
    /// Sable's own settings: as they were, and as they were set.
    Setting(serde_json::Value, serde_json::Value),
    /// Whether Windows' apps and Windows itself were dark, and what both
    /// were set to.
    WindowsDark((bool, bool), bool),
}
/// What a quit said, and what is to be said once more if the app came back.
pub type QuitTold = (String, Option<String>);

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
    // A shortcut that hands its program something to do is known by its own
    // name alone: one for `python.exe tool.py` is not Python.
    if !app.args.trim().is_empty() && discovery::squirrel_target(&app.target, &app.args).is_none() {
        return false;
    }
    let stem = effective_exe_stem(app);
    !stem.is_empty() && key(&stem) == q
}

/// How little an entry says about the app it opens. Windows keeps the last
/// two for the Run box, under the bare name of a file.
fn vagueness(a: &Application) -> u8 {
    match a.source {
        "App Paths" => 1,
        "Alias" => 2,
        "Folder" => 3,
        _ => 0,
    }
}
/// The package an app or a program came in, from its id or from where
/// Windows keeps it: `…\WindowsApps\Name_1.2.0.0_x64__hash\…` holds the
/// files, `…\WindowsApps\Name_hash\…` the ways in.
fn package_family(aumid: &str, path: &str) -> Option<String> {
    if let Some((family, _)) = aumid.split_once('!') {
        return Some(family.to_lowercase());
    }
    let path = norm_path(path);
    let (folder, _) = path.split_once(r"\windowsapps\")?.1.split_once('\\')?;
    let (name, _) = folder.split_once('_')?;
    let (_, hash) = folder.rsplit_once('_')?;
    Some(format!("{name}_{hash}"))
}
/// Whether two entries of one name open the same app.
fn same_app(a: &Application, b: &Application) -> bool {
    if !a.aumid.is_empty() && !b.aumid.is_empty() {
        return a.aumid.eq_ignore_ascii_case(&b.aumid);
    }
    let family = |a: &Application| package_family(&a.aumid, &a.executable);
    if let (Some(a), Some(b)) = (family(a), family(b)) {
        return a == b;
    }
    let squirrel = |a: &Application| squirrel_identity(&a.target, &a.args, &a.executable);
    if let (Some(a), Some(b)) = (squirrel(a), squirrel(b)) {
        return a == b;
    }
    if a.executable.is_empty() || norm_path(&a.executable) != norm_path(&b.executable) {
        return a.id == b.id;
    }
    // One program with two different things to do is two apps.
    let (a, b) = (a.args.trim(), b.args.trim());
    a.is_empty() || b.is_empty() || a.eq_ignore_ascii_case(b)
}
/// The apps a spoken name can mean, each with all entries Windows has of it,
/// the one to open first. One app is one app, however often it is listed.
fn named<'a>(apps: &'a [Application], name: &str) -> Vec<Vec<&'a Application>> {
    let q = key(name);
    let by_name = |a: &Application| key(&a.name) == q;
    let mut found: Vec<&Application> = apps
        .iter()
        .filter(|a| matches_inventory_app(name, a))
        .collect();
    found.sort_by_key(|a| (vagueness(a), !by_name(a)));
    let mut all: Vec<Vec<&Application>> = vec![];
    for a in found {
        if let Some(app) = all.iter_mut().find(|g| g.iter().any(|b| same_app(a, b))) {
            app.push(a)
        } else if all.first().is_none_or(|g| vagueness(g[0]) >= vagueness(a)) {
            all.push(vec![a])
        } else if let [app] = all.as_mut_slice() {
            // A bare file name beside the app that goes by it. Its windows,
            // if it has any, are that app's.
            app.push(a)
        }
    }
    // Called by its name goes before a program file that happens to be
    // called so.
    if all.iter().flatten().any(|a| by_name(a)) {
        all.retain(|g| g.iter().any(|a| by_name(a)))
    }
    for app in &mut all {
        app.sort_by_key(|a| {
            (
                a.windows.is_empty(),
                vagueness(a),
                a.source == discovery::RUNNING,
                !by_name(a),
                !a.args.trim().is_empty(),
            )
        })
    }
    all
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

/// The entry to open for each app of that name. More than one only where
/// really different apps share it and not just one of them is open already.
fn open_candidates<'a>(apps: &'a [Application], name: &str) -> Vec<&'a Application> {
    let best: Vec<_> = named(apps, name).iter().map(|app| app[0]).collect();
    let mut open = best.iter().filter(|a| !a.windows.is_empty());
    match (open.next(), open.next()) {
        (Some(one), None) => vec![one],
        _ => best,
    }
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

/// A program that has sound open: what it calls itself, then its program
/// and those that started it, nearest first.
struct Sounding {
    pid: u32,
    name: String,
    line: Vec<discovery::Program>,
}
fn is_program_of(a: &Application, p: &discovery::Program) -> bool {
    let theirs = Some(p.family.clone())
        .filter(|f| !f.is_empty())
        .or_else(|| package_family("", &p.path));
    if let Some(family) = package_family(&a.aumid, &a.executable) {
        return theirs == Some(family);
    }
    if let Some(squirrel) = squirrel_identity(&a.target, &a.args, &a.executable) {
        return squirrel_identity("", "", &p.path) == Some(squirrel);
    }
    // Of a game only its folder is known for certain. The file Windows would
    // start may not be the one that runs.
    if matches!(a.source, "Steam" | "Epic") {
        return Path::new(&norm_path(&a.executable))
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .is_some_and(|dir| Path::new(&norm_path(&p.path)).starts_with(dir));
    }
    !a.executable.is_empty()
        && a.args.trim().is_empty()
        && norm_path(&a.executable) == norm_path(&p.path)
}
/// The processes that make the sound of the app of that name. Often a helper
/// plays and not the program with the window: Apple Music sounds from
/// another program of its package, Steam from one it started.
fn sounds_of(
    apps: &[Application],
    name: &str,
    sounding: &[Sounding],
) -> std::result::Result<Option<(String, Vec<u32>)>, usize> {
    let of = |app: &[&Application], p: &discovery::Program| app.iter().any(|a| is_program_of(a, p));
    // Another app of this PC has its own volume, even if this one started it:
    // a game is not Steam.
    let others = |app: &[&Application], p: &discovery::Program| {
        apps.iter().any(|a| {
            a.source != discovery::RUNNING
                && !app.iter().any(|mine| mine.id == a.id)
                && is_program_of(a, p)
        })
    };
    let mut claimed = HashSet::new();
    let mut all: Vec<(String, Vec<u32>)> = vec![];
    for app in named(apps, name) {
        let pids: Vec<u32> = sounding
            .iter()
            .filter(|s| {
                let Some((own, parents)) = s.line.split_first() else {
                    return false;
                };
                if of(&app, own) {
                    return true;
                }
                // Explorer starts every app, and is the parent of none.
                !others(&app, own)
                    && parents
                        .iter()
                        .take_while(|p| {
                            !discovery::is_protected_process(&p.path) && !others(&app, p)
                        })
                        .any(|p| of(&app, p))
            })
            .map(|s| s.pid)
            .collect();
        claimed.extend(pids.iter().copied());
        if !pids.is_empty() {
            all.push((app[0].name.clone(), pids))
        }
    }
    // A program nothing lists, by what it calls itself or by its file.
    let mut files: Vec<(String, String, Vec<u32>)> = vec![];
    for s in sounding.iter().filter(|s| !claimed.contains(&s.pid)) {
        let path = s.line.first().map_or("", |p| p.path.as_str());
        if matches_app(name, &s.name, path) {
            let path = norm_path(path);
            match files.iter_mut().find(|f| f.0 == path && !path.is_empty()) {
                Some(file) => file.2.push(s.pid),
                None => files.push((path, s.name.clone(), vec![s.pid])),
            }
        }
    }
    all.extend(files.into_iter().map(|(_, name, pids)| (name, pids)));
    match all.len() {
        0 | 1 => Ok(all.pop()),
        n => Err(n),
    }
}
/// What a change of sound came to, from what Windows said afterwards. No
/// name stands for the PC itself.
fn say_sound(name: Option<&str>, change: hardware::Sound, heard: &[hardware::Heard]) -> String {
    use hardware::Sound;
    let volume = name.map_or("The volume".to_owned(), |n| format!("{n} volume"));
    // What the person hears speaks for the rest.
    let Some(main) = heard.iter().max_by_key(|h| (h.active, h.now.level)) else {
        return format!("{volume} can’t be changed right now. Try again.");
    };
    let level = main.now.level;
    if !heard.iter().all(hardware::Heard::done) {
        return format!(
            "Windows didn’t apply the change. {volume} is at {level}%{}.",
            if main.now.muted { ", muted" } else { "" }
        );
    }
    match change {
        Sound::Mute(true) => name.map_or("Muted.".into(), |n| format!("Muted {n}.")),
        Sound::Mute(false) => format!("{volume} is back on at {level}%."),
        _ if main.now.muted => format!("{volume} is now {level}%, still muted."),
        _ if main.now == main.was => format!("{volume} is already at {level}%."),
        _ => format!("{volume} is now {level}%."),
    }
}
fn change_app_sound(apps: &[Application], name: &str, change: hardware::Sound) -> String {
    let sessions = hardware::sessions();
    let pids: Vec<u32> = sessions.iter().map(|s| s.pid).collect();
    let sounding: Vec<_> = sessions
        .into_iter()
        .zip(discovery::lineage(&pids))
        .map(|(s, line)| Sounding {
            pid: s.pid,
            name: s.name,
            line,
        })
        .collect();
    match sounds_of(apps, name, &sounding) {
        Err(_) => format!("More than one audio app matched {name}. Say the full name."),
        Ok(None) => format!("Start playing audio in {name} and try again."),
        Ok(Some((label, pids))) => {
            let heard = hardware::set_app_sound(&pids, change).unwrap_or_default();
            say_sound(Some(&label), change, &heard)
        }
    }
}

/// Set Windows' dark mode for its apps and for itself, and read both back.
fn set_windows_dark(apps: bool, windows: bool) -> bool {
    use hardware::{Action::DarkMode, Scope};
    let known = hardware::Hardware::default();
    let turn = |scope, dark| hardware::apply(&DarkMode { scope, dark }, &known);
    if apps == windows {
        turn(Scope::Both, apps);
    } else {
        turn(Scope::Apps, apps);
        turn(Scope::Windows, windows);
    }
    hardware::dark() == (apps, windows)
}

/// What a request to the player comes to, from what is known before it.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Nothing to do. This is all there is to say.
    Say(&'static str),
    Player,
    Key(hardware::MediaKey),
}
/// `playing` is what the player says of itself, if Windows knows of one. An
/// app that tells Windows nothing can still sound, and listens to the keys
/// of a keyboard.
fn media_step(want: Media, playing: Option<bool>, sounding: bool) -> Step {
    use hardware::MediaKey::*;
    match (want, playing) {
        (Media::Play, Some(true)) => Step::Say("It’s already playing."),
        // The key would go to the player that rests, and start it.
        (Media::Pause, Some(false)) if sounding => {
            Step::Say("The media player is already paused. Another app is playing sound.")
        }
        (Media::Pause, Some(false)) => Step::Say("Nothing is playing."),
        (_, Some(_)) => Step::Player,
        // The key turns play and pause around. Pressed into silence it would
        // start the music it was meant to stop.
        (Media::Play, None) if sounding => Step::Say("It’s already playing."),
        (Media::Play, None) => Step::Key(PlayPause),
        (_, None) if !sounding => Step::Say("Nothing is playing."),
        (Media::Pause, None) => Step::Key(PlayPause),
        (Media::Next, None) => Step::Key(Next),
        (Media::Previous, None) => Step::Key(Prev),
    }
}
/// Wait for an answer of Windows' media broker, but not for ever.
macro_rules! answer {
    ($asked:expr) => {
        (|| {
            let asked = $asked.ok()?;
            let began = Instant::now();
            // 0 is "started". The crate that names it is not one of ours.
            while asked.Status().ok()?.0 == 0 {
                if began.elapsed() > Duration::from_secs(2) {
                    let _ = asked.Cancel();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5))
            }
            asked.GetResults().ok()
        })()
    };
}
/// Look every few moments until it is so, or for a second and a half.
fn comes_true(stop: &AtomicBool, mut so: impl FnMut() -> bool) -> bool {
    let began = Instant::now();
    loop {
        if so() {
            return true;
        }
        if stop.load(Ordering::Acquire) || began.elapsed() > Duration::from_millis(1500) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(40))
    }
}
fn ask_player(want: Media, stop: &AtomicBool) -> String {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    let status = |s: &Session| s.GetPlaybackInfo().ok()?.PlaybackStatus().ok();
    // The one that Windows holds for the current one may be paused while
    // another plays. What is heard is what the person means.
    let session = answer!(Manager::RequestAsync()).and_then(|m| {
        let all = m.GetSessions().ok();
        all.and_then(|all| all.into_iter().find(|s| status(s) == Some(Status::Playing)))
            .or_else(|| m.GetCurrentSession().ok())
    });
    let state = || match status(session.as_ref()?)? {
        Status::Closed => None,
        status => Some(status == Status::Playing),
    };
    let sounding = || hardware::sessions().iter().any(|s| s.active);
    let title = || {
        let session = session.as_ref()?;
        let info = answer!(session.TryGetMediaPropertiesAsync())?;
        Some((info.Title().ok()?, info.Artist().ok()?))
    };
    let playing = state();
    let step = media_step(want, playing, playing != Some(true) && sounding());
    let key = |key| hardware::apply(&hardware::Action::Media { key }, &Default::default());
    match step {
        Step::Say(said) => said.into(),
        Step::Player => {
            let Some(session) = session.as_ref() else {
                return "Nothing is playing.".into();
            };
            let before = matches!(want, Media::Next | Media::Previous)
                .then(title)
                .flatten();
            // Only an armed session acts, here as with the key.
            let taken = hardware::armed()
                && answer!(match want {
                    Media::Play => session.TryPlayAsync(),
                    Media::Pause => session.TryPauseAsync(),
                    Media::Next => session.TrySkipNextAsync(),
                    Media::Previous => session.TrySkipPreviousAsync(),
                }) == Some(true);
            if !taken {
                return "The player didn’t accept that.".into();
            }
            match want {
                Media::Play if comes_true(stop, || state() == Some(true)) => "Playing.",
                Media::Pause if comes_true(stop, || state() != Some(true)) => "Paused.",
                Media::Play | Media::Pause => "Sent that to the player, but nothing changed.",
                _ if !comes_true(stop, || title() != before) => {
                    // "Previous" often starts the same song again.
                    "Asked the player, but the title didn’t change."
                }
                Media::Next => "Next track.",
                Media::Previous => "Previous track.",
            }
            .into()
        }
        Step::Key(which) => {
            if !key(which) {
                return "Windows didn’t accept the media key.".into();
            }
            match want {
                Media::Play if comes_true(stop, sounding) => "Playing.",
                Media::Play => "Pressed play, but nothing started.",
                Media::Pause if comes_true(stop, || !sounding()) => "Paused.",
                Media::Pause => "Pressed pause, but audio is still playing.",
                Media::Next | Media::Previous => {
                    "Pressed the media key. This player doesn’t report what’s playing."
                }
            }
            .into()
        }
    }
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
        targets: Vec<ProcessKey>,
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
                "Windows won’t let Sable quit {label} because it’s running as administrator."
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
            "More than one app matched “{name}”. Say the full name."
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
            "Windows won’t let Sable quit {label} because it’s running as administrator."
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
        return format!("Couldn’t confirm any running process for {label}.");
    }
    if report.still_running == 0 && report.denied == 0 && !had_elevated {
        format!("Quit {label}.")
    } else if report.still_running == 0 {
        if report.exited > 0 {
            format!("Quit {label}, except administrator processes protected by Windows.")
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
        format!("Couldn’t quit {label}. It’s still running.")
    }
}
/// How asking an app to end came out, in words.
fn say_ending(label: &str, ending: Ending, had_elevated: bool) -> String {
    match ending {
        Ending::Gone if had_elevated => {
            format!("Quit {label}, except administrator processes protected by Windows.")
        }
        Ending::Gone => format!("Quit {label}."),
        // What it asks nobody can tell from outside. It need not be to save.
        Ending::Asks(Some(_)) => format!("{label} is asking you something, so I left it open."),
        Ending::Asks(None) => {
            format!("{label} says it can’t quit right now, so I left it running.")
        }
        Ending::Stays(_) => format!("{label} is still open. It may be waiting for you."),
        Ending::Silent => {
            format!("{label} isn’t responding. Say “force quit {label}” to end it anyway.")
        }
        Ending::Unasked => {
            format!("{label} has no window to close. Say “force quit {label}” to end it anyway.")
        }
        Ending::Runs => format!("Asked {label} to quit. It’s still running."),
        Ending::Behind => format!(
            "Closed {label}’s windows, but part of it still runs. It may be finishing work."
        ),
        Ending::Hid => format!("{label} is hidden, not closed. It’s still running."),
        Ending::Denied => format!("Windows refused to quit {label}."),
        Ending::Stopped => format!("Stopped. {label} may still be closing."),
        Ending::Unarmed => "Windows actions are off.".into(),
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
fn came_back(label: &str, ended: &[ProcessKey]) -> Option<String> {
    std::thread::sleep(Duration::from_secs(3));
    runs_again(ended, &discovery::user_processes())
        .then(|| format!("{label} started again on its own."))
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
struct Leaving {
    apps: Vec<Application>,
    name: String,
    /// The window in front as Ask began: its handle, process, the time that
    /// started, its program, and whether it runs as administrator.
    front: Option<(isize, u32, u64, String, bool)>,
    stop: Arc<AtomicBool>,
}
/// What to say, and what has ended, to be looked for once more.
type Left = (String, Option<(String, Vec<ProcessKey>)>);
/// A window with its process, and the name of its app.
type ToClose = ((usize, u32), String);
impl Leaving {
    fn resolve(&self) -> QuitResolution {
        let front = self
            .front
            .clone()
            .map(
                |(hwnd, pid, birth, process, elevated)| insert::WindowIdentity {
                    hwnd,
                    pid,
                    birth,
                    process,
                    elevated,
                    focus_target: None,
                },
            );
        let running = discovery::user_processes();
        resolve_quit_app(&self.apps, &running, &self.name, front.as_ref())
    }
    fn quit(&self) -> Left {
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
        let framed: Vec<_> = app_windows(&self.apps, &self.name)
            .unwrap_or_default()
            .into_iter()
            .filter(|w| !targets.iter().any(|t| t.0 == w.1) && discovery::framed_window(*w))
            .collect();
        let ending = discovery::quit_app(&targets, &framed, &self.stop);
        bring_forward(ending);
        let said = say_ending(&label, ending, had_elevated);
        (said, (ending == Ending::Gone).then_some((label, targets)))
    }
    /// "Close this window", and nothing beyond it.
    fn close_window(&self, window: (usize, u32), label: &str) -> Left {
        let ending = discovery::close_and_look(window, &self.stop);
        bring_forward(ending);
        let said = match ending {
            Ending::Gone | Ending::Hid => "Closed the window.".into(),
            _ => say_ending(label, ending, false),
        };
        (said, None)
    }
    /// "Close Discord". An app that then only sits in the tray goes too.
    fn close(&self, window: (usize, u32), label: String) -> Left {
        let mut ended = vec![];
        let closing = discovery::close_app(
            window,
            || {
                if let QuitResolution::Ready { targets, .. } = self.resolve() {
                    ended = targets
                }
                ended.clone()
            },
            &self.stop,
        );
        match closing {
            discovery::Closing::App => {
                let said = format!("Closed {label}.");
                (said, (!ended.is_empty()).then_some((label, ended)))
            }
            discovery::Closing::Window => (format!("Closed one {label} window."), None),
            discovery::Closing::Left(ending) => {
                bring_forward(ending);
                (say_ending(&label, ending, false), None)
            }
        }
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
            let _ = reply.send(DesktopPrep::Immediate("Windows actions are off.".into()));
            return;
        }
        let prep = match cmd {
            Command::ForceQuit(ref name) => {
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
                            "{label} ({count} {}). Unsaved work may be lost.",
                            if count == 1 { "process" } else { "processes" }
                        );
                        if had_elevated {
                            preview.push_str(" Administrator processes will be skipped.");
                        }
                        self.pending_desktop = Some(PendingDesktop {
                            label,
                            targets,
                            had_elevated,
                        });
                        DesktopPrep::Confirm {
                            summary: "Force quit app".into(),
                            preview,
                        }
                    }
                }
            }
            _ => DesktopPrep::Immediate("No confirmation needed.".into()),
        };
        let _ = reply.send(prep);
    }

    /// Do what waits on Windows away from the thread that draws.
    fn apart(reply: Sender<String>, work: impl FnOnce() -> String + Send + 'static) {
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let said = work();
            if com {
                unsafe { CoUninitialize() }
            }
            let _ = reply.send(said);
        });
    }
    /// End an app on a thread of its own, answer, and look once more later.
    fn leave(&mut self, reply: Sender<String>, work: impl FnOnce() -> Left + Send + 'static) {
        self.quits.push(items::spawn(native::VOICE_EVENT, move || {
            let (said, ended) = work();
            let _ = reply.send(said.clone());
            let again = ended.and_then(|(label, targets)| came_back(&label, &targets));
            (said, again)
        }))
    }
    /// An app that was ended runs again: add it to the answer where that is
    /// still to be read, or say it on the Notch.
    pub fn finish_quits(&mut self) {
        let mut at = 0;
        while at < self.quits.len() {
            if !self.quits[at].is_finished() {
                at += 1;
                continue;
            }
            let Some((said, Some(again))) = self.quits.remove(at).join() else {
                continue;
            };
            let answer = self
                .island_mut()
                .live_preview
                .as_mut()
                .filter(|lp| lp.label == "Assistant reply" && lp.text == said);
            match answer {
                Some(lp) => {
                    lp.text = format!("{said} {again}");
                    self.mark_notches()
                }
                None => self.notice(again),
            }
        }
    }
    fn leaving(&self, name: String, stop: Arc<AtomicBool>) -> Leaving {
        Leaving {
            apps: self.bar.inventory.apps.clone(),
            name,
            front: self
                .voice_target
                .as_ref()
                .map(|w| (w.hwnd, w.pid, w.birth, w.process.clone(), w.elevated)),
            stop,
        }
    }
    /// The window "close" means and what its app is called. Nothing where the
    /// app has none open, or why it can't be told.
    fn window_to_close(&self, name: &str) -> std::result::Result<Option<ToClose>, String> {
        let mine = self.voice_target.as_ref();
        let (window, label) = if voice::desktop::current_window(name) {
            let w = mine
                .ok_or("I couldn’t identify one window. Focus it and say “close this window”.")?;
            let same =
                insert::WindowIdentity::inspect(HWND(w.hwnd as _)).is_some_and(|c| c.matches(w));
            if !same {
                return Err("That window is no longer available.".into());
            }
            ((w.hwnd as usize, w.pid), exe_stem(&w.process).to_owned())
        } else {
            let apps = &self.bar.inventory.apps;
            let label = named(apps, name)
                .first()
                .map_or(name.to_owned(), |app| app[0].name.clone());
            let windows = app_windows(apps, name).map_err(|_| {
                "Several apps matched. Focus one window and say “close this window”."
            })?;
            let front = mine.map(|w| (w.hwnd as usize, w.pid));
            let window = match windows.as_slice() {
                [] => return Ok(None),
                [one] => *one,
                many => front.filter(|w| many.contains(w)).ok_or_else(|| {
                    format!("Multiple windows are open for {label}. Focus one and say “close this window”, or say “quit {label}” to exit it completely.")
                })?,
            };
            (window, label)
        };
        match insert::WindowIdentity::inspect(HWND(window.0 as _)).filter(|c| c.pid == window.1) {
            Some(c) if c.elevated => {
                Err("Windows won’t let Sable close an administrator window.".into())
            }
            Some(_) if discovery::window_ok(window.0, window.1) => Ok(Some((window, label))),
            _ => Err("That window is no longer available.".into()),
        }
    }
    /// Turn Windows dark or light, or put it back as it was.
    fn windows_dark(&mut self, apps: bool, windows: bool, reply: Sender<String>) {
        let mode = |dark| if dark { "dark" } else { "light" };
        Self::apart(reply, move || match set_windows_dark(apps, windows) {
            true if apps == windows => format!("Windows is now in {} mode.", mode(apps)),
            true => format!(
                "Restored {} mode for Windows and {} mode for apps.",
                mode(windows),
                mode(apps)
            ),
            false => {
                "Windows didn’t apply the change. Try Settings, Personalization, Colors.".into()
            }
        })
    }

    pub fn desktop_command(&mut self, cmd: Command, reply: Sender<String>) {
        if !self.bar.writable || !hardware::armed() || !self.bar.prefs.desktop_actions {
            let _ = reply.send("Windows actions are off.".into());
            return;
        }
        self.carry_out(cmd, reply)
    }
    fn carry_out(&mut self, cmd: Command, reply: Sender<String>) {
        use voice::spoken_settings::Change;
        use Command::*;
        let stop = self.voice_engine.stop_flag();
        // "Undo that" is about the last thing asked, and only a setting has
        // a way back so far.
        if !matches!(cmd, Settings(_)) {
            self.undo_last = false
        }
        let result = match cmd {
            Settings(Change::WindowsDark(dark)) => {
                let was = hardware::dark();
                if was == (dark, dark) {
                    let mode = if dark { "dark" } else { "light" };
                    format!("Windows is already in {mode} mode.")
                } else {
                    self.undo_setting = Some(Undo::WindowsDark(was, dark));
                    self.undo_last = true;
                    return self.windows_dark(dark, dark, reply);
                }
            }
            Settings(Change::UndoThat) if !self.undo_last && self.undo_setting.is_some() => {
                "I can’t undo that yet. Say “undo last setting” to reverse your last setting change."
                    .into()
            }
            Settings(change @ (Change::Undo | Change::UndoThat)) => match self.undo_setting {
                Some(Undo::WindowsDark(was, dark)) if hardware::dark() == (dark, dark) => {
                    self.undo_setting = None;
                    return self.windows_dark(was.0, was.1, reply);
                }
                _ => self.spoken_setting(change),
            },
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
                    // Windows decides who may come to the front.
                    [app]
                        if app
                            .windows
                            .iter()
                            .any(|&(raw, pid)| discovery::window_ok(raw, pid)) =>
                    {
                        format!("{} is open. Look for it on the taskbar.", app.name)
                    }
                    [_, _, ..] => "Several apps matched. Use the full name in Search.".into(),
                    _ => format!("Couldn’t open {name}. Check its name in Search."),
                }
            }
            ForceQuit(_) => {
                let Some(PendingDesktop {
                    label,
                    targets,
                    had_elevated,
                }) = self.pending_desktop.take()
                else {
                    let _ = reply.send("Quit confirmation expired. Try again.".into());
                    return;
                };
                return self.leave(reply, move || {
                    let report = discovery::terminate_verified_processes(&targets);
                    let gone = report.matched > 0 && report.still_running + report.denied == 0;
                    let said = format_quit_report(&label, report, had_elevated);
                    (said, gone.then_some((label, targets)))
                });
            }
            Quit(name) => {
                let leaving = self.leaving(name, stop);
                return self.leave(reply, move || leaving.quit());
            }
            Close(name) => match self.window_to_close(&name) {
                Err(why) => why,
                Ok(window) => {
                    let only = voice::desktop::current_window(&name);
                    let leaving = self.leaving(name, stop);
                    return self.leave(reply, move || match window {
                        Some((window, label)) if only => leaving.close_window(window, &label),
                        Some((window, label)) => leaving.close(window, label),
                        // In the tray, or not running at all.
                        None => leaving.quit(),
                    });
                }
            },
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
                    let apps = &self.bar.inventory.apps;
                    if let Err(_several) = app_windows(apps, name) {
                        "Several apps matched. Focus one window and say “minimize this window”."
                            .into()
                    } else {
                        let windows = app_windows(apps, name).unwrap_or_default();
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
                            let app = named(apps, name);
                            let label = app.first().map_or(name.as_str(), |a| a[0].name.as_str());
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
            Volume(..) | Mute(..) | PcVolume(..) | PcMute(_) => {
                use hardware::Sound;
                let sound = |n: i32, step| match step {
                    true => Sound::By(n),
                    false => Sound::Level(n.clamp(0, 100) as u32),
                };
                let (app, change) = match cmd {
                    Volume(name, n, step) => (Some(name), sound(n, step)),
                    Mute(name, on) => (Some(name), Sound::Mute(on)),
                    PcVolume(n, step) => (None, sound(n, step)),
                    PcMute(on) => (None, Sound::Mute(on)),
                    _ => return,
                };
                let apps = match app {
                    Some(_) => self.bar.inventory.apps.clone(),
                    None => vec![],
                };
                return Self::apart(reply, move || match app {
                    Some(name) => change_app_sound(&apps, &name, change),
                    None => match hardware::set_pc_sound(change) {
                        Some(heard) => say_sound(None, change, &[heard]),
                        None => "I found no speakers or headphones to change.".into(),
                    },
                });
            }
            Media(want) => return Self::apart(reply, move || ask_player(want, &stop)),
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
            Undo | UndoThat => match &self.undo_setting {
                Some(self::Undo::Setting(prior, applied)) if check(&current, applied) => (
                    prior.clone(),
                    "Restored your previous setting.".to_owned(),
                    true,
                ),
                _ => return "There’s no unchanged voice adjustment to undo.".into(),
            },
            // Windows' own, and done where the reply can wait for it.
            WindowsDark(_) => return "Unknown setting.".into(),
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
        self.undo_setting = (!undo).then(|| self::Undo::Setting(prior, patch.clone()));
        self.undo_last = true;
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
        let found = open_candidates(&apps, said);
        assert_eq!(found.len(), 1, "{said}");
        assert_eq!(
            (found[0].source, found[0].target.as_str()),
            (source, target)
        );
        // Minimize and Close count the same way.
        assert_eq!(named(&apps, said).len(), 1, "{said}");
    }
    // The plain shortcut goes before the one that hands something over.
    assert_eq!(open_candidates(&apps, "Discord")[0].args, "");
    // Every name in the list opens, but for the two that mean two apps.
    for a in &apps {
        let n = open_candidates(&apps, &a.name).len();
        let two = matches!(a.name.as_str(), "Spotify" | "Notes");
        assert_eq!(n, if two { 2 } else { 1 }, "{}", a.name);
    }
    // One of the two is open already: that is the one meant.
    let i = apps.iter().position(|a| a.name == "Spotify").unwrap();
    apps[i + 1].windows = vec![(10, 20)];
    let found = open_candidates(&apps, "Spotify");
    assert_eq!((found.len(), found[0].source), (1, "Start Menu"));
    apps[i].windows = vec![(11, 21)];
    assert_eq!(open_candidates(&apps, "Spotify").len(), 2);
    assert!(open_candidates(&apps, "Spot").is_empty());
}
#[test]
fn packages_are_known_by_their_folders() {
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
fn an_apps_sound_is_found_in_its_helpers() {
    let apps = listed();
    let program = |path: &str| discovery::Program {
        path: path.into(),
        family: String::new(),
    };
    let sound = |pid, line: &[&str]| Sounding {
        pid,
        name: exe_stem(line[0]).into(),
        line: line.iter().map(|p| program(p)).collect(),
    };
    let package =
        r"C:\Program Files\WindowsApps\AppleInc.AppleMusicWin_1.1795.15106.0_x64__nzyj5cx40ttqa";
    let explorer = r"C:\Windows\explorer.exe";
    let steam = r"C:\Steam\steam.exe";
    let helper = r"C:\Steam\bin\cef\steamwebhelper.exe";
    let sounding = [
        // The window holds a silent sound of its own. Both are Apple Music's.
        sound(1, &[&format!(r"{package}\AppleMusic.exe"), explorer]),
        sound(
            2,
            &[
                &format!(r"{package}\AMPLibraryAgent.exe"),
                r"C:\Windows\System32\svchost.exe",
            ],
        ),
        sound(3, &[helper, steam, explorer]),
        sound(
            4,
            &[
                r"C:\Steam\steamapps\common\Moon\bin\moon.exe",
                steam,
                explorer,
            ],
        ),
        sound(5, &[r"C:\Apps\Discord\Discord.exe", explorer]),
        sound(6, &[r"C:\Tools\Player.exe", explorer]),
    ];
    let of = |name| sounds_of(&apps, name, &sounding);
    let some = |name: &str, pids: &[u32]| Ok(Some((name.to_owned(), pids.to_vec())));
    assert_eq!(of("Apple Music"), some("Apple Music", &[1, 2]));
    // Steam's window is a helper it started. The game it started is not.
    assert_eq!(of("Steam"), some("Steam", &[3]));
    assert_eq!(of("Moon"), some("Moon", &[4]));
    assert_eq!(of("discord"), some("Discord", &[5]));
    // Listed nowhere, and still a program with a name.
    assert_eq!(of("Player"), some("Player", &[6]));
    // Explorer started them all and makes no sound itself.
    assert_eq!(of("File Explorer"), Ok(None));
    assert_eq!(of("Spotify"), Ok(None));
    let two = [
        sound(7, &[r"C:\Tools\Player.exe", explorer]),
        sound(8, &[r"C:\Other\Player.exe", explorer]),
    ];
    assert_eq!(sounds_of(&apps, "Player", &two), Err(2));
}
/// The answer is what Windows said afterwards, never what was meant.
#[test]
fn the_answer_about_sound_is_what_was_read_back() {
    use hardware::{Heard, Loudness, Sound};
    let at = |level, muted| Loudness { level, muted };
    let heard = |was, meant, now, active| Heard {
        was,
        meant,
        now,
        active,
    };
    let down = Sound::By(-10);
    let done = heard(at(40, false), at(30, false), at(30, false), true);
    let silent = heard(at(100, false), at(90, false), at(90, false), false);
    assert_eq!(say_sound(None, down, &[done]), "The volume is now 30%.");
    // The one that sounds is the one the person hears.
    assert_eq!(
        say_sound(Some("Discord"), down, &[silent, done]),
        "Discord volume is now 30%."
    );
    // One of several that did not move is not passed over.
    let stuck = heard(at(40, false), at(30, false), at(40, false), true);
    for all in [vec![stuck], vec![silent, stuck]] {
        assert_eq!(
            say_sound(Some("Discord"), down, &all),
            "Windows didn’t apply the change. Discord volume is at 40%."
        );
    }
    let same = heard(at(30, false), at(30, false), at(30, false), true);
    assert_eq!(
        say_sound(None, Sound::Level(30), &[same]),
        "The volume is already at 30%."
    );
    let muted = heard(at(30, true), at(20, true), at(20, true), true);
    assert_eq!(
        say_sound(None, down, &[muted]),
        "The volume is now 20%, still muted."
    );
    assert!(say_sound(Some("Discord"), down, &[]).contains("can’t be changed"));
}
#[test]
fn pause_never_starts_the_music() {
    use hardware::MediaKey;
    let quiet = Step::Say("Nothing is playing.");
    assert_eq!(media_step(Media::Pause, Some(false), false), quiet);
    assert_eq!(media_step(Media::Pause, None, false), quiet);
    assert_eq!(media_step(Media::Next, None, false), quiet);
    assert_eq!(media_step(Media::Pause, Some(true), false), Step::Player);
    assert_eq!(media_step(Media::Next, Some(false), false), Step::Player);
    // One player rests and something else sounds: neither is it silent, nor
    // is the player that rests to be started.
    let other = media_step(Media::Pause, Some(false), true);
    assert!(matches!(other, Step::Say(_)) && other != quiet);
    // The same key plays and pauses, so it is not pressed for a "play" that
    // is already true.
    let already = Step::Say("It’s already playing.");
    assert_eq!(media_step(Media::Play, Some(true), true), already);
    assert_eq!(media_step(Media::Play, None, true), already);
    let toggle = Step::Key(MediaKey::PlayPause);
    assert_eq!(media_step(Media::Play, None, false), toggle);
    assert_eq!(media_step(Media::Pause, None, true), toggle);
    assert_eq!(
        media_step(Media::Previous, None, true),
        Step::Key(MediaKey::Prev)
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
        assert!(!say_ending("Chat", ending, false).starts_with("Quit"));
    }
    assert_eq!(say_ending("Chat", Ending::Gone, false), "Quit Chat.");
}
/// A test is not armed: every command that would change the PC is turned
/// away at the door, and behind it nothing gives way either.
#[test]
fn unarmed_no_command_changes_the_pc() {
    use std::sync::mpsc::channel;
    use voice::spoken_settings::Change;
    let _com = Apartment::enter();
    let mut app = App::new(false).unwrap();
    app.bar.writable = true;
    let ask = |app: &mut App, cmd| {
        let (tx, rx) = channel();
        app.desktop_command(cmd, tx);
        rx.recv_timeout(Duration::from_secs(10)).unwrap()
    };
    let before = hardware::dark();
    for cmd in [
        Command::Open("Discord".into()),
        Command::Close("Discord".into()),
        Command::Quit("Discord".into()),
        Command::ForceQuit("Discord".into()),
        Command::Volume("Discord".into(), 10, false),
        Command::Mute("Discord".into(), true),
        Command::PcVolume(10, false),
        Command::PcMute(true),
        Command::Media(Media::Pause),
        Command::Settings(Change::WindowsDark(!before.0)),
    ] {
        assert_eq!(ask(&mut app, cmd), "Windows actions are off.");
    }
    // Behind the door: Windows does not change, and Sable says so.
    let (tx, rx) = channel();
    app.carry_out(Command::Settings(Change::WindowsDark(!before.0)), tx);
    let said = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        said.starts_with("Windows didn’t apply the change"),
        "{said}"
    );
    assert_eq!(hardware::dark(), before);
    app.bar.writable = false;
}
/// "Undo that" is the last thing asked. It never takes back an older change
/// in its place, and nothing that changed again since.
#[test]
fn undo_that_means_the_last_thing_asked() {
    use std::sync::mpsc::channel;
    use voice::spoken_settings::Change;
    let _com = Apartment::enter();
    let mut app = App::new(false).unwrap();
    let ask = |app: &mut App, cmd| {
        let (tx, rx) = channel();
        app.carry_out(cmd, tx);
        rx.recv_timeout(Duration::from_secs(10)).unwrap()
    };
    let undo = || Command::Settings(Change::UndoThat);
    assert!(ask(&mut app, undo()).starts_with("There’s no unchanged"));
    let now = hardware::dark();
    // Asked for the mode it is in, there is nothing to do or to take back.
    if now.0 == now.1 {
        let said = ask(&mut app, Command::Settings(Change::WindowsDark(now.0)));
        assert!(said.starts_with("Windows is already in"), "{said}");
        assert!(app.undo_setting.is_none());
    }
    // Dark mode was changed, and then something else was asked.
    app.undo_setting = Some(Undo::WindowsDark(now, !now.0));
    app.undo_last = false;
    assert!(ask(&mut app, undo()).starts_with("I can’t undo that yet"));
    assert!(app.undo_setting.is_some());
    // The person has changed it themselves since: it is theirs now.
    app.undo_last = true;
    assert!(ask(&mut app, undo()).starts_with("There’s no unchanged"));
}
/// For a person at their own PC: what no stand-in can show, with their apps.
/// Sentences come in `SABLE_SESSION`, divided by `|`, and a number between
/// them waits that many seconds. They go through what Ask itself uses, and
/// each prints what Sable would have answered. Only what can be put back or
/// opened again is let through. An empty one counts how many installed apps
/// open by their full name, and changes nothing.
#[test]
#[ignore = "works the apps of this PC, by hand and with SABLE_SESSION"]
fn owner_session() {
    use voice::{desktop, spoken_settings};
    let Ok(session) = std::env::var("SABLE_SESSION") else {
        return;
    };
    let _com = Apartment::enter();
    let mut app = App::new(false).unwrap();
    app.bar.inventory = discovery::discover();
    if session.trim().is_empty() {
        let apps = &app.bar.inventory.apps;
        let names: std::collections::HashSet<_> = apps.iter().map(|a| a.name.as_str()).collect();
        let mut found = [0; 3];
        for name in &names {
            found[open_candidates(apps, name).len().min(2)] += 1
        }
        let [none, one, several] = found;
        println!(
            "{} names: {one} open, {several} are several apps, {none} are refused",
            names.len()
        );
        return;
    }
    hardware::arm();
    for said in session.split('|').map(str::trim) {
        if let Ok(seconds) = said.parse() {
            std::thread::sleep(Duration::from_secs(seconds));
            continue;
        }
        let cmd = spoken_settings::parse(said, &app.bar.prefs)
            .map(Command::Settings)
            .or_else(|| desktop::parse(said))
            .filter(|c| c.targets_installed_app(&app.known_apps()));
        use spoken_settings::Change::{UndoThat, WindowsDark};
        let cmd = match cmd {
            Some(
                cmd @ (Command::Open(_)
                | Command::Close(_)
                | Command::Quit(_)
                | Command::Minimize(_)
                | Command::Volume(..)
                | Command::Mute(..)
                | Command::PcVolume(..)
                | Command::PcMute(_)
                | Command::Media(_)
                | Command::Settings(WindowsDark(_) | UndoThat)),
            ) => cmd,
            other => {
                println!("“{said}”: not done here ({})", other.is_some());
                continue;
            }
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let began = Instant::now();
        app.carry_out(cmd, tx);
        let answer = rx.recv_timeout(Duration::from_secs(20));
        let ms = began.elapsed().as_millis();
        println!("“{said}”: {} ({ms} ms)", answer.unwrap_or_default());
        for quit in std::mem::take(&mut app.quits) {
            if let Some((_, Some(again))) = quit.join() {
                println!("  3 s later: {again}")
            }
        }
    }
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
    assert!(same_app(&apps[0], &apps[2]));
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
        QuitResolution::Immediate(msg) => assert!(msg.contains("More than one app"), "{msg}"),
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
        QuitResolution::Immediate(msg) => assert!(msg.contains("More than one app"), "{msg}"),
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
            .contains("Couldn’t confirm")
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
