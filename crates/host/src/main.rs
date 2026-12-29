#![windows_subsystem = "windows"]

mod access;
mod acts;
mod agents;
mod answers;
mod capture_poster;
mod capture_storage;
mod cards;
#[cfg(test)]
mod cards_review;
mod cockpit;
mod desktop;
mod dictation_activity;
mod dictations;
mod dock_sample;
mod drop_target;
mod edges;
mod editor_host;
mod embedded;
mod events;
mod export_agents;
mod export_avatar;
mod export_dock;
mod export_taskbar;
mod export_voice;
mod file_manager;
mod files;
#[path = "files/window.rs"]
mod files_window;
mod files_work;
mod fullscreen;
mod glass;
mod hold;
mod installed;
mod instruments;
mod items;
mod launcher;
#[cfg(test)]
mod linked;
mod live;
mod looking;
mod media;
mod memory;
mod menu;
mod native;
mod notch;
mod notebook;
mod notification_area;
mod page;
#[cfg(test)]
mod pixels;
mod popup;
mod proof;
mod record_host;
#[cfg(test)]
mod scenes;
#[cfg(test)]
mod settings_held;
mod shelf;
mod side;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../platform-win/src/stage.rs"]
mod stage;
mod steps;
mod switcher;
mod time_query;
mod times;
mod updates;
#[cfg(test)]
mod voice_frames;
mod voice_host;
mod weather;
mod webview_settings;
mod widgets;
mod window_preview;
mod windows_taskbar;
#[cfg(test)]
mod working_desktop;
use dock::Dock;
use island::{Island, State};
use launcher::Launcher;
use platform_win::*;
use render::*;
use std::rc::Rc;
use std::time::Duration;
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        System::{Com::*, Console::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
type AnyResult<T> = std::result::Result<T, Box<dyn std::error::Error>>;
/// The surface each kind of window shows: Notch, Dock, Search, Popups.
/// The numbers are also how the proofs name a surface.
const SURFACES: [SurfaceId; 4] = [
    SurfaceId::Notch,
    SurfaceId::Dock,
    SurfaceId::Search,
    SurfaceId::Popups,
];
const NOTCH: usize = 0;
const DOCK: usize = 1;
const SEARCH: usize = 2;
const MENU: usize = 3;
/// Seconds a display change waits for the ones that follow it. Windows
/// reports one change of arrangement as a burst of messages.
const REFLOW_WAIT: f64 = 0.3;

/// One window the shell draws on, and what it last drew there.
pub struct Surface {
    pub win: Window,
    pub cache: Option<Cache>,
    pub bounds: RECT,
    pub scale: f32,
    pub motion: bool,
    pub dirty: bool,
    /// The window is on screen.
    pub shown: bool,
    /// For one that keeps no display's clock.
    pace: edges::Pace,
}
impl Surface {
    fn new(focusable: bool) -> Result<Self> {
        Ok(Self {
            win: native::window(focusable)?,
            cache: None,
            bounds: RECT::default(),
            scale: 1.,
            motion: false,
            dirty: false,
            shown: false,
            pace: Default::default(),
        })
    }
    /// Something on it is still to be drawn.
    fn owes(&self) -> bool {
        self.motion || self.dirty
    }
    pub fn hwnd(&self) -> HWND {
        self.win.0
    }
    fn show(&mut self, on: bool) {
        if self.shown != on {
            self.shown = on;
            if !on {
                if let Some(cache) = &self.cache {
                    cache.clear_overlay();
                }
            }
            unsafe {
                let _ = ShowWindow(self.win.0, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }
    /// Put the window on screen without giving it the focus.
    pub fn show_quiet(&mut self) {
        self.show(true)
    }
    pub fn hide(&mut self) {
        self.show(false)
    }
}
/// One display and what the shell shows on it. A display seen once keeps
/// its entry and its windows for as long as the shell runs: unplugged, its
/// windows are hidden and their pictures dropped, and plugged back in it
/// takes them up again. A monitor handle is never kept: every layout pass
/// asks Windows for the displays afresh and finds each one by its key.
pub struct Screen {
    pub key: MonitorKey,
    pub name: String,
    pub rect: RECT,
    pub work: RECT,
    pub scale: f32,
    pub primary: bool,
    pub connected: bool,
    /// A full-screen app covers this display.
    pub fullscreen: bool,
    edges: edges::Edges,
    dock_clock: edges::DockClock,
    /// The Notch paints on this display's own frames too, never faster than
    /// it used to, and steps its status lights more slowly still.
    notch_clock: edges::DockClock,
    /// The settings put a Dock, a Notch, on this display.
    pub dock_wanted: bool,
    pub notch_wanted: bool,
    /// Hold the resting line off screen between visits to the recorder.
    record_hover: bool,
    /// This display's Dock: its window, and its own view of the shared
    /// pins. The pointer on one display's Dock moves nothing on another's.
    pub dock: Option<(Surface, Dock)>,
    pub notch: Option<(Surface, Island)>,
    dock_lights: Option<dock::BadgeLights>,
    notch_lights: Option<island::AmbientLights>,
    /// Takes files dragged onto this display's Dock.
    drop: Option<drop_target::Registration>,
    /// Takes files dragged onto this display's Notch, for the Shelf.
    shelf_drop: Option<drop_target::Registration>,
}
impl Screen {
    fn new() -> Self {
        Self {
            key: MonitorKey::default(),
            name: String::new(),
            rect: RECT::default(),
            work: RECT::default(),
            scale: 1.,
            primary: false,
            connected: false,
            fullscreen: false,
            edges: Default::default(),
            dock_clock: Default::default(),
            notch_clock: Default::default(),
            dock_wanted: false,
            notch_wanted: false,
            record_hover: false,
            dock: None,
            notch: None,
            dock_lights: None,
            notch_lights: None,
            drop: None,
            shelf_drop: None,
        }
    }
    pub fn monitor(&self) -> Monitor {
        Monitor {
            work: self.work,
            screen: self.rect,
            scale: self.scale,
        }
    }
    pub fn dock(&self) -> &Dock {
        &self.dock.as_ref().expect("this display has a Dock").1
    }
    pub fn dock_mut(&mut self) -> &mut Dock {
        &mut self.dock.as_mut().expect("this display has a Dock").1
    }
    pub fn dock_surface(&self) -> &Surface {
        &self.dock.as_ref().expect("this display has a Dock").0
    }
    pub fn dock_surface_mut(&mut self) -> &mut Surface {
        &mut self.dock.as_mut().expect("this display has a Dock").0
    }
    pub fn island(&self) -> &Island {
        &self.notch.as_ref().expect("this display has a Notch").1
    }
    pub fn island_mut(&mut self) -> &mut Island {
        &mut self.notch.as_mut().expect("this display has a Notch").1
    }
    pub fn notch_surface(&self) -> &Surface {
        &self.notch.as_ref().expect("this display has a Notch").0
    }
    pub fn notch_surface_mut(&mut self) -> &mut Surface {
        &mut self.notch.as_mut().expect("this display has a Notch").0
    }
    /// Whether this display's Dock is on screen now.
    pub fn dock_visible(&self) -> bool {
        self.connected
            && self.dock_wanted
            && (!self.fullscreen || self.edges.exiting || self.edges.keyed)
            && self.edges.bottom.x > 0.
    }
    /// The Notch stays through a full-screen app while it is doing
    /// something: listening, open, or saying what Ask does. At rest it steps
    /// aside.
    pub fn notch_visible(&self) -> bool {
        self.connected
            && self.notch_wanted
            && (self.notch_says()
                || !self.fullscreen && !self.record_hover && self.edges.top.x > 0.)
    }
    /// The Notch has more to show than what it rests with.
    pub fn notch_says(&self) -> bool {
        self.notch
            .as_ref()
            .is_some_and(|n| n.1.state != State::Rest || n.1.steps.speaks())
    }
}
/// Which of the shell's windows a message is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Notch(usize),
    Dock(usize),
    Search,
    Menu,
    /// The Side Notch at the screen edge.
    Side,
}

/// Per-layout choices shared by existing and newly connected displays.
/// Resolve the date, shortcuts and installed voice engine only once.
struct DesktopStyle {
    hues: [u32; 4],
    short_date: String,
    engine_label: &'static str,
    controls: Vec<(usize, String, String)>,
    drawer: Vec<(usize, String, String)>,
}

struct App {
    /// The keyboard on the shell's surfaces, and what a screen reader is
    /// told of them.
    access: access::Access,
    agents: agents::Monitor,
    media: media::Monitor,
    area: notification_area::Area,
    hover_panel: Option<(usize, Option<f64>)>,
    meter: Option<settings::VoiceMeter>,
    voice_start: f64,
    notebook: notebook::Notebook,
    activity: dictation_activity::Activity,
    dictations: dictations::Dictations,
    memory: memory::Store,
    /// What Ask is doing on this PC, and what of it can be taken back.
    acts: acts::Acts,
    /// What Ask does and did, as the Notch shows it.
    deeds: steps::Deeds,
    /// Apps that have ended, each looked for once more.
    quits: Vec<live::Worker<Option<String>>>,

    settings: Option<live::Worker<(settings::States, settings::Network)>>,
    control: Option<live::Worker<bool>>,
    scan: Option<live::Worker<discovery::Inventory>>,
    rescan: bool,
    /// When the Docks come in at the latest, with their apps or without. The
    /// first look at the installed apps sets it, and its end moves it to the
    /// past.
    apps_by: Option<f64>,
    trim_at: Option<f64>,

    /// Every display the shell has seen, connected or not.
    screens: Vec<Screen>,
    /// The display whose Dock, and whose Notch, the handlers speak of: the
    /// one the pointer is on. Always a display that has one.
    dock_at: usize,
    notch_at: usize,
    /// Search and the menu are one window each, placed on the display
    /// they are opened from. Search also carries the tray icon and the
    /// shell hook: it is never unplugged.
    search: Surface,
    /// The caret in Search owes a step, and when it owes the next.
    caret: bool,
    caret_at: f64,
    menu: Surface,
    /// The Side Notch: its window, what it shows, the hover that opens it,
    /// the wait that closes it, when it last painted, and its timers' mark.
    side: Surface,
    side_notch: side::Side,
    side_open_at: Option<f64>,
    side_close_at: Option<f64>,
    side_painted: f64,
    side_timers: u64,
    side_overlay: Option<side::OverlayKey>,
    /// Displays to lay out in place of the ones Windows reports. A proof
    /// sets this to unplug and replug a display that stays connected.
    displays: Option<Vec<screens::Display>>,
    /// What covers each display, in place of looking. Set by a proof.
    covers: Option<Vec<bool>>,
    /// When a waiting display change is laid out.
    reflow_at: Option<f64>,
    hover_open: Option<(usize, f64)>,
    last_skip: f64,
    reply_until: Option<f64>,
    /// When to look again at what covers each display. A window takes a
    /// moment to reach full screen, so one event asks for two looks.
    cover_at: [Option<f64>; 2],
    cover: Option<fullscreen::Watch>,
    /// Whether anyone can see the desktop, as Windows last said.
    seen: seen::Seen,
    /// The display the user was last seen working on.
    active: usize,
    /// The display the next opening of Search goes to, whatever the
    /// setting: the one a Dock asked from.
    search_on: Option<usize>,
    /// The Windows contrast theme in use. Tests set one of their own.
    theme: Option<ContrastTheme>,
    /// Layout passes run, for the proofs.
    layouts: u32,
    /// Docks take dropped files. Only the interactive shell and the proof
    /// of drops register for them.
    drops: bool,

    ui: webview_settings::Settings,
    hotkeys: Hotkey,
    chord_hook: Option<chord::ChordHook>,
    capturing_hotkey: Option<HotkeyAction>,
    pending_action_chord: Option<HotkeyAction>,
    tray_dirty: bool,
    hotkey: String,
    closing: bool,
    exiting_popup: Option<menu::Menu>,
    popup: Option<menu::Menu>,
    /// The display whose Dock the menu was opened from.
    popup_on: usize,
    /// What the menu is for: a Dock, a Shelf item or a pinned capture.
    popup_owner: popup::Owner,
    /// The shortcuts bound for region, screen, OCR, record region, and record screen.
    /// Any shortcut held by another app is empty.
    capture_keys: [String; 5],
    /// Out-of-process screen recorder (`--record-host`).
    recorder: record_host::Recorder,
    /// On-demand WebView2 annotation editor (`--editor-host`).
    editor: editor_host::Editor,
    /// The shortcuts bound for Dictate and Ask.
    voice_keys: [String; 2],
    /// Native WASAPI + WinHTTP + SpeechSynthesizer voice pipeline.
    voice_engine: voice::pipeline::Engine,
    /// The research running behind the voice turn that asked for it, and
    /// its outcome while the Notch is busy with something else.
    research: voice::research::Desk,
    research_news: Option<voice_host::ResearchNews>,
    write_reply: Option<std::sync::mpsc::Sender<bool>>,
    edit_review: Option<(String, std::sync::mpsc::Sender<voice::pipeline::EditChoice>)>,
    /// Foreground window captured at voice key-down for gated text insertion.
    voice_target: Option<insert::WindowIdentity>,
    session_style: Option<CleanupStyle>,
    previous_turn: Option<(String, String)>,
    reply_route: Option<(VoiceMode, String)>,
    reply_id: Option<u64>,
    redirect: Option<std::sync::mpsc::Receiver<()>>,
    /// Active standard-hotkey hold-to-talk `(vk, down_at_sec)` polled ONLY while recording.
    voice_hold: Option<(u16, f64)>,
    dictation_tap: Option<f64>,
    preview_wheel: Option<(u32, bool, f32)>,
    /// Active modifier-only chord gesture (`Ctrl+Win` / `Ctrl+Win+Shift`).
    voice_chord: voice_host::VoiceChord,
    pending_voice_cue: Option<(f64, voice::tts::Cue)>,
    /// Most recent gated insertion outcome (for diagnostics and proofs).
    voice_last_insert: Option<insert::InsertOutcome>,
    /// A card to read, in the menu's window: the drives and the network.
    card: Option<menu::Card>,
    exiting_card: Option<menu::Card>,
    /// The widgets on the desktop, and the focus session they share.
    desk: widgets::desk::Desk,
    /// When the Dock's instruments are read again.
    instruments: instruments::Instruments,
    /// The widgets in an open Hub, and what the Notch says of the battery.
    extras: notch::Extras,
    /// What each kind of window is drawn with: Notch, Dock, Search, Popups.
    palettes: [Palette; 4],
    /// What the compositor does to the desktop behind each kind of window,
    /// in the order of `palettes`. Used only under glass.
    backdrops: [glass::Backdrop; 4],
    /// The compositor blur behind glass surfaces. Absent while every
    /// surface is solid, so an opaque shell pays nothing for it.
    glass: Option<glass::Glass>,
    /// The compositor refused. Glass falls back to a thicker tint.
    glass_failed: bool,
    /// The compositor shows the desktop but will not tone it. The tint
    /// then keeps the floor that carries the ink on its own.
    glass_untoned: bool,
    /// The capture tools draw with it too, while they are up.
    renderer: Rc<Renderer>,
    bar: Launcher,
    previews: window_preview::Previews,
    switcher: switcher::Switcher,
    switcher_failed: bool,
    /// Folders and files the shell looks into without a window of Files.
    looking: looking::Looking,
    /// What the Dock's shortcuts and widgets show, and the work behind it.
    items: items::Items,

    /// What the Hardware page last read from this PC, and the work in hand.
    hw: hardware::Hardware,
    hw_read: Option<live::Worker<hardware::Hardware>>,
    hw_act: Option<live::Worker<bool>>,
    hw_next: Option<hardware::Action>,
    hw_at: f64,
    mic: Option<settings::VoiceMeter>,
    mic_at: f64,
    mic_level: f32,
    /// Pictures already encoded for the Settings page, by app.
    icon_urls: std::collections::HashMap<String, (usize, String)>,
    suite_urls: std::collections::HashMap<String, String>,
    wallpaper: Option<String>,
    assets_sent: std::collections::HashMap<String, u64>,

    target: Option<Target>,
    visible: bool,
    reduce: bool,
    clock: String,
    weather: weather::Weather,
    updates: updates::Updates,
    windows_taskbar: windows_taskbar::Hidden,
    handover: file_manager::Handover,
    /// The steps of the start that waited for the user's settings, as they
    /// were taken: see `BEGIN`. None as long as those are not known.
    begun: Vec<&'static str>,
    /// When files that are held are asked for again.
    unread_at: Option<f64>,
    /// Whether the user has heard that the settings are held, and that
    /// other files are.
    told: (bool, bool),
    /// What was damaged, and where it was put, for a message with room for
    /// it.
    lost: Vec<(&'static str, std::path::PathBuf)>,
}
/// Seconds between two looks at files that are held.
const AGAIN: f64 = 3.;
/// How long Sable waits for a held file as it closes.
const LAST: Duration = Duration::from_secs(1);
type Step = (&'static str, bool, fn(&mut App));
/// What the start does once the user's settings are known, in order. The
/// usual start and one that had to wait for them take the same steps. Those
/// marked reach outside the data folder, and a test only names them.
const BEGIN: [Step; 6] = [
    ("shortcuts", true, |app| {
        if app.bar.prefs.hotkeys != HotkeyPrefs::default() {
            app.rebind_hotkeys();
        } else {
            app.sync_chord_hook();
        }
    }),
    ("files", true, |app| {
        app.bar.files = Some(live::FileWorker::new(app.bar.prefs.clone()))
    }),
    ("stores", false, App::open_stores),
    ("dictations", false, |app| {
        if let Some(dir) = storage::data_dir() {
            app.open_dictations(&dir.join("dictations"))
        }
    }),
    ("agents", true, |app| {
        app.upgrade_hooks();
        app.monitor_agents()
    }),
    ("updates", true, App::automatic_updates),
];
/// Once the stores are open, read settings while DirectWrite starts up.
/// If the windows are ready first, start the read there instead so that
/// held notes and held settings can wait at the same time.
fn open_profile<W, S: Send>(
    windows: impl FnOnce() -> Result<W>,
    stores: impl Fn() -> S + Sync,
    read: impl Fn() -> Option<Vec<u8>> + Sync,
) -> Result<(W, S, Option<Vec<u8>>)> {
    let state = std::sync::OnceLock::new();
    let (app, opened) = std::thread::scope(|scope| -> Result<_> {
        let task = std::thread::Builder::new().spawn_scoped(scope, || {
            let opened = stores();
            state.get_or_init(&read);
            opened
        });
        let app = windows()?;
        state.get_or_init(&read);
        let opened = match task {
            Ok(task) => task.join().unwrap(),
            Err(_) => stores(),
        };
        Ok((app, opened))
    })?;
    Ok((app, opened, state.into_inner().unwrap()))
}
impl App {
    fn new(live: bool) -> Result<Self> {
        let mut app = Self::create(live)?;
        app.layout()?;
        Ok(app)
    }
    /// Create the message queue before any worker can post to it. Search
    /// owns this window even when every display is unplugged.
    fn anchor() -> Result<Surface> {
        live::keep_components();
        Surface::new(true)
    }
    fn create(live: bool) -> Result<Self> {
        let mut app = Self::windows(live, Self::anchor()?)?;
        app.notebook = notebook::Notebook::open(live);
        app.memory = memory::Store::open(live);
        Ok(app)
    }
    /// Only after claiming the profile. Let the app scan and the icon cache
    /// get under way while DirectWrite and Direct2D start up.
    fn interactive() -> Result<(Self, Option<Vec<u8>>)> {
        let search = Self::anchor()?;
        let started = now();
        let scan = live::first_scan();
        let icons = live::icons(None);
        let (mut app, stores, state) = open_profile(
            || Self::windows(true, search),
            || (notebook::Notebook::open(true), memory::Store::open(true)),
            storage::read_state,
        )?;
        app.take_first_scan(scan, started);
        app.bar.icons = Some(icons);
        // The Side Notch needs its timers on the very first layout.
        (app.notebook, app.memory) = stores;
        app.check_start_settings(state.as_deref());
        Ok((app, state))
    }
    // Keep the desktop hidden until the shell knows which displays, style
    // and accessibility settings to use. Proofs start with the sample layout.
    fn windows(live: bool, search: Surface) -> Result<Self> {
        Ok(Self {
            access: Default::default(),
            agents: Default::default(),
            media: Default::default(),
            area: Default::default(),
            hover_panel: None,
            meter: None,
            voice_start: 0.,
            notebook: Default::default(),
            activity: dictation_activity::Activity::default(),
            dictations: Default::default(),
            memory: Default::default(),
            acts: Default::default(),
            deeds: Default::default(),
            quits: vec![],

            settings: None,
            control: None,
            scan: None,
            rescan: false,
            apps_by: None,
            trim_at: None,

            screens: vec![],
            dock_at: 0,
            notch_at: 0,
            search,
            caret: false,
            caret_at: 0.,
            menu: Surface::new(true)?,
            side: Surface::new(false)?,
            side_notch: Default::default(),
            side_open_at: None,
            side_close_at: None,
            side_painted: 0.,
            side_timers: 0,
            side_overlay: None,
            displays: None,
            covers: None,
            reflow_at: None,
            hover_open: None,
            last_skip: -1.,
            reply_until: None,
            cover_at: [None; 2],
            cover: None,
            seen: Default::default(),
            active: 0,
            search_on: None,
            theme: None,
            layouts: 0,
            drops: false,

            ui: Default::default(),
            hotkeys: Hotkey::default(),
            chord_hook: None,
            capturing_hotkey: None,
            pending_action_chord: None,
            tray_dirty: false,
            hotkey: String::new(),
            closing: false,
            exiting_popup: None,
            popup: None,
            popup_on: 0,
            popup_owner: Default::default(),
            capture_keys: Default::default(),
            recorder: Default::default(),
            editor: Default::default(),
            voice_keys: Default::default(),
            voice_engine: voice_host::new_engine(),
            research: voice_host::new_desk(),
            research_news: None,
            write_reply: None,
            edit_review: None,
            voice_target: None,
            session_style: None,
            previous_turn: None,
            reply_route: None,
            reply_id: None,
            redirect: None,
            voice_hold: None,
            dictation_tap: None,
            preview_wheel: None,
            voice_chord: voice_host::VoiceChord::None,
            pending_voice_cue: None,
            voice_last_insert: None,
            card: None,
            exiting_card: None,
            desk: Default::default(),
            instruments: Default::default(),
            extras: Default::default(),
            palettes: [POPUP; 4],
            backdrops: Default::default(),
            glass_untoned: false,
            glass: None,
            glass_failed: false,
            renderer: Rc::new(Renderer::new()?),
            bar: Launcher::new(live),
            previews: Default::default(),
            switcher: Default::default(),
            switcher_failed: false,
            looking: Default::default(),
            items: Default::default(),

            hw: Default::default(),
            hw_read: None,
            hw_act: None,
            hw_next: None,
            hw_at: 0.,
            mic: None,
            mic_at: 0.,
            mic_level: -1.,
            icon_urls: Default::default(),
            suite_urls: Default::default(),
            wallpaper: None,
            assets_sent: Default::default(),

            target: None,
            visible: false,
            reduce: false,
            clock: native::clock_text(20, 39, ClockFormat::Hour12),
            weather: Default::default(),
            updates: Default::default(),
            windows_taskbar: Default::default(),
            handover: Default::default(),
            begun: vec![],
            unread_at: None,
            told: Default::default(),
            lost: vec![],
        })
    }
    fn first_layout(&mut self, state: Option<&[u8]>) -> Result<()> {
        self.bar.writable = true;
        if let Some(bytes) = state {
            self.bar.prefs = Preferences::restore(bytes);
        }
        self.layout()
    }
    /// A new profile and settings held by another program both come back
    /// empty. Only a new profile may start what is on by default.
    fn check_start_settings(&mut self, state: Option<&[u8]>) {
        if state.is_none() && storage::held() {
            self.bar.prefs = Preferences::cautious()
        }
    }
    #[cfg(test)]
    fn settings_at_start(&mut self) -> Option<Vec<u8>> {
        let state = storage::read_state();
        self.check_start_settings(state.as_deref());
        state
    }
    /// The rest of the start, with the first layout in place. Settings that
    /// are held are asked for again, and it goes on from there.
    fn start(&mut self, read: bool) {
        if read || !storage::held() {
            self.begin()
        }
        self.check_state()
    }
    fn begin(&mut self) {
        for (name, outside, step) in BEGIN {
            self.begun.push(name);
            if !(outside && cfg!(test)) {
                step(self)
            }
        }
    }
    /// Read what Sable keeps in files of its own, as far as it is still to
    /// be read. Until then nothing is written to such a file.
    fn open_stores(&mut self) {
        self.notebook.reopen();
        self.reopen_memory();
        let Some(dir) = storage::data_dir().filter(|_| !self.begun.is_empty()) else {
            return;
        };
        if self.activity.unread() {
            self.activity.reopen(dir.join("dictation-counts.json"))
        }
        if self.desk.focus.unread() {
            let now = artifacts::now_ms();
            self.desk.focus.reopen(&dir, &mut self.notebook, now)
        }
        // The Shelf's store lives beside the settings, never elsewhere.
        if self.bar.shelf.store.is_none() {
            self.shelf_open(&dir.join("artifacts"))
        }
        self.ui.dirty = true
    }
    /// Whether one of those is still to be read. Before the settings are
    /// known only the notes and the memory are open at all.
    fn unread_stores(&self) -> bool {
        let rest =
            self.activity.unread() || self.desk.focus.unread() || self.bar.shelf.store.is_none();
        self.notebook.held || self.memory.held || (rest && !self.begun.is_empty())
    }
    /// Say what became of files in trouble, once each, and see that those
    /// which are held are asked for again. Looked at after the start, after
    /// a save that failed and each minute.
    fn check_state(&mut self) {
        let (settings, stores) = (storage::held(), self.unread_stores());
        // One that is free again in a moment is no news.
        let again = self.unread_at.is_some();
        let at = self.unread_at.unwrap_or_else(|| now() + AGAIN);
        self.unread_at = (settings || stores).then_some(at);
        self.told = (self.told.0 && settings, self.told.1 && stores);
        if let Some(news) = storage::news() {
            match news {
                storage::News::Restored => self.notice("Settings restored from backup"),
                storage::News::Lost(file) => {
                    self.lost.push(("Your settings", file));
                    self.notice(
                        "Couldn’t read your settings. Using defaults. Your old file is kept.",
                    )
                }
            }
        } else if settings && !self.told.0 {
            self.told.0 = true;
            // Before they are known, a change is not kept for later.
            self.notice(if self.begun.is_empty() {
                "Couldn’t read your settings. Retrying. Changes made now won’t be kept."
            } else {
                "Couldn’t save your settings. Trying again in a moment."
            })
        } else if self.bar.shelf.notice_until.is_some() {
            // One at a time. The rest is said on the next look.
        } else if let Some(file) = self.notebook.aside.take() {
            self.lost.push(("Your notes", file));
            self.notice("Couldn’t read your notes. Starting fresh. Your old file is kept.")
        } else if stores && again && !self.told.1 {
            self.told.1 = true;
            self.notice("Couldn’t read some files. Trying again in a moment.")
        }
    }
    /// Ask once more for files that are held.
    fn ask_again(&mut self, t: f64) -> Result<()> {
        self.unread_at = Some(t + AGAIN);
        let free = storage::read_again(Duration::ZERO);
        let mut shown = Ok(());
        // The copy can stand in for settings before they may be saved again.
        let late = self.begun.is_empty().then(storage::read_state);
        if let Some(state) = late.filter(|state| free || state.is_some()) {
            // From here on it is as if they had been there from the start.
            // The pins first: a change of preferences saves them all.
            let state = state.unwrap_or_default();
            self.bar.adopt(&state);
            // A picture Windows refuses just now is drawn again by the loop,
            // and keeps nothing below from its start.
            shown = self.change_preferences(Preferences::restore(&state));
            self.begin();
            self.sync_windows_taskbar();
            // Search has no row yet for an app only these settings name.
            self.scan();
            self.notice("Your settings are back")
        } else {
            self.open_stores()
        }
        self.check_state();
        shown
    }
    /// What is left to do once the loop has ended.
    fn end(&mut self) {
        folders::let_go_all();
        self.restore_windows_taskbar();
        // A screen that was only tried goes back now, and the PC may sleep.
        tune::end();
        // Nobody saves what is owed after this.
        storage::read_again(LAST);
    }

    // ---- The surfaces, by display ----

    pub fn dock(&self) -> &Dock {
        self.screens[self.dock_at].dock()
    }
    pub fn dock_mut(&mut self) -> &mut Dock {
        self.screens[self.dock_at].dock_mut()
    }
    pub fn island(&self) -> &Island {
        self.screens[self.notch_at].island()
    }
    pub fn island_mut(&mut self) -> &mut Island {
        self.screens[self.notch_at].island_mut()
    }
    /// The window, place and scale of a surface by its number. For a Dock
    /// or a Notch, the one the handlers speak of.
    pub fn surface(&self, i: usize) -> &Surface {
        match i {
            NOTCH => self.screens[self.notch_at].notch_surface(),
            DOCK => self.screens[self.dock_at].dock_surface(),
            SEARCH => &self.search,
            _ => &self.menu,
        }
    }
    pub fn win(&self, i: usize) -> HWND {
        self.surface(i).hwnd()
    }
    pub fn bounds(&self, i: usize) -> RECT {
        self.surface(i).bounds
    }
    pub fn scale(&self, i: usize) -> f32 {
        self.surface(i).scale
    }
    /// Which window a message is for.
    pub fn role(&self, hwnd: HWND) -> Option<Role> {
        if hwnd.is_invalid() {
            return None;
        }
        if hwnd == self.search.hwnd() {
            return Some(Role::Search);
        }
        if hwnd == self.menu.hwnd() {
            return Some(Role::Menu);
        }
        if hwnd == self.side.hwnd() {
            return Some(Role::Side);
        }
        self.screens.iter().enumerate().find_map(|(s, screen)| {
            if screen.dock.as_ref().is_some_and(|d| d.0.hwnd() == hwnd) {
                Some(Role::Dock(s))
            } else if screen.notch.as_ref().is_some_and(|n| n.0.hwnd() == hwnd) {
                Some(Role::Notch(s))
            } else {
                None
            }
        })
    }
    /// Whether a window is one of the shell's own surfaces.
    pub fn owns(&self, raw: isize) -> bool {
        self.role(HWND(raw as _)).is_some()
    }
    /// The connected displays, by their place in the pool.
    pub fn connected(&self) -> Vec<usize> {
        (0..self.screens.len())
            .filter(|s| self.screens[*s].connected)
            .collect()
    }
    /// The displays that show a Dock now.
    pub fn docks(&self) -> Vec<usize> {
        (0..self.screens.len())
            .filter(|s| self.screens[*s].dock.is_some() && self.screens[*s].dock_visible())
            .collect()
    }
    /// Every display with a Dock made for it, shown or not.
    fn all_docks(&self) -> Vec<usize> {
        (0..self.screens.len())
            .filter(|s| self.screens[*s].dock.is_some())
            .collect()
    }
    fn all_notches(&self) -> Vec<usize> {
        (0..self.screens.len())
            .filter(|s| self.screens[*s].notch.is_some())
            .collect()
    }
    /// Draw every Dock again: the pins, the clock or the look changed.
    pub fn mark_docks(&mut self) {
        for s in &mut self.screens {
            if let Some(d) = &mut s.dock {
                d.0.dirty = true
            }
        }
    }
    pub fn mark_notches(&mut self) {
        for s in &mut self.screens {
            if let Some(n) = &mut s.notch {
                n.0.dirty = true
            }
        }
    }
    /// Whether a Dock or a Notch is on its way in or out where that can be
    /// seen. A slide has no end on a display that is gone, nor on a locked
    /// PC, where the pointer cannot be read. It ends when they are back.
    fn sliding(&self) -> bool {
        !self.seen.hidden() && self.screens.iter().any(|s| s.connected && s.edges.moving)
    }
    /// Whether anything is in motion and wants another frame.
    pub fn moving(&self) -> bool {
        self.search.motion
            || self.menu.motion
            || self.side.motion
            || self.sliding()
            || self.screens.iter().any(|s| {
                s.dock.as_ref().is_some_and(|d| d.0.motion)
                    || s.notch.as_ref().is_some_and(|n| n.0.motion)
            })
    }

    /// How many display frames the Notch may let pass before it paints.
    /// Anything the pointer or an event changed has the next frame. Lights
    /// that step on their own take every few frames, which looks the same.
    fn notch_stride(&self, s: &Screen, surface: &Surface, island: &Island) -> f64 {
        if surface.dirty {
            1.
        } else if island.ambient {
            s.notch_clock.stride_at(self.bar.prefs.light_steps())
        } else if self.reduce {
            s.notch_clock.stride(true)
        } else {
            1.
        }
    }

    /// The same for the Dock. Once all that moves on it is the lights of an
    /// agent's badge, they step with the Notch's, at the rate the motion
    /// setting names. A drawn emblem turns smoothly and keeps every frame.
    fn dock_stride(&self, s: &Screen, surface: &Surface) -> f64 {
        // The light of an app that is starting steps with them.
        let launch = s.dock.as_ref().is_some_and(|(_, d)| d.launch_light_only);
        if surface.dirty || s.edges.dock_moved || s.dock_lights.is_none() && !launch {
            1.
        } else {
            s.dock_clock.stride_at(self.bar.prefs.light_steps())
        }
    }
    /// The wait for the next step of lights that move with nothing else.
    fn next_step(&self, now: f64) -> Option<f64> {
        self.screens
            .iter()
            .flat_map(|s| {
                let notch = s.notch.as_ref().and_then(|(surface, island)| {
                    let stride = self.notch_stride(s, surface, island);
                    (surface.shown && surface.motion && stride > 1. && !self.notch_holds(s))
                        .then(|| s.notch_clock.wait_every(now, stride))
                });
                let dock = s.dock.as_ref().and_then(|(surface, _)| {
                    let stride = self.dock_stride(s, surface);
                    (surface.shown && surface.motion && stride > 1. && !self.dock_holds(s))
                        .then(|| s.dock_clock.wait_every(now, stride))
                });
                [notch, dock]
            })
            .flatten()
            .reduce(f64::min)
    }

    /// Whether the caret in Search breathes. See `Launcher::caret_wait`.
    fn breathes(&self) -> bool {
        self.visible
            && !self.reduce
            && !self.seen.hidden()
            && self.bar.argument.is_none()
            && !self.bar.select_all
    }
    // A skipped Dock paint remains dirty until its own display deadline.
    // Other surfaces can wake earlier without forcing a redundant Dock frame.
    fn next_frame(&self, start: f64, now: f64) -> Option<f64> {
        let mut delay = self
            .sliding()
            .then(|| native::frame_interval(self.reduce) - (now - start));
        let paced = [&self.search, &self.menu, &self.side];
        let paced = paced.into_iter().filter(|s| s.owes());
        let caret = self.breathes().then_some(self.caret_at - now);
        for due in paced.map(|s| s.pace.wait(now)).chain(caret) {
            delay = Some(delay.map_or(due, |d| d.min(due)))
        }
        for s in &self.screens {
            // The Notch waits for its own display's frame, and longer when
            // only its stepped lights move.
            if let Some((surface, island)) = &s.notch {
                if surface.shown && (surface.motion || surface.dirty) && !self.notch_holds(s) {
                    let due = s
                        .notch_clock
                        .wait_every(now, self.notch_stride(s, surface, island));
                    delay = Some(delay.map_or(due, |d| d.min(due)));
                }
            }
            if let Some((surface, _)) = s.dock.as_ref().filter(|(surface, _)| {
                surface.shown
                    && (surface.motion || surface.dirty || s.edges.dock_moved)
                    && !self.dock_holds(s)
            }) {
                let due = s.dock_clock.wait_every(now, self.dock_stride(s, surface));
                delay = Some(delay.map_or(due, |d| d.min(due)));
            }
        }
        delay
    }

    fn apply_preferences(&mut self) -> DesktopStyle {
        // Resolve accessibility choices on startup and WM_SETTINGCHANGE.
        // Keep saved materials and explicit reductions intact.
        self.clock = if self.bar.writable {
            native::time_formatted(self.bar.prefs.clock_format)
        } else {
            native::clock_text(20, 39, self.bar.prefs.clock_format)
        };
        self.configure_weather();
        self.reduce = self
            .bar
            .prefs
            .effective_motion_reduction(self.bar.writable && platform_win::reduced_motion());
        let opaque = self.bar.prefs.effective_transparency_reduction(
            self.bar.writable && settings::reduced_transparency(),
        );
        capture::set_reduced(self.reduce);
        let prefs = &self.bar.prefs;
        self.renderer.set_icon_accent(prefs.accent);
        if self.renderer.set_tools(prefs) {
            // Settings shows pictures of the tools. They are drawn again.
            self.suite_urls.clear();
            self.ui.assets = true
        }
        self.renderer.set_pattern(prefs.print_pattern);
        let live = prefs.accent.ramp().live;
        let backed = !self.glass_failed;
        // Light cast on a dark surface is the accent itself. On a pale one
        // it is the darker step that still reads there.
        let mut hues = [live; 4];
        render::set_corners(prefs.corner_style);
        if self.bar.writable {
            self.theme = ContrastTheme::current()
        }
        self.renderer.set_theme(self.theme);
        capture::gfx::set_theme(self.theme);
        for (i, surface) in SURFACES.into_iter().enumerate() {
            let mut look = prefs.look(surface);
            if opaque && look.material.is_glass() {
                look.material = Material::Graphite;
            }
            self.palettes[i] = if backed && self.glass_untoned {
                Palette::untoned(look, prefs, live)
            } else {
                Palette::for_preferences(look, backed, prefs, live)
            };
            if let Some(theme) = self.theme {
                self.palettes[i] = self.palettes[i].themed(theme)
            }
            // What the compositor does to the desktop behind this surface.
            self.backdrops[i] = glass::Backdrop {
                saturation: look.saturation(),
                blur: look.extra_blur(),
                dim: self.palettes[i].dim,
                tone: self.palettes[i].tone,
                lens: self.palettes[i].lens(),
            };
            if self.palettes[i].light {
                hues[i] = prefs.accent_on(surface)
            }
        }
        match self.theme {
            Some(theme) => hues = [theme.highlight; 4],
            None => self.palettes[MENU] = self.palettes[MENU].lifted(),
        }
        menu::SKIN.set(self.palettes[MENU]);
        self.desk.changed();
        self.instruments.reset();
        menu::HOW.set(Manner::new(&self.palettes[MENU], prefs, self.reduce));
        let mut look = prefs.look(SURFACES[MENU]);
        if opaque && look.material.is_glass() {
            look.material = Material::Graphite;
        }
        capture::wear(self.capture_dress(look));
        self.bar.hue = hues[SEARCH];
        let (controls, drawer) = (self.bar.controls(), self.bar.placed(|c| c.drawer));
        let short_date = if self.bar.writable {
            native::short_date()
        } else {
            "Mon 14".into()
        };
        let engine_label = voice::local::label(prefs);
        for screen in &mut self.screens {
            screen.dock_lights = None;
            screen.notch_lights = None;
            if let Some((surface, dock)) = &mut screen.dock {
                dock.restyle(prefs);
                dock.short_date.clone_from(&short_date);
                dock.accent = hues[DOCK];
                if let Some(cache) = &surface.cache {
                    cache.clear_overlay();
                }
            }
            if let Some((surface, island)) = &mut screen.notch {
                Self::style_island_with_label(island, prefs, hues[NOTCH], engine_label);
                island.controls = controls.clone();
                island.drawer = drawer.clone();
                if let Some(cache) = &surface.cache {
                    cache.clear_overlay();
                }
            }
        }
        self.sync_hub();
        self.side_overlay = None;
        if let Some(cache) = &self.side.cache {
            cache.clear_overlay();
        }
        self.style_side();
        self.side.dirty = true;
        DesktopStyle {
            hues,
            short_date,
            engine_label,
            controls,
            drawer,
        }
    }
    fn style_island(island: &mut Island, prefs: &Preferences, hue: u32) {
        Self::style_island_with_label(island, prefs, hue, voice::local::label(prefs))
    }
    fn style_island_with_label(
        island: &mut Island,
        prefs: &Preferences,
        hue: u32,
        engine_label: &'static str,
    ) {
        if island.prefer_shortcuts != prefs.hub_prefer_shortcuts {
            island.alternate_hub = false;
        }
        if island.beside != prefs.hub_player_beside {
            island.alternate_hub = false;
        }
        island.prefer_shortcuts = prefs.hub_prefer_shortcuts;
        island.beside = prefs.hub_player_beside;
        island.wear(prefs);
        island.rest_width = prefs.notch_width as f32;
        island.style = prefs.notch_style;
        island.tint = prefs.hover_tint.strength();
        island.peek = prefs.notch_peek;
        island.circle_enabled = prefs.circle_while_dictating;
        island.side_ears = prefs.now_playing_side_ears;
        island.agents.priority = prefs.agent_ear_priority;
        island.agents.style = prefs.agent_attention_style;
        island.agents.paused = !prefs.monitor_agents;
        island.agents.compact = prefs.agent_rows == AgentRows::Compact;
        island.agents.page = island.agents.page.min(island.agents.pages() - 1);
        island.micro = prefs.icon_micro_animations;
        island.signal = render::SignalStyle::from_prefs(prefs, hue);
        island.dither = prefs.dither();
        island.edge.mode = prefs.edge_light;
        island.speed = prefs.animation_speed.factor();
        island.transition_rate = prefs.notch_response as f32 / 100.;
        // Balanced motion: panels still open and close, and settle at once.
        island.calm = prefs.balanced_motion;
        island.elasticity = if prefs.balanced_motion {
            0.
        } else {
            prefs.notch_elasticity as f32 / 100.
        };
        island.avatar_tempo = prefs.avatar_tempo as f32 / 100.;
        island.waveform_gain = prefs.waveform_gain as f32 / 100.;
        island.show_word_count = prefs.show_word_count;
        island.transcript_lines = prefs.transcript_lines.clamp(2, 4) as usize;
        island.fades = prefs.fades;
        island.voice = prefs.visualizer;
        island.engine_label = engine_label;
        island.style_label = voice::cleanup::style_label(prefs.voice_cleanup_style);
        island.animate = prefs.animate_avatar;
        island.avatar_hue = Some(prefs.accent.ramp().live);
        island.thread = hold::line::Look::of(World::Gel, prefs.accent.ramp()).inks();
        island.hue = hue
    }
    /// Give one window its glass, or take it away. The compositor is
    /// started for the first glass surface and released with the last.
    fn set_glass(
        &mut self,
        kind: usize,
        chrome: (HWND, RECT, f32),
        outline: Option<Outline>,
        opacity: f32,
    ) {
        let wanted = self.palettes[kind].glass && !self.glass_failed && outline.is_some();
        if !wanted && self.glass.is_none() {
            return;
        }
        if self.glass.is_none() {
            match glass::Glass::new() {
                Ok(g) => self.glass = Some(g),
                Err(_) => return self.glass_lost(),
            }
        }
        let glass = self.glass.as_mut().unwrap();
        let set = glass.set(
            &self.renderer,
            chrome,
            outline.as_ref().filter(|_| wanted),
            opacity,
            self.backdrops[kind],
        );
        if set.is_err() {
            return self.glass_lost();
        }
        if !glass.toned() && !self.glass_untoned {
            // Windows shows the desktop but will not tone it: give every
            // glass back the tint that carries its ink alone.
            self.glass_untoned = true;
            self.apply_preferences();
            self.mark_docks();
            self.mark_notches();
            self.search.dirty = true;
            self.menu.dirty = true;
            return;
        }
        if glass.count() == 0 {
            // Back to solid everywhere: give the compositor back, and the
            // memory it brought in with it.
            self.glass = None;
            self.trim_at = Some(now() + 1.)
        }
    }
    /// Give surface `i` its glass, or take it away. A Dock or a Notch is
    /// the one the handlers speak of.
    fn sync_glass(&mut self, i: usize) {
        match i {
            NOTCH => self.glass_notch(self.notch_at),
            DOCK => self.glass_dock(self.dock_at),
            SEARCH => {
                let chrome = (self.search.hwnd(), self.search.bounds, self.search.scale);
                let light = self.bar.light_through(self.closing);
                self.set_glass(SEARCH, chrome, Some(self.bar.outline()), light)
            }
            _ => {
                let chrome = (self.menu.hwnd(), self.menu.bounds, self.menu.scale);
                // With nothing to show the plate stays, empty and clear, so
                // the next menu does not wait for the compositor.
                let (outline, opacity) = self.popup_outline().unwrap_or((
                    Outline::Round {
                        x: 0.,
                        y: 0.,
                        w: 0.,
                        h: 0.,
                        r: 0.,
                    },
                    0.,
                ));
                self.set_glass(MENU, chrome, Some(outline), opacity)
            }
        }
    }
    fn glass_dock(&mut self, s: usize) {
        let Some((surface, dock)) = &self.screens[s].dock else {
            return;
        };
        let chrome = (surface.hwnd(), surface.bounds, surface.scale);
        let outline =
            (self.palettes[DOCK].glass && self.screens[s].dock_visible()).then(|| dock.outline());
        let alpha = self.screens[s].edges.bottom.x;
        let tip = dock.tip_outline().map(|(o, shown)| (o, shown * alpha));
        self.set_glass(DOCK, chrome, outline, alpha);
        if let Some(glass) = &mut self.glass {
            // A label without its glass still reads: it is drawn all the same.
            let place = (chrome.0, chrome.2);
            let _ = glass.label(&self.renderer, place, tip, self.backdrops[DOCK]);
        }
    }
    fn glass_notch(&mut self, s: usize) {
        let Some((surface, island)) = &self.screens[s].notch else {
            return;
        };
        let chrome = (surface.hwnd(), surface.bounds, surface.scale);
        let outline = (self.palettes[NOTCH].glass && self.screens[s].notch_visible())
            .then(|| island.outline());
        self.set_glass(NOTCH, chrome, outline, self.screens[s].edges.top.x)
    }
    /// The compositor is not available. Draw glass as a thick tint instead.
    fn glass_lost(&mut self) {
        self.glass = None;
        self.glass_failed = true;
        self.apply_preferences();
        self.mark_docks();
        self.mark_notches();
        self.search.dirty = true;
        self.menu.dirty = true
    }

    // ---- Layout ----

    /// Lay the shell out on the displays connected now. Each surface stays
    /// on its own display: nothing follows the pointer.
    fn layout(&mut self) -> Result<()> {
        self.cancel_switch();
        self.dismiss_popup();
        let style = self.apply_preferences();
        self.sync_screens(&style)?;
        self.layouts += 1;
        for s in 0..self.screens.len() {
            if self.screens[s].dock.is_some() && self.screens[s].dock_visible() {
                backdrop(self.screens[s].dock_surface().hwnd(), false, false);
                self.rest_dock(s)?
            }
            if self.screens[s].notch.is_some() && self.screens[s].notch_visible() {
                backdrop(self.screens[s].notch_surface().hwnd(), false, false);
                self.rest_notch(s)?
            }
            self.publish_bin(s)
        }
        backdrop(self.search.hwnd(), false, false);
        self.place_side();
        self.sync_side();
        self.side.dirty = true;
        self.place_search(self.search_monitor());
        if !self.visible && !self.closing {
            self.bar.reveal = Spring::new(if self.reduce { 1. } else { 0. });
            // The loop prepares Search at the first idle pass. Until then
            // open() can draw it on demand. Spare a blank full-size frame
            // and its glass while the desktop is still coming in.
            if self.search.cache.is_none() && self.awaits_apps() {
                return Ok(());
            }
            // Keep the correctly sized buffer ready for the first transparent
            // frame. Opening without a fade draws the current results in open().
            self.renderer.frame(
                &mut self.search.cache,
                self.search.bounds,
                self.search.scale,
                |_| {},
            )?;
            self.sync_glass(SEARCH);
            return Ok(());
        }
        self.rest(SEARCH)
    }
    /// Match the displays Windows reports to the ones seen before, make
    /// the windows a new display needs, and hide what an unplugged one had.
    fn sync_screens(&mut self, style: &DesktopStyle) -> Result<()> {
        let targets = if self.displays.is_none() || self.bar.writable {
            screens::targets()
        } else {
            vec![]
        };
        let mut found = self
            .displays
            .clone()
            .unwrap_or_else(|| screens::displays_for(&targets));
        if found.is_empty() {
            // No display configuration to read. Lay out on whatever
            // Windows calls the display in use.
            let m = Monitor::current(false)?;
            found.push(screens::Display {
                key: MonitorKey::default(),
                name: "Main monitor".into(),
                screen: m.screen,
                work: m.work,
                scale: m.scale,
                primary: true,
            })
        }
        for s in &mut self.screens {
            s.connected = false
        }
        let rates = if self.bar.writable {
            targets.as_slice()
        } else {
            &[]
        };
        for d in found {
            // A display already matched in this pass is not matched again.
            let pool: Vec<MonitorKey> = self
                .screens
                .iter()
                .map(|s| {
                    if s.connected {
                        MonitorKey::default()
                    } else {
                        s.key.clone()
                    }
                })
                .collect();
            let at = d
                .key
                .resolve(&pool)
                .or_else(|| {
                    self.screens
                        .iter()
                        .position(|s| !s.connected && s.key == d.key)
                })
                .unwrap_or_else(|| {
                    self.screens.push(Screen::new());
                    self.screens.len() - 1
                });
            let s = &mut self.screens[at];
            let hz = rates.iter().find(|r| r.key == d.key).map_or(120., |r| r.hz);
            s.dock_clock.set_rate(hz);
            s.notch_clock.set_rate(hz.min(edges::NOTCH_FASTEST));
            s.key = d.key;
            s.name = d.name;
            s.rect = d.screen;
            s.work = d.work;
            s.scale = d.scale;
            s.primary = d.primary;
            s.connected = true
        }
        let order = self.connected();
        let keys: Vec<MonitorKey> = order.iter().map(|s| self.screens[*s].key.clone()).collect();
        let rects: Vec<RECT> = order.iter().map(|s| self.screens[*s].rect).collect();
        let primary = order
            .iter()
            .position(|s| self.screens[*s].primary)
            .unwrap_or(0);
        let previous = order.iter().position(|&s| s == self.active);
        let active =
            screens::active_after_switch(&rects, previous).min(order.len().saturating_sub(1));
        self.active = order[active];
        let prefs = &self.bar.prefs;
        let docks = prefs.dock_screens.shows(&keys, primary, active);
        let notches = prefs.notch_screens.shows(&keys, primary, active);
        for s in &mut self.screens {
            s.dock_wanted = false;
            s.notch_wanted = false;
            if !s.connected {
                s.fullscreen = false
            }
        }
        for (n, s) in order.iter().enumerate() {
            self.screens[*s].dock_wanted = docks[n];
            self.screens[*s].notch_wanted = notches[n]
        }
        for s in 0..self.screens.len() {
            self.arrange(s, style)?
        }
        // The handlers speak of a display that has the surface: the one
        // they spoke of before while it still shows one, else the main one.
        let lead = |wanted: &dyn Fn(&Screen) -> bool, now: usize| {
            if self.screens.get(now).is_some_and(wanted) {
                return now;
            }
            let first = |main: bool| {
                self.screens
                    .iter()
                    .position(|s| wanted(s) && (s.primary || !main))
            };
            first(true).or_else(|| first(false)).unwrap_or(now)
        };
        self.dock_at = lead(&|s| s.dock.is_some() && s.dock_wanted, self.dock_at);
        self.notch_at = lead(&|s| s.notch.is_some() && s.notch_wanted, self.notch_at);
        Ok(())
    }
    /// Make, place, show or hide what one display carries.
    fn arrange(&mut self, s: usize, style: &DesktopStyle) -> Result<()> {
        let prefs = self.bar.prefs.clone();
        if self.screens[s].dock_wanted && self.screens[s].dock.is_none() {
            // A display's first Dock starts in the saved style, settled,
            // with the pins every other Dock shows.
            let mut dock = Dock::default();
            self.instruments.reset();
            dock.prefs = prefs.clone();
            dock.accent = style.hues[DOCK];
            dock.short_date.clone_from(&style.short_date);
            dock.weather = self
                .weather
                .reading
                .as_ref()
                .map(|r| (r.sky, format_temp(r.c, prefs.temperature_unit)));
            if let Some(other) = self.screens.iter().find_map(|x| x.dock.as_ref()) {
                dock.set_apps(other.1.apps.clone())
            }
            dock.agents = self.agents.rows.clone();
            dock.agent_now = platform_win::agents::seconds();
            dock.update(1., true);
            let surface = Surface::new(false)?;
            if self.drops {
                self.screens[s].drop = Some(drop_target::register(surface.hwnd()))
            }
            self.screens[s].dock = Some((surface, dock));
            if self.awaits_apps() {
                self.screens[s].edges.bottom = Spring::new(0.)
            }
        }
        if self.screens[s].notch_wanted && self.screens[s].notch.is_none() {
            let mut island = Island::default();
            Self::style_island_with_label(
                &mut island,
                &prefs,
                style.hues[NOTCH],
                style.engine_label,
            );
            island.agents.rows = self.agents.rows.clone();
            island.agents.now = platform_win::agents::seconds();
            island.readout = self.rest_readout();
            island.set_player(self.media.player.clone());
            island.controls.clone_from(&style.controls);
            island.drawer.clone_from(&style.drawer);
            island.hub = self.hub_tiles();
            island.shelf = self.bar.shelf.items();
            island.update(1., true);
            let surface = Surface::new(false)?;
            if self.drops {
                self.screens[s].shelf_drop = Some(drop_target::register_shelf(surface.hwnd()))
            }
            self.screens[s].notch = Some((surface, island))
        }
        if self.screens[s].connected {
            self.place_dock(s);
            self.place_notch(s)
        }
        self.show_screen(s);
        Ok(())
    }
    /// Show or hide one display's Dock and Notch to match what is wanted
    /// there and what covers it. A window that leaves the screen gives up
    /// its glass, and one whose display is gone gives up its picture too.
    fn show_screen(&mut self, s: usize) {
        let screen = &mut self.screens[s];
        screen.record_hover = self.bar.prefs.record_hover && self.recorder.is_active();
        let (dock_on, notch_on) = (screen.dock_visible(), screen.notch_visible());
        let keep = screen.connected;
        let mut hidden = vec![];
        if let Some((surface, dock)) = &mut screen.dock {
            if !dock_on && surface.shown {
                dock.cancel();
                hidden.push(surface.hwnd())
            }
            // One that comes back is drawn again: that is what starts its
            // lights, which stood still with it.
            surface.dirty |= dock_on && !surface.shown;
            surface.show(dock_on);
            if !dock_on {
                screen.edges.dock_moved = false;
                surface.motion = false;
                screen.dock_lights = None;
                if !keep || !screen.dock_wanted {
                    surface.cache = None
                }
            }
        }
        if let Some((surface, island)) = &mut screen.notch {
            if !notch_on && surface.shown {
                island.hover.target = None;
                island.pressed = None;
                hidden.push(surface.hwnd())
            }
            surface.dirty |= notch_on && !surface.shown;
            surface.show(notch_on);
            if !notch_on {
                surface.motion = false;
                screen.notch_lights = None;
                if !keep || !screen.notch_wanted {
                    surface.cache = None
                }
            }
        }
        if let Some(glass) = &mut self.glass {
            for win in hidden {
                glass.remove(win)
            }
            if glass.count() == 0 {
                self.glass = None;
                self.trim_at = Some(now() + 1.)
            }
        }
    }
    fn fitted(mut m: Monitor, w: f32, h: f32) -> Monitor {
        m.scale = m
            .scale
            .min((m.work.right - m.work.left) as f32 / w)
            .min((m.work.bottom - m.work.top) as f32 / h);
        m
    }
    fn place_dock(&mut self, s: usize) {
        let mut m = self.screens[s].monitor();
        if self.bar.prefs.screen_edge {
            m.work = m.screen
        }
        let m = Self::fitted(m, dock::WIDTH, dock::HEIGHT);
        let slide = 1. - self.screens[s].edges.bottom.x;
        let Some((surface, dock)) = &mut self.screens[s].dock else {
            return;
        };
        surface.scale = m.scale;
        surface.bounds = m.rect(dock::WIDTH, dock::HEIGHT, 1.);
        let dy = ((dock::HEIGHT - dock::FLOOR - dock.bottom_offset()
            + slide * (94. + dock.bottom_offset()))
            * m.scale)
            .round() as i32;
        surface.bounds.top += dy;
        surface.bounds.bottom += dy
    }
    fn place_notch(&mut self, s: usize) {
        // The HWND, D2D target, glass, pointer conversion and OLE coordinates
        // all share this DPI scale. Keep the entire 500 × 266 hit map logical.
        let mut m = self.screens[s].monitor();
        m.scale *= self.bar.prefs.notch_scale.factor();
        let m = Self::fitted(m, 500., 266.);
        let slide = ((1. - self.screens[s].edges.top.x) * 42. * m.scale).round() as i32;
        if let Some((surface, _)) = &mut self.screens[s].notch {
            surface.scale = m.scale;
            surface.bounds = m.rect(500., 266., 0.);
            surface.bounds.top -= slide;
            surface.bounds.bottom -= slide;
        }
    }
    fn place_search(&mut self, m: Monitor) {
        let (w, h) = (self.bar.room() + 40., 524.);
        let m = Self::fitted(m, w, h);
        self.search.scale = m.scale;
        self.search.bounds = m.rect(w, h, 0.34)
    }
    /// The display Search opens on: the one asked for by a Dock, else the
    /// one the setting names. The Focused hotkey supplies the pointer display
    /// and falls back to the foreground window when unavailable.
    fn search_screen(&self) -> usize {
        let order = self.connected();
        if let Some(s) = self.search_on.filter(|s| order.contains(s)) {
            return s;
        }
        let keys: Vec<MonitorKey> = order.iter().map(|s| self.screens[*s].key.clone()).collect();
        let rects: Vec<RECT> = order.iter().map(|s| self.screens[*s].rect).collect();
        let primary = order
            .iter()
            .position(|s| self.screens[*s].primary)
            .unwrap_or(0);
        let active = screens::active(&rects);
        order
            .get(self.bar.prefs.search_screen.pick(&keys, primary, active))
            .copied()
            .unwrap_or(0)
    }
    fn search_monitor(&self) -> Monitor {
        self.screens[self.search_screen()].monitor()
    }
    /// Place one display's Dock again after its offset or shape changed.
    fn replace_docks(&mut self) {
        for s in self.all_docks() {
            if self.screens[s].connected {
                self.place_dock(s)
            }
        }
    }

    // ---- What covers a display ----

    /// Look at what covers each display, and step the Dock and the resting
    /// Notch out of the way of a full-screen app, display by display.
    fn check_covers(&mut self) -> Result<()> {
        let order = self.connected();
        let rects: Vec<RECT> = order.iter().map(|s| self.screens[*s].rect).collect();
        let covered = if let Some(given) = &self.covers {
            given.iter().map(|full| (*full, false)).collect()
        } else {
            screens::window_coverage(&rects)
        };
        for (n, s) in order.into_iter().enumerate() {
            let (full, maximized) = covered.get(n).copied().unwrap_or_default();
            self.screens[s].edges.maximized = maximized && !full;
            let now = full && self.bar.prefs.hide_on_fullscreen;
            if self.screens[s].fullscreen != now {
                self.screens[s].edges.exiting =
                    now && self.bar.writable && !self.reduce && self.screens[s].dock_visible();
                self.screens[s].fullscreen = now;
                self.reveal(s)?
            }
        }
        self.desk_covers();
        Ok(())
    }
    /// Bring one display's surfaces in line with what should show there,
    /// drawing the ones that come back.
    fn reveal(&mut self, s: usize) -> Result<()> {
        let was = (
            self.screens[s].dock.as_ref().is_some_and(|d| d.0.shown),
            self.screens[s].notch.as_ref().is_some_and(|n| n.0.shown),
        );
        self.show_screen(s);
        if !was.0 && self.screens[s].dock.as_ref().is_some_and(|d| d.0.shown) {
            self.rest_dock(s)?
        }
        if !was.1 && self.screens[s].notch.as_ref().is_some_and(|n| n.0.shown) {
            self.rest_notch(s)?
        }
        Ok(())
    }
    /// Something may have changed what covers a display. Look shortly, and
    /// once more when a window has had time to finish changing size.
    fn cover_soon(&mut self) {
        let t = now();
        self.cover_at = [Some(t + 0.12), Some(t + 0.7)]
    }
    /// The window in front changed. A surface set to follow the focused
    /// display moves with it.
    fn focus_moved(&mut self) -> Result<()> {
        let prefs = &self.bar.prefs;
        if prefs.dock_screens != Screens::Active && prefs.notch_screens != Screens::Active {
            return Ok(());
        }
        let order = self.connected();
        let rects: Vec<RECT> = order.iter().map(|s| self.screens[*s].rect).collect();
        let previous = order.iter().position(|&s| s == self.active);
        let active = order
            .get(screens::active_after_switch(&rects, previous))
            .copied();
        if active.is_some_and(|a| a != self.active) {
            self.layout()?
        }
        Ok(())
    }

    // ---- Drawing ----

    /// Synchronize display shortcut labels and the interactive `WH_KEYBOARD_LL` chord hook.
    pub fn sync_hotkeys(&mut self) {
        self.hotkey = self.hotkeys.name.clone();
        self.capture_keys = [
            HotkeyAction::CaptureRegion,
            HotkeyAction::CaptureScreen,
            HotkeyAction::CaptureOcr,
            HotkeyAction::RecordRegion,
            HotkeyAction::RecordScreen,
        ]
        .map(|action| self.hotkeys.key(action).unwrap_or_default().to_owned());
        self.voice_keys = [HotkeyAction::Dictate, HotkeyAction::Ask]
            .map(|action| self.hotkeys.key(action).unwrap_or_default().to_owned());
        self.tray_dirty = true;
        self.sync_chord_hook();
    }

    /// Install the lightweight `WH_KEYBOARD_LL` chord hook ONLY when running interactively
    /// for a modifier chord, the window switcher, or shortcut capture.
    pub fn sync_chord_hook(&mut self) {
        if !hardware::armed() {
            self.chord_hook = None;
            return;
        }
        let switching = self.bar.writable
            && self.bar.prefs.switcher_enabled
            && !self.switcher_failed
            && self.capturing_hotkey.is_none();
        if !switching {
            self.cancel_switch();
        }
        chord::set_bindings(&self.hotkeys.chords);
        let needed = self.hotkeys.has_chords() || self.capturing_hotkey.is_some() || switching;
        if needed && self.chord_hook.is_none() {
            let tid = unsafe { GetCurrentThreadId() };
            match chord::ChordHook::start(tid, native::CHORD_EVENT) {
                Ok(hook) => self.chord_hook = Some(hook),
                Err(e) => eprintln!("Chord hook: {e}"),
            }
        } else if !needed {
            self.chord_hook = None;
        }
        chord::set_switcher(switching && self.chord_hook.is_some());
    }

    /// Live-rebind all global shortcuts from `self.bar.prefs.hotkeys` without restarting.
    pub fn rebind_hotkeys(&mut self) {
        // Release previous RegisterHotKey ids first so swapped shortcuts register cleanly.
        self.hotkeys = Hotkey::default();
        match Hotkey::register_prefs(&self.bar.prefs.hotkeys, false) {
            Ok(keys) => self.hotkeys = keys,
            Err(e) => eprintln!("Hotkeys: {e}"),
        }
        self.sync_hotkeys();
        self.ui.dirty = true;
    }

    pub fn cancel_hotkey_capture(&mut self) {
        if self.capturing_hotkey.take().is_some() {
            chord::cancel_capture();
            self.sync_chord_hook();
        }
    }

    fn draw(&self, i: usize, c: &Canvas) {
        let p = self.palettes[i];
        match i {
            NOTCH => self.island().draw(c, p),
            DOCK => self.dock().draw(c, p, &self.clock),
            _ => self.bar.draw(c, p),
        }
    }
    fn rest_dock(&mut self, s: usize) -> Result<()> {
        let palette = self.palettes[DOCK];
        let Some((surface, dock)) = &mut self.screens[s].dock else {
            return Ok(());
        };
        let (b, scale) = (surface.bounds, surface.scale);
        let keys = self.access.keys.as_ref();
        let ring = keys.and_then(|k| k.ring(access::Place::Dock(s), (b, scale), Some(&*dock)));
        let hue = self.bar.prefs.accent_on(SurfaceId::Dock);
        let ringed = |c: &Canvas| {
            if let Some(ring) = ring {
                access::draw_ring(c, palette, hue, ring, None)
            }
        };
        let lights = if let Some(patch) = dock.badge_patch(scale) {
            self.renderer.frame_with_overlay(
                &mut surface.cache,
                b,
                scale,
                patch,
                |c| {
                    dock.draw_badge_base(c, palette, &self.clock);
                    ringed(c)
                },
                |c| dock.draw_badge_overlay(c, palette),
            )?;
            dock.badge_lights()
        } else {
            self.renderer.frame(&mut surface.cache, b, scale, |c| {
                dock.draw(c, palette, &self.clock);
                ringed(c)
            })?;
            None
        };
        self.screens[s].dock_lights = lights;
        self.present_dock(s)
    }
    fn present_dock(&mut self, s: usize) -> Result<()> {
        let screen = &self.screens[s];
        let surface = screen.dock_surface();
        let alpha = screen.edges.bottom.x;
        let (b, scale, h) = (surface.bounds, surface.scale, surface.hwnd());
        native::update_dock_hit(h, b, scale, screen.dock());
        surface
            .cache
            .as_ref()
            .unwrap()
            .submit(h, b, (255. * alpha).round() as u8)?;
        self.glass_dock(s);
        Ok(())
    }
    fn rest_notch(&mut self, s: usize) -> Result<()> {
        let alpha = self.screens[s].edges.top.x;
        let palette = self.palettes[NOTCH];
        let Some((surface, island)) = &mut self.screens[s].notch else {
            return Ok(());
        };
        let (b, scale, h) = (surface.bounds, surface.scale, surface.hwnd());
        let keys = self.access.keys.as_ref();
        let ring = keys.and_then(|k| k.ring(access::Place::Notch(s), (b, scale), None));
        let hue = self.bar.prefs.accent_on(SurfaceId::Notch);
        let ringed = |c: &Canvas, island: &Island| {
            if let Some(ring) = ring {
                let within = access::notch_shape(island);
                access::draw_ring(c, palette, hue, ring, Some(within))
            }
        };
        if let Some(patch) = (!island.needs_measure)
            .then(|| island.ear_patch())
            .flatten()
        {
            self.renderer.frame_with_overlay(
                &mut surface.cache,
                b,
                scale,
                patch,
                |c| {
                    island.draw_ear_base(c, palette);
                    ringed(c, island)
                },
                |c| island.draw_ear_overlay(c, palette),
            )?;
        } else {
            self.renderer.frame(&mut surface.cache, b, scale, |c| {
                island.measure_preview(c);
                island.draw(c, palette);
                ringed(c, island)
            })?;
        }
        let lights = island.ambient_lights();
        native::update_hit(h, b, scale, native::notch_region(island));
        surface
            .cache
            .as_ref()
            .unwrap()
            .submit(h, b, (255. * alpha).round() as u8)?;
        if alpha >= 0.98 {
            island.review_painted(std::time::Instant::now());
        }
        self.screens[s].notch_lights = lights;
        self.glass_notch(s);
        Ok(())
    }
    /// Draw a surface as it stands and put it on screen. A Dock or a Notch
    /// is the one the handlers speak of.
    fn rest(&mut self, i: usize) -> Result<()> {
        match i {
            NOTCH => self.rest_notch(self.notch_at),
            DOCK => self.rest_dock(self.dock_at),
            _ => {
                let (b, scale, h) = (self.search.bounds, self.search.scale, self.search.hwnd());
                let palette = self.palettes[SEARCH];
                // While the caret breathes, the rest is kept under it.
                let breath = self
                    .bar
                    .caret_box(&self.renderer)
                    .filter(|_| self.bar.blink >= 0.5);
                match breath {
                    Some(patch) => self.renderer.frame_with_overlay(
                        &mut self.search.cache,
                        b,
                        scale,
                        patch,
                        |c| self.bar.draw_still(c, palette),
                        |c| self.bar.draw_breath(c, palette),
                    )?,
                    None => self.renderer.frame(&mut self.search.cache, b, scale, |c| {
                        self.bar.draw(c, palette)
                    })?,
                }
                let height = self.bar.height();
                native::update_hit(h, b, scale, native::Region::Search { height });
                let alpha = (255. * self.bar.light_through(self.closing)).round() as u8;
                self.search.cache.as_ref().unwrap().submit(h, b, alpha)?;
                self.sync_glass(SEARCH);
                Ok(())
            }
        }
    }
    /// The next frame of Search, on its way in or out or with news to show.
    fn paint_search(&mut self, dt: f32) -> Result<()> {
        self.search.dirty = false;
        if self.closing {
            if !self.bar.reveal.fade(
                false,
                0.18,
                0.14,
                dt * self.bar.prefs.animation_speed.factor(),
                self.reduce || !self.bar.prefs.fades,
            ) {
                self.finish_close()
            } else {
                self.rest(SEARCH)?;
                self.search.motion = true
            }
        } else if self.visible {
            // A capture selected with the preview pane open wants its
            // picture. It is asked for once.
            self.shelf_preview();
            let room = self.bar.room();
            let moving = self.bar.update(dt, self.reduce) | self.look_in_search(dt);
            if room != self.bar.room() {
                // The preview pane has closed: the window keeps no more
                // room than the panel needs.
                self.place_search(self.search_home())
            }
            self.rest(SEARCH)?;
            self.search.motion = moving
        }
        Ok(())
    }
    /// The next step of the caret, over Search as it was last drawn.
    fn paint_caret(&mut self) -> Result<()> {
        if self.bar.selection().is_some() {
            // What is selected has no caret, so nothing moves.
            return Ok(());
        }
        let (b, scale, palette) = (self.search.bounds, self.search.scale, self.palettes[SEARCH]);
        let drawn = self
            .renderer
            .patch_overlay(&mut self.search.cache, b, scale, |c| {
                self.bar.draw_breath(c, palette)
            })?;
        match (drawn, &self.search.cache) {
            (Some(patch), Some(cache)) => {
                let alpha = (255. * self.bar.light_through(self.closing)).round() as u8;
                cache.submit_dirty(self.search.hwnd(), b, alpha, Some(patch))
            }
            // Nothing is kept to draw over: it is drawn whole.
            _ => self.rest(SEARCH),
        }
    }
    fn open(&mut self, proof: bool) -> Result<()> {
        if self.visible {
            return Ok(());
        }
        self.bar.reset_blink();
        self.bar.apply_preview();
        self.bar.looks = self.uses_files();
        if !proof && self.bar.query.is_empty() {
            self.bar.choose_category(self.bar.prefs.search_category);
        }
        self.target = Target::capture();
        self.bar
            .search
            .set_context(self.target.map_or(0, Target::context));
        let previous = (self.search.scale, self.search.bounds);
        self.place_search(self.search_monitor());
        self.search_on = None;
        let h = self.search.hwnd();
        let animate = !self.reduce && self.bar.prefs.fades;
        if !self.closing || !animate {
            self.bar.reveal = Spring::new(if animate { 0. } else { 1. });
        }
        self.closing = false;
        // The first fully transparent frame can reuse the prepared DIB.
        // Never show stale content when reopening partway through a fade.
        if let Some(cache) = self.search.cache.as_ref().filter(|_| {
            self.bar.reveal.x == 0.
                && self.search.scale == previous.0
                && self.search.bounds.right - self.search.bounds.left
                    == previous.1.right - previous.1.left
        }) {
            native::update_hit(
                h,
                self.search.bounds,
                self.search.scale,
                native::Region::Search {
                    height: self.bar.height(),
                },
            );
            cache.submit(h, self.search.bounds, 0)?;
        } else {
            self.rest(SEARCH)?;
        }
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            if !proof {
                let _ = SetForegroundWindow(h);
                let _ = SetFocus(Some(h));
                self.read_settings();
                self.refresh_windows();
            }
        }
        self.trim_at = None;
        self.visible = true;
        self.search.shown = true;
        self.search.motion = animate;
        self.search.dirty = true;
        Ok(())
    }
    fn close(&mut self, restore: bool, paste: bool) -> Result<()> {
        let h = self.search.hwnd();
        if let Some(t) = self.target.take().filter(|_| restore) {
            let _ = t.restore(h, paste);
        }
        self.visible = false;
        self.closing = !self.reduce && self.bar.prefs.fades && self.bar.reveal.x > 0.;
        self.search.motion = self.closing;
        if !self.closing {
            self.finish_close();
        }
        Ok(())
    }
    fn finish_close(&mut self) {
        unsafe {
            let _ = ShowWindow(self.search.hwnd(), SW_HIDE);
        }
        self.search.shown = false;
        self.sync_glass(SEARCH);
        self.trim_at = Some(now() + 3.);
        self.closing = false;
        self.search.dirty = false;
        self.search.motion = false;
        self.look_ends();
        let pinning = self.bar.pinning.is_some();
        if pinning {
            self.bar.leave_pin_mode()
        }
        if pinning
            || self.bar.category != SearchCategory::All
            || !self.bar.query.is_empty()
            || self.bar.menu.is_some()
            || self.bar.select_all
            || self.bar.scroll_to > 0.
            || self.bar.hover.target.is_some()
            || self.bar.argument.is_some()
            || self.bar.search.index() != 0
            || !self.bar.status.is_empty()
            || self.bar.aliasing
        {
            self.bar.clear_session();
        }
        self.bar.hover = Hover::default();
        self.bar.pressed = None;
        self.bar.exiting = None;
        launcher::keys::release();
        self.bar.reveal = Spring::default();
    }
    /// Put every Notch back as it starts. The next layout styles it again.
    fn reset_islands(&mut self) {
        let shelf = self.bar.shelf.items();
        for screen in &mut self.screens {
            if let Some((_, island)) = &mut screen.notch {
                *island = Island::default();
                // What is on the Shelf is not a setting.
                island.shelf = shelf.clone()
            }
        }
    }
    /// The display whose Notch is listening. There is at most one.
    fn listener(&self) -> Option<usize> {
        self.screens
            .iter()
            .position(|s| s.notch.as_ref().is_some_and(|n| n.1.state == State::Active))
    }
    /// The display Search is on now, for a change made while it is open.
    fn search_home(&self) -> Monitor {
        let order = self.connected();
        let rects: Vec<RECT> = order.iter().map(|s| self.screens[*s].rect).collect();
        screens::display_of(self.search.bounds, &rects).map_or_else(
            || self.search_monitor(),
            |n| self.screens[order[n]].monitor(),
        )
    }
    /// Take files dragged onto a Dock or a Notch: every one there is, and
    /// each one made from here on. A Dock pins what it is given, and a
    /// Notch puts it on the Shelf.
    fn take_drops(&mut self) {
        self.drops = true;
        for screen in &mut self.screens {
            if let (Some((surface, _)), None) = (&screen.dock, &screen.drop) {
                screen.drop = Some(drop_target::register(surface.hwnd()))
            }
            if let (Some((surface, _)), None) = (&screen.notch, &screen.shelf_drop) {
                screen.shelf_drop = Some(drop_target::register_shelf(surface.hwnd()))
            }
        }
    }
    /// Whether every Notch takes dropped files for the Shelf.
    fn shelf_drops(&self) -> bool {
        let mut notches = self.screens.iter().filter(|s| s.notch.is_some());
        notches.clone().count() > 0
            && notches.all(|s| {
                s.shelf_drop
                    .as_ref()
                    .is_some_and(drop_target::Registration::preview_enabled)
            })
    }
    /// Whether every Dock shows where a dragged file would land.
    fn drop_preview(&self) -> bool {
        let mut docks = self.screens.iter().filter_map(|s| s.drop.as_ref());
        docks.clone().count() > 0 && docks.all(drop_target::Registration::preview_enabled)
    }
    /// Tell the drop target where display `s`'s Dock shows the Recycle
    /// Bin, so a file dragged there is offered to the bin. Said once when
    /// the Dock settles, never per frame.
    fn publish_bin(&self, s: usize) {
        let Some((surface, dock)) = &self.screens[s].dock else {
            return;
        };
        let rect = self
            .bar
            .pins
            .position(shortcuts::RECYCLE_BIN)
            .filter(|_| self.screens[s].dock_visible())
            .and_then(|i| dock.tile_rect(dock.suite_count() + i))
            .map(|(x, y, w, h)| {
                let (b, k) = (surface.bounds, surface.scale);
                RECT {
                    left: b.left + (x * k) as i32,
                    top: b.top + (y * k) as i32,
                    right: b.left + ((x + w) * k) as i32,
                    bottom: b.top + ((y + h) * k) as i32,
                }
            });
        drop_target::set_bin(surface.hwnd(), rect)
    }
    fn tick(&mut self, dt: f32) -> Result<()> {
        self.edge_tick(dt)?;
        let clock = self.bar.writable.then(now);
        let dt = if clock.is_some() { dt.min(0.018) } else { dt };
        // One Notch at a time listens. The meter is its alone.
        let listener = self.listener();
        if listener.is_none() {
            self.meter = None
        }
        for s in 0..self.screens.len() {
            // The Notch keeps to its display's frames as the Dock does. A
            // paint that comes early stays owed until its frame is due.
            let step = match (&self.screens[s].notch, clock) {
                (Some(_), _) if self.notch_holds(&self.screens[s]) => None,
                (Some((surface, island)), Some(t))
                    if surface.shown && (surface.motion || surface.dirty) =>
                {
                    let stride = self.notch_stride(&self.screens[s], surface, island);
                    let stepped = stride > 1.;
                    let moving = surface.motion;
                    self.screens[s]
                        .notch_clock
                        .frame_every(t, moving, stride)
                        // Springs never take a longer step than they did.
                        .map(|delta| if stepped { delta } else { delta.min(0.018) })
                }
                (Some(_), Some(_)) => None,
                _ => Some(dt),
            };
            let notch_palette = self.palettes[NOTCH];
            let screen = &mut self.screens[s];
            if let (Some(dt), Some((surface, island))) = (step, &mut screen.notch) {
                if surface.shown && (surface.motion || surface.dirty) {
                    let was_dirty = surface.dirty;
                    surface.dirty = false;
                    if listener == Some(s) {
                        if island.recording {
                            island.elapsed = self.recorder.elapsed();
                            island.energy = None;
                            island.spectrum = None;
                        } else {
                            island.elapsed = (now() - self.voice_start) as f32;
                            if self.voice_engine.is_active() {
                                if matches!(
                                    island.mood,
                                    avatar::Mood::Listening | avatar::Mood::Speaking
                                ) {
                                    if let Some((bands, rms)) =
                                        self.voice_engine.spectrum.snapshot()
                                    {
                                        island.spectrum = Some(bands);
                                        island.energy = Some(rms);
                                    }
                                } else {
                                    island.spectrum = None;
                                    island.energy = None;
                                }
                            } else if self.meter.is_some() {
                                island.energy =
                                    self.meter.as_ref().and_then(settings::VoiceMeter::level);
                            }
                        }
                    } else {
                        island.energy = None;
                        island.spectrum = None;
                    }
                    let moving = island.update(dt, self.reduce);
                    let mut painted = false;
                    if !was_dirty && (island.ambient || island.ambient_ear_only) {
                        let lights = island.ambient_lights();
                        if lights.is_some()
                            && screen.notch_lights == lights
                            && surface.cache.is_some()
                        {
                            painted = true;
                        } else if !island.needs_measure && island.ear_patch().is_some() {
                            let (b, scale, h) = (surface.bounds, surface.scale, surface.hwnd());
                            let alpha = (255. * screen.edges.top.x).round() as u8;
                            if let Some(dirty) = self.renderer.patch_cycle(
                                &mut surface.cache,
                                b,
                                scale,
                                lights,
                                |c| island.draw_ear_overlay(c, notch_palette),
                            )? {
                                surface.cache.as_ref().unwrap().submit_dirty(
                                    h,
                                    b,
                                    alpha,
                                    Some(dirty),
                                )?;
                                screen.notch_lights = lights;
                                painted = true;
                            }
                        }
                    }
                    if !painted {
                        self.rest_notch(s)?;
                    }
                    self.screens[s].notch_surface_mut().motion = moving
                }
            }
            let dock_palette = self.palettes[DOCK];
            let stride = self.screens[s].dock.as_ref().map_or(1., |(surface, _)| {
                self.dock_stride(&self.screens[s], surface)
            });
            let holds = self.dock_holds(&self.screens[s]);
            let screen = &mut self.screens[s];
            if let Some((surface, dock)) = screen.dock.as_mut().filter(|_| !holds) {
                if surface.shown && (surface.motion || surface.dirty || screen.edges.dock_moved) {
                    let elapsed = if let Some(t) = clock {
                        let Some(delta) = screen.dock_clock.frame_every(t, surface.motion, stride)
                        else {
                            continue;
                        };
                        if stride == 1. && screen.dock_lights.is_some() {
                            // The wait was for the lights. The pointer has
                            // only just come.
                            screen.dock_clock.first(delta)
                        } else {
                            delta
                        }
                    } else {
                        dt
                    };
                    let moved = std::mem::take(&mut screen.edges.dock_moved);
                    let was_dirty = std::mem::take(&mut surface.dirty);
                    let moving = dock.update(elapsed, self.reduce);
                    let mut painted = moved
                        && !was_dirty
                        && !surface.motion
                        && !moving
                        && surface.cache.is_some();
                    if !was_dirty && dock.ambient_badge_only {
                        let lights = dock.badge_lights();
                        if lights.is_some()
                            && screen.dock_lights == lights
                            && surface.cache.is_some()
                        {
                            painted = true;
                        } else if dock.badge_patch(surface.scale).is_some() {
                            let (b, scale, h) = (surface.bounds, surface.scale, surface.hwnd());
                            let alpha = (255. * screen.edges.bottom.x).round() as u8;
                            if let Some(dirty) = self.renderer.patch_cycle(
                                &mut surface.cache,
                                b,
                                scale,
                                lights,
                                |c| dock.draw_badge_overlay(c, dock_palette),
                            )? {
                                if !moved {
                                    surface.cache.as_ref().unwrap().submit_dirty(
                                        h,
                                        b,
                                        alpha,
                                        Some(dirty),
                                    )?;
                                }
                                screen.dock_lights = lights;
                                painted = true;
                            }
                        }
                    }
                    if !painted {
                        self.rest_dock(s)?;
                    } else if moved {
                        self.present_dock(s)?;
                    }
                    self.screens[s].dock_surface_mut().motion = moving;
                    if !moving {
                        self.publish_bin(s)
                    }
                }
            }
        }
        let caret = std::mem::take(&mut self.caret);
        if self.search.owes() {
            if let Some(dt) = self.search.pace.frame(clock, dt) {
                self.paint_search(dt)?
            }
        } else if caret && self.visible {
            self.paint_caret()?
        }
        if !self.menu.owes() {
            self.paint_scene()?
        } else if let Some(dt) = self.menu.pace.frame(clock, dt) {
            self.paint_popup(dt)?
        }
        if self.side.owes() && self.side.pace.frame(clock, dt).is_some() {
            self.paint_side(now())?
        }
        Ok(())
    }
}
/// The Sable of every day, which also writes down how long Ask takes.
const ASK_TRACE: &str = "--ask-trace";
/// What this start is for. Nothing: to be the shell.
fn flag() -> Option<std::ffi::OsString> {
    std::env::args_os().nth(1).filter(|a| a != ASK_TRACE)
}
/// Re-attach to an existing parent terminal only for interactive CLI flags
/// (proofs, exports, usage) when stdout is not already redirected. Never
/// allocates a console window and never runs for normal GUI startup or
/// pipe-driven internal subcommands.
fn attach_parent_console_if_cli() {
    let Some(arg) = std::env::args_os().nth(1) else {
        return;
    };
    if matches!(
        arg.to_str(),
        Some(
            "--agent-hook"
                | "--settings-host"
                | "--editor-host"
                | "--record-host"
                | "--files"
                | "--files-guest"
                | "--files-pictures"
                | "--remove-agent-hooks"
                | ASK_TRACE
        )
    ) {
        return;
    }
    unsafe {
        let has_stdout = GetStdHandle(STD_OUTPUT_HANDLE)
            .is_ok_and(|handle| !handle.is_invalid() && !handle.0.is_null());
        if !has_stdout {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
fn main() -> AnyResult<()> {
    platform_win::tune::serve();
    // Before anything here touches a path of the user's, or of Sable's own.
    let proves = |f: &str| {
        ["--phase", "--proof", "--export-"]
            .iter()
            .any(|p| f.starts_with(p))
    };
    if flag().is_some_and(|f| f.to_str().is_some_and(proves)) {
        platform_win::apart::prove()
    }
    artifacts::leave_alone(platform_win::apart::is);
    if let Some(data) = storage::data_dir() {
        platform_win::apart::begin(&data)
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--agent-hook")
    {
        platform_win::agents::hooks::run(&std::env::args().nth(2).ok_or("Missing harness")?)?;
        return Ok(());
    }
    if let Some(code) = files::role() {
        std::process::exit(code)
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--files-work")
    {
        return files_work::run();
    }
    attach_parent_console_if_cli();
    dpi_aware()?;
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? }
    let result = run();
    // A capture still open holds a graphics device. Left to the end of the
    // process it goes after DXGI has shut down, which is a crash. A pinned
    // picture's window would call into a list that is gone.
    capture::overlay::cancel();
    capture::pin::close_all();
    unsafe { windows::Win32::System::Ole::OleUninitialize() }
    result
}
/// Take the name of the one Sable that writes this data folder. One that was
/// just told to close is given the time to: so many tenths of a second.
/// Nothing when another has it, and this start is one too many. After an
/// update there must be a Sable, so that one goes on beside the `old` copy
/// for as long as it does not end, and beside no other.
fn take_name(
    dir: &std::path::Path,
    tries: u32,
    old: impl Fn() -> bool,
) -> Option<Option<std::os::windows::io::OwnedHandle>> {
    for _ in 0..tries {
        if let Some((name, true)) = storage::claim(dir) {
            return Some(Some(name));
        }
        // A claim that failed is let go before the wait. Two starts that kept
        // theirs would each take the other for a Sable that runs.
        std::thread::sleep(Duration::from_millis(100))
    }
    // Asked first: an old copy that ends just now leaves the name free.
    let beside = old();
    match storage::claim(dir) {
        Some((name, free)) if free || beside => Some(Some(name)),
        None if beside => Some(None),
        _ => None,
    }
}
#[test]
fn of_two_starts_beside_a_closing_sable_one_runs() {
    let dir = std::env::temp_dir().join(platform_win::agents::unique().unwrap());
    let closing = storage::claim(&dir).unwrap();
    assert!(closing.1);
    // Two starts wait for it to end, and one of them gets the name: soon
    // after, not once the other has given up.
    let ran = std::thread::scope(|threads| {
        // Not in step: each sleeps while the other looks.
        let starts = [0, 50].map(|late| {
            let dir = &dir;
            threads.spawn(move || {
                std::thread::sleep(Duration::from_millis(late));
                let name = take_name(dir, 20, || false);
                name.map(|name| (name, std::time::Instant::now()))
            })
        });
        std::thread::sleep(Duration::from_millis(250));
        let closed = std::time::Instant::now();
        drop(closing);
        let ran = starts.map(|start| start.join().unwrap());
        for (_, at) in ran.iter().flatten() {
            assert!(at.duration_since(closed) < Duration::from_millis(1200))
        }
        ran
    });
    assert_eq!(ran.iter().flatten().count(), 1);
    // An update goes on without the name while the old copy runs, and holds
    // on to it: the next start finds it taken. With the old copy gone,
    // whoever has the name is the Sable there must be.
    let update = take_name(&dir, 1, || true);
    assert!(update.is_some());
    drop(ran);
    assert!(take_name(&dir, 1, || false).is_none());
    drop(update);
    assert!(take_name(&dir, 1, || false).is_some());
}
fn run() -> AnyResult<()> {
    match std::env::args_os()
        .nth(1)
        .and_then(|s| s.into_string().ok())
        .as_deref()
    {
        Some("--export-connectors-review") => {
            let dir = std::env::args_os()
                .nth(2)
                .ok_or("Missing output directory")?;
            return export_agents::connectors(&std::env::current_dir()?.join(dir));
        }
        Some("--export-agents-review") => {
            let dir = std::env::args_os()
                .nth(2)
                .ok_or("Missing output directory")?;
            return export_agents::run(&std::env::current_dir()?.join(dir));
        }
        Some("--export-avatar-frames") => {
            let dir = std::env::args_os()
                .nth(2)
                .ok_or("Missing output directory")?;
            return export_avatar::run(&std::env::current_dir()?.join(dir));
        }
        Some("--export-dock-frames") => {
            let dir = std::env::args_os()
                .nth(2)
                .ok_or("Missing output directory")?;
            return export_dock::run(&std::env::current_dir()?.join(dir));
        }
        Some("--export-taskbar-review") => {
            let dir = std::env::args_os()
                .nth(2)
                .ok_or("Missing output directory")?;
            return export_taskbar::run(&std::env::current_dir()?.join(dir));
        }
        Some("--export-voice-review") => {
            let dir = std::env::args_os()
                .nth(2)
                .ok_or("Missing output directory")?;
            return export_voice::run(&std::env::current_dir()?.join(dir));
        }
        Some("--settings-host") => return webview_settings::host(),
        Some("--editor-host") => return editor_host::host(),
        Some("--record-host") => return capture::record::run_host(),
        Some("--files") => return files_window::role(),
        Some("--files-guest") => return files::guest::role::role(),
        Some("--files-pictures") => return files::guest::pictures::role(),
        // Sable Setup's uninstaller, before it removes the program.
        Some("--remove-agent-hooks") => {
            // Sable Setup runs this as it removes the program: nothing is
            // left calling, or starting, a copy that is gone.
            installed::remove_agent_hooks();
            if installed::starts_at_sign_in() {
                let _ = installed::start_at_sign_in(false);
            }
            let state = storage::read_state().unwrap_or_default();
            let prefs = Preferences::restore(&state);
            windows_taskbar::give_back_for(prefs.windows_taskbar_slid);
            return Ok(());
        }
        _ => {}
    }
    let old = updates::wait_for_previous();
    installed::refresh_version();
    // Held until the shell has closed, also by one that goes on beside an
    // older copy: the next to start must find the profile taken.
    let mut _only = None;
    if flag().is_none() {
        if let Err(err) = storage::check_profile() {
            use windows::core::w;
            unsafe {
                let _ = MessageBoxW(
                    None,
                    w!("Sable couldn’t open its profile. Extract the full download to a writable local folder outside drive D. For portable use, keep sable.portable and Data beside sable.exe."),
                    w!("Sable"),
                    MB_ICONERROR | MB_OK | MB_SETFOREGROUND | MB_TOPMOST,
                );
            }
            return Err(err.into());
        }
        if let Some(dir) = storage::data_dir() {
            let old = || old.as_ref().is_some_and(|old| updates::runs(old, 0));
            let Some(name) = take_name(&dir, 50, old) else {
                eprintln!("Sable is already running with this profile.");
                return Ok(());
            };
            _only = name;
            // While it can still be seen whether the profile is an older one.
            if let Err(e) = platform_win::apart::write_first(&dir) {
                eprintln!("The drives that are left alone: {e}")
            }
        }
    }
    let keys = if flag().is_none() {
        // Other apps can hold every shortcut Search would take. Sable starts
        // all the same: the tray opens Search, and Settings offers another.
        Hotkey::register_prefs(&HotkeyPrefs::default(), false).unwrap_or_default()
    } else {
        Hotkey::register()?
    };
    println!(
        "Search shortcut {}. Conflicts {:?}",
        keys.name, keys.conflicts
    );
    let args = std::env::args_os().skip(2);
    let flag = flag();
    // Use native separators for shell data objects and keep the scoped
    // search fixture outside the excluded build tree.
    let alias = match flag.as_deref().and_then(|a| a.to_str()) {
        Some("--proof") => Some(("--phase0-proof", r"proof\stage2")),
        Some("--proof-phase1") => Some(("--phase1-proof", r"proof-phase1\stage2")),
        Some("--proof-phase2") => Some(("--phase2-proof", r"proof-phase2\stage2")),
        _ => None,
    };
    let flag = alias.map(|(name, _)| name.into()).or(flag);
    let mut args = args
        .chain(alias.map(|(_, dir)| std::ffi::OsString::from(dir)))
        .peekable();
    if matches!(
        flag.as_ref().and_then(|x| x.to_str()),
        Some("--phase0-proof" | "--phase1-proof" | "--phase2-proof")
    ) {
        if let Some(out) = args.peek() {
            if !files::allowed(&std::env::current_dir()?.join(out)) {
                return Err("Proof directory must be on a safe local drive".into());
            }
        }
    }
    let (mut app, state) = if let Some(flag) = &flag {
        (App::new(flag != "--phase0-proof")?, None)
    } else {
        App::interactive()?
    };
    app.hotkeys = keys;
    app.sync_hotkeys();
    match flag {
        Some(flag) if flag == "--phase2-proof" => {
            let dir = args.next().ok_or("Missing output directory")?;
            proof::phase2(&mut app, std::path::Path::new(&dir))
        }
        Some(flag) if flag == "--phase1-proof" => {
            let dir = args.next().ok_or("Missing output directory")?;
            proof::phase1(&mut app, std::path::Path::new(&dir))
        }
        Some(flag) if flag == "--phase0-proof" => {
            let dir = args.next().ok_or("Missing output directory")?;
            proof::run(&mut app, std::path::Path::new(&dir))
        }
        None => {
            app.items.live = true;
            shell::report_prompts(native::WINDOWS_PROMPT);
            capture::overlay::describe_with(access::object, access::gone);
            // Only the interactive shell may change a Windows setting. A
            // proof never reaches this line.
            hardware::arm();
            files_work::repair();
            acts::recover();
            let asked = std::env::args_os().nth(1).is_some_and(|a| a == ASK_TRACE);
            if let Some(dir) = storage::data_dir().filter(|_| asked || cfg!(debug_assertions)) {
                voice::trace::to(dir.join("ask-trace.tsv"))
            }
            app.read_settings();
            app.first_layout(state.as_deref())?;
            app.start(state.is_some());
            app.take_drops();
            windows_taskbar::restore_on_panic();
            let ran = app.events();
            app.end();
            ran
        }
        _ => {
            Err("Usage: sable.exe [--proof|--proof-phase1|--proof-phase2|--phase0-proof|--phase1-proof|--phase2-proof|--export-avatar-frames <out_dir>|--export-dock-frames <out_dir>|--export-taskbar-review <out_dir>]".into())
        }
    }
}
