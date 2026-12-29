use super::*;
use std::cell::Cell;
use windows::{
    core::{w, HSTRING},
    Win32::{
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::Shell::*,
    },
};
pub const WEATHER_READY: u32 = WM_APP + 31;
pub const CLOCK_CHANGED: u32 = WM_APP + 67;
pub const UPDATE_READY: u32 = WM_APP + 45;
pub const FILES_READY: u32 = WM_APP + 13;
pub const OPEN_FAILED: u32 = WM_APP + 76;
pub const WINDOWS_PROMPT: u32 = WM_APP + 77;
pub const HARDWARE_READY: u32 = WM_APP + 14;
pub const HARDWARE_DONE: u32 = WM_APP + 15;
pub const CONTROL_READY: u32 = WM_APP + 12;
pub const CANCEL_CAPTURE: u32 = WM_APP + 9;
pub const PIN_DROP: u32 = WM_APP + 10;
pub const PIN_OVER: u32 = WM_APP + 11;
pub const ICON_READY: u32 = WM_APP + 6;
pub const RESCAN: u32 = WM_APP + 7;
pub const CATALOG_READY: u32 = WM_APP + 8;
pub const TRAY: u32 = WM_APP + 1;
pub const WEB_MESSAGE: u32 = WM_APP + 4;
pub const SETTINGS_READY: u32 = WM_APP + 5;
pub const REFLOW: u32 = WM_APP + 2;
pub const LEAVE: u32 = 0x2a3;
pub const LOST: u32 = WM_APP + 3;
/// The Recycle Bin changed, as the loop hears of it.
pub const BIN_CHANGED: u32 = WM_APP + 16;
/// The shell's own report that the bin changed, sent to a window. Each
/// one holds memory the shell shared for it, so the window takes it where
/// it arrives and passes on only the fact.
pub const BIN_NOTIFY: u32 = WM_APP + 22;
/// A count of the bin, a read of the drives and network, or a delete is done.
pub const BIN_READY: u32 = WM_APP + 17;
pub const SYSTEM_READY: u32 = WM_APP + 18;
/// The system volume, its mute state or the default output changed.
pub const VOLUME_CHANGED: u32 = WM_APP + 19;
/// A window moved to or from full screen without the focus changing.
pub const COVER_CHANGED: u32 = WM_APP + 21;
/// Files came over a Notch, or left it: `wparam` is 1 or 0.
pub const SHELF_OVER: u32 = WM_APP + 23;
/// Files were let go on a Notch.
pub const SHELF_DROP: u32 = WM_APP + 24;
/// A worker has something for the Shelf: a saved capture, a picture, a text.
pub const ARTIFACT_READY: u32 = WM_APP + 25;
/// The capture overlay or a pinned capture has something to say.
pub const CAPTURE_EVENT: u32 = WM_APP + 26;
/// The voice pipeline has a state transition, transcript, note, or notice.
pub const VOICE_EVENT: u32 = WM_APP + 27;
/// The out-of-process screen recorder (`--record-host`) sent an IPC event.
pub const RECORD_EVENT: u32 = WM_APP + 28;
/// The on-demand annotation editor (`--editor-host`) sent an IPC event.
pub const EDITOR_EVENT: u32 = WM_APP + 29;
/// The lightweight `WH_KEYBOARD_LL` chord engine posted a chord or capture event.
pub const CHORD_EVENT: u32 = WM_APP + 30;
/// Explorer made its taskbar anew: it restarted, or started after Sable.
pub const TASKBAR_CREATED: u32 = WM_APP + 68;
/// The desktop went out of sight or came back, or energy saver changed.
/// `wparam` is the change as `seen::Change::code` gives it.
pub const SEEN_CHANGED: u32 = WM_APP + 69;
/// The number Windows gives the message it sends every top-level window
/// when Explorer has made its taskbar.
fn taskbar_created() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}
const CLASS: windows::core::PCWSTR = w!("Sable.Native");
thread_local! {pub static STYLE_CHANGES:Cell<u32>=const{Cell::new(0)};}
/// Where the pointer can land on one of the shell's windows. Everything
/// outside it is passed to the window underneath.
pub enum Region {
    /// The Notch: the outline of its island at this size.
    Notch {
        size: (f32, f32),
        float: f32,
        shoulders: NotchShoulder,
        chips: Option<island::VoiceTargets>,
    },
    /// The Dock panel, plus a separate hit area over each raised tile.
    Dock {
        left: f32,
        right: f32,
        top: f32,
        bottom: f32,
    },
    /// Search's panel, which is only its field while it opens compact.
    Search { height: f32 },
    /// A menu's card.
    Menu { top: f32, height: f32, live: bool },
    /// A card to read, in the menu's window. While `live` the pointer may
    /// rest on it. A click there never brings the window to the front.
    Card { top: f32, height: f32, live: bool },
    /// The Side Notch's plate: its tab, or its open panel.
    Side { x: f32, y: f32, w: f32, h: f32 },
}
struct Hold {
    win: HWND,
    bounds: RECT,
    scale: f32,
    region: Region,
    caps: Vec<(f32, f32, f32)>,
    /// The Notch's shape, kept so a hit test builds nothing.
    island: Option<Box<Island>>,
}
thread_local! {
    /// One entry for each window of the shell, by window. Each display has
    /// a Dock and a Notch of its own, so the place in a list says nothing.
    static HOLDS: std::cell::RefCell<Vec<Hold>> = const { std::cell::RefCell::new(Vec::new()) };
    /// A display change is waiting to be laid out. Every window hears of
    /// one change. Only the first asks for the layout.
    static REFLOWING: Cell<bool> = const { Cell::new(false) };
    /// Explorer has made its taskbar anew, and the shell has not put its
    /// own part back. Every window hears of that too.
    static RESTARTED: Cell<bool> = const { Cell::new(false) };
    /// A drive has come. Jobs that change files may have waited for it.
    static DRIVE_CAME: Cell<bool> = const { Cell::new(false) };
    /// What Windows has told of the display, the lock and energy saver, and
    /// the loop has not taken yet.
    static TOLD: std::cell::RefCell<Vec<seen::Change>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Whether a drive has come since this was last asked.
pub fn drive_came() -> bool {
    DRIVE_CAME.take()
}
/// The changes behind `SEEN_CHANGED`, oldest first. They wait here and not in
/// the message, which a menu's own loop may throw away.
pub fn told() -> Vec<seen::Change> {
    TOLD.take()
}
pub fn update_dock_hit(win: HWND, bounds: RECT, scale: f32, d: &Dock) {
    let l = d.layout();
    update_hit(
        win,
        bounds,
        scale,
        Region::Dock {
            left: l.left,
            right: l.right,
            top: l.top,
            bottom: dock::FLOOR + d.bottom_offset(),
        },
    );
    HOLDS.with_borrow_mut(|holds| {
        if let Some(hold) = holds.iter_mut().find(|h| h.win == win) {
            let half_gap = d.metrics().gap * 0.5;
            hold.caps.clear();
            for slot in l.slots.iter().filter(|s| s.y < l.top) {
                hold.caps.push((slot.x, slot.size * 0.5 + half_gap, slot.y));
            }
        }
    });
}
pub fn notch_region(island: &Island) -> Region {
    Region::Notch {
        size: island.surface_size(),
        float: island.float.x,
        shoulders: island.shoulders,
        chips: island.voice_targets(),
    }
}
/// Say where a window is and what part of it takes the pointer.
pub fn update_hit(win: HWND, bounds: RECT, scale: f32, region: Region) {
    HOLDS.with_borrow_mut(|holds| {
        let at = holds.iter().position(|h| h.win == win).unwrap_or_else(|| {
            holds.push(Hold {
                win,
                bounds,
                scale,
                region: Region::Search {
                    height: launcher::HEIGHT,
                },
                caps: vec![],
                island: None,
            });
            holds.len() - 1
        });
        let hold = &mut holds[at];
        hold.bounds = bounds;
        hold.scale = scale;
        if let Region::Notch {
            size,
            float,
            shoulders,
            ..
        } = region
        {
            let shape = hold.island.get_or_insert_with(Default::default);
            shape.shoulders = shoulders;
            shape.size.0 = Spring::new(size.0);
            shape.size.1 = Spring::new(size.1);
            shape.float = Spring::new(float)
        }
        hold.region = region
    })
}
/// The pass has run: the next display change asks for one again.
pub fn reflowed() {
    REFLOWING.set(false)
}
/// A display change has asked for a pass that has not run yet.
pub fn reflow_owed() -> bool {
    REFLOWING.get()
}
/// Whether Explorer has made its taskbar anew since this was last asked.
/// Putting the shell's part back is no fresh look: it lowers the widgets
/// raised over the desktop. So it is done once for each time that happened,
/// and not because `say_again` asks.
pub fn explorer_restarted() -> bool {
    RESTARTED.take()
}
/// Say again what the loop may have missed. Windows runs a loop of its own
/// for the tray's menu, a file being dragged out and a question with two
/// buttons, and throws away every message to this thread that comes
/// meanwhile. Each of these only asks for a fresh look, so once too often
/// does no harm. A worker's result is not among them: see `App::collect`.
pub fn say_again() {
    for msg in [
        CLOCK_CHANGED,
        TASKBAR_CREATED,
        SEEN_CHANGED,
        COVER_CHANGED,
        super::agents::CHANGED,
        super::media::READY,
        BIN_CHANGED,
        VOLUME_CHANGED,
        ICON_READY,
        FILES_READY,
        UPDATE_READY,
        WEB_MESSAGE,
    ] {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), msg, WPARAM(0), LPARAM(0));
        }
    }
}
fn hit(hwnd: HWND, l: LPARAM) -> Option<bool> {
    HOLDS.with_borrow(|holds| {
        let hold = holds.iter().find(|h| h.win == hwnd)?;
        let (b, s) = (hold.bounds, hold.scale);
        let x = ((l.0 as i16) as i32 - b.left) as f32 / s;
        let y = ((l.0 >> 16) as i16 as i32 - b.top) as f32 / s;
        Some(match hold.region {
            Region::Notch { chips, .. } => {
                chips.and_then(|t| t.control(x, y)).is_some()
                    || hold.island.as_ref().is_some_and(|n| n.hit(x, y))
            }
            Region::Dock {
                left,
                right,
                top,
                bottom,
            } => {
                (left..right).contains(&x)
                    && y < bottom
                    && (y >= top
                        || hold
                            .caps
                            .iter()
                            .any(|&(mid, r, cap)| y >= cap && (mid - x).abs() <= r))
            }
            Region::Menu { top, height, live } | Region::Card { top, height, live } => {
                live && (menu::PAD..menu::PAD + menu::WIDTH).contains(&x)
                    && (top..top + height).contains(&y)
            }
            Region::Side {
                x: left,
                y: top,
                w,
                h,
            } => (left..left + w).contains(&x) && (top..top + h).contains(&y),
            Region::Search { height } => {
                (20.0..((b.right - b.left) as f32 / s - 20.)).contains(&x)
                    && (20.0..20. + height).contains(&y)
            }
        })
    })
}
fn is_menu(hwnd: HWND) -> bool {
    HOLDS.with_borrow(|holds| {
        holds
            .iter()
            .any(|h| h.win == hwnd && matches!(h.region, Region::Menu { .. } | Region::Card { .. }))
    })
}
/// Whether the menu's window shows a card. A click on one is not a reason
/// to take the focus from the app in front.
fn is_card(hwnd: HWND) -> bool {
    HOLDS.with_borrow(|holds| {
        holds
            .iter()
            .any(|h| h.win == hwnd && matches!(h.region, Region::Card { .. }))
    })
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_STYLECHANGED if w.0 as i32 == GWL_EXSTYLE.0 => {
            STYLE_CHANGES.set(STYLE_CHANGES.get() + 1);
        }
        WM_NCHITTEST => {
            if let Some(hit) = hit(hwnd, l) {
                return LRESULT(if hit {
                    HTCLIENT as isize
                } else {
                    HTTRANSPARENT as isize
                });
            }
        }
        WM_GETOBJECT => {
            if let Some(answer) = access::object(hwnd, w, l) {
                return answer;
            }
        }
        WM_DESTROY => access::gone(hwnd),
        // Every window of the shell is told of a display change, and one
        // change comes as several of these. The first asks the loop for a
        // layout pass, which waits for the rest before it runs once. A
        // contrast theme and its colours come the same way.
        WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_THEMECHANGED
        | WM_SYSCOLORCHANGE => {
            if !REFLOWING.replace(true) {
                let _ = PostThreadMessageW(GetCurrentThreadId(), REFLOW, WPARAM(0), LPARAM(0));
            }
        }
        // Every window of the shell hears of it, and once is enough.
        WM_DEVICECHANGE if w.0 as u32 == DBT_DEVICEARRIVAL => {
            if !DRIVE_CAME.replace(true) {
                let changed = crate::steps::files::CHANGED;
                let _ = PostThreadMessageW(GetCurrentThreadId(), changed, WPARAM(0), LPARAM(0));
            }
        }
        // Read here, while the notice it points at is still in memory.
        WM_WTSSESSION_CHANGE | WM_POWERBROADCAST
            if msg == WM_WTSSESSION_CHANGE || w.0 as u32 == PBT_POWERSETTINGCHANGE =>
        {
            if let Some(change) = seen::Change::read(msg, w, l) {
                TOLD.with_borrow_mut(|told| told.push(change));
                let _ =
                    PostThreadMessageW(GetCurrentThreadId(), SEEN_CHANGED, WPARAM(0), LPARAM(0));
            }
        }
        // A suspended process can miss the minute boundary. Invalidate
        // the wall-clock sample without re-enumerating the displays.
        WM_TIMECHANGE | WM_POWERBROADCAST => {
            let _ = PostThreadMessageW(GetCurrentThreadId(), CLOCK_CHANGED, WPARAM(0), LPARAM(0));
        }
        // Taken here, whichever loop is running: the shell's own, a
        // menu's, or a proof's that reads window messages only.
        BIN_NOTIFY => {
            recycle::Watch::take(w, l);
            let _ = PostThreadMessageW(GetCurrentThreadId(), BIN_CHANGED, WPARAM(0), LPARAM(0));
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            let _ = PostMessageW(Some(hwnd), CANCEL_CAPTURE, WPARAM(0), LPARAM(0));
        }
        WM_KILLFOCUS => {
            let _ = PostMessageW(Some(hwnd), LOST, WPARAM(0), LPARAM(0));
        }
        WM_MOUSEACTIVATE if is_card(hwnd) => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE if is_menu(hwnd) => {
            let _ = PostMessageW(
                Some(hwnd),
                WM_KEYDOWN,
                WPARAM(VK_ESCAPE.0 as usize),
                LPARAM(0),
            );
            return LRESULT(0);
        }
        WM_CLOSE => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        // Signing out ends the process with no other word. Windows keeps
        // how its taskbar stands, and would start the next session with it.
        WM_ENDSESSION if w.0 != 0 => {
            windows_taskbar::session_ends();
            // Every window hears this, so none of them waits.
            platform_win::storage::read_again(std::time::Duration::ZERO);
        }
        m if m == taskbar_created() && m != 0 => {
            RESTARTED.set(true);
            let _ = PostThreadMessageW(GetCurrentThreadId(), TASKBAR_CREATED, WPARAM(0), LPARAM(0));
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}
fn class() -> Result<HINSTANCE> {
    // The window class belongs to the module. Separate UI threads in the
    // same process must share it, even when their windows never overlap.
    static REGISTERED: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
    let mut registered = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        let h = HINSTANCE(GetModuleHandleW(None)?.0);
        if !*registered {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: h,
                lpszClassName: CLASS,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(windows::core::Error::from_thread());
            }
            *registered = true;
        }
        Ok(h)
    }
}
/// One window for a surface. A Dock or a Notch never takes the focus.
/// Search and the menu do. Made when a display first needs it and kept
/// until the shell exits.
pub fn window(focusable: bool) -> Result<Window> {
    let h = class()?;
    let flags = if focusable {
        WINDOW_EX_STYLE(0)
    } else {
        WS_EX_NOACTIVATE
    };
    let win = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TOPMOST | flags,
            CLASS,
            w!("Sable"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(h),
            None,
        )
        .map(Window)?
    };
    frameless(win.0);
    Ok(win)
}
// Separate fixed-style target for the Phase 0 DirectComposition probe.
pub fn gpu_probe() -> Result<Window> {
    let win = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE,
            CLASS,
            w!("Sable GPU probe"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            None,
        )
        .map(Window)?
    };
    frameless(win.0);
    Ok(win)
}
pub fn launch(path: &str, args: &str) -> bool {
    let (path, args) = (path.to_owned(), args.to_owned());
    hand_off(OpenFailure::Open, move || {
        shell::handled(shell::open(&path, &args, "", false))
    })
}
#[cfg(not(test))]
pub fn show_in_folder(path: &std::path::Path) -> bool {
    let path = path.to_owned();
    path.is_absolute()
        && hand_off(OpenFailure::Location, move || {
            folders::reveal_on_worker(&path)
        })
}
#[derive(Clone, Copy)]
pub enum OpenFailure {
    Open,
    Window,
    Location,
    Files,
}
impl OpenFailure {
    pub fn message(code: usize) -> &'static str {
        if code == Self::Files as usize {
            "Couldn’t open Sable Files. Try again, or open the folder in your default file manager."
        } else if code == Self::Window as usize {
            "Couldn’t find its window. Open the app and try again."
        } else if code == Self::Location as usize {
            "Unable to show this file in its folder"
        } else {
            "Couldn’t open it. Check the path or the default app."
        }
    }
}
#[test]
fn file_manager_events_do_not_consume_shell_replies() {
    let mut messages = [
        access::ASK,
        file_manager::KEPT,
        file_manager::FOLDERS,
        files::page::NEWS,
        steps::files::CHANGED,
        looking::FOUND,
        OPEN_FAILED,
        WINDOWS_PROMPT,
        agents::DISPATCHED,
    ];
    messages.sort_unstable();
    assert!(messages.windows(2).all(|pair| pair[0] != pair[1]));
}
#[test]
fn second_launch_errors_describe_the_action() {
    assert!(OpenFailure::message(OpenFailure::Open as usize).contains("default app"));
    assert!(OpenFailure::message(OpenFailure::Window as usize).contains("window"));
    assert!(OpenFailure::message(OpenFailure::Location as usize).contains("folder"));
}
/// Report failure back to the shell even when the initiating window has
/// closed by the time Windows answers.
pub fn hand_off(failure: OpenFailure, open: impl FnOnce() -> bool + Send + 'static) -> bool {
    let thread = unsafe { GetCurrentThreadId() };
    std::thread::Builder::new()
        .name("open".into())
        .spawn(move || unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            if !initialized || !open() {
                let _ =
                    PostThreadMessageW(thread, OPEN_FAILED, WPARAM(failure as usize), LPARAM(0));
            }
            if initialized {
                CoUninitialize()
            }
        })
        .is_ok()
}
pub fn next_minute() -> f64 {
    let t = unsafe { GetLocalTime() };
    60. - t.wSecond as f64 - t.wMilliseconds as f64 / 1000.
}
pub fn short_date() -> String {
    date_text(&unsafe { GetLocalTime() })
}
pub fn date_text(t: &SYSTEMTIME) -> String {
    let name = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][t.wDayOfWeek as usize];
    format!("{name} {}", t.wDay)
}
pub fn time_formatted(format: ClockFormat) -> String {
    let t = unsafe { GetLocalTime() };
    clock_text(t.wHour, t.wMinute, format)
}
pub fn clock_text(hour: u16, minute: u16, format: ClockFormat) -> String {
    match format {
        ClockFormat::Hour24 => format!("{hour:02}:{minute:02}"),
        ClockFormat::Hour12 => format!(
            "{}:{minute:02} {}",
            (hour + 11) % 12 + 1,
            if hour < 12 { "AM" } else { "PM" }
        ),
    }
}
pub fn date(sys: MeasurementSystem) -> String {
    let t = unsafe { GetLocalTime() };
    format_date(t.wYear, t.wMonth, t.wDay, t.wDayOfWeek, sys)
}
#[test]
fn dock_hit_includes_edge_gap_and_only_the_raised_tiles() {
    let mut dock = Dock::default();
    dock.prefs.dock_suite = DockSuiteIcons::all(true);
    dock.prefs.dock_shape = platform_win::preferences::DockShape::Rectangular;
    dock.prefs.bottom_offset = 18.;
    dock.hover = Some(dock.center(0));
    dock.update(1., true);
    let hwnd = HWND::default();
    let bounds = RECT {
        left: -1800,
        top: 600,
        right: 0,
        bottom: 960,
    };
    let scale = 1.5;
    update_dock_hit(hwnd, bounds, scale, &dock);
    let inside = |x: f32, y: f32| {
        let x = bounds.left + (x * scale).round() as i32;
        let y = bounds.top + (y * scale).round() as i32;
        hit(hwnd, LPARAM(((y << 16) | (x & 0xffff)) as isize)) == Some(true)
    };
    let layout = dock.layout();
    assert!(inside(dock.center(0), dock::FLOOR + 17.));
    assert!(!inside(dock.center(0), dock::FLOOR + 19.));
    assert!(inside(layout.slots[0].x, layout.top - 5.));
    assert!(!inside(layout.slots[3].x, layout.top - 5.));
    assert!(!inside(layout.left - 1., dock::FLOOR));
    HOLDS.with_borrow_mut(|holds| holds.retain(|h| h.win != hwnd));
}
/// Gathering the mouse keeps nothing else waiting: a message for the shell
/// ends it at once, a frame that is due comes on time, and with neither the
/// sleep goes on to its own end.
#[test]
fn gathering_the_mouse_delays_nothing_else() {
    let timer = platform_win::Process(
        unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .unwrap(),
    );
    let mut m = MSG::default();
    while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {}
    let slept = |frame, release, gather| {
        let start = now();
        wait_gathering(frame, release, timer.0, gather).unwrap();
        now() - start
    };
    // Far below the half second or second a wrong wait would take, and far
    // enough above the right one for a PC that is busy with other work.
    const LATE: f64 = 0.4;
    assert!((0.004..LATE).contains(&slept(Some(0.005), Some(1.), 0.5)));
    assert!((0.049..LATE).contains(&slept(Some(0.05), Some(1.), 0.01)));
    assert!((0.049..LATE).contains(&slept(None, Some(0.05), 0.01)));
    unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)).unwrap() };
    assert!(slept(None, Some(1.), 0.5) < LATE);
}
/// Windows answers a new watch with how the display and energy saver stand,
/// and those answers reach the loop as changes it can read.
#[test]
fn the_loop_hears_whether_the_desktop_is_seen() {
    let win = window(false).unwrap();
    let (watch, seen) = seen::Watch::new(win.0);
    assert!(watch.whole() && !seen.hidden());
    let mut heard = vec![];
    let end = now() + 2.;
    while heard.len() < 2 && now() < end {
        unsafe {
            MsgWaitForMultipleObjectsEx(None, 50, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == SEEN_CHANGED {
                    heard.extend(told())
                }
            }
        }
    }
    let of = |kind: fn(&seen::Change) -> bool| heard.iter().any(kind);
    assert!(of(|c| matches!(c, seen::Change::Dark(_))), "{heard:?}");
    assert!(of(|c| matches!(c, seen::Change::Saving(_))), "{heard:?}");
}
#[test]
fn clock_at_midnight_noon_and_evening() {
    for (hour, minute, twelve, military) in [
        (0, 5, "12:05 AM", "00:05"),
        (12, 0, "12:00 PM", "12:00"),
        (20, 39, "8:39 PM", "20:39"),
    ] {
        assert_eq!(clock_text(hour, minute, ClockFormat::Hour12), twelve);
        assert_eq!(clock_text(hour, minute, ClockFormat::Hour24), military);
    }
}
/// Without one Windows takes orders from a file beside the program.
#[cfg(sable_rc)]
#[test]
fn the_program_has_a_manifest_of_its_own() {
    use windows::Win32::System::LibraryLoader::FindResourceW;
    let number = |n: usize| windows::core::PCWSTR(std::ptr::without_provenance(n));
    // RT_MANIFEST, under the number Windows looks for in a program.
    let found = unsafe { FindResourceW(None, number(1), number(24)) };
    assert!(!found.is_invalid());
}
// LoadImage without LR_SHARED gives us a private HICON at the requested
// resolution. The existing Icon owner calls DestroyIcon after its last user.
fn app_icon(size: i32) -> Result<Icon> {
    unsafe {
        #[cfg(sable_rc)]
        let handle = HICON(
            LoadImageW(
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                // MAKEINTRESOURCEW(1) names the ICON group in sable.rc.
                windows::core::PCWSTR(std::ptr::without_provenance(1)),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            )?
            .0,
        );
        #[cfg(not(sable_rc))]
        let handle = CreateIconFromResourceEx(
            include_bytes!("../../../docs/media/sable-icon-256.png"),
            true,
            0x00030000,
            size,
            size,
            LR_DEFAULTCOLOR,
        )?;
        Ok(Icon(handle))
    }
}

pub struct WindowIcons {
    small: Icon,
    large: Icon,
}

impl WindowIcons {
    pub fn new() -> Result<Self> {
        unsafe {
            Ok(Self {
                small: app_icon(GetSystemMetrics(SM_CXSMICON))?,
                large: app_icon(GetSystemMetrics(SM_CXICON))?,
            })
        }
    }

    pub fn install(&self, hwnd: HWND) {
        for (kind, icon) in [(ICON_SMALL, &self.small), (ICON_BIG, &self.large)] {
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 .0 as isize)),
                );
            }
        }
    }
}

pub struct Tray {
    data: NOTIFYICONDATAW,
    _icon: Icon,
    /// Explorer has taken it.
    pub shown: bool,
}
impl Tray {
    pub fn new(hwnd: HWND, name: &str) -> Result<Self> {
        unsafe {
            let icon = app_icon(GetSystemMetrics(SM_CXSMICON))?;
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: TRAY,
                hIcon: icon.0,
                ..Default::default()
            };
            for (d, s) in data
                .szTip
                .iter_mut()
                .zip(format!("Sable\n{name}").encode_utf16())
            {
                *d = s
            }
            let mut tray = Self {
                data,
                _icon: icon,
                shown: false,
            };
            tray.keep();
            Ok(tray)
        }
    }
    /// Put the icon in the notification area where it is not there yet.
    /// Explorer can be too busy to take it at sign-in, or not run at all,
    /// and Sable does not depend on it.
    pub fn keep(&mut self) {
        // One that Explorer took too late to say so is there already.
        self.shown = self.shown
            || unsafe {
                Shell_NotifyIconW(NIM_MODIFY, &self.data).as_bool()
                    || Shell_NotifyIconW(NIM_ADD, &self.data).as_bool()
            }
    }
    /// Explorer has started again, and knows of no icons.
    pub fn renew(&mut self) {
        self.shown = false;
        self.keep()
    }
    pub fn reminder(&self, title: &str, body: &str) {
        let mut data = self.data;
        data.uFlags = NIF_INFO;
        for (to, c) in data
            .szInfoTitle
            .iter_mut()
            .take(63)
            .zip(title.encode_utf16())
        {
            *to = c;
        }
        for (to, c) in data.szInfo.iter_mut().take(255).zip(body.encode_utf16()) {
            *to = c;
        }
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
    pub fn set_tip(&mut self, name: &str) {
        self.data.szTip.fill(0);
        for (d, s) in self
            .data
            .szTip
            .iter_mut()
            .zip(format!("Sable\n{name}").encode_utf16())
        {
            *d = s;
        }
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data);
        }
    }
    pub fn menu(&self) -> Result<i32> {
        unsafe {
            struct Menu(HMENU);
            impl Drop for Menu {
                fn drop(&mut self) {
                    unsafe {
                        let _ = DestroyMenu(self.0);
                    }
                }
            }
            let m = Menu(CreatePopupMenu()?);
            for (i, s) in [
                "Open Search",
                "Pure Obsidian",
                "Graphite",
                "Liquid Glass",
                "Resting Notch",
                "Notch glance",
                "Active Notch",
                "Expanded Notch",
                "Pitch Obsidian",
                "Exit",
                "Settings",
                "Ready companion",
                "Thinking companion",
            ]
            .iter()
            .enumerate()
            {
                if [1, 4, 8, 9].contains(&i) {
                    AppendMenuW(m.0, MF_SEPARATOR, 0, None)?
                }
                AppendMenuW(m.0, MF_STRING, i + 1, &HSTRING::from(*s))?;
            }
            let mut pt = POINT::default();
            GetCursorPos(&mut pt)?;
            let _ = SetForegroundWindow(self.data.hWnd);
            Ok(TrackPopupMenu(
                m.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                self.data.hWnd,
                None,
            )
            .0)
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
        }
    }
}
pub fn frame_interval(reduced: bool) -> f64 {
    if reduced {
        1. / 60.
    } else {
        1. / 165.
    }
}
/// Sleep until the frame, the release or a message of these kinds.
fn sleep(
    frame: Option<f64>,
    release: Option<f64>,
    timer: HANDLE,
    kinds: QUEUE_STATUS_FLAGS,
) -> Result<WAIT_EVENT> {
    unsafe {
        let mut handles = None;
        let timers = [timer];
        if let Some(delay) = frame {
            let due = -(delay * 1e7).max(1.) as i64;
            SetWaitableTimer(timer, &due, 0, None, None, false)?;
            handles = Some(timers.as_slice())
        }
        let timeout = release.map_or(INFINITE, |s| (s * 1000.).ceil() as u32);
        let woke = MsgWaitForMultipleObjectsEx(handles, timeout, kinds, MWMO_INPUTAVAILABLE);
        if woke == WAIT_FAILED {
            return Err(windows::core::Error::from_thread());
        }
        Ok(woke)
    }
}
pub fn wait(frame: Option<f64>, release: Option<f64>, timer: HANDLE) -> Result<()> {
    sleep(frame, release, timer, QS_ALLINPUT).map(|_| ())
}
/// The same just after a report of the mouse from anywhere on the desktop.
/// A fast mouse sends a thousand a second, and all that came within one
/// frame of the display are looked at together. Whatever is meant for the
/// shell's own windows, a move over the Dock too, still wakes it at once.
pub fn wait_gathering(
    mut frame: Option<f64>,
    mut release: Option<f64>,
    timer: HANDLE,
    gather: f64,
) -> Result<()> {
    let others = QUEUE_STATUS_FLAGS(QS_ALLINPUT.0 & !QS_RAWINPUT.0);
    if [frame, release].iter().flatten().any(|t| *t <= gather) {
        return sleep(frame, release, timer, others).map(|_| ());
    }
    let start = super::now();
    if sleep(Some(gather), None, timer, others)? != WAIT_OBJECT_0 {
        return Ok(());
    }
    let spent = super::now() - start;
    for left in [&mut frame, &mut release].into_iter().flatten() {
        *left = (*left - spent).max(0.)
    }
    wait(frame, release, timer)
}
