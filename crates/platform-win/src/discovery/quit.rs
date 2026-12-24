//! Ending an app so that nothing is lost. It is asked the way its own close
//! button asks, then the way Windows asks before an update. Only an app that
//! sits in the tray is ended from outside: its icon says that it means to
//! stay, where any other app out of sight may be at work, and nobody can see
//! at what. It had time, said yes for itself, shows no sign of unsaved work
//! and did next to nothing meanwhile. The helpers that it started go with it, and no other process of the
//! program. Every wait has a limit, and looks at `stop` until the app has
//! been told that it ends.
use super::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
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
    /// Its windows are closed, and something of it still runs.
    Behind,
    /// Windows does not let this user end it.
    Denied,
    /// The person said stop.
    Stopped,
    /// Tests and proofs end nothing.
    Unarmed,
}

/// How long a window that was asked to close may stay before it is told. An
/// app that took its windows down gets as long to leave.
const CLOSING: Duration = Duration::from_secs(3);
/// A new dialog has to stand this long. Some apps show one for a moment
/// while they save by themselves.
const QUESTION: Duration = Duration::from_millis(150);
/// For what is forced, before it is ended.
const LEAVING: Duration = Duration::from_millis(1500);
/// For an app in the tray, before it is asked once more. It may be saving
/// there. Windows gives a Store app as long.
const SAVING: Duration = Duration::from_secs(5);
/// What a process that rests in the tray stays below in that time: bytes
/// written, and time it computed in units of 100 ns. On a PC with twelve of
/// them the most was 256 KB. A recorder of sound alone writes 900.
const WROTE: u64 = 512 * 1024;
const RAN: u64 = 10_000_000;
/// The same for one that is known to save nothing there.
const CHATTING: Duration = Duration::from_secs(1);
/// Closed, these go to the tray to stay, and what they hold is on a server.
const CHATS: [&str; 5] = [
    "discord",
    "discordptb",
    "discordcanary",
    "slack",
    "telegram",
];
/// For an app that was told that it ends now.
const TOLD: Duration = Duration::from_millis(300);
/// For the helpers of an app that has ended. They notice that themselves.
const HELPERS: Duration = Duration::from_secs(1);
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
    /// It listens for an icon in the tray. Only that tells an app that stays
    /// out of sight on purpose from one that is still at work there.
    icon: bool,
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
        let mut class = [0u16; 128];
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
        // Nobody can click it, so nobody closes it either. Every Tauri app has
        // one that carries its events, and is lost without it.
        let through = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|o| IsWindowVisible(o).as_bool());
        state.found.push(Top {
            window,
            pid,
            shown: IsWindowVisible(window).as_bool()
                && (sized || IsIconic(window).as_bool())
                && cloaked & DWM_CLOAKED_APP == 0
                && !through
                // The inside of a Store app. Its frame stands for it.
                && !matches!(
                    class.as_str(),
                    "tooltips_class32" | "Windows.UI.Core.CoreWindow"
                ),
            enabled: IsWindowEnabled(window).as_bool(),
            owned,
            dialog: owned || class == "#32770",
            // Of Electron and its kin, of Chromium, of Qt and of Tauri.
            icon: class.ends_with("_NotifyIconHostWindow")
                || matches!(
                    class.as_str(),
                    "Chrome_StatusTrayWindow" | "QTrayIconMessageWindowClass" | "tray_icon_app"
                ),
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
    let waits = all.iter().find(|t| t.shown && !t.enabled && !t.owned)?;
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

/// The processes that took a window down when they were told to close, and
/// went on. They are at work, however often somebody says quit.
static AT_WORK: Mutex<Vec<(u32, u64)>> = Mutex::new(vec![]);
fn at_work(key: &ProcessKey) -> bool {
    let all = AT_WORK.lock().unwrap_or_else(|e| e.into_inner());
    all.contains(&(key.0, key.1))
}
fn goes_on(key: &ProcessKey) {
    if chats(&key.2) {
        return;
    }
    let mut all = AT_WORK.lock().unwrap_or_else(|e| e.into_inner());
    if !all.contains(&(key.0, key.1)) {
        // Whoever was here first has long ended.
        if all.len() == 256 {
            all.remove(0);
        }
        all.push((key.0, key.1));
    }
}
fn chats(exe: &str) -> bool {
    CHATS.contains(&stem(Path::new(exe)).to_lowercase().as_str())
}
/// How long an app may still be at work behind the windows it hid.
fn patience(exe: &str) -> Duration {
    if chats(exe) {
        CHATTING
    } else {
        SAVING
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
    /// Only its own windows. The process that holds the frame of a Store app
    /// holds those of all others too.
    fn own(&self) -> Vec<Top> {
        let mut all = self.tops();
        all.retain(|t| self.live.iter().any(|(key, _)| key.0 == t.pid));
        all
    }
    /// Those that sit in the tray to stay: they have an icon there, and still
    /// have the window that they hid when they were told to close. `hid` are
    /// these windows. Without any the app was in the tray already.
    fn resting(&self, own: &[Top], hid: &[(usize, u32)]) -> HashSet<u32> {
        let of = |pid: u32| own.iter().filter(move |t| t.pid == pid);
        self.live
            .iter()
            .filter(|(key, _)| !at_work(key) && of(key.0).any(|t| t.icon))
            .filter(|(key, _)| hid.is_empty() || of(key.0).any(|t| hid.contains(&t.id())))
            .map(|(key, _)| key.0)
            .collect()
    }
    /// Remember who took down a window that was asked to close, and runs on.
    fn remember(&self, asked: &[(usize, u32)], now: &[Top]) {
        for (key, _) in &self.live {
            let mut mine = asked.iter().filter(|w| w.1 == key.0);
            if mine.any(|w| !now.iter().any(|t| t.id() == *w)) {
                goes_on(key)
            }
        }
    }
    /// What each process has written and computed so far. Chat programs are
    /// left out: what they do out of sight is nobody's work.
    fn worked(&self) -> Vec<(u32, u64, u64)> {
        let of = |h: &Process| {
            let mut io = IO_COUNTERS::default();
            unsafe { GetProcessIoCounters(h.0, &mut io) }.ok()?;
            Some((io.WriteTransferCount, crate::times(h.0).ok()?.1))
        };
        self.live
            .iter()
            .filter(|(key, _)| !chats(&key.2))
            .filter_map(|(key, h)| of(h).map(|(wrote, ran)| (key.0, wrote, ran)))
            .collect()
    }
    /// Whether one of them did more since then than an app at rest does.
    fn busy(&self, then: &[(u32, u64, u64)]) -> bool {
        self.worked().iter().any(|(pid, wrote, ran)| {
            then.iter().any(|(p, w, r)| {
                p == pid && (wrote.saturating_sub(*w) > WROTE || ran.saturating_sub(*r) > RAN)
            })
        })
    }
    /// Its windows are closed, and it still runs.
    fn behind(&self, asked: &[(usize, u32)]) -> Ending {
        let now = self.tops();
        self.remember(asked, &now);
        match now.iter().find(|t| t.shown) {
            Some(t) => stays(t.id()),
            None => Ending::Behind,
        }
    }
    /// Wait for the end of all of them. True once none is left. Nothing cuts
    /// this short: it is for an app that was told already.
    fn leaves(&mut self, limit: Duration) -> bool {
        let began = Instant::now();
        loop {
            if self.gone() {
                return true;
            }
            if began.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    /// The same while it can still be left as it is: a stop ends the wait, and
    /// so does a question that comes up. Nothing means that it still runs.
    fn waits(&mut self, before: &[Top], limit: Duration) -> Option<Ending> {
        let began = Instant::now();
        let mut since: Option<Instant> = None;
        loop {
            if self.gone() {
                return Some(Ending::Gone);
            }
            if self.stopped() {
                return Some(Ending::Stopped);
            }
            match question(before, &self.tops()) {
                None => since = None,
                Some(w) => {
                    if since.get_or_insert_with(Instant::now).elapsed() >= QUESTION {
                        return Some(Ending::Asks(Some(w)));
                    }
                }
            }
            if since.is_none() && began.elapsed() >= limit {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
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
    ask_to_end(targets, framed, command_of(targets), None, stop)
}
fn command_of(targets: &[ProcessKey]) -> Option<(&str, Vec<&str>)> {
    let steam = reg(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath");
    targets
        .iter()
        .find_map(|t| own_command(&t.2, steam.as_deref()).map(|arg| (t.2.as_str(), vec![arg])))
}
/// `hid` is the window that went out of sight just now, because it was told
/// to close.
fn ask_to_end(
    targets: &[ProcessKey],
    framed: &[(usize, u32)],
    own: Option<(&str, Vec<&str>)>,
    hid: Option<(usize, u32)>,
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
            // After that it knows and is still at it. Ending it now could
            // cost what it is saving.
            return app.waits(&before, OWN_COMMAND).unwrap_or(Ending::Runs);
        }
    }
    let mut hid: Vec<(usize, u32)> = hid.into_iter().collect();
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
            Look::Closed | Look::Hidden if !framed.is_empty() => {
                return app.waits(&before, SAVING).unwrap_or(Ending::Behind)
            }
            // Whoever took the windows down is at work or means to stay, and
            // the rest was never asked. None of them is ended from here.
            Look::Closed => {
                let ending = app.waits(&before, CLOSING);
                let asked: Vec<_> = asked.iter().map(Top::id).collect();
                return ending.unwrap_or_else(|| app.behind(&asked));
            }
            Look::Hidden => hid = asked.iter().map(Top::id).collect(),
        }
    }
    leave_the_tray(app, &before, &hid)
}
/// An app with nothing to see. Only what sits in the tray to stay is asked
/// once more, the way Windows asks every program before it signs out or
/// updates, and ended if it does not go. The rest may be at work.
fn leave_the_tray(mut app: Running, before: &[Top], hid: &[(usize, u32)]) -> Ending {
    let own = app.own();
    if own.iter().any(unsaved) {
        return Ending::Asks(None);
    }
    // One window may be gone while another one only hides.
    app.remember(hid, &own);
    let resting = app.resting(&own, hid);
    if resting.is_empty() && hid.is_empty() {
        return if app.live.iter().any(|(key, _)| at_work(key)) {
            Ending::Behind
        } else {
            Ending::Unasked
        };
    }
    let then = app.worked();
    // Some hide first and then save. Nothing was told yet, so all of it can
    // still be left as it is.
    let time = app
        .live
        .iter()
        .filter(|(key, _)| resting.contains(&key.0))
        .map(|(key, _)| patience(&key.2))
        .max()
        .unwrap_or(CLOSING);
    if let Some(ending) = app.waits(before, time) {
        return ending;
    }
    if let Some(t) = app.tops().iter().find(|t| t.shown) {
        return stays(t.id());
    }
    let mut windows = app.own();
    if windows.iter().any(unsaved) {
        return Ending::Asks(None);
    }
    app.remember(hid, &windows);
    let mut ready = app.resting(&windows, hid);
    ready.retain(|pid| resting.contains(pid));
    // It says yes to Windows even while it records or downloads.
    if ready.is_empty() || app.busy(&then) {
        return app.behind(hid);
    }
    windows.retain(|t| ready.contains(&t.pid));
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
    if refused.is_none() && app.stopped() {
        refused = Some(Ending::Stopped);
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
    // From the first word on it goes through to the end. An app that was told
    // that it ends may be half shut down already.
    for t in &told {
        if app.gone() {
            return Ending::Gone;
        }
        // Still saving: it may take its time, and is not ended meanwhile.
        if matches!(send(t, WM_ENDSESSION, true, 2000), Said::Silent) {
            return if app.leaves(CLOSING) {
                Ending::Gone
            } else {
                Ending::Behind
            };
        }
    }
    if app.leaves(TOLD) {
        return Ending::Gone;
    }
    if let Some(ending) = shown(&app) {
        return ending;
    }
    // One that takes its windows down now is on its way out by itself.
    let now = app.tops();
    let leaving = |(key, _): &(ProcessKey, Process)| {
        let mut mine = told.iter().filter(|t| t.pid == key.0 && !chats(&key.2));
        mine.any(|t| !now.iter().any(|n| n.window == t.window))
    };
    if app.live.iter().any(leaving) {
        let told: Vec<_> = told.iter().map(Top::id).collect();
        return if app.leaves(CLOSING) {
            Ending::Gone
        } else {
            app.behind(&told)
        };
    }
    ready.retain(|pid| told.iter().any(|t| t.pid == *pid));
    // What they started goes with them. Not one that has or had a window: it
    // was not asked, and may be at work.
    let now = app.tops();
    let helper = |pid: &u32| !before.iter().chain(&now).any(|t| t.pid == *pid);
    let pids: Vec<u32> = app.live.iter().map(|(key, _)| key.0).collect();
    let theirs: HashSet<u32> = started_by(&pids)
        .iter()
        .filter(|chain| chain.iter().any(|(pid, _)| ready.contains(pid)))
        .map(|chain| chain[0].0)
        .filter(helper)
        .collect();
    let mut left = Ending::Gone;
    let mut finish = |app: &Running, whom: &HashSet<u32>| {
        for (target, h) in app.live.iter().filter(|(key, _)| whom.contains(&key.0)) {
            match end(target, h) {
                Checked::Exited | Checked::Mismatch => {}
                Checked::Denied => left = Ending::Denied,
                Checked::Live(_) => left = Ending::Runs,
            }
        }
    };
    finish(&app, &ready);
    // Its helpers go by themselves once it is gone, or are ended after it.
    if app.leaves(HELPERS) {
        return Ending::Gone;
    }
    finish(&app, &theirs);
    if left == Ending::Gone && !app.gone() {
        return Ending::Behind;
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
/// to go, and is asked to end like any other. One that took its window down
/// is closed, and left to what it still does. `app` names its processes, and
/// is asked once the window is gone. None are left, or none may be ended: then the
/// window was all there is to close.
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
    if framed_window(window) {
        return Closing::App;
    }
    let app = app();
    if app.is_empty() {
        return Closing::App;
    }
    if has_window(&app) {
        return Closing::Window;
    }
    let own = command_of(&app);
    if ending == Ending::Gone && own.is_none() {
        // A quit that follows leaves it to its work as well.
        app.iter().filter(|key| key.0 == window.1).for_each(goes_on);
        return Closing::App;
    }
    let hid = (ending == Ending::Hid).then_some(window);
    match ask_to_end(&app, &[], own, hid, stop) {
        Ending::Gone => Closing::App,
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
