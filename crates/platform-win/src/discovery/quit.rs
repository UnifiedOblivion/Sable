//! Ending an app so that nothing is lost. It is asked the way its own close
//! button asks, then the way Windows asks before an update. Only what
//! answered, has nothing left to see and shows no sign of unsaved work is
//! ended from outside. Every wait has a limit and looks at `stop`.
use super::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::Win32::System::Shutdown::ShutdownBlockReasonQuery;

/// A process to end: its id, when it started, and its program. Windows gives
/// an id out again once its process is gone, so all three have to fit.
pub type ProcessKey = (u32, u64, String);

/// How it went when an app was asked to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// Nothing of it runs any more. For one window: it is closed.
    Gone,
    /// The window only went out of sight, and the app stays.
    Hid,
    /// It asks something first, or answered that it cannot end now. It was
    /// left as it is. With it the window to bring forward, if one is shown.
    Asks(Option<(usize, u32)>),
    /// A window of it stays, and nothing tells from outside why.
    Stays((usize, u32)),
    /// It takes no messages, so nobody knows what it would lose.
    Silent,
    /// It has no window, so it could not be asked.
    Unasked,
    /// It was asked and is still running.
    Runs,
    /// Windows does not let this user end it.
    Denied,
    /// The person said stop.
    Stopped,
    /// Tests and proofs end nothing.
    Unarmed,
}

/// How long a window that was asked to close may stay before it is told.
const CLOSING: Duration = Duration::from_secs(3);
/// A new dialog has to stand this long. Some apps show one for a moment
/// while they save by themselves.
const QUESTION: Duration = Duration::from_millis(150);
/// For an app that took its windows down, before it is asked once more.
const LEAVING: Duration = Duration::from_millis(1500);
/// Before an app that took its windows down is ended from outside. It may be
/// saving behind them. Windows gives a Store app as long.
const SAVING: Duration = Duration::from_secs(5);
/// For an app in the tray, after it was told that it ends now.
const TRAY: Duration = Duration::from_millis(300);
/// For the command an app has of its own. Steam takes up to ten seconds.
const OWN_COMMAND: Duration = Duration::from_secs(10);

enum Checked {
    Live(Process),
    Exited,
    Denied,
    Mismatch,
}
/// Whether this is still the very process that was named, and may be ended.
fn verify((pid, birth, exe): &ProcessKey) -> Checked {
    let (pid, birth) = (*pid, *birth);
    let own_pid = unsafe { GetCurrentProcessId() };
    if pid == 0 || pid == own_pid || birth == 0 || is_protected_process(exe) {
        return Checked::Denied;
    }
    let Some(session) = process_session_id(pid) else {
        return Checked::Exited;
    };
    if session == 0 || process_session_id(own_pid) != Some(session) {
        return Checked::Mismatch;
    }
    let h = match unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
    } {
        Ok(h) => Process(h),
        Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Checked::Exited,
        Err(_) => return Checked::Denied,
    };
    // A failed read of a process that has just ended is no refusal.
    let refused = || {
        if exited(&h) {
            Checked::Exited
        } else {
            Checked::Denied
        }
    };
    if exited(&h) {
        return Checked::Exited;
    }
    match crate::times(h.0) {
        Ok((actual, ..)) if actual == birth => {}
        Ok(_) => return Checked::Mismatch,
        Err(_) => return refused(),
    }
    let mut buf = [0u16; 2048];
    let mut n = buf.len() as u32;
    match unsafe {
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
    } {
        Ok(()) if norm(&wide(&buf[..n as usize])) == norm(exe) => Checked::Live(h),
        Ok(()) => Checked::Mismatch,
        Err(_) => refused(),
    }
}
fn exited(h: &Process) -> bool {
    unsafe { WaitForSingleObject(h.0, 0) == WAIT_OBJECT_0 }
}
/// End one process from outside. It is checked once more right before.
fn end(target: &ProcessKey, known: &Process) -> Checked {
    match verify(target) {
        Checked::Live(_) => {}
        other => return other,
    }
    let opened = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, target.0) };
    let Ok(h) = opened.map(Process) else {
        return if exited(known) {
            Checked::Exited
        } else {
            Checked::Denied
        };
    };
    let told = unsafe { TerminateProcess(h.0, 0) }.is_ok();
    if unsafe { WaitForSingleObject(h.0, if told { 1000 } else { 0 }) } == WAIT_OBJECT_0 {
        Checked::Exited
    } else if told {
        Checked::Live(h)
    } else {
        Checked::Denied
    }
}

/// One top window of an app, as it stands at one look.
#[derive(Clone, Copy, Debug)]
struct Top {
    window: HWND,
    pid: u32,
    /// The person can see it, or would on another desktop of theirs.
    shown: bool,
    enabled: bool,
    /// It belongs to another window, and that one can be seen. Some programs
    /// hang all their windows on one that is never shown.
    owned: bool,
    /// Owned, or a plain Windows dialog.
    dialog: bool,
    /// Clicks go through it, so it never waits for one.
    through: bool,
}
impl Top {
    fn id(&self) -> (usize, u32) {
        (self.window.0 as usize, self.pid)
    }
}
struct Tops<'a> {
    pids: &'a HashSet<u32>,
    framed: &'a [(usize, u32)],
    found: Vec<Top>,
}
/// Every top window of these processes, seen or not, and the frames that
/// Windows holds for a Store app.
fn tops(pids: &HashSet<u32>, framed: &[(usize, u32)]) -> Vec<Top> {
    unsafe extern "system" fn each(window: HWND, l: LPARAM) -> BOOL {
        // Lives on the stack of the call to EnumWindows below.
        let state = &mut *(l.0 as *mut Tops);
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if !state.pids.contains(&pid) && !state.framed.contains(&(window.0 as usize, pid)) {
            return BOOL(1);
        }
        let mut area = RECT::default();
        let mut class = [0u16; 32];
        let mut cloaked = 0u32;
        let _ = GetWindowRect(window, &mut area);
        let n = GetClassNameW(window, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        // Windows puts these into any program that takes text. They answer
        // for Windows, and nothing the program holds.
        if matches!(class.as_str(), "IME" | "MSCTFIME UI") {
            return BOOL(1);
        }
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let sized = area.right > area.left && area.bottom > area.top;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|o| IsWindowVisible(o).as_bool());
        state.found.push(Top {
            window,
            pid,
            shown: IsWindowVisible(window).as_bool()
                && (sized || IsIconic(window).as_bool())
                && cloaked & DWM_CLOAKED_APP == 0
                // The inside of a Store app. Its frame stands for it.
                && !matches!(
                    class.as_str(),
                    "tooltips_class32" | "Windows.UI.Core.CoreWindow"
                ),
            enabled: IsWindowEnabled(window).as_bool(),
            owned,
            dialog: owned || class == "#32770",
            through: GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0,
        });
        BOOL(1)
    }
    let mut state = Tops {
        pids,
        framed,
        found: vec![],
    };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM((&raw mut state) as isize));
    }
    state.found
}
/// A window that waits for an answer to another one names that one.
fn asking(of: &Top, all: &[Top]) -> (usize, u32) {
    let popup = unsafe { GetLastActivePopup(of.window) };
    // Windows names the window itself where its question was never active.
    all.iter()
        .find(|t| t.window == popup && t.window != of.window && t.shown)
        .or_else(|| all.iter().find(|t| t.shown && t.enabled && t.dialog))
        .unwrap_or(of)
        .id()
}
/// A question that stood already before anything was asked.
fn standing(all: &[Top]) -> Option<(usize, u32)> {
    let waits = all
        .iter()
        .find(|t| t.shown && !t.enabled && !t.through && !t.owned)?;
    all.iter()
        .any(|t| t.shown && t.enabled && t.pid == waits.pid)
        .then(|| asking(waits, all))
}
/// A question that came up since: a dialog that was not there, or a window
/// that no longer takes the pointer.
fn question(before: &[Top], now: &[Top]) -> Option<(usize, u32)> {
    now.iter().filter(|t| t.shown).find_map(|t| {
        match before.iter().find(|b| b.window == t.window && b.shown) {
            Some(b) => (b.enabled && !t.enabled).then(|| asking(t, now)),
            None => t.dialog.then(|| t.id()),
        }
    })
}
/// Work that would be lost, as a program tells it without being asked: the
/// reason it gives Windows not to shut down, or the mark in its title.
fn unsaved(t: &Top) -> bool {
    let mut text = [0u16; 256];
    let mut n = text.len() as u32;
    unsafe {
        if ShutdownBlockReasonQuery(t.window, Some(PWSTR(text.as_mut_ptr())), &mut n).is_ok() {
            return true;
        }
        let n = GetWindowTextW(t.window, &mut text).max(0) as usize;
        String::from_utf16_lossy(&text[..n])
            .trim_start()
            .starts_with(['*', '●'])
    }
}

/// The processes of an app that still run.
struct Running<'a> {
    live: Vec<(ProcessKey, Process)>,
    framed: &'a [(usize, u32)],
    stop: &'a AtomicBool,
}
impl Running<'_> {
    fn gone(&mut self) -> bool {
        self.live.retain(|(_, h)| !exited(h));
        self.live.is_empty()
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    fn tops(&self) -> Vec<Top> {
        let pids = self.live.iter().map(|(t, _)| t.0).collect();
        tops(&pids, self.framed)
    }
    /// Wait for the end of all of them. True once none is left.
    fn leaves(&mut self, limit: Duration) -> bool {
        let began = Instant::now();
        loop {
            if self.gone() {
                return true;
            }
            if self.stopped() || began.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
enum Look {
    Gone,
    Asks((usize, u32)),
    /// The windows are there and out of sight: the app went to the tray.
    Hidden,
    /// The windows are no more. The app may be on its way out.
    Closed,
    Stays((usize, u32)),
    Stopped,
}
/// Look after windows that were asked to close until it is clear what comes
/// of it. With `any`, no other window of the app may be left to see either.
fn look(
    before: &[Top],
    asked: &[Top],
    any: bool,
    stop: &AtomicBool,
    mut now: impl FnMut() -> Option<Vec<Top>>,
) -> Look {
    let began = Instant::now();
    let mut since: Option<Instant> = None;
    let mut unseen = false;
    loop {
        let Some(all) = now() else {
            return Look::Gone;
        };
        if stop.load(Ordering::Acquire) {
            return Look::Stopped;
        }
        let of = |t: &Top| asked.iter().any(|a| a.window == t.window);
        if let Some(window) = question(before, &all) {
            if since.get_or_insert_with(Instant::now).elapsed() >= QUESTION {
                return Look::Asks(window);
            }
        } else {
            since = None;
            match all.iter().find(|t| t.shown && (any || of(t))) {
                Some(t) if began.elapsed() >= CLOSING => return Look::Stays(t.id()),
                Some(_) => unseen = false,
                None if !all.iter().any(of) => return Look::Closed,
                // A window is out of sight for a moment before it is no
                // more. Two looks tell that from the tray.
                None if unseen => return Look::Hidden,
                None => unseen = true,
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

enum Said {
    Yes,
    No,
    /// The window went away meanwhile.
    Left,
    Silent,
}
fn send(t: &Top, message: u32, on: bool, limit: u32) -> Said {
    let mut answer = 0usize;
    let heard = unsafe {
        SendMessageTimeoutW(
            t.window,
            message,
            WPARAM(on as usize),
            LPARAM(ENDSESSION_CLOSEAPP as isize),
            SMTO_ABORTIFHUNG,
            limit,
            Some(&mut answer),
        )
    }
    .0 != 0;
    match heard {
        true if answer != 0 => Said::Yes,
        true => Said::No,
        false if unsafe { IsWindow(Some(t.window)) }.as_bool() => Said::Silent,
        false => Said::Left,
    }
}

/// The command a program has to end itself. Steam and OneDrive finish their
/// work with it, and only hide when they are closed.
fn own_command(exe: &str, steam: Option<&str>) -> Option<&'static str> {
    let exe = norm(exe);
    if steam.is_some_and(|dir| exe == format!(r"{}\steam.exe", norm(dir).trim_end_matches('\\'))) {
        return Some("-shutdown");
    }
    [
        r"\microsoft onedrive\onedrive.exe",
        r"\microsoft\onedrive\onedrive.exe",
    ]
    .iter()
    .any(|end| exe.ends_with(end))
    .then_some("/shutdown")
}

/// Ask an app to end, and look after it until it has. Nothing with an open
/// question or a sign of unsaved work is ever ended by this. `framed` are its
/// windows that Windows holds for it, as it does for Store apps.
pub fn quit_app(targets: &[ProcessKey], framed: &[(usize, u32)], stop: &AtomicBool) -> Ending {
    if !hardware::armed() {
        return Ending::Unarmed;
    }
    ask_to_end(targets, framed, command_of(targets), false, stop)
}
fn command_of(targets: &[ProcessKey]) -> Option<(&str, Vec<&str>)> {
    let steam = reg(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath");
    targets
        .iter()
        .find_map(|t| own_command(&t.2, steam.as_deref()).map(|arg| (t.2.as_str(), vec![arg])))
}
/// `closed` says that its window is gone already and it may be on its way out.
fn ask_to_end(
    targets: &[ProcessKey],
    framed: &[(usize, u32)],
    own: Option<(&str, Vec<&str>)>,
    mut closed: bool,
    stop: &AtomicBool,
) -> Ending {
    let mut app = Running {
        live: vec![],
        framed,
        stop,
    };
    let mut denied = false;
    for t in targets {
        match verify(t) {
            Checked::Live(h) => app.live.push((t.clone(), h)),
            Checked::Denied => denied = true,
            Checked::Exited | Checked::Mismatch => {}
        }
    }
    if app.live.is_empty() {
        return if denied { Ending::Denied } else { Ending::Gone };
    }
    let before = app.tops();
    if let Some(window) = standing(&before) {
        return Ending::Asks(Some(window));
    }
    if let Some((exe, args)) = own {
        if std::process::Command::new(exe).args(args).spawn().is_ok() {
            let began = Instant::now();
            let mut since: Option<Instant> = None;
            while began.elapsed() < OWN_COMMAND {
                if app.gone() {
                    return Ending::Gone;
                }
                if app.stopped() {
                    return Ending::Stopped;
                }
                match question(&before, &app.tops()) {
                    None => since = None,
                    Some(w) => {
                        if since.get_or_insert_with(Instant::now).elapsed() >= QUESTION {
                            return Ending::Asks(Some(w));
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            // It knows and is still at it. Ending it now could cost what it
            // is saving.
            return Ending::Runs;
        }
    }
    if before.is_empty() {
        return Ending::Unasked;
    }
    // Its own close button, for each window that stands for itself.
    let asked: Vec<Top> = before
        .iter()
        .filter(|t| t.shown && !t.owned)
        .copied()
        .collect();
    for t in &asked {
        unsafe {
            let _ = PostMessageW(Some(t.window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    if !asked.is_empty() {
        let seen = look(&before, &asked, true, stop, || {
            (!app.gone()).then(|| app.tops())
        });
        match seen {
            Look::Gone => return Ending::Gone,
            Look::Asks(window) => return Ending::Asks(Some(window)),
            Look::Stopped => return Ending::Stopped,
            Look::Stays(window) => return stays(window),
            // Windows ends a Store app itself, and does not let it listen
            // meanwhile.
            Look::Closed if !framed.is_empty() => {
                return if app.leaves(SAVING) {
                    Ending::Gone
                } else if app.stopped() {
                    Ending::Stopped
                } else {
                    Ending::Runs
                }
            }
            Look::Closed => {
                if app.leaves(LEAVING) {
                    return Ending::Gone;
                }
                closed = true;
            }
            Look::Hidden => {}
        }
    }
    ask_as_windows(app, &before, closed)
}
/// The second question, for an app with nothing left to see. Windows asks
/// the same of every program before it signs out or updates.
fn ask_as_windows(mut app: Running, before: &[Top], closed: bool) -> Ending {
    // Only its own windows. The process that holds the frame of a Store app
    // holds those of all others too.
    let mut windows = app.tops();
    windows.retain(|t| app.live.iter().any(|(key, _)| key.0 == t.pid));
    if windows.iter().any(unsaved) {
        return Ending::Asks(None);
    }
    let mut told = vec![];
    let mut refused = None;
    for t in &windows {
        if app.stopped() {
            refused = Some(Ending::Stopped);
            break;
        }
        match send(t, WM_QUERYENDSESSION, false, 1000) {
            Said::Yes => told.push(*t),
            Said::Left => {}
            Said::No => {
                told.push(*t);
                refused = Some(Ending::Asks(None));
                break;
            }
            Said::Silent => {
                refused = Some(Ending::Silent);
                break;
            }
        }
    }
    let shown = |app: &Running| {
        let now = app.tops();
        question(before, &now).map_or_else(
            || now.iter().find(|t| t.shown).map(|t| Ending::Stays(t.id())),
            |w| Some(Ending::Asks(Some(w))),
        )
    };
    if let Some(ending) = refused {
        // It stays, and hears that it does.
        for t in &told {
            send(t, WM_ENDSESSION, false, 200);
        }
        return match ending {
            Ending::Stopped => ending,
            _ => shown(&app).unwrap_or(ending),
        };
    }
    for t in &told {
        if app.gone() {
            return Ending::Gone;
        }
        if app.stopped() {
            return Ending::Stopped;
        }
        // Still saving: it may take its time, and is not ended meanwhile.
        if matches!(send(t, WM_ENDSESSION, true, 2000), Said::Silent) {
            return if app.leaves(CLOSING) {
                Ending::Gone
            } else {
                Ending::Silent
            };
        }
    }
    // One in the tray has said that it is ready. One that took its windows
    // down by itself is at work, and nobody can see at what.
    if app.leaves(if closed { SAVING } else { TRAY }) {
        return Ending::Gone;
    }
    if app.stopped() {
        return Ending::Stopped;
    }
    if let Some(ending) = shown(&app) {
        return ending;
    }
    let mut left = Ending::Gone;
    for (target, h) in &app.live {
        match end(target, h) {
            Checked::Exited | Checked::Mismatch => {}
            Checked::Denied => left = Ending::Denied,
            Checked::Live(_) => left = Ending::Runs,
        }
    }
    left
}
/// A window that stays: whether its program still listens at all.
fn stays((raw, pid): (usize, u32)) -> Ending {
    let mut answer = 0usize;
    let window = HWND(raw as _);
    let heard = unsafe {
        SendMessageTimeoutW(
            window,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            300,
            Some(&mut answer),
        )
    };
    if heard.0 == 0 && unsafe { IsWindow(Some(window)) }.as_bool() {
        Ending::Silent
    } else {
        Ending::Stays((raw, pid))
    }
}

/// Close one window and look after it. The app itself is left to run.
pub fn close_and_look(window: (usize, u32), stop: &AtomicBool) -> Ending {
    if !hardware::armed() {
        return Ending::Unarmed;
    }
    close_one(window, stop)
}
fn close_one(window: (usize, u32), stop: &AtomicBool) -> Ending {
    if !window_ok(window.0, window.1) {
        return Ending::Gone;
    }
    // One process holds the frames of every Store app. Only this one counts.
    let pids = if framed_window(window) {
        HashSet::new()
    } else {
        HashSet::from([window.1])
    };
    let before = tops(&pids, &[window]);
    let Some(own) = before.iter().find(|t| t.id() == window).copied() else {
        return Ending::Gone;
    };
    if !own.enabled {
        return Ending::Asks(Some(asking(&own, &before)));
    }
    if unsafe { PostMessageW(Some(own.window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_err() {
        return Ending::Denied;
    }
    match look(&before, &[own], false, stop, || {
        Some(tops(&pids, &[window]))
    }) {
        Look::Gone | Look::Closed => Ending::Gone,
        Look::Hidden => Ending::Hid,
        Look::Asks(w) => Ending::Asks(Some(w)),
        Look::Stopped => Ending::Stopped,
        Look::Stays(w) => stays(w),
    }
}
/// What came of closing an app by the window it has open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// The window is gone. The app has another one to be seen.
    Window,
    /// The window is gone, and the app with it.
    App,
    /// It was left as it is, and this is why.
    Left(Ending),
}
/// Close the window of an app. One that then only sits in the tray was meant
/// to go, and is asked to end like any other. `app` names its processes, and
/// is asked once the window is gone. None are left, or none may be ended:
/// then the window was all there is to close.
pub fn close_app(
    window: (usize, u32),
    app: impl FnOnce() -> Vec<ProcessKey>,
    stop: &AtomicBool,
) -> Closing {
    if !hardware::armed() {
        return Closing::Left(Ending::Unarmed);
    }
    close_with_app(window, app, stop)
}
fn close_with_app(
    window: (usize, u32),
    app: impl FnOnce() -> Vec<ProcessKey>,
    stop: &AtomicBool,
) -> Closing {
    let ending = close_one(window, stop);
    if !matches!(ending, Ending::Gone | Ending::Hid) {
        return Closing::Left(ending);
    }
    // Windows itself ends a Store app a moment after its window.
    if ending == Ending::Gone && framed_window(window) {
        return Closing::App;
    }
    let app = app();
    if app.is_empty() {
        return Closing::App;
    }
    if has_window(&app) {
        return Closing::Window;
    }
    if ending == Ending::Gone && leaves_by_itself(&app, stop) {
        return Closing::App;
    }
    let closed = ending == Ending::Gone;
    match ask_to_end(&app, &[], command_of(&app), closed, stop) {
        Ending::Gone => Closing::App,
        // The window was closed, and nothing else of the app can be asked.
        Ending::Unasked if closed => Closing::App,
        other => Closing::Left(other),
    }
}
/// Whether Windows holds this window for a Store app.
pub fn framed_window((_, pid): (usize, u32)) -> bool {
    lineage(&[pid])
        .first()
        .and_then(|l| l.first())
        .is_some_and(|p| stem(Path::new(&p.path)).eq_ignore_ascii_case("applicationframehost"))
}
/// Whether the person can still see a window of these processes.
fn has_window(targets: &[ProcessKey]) -> bool {
    let pids = targets.iter().map(|t| t.0).collect();
    tops(&pids, &[]).iter().any(|t| t.shown)
}
/// Whether these processes end by themselves shortly after their windows.
fn leaves_by_itself(targets: &[ProcessKey], stop: &AtomicBool) -> bool {
    let live = targets
        .iter()
        .filter_map(|t| match verify(t) {
            Checked::Live(h) => Some((t.clone(), h)),
            _ => None,
        })
        .collect();
    let mut app = Running {
        live,
        framed: &[],
        stop,
    };
    app.leaves(LEAVING)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuitReport {
    pub matched: usize,
    pub exited: usize,
    pub denied: usize,
    pub still_running: usize,
}
/// What "force quit" means, after the person said yes to losing what is not
/// saved: close all windows of the verified targets, wait briefly, then end
/// what is left. Never Sable or a protected Windows process.
pub fn terminate_verified_processes(targets: &[ProcessKey]) -> QuitReport {
    if !hardware::armed() {
        return QuitReport::default();
    }
    force(targets)
}
fn force(targets: &[ProcessKey]) -> QuitReport {
    let mut report = QuitReport::default();
    let own_pid = unsafe { GetCurrentProcessId() };
    let stop = AtomicBool::new(false);
    let mut app = Running {
        live: vec![],
        framed: &[],
        stop: &stop,
    };
    for t in targets {
        if t.0 == 0 || t.0 == own_pid || is_protected_process(&t.2) {
            continue;
        }
        report.matched += 1;
        match verify(t) {
            Checked::Live(h) => app.live.push((t.clone(), h)),
            Checked::Exited | Checked::Mismatch => report.exited += 1,
            Checked::Denied => report.denied += 1,
        }
    }
    let asked = app.live.len();
    for t in app.tops().iter().filter(|t| !t.owned) {
        unsafe {
            let _ = PostMessageW(Some(t.window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    app.leaves(LEAVING);
    report.exited += asked - app.live.len();
    for (target, h) in &app.live {
        match end(target, h) {
            Checked::Exited | Checked::Mismatch => report.exited += 1,
            Checked::Denied => report.denied += 1,
            Checked::Live(_) => report.still_running += 1,
        }
    }
    report
}

#[cfg(test)]
mod tests;
