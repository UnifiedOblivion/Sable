//! What the shell does for the Hardware page and for window previews:
//! reading this PC's devices off the render thread, carrying out the
//! changes Settings asks for, and opening a preview above a dock icon.
use super::*;
use ::files::glance;
use hardware::Action;
use native::*;
use serde_json::{json, Value};
use window_preview::{Change, Spot};
use windows::Win32::{
    System::{Diagnostics::ToolHelp::*, SystemServices::MK_LBUTTON},
    UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER},
};

/// Pages of Settings, as the page reports them.
pub const HARDWARE_PAGE: usize = 5;
/// Seconds between readings while the Hardware page is open.
const POLL: f64 = 2.;
/// Seconds between microphone level readings.
const METER: f64 = 1. / 12.;
/// Windows settings pages Settings may ask the shell to open.
const PAGES: [&str; 5] = [
    "ms-settings:network-ethernet",
    "ms-settings:sound",
    "ms-settings:display",
    "ms-settings:colors",
    "ms-settings:powersleep",
];

fn worker<T: Send + 'static>(msg: u32, f: impl FnOnce() -> T + Send + 'static) -> live::Worker<T> {
    items::spawn(msg, move || unsafe {
        // Device and display calls block. Keep them off the render thread.
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let result = f();
        if initialized {
            CoUninitialize()
        }
        result
    })
}
/// A Dock tile on one display as a single number, for the preview's own
/// record of which tile it hangs above. Each display has its own Dock.
pub fn tile_key(screen: usize, tile: usize) -> usize {
    screen << 16 | tile
}
pub fn tile_of(key: usize) -> (usize, usize) {
    (key >> 16, key & 0xffff)
}
/// A program that replaces the wallpaper with its own window. The picture
/// Windows has on file is then not what is on the desktop.
fn live_wallpaper() -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Process) else {
            return false;
        };
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap.0, &mut p).is_err() {
            return false;
        }
        loop {
            let end = p.szExeFile.iter().position(|v| *v == 0).unwrap_or(260);
            let name = String::from_utf16_lossy(&p.szExeFile[..end]).to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "wallpaper32.exe" | "wallpaper64.exe" | "lively.exe" | "livelywpf.exe"
            ) {
                return true;
            }
            if Process32NextW(snap.0, &mut p).is_err() {
                return false;
            }
        }
    }
}
/// The desktop picture's file, when it is one the shell may read: a still
/// image on a safe local drive.
pub fn wallpaper_path() -> Option<std::path::PathBuf> {
    let mut buf = [0u16; 520];
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
    }
    let end = buf.iter().position(|v| *v == 0)?;
    let path = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..end]));
    (end > 0 && files::allowed(&path) && path.is_file() && !live_wallpaper()).then_some(path)
}

impl App {
    // ---- Window previews ----

    /// Look at the pointer and open, switch or close the preview. Runs each
    /// pass of the loop, which only spins while a preview is armed or up.
    pub fn preview_tick(&mut self, t: f64, dt: f32) -> Result<()> {
        if self.previews.private != self.bar.prefs.preview_private {
            self.close_preview(true);
            self.previews.private = self.bar.prefs.preview_private;
        }
        let prefs = &self.bar.prefs;
        if !prefs.window_previews || self.switcher.active() {
            if self.previews.phase.active() || self.previews.open() {
                self.close_preview(true)
            }
            return self.look_pass(t);
        }
        // When idle and no Dock is hovered, `dock.index()` is guaranteed None
        // and `inside` is false, so avoid `GetCursorPos` + `WindowFromPoint`
        // on every global raw mouse-move wakeup.
        if !self.previews.phase.active()
            && !self.previews.open()
            && !self
                .screens
                .iter()
                .any(|s| s.dock.as_ref().is_some_and(|(_, d)| d.hover.is_some()))
        {
            return self.look_pass(t);
        }
        let delay = prefs.preview_delay_ms as f64 / 1000.;
        let mut pt = POINT::default();
        // The Dock under the pointer, on whichever display that is.
        let under = unsafe { GetCursorPos(&mut pt).is_ok().then(|| WindowFromPoint(pt)) };
        let on_dock = under.and_then(|h| match self.role(h) {
            Some(Role::Dock(s)) => Some(s),
            _ => None,
        });
        let quiet = self.popup.is_none()
            && self
                .screens
                .iter()
                .filter_map(|s| s.dock.as_ref())
                .all(|d| d.1.drag.is_none() && d.1.down.is_none());
        let over = on_dock.filter(|_| quiet).and_then(|s| {
            let i = self.screens[s].dock().index()?;
            let tile = tile_key(s, i);
            self.has_preview(tile).then_some(tile)
        });
        // Opened with the keyboard, it stays until the keyboard leaves it.
        let keyed = self.access.keys.as_ref().and_then(|k| k.preview);
        let over = keyed.or(over);
        // A thumb that is pulled may leave the card and still has it.
        let inside = quiet && (self.previews.inside(pt.x, pt.y) || self.card_is_held());
        match self.previews.phase.step(
            t,
            over,
            inside,
            delay,
            prefs.preview_switch.delay(prefs.preview_delay_ms),
        ) {
            Some(Change::Open(tile)) if self.folder_under(tile).is_some() => {
                self.open_folder_card(tile, t)
            }
            Some(Change::Open(tile)) => self.open_preview(tile)?,
            Some(Change::Close) => self.close_preview(false),
            None => {}
        }
        self.look_pass(t)?;
        if !quiet && self.previews.open() {
            // A menu or a drag takes over from the preview at once.
            self.close_preview(true)
        }
        if self.previews.open() {
            // The card moves and its tiles close up under a pointer that
            // rests. What it is on is asked again, not only when it moves.
            if keyed.is_none() {
                let on = under.is_some_and(|h| self.previews.owns(h));
                self.previews.hover(on.then_some((pt.x, pt.y)));
            }
            let instant = self.reduce || !self.bar.prefs.fades;
            self.previews
                .paint(&self.renderer, self.palettes[MENU], t, dt, instant)?;
            self.look_asks()
        }
        Ok(())
    }
    /// Whether anything stands over a tile when somebody rests on it: the
    /// windows of an app, or what came last into a folder.
    pub fn has_preview(&self, tile: usize) -> bool {
        let (s, i) = tile_of(tile);
        let dock = self.screens.get(s).and_then(|s| s.dock.as_ref());
        let app = dock.and_then(|(_, d)| d.apps.get(i.wrapping_sub(d.suite_count())));
        app.is_some_and(|a| a.windows > 0 || a.kind == ItemKind::Folder && self.shows_folders())
    }
    /// The top centre of a tile's icon on the screen, in pixels, the work
    /// area of its display and the scale there.
    pub fn over_tile(&self, tile: usize) -> Option<((f32, f32), RECT, f32)> {
        let (at, i) = tile_of(tile);
        let screen = self.screens.get(at)?;
        let (surface, dock) = screen.dock.as_ref()?;
        let ((x, y), (b, s)) = (dock.anchor(i)?, (surface.bounds, surface.scale));
        let anchor = (b.left as f32 + x * s, b.top as f32 + y * s);
        Some((anchor, screen.work, s))
    }
    /// Open the preview above a tile. `key` names the display and the tile.
    pub fn open_preview(&mut self, key: usize) -> Result<()> {
        let (at, tile) = tile_of(key);
        if self
            .previews
            .tile()
            .is_some_and(|previous| tile_of(previous).0 != at)
        {
            self.close_preview(false);
        }
        let Some((_, dock)) = self.screens.get(at).and_then(|s| s.dock.as_ref()) else {
            return Ok(());
        };
        let Some(t) = dock.apps.get(tile.wrapping_sub(dock.suite_count())) else {
            return Ok(());
        };
        let windows = self
            .bar
            .inventory
            .apps
            .iter()
            .find(|a| a.id == t.id)
            .map(|a| a.windows.clone())
            .unwrap_or_default();
        // The card stays on the display its Dock is on.
        let Some((anchor, work, s)) = self.over_tile(key) else {
            return Ok(());
        };
        self.previews.front = self.items.front();
        let opened = self.previews.show(
            key,
            t.name.clone(),
            t.icon.clone(),
            &windows,
            anchor,
            work,
            s,
            self.bar.prefs.preview_size.edges(),
            false,
        )?;
        let (surface, dock) = self.screens[at].dock.as_mut().unwrap();
        dock.previewing = opened;
        surface.dirty = true;
        Ok(())
    }
    pub fn close_preview(&mut self, now: bool) {
        self.drop_next_card();
        self.previews.hide(now);
        if now {
            self.previews.phase = window_preview::Phase::Idle
        }
        // The wave was held under the icon while the pointer was on the
        // card. Let it go unless the pointer is back on that dock.
        let mut pt = POINT::default();
        let under = unsafe { GetCursorPos(&mut pt).is_ok().then(|| WindowFromPoint(pt)) };
        for screen in &mut self.screens {
            if let Some((surface, dock)) = &mut screen.dock {
                if dock.previewing || now {
                    dock.previewing = false;
                    if under != Some(surface.hwnd()) {
                        dock.hover = None
                    }
                    surface.dirty = true
                }
            }
        }
    }
    /// The app's windows changed while its preview was up: show the new set.
    pub fn refresh_preview(&mut self) -> Result<()> {
        if self.previews.card().is_none() {
            return Ok(());
        }
        if let Some(tile) = self.previews.tile() {
            self.open_preview(tile)?;
            if !self.previews.open() {
                self.close_preview(true)
            }
        }
        Ok(())
    }
    pub fn preview_mouse(&mut self, msg: &MSG) -> Result<()> {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt)? };
        match msg.message {
            LEAVE => {
                self.previews.hover(None);
            }
            WM_MOUSEWHEEL => {
                let notches = (msg.wParam.0 >> 16) as i16 as f32 / 120.;
                self.previews.scroll(notches, !self.reduce)
            }
            WM_MOUSEMOVE if self.card_is_held() => {
                // Windows took the button's news to somebody else.
                if msg.wParam.0 & MK_LBUTTON.0 as usize == 0 {
                    return self.card_up(None);
                }
                self.card_pulled(pt)?
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: msg.hwnd,
                    ..Default::default()
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                    let spot = self.previews.hover(Some((pt.x, pt.y)));
                    let still = matches!(spot, None | Some(Spot::Folder(glance::Spot::Body)));
                    let cursor = if still { IDC_ARROW } else { IDC_HAND };
                    let _ = SetCursor(Some(LoadCursorW(None, cursor)?));
                    // A file can be dragged from here, and is opened where
                    // the button comes up on it again.
                    if let (WM_LBUTTONDOWN, Some(Spot::Folder(spot))) = (msg.message, spot) {
                        SetCapture(msg.hwnd);
                        self.card_down(spot, pt)
                    }
                }
            }
            WM_LBUTTONUP => {
                let spot = self.previews.hover(Some((pt.x, pt.y)));
                if self.card_is_held() {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    return self.card_up(match spot {
                        Some(Spot::Folder(spot)) => Some(spot),
                        _ => None,
                    });
                }
                match spot {
                    // The button went down before the card was there.
                    None | Some(Spot::Folder(_)) => {}
                    Some(spot) => self.preview_press(spot)?,
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// Go to a window from its preview, or close it.
    pub fn preview_press(&mut self, spot: Spot) -> Result<()> {
        if let Spot::Folder(spot) = spot {
            return self.card_press(spot);
        }
        let Some((raw, pid)) = self.previews.target(spot) else {
            return Ok(());
        };
        // A proof never brings a window forward and never closes one.
        if !self.bar.writable {
            return Ok(());
        }
        match spot {
            Spot::Tile(_) => {
                discovery::focus_window(raw, pid);
                self.close_preview(true)
            }
            Spot::Close(_) => {
                // The shell hook reports the window going, and the card is
                // rebuilt from what is left.
                discovery::close_window(raw, pid);
            }
            Spot::Folder(_) => {}
        }
        Ok(())
    }

    // ---- Hardware ----

    /// Read this PC's devices on a worker. One reading at a time.
    pub fn read_hardware(&mut self) {
        if self.hw_read.is_some() {
            return;
        }
        let ethernet = self.bar.network.ethernet.as_ref().map(|e| e.name.clone());
        self.hw_read = Some(worker(HARDWARE_READY, move || {
            hardware::read(ethernet.as_deref())
        }));
        self.hw_at = now() + POLL
    }
    pub fn finish_hardware(&mut self) {
        if let Some(task) = self.hw_read.take() {
            if let Some(hw) = task.join() {
                if hw != self.hw {
                    self.hw = hw;
                    self.ui.assets = true;
                    self.ui.dirty = true
                }
                self.queue_session_icons()
            }
        }
    }
    /// Collect finished work without waiting for its message. The proofs
    /// pump window messages only, so they ask here.
    pub fn poll_hardware(&mut self) {
        if self.hw_read.as_ref().is_some_and(|t| t.is_finished()) {
            self.finish_hardware()
        }
        if self.hw_act.as_ref().is_some_and(|t| t.is_finished()) {
            self.finish_hardware_action()
        }
    }
    /// Carry out a change the Hardware page asked for. Changes run one at a
    /// time. While one is running, the newest request waits and older ones
    /// are dropped, so a dragged slider ends on the value it was let go at.
    pub fn hardware_action(&mut self, action: Action) {
        if self.hw_act.is_some() {
            self.hw_next = Some(action);
            return;
        }
        let known = self.hw.clone();
        self.hw_act = Some(worker(HARDWARE_DONE, move || {
            hardware::apply(&action, &known)
        }))
    }
    pub fn finish_hardware_action(&mut self) {
        let Some(task) = self.hw_act.take() else {
            return;
        };
        let ok = task.join().unwrap_or(false);
        if let Some(next) = self.hw_next.take() {
            return self.hardware_action(next);
        }
        self.ui.send(json!({"hardware_result":{"ok":ok}}));
        // The devices, the notch and Search all show the new value.
        self.read_hardware();
        self.read_settings()
    }
    /// A plain action from the Notch: media keys, lock, display off.
    pub fn quick_action(&mut self, action: Action) {
        if !hardware::apply(&action, &self.hw) && self.bar.writable {
            self.bar.status = "Unavailable on this PC".into()
        }
    }
    pub fn open_windows_page(&mut self, page: &str) {
        if self.bar.writable && PAGES.contains(&page) {
            launch(page, "");
        }
    }
    fn queue_session_icons(&mut self) {
        let Some(cache) = self.bar.icons.as_mut() else {
            return;
        };
        for s in &self.hw.sessions {
            if let Some(app) = process_app(&self.bar.inventory.apps, &s.exe) {
                cache.request(&app, false);
            }
        }
    }
    fn session_app(&self, exe: &str) -> Option<discovery::Application> {
        process_app(&self.bar.inventory.apps, exe)
    }
    pub fn refresh_context_icon(&mut self, request: bool) {
        if self.voice_engine.has_reference() {
            return;
        }
        let Some(target) = self.voice_target.as_ref() else {
            return;
        };
        let Some(app) = process_app(&self.bar.inventory.apps, &target.process) else {
            return;
        };
        let Some(cache) = self.bar.icons.as_mut() else {
            return;
        };
        if request {
            cache.request(&app, true);
        }
        let image = cache.images.get(&app.id).cloned();
        if let Some(s) = self.listener() {
            self.screens[s].island_mut().context_icon = image;
            self.screens[s].notch_surface_mut().dirty = true;
        }
    }
    pub fn hardware_json(&self) -> Value {
        let mut v = serde_json::to_value(&self.hw).unwrap_or_default();
        if let Some(sessions) = v.get_mut("sessions").and_then(Value::as_array_mut) {
            for (row, s) in sessions.iter_mut().zip(&self.hw.sessions) {
                if let Some(app) = self.session_app(&s.exe) {
                    row["icon"] = json!(app.id);
                    if !app.name.is_empty() {
                        row["name"] = json!(app.name)
                    }
                }
            }
        }
        v["has_wifi"] = json!(self.bar.network.has_wifi);
        v["has_bluetooth"] = json!(self.bar.states[1] != "Settings");
        v["ethernet"] = json!(self.bar.network.ethernet);
        v["armed"] = json!(hardware::armed());
        v
    }
    /// Poll the devices and the microphone while the Hardware page is open.
    /// Returns the seconds until it next needs the loop.
    pub fn cockpit_tick(&mut self, t: f64) -> Option<f64> {
        if !self.ui.visible() || !self.ui.ready || self.ui.tab != HARDWARE_PAGE {
            self.mic = None;
            return None;
        }
        if t >= self.hw_at {
            self.read_hardware()
        }
        if t >= self.mic_at {
            self.mic_at = t + METER;
            if self.mic.is_none() {
                self.mic = settings::VoiceMeter::input()
            }
            let level = self.mic.as_ref().and_then(settings::VoiceMeter::level);
            // Only send a level that changed: a silent room costs nothing.
            let level = (level.unwrap_or(0.) * 100.).round() / 100.;
            if level != self.mic_level {
                self.mic_level = level;
                self.ui.send(json!({"meter":level}))
            }
        }
        Some((self.mic_at - t).clamp(0.01, METER))
    }

    // ---- Pictures for the page ----

    fn icon_url(&mut self, key: &str, img: &Arc<Image>) -> Option<String> {
        let at = Arc::as_ptr(img) as usize;
        if let Some((seen, url)) = self.icon_urls.get(key) {
            if *seen == at {
                return Some(url.clone());
            }
        }
        // The page shows icons at up to 64 px on a 2x screen. Already-128×128
        // icons skip the intermediate WIC/Direct2D copy cleanly.
        let url = if img.width == 128 && img.height == 128 && img.pixels.len() == 128 * 128 * 4 {
            data_url(img)?
        } else {
            let small = self
                .renderer
                .snapshot(128., 128., 1., |c| c.image(img, 0., 0., 128., 128.))
                .ok()?;
            data_url(&small)?
        };
        self.icon_urls.insert(key.into(), (at, url.clone()));
        Some(url)
    }
    /// Send the pictures the page shows: the four suite icons, every pinned
    /// app, apps with sound open, and the desktop picture for the stage.
    pub fn send_assets(&mut self) {
        let mut icons = serde_json::Map::new();
        for i in self.bar.prefs.dock_suite.slots() {
            let key = format!("suite:{i}");
            if !self.suite_urls.contains_key(&key) {
                let drawn = self
                    .renderer
                    .snapshot(128., 128., 1., |c| c.suite(i, 14., 12., 100.));
                if let Some(url) = drawn.ok().and_then(|img| data_url(&img)) {
                    self.suite_urls.insert(key.clone(), url);
                }
            }
            if let Some(url) = self.suite_urls.get(&key) {
                icons.insert(key, json!(url));
            }
        }
        let mut wanted: Vec<(String, Arc<Image>)> = self
            .dock()
            .apps
            .iter()
            .filter_map(|a| Some((a.id.clone(), a.icon.clone()?)))
            .collect();
        if let Some(cache) = &self.bar.icons {
            for (stem, id) in &self.ui.writing_icons {
                if let Some(img) = cache.images.get(id) {
                    wanted.push((format!("writer:{stem}"), img.clone()));
                }
            }
            for s in &self.hw.sessions {
                if let Some(app) = self.session_app(&s.exe) {
                    if let Some(img) = cache.images.get(&app.id) {
                        wanted.push((app.id.clone(), img.clone()))
                    }
                }
            }
        }
        for (id, img) in wanted {
            if let Some(url) = self.icon_url(&id, &img) {
                icons.insert(id, json!(url));
            }
        }
        // The desktop picture is read once per Settings session, and never
        // in a proof: a proof shows the same stage on every PC.
        if self.wallpaper.is_none() {
            let picture = self
                .bar
                .writable
                .then(wallpaper_path)
                .flatten()
                .and_then(|p| self.renderer.picture(&p, 640))
                .and_then(|img| data_url(&img));
            self.wallpaper = Some(picture.unwrap_or_default())
        }
        // WebView merges icons by ID. Requests for new writing profiles must
        // not transfer the desktop image and every other tile on each search.
        use std::hash::{Hash, Hasher};
        let mut changed = |id: String, data: &str| {
            let mut hash = std::hash::DefaultHasher::new();
            data.hash(&mut hash);
            let digest = hash.finish();
            self.assets_sent.insert(id, digest) != Some(digest)
        };
        icons.retain(|id, data| changed(id.to_owned(), data.as_str().unwrap_or_default()));
        let wallpaper = changed(
            "wallpaper:".to_owned(),
            self.wallpaper.as_deref().unwrap_or_default(),
        );
        self.ui.assets = false;
        if icons.is_empty() && !wallpaper {
            return;
        }
        let mut msg = json!({"assets":{"icons":icons}});
        if wallpaper {
            msg["assets"]["wallpaper"] = json!(self.wallpaper)
        }
        self.ui.send(msg)
    }
}
use std::sync::Arc;

// Audio clients and dictation targets need not have a Start menu entry.
// Fall back to the process image through the same asynchronous icon cache.
fn process_app(apps: &[discovery::Application], exe: &str) -> Option<discovery::Application> {
    let exe = exe.trim_start_matches(r"\\?\");
    if exe.is_empty() {
        return None;
    }
    if let Some(a) = apps
        .iter()
        .find(|a| !a.icon.is_empty() && a.executable.eq_ignore_ascii_case(exe))
    {
        return Some(a.clone());
    }
    let path = std::path::Path::new(exe);
    if !files::allowed(path) || !path.extension()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    Some(discovery::Application {
        id: format!("process:{}", exe.to_lowercase()),
        executable: exe.into(),
        icon: exe.into(),
        target: exe.into(),
        source: "Process",
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The wallpaper is read only from a safe local drive. A picture on D:
    /// is never opened, whatever Windows reports.
    #[test]
    fn wallpaper_never_reads_the_failing_drive() {
        for path in [r"D:\Pictures\wall.jpg", r"d:\wall.png", r"\\?\D:\wall.jpg"] {
            assert!(!files::allowed(std::path::Path::new(path)))
        }
        if let Some(path) = wallpaper_path() {
            assert!(files::allowed(&path));
            assert!(!path
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("D:"))
        }
        // Only these Windows pages can be opened from Settings.
        assert!(PAGES.iter().all(|p| p.starts_with("ms-settings:")));
        assert!(!PAGES.contains(&"ms-settings:recovery"))
    }
}
