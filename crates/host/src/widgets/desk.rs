//! Widgets standing on the desktop: under every window, above the wallpaper
//! and the icons.
//!
//! With none, nothing here exists: no window, no listener, no timer. With
//! some, each says when it next has something to show and nothing runs until
//! then. A widget nobody can see is not asked: one that windows cover, on a
//! display that is off or behind the lock screen, or under a full-screen
//! app. A window at rest keeps no picture of its own. Windows holds the one
//! it was last given.
use super::focus::{Focus, Stage};
use super::place::Guide;
use super::*;
use crate::menu::{self, Item, Page};
use crate::popup::Owner;
use std::cell::Cell;
use windows::{
    core::{w, GUID, HSTRING, PCWSTR},
    Win32::{
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::{
                RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY,
            },
            RemoteDesktop::{
                WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
                NOTIFY_FOR_THIS_SESSION,
            },
        },
        UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
    },
};

/// What a widget's menu asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Face(u8),
    /// Name the focus session after this note, or after nothing.
    FocusOn(u64),
    /// What a button would, where the widget has no room for the button.
    Act(Action),
    Size(WidgetSize),
    Add(WidgetKind),
    Settings,
    Lock,
    Hide,
    Remove,
}

/// The room in a widget's window around its sheet, for the shadow.
pub const PAD: f32 = 14.;
const SHADOW: f32 = 9.;
/// The side of the corner that resizes a widget, and how far the pointer
/// goes before a press becomes a drag.
const CORNER: f32 = 24.;
const SLIP: i32 = 5;
/// Seconds between two frames of a widget that moves. The desktop is seen
/// past other work, so it is smooth and no more.
const FRAME: f64 = 1. / 60.;
/// A widget that is drawn again sooner than this keeps its picture.
const KEEP: f64 = 5.;
/// Seconds before a covered widget is looked at again. Windows tells when
/// one comes to the front, is moved or is put away, and that looks at once.
/// This only finds one that closed behind the others.
const PEEK: f64 = 60.;

const CLASS: PCWSTR = w!("Sable.Widget");
/// The display is on, dimmed or off.
const DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
const WM_WTSSESSION_CHANGE: u32 = 0x02b1;
const WTS_SESSION_LOCK: usize = 7;
const WTS_SESSION_UNLOCK: usize = 8;
const PBT_POWERSETTINGCHANGE: usize = 0x8013;
const PBT_APMPOWERSTATUSCHANGE: usize = 0x000a;

thread_local! {
    /// This thread is placing a widget in the window order. At any other
    /// time the order is held, whatever asks for another.
    static SEATING: Cell<bool> = const { Cell::new(false) };
    /// The displays are on, and the session is not locked.
    static AWAKE: Cell<(bool, bool)> = const { Cell::new((true, true)) };
    /// The charger was plugged in or pulled, or the charge has changed.
    static POWER: Cell<bool> = const { Cell::new(false) };
}
fn wake() {
    unsafe {
        let _ = PostThreadMessageW(
            GetCurrentThreadId(),
            native::COVER_CHANGED,
            WPARAM(0),
            LPARAM(0),
        );
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Never in front, never the one that has the focus.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_WINDOWPOSCHANGING if !SEATING.get() => {
            let place = &mut *(l.0 as *mut WINDOWPOS);
            place.flags |= SWP_NOZORDER | SWP_NOACTIVATE
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETOBJECT => {
            if let Some(answer) = access::object(hwnd, w, l) {
                return answer;
            }
        }
        WM_DESTROY => access::gone(hwnd),
        WM_CAPTURECHANGED => {
            let _ = PostMessageW(Some(hwnd), native::CANCEL_CAPTURE, WPARAM(0), LPARAM(0));
        }
        // Alt+F4 finds the window with the focus, and this never has it.
        // Something else that asks is not the one to decide.
        WM_CLOSE => return LRESULT(0),
        WM_POWERBROADCAST if w.0 == PBT_POWERSETTINGCHANGE && l.0 != 0 => {
            let setting = &*(l.0 as *const windows::Win32::System::Power::POWERBROADCAST_SETTING);
            if setting.PowerSetting == DISPLAY_STATE {
                let (_, open) = AWAKE.get();
                AWAKE.set((setting.Data[0] != 0, open));
                wake()
            }
            return LRESULT(1);
        }
        // Every widget hears this one, and the first to do so is enough.
        WM_POWERBROADCAST if w.0 == PBT_APMPOWERSTATUSCHANGE && !POWER.replace(true) => wake(),
        WM_WTSSESSION_CHANGE => {
            let (on, open) = AWAKE.get();
            let open = match w.0 {
                WTS_SESSION_LOCK => false,
                WTS_SESSION_UNLOCK => true,
                _ => open,
            };
            AWAKE.set((on, open));
            wake()
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}
/// A window of its own class. `through` lets every click pass it.
fn window(through: bool) -> Result<Window> {
    unsafe {
        let h = HINSTANCE(GetModuleHandleW(None)?.0);
        // Registering twice is harmless: the second call fails and the
        // first class is used.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: h,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let through = if through {
            WS_EX_TRANSPARENT | WS_EX_TOPMOST
        } else {
            WINDOW_EX_STYLE(0)
        };
        let win = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | through,
            CLASS,
            w!("Sable widget"),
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
        .map(Window)?;
        frameless(win.0);
        Ok(win)
    }
}
fn seat(hwnd: HWND, after: HWND) {
    SEATING.set(true);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
    SEATING.set(false)
}
fn named(hwnd: HWND, names: &[&str]) -> bool {
    let mut text = [0u16; 32];
    let len = unsafe { GetClassNameW(hwnd, &mut text) } as usize;
    let name = String::from_utf16_lossy(&text[..len.min(text.len())]);
    names.contains(&name.as_str())
}
/// Whether Windows is showing the desktop over every window, as Win+D does:
/// the desktop is in front, and stands above this widget.
fn desktop_raised(widget: HWND) -> bool {
    unsafe {
        if !named(GetForegroundWindow(), &["WorkerW", "Progman"]) {
            return false;
        }
        let mut above = GetWindow(widget, GW_HWNDPREV);
        while let Ok(h) = above {
            if IsWindowVisible(h).as_bool() && named(h, &["WorkerW", "Progman"]) {
                return true;
            }
            above = GetWindow(h, GW_HWNDPREV)
        }
        false
    }
}
/// Whether other windows hide all of this box. Looked at in places across it
/// and only when it is about to be drawn, never on a timer of its own.
fn covered(widget: HWND, b: RECT) -> bool {
    const ACROSS: i32 = 5;
    let mut open: Vec<(i32, i32)> = (0..ACROSS * ACROSS)
        .map(|n| {
            let part =
                |at: i32, from: i32, to: i32| from + (to - from) * (2 * at + 1) / (2 * ACROSS);
            (
                part(n % ACROSS, b.left, b.right),
                part(n / ACROSS, b.top, b.bottom),
            )
        })
        .collect();
    unsafe {
        let mut above = GetWindow(widget, GW_HWNDPREV);
        while let Ok(h) = above {
            above = GetWindow(h, GW_HWNDPREV);
            let look = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            // What is see-through, or lets clicks through, hides nothing.
            if look & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) != 0
                || !IsWindowVisible(h).as_bool()
                || IsIconic(h).as_bool()
            {
                continue;
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            let mut r = RECT::default();
            if cloaked != 0 || GetWindowRect(h, &mut r).is_err() {
                continue;
            }
            open.retain(|(x, y)| !((r.left..r.right).contains(x) && (r.top..r.bottom).contains(y)));
            if open.is_empty() {
                return true;
            }
        }
    }
    false
}

/// Tells when the displays go off, the session is locked, or a window has
/// been moved or put away and may show what it covered. Made with the first
/// widget and dropped with the last.
struct Watch {
    power: Option<HPOWERNOTIFY>,
    moved: [HWINEVENTHOOK; 2],
    hwnd: HWND,
}
/// `wparam` of `COVER_CHANGED` when a window has been moved or put away.
pub const MOVED: usize = 2;
unsafe extern "system" fn on_moved(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    unsafe {
        let thread = GetCurrentThreadId();
        let _ = PostThreadMessageW(thread, native::COVER_CHANGED, WPARAM(MOVED), LPARAM(0));
    }
}
impl Watch {
    fn new(hwnd: HWND) -> Self {
        AWAKE.set((true, true));
        let hook = |from: u32, to: u32| unsafe {
            let how = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            SetWinEventHook(from, to, None, Some(on_moved), 0, 0, how)
        };
        unsafe {
            let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
            Self {
                moved: [
                    hook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                    hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                ],
                power: RegisterPowerSettingNotification(
                    HANDLE(hwnd.0),
                    &DISPLAY_STATE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                )
                .ok(),
                hwnd,
            }
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            if let Some(power) = self.power {
                let _ = UnregisterPowerSettingNotification(power);
            }
            for hook in self.moved {
                let _ = UnhookWinEvent(hook);
            }
            let _ = WTSUnRegisterSessionNotification(self.hwnd);
        }
    }
}

/// One widget on the desktop.
struct Stand {
    id: u32,
    widget: Widget,
    win: Window,
    /// The display it stands on, and its sheet there in that display's
    /// units, from the corner of the work area.
    screen: Option<usize>,
    at: Box4,
    bounds: RECT,
    scale: f32,
    /// Kept only while it is drawn often.
    cache: Option<Cache>,
    shown: bool,
    dirty: bool,
    moving: bool,
    /// It has to be asked again before it is drawn.
    stale: bool,
    /// Windows covered it when it was last to be asked, so it was not.
    hidden: bool,
    due: f64,
    painted: f64,
    stepped: f64,
    /// The pointer is on it: how far its own controls have come.
    here: bool,
    hold: Spring,
}
impl Stand {
    /// A window for it, not yet on any display.
    fn new(id: u32, widget: Widget) -> Result<Self> {
        Ok(Self {
            id,
            widget,
            win: window(false)?,
            screen: None,
            at: (0., 0., 0., 0.),
            bounds: RECT::default(),
            scale: 1.,
            cache: None,
            shown: false,
            dirty: true,
            moving: false,
            stale: true,
            hidden: false,
            due: 0.,
            painted: 0.,
            stepped: 0.,
            here: false,
            hold: Spring::default(),
        })
    }
    /// Draw it and hand the picture to Windows.
    fn paint(
        &mut self,
        r: &Renderer,
        (skin, hue): (Palette, u32),
        motion: Motion,
        locked: bool,
        t: f64,
    ) -> Result<()> {
        // The first frame of a change starts it, however long ago the last
        // one was.
        let dt = if self.moving {
            ((t - self.painted) as f32).min(0.05)
        } else {
            FRAME as f32
        };
        let still = motion == Motion::Reduced;
        self.moving =
            self.widget.update(dt, motion, skin) | self.hold.fade(self.here, 0.12, 0.2, dt, still);
        (self.painted, self.dirty) = (t, false);
        let (widget, hold) = (&self.widget, self.hold.x);
        let base = |c: &Canvas| {
            c.local(PAD, PAD, 1., || {
                draw_sheet(c, widget, skin);
                widget.draw_base(c, skin, hue);
                if hold > 0. && !locked {
                    controls(c, widget.at, skin, hold)
                }
            })
        };
        let live = |c: &Canvas| c.local(PAD, PAD, 1., || widget.draw_live(c, skin, hue));
        let alone = widget.live().filter(|_| !self.moving && widget.lit());
        match alone {
            Some((x, y, w, h)) => r.frame_with_overlay(
                &mut self.cache,
                self.bounds,
                self.scale,
                (x + PAD, y + PAD, w, h),
                base,
                live,
            )?,
            None => r.frame(&mut self.cache, self.bounds, self.scale, |c| {
                base(c);
                live(c)
            })?,
        }
        if let Some(cache) = &self.cache {
            cache.submit(self.win.0, self.bounds, 255)?
        }
        if !self.moving && !self.widget.lit() && self.due - t > KEEP {
            self.cache = None
        }
        Ok(())
    }
}
struct Drag {
    /// Where in the sheet it is held, and where the pointer went down.
    grab: (f32, f32),
    from: POINT,
    /// It has moved far enough to be a drag.
    moved: bool,
    resize: bool,
}
/// What the widgets were last fed from, so a change is found without asking
/// each of them.
#[derive(Default, PartialEq)]
struct Seen {
    notes: u64,
    focus: u64,
    agents: usize,
}

#[derive(Default)]
pub struct Desk {
    stands: Vec<Stand>,
    watch: Option<Watch>,
    drag: Option<Drag>,
    guides: Vec<(Window, Guide)>,
    /// Windows is showing the desktop, and the widgets stand on it.
    raised: bool,
    /// The displays a full-screen or maximized window covers.
    covers: Vec<bool>,
    seen: Seen,
    /// The settings changed: the list, a face or the look.
    changed: bool,
    pub vitals: system::History,
    pub focus: Focus,
    focus_due: Option<f64>,
    /// When and on which widget the last click was.
    click: Option<(u32, f64)>,
    /// The kinds with news since the Dock's instruments last asked.
    told: Vec<WidgetKind>,
}
impl Desk {
    /// The kinds with news since this was last asked, for the Dock.
    pub fn told(&mut self) -> Vec<WidgetKind> {
        std::mem::take(&mut self.told)
    }
    pub fn owns(&self, hwnd: HWND) -> bool {
        self.index(hwnd).is_some()
    }
    fn index(&self, hwnd: HWND) -> Option<usize> {
        self.stands.iter().position(|s| s.win.0 == hwnd)
    }
    /// What this kind of widget shows has changed.
    pub fn stale(&mut self, kind: WidgetKind) {
        if !self.told.contains(&kind) {
            self.told.push(kind)
        }
        for s in self.stands.iter_mut().filter(|s| s.widget.kind == kind) {
            s.stale = true
        }
    }
    /// The clock was set, or the PC woke.
    pub fn clock_changed(&mut self) {
        for kind in WidgetKind::ALL {
            self.stale(*kind)
        }
        self.focus_due = Some(0.)
    }
    /// The settings changed. The widgets are brought in line with them on
    /// the next pass.
    pub fn changed(&mut self) {
        self.changed = true
    }
    /// Whether the widget can be seen as far as is known without looking.
    fn awake(&self, s: &Stand) -> bool {
        AWAKE.get() == (true, true)
            && s.shown
            && s.screen
                .is_some_and(|at| self.raised || !self.covers.get(at).copied().unwrap_or(false))
    }
    /// When something here next has to run.
    pub fn next(&self, t: f64, steps: f64) -> Option<f64> {
        if self.changed {
            return Some(t);
        }
        self.stands
            .iter()
            .filter(|s| self.awake(s))
            .map(|s| {
                let mut at = if s.stale { t } else { s.due };
                if s.moving || s.dirty {
                    at = at.min(s.painted + FRAME)
                }
                if s.widget.lit() {
                    at = at.min(s.stepped + 1. / steps)
                }
                at
            })
            .chain(self.focus_due)
            .reduce(f64::min)
    }
    /// What the widget in this window says and offers, for a screen reader.
    pub fn say(&self, hwnd: HWND) -> Option<Spoken> {
        self.index(hwnd).map(|i| self.stands[i].widget.say())
    }
    /// The widget in this window while it is on a display, with the window's
    /// place and scale.
    pub fn shown(&self, hwnd: HWND) -> Option<(&Widget, RECT, f32)> {
        let s = &self.stands[self.index(hwnd)?];
        s.shown.then_some((&s.widget, s.bounds, s.scale))
    }
}
fn physical(at: Box4, work: RECT, scale: f32) -> RECT {
    let place = |v: f32| (v * scale).round() as i32;
    let (left, top) = (work.left + place(at.0 - PAD), work.top + place(at.1 - PAD));
    RECT {
        left,
        top,
        right: left + place(at.2 + 2. * PAD),
        bottom: top + place(at.3 + 2. * PAD),
    }
}
fn room(work: RECT, scale: f32) -> (f32, f32) {
    (
        (work.right - work.left) as f32 / scale,
        (work.bottom - work.top) as f32 / scale,
    )
}

impl App {
    /// What the shell knows now, for any widget.
    pub fn sources(&self) -> Sources<'_> {
        Sources {
            prefs: &self.bar.prefs,
            now: when::now(),
            ms: artifacts::now_ms(),
            weather: self.weather.reading.as_ref(),
            fetching: self.weather.fetching(),
            entries: &self.notebook.entries,
            focus: &self.desk.focus,
            player: &self.media.player,
            vitals: &self.desk.vitals,
            power: vitals::power(),
            drives: self.items.system.as_ref(),
            agents: self
                .bar
                .prefs
                .monitor_agents
                .then_some(&self.agents.rows[..]),
        }
    }

    // ---- Where they stand ----

    /// Make the windows match the list in the settings, on the displays
    /// that are connected now.
    pub fn place_widgets(&mut self) -> Result<()> {
        self.desk.changed = false;
        let hidden = self.bar.prefs.desk_widgets_hidden;
        let wanted = if hidden {
            vec![]
        } else {
            self.bar.prefs.desk_widgets.clone()
        };
        let gone: Vec<_> = self
            .desk
            .stands
            .extract_if(.., |s| !wanted.iter().any(|w| w.id == s.id))
            .collect();
        for s in gone {
            if let Some(glass) = &mut self.glass {
                glass.remove(s.win.0)
            }
        }
        if wanted.is_empty() {
            // Nothing is left behind: no listener and no window.
            self.desk.watch = None;
            self.desk.drag = None;
            self.desk.guides.clear();
            self.desk.raised = false;
            return Ok(());
        }
        for w in &wanted {
            let at = self.desk.stands.iter().position(|s| s.id == w.id);
            if at.is_some_and(|i| self.desk.stands[i].widget.kind != w.kind) {
                let old = self.desk.stands.remove(at.unwrap_or_default());
                if let Some(glass) = &mut self.glass {
                    glass.remove(old.win.0)
                }
            }
            if !self.desk.stands.iter().any(|s| s.id == w.id) {
                let widget = Widget::new(w.kind, w.size, w.face, &self.sources());
                let stand = Stand::new(w.id, widget)?;
                seat(stand.win.0, HWND_BOTTOM);
                self.desk.stands.push(stand)
            }
            let i = self.stand(w.id);
            self.with_stand(i, |stand, s| {
                stand.widget.wear(w.size, w.face, s);
                (stand.stale, stand.dirty) = (true, true)
            })
        }
        // The order of the list is the order they give way in.
        self.desk
            .stands
            .sort_by_key(|s| wanted.iter().position(|w| w.id == s.id));
        // It hears through the window of one of them, which may have gone.
        let heard = self.desk.watch.as_ref().map(|w| w.hwnd);
        if heard.is_none_or(|hwnd| !self.desk.owns(hwnd)) {
            self.desk.watch = None;
            self.desk.watch = Some(Watch::new(self.desk.stands[0].win.0))
        }
        self.seat_widgets(&wanted)
    }
    /// Change a widget by what the shell knows. The widgets stand aside
    /// while the shell is read, and are back before anyone asks for them.
    fn with_stand(&mut self, i: usize, change: impl FnOnce(&mut Stand, &Sources)) {
        let mut stands = std::mem::take(&mut self.desk.stands);
        if let Some(stand) = stands.get_mut(i) {
            change(stand, &self.sources())
        }
        self.desk.stands = stands
    }
    fn stand(&self, id: u32) -> usize {
        self.desk
            .stands
            .iter()
            .position(|s| s.id == id)
            .unwrap_or_default()
    }
    /// Seat every widget on its display, clear of the others.
    fn seat_widgets(&mut self, wanted: &[DeskWidget]) -> Result<()> {
        // The first display of the shell is the one Windows calls primary.
        let mut order = self.connected();
        order.sort_by_key(|s| !self.screens[*s].primary);
        let keys: Vec<_> = order.iter().map(|s| self.screens[*s].key.clone()).collect();
        let mut boxes: Vec<Vec<(usize, Box4)>> = vec![vec![]; order.len()];
        for w in wanted {
            let i = self.stand(w.id);
            let on = place::display(&w.screen, &keys);
            self.desk.stands[i].screen = on.map(|n| order[n]);
            let Some(n) = on else {
                continue;
            };
            let screen = &self.screens[order[n]];
            let size = extent(w.size);
            let (x, y) = place::seat((w.x, w.y), size, room(screen.work, screen.scale));
            boxes[n].push((i, (x, y, size.0, size.1)))
        }
        for (n, list) in boxes.iter().enumerate() {
            let screen = &self.screens[order[n]];
            let (work, scale) = (screen.work, screen.scale);
            let mut stand: Vec<_> = list.iter().map(|b| b.1).collect();
            place::part(&mut stand, room(work, scale));
            for ((i, _), at) in list.iter().zip(stand) {
                let s = &mut self.desk.stands[*i];
                let bounds = physical(at, work, scale);
                if s.bounds != bounds || s.scale != scale {
                    (s.bounds, s.scale, s.dirty) = (bounds, scale, true);
                    s.cache = None
                }
                s.at = at
            }
        }
        self.desk_covers();
        Ok(())
    }
    /// Look at what covers the displays, and bring the widgets in line.
    /// Runs when a window comes, goes or changes place, and never by itself.
    pub fn desk_covers(&mut self) {
        if self.desk.stands.is_empty() {
            return;
        }
        let raised = desktop_raised(self.desk.stands[0].win.0)
            || self.desk.raised
                && named(
                    unsafe { GetForegroundWindow() },
                    &["WorkerW", "Progman", "Sable.Widget"],
                );
        if raised != self.desk.raised {
            self.desk.raised = raised;
            // Shown over the desktop they stay under Sable's own surfaces.
            let own = self
                .screens
                .iter()
                .flat_map(|s| {
                    [
                        s.dock.as_ref().map(|d| &d.0),
                        s.notch.as_ref().map(|n| &n.0),
                    ]
                })
                .flatten()
                .filter(|s| s.shown)
                .map(Surface::hwnd)
                .last();
            for s in &self.desk.stands {
                let after = match (raised, own) {
                    (true, Some(own)) => own,
                    (true, None) => HWND_TOPMOST,
                    _ => HWND_BOTTOM,
                };
                if !raised {
                    // Out of the topmost windows first, then to the foot.
                    seat(s.win.0, HWND_NOTOPMOST)
                }
                seat(s.win.0, after);
                if let Some(glass) = &mut self.glass {
                    glass.reseat(s.win.0)
                }
            }
        }
        self.desk.covers = self
            .screens
            .iter()
            .map(|s| s.fullscreen || s.edges.maximized)
            .collect();
        for i in 0..self.desk.stands.len() {
            let s = &self.desk.stands[i];
            let show = s
                .screen
                .is_some_and(|at| self.screens[at].connected && !self.screens[at].fullscreen);
            let s = &mut self.desk.stands[i];
            // What was put off is looked at again now.
            s.stale |= std::mem::take(&mut s.hidden);
            if s.shown != show {
                s.shown = show;
                s.dirty = true;
                if !show {
                    s.cache = None;
                    s.here = false;
                    unsafe {
                        let _ = ShowWindow(s.win.0, SW_HIDE);
                    }
                    self.widget_glass(i)
                }
            }
        }
    }
    /// Explorer started again, and with it the desktop the widgets stand on.
    pub fn desk_restarted(&mut self) {
        self.desk.raised = false;
        for i in 0..self.desk.stands.len() {
            let hwnd = self.desk.stands[i].win.0;
            seat(hwnd, HWND_BOTTOM);
            if let Some(glass) = &mut self.glass {
                glass.reseat(hwnd)
            }
            self.desk.stands[i].dirty = true
        }
    }

    // ---- Once a pass ----

    /// The focus session, and every widget that has something to show.
    pub fn desk_tick(&mut self, t: f64) -> Result<()> {
        if self.desk.focus_due.is_none_or(|at| at <= t)
            || self.desk.seen.notes != self.notebook.revision
        {
            let wait = self
                .desk
                .focus
                .tick(&mut self.notebook, artifacts::now_ms());
            self.desk.focus_due = Some(t + wait).filter(|at| at.is_finite());
        }
        if self.desk.changed {
            self.place_widgets()?
        }
        if POWER.take() {
            self.desk.stale(WidgetKind::Battery)
        }
        let seen = Seen {
            notes: self.notebook.revision,
            focus: self.desk.focus.revision,
            agents: self.agents.rows.as_ptr() as usize,
        };
        if seen != self.desk.seen {
            use WidgetKind::*;
            if seen.notes != self.desk.seen.notes {
                for kind in [Clock, Calendar, Notes, Timer] {
                    self.desk.stale(kind)
                }
            }
            if seen.focus != self.desk.seen.focus {
                self.desk.stale(Timer)
            }
            if seen.agents != self.desk.seen.agents {
                self.desk.stale(Agents)
            }
            self.desk.seen = seen
        }
        for i in 0..self.desk.stands.len() {
            if self.desk.awake(&self.desk.stands[i]) {
                self.widget_tick(i, t)?
            }
        }
        Ok(())
    }
    fn widget_tick(&mut self, i: usize, t: f64) -> Result<()> {
        let s = &self.desk.stands[i];
        if s.stale || s.due <= t {
            // Someone who points at it can see it.
            if !s.here && !self.desk.raised && covered(s.win.0, s.bounds) {
                let s = &mut self.desk.stands[i];
                (s.hidden, s.stale, s.due) = (true, false, t + PEEK);
                // Whatever it was to show, it shows when it is seen.
                return Ok(());
            }
            self.feed_widget(i, t)
        }
        let steps = self.bar.prefs.light_steps();
        let s = &mut self.desk.stands[i];
        let mut patch = false;
        if s.widget.lit() && t - s.stepped >= 1. / steps - 0.001 {
            s.widget.light((t - s.stepped).min(0.1) as f32);
            s.stepped = t;
            patch = !s.dirty && !s.moving && s.cache.as_ref().is_some_and(Cache::has_overlay);
            s.dirty |= !patch
        }
        if patch {
            return self.patch_widget(i);
        }
        if (s.dirty || s.moving) && t - s.painted >= FRAME - 0.001 {
            return self.paint_widget(i, t);
        }
        Ok(())
    }
    fn feed_widget(&mut self, i: usize, t: f64) {
        match self.desk.stands[i].widget.kind {
            WidgetKind::System => {
                self.desk.vitals.read(t);
            }
            WidgetKind::Storage if self.desk.stands[i].due <= t => self.read_system(),
            _ => {}
        }
        let mut changed = false;
        self.with_stand(i, |stand, s| {
            changed = stand.widget.feed(s);
            stand.dirty |= changed;
            stand.stale = false;
            // Just past the moment, so the clock has turned when it is read.
            stand.due = t + stand.widget.due() + 0.01
        });
        // The window carries what the widget says as its name. One that
        // counts seconds keeps the first it had.
        let stand = &self.desk.stands[i];
        let hwnd = stand.win.0;
        if changed && (stand.widget.due() > KEEP || stand.painted == 0.) {
            if let Some(said) = self.desk.say(hwnd) {
                let name = HSTRING::from(format!("{}, {}", said.name, said.value));
                unsafe {
                    let _ = SetWindowTextW(hwnd, &name);
                }
            }
        }
    }

    // ---- Drawing ----

    fn widget_skin(&self) -> (Palette, u32) {
        let skin = menu::SKIN.get().reading_surface();
        let hue = if skin.light {
            self.bar.prefs.accent_on(SurfaceId::Popups)
        } else {
            self.bar.prefs.accent.ramp().live
        };
        (skin, hue)
    }
    fn paint_widget(&mut self, i: usize, t: f64) -> Result<()> {
        let (skin, hue) = self.widget_skin();
        let motion = Motion::of(&self.bar.prefs, self.reduce);
        let locked = self.bar.prefs.desk_widgets_locked;
        let s = &mut self.desk.stands[i];
        s.paint(&self.renderer, (skin, hue), motion, locked, t)?;
        unsafe {
            if !IsWindowVisible(s.win.0).as_bool() {
                let _ = ShowWindow(s.win.0, SW_SHOWNOACTIVATE);
            }
        }
        self.widget_glass(i);
        Ok(())
    }
    fn patch_widget(&mut self, i: usize) -> Result<()> {
        let (skin, hue) = self.widget_skin();
        let s = &mut self.desk.stands[i];
        let widget = &s.widget;
        let drawn = self
            .renderer
            .patch_overlay(&mut s.cache, s.bounds, s.scale, |c| {
                c.local(PAD, PAD, 1., || widget.draw_live(c, skin, hue))
            })?;
        match (drawn, &s.cache) {
            (Some(patch), Some(cache)) => {
                cache.submit_dirty(s.win.0, s.bounds, 255, Some(patch))?
            }
            // Nothing is kept to draw over: it is drawn whole again.
            _ => s.dirty = true,
        }
        Ok(())
    }
    fn widget_glass(&mut self, i: usize) {
        let s = &self.desk.stands[i];
        let at = s.widget.at;
        let outline = s.shown.then_some(Outline::Round {
            x: PAD,
            y: PAD,
            w: at.w,
            h: at.h,
            r: at.r,
        });
        let chrome = (s.win.0, s.bounds, s.scale);
        self.set_glass(MENU, chrome, outline, 1.)
    }

    // ---- The pointer ----

    pub fn desk_mouse(&mut self, msg: &MSG) -> Result<()> {
        let Some(i) = self.desk.index(msg.hwnd) else {
            return Ok(());
        };
        let s = &mut self.desk.stands[i];
        let at = (
            msg.lParam.0 as i16 as f32 / s.scale - PAD,
            (msg.lParam.0 >> 16) as i16 as f32 / s.scale - PAD,
        );
        let locked = self.bar.prefs.desk_widgets_locked;
        let corner = !locked && at.0 >= s.widget.at.w - CORNER && at.1 >= s.widget.at.h - CORNER;
        match msg.message {
            native::LEAVE => {
                if self.desk.drag.as_ref().is_none_or(|d| !d.moved) {
                    s.here = false;
                    s.widget.point(None);
                    s.stale = true
                }
            }
            WM_MOUSEMOVE => {
                if self.desk.drag.is_some() {
                    return self.drag_widget(i, msg.pt);
                }
                unsafe {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: msg.hwnd,
                        ..Default::default()
                    });
                }
                if !s.here {
                    s.here = true;
                    s.dirty = true;
                    // It may show more to someone who looks.
                    s.stale = true
                }
                s.dirty |= s.widget.point(Some(at));
                let cursor = match s.widget.hit(at.0, at.1) {
                    _ if corner => IDC_SIZENWSE,
                    Some(Action::Open) | None => IDC_ARROW,
                    Some(action) if action.points() => IDC_ARROW,
                    Some(_) => IDC_HAND,
                };
                unsafe {
                    SetCursor(Some(LoadCursorW(None, cursor)?));
                }
            }
            WM_LBUTTONDOWN => {
                if !corner {
                    s.widget.press(at.0, at.1);
                }
                s.dirty = true;
                self.desk.drag = Some(Drag {
                    grab: at,
                    from: msg.pt,
                    moved: false,
                    resize: corner,
                });
                unsafe {
                    SetCapture(msg.hwnd);
                }
            }
            WM_LBUTTONUP => {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let drag = self.desk.drag.take();
                s.dirty = true;
                if drag.is_some_and(|d| d.moved) {
                    return self.drop_widget(i);
                }
                if let Some(action) = s.widget.release(at.0, at.1) {
                    let (id, kind) = (s.id, s.widget.kind);
                    let last = self.desk.click.replace((id, now()));
                    // The body opens as an icon does: on a double click. A
                    // button answers the first.
                    let twice = last.is_some_and(|(was, t)| {
                        was == id && now() - t < f64::from(unsafe { GetDoubleClickTime() }) / 1000.
                    });
                    if action != Action::Open || twice {
                        self.desk.click = None;
                        return self.widget_action(kind, action);
                    }
                }
            }
            WM_RBUTTONUP => {
                let id = s.id;
                return self.show_menu_at(
                    self.widget_rows(id),
                    Owner::Widget(id),
                    msg.pt.x,
                    msg.pt.y,
                );
            }
            _ => {}
        }
        Ok(())
    }
    /// The capture went elsewhere: put a drag down where it is.
    pub fn desk_released(&mut self, hwnd: HWND) -> Result<()> {
        let Some(i) = self.desk.index(hwnd) else {
            return Ok(());
        };
        self.desk.stands[i].widget.let_go();
        match self.desk.drag.take() {
            Some(d) if d.moved => self.drop_widget(i),
            _ => Ok(()),
        }
    }
    /// The other widgets on a display, in its units.
    fn others(&self, i: usize, screen: usize) -> Vec<Box4> {
        self.desk
            .stands
            .iter()
            .enumerate()
            .filter(|(n, s)| *n != i && s.shown && s.screen == Some(screen))
            .map(|(_, s)| s.at)
            .collect()
    }
    fn drag_widget(&mut self, i: usize, to: POINT) -> Result<()> {
        let locked = self.bar.prefs.desk_widgets_locked;
        let Some(drag) = self.desk.drag.as_mut().filter(|_| !locked) else {
            return Ok(());
        };
        if !drag.moved {
            if (to.x - drag.from.x).abs().max((to.y - drag.from.y).abs()) < SLIP {
                return Ok(());
            }
            drag.moved = true;
            self.desk.stands[i].widget.let_go()
        }
        let (grab, resize) = (drag.grab, drag.resize);
        // It goes to the display the pointer is on, and takes its scale.
        let on = |s: &Screen| {
            s.connected
                && (s.rect.left..s.rect.right).contains(&to.x)
                && (s.rect.top..s.rect.bottom).contains(&to.y)
        };
        let was = self.desk.stands[i].screen.unwrap_or_default();
        let at = if resize {
            was
        } else {
            self.screens.iter().position(on).unwrap_or(was)
        };
        let (work, scale) = (self.screens[at].work, self.screens[at].scale);
        let room = room(work, scale);
        let pointer = (
            (to.x - work.left) as f32 / scale,
            (to.y - work.top) as f32 / scale,
        );
        let mut guides = vec![];
        let stand = &self.desk.stands[i];
        let mut size = (stand.at.2, stand.at.3);
        let mut place = (stand.at.0, stand.at.1);
        if resize {
            let plan = stand.widget.at;
            // The corner is held where it was taken, not at its very end.
            let next = place::sized(
                pointer.0 - place.0 + extent(plan.size).0 - grab.0.min(extent(plan.size).0),
                pointer.1 - place.1 + extent(plan.size).1 - grab.1.min(extent(plan.size).1),
            );
            if next == plan.size {
                return Ok(());
            }
            self.with_stand(i, |stand, s| {
                stand.widget.wear(next, Some(plan.face as u8), s)
            });
            size = extent(next);
            if let Some(d) = &mut self.desk.drag {
                // Held by the same part of the corner of the new size.
                d.grab = (
                    size.0 - (extent(plan.size).0 - grab.0),
                    size.1 - (extent(plan.size).1 - grab.1),
                )
            }
            place = place::seat(place::share(place, size, room), size, room);
        } else {
            let held = (pointer.0 - grab.0, pointer.1 - grab.1, size.0, size.1);
            (place, guides) = place::snap(held, &self.others(i, at), room)
        }
        let s = &mut self.desk.stands[i];
        let sheet = (place.0, place.1, size.0, size.1);
        let bounds = physical(sheet, work, scale);
        let other = s.scale != scale
            || bounds.right - bounds.left != s.bounds.right - s.bounds.left
            || bounds.bottom - bounds.top != s.bounds.bottom - s.bounds.top;
        (s.at, s.screen, s.scale) = (sheet, Some(at), scale);
        if other {
            (s.bounds, s.dirty, s.cache) = (bounds, true, None);
        } else if s.bounds != bounds {
            s.bounds = bounds;
            unsafe {
                SetWindowPos(
                    s.win.0,
                    None,
                    bounds.left,
                    bounds.top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )?
            }
            self.widget_glass(i)
        }
        self.show_guides(guides, work, scale)
    }
    /// Lines on the desktop for as long as a widget is dragged along them.
    fn show_guides(&mut self, guides: Vec<Guide>, work: RECT, scale: f32) -> Result<()> {
        if self.desk.guides.iter().map(|g| &g.1).eq(guides.iter()) {
            return Ok(());
        }
        let (_, hue) = self.widget_skin();
        self.desk.guides.truncate(guides.len());
        for (n, g) in guides.into_iter().enumerate() {
            if n == self.desk.guides.len() {
                self.desk.guides.push((window(true)?, g))
            }
            let place = |v: f32| (v * scale).round() as i32;
            let thick = place(1.).max(1);
            let (from, to) = (place(g.from), place(g.to).max(place(g.from) + 1));
            let bounds = if g.upright {
                RECT {
                    left: work.left + place(g.at),
                    top: work.top + from,
                    right: work.left + place(g.at) + thick,
                    bottom: work.top + to,
                }
            } else {
                RECT {
                    left: work.left + from,
                    top: work.top + place(g.at),
                    right: work.left + to,
                    bottom: work.top + place(g.at) + thick,
                }
            };
            let mut cache = None;
            self.renderer.frame(&mut cache, bounds, 1., |c| {
                c.fill(0., 0., 8192., 8192., 0., hue, 0.9)
            })?;
            let entry = &mut self.desk.guides[n];
            entry.1 = g;
            if let Some(cache) = cache {
                cache.submit(entry.0 .0, bounds, 255)?
            }
            unsafe {
                let _ = ShowWindow(entry.0 .0, SW_SHOWNOACTIVATE);
            }
        }
        Ok(())
    }
    /// Put a widget down: clear of the others, and remembered.
    fn drop_widget(&mut self, i: usize) -> Result<()> {
        self.desk.guides.clear();
        let s = &self.desk.stands[i];
        let (id, size) = (s.id, s.widget.at.size);
        let Some(at) = s.screen else {
            return Ok(());
        };
        let (work, scale) = (self.screens[at].work, self.screens[at].scale);
        let room = room(work, scale);
        let mut sheet = s.at;
        let resized = self
            .bar
            .prefs
            .desk_widgets
            .iter()
            .any(|w| w.id == id && w.size != size);
        if !resized {
            // The one that was dragged gives way to the ones that stand.
            let want = (sheet.0, sheet.1);
            let mut all = self.others(i, at);
            all.push(sheet);
            place::part(&mut all, room);
            sheet = all.pop().unwrap_or((want.0, want.1, sheet.2, sheet.3))
        }
        let key = self.screens[at].key.clone();
        for w in &mut self.bar.prefs.desk_widgets {
            if w.id == id {
                (w.x, w.y) = place::share((sheet.0, sheet.1), (sheet.2, sheet.3), room);
                (w.size, w.screen) = (size, key.clone())
            }
        }
        if resized {
            // The one that has grown stays, and the others make room: it
            // comes first in the list from here on.
            let list = &mut self.bar.prefs.desk_widgets;
            if let Some(n) = list.iter().position(|w| w.id == id) {
                let one = list.remove(n);
                list.insert(0, one)
            }
        }
        self.save_widgets()
    }
    fn save_widgets(&mut self) -> Result<()> {
        self.bar.persist();
        self.ui.dirty = true;
        // The weather is fetched while a widget shows it.
        self.configure_weather();
        self.place_widgets()
    }

    // ---- What they ask for ----

    /// Carry out what a click on a widget asks for, wherever it stands.
    pub fn widget_action(&mut self, kind: WidgetKind, action: Action) -> Result<()> {
        if !self.bar.writable {
            return Ok(());
        }
        let ms = artifacts::now_ms();
        let desk = &mut self.desk;
        match action {
            Action::Open => return self.open_widget(kind),
            Action::Refresh => self.refresh_weather(true),
            Action::Hour(_) | Action::Week(_) | Action::Drive(_) => {}
            Action::Length(minutes) => desk.focus.choose(minutes),
            Action::Start => {
                desk.focus.start(&mut self.notebook);
            }
            Action::Pause => {
                desk.focus.pause(&mut self.notebook, ms);
            }
            Action::Resume => {
                desk.focus.resume(&mut self.notebook);
            }
            Action::AddFive => {
                desk.focus.add(&mut self.notebook);
            }
            Action::Finish => {
                desk.focus.finish(&mut self.notebook, ms);
            }
            Action::Discard => {
                desk.focus.discard(&mut self.notebook);
            }
            Action::Media(i) => self.media(i.into()),
            Action::Seek(at) => self.media.seek(f32::from(at) / 1000.),
            Action::Agent(i) => self.agent_action(i.into(), None),
            Action::Note(id) => return self.show_settings_item(Some(NOTES_PAGE), Some(id)),
            Action::NewNote => return self.show_settings_tab(Some(NOTES_PAGE)),
        }
        self.desk.focus_due = Some(0.);
        self.ui.dirty = true;
        Ok(())
    }
    /// Open what a widget is about.
    fn open_widget(&mut self, kind: WidgetKind) -> Result<()> {
        let launch = |what: &str| {
            native::launch(what, "");
            Ok(())
        };
        match kind {
            WidgetKind::Clock => launch("ms-clock:"),
            WidgetKind::Weather => {
                self.refresh_weather(true);
                Ok(())
            }
            WidgetKind::Calendar | WidgetKind::Notes | WidgetKind::Timer => {
                self.show_settings_tab(Some(NOTES_PAGE))
            }
            WidgetKind::Media => {
                self.open_hub();
                Ok(())
            }
            WidgetKind::System => launch("taskmgr.exe"),
            WidgetKind::Battery => launch("ms-settings:powersleep"),
            WidgetKind::Storage => launch("ms-settings:storagesense"),
            WidgetKind::Agents => self.show_settings_tab(Some(AGENTS_PAGE)),
        }
    }
    /// Stand a new widget on the desktop, where there is room for it.
    pub fn add_widget(&mut self, kind: WidgetKind, near: Option<usize>) -> Result<()> {
        if self.bar.prefs.desk_widgets.len() >= DESK_WIDGETS {
            self.notice("The desktop holds sixteen widgets");
            return Ok(());
        }
        let at = near
            .filter(|s| self.screens[*s].connected)
            .unwrap_or(self.active);
        let screen = &self.screens[at];
        let room = room(screen.work, screen.scale);
        let size = extent(WidgetSize::Medium);
        let others = self.others(usize::MAX, at);
        // From the right upper corner down, where nothing else begins.
        let corner = (room.0, 0.);
        let place = place::nearest(corner, size, &others, room).unwrap_or(corner);
        let (x, y) = place::share(place, size, room);
        let used = |id: &u32| self.bar.prefs.desk_widgets.iter().any(|w| w.id == *id);
        let new = DeskWidget {
            id: (1..).find(|id| !used(id)).unwrap_or(1),
            kind,
            screen: screen.key.clone(),
            x,
            y,
            ..Default::default()
        };
        self.bar.prefs.desk_widgets.push(new);
        self.bar.prefs.desk_widgets_hidden = false;
        self.save_widgets()
    }

    // ---- The menu ----

    /// The menu of the widget with this id.
    fn widget_rows(&self, id: u32) -> Vec<Item> {
        let prefs = &self.bar.prefs;
        let Some(w) = prefs.desk_widgets.iter().find(|w| w.id == id) else {
            return vec![];
        };
        let stage = self.desk.focus.stage();
        let going = matches!(stage, Stage::Running | Stage::Paused);
        rows(w, prefs.desk_widgets_locked, going)
    }
    /// A page of that menu, or of the Dock's own for the desktop.
    pub fn widget_page(&self, page: Page) -> Vec<Item> {
        let prefs = &self.bar.prefs;
        let id = match self.popup_owner {
            Owner::Widget(id) => id,
            _ => 0,
        };
        let own = prefs.desk_widgets.iter().find(|w| w.id == id);
        match (page, own) {
            (Page::Faces, Some(w)) => {
                let worn = w.face.map_or_else(|| prefs.face(w.kind), usize::from);
                face_rows(w.kind, worn)
            }
            (Page::FocusOn, _) => {
                let name = self.desk.focus.now(artifacts::now_ms()).name;
                name_rows(&self.notebook.entries, &name)
            }
            (_, Some(_)) => add_rows(None),
            _ => add_rows(
                (!prefs.desk_widgets.is_empty())
                    .then_some((prefs.desk_widgets_hidden, prefs.desk_widgets_locked)),
            ),
        }
    }
    /// Carry out a row of a widget's menu. Nought is the desktop's own.
    pub fn widget_menu(&mut self, id: u32, ask: Do) -> Result<()> {
        if let Do::FocusOn(note) = ask {
            let note = self.notebook.entries.iter().find(|e| e.id == note);
            self.desk
                .focus
                .call(note.map_or("", |e| first_line(&e.body)));
            return Ok(());
        }
        if let Do::Act(action) = ask {
            return self.widget_action(WidgetKind::Timer, action);
        }
        let at = self.desk.stands.iter().find(|s| s.id == id);
        let screen = at.and_then(|s| s.screen);
        let kind = at.map(|s| s.widget.kind);
        let prefs = &mut self.bar.prefs;
        let own = prefs.desk_widgets.iter_mut().find(|w| w.id == id);
        match (ask, own) {
            (Do::Face(face), Some(w)) => w.face = Some(face),
            (Do::Size(size), Some(w)) => w.size = size,
            (Do::Add(kind), _) => return self.add_widget(kind, screen),
            (Do::Settings, _) => return self.show_settings_tab(settings_page(kind)),
            (Do::Lock, _) => prefs.desk_widgets_locked = !prefs.desk_widgets_locked,
            (Do::Hide, _) => prefs.desk_widgets_hidden = !prefs.desk_widgets_hidden,
            (Do::Remove, Some(_)) => prefs.desk_widgets.retain(|w| w.id != id),
            _ => return Ok(()),
        }
        self.save_widgets()
    }
}
/// The pages of Settings the widgets open.
const AGENTS_PAGE: usize = 7;
const NOTES_PAGE: usize = 10;
/// Where a kind of widget has its settings. The Settings page for widgets
/// takes the place of these when it is in the tree: this is the only thing
/// that has to change.
fn settings_page(kind: Option<WidgetKind>) -> Option<usize> {
    Some(match kind {
        Some(WidgetKind::Agents) => AGENTS_PAGE,
        Some(WidgetKind::Notes | WidgetKind::Calendar | WidgetKind::Timer) => NOTES_PAGE,
        Some(WidgetKind::Clock | WidgetKind::Weather) => webview_settings::DOCK_PAGE,
        _ => 0,
    })
}
/// `going` is whether a focus session is under way.
fn rows(w: &DeskWidget, locked: bool, going: bool) -> Vec<Item> {
    use menu::Action::{Sub, Widget};
    let size = |size: WidgetSize, name: &'static str| {
        Item::new(Widget(Do::Size(size)), name, Glyph::Window, "").on(w.size == size)
    };
    let mut rows = vec![Item::new(Sub(Page::Faces), "Face", kind_glyph(w.kind), "").more()];
    if w.kind == WidgetKind::Timer {
        rows.push(Item::new(Sub(Page::FocusOn), "Focus On", Glyph::Memo, "").more());
        if going {
            rows.extend([
                Item::new(
                    Widget(Do::Act(Action::AddFive)),
                    "Add 5 Minutes",
                    Glyph::Plus,
                    "",
                )
                .group(),
                Item::new(
                    Widget(Do::Act(Action::Finish)),
                    "Finish and Log",
                    Glyph::Check,
                    "",
                ),
                Item::new(
                    Widget(Do::Act(Action::Discard)),
                    "Discard",
                    Glyph::Close,
                    "",
                ),
            ])
        }
    }
    rows.extend([
        size(WidgetSize::Small, "Small").group(),
        size(WidgetSize::Medium, "Medium"),
        size(WidgetSize::Large, "Large"),
        Item::new(Sub(Page::Desktop), "Add Widget", Glyph::Plus, "")
            .more()
            .group(),
        Item::new(Widget(Do::Lock), "Lock All", Glyph::Lock, "").on(locked),
        Item::new(Widget(Do::Hide), "Hide All", Glyph::DisplayOff, ""),
        Item::new(Widget(Do::Settings), "Settings…", Glyph::Gear, "").group(),
        Item::new(Widget(Do::Remove), "Remove", Glyph::Trash, "").danger(),
    ]);
    rows
}
/// The newest open notes and reminders, to name a focus session after.
fn name_rows(entries: &[Entry], name: &str) -> Vec<Item> {
    const NAMES: usize = 8;
    let row = |id: u64, text: String, on: bool| {
        Item::new(menu::Action::Widget(Do::FocusOn(id)), text, Glyph::Memo, "").on(on)
    };
    let mut rows = vec![
        menu::back(),
        row(0, "Nothing in Particular".into(), name.is_empty()).group(),
    ];
    // A timer in the notebook is a count and not a thing to do.
    let open = entries.iter().filter(|e| !e.done && e.timer_ms == 0);
    let named = open.map(|e| (e.id, first_line(&e.body)));
    for (id, text) in named.filter(|(_, t)| !t.is_empty()).take(NAMES) {
        rows.push(row(id, text.to_owned(), text == name))
    }
    rows
}
fn face_rows(kind: WidgetKind, worn: usize) -> Vec<Item> {
    let mut rows = vec![menu::back()];
    for (n, name) in kind.faces().iter().enumerate() {
        let row = Item::new(
            menu::Action::Widget(Do::Face(n as u8)),
            *name,
            kind_glyph(kind),
            "",
        )
        .on(n == worn);
        rows.push(if n == 0 { row.group() } else { row })
    }
    rows
}
/// The kinds to add. `all` is whether the widgets there are hidden and
/// locked, where this page is the only one that speaks of them.
fn add_rows(all: Option<(bool, bool)>) -> Vec<Item> {
    let mut rows = vec![menu::back()];
    for (n, kind) in WidgetKind::ALL.iter().enumerate() {
        let row = Item::new(
            menu::Action::Widget(Do::Add(*kind)),
            kind.label(),
            kind_glyph(*kind),
            "",
        );
        rows.push(if n == 0 { row.group() } else { row })
    }
    if let Some((hidden, locked)) = all {
        let name = if hidden { "Show All" } else { "Hide All" };
        let glyph = if hidden {
            Glyph::Display
        } else {
            Glyph::DisplayOff
        };
        rows.push(Item::new(menu::Action::Widget(Do::Hide), name, glyph, "").group());
        rows.push(Item::new(menu::Action::Widget(Do::Lock), "Lock All", Glyph::Lock, "").on(locked))
    }
    rows
}

/// The sheet of a widget, from its left upper corner.
fn draw_sheet(c: &Canvas, widget: &Widget, skin: Palette) {
    let at = widget.at;
    crate::cards::sheet(c, at.w, at.h, at.r, skin, SHADOW)
}
/// What shows under the pointer, in the margin the words keep clear: a grip
/// to move it by and a corner to resize it by.
fn controls(c: &Canvas, at: Plan, p: Palette, t: f32) {
    let _ink = c.pale_scope(p.light);
    c.fade(t, || {
        c.fill(at.w / 2. - 14., 5., 28., 3., 1.5, WHITE, 0.5);
        // A quarter of a ring, concentric with the corner of the sheet.
        let r = at.r - 6.;
        let (x, y) = (at.w - at.r, at.h - at.r);
        let k = r * 0.5523;
        c.stroke(
            x + r,
            y,
            &[render::Path::Curve(x + r, y + k, x + k, y + r, x, y + r)],
            WHITE,
            0.6,
            2.5,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::tests;
    /// A slow pass has the loop look at everything again. That alone does
    /// not lower the widgets raised over the desktop. Explorer starting
    /// again does, also when a menu threw the message away.
    #[test]
    fn only_a_restart_of_explorer_lowers_raised_widgets() {
        let _com = events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        // Everything in the queue, as a menu's own loop takes it.
        let take = || unsafe {
            let (mut m, mut all) = (MSG::default(), vec![]);
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                all.push(m.message)
            }
            all
        };
        let created = native::TASKBAR_CREATED;
        app.desk.raised = true;
        take();
        native::say_again();
        assert!(take().contains(&created));
        events::hand_over(&mut app, &[created]);
        assert!(app.desk.raised);
        unsafe {
            let id = RegisterWindowMessageW(windows::core::w!("TaskbarCreated"));
            SendMessageW(app.search.hwnd(), id, None, None);
        }
        take();
        native::say_again();
        assert!(take().contains(&created));
        events::hand_over(&mut app, &[created]);
        assert!(!app.desk.raised);
    }
    #[test]
    fn a_window_is_as_large_as_its_sheet_and_its_shadow() {
        let work = RECT {
            left: -1920,
            top: 40,
            right: 0,
            bottom: 1080,
        };
        for scale in [1., 1.25, 1.5, 2.] {
            let b = physical((12., 12., SIDE, SIDE), work, scale);
            let side = ((SIDE + 2. * PAD) * scale).round() as i32;
            assert_eq!((b.right - b.left, b.bottom - b.top), (side, side));
            assert_eq!(b.left, -1920 + ((12. - PAD) * scale).round() as i32)
        }
    }
    /// A desk with widgets on it, one under the pointer and two guides, in
    /// each style: `SABLE_CARDS_OUT` as in `cards_review`.
    #[test]
    #[ignore]
    fn on_the_desktop() {
        use {WidgetKind::*, WidgetSize::*};
        let (r, _) = headless(16, 16).unwrap();
        let old = menu::SKIN.get();
        for (style, material, contrast) in [
            (InterfaceStyle::Sable, Material::LiquidGlass, false),
            (InterfaceStyle::Sable, Material::LightLiquidGlass, false),
            (InterfaceStyle::Dither, Material::PitchObsidian, false),
            (InterfaceStyle::Focus, Material::PitchObsidian, false),
            (InterfaceStyle::Sable, Material::Graphite, true),
            (InterfaceStyle::Dither, Material::LightLiquidGlass, true),
        ] {
            let mut set = tests::Set::new(style);
            set.prefs.increase_contrast = contrast;
            let (skin, hue) = tests::dress(&set.prefs, material);
            let skin = skin.reading_surface();
            let image = r
                .snapshot(1088., 552., 1., |c| {
                    let sky = [(0., 0x35507a, 1.), (0.6, 0xb98a94, 1.), (1., 0x6b4a5e, 1.)];
                    c.linear(0., 0., 1088., 552., 0., false, &sky);
                    for (i, (kind, size, face, x, y)) in [
                        (Clock, Small, 1, 12., 12.),
                        (Battery, Small, 1, 188., 12.),
                        (Weather, Medium, 0, 12., 188.),
                        (Media, Medium, 1, 12., 364.),
                        (Calendar, Large, 0, 364., 12.),
                        (System, Medium, 2, 364., 364.),
                        (Timer, Large, 0, 716., 12.),
                        (Storage, Small, 1, 716., 364.),
                        (Agents, Small, 1, 892., 364.),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let w = Widget::new(kind, size, Some(face), &set.sources());
                        c.local(x, y, 1., || {
                            draw_sheet(c, &w, skin);
                            w.draw(c, skin, hue);
                            if i == 2 {
                                controls(c, w.at, skin, 1.)
                            }
                        })
                    }
                    c.fill(352., 0., 1., 552., 0., hue, 0.9);
                    c.fill(0., 188., 1088., 1., 0., hue, 0.9)
                })
                .unwrap();
            let more = if contrast { "-contrast" } else { "" };
            let name = format!("desktop-{style:?}-{material:?}{more}.png").to_lowercase();
            crate::cards_review::save(&name, &image)
        }
        menu::SKIN.set(old)
    }
    /// What a desktop with six widgets costs in a minute, and what each
    /// holds. The windows are made and never shown: a picture is handed to
    /// Windows as it is on a desktop, and what the compositor does with it
    /// is not in these numbers.
    /// `cargo test -p sable --bin sable minute_of_six -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_minute_of_six_widgets() {
        let (r, _) = headless(16, 16).unwrap();
        let mut set = tests::Set::new(InterfaceStyle::Dither);
        let look = tests::dress(&set.prefs, Material::LiquidGlass);
        let look = (look.0.reading_surface(), look.1);
        let private = || platform_win::Stats::read().unwrap().private_mib * 1024.;
        let turn = |set: &mut tests::Set, s: &mut Stand, t: f64| {
            (set.now, set.ms) = (when::now(), artifacts::now_ms());
            if s.widget.kind == WidgetKind::System {
                set.vitals.read(t);
            }
            s.dirty |= s.widget.feed(&set.sources());
            s.due = t + s.widget.due() + 0.01
        };
        use {WidgetKind::*, WidgetSize::*};
        // A session at rest: one under way wakes its widget every second.
        set.stage(Stage::Idle);
        let desk = [
            (Clock, Small),
            (Weather, Medium),
            (Calendar, Medium),
            (Timer, Medium),
            (System, Medium),
            (Storage, Small),
        ];
        let make = |set: &mut tests::Set| -> Vec<Stand> {
            let make = |(i, (kind, size)): (usize, (WidgetKind, WidgetSize))| {
                let widget = Widget::new(kind, size, None, &set.sources());
                let mut s = Stand::new(i as u32 + 1, widget).unwrap();
                let (w, h) = extent(size);
                s.bounds = physical((12., 12., w, h), RECT::default(), 1.);
                turn(set, &mut s, now());
                while s.dirty || s.moving {
                    s.paint(&r, look, Motion::Balanced, false, now()).unwrap()
                }
                s
            };
            desk.into_iter().enumerate().map(make).collect()
        };
        // Fonts, brushes and light are the shell's own and there already.
        // Five desks show what one adds past the noise of the heap.
        drop(make(&mut set));
        let before = private();
        let mut desks: Vec<_> = (0..5).map(|_| make(&mut set)).collect();
        let held = (private() - before) / 30.;
        let kept = desks[0].iter().filter(|s| s.cache.is_some()).count();
        println!("a widget at rest: {held:.0} KB, {kept} of six keep their picture");
        for (kind, size) in desk {
            let (w, h) = extent(size);
            let picture = (w + 2. * PAD) * (h + 2. * PAD) * 4. / 1024.;
            println!("{kind:?} {size:?}: {picture:.0} KB of picture held by Windows")
        }
        let mut stands = desks.remove(0);
        drop(desks);
        let (mut wakes, mut paints) = (0, 0);
        let (start, cpu) = (now(), platform_win::cpu_time().unwrap());
        while now() - start < 60. {
            let t = now();
            let next = stands.iter().map(|s| s.due).fold(start + 60., f64::min);
            if next > t {
                std::thread::sleep(std::time::Duration::from_secs_f64(next - t));
                wakes += 1
            }
            for s in &mut stands {
                let t = now();
                if s.due <= t {
                    turn(&mut set, s, t)
                }
                while s.dirty || s.moving {
                    let t = now();
                    s.paint(&r, look, Motion::Balanced, false, t).unwrap();
                    paints += 1;
                    if s.moving {
                        std::thread::sleep(std::time::Duration::from_secs_f64(FRAME))
                    }
                }
            }
        }
        let used = (platform_win::cpu_time().unwrap() - cpu) as f64 / 10_000.;
        println!(
            "one minute: {used:.0} ms of one processor ({:.3}%), {wakes} wakes, {paints} pictures",
            used / 600.
        );
        assert!(wakes < 45)
    }
    #[test]
    fn the_menu_offers_every_choice_once() {
        let w = DeskWidget {
            id: 3,
            kind: WidgetKind::Clock,
            size: WidgetSize::Large,
            ..Default::default()
        };
        // A session under way is ended from the menu of any size.
        let timer = DeskWidget {
            kind: WidgetKind::Timer,
            ..Default::default()
        };
        assert_eq!(
            rows(&timer, false, true).len(),
            rows(&timer, false, false).len() + 3
        );
        let rows = rows(&w, true, true);
        let names: Vec<_> = rows.iter().map(|r| r.label().to_owned()).collect();
        assert_eq!(
            names,
            [
                "Face",
                "Small",
                "Medium",
                "Large",
                "Add Widget",
                "Lock All",
                "Hide All",
                "Settings…",
                "Remove"
            ]
        );
        let set = tests::Set::new(InterfaceStyle::Sable);
        let names = name_rows(&set.entries, "Send the invoice");
        // Every note but the running timer, under Back and no name at all.
        assert_eq!(names.len(), 2 + set.entries.len() - 1);
        let on: Vec<_> = names.iter().filter(|r| r.checked()).collect();
        assert_eq!((on.len(), on[0].label()), (1, "Send the invoice"));
        assert_eq!(face_rows(WidgetKind::Clock, 2).len(), 5);
        assert_eq!(add_rows(None).len(), 1 + WidgetKind::ALL.len());
        assert_eq!(
            add_rows(Some((true, false))).len(),
            3 + WidgetKind::ALL.len()
        )
    }
}
