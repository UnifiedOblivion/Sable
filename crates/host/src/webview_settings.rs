//! The same executable hosts WebView2 in an on-demand STA process. Only
//! typed JSON crosses the pipes. The shell owns preferences and never loads
//! a browser environment or waits for its initialization on the render loop.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
};
use webview2_com::{self as wv, Microsoft::Web::WebView2::Win32::*};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Graphics::Gdi::CreateSolidBrush, System::LibraryLoader::GetModuleHandleW, UI::Shell::*,
    },
};

/// Write-only API key wrapper for `Message::VoiceSaveKey` that scrubs its bytes
/// on drop and never exposes key material through `Debug`.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
struct WriteOnlySecret(String);

impl std::fmt::Debug for WriteOnlySecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for WriteOnlySecret {
    fn drop(&mut self) {
        unsafe {
            for b in self.0.as_bytes_mut() {
                std::ptr::write_volatile(b, 0);
            }
        }
        self.0.clear();
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum Message {
    Hydrate,
    Ready,
    AgentRefresh,
    ConnectorTest {
        config: ConnectorConfig,
        #[serde(skip_serializing)]
        token: WriteOnlySecret,
    },
    ConnectorChanged {
        config: ConnectorConfig,
    },
    ConnectorRemove {
        id: String,
    },
    ConnectorPolicy {
        id: String,
        access: ConnectorAccess,
    },
    AgentHooksEnable {
        harness: AgentHarness,
    },
    AgentHooksRemove {
        harness: AgentHarness,
    },
    DispatchAgentTask {
        task: platform_win::agents::launch::Task,
    },
    Patch {
        patch: Value,
    },
    ReorderPin {
        id: String,
        to: usize,
    },
    UnpinApp {
        id: String,
    },
    /// Open Search to pick an app or a folder for the Dock.
    AddApp,
    SyncTaskbar,
    /// Add a built-in shortcut, a widget or a spacer to the Dock by its
    /// id, or take a shortcut or widget off again.
    AddItem {
        id: String,
    },
    PreviewNotchState {
        state: String,
    },
    /// A change to this PC's hardware, from the Hardware page.
    Hardware {
        action: hardware::Action,
    },
    /// Write-only OpenRouter key submission from Settings > Voice. Handled directly
    /// in `--settings-host` and written to Windows Credential Manager; never
    /// forwarded over stdout or returned to JS.
    VoiceSaveKey {
        key: WriteOnlySecret,
    },
    /// Remove Sable's stored OpenRouter key from Credential Manager.
    VoiceClearKey,
    VoiceInstall {
        asset: voice::local::Asset,
    },
    VoiceCancel,
    VoiceDelete {
        model: LocalWhisperModel,
    },
    VoiceProbe {
        url: String,
        stt: bool,
    },
    /// Explicitly copy Vellum's stored OpenRouter key into Sable's target.
    VoiceImportVellumKey,
    /// Write-only Deepgram live-preview key submission handled directly in `--settings-host`.
    VoiceSaveDeepgramKey {
        key: WriteOnlySecret,
    },
    /// Remove Sable's stored Deepgram key from Credential Manager.
    VoiceClearDeepgramKey,
    /// Explicitly copy Vellum's stored Deepgram key into Sable's target.
    VoiceImportVellumDeepgramKey,
    /// Non-secret status feedback emitted by `--settings-host` after a credential action.
    VoiceKeyChanged {
        ok: bool,
        message: String,
    },
    /// Opt-in, user-triggered read-only import from standalone ScreenCut captures.
    ImportScreenCut,
    /// Opt-in, user-triggered read-only import from standalone Vellum history.db.
    ImportVellum,
    /// Start recording a global shortcut in Settings using the low-level keyboard hook.
    HotkeyCaptureStart {
        action: String,
    },
    /// Cancel an active shortcut recording in Settings.
    HotkeyCaptureCancel,
    /// The page now on screen, so the shell reads only what it shows.
    Page {
        tab: usize,
    },
    /// Open one of a fixed list of Windows settings pages.
    OpenPage {
        page: String,
    },
    PickFolder,
    WindowClose,
    WindowDrag,
    WindowMinimize,
    Rendered {
        tab: usize,
    },
    Browser {
        pid: u32,
    },
    Captured {
        tab: usize,
    },
    Closed,
}

fn patched(old: &Preferences, patch: Value) -> Option<Preferences> {
    let mut v = serde_json::to_value(old).ok()?;
    let mut check_hotkeys = false;
    for (key, value) in patch.as_object()? {
        if matches!(key.as_str(), "excluded_dirs" | "connectors") || v.get(key).is_none() {
            return None;
        }
        if key == "hotkeys" {
            check_hotkeys = true;
        }
        v[key] = value.clone();
    }
    let mut p: Preferences = serde_json::from_value(v).ok()?;
    if check_hotkeys {
        p.hotkeys = p.hotkeys.validate().ok()?;
    }
    if p.search_roots.iter().any(|path| !files::allowed(path)) {
        return None;
    }
    if loopback(&p.local_stt_url).is_none()
        || loopback(&p.local_llm_url).is_none()
        || [&p.local_llm_model, &p.local_stt_model]
            .iter()
            .any(|m| m.is_empty() || m.len() > 96 || !m.bytes().all(|b| b.is_ascii_graphic()))
    {
        return None;
    }
    Some(Preferences::restore(&serde_json::to_vec(&p).ok()?))
}

struct Session {
    child: Child,
    inbox: mpsc::Receiver<Message>,
}
#[derive(Default)]
pub struct Settings {
    session: Option<Session>,
    pub dirty: bool,
    pub ready: bool,
    pub browser: u32,
    pub captures: Vec<usize>,
    pub closed: bool,
    preview: bool,
    /// The page on screen.
    pub tab: usize,
    /// The page asked for its pictures again.
    pub assets: bool,
    /// The page to turn to once Settings has loaded.
    pub goto: Option<usize>,
    /// Short non-secret status message after a Settings > Voice key action.
    pub voice_notice: Option<(bool, String)>,
    /// Short non-secret status message after a read-only standalone history import.
    pub import_notice: Option<(bool, String)>,
}
impl Settings {
    pub fn visible(&self) -> bool {
        self.session.is_some()
    }
    pub fn start(&mut self, proof: Option<&Path>) -> AnyResult<()> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg("--settings-host")
            .env("WEBVIEW2_DEFAULT_BACKGROUND_COLOR", "FF060607")
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(out) = proof {
            command.arg(out);
        }
        let mut child = command.spawn()?;
        let id = unsafe { GetCurrentThreadId() };
        let stream = child.stdout.take().unwrap();
        let (tx, inbox) = mpsc::channel();
        std::thread::spawn(move || {
            let notify = || unsafe {
                let _ = PostThreadMessageW(id, native::WEB_MESSAGE, WPARAM(0), LPARAM(0));
            };
            for line in std::io::BufReader::new(stream)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Ok(msg) = serde_json::from_str(&line) {
                    if tx.send(msg).is_err() {
                        return;
                    }
                    notify();
                }
            }
            drop(tx);
            notify();
        });
        *self = Self {
            session: Some(Session { child, inbox }),
            ..Default::default()
        };
        Ok(())
    }
    pub fn send(&mut self, msg: Value) {
        if let Some(stdin) = self.session.as_mut().and_then(|s| s.child.stdin.as_mut()) {
            if let Err(e) = writeln!(stdin, "{msg}") {
                eprintln!("Settings pipe: {e}")
            }
        }
    }
}
/// What one Dock item is called on the Settings page.
fn item_name(tile: &dock::Tile) -> String {
    match tile.kind {
        ItemKind::Shortcut => shortcuts::find(&tile.id)
            .map_or("Shortcut", |s| s.name)
            .into(),
        ItemKind::Widget => menu::WIDGETS
            .iter()
            .find(|w| w.0 == tile.id)
            .map_or("Widget", |w| w.1)
            .into(),
        ItemKind::Spacer if tile.style == SpacerStyle::Divider => "Divider".into(),
        ItemKind::Spacer => "Spacer".into(),
        ItemKind::App | ItemKind::Folder => tile.name.clone(),
    }
}
impl App {
    pub fn show_settings(&mut self) -> Result<()> {
        self.show_settings_tab(None)
    }
    /// Open Settings, on one of its pages where one is asked for.
    pub fn show_settings_tab(&mut self, tab: Option<usize>) -> Result<()> {
        self.agents.inventory = platform_win::agents::launch::Inventory::detect();
        if self.bar.writable {
            self.agents.enabled = platform_win::agents::hooks::installed();
        }
        self.ui.dirty = true;
        if self.visible {
            self.close(false, false)?;
        }
        self.dismiss_popup();
        if self.ui.visible() {
            self.ui.send(json!({"focus":true}));
            if let Some(tab) = tab {
                self.ui.send(json!({"tab":tab}))
            }
        } else if let Err(e) = self.ui.start(None) {
            eprintln!("Opening Settings: {e}");
            return Ok(());
        } else {
            // Sent when the page says it has loaded.
            self.ui.goto = tab
        }
        self.read_settings();
        Ok(())
    }
    /// The connected displays as the page draws them: each with its name,
    /// its place in the arrangement from 0 to 1, and what it carries now.
    /// Read from what the last layout pass found. No monitor is asked.
    fn displays_json(&self) -> Vec<Value> {
        let order = self.connected();
        let rects: Vec<RECT> = order.iter().map(|s| self.screens[*s].rect).collect();
        let edge = |pick: fn(&RECT) -> i32, most: bool| {
            let all = rects.iter().map(pick);
            if most { all.max() } else { all.min() }.unwrap_or(0)
        };
        let (left, top) = (edge(|r| r.left, false), edge(|r| r.top, false));
        let w = (edge(|r| r.right, true) - left).max(1) as f32;
        let h = (edge(|r| r.bottom, true) - top).max(1) as f32;
        let search = self.search_screen();
        order
            .iter()
            .map(|&s| {
                let screen = &self.screens[s];
                let r = screen.rect;
                json!({"name":screen.name,"key":screen.key,"primary":screen.primary,
                    "active":s == self.active,
                    "x":(r.left - left) as f32 / w,"y":(r.top - top) as f32 / h,
                    "w":(r.right - r.left) as f32 / w,"h":(r.bottom - r.top) as f32 / h,
                    "aspect":w / h,
                    "dock":screen.dock_wanted,"notch":screen.notch_wanted,"search":s == search,
                    "fullscreen":screen.fullscreen})
            })
            .collect()
    }
    pub fn paint_settings(&mut self) -> Result<()> {
        self.ui.dirty = false;
        self.send_assets();
        self.ui.send(self.settings_state());
        Ok(())
    }
    /// Everything the Settings page shows, as one message.
    pub fn settings_state(&self) -> Value {
        let b = &self.bar;
        // Each control with what it reports here, or null where this PC
        // has no such hardware and the control is hidden.
        let controls: Vec<_> = b
            .prefs
            .controls
            .iter()
            .map(|c| {
                json!({"id":c.id,"label":c.id.label(),"searchable":c.id.searchable(),
                    "status":b.network.available(&b.states, c.id)})
            })
            .collect();
        let pins: Vec<_> = self
            .dock()
            .apps
            .iter()
            .map(|a| {
                json!({"name":item_name(a),"id":a.id,"windows":a.windows,"kind":a.kind,
                    "style":a.style,"open_only":a.open_only})
            })
            .collect();
        let pinned = |id: &str| b.pins.position(id).is_some();
        let shortcuts: Vec<_> = shortcuts::ALL
            .iter()
            .map(|s| json!({"id":s.id,"name":s.name,"present":pinned(s.id)}))
            .collect();
        let widgets: Vec<_> = menu::WIDGETS
            .iter()
            .map(|w| json!({"id":w.0,"name":w.1,"present":pinned(w.0)}))
            .collect();
        let materials: Vec<_> = Material::ALL
            .iter()
            .map(|m| {
                let s = m.spec();
                json!({"id":m,"label":m.label(),"top":s.top,"bottom":s.bottom,"glass":s.glass,
                    "light":s.light,"tint":[s.tint.0,s.tint.1],"floor":s.floor,
                    "rim":[s.rim.0,s.rim.1],"specular":s.specular,"surface":m.accent_surface()})
            })
            .collect();
        let voice_status = voice::secrets::status();
        let dictate_hotkey = if self.voice_keys[0].is_empty() {
            b.prefs.hotkeys.dictate.as_str()
        } else {
            self.voice_keys[0].as_str()
        };
        let ask_hotkey = if self.voice_keys[1].is_empty() {
            b.prefs.hotkeys.ask.as_str()
        } else {
            self.voice_keys[1].as_str()
        };
        let mut hotkey_status = serde_json::Map::new();
        for action in HotkeyAction::ALL {
            let st = self.hotkeys.status(action).cloned().unwrap_or_else(|| {
                let configured = b.prefs.hotkeys.get(action).to_owned();
                let chord = Shortcut::parse(&configured).is_some_and(Shortcut::is_modifier_only);
                ActionStatus {
                    active: configured.clone(),
                    configured,
                    fallback: false,
                    chord,
                }
            });
            hotkey_status.insert(action.key_name().into(), json!(st));
        }
        let search_hotkey = if self.hotkey.is_empty() {
            b.prefs.hotkeys.search.as_str()
        } else {
            self.hotkey.as_str()
        };
        let (sc_probe, vellum_probe) = if b.writable && self.ui.tab == VOICE_PAGE {
            let store_ref = b.shelf.store.as_ref();
            let sc = artifacts::import::default_screencut_dir()
                .map(|d| artifacts::import::probe_screencut(&d, store_ref))
                .unwrap_or_default();
            let ve = artifacts::import::default_vellum_db()
                .map(|p| artifacts::import::probe_vellum(&p, store_ref))
                .unwrap_or_default();
            (sc, ve)
        } else {
            (
                artifacts::import::SourceProbe::default(),
                artifacts::import::SourceProbe::default(),
            )
        };
        json!({"state":{
            "preferences":b.prefs,"controls":controls,"network":b.network,
            "materials":materials,"ramp":b.prefs.accent.ramp(),
            "hardware":self.hardware_json(),
            "voice":{
                "library": if b.writable {voice::local::library()} else {Vec::new()},
                "has_key":voice_status.has_key,
                "vellum_key_available":voice_status.vellum_key_available,
                "has_deepgram_key":voice_status.has_deepgram_key,
                "vellum_deepgram_key_available":voice_status.vellum_deepgram_key_available,
                "dictate_hotkey":dictate_hotkey,
                "ask_hotkey":ask_hotkey,
                "writable":b.writable,
                "notice":self.ui.voice_notice.as_ref().map(|(ok, msg)| json!({"ok":ok,"message":msg}))
            },
            "import":{
                "screencut":sc_probe,
                "vellum":vellum_probe,
                "writable":b.writable,
                "notice":self.ui.import_notice.as_ref().map(|(ok, msg)| json!({"ok":ok,"message":msg}))
            },
            "glass":{"active":self.glass.as_ref().map_or(0, glass::Glass::count),
                "available":!self.glass_failed},
            "fixed_drives":files::drives(),
            "folders":files::folders(),"roots":files::roots(&b.prefs),"custom":b.prefs.search_roots,
            "everything_running":files::running(),"hotkey":search_hotkey,
            "hotkey_status":hotkey_status,"writable":b.writable,"dock_pins":pins,
            "dock_shortcuts":shortcuts,"dock_widgets":widgets,"max_pins":storage::MAX_PINS,
            "displays":self.displays_json(),
            "weather":self.weather.reading.as_ref().map(|r|json!({"sky":r.sky,"c":r.c,"city":r.city})),
            "catalog":ConnectorPreset::ALL.iter().map(|p|p.info()).collect::<Vec<_>>(),
            "has_token":b.prefs.connectors.iter().map(|c|(&c.id,b.writable && voice::secrets::has_connector_token(&c.id,&c.url))).collect::<std::collections::BTreeMap<_,_>>(),
            "agents":{"tools":self.agents.inventory.tools,"notice":self.agents.notice,"draft":self.agents.draft,
                "installed":self.agents.enabled,"watching":self.agents.watch.is_some()},
            "system_reduced":reduced_motion(),"clock":self.clock
        }})
    }
    pub(crate) fn patch_settings(&mut self, patch: Value) -> Result<()> {
        self.ui.dirty = true;
        let old = &self.bar.prefs;
        let patch = if let Some(path) = patch.get("add_folder").and_then(Value::as_str) {
            let path = PathBuf::from(path);
            if !files::local(&path) {
                return Ok(());
            }
            let mut roots = files::roots(old);
            if !roots.contains(&path) {
                roots.push(path)
            }
            json!({"search_scope":"Deep","search_roots":roots})
        } else {
            patch
        };
        let explicit_roots = patch.get("search_roots").is_some();
        let Some(mut p) = patched(old, patch) else {
            return Ok(());
        };
        if old.search_scope != p.search_scope {
            match p.search_scope {
                SearchScopePreset::Quick => p.max_depth = 2,
                SearchScopePreset::Standard => p.max_depth = 4,
                SearchScopePreset::Deep if !explicit_roots && p.search_roots.is_empty() => {
                    p.search_roots = files::roots(old)
                }
                _ => {}
            }
        }
        if old.search_scope != p.search_scope
            || old.search_roots != p.search_roots
            || old.max_depth != p.max_depth
            || old.everything != p.everything
        {
            self.bar.files = Some(live::FileWorker::new(p.clone()));
        }
        // A material, a glass slider or the accent only repaints. The
        // windows stay where they are, so dragging a slider is smooth.
        // Which display carries what is a new layout.
        let layout = old.screen_edge != p.screen_edge
            || old.notch_scale != p.notch_scale
            || old.reduced_motion != p.reduced_motion
            || old.dock_screens != p.dock_screens
            || old.notch_screens != p.notch_screens
            || old.search_screen != p.search_screen;
        let cover = old.hide_on_fullscreen != p.hide_on_fullscreen;
        // The Nook sits on the screen edge whatever the offset says.
        let offset = old.bottom_offset != p.bottom_offset || old.dock_shape != p.dock_shape;
        if old.notch_trigger != p.notch_trigger || old.hover_open_delay != p.hover_open_delay {
            self.hover_open = None;
        }
        let refresh = old.launcher_density != p.launcher_density
            || old.show_recent != p.show_recent
            || old.show_suggested != p.show_suggested
            || old.controls != p.controls
            || old.search_scope != p.search_scope
            || old.search_roots != p.search_roots
            || old.max_depth != p.max_depth
            || old.everything != p.everything;
        let suite_changed = old.dock_suite != p.dock_suite;
        let monitor_changed = old.monitor_agents != p.monitor_agents;
        let open_changed = old.show_open_apps != p.show_open_apps;
        let hotkeys_changed = old.hotkeys != p.hotkeys;
        let privacy = old.screen_context_mode != p.screen_context_mode
            || old.screen_context_excluded_apps != p.screen_context_excluded_apps
            || old.screen_context_ocr_fallback != p.screen_context_ocr_fallback
            || old.screen_context_auto_style != p.screen_context_auto_style;
        let restart = privacy
            || old.voice_mode != p.voice_mode
            || old.local_stt_engine != p.local_stt_engine
            || old.local_whisper_model != p.local_whisper_model
            || old.local_stt_url != p.local_stt_url
            || old.local_stt_model != p.local_stt_model
            || old.voice_live_preview != p.voice_live_preview
            || old.voice_stt_model != p.voice_stt_model;
        let style_changed = old.voice_cleanup_style != p.voice_cleanup_style;
        let safety_changed = old.connector_write_safety != p.connector_write_safety;
        self.bar.prefs = p;
        if safety_changed
            && matches!(
                self.voice_engine.mode(),
                Some(voice::pipeline::Mode::Ask { .. })
            )
        {
            self.cancel_voice()
        }
        if restart {
            self.refresh_voice(privacy)
        } else if style_changed && self.voice_engine.is_recording() {
            let sc = self.voice_engine.screen();
            let frame = self
                .voice_engine
                .stabilizer
                .restyle(self.bar.prefs.voice_cleanup_style, &sc);
            let style = voice::cleanup::style_label(self.bar.prefs.voice_cleanup_style);
            let island = self.island_mut();
            if let Some(lp) = &mut island.live_preview {
                lp.style = style.into();
                lp.text = frame.committed;
                lp.interim = frame.tentative;
                island.preview_edits = frame.edits;
                island.preview_fresh = frame.fresh;
                island.edit_age = 0.;
            }
        }
        if suite_changed {
            self.dismiss_popup();
            self.close_preview(true);
            self.ui.assets = true;
        }
        if refresh {
            self.bar.refresh()
        }
        self.bar.persist();
        if hotkeys_changed && self.bar.writable {
            self.rebind_hotkeys();
        }
        if layout {
            self.layout()?
        } else {
            self.apply_preferences();
            if offset {
                self.replace_docks()
            }
        }
        if monitor_changed && self.bar.writable {
            self.monitor_agents()
        } else if layout {
            self.sync_agents()
        }
        if open_changed {
            self.bar.queue_icons();
            self.sync_icons(false);
        }
        if cover {
            self.check_covers()?
        }
        self.mark_docks();
        self.mark_notches();
        self.search.dirty = true;
        Ok(())
    }
    pub fn settings_messages(&mut self) -> Result<()> {
        use Message::*;
        while let Some(session) = self.ui.session.as_mut() {
            let msg = match session.inbox.try_recv() {
                Ok(msg) => msg,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    let mut s = self.ui.session.take().unwrap();
                    if let Ok(status) = s.child.wait() {
                        if !status.success() {
                            eprintln!("WebView2 host exited with {status}")
                        }
                    }
                    if self.ui.preview && !self.voice_engine.is_active() {
                        // The page was previewing a state on the Notch.
                        for screen in &mut self.screens {
                            if let Some((surface, island)) = &mut screen.notch {
                                island.state = State::Rest;
                                surface.dirty = true
                            }
                        }
                        for s in self.all_notches() {
                            self.reveal(s)?
                        }
                    }
                    self.agents.draft = None;
                    self.cancel_hotkey_capture();
                    self.trim_at = Some(now() + 0.8);
                    break;
                }
            };
            match msg {
                Browser { pid } => self.ui.browser = pid,
                Hydrate => {
                    self.ui.assets = true;
                    self.read_hardware();
                    self.paint_settings()?;
                    if let Some(tab) = self.ui.goto.take() {
                        self.ui.send(json!({"tab":tab}))
                    }
                }
                AgentRefresh => {
                    self.agents.inventory = platform_win::agents::launch::Inventory::detect();
                    self.ui.dirty = true;
                }
                ConnectorChanged { .. } | ConnectorRemove { .. } | ConnectorPolicy { .. }
                    if self.bar.writable =>
                {
                    let items = &mut self.bar.prefs.connectors;
                    match msg {
                        ConnectorChanged { config }
                            if config.valid() && !config.cached_tools.is_empty() =>
                        {
                            if let Some(old) = items.iter_mut().find(|c| c.id == config.id) {
                                *old = config
                            } else {
                                items.push(config)
                            }
                        }
                        ConnectorRemove { id } => {
                            if !items.iter().any(|c| c.id == id) {
                                continue;
                            }
                            if let Err(message) = voice::secrets::clear_connector_token(&id) {
                                self.ui.send(json!({"connector_job":{"id":id,"error":true,"message":message}}));
                                continue;
                            }
                            items.retain(|c| c.id != id)
                        }
                        ConnectorPolicy { id, access } => {
                            let Some(c) = items.iter_mut().find(|c| c.id == id) else {
                                continue;
                            };
                            c.access = access;
                            c.enabled = access != ConnectorAccess::Disabled;
                        }
                        _ => continue,
                    }
                    if matches!(
                        self.voice_engine.mode(),
                        Some(voice::pipeline::Mode::Ask { .. })
                    ) {
                        self.cancel_voice()
                    }
                    self.bar.persist();
                    self.ui.dirty = true;
                }
                AgentHooksEnable { harness } => self.configure_hooks(harness, true),
                AgentHooksRemove { harness } => self.configure_hooks(harness, false),
                DispatchAgentTask { task } => self.dispatch_agent_task(task),
                SyncTaskbar => self.sync_taskbar(),
                AddApp => {
                    // The page has no place on the Dock in mind: the new
                    // item goes to the end.
                    self.search_on = None;
                    self.add_app(usize::MAX)?
                }
                AddItem { id } => match id.as_str() {
                    "spacer:gap" => self.add_spacer(SpacerStyle::Gap, usize::MAX),
                    "spacer:divider" => self.add_spacer(SpacerStyle::Divider, usize::MAX),
                    id => self.toggle_item(id, usize::MAX),
                },
                Hardware { action } => self.hardware_action(action),
                VoiceKeyChanged { ok, message } => {
                    self.ui.voice_notice = Some((ok, message));
                    self.ui.dirty = true;
                    let label = voice::local::label(&self.bar.prefs);
                    for screen in &mut self.screens {
                        if let Some((surface, island)) = &mut screen.notch {
                            island.engine_label = label;
                            surface.dirty = true;
                        }
                    }
                    self.refresh_voice(false);
                }
                ImportScreenCut => {
                    if self.bar.writable {
                        let msg = match (
                            self.bar.shelf.store.as_mut(),
                            artifacts::import::default_screencut_dir(),
                        ) {
                            (Some(store), Some(dir)) => {
                                match artifacts::import::import_screencut(store, &dir) {
                                    Ok(s) => {
                                        if s.imported > 0 {
                                            self.shelf_changed();
                                        }
                                        (
                                            true,
                                            format!(
                                                "ScreenCut: imported {} ({} already imported)",
                                                s.imported, s.skipped_existing
                                            ),
                                        )
                                    }
                                    Err(e) => (false, format!("ScreenCut import failed: {e}")),
                                }
                            }
                            _ => (false, "No standalone ScreenCut folder found".into()),
                        };
                        self.ui.import_notice = Some(msg);
                        self.ui.dirty = true;
                    }
                }
                ImportVellum => {
                    if self.bar.writable {
                        let msg = match (
                            self.bar.shelf.store.as_mut(),
                            artifacts::import::default_vellum_db(),
                        ) {
                            (Some(store), Some(db)) => {
                                match artifacts::import::import_vellum(store, &db) {
                                    Ok(s) => {
                                        if s.imported > 0 {
                                            self.shelf_changed();
                                        }
                                        (
                                            true,
                                            format!(
                                                "Vellum: imported {} ({} already imported)",
                                                s.imported, s.skipped_existing
                                            ),
                                        )
                                    }
                                    Err(e) => (false, format!("Vellum import failed: {e}")),
                                }
                            }
                            _ => (false, "No standalone Vellum history.db found".into()),
                        };
                        self.ui.import_notice = Some(msg);
                        self.ui.dirty = true;
                    }
                }
                HotkeyCaptureStart { action } => {
                    if self.bar.writable {
                        if let Some(act) = HotkeyAction::from_key_name(&action) {
                            self.capturing_hotkey = Some(act);
                            self.sync_chord_hook();
                            chord::begin_capture();
                        }
                    } else {
                        self.ui.send(json!({
                            "hotkey_capture": {
                                "action": action,
                                "keys": "",
                                "done": false,
                                "cancelled": true,
                                "error": null
                            }
                        }));
                    }
                }
                HotkeyCaptureCancel => {
                    self.cancel_hotkey_capture();
                }
                Page { tab } => {
                    self.ui.tab = tab;
                    if tab != AGENTS_PAGE {
                        self.agents.draft = None
                    }
                    if tab == cockpit::HARDWARE_PAGE {
                        self.read_hardware()
                    } else if tab == VOICE_PAGE {
                        self.ui.dirty = true;
                    }
                }
                OpenPage { page } => self.open_windows_page(&page),
                Ready => self.ui.ready = true,
                Captured { tab } => self.ui.captures.push(tab),
                Closed => self.ui.closed = true,
                Patch { patch } => self.patch_settings(patch)?,
                ReorderPin { id, to } => {
                    if let Some(from) = self.bar.pins.position(&id) {
                        if self.bar.pins.reorder(from, to) {
                            self.pin_changed()
                        }
                    }
                }
                UnpinApp { id } => {
                    if self.bar.pins.remove(&id) {
                        self.pin_changed()
                    }
                }
                PreviewNotchState { state } => {
                    if self.voice_engine.is_active() {
                        continue;
                    }
                    self.ui.preview = true;
                    let island = self.island_mut();
                    island.hover.target = None;
                    match state.as_str() {
                        "Rest" => self.island_state(State::Rest),
                        "Glance" => self.island_state(State::Glance),
                        "Expanded" => self.open_default_tab(),
                        "Listening" => self.voice(avatar::Mood::Listening),
                        "Thinking" => self.voice(avatar::Mood::Thinking),
                        "Speaking" => self.voice(avatar::Mood::Speaking),
                        "Searching Web" => self.voice(avatar::Mood::Searching),
                        _ => continue,
                    }
                    self.mark_notches();
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn pick(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let d: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(
            FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_DONTADDTORECENT,
        )
        .ok()?;
        d.Show(Some(owner)).ok()?;
        let name = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let value = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        let path = PathBuf::from(value.ok()?);
        files::local(&path).then_some(path)
    }
}

const HOST_WAKE: u32 = WM_APP + 20;
/// The Dock's page, by its place in the rail.
pub const DOCK_PAGE: usize = 1;
/// The Voice & Assistant page, by its place in the rail.
pub const VOICE_PAGE: usize = 4;
/// What the shell may send the page once it is on screen. Anything else
/// from the shell is dropped here, outside a proof.
const TO_PAGE: [&str; 8] = [
    "connector_job",
    "voice_job",
    "state",
    "assets",
    "meter",
    "hardware_result",
    "tab",
    "hotkey_capture",
];
pub const AGENTS_PAGE: usize = 7;
/// Settings pages in stable capture order.
pub const PAGES: [&str; 9] = [
    "appearance",
    "dock",
    "notch",
    "search",
    "voice",
    "hardware",
    "visibility",
    "agents",
    "connectors",
];
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_CLOSE {
        PostQuitMessage(0);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, w, l)
}
fn emit(msg: Message) {
    let _ = writeln!(
        std::io::stdout(),
        "{}",
        serde_json::to_string(&msg).unwrap()
    );
}

fn capture(core: &ICoreWebView2, path: &Path) -> AnyResult<()> {
    let stream = unsafe {
        SHCreateStreamOnFileEx(
            &HSTRING::from(path.as_os_str()),
            (STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE).0,
            0,
            true,
            None,
        )?
    };
    let view = core.clone();
    wv::CapturePreviewCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            view.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &handler,
            )
            .map_err(Into::into)
        }),
        Box::new(|hr| hr),
    )?;
    Ok(())
}
struct Controller(ICoreWebView2Controller);
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}

pub fn host() -> AnyResult<()> {
    let proof = std::env::args_os()
        .nth(2)
        .map(|p| std::env::current_dir().map(|dir| dir.join(p)))
        .transpose()?;
    let profile = proof
        .clone()
        .or_else(storage::data_dir)
        .ok_or("Missing profile directory")?
        .join("SettingsWebView");
    if !files::allowed(&profile) {
        return Err("Invalid WebView profile path".into());
    }
    let profile = HSTRING::from(profile.as_os_str());
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let background = Brush(CreateSolidBrush(COLORREF(0x070606)));
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hbrBackground: background.0,
            lpszClassName: w!("Sable.Settings"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        let mut monitor = Monitor::current(false)?;
        monitor.scale = monitor
            .scale
            .min((monitor.work.right - monitor.work.left) as f32 / 1040.)
            .min((monitor.work.bottom - monitor.work.top) as f32 / 820.);
        let rect = if proof.is_some() {
            monitor.scale = 2.;
            let height = match std::env::args().nth(3).as_deref() {
                Some("--voice-local-review") => 1776.,
                Some("--voice-cloud-review") => 1946.,
                Some("--dock-review") => 1628.,
                Some("--agents-review") => 1610.,
                Some("--connectors-review") => 1490.,
                _ => 920.,
            };
            monitor.rect(1040., height, 0.5)
        } else {
            monitor.rect(1040., 820., 0.5)
        };
        // Declare first so the window is destroyed before both HICONs.
        let icons = native::WindowIcons::new()?;
        let window = Window(CreateWindowExW(
            WS_EX_APPWINDOW,
            class.lpszClassName,
            w!("Sable Settings"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
            None,
            Some(instance),
            None,
        )?);
        let hwnd = window.0;
        icons.install(hwnd);

        let options: ICoreWebView2EnvironmentOptions =
            wv::CoreWebView2EnvironmentOptions::default().into();
        options.SetAdditionalBrowserArguments(w!("--disable-features=msWebOOUI,msPdfOOUI,Translate,OptimizationHints,MediaRouter,SpareRendererForSitePerProcess,BackForwardCache,HardwareMediaKeyHandling,GlobalMediaControls,AutofillServerCommunication,msEdgeCollections,msEdgeSidebarV2 --disable-background-networking --disable-component-update --disable-sync --disable-extensions --disable-gpu --disable-software-rasterizer --in-process-gpu --num-raster-threads=1 --renderer-process-limit=1 --disk-cache-size=1 --media-cache-size=1 --js-flags=--optimize-for-size"))?;
        let (tx, rx) = mpsc::channel();
        wv::CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &profile, &options, &cb)
                    .map_err(Into::into)
            }),
            Box::new(move |hr, env| {
                hr?;
                let _ = tx.send(env);
                Ok(())
            }),
        )?;
        let env = rx.recv()?.ok_or("WebView2 environment missing")?;
        let create = env.clone();
        let (tx, rx) = mpsc::channel();
        wv::CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| {
                create
                    .CreateCoreWebView2Controller(hwnd, &cb)
                    .map_err(Into::into)
            }),
            Box::new(move |hr, ctl| {
                hr?;
                let _ = tx.send(ctl);
                Ok(())
            }),
        )?;
        let ctl = Controller(rx.recv()?.ok_or("WebView2 controller missing")?);
        let core = ctl.0.CoreWebView2()?;
        ctl.0
            .cast::<ICoreWebView2Controller2>()?
            .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: 6,
                G: 6,
                B: 7,
            })?;
        let dpi = ctl.0.cast::<ICoreWebView2Controller3>()?;
        dpi.SetShouldDetectMonitorScaleChanges(false)?;
        dpi.SetRasterizationScale(monitor.scale as f64)?;
        drop(dpi);
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client)?;
        ctl.0.SetBounds(client)?;
        ctl.0.SetIsVisible(true)?;
        core.cast::<ICoreWebView2_19>()?
            .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
        let settings = core.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsBuiltInErrorPageEnabled(false)?;
        settings
            .cast::<ICoreWebView2Settings3>()?
            .SetAreBrowserAcceleratorKeysEnabled(false)?;
        let s4 = settings.cast::<ICoreWebView2Settings4>()?;
        s4.SetIsGeneralAutofillEnabled(false)?;
        s4.SetIsPasswordAutosaveEnabled(false)?;
        drop(s4);
        settings
            .cast::<ICoreWebView2Settings5>()?
            .SetIsPinchZoomEnabled(false)?;
        settings
            .cast::<ICoreWebView2Settings6>()?
            .SetIsSwipeNavigationEnabled(false)?;
        drop(settings);
        let mut pid = 0;
        core.BrowserProcessId(&mut pid)?;
        emit(Message::Browser { pid });
        let tid = GetCurrentThreadId();
        let (tx, events) = mpsc::channel();
        let mut token = 0;
        let mut nav_token = 0;
        // NavigateToString raises a runtime-specific URI. Only allow that
        // initial, host-initiated document and deny every subsequent navigation.
        let first = std::cell::Cell::new(true);
        core.add_NavigationStarting(
            &wv::NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    if !first.replace(false) {
                        args.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut nav_token,
        )?;
        core.add_WebMessageReceived(
            &wv::WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut data = PWSTR::null();
                    args.WebMessageAsJson(&mut data)?;
                    let raw = WriteOnlySecret(wv::take_pwstr(data));
                    if raw.0.contains("\"cmd\":\"startup_error\"") {
                        eprintln!("Settings startup failed");
                    }
                    if let Ok(msg) = serde_json::from_str::<Message>(&raw.0) {
                        let _ = tx.send(msg);
                        PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0))?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let (commands, incoming) = mpsc::channel();
        let jobs = commands.clone();
        let mut discovery: Option<std::thread::JoinHandle<()>> = None;
        let mut job: Option<(
            std::sync::Arc<std::sync::atomic::AtomicBool>,
            std::thread::JoinHandle<()>,
        )> = None;
        std::thread::spawn(move || {
            for line in std::io::stdin()
                .lock()
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Ok(data) = serde_json::from_str::<Value>(&line) {
                    if commands.send(data).is_err() {
                        break;
                    }
                    let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                }
            }
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        });
        core.NavigateToString(&HSTRING::from(include_str!("../../../ui/dist/index.html")))?;
        let mut capturing = false;
        let mut msg = MSG::default();
        'host: while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize {
                if capturing {
                    capturing = false;
                    emit(Message::HotkeyCaptureCancel);
                    continue;
                }
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            for data in incoming.try_iter() {
                if data.get("connector_job").is_some() {
                    if let Some(worker) = discovery.take() {
                        let _ = worker.join();
                    }
                }
                if data.get("voice_job").is_some_and(|j| j["done"] == true) {
                    if let Some((_, worker)) = job.take() {
                        let _ = worker.join();
                    }
                }
                if data["close"] == true {
                    PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                } else if data["focus"] == true {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                } else if proof.is_some() || TO_PAGE.iter().any(|key| data.get(key).is_some()) {
                    if let Some(cap) = data.get("hotkey_capture") {
                        if cap["done"] == true || cap["cancelled"] == true {
                            capturing = false;
                        }
                    }
                    core.PostWebMessageAsJson(&HSTRING::from(data.to_string()))?;
                }
            }
            for event in events.try_iter() {
                use Message::*;
                match event {
                    WindowClose => break 'host,
                    WindowDrag => {
                        let _ = ReleaseCapture();
                        PostMessageW(
                            Some(hwnd),
                            WM_NCLBUTTONDOWN,
                            WPARAM(HTCAPTION as usize),
                            LPARAM(GetMessagePos() as isize),
                        )?;
                    }
                    WindowMinimize => {
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                    }
                    PickFolder if proof.is_none() => {
                        if let Some(path) = pick(hwnd) {
                            emit(Patch {
                                patch: json!({"add_folder":path}),
                            })
                        }
                    }
                    Ready => {
                        let _ = ShowWindow(
                            hwnd,
                            if proof.is_some() {
                                SW_SHOWNOACTIVATE
                            } else {
                                SW_SHOW
                            },
                        );
                        if proof.is_none() {
                            let _ = SetForegroundWindow(hwnd);
                            ctl.0
                                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
                        }
                        emit(Ready)
                    }
                    Rendered { tab } => {
                        if let Some(out) = proof.as_ref() {
                            if let Some(name) = PAGES.get(tab) {
                                capture(&core, &out.join(format!("phase15_settings_{name}.png")))?;
                                emit(Captured { tab });
                            }
                        }
                    }
                    AddApp => {
                        // Search opens in the shell's own process. This
                        // window has the focus, so it is the one that may
                        // hand it over.
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                        emit(event)
                    }
                    VoiceCancel => {
                        if let Some((cancel, _)) = &job {
                            cancel.store(true, std::sync::atomic::Ordering::Release)
                        }
                    }
                    VoiceInstall { .. } | VoiceDelete { .. } | VoiceProbe { .. }
                        if proof.is_none() && job.is_none() =>
                    {
                        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                        let stop = cancel.clone();
                        let queue = jobs.clone();
                        let worker = std::thread::spawn(move || {
                            let report = |payload: Value| {
                                let _ = queue.send(json!({"voice_job":payload}));
                                let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                            };
                            let result = match event {
                                VoiceInstall { asset } => voice::local::install(asset, &stop, |received, total| {
                                    report(json!({"asset":asset,"received":received,"total":total}));
                                }).map(|_| "Whisper download verified".to_owned()),
                                VoiceDelete { model } => voice::local::delete_model(model)
                                    .map(|_| "Model removed".to_owned()),
                                VoiceProbe { url, stt } => {
                                    let payload = match voice::http::discover(&url) {
                                        Ok(models) => json!({
                                            "done":true, "url":url, "stt":stt, "models":models,
                                            "message":format!("{} models found", models.len())
                                        }),
                                        Err(e) => json!({
                                            "done":true, "url":url, "stt":stt, "error":true,
                                            "message":e.to_string()
                                        })
                                    };
                                    report(payload);
                                    return;
                                }
                                _ => return,
                            };
                            let ok = result.is_ok();
                            let message = result.unwrap_or_else(|s| s);
                            report(json!({"done":true,"error":!ok,"message":message}));
                            emit(VoiceKeyChanged { ok, message });
                        });
                        job = Some((cancel, worker));
                    }
                    ConnectorTest { config, token } if proof.is_none() => {
                        if discovery.is_some() {
                            core.PostWebMessageAsJson(&HSTRING::from(json!({"connector_job":{"id":config.id,"error":true,"message":"Discovery already in progress"}}).to_string()))?;
                            continue;
                        }
                        let queue = jobs.clone();
                        discovery = Some(std::thread::spawn(move || {
                            let id = config.id.clone();
                            let payload = match voice::connectors::discover(config, token.0.trim())
                            {
                                Ok(config) => {
                                    let reads =
                                        config.cached_tools.iter().filter(|t| t.read_only).count();
                                    let writes = config.cached_tools.len() - reads;
                                    emit(ConnectorChanged { config });
                                    let plural = |n| if n == 1 { "" } else { "s" };
                                    json!({"id":id,"message":format!("{reads} read tool{}, {writes} write tool{}",plural(reads),plural(writes))})
                                }
                                Err(message) => json!({"id":id,"error":true,"message":message}),
                            };
                            let _ = queue.send(json!({"connector_job":payload}));
                            let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                        }));
                    }
                    ConnectorRemove { .. } | ConnectorPolicy { .. }
                        if proof.is_none() && discovery.is_none() =>
                    {
                        emit(event)
                    }
                    VoiceSaveKey { key } => {
                        if proof.is_none() {
                            match voice::secrets::save_key(&key.0) {
                                Ok(()) => emit(VoiceKeyChanged {
                                    ok: true,
                                    message: "Saved in Credential Manager".into(),
                                }),
                                Err(e) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                        drop(key);
                    }
                    VoiceClearKey => {
                        if proof.is_none() {
                            match voice::secrets::clear_key() {
                                Ok(()) => emit(VoiceKeyChanged {
                                    ok: true,
                                    message: "Key removed".into(),
                                }),
                                Err(e) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                    }
                    VoiceImportVellumKey => {
                        if proof.is_none() {
                            match voice::secrets::import_vellum_key() {
                                Ok(true) => emit(VoiceKeyChanged {
                                    ok: true,
                                    message: "Copied from Vellum into Sable".into(),
                                }),
                                Ok(false) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: "No Vellum key found".into(),
                                }),
                                Err(e) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                    }
                    VoiceSaveDeepgramKey { key } => {
                        if proof.is_none() {
                            match voice::secrets::save_deepgram_key(&key.0) {
                                Ok(()) => emit(VoiceKeyChanged {
                                    ok: true,
                                    message: "Deepgram key saved in Credential Manager".into(),
                                }),
                                Err(e) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                        drop(key);
                    }
                    VoiceClearDeepgramKey => {
                        if proof.is_none() {
                            match voice::secrets::clear_deepgram_key() {
                                Ok(()) => emit(VoiceKeyChanged {
                                    ok: true,
                                    message: "Deepgram key removed".into(),
                                }),
                                Err(e) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                    }
                    VoiceImportVellumDeepgramKey => {
                        if proof.is_none() {
                            match voice::secrets::import_vellum_deepgram_key() {
                                Ok(true) => emit(VoiceKeyChanged {
                                    ok: true,
                                    message: "Copied Deepgram key from Vellum".into(),
                                }),
                                Ok(false) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: "No Vellum Deepgram key found".into(),
                                }),
                                Err(e) => emit(VoiceKeyChanged {
                                    ok: false,
                                    message: e,
                                }),
                            }
                        }
                    }
                    HotkeyCaptureStart { action } => {
                        capturing = true;
                        emit(HotkeyCaptureStart { action });
                    }
                    HotkeyCaptureCancel => {
                        capturing = false;
                        emit(HotkeyCaptureCancel);
                    }
                    AgentHooksEnable { .. }
                    | AgentHooksRemove { .. }
                    | DispatchAgentTask { .. }
                    | AgentRefresh
                        if proof.is_none() =>
                    {
                        emit(event)
                    }
                    Hydrate
                    | Patch { .. }
                    | PreviewNotchState { .. }
                    | Hardware { .. }
                    | Page { .. }
                    | OpenPage { .. }
                    | ReorderPin { .. }
                    | UnpinApp { .. }
                    | SyncTaskbar
                    | AddItem { .. }
                    | ImportScreenCut
                    | ImportVellum => emit(event),
                    _ => {}
                }
            }
        }
        if let Some(worker) = discovery {
            let _ = worker.join();
        }
        if let Some((cancel, worker)) = job {
            cancel.store(true, std::sync::atomic::Ordering::Release);
            let _ = worker.join();
        }
        core.remove_WebMessageReceived(token)?;
        core.remove_NavigationStarting(nav_token)?;
        drop(core);
        drop(ctl);
        drop(env);
        drop(window);
        let _ = UnregisterClassW(class.lpszClassName, Some(instance));
        emit(Message::Closed)
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_patch() {
        let m = Message::Patch {
            patch: json!({"fades":false,"magnification":1.,"dock_shape":"Pill"}),
        };
        let decoded: Message = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        assert_eq!(m, decoded);
        let Message::Patch { patch } = decoded else {
            unreachable!()
        };
        let p = patched(&Preferences::default(), patch).unwrap();
        assert!(!p.fades && p.notch_peek);
        assert_eq!(p.magnification, 0.65);
        assert_eq!(p.dock_shape, DockShape::Pill);
        assert!(patched(&p, json!({"dock_shape":"invalid"})).is_none());
        assert!(patched(&p, json!({"dock_pins":[]})).is_none());
    }
    /// Every option added to Settings crosses the bridge by name, survives
    /// a round trip through state.json and refuses values it does not know.
    #[test]
    fn bridge_motion_and_notch() {
        let p = Preferences::default();
        let next=patched(&p,json!({"now_playing_side_ears":false,"notch_trigger":"ClickOnly","hover_open_delay":"Deliberate","default_expanded_tab":"RememberLast","notch_scale":"Expansive","icon_micro_animations":false,"animation_speed":"Fluid","launcher_density":"Compact"})).unwrap();
        assert!(!next.now_playing_side_ears && !next.icon_micro_animations);
        assert_eq!(next.notch_scale.factor(), 1.12);
        assert!(patched(
            &p,
            json!({"notch_trigger":"DoubleClick","notch_scale":"Compact"})
        )
        .is_none());
        assert!(patched(&p, json!({"animation_speed":3})).is_none());
    }
    #[test]
    fn dock_preferences_and_sync_bridge() {
        assert!(matches!(
            serde_json::from_str::<Message>(r#"{"cmd":"sync_taskbar"}"#),
            Ok(Message::SyncTaskbar)
        ));
        let p = patched(
            &Preferences::default(),
            json!({
                "dock_suite":{"search":true,"settings":true},"show_open_apps":false,
                "clock_position":"Left","clock_format":"Hour24","measurement_system":"Metric",
                "temperature_unit":"Celsius","weather_location":"  Berlin\n","show_weather":true
            }),
        )
        .unwrap();
        assert_eq!(p.dock_suite.enabled_slots(), [2, 3]);
        assert!(!p.show_open_apps && p.show_weather);
        assert_eq!(p.weather_location, "Berlin");
        assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
        let manual = patched(
            &p,
            json!({"clock_format":"Hour12","temperature_unit":"Fahrenheit"}),
        )
        .unwrap();
        assert_eq!(manual.measurement_system, MeasurementSystem::Metric);
        assert_eq!(manual.clock_position, ClockPosition::Left);
        assert!(patched(&p, json!({"temperature_unit":"Kelvin"})).is_none());
        assert!(patched(&p, json!({"dock_suite":{"capture":1}})).is_none());
    }
    #[test]
    fn bridge_new_options() {
        let d = Preferences::default();
        let p = patched(
            &d,
            json!({"dock_icon_size":"Large","dock_spacing":"Airy","running_indicator":"SubtleDot",
                "show_clock":false,"launch_bounce":"Off","notch_style":"FloatingPill",
                "hover_tint":"Defined","preview_pane":false,"bottom_offset":40}),
        )
        .unwrap();
        assert_eq!(
            (p.dock_icon_size, p.dock_spacing, p.running_indicator),
            (
                DockIconSize::Large,
                DockSpacing::Airy,
                RunningIndicator::SubtleDot
            )
        );
        assert_eq!(
            (p.notch_style, p.hover_tint),
            (NotchStyle::FloatingPill, HoverTint::Defined)
        );
        assert!(!p.show_clock && p.launch_bounce == LaunchBounce::Off && !p.preview_pane);
        // Out of range numbers are clamped on the way in.
        assert_eq!(p.bottom_offset, 24.);
        assert_eq!(Preferences::restore(&serde_json::to_vec(&p).unwrap()), p);
        // Untouched options keep their values.
        assert_eq!(
            (p.dock_shape, p.magnification),
            (d.dock_shape, d.magnification)
        );
        for (key, names) in [
            ("dock_icon_size", ["Standard", "Compact", "Large"]),
            ("dock_spacing", ["Balanced", "Tight", "Airy"]),
            (
                "running_indicator",
                ["LuminousBar", "SubtleDot", "MinimalLine"],
            ),
            (
                "notch_style",
                ["HardwareNotch", "FloatingPill", "MinimalHairline"],
            ),
            ("hover_tint", ["Balanced", "Whisper", "Defined"]),
        ] {
            for name in names {
                let p = patched(&d, json!({key:name})).unwrap();
                assert_eq!(serde_json::to_value(&p).unwrap()[key], name)
            }
            assert!(patched(&d, json!({key:"Other"})).is_none());
            assert!(patched(&d, json!({key:1})).is_none())
        }
        for key in ["show_clock", "launch_bounce", "preview_pane"] {
            assert!(patched(&d, json!({key:"yes"})).is_none())
        }
        // The message the page sends decodes to exactly that patch.
        let wire = r#"{"cmd":"patch","patch":{"notch_style":"MinimalHairline"}}"#;
        let Message::Patch { patch } = serde_json::from_str(wire).unwrap() else {
            unreachable!()
        };
        assert_eq!(
            patched(&d, patch).unwrap().notch_style,
            NotchStyle::MinimalHairline
        );
        assert!(serde_json::from_str::<Message>(r#"{"cmd":"patch","patch":{},"extra":1}"#).is_err())
    }
    /// The materials, the accent, per-surface looks, the dock's motion and
    /// previews, and control placement all cross the bridge by name.
    #[test]
    fn bridge_look_accent_and_controls() {
        let d = Preferences::default();
        for material in Material::ALL {
            let p = patched(&d, json!({"material":material})).unwrap();
            assert_eq!(p.material, *material);
            assert_eq!(Preferences::restore(&serde_json::to_vec(&p).unwrap()), p)
        }
        assert!(patched(&d, json!({"material":"Chrome"})).is_none());
        let p = patched(
            &d,
            json!({"glass_intensity":0.9,"border_sheen":7,"frost":-1,
                "accent":{"hue":162,"chroma":0.11,"lightness":0.74},
                "surface_overrides":true,
                "looks":{"dock":{"inherit":false,"material":"LightLiquidGlass",
                        "glass_intensity":0.4,"border_sheen":0.2,"frost":0.8},
                    "notch":{"inherit":true,"material":"PitchObsidian",
                        "glass_intensity":0.62,"border_sheen":0.45,"frost":0.3},
                    "search":{"inherit":true,"material":"PureObsidian",
                        "glass_intensity":0.62,"border_sheen":0.45,"frost":0.3},
                    "popups":{"inherit":false,"material":"DarkLiquidGlass",
                        "glass_intensity":0.62,"border_sheen":0.45,"frost":0.3}},
                "hover_reach":3,"exit_smoothness":"Custom","return_ms":2000,
                "icon_style":"SquircleGlass","launch_bounce":"Subtle",
                "window_previews":false,"preview_delay_ms":10,"preview_size":"Large"}),
        )
        .unwrap();
        // Sliders are held to their range on the way in.
        assert_eq!((p.glass_intensity, p.border_sheen, p.frost), (0.9, 1., 0.));
        assert_eq!(
            (p.hover_reach, p.return_ms, p.preview_delay_ms),
            (3, 900, 150)
        );
        assert_eq!(p.exit_smoothness, ExitSmoothness::Custom);
        assert_eq!(
            (p.icon_style, p.launch_bounce),
            (IconStyle::SquircleGlass, LaunchBounce::Subtle)
        );
        assert!(!p.window_previews && p.preview_size == PreviewSize::Large);
        assert_eq!(p.accent.hue, 162.);
        assert_eq!(p.look(SurfaceId::Dock).material, Material::LightLiquidGlass);
        assert_eq!(p.look(SurfaceId::Dock).frost, 0.8);
        // The Notch went back to the shared look.
        assert_eq!(p.look(SurfaceId::Notch).material, d.material);
        assert_eq!(
            p.look(SurfaceId::Popups).material,
            Material::DarkLiquidGlass
        );
        assert!(p.any_glass());
        assert_eq!(Preferences::restore(&serde_json::to_vec(&p).unwrap()), p);
        // The accent recolours every surface from one pick, and each
        // surface gets a step that reads on it.
        let ramp = p.accent.ramp();
        assert!(
            ramp.live >> 8 & 255 > ramp.live >> 16 & 255,
            "{:06x}",
            ramp.live
        );
        for surface in [
            SurfaceId::Dock,
            SurfaceId::Notch,
            SurfaceId::Search,
            SurfaceId::Popups,
        ] {
            let on = p.look(surface).material.accent_surface();
            assert!(
                accent::contrast(p.accent_on(surface), on) >= 4.5,
                "{surface:?}"
            )
        }
        for bad in [
            json!({"accent":{"hue":"green"}}),
            json!({"looks":{"dock":{"material":"Chrome"}}}),
            json!({"hover_reach":"far"}),
            json!({"exit_smoothness":"Instant"}),
            json!({"icon_style":"Emoji"}),
            json!({"preview_size":"Huge"}),
            json!({"controls":[{"id":"Reactor","notch":true,"search":true,"drawer":true}]}),
        ] {
            assert!(patched(&d, bad.clone()).is_none(), "{bad}")
        }
        // Control placement: order and the three places, one row per control.
        let mut controls = d.controls.clone();
        controls.swap(0, 3);
        controls[0].drawer = false;
        let p = patched(&d, json!({"controls":controls})).unwrap();
        assert_eq!(p.controls[0].id, ControlId::Brightness);
        assert!(!p.controls[0].drawer && p.controls.len() == ControlId::ALL.len());
        // Media has no row in Search, whatever the page sends.
        let p = patched(
            &d,
            json!({"controls":[{"id":"Media","notch":true,"search":true,"drawer":true}]}),
        )
        .unwrap();
        assert!(!p.controls[0].search && p.controls.len() == ControlId::ALL.len());
        // Hardware requests decode strictly. Unknown ones never reach the PC.
        let wire = r#"{"cmd":"hardware","action":{"action":"volume","level":40}}"#;
        assert_eq!(
            serde_json::from_str::<Message>(wire).unwrap(),
            Message::Hardware {
                action: hardware::Action::Volume { level: 40 }
            }
        );
        for bad in [
            r#"{"cmd":"hardware","action":{"action":"volume","level":-4}}"#,
            r#"{"cmd":"hardware","action":{"action":"shutdown"}}"#,
            r#"{"cmd":"hardware","action":{"action":"power","kind":"Restart"}}"#,
            r#"{"cmd":"hardware"}"#,
            r#"{"cmd":"page","tab":"hardware"}"#,
            r#"{"cmd":"open_page"}"#,
        ] {
            assert!(serde_json::from_str::<Message>(bad).is_err(), "{bad}")
        }
        assert_eq!(PAGES.len(), 9);
        assert_eq!(PAGES[8], "connectors");
        assert!(patched(&d, json!({"connectors":[]})).is_none());
        let test = Message::ConnectorTest {
            config: ConnectorPreset::GitHub.info().config,
            token: WriteOnlySecret("never-echo".into()),
        };
        assert!(!serde_json::to_string(&test).unwrap().contains("never-echo"));
        assert!(!format!("{test:?}").contains("never-echo"));
        assert_eq!(PAGES[AGENTS_PAGE], "agents");
        assert_eq!(PAGES[VOICE_PAGE], "voice");
        assert_eq!(PAGES[cockpit::HARDWARE_PAGE], "hardware");

        // Voice settings patch & strict IPC decoding (secret wrapper redacts Debug).
        let vp = patched(
            &d,
            json!({
                "voice_stt_model": "openai/whisper-large-v3",
                "voice_ask_model": "google/gemini-2.5-flash",
                "voice_web_search": false,
                "voice_speak_replies": true,
                "voice_insert_mode": "CopyOnly",
                "voice_cleanup_style": "Code",
                "voice_live_preview": false
            }),
        )
        .unwrap();
        assert_eq!(vp.voice_stt_model, "openai/whisper-large-v3");
        assert_eq!(vp.voice_ask_model, "google/gemini-2.5-flash");
        assert!(!vp.voice_web_search);
        assert!(vp.voice_speak_replies);
        assert_eq!(vp.voice_insert_mode, InsertBehavior::CopyOnly);
        assert_eq!(vp.voice_cleanup_style, CleanupStyle::Code);
        assert!(!vp.voice_live_preview);
        let local = patched(
            &vp,
            json!({
                "voice_mode":"Local","local_stt_engine":"LocalServer",
                "local_whisper_model":"SmallEn","local_llm_mode":"LocalServer",
                "screen_context_mode":"FullSnippet","screen_context_excluded_apps":["Code.EXE"]
            }),
        )
        .unwrap();
        assert_eq!(local.voice_mode, VoiceMode::Local);
        assert_eq!(local.local_stt_engine, LocalSttEngine::LocalServer);
        assert_eq!(local.local_whisper_model, LocalWhisperModel::SmallEn);
        assert_eq!(local.local_llm_mode, LocalLlmMode::LocalServer);
        assert_eq!(local.screen_context_mode, ScreenContextMode::FullSnippet);
        assert_eq!(local.screen_context_excluded_apps, ["code"]);
        assert!(patched(&local, json!({"local_stt_url":"http://localhost.evil/v1"})).is_none());
        assert!(patched(&local, json!({"local_llm_model":"a".repeat(97)})).is_none());
        assert!(serde_json::from_value::<Message>(
            json!({"cmd":"voice_install","asset":{"Model":"TinyEn"}})
        )
        .is_ok());
        assert!(serde_json::from_value::<Message>(
            json!({"cmd":"voice_install","asset":{"Model":"../bad"}})
        )
        .is_err());

        let save_msg = serde_json::from_str::<Message>(
            r#"{"cmd":"voice_save_key","key":"sk-or-redacted-test"}"#,
        )
        .unwrap();
        let debug_str = format!("{save_msg:?}");
        assert!(!debug_str.contains("sk-or-redacted-test"));
        assert!(debug_str.contains("[REDACTED]"));
        let save_dg = serde_json::from_str::<Message>(
            r#"{"cmd":"voice_save_deepgram_key","key":"dg-redacted-test"}"#,
        )
        .unwrap();
        let dg_debug = format!("{save_dg:?}");
        assert!(!dg_debug.contains("dg-redacted-test"));
        assert!(dg_debug.contains("[REDACTED]"));
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"voice_clear_key"}"#).unwrap(),
            Message::VoiceClearKey
        );
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"voice_import_vellum_key"}"#).unwrap(),
            Message::VoiceImportVellumKey
        );
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"voice_clear_deepgram_key"}"#).unwrap(),
            Message::VoiceClearDeepgramKey
        );
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"voice_import_vellum_deepgram_key"}"#)
                .unwrap(),
            Message::VoiceImportVellumDeepgramKey
        );
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"import_screen_cut"}"#).unwrap(),
            Message::ImportScreenCut
        );
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"import_vellum"}"#).unwrap(),
            Message::ImportVellum
        );
    }
    /// Where each surface shows crosses the bridge by name, Search is never
    /// on every display at once, and the Dock's new requests decode
    /// strictly.
    #[test]
    fn bridge_displays_and_dock_items() {
        let d = Preferences::default();
        assert_eq!(
            (&d.dock_screens, &d.notch_screens, &d.search_screen),
            (&Screens::All, &Screens::Primary, &Screens::Active)
        );
        assert!(d.hide_on_fullscreen);
        let key = json!({"edid":"AUS27F9","path":r"\\?\DISPLAY#AUS27F9#b","name":"XG270HU"});
        let p = patched(
            &d,
            json!({"dock_screens":"Primary","notch_screens":"All",
                "search_screen":{"Monitor":{"key":key}},"hide_on_fullscreen":false}),
        )
        .unwrap();
        assert_eq!(
            (&p.dock_screens, &p.notch_screens),
            (&Screens::Primary, &Screens::All)
        );
        let Screens::Monitor { key } = &p.search_screen else {
            panic!("{:?}", p.search_screen)
        };
        assert_eq!(key.name, "XG270HU");
        assert!(!p.hide_on_fullscreen);
        assert_eq!(Preferences::restore(&serde_json::to_vec(&p).unwrap()), p);
        // One Search: asking for every display gives the focused one.
        let all = patched(&d, json!({"search_screen":"All"})).unwrap();
        assert_eq!(all.search_screen, Screens::Active);
        for bad in [
            json!({"dock_screens":"Everywhere"}),
            json!({"notch_screens":3}),
            json!({"search_screen":{"Monitor":{}}}),
            json!({"hide_on_fullscreen":"yes"}),
        ] {
            assert!(patched(&d, bad.clone()).is_none(), "{bad}")
        }
        // The pins are never patched in: they change through their own
        // requests, which name one item at a time.
        assert!(patched(&d, json!({"dock_pins":[{"id":"x"}]})).is_none());
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"add_app"}"#).unwrap(),
            Message::AddApp
        );
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"add_item","id":"shortcut:recycle-bin"}"#)
                .unwrap(),
            Message::AddItem {
                id: "shortcut:recycle-bin".into()
            }
        );
        for bad in [
            r#"{"cmd":"add_item"}"#,
            r#"{"cmd":"add_item","id":7}"#,
            r#"{"cmd":"add_item","id":"widget:volume","slot":3}"#,
            r#"{"cmd":"empty_bin"}"#,
        ] {
            assert!(serde_json::from_str::<Message>(bad).is_err(), "{bad}")
        }
        // An id the Dock does not know adds nothing.
        for id in ["shortcut:format-disk", "widget:clock", r"D:\App.exe", ""] {
            assert!(storage::DockItem::built_in(id).is_none(), "{id}")
        }
        assert!(TO_PAGE.contains(&"tab") && PAGES[DOCK_PAGE] == "dock")
    }
    #[test]
    fn failing_drive_never_rides_along() {
        // A patch is taken whole or not at all. A D: root cannot slip in
        // beside a valid option, and Add folder refuses it before any I/O.
        let d = Preferences::default();
        for path in [r"D:\Media", r"d:\", r"\\?\D:\Data"] {
            assert!(patched(&d, json!({"dock_icon_size":"Large","search_roots":[path]})).is_none());
            assert!(patched(&d, json!({"search_roots":[r"C:\Users",path]})).is_none());
            assert!(!files::local(Path::new(path)) && !files::allowed(Path::new(path)))
        }
        let kept = patched(&d, json!({"search_roots":[r"C:\Users"]})).unwrap();
        assert!(kept
            .search_roots
            .iter()
            .all(|p| !p.to_string_lossy().to_ascii_uppercase().starts_with("D:")))
    }
    #[test]
    fn no_failing_drive() {
        for path in [r"D:\", r"d:\Projects", r"\\?\D:\Data", r"C:\..\D:\"] {
            assert!(patched(&Preferences::default(), json!({"search_roots":[path]})).is_none());
        }
        assert!(files::drives().iter().all(|path| files::allowed(path)));
    }
    #[test]
    fn bridge_hotkeys_rebind_and_duplicate_rejection() {
        let d = Preferences::default();
        assert_eq!(d.hotkeys.search, "Alt+Space");
        assert_eq!(d.hotkeys.shelf, "Alt+`");
        assert_eq!(d.hotkeys.dictate, "Ctrl+Win");
        assert_eq!(d.hotkeys.ask, "Ctrl+Win+Shift");
        assert_eq!(d.hotkeys.capture_ocr, "Ctrl+Shift+2");
        assert_eq!(d.hotkeys.capture_screen, "Ctrl+Shift+3");
        assert_eq!(d.hotkeys.capture_region, "Ctrl+Shift+4");
        assert_eq!(d.hotkeys.record_region, "Ctrl+Shift+5");
        assert_eq!(d.hotkeys.record_screen, "Ctrl+Shift+6");

        // Old state.json without `hotkeys` restores flagship defaults cleanly.
        let legacy = Preferences::restore(br#"{"fades":false}"#);
        assert!(!legacy.fades);
        assert_eq!(legacy.hotkeys, HotkeyPrefs::default());

        // Valid rebind (canonicalizing `alt+grave` -> `Alt+\`` and allowing modifier-only `RightCtrl`).
        let mut custom = d.hotkeys.clone();
        custom.shelf = "ctrl+alt+grave".into();
        custom.dictate = "alt+d".into();
        custom.ask = "rctrl".into();
        let p = patched(&d, json!({"hotkeys": custom})).expect("valid custom hotkeys");
        assert_eq!(p.hotkeys.shelf, "Ctrl+Alt+`");
        assert_eq!(p.hotkeys.dictate, "Alt+D");
        assert_eq!(p.hotkeys.ask, "RightCtrl");
        assert_eq!(Preferences::restore(&serde_json::to_vec(&p).unwrap()), p);

        // Duplicate rejection: assigning two actions to the same chord fails whole patch.
        let mut dup = d.hotkeys.clone();
        dup.shelf = "Alt+Space".into();
        assert!(patched(&d, json!({"hotkeys": dup})).is_none());

        // Invalid syntax rejection: bare modifier or bare key rejected.
        for bad_key in ["Ctrl", "A", "Esc", "Ctrl+Esc", ""] {
            let mut bad = d.hotkeys.clone();
            bad.dictate = bad_key.into();
            assert!(patched(&d, json!({"hotkeys": bad})).is_none(), "{bad_key}");
        }

        // Capture IPC messages decode strictly and TO_PAGE whitelists hotkey_capture.
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"hotkey_capture_start","action":"dictate"}"#)
                .unwrap(),
            Message::HotkeyCaptureStart {
                action: "dictate".into()
            }
        );
        assert_eq!(
            serde_json::from_str::<Message>(r#"{"cmd":"hotkey_capture_cancel"}"#).unwrap(),
            Message::HotkeyCaptureCancel
        );
        assert!(
            serde_json::from_str::<Message>(r#"{"cmd":"hotkey_capture_start","extra":1}"#).is_err()
        );
        assert!(TO_PAGE.contains(&"hotkey_capture"));
    }
}
