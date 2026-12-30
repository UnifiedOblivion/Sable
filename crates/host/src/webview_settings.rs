//! The same executable hosts WebView2 in an on-demand STA process. Only
//! typed JSON crosses the pipes. The shell owns preferences and never loads
//! a browser environment or waits for its initialization on the render loop.
use super::*;
mod gallery;
mod playback;
#[cfg(test)]
mod video_test;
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
        Graphics::Gdi::{
            CreateSolidBrush, GetMonitorInfoW, MonitorFromRect, MONITORINFO,
            MONITOR_DEFAULTTONEAREST,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::Shell::*,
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
    TrayRefresh,
    Captures(gallery::Query),
    Capture {
        action: gallery::Action,
        #[serde(default)]
        id: String,
    },
    /// Only the native picker in the Settings process can emit this.
    CaptureFolder {
        path: Option<PathBuf>,
    },
    Memory {
        op: memory::Edit,
    },
    Answer {
        id: u64,
        action: String,
        #[serde(default)]
        route: String,
    },
    /// Dictation history asks for its list: the newest `limit` entries
    /// that match.
    Dictations {
        #[serde(default)]
        query: String,
        #[serde(default)]
        show: dictations::Show,
        #[serde(default)]
        limit: usize,
    },
    /// Copy, retry, play or delete one entry.
    Dictation {
        id: u64,
        action: String,
    },
    /// Delete recordings or whole entries, all or those past an age.
    DictationPurge {
        what: dictations::What,
        older: dictations::Older,
    },
    Timer {
        id: u64,
        duration: u64,
        body: String,
    },
    Notebook {
        id: u64,
        body: String,
        due: u64,
        alarm: bool,
        remove: bool,
    },
    WritingIcons {
        stems: Vec<String>,
    },
    Ready,
    Update {
        action: String,
    },
    AgentRefresh,
    AgentFocus {
        id: String,
    },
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
    VoiceSaveElevenKey {
        key: WriteOnlySecret,
        model: String,
        voice: String,
    },
    VoiceClearElevenKey,
    VoiceTryPhrase {
        text: String,
        id: u32,
        style: CleanupStyle,
    },
    VoiceCatalog {
        kind: String,
    },
    VoiceSample,
    /// Play one sound of the chosen palette: the listening cue, or the one named.
    SoundSample {
        #[serde(default)]
        cue: String,
    },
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
    /// Fill the display's work area, or return to the size before.
    WindowMaximize,
    /// The pointer went down on an edge of the page: n, s, e, w or a
    /// corner such as se. Windows takes the drag from there.
    WindowResize {
        edge: String,
    },
    /// Start this copy of Sable when the person signs in to Windows.
    StartAtSignIn {
        on: bool,
    },
    /// Windows opens folders with this copy of Sable, or with whoever had
    /// them before.
    OpenFoldersHere {
        on: bool,
    },
    RepairFolders,
    OpenFiles,
    /// Something on the page of Files.
    Files {
        change: file_manager::FilesChange,
    },
    Rendered {
        tab: usize,
    },
    Browser {
        pid: u32,
    },
    Captured {
        tab: usize,
    },
    /// The Widgets page wants pictures of widgets. The window draws them
    /// itself and never asks the shell.
    WidgetPictures {
        ask: Box<widgets::pictures::Ask>,
    },
    Closed,
}

fn connector_catalog() -> &'static Value {
    static CATALOG: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        json!(ConnectorPreset::ALL
            .iter()
            .map(|p| p.info())
            .collect::<Vec<_>>())
    })
}

pub(super) fn phrase_result(
    prefs: &Preferences,
    text: &str,
    id: u32,
    style: CleanupStyle,
) -> Option<Value> {
    if text.chars().count() > 400 {
        return None;
    }
    let result = voice::cleanup::dictation(text, style, &Default::default(), prefs);
    Some(json!({"phrase_result":{"id":id,"text":result}}))
}

pub(super) fn material_samples(prefs: &Preferences) -> Vec<Value> {
    Material::ALL
        .iter()
        .map(|m| {
            let s = prefs.material_spec(*m);
            json!({"id":m,"label":m.label(),"top":s.top,"bottom":s.bottom,"glass":s.glass,
            "light":s.light,"tint":[s.tint.0,s.tint.1],"curve":s.curve,"floor":s.floor,
            "rim":[s.rim.0,s.rim.1],"specular":s.specular,"surface":m.accent_surface()})
        })
        .collect()
}

pub(super) fn patched(old: &Preferences, patch: Value) -> Option<Preferences> {
    let mut v = serde_json::to_value(old).ok()?;
    let mut check_hotkeys = false;
    for (key, value) in patch.as_object()? {
        if matches!(
            key.as_str(),
            "excluded_dirs" | "connectors" | "capture_folder"
        ) || v.get(key).is_none()
            || !preferences::reads_all(key, value)
        {
            return None;
        }
        if key == "hotkeys" {
            check_hotkeys = true;
        }
        v[key] = value.clone();
    }
    let mut p = Preferences::read(&v).ok()?;
    // The four shortcuts alone, as an older caller sends them: they are
    // the favourites from here on.
    if patch.get("hub_shortcuts").is_some() && patch.get("hub_items").is_none() {
        p.hub_items = p.hub_shortcuts.map(HubItem::Action).into()
    }
    if patch.get("visualizer").is_some() {
        p.voice_visual = p.visualizer.older()
    }
    if patch.get("print_pattern").is_some() {
        p.dither_pattern = p.print_pattern.older()
    } else if patch.get("dither_pattern").is_some() {
        p.print_pattern = p.dither_pattern
    }
    if patch.get("ask_acts").is_some() {
        p.desktop_actions = p.ask_acts
    } else if patch.get("desktop_actions").is_some() {
        p.ask_acts = p.desktop_actions
    }
    // The two weather switches and the one older choice say the same
    // thing. Whichever the caller sent decides the other.
    if patch.get("notch_sky").is_some() || patch.get("notch_temp").is_some() {
        p.notch_weather = p.weather_choice()
    } else if patch.get("notch_weather").is_some() {
        p.weather_parts()
    }
    if check_hotkeys {
        p.hotkeys = p.hotkeys.validate().ok()?;
    }
    // Checking a folder also switches to Deep. Only choosing a preset
    // directly should change the depth, and an explicit limit always wins.
    if old.search_scope != p.search_scope && patch.get("search_roots").is_none() {
        if patch.get("max_depth").is_none() {
            p.max_depth = p.search_scope.default_depth();
        }
        if p.search_scope == SearchScopePreset::Deep && p.search_roots.is_empty() {
            p.search_roots = files::roots(old);
        }
    }
    // A folder on a drive that is left alone cannot be added. One that was
    // there before the drive was waits for it, and the page does not show it.
    let old_roots = &old.search_roots;
    let mut new = p.search_roots.iter();
    if new.any(|path| !files::allowed(path) && !old_roots.contains(path)) {
        return None;
    }
    if patch.get("search_roots").is_some() {
        let waits = old_roots.iter().filter(|r| !files::allowed(r));
        let waits: Vec<_> = waits
            .filter(|r| !p.search_roots.contains(r))
            .cloned()
            .collect();
        p.search_roots.extend(waits)
    }
    if loopback(&p.local_stt_url).is_none()
        || loopback(&p.local_llm_url).is_none()
        || [&p.local_llm_model, &p.local_stt_model]
            .iter()
            .any(|m| m.is_empty() || m.len() > 96 || !m.bytes().all(|b| b.is_ascii_graphic()))
    {
        return None;
    }
    Some(p.normalize())
}
impl Message {
    /// A request from the page that the Settings window passes to the shell
    /// as it came. The window answers the rest itself, or checks them first.
    fn forwards(&self) -> bool {
        use Message::*;
        matches!(
            self,
            Memory { .. }
                | Answer { .. }
                | TrayRefresh
                | Captures(_)
                | Capture { .. }
                | Dictations { .. }
                | Dictation { .. }
                | DictationPurge { .. }
                | Notebook { .. }
                | Timer { .. }
                | WritingIcons { .. }
                | Update { .. }
                | Patch { .. }
                | VoiceTryPhrase { .. }
                | VoiceSample
                | SoundSample { .. }
                | StartAtSignIn { .. }
                | OpenFoldersHere { .. }
                | RepairFolders
                | OpenFiles
                | Files { .. }
                | PreviewNotchState { .. }
                | Hardware { .. }
                | Page { .. }
                | OpenPage { .. }
                | ReorderPin { .. }
                | UnpinApp { .. }
                | SyncTaskbar
                | AddItem { .. }
                | ImportScreenCut
                | ImportVellum
        )
    }
}
/// The sound and voice samples in Voice & Assistant were once left out of
/// what the window passes on, so their buttons did nothing.
#[test]
fn the_window_passes_sample_requests_to_the_shell() {
    for page in [
        r#"{"cmd":"voice_sample"}"#,
        r#"{"cmd":"sound_sample"}"#,
        r#"{"cmd":"sound_sample","cue":"timer"}"#,
        r#"{"cmd":"patch","patch":{}}"#,
    ] {
        assert!(
            serde_json::from_str::<Message>(page).unwrap().forwards(),
            "{page}"
        )
    }
    // The window's own controls and secrets stay with the window.
    for own in [r#"{"cmd":"window_close"}"#, r#"{"cmd":"voice_clear_key"}"#] {
        assert!(!serde_json::from_str::<Message>(own).unwrap().forwards())
    }
}

#[derive(Default)]
struct CredentialsCache {
    voice_status: voice::secrets::KeyStatus,
    has_eleven_key: bool,
    has_token: std::collections::BTreeMap<String, bool>,
}

type ImportCounts = (
    artifacts::import::SourceProbe,
    artifacts::import::SourceProbe,
);

/// Cached OS/disk/SQLite/CredMan state for an open Settings window, invalidated
/// on page switches, explicit actions, and external mutations so rapid slider
/// drags never stall the UI thread with blocking I/O.
#[derive(Default)]
struct SettingsCache {
    credentials: Option<CredentialsCache>,
    library: Option<Vec<voice::local::Entry>>,
    start_at_sign_in: Option<bool>,
    /// The program Windows opens folders with, unless that is Explorer.
    file_manager: Option<Option<folders::FileManager>>,
    /// Who opens folders, and whether Sable may.
    folder_opening: Option<Value>,
    imports: Option<ImportCounts>,
    recount: bool,
    counting: Option<live::Worker<ImportCounts>>,
    search_env: Option<(Vec<PathBuf>, Vec<PathBuf>, bool)>,
    writing: Option<(
        std::collections::BTreeMap<String, String>,
        std::collections::BTreeMap<String, CleanupStyle>,
    )>,
}

impl SettingsCache {
    fn clear(&mut self) {
        *self = Self::default();
    }
}

struct Session {
    child: Child,
    outbox: mpsc::Sender<Vec<u8>>,
    inbox: mpsc::Receiver<Message>,
}
#[derive(Default)]
pub struct Settings {
    session: Option<Session>,
    gallery: Option<gallery::Worker>,
    // A folder chosen in the native picker must survive switching Settings tabs.
    capture_destination: Option<live::Worker<(Option<String>, Value)>>,
    // Installed voices can change while Sable stays open. Start each window
    // with a fresh list, and share that list across its preference changes.
    voices: std::sync::Arc<std::sync::OnceLock<Vec<String>>>,
    pub dirty: bool,
    pub ready: bool,
    pub browser: u32,
    pub captures: Vec<usize>,
    pub writing_icons: Vec<(String, String)>,
    pub closed: bool,
    preview: bool,
    /// The page on screen.
    pub tab: usize,
    pub reader_generation: u64,
    pub turns: Vec<answers::Turn>,
    /// The page asked for its pictures again.
    pub assets: bool,
    /// Initial state and assets were proactively pushed while WebView2 started.
    prepushed: bool,
    /// The page a new window opens on, with what it is to show there. It
    /// goes with the first state, so no other page is built before it.
    goto: Option<(usize, Option<u64>)>,
    /// Short non-secret status message after a Settings > Voice key action.
    pub voice_notice: Option<(bool, String)>,
    /// Short non-secret status message after a read-only standalone history import.
    pub import_notice: Option<(bool, String)>,
    cache: SettingsCache,
}
impl Settings {
    pub fn visible(&self) -> bool {
        self.session.is_some()
    }
    pub fn invalidate_imports(&mut self) {
        self.cache.imports = None;
        self.cache.counting = None;
    }
    /// A scan can finish after leaving Voice. Keep its result for this
    /// window, but don't repaint another page to deliver it.
    fn finish_import_counts(&mut self) {
        if self
            .cache
            .counting
            .as_ref()
            .is_some_and(live::Worker::is_finished)
        {
            let counts = self
                .cache
                .counting
                .take()
                .and_then(live::Worker::join)
                .unwrap_or_default();
            self.dirty |= self.tab == VOICE_PAGE && self.cache.imports.as_ref() != Some(&counts);
            self.cache.imports = Some(counts);
        }
    }
    /// Other drives may be searched than before.
    pub fn search_elsewhere(&mut self) {
        self.cache.search_env = None;
        self.dirty = true
    }
    pub fn invalidate_writing(&mut self) {
        self.cache.writing = None;
    }
    fn invalidate_all(&mut self) {
        self.cache.clear();
    }
    pub fn start(&mut self, proof: Option<&Path>) -> AnyResult<()> {
        self.open(proof, platform_win::preferences::SETTINGS_SIZE)
    }
    /// Open the window at `size`, the one it was last left at.
    pub fn open(&mut self, proof: Option<&Path>, size: [u16; 2]) -> AnyResult<()> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg("--settings-host")
            .env("WEBVIEW2_DEFAULT_BACKGROUND_COLOR", "FF060607")
            .env(WINDOW_SIZE, format!("{}x{}", size[0], size[1]))
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(out) = proof {
            command.arg(out);
        }
        let mut child = command.spawn()?;
        let voices = std::sync::Arc::new(std::sync::OnceLock::new());
        let pending = voices.clone();
        std::thread::spawn(move || {
            pending.get_or_init(voice::tts::windows_voices);
        });
        let id = unsafe { GetCurrentThreadId() };
        let mut pipe_in = child.stdin.take().unwrap();
        let (outbox, out_rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for buf in out_rx {
                if let Err(e) = pipe_in.write_all(&buf) {
                    eprintln!("Settings pipe: {e}");
                    break;
                }
            }
        });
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
            voices,
            session: Some(Session {
                child,
                outbox,
                inbox,
            }),
            ..Default::default()
        };
        Ok(())
    }
    pub fn send(&mut self, msg: Value) {
        if let Some(outbox) = self.session.as_ref().map(|s| &s.outbox) {
            let mut buf = Vec::with_capacity(4096);
            if serde_json::to_writer(&mut buf, &msg).is_ok() {
                buf.push(b'\n');
                let _ = outbox.send(buf);
            }
        }
    }
}
/// Use the executable identity shared by dictation, the style picker and icon
/// lookup. AppsFolder supplies an AUMID but no exe for packaged apps.
fn writing_stem(app: &discovery::Application) -> Option<String> {
    let exe = std::path::Path::new(&app.executable);
    let stem = if exe
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        exe.file_stem()?.to_str()?.to_lowercase()
    } else if app.source == "MSIX" {
        let family = app.aumid.split_once('_')?.0.to_ascii_lowercase();
        match family.as_str() {
            "openai.codex" if app.name.eq_ignore_ascii_case("ChatGPT") => "chatgpt",
            "openai.codex" => "codex",
            "openai.chatgpt" => "chatgpt",
            "claude" | "anthropic.claude" => "claude",
            "microsoft.windowsterminal" | "microsoft.windowsterminalpreview" => "windowsterminal",
            _ => return None,
        }
        .to_owned()
    } else {
        return None;
    };
    (stem != "sable" && !stem.is_empty() && stem.len() <= 96).then_some(stem)
}
fn writing_apps<'a>(
    apps: &'a [discovery::Application],
    tools: &'a [platform_win::agents::launch::Tool],
) -> std::collections::BTreeMap<String, &'a str> {
    let mut names: std::collections::BTreeMap<_, _> = apps
        .iter()
        .filter_map(|app| Some((writing_stem(app)?, app.name.as_str())))
        .collect();
    for tool in tools {
        for path in tool.desktop.iter().chain(&tool.cli) {
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let key = stem.to_lowercase();
            if Preferences::suggested_style(&key)
                == Some(platform_win::preferences::CleanupStyle::Code)
            {
                names.entry(key).or_insert(match tool.name.as_str() {
                    "Claude" => "Claude Code",
                    "T3Code" => "T3 Code",
                    "WindowsTerminal" => "Windows Terminal",
                    _ => &tool.name,
                });
            }
        }
    }
    names
}
#[test]
fn packaged_apps_and_agent_tools_share_writing_identities() {
    let apps = [
        discovery::Application {
            name: "ChatGPT".into(),
            source: "MSIX",
            aumid: "openai.codex_2p2nqsd0c76g0!app".into(),
            ..Default::default()
        },
        discovery::Application {
            name: "Claude".into(),
            source: "MSIX",
            aumid: "claude_pzs8sxrjxfjjc!claude".into(),
            ..Default::default()
        },
        discovery::Application {
            name: "T3 Code (Nightly)".into(),
            executable: "C:/T3/T3 Code (Nightly).exe".into(),
            ..Default::default()
        },
    ];
    let tools = [platform_win::agents::launch::Tool {
        name: "Codex".into(),
        cli: Some("C:/apps/codex.exe".into()),
        config: None,
        desktop: None,
    }];
    let found = writing_apps(&apps, &tools);
    assert_eq!(found.len(), 4);
    for key in ["claude", "chatgpt", "t3 code (nightly)", "codex"] {
        assert!(found.contains_key(key));
        assert_eq!(
            Preferences::default().writing_style(key),
            platform_win::preferences::CleanupStyle::Code
        )
    }
}
#[test]
#[ignore = "Reads the installed application inventory on a Windows desktop"]
fn installed_agent_styles() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
    let apps = discovery::discover();
    let tools = platform_win::agents::launch::Inventory::detect();
    let found = writing_apps(&apps.apps, &tools.tools);
    let prefs = Preferences::default();
    for process in [
        "t3 code (nightly)",
        "t3 code",
        "claude",
        "chatgpt",
        "codex",
        "opencode",
        "cursor",
        "kiro",
        "orca",
        "windowsterminal",
    ] {
        if let Some(name) = found.get(process) {
            let style = prefs.writing_style(&format!("{process}.exe"));
            println!("{process}.exe ({name}) -> {style:?}");
            assert_eq!(style, platform_win::preferences::CleanupStyle::Code);
        }
    }
    unsafe { CoUninitialize() };
}
#[test]
fn reset_motion_preserves_pins_theme_and_notch_timing() {
    let p=Preferences::restore(br#"{"hover_ms":420,"edge_ms":470,"edge_hide_ms":380,"dock_shape":"Pill","hover_curve":"Linear","dock_tracking_ms":200}"#);
    assert_eq!(
        (p.dock_reveal_ms, p.dock_hide_ms, p.dock_tracking_ms),
        (470, 380, 100)
    );
    let patch = Preferences::dock_motion_defaults();
    let defaults = serde_json::to_value(Preferences::default()).unwrap();
    let previous = serde_json::to_value(&p).unwrap();
    let changed = serde_json::to_value(patched(&p, patch.clone()).unwrap()).unwrap();
    for (k, v) in previous.as_object().unwrap() {
        if patch.get(k).is_none() {
            assert_eq!(&changed[k], v, "{k}");
        }
    }
    for k in patch.as_object().unwrap().keys() {
        assert_eq!(changed[k], defaults[k], "{k}")
    }
    assert_eq!(changed["dock_shape"], "Pill");
    assert_eq!(changed["edge_ms"], 470);
    assert_eq!(changed["edge_hide_ms"], 380);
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
        self.show_settings_item(tab, None)
    }
    pub fn show_settings_item(&mut self, tab: Option<usize>, item: Option<u64>) -> Result<()> {
        if self.visible {
            self.close(false, false)?;
        }
        self.dismiss_popup();
        let opening = !self.ui.visible();
        if opening {
            if let Err(e) = self.ui.open(None, self.bar.prefs.settings_size) {
                eprintln!("Opening Settings: {e}");
                return Ok(());
            }
        }
        // Run inventory and status probes while the newly spawned WebView2
        // child starts up in parallel instead of delaying its launch.
        self.automatic_updates();
        self.agents.inventory = platform_win::agents::launch::Inventory::detect();
        if self.bar.writable {
            self.agents.enabled = platform_win::agents::hooks::installed();
        }
        self.ui.invalidate_all();
        self.ui.dirty = true;
        self.read_settings();
        if opening {
            return self.fill_settings(tab, item);
        }
        self.ui.send(json!({"focus":true}));
        if let Some(tab) = tab {
            self.ui.send(json!({"tab":tab,"item":item}))
        }
        Ok(())
    }
    /// What a new window starts from, with the page it was opened for.
    fn fill_settings(&mut self, tab: Option<usize>, item: Option<u64>) -> Result<()> {
        self.ui.tab = tab.unwrap_or(0);
        self.ui.goto = tab.map(|tab| (tab, item));
        self.assets_sent.clear();
        self.ui.assets = true;
        self.read_hardware();
        self.paint_settings()?;
        self.ui.prepushed = true;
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
                // The room widgets stand in, in the display's own units, and
                // where it begins there.
                let (wide, high) = widgets::desk::room(screen.work, screen.scale);
                let from = |work: i32, edge: i32| (work - edge) as f32 / screen.scale;
                json!({"name":screen.name,"key":screen.key,"primary":screen.primary,
                    "room":[wide,high],"at":[from(screen.work.left, r.left),from(screen.work.top, r.top)],
                    "size":[from(r.right, r.left),from(r.bottom, r.top)],
                    "active":s == self.active,
                    "x":(r.left - left) as f32 / w,"y":(r.top - top) as f32 / h,
                    "w":(r.right - r.left) as f32 / w,"h":(r.bottom - r.top) as f32 / h,
                    "aspect":w / h,
                    "dock":screen.dock_wanted,"notch":screen.notch_wanted,"search":s == search,
                    "fullscreen":screen.fullscreen})
            })
            .collect()
    }
    /// Who opens folders has changed, or is just about to.
    pub fn folders_shown_again(&mut self) {
        self.ui.cache.file_manager = None;
        self.ui.cache.folder_opening = None;
        self.ui.dirty = true
    }
    fn refresh_settings_cache(&mut self) {
        let b = &self.bar;
        if self.ui.cache.credentials.is_none() {
            let voice_status = voice::secrets::status();
            let has_eleven_key = b.writable && voice::secrets::has_eleven_key();
            let has_token = b
                .prefs
                .connectors
                .iter()
                .map(|c| {
                    (
                        c.id.clone(),
                        b.writable && voice::secrets::has_connector_token(&c.id, &c.url),
                    )
                })
                .collect();
            self.ui.cache.credentials = Some(CredentialsCache {
                voice_status,
                has_eleven_key,
                has_token,
            });
        }
        if self.ui.cache.library.is_none() {
            self.ui.cache.library = Some(if b.writable {
                voice::local::library()
            } else {
                Vec::new()
            });
        }
        if self.ui.cache.start_at_sign_in.is_none() {
            self.ui.cache.start_at_sign_in = Some(b.writable && installed::starts_at_sign_in());
        }
        if self.ui.cache.file_manager.is_none() {
            let asked = b.writable.then(folders::FileManager::current).flatten();
            self.ui.cache.file_manager = Some(asked);
        }
        self.sync_file_page(self.ui.tab == FILES_PAGE);
        if self.ui.tab == FILES_PAGE && self.ui.cache.folder_opening.is_none() {
            self.ui.cache.folder_opening = Some(self.folder_opening());
        }
        let b = &self.bar;
        if b.writable
            && self.ui.tab == VOICE_PAGE
            && (self.ui.cache.imports.is_none() || self.ui.cache.recount)
            && self.ui.cache.counting.is_none()
        {
            let probe = artifacts::import::probe_defaults(b.shelf.store.as_ref());
            self.ui.cache.counting = live::Worker::start(native::WEB_MESSAGE, probe).ok();
            self.ui.cache.recount = false;
        }
        if self.ui.cache.search_env.is_none() {
            self.ui.cache.search_env = Some((files::drives(), files::folders(), files::running()));
        }
        if self.ui.cache.writing.is_none() {
            let apps = writing_apps(&b.inventory.apps, &self.agents.inventory.tools);
            let suggestions = apps
                .keys()
                .filter_map(|stem| Some((stem.clone(), Preferences::suggested_style(stem)?)))
                .collect();
            let owned_apps = apps.into_iter().map(|(k, v)| (k, v.to_owned())).collect();
            self.ui.cache.writing = Some((owned_apps, suggestions));
        }
    }
    pub fn paint_settings(&mut self) -> Result<()> {
        self.ui.dirty = false;
        if self.ui.assets {
            self.send_assets();
        }
        self.refresh_settings_cache();
        let mut message = self.settings_state();
        if let Some((tab, item)) = self.ui.goto.take() {
            message["tab"] = json!(tab);
            message["item"] = json!(item)
        }
        self.ui.send(message);
        Ok(())
    }
    /// Everything the Settings page shows, as one message.
    pub fn settings_state(&self) -> Value {
        let b = &self.bar;
        let cache = &self.ui.cache;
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
        // Only executable stems and display names, never paths or window titles.
        let (writing_apps_json, suggestions_json) = match &cache.writing {
            Some((apps, suggestions)) => (json!(apps), json!(suggestions)),
            None => {
                let apps = writing_apps(&b.inventory.apps, &self.agents.inventory.tools);
                let suggestions: std::collections::BTreeMap<_, _> = apps
                    .keys()
                    .filter_map(|stem| Some((stem, Preferences::suggested_style(stem)?)))
                    .collect();
                (json!(apps), json!(suggestions))
            }
        };
        let pinned = |id: &str| b.pins.position(id).is_some();
        let shortcuts: Vec<_> = shortcuts::ALL
            .iter()
            .map(|s| json!({"id":s.id,"name":s.name,"present":pinned(s.id)}))
            .collect();
        let widgets: Vec<_> = menu::WIDGETS
            .iter()
            .map(|w| json!({"id":w.0,"name":w.1,"present":pinned(w.0)}))
            .collect();
        let materials = material_samples(&b.prefs);
        let (voice_status, has_eleven_key, has_token_json) = match &cache.credentials {
            Some(c) => (c.voice_status, c.has_eleven_key, json!(c.has_token)),
            None => {
                let st = voice::secrets::status();
                let eleven = b.writable && voice::secrets::has_eleven_key();
                let tokens: std::collections::BTreeMap<_, _> = b
                    .prefs
                    .connectors
                    .iter()
                    .map(|c| {
                        (
                            &c.id,
                            b.writable && voice::secrets::has_connector_token(&c.id, &c.url),
                        )
                    })
                    .collect();
                (st, eleven, json!(tokens))
            }
        };
        let library_json = match &cache.library {
            Some(lib) => json!(lib),
            None => {
                if b.writable {
                    json!(voice::local::library())
                } else {
                    json!(Vec::<voice::local::Entry>::new())
                }
            }
        };
        let start_at_sign_in = cache
            .start_at_sign_in
            .unwrap_or_else(|| b.writable && installed::starts_at_sign_in());
        let (fixed_drives, folders, everything_running) = match &cache.search_env {
            Some((d, f, r)) => (json!(d), json!(f), *r),
            None => (
                json!(files::drives()),
                json!(files::folders()),
                files::running(),
            ),
        };
        let (system_reduced, system_opaque) = (
            b.writable && reduced_motion(),
            b.writable && settings::reduced_transparency(),
        );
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
        let (sc_probe, vellum_probe) = cache
            .imports
            .as_ref()
            .filter(|_| b.writable && self.ui.tab == VOICE_PAGE)
            .cloned()
            .unwrap_or_default();
        let show_activity = b.prefs.agent_activity;
        let sessions=self.agents.rows.iter().map(|s|json!({
            "id":s.id,"harness":s.harness,"state":s.main_signal(),"project":s.project_name(),"host":s.host_name(),
            "title":s.title,"provider":s.provider,"model":s.model,"observed":s.observed(),
            "worktree":s.worktree,"parent":s.parent_title,"activity":if show_activity && s.main_signal() == Some(AgentStatus::Working) { s.activity.as_str() } else { "" },
            "children":s.children.iter().map(|c|json!({"id":c.id,"title":c.title,"model":c.model,"state":c.state,"activity":if show_activity { c.activity.as_str() } else { "" }})).collect::<Vec<_>>()
        })).collect::<Vec<_>>();
        let mut state = json!({"state":{
            "notebook":self.notebook.entries,
            "preferences":b.prefs,"controls":controls,"network":b.network,
            "dock_motion_defaults":Preferences::dock_motion_defaults(),
            "update":self.updates.state(),
            "start_at_sign_in":start_at_sign_in,
            "file_manager":cache.file_manager.iter().flatten().next().map(|m| json!({"name":m.name,"follows":m.follows && !m.own})),
            "folder_opening":cache.folder_opening,
            "materials":materials,"ramp":b.prefs.accent.ramp(),
            "hardware":self.hardware_json(),
            "voice":{
                "writing_apps":writing_apps_json,
                "suggestions":suggestions_json,
                "library":library_json,
                "word_groups":platform_win::preferences::WORD_GROUPS,
                "has_key":voice_status.has_key,
                "has_eleven_key":has_eleven_key,
                "windows_voices":self.ui.voices.get_or_init(voice::tts::windows_voices),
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
                "available":!self.glass_failed,
                "tunable":self.glass.as_ref().is_none_or(glass::Glass::tunable)},
            "fixed_drives":fixed_drives,
            "folders":folders,"roots":files::roots(&b.prefs),
            "custom":b.prefs.search_roots.iter().filter(|r| files::allowed(r)).collect::<Vec<_>>(),
            "everything_running":everything_running,"hotkey":search_hotkey,
            "hotkey_status":hotkey_status,"writable":b.writable,"dock_pins":pins,
            "dock_shortcuts":shortcuts,"dock_widgets":widgets,"max_pins":storage::MAX_PINS,
            "displays":self.displays_json(),
            "weather":self.weather.reading.as_ref().map(|r|json!({"sky":r.sky,"c":r.c,"city":r.city,
                "metrics":r.details(&b.prefs).into_iter().skip(1).collect::<Vec<_>>()})),
            "catalog":connector_catalog(),
            "has_token":has_token_json,
            "agents":{"tools":self.agents.inventory.tools,"notice":self.agents.notice,"draft":self.agents.draft,
                "installed":self.agents.enabled,"watching":self.agents.watch.is_some(),
                "t3_status":self.agents.t3_status,"outdated":self.agents.outdated,
                "sessions":sessions},
            "player":{"title":self.media.player.title,"artist":self.media.player.artist,"playing":self.playing()},
            "system_reduced":system_reduced,"system_opaque":system_opaque,"clock":self.clock
        }});
        state["state"]["deeds"] = json!(self.deeds.records);
        state["state"]["activity"] = self.activity.snapshot();
        state["state"]["files"] = self.file_page();
        state["state"]["capture_files"] = self.uses_files().into();
        state["state"]["tray_names"] = json!(self.tray_names());
        state["state"]["tray_revision"] = self.area.revision.into();
        state["state"]["tray_unavailable"] = self.area.unavailable.into();
        state["state"]["switcher_available"] =
            (self.chord_hook.is_some() && !self.switcher_failed).into();
        state["state"]["capture_portable"] =
            (b.writable && platform_win::storage::portable()).into();
        state["state"]["left_alone"] = json!(platform_win::apart::now());
        state["state"]["search_depths"] = json!({
            "Quick":SearchScopePreset::Quick.default_depth(),
            "Standard":SearchScopePreset::Standard.default_depth(),
            "Deep":SearchScopePreset::Deep.default_depth()
        });
        state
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
        let Some(p) = patched(old, patch) else {
            return Ok(());
        };
        self.change_preferences(p)
    }
    /// Go by these preferences from now on, and save them.
    pub(crate) fn change_preferences(&mut self, p: Preferences) -> Result<()> {
        self.ui.dirty = true;
        let old = &self.bar.prefs;
        if old.search_scope != p.search_scope
            || old.search_roots != p.search_roots
            || old.max_depth != p.max_depth
            || old.excluded_dirs != p.excluded_dirs
            || old.everything != p.everything
        {
            self.bar.files = Some(live::FileWorker::new(p.clone()));
            self.ui.cache.search_env = None;
        }
        // A material, a glass slider or the accent only repaints. The
        // windows stay where they are, so dragging a slider is smooth.
        // Which display carries what is a new layout.
        let layout = old.screen_edge != p.screen_edge
            || old.notch_scale != p.notch_scale
            || old.reduced_motion != p.reduced_motion
            || old.follow_windows_motion != p.follow_windows_motion
            || old.dock_screens != p.dock_screens
            || old.notch_screens != p.notch_screens
            || old.search_screen != p.search_screen;
        let cover = old.hide_on_fullscreen != p.hide_on_fullscreen
            || old.dock_visibility != p.dock_visibility;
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
            || old.excluded_dirs != p.excluded_dirs
            || old.everything != p.everything;
        let suite_changed = old.dock_suite != p.dock_suite;
        let monitor_changed = old.monitor_agents != p.monitor_agents
            || old.monitor_t3 != p.monitor_t3
            || old.agent_activity != p.agent_activity
            || old.agent_approvals != p.agent_approvals;
        let open_changed = old.show_open_apps != p.show_open_apps;
        let hotkeys_changed = old.hotkeys != p.hotkeys;
        let switching_changed = old.switcher_enabled != p.switcher_enabled;
        let tray_changed =
            old.tray_favorites != p.tray_favorites || old.tray_hidden != p.tray_hidden;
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
        let enable_updates = !old.check_updates && p.check_updates;
        let style_changed = old.voice_cleanup_style != p.voice_cleanup_style
            || old.app_writing_styles != p.app_writing_styles
            || old.default_style_apps != p.default_style_apps
            || old.automatic_styles != p.automatic_styles
            || old.concise_coding != p.concise_coding
            || old.dictionary != p.dictionary
            || old.snippets != p.snippets
            || old.built_in_words != p.built_in_words;
        let safety_changed = old.connector_write_safety != p.connector_write_safety;
        let window_changed = old.dictation_audio_keep != p.dictation_audio_keep;
        let taskbar_changed = old.hide_windows_taskbar != p.hide_windows_taskbar;
        let handover_changed = old.replace_explorer != p.replace_explorer;
        let reference_changed = self.voice_engine.has_reference()
            && (old.voice_mode != p.voice_mode
                || old.voice_vision_model != p.voice_vision_model
                || old.local_llm_url != p.local_llm_url
                || old.local_llm_model != p.local_llm_model);
        self.bar.prefs = p;
        if enable_updates {
            self.automatic_updates();
        }
        if window_changed {
            // A shorter time to keep recordings applies from now.
            self.expire_dictations()
        }
        if reference_changed
            || privacy && self.voice_engine.mode() == Some(voice::pipeline::Mode::Edit)
        {
            self.cancel_voice();
        }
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
        } else if style_changed
            && self.voice_engine.is_recording()
            && self.voice_engine.mode() == Some(voice::pipeline::Mode::Dictate)
        {
            self.restyle_dictation();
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
        if taskbar_changed {
            self.sync_windows_taskbar()
        }
        if handover_changed {
            self.sync_handover()
        }
        if tray_changed {
            self.sync_tray_icons()
        }
        // A held switch must never retain an old privacy or display choice.
        self.cancel_switch();
        if switching_changed {
            self.switcher_failed = false;
        }
        if hotkeys_changed && self.bar.writable {
            self.rebind_hotkeys();
        } else if switching_changed {
            self.sync_chord_hook();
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
        self.finish_capture_actions();
        self.ui.finish_import_counts();
        while let Some(session) = self.ui.session.as_mut() {
            let msg = match session.inbox.try_recv() {
                Ok(msg) => msg,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.ui.gallery = None;
                    self.ui.turns.clear();
                    self.ui.reader_generation = self.ui.reader_generation.wrapping_add(1);
                    self.ui.tab = 0;
                    self.ui.prepushed = false;
                    self.ui.invalidate_all();
                    self.sync_file_page(false);
                    self.close_dictations();
                    self.memory.forget_draft();
                    let mut s = self.ui.session.take().unwrap();
                    drop(s.outbox);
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
                Memory { op } => self.memory_action(op),
                Answer { id, action, route } => {
                    let message = self.answer_action(id, &action, &route);
                    self.ui.send(json!({"reader":{"message":message}}))
                }
                Captures(query) => self.gallery_request(gallery::Job::List(query)),
                TrayRefresh => self.request_tray_names(),
                Capture {
                    action: gallery::Action::Reset,
                    ..
                } => self.choose_capture_folder(Some(PathBuf::new())),
                CaptureFolder { path } => self.choose_capture_folder(path),
                Capture { action, id } => self.gallery_request(gallery::Job::Item { action, id }),
                Dictations { query, show, limit } => self.list_dictations(query, show, limit),
                Dictation { id, action } => self.dictation_action(id, &action),
                DictationPurge { what, older } => self.purge_dictations(what, older),
                WritingIcons { stems } => {
                    self.ui.writing_icons.clear();
                    for stem in stems.into_iter().take(512) {
                        if let Some(app) = self
                            .bar
                            .inventory
                            .apps
                            .iter()
                            .find(|app| writing_stem(app).as_deref() == Some(&stem))
                        {
                            if let Some(cache) = &mut self.bar.icons {
                                cache.request(app, false);
                            }
                            self.ui.writing_icons.push((stem, app.id.clone()));
                        }
                    }
                    self.ui.assets = true;
                    self.send_assets();
                }
                Timer { id, duration, body } => {
                    let ok = self.bar.writable
                        && match (id, duration) {
                            (0, ms) => self.notebook.start_timer(body, ms),
                            (id, 0) => self.notebook.stop_timer(id),
                            _ => false,
                        };
                    self.ui.send(json!({"notebook_saved":ok}));
                    self.ui.dirty = true;
                }
                Notebook {
                    id,
                    body,
                    due,
                    alarm,
                    remove,
                } => {
                    let ok = self.bar.writable && self.notebook.edit(id, body, due, alarm, remove);
                    self.ui.send(json!({"notebook_saved":ok}));
                    self.ui.dirty = true;
                }
                Update { action } => self.update_action(&action),
                Browser { pid } => self.ui.browser = pid,
                Hydrate => {
                    if std::mem::take(&mut self.ui.prepushed) {
                        if self.ui.dirty || self.ui.assets {
                            self.paint_settings()?;
                        }
                    } else {
                        self.assets_sent.clear();
                        self.ui.assets = true;
                        self.ui.invalidate_all();
                        self.read_hardware();
                        self.paint_settings()?;
                    }
                }
                VoiceTryPhrase { text, id, style } => {
                    if let Some(message) = phrase_result(&self.bar.prefs, &text, id, style) {
                        self.ui.send(message);
                    }
                }
                AgentFocus { id } => {
                    if self.bar.writable && self.ui.tab == AGENTS_PAGE {
                        if let Some(index) = self.agents.rows.iter().position(|s| s.id == id) {
                            self.agent_action(index, None);
                        }
                    }
                }
                AgentRefresh => {
                    self.agents.inventory = platform_win::agents::launch::Inventory::detect();
                    self.agents.enabled = platform_win::agents::hooks::verified();
                    self.agents.notice = if self.agents.enabled
                        != platform_win::agents::hooks::installed()
                    {
                        Some((false,"Some hooks changed outside Sable. Enable them again to repair missing entries.".into()))
                    } else {
                        None
                    };
                    self.monitor_agents();
                    self.ui.invalidate_writing();
                    self.ui.dirty = true;
                }
                ConnectorChanged { .. } | ConnectorRemove { .. } | ConnectorPolicy { .. }
                    if self.bar.writable =>
                {
                    self.ui.cache.credentials = None;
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
                    self.ui.cache.credentials = None;
                    self.ui.cache.library = None;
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
                        self.ui.invalidate_imports();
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
                        self.ui.invalidate_imports();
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
                    // The page a window opens on was read for it just now.
                    let turned = std::mem::replace(&mut self.ui.tab, tab) != tab;
                    self.ui.turns.clear();
                    match tab {
                        _ if !turned => {}
                        3 => self.ui.cache.search_env = None,
                        VOICE_PAGE => {
                            // Keep the previous figures visible while a
                            // single scan refreshes them in the background.
                            self.ui.cache.recount = self.ui.cache.counting.is_none();
                            self.ui.cache.credentials = None;
                            self.ui.cache.library = None;
                        }
                        8 => self.ui.cache.credentials = None,
                        9 => self.ui.cache.start_at_sign_in = None,
                        FILES_PAGE => {
                            self.ui.cache.file_manager = None;
                            self.ui.cache.folder_opening = None
                        }
                        _ => {}
                    }
                    if tab != FILES_PAGE {
                        self.sync_file_page(false)
                    }
                    if tab != CAPTURES_PAGE {
                        self.ui.gallery = None;
                    }
                    self.request_answers();
                    // Dictation history asks for its own list when it opens.
                    if tab != dictations::PAGE {
                        self.close_dictations()
                    }
                    if tab != AGENTS_PAGE {
                        self.agents.draft = None
                    }
                    if turned && tab == cockpit::HARDWARE_PAGE {
                        self.read_hardware()
                    } else if turned && matches!(tab, 3 | VOICE_PAGE | 8 | 9 | FILES_PAGE) {
                        self.ui.dirty = true;
                    }
                }
                OpenPage { page } => self.open_windows_page(&page),
                Ready => self.ui.ready = true,
                Captured { tab } => self.ui.captures.push(tab),
                Closed => self.ui.closed = true,
                VoiceSample if self.bar.writable && !self.voice_engine.is_active() => self
                    .speak_text(
                        "Hi, I'm Sable. Here's how I'll sound when I read your answers.".into(),
                    ),
                SoundSample { cue } => {
                    use voice::tts::Cue;
                    // A sample plays whether or not its event is switched on.
                    let cue = match cue.as_str() {
                        "success" => Cue::Success,
                        "capture" => Cue::Capture,
                        "alert" => Cue::Alert,
                        "agent_done" => Cue::AgentDone,
                        "agent_failed" => Cue::AgentFailed,
                        "answer" => Cue::AnswerReady,
                        "report" => Cue::ReportReady,
                        "timer" => Cue::TimerDone,
                        "done" => Cue::Done,
                        "asks" => Cue::Asks,
                        "not_done" => Cue::NotDone,
                        _ => Cue::Listen,
                    };
                    if self.bar.writable {
                        let p = &self.bar.prefs;
                        voice::tts::cue(cue, p.sound_volume, p.cue_palette)
                    }
                }
                Patch { patch } => self.patch_settings(patch)?,
                StartAtSignIn { on } => {
                    if self.bar.writable {
                        if let Err(e) = installed::start_at_sign_in(on) {
                            eprintln!("Start at sign-in: {e}")
                        }
                        // The switch shows what Windows now holds.
                        self.ui.cache.start_at_sign_in = None;
                        self.ui.dirty = true
                    }
                }
                OpenFoldersHere { on } => self.open_folders_here(on),
                RepairFolders => self.repair_folders(),
                OpenFiles => self.open_sable_files(),
                Files { change } => self.change_files(change),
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
    pick_directory(owner).filter(|path| files::local(path))
}
fn pick_directory(owner: HWND) -> Option<PathBuf> {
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
        Some(PathBuf::from(value.ok()?))
    }
}

const HOST_WAKE: u32 = WM_APP + 20;
const RESTORE_WEB_FOCUS: u32 = WM_APP + 22;
/// The Dock's page, by its place in the rail.
pub const DOCK_PAGE: usize = 1;
/// The Voice & Assistant page, by its place in the rail.
pub const VOICE_PAGE: usize = 4;
/// What the shell may send the page once it is on screen. Anything else
/// from the shell is dropped here, outside a proof.
const TO_PAGE: [&str; 14] = [
    "memory",
    "reader",
    "dictations",
    "notebook_saved",
    "update",
    "phrase_result",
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
/// The Side Notch's own page.
pub const SIDE_PAGE: usize = 14;
pub const WIDGETS_PAGE: usize = 15;
/// What Ask may do, and what it did.
pub const ASK_PAGE: usize = 16;
/// Sable's own file manager, and who opens folders.
pub const FILES_PAGE: usize = 17;
pub const CAPTURES_PAGE: usize = 18;
/// Settings pages in stable capture order.
pub const PAGES: [&str; 19] = [
    "appearance",
    "dock",
    "notch",
    "search",
    "voice",
    "hardware",
    "visibility",
    "agents",
    "connectors",
    "general",
    "notes",
    "answers",
    "memory",
    "dictations",
    "side",
    "widgets",
    "ask",
    "files",
    "captures",
];
/// The variable the shell names the window's size in: `1040x820`.
const WINDOW_SIZE: &str = "SABLE_SETTINGS_SIZE";
thread_local! {
    /// The page's controller. Windows runs its own loop while an edge is
    /// dragged, so the window sizes the page from its own procedure.
    static VIEW: std::cell::RefCell<Option<ICoreWebView2Controller>> =
        const { std::cell::RefCell::new(None) };
    static MINIMIZED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Pixels to one unit of the page's layout, as the bits of an `f32`.
static SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The size last reported to the shell, so moving the window reports nothing.
static REPORTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    use std::sync::atomic::Ordering::Relaxed;
    let sizable = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
    match msg {
        WM_CLOSE => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        // The sizing frame is kept and never drawn. The page reaches every
        // edge of the window and names the edge a drag starts on.
        WM_NCCALCSIZE if sizable => {
            if w.0 != 0 && IsZoomed(hwnd).as_bool() {
                // A maximized frame overhangs its display. Keep the page
                // on the work area of the display the window is going to,
                // which is not always the one it is on.
                let area = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(MonitorFromRect(area, MONITOR_DEFAULTTONEAREST), &mut info)
                    .as_bool()
                {
                    *area = info.rcWork
                }
            }
            return LRESULT(0);
        }
        WM_GETMINMAXINFO if sizable => {
            let result = DefWindowProcW(hwnd, msg, w, l);
            let scale = f32::from_bits(SCALE.load(Relaxed));
            let [width, height] = platform_win::preferences::SETTINGS_SMALLEST;
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: (width as f32 * scale) as i32,
                y: (height as f32 * scale) as i32,
            };
            return result;
        }
        // DefWindowProc may put focus on the frame during activation. Wait
        // until activation and any pending resize have finished before moving it.
        WM_ACTIVATE if w.0 as u16 != WA_INACTIVE as u16 => {
            let _ = PostMessageW(Some(hwnd), RESTORE_WEB_FOCUS, WPARAM(0), LPARAM(0));
        }
        WM_MOVE | WM_MOVING => {
            if let Some(view) = VIEW.with_borrow(Clone::clone) {
                let _ = view.NotifyParentWindowPositionChanged();
            }
        }
        WM_SIZE => {
            // Keep the last usable input bounds while minimized. Release
            // the thread-local borrow before a COM call can re-enter.
            let mut client = RECT::default();
            if let Some(view) = VIEW.with_borrow(Clone::clone) {
                if w.0 == SIZE_MINIMIZED as usize {
                    MINIMIZED.set(true);
                    let _ = view.SetIsVisible(false);
                } else if GetClientRect(hwnd, &mut client).is_ok()
                    && client.right > 0
                    && client.bottom > 0
                {
                    let _ = view.SetBounds(client);
                    if MINIMIZED.replace(false) {
                        let _ = view.SetIsVisible(true);
                        let _ = PostMessageW(Some(hwnd), RESTORE_WEB_FOCUS, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }
        // Remember the size a drag left, not the one maximizing gave.
        WM_EXITSIZEMOVE if sizable && !IsZoomed(hwnd).as_bool() => {
            let scale = f32::from_bits(SCALE.load(Relaxed));
            let mut client = RECT::default();
            if scale > 0. && GetClientRect(hwnd, &mut client).is_ok() {
                let size =
                    [client.right, client.bottom].map(|px| (px as f32 / scale).round() as u16);
                let packed = (size[0] as u32) << 16 | size[1] as u32;
                if REPORTED.swap(packed, Relaxed) != packed {
                    emit(Message::Patch {
                        patch: json!({"settings_size":size}),
                    })
                }
            }
        }
        _ => {}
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

#[derive(Default, Debug, PartialEq, Eq)]
struct IncomingMeta {
    close: bool,
    focus: bool,
    hotkey_ended: bool,
    to_page: bool,
    clip_source: Option<ClipSource>,
}

// Only the native gallery worker supplies this. The page sees a local
// media URL after the Settings process has opened the capture.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct ClipSource {
    id: String,
    file: PathBuf,
    #[serde(default)]
    detail: bool,
}

#[derive(Deserialize)]
struct BoolOnly(#[serde(deserialize_with = "de_bool_only")] bool);

fn de_bool_only<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<bool, D::Error> {
    struct BoolVisitor;
    impl<'de> serde::de::Visitor<'de> for BoolVisitor {
        type Value = bool;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("any JSON value")
        }
        fn visit_bool<E>(self, v: bool) -> std::result::Result<bool, E> {
            Ok(v)
        }
        fn visit_i64<E>(self, _: i64) -> std::result::Result<bool, E> {
            Ok(false)
        }
        fn visit_u64<E>(self, _: u64) -> std::result::Result<bool, E> {
            Ok(false)
        }
        fn visit_f64<E>(self, _: f64) -> std::result::Result<bool, E> {
            Ok(false)
        }
        fn visit_str<E>(self, _: &str) -> std::result::Result<bool, E> {
            Ok(false)
        }
        fn visit_unit<E>(self) -> std::result::Result<bool, E> {
            Ok(false)
        }
        fn visit_none<E>(self) -> std::result::Result<bool, E> {
            Ok(false)
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<bool, A::Error> {
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(false)
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<bool, A::Error> {
            while map
                .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
                .is_some()
            {}
            Ok(false)
        }
    }
    d.deserialize_any(BoolVisitor)
}

#[derive(Default, Deserialize)]
struct HotkeyEnded {
    #[serde(default, deserialize_with = "de_bool_only")]
    done: bool,
    #[serde(default, deserialize_with = "de_bool_only")]
    cancelled: bool,
}

impl<'de> Deserialize<'de> for IncomingMeta {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct MetaVisitor;
        impl<'de> serde::de::Visitor<'de> for MetaVisitor {
            type Value = IncomingMeta;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON message")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<IncomingMeta, A::Error> {
                let mut meta = IncomingMeta::default();
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    match key.as_ref() {
                        "close" => meta.close = map.next_value::<BoolOnly>()?.0,
                        "focus" => meta.focus = map.next_value::<BoolOnly>()?.0,
                        "clip_source" => meta.clip_source = Some(map.next_value()?),
                        "type" => {
                            let name = map.next_value::<std::borrow::Cow<'de, str>>()?;
                            meta.to_page |= matches!(
                                name.as_ref(),
                                "capture" | "captures" | "captures_changed"
                            );
                        }
                        "hotkey_capture" => {
                            meta.to_page = true;
                            let end = map.next_value::<HotkeyEnded>()?;
                            meta.hotkey_ended = end.done || end.cancelled;
                        }
                        other => {
                            if TO_PAGE.contains(&other) {
                                meta.to_page = true;
                            }
                            let _ = map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(meta)
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<IncomingMeta, E> {
                Ok(IncomingMeta::default())
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<IncomingMeta, E> {
                Ok(IncomingMeta::default())
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<IncomingMeta, E> {
                Ok(IncomingMeta::default())
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<IncomingMeta, E> {
                Ok(IncomingMeta::default())
            }
            fn visit_str<E>(self, _: &str) -> std::result::Result<IncomingMeta, E> {
                Ok(IncomingMeta::default())
            }
            fn visit_unit<E>(self) -> std::result::Result<IncomingMeta, E> {
                Ok(IncomingMeta::default())
            }
            fn visit_none<E>(self) -> std::result::Result<IncomingMeta, E> {
                Ok(IncomingMeta::default())
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<IncomingMeta, A::Error> {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(IncomingMeta::default())
            }
        }
        d.deserialize_any(MetaVisitor)
    }
}

enum HostCommand {
    Clip {
        id: String,
        action: gallery::Action,
        clip: Option<playback::Clip>,
    },
    Shell {
        meta: IncomingMeta,
        payload: Option<HSTRING>,
    },
    Worker {
        connector_job: bool,
        voice_job_done: bool,
        payload: HSTRING,
    },
    Eof,
}

// Called by the native pipe reader. Consume private grants before routing
// normal page messages, including in proof mode which otherwise sees all.
fn from_shell(line: &str, proof: bool) -> Option<HostCommand> {
    let mut meta = serde_json::from_str::<IncomingMeta>(line).ok()?;
    if let Some(ClipSource { id, file, detail }) = meta.clip_source.take() {
        if proof {
            return None;
        }
        let (action, clip) = if detail {
            (gallery::Action::Detail, playback::detail(&id, file))
        } else {
            (gallery::Action::Play, playback::open(&id, file))
        };
        return Some(HostCommand::Clip { id, action, clip });
    }
    let payload =
        (!meta.close && !meta.focus && (proof || meta.to_page)).then(|| HSTRING::from(line));
    Some(HostCommand::Shell { meta, payload })
}

// Settle even a cancelled request. The viewer counts outstanding replies per
// recording so that a quick return to the same clip waits for its new grant.
fn media_response(
    action: gallery::Action,
    current: &str,
    id: &str,
    grant: impl FnOnce() -> Option<String>,
) -> Value {
    let mut reply = json!({"type":"capture","action":action,"id":id});
    if let Some(src) = (!id.is_empty() && id == current).then(grant).flatten() {
        reply["src"] = src.into();
    } else if action == gallery::Action::Play {
        reply["error"] = gallery::CANNOT_PLAY.into();
    }
    reply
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
    let tid = unsafe { GetCurrentThreadId() };
    // Start draining stdin immediately so parent prepushes (`assets` + `state`)
    // never block on the 4 KB Windows pipe buffer while WebView2 initializes.
    let (commands, incoming) = mpsc::channel::<HostCommand>();
    let jobs = commands.clone();
    let proof_mode = proof.is_some();
    std::thread::spawn(move || {
        for line in std::io::stdin()
            .lock()
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(command) = from_shell(&line, proof_mode) {
                if commands.send(command).is_err() {
                    return;
                }
                unsafe {
                    let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                }
            }
        }
        let _ = commands.send(HostCommand::Eof);
        unsafe {
            let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
        }
    });
    // Unpack the embedded document and compute the status-light preview strip
    // off-thread while WebView2 starts its browser broker and renderer.
    let prep = std::thread::spawn(|| {
        let html = page::html().map(HSTRING::from)?;
        let frames = HSTRING::from(json!({"signal_frames":render::Signal::previews()}).to_string());
        windows::core::Result::Ok((html, frames))
    });
    unsafe {
        let options: ICoreWebView2EnvironmentOptions =
            wv::CoreWebView2EnvironmentOptions::default().into();
        options.SetAdditionalBrowserArguments(w!("--disable-features=msWebOOUI,msPdfOOUI,Translate,OptimizationHints,MediaRouter,SpareRendererForSitePerProcess,BackForwardCache,HardwareMediaKeyHandling,GlobalMediaControls,AutofillServerCommunication,msEdgeCollections,msEdgeSidebarV2 --disable-background-networking --disable-component-update --disable-sync --disable-extensions --disable-gpu --disable-software-rasterizer --in-process-gpu --num-raster-threads=1 --renderer-process-limit=1 --disk-cache-size=1 --media-cache-size=1 --js-flags=--optimize-for-size"))?;
        let (env_tx, env_rx) = mpsc::channel();
        let env_handler =
            wv::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                let _ = env_tx.send(hr.map(|()| env));
                let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                Ok(())
            }));
        CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &profile, &options, &env_handler)?;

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
            monitor.scale = match std::env::args().nth(3).as_deref() {
                Some("--dictation-100") => 1.,
                Some("--dictation-150") => 1.5,
                _ => 2.,
            };
            let height = match std::env::args().nth(3).as_deref() {
                Some(
                    "--studio-review"
                    | "--instrument-review"
                    | "--dictation-100"
                    | "--dictation-150",
                ) => 820.,
                Some("--voice-local-review") => 1776.,
                Some("--voice-cloud-review") => 1946.,
                Some("--dock-review") => 1628.,
                Some("--agents-review") => 1610.,
                Some("--connectors-review") => 1490.,
                _ => 920.,
            };
            let mut rect = monitor.rect(1040., height, 0.5);
            // The offline reviews open dozens of Settings windows in turn.
            // Keep them outside the interactive desktop.
            if std::env::args().nth(3).is_some() {
                let width = rect.right - rect.left;
                rect.left =
                    GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) + 32;
                rect.right = rect.left + width;
            }
            rect
        } else {
            // The size it was last left at, within this display.
            use platform_win::preferences::{SETTINGS_SIZE, SETTINGS_SMALLEST};
            let [width, height] = std::env::var(WINDOW_SIZE)
                .ok()
                .and_then(|size| {
                    let (width, height) = size.split_once('x')?;
                    Some([width.parse::<u16>().ok()?, height.parse::<u16>().ok()?])
                })
                .unwrap_or(SETTINGS_SIZE);
            let fits = |size: u16, least: u16, room: i32| {
                (size as f32).clamp(
                    least as f32,
                    (room as f32 / monitor.scale).max(least as f32),
                )
            };
            let width = fits(
                width,
                SETTINGS_SMALLEST[0],
                monitor.work.right - monitor.work.left,
            );
            let height = fits(
                height,
                SETTINGS_SMALLEST[1],
                monitor.work.bottom - monitor.work.top,
            );
            // Rounded as a drag's size is, so moving the window matches it.
            REPORTED.store(
                (width.round() as u32) << 16 | height.round() as u32,
                std::sync::atomic::Ordering::Relaxed,
            );
            monitor.rect(width, height, 0.5)
        };
        SCALE.store(
            monitor.scale.to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
        // Declare first so the window is destroyed before both HICONs.
        let icons = native::WindowIcons::new()?;
        let window = Window(CreateWindowExW(
            WS_EX_APPWINDOW,
            class.lpszClassName,
            w!("Sable Settings"),
            // A proof keeps the fixed window its pictures were taken in.
            // The caption is never drawn. With it Windows maximizes the
            // window to the work area, as it does any titled window, and
            // the shell does not take it for a full-screen app.
            if proof.is_some() {
                WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX
            } else {
                WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME
            },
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
        if proof.is_none() {
            platform_win::rounded(hwnd)
        }

        let env = loop {
            match env_rx.try_recv() {
                Ok(res) => break res?.ok_or("WebView2 environment missing")?,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("WebView2 environment channel closed".into())
                }
                Err(mpsc::TryRecvError::Empty) => {
                    let mut msg = MSG::default();
                    if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                        return Err("WebView2 environment wait interrupted".into());
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        };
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
        // A WebView without resource interception can still use Open.
        let player = playback::install(&core, &env).ok();
        let playing = std::cell::RefCell::new(String::new());
        let clear_player = || {
            playing.borrow_mut().clear();
            if let Some(p) = &player {
                p.clear();
            }
        };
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
        VIEW.set(Some(ctl.0.clone()));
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
        let (html, mut signal_frames) = prep
            .join()
            .map_err(|_| "Settings document preparation failed")??;
        let document = crate::embedded::Document::new(html);
        core.add_WebMessageReceived(
            &wv::WebMessageReceivedEventHandler::create(Box::new(move |from, args| {
                if let Some(args) = args {
                    let mut data = PWSTR::null();
                    args.WebMessageAsJson(&mut data)?;
                    let raw = WriteOnlySecret(wv::take_pwstr(data));
                    if document.deliver(&raw.0, from.as_ref()) {
                        return Ok(());
                    }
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
        let mut discovery: Option<std::thread::JoinHandle<()>> = None;
        let mut job: Option<(
            std::sync::Arc<std::sync::atomic::AtomicBool>,
            std::thread::JoinHandle<()>,
        )> = None;
        // Where the pictures of widgets are drawn, while the page wants any.
        let mut easel: Option<mpsc::Sender<widgets::pictures::Ask>> = None;
        let mut hydrated = false;
        let mut pre_hydrate: Vec<HSTRING> = Vec::new();
        let mut capturing = false;
        let mut zoomed = false;
        let mut quit = false;
        let drain_incoming = |hydrated: bool,
                              pre_hydrate: &mut Vec<HSTRING>,
                              capturing: &mut bool,
                              discovery: &mut Option<std::thread::JoinHandle<()>>,
                              job: &mut Option<(
            std::sync::Arc<std::sync::atomic::AtomicBool>,
            std::thread::JoinHandle<()>,
        )>|
         -> AnyResult<bool> {
            for cmd in incoming.try_iter() {
                match cmd {
                    HostCommand::Eof => return Ok(true),
                    HostCommand::Clip { id, action, clip } => {
                        // A response for an earlier viewer must never take
                        // over the current recording or revive a closed one.
                        if !hydrated {
                            continue;
                        }
                        let reply = media_response(action, &playing.borrow(), &id, || {
                            player.as_ref().and_then(|p| p.grant(&id, clip))
                        });
                        core.PostWebMessageAsJson(&HSTRING::from(reply.to_string()))?;
                    }
                    HostCommand::Worker {
                        connector_job,
                        voice_job_done,
                        payload,
                    } => {
                        if connector_job {
                            if let Some(worker) = discovery.take() {
                                let _ = worker.join();
                            }
                        }
                        if voice_job_done {
                            if let Some((_, worker)) = job.take() {
                                let _ = worker.join();
                            }
                        }
                        if hydrated {
                            core.PostWebMessageAsJson(&payload)?;
                        } else {
                            pre_hydrate.push(payload);
                        }
                    }
                    HostCommand::Shell { meta, payload } => {
                        if meta.close {
                            return Ok(true);
                        } else if meta.focus {
                            if IsIconic(hwnd).as_bool() {
                                let _ = ShowWindow(hwnd, SW_RESTORE);
                            }
                            let _ = SetForegroundWindow(hwnd);
                        } else if let Some(payload) = payload {
                            if meta.hotkey_ended {
                                *capturing = false;
                            }
                            if hydrated {
                                core.PostWebMessageAsJson(&payload)?;
                            } else {
                                pre_hydrate.push(payload);
                            }
                        }
                    }
                }
            }
            Ok(false)
        };
        // Drain anything already received during WebView2 init (whose HOST_WAKE
        // may have been consumed by the initial environment/controller pump).
        if drain_incoming(
            hydrated,
            &mut pre_hydrate,
            &mut capturing,
            &mut discovery,
            &mut job,
        )? {
            quit = true;
        }
        if !quit {
            core.NavigateToString(crate::embedded::LOADER)?;
        }
        let mut msg = MSG::default();
        'host: while !quit && GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.hwnd == hwnd && msg.message == RESTORE_WEB_FOCUS {
                // Never take focus from another app, a dialog or a WebView child.
                if proof.is_none()
                    && GetForegroundWindow() == hwnd
                    && GetFocus() == hwnd
                    && !IsIconic(hwnd).as_bool()
                {
                    let _ = ctl.0.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
                continue;
            }
            // Text composition and the page handle Escape outside shortcut capture.
            if capturing && msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize {
                capturing = false;
                emit(Message::HotkeyCaptureCancel);
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            // The page draws its own maximize button and sizing edges.
            if proof.is_none() && IsZoomed(hwnd).as_bool() != zoomed {
                zoomed = !zoomed;
                let msg = HSTRING::from(json!({"window":{"maximized":zoomed}}).to_string());
                if hydrated {
                    core.PostWebMessageAsJson(&msg)?;
                } else {
                    pre_hydrate.push(msg);
                }
            }
            if drain_incoming(
                hydrated,
                &mut pre_hydrate,
                &mut capturing,
                &mut discovery,
                &mut job,
            )? {
                break 'host;
            }
            for event in events.try_iter() {
                use Message::*;
                if matches!(&event, Page { tab } if *tab != CAPTURES_PAGE) {
                    clear_player();
                }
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
                    WindowMaximize if proof.is_none() => {
                        let _ = ShowWindow(
                            hwnd,
                            if IsZoomed(hwnd).as_bool() {
                                SW_RESTORE
                            } else {
                                SW_MAXIMIZE
                            },
                        );
                    }
                    WindowResize { edge } if proof.is_none() && !IsZoomed(hwnd).as_bool() => {
                        let hit = match edge.as_str() {
                            "n" => HTTOP,
                            "s" => HTBOTTOM,
                            "e" => HTRIGHT,
                            "w" => HTLEFT,
                            "ne" => HTTOPRIGHT,
                            "nw" => HTTOPLEFT,
                            "se" => HTBOTTOMRIGHT,
                            "sw" => HTBOTTOMLEFT,
                            _ => continue,
                        };
                        let _ = ReleaseCapture();
                        PostMessageW(
                            Some(hwnd),
                            WM_NCLBUTTONDOWN,
                            WPARAM(hit as usize),
                            LPARAM(GetMessagePos() as isize),
                        )?;
                    }
                    Capture {
                        action: action @ (gallery::Action::Play | gallery::Action::Detail),
                        ref id,
                    } => {
                        clear_player();
                        if proof.is_none() && player.is_some() && id.parse::<u64>().is_ok() {
                            playing.borrow_mut().clone_from(id);
                            emit(event);
                        } else {
                            let reply = media_response(action, "", id, || None);
                            core.PostWebMessageAsJson(&HSTRING::from(reply.to_string()))?;
                        }
                    }
                    Capture {
                        action: gallery::Action::Stop,
                        id,
                    } => {
                        if id == *playing.borrow() {
                            clear_player();
                        }
                        let reply = json!({"type":"capture","action":"stop","id":id});
                        core.PostWebMessageAsJson(&HSTRING::from(reply.to_string()))?;
                    }
                    Capture {
                        action: gallery::Action::Choose,
                        ..
                    } => {
                        if proof.is_none() {
                            emit(CaptureFolder {
                                path: pick_directory(hwnd),
                            })
                        }
                    }
                    Capture {
                        action:
                            gallery::Action::Open
                            | gallery::Action::Reveal
                            | gallery::Action::Folder
                            | gallery::Action::Edit,
                        ..
                    } if proof.is_none() => {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                        emit(event)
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
                            if GetForegroundWindow() == hwnd && !IsChild(hwnd, GetFocus()).as_bool()
                            {
                                ctl.0
                                    .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
                            }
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
                    AddApp | OpenFiles => {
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
                    VoiceInstall { .. }
                    | VoiceSaveElevenKey { .. }
                    | VoiceDelete { .. }
                    | VoiceProbe { .. }
                    | VoiceCatalog { .. }
                        if proof.is_none() && job.is_none() =>
                    {
                        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                        let stop = cancel.clone();
                        let queue = jobs.clone();
                        let worker = std::thread::spawn(move || {
                            let report = |payload: Value| {
                                let done = payload["done"] == true;
                                let _ = queue.send(HostCommand::Worker {
                                    connector_job: false,
                                    voice_job_done: done,
                                    payload: HSTRING::from(
                                        json!({"voice_job":payload}).to_string(),
                                    ),
                                });
                                let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                            };
                            let result = match event {
                                VoiceSaveElevenKey{key,model,voice}=>{
                                    let prefs=Preferences{eleven_model:model,eleven_voice:voice,..Preferences::default()};
                                    voice::tts::verify_eleven(&key.0,&prefs).and_then(|pcm|{
                                        if stop.load(std::sync::atomic::Ordering::Acquire){return Err("Cancelled. Saved key unchanged.".into())}
                                        if pcm.samples.len()<pcm.sample_rate as usize/5 || !pcm.samples.iter().any(|v|v.abs()>0.01){
                                            return Err("No audible speech returned. Saved key unchanged.".into());
                                        }
                                        voice::secrets::save_eleven_key(&key.0).map(|_|"Voice verified. Key saved in Credential Manager.".into())
                                    })
                                }
                                VoiceInstall { asset } => voice::local::install(asset, &stop, |received, total| {
                                    report(json!({"asset":asset,"received":received,"total":total}));
                                }).map(|_| "Download verified".to_owned()),
                                VoiceDelete { model } => voice::local::delete_model(model)
                                    .map(|_| "Model removed".to_owned()),
                                VoiceCatalog { kind } => {
                                    let payload = match voice::http::model_catalog(&kind) {
                                        Ok(rows) => json!({"done":true,"kind":kind,"catalog":rows,"message":format!("{} models",rows.len())}),
                                        Err(e)=> json!({"done":true,"kind":kind,"error":true,"message":e}),
                                    };
                                    report(payload);
                                    return;
                                }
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
                            let _ = queue.send(HostCommand::Worker {
                                connector_job: true,
                                voice_job_done: false,
                                payload: HSTRING::from(
                                    json!({"connector_job":payload}).to_string(),
                                ),
                            });
                            let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                        }));
                    }
                    ConnectorRemove { .. } | ConnectorPolicy { .. }
                        if proof.is_none() && discovery.is_none() =>
                    {
                        emit(event)
                    }
                    VoiceSaveElevenKey { .. } if proof.is_none() => emit(VoiceKeyChanged {
                        ok: false,
                        message: "Wait for the current voice operation to finish.".into(),
                    }),
                    VoiceClearElevenKey if job.is_some() => emit(VoiceKeyChanged {
                        ok: false,
                        message: "Wait for the current voice operation to finish.".into(),
                    }),
                    VoiceClearElevenKey => {
                        if proof.is_none() {
                            let result = voice::secrets::clear_eleven_key();
                            emit(VoiceKeyChanged {
                                ok: result.is_ok(),
                                message: result
                                    .err()
                                    .unwrap_or_else(|| "ElevenLabs key removed".into()),
                            });
                        }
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
                    | AgentFocus { .. }
                    | AgentHooksRemove { .. }
                    | DispatchAgentTask { .. }
                    | AgentRefresh
                        if proof.is_none() =>
                    {
                        emit(event)
                    }
                    Hydrate => {
                        if drain_incoming(
                            false,
                            &mut pre_hydrate,
                            &mut capturing,
                            &mut discovery,
                            &mut job,
                        )? {
                            break 'host;
                        }
                        hydrated = true;
                        // Pre-computed in parallel with WebView2 startup, sent once per window.
                        if !signal_frames.is_empty() {
                            core.PostWebMessageAsJson(&signal_frames)?;
                            signal_frames = HSTRING::new();
                        }
                        for msg in pre_hydrate.drain(..) {
                            core.PostWebMessageAsJson(&msg)?;
                        }
                        emit(event)
                    }
                    WidgetPictures { ask } => {
                        let ask = match easel.take() {
                            Some(open) => match open.send(*ask) {
                                Ok(()) => {
                                    easel = Some(open);
                                    continue;
                                }
                                // It has ended for want of work.
                                Err(back) => back.0,
                            },
                            None => *ask,
                        };
                        let queue = jobs.clone();
                        let open = widgets::pictures::open(move |picture| {
                            let _ = queue.send(HostCommand::Worker {
                                connector_job: false,
                                voice_job_done: false,
                                payload: HSTRING::from(picture.to_string()),
                            });
                            let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                        });
                        let _ = open.send(ask);
                        easel = Some(open)
                    }
                    event if event.forwards() => emit(event),
                    _ => {}
                }
            }
        }
        // Detach text input while the focused child, controller and parent
        // are all alive. Never reactivate a window the user has left.
        drop(VIEW.take());
        if GetForegroundWindow() == hwnd && IsChild(hwnd, GetFocus()).as_bool() {
            let _ = SetFocus(Some(hwnd));
        }
        let _ = ctl.0.SetIsVisible(false);
        let _ = ShowWindow(hwnd, SW_HIDE);
        if let Some(worker) = discovery {
            let _ = worker.join();
        }
        if let Some((cancel, worker)) = job {
            cancel.store(true, std::sync::atomic::Ordering::Release);
            let _ = worker.join();
        }
        core.remove_WebMessageReceived(token)?;
        core.remove_NavigationStarting(nav_token)?;
        drop(player);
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
    /// A Settings window with nothing on screen: what it is sent, and a way
    /// to speak for its page.
    fn window(app: &mut App) -> (mpsc::Receiver<Vec<u8>>, mpsc::Sender<Message>) {
        let (outbox, sent) = mpsc::channel();
        let (says, inbox) = mpsc::channel();
        let child = Command::new("cmd")
            .args(["/c", "exit"])
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .unwrap();
        app.ui.session = Some(Session {
            child,
            outbox,
            inbox,
        });
        (sent, says)
    }
    fn sent(window: &mpsc::Receiver<Vec<u8>>) -> Vec<Value> {
        let read = |line: Vec<u8>| serde_json::from_slice(&line).unwrap();
        window.try_iter().map(read).collect()
    }
    /// The page that was asked for comes with the first state, and only
    /// with that one: nothing is built before it, and no later state turns
    /// the page back.
    #[test]
    fn settings_open_on_the_page_that_was_asked_for() {
        let _com = events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        let (window, _says) = window(&mut app);
        for (tab, item) in [
            (Some(DOCK_PAGE), None),
            (Some(CAPTURES_PAGE), None),
            (Some(answers::PAGE), Some(7)),
            (Some(10), Some(0)),
            (None, None),
        ] {
            app.fill_settings(tab, item).unwrap();
            app.paint_settings().unwrap();
            let sent = sent(&window);
            let states: Vec<_> = sent.iter().filter(|m| m.get("state").is_some()).collect();
            assert_eq!(states.len(), 2);
            assert_eq!(states[0].get("tab"), tab.map(|tab| json!(tab)).as_ref());
            assert_eq!(states[0]["item"], json!(item));
            assert_eq!(
                sent.iter().filter(|m| m.get("tab").is_some()).count(),
                tab.iter().count()
            );
            assert_eq!(app.ui.tab, tab.unwrap_or(0))
        }
        // Asked again while it is open, or while it is still starting: the
        // window comes forward and turns to the page.
        app.show_settings_item(Some(answers::PAGE), Some(3))
            .unwrap();
        app.show_settings().unwrap();
        assert_eq!(
            sent(&window),
            [
                json!({"focus":true}),
                json!({"tab":answers::PAGE,"item":3}),
                json!({"focus":true})
            ]
        )
    }
    /// What a page shows is read again when it is turned to, and not when
    /// the window has just opened on it.
    #[test]
    fn the_page_settings_open_on_is_read_once() {
        let _com = events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        let (_window, says) = window(&mut app);
        app.fill_settings(Some(VOICE_PAGE), None).unwrap();
        for (tab, again) in [(VOICE_PAGE, false), (DOCK_PAGE, false), (VOICE_PAGE, true)] {
            says.send(Message::Page { tab }).unwrap();
            app.settings_messages().unwrap();
            let kept = app.ui.cache.credentials.is_some() && app.ui.cache.library.is_some();
            assert_eq!((app.ui.dirty, kept), (again, !again), "{tab}")
        }
    }
    #[test]
    fn captures_can_show_the_folder_route_without_opening_files_settings() {
        let _com = events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        app.ui.tab = CAPTURES_PAGE;
        app.refresh_settings_cache();
        for active in [false, true] {
            app.handover.pretends = active;
            let state = &app.settings_state()["state"];
            assert_eq!(state["capture_files"], active);
            assert_eq!(state["capture_portable"], false);
            assert!(state["folder_opening"].is_null());
        }
    }

    #[test]
    fn a_cancelled_play_is_acknowledged_without_granting_access() {
        for current in ["", "19"] {
            let reply = media_response(gallery::Action::Play, current, "87", || {
                panic!("revived a cancelled clip")
            });
            assert_eq!(reply["id"], "87");
            assert_eq!(reply["action"], "play");
            assert_eq!(reply["error"], gallery::CANNOT_PLAY);
            assert!(reply.get("src").is_none());
        }
        let reply = media_response(gallery::Action::Play, "87", "87", || Some("active".into()));
        assert_eq!(reply["src"], "active");
        assert!(reply.get("error").is_none());
        let preview = media_response(gallery::Action::Detail, "87", "87", || None);
        assert_eq!(
            preview,
            json!({"type":"capture","action":"detail","id":"87"})
        );
    }

    #[test]
    fn leaving_captures_does_not_cancel_a_chosen_folder() {
        let _com = events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        app.bar.writable = false; // Exercise the preference change without writing a profile.
        app.ui.tab = CAPTURES_PAGE;
        let (send, receive) = mpsc::channel();
        app.ui.capture_destination = Some(
            live::Worker::start(native::WEB_MESSAGE, move || {
                (
                    receive.recv_timeout(std::time::Duration::from_secs(5)).ok(),
                    json!({}),
                )
            })
            .unwrap(),
        );
        app.finish_capture_actions();
        assert!(app.ui.capture_destination.is_some());
        app.ui.tab = FILES_PAGE;
        app.ui.gallery = None;
        send.send("new folder".to_owned()).unwrap();
        let by = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.ui.capture_destination.is_some() && std::time::Instant::now() < by {
            app.finish_capture_actions();
            std::thread::yield_now();
        }
        assert_eq!(app.bar.prefs.capture_folder, "new folder");
    }

    #[test]
    fn a_slow_history_count_never_holds_page_changes() {
        let mut settings = Settings {
            tab: VOICE_PAGE,
            ..Default::default()
        };
        let (send, receive) = mpsc::channel();
        settings.cache.counting = Some(
            live::Worker::start(native::WEB_MESSAGE, move || {
                receive
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap_or_default()
            })
            .unwrap(),
        );
        settings.finish_import_counts();
        assert!(settings.cache.counting.is_some());
        settings.tab = FILES_PAGE;
        send.send(ImportCounts::default()).unwrap();
        let by = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while settings.cache.counting.is_some() && std::time::Instant::now() < by {
            settings.finish_import_counts();
            std::thread::yield_now();
        }
        assert!(settings.cache.imports.is_some());
        assert!(!settings.dirty);
        settings.invalidate_imports();
        assert!(settings.cache.imports.is_none());
    }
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
        assert_eq!(p.magnification, 0.8);
        assert_eq!(p.dock_shape, DockShape::Pill);
        assert!(patched(&p, json!({"dock_shape":"invalid"})).is_none());
        assert!(patched(&p, json!({"dock_pins":[]})).is_none());
    }
    #[test]
    fn folder_presets_and_manual_depth_are_independent_of_folder_edits() {
        let p = Preferences::default();
        let standard = patched(&p, json!({"search_scope":"Standard"})).unwrap();
        assert_eq!(standard.max_depth, 8);
        let quick = patched(&standard, json!({"search_scope":"Quick"})).unwrap();
        assert_eq!(quick.max_depth, 6);
        let deep = patched(&quick, json!({"search_scope":"Deep"})).unwrap();
        assert_eq!(deep.max_depth, 8);
        assert_eq!(deep.search_roots, files::roots(&quick));
        let custom = patched(&deep, json!({"search_scope":"Standard","max_depth":10})).unwrap();
        assert_eq!(custom.max_depth, 10);
        let edited = patched(&custom, json!({"search_scope":"Deep","search_roots":[]})).unwrap();
        assert_eq!(edited.max_depth, 10);
        assert!(edited.search_roots.is_empty());
        let unlimited = patched(&edited, json!({"search_scope":"Quick","max_depth":0})).unwrap();
        assert_eq!(unlimited.max_depth, 0);
    }
    #[test]
    fn instruments_restore_and_validate() {
        let p = Preferences::restore(b"{}");
        assert!(
            !p.notch_clock
                && !p.notch_date
                && p.notch_timer
                && p.notch_weather == NotchWeather::Off
        );
        let p=patched(&p,json!({"notch_clock":true,"notch_weather":"Temperature","notch_date":true,"notch_timer":false,
        "dock_widget_hover":"Highlight","dock_widget_delay_ms":5000,"dock_widget_style":"Dial","show_weather":false})).unwrap();
        let p = Preferences::restore(&serde_json::to_vec(&p).unwrap());
        assert!(p.notch_clock && p.notch_date && !p.notch_timer && !p.show_weather);
        assert_eq!(p.notch_weather, NotchWeather::Temperature);
        assert_eq!(p.dock_widget_style, DockWidgetStyle::Dial);
        assert_eq!(p.dock_widget_hover, DockWidgetHover::Highlight);
        assert_eq!(p.dock_widget_delay_ms, 1200);
        assert!(patched(&p, json!({"notch_weather":"rain"})).is_none());
        // The older choice sets both switches; a switch alone moves the
        // older choice with it.
        assert!(p.notch_sky && p.notch_temp);
        let icon = patched(&p, json!({"notch_temp":false})).unwrap();
        assert!(icon.notch_sky && !icon.notch_temp);
        assert_eq!(icon.notch_weather, NotchWeather::Symbol);
        let alone = patched(&p, json!({"notch_sky":false})).unwrap();
        assert!(!alone.notch_sky && alone.notch_temp);
        assert_eq!(alone.notch_weather, NotchWeather::Temperature);
        let spoken = patched(&alone, json!({"notch_weather":"Symbol"})).unwrap();
        assert!(spoken.notch_sky && !spoken.notch_temp);
        let off = patched(&alone, json!({"notch_temp":false})).unwrap();
        assert_eq!(off.notch_weather, NotchWeather::Off);
        let order = patched(&p, json!({"notch_order":["Temp","Sky"]})).unwrap();
        assert_eq!(
            order.notch_order,
            [
                NotchPart::Temp,
                NotchPart::Sky,
                NotchPart::Date,
                NotchPart::Clock
            ]
        );
        assert!(order.notch_sky && order.notch_temp);
        // Under either name the switch for what Ask does is one switch.
        let still = patched(&p, json!({"ask_acts":false})).unwrap();
        assert!(!still.ask_acts && !still.desktop_actions);
        let again = patched(&still, json!({"desktop_actions":true})).unwrap();
        assert!(again.ask_acts && again.desktop_actions);
        for (id, duration) in [(0, 5000), (56, 0)] {
            let msg = json!({"cmd":"timer","id":id,"duration":duration,"body":"Tea"});
            assert!(matches!(
                serde_json::from_value::<Message>(msg),
                Ok(Message::Timer { .. })
            ));
        }
    }
    #[test]
    fn desktop_preferences_restore_and_swap() {
        use HubAction::*;
        let p =
            Preferences::restore(br#"{"default_expanded_tab":"Controls","dock_details":false}"#);
        assert_eq!(p.default_expanded_tab, DefaultNotchTab::Controls);
        assert_eq!(p.dock_widget_style, DockWidgetStyle::Integrated);
        assert_eq!(p.hub_shortcuts, HubAction::DEFAULTS);
        let mut slots = p.hub_shortcuts;
        Dictate.place(&mut slots, 0);
        Circle.place(&mut slots, 3);
        assert_eq!(slots, [Dictate, Search, Capture, Circle]);
        let p = patched(
            &p,
            json!({"hub_shortcuts":slots,"hub_prefer_shortcuts":true,
            "search_filters":false,"search_category":"Shelf","dock_widget_style":"Compact"}),
        )
        .unwrap();
        assert_eq!(p.hub_shortcuts, slots);
        // The four alone are the favourites, and favourites set the four.
        assert_eq!(p.hub_items, slots.map(HubItem::Action));
        let q = patched(
            &p,
            json!({"hub_items":[{"Timer":25},{"Action":"Ask"},{"Control":"Lock"}],"hub_player_beside":false}),
        )
        .unwrap();
        assert_eq!(q.hub_items.len(), 3);
        assert_eq!(q.hub_shortcuts[0], Ask);
        assert!(!q.hub_player_beside);
        assert!(patched(&p, json!({"hub_items":[{"Launch":"x"}]})).is_none());
        assert!(p.hub_prefer_shortcuts && !p.search_filters && !p.dock_details);
        assert_eq!(p.search_category, SearchCategory::Shelf);
        assert_eq!(p.dock_widget_style, DockWidgetStyle::Compact);
        assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
        for bad in [
            json!({"hub_shortcuts":["Dictate"]}),
            json!({"search_category":"Other"}),
            json!({"dock_widget_style":4}),
        ] {
            assert!(patched(&p, bad).is_none())
        }
    }
    #[test]
    fn indicator_and_dither_choices_survive_style_changes() {
        let prefs = Preferences::default();
        assert_eq!(prefs.interface_style, InterfaceStyle::Dither);
        assert_eq!(prefs.dither(), 0.65);
        assert!(!prefs.monitor_t3);
        assert!(
            patched(&prefs, json!({"monitor_t3":true}))
                .unwrap()
                .monitor_t3
        );
        let dither = patched(
            &prefs,
            json!({
                "interface_style":"Dither", "signal_color":"Pearl", "signal_mode":"Still",
                "glass_lens":0.38, "dither_strength":0.72, "signal_glow":0.22
            }),
        )
        .unwrap();
        assert_eq!(dither.dither(), 0.72);
        assert_eq!(Preferences::restore(&dither.merge(b"{}")), dither);
        let high = patched(&dither, json!({"increase_contrast":true})).unwrap();
        assert_eq!(high.dither(), 0.);
        let focus = patched(&dither, json!({"interface_style":"Focus"})).unwrap();
        assert_eq!(focus.dither(), 0.);
        assert_eq!(
            patched(&focus, json!({"interface_style":"Dither"})).unwrap(),
            dither
        );
        assert!(patched(&dither, json!({"signal_mode":"unknown"})).is_none());
        let clamped = patched(
            &prefs,
            json!({"signal_glow":5, "glass_lens":-1, "dither_strength":8}),
        )
        .unwrap();
        assert_eq!(
            (
                clamped.signal_glow,
                clamped.glass_lens,
                clamped.dither_strength
            ),
            (1., 0., 1.)
        );
    }
    #[test]
    fn focus_is_reversible_and_previews_match_desktop() {
        let classic = Preferences::restore(
            br#"{"settings_icons":false,"surface_overrides":true,
            "looks":{"dock":{"inherit":false,"material":"LightLiquidGlass","frost":0.61}}}"#,
        );
        assert_eq!(classic.interface_style, InterfaceStyle::Sable);
        let focus = patched(
            &classic,
            json!({"interface_style":"Focus","focus_tone":"Sand",
            "focus_edges":"Soft","focus_icons":"Accent"}),
        )
        .unwrap();
        assert!(focus.desktop_focus());
        assert_eq!(focus.focus_icons, FocusIcons::Accent);
        assert_eq!(focus.widget_finish(), FocusIcons::Accent);
        assert_eq!(
            patched(&focus, json!({"focus_desktop":false}))
                .unwrap()
                .widget_finish(),
            FocusIcons::Color
        );
        for finish in [FocusIcons::Outline, FocusIcons::Accent, FocusIcons::Color] {
            let changed = patched(&focus, json!({"widget_icons":finish})).unwrap();
            let saved = Preferences::restore(&changed.merge(b"{}"));
            assert_eq!(saved.widget_finish(), finish);
            assert_eq!(saved.focus_icons, focus.focus_icons);
            assert_eq!(
                patched(&saved, json!({"widget_icons":"Theme"})).unwrap(),
                focus
            );
        }
        assert!(!focus.settings_icons);
        assert_eq!(focus.looks, classic.looks);
        let saved = Preferences::restore(&focus.merge(b"{}"));
        assert_eq!(saved, focus);
        let samples = material_samples(&saved);
        for (&material, sample) in Material::ALL.iter().zip(&samples) {
            let look = Look {
                material,
                ..Default::default()
            };
            let p = Palette::for_preferences(look, true, &saved, saved.accent.ramp().live);
            assert_eq!(sample["top"], p.raised);
            assert_eq!(sample["bottom"], p.base);
            assert_eq!(p.alpha, look.tint_alpha());
            assert!(p.focus && p.rim.0 < Palette::of(look, true).rim.0);
        }
        let local = patched(&saved, json!({"focus_desktop":false})).unwrap();
        assert!(!local.desktop_focus());
        assert_eq!(material_samples(&local), material_samples(&classic));
        let back = patched(&saved, json!({"interface_style":"Sable"})).unwrap();
        assert_eq!(material_samples(&back), material_samples(&classic));
        assert_eq!(back.looks, classic.looks);
        assert_eq!(back.focus_tone, FocusTone::Sand);
        for invalid in [
            json!({"interface_style":"unknown"}),
            json!({"focus_tone":"red"}),
            json!({"focus_icons":"None"}),
            json!({"widget_icons":"Unknown"}),
            json!({"focus_edges":"none"}),
            json!({"focus_desktop":1}),
        ] {
            assert!(patched(&saved, invalid).is_none());
        }
    }
    /// Every option added to Settings crosses the bridge by name, survives
    /// a round trip through state.json and refuses values it does not know.
    #[test]
    fn reader_and_preview_settings_round_trip() {
        let p=patched(&Preferences::default(),json!({"preview_width":501,"preview_icon_size":10,
          "search_file_details":false,"preview_light":"Off","preview_intensity":123,"preview_paths":false,"preview_rows":"Rules","preview_pictures":false,"keep_answers":false,"answer_text_size":48,"answer_excerpts":false})).unwrap();
        assert_eq!(p.preview_width, 490);
        assert_eq!(p.answer_text_size, 18);
        assert!(!p.answer_excerpts);
        assert_eq!(p.preview_icon_size, 48);
        assert_eq!(p.preview_intensity, 100);
        assert!(!p.preview_paths && !p.preview_pictures && !p.keep_answers);
        assert!(!p.search_file_details);
        assert_eq!(
            p.preview_rows,
            platform_win::preferences::PreviewRows::Rules
        );
        assert_eq!(
            p.preview_light,
            platform_win::preferences::PreviewLight::Off
        );
        assert_eq!(p, Preferences::restore(&serde_json::to_vec(&p).unwrap()));
        assert!(TO_PAGE.contains(&"reader"));
        assert!(serde_json::from_value::<Message>(
            json!({"cmd":"answer","id":5,"action":"copy","file":"other"})
        )
        .is_err());
    }

    #[test]
    fn personal_settings_round_trip() {
        let old = Preferences::default();
        assert!(old.voice_speak_replies);
        assert_eq!(old.speech_provider, SpeechProvider::Windows);
        let next = patched(
            &old,
            json!({
                "voice_cleanup_model":"example/new-model",
                "voice_cleanup_style":"Casual","review_edits":false,"built_in_words":[],
                "app_writing_styles":[{"app":"Code.exe","style":"Code"}],
                "speech_speed":115,"speech_volume":40,"sound_volume":0,
                "hover_curve":"Steep","hover_reach":4,"notch_visibility":"Edge",
                "default_expanded_tab":"Tray","notch_width":275,"dock_visibility":"Smart",
                "dictionary":[{"spoken":"open router","written":"OpenRouter"}],
                "snippets":[{"spoken":"my signoff","written":"Kind regards"}]
            }),
        )
        .unwrap();
        assert_eq!(
            next,
            Preferences::restore(&serde_json::to_vec(&next).unwrap())
        );
        assert_eq!(next.default_expanded_tab.resolve(0), 4);
        assert_eq!(next.dictionary[0].written, "OpenRouter");
        assert_eq!(next.voice_cleanup_model, "example/new-model");
        assert_eq!(next.writing_style("Code.EXE"), CleanupStyle::Code);
        assert_eq!(next.writing_style("Discord.EXE"), CleanupStyle::Casual);
        assert!(!next.review_edits && next.built_in_words.is_empty());
        assert!(TO_PAGE.contains(&"phrase_result"));
        assert!(TO_PAGE.contains(&"notebook_saved"));
        assert!(matches!(
            serde_json::from_value::<Message>(
                json!({"cmd":"notebook","body":"Fixture","id":0,"alarm":false,"remove":false,"due":0})
            ),
            Ok(Message::Notebook { .. })
        ));
        assert!(TO_PAGE.contains(&"update"));
        assert_eq!(
            serde_json::from_value::<Message>(json!({"cmd":"update","action":"check"})).unwrap(),
            Message::Update {
                action: "check".into()
            }
        );
        assert!(serde_json::from_value::<Message>(
            json!({"cmd":"update","action":"install","url":"other"})
        )
        .is_err());
        let studio=patched(&next,json!({"check_updates":false,"settings_theme":"Light","settings_icons":false,"settings_density":"Compact","preview_layout":"Hidden","reduce_transparency":true})).unwrap();
        assert!(!studio.check_updates && !studio.settings_icons && studio.reduce_transparency);
        assert_eq!(studio.settings_theme, render::SettingsTheme::Light);
        assert_eq!(studio.settings_density, render::SettingsDensity::Compact);
        assert_eq!(studio.preview_layout, render::PreviewLayout::Hidden);
        assert_eq!(studio.voice_cleanup_model, next.voice_cleanup_model);
        assert!(!studio.tint_settings_icons);
        let tinted = patched(
            &studio,
            json!({"settings_icons":true,"tint_settings_icons":true}),
        )
        .unwrap();
        assert!(tinted.settings_icons && tinted.tint_settings_icons);
        assert_eq!(Preferences::restore(&tinted.merge(b"{}")), tinted);
        assert!(patched(&tinted, json!({"tint_settings_icons":"yes"})).is_none());
        let sample = phrase_result(&old, "check 11 labs", 42, CleanupStyle::Clean).unwrap();
        assert_eq!(sample["phrase_result"]["text"], "Check ElevenLabs");
        assert!(phrase_result(&old, &"a".repeat(401), 42, CleanupStyle::Raw).is_none());
        assert!(serde_json::from_value::<Message>(
            json!({"cmd":"voice_try_phrase","id":9,"style":"Casual","text":"11 labs"})
        )
        .is_ok());
        assert!(patched(&old, json!({"speech_provider":"Other"})).is_none());
        assert!(patched(&old, json!({"eleven_key":"test"})).is_none());
    }
    #[test]
    #[ignore = "Reads the public model catalogs over HTTPS without credentials"]
    fn public_voice_catalogs() {
        for kind in ["text", "vision", "transcription", "speech"] {
            let rows = voice::http::model_catalog(kind).unwrap();
            assert!(!rows.is_empty() && rows.iter().all(|r| r["id"].is_string()));
            if kind == "vision" {
                assert!(rows
                    .iter()
                    .any(|r| r["id"] == voice::http::DEFAULT_ASK_MODEL));
            }
            if kind == "text" {
                assert!(rows
                    .iter()
                    .any(|r| !r["pricing"]["prompt"].is_null()
                        && !r["pricing"]["completion"].is_null()));
            }
            if kind == "speech" {
                assert!(rows.iter().any(|r| r["voices"].is_array()));
            }
            println!("{kind}: {} compatible models", rows.len());
        }
    }
    #[test]
    fn bridge_motion_and_notch() {
        let p = Preferences::default();
        let next=patched(&p,json!({"now_playing_side_ears":false,"notch_trigger":"ClickOnly","hover_open_delay":"Deliberate","default_expanded_tab":"RememberLast","notch_scale":"Expansive","icon_micro_animations":false,"animation_speed":"Fluid","launcher_density":"Compact"})).unwrap();
        assert!(!next.now_playing_side_ears && !next.icon_micro_animations);
        assert_eq!(next.notch_scale.factor(), 1.12);
        let resized = patched(&next, json!({"side_notch_scale":"Wide"})).unwrap();
        assert_eq!(resized.side_notch_scale, NotchScale::Wide);
        assert_eq!(resized.notch_scale, next.notch_scale);
        let custom=patched(&resized,json!({"side_notch_view":"Ask","side_notch_width":396,"side_notch_scale":"Max","side_notch_rows":3,"side_notch_hover":false,"side_notch_agents":false,"side_notch_excerpts":false})).unwrap();
        assert_eq!(custom.side_notch_view, SideView::Ask);
        assert_eq!(custom.side_notch_scale.factor(), 1.90);
        assert_eq!(custom.notch_scale, next.notch_scale);
        assert_eq!((custom.side_notch_width, custom.side_notch_rows), (396, 3));
        assert!(
            !custom.side_notch_hover && !custom.side_notch_agents && !custom.side_notch_excerpts
        );
        assert!(patched(&custom, json!({"side_notch_view":"Missing"})).is_none());
        assert!(patched(&next, json!({"side_notch_scale":2})).is_none());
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
                "window_previews":false,"preview_delay_ms":10,"preview_size":"Large","preview_private":true,"preview_switch":"Full",
                "switcher_enabled":true,"switcher_scope":"Display","switcher_layout":"List",
                "switcher_size":"Compact","switcher_delay_ms":990,"switcher_private":true,"switcher_minimized":false,
                "switcher_grouped":true,"tray_favorites":[" Able ","Able","Hidden"], "tray_hidden":["hidden"],
                "files_filters":[" ext:jpg,png ","","kind:folder"]}),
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
        assert!(p.switcher_enabled && p.switcher_private && !p.switcher_minimized);
        assert_eq!(p.switcher_delay_ms, 350);
        assert!(p.switcher_grouped);
        assert_eq!(p.tray_favorites, ["Able"]);
        assert_eq!(p.tray_hidden, ["hidden"]);
        assert_eq!(p.files_filters, ["ext:jpg,png", "", "kind:folder"]);
        assert_eq!(p.switcher_size, PreviewSize::Compact);
        assert_eq!(p.switcher_layout, preferences::SwitcherLayout::List);
        assert_eq!(p.switcher_scope, preferences::SwitcherScope::Display);
        assert!(
            p.preview_private && p.preview_switch == platform_win::preferences::PreviewSwitch::Full
        );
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
            json!({"switcher_scope":"AnotherDesktop"}),
            json!({"switcher_enabled":"yes"}),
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
        assert_eq!(PAGES.len(), 19);
        assert_eq!(PAGES[CAPTURES_PAGE], "captures");
        assert_eq!(PAGES[FILES_PAGE], "files");
        // What the page of Files sends, and nothing that only looks like it.
        for (text, ok) in [
            (json!({"what":"choose","patch":{"hidden":true}}), true),
            (json!({"what":"never","id":"1-2","on":true}), true),
            (json!({"what":"never_only","ids":[]}), true),
            (json!({"what":"ask_engine"}), true),
            (json!({"what":"ask_again"}), true),
            (json!({"what":"ask_again","id":"{1}"}), true),
            (json!({"what":"look"}), true),
            (json!({"what":"choose","patch":[1]}), false),
            (json!({"what":"never","id":"1-2"}), false),
            (json!({"what":"delete","path":"C:\\"}), false),
        ] {
            let read = serde_json::from_value::<Message>(json!({"cmd":"files","change":text}));
            assert_eq!(read.is_ok(), ok, "{text}");
            assert!(read.map_or(true, |m| m.forwards()))
        }
        assert_eq!(PAGES[ASK_PAGE], "ask");
        assert_eq!(PAGES[SIDE_PAGE], "side");
        assert_eq!(PAGES[WIDGETS_PAGE], "widgets");
        assert_eq!(PAGES[15], "widgets");
        assert_eq!(PAGES[dictations::PAGE], "dictations");
        // The history's requests reach the shell, and nothing else of that shape does.
        for (text, ok) in [
            (
                json!({"cmd":"dictations","query":"notes","show":"Failed","limit":400}),
                true,
            ),
            (json!({"cmd":"dictations"}), true),
            (json!({"cmd":"dictation","id":7,"action":"retry"}), true),
            (
                json!({"cmd":"dictation_purge","what":"Audio","older":"TwoWeeks"}),
                true,
            ),
            (
                json!({"cmd":"dictation_purge","what":"Everything","older":"Week"}),
                false,
            ),
            (
                json!({"cmd":"dictation_purge","what":"All","older":"Year"}),
                false,
            ),
            (
                json!({"cmd":"dictation","id":7,"action":"retry","path":"C:\\x"}),
                false,
            ),
        ] {
            let parsed = serde_json::from_value::<Message>(text.clone());
            assert_eq!(parsed.is_ok(), ok, "{text}");
            assert!(parsed.is_ok_and(|m| m.forwards()) == ok);
        }
        assert_eq!(PAGES[memory::PAGE], "memory");
        assert!(TO_PAGE.contains(&"memory"));
        assert!(matches!(
            serde_json::from_value::<Message>(
                json!({"cmd":"memory","op":{"action":"learn","value":"Repeated"}})
            ),
            Ok(Message::Memory { .. })
        ));
        assert!(serde_json::from_value::<Message>(
            json!({"cmd":"memory","op":{"action":"save","id":0,"body":"Example","topics":""}})
        )
        .is_err());
        assert_eq!(PAGES[answers::PAGE], "answers");
        assert_eq!(PAGES[9], "general");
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
                "voice_web_access": "WhenAsked",
                "voice_research_model": "openai/gpt-6.2-sol",
                "voice_speak_replies": true,
                "voice_insert_mode": "CopyOnly",
                "voice_cleanup_style": "Code",
                "voice_live_preview": false
            }),
        )
        .unwrap();
        assert_eq!(vp.voice_stt_model, "openai/whisper-large-v3");
        assert_eq!(vp.voice_ask_model, "google/gemini-2.5-flash");
        assert_eq!(vp.voice_web_access, WebAccess::WhenAsked);
        assert_eq!(vp.voice_research_model, "openai/gpt-6.2-sol");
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
    #[test]
    fn patched_normalize_matches_restore_roundtrip() {
        let base = Preferences::default();
        for patch in [
            json!({"magnification": 9.9, "hover_ms": 1, "bottom_offset": 999}),
            json!({"notch_width": 10, "edge_band": 250, "signal_glow": -5.0}),
            json!({"glass_intensity": 2.5, "frost": -1.0, "dither_strength": 3.0}),
            json!({"settings_size": [100, 100], "side_notch_rows": 99}),
            json!({"voice_cleanup_style": "Code", "fades": false}),
            json!({"print_pattern": "Glyphs"}),
            json!({"ask_acts": false, "ask_model_acts": "Refused"}),
            json!({"dock_widgets": ["Timer", "Clock"], "widget_faces": {"Clock": 2}, "settings_text": 200}),
        ] {
            let direct = patched(&base, patch.clone()).unwrap_or_else(|| panic!("{patch}"));
            let roundtripped = Preferences::restore(&serde_json::to_vec(&direct).unwrap());
            assert_eq!(direct, roundtripped, "{patch}");
        }
    }
    #[test]
    fn a_local_media_grant_never_crosses_into_the_page() {
        let line = r#"{"type":"capture","clip_source":{"id":"87","file":"relative.mp4"}}"#;
        assert!(from_shell(line, true).is_none());
        assert!(
            matches!(from_shell(line,false),Some(HostCommand::Clip{ id,action:gallery::Action::Play,clip:None }) if id == "87")
        );
        let detail = r#"{"clip_source":{"id":"123","file":"relative.png","detail":true}}"#;
        assert!(from_shell(detail, true).is_none());
        assert!(matches!(
            from_shell(detail, false),
            Some(HostCommand::Clip {
                action: gallery::Action::Detail,
                clip: None,
                ..
            })
        ));
        assert!(serde_json::from_str::<Message>(line).is_err());
        assert!(from_shell(r#"{"type":"capture","clip_source":true}"#, false).is_none());
    }

    #[test]
    fn incoming_meta_matches_value_routing() {
        let cases = [
            (r#"{"close":true}"#, (true, false, false, false)),
            (r#"{"focus":true}"#, (false, true, false, false)),
            (
                r#"{"close":"yes","state":{"a":1}}"#,
                (false, false, false, true),
            ),
            (r#"{"assets":{"icons":{}}}"#, (false, false, false, true)),
            (
                r#"{"hotkey_capture":{"done":true,"cancelled":false}}"#,
                (false, false, true, true),
            ),
            (
                r#"{"hotkey_capture":{"done":false,"cancelled":true}}"#,
                (false, false, true, true),
            ),
            (
                r#"{"hotkey_capture":{"done":false,"cancelled":false}}"#,
                (false, false, false, true),
            ),
            (r#"{"unknown_key":[1,2,3]}"#, (false, false, false, false)),
            (r#"null"#, (false, false, false, false)),
        ];
        for (line, (close, focus, hotkey_ended, to_page)) in cases {
            let meta: IncomingMeta = serde_json::from_str(line).unwrap();
            assert_eq!(
                (meta.close, meta.focus, meta.hotkey_ended, meta.to_page),
                (close, focus, hotkey_ended, to_page),
                "{line}"
            );
        }
    }
}
